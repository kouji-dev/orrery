//! `GET /models`: what a picker lists, with no socket opened.

use std::sync::{Arc, Mutex};

use futures_core::stream::BoxStream;
use orrery_ext_api::{CredStore, MemoryCredStore};
use orrery_openai_wire::transport::{ChatTransport, HttpEvent, HttpRequest, RecordedTransport};
use orrery_openai_wire::{OpenAiCompatProvider, parse_models};
use orrery_provider::{ModelInfo, Provider, ProviderError};
use tokio_util::sync::CancellationToken;

const OLLAMA: &str = r#"{"object":"list","data":[
    {"id":"qwen3:4b","object":"model","created":1,"owned_by":"library"},
    {"id":"llama3.2:1b","object":"model","created":2,"owned_by":"library"}
]}"#;

fn provider(transport: Arc<dyn ChatTransport>) -> OpenAiCompatProvider {
    OpenAiCompatProvider::new(
        "http://localhost:11434/v1/",
        transport,
        Arc::new(MemoryCredStore::default()) as Arc<dyn CredStore>,
    )
}

/// Records what it was asked, and replays a body.
struct Seen {
    inner: RecordedTransport,
    asked: Mutex<Vec<(&'static str, String)>>,
}

impl ChatTransport for Seen {
    fn send(
        &self,
        req: HttpRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<HttpEvent, ProviderError>> {
        self.asked.lock().unwrap().push(("POST", req.url.clone()));
        self.inner.send(req, cancel)
    }

    fn get(
        &self,
        req: HttpRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<HttpEvent, ProviderError>> {
        self.asked.lock().unwrap().push(("GET", req.url.clone()));
        self.inner.send(req, cancel)
    }
}

#[tokio::test]
async fn the_list_is_a_get_of_models_sorted_by_id() {
    let seen = Arc::new(Seen {
        inner: RecordedTransport::ok(OLLAMA).with_chunk_size(5),
        asked: Mutex::new(Vec::new()),
    });
    let models = provider(seen.clone())
        .models()
        .await
        .expect("a list")
        .expect("this provider can list");
    assert_eq!(
        models,
        [ModelInfo::new("llama3.2:1b"), ModelInfo::new("qwen3:4b")]
    );
    assert_eq!(
        *seen.asked.lock().unwrap(),
        [("GET", "http://localhost:11434/v1/models".to_owned())],
        "one GET, the trailing slash trimmed, never a POST"
    );
}

#[tokio::test]
async fn a_failing_server_is_classified_not_swallowed() {
    let err = provider(Arc::new(RecordedTransport::failing(
        401,
        Vec::new(),
        r#"{"error":{"message":"bad key","type":"invalid_request_error"}}"#,
    )))
    .models()
    .await
    .expect_err("a 401 is an error");
    assert!(matches!(err, ProviderError::Auth(_)), "{err:?}");
}

#[tokio::test]
async fn a_prefix_narrows_the_list() {
    let models = provider(Arc::new(RecordedTransport::ok(OLLAMA)))
        .serving("qwen")
        .models()
        .await
        .expect("a list")
        .expect("this provider can list");
    assert_eq!(models, [ModelInfo::new("qwen3:4b")]);
}

#[test]
fn gemini_ids_lose_their_models_prefix() {
    let models = parse_models(r#"{"data":[{"id":"models/gemini-2.5-flash"}]}"#).expect("parsed");
    assert_eq!(models, [ModelInfo::new("gemini-2.5-flash")]);
}

#[test]
fn a_body_of_the_wrong_shape_says_so() {
    let err = parse_models(r#"{"models":[]}"#).expect_err("not the shape");
    assert!(err.to_string().contains("`data`"), "{err}");
}

/// Records the one GET it is asked for.
struct Headers {
    seen: Mutex<Option<HttpRequest>>,
}

impl ChatTransport for Headers {
    fn send(
        &self,
        req: HttpRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<HttpEvent, ProviderError>> {
        *self.seen.lock().unwrap() = Some(req.clone());
        RecordedTransport::ok(OLLAMA).send(req, cancel)
    }
}

/// Listing happens outside any turn: a held key names its grant for the
/// transport to sign with, or a hosted endpoint is asked unsigned. The value
/// itself never reaches the request the provider builds.
#[tokio::test]
async fn the_list_is_signed_with_the_stored_key() {
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    store.put("openai-compat", "sk-listed").await.unwrap();
    let seen = Arc::new(Headers {
        seen: Mutex::new(None),
    });
    OpenAiCompatProvider::new("http://h/v1", seen.clone(), store)
        .models()
        .await
        .expect("a list");
    let req = seen.seen.lock().unwrap().clone().expect("asked");
    assert_eq!(
        req.cred,
        Some(orrery_ext_api::CredUse::header(
            "openai-compat",
            "authorization",
            Some("Bearer")
        ))
    );
    assert!(
        !format!("{req:?}").contains("sk-listed"),
        "the key reached the request: {req:?}"
    );
}

/// Gemini says a bad key with a 400. It is still a refused key.
#[test]
fn a_400_about_the_api_key_is_an_auth_failure() {
    let err = orrery_openai_wire::classify(
        400,
        None,
        r#"{"error":{"code":400,"message":"Please pass a valid API key","status":"INVALID_ARGUMENT"}}"#,
    );
    assert!(matches!(err, ProviderError::Auth(_)), "{err:?}");
}
