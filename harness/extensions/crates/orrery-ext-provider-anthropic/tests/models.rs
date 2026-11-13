//! `GET /v1/models`, against a loopback server: nothing leaves the machine.

use std::sync::Arc;

use orrery_ext_provider_anthropic::auth::{CredStore, MemoryCredStore};
use orrery_ext_provider_anthropic::{AnthropicProvider, parse_models};
use orrery_provider::{ModelInfo, Provider};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const BODY: &str = r#"{"data":[
    {"type":"model","id":"claude-sonnet-4-5","display_name":"Claude Sonnet 4.5"},
    {"type":"model","id":"claude-haiku-4-5","display_name":"Claude Haiku 4.5"}
],"has_more":false}"#;

/// Answers one request with `BODY`, and hands back the request head.
async fn server() -> (String, tokio::sync::oneshot::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.expect("accept");
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            match sock.read(&mut byte).await {
                Ok(0) | Err(_) => return,
                Ok(_) => head.push(byte[0]),
            }
        }
        let reply = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{BODY}",
            BODY.len()
        );
        let _ = sock.write_all(reply.as_bytes()).await;
        let _ = tx.send(String::from_utf8_lossy(&head).into_owned());
    });
    (format!("http://{addr}"), rx)
}

#[tokio::test]
async fn the_list_is_read_with_the_key_and_keeps_display_names() {
    let (base_url, head) = server().await;
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    store.put("anthropic", "sk-test").await.expect("a key");
    let models = AnthropicProvider::new(store)
        .with_base_url(base_url)
        .models()
        .await
        .expect("a list")
        .expect("this provider can list");
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].id, "claude-sonnet-4-5");
    assert_eq!(models[0].label.as_deref(), Some("Claude Sonnet 4.5"));

    let head = head.await.expect("the request head").to_ascii_lowercase();
    assert!(head.starts_with("get /v1/models"), "{head}");
    assert!(head.contains("x-api-key: sk-test"), "{head}");
}

#[test]
fn a_model_without_a_display_name_is_still_listed() {
    assert_eq!(
        parse_models(r#"{"data":[{"id":"m"}]}"#).expect("parsed"),
        [ModelInfo::new("m")]
    );
}

/// Decision 0070: the listing's `max_input_tokens` is the model's live window.
#[test]
fn max_input_tokens_is_the_models_window() {
    let models = parse_models(
        r#"{"data":[{"id":"claude-haiku-5-5","max_input_tokens":1000000},{"id":"m","max_input_tokens":0}]}"#,
    )
    .expect("parsed");
    assert_eq!(models[0].context_window, Some(1_000_000));
    assert_eq!(models[1].context_window, None, "zero is not a window");
}

/// The listing's `max_tokens` is the model's output limit; absent or zero is unknown.
#[test]
fn max_tokens_is_the_models_output_limit() {
    let models = parse_models(
        r#"{"data":[{"id":"a","max_tokens":64000},{"id":"b","max_tokens":0},{"id":"c"}]}"#,
    )
    .expect("parsed");
    assert_eq!(models[0].max_output, Some(64_000));
    assert_eq!(models[1].max_output, None);
    assert_eq!(models[2].max_output, None);
}

/// A model with a 200K and a 1M version (Sonnet 4.5: 1M only behind a beta
/// this provider never sends) stays at the window its requests get, whatever
/// the listing says it can reach; a model the sheet does not list keeps the
/// listing's.
#[test]
fn a_listing_never_raises_a_window_above_what_requests_get() {
    let models = parse_models(
        r#"{"data":[{"id":"claude-sonnet-4-5","max_input_tokens":1000000},{"id":"claude-sonnet-4-5-20250929","max_input_tokens":1000000},{"id":"claude-next","max_input_tokens":2000000}]}"#,
    )
    .expect("parsed");
    assert_eq!(models[0].context_window, Some(200_000));
    assert_eq!(
        models[1].context_window,
        Some(200_000),
        "a dated snapshot too"
    );
    assert_eq!(models[2].context_window, Some(2_000_000));
}
