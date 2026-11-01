//! The provider end to end over `RecordedTransport`: what it sends, how a
//! failure is classified, how it lists models, and what it declares. No socket
//! is opened.

use std::path::Path;
use std::sync::Arc;

use futures_core::stream::BoxStream;
use futures_util::StreamExt;
use orrery_ext_api::def::{Endpoint, ProviderCtx, ProviderSettings};
use orrery_ext_provider_openai::transport::{
    ChatTransport, HttpEvent, HttpRequest, RecordedTransport,
};
use orrery_ext_provider_openai::{
    BASE_URL, ID, KEY_HELP, MANIFEST, OpenAiProvider, def, parse_models,
};
use orrery_openai_wire::auth::{CredStore, MemoryCredStore};
use orrery_proto::{Message, MessageRole};
use orrery_provider::{AuthState, ModelEvent, ModelRequest, Provider, ProviderError};
use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

/// Replays like `RecordedTransport`, and keeps every request it was handed.
struct Capture {
    inner: RecordedTransport,
    seen: Mutex<Vec<HttpRequest>>,
}

impl Capture {
    fn new(inner: RecordedTransport) -> Arc<Self> {
        Arc::new(Self {
            inner,
            seen: Mutex::new(Vec::new()),
        })
    }
}

impl ChatTransport for Capture {
    fn send(
        &self,
        req: HttpRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<HttpEvent, ProviderError>> {
        self.seen.lock().push(req.clone());
        self.inner.send(req, cancel)
    }
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .expect("fixture")
}

fn hi() -> ModelRequest {
    ModelRequest::new(
        "gpt-5",
        Arc::from([Message::text(MessageRole::User, "hi")]),
        256,
    )
}

async fn keyed() -> Arc<MemoryCredStore> {
    let store = Arc::new(MemoryCredStore::default());
    store.put("openai", "sk-test-not-a-key").await.expect("put");
    store
}

async fn outcome(provider: &OpenAiProvider) -> Vec<Result<ModelEvent, ProviderError>> {
    provider.auth().state().await.expect("state");
    provider
        .stream(hi(), CancellationToken::new())
        .collect()
        .await
}

#[tokio::test]
async fn it_posts_to_v1_responses_with_a_bearer_key() {
    let t = Capture::new(RecordedTransport::ok(fixture("text.sse")));
    let provider = OpenAiProvider::new(
        "https://api.openai.com/v1/",
        Arc::clone(&t) as Arc<dyn ChatTransport>,
        keyed().await,
    );
    let out = outcome(&provider).await;
    assert!(out.iter().all(Result::is_ok), "{out:?}");

    let seen = t.seen.lock();
    let req = seen.first().expect("one request");
    assert_eq!(req.url, "https://api.openai.com/v1/responses");
    // Named for the transport to sign with; the key itself is not here.
    assert_eq!(
        req.cred,
        Some(orrery_ext_api::CredUse::header(
            "openai",
            "authorization",
            Some("Bearer")
        ))
    );
    assert!(!format!("{req:?}").contains("sk-test-not-a-key"), "{req:?}");
    let body: serde_json::Value = serde_json::from_slice(&req.body).expect("json");
    assert_eq!(body["store"], false);
}

async fn failing(status: u16, headers: Vec<(String, String)>, body: &str) -> ProviderError {
    let provider = OpenAiProvider::new(
        BASE_URL,
        Arc::new(RecordedTransport::failing(
            status,
            headers,
            body.as_bytes().to_vec(),
        )),
        keyed().await,
    );
    match outcome(&provider).await.pop() {
        Some(Err(e)) => e,
        other => panic!("{status}: {other:?}"),
    }
}

#[tokio::test]
async fn http_failures_are_classified() {
    let e = failing(
        401,
        vec![],
        r#"{"error":{"message":"Incorrect API key provided","type":"invalid_request_error","code":"invalid_api_key"}}"#,
    )
    .await;
    assert!(
        matches!(&e, ProviderError::Auth(m) if m.contains("/providers openai")),
        "{e:?}"
    );

    let e = failing(
        429,
        vec![("retry-after".to_owned(), "3".to_owned())],
        r#"{"error":{"message":"Rate limit reached","type":"requests","code":"rate_limit_exceeded"}}"#,
    )
    .await;
    assert_eq!(
        e,
        ProviderError::RateLimited {
            retry_after_ms: Some(3_000)
        }
    );

    // A 429 that waiting cannot fix is not a rate limit.
    let e = failing(
        429,
        vec![],
        r#"{"error":{"message":"You exceeded your current quota","type":"insufficient_quota","code":"insufficient_quota"}}"#,
    )
    .await;
    assert!(
        matches!(&e, ProviderError::BadRequest(_)) && !e.is_retryable(),
        "{e:?}"
    );

    let e = failing(503, vec![], "upstream unavailable").await;
    assert_eq!(e, ProviderError::ServerError { status: 503 });

    let e = failing(
        400,
        vec![],
        r#"{"error":{"message":"Your input exceeds the context window of this model.","type":"invalid_request_error","code":"context_length_exceeded"}}"#,
    )
    .await;
    assert!(matches!(e, ProviderError::ContextTooLong { .. }), "{e:?}");

    let e = failing(
        404,
        vec![],
        r#"{"error":{"message":"The model `gpt-9` does not exist","type":"invalid_request_error","code":"model_not_found"}}"#,
    )
    .await;
    assert!(matches!(e, ProviderError::NoSuchModel(_)), "{e:?}");
}

#[tokio::test]
async fn a_stream_cut_off_before_the_end_is_a_retryable_connection_error() {
    let provider = OpenAiProvider::new(
        BASE_URL,
        Arc::new(RecordedTransport::ok(fixture("cut-off.sse"))),
        keyed().await,
    );
    let out = outcome(&provider).await;
    assert!(
        matches!(out.last(), Some(Err(ProviderError::Connection(_)))),
        "{out:?}"
    );
}

#[tokio::test]
async fn no_key_needs_the_providers_page_not_a_401() {
    let provider = OpenAiProvider::new(
        BASE_URL,
        Arc::new(RecordedTransport::ok(Vec::new())),
        Arc::new(MemoryCredStore::default()),
    );
    match provider.auth().state().await.expect("state") {
        AuthState::NeedsLogin { reason } => {
            assert!(reason.contains("/providers openai"), "{reason}");
            assert!(reason.contains("OPENAI_API_KEY"), "{reason}");
            assert!(!reason.contains("auth login"), "{reason}");
        }
        other => panic!("{other:?}"),
    }
    let with_key = OpenAiProvider::new(
        BASE_URL,
        Arc::new(RecordedTransport::ok(Vec::new())),
        keyed().await,
    );
    assert!(matches!(
        with_key.auth().state().await.expect("state"),
        AuthState::Ready { .. }
    ));
}

#[tokio::test]
async fn models_are_listed_from_v1_models_without_the_non_chat_ones() {
    let body = r#"{"object":"list","data":[
        {"id":"gpt-5","object":"model"},
        {"id":"text-embedding-3-small","object":"model"},
        {"id":"gpt-4o-mini-tts","object":"model"},
        {"id":"o4-mini","object":"model"},
        {"id":"whisper-1","object":"model"},
        {"id":"gpt-4.1","object":"model"}]}"#;
    let t = Capture::new(RecordedTransport::ok(body.as_bytes().to_vec()));
    let provider = OpenAiProvider::new(
        BASE_URL,
        Arc::clone(&t) as Arc<dyn ChatTransport>,
        keyed().await,
    );
    let ids: Vec<String> = provider
        .models()
        .await
        .expect("lists")
        .expect("some")
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids, ["gpt-4.1", "gpt-5", "o4-mini"]);
    assert_eq!(t.seen.lock()[0].url, "https://api.openai.com/v1/models");
    assert!(parse_models("not json").is_err());
}

#[test]
fn the_def_declares_its_own_setup() {
    let d = def();
    assert_eq!(d.id, ID);
    assert_eq!(d.label, "OpenAI");
    assert_eq!(d.grant, "openai");
    assert_eq!(d.endpoint, Endpoint::Fixed(BASE_URL.to_owned()));
    assert_eq!(d.key_help.as_deref(), Some(KEY_HELP));
    assert!(d.auth.is_some(), "the key is required, so there is a login");
    assert_eq!(
        d.vars.iter().map(|v| v.name).collect::<Vec<_>>(),
        ["OPENAI_API_KEY"]
    );
    let reasoning = d
        .settings
        .iter()
        .find(|s| s.key == "reasoning")
        .expect("reasoning is offered");
    assert_eq!(reasoning.choices, ["off", "low", "medium", "high"]);
}

#[test]
fn reasoning_is_the_effort_and_wins_over_its_older_name() {
    use orrery_ext_provider_openai::effort_of;
    use orrery_ext_provider_openai::request::Effort;
    assert_eq!(effort_of(&ProviderSettings::new()).unwrap(), None);
    assert_eq!(
        effort_of(&ProviderSettings::new().with("reasoning", "high")).unwrap(),
        Some(Effort::High)
    );
    assert_eq!(
        effort_of(&ProviderSettings::new().with("reasoning", "off")).unwrap(),
        Some(Effort::None)
    );
    assert_eq!(
        effort_of(&ProviderSettings::new().with("effort", "low")).unwrap(),
        Some(Effort::Low)
    );
    assert_eq!(
        effort_of(
            &ProviderSettings::new()
                .with("effort", "low")
                .with("reasoning", "medium")
        )
        .unwrap(),
        Some(Effort::Medium)
    );
}

#[tokio::test]
async fn a_bad_effort_fails_the_build_with_its_fix() {
    let ctx = ProviderCtx::new(Arc::new(MemoryCredStore::default()) as Arc<dyn CredStore>);
    let settings = ProviderSettings::new().with("effort", "max");
    let Err(err) = (def().build)(&settings, &ctx) else {
        panic!("`effort = max` built");
    };
    assert!(err.to_string().contains("none, low, medium, high"), "{err}");
    let ok = ProviderSettings::new().with("effort", "low");
    assert_eq!((def().build)(&ok, &ctx).expect("builds").id(), ID);
}

#[test]
fn the_manifest_asks_for_one_host_and_one_grant() {
    assert!(MANIFEST.contains(r#"providers = ["openai"]"#), "{MANIFEST}");
    assert!(
        MANIFEST.contains(r#"net = ["https://api.openai.com/**"]"#),
        "{MANIFEST}"
    );
    assert!(
        MANIFEST.contains(r#"creds = [{ name = "openai", domains = ["api.openai.com"] }]"#),
        "{MANIFEST}"
    );
}
