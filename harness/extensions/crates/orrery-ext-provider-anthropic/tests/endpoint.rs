//! Decision 0109: `headers` and `query` reach every request, messages and model
//! list alike, against a loopback server. `$VAR` is read at build time, a
//! literal is kept, and the headers the provider signs itself are refused.

use std::sync::Arc;

use futures_util::StreamExt;
use orrery_ext_api::def::ProviderSettings;
use orrery_ext_provider_anthropic::AnthropicProvider;
use orrery_ext_provider_anthropic::auth::{CredStore, MemoryCredStore};
use orrery_proto::{Message, MessageRole};
use orrery_provider::{ModelRequest, Provider};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

/// The request head as sent (case kept), and the body length it announced.
async fn read_head(sock: &mut TcpStream) -> String {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        match sock.read(&mut byte).await {
            Ok(0) | Err(_) => break,
            Ok(_) => buf.push(byte[0]),
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

/// Answers one request with `reply` and hands back its head.
async fn server(reply: &'static str) -> (String, oneshot::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let (tx, rx) = oneshot::channel();
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.expect("accept");
        let head = read_head(&mut sock).await;
        let _ = sock.write_all(reply.as_bytes()).await;
        let _ = tx.send(head);
    });
    (format!("http://{addr}"), rx)
}

fn sse_reply() -> &'static str {
    // An empty turn: the stream ends at once, and the head is all we need.
    "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: 0\r\n\r\n"
}

fn models_reply() -> &'static str {
    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 11\r\n\r\n{\"data\":[]}"
}

async fn store() -> Arc<dyn CredStore> {
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    store.put("anthropic", "sk-key").await.expect("stored");
    store
}

async fn drain_turn(provider: &AnthropicProvider) {
    let req = ModelRequest::new(
        "claude-sonnet-4-5",
        Arc::from([Message::text(MessageRole::User, "hi")]),
        256,
    );
    let mut stream = provider.stream(req, CancellationToken::new());
    while stream.next().await.is_some() {}
}

#[tokio::test]
async fn headers_and_query_reach_the_messages_request() {
    let (base, seen) = server(sse_reply()).await;
    let path_value = std::env::var("PATH").expect("PATH is set");
    let settings = ProviderSettings::new()
        .with("base_url", format!("{base}/gateway"))
        .with("headers.x-team", "infra")
        .with("headers.Ocp-Apim-Subscription-Key", "$PATH")
        .with("query.api-version", "2025-01-01");
    let provider = AnthropicProvider::from_settings(store().await, &settings).expect("builds");
    drain_turn(&provider).await;

    let head = seen.await.expect("a request");
    let line = head.lines().next().expect("a request line");
    assert!(
        line.starts_with("POST /gateway/v1/messages?api-version=2025-01-01 "),
        "{line}"
    );
    // Header names go out lower-cased; the values keep their case.
    let lower = head.to_ascii_lowercase();
    assert!(lower.contains("x-team: infra"), "{head}");
    assert!(
        lower.contains(&format!(
            "ocp-apim-subscription-key: {}",
            path_value.to_ascii_lowercase()
        )),
        "the variable's value, not its name: {head}"
    );
    assert!(lower.contains("x-api-key: sk-key"), "{head}");
}

#[tokio::test]
async fn query_is_appended_after_the_models_own_query() {
    let (base, seen) = server(models_reply()).await;
    let settings = ProviderSettings::new()
        .with("base_url", base)
        .with("query.api-version", "2025-01-01");
    let provider = AnthropicProvider::from_settings(store().await, &settings).expect("builds");
    provider.models().await.expect("the list");

    let head = seen.await.expect("a request");
    let line = head.lines().next().expect("a request line");
    assert!(
        line.starts_with("GET /v1/models?limit=1000&api-version=2025-01-01 "),
        "{line}"
    );
}

#[tokio::test]
async fn headers_reach_the_model_list_too() {
    let (base, seen) = server(models_reply()).await;
    let settings = ProviderSettings::new()
        .with("base_url", base)
        .with("headers.x-team", "infra");
    let provider = AnthropicProvider::from_settings(store().await, &settings).expect("builds");
    provider.models().await.expect("the list");

    let head = seen.await.expect("a request");
    assert!(head.contains("x-team: infra"), "{head}");
}

#[test]
fn a_header_the_provider_signs_itself_is_refused_with_the_fix() {
    for name in ["x-api-key", "Authorization", "ANTHROPIC-VERSION"] {
        let settings = ProviderSettings::new().with(format!("headers.{name}"), "x");
        let err = AnthropicProvider::from_settings(Arc::new(MemoryCredStore::default()), &settings)
            .expect_err("refused")
            .to_string();
        assert!(err.contains(&format!("headers.{name}")), "{err}");
        assert!(err.contains("refused"), "{err}");
    }
}

#[test]
fn an_unset_variable_fails_at_build_naming_the_key() {
    let settings = ProviderSettings::new().with("headers.x-key", "$ORRERY_TEST_UNSET_0109");
    let err = AnthropicProvider::from_settings(Arc::new(MemoryCredStore::default()), &settings)
        .expect_err("refused")
        .to_string();
    assert!(err.contains("headers.x-key"), "{err}");
    assert!(err.contains("ORRERY_TEST_UNSET_0109"), "{err}");
}

#[test]
fn a_command_value_is_refused() {
    let settings = ProviderSettings::new().with("headers.x-key", "!op read secret");
    let err = AnthropicProvider::from_settings(Arc::new(MemoryCredStore::default()), &settings)
        .expect_err("refused")
        .to_string();
    assert!(
        err.contains("headers.x-key") && err.contains("command"),
        "{err}"
    );
}
