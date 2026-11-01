//! Plan 39 P7 · a provider in its own process dials through the host's broker.
//!
//! [`connect`] with a broker in the context picks [`BrokerTransport`]: the
//! request goes to `fetch_stream` naming the grant, never carrying its value,
//! and the recorded SSE body coming back is the same turn the network gives.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt;
use orrery_ext_api::def::ProviderCtx;
use orrery_ext_api::{
    BrokerFacade, BrokerResult, CredStore, CredUse, FetchStream, MemoryCredStore, NetRequest,
};
use orrery_proto::{Message, MessageRole};
use orrery_provider::{ModelEvent, ModelRequest, Provider};
use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

const SECRET: &str = "sk-SECRET-never-in-a-request";

/// The host's side, recorded: what it was asked, and a body to stream back.
#[derive(Default)]
struct Host {
    body: Vec<u8>,
    /// After the body, never end.
    hang: bool,
    asked: Mutex<Vec<(NetRequest, Option<CredUse>)>>,
    dropped: Arc<AtomicBool>,
}

struct Dropped(Arc<AtomicBool>);
impl Drop for Dropped {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[async_trait]
impl BrokerFacade for Host {
    async fn fetch_stream(
        &self,
        req: NetRequest,
        cred: Option<CredUse>,
    ) -> BrokerResult<FetchStream> {
        self.asked.lock().push((req, cred));
        let chunks: Vec<BrokerResult<Vec<u8>>> =
            self.body.chunks(7).map(|c| Ok(c.to_vec())).collect();
        let guard = Dropped(self.dropped.clone());
        let hang = self.hang;
        let tail = futures_util::stream::once(async move {
            let _guard = guard;
            if hang {
                std::future::pending::<()>().await;
            }
            None
        })
        .filter_map(|x: Option<BrokerResult<Vec<u8>>>| async move { x });
        Ok(FetchStream {
            status: 200,
            headers: vec![("content-type".to_owned(), "text/event-stream".to_owned())],
            body: Box::pin(futures_util::stream::iter(chunks).chain(tail)),
        })
    }
}

fn fixture(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

async fn provider(host: Arc<Host>) -> orrery_openai_wire::OpenAiCompatProvider {
    let store = Arc::new(MemoryCredStore::default());
    store.put(orrery_openai_wire::GRANT, SECRET).await.unwrap();
    let ctx = ProviderCtx::new(store).with_broker(host);
    orrery_openai_wire::connect("https://gateway.example/v1", &ctx)
        .expect("a broker needs no http feature")
}

fn request() -> ModelRequest {
    ModelRequest::new(
        "qwen2.5-coder",
        Arc::from([Message::text(MessageRole::User, "hello")]),
        1024,
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_recorded_turn_streams_through_the_broker_signed_by_name() {
    let host = Arc::new(Host {
        body: fixture("text-turn.sse"),
        ..Host::default()
    });
    let events: Vec<ModelEvent> = tokio::time::timeout(
        Duration::from_secs(5),
        provider(host.clone())
            .await
            .stream(request(), CancellationToken::new())
            .map(Result::unwrap)
            .collect(),
    )
    .await
    .expect("the turn ends");

    let text: String = events
        .iter()
        .filter_map(|e| match e {
            ModelEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text, "Hello, world");
    assert!(
        events.iter().any(|e| matches!(e, ModelEvent::Done { .. })),
        "{events:?}"
    );

    let asked = host.asked.lock();
    let (req, cred) = &asked[0];
    assert_eq!(req.method, "POST");
    assert_eq!(req.url, "https://gateway.example/v1/chat/completions");
    assert_eq!(
        cred.as_ref(),
        Some(&CredUse::header(
            orrery_openai_wire::GRANT,
            "authorization",
            Some("Bearer")
        )),
        "the grant is named, for the host to sign with"
    );
    assert!(
        !format!("{req:?}").contains(SECRET),
        "the secret reached the request: {req:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_the_stream_drops_the_brokers_body() {
    // The first two frames, then silence: the turn is still open.
    let all = String::from_utf8(fixture("text-turn.sse")).unwrap();
    let two: String = all
        .split_inclusive(
            "

",
        )
        .take(2)
        .collect();
    let host = Arc::new(Host {
        body: two.into_bytes(),
        hang: true,
        ..Host::default()
    });
    let mut stream = provider(host.clone())
        .await
        .stream(request(), CancellationToken::new());
    let first = tokio::time::timeout(Duration::from_secs(5), stream.next())
        .await
        .expect("an event");
    assert!(first.is_some());
    assert!(!host.dropped.load(Ordering::SeqCst), "still streaming");
    drop(stream);
    tokio::time::timeout(Duration::from_secs(5), async {
        while !host.dropped.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the body was dropped, which stops the host's request");
}
