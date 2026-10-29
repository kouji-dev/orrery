//! Which header signs a request, against a loopback server: an API key is
//! `x-api-key`; an auth token and an OAuth token are `Authorization: Bearer`,
//! the OAuth one with its beta. Nothing borrows another client's identity.

use std::path::Path;
use std::sync::Arc;

use futures_util::StreamExt;
use orrery_ext_api::def::ProviderSettings;
use orrery_ext_provider_anthropic::AnthropicProvider;
use orrery_ext_provider_anthropic::auth::{CredStore, MemoryCredStore, Pinned};
use orrery_ext_provider_anthropic::request::Options;
use orrery_oauth::{OAuthShape, TokenRecord};
use orrery_proto::{Message, MessageRole};
use orrery_provider::{ModelEvent, ModelRequest, Provider, ProviderError, ToolDescriptor};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

/// One request: its head, lower-cased, and its body.
type Seen = (String, String);

async fn read_request(sock: &mut TcpStream) -> Seen {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = sock.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        let text = String::from_utf8_lossy(&buf).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let len = head
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse::<usize>().ok())?
                })
                .unwrap_or(0);
            if body.len() >= len {
                return (head.to_ascii_lowercase(), body.to_owned());
            }
        }
    }
    (
        String::from_utf8_lossy(&buf).to_ascii_lowercase(),
        String::new(),
    )
}

/// Answers one `POST /v1/messages` with a recorded text turn.
async fn messages_server() -> (String, oneshot::Receiver<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let sse = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/text-turn.sse"),
    )
    .expect("fixture");
    let (tx, rx) = oneshot::channel();
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.expect("accept");
        let seen = read_request(&mut sock).await;
        let reply = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\n\r\n{sse}",
            sse.len()
        );
        let _ = sock.write_all(reply.as_bytes()).await;
        let _ = tx.send(seen);
    });
    (format!("http://{addr}"), rx)
}

/// A token endpoint answering every request with a fresh token.
async fn token_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let (_, body) = read_request(&mut sock).await;
            assert!(body.contains("\"grant_type\":\"refresh_token\""), "{body}");
            let json = r#"{"access_token":"at-renewed","expires_in":3600}"#;
            let _ = sock
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{json}",
                        json.len()
                    )
                    .as_bytes(),
                )
                .await;
        }
    });
    format!("http://{addr}/v1/oauth/token")
}

fn request(tools: bool) -> ModelRequest {
    let mut req = ModelRequest::new(
        "claude-sonnet-4-5",
        Arc::from([Message::text(MessageRole::User, "hello")]),
        1_024,
    );
    req.system = Some(Arc::from("Be brief."));
    if tools {
        req.tools = Arc::from([ToolDescriptor {
            name: "builtin.read".to_owned(),
            description: "Read a file".to_owned(),
            input_schema: serde_json::json!({ "type": "object" }),
            atomic: false,
        }]);
    }
    req
}

async fn run(provider: &AnthropicProvider, tools: bool) -> Result<Vec<ModelEvent>, ProviderError> {
    let mut stream = provider.stream(request(tools), CancellationToken::new());
    let mut out = Vec::new();
    while let Some(ev) = stream.next().await {
        out.push(ev?);
    }
    Ok(out)
}

fn now_ms() -> u64 {
    u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after 1970")
            .as_millis(),
    )
    .expect("fits")
}

async fn store_with(pairs: &[(&str, String)]) -> Arc<dyn CredStore> {
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    for (k, v) in pairs {
        store.put(k, v).await.expect("stored");
    }
    store
}

fn oauth_record(access: &str, expires_ms: u64) -> String {
    TokenRecord {
        access: access.to_owned(),
        refresh: Some("rt".to_owned()),
        expires_ms,
        issuer: None,
    }
    .to_json()
    .expect("json")
}

/// What no request may carry: another client's identity.
fn assert_own_identity((head, body): &Seen) {
    assert!(!head.contains("claude-cli"), "{head}");
    assert!(!head.contains("claude-code"), "{head}");
    let body: serde_json::Value = serde_json::from_str(body).expect("a JSON body");
    assert_eq!(
        body["system"], "Be brief.",
        "the system prompt is the caller's, unchanged"
    );
    assert!(!body.to_string().contains("Claude Code"));
}

#[tokio::test]
async fn an_api_key_is_x_api_key_and_nothing_else() {
    let (base, seen) = messages_server().await;
    let store = store_with(&[("anthropic", "sk-key".into())]).await;
    let provider = AnthropicProvider::new(store).with_base_url(base);
    run(&provider, false).await.expect("the turn streamed");
    let seen = seen.await.expect("a request");
    assert!(seen.0.contains("x-api-key: sk-key"), "{}", seen.0);
    assert!(!seen.0.contains("authorization:"), "{}", seen.0);
    assert!(!seen.0.contains("anthropic-beta"), "{}", seen.0);
    assert_own_identity(&seen);
}

#[tokio::test]
async fn an_auth_token_is_bearer_without_the_oauth_beta() {
    let (base, seen) = messages_server().await;
    let store = store_with(&[("anthropic.token", "tok-1".into())]).await;
    let provider = AnthropicProvider::new(store).with_base_url(base);
    run(&provider, false).await.expect("the turn streamed");
    let seen = seen.await.expect("a request");
    assert!(seen.0.contains("authorization: bearer tok-1"), "{}", seen.0);
    assert!(!seen.0.contains("x-api-key"), "{}", seen.0);
    assert!(!seen.0.contains("oauth-2025-04-20"), "{}", seen.0);
}

#[tokio::test]
async fn an_oauth_token_is_bearer_with_its_beta_and_no_api_key() {
    let (base, seen) = messages_server().await;
    let store = store_with(&[
        ("anthropic", "sk-also-here".into()),
        (
            "anthropic.oauth",
            oauth_record("at-1", now_ms() + 3_600_000),
        ),
    ])
    .await;
    // `auth = "oauth"` pins it even with a key beside it.
    let settings = ProviderSettings::new()
        .with("auth", "oauth")
        .with("base_url", base);
    let provider = AnthropicProvider::from_settings(store, &settings).expect("builds");
    run(&provider, false).await.expect("the turn streamed");
    let seen = seen.await.expect("a request");
    assert!(seen.0.contains("authorization: bearer at-1"), "{}", seen.0);
    assert!(
        seen.0.contains("anthropic-beta: oauth-2025-04-20"),
        "{}",
        seen.0
    );
    assert!(!seen.0.contains("x-api-key"), "{}", seen.0);
    assert_own_identity(&seen);
}

#[tokio::test]
async fn an_expiring_oauth_token_is_renewed_before_it_signs() {
    let (base, seen) = messages_server().await;
    let token_url = token_server().await;
    let store = store_with(&[("anthropic.oauth", oauth_record("at-old", now_ms() + 60_000))]).await;
    let settings = ProviderSettings::new().with("oauth_client_id", "my-own-client");
    let shape = OAuthShape {
        token_url,
        ..orrery_ext_provider_anthropic::oauth::shape()
    };
    let oauth = orrery_ext_provider_anthropic::oauth::auth_with_shape(
        "anthropic",
        Arc::clone(&store),
        &settings,
        shape,
    )
    .expect("an oauth half");
    let provider = AnthropicProvider::assemble(
        Arc::clone(&store),
        Arc::new(oauth),
        None,
        Options::from_settings(&ProviderSettings::new().with("thinking", "low")).expect("valid"),
    )
    .with_base_url(base);
    run(&provider, true).await.expect("the turn streamed");
    let seen = seen.await.expect("a request");
    assert!(
        seen.0.contains("authorization: bearer at-renewed"),
        "{}",
        seen.0
    );
    assert!(
        seen.0.contains(
            "anthropic-beta: oauth-2025-04-20,interleaved-thinking-2025-05-14,fine-grained-tool-streaming-2025-05-14"
        ),
        "{}",
        seen.0
    );
    let stored = store.get("anthropic.oauth").await.unwrap().expect("kept");
    assert!(stored.contains("at-renewed"), "the renewed token is stored");
}

#[tokio::test]
async fn nothing_to_sign_with_says_where_to_set_it_up() {
    let store = store_with(&[]).await;
    let provider = AnthropicProvider::new(store).with_base_url("http://127.0.0.1:9");
    let err = run(&provider, false)
        .await
        .expect_err("no credential")
        .to_string();
    assert!(err.contains("/providers anthropic"), "{err}");
    assert!(!err.contains("orrery auth login"), "{err}");

    let pinned = Pinned::from_settings(&ProviderSettings::new().with("auth", "password"))
        .expect_err("not a method")
        .to_string();
    assert!(
        pinned.contains("\"oauth\"") && pinned.contains("[providers.anthropic]"),
        "{pinned}"
    );
}
