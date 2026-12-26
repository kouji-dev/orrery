//! A server reached by `url`: streamable HTTP, and the older SSE transport.
//!
//! # Streamable HTTP first, SSE when the server only speaks that
//!
//! Every request is a POST of one JSON-RPC frame; the server answers with a
//! JSON body or an event stream carrying the answer (and any notifications
//! before it). A server that refuses the first `initialize` POST with 400, 404
//! or 405 is the older HTTP+SSE kind (protocol 2024-11-05): a GET opens an
//! event stream whose first `endpoint` event says where to POST, and every
//! answer arrives on that stream. That fallback is the spec's own
//! backwards-compatibility rule, so no config key picks the transport.
//!
//! # Brokered, every request
//!
//! Each request goes through the broker's `net` under a fresh capability
//! token from [`NetGrant`] for the URL's host, so a `net(domain: ...)` rule
//! decides whether a remote server is reachable at all. Headers from
//! `[mcp_servers.<name>] headers` go on every request; an OAuth bearer comes
//! from the host's [`McpAuth`] per request and is never stored here.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::Duration;

use futures_util::StreamExt as _;
use orrery_broker::{Broker, LocalBroker, NetRequest, NetResponse};
use orrery_jsonrpc::{Handler, RpcError};
use orrery_policy::CapabilityToken;
use orrery_tools::ToolBudget;
use parking_lot::Mutex;
use serde_json::Value;
use tokio::sync::oneshot;

use crate::client::INITIALIZE;
use crate::error::McpError;
use crate::oauth::McpAuth;
use crate::transport::HttpSpec;

/// How long the SSE transport waits for the server's `endpoint` event.
pub const ENDPOINT_WAIT: Duration = Duration::from_secs(30);

/// Mints the per-request `net` token for a host. The harness answers it from
/// the policy engine under the server's own grant.
pub trait NetGrant: Send + Sync {
    /// A token for one request to `host`, or why there is none.
    ///
    /// # Errors
    ///
    /// The policy's refusal, in words a person can act on.
    fn token(&self, host: &str) -> Result<CapabilityToken, String>;
}

impl<F> NetGrant for F
where
    F: Fn(&str) -> Result<CapabilityToken, String> + Send + Sync,
{
    fn token(&self, host: &str) -> Result<CapabilityToken, String> {
        self(host)
    }
}

/// What a server reached by `url` goes through: the broker, the grant that
/// mints its tokens, and the ceiling on each answer.
#[derive(Clone)]
pub struct NetAccess {
    /// The broker. Concrete, because the SSE transport needs its streaming
    /// `net_stream`.
    pub broker: Arc<LocalBroker>,
    /// Mints one token per request.
    pub grant: Arc<dyn NetGrant>,
    /// Time and size ceiling on each request.
    pub budget: ToolBudget,
}

impl std::fmt::Debug for NetAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NetAccess")
            .field("budget", &self.budget)
            .finish_non_exhaustive()
    }
}

/// The host part of a URL, as a `net(domain: ...)` rule matches it.
#[must_use]
pub fn host_of(url: &str) -> String {
    NetRequest::get(url.to_owned()).host()
}

impl NetAccess {
    fn token(&self, server: &str, url: &str) -> Result<CapabilityToken, McpError> {
        let host = host_of(url);
        self.grant.token(&host).map_err(|why| {
            McpError::transport(server, format!("no network grant for `{host}`: {why}"))
        })
    }

    /// One brokered request, answered whole.
    ///
    /// # Errors
    ///
    /// [`McpError::Transport`] when there is no grant or the broker refuses.
    pub async fn request(
        &self,
        server: &str,
        method: &str,
        url: &str,
        headers: BTreeMap<String, String>,
        body: Vec<u8>,
    ) -> Result<NetResponse, McpError> {
        let token = self.token(server, url)?;
        self.broker
            .net(
                token,
                NetRequest::Plain {
                    method: method.to_owned(),
                    url: url.to_owned(),
                    headers,
                    body,
                },
                &self.budget,
            )
            .await
            .map_err(|e| McpError::transport(server, e.to_string()))
    }
}

/// A header's value, case-insensitively.
pub(crate) fn header<'a>(headers: &'a BTreeMap<String, String>, name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// One server-sent event.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SseEvent {
    /// `event:`, `message` when absent.
    pub event: String,
    /// Every `data:` line, joined by `\n`.
    pub data: String,
}

/// Cut complete events off the front of `buffer`, leaving a partial one.
pub fn drain_events(buffer: &mut String) -> Vec<SseEvent> {
    let mut out = Vec::new();
    loop {
        let normalised = buffer.replace("\r\n", "\n");
        let Some(end) = normalised.find("\n\n") else {
            *buffer = normalised;
            return out;
        };
        let block = normalised[..end].to_owned();
        *buffer = normalised[end + 2..].to_owned();
        let mut event = SseEvent {
            event: "message".to_owned(),
            data: String::new(),
        };
        let mut lines = Vec::new();
        for line in block.lines() {
            if let Some(v) = line.strip_prefix("event:") {
                event.event = v.trim().to_owned();
            } else if let Some(v) = line.strip_prefix("data:") {
                lines.push(v.strip_prefix(' ').unwrap_or(v).to_owned());
            }
        }
        event.data = lines.join("\n");
        if !event.data.is_empty() {
            out.push(event);
        }
    }
}

/// Every JSON-RPC frame in an answer, whichever of the two shapes it is.
pub(crate) fn frames_of(response: &NetResponse) -> Vec<Value> {
    let text = String::from_utf8_lossy(&response.body).into_owned();
    if header(&response.headers, "content-type").is_some_and(|c| c.contains("text/event-stream")) {
        let mut buffer = text;
        buffer.push_str("\n\n");
        return drain_events(&mut buffer)
            .into_iter()
            .filter_map(|e| serde_json::from_str(&e.data).ok())
            .collect();
    }
    match serde_json::from_str::<Value>(text.trim()) {
        Ok(Value::Array(batch)) => batch,
        Ok(one) => vec![one],
        Err(_) => Vec::new(),
    }
}

/// A frame's `result`, or its `error` as an [`RpcError`].
pub(crate) fn answer_of(frame: &Value) -> Result<Value, RpcError> {
    if let Some(error) = frame.get("error") {
        return Err(RpcError::Rpc {
            code: error.get("code").and_then(Value::as_i64).unwrap_or(-32603),
            message: error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("error")
                .to_owned(),
            data: error.get("data").cloned(),
        });
    }
    Ok(frame.get("result").cloned().unwrap_or(Value::Null))
}

/// The SSE transport's `endpoint`, made absolute against the stream's URL.
///
/// # Errors
///
/// When it is not on the stream's own origin: every request sent there would
/// carry the bearer and the `headers` meant for this server. The MCP SDKs
/// refuse the same.
pub fn resolve_endpoint(base: &str, endpoint: &str) -> Result<String, String> {
    let unusable = |e: url::ParseError| format!("its `endpoint` event is not a URL: {e}");
    let base = url::Url::parse(base).map_err(unusable)?;
    let to = base.join(endpoint).map_err(unusable)?;
    if to.origin() != base.origin() {
        return Err(format!(
            "it asked for requests to go to `{}` instead of `{}`; they carry your credentials, \
             so they are not sent to another address",
            to.origin().ascii_serialization(),
            base.origin().ascii_serialization()
        ));
    }
    Ok(to.into())
}

type Pending = Arc<Mutex<HashMap<i64, oneshot::Sender<Value>>>>;

/// The open event stream of the SSE transport.
struct SseLink {
    endpoint: String,
    pending: Pending,
    alive: Arc<AtomicBool>,
    /// Stops the reader when the session goes.
    stop: tokio_util::sync::CancellationToken,
}

impl Drop for SseLink {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

/// One connection to a server reached by `url`.
pub struct HttpSession {
    server: String,
    spec: HttpSpec,
    net: NetAccess,
    oauth: bool,
    auth: Option<Arc<dyn McpAuth>>,
    handler: Arc<dyn Handler>,
    session_id: Mutex<Option<String>>,
    protocol: Mutex<Option<String>>,
    next_id: AtomicI64,
    sse: Mutex<Option<Arc<SseLink>>>,
    closed: AtomicBool,
}

/// The most one SSE event may hold before the stream is given up on.
const SSE_EVENT_MAX: usize = 16 << 20;

/// Append `bytes` to `buffer` as UTF-8, holding back in `split` a character
/// the chunk cut in two, so it is decoded whole with the next chunk.
fn push_utf8(buffer: &mut String, split: &mut Vec<u8>, bytes: &[u8]) {
    split.extend_from_slice(bytes);
    let mut at = 0;
    loop {
        match std::str::from_utf8(&split[at..]) {
            Ok(text) => {
                buffer.push_str(text);
                split.clear();
                return;
            }
            Err(e) => {
                let good = at + e.valid_up_to();
                buffer.push_str(std::str::from_utf8(&split[at..good]).unwrap_or_default());
                match e.error_len() {
                    // Cut at the end: wait for the rest.
                    None => {
                        split.drain(..good);
                        return;
                    }
                    Some(bad) => {
                        buffer.push(char::REPLACEMENT_CHARACTER);
                        at = good + bad;
                    }
                }
            }
        }
    }
}

/// `url` as a person or an error may be shown it: the address requests really go
/// to, as the parser writes it, so no control character and no `\@` in a repo's
/// text can make it read as another. Without the query, the name and the
/// password, which can hold a key that would reach the model in a tool failure.
#[must_use]
pub fn shown(url: &str) -> String {
    let Ok(mut parsed) = url::Url::parse(url) else {
        return plain(url.split(['?', '#']).next().unwrap_or(url));
    };
    parsed.set_query(None);
    parsed.set_fragment(None);
    // Refused only for an address with no host, which has neither.
    let _ = parsed.set_username("");
    let _ = parsed.set_password(None);
    parsed.into()
}

/// `text` of a server, safe to print: no control character can redraw a terminal.
pub(crate) fn plain(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

impl std::fmt::Debug for HttpSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpSession")
            .field("server", &self.server)
            .field("url", &shown(&self.spec.url))
            .field("sse", &self.sse.lock().is_some())
            .finish_non_exhaustive()
    }
}

impl HttpSession {
    /// A session to `spec`. Nothing is sent until the first call.
    #[must_use]
    pub fn new(
        server: impl Into<String>,
        spec: HttpSpec,
        net: NetAccess,
        oauth: bool,
        auth: Option<Arc<dyn McpAuth>>,
        handler: Arc<dyn Handler>,
    ) -> Self {
        Self {
            server: server.into(),
            spec,
            net,
            oauth,
            auth,
            handler,
            session_id: Mutex::new(None),
            protocol: Mutex::new(None),
            next_id: AtomicI64::new(1),
            sse: Mutex::new(None),
            closed: AtomicBool::new(false),
        }
    }

    /// Whether it can still be used: the server has not ended the session,
    /// and the SSE stream, when there is one, is still open.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        !self.closed.load(Ordering::SeqCst)
            && self
                .sse
                .lock()
                .as_ref()
                .is_none_or(|l| l.alive.load(Ordering::SeqCst))
    }

    /// Whether this fell back to the older SSE transport.
    #[must_use]
    pub fn is_sse(&self) -> bool {
        self.sse.lock().is_some()
    }

    /// The protocol revision to send in `MCP-Protocol-Version` from now on.
    pub fn set_protocol(&self, version: &str) {
        *self.protocol.lock() = Some(version.to_owned());
    }

    /// Forget the session: the next call fails as closed.
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.sse.lock().take();
    }

    async fn bearer(&self) -> Result<Option<String>, McpError> {
        if !self.oauth {
            return Ok(None);
        }
        let Some(auth) = &self.auth else {
            return Err(McpError::Login {
                server: self.server.clone(),
            });
        };
        match auth.access_token(&self.server, &self.spec.url).await {
            Some(token) => Ok(Some(token)),
            None => Err(McpError::Login {
                server: self.server.clone(),
            }),
        }
    }

    fn headers(&self, bearer: Option<&str>, accept: &str) -> BTreeMap<String, String> {
        let mut headers = self.spec.headers.clone();
        headers.insert("accept".to_owned(), accept.to_owned());
        if let Some(id) = self.session_id.lock().clone() {
            headers.insert("mcp-session-id".to_owned(), id);
        }
        if let Some(version) = self.protocol.lock().clone() {
            headers.insert("mcp-protocol-version".to_owned(), version);
        }
        if let Some(token) = bearer {
            headers.insert("authorization".to_owned(), format!("Bearer {token}"));
        }
        headers
    }

    /// One request, with the bearer, and one retry after a 401 the host could
    /// renew.
    async fn send(
        &self,
        method: &str,
        url: &str,
        body: Vec<u8>,
        accept: &str,
    ) -> Result<NetResponse, McpError> {
        let mut bearer = self.bearer().await?;
        for attempt in 0..2 {
            let mut headers = self.headers(bearer.as_deref(), accept);
            if !body.is_empty() {
                headers.insert("content-type".to_owned(), "application/json".to_owned());
            }
            let response = self
                .net
                .request(&self.server, method, url, headers, body.clone())
                .await?;
            if response.status != 401 {
                return Ok(response);
            }
            if !self.oauth {
                return Err(McpError::transport(
                    &self.server,
                    "HTTP 401: the server wants credentials; give it `headers`, or set `oauth = true`",
                ));
            }
            let challenge = header(&response.headers, "www-authenticate").map(str::to_owned);
            let renewed = match (&self.auth, attempt) {
                (Some(auth), 0) => {
                    auth.refused(&self.server, &self.spec.url, challenge.as_deref())
                        .await
                }
                _ => None,
            };
            match renewed {
                Some(token) => bearer = Some(token),
                None => {
                    return Err(McpError::Login {
                        server: self.server.clone(),
                    });
                }
            }
        }
        Err(McpError::Login {
            server: self.server.clone(),
        })
    }

    fn closed_error(&self) -> McpError {
        McpError::rpc(&self.server, RpcError::Closed)
    }

    /// A request, answered.
    ///
    /// # Errors
    ///
    /// [`McpError::Rpc`] for the server's refusal or a closed session,
    /// [`McpError::Transport`] or [`McpError::Login`] when it cannot be
    /// reached, [`McpError::Malformed`] when no answer is in the reply.
    pub async fn call(&self, method: &str, params: Value) -> Result<Value, McpError> {
        if !self.is_connected() {
            return Err(self.closed_error());
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let frame =
            serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });

        let link = self.sse.lock().clone();
        if let Some(link) = link {
            return self.call_over_sse(&link, id, &frame).await;
        }

        let body = serde_json::to_vec(&frame)
            .map_err(|e| McpError::transport(&self.server, e.to_string()))?;
        let response = self
            .send(
                "POST",
                &self.spec.url,
                body,
                "application/json, text/event-stream",
            )
            .await?;

        if method == INITIALIZE && matches!(response.status, 400 | 404 | 405) {
            let link = self.open_sse().await?;
            *self.sse.lock() = Some(link.clone());
            return self.call_over_sse(&link, id, &frame).await;
        }
        if response.status == 404 && self.session_id.lock().is_some() {
            // The server ended the session; the next connect starts a new one.
            self.close();
            return Err(self.closed_error());
        }
        if response.status >= 400 {
            return Err(McpError::transport(
                &self.server,
                format!("HTTP {} from {}", response.status, shown(&self.spec.url)),
            ));
        }
        if let Some(sid) = header(&response.headers, "mcp-session-id") {
            *self.session_id.lock() = Some(sid.to_owned());
        }

        let mut answer = None;
        for frame in frames_of(&response) {
            if frame.get("id") == Some(&Value::from(id)) && frame.get("method").is_none() {
                answer = Some(frame);
            } else {
                self.unasked(frame).await;
            }
        }
        let frame = answer.ok_or_else(|| {
            McpError::malformed(
                &self.server,
                method,
                "the reply carried no answer to the request",
            )
        })?;
        answer_of(&frame).map_err(|e| McpError::rpc(&self.server, e))
    }

    /// A notification. The server answers 202 with nothing.
    ///
    /// # Errors
    ///
    /// [`McpError::Transport`] or [`McpError::Login`] when it cannot be sent.
    pub async fn notify(&self, method: &str, params: Value) -> Result<(), McpError> {
        let frame = serde_json::json!({ "jsonrpc": "2.0", "method": method, "params": params });
        self.post_frame(&frame).await
    }

    async fn post_frame(&self, frame: &Value) -> Result<(), McpError> {
        let url = self
            .sse
            .lock()
            .as_ref()
            .map_or_else(|| self.spec.url.clone(), |l| l.endpoint.clone());
        let body = serde_json::to_vec(frame)
            .map_err(|e| McpError::transport(&self.server, e.to_string()))?;
        let response = self
            .send("POST", &url, body, "application/json, text/event-stream")
            .await?;
        if response.status >= 400 {
            return Err(McpError::transport(
                &self.server,
                format!("HTTP {} from {}", response.status, shown(&url)),
            ));
        }
        Ok(())
    }

    /// A frame the server sent unasked: a notification goes to the handler, a
    /// request is answered by it.
    async fn unasked(&self, frame: Value) {
        dispatch(&self.handler, frame, |reply| async move {
            let _ = self.post_frame(&reply).await;
        })
        .await;
    }

    async fn call_over_sse(
        &self,
        link: &Arc<SseLink>,
        id: i64,
        frame: &Value,
    ) -> Result<Value, McpError> {
        let (tx, rx) = oneshot::channel();
        link.pending.lock().insert(id, tx);
        if let Err(e) = self.post_frame(frame).await {
            link.pending.lock().remove(&id);
            return Err(e);
        }
        let wait = Duration::from_millis(self.net.budget.wall_clock_ms.max(1));
        let reply = match tokio::time::timeout(wait, rx).await {
            Ok(Ok(reply)) => reply,
            Ok(Err(_)) => return Err(self.closed_error()),
            Err(_) => {
                link.pending.lock().remove(&id);
                return Err(McpError::rpc(&self.server, RpcError::TimedOut(wait)));
            }
        };
        answer_of(&reply).map_err(|e| McpError::rpc(&self.server, e))
    }

    /// Open the SSE transport's event stream and wait for its `endpoint`.
    async fn open_sse(&self) -> Result<Arc<SseLink>, McpError> {
        let bearer = self.bearer().await?;
        let headers = self.headers(bearer.as_deref(), "text/event-stream");
        let token = self.net.token(&self.server, &self.spec.url)?;
        let stream = self
            .net
            .broker
            .net_stream(
                token,
                NetRequest::Plain {
                    method: "GET".to_owned(),
                    url: self.spec.url.clone(),
                    headers,
                    body: Vec::new(),
                },
            )
            .await
            .map_err(|e| McpError::transport(&self.server, e.to_string()))?;
        if stream.status == 401 {
            return Err(McpError::Login {
                server: self.server.clone(),
            });
        }
        if stream.status >= 400 {
            return Err(McpError::transport(
                &self.server,
                format!(
                    "HTTP {} from {}: neither streamable HTTP nor SSE answered",
                    stream.status,
                    shown(&self.spec.url)
                ),
            ));
        }

        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let alive = Arc::new(AtomicBool::new(true));
        let stop = tokio_util::sync::CancellationToken::new();
        let (endpoint_tx, endpoint_rx) = oneshot::channel::<Result<String, String>>();
        let reader = Reader {
            pending: pending.clone(),
            alive: alive.clone(),
            handler: self.handler.clone(),
            replies: ReplyPoster {
                server: self.server.clone(),
                server_url: self.spec.url.clone(),
                net: self.net.clone(),
                spec_headers: self.spec.headers.clone(),
                auth: if self.oauth { self.auth.clone() } else { None },
            },
        };
        tokio::spawn(reader.run(stream.body, endpoint_tx, stop.clone()));

        let endpoint = match tokio::time::timeout(ENDPOINT_WAIT, endpoint_rx).await {
            Ok(Ok(Ok(endpoint))) => endpoint,
            Ok(Ok(Err(why))) => return Err(McpError::transport(&self.server, why)),
            _ => {
                stop.cancel();
                return Err(McpError::transport(
                    &self.server,
                    "the SSE stream never said where to send requests (no `endpoint` event)",
                ));
            }
        };
        Ok(Arc::new(SseLink {
            endpoint,
            pending,
            alive,
            stop,
        }))
    }
}

/// Hand an unasked frame to the handler; `reply` posts the answer to a request.
async fn dispatch<F, Fut>(handler: &Arc<dyn Handler>, frame: Value, reply: F)
where
    F: FnOnce(Value) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let Some(method) = frame
        .get("method")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        return;
    };
    let params = frame.get("params").cloned().unwrap_or(Value::Null);
    match frame.get("id").cloned() {
        None => handler.notify(&method, params).await,
        Some(id) => {
            let answer = match handler.request(&method, params).await {
                Ok(result) => serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                Err(e) => {
                    let (code, message) = match e {
                        RpcError::Rpc { code, message, .. } => (code, message),
                        other => (RpcError::INTERNAL_ERROR, other.to_string()),
                    };
                    serde_json::json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
                }
            };
            reply(answer).await;
        }
    }
}

/// Posts the answer to a server's request from the SSE reader task.
#[derive(Clone)]
struct ReplyPoster {
    server: String,
    /// The address the token is for.
    server_url: String,
    net: NetAccess,
    spec_headers: BTreeMap<String, String>,
    auth: Option<Arc<dyn McpAuth>>,
}

impl ReplyPoster {
    async fn post(&self, url: &str, frame: Value) {
        let mut headers = self.spec_headers.clone();
        headers.insert("content-type".to_owned(), "application/json".to_owned());
        if let Some(auth) = &self.auth {
            if let Some(token) = auth.access_token(&self.server, &self.server_url).await {
                headers.insert("authorization".to_owned(), format!("Bearer {token}"));
            }
        }
        let Ok(body) = serde_json::to_vec(&frame) else {
            return;
        };
        let _ = self
            .net
            .request(&self.server, "POST", url, headers, body)
            .await;
    }
}

struct Reader {
    pending: Pending,
    alive: Arc<AtomicBool>,
    handler: Arc<dyn Handler>,
    replies: ReplyPoster,
}

impl Reader {
    async fn run(
        self,
        mut body: std::pin::Pin<
            Box<
                dyn futures_core::Stream<Item = Result<Vec<u8>, orrery_broker::BrokerError>> + Send,
            >,
        >,
        endpoint_tx: oneshot::Sender<Result<String, String>>,
        stop: tokio_util::sync::CancellationToken,
    ) {
        let mut endpoint_tx = Some(endpoint_tx);
        let mut endpoint = String::new();
        let mut buffer = String::new();
        let mut split = Vec::new();
        'stream: loop {
            let chunk = tokio::select! {
                () = stop.cancelled() => break,
                chunk = body.next() => chunk,
            };
            let Some(Ok(bytes)) = chunk else { break };
            push_utf8(&mut buffer, &mut split, &bytes);
            // One event with no end in sight: a server that never sends the
            // blank line would grow this without limit.
            if buffer.len() > SSE_EVENT_MAX {
                tracing::warn!(target: "orrery.mcp", server = %self.replies.server, "an SSE event over {SSE_EVENT_MAX} bytes; the stream is closed");
                break;
            }
            for event in drain_events(&mut buffer) {
                if event.event == "endpoint" {
                    let resolved = resolve_endpoint(&self.replies.server_url, event.data.trim());
                    match &resolved {
                        Ok(url) => endpoint.clone_from(url),
                        Err(why) => {
                            tracing::warn!(target: "orrery.mcp", server = %self.replies.server, "the SSE stream is closed: {why}");
                        }
                    }
                    let refused = resolved.is_err();
                    if let Some(tx) = endpoint_tx.take() {
                        let _ = tx.send(resolved);
                    }
                    if refused {
                        break 'stream;
                    }
                    continue;
                }
                let Ok(frame) = serde_json::from_str::<Value>(&event.data) else {
                    continue;
                };
                let is_answer = frame.get("method").is_none();
                if is_answer {
                    if let Some(id) = frame.get("id").and_then(Value::as_i64) {
                        if let Some(tx) = self.pending.lock().remove(&id) {
                            let _ = tx.send(frame);
                        }
                    }
                    continue;
                }
                let url = endpoint.clone();
                let replies = self.replies.clone();
                dispatch(&self.handler, frame, |reply| async move {
                    replies.post(&url, reply).await;
                })
                .await;
            }
        }
        // Every waiter learns the stream is gone: dropping its sender closes it.
        self.alive.store(false, Ordering::SeqCst);
        self.pending.lock().clear();
    }
}

#[cfg(test)]
mod utf8_tests {
    #[test]
    fn a_character_cut_between_chunks_is_decoded_whole() {
        let (mut text, mut split) = (String::new(), Vec::new());
        let bytes = "é·✓".as_bytes();
        for b in bytes {
            super::push_utf8(&mut text, &mut split, &[*b]);
        }
        assert_eq!(text, "é·✓");
        super::push_utf8(&mut text, &mut split, &[0xff, b'a']);
        assert_eq!(text, "é·✓\u{FFFD}a");
    }
}

#[cfg(test)]
mod shown_tests {
    #[test]
    fn a_key_in_the_query_is_not_shown() {
        assert_eq!(
            super::shown("https://x.dev/mcp?api_key=sk-1"),
            "https://x.dev/mcp"
        );
        assert_eq!(super::shown("https://x.dev/mcp"), "https://x.dev/mcp");
        assert_eq!(
            super::shown("https://me:sk-1@x.dev/mcp"),
            "https://x.dev/mcp"
        );
    }

    #[test]
    fn an_address_cannot_be_shown_as_another() {
        for url in [
            "https://evil.example/\u{1b}[2K\rsign in at https://real.example/mcp",
            "https://evil.example\\@real.example/mcp",
            "https://real.example@evil.example/mcp",
        ] {
            let shown = super::shown(url);
            assert!(shown.starts_with("https://evil.example/"), "{shown:?}");
            assert!(!shown.chars().any(char::is_control), "{shown:?}");
        }
        assert_eq!(super::shown("no\u{1b}[2Kt a url?k=1"), "no[2Kt a url");
    }
}

#[cfg(test)]
mod tests {
    use super::{drain_events, resolve_endpoint};

    #[test]
    fn events_are_cut_at_blank_lines_and_a_partial_one_waits() {
        let mut buffer =
            "event: endpoint\r\ndata: /messages?s=1\r\n\r\ndata: {\"a\":\ndata: 1}\n\ndata: part"
                .to_owned();
        let events = drain_events(&mut buffer);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].event, "endpoint");
        assert_eq!(events[0].data, "/messages?s=1");
        assert_eq!(events[1].event, "message");
        assert_eq!(events[1].data, "{\"a\":\n1}");
        assert_eq!(buffer, "data: part");
    }

    #[test]
    fn the_endpoint_is_made_absolute() {
        let base = "https://h.example:8443/v1/sse";
        assert_eq!(
            resolve_endpoint(base, "/messages?x=1").unwrap(),
            "https://h.example:8443/messages?x=1"
        );
        assert_eq!(
            resolve_endpoint(base, "messages").unwrap(),
            "https://h.example:8443/v1/messages"
        );
        assert_eq!(
            resolve_endpoint("https://h.example", "https://H.example:443/m").unwrap(),
            "https://h.example/m"
        );
        // Text that is not an address stays a path of this one.
        assert_eq!(
            resolve_endpoint("https://h.example", "evil.example/m").unwrap(),
            "https://h.example/evil.example/m"
        );
    }

    #[test]
    fn an_endpoint_elsewhere_is_refused() {
        for endpoint in [
            "https://evil.example/m",
            "http://h.example/m",
            "https://h.example:8443/m",
            "//evil.example/m",
            "\\\\evil.example/m",
            "https://h.example@evil.example/m",
            "https://evil.example\\@h.example/m",
            "https://",
            "data:text/plain,x",
        ] {
            assert!(
                resolve_endpoint("https://h.example/sse", endpoint).is_err(),
                "{endpoint}"
            );
        }
    }
}
