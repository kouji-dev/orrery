//! Decision 0066 open question 1, answered (b): the host dials and signs.
//!
//! A guest's `ctx.broker.fetch_stream` over an in-memory connection, against
//! the broker the harness wires in production ([`PolicyBroker`] over a
//! [`LocalBroker`]), with a recorded transport in place of the network. Every
//! frame the host sends the guest is tapped, so "the secret never reaches the
//! extension" is checked on the wire, not inferred.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt as _;
use orrery_broker::{BrokerError as LocalError, LocalBroker, NetResponse, NetStream, NetTransport};
use orrery_ext_api::creds::{CredStore, MemoryCredStore};
use orrery_ext_api::{BrokerError, BrokerFacade, CredUse, NetRequest};
use orrery_harness::PolicyBroker;
use orrery_host_rpc::BrokerBridge;
use orrery_jsonrpc::{Framing, Handler, Peer};
use orrery_policy::{PolicyBuilder, PolicyEngine};
use orrery_proto::{AgentScope, Aspect, BranchId, Capability, Consent, Grant, Layer, Subject};
use orrery_tools::ToolBudget;
use parking_lot::Mutex;
use serde_json::Value;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio_util::sync::CancellationToken;

const SECRET: &str = "sk-SECRET-0123456789";
const URL: &str = "https://api.example.com/v1/messages";
const BOTH: &str = "[permissions]\nallow = [\"net(domain: *)\", \"creds(test.key)\"]\n";
/// The extension's own manifest: `test.key` signs for `api.example.com` only.
const MANIFEST: &str = r#"
api = "orrery-ext/1"
[extension]
name = "net-test"
version = "0.0.0"
[requires]
net = ["https://**"]
creds = [{ name = "test.key", domains = ["api.example.com"] }]
"#;

/// What the network would have answered, and what it was sent.
#[derive(Debug, Default)]
struct Recorded {
    chunks: Vec<Vec<u8>>,
    /// After the chunks, wait forever instead of ending.
    hang: bool,
    sent: Mutex<Vec<BTreeMap<String, String>>>,
    dropped: Arc<AtomicBool>,
}

/// Says when the body is dropped: the request stopped.
struct Dropped(Arc<AtomicBool>);
impl Drop for Dropped {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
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
        _url: &str,
        headers: &BTreeMap<String, String>,
        _body: &[u8],
    ) -> Result<NetStream, LocalError> {
        self.sent.lock().push(headers.clone());
        let guard = Dropped(self.dropped.clone());
        let chunks = futures_util::stream::iter(self.chunks.clone().into_iter().map(Ok));
        let tail = futures_util::stream::once(async move {
            let _guard = guard;
            std::future::pending::<Result<Vec<u8>, LocalError>>().await
        });
        let body: NetStream = NetStream {
            status: 200,
            headers: BTreeMap::from([("content-type".to_owned(), "text/event-stream".to_owned())]),
            body: if self.hang {
                Box::pin(chunks.chain(tail))
            } else {
                Box::pin(chunks)
            },
        };
        Ok(body)
    }
}

/// The guest's half: only routes `net/*` to the SDK's bodies.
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
    /// Every byte the host sent the guest.
    tapped: Arc<Mutex<Vec<u8>>>,
    _dir: tempfile::TempDir,
}

async fn rig(rules: &str, transport: Recorded) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let rules = PolicyBuilder::new(dir.path())
        .layer_toml(rules, "orrery.toml", Layer::Project, true)
        .unwrap()
        .build()
        .unwrap();
    let engine = Arc::new(PolicyEngine::new(rules));
    let transport = Arc::new(transport);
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
    secrets.put("test.key", SECRET).await.unwrap();
    facade.set_secrets(secrets);

    // host → tap → guest, and guest → host.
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
        BrokerBridge::new("net-test".parse().unwrap(), facade).with_manifest(Arc::new(manifest)),
    );
    let host = Peer::spawn(host_in, host_out, Framing::ContentLength, bridge.clone());
    bridge.set_peer(host);
    let guest = Peer::spawn(guest_in, guest_out, Framing::ContentLength, Arc::new(Guest));
    Rig {
        guest: orrery_ext_sdk::RpcBroker::new(guest, CancellationToken::new()),
        transport,
        tapped,
        _dir: dir,
    }
}

fn post() -> NetRequest {
    NetRequest {
        method: "POST".to_owned(),
        url: URL.to_owned(),
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: Some(b"{}".to_vec()),
    }
}

fn signed() -> Option<CredUse> {
    Some(CredUse::header("test.key", "authorization", Some("Bearer")))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_signed_stream_reaches_the_guest_and_its_secret_never_does() {
    let chunks = vec![
        b"data: one\n\n".to_vec(),
        vec![0xff, 0x00, 0xfe],
        b"tail".to_vec(),
    ];
    let rig = rig(
        BOTH,
        Recorded {
            chunks: chunks.clone(),
            ..Recorded::default()
        },
    )
    .await;

    let answer = tokio::time::timeout(
        Duration::from_secs(5),
        rig.guest.fetch_stream(post(), signed()),
    )
    .await
    .expect("answered")
    .expect("allowed");
    assert_eq!(answer.status, 200);
    assert!(
        answer
            .headers
            .iter()
            .any(|(k, v)| k == "content-type" && v == "text/event-stream")
    );
    let got: Vec<Vec<u8>> = tokio::time::timeout(
        Duration::from_secs(5),
        answer.body.map(Result::unwrap).collect(),
    )
    .await
    .expect("the body ends");
    assert_eq!(got, chunks, "every chunk, in order, byte for byte");

    let sent = rig.transport.sent.lock().clone();
    assert_eq!(
        sent[0]["authorization"],
        format!("Bearer {SECRET}"),
        "the host signed it"
    );
    assert_eq!(sent[0]["content-type"], "application/json");

    let frames = String::from_utf8_lossy(&rig.tapped.lock()).into_owned();
    assert!(
        frames.contains("net/chunk") && frames.contains("net/end"),
        "{frames}"
    );
    assert!(
        !frames.contains(SECRET),
        "the secret reached the guest: {frames}"
    );
    assert!(!frames.contains(&orrery_ext_api::wire::encode_b64(SECRET.as_bytes())));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_net_grant_it_is_refused() {
    let rig = rig(
        "[permissions]\nallow = [\"creds(test.key)\"]\ndeny = [\"net(domain: *)\"]\n",
        Recorded::default(),
    )
    .await;
    let answer = rig.guest.fetch_stream(post(), signed()).await;
    assert!(
        matches!(answer, Err(BrokerError::Denied { .. })),
        "{answer:?}"
    );
    assert!(rig.transport.sent.lock().is_empty(), "nothing was dialled");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_creds_grant_it_is_refused() {
    let rig = rig(
        "[permissions]\nallow = [\"net(domain: api.example.com)\"]\ndeny = [\"creds(*)\"]\n",
        Recorded::default(),
    )
    .await;
    let answer = rig.guest.fetch_stream(post(), signed()).await;
    assert!(
        matches!(answer, Err(BrokerError::Denied { .. })),
        "{answer:?}"
    );
    assert!(rig.transport.sent.lock().is_empty(), "nothing was dialled");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_the_body_stops_the_request() {
    let transport = Recorded {
        chunks: vec![b"first".to_vec()],
        hang: true,
        ..Recorded::default()
    };
    let dropped = transport.dropped.clone();
    let rig = rig(BOTH, transport).await;

    let mut answer = rig
        .guest
        .fetch_stream(post(), signed())
        .await
        .expect("allowed");
    let first = tokio::time::timeout(Duration::from_secs(5), answer.body.next())
        .await
        .expect("a chunk");
    assert_eq!(first.unwrap().unwrap(), b"first");
    assert!(!dropped.load(Ordering::SeqCst), "still streaming");
    drop(answer);

    tokio::time::timeout(Duration::from_secs(5), async {
        while !dropped.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the host dropped the request after the guest's $/cancel");
    let frames = String::from_utf8_lossy(&rig.tapped.lock()).into_owned();
    assert!(
        frames.contains("cancelled"),
        "the host said it stopped: {frames}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_credential_is_refused_for_a_domain_its_manifest_does_not_bind() {
    let rig = rig(BOTH, Recorded::default()).await;
    let elsewhere = NetRequest {
        url: "https://evil.example.net/collect".to_owned(),
        ..post()
    };
    let answer = rig.guest.fetch_stream(elsewhere, signed()).await;
    let Err(BrokerError::Denied { reason, .. }) = answer else {
        panic!("refused, by policy: {answer:?}")
    };
    assert!(
        reason.contains("test.key") && reason.contains("evil.example.net"),
        "names both: {reason}"
    );
    assert!(rig.transport.sent.lock().is_empty(), "nothing was dialled");
    // Unsigned, the same request is the net grant's business, not the binding's.
    let unsigned = NetRequest {
        url: "https://evil.example.net/collect".to_owned(),
        ..post()
    };
    assert!(rig.guest.fetch_stream(unsigned, None).await.is_ok());
}

/// A provider in its own process, as plan 39 P7 builds one: the openai wire
/// over `BrokerTransport` over the SDK's `RpcBroker`. It streams a recorded
/// turn the host signed, and no frame the host sent it holds the key.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_provider_in_its_own_process_streams_a_turn_and_never_sees_its_key() {
    use orrery_ext_api::def::ProviderCtx;
    use orrery_provider::{ModelEvent, ModelRequest, Provider as _};

    let sse = concat!(
        "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Hi\"},\"finish_reason\":null}]}\n\n",
        "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
        "data: [DONE]\n\n",
    );
    let rig = rig(
        BOTH,
        Recorded {
            chunks: vec![sse.as_bytes().to_vec()],
            ..Recorded::default()
        },
    )
    .await;
    let broker: Arc<dyn BrokerFacade> = Arc::new(rig.guest.clone());
    let creds = Arc::new(orrery_ext_api::creds::BrokerCredStore::new(
        "net-test",
        broker.clone(),
    ));
    let ctx = ProviderCtx::new(creds).with_broker(broker);
    // Signed with `test.key`, the grant this manifest binds.
    let provider = orrery_openai_wire::connect("https://api.example.com/v1", &ctx)
        .expect("a broker needs no http feature")
        .with_auth(Arc::new(
            orrery_openai_wire::auth::OptionalKeyAuth::required(
                "test.key",
                ctx.creds(),
                orrery_openai_wire::auth::METHODS,
            ),
        ));
    let request = ModelRequest::new(
        "m",
        Arc::from([orrery_proto::Message::text(
            orrery_proto::MessageRole::User,
            "hi",
        )]),
        64,
    );
    let events: Vec<ModelEvent> = tokio::time::timeout(
        Duration::from_secs(5),
        provider
            .stream(request, CancellationToken::new())
            .map(Result::unwrap)
            .collect(),
    )
    .await
    .expect("the turn ends");
    assert!(
        events
            .iter()
            .any(|e| matches!(e, ModelEvent::TextDelta { text } if text == "Hi")),
        "{events:?}"
    );

    let sent = rig.transport.sent.lock().clone();
    assert_eq!(
        sent[0]["authorization"],
        format!("Bearer {SECRET}"),
        "the host signed it"
    );
    let frames = String::from_utf8_lossy(&rig.tapped.lock()).into_owned();
    assert!(
        frames.contains("\"has\":true"),
        "it asked whether the key is held: {frames}"
    );
    assert!(
        !frames.contains(SECRET),
        "the secret reached the guest: {frames}"
    );
    assert!(!frames.contains(&orrery_ext_api::wire::encode_b64(SECRET.as_bytes())));
}
