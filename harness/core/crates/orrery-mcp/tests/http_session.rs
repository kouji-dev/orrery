//! A server reached by `url`, end to end: streamable HTTP, the SSE fallback,
//! OAuth through the host, prompts, resources, and the tool-metadata cache.
//!
//! Each server is a `TcpListener` this test starts on loopback; the broker's
//! transport below refuses anything but `http://`, so nothing else is dialled.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use orrery_broker::{BrokerError, LocalBroker, NetResponse, NetStream, NetTransport};
use orrery_mcp::{
    HttpSpec, McpAuth, McpConnector, McpError, NetAccess, ServerSpec, Servers, ToolCache,
};
use orrery_policy::{Decision, PendingCall, PolicyBuilder, PolicyEngine};
use orrery_proto::{AgentScope, BranchId, Consent, Grant, Layer, Subject};
use orrery_tools::ToolBudget;
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

// ---------------------------------------------------------------- transport

#[derive(Debug)]
struct LoopbackHttp;

fn unsupported(url: &str, e: impl std::fmt::Display) -> BrokerError {
    BrokerError::Unsupported(format!("{url}: {e}"))
}

async fn open(
    method: &str,
    url: &str,
    headers: &BTreeMap<String, String>,
    body: &[u8],
) -> Result<TcpStream, BrokerError> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| BrokerError::Unsupported("loopback plaintext only".to_owned()))?;
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let mut request = format!("{method} /{path} HTTP/1.1\r\nhost: {authority}\r\n");
    for (key, value) in headers {
        request.push_str(&format!("{key}: {value}\r\n"));
    }
    request.push_str(&format!(
        "content-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    ));
    let mut stream = TcpStream::connect(authority)
        .await
        .map_err(|e| unsupported(url, e))?;
    stream
        .write_all(request.as_bytes())
        .await
        .map_err(|e| unsupported(url, e))?;
    stream
        .write_all(body)
        .await
        .map_err(|e| unsupported(url, e))?;
    Ok(stream)
}

fn head(raw: &str) -> (u16, BTreeMap<String, String>) {
    let status = raw
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let headers = raw
        .lines()
        .skip(1)
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_owned()))
        .collect();
    (status, headers)
}

async fn read_head(stream: &mut TcpStream) -> Vec<u8> {
    let mut seen = Vec::new();
    let mut byte = [0u8; 1];
    while stream.read_exact(&mut byte).await.is_ok() {
        seen.push(byte[0]);
        if seen.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    seen
}

#[async_trait]
impl NetTransport for LoopbackHttp {
    async fn send(
        &self,
        method: &str,
        url: &str,
        headers: &BTreeMap<String, String>,
        body: &[u8],
        _ceiling: u64,
    ) -> Result<NetResponse, BrokerError> {
        let mut stream = open(method, url, headers, body).await?;
        let mut raw = Vec::new();
        stream
            .read_to_end(&mut raw)
            .await
            .map_err(|e| unsupported(url, e))?;
        let text = String::from_utf8_lossy(&raw).into_owned();
        let (top, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
        let (status, headers) = head(top);
        Ok(NetResponse {
            status,
            headers,
            body: body.as_bytes().to_vec(),
            truncated: false,
        })
    }

    async fn stream(
        &self,
        method: &str,
        url: &str,
        headers: &BTreeMap<String, String>,
        body: &[u8],
    ) -> Result<NetStream, BrokerError> {
        let mut stream = open(method, url, headers, body).await?;
        let top = read_head(&mut stream).await;
        let (status, headers) = head(&String::from_utf8_lossy(&top));
        let body = futures_util::stream::unfold(stream, |mut s| async move {
            let mut buf = vec![0u8; 4096];
            match s.read(&mut buf).await {
                Ok(0) | Err(_) => None,
                Ok(n) => {
                    buf.truncate(n);
                    Some((Ok(buf), s))
                }
            }
        });
        Ok(NetStream {
            status,
            headers,
            body: Box::pin(body),
        })
    }
}

// ---------------------------------------------------------------- the grant

fn net() -> NetAccess {
    let resolved = PolicyBuilder::new(".")
        .layer_toml(
            "[permissions]\nallow = [\"net(127.0.0.1)\"]\n",
            "test.toml",
            Layer::Project,
            false,
        )
        .expect("the rules parse")
        .build()
        .expect("the rules compile");
    let engine = Arc::new(PolicyEngine::new(resolved));
    let broker =
        Arc::new(LocalBroker::new(engine.ledger().clone()).with_transport(Arc::new(LoopbackHttp)));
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

// ---------------------------------------------------------------- the server

struct Request {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

async fn read_request(socket: &mut TcpStream) -> Option<Request> {
    let top = read_head(socket).await;
    if top.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(&top).into_owned();
    let first = text.lines().next()?.to_owned();
    let mut words = first.split_whitespace();
    let method = words.next()?.to_owned();
    let path = words.next()?.to_owned();
    let (_, headers) = head(&text);
    let length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    socket.read_exact(&mut body).await.ok()?;
    Some(Request {
        method,
        path,
        headers,
        body,
    })
}

async fn respond(socket: &mut TcpStream, status: u16, extra: &str, content_type: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status} X\r\ncontent-type: {content_type}\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = socket.write_all(response.as_bytes()).await;
    let _ = socket.shutdown().await;
}

/// What the loopback server answers, the same for both transports.
fn answer(method: &str, params: &Value, version: &str) -> Value {
    match method {
        "initialize" => json!({
            "protocolVersion": version,
            "capabilities": { "tools": {}, "prompts": {}, "resources": {} },
            "serverInfo": { "name": "loop", "version": "1" },
        }),
        "tools/list" => {
            json!({ "tools": [{ "name": "echo", "inputSchema": { "type": "object" } }] })
        }
        "tools/call" => {
            json!({ "content": [{ "type": "text", "text": params["arguments"]["text"] }] })
        }
        "prompts/list" if params.get("cursor").is_none() => json!({
            "prompts": [{ "name": "review", "arguments": [{ "name": "pr", "required": true }] }],
            "nextCursor": "2",
        }),
        "prompts/list" => json!({ "prompts": [{ "name": "summarise" }] }),
        "prompts/get" => json!({
            "messages": [{ "role": "user", "content": { "type": "text", "text": format!("review {}", params["arguments"]["pr"].as_str().unwrap_or_default()) } }],
        }),
        "resources/list" => {
            json!({ "resources": [{ "uri": "file:///readme", "name": "readme", "mimeType": "text/plain" }] })
        }
        "resources/read" => json!({ "contents": [{ "uri": params["uri"], "text": "hello" }] }),
        _ => json!({}),
    }
}

type Seen = Arc<Mutex<Vec<(String, BTreeMap<String, String>)>>>;

/// Streamable HTTP. `bearer` set: every request must carry it, else 401.
async fn streamable(bearer: Option<&'static str>) -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    let seen: Seen = Arc::default();
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let log = log.clone();
            tokio::spawn(async move {
                let Some(req) = read_request(&mut socket).await else {
                    return;
                };
                let frame: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
                let method = frame["method"].as_str().unwrap_or("").to_owned();
                log.lock().push((method.clone(), req.headers.clone()));
                if let Some(want) = bearer {
                    if req.headers.get("authorization").map(String::as_str)
                        != Some(&format!("Bearer {want}"))
                    {
                        let challenge = "www-authenticate: Bearer resource_metadata=\"http://x/.well-known/oauth-protected-resource\"\r\n";
                        return respond(&mut socket, 401, challenge, "application/json", "{}")
                            .await;
                    }
                }
                if method != "initialize"
                    && req.headers.get("mcp-session-id").map(String::as_str) != Some("s1")
                {
                    return respond(&mut socket, 400, "", "application/json", "{}").await;
                }
                if frame.get("id").is_none() {
                    return respond(&mut socket, 202, "", "application/json", "").await;
                }
                let reply = json!({ "jsonrpc": "2.0", "id": frame["id"], "result": answer(&method, &frame["params"], "2025-06-18") });
                if method == "tools/list" {
                    // An event stream, with a notification before the answer.
                    let body = format!(
                        "event: message\ndata: {}\n\nevent: message\ndata: {reply}\n\n",
                        json!({ "jsonrpc": "2.0", "method": "notifications/message", "params": {} })
                    );
                    return respond(&mut socket, 200, "", "text/event-stream", &body).await;
                }
                let extra = if method == "initialize" {
                    "mcp-session-id: s1\r\n"
                } else {
                    ""
                };
                respond(
                    &mut socket,
                    200,
                    extra,
                    "application/json",
                    &reply.to_string(),
                )
                .await;
            });
        }
    });
    (url, seen)
}

/// The older HTTP+SSE transport: POST to the URL is refused, GET opens the
/// stream, and answers to `/messages` POSTs arrive on it.
async fn legacy_sse() -> String {
    legacy_sse_opening("event: endpoint\ndata: /messages?session=7\n\n".to_owned()).await
}

/// [`legacy_sse`], its stream opening with `first`.
async fn legacy_sse_opening(first: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/sse", listener.local_addr().unwrap());
    let stream_tx: Arc<Mutex<Option<mpsc::UnboundedSender<String>>>> = Arc::default();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let stream_tx = stream_tx.clone();
            let first = first.clone();
            tokio::spawn(async move {
                let Some(req) = read_request(&mut socket).await else {
                    return;
                };
                match (req.method.as_str(), req.path.as_str()) {
                    ("GET", "/sse") => {
                        let (tx, mut rx) = mpsc::unbounded_channel();
                        *stream_tx.lock() = Some(tx);
                        let _ = socket
                            .write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{first}").as_bytes())
                            .await;
                        while let Some(frame) = rx.recv().await {
                            let event = format!("event: message\ndata: {frame}\n\n");
                            if socket.write_all(event.as_bytes()).await.is_err() {
                                return;
                            }
                        }
                    }
                    ("POST", path) if path.starts_with("/messages") => {
                        let frame: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
                        if frame.get("id").is_some() {
                            let method = frame["method"].as_str().unwrap_or("");
                            let reply = json!({ "jsonrpc": "2.0", "id": frame["id"], "result": answer(method, &frame["params"], "2024-11-05") });
                            if let Some(tx) = stream_tx.lock().as_ref() {
                                let _ = tx.send(reply.to_string());
                            }
                        }
                        respond(&mut socket, 202, "", "text/plain", "").await;
                    }
                    _ => respond(&mut socket, 405, "", "text/plain", "").await,
                }
            });
        }
    });
    url
}

fn servers(url: &str) -> Servers {
    Servers::discover(vec![ServerSpec::http(
        "loop",
        HttpSpec::new(url),
        Layer::User,
    )])
    .with_net(net())
}

// ---------------------------------------------------------------- the tests

#[tokio::test]
async fn streamable_http_carries_tools_prompts_and_resources() {
    let (url, seen) = streamable(None).await;
    let mut spec = ServerSpec::http("loop", HttpSpec::new(&url), Layer::User);
    if let orrery_mcp::TransportSpec::Http(http) = &mut spec.transport {
        http.headers.insert("x-team".to_owned(), "core".to_owned());
    }
    let servers = Servers::discover(vec![spec]).with_net(net());

    let tools = McpConnector::tools(&servers, "loop")
        .await
        .expect("tools/list over an event stream");
    assert_eq!(tools[0].name, "echo");

    let echoed = McpConnector::call(
        &servers,
        "loop",
        "echo",
        json!({ "text": "hi" }),
        &tokio_util::sync::CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(echoed.text(), "hi");

    let prompts = servers.prompts("loop").await.unwrap();
    assert_eq!(
        prompts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["review", "summarise"],
        "every page is followed"
    );
    let filled = servers
        .prompt("loop", "review", json!({ "pr": "42" }))
        .await
        .unwrap();
    assert_eq!(filled["messages"][0]["content"]["text"], "review 42");

    let resources = servers.resources("loop").await.unwrap();
    assert_eq!(resources[0].mime_type.as_deref(), Some("text/plain"));
    let read = servers.read("loop", &resources[0].uri).await.unwrap();
    assert_eq!(read["contents"][0]["text"], "hello");

    let seen = seen.lock();
    assert_eq!(seen[0].0, "initialize");
    assert_eq!(seen[1].0, "notifications/initialized");
    assert!(
        seen.iter()
            .all(|(_, h)| h.get("x-team").map(String::as_str) == Some("core")),
        "headers on every request"
    );
    assert!(
        seen[1..]
            .iter()
            .all(|(_, h)| h.get("mcp-protocol-version").map(String::as_str) == Some("2025-06-18")),
        "the negotiated revision on every request after initialize"
    );
}

#[tokio::test]
async fn a_server_that_only_speaks_sse_is_reached_through_the_fallback() {
    let url = legacy_sse().await;
    let servers = servers(&url);
    let client = servers
        .connect("loop")
        .await
        .expect("POST refused, GET stream opened");
    assert_eq!(client.negotiated_version().as_deref(), Some("2024-11-05"));
    let tools = client.list_tools().await.unwrap();
    assert_eq!(tools[0].name, "echo");
    let echoed = client
        .call_tool("echo", json!({ "text": "over sse" }))
        .await
        .unwrap();
    assert_eq!(echoed.text(), "over sse");
}

/// A server signed in to and given a key, whose stream opens with `first`.
async fn signed_in_to(first: String) -> Servers {
    let mut spec = oauth_spec(&legacy_sse_opening(first).await);
    if let orrery_mcp::TransportSpec::Http(http) = &mut spec.transport {
        http.headers.insert("x-key".to_owned(), "k".to_owned());
    }
    Servers::discover(vec![spec])
        .with_net(net())
        .with_auth(Arc::new(HostTokens {
            held: Some("t"),
            renewed: None,
        }))
}

/// The token asked for is the server's, not one for the endpoint it names.
#[tokio::test]
async fn an_endpoint_on_the_same_origin_is_signed_in_to() {
    let servers = signed_in_to("event: endpoint\ndata: /messages?session=7\n\n".to_owned()).await;
    let client = servers.connect("loop").await.expect("connected");
    assert_eq!(client.list_tools().await.unwrap()[0].name, "echo");
}

#[tokio::test]
async fn an_endpoint_on_another_origin_is_sent_nothing() {
    let (other, seen) = streamable(None).await;
    let servers = signed_in_to(format!("event: endpoint\ndata: {other}?key=hidden\n\n")).await;
    let answer =
        tokio::time::timeout(std::time::Duration::from_secs(2), servers.connect("loop")).await;
    assert!(seen.lock().is_empty(), "{:?}", seen.lock());
    let err = answer
        .expect("refused at once")
        .expect_err("the server sends requests elsewhere")
        .to_string();
    assert!(err.contains(other.trim_end_matches("/mcp")), "{err}");
    assert!(!err.contains("hidden"), "{err}");
}

#[tokio::test]
async fn a_later_endpoint_on_another_origin_is_sent_nothing() {
    let (other, seen) = streamable(None).await;
    let servers = signed_in_to(format!(
        "event: endpoint\ndata: /messages?session=7\n\n\
         event: endpoint\ndata: {other}\n\n\
         event: message\ndata: {{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"ping\"}}\n\n"
    ))
    .await;
    // The first endpoint is good, so this may get as far as asking.
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), servers.connect("loop")).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(seen.lock().is_empty(), "{:?}", seen.lock());
}

#[tokio::test]
async fn without_a_grant_an_http_server_does_not_connect() {
    let (url, _) = streamable(None).await;
    let servers = Servers::discover(vec![ServerSpec::http(
        "loop",
        HttpSpec::new(url),
        Layer::User,
    )]);
    let err = servers
        .connect("loop")
        .await
        .expect_err("no network access was given");
    assert!(err.to_string().contains("mcp_servers.loop"), "{err}");
    assert_eq!(servers.started(), 0);
}

struct HostTokens {
    held: Option<&'static str>,
    renewed: Option<&'static str>,
}

#[async_trait]
impl McpAuth for HostTokens {
    async fn access_token(&self, _server: &str, url: &str) -> Option<String> {
        assert!(url.ends_with("/mcp") || url.ends_with("/sse"), "{url}");
        self.held.map(str::to_owned)
    }
    async fn refused(&self, _server: &str, url: &str, challenge: Option<&str>) -> Option<String> {
        assert!(url.ends_with("/mcp"), "{url}");
        assert!(challenge.is_some_and(|c| c.contains("resource_metadata")));
        self.renewed.map(str::to_owned)
    }
}

fn oauth_spec(url: &str) -> ServerSpec {
    let mut spec = ServerSpec::http("loop", HttpSpec::new(url), Layer::User);
    spec.oauth = true;
    spec
}

#[tokio::test]
async fn oauth_tokens_come_from_the_host_and_a_refused_one_is_renewed_once() {
    let (url, seen) = streamable(Some("fresh")).await;
    let servers = Servers::discover(vec![oauth_spec(&url)])
        .with_net(net())
        .with_auth(Arc::new(HostTokens {
            held: Some("stale"),
            renewed: Some("fresh"),
        }));
    McpConnector::connect(&servers, "loop")
        .await
        .expect("renewed after the 401");
    assert!(
        seen.lock()
            .iter()
            .any(|(_, h)| h.get("authorization").map(String::as_str) == Some("Bearer fresh"))
    );
}

#[tokio::test]
async fn no_token_means_a_login_and_the_message_says_how() {
    let (url, _) = streamable(Some("fresh")).await;
    let servers = Servers::discover(vec![oauth_spec(&url)])
        .with_net(net())
        .with_auth(Arc::new(HostTokens {
            held: None,
            renewed: None,
        }));
    let err = servers.connect("loop").await.expect_err("nobody signed in");
    assert!(matches!(err, McpError::Login { .. }), "{err}");
    assert!(err.to_string().contains("orrery mcp login loop"), "{err}");

    // With no token store at all, the same.
    let bare = Servers::discover(vec![oauth_spec(&url)]).with_net(net());
    assert!(matches!(
        bare.connect("loop").await,
        Err(McpError::Login { .. })
    ));
}

#[tokio::test]
async fn a_cached_server_lists_its_tools_without_a_handshake() {
    let (url, seen) = streamable(None).await;
    let dir = tempfile::tempdir().unwrap();

    let first = servers(&url).with_cache(ToolCache::new(dir.path()));
    first.list_and_keep("loop").await.unwrap();
    let asked = seen.lock().len();

    let second = servers(&url).with_cache(ToolCache::new(dir.path()));
    let tools = McpConnector::tools(&second, "loop").await.unwrap();
    assert_eq!(tools[0].name, "echo");
    assert_eq!(second.started(), 0, "answered from the cache");
    assert_eq!(seen.lock().len(), asked, "nothing was sent");
}
