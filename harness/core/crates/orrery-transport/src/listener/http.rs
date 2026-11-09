//! The HTTP + SSE listener: AG-UI's own transport, so an off-the-shelf client works.
//!
//! `POST /run` takes a `RunAgentInput` and returns `text/event-stream`: one
//! AG-UI run, as a stock client expects it (decision 0072).
//! `GET /events` is the same stream without a run: a passive subscribe to a
//! session somebody else is driving, which is what `orrery attach` needs and
//! what AG-UI's own vocabulary has no route for.
//! `POST /control` takes a [`Request`] and returns JSON — that is where
//! `session.attach(since)`, `turn.cancel`, `intent`, `consent.answer` and
//! `query` live, because AG-UI's input path is a run invocation and has no
//! vocabulary for any of them.
//!
//! `tower` sits here and nowhere else: at the HTTP edge, never inside the loop.
//!
//! # Auth
//!
//! A node ([`serve_node`]) holds to [`crate::auth`]'s rule: a request from a
//! loopback peer needs no token, a request that carries one
//! (`Authorization: Bearer <token>`) is held to it, and any other is refused
//! with a `401` whose body says how to get one (`orrery node token`). A
//! browser page is not the local user: a request with an `Origin` not on
//! `[node] allowed_origins` is a `403`, and one with `Origin`,
//! `Sec-Fetch-Site` or a `Host` that is not loopback needs a token
//! ([`crate::auth::Peer`], security review H1). The
//! single-session [`serve`] keeps its fixed bearer token
//! ([`HttpConfig::token`]) as before. Recorded as limitations rather than
//! dressed up: a token is good for every session on the node (no
//! per-session authorisation), and it does not expire.
//!
//! # Many sessions
//!
//! `GET /events?session=<id|new>`, `POST /run`'s `threadId` and every
//! `POST /control` request's own `session` select one of the node's sessions
//! ([`crate::node`]). `POST /control` also answers `{"t":"sessions.list"}`
//! (and the `query` of `sessions`) for the node itself.
//!
//! # `/ws`
//!
//! The same listener upgrades `GET /ws` to a WebSocket that speaks the pipe's
//! protocol one frame per message ([`crate::listener::ws`]).

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::Query;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event as SseEvent, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use futures_util::StreamExt;
use orrery_proto::{Request, SessionId, UserInput};
use serde::{Deserialize, Serialize};
use tokio::task::JoinHandle;

use crate::error::TransportError;
use crate::listener::ControlHandler;
use crate::node::{NodeSession, Sessions, with_history};
use crate::{ClientStream, Hub};

/// What an HTTP client says about itself when it subscribes: it has no
/// manifest, so this is its `client/attach` (decision 0041 §2).
#[derive(Clone, Debug, Default)]
pub struct Declared {
    /// What to call it in refusals and denials. `client` in the query.
    pub client: Option<String>,
    /// The element ids it says it draws. `draws` in the query, comma
    /// separated. `None` when it said nothing.
    pub draws: Option<Vec<String>>,
}

/// Held for as long as a subscription lasts; dropping it is the client leaving.
pub type AttachGuard = Box<dyn std::any::Any + Send + Sync>;

/// Decides whether a declared client may attach, and what it holds while it
/// is attached.
pub trait AttachGate: Send + Sync + std::fmt::Debug {
    /// Accept a subscriber.
    ///
    /// # Errors
    ///
    /// The sentence naming why not (a required element missing); it is the
    /// body of the `403`.
    fn attach(&self, declared: &Declared) -> Result<AttachGuard, String>;

    /// The client grants a declared client holds while attached (decision
    /// 0058): by default [`crate::listener::declared_grants`]; a gate that
    /// knows a managed layer's refusals takes them out.
    fn grants(&self, declared: &Declared) -> Vec<String> {
        crate::listener::declared_grants(declared)
    }
}

/// One message on an AG-UI `RunAgentInput`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunMessage {
    /// `user`, `assistant`, `system`, `tool`.
    #[serde(default)]
    pub role: String,
    /// What was said: a string, or AG-UI 1.0 content parts (decision 0050).
    #[serde(default)]
    pub content: Option<RunContent>,
    /// AG-UI's own message id, if the client assigned one.
    #[serde(default)]
    pub id: Option<String>,
}

/// A message's `content`: AG-UI allows a string or a list of content parts.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum RunContent {
    /// Plain text.
    Text(String),
    /// Text and files (`text`, `image`, `document`, …).
    Parts(Vec<orrery_proto::ContentPart>),
}

impl From<&str> for RunContent {
    fn from(s: &str) -> Self {
        Self::Text(s.to_owned())
    }
}

impl From<String> for RunContent {
    fn from(s: String) -> Self {
        Self::Text(s)
    }
}

/// AG-UI's run invocation.
///
/// # The adapter, and where it is lossy
///
/// AG-UI's run carries the whole message list and a state blob; ours carries a
/// [`UserInput`] against a session the kernel already has. The adapter takes the
/// **last `user` message** as the input and ignores the rest, because the
/// kernel's own transcript is the authority on what was said before — a client
/// that replayed its idea of the history into a run would be writing state, and
/// clients do not write state.
///
/// A stock AG-UI client therefore works without special-casing, and the one
/// thing it loses is the ability to rewrite history on the way in, which it was
/// never allowed to do.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunAgentInput {
    /// The session. Must be a session id the kernel knows.
    #[serde(default)]
    pub thread_id: Option<String>,
    /// The run. Ours is assigned by the kernel, so this is advisory.
    #[serde(default)]
    pub run_id: Option<String>,
    /// The conversation as the client has it.
    #[serde(default)]
    pub messages: Vec<RunMessage>,
    /// AG-UI's shared state. Read and discarded: state flows outward only.
    #[serde(default)]
    pub state: Option<serde_json::Value>,
    /// Anything else the client attached.
    #[serde(default)]
    pub forwarded_props: Option<serde_json::Value>,
}

impl RunAgentInput {
    /// The [`UserInput`] this run means.
    #[must_use]
    ///
    /// A content-part array is split: its `text` parts are the text, joined
    /// by newlines; every other part is a file for the kernel to resolve
    /// (decision 0050).
    pub fn to_user_input(&self) -> UserInput {
        let content = self
            .messages
            .iter()
            .rev()
            .find(|m| m.role == "user")
            .and_then(|m| m.content.clone());
        match content {
            None => UserInput::default(),
            Some(RunContent::Text(text)) => UserInput::text(text),
            Some(RunContent::Parts(parts)) => {
                let mut texts = Vec::new();
                let mut files = Vec::new();
                for part in parts {
                    match part {
                        orrery_proto::ContentPart::Text { text, .. } => texts.push(text),
                        other => files.push(other),
                    }
                }
                let mut input = UserInput::text(texts.join("\n"));
                input.parts = files;
                input
            }
        }
    }

    /// The session this run is against.
    ///
    /// # Errors
    ///
    /// The string, when it is not a session id.
    pub fn session(&self) -> Result<SessionId, String> {
        self.thread_id
            .as_deref()
            .ok_or_else(|| "threadId is required".to_owned())?
            .parse()
            .map_err(|_| "threadId is not a session id".to_owned())
    }
}

/// How the HTTP listener is set up.
#[derive(Clone, Debug)]
pub struct HttpConfig {
    /// Told who attaches, and what they say they draw (plan 36 gap 3,
    /// decision 0041 §2). `None` takes every subscriber as it comes.
    pub gate: Option<Arc<dyn AttachGate>>,
    /// The bearer token every request must carry. `None` disables the check,
    /// which is only ever right in a test.
    pub token: Option<String>,
    /// The coalescing tick each SSE client gets.
    pub tick: Duration,
}

impl Default for HttpConfig {
    fn default() -> Self {
        Self {
            gate: None,
            token: None,
            tick: Duration::from_millis(33),
        }
    }
}

#[derive(Clone)]
struct AppState {
    sessions: Arc<Sessions>,
    config: HttpConfig,
    /// Where the listener is bound, for the `Host` check.
    bound: Option<SocketAddr>,
}

/// A running HTTP listener.
#[derive(Debug)]
pub struct HttpServer {
    addr: SocketAddr,
    task: JoinHandle<()>,
}

impl HttpServer {
    /// Where it is listening. Loopback unless the caller said otherwise.
    #[must_use]
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The base URL clients connect to.
    #[must_use]
    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Stop listening.
    pub fn shutdown(self) {
        self.task.abort();
    }
}

/// Start the HTTP listener.
///
/// Binds to `addr`, which should be loopback: see the module note on auth.
///
/// # Errors
///
/// [`TransportError::Io`] when the address cannot be bound.
pub async fn serve(
    addr: SocketAddr,
    hub: Hub,
    control: Arc<dyn ControlHandler>,
    config: HttpConfig,
) -> Result<HttpServer, TransportError> {
    let mut session = NodeSession::new(String::new(), hub, control);
    session.gate.clone_from(&config.gate);
    serve_node(addr, Arc::new(Sessions::single(session)), config).await
}

/// Start the HTTP listener for every session a node holds.
///
/// Each session's own gate decides who attaches to it; `config.gate` is not
/// read here. Tokens are checked by the table's authenticator (module docs).
///
/// # Errors
///
/// [`TransportError::Io`] when the address cannot be bound.
pub async fn serve_node(
    addr: SocketAddr,
    sessions: Arc<Sessions>,
    config: HttpConfig,
) -> Result<HttpServer, TransportError> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let addr = listener.local_addr()?;
    let ws = crate::listener::ws::router_bound(Arc::clone(&sessions), config.tick, Some(addr));
    let state = AppState {
        sessions,
        config,
        bound: Some(addr),
    };
    let app = Router::new()
        .route("/run", post(run))
        .route("/events", get(events))
        .route("/control", post(control_rpc))
        // A message with files is bigger than axum's 2 MB default: the cap is
        // the frame's, as on the pipe and the WebSocket (decision 0050 §4).
        .layer(axum::extract::DefaultBodyLimit::max(
            usize::try_from(crate::frame::MAX_FRAME_BYTES).unwrap_or(usize::MAX),
        ))
        .with_state(state)
        // The same sessions as a WebSocket (harness decision 0045).
        .merge(ws);
    let task = tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });
    Ok(HttpServer { addr, task })
}

/// The bearer token a request carries, if any.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
}

/// Whether a request may go on: `Err` is the `403` or `401` to send
/// instead, `Ok` says whether the peer is the local user.
fn admitted(
    state: &AppState,
    headers: &HeaderMap,
    peer: SocketAddr,
) -> Result<crate::auth::Peer, Box<Response>> {
    // A container's `serve`: the node's bridge speaks WebSocket, nobody HTTP.
    if state.sessions.bridge_only() {
        return Err(Box::new(
            (StatusCode::FORBIDDEN, crate::node::Sessions::BRIDGE_ONLY).into_response(),
        ));
    }
    let peer =
        crate::auth::Peer::classify(peer, headers, state.bound, state.sessions.allowed_origins())
            .map_err(|why| Box::new((StatusCode::FORBIDDEN, why).into_response()))?;
    if let Some(expected) = state.config.token.as_deref()
        && bearer(headers) != Some(expected)
    {
        return Err(Box::new(StatusCode::UNAUTHORIZED.into_response()));
    }
    crate::auth::admit(state.sessions.auth(), bearer(headers), peer.is_local())
        .map(|()| peer)
        .map_err(|why| Box::new((StatusCode::UNAUTHORIZED, why).into_response()))
}

/// `POST /run` — AG-UI's run invocation in, `text/event-stream` out.
async fn run(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: axum::Json<RunAgentInput>,
) -> Response {
    if let Err(refusal) = admitted(&state, &headers, peer) {
        return *refusal;
    }
    let input = body.0;
    let session = match input.session() {
        Ok(s) => s,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let target = match state.sessions.find(Some(&session.to_string())) {
        Ok(target) => target,
        Err(why) => return (StatusCode::NOT_FOUND, why).into_response(),
    };
    // Input sent during a run joins it as a steer and opens no run of its own,
    // so there would be no run to stream.
    if matches!(
        target.hub.state(),
        crate::RunState::Running | crate::RunState::Waiting
    ) {
        return (
            StatusCode::CONFLICT,
            "a run is in flight on this session: wait for it to end, or steer it with POST /control ({\"t\":\"turn.submit\",…})",
        )
            .into_response();
    }

    // Subscribe *before* submitting, so nothing the turn emits between the two
    // is lost. This client's coalescer is its own.
    let client = target.hub.subscribe(state.config.tick);

    let submitted = target.control.control(Request::TurnSubmit {
        id: orrery_proto::ReqId::new(),
        session,
        input: input.to_user_input(),
    });
    if let Err(err) = submitted {
        return (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response();
    }

    let stream = one_run(client, target.hub.clone())
        .map(|frame| Ok::<_, std::convert::Infallible>(sse_frame(&frame)));
    Sse::new(stream).into_response()
}

/// How long `POST /run` waits for its run to open. A refused input still opens
/// and ends a run of its own; only an input that opens none (a session with no
/// model, which opens the picker instead) would wait forever.
const RUN_OPENS_WITHIN: Duration = Duration::from_secs(30);

/// Where [`one_run`] is in the run it streams.
#[derive(Clone, Copy)]
enum Phase {
    Before,
    In,
    Done,
}

/// The session's frames cut down to the one run this request opened, as a
/// stock AG-UI client expects it (decision 0072): its `RUN_STARTED` first,
/// then the state as a `STATE_SNAPSHOT` (the UI document, and an empty
/// `surfaces` the run's surfaces are added to), then its frames, ending after
/// its `RUN_FINISHED` or `RUN_ERROR`. What the session says before and after —
/// the sender's own message, the screen's echo of it — stays on the session's
/// stream (`GET /events`).
fn one_run(client: ClientStream, hub: Hub) -> impl futures_util::Stream<Item = crate::Frame> {
    use orrery_agui::AguiEvent;
    let frames = Box::pin(live_frames(client));
    futures_util::stream::unfold(
        (frames, Phase::Before, hub),
        |(mut frames, phase, hub)| async move {
            loop {
                let frame = match phase {
                    Phase::Done => return None,
                    Phase::Before => match tokio::time::timeout(RUN_OPENS_WITHIN, frames.next()).await {
                        Ok(frame) => frame?,
                        Err(_) => {
                            let error = AguiEvent::RunError {
                                message: "the input opened no run: is a model set up? `orrery providers`"
                                    .into(),
                                code: Some("run.not-started".into()),
                                result: None,
                                usage: None,
                            };
                            let frame = crate::Frame::new(orrery_agui::OUT_OF_ORDER, error);
                            return Some((vec![frame], (frames, Phase::Done, hub)));
                        }
                    },
                    Phase::In => frames.next().await?,
                };
                let ends = matches!(
                    frame.event,
                    AguiEvent::RunFinished { .. } | AguiEvent::RunError { .. }
                );
                match (phase, &frame.event) {
                    (Phase::Before, AguiEvent::RunStarted { .. }) => {
                        let mut state = serde_json::json!({ "surfaces": {} });
                        if let Some(ui) = hub.ui() {
                            state[orrery_agui::UI_KEY] = ui;
                        }
                        let snapshot = crate::Frame::new(
                            orrery_agui::OUT_OF_ORDER,
                            AguiEvent::StateSnapshot { snapshot: state },
                        );
                        return Some((vec![frame, snapshot], (frames, Phase::In, hub)));
                    }
                    // Refused before it opened: AG-UI lets a run be only its error.
                    (Phase::Before, AguiEvent::RunError { .. }) | (Phase::In, _) => {
                        let next = if ends { Phase::Done } else { Phase::In };
                        return Some((vec![frame], (frames, next, hub)));
                    }
                    _ => {}
                }
            }
        },
    )
    .flat_map(futures_util::stream::iter)
}

/// Every frame this client is owed, batches flattened.
fn live_frames(client: ClientStream) -> impl futures_util::Stream<Item = crate::Frame> {
    futures_util::stream::unfold(client, |mut client| async move {
        let batch = client.next_batch().await?;
        Some((batch, client))
    })
    .flat_map(futures_util::stream::iter)
}

/// One frame as one SSE event, named by its AG-UI type.
fn sse_frame(frame: &crate::Frame) -> SseEvent {
    SseEvent::default()
        .event(frame.event.type_name())
        .data(serde_json::to_string(frame).unwrap_or_default())
}

/// What `GET /events` accepts.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct EventsQuery {
    /// Replay everything after this `seq` before going live. Absent is "from
    /// wherever the session is now", which is what a fresh client wants.
    #[serde(default)]
    pub since: Option<u64>,
    /// What the client calls itself, in words a denial can quote.
    #[serde(default)]
    pub client: Option<String>,
    /// The element ids it draws, comma separated: its `client/attach`
    /// (decision 0041 §2).
    #[serde(default)]
    pub draws: Option<String>,
    /// Which of the node's sessions: an id, `new`, or absent for the first.
    #[serde(default)]
    pub session: Option<String>,
}

impl EventsQuery {
    fn declared(&self) -> Declared {
        Declared {
            client: self.client.clone(),
            draws: self.draws.as_deref().map(|d| {
                d.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect()
            }),
        }
    }
}

/// `GET /events` — subscribe to a session without starting a run.
///
/// The passive half of the transport, and the reason an SSE client can render a
/// turn it did not submit. It serves exactly what the pipe handshake serves:
/// [`Hub::attach`] for the replay, then this client's own coalescer for
/// everything after it — one numbering space across both, because `seq` is
/// assigned at the encoder's output and not per connection.
///
/// Subscribing *before* replaying is deliberate: the other order has a window
/// between the two in which a frame belongs to neither.
async fn events(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<EventsQuery>,
) -> Response {
    if let Err(refusal) = admitted(&state, &headers, peer) {
        return *refusal;
    }
    let session = match state.sessions.select(query.session.as_deref()).await {
        Ok(session) => session,
        Err(why) => return (StatusCode::NOT_FOUND, why).into_response(),
    };
    let declared = query.declared();
    let guard = match &session.gate {
        Some(gate) => match gate.attach(&declared) {
            Ok(guard) => Some(guard),
            Err(why) => return (StatusCode::FORBIDDEN, why).into_response(),
        },
        None => None,
    };
    // The subscription is a connection (decision 0058): its number goes back
    // in `x-orrery-conn`, and a `POST /control` naming it is from it.
    let connected = state.sessions.connected(
        crate::listener::sender_of(state.sessions.next_conn(), &declared, session.gate.as_ref()),
        &session,
        true,
    );
    let conn = connected.sender().conn;
    let client = session.hub.subscribe(state.config.tick);
    let join = session.hub.join(query.since);
    let mut replay = match join.replay {
        Ok(frames) => frames,
        // Past the ring: the store's history in front of what it holds.
        Err(_) if session.cold.is_some() => {
            let cold = session.cold.as_ref().expect("checked");
            with_history(cold.history().await, join.held)
        }
        // The ring no longer reaches back that far, and there is no store to
        // ask. Say so rather than serve a hole.
        Err(err) => return (StatusCode::GONE, err.to_string()).into_response(),
    };
    // The screen as it stands, to this client alone (platform plan 01 gap
    // 6). It carries the number of the last frame it includes.
    replay.extend(join.snapshot);
    let last = join.last;
    // The replay and the subscription overlap by however many frames landed
    // between the two calls. Numbers a client already has are dropped here
    // rather than deduplicated there.
    let live = live_frames(client)
        .filter(move |frame| std::future::ready(last.is_none_or(|last| frame.seq > last)));
    let stream = futures_util::stream::iter(replay)
        .chain(live)
        // The guard rides the stream: the client leaves when the stream drops.
        .map(move |frame| {
            let _attached = (&guard, &connected);
            Ok::<_, std::convert::Infallible>(sse_frame(&frame))
        });
    let mut response = Sse::new(stream).into_response();
    if let Ok(value) = axum::http::HeaderValue::from_str(&conn_token(conn.0)) {
        response.headers_mut().insert(CONN_HEADER, value);
    }
    response
}

/// The key this process signs connection ids with, so `x-orrery-conn` cannot
/// be guessed from the next number.
static CONN_KEY: std::sync::LazyLock<ring::hmac::Key> = std::sync::LazyLock::new(|| {
    let rng = ring::rand::SystemRandom::new();
    ring::hmac::Key::generate(ring::hmac::HMAC_SHA256, &rng).expect("the system has randomness")
});

/// `<n>.<mac>`: the connection's number and this process's mark on it.
fn conn_token(n: u64) -> String {
    let tag = ring::hmac::sign(&CONN_KEY, &n.to_be_bytes());
    let hex: String = tag.as_ref()[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("{n}.{hex}")
}

/// The number in a `conn_token`, when the mark on it is this process's.
fn conn_of(token: &str) -> Option<u64> {
    let (n, _) = token.trim().split_once('.')?;
    let n = n.parse::<u64>().ok()?;
    let (want, got) = (conn_token(n), token.trim());
    // Compared whole, without stopping at the first difference.
    (want.len() == got.len()
        && want
            .bytes()
            .zip(got.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0)
        .then_some(n)
}

/// Who a `POST /control` is from: the subscription its `x-orrery-conn`
/// names, else [`orrery_proto::Sender::anonymous`] (it draws nothing). A
/// bare number, or one with another mark, is anonymous: any client could
/// otherwise act as the one before it.
fn sender_of_request(sessions: &Sessions, headers: &HeaderMap) -> orrery_proto::Sender {
    headers
        .get(CONN_HEADER)
        .and_then(|v| v.to_str().ok())
        .and_then(conn_of)
        .and_then(|n| sessions.sender(orrery_proto::ConnId(n)))
        .unwrap_or_else(orrery_proto::Sender::anonymous)
}

/// `POST /control` — everything AG-UI has no vocabulary for.
async fn control_rpc(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: axum::Json<serde_json::Value>,
) -> Response {
    let peer = match admitted(&state, &headers, peer) {
        Ok(peer) => peer,
        Err(refusal) => return *refusal,
    };
    // The node's own questions, answered by the table rather than a session.
    if let Some(reply) = state.sessions.node_request(&body.0).await {
        return if reply.ok {
            axum::Json(reply.value.unwrap_or_default()).into_response()
        } else {
            let mut refused = (
                StatusCode::UNPROCESSABLE_ENTITY,
                reply.error.unwrap_or_default(),
            )
                .into_response();
            // The stable code, beside the words (`workspace.*`, decision 0051).
            if let Some(code) = reply
                .code
                .as_deref()
                .and_then(|c| axum::http::HeaderValue::from_str(c).ok())
            {
                refused.headers_mut().insert(CODE_HEADER, code);
            }
            refused
        };
    }
    match body.0.get("t").and_then(serde_json::Value::as_str) {
        // Only from the node's own machine: a token lets a client in, it does
        // not make it the node's owner.
        Some(NODE_STOP) if peer.is_local() => {
            return if state.sessions.stop() {
                axum::Json(serde_json::json!({ "stopping": true })).into_response()
            } else {
                (
                    StatusCode::NOT_FOUND,
                    "this listener cannot be stopped over the wire",
                )
                    .into_response()
            };
        }
        Some(NODE_STOP) => {
            return (
                StatusCode::FORBIDDEN,
                "a node is stopped from its own machine: `orrery node down` there",
            )
                .into_response();
        }
        _ => {}
    }
    let request: Request = match serde_json::from_value(body.0) {
        Ok(request) => request,
        Err(e) => return (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response(),
    };
    let sender = sender_of_request(&state.sessions, &headers);
    match state.sessions.control_from(&sender, request) {
        Ok(value) => axum::Json(value).into_response(),
        Err(TransportError::Refused(why)) => (StatusCode::NOT_FOUND, why).into_response(),
        Err(TransportError::Denied { code, message }) => {
            let mut refused = (StatusCode::FORBIDDEN, message).into_response();
            if let Ok(code) = axum::http::HeaderValue::from_str(&code) {
                refused.headers_mut().insert(CODE_HEADER, code);
            }
            refused
        }
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

pub use crate::node::{SESSIONS_END, SESSIONS_LIST, SESSIONS_NEW};

/// The node-level control request that stops the node: loopback only.
pub const NODE_STOP: &str = "node.stop";

/// The header a `POST /control` refusal carries its stable code in, when the
/// request has one (`workspace.*`, harness decision 0051). The body stays the
/// words.
pub const CODE_HEADER: &str = "x-orrery-code";

/// The header a `GET /events` answer carries its connection's number in, and
/// a `POST /control` names the subscription it is from with (decision 0058).
pub const CONN_HEADER: &str = "x-orrery-conn";
