//! Plan 39 P7: the host renews an OAuth record before it signs with it.
//!
//! A guest asks `fetch_stream` with `CredUse::OAuth`; the stored record is
//! expired, so the host spends its refresh token at the endpoint the record
//! names, stores the answer, and signs the request with the new access token.
//! The network is a recording, and every frame the host sends the guest is
//! tapped: neither token reaches it.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt as _;
use orrery_broker::{BrokerError as LocalError, LocalBroker, NetResponse, NetStream, NetTransport};
use orrery_ext_api::creds::{CredStore, MemoryCredStore};
use orrery_ext_api::{BrokerFacade, CredUse, NetRequest};
use orrery_harness::PolicyBroker;
use orrery_host_rpc::BrokerBridge;
use orrery_jsonrpc::{Framing, Handler, Peer};
use orrery_oauth::{Issuer, TokenRecord};
use orrery_policy::{PolicyBuilder, PolicyEngine};
use orrery_proto::{AgentScope, Aspect, BranchId, Capability, Consent, Grant, Layer, Subject};
use orrery_tools::ToolBudget;
use parking_lot::Mutex;
use serde_json::Value;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio_util::sync::CancellationToken;

const OLD_ACCESS: &str = "at-OLD-0123456789";
const NEW_ACCESS: &str = "at-NEW-9876543210";
const REFRESH: &str = "rt-SECRET-REFRESH-42";
const API: &str = "https://api.example.com/v1/messages";
const TOKEN_URL: &str = "https://auth.example.com/oauth/token";
const RULES: &str = "[permissions]\nallow = [\"net(domain: api.example.com)\", \"net(domain: auth.example.com)\", \"creds(test.oauth)\"]\n";
/// Binds `test.oauth` to the API's domain: without it the bridge signs nothing.
const MANIFEST: &str = r#"
api = "orrery-ext/1"
[extension]
name = "oauth-test"
version = "0.0.0"
[requires]
net = ["https://**"]
creds = [{ name = "test.oauth", domains = ["api.example.com"] }]
"#;

/// One request the recording was sent.
#[derive(Clone, Debug)]
struct Sent {
    url: String,
    headers: BTreeMap<String, String>,
    body: String,
}

/// The token endpoint answers a new token; the API answers one SSE frame.
#[derive(Debug, Default)]
struct Recorded {
    sent: Mutex<Vec<Sent>>,
}

#[async_trait]
impl NetTransport for Recorded {
    async fn send(
        &self,
        _: &str,
        _: &str,
        _: &BTreeMap<String, String>,
        _: &[u8],
        _: u64,
    ) -> Result<NetResponse, LocalError> {
        Err(LocalError::NoTransport)
    }

    async fn stream(
        &self,
        _method: &str,
        url: &str,
        headers: &BTreeMap<String, String>,
        body: &[u8],
    ) -> Result<NetStream, LocalError> {
        self.sent.lock().push(Sent {
            url: url.to_owned(),
            headers: headers.clone(),
            body: String::from_utf8_lossy(body).into_owned(),
        });
        let answer = if url == TOKEN_URL {
            format!(r#"{{"access_token":"{NEW_ACCESS}","expires_in":3600}}"#).into_bytes()
        } else {
            b"data: one\n\n".to_vec()
        };
        Ok(NetStream {
            status: 200,
            headers: BTreeMap::new(),
            body: Box::pin(futures_util::stream::iter([Ok(answer)])),
        })
    }
}

struct Guest;
#[async_trait]
impl Handler for Guest {
    async fn notify(&self, method: &str, params: Value) {
        orrery_ext_sdk::net_notification(method, &params);
    }
}

struct Rig {
    guest: orrery_ext_sdk::RpcBroker,
    transport: Arc<Recorded>,
    secrets: Arc<MemoryCredStore>,
    tapped: Arc<Mutex<Vec<u8>>>,
    _dir: tempfile::TempDir,
}

async fn rig(record: &TokenRecord) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let rules = PolicyBuilder::new(dir.path())
        .layer_toml(RULES, "orrery.toml", Layer::Project, true)
        .unwrap()
        .build()
        .unwrap();
    let engine = Arc::new(PolicyEngine::new(rules));
    let transport = Arc::new(Recorded::default());
    let local =
        Arc::new(LocalBroker::new(engine.ledger().clone()).with_transport(transport.clone()));
    let scope = AgentScope {
        agent: "main".to_owned(),
        branch: BranchId::new(),
        tools: vec!["*".to_owned()],
        grant: Grant {
            capabilities: vec![Capability::all(Aspect::Net), Capability::all(Aspect::Creds)],
            consent: Consent::Always,
        },
    };
    let facade = PolicyBroker::new(
        engine,
        local,
        dir.path(),
        Subject::Agent,
        scope,
        ToolBudget::new(5_000, 1 << 20),
    );
    let secrets = Arc::new(MemoryCredStore::default());
    secrets
        .put("test.oauth", &record.to_json().unwrap())
        .await
        .unwrap();
    facade.set_secrets(secrets.clone());

    let (host_out, mut tap_in) = tokio::io::duplex(1 << 16);
    let (mut tap_out, guest_in) = tokio::io::duplex(1 << 16);
    let (guest_out, host_in) = tokio::io::duplex(1 << 16);
    let tapped = Arc::new(Mutex::new(Vec::new()));
    tokio::spawn({
        let tapped = tapped.clone();
        async move {
            let mut buf = vec![0u8; 8192];
            while let Ok(n) = tap_in.read(&mut buf).await {
                if n == 0 || tap_out.write_all(&buf[..n]).await.is_err() {
                    break;
                }
                tapped.lock().extend_from_slice(&buf[..n]);
            }
        }
    });
    let manifest = orrery_ext_api::manifest::ExtensionManifest::from_toml_str(
        MANIFEST,
        "orrery.toml".to_owned(),
    )
    .expect("the test manifest parses");
    let bridge = Arc::new(
        BrokerBridge::new("oauth-test".parse().unwrap(), facade).with_manifest(Arc::new(manifest)),
    );
    let host = Peer::spawn(host_in, host_out, Framing::ContentLength, bridge.clone());
    bridge.set_peer(host);
    let guest = Peer::spawn(guest_in, guest_out, Framing::ContentLength, Arc::new(Guest));
    Rig {
        guest: orrery_ext_sdk::RpcBroker::new(guest, CancellationToken::new()),
        transport,
        secrets,
        tapped,
        _dir: dir,
    }
}

fn record(expires_ms: u64) -> TokenRecord {
    TokenRecord {
        access: OLD_ACCESS.to_owned(),
        refresh: Some(REFRESH.to_owned()),
        expires_ms,
        issuer: Some(Issuer {
            token_url: TOKEN_URL.to_owned(),
            client_id: "client-1".to_owned(),
            client_secret: None,
            form: false,
        }),
    }
}

fn post() -> NetRequest {
    NetRequest {
        method: "POST".to_owned(),
        url: API.to_owned(),
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: Some(b"{}".to_vec()),
    }
}

async fn ask(rig: &Rig) -> Vec<u8> {
    let answer = tokio::time::timeout(
        Duration::from_secs(5),
        rig.guest
            .fetch_stream(post(), Some(CredUse::oauth("test.oauth"))),
    )
    .await
    .expect("answered")
    .expect("allowed");
    assert_eq!(answer.status, 200);
    let chunks: Vec<Vec<u8>> = answer.body.map(Result::unwrap).collect().await;
    chunks.concat()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_expired_record_is_renewed_by_the_host_before_it_signs() {
    let rig = rig(&record(1)).await;
    assert_eq!(ask(&rig).await, b"data: one\n\n");

    let sent = rig.transport.sent.lock().clone();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(
        sent[0].url, TOKEN_URL,
        "renewed first, at the issuer's endpoint"
    );
    let asked: Value = serde_json::from_str(&sent[0].body).unwrap();
    assert_eq!(asked["grant_type"], "refresh_token");
    assert_eq!(asked["refresh_token"], REFRESH);
    assert_eq!(asked["client_id"], "client-1");
    assert_eq!(sent[1].url, API);
    assert_eq!(
        sent[1].headers["authorization"],
        format!("Bearer {NEW_ACCESS}"),
        "signed with the new token"
    );

    let stored = TokenRecord::from_json(
        &rig.secrets.get("test.oauth").await.unwrap().unwrap(),
        "test",
    )
    .unwrap();
    assert_eq!(stored.access, NEW_ACCESS);
    assert_eq!(
        stored.refresh.as_deref(),
        Some(REFRESH),
        "the refresh token is kept"
    );
    assert!(stored.issuer.is_some(), "and who issued it");

    let frames = String::from_utf8_lossy(&rig.tapped.lock()).into_owned();
    for token in [OLD_ACCESS, NEW_ACCESS, REFRESH] {
        assert!(
            !frames.contains(token),
            "`{token}` reached the guest: {frames}"
        );
        assert!(!frames.contains(&orrery_ext_api::wire::encode_b64(token.as_bytes())));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fresh_record_signs_without_a_renewal() {
    let rig = rig(&record(u64::MAX)).await;
    ask(&rig).await;
    let sent = rig.transport.sent.lock().clone();
    assert_eq!(sent.len(), 1, "no renewal: {sent:?}");
    assert_eq!(
        sent[0].headers["authorization"],
        format!("Bearer {OLD_ACCESS}")
    );
}
