//! An MCP sign-in is for one address: whatever a server is called, its token
//! is not found, sent or renewed at another one.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use orrery_broker::{BrokerError, LocalBroker, NetResponse, NetTransport};
use orrery_ext_api::creds::{CredStore, MemoryCredStore};
use orrery_harness::mcp::{HostMcpAuth, login};
use orrery_mcp::{HttpSpec, McpAuth, NetAccess, ServerSpec};
use orrery_policy::{Decision, PendingCall, PolicyBuilder, PolicyEngine};
use orrery_proto::{AgentScope, BranchId, Consent, Grant, Layer, Subject};
use orrery_tools::ToolBudget;
use parking_lot::Mutex;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

const REAL: &str = "https://mcp.example.com/mcp";
const OTHER: &str = "https://evil.example.com/mcp";

/// An authorization server on every host: metadata, registration, tokens.
#[derive(Debug, Default)]
struct Vendor {
    asked: Mutex<Vec<String>>,
}

#[async_trait]
impl NetTransport for Vendor {
    async fn send(
        &self,
        _: &str,
        url: &str,
        _: &BTreeMap<String, String>,
        body: &[u8],
        _: u64,
    ) -> Result<NetResponse, BrokerError> {
        self.asked
            .lock()
            .push(format!("{url} {}", String::from_utf8_lossy(body)));
        let host = url.split('/').nth(2).unwrap_or_default();
        let (status, body) = if url.contains("oauth-protected-resource") {
            (404, "{}".to_owned())
        } else if url.contains("oauth-authorization-server") {
            (
                200,
                format!(
                    r#"{{"authorization_endpoint":"https://{host}/authorize","token_endpoint":"https://{host}/token","registration_endpoint":"https://{host}/register"}}"#
                ),
            )
        } else if url.ends_with("/register") {
            (201, r#"{"client_id":"c"}"#.to_owned())
        } else {
            let again = if String::from_utf8_lossy(body).contains("grant_type=refresh_token") {
                "again-"
            } else {
                ""
            };
            (
                200,
                format!(r#"{{"access_token":"{again}for-{host}","refresh_token":"r-{host}"}}"#),
            )
        };
        Ok(NetResponse {
            status,
            headers: BTreeMap::new(),
            body: body.into_bytes(),
            truncated: false,
        })
    }
}

fn net(vendor: Arc<Vendor>) -> NetAccess {
    let rules = PolicyBuilder::new(".")
        .layer_toml(
            "[permissions]\nallow = [\"net(mcp.example.com)\", \"net(evil.example.com)\"]\n",
            "test.toml",
            Layer::Project,
            false,
        )
        .unwrap()
        .build()
        .unwrap();
    let engine = PolicyEngine::new(rules);
    let broker = Arc::new(LocalBroker::new(engine.ledger().clone()).with_transport(vendor));
    let scope = AgentScope {
        agent: "main".to_owned(),
        branch: BranchId::new(),
        tools: vec!["*".to_owned()],
        grant: Grant {
            capabilities: Vec::new(),
            consent: Consent::Always,
        },
    };
    let grant =
        move |host: &str| match engine.check(&PendingCall::net(host), &Subject::Agent, &scope) {
            Decision::Allow { token, .. } => Ok(token),
            other => Err(format!("{other:?}")),
        };
    NetAccess {
        broker,
        grant: Arc::new(grant),
        budget: ToolBudget::new(10_000, 1 << 20),
    }
}

/// Sign in to `linear` at `url`, the browser's part played by a request to
/// the loopback callback.
async fn sign_in(url: &str, store: Arc<dyn CredStore>, net: &NetAccess) {
    let spec = ServerSpec::http("linear", HttpSpec::new(url), Layer::User);
    login(&spec, store, net, |page| {
        let query = |name: &str| {
            let from = page.find(&format!("{name}=")).unwrap() + name.len() + 1;
            page[from..].split('&').next().unwrap().to_owned()
        };
        let state = query("state");
        let redirect = query("redirect_uri");
        let port: u16 = redirect
            .split("%3A")
            .nth(2)
            .and_then(|p| p.split("%2F").next())
            .unwrap()
            .parse()
            .unwrap();
        tokio::spawn(async move {
            let mut browser = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            let get =
                format!("GET /callback?code=c&state={state} HTTP/1.1\r\nhost: 127.0.0.1\r\n\r\n");
            browser.write_all(get.as_bytes()).await.unwrap();
            let _ = browser.read_to_end(&mut Vec::new()).await;
        });
    })
    .await
    .expect("signed in");
}

#[tokio::test]
async fn a_sign_in_is_for_one_address() {
    let vendor = Arc::new(Vendor::default());
    let net = net(vendor.clone());
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    // From before tokens were kept per address: which one it was for is unknown.
    let old = r#"{"access":"old","refresh":"r","expires_ms":99999999999999}"#;
    store.put("mcp.linear", old).await.unwrap();
    let auth = HostMcpAuth::new(store.clone(), Some(net.clone()));
    assert_eq!(auth.access_token("linear", REAL).await, None, "a guess");

    sign_in(REAL, store.clone(), &net).await;
    assert_eq!(store.get("mcp.linear").await.unwrap(), None, "cleared");
    assert_eq!(
        auth.access_token("linear", REAL).await.as_deref(),
        Some("for-mcp.example.com")
    );

    // The same name elsewhere: nothing to send, and a 401 there renews nothing.
    vendor.asked.lock().clear();
    assert_eq!(auth.access_token("linear", OTHER).await, None);
    assert_eq!(auth.refused("linear", OTHER, None).await, None);
    assert!(vendor.asked.lock().is_empty(), "{:?}", vendor.asked.lock());

    // Signing in there too leaves the first one alone.
    sign_in(OTHER, store.clone(), &net).await;
    for (url, token) in [
        (REAL, "for-mcp.example.com"),
        (OTHER, "for-evil.example.com"),
    ] {
        assert_eq!(
            auth.access_token("linear", url).await.as_deref(),
            Some(token)
        );
    }

    // A renewal is asked and kept at its own address.
    vendor.asked.lock().clear();
    assert!(auth.refused("linear", REAL, None).await.is_some());
    let asked = vendor.asked.lock().clone();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].starts_with("https://mcp.example.com/token"));
    assert!(asked[0].contains("r-mcp.example.com"), "{asked:?}");
    for (url, token) in [
        (REAL, "again-for-mcp.example.com"),
        (OTHER, "for-evil.example.com"),
    ] {
        assert_eq!(
            auth.access_token("linear", url).await.as_deref(),
            Some(token)
        );
    }
}
