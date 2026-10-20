//! The WebSocket listener: the pipe's protocol, one frame per message
//! (platform plan 02, harness decision 0045).
//!
//! `GET /ws` upgrades, then the connection is a [message
//! channel](crate::listener::channel): a `Hello` in, a `HelloAck` out, AG-UI
//! frames out, control requests in, each answered by a
//! [`Reply`](crate::reply::Reply). JSON text only. A browser cannot put a
//! header on a WebSocket, so the token rides the `Hello` (`token`); an
//! `Authorization: Bearer` header or `?token=` works too, for clients that
//! can. The rule is [`crate::auth`]'s: a loopback peer needs none, unless it
//! is a browser page ([`crate::auth::Peer`]): an upgrade carrying an `Origin`
//! not on `[node] allowed_origins` is refused with a `403` before it upgrades.
//!
//! The node mounts `/ws` on its HTTP listener ([`router`]), so one port
//! serves `/run`, `/events`, `/control` and `/ws`. [`serve_node`] binds a
//! port of its own, which is what a test wants.
//!
//! A client that names no session on a node holding none is let in on no
//! session, for `sessions.list` / `sessions.new` / `sessions.end` only: the
//! rule is [`crate::listener::channel`]'s, the same one the relay follows.
//!
//! [`connect`] is the client: what `orrery attach` uses to reach a session
//! through the relay (`wss://relay/client/<machine>/<session>`), and what the
//! relay's tests drive.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse as _, Response};
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use orrery_agui::Frame;
use orrery_proto::Request;
use serde::Deserialize;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::error::TransportError;
use crate::frame::Hello;
use crate::listener::channel::{Admission, ChannelOpts, serve_channel};
use crate::listener::pipe::HelloAck;
use crate::node::Sessions;
use crate::reply::{Inbound, Reply};

/// The path the listener upgrades on.
pub const PATH: &str = "/ws";

/// How many messages may wait for a slow client before its writer stalls.
const OUT_BUFFER: usize = 256;

#[derive(Clone)]
struct WsState {
    sessions: Arc<Sessions>,
    tick: Duration,
    /// Where the listener is bound, for the `Host` check.
    bound: Option<SocketAddr>,
}

/// What `GET /ws` accepts in its query.
#[derive(Debug, Default, Deserialize)]
struct WsQuery {
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    session: Option<String>,
}

/// `/ws` for every session a node holds, to merge into another router.
pub fn router(sessions: Arc<Sessions>, tick: Duration) -> Router {
    router_bound(sessions, tick, None)
}

/// [`router`] on a listener bound to `bound`: a `Host` naming that address
/// counts as local as loopback does ([`crate::auth::Peer`]).
pub fn router_bound(sessions: Arc<Sessions>, tick: Duration, bound: Option<SocketAddr>) -> Router {
    Router::new().route(PATH, get(upgrade)).with_state(WsState {
        sessions,
        tick,
        bound,
    })
}

/// A running WebSocket listener.
#[derive(Debug)]
pub struct WsServer {
    addr: SocketAddr,
    task: JoinHandle<()>,
}

impl WsServer {
    /// Where it listens.
    #[must_use]
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// `ws://<addr>/ws`.
    #[must_use]
    pub fn url(&self) -> String {
        format!("ws://{}{PATH}", self.addr)
    }

    /// Stop listening.
    pub fn shutdown(self) {
        self.task.abort();
    }
}

/// Listen on `addr` with `/ws` alone.
///
/// # Errors
///
/// [`TransportError::Io`] when the address cannot be bound.
pub async fn serve_node(
    addr: SocketAddr,
    sessions: Arc<Sessions>,
    tick: Duration,
) -> Result<WsServer, TransportError> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let addr = listener.local_addr()?;
    let app = router_bound(sessions, tick, Some(addr));
    let task = tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });
    Ok(WsServer { addr, task })
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_owned)
}

async fn upgrade(
    State(state): State<WsState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let peer = match crate::auth::Peer::classify(
        peer,
        &headers,
        state.bound,
        state.sessions.allowed_origins(),
    ) {
        Ok(peer) => peer,
        Err(why) => {
            return (axum::http::StatusCode::FORBIDDEN, why).into_response();
        }
    };
    let opts = ChannelOpts {
        tick: state.tick,
        admission: if peer.is_local() {
            Admission::Local
        } else {
            Admission::Remote
        },
        token: bearer(&headers).or(query.token),
        session: query.session,
    };
    ws.on_upgrade(move |socket| async move {
        if let Err(err) = socket_channel(socket, state.sessions, opts).await {
            tracing::debug!(?err, "ws connection ended");
        }
    })
}

/// Serve one upgraded socket as a message channel.
async fn socket_channel(
    socket: WebSocket,
    sessions: Arc<Sessions>,
    opts: ChannelOpts,
) -> Result<(), TransportError> {
    let (mut sink, stream) = socket.split();
    let inbound = stream
        .take_while(|m| std::future::ready(matches!(m, Ok(m) if !matches!(m, Message::Close(_)))))
        .filter_map(|m| {
            std::future::ready(match m {
                Ok(Message::Text(text)) => Some(text),
                Ok(Message::Binary(bytes)) => String::from_utf8(bytes).ok(),
                _ => None,
            })
        })
        .boxed();
    let (out, mut rx) = mpsc::channel::<String>(OUT_BUFFER);
    let writer = tokio::spawn(async move {
        while let Some(text) = rx.recv().await {
            if sink.send(Message::Text(text)).await.is_err() {
                return;
            }
        }
        let _ = sink.send(Message::Close(None)).await;
    });
    let result = serve_channel(sessions, opts, inbound, out).await;
    // Let the writer flush what is queued (a refusal, the last frames).
    let _ = tokio::time::timeout(Duration::from_secs(2), writer).await;
    result
}

// ---------------------------------------------------------------- client

type Pending = Arc<Mutex<HashMap<String, oneshot::Sender<Reply>>>>;

/// How long [`WsRequests::request`] waits for its reply.
pub const REPLY_WAIT: Duration = Duration::from_secs(30);

/// A connected WebSocket client.
#[derive(Debug)]
pub struct WsClient {
    ack: HelloAck,
    frames: WsFrames,
    requests: WsRequests,
}

/// The reading half of a [`WsClient`].
#[derive(Debug)]
pub struct WsFrames {
    rx: mpsc::UnboundedReceiver<Frame>,
}

/// The writing half of a [`WsClient`]. Cheap to clone.
#[derive(Clone)]
pub struct WsRequests {
    out: mpsc::UnboundedSender<String>,
    pending: Pending,
}

impl std::fmt::Debug for WsRequests {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WsRequests").finish_non_exhaustive()
    }
}

/// A rustls connector over the platform's roots and the configured extra CA
/// ([`crate::tls`]), ring as the provider.
fn tls() -> Result<tokio_tungstenite::Connector, TransportError> {
    Ok(tokio_tungstenite::Connector::Rustls(Arc::new(
        crate::tls::client_config()?,
    )))
}

/// Open a WebSocket to `url` (`ws://` or `wss://`), with `bearer` as an
/// `Authorization` header when given. No handshake: the caller speaks.
///
/// # Errors
///
/// [`TransportError::Refused`] when the server answered the upgrade with an
/// HTTP error (the body says why), [`TransportError::Io`] otherwise.
pub async fn open(
    url: &str,
    bearer: Option<&str>,
) -> Result<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    TransportError,
> {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
    let mut request = url
        .into_client_request()
        .map_err(|e| TransportError::Io(std::io::Error::other(format!("`{url}`: {e}"))))?;
    if let Some(token) = bearer {
        let value = format!("Bearer {token}")
            .parse()
            .map_err(|_| TransportError::Refused("the token is not a valid header value".into()))?;
        request.headers_mut().insert(
            tokio_tungstenite::tungstenite::http::header::AUTHORIZATION,
            value,
        );
    }
    let connector = if url.starts_with("wss://") {
        Some(tls()?)
    } else {
        None
    };
    match tokio_tungstenite::connect_async_tls_with_config(request, None, false, connector).await {
        Ok((socket, _)) => Ok(socket),
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            let status = response.status();
            let body = response
                .body()
                .as_ref()
                .map(|b| String::from_utf8_lossy(b).into_owned())
                .unwrap_or_default();
            Err(TransportError::Refused(if body.trim().is_empty() {
                format!("`{url}` answered {status}")
            } else {
                body.trim().to_owned()
            }))
        }
        Err(e) => Err(TransportError::Io(std::io::Error::other(format!(
            "could not reach `{url}`: {e}"
        )))),
    }
}

/// Connect, say `hello`, and read the acknowledgement.
///
/// # Errors
///
/// [`TransportError::Refused`] when the server (or the relay in front of it)
/// would not let this client in, with its reason; [`TransportError::Io`]
/// when it could not be reached; [`TransportError::Codec`] when the first
/// answer is not a `HelloAck`.
pub async fn connect(
    url: &str,
    hello: Hello,
    bearer: Option<&str>,
) -> Result<WsClient, TransportError> {
    use tokio_tungstenite::tungstenite::Message as M;
    let socket = open(url, bearer).await?;
    let (mut sink, mut stream) = socket.split();
    let hello = Hello {
        format: crate::frame::WireFormat::Json,
        ..hello
    };
    let text = serde_json::to_string(&hello).map_err(|e| TransportError::Codec(e.to_string()))?;
    sink.send(M::Text(text))
        .await
        .map_err(|e| TransportError::Io(std::io::Error::other(e.to_string())))?;
    let ack: HelloAck = loop {
        match stream.next().await {
            Some(Ok(M::Text(text))) => {
                break serde_json::from_str(&text)
                    .map_err(|e| TransportError::Codec(format!("not a HelloAck ({e}): {text}")))?;
            }
            Some(Ok(M::Binary(bytes))) => {
                break serde_json::from_slice(&bytes)
                    .map_err(|e| TransportError::Codec(format!("not a HelloAck ({e})")))?;
            }
            Some(Ok(M::Close(frame))) => {
                return Err(TransportError::Refused(frame.map_or_else(
                    || "the server closed the connection before answering".to_owned(),
                    |f| format!("the server closed the connection: {}", f.reason),
                )));
            }
            Some(Ok(_)) => {}
            Some(Err(e)) => return Err(TransportError::Io(std::io::Error::other(e.to_string()))),
            None => return Err(TransportError::Closed),
        }
    };
    if let Some(why) = ack.refused.clone() {
        return Err(TransportError::Refused(why));
    }

    let pending: Pending = Arc::default();
    let (frames_tx, frames_rx) = mpsc::unbounded_channel();
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
    let replies = Arc::clone(&pending);
    tokio::spawn(async move {
        while let Some(message) = stream.next().await {
            let text = match message {
                Ok(M::Text(text)) => text,
                Ok(M::Binary(bytes)) => match String::from_utf8(bytes) {
                    Ok(text) => text,
                    Err(_) => continue,
                },
                Ok(M::Close(_)) | Err(_) => break,
                Ok(_) => continue,
            };
            match serde_json::from_str::<Inbound>(&text) {
                Ok(Inbound::Frame(frame)) => {
                    if frames_tx.send(frame).is_err() {
                        break;
                    }
                }
                Ok(Inbound::Reply(reply)) => {
                    let waiter = reply
                        .req_id
                        .as_ref()
                        .and_then(|id| replies.lock().expect("pending").remove(id));
                    if let Some(waiter) = waiter {
                        let _ = waiter.send(reply);
                    }
                }
                // As the pipe's reader: a body that does not parse is skipped.
                Err(_) => {}
            }
        }
        // Everybody still waiting is told the connection went.
        replies.lock().expect("pending").clear();
    });
    tokio::spawn(async move {
        while let Some(text) = out_rx.recv().await {
            if sink.send(M::Text(text)).await.is_err() {
                return;
            }
        }
        let _ = sink.send(M::Close(None)).await;
    });
    Ok(WsClient {
        ack,
        frames: WsFrames { rx: frames_rx },
        requests: WsRequests {
            out: out_tx,
            pending,
        },
    })
}

impl WsClient {
    /// What the server said at the handshake.
    #[must_use]
    pub fn ack(&self) -> &HelloAck {
        &self.ack
    }

    /// The next frame, or `None` when the connection closes.
    pub async fn next_frame(&mut self) -> Option<Frame> {
        self.frames.next_frame().await
    }

    /// Send a request without waiting for its reply.
    ///
    /// # Errors
    ///
    /// As [`WsRequests::send`].
    pub fn send(&self, request: &Request) -> Result<(), TransportError> {
        self.requests.send(request)
    }

    /// Send a request and wait for its reply.
    ///
    /// # Errors
    ///
    /// As [`WsRequests::request`].
    pub async fn request(&self, request: &Request) -> Result<serde_json::Value, TransportError> {
        self.requests.request(request).await
    }

    /// The half that reads frames and the half that sends requests.
    #[must_use]
    pub fn into_split(self) -> (WsFrames, WsRequests) {
        (self.frames, self.requests)
    }
}

impl WsFrames {
    /// The next frame, or `None` when the connection closes.
    pub async fn next_frame(&mut self) -> Option<Frame> {
        self.rx.recv().await
    }
}

impl WsRequests {
    /// Send a request; its reply, when it comes, is dropped.
    ///
    /// # Errors
    ///
    /// [`TransportError::Closed`] when the connection is gone.
    pub fn send(&self, request: &Request) -> Result<(), TransportError> {
        let text =
            serde_json::to_string(request).map_err(|e| TransportError::Codec(e.to_string()))?;
        self.out.send(text).map_err(|_| TransportError::Closed)
    }

    /// Send a request and wait (up to [`REPLY_WAIT`]) for its reply.
    ///
    /// # Errors
    ///
    /// [`TransportError::Refused`] with the reply's `error` when it was not
    /// carried out, [`TransportError::Closed`] when the connection went
    /// before it was answered.
    pub async fn request(&self, request: &Request) -> Result<serde_json::Value, TransportError> {
        self.raw(serde_json::to_value(request).map_err(|e| TransportError::Codec(e.to_string()))?)
            .await
    }

    /// The same for a request this crate has no type for (`sessions.list`).
    /// It must carry a string `id`.
    ///
    /// # Errors
    ///
    /// As [`WsRequests::request`].
    pub async fn raw(
        &self,
        request: serde_json::Value,
    ) -> Result<serde_json::Value, TransportError> {
        let id = request
            .get("id")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| TransportError::Codec("a request needs a string `id`".into()))?
            .to_owned();
        let (tx, rx) = oneshot::channel();
        self.pending.lock().expect("pending").insert(id.clone(), tx);
        let text =
            serde_json::to_string(&request).map_err(|e| TransportError::Codec(e.to_string()))?;
        if self.out.send(text).is_err() {
            self.pending.lock().expect("pending").remove(&id);
            return Err(TransportError::Closed);
        }
        let reply = match tokio::time::timeout(REPLY_WAIT, rx).await {
            Ok(Ok(reply)) => reply,
            Ok(Err(_)) => return Err(TransportError::Closed),
            Err(_) => {
                self.pending.lock().expect("pending").remove(&id);
                return Err(TransportError::Io(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!("no reply to `{id}` within {}s", REPLY_WAIT.as_secs()),
                )));
            }
        };
        if reply.ok {
            return Ok(reply.value.unwrap_or(serde_json::Value::Null));
        }
        let error = reply.error.unwrap_or_else(|| "refused".to_owned());
        Err(match reply.code {
            Some(code) => TransportError::denied(code, error),
            None => TransportError::Refused(error),
        })
    }

    /// Send a request on behalf of `from`, another connection's sender
    /// (the node's bridge, decision 0058 §3), and wait for its reply.
    ///
    /// # Errors
    ///
    /// As [`WsRequests::request`].
    pub async fn request_from(
        &self,
        request: &Request,
        from: &orrery_proto::Sender,
    ) -> Result<serde_json::Value, TransportError> {
        let mut raw =
            serde_json::to_value(request).map_err(|e| TransportError::Codec(e.to_string()))?;
        if let (Some(o), Ok(from)) = (raw.as_object_mut(), serde_json::to_value(from)) {
            o.insert(crate::reply::FROM.to_owned(), from);
        }
        self.raw(raw).await
    }
}
