//! In its own process the provider holds neither a socket nor a secret: the
//! host's broker makes the request and puts the credential in (decision 0066,
//! open question 1, answered (b)). A recorded turn, through a broker that
//! answers from the fixture and writes down what it was asked.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use futures_util::StreamExt;
use orrery_ext_api::{BrokerFacade, BrokerResult, CredUse, FetchStream, NetRequest};
use orrery_ext_provider_anthropic::AnthropicProvider;
use orrery_ext_provider_anthropic::auth::{CredStore, MemoryCredStore};
use orrery_proto::{Message, MessageRole};
use orrery_provider::{ModelEvent, ModelRequest, Provider, StopReason};
use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

/// Answers every `fetch_stream` with the recording, a few bytes at a time.
#[derive(Default)]
struct Recorded {
    asked: Mutex<Vec<(NetRequest, Option<CredUse>)>>,
}

#[async_trait]
impl BrokerFacade for Recorded {
    async fn fetch_stream(
        &self,
        req: NetRequest,
        cred: Option<CredUse>,
    ) -> BrokerResult<FetchStream> {
        self.asked.lock().push((req, cred));
        let sse = std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/text-turn.sse"),
        )
        .expect("fixture");
        // Odd-sized chunks, so a frame is split across them as on the wire.
        let chunks: Vec<BrokerResult<Vec<u8>>> = sse.chunks(37).map(|c| Ok(c.to_vec())).collect();
        Ok(FetchStream {
            status: 200,
            headers: vec![("content-type".to_owned(), "text/event-stream".to_owned())],
            body: Box::pin(futures_util::stream::iter(chunks)),
        })
    }
}

#[tokio::test]
async fn a_recorded_turn_streams_over_the_broker_signed_by_the_host() {
    let store = Arc::new(MemoryCredStore::default());
    // Only the OAuth record is set: the provider asks for it by name.
    store.put("anthropic.oauth", "{}").await.expect("a write");
    let broker = Arc::new(Recorded::default());
    let provider =
        AnthropicProvider::new(store).with_broker(Some(broker.clone() as Arc<dyn BrokerFacade>));

    let req = ModelRequest::new(
        "claude-sonnet-4-5",
        Arc::from([Message::text(MessageRole::User, "hello")]),
        1_024,
    );
    let events: Vec<ModelEvent> = provider
        .stream(req, CancellationToken::new())
        .map(|e| e.expect("no error"))
        .collect()
        .await;

    let text: String = events
        .iter()
        .filter_map(|e| match e {
            ModelEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text, "The workspace has three crates.");
    assert_eq!(
        events.last(),
        Some(&ModelEvent::Done {
            stop: StopReason::EndTurn
        })
    );

    let asked = broker.asked.lock();
    let (req, cred) = &asked[0];
    assert_eq!(req.url, "https://api.anthropic.com/v1/messages");
    assert_eq!(
        cred,
        &Some(CredUse::oauth("anthropic.oauth")),
        "the host signs it"
    );
    let header = |name: &str| {
        req.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    };
    assert!(
        header("anthropic-beta").is_some_and(|b| b.contains("oauth-2025-04-20")),
        "{:?}",
        req.headers
    );
    assert_eq!(
        header("x-api-key"),
        None,
        "no credential leaves the provider"
    );
    assert_eq!(
        header("authorization"),
        None,
        "no credential leaves the provider"
    );
}

#[tokio::test]
async fn an_api_key_is_named_for_the_x_api_key_header() {
    let store = Arc::new(MemoryCredStore::default());
    store.put("anthropic", "set").await.expect("a write");
    let broker = Arc::new(Recorded::default());
    let provider =
        AnthropicProvider::new(store).with_broker(Some(broker.clone() as Arc<dyn BrokerFacade>));
    let req = ModelRequest::new(
        "claude-sonnet-4-5",
        Arc::from([Message::text(MessageRole::User, "hi")]),
        64,
    );
    let _: Vec<_> = provider
        .stream(req, CancellationToken::new())
        .collect()
        .await;

    let asked = broker.asked.lock();
    assert_eq!(
        asked[0].1,
        Some(CredUse::header("anthropic", "x-api-key", None))
    );
    assert!(
        !asked[0]
            .0
            .headers
            .iter()
            .any(|(_, v)| v.contains("oauth-2025-04-20"))
    );
}
