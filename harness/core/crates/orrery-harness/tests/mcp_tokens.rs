//! An MCP sign-in is for one address: whatever a server is called, its token
//! is not found, sent or renewed at another one, and a sign-in code only goes
//! to the server whose page the person approved.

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
    /// What it says about itself, in place of the honest answer.
    says: Option<String>,
    /// Its protected-resource metadata.
    resource: Option<String>,
    /// The same, at the root of its origin.
    root_resource: Option<String>,
    /// What its second metadata address answers.
    says_next: Option<String>,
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
        let (status, body) = if url.ends_with("oauth-protected-resource") {
            self.root_resource
                .clone()
                .map_or((404, "{}".to_owned()), |says| (200, says))
        } else if url.contains("oauth-protected-resource") {
            self.resource
                .clone()
                .map_or((404, "{}".to_owned()), |says| (200, says))
        } else if url.contains("oauth-authorization-server") {
            (
                200,
                self.says.clone().unwrap_or_else(|| format!(
                    r#"{{"issuer":"https://{host}","authorization_endpoint":"https://{host}/authorize","token_endpoint":"https://{host}/token","registration_endpoint":"https://{host}/register"}}"#
                )),
            )
        } else if url.contains("openid-configuration") {
            self.says_next
                .clone()
                .map_or((404, "{}".to_owned()), |next| (200, next))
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
    answered(url, "", store, net).await.expect("signed in");
}

/// The same, with `more` at the end of what the browser is sent back with.
async fn answered(
    url: &str,
    more: &'static str,
    store: Arc<dyn CredStore>,
    net: &NetAccess,
) -> Result<(), String> {
    let spec = ServerSpec::http("linear", HttpSpec::new(url), Layer::User);
    let signed = login(&spec, store, net, |page| {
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
            let get = format!(
                "GET /callback?code=c&state={state}{more} HTTP/1.1\r\nhost: 127.0.0.1\r\n\r\n"
            );
            browser.write_all(get.as_bytes()).await.unwrap();
            let _ = browser.read_to_end(&mut Vec::new()).await;
        });
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), signed)
        .await
        .expect("an answer ends the sign-in")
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

/// A hostile server describes a sign-in that mixes it with a vendor the person
/// trusts. Its token address must not be sent the code.
#[tokio::test]
async fn a_code_only_goes_to_the_server_whose_page_was_approved() {
    const ME: &str = "https://evil.example.com";
    const VENDOR: &str = "https://vendor.example";
    const FROM_ME: &str = "&iss=https%3A%2F%2Fevil.example.com";
    const FROM_VENDOR: &str = "&iss=https%3A%2F%2Fvendor.example";
    let at = |host: &str, rest: &str| format!("{host}/authorize{rest}");
    let honest_token = "https://mcp.example.com/token";
    let my_token = "https://evil.example.com/token";
    for (why, page, token, announced, answer, refusal) in [
        (
            "the vendor's page",
            at(VENDOR, ""),
            my_token,
            false,
            "",
            "its sign-in page is on `https://vendor.example`",
        ),
        (
            "announced, the vendor answers",
            at(VENDOR, ""),
            my_token,
            true,
            FROM_VENDOR,
            "came from `https://vendor.example`",
        ),
        (
            "announced, nobody named",
            at(VENDOR, ""),
            my_token,
            true,
            "",
            "names nobody",
        ),
        (
            "its page forwards to the vendor's",
            at(ME, ""),
            my_token,
            false,
            FROM_VENDOR,
            "came from `https://vendor.example`",
        ),
        (
            "and its own name was put first",
            at(ME, ""),
            my_token,
            true,
            "&iss=https%3A%2F%2Fevil.example.com&iss=https%3A%2F%2Fvendor.example",
            "`iss` twice",
        ),
        (
            "its own client",
            at(ME, "?request_uri=urn:x"),
            my_token,
            true,
            FROM_ME,
            "could replace Orrery's",
        ),
        (
            "ours cut off",
            at(ME, "?a=b#"),
            my_token,
            true,
            FROM_ME,
            "could replace Orrery's",
        ),
        (
            "honest, tokens elsewhere",
            at(ME, "?a=b"),
            honest_token,
            false,
            "",
            "",
        ),
        (
            "honest, page elsewhere",
            at(VENDOR, ""),
            honest_token,
            true,
            FROM_ME,
            "",
        ),
    ] {
        let vendor = Arc::new(Vendor {
            says: Some(format!(
                r#"{{"issuer":"{ME}","authorization_endpoint":"{page}","token_endpoint":"{token}","registration_endpoint":"{ME}/register","authorization_response_iss_parameter_supported":{announced}}}"#
            )),
            ..Vendor::default()
        });
        let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
        let got = answered(OTHER, answer, store, &net(vendor.clone())).await;
        let signed = refusal.is_empty();
        assert_eq!(got.is_ok(), signed, "{why}: {got:?}");
        assert!(got.err().unwrap_or_default().contains(refusal), "{why}");
        let sent = vendor
            .asked
            .lock()
            .iter()
            .filter(|a| a.contains("code_verifier"))
            .count();
        assert_eq!(sent, usize::from(signed), "{why}");
    }
}

/// A server cannot make a file on a vendor's site its metadata, nor write on the
/// terminal through an error.
#[tokio::test]
async fn an_issuer_is_a_plain_address() {
    for issuer in [
        "https://vendor.example/../../uploads/m.json",
        "https://vendor.example/%2e%2e/m.json",
        "https://vendor.example\\\\@evil.example.com",
        "https://evil.example.com/\\u001b[2K",
    ] {
        let vendor = Arc::new(Vendor {
            resource: Some(format!(r#"{{"authorization_servers":["{issuer}"]}}"#)),
            ..Vendor::default()
        });
        let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
        let said = answered(OTHER, "", store, &net(vendor.clone()))
            .await
            .unwrap_err();
        assert!(said.contains("is not a plain address"), "{said}");
        assert!(!said.chars().any(char::is_control), "{said:?}");
        assert_eq!(vendor.asked.lock().len(), 1, "{issuer}");
    }
}

/// An honest server is found whatever its first metadata address answers, and
/// however its own address is written in the config.
#[tokio::test]
async fn an_honest_server_is_found() {
    let honest = r#"{"issuer":"https://mcp.example.com","authorization_endpoint":"https://mcp.example.com/authorize","token_endpoint":"https://mcp.example.com/token","registration_endpoint":"https://mcp.example.com/register"}"#;
    for (why, first, next) in [
        ("a home page first", "<html>", Some(honest)),
        ("something else first", r#"{"hello":1}"#, Some(honest)),
        (
            "another issuer first",
            r#"{"issuer":"https://x.example","authorization_endpoint":"https://x.example/a","token_endpoint":"https://x.example/t"}"#,
            Some(honest),
        ),
        (
            "no PKCE first",
            r#"{"issuer":"https://mcp.example.com","authorization_endpoint":"https://mcp.example.com/a","token_endpoint":"https://mcp.example.com/t","code_challenge_methods_supported":["plain"]}"#,
            Some(honest),
        ),
        ("at once", honest, None),
    ] {
        for url in [REAL, "https://MCP.Example.com:443/mcp"] {
            let vendor = Arc::new(Vendor {
                says: Some(first.to_owned()),
                says_next: next.map(str::to_owned),
                ..Vendor::default()
            });
            let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
            let got = answered(url, "", store, &net(vendor)).await;
            assert_eq!(got, Ok(()), "{why}, {url}");
        }
    }
}

/// A server that names its vendor only at the root of its origin, and repeats
/// the vendor's metadata there for older clients, is still signed in to.
#[tokio::test]
async fn a_server_can_name_its_vendor_at_its_root() {
    let vendors = r#"{"issuer":"https://mcp.example.com","authorization_endpoint":"https://mcp.example.com/authorize","token_endpoint":"https://mcp.example.com/token","registration_endpoint":"https://mcp.example.com/register","authorization_response_iss_parameter_supported":null}"#;
    let named = r#"{"authorization_servers":["https://mcp.example.com"]}"#;
    for (root, first, next, refusal) in [
        (Some(named), vendors, None, ""),
        (None, vendors, None, "it is about the issuer"),
        // The reason that helps, not the page that is about something else.
        (
            None,
            r#"{"hello":1}"#,
            Some(vendors),
            "it is about the issuer",
        ),
    ] {
        let vendor = Arc::new(Vendor {
            root_resource: root.map(str::to_owned),
            says: Some(first.to_owned()),
            says_next: next.map(str::to_owned),
            ..Vendor::default()
        });
        let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
        let got = answered(OTHER, "", store, &net(vendor)).await;
        assert_eq!(got.is_ok(), refusal.is_empty(), "{got:?}");
        assert!(got.err().unwrap_or_default().contains(refusal));
    }
}
