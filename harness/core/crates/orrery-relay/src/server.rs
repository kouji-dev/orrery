//! The relay: routes `client ↔ (machine, session)` over one outbound socket
//! per node (platform plan 02, harness decision 0045).
//!
//! # Routes
//!
//! | Route | Who | What |
//! |---|---|---|
//! | `GET /health` | anyone | `{ok:true}` |
//! | `GET /info` | anyone | `{cloud_url, version}`: where to pair (`orrery node join`, `orrery login`) |
//! | `GET /node` (WebSocket) | a node, `Authorization: Bearer <node token>` | its one socket; challenge, then [envelopes](crate::protocol) |
//! | `GET /client/<machine>[/<session>]` (WebSocket) | a person's client, with its client token | one session, as a [message channel](orrery_transport::listener::channel) |
//! | `POST /hint` `{machine_id, what}` | the control plane, `RELAY_TOKEN` | tell a node to fetch (`config`) |
//!
//! # Who gets in
//!
//! - **A node** presents its node token (the control plane says which machine
//!   and account it is, and the machine's paired public key) and then signs
//!   a fresh challenge with that key. A second socket for the same machine
//!   replaces the first.
//! - **A client** presents a client token (`Authorization: Bearer`,
//!   `?token=`, or the `Hello`'s `token`, for a browser). The control plane
//!   says whose it is; the relay lets it reach only machines of that account.
//!   Answers are cached for [`VERIFY_TTL`]: a revoked token lasts at most that
//!   long here.
//!
//! # What it carries
//!
//! A client's messages, to its node and back, unchanged; the one exception is
//! the `Hello`'s `token`, which the relay takes out: the node admits a
//! relayed client on the relay's word (`Admission::Relayed`), and a control
//! plane credential has no business on a machine. No configuration, no keys,
//! no files (platform decision 0007 section 3). It keeps nothing but routing.
//!
//! A client that stops reading is dropped once [`CLIENT_BACKLOG`] messages
//! wait for it, rather than slowing its node down: it re-attaches with
//! `since`, as on every other transport.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::sync::mpsc;

use crate::cloud::{Cloud, CloudError, Verified};
use crate::protocol::{ToNode, ToRelay};
use orrery_transport::listener::channel::refusal;

/// How long a token's verification is reused.
pub const VERIFY_TTL: Duration = Duration::from_secs(60);

/// How many messages may wait for one client before it is dropped.
pub const CLIENT_BACKLOG: usize = 4096;

/// How long a node has to answer the challenge, and a client to say `Hello`.
const HANDSHAKE_WAIT: Duration = Duration::from_secs(10);

/// How the relay is set up.
#[derive(Clone, Debug)]
pub struct RelayConfig {
    /// The control plane it asks about tokens and tells about presence.
    pub cloud_url: String,
    /// Its bearer for `/relay/*` (the control plane's `RELAY_TOKEN`).
    pub relay_token: String,
    /// How often it pings each node (and how a dead one is noticed).
    pub ping: Duration,
}

impl RelayConfig {
    /// A relay in front of `cloud_url`, with the default ping.
    #[must_use]
    pub fn new(cloud_url: impl Into<String>, relay_token: impl Into<String>) -> Self {
        Self {
            cloud_url: cloud_url.into(),
            relay_token: relay_token.into(),
            ping: Duration::from_secs(25),
        }
    }
}

/// One connected node.
struct NodeConn {
    account_id: String,
    generation: u64,
    tx: mpsc::UnboundedSender<String>,
    clients: Mutex<HashMap<u64, mpsc::Sender<Option<String>>>>,
    /// Close this node's socket (the machine was removed, or a test).
    kick: tokio::sync::Notify,
}

impl NodeConn {
    fn send(&self, message: &ToNode) -> bool {
        serde_json::to_string(message)
            .ok()
            .is_some_and(|text| self.tx.send(text).is_ok())
    }
}

struct Inner {
    cloud: Cloud,
    cfg: RelayConfig,
    nodes: Mutex<HashMap<String, Arc<NodeConn>>>,
    verified: Mutex<HashMap<String, (Verified, Instant)>>,
    next: AtomicU64,
}

/// The relay's state; cheap to clone.
#[derive(Clone)]
pub struct Relay(Arc<Inner>);

impl std::fmt::Debug for Relay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Relay")
            .field("cloud", &self.0.cfg.cloud_url)
            .field("nodes", &self.online())
            .finish_non_exhaustive()
    }
}

impl Relay {
    /// A relay with no node connected yet.
    #[must_use]
    pub fn new(cfg: RelayConfig) -> Self {
        Self(Arc::new(Inner {
            cloud: Cloud::new(&cfg.cloud_url),
            cfg,
            nodes: Mutex::default(),
            verified: Mutex::default(),
            next: AtomicU64::new(1),
        }))
    }

    /// The machines connected right now.
    #[must_use]
    pub fn online(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.0.nodes.lock().expect("nodes").keys().cloned().collect();
        ids.sort();
        ids
    }

    /// Every route (module docs).
    pub fn router(&self) -> Router {
        Router::new()
            .route("/health", get(|| async { axum::Json(serde_json::json!({ "ok": true })) }))
            .route("/info", get(info))
            .route("/node", get(node_upgrade))
            .route("/client/:machine", get(client_default))
            .route("/client/:machine/:session", get(client_upgrade))
            .route("/hint", post(hint))
            .with_state(self.clone())
    }

    /// Close a node's socket. It is told nothing more: a node dials again
    /// (`link`), so this is a reconnect, not a ban; revoking its token at
    /// the control plane is the ban. False when it is not connected.
    pub fn disconnect(&self, machine_id: &str) -> bool {
        let node = self.0.nodes.lock().expect("nodes").get(machine_id).cloned();
        node.is_some_and(|n| {
            n.kick.notify_one();
            true
        })
    }

    fn next(&self) -> u64 {
        self.0.next.fetch_add(1, Ordering::SeqCst)
    }

    /// Who holds `token`, from the cache or the control plane.
    async fn verify(&self, token: &str) -> Result<Verified, CloudError> {
        if let Some((v, at)) = self.0.verified.lock().expect("verified").get(token)
            && at.elapsed() < VERIFY_TTL
        {
            return Ok(v.clone());
        }
        let v = self.0.cloud.verify(&self.0.cfg.relay_token, token).await?;
        let mut cache = self.0.verified.lock().expect("verified");
        cache.retain(|_, (_, at)| at.elapsed() < VERIFY_TTL);
        cache.insert(token.to_owned(), (v.clone(), Instant::now()));
        Ok(v)
    }

    fn presence(&self, machine_id: String, online: bool) {
        let relay = self.clone();
        tokio::spawn(async move {
            if let Err(e) = relay
                .0
                .cloud
                .presence(&relay.0.cfg.relay_token, &machine_id, online)
                .await
            {
                tracing::warn!(%machine_id, online, error = %e, "presence not reported");
            }
        });
    }
}

/// A running relay.
#[derive(Debug)]
pub struct RelayServer {
    addr: SocketAddr,
    tls: bool,
    relay: Relay,
    task: tokio::task::JoinHandle<()>,
}

impl RelayServer {
    /// Where it listens.
    #[must_use]
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// `http://<addr>`, or `https://` when it serves TLS itself.
    #[must_use]
    pub fn url(&self) -> String {
        format!("{}://{}", if self.tls { "https" } else { "http" }, self.addr)
    }

    /// The relay's state.
    #[must_use]
    pub fn relay(&self) -> &Relay {
        &self.relay
    }

    /// Stop listening. Connections already open end with the task.
    pub fn shutdown(self) {
        self.task.abort();
    }
}

/// Listen on `addr`, in plain HTTP (TLS by a reverse proxy, or [`serve_tls`]).
///
/// # Errors
///
/// When the address cannot be bound.
pub async fn serve(addr: SocketAddr, cfg: RelayConfig) -> std::io::Result<RelayServer> {
    let relay = Relay::new(cfg);
    let app = relay.router();
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let addr = listener.local_addr()?;
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(RelayServer { addr, tls: false, relay, task })
}

/// Listen on `addr` with TLS from a PEM certificate chain and key.
///
/// # Errors
///
/// When the address cannot be bound or the files are not a certificate and
/// its key.
pub async fn serve_tls(
    addr: SocketAddr,
    cfg: RelayConfig,
    cert_pem: &std::path::Path,
    key_pem: &std::path::Path,
) -> std::io::Result<RelayServer> {
    use rustls_pki_types::pem::PemObject as _;
    use rustls_pki_types::{CertificateDer, PrivateKeyDer};
    let bad = |what: &std::path::Path, e: &dyn std::fmt::Display| {
        std::io::Error::other(format!("{}: {e}", what.display()))
    };
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(cert_pem)
        .map_err(|e| bad(cert_pem, &e))?
        .collect::<Result<_, _>>()
        .map_err(|e| bad(cert_pem, &e))?;
    let key = PrivateKeyDer::from_pem_file(key_pem).map_err(|e| bad(key_pem, &e))?;
    let _ = rustls::crypto::ring::default_provider().install_default();
    let tls = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| bad(cert_pem, &e))?;
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(tls));

    let relay = Relay::new(cfg);
    let app = relay.router();
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let addr = listener.local_addr()?;
    let task = tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                continue;
            };
            let acceptor = acceptor.clone();
            let app = app.clone();
            tokio::spawn(async move {
                let Ok(stream) = acceptor.accept(tcp).await else {
                    return;
                };
                let service = hyper::service::service_fn(move |req: hyper::Request<hyper::body::Incoming>| {
                    let mut app = app.clone();
                    async move {
                        use tower_service::Service as _;
                        app.call(req.map(axum::body::Body::new)).await
                    }
                });
                let _ = hyper_util::server::conn::auto::Builder::new(
                    hyper_util::rt::TokioExecutor::new(),
                )
                .serve_connection_with_upgrades(hyper_util::rt::TokioIo::new(stream), service)
                .await;
            });
        }
    });
    Ok(RelayServer { addr, tls: true, relay, task })
}

// ---------------------------------------------------------------- routes

async fn info(State(relay): State<Relay>) -> Response {
    axum::Json(serde_json::json!({
        "cloud_url": relay.0.cfg.cloud_url,
        "version": env!("CARGO_PKG_VERSION"),
    }))
    .into_response()
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
}

fn refuse(status: StatusCode, why: impl Into<String>) -> Response {
    (status, why.into()).into_response()
}

async fn node_upgrade(
    State(relay): State<Relay>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let Some(token) = bearer(&headers) else {
        return refuse(
            StatusCode::UNAUTHORIZED,
            "a node connects with its node token: pair it with `orrery node join <relay>`",
        );
    };
    let v = match relay.verify(&token).await {
        Ok(v) => v,
        Err(e) if e.is_unauthorized() => {
            return refuse(
                StatusCode::UNAUTHORIZED,
                "the node token was not accepted (revoked or expired): pair again with `orrery node join <relay>`",
            );
        }
        Err(e) => return refuse(StatusCode::BAD_GATEWAY, format!("the relay could not check the token: {e}")),
    };
    let (Some(machine_id), Some(public_key)) = (v.machine_id.clone(), v.public_key.clone()) else {
        return refuse(
            StatusCode::FORBIDDEN,
            "this is not a node token, or its machine has no paired key: `/node` is for nodes (`orrery node join`)",
        );
    };
    if v.scope != "node" {
        return refuse(StatusCode::FORBIDDEN, "`/node` takes a node token, not a client's");
    }
    ws.on_upgrade(move |socket| node_socket(relay, socket, machine_id, v.account_id, public_key))
}

fn nonce() -> String {
    use ring::rand::SecureRandom as _;
    let mut bytes = [0u8; 32];
    let _ = ring::rand::SystemRandom::new().fill(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn b64(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    base64::engine::general_purpose::STANDARD
        .decode(s)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s))
        .ok()
}

/// Whether `signature` is `public_key`'s over the challenge.
fn signed(public_key: &str, machine_id: &str, nonce: &str, signature: &str) -> bool {
    let (Some(pk), Some(sig)) = (b64(public_key), b64(signature)) else {
        return false;
    };
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, pk)
        .verify(crate::challenge_message(machine_id, nonce).as_bytes(), &sig)
        .is_ok()
}

async fn node_socket(
    relay: Relay,
    socket: WebSocket,
    machine_id: String,
    account_id: String,
    public_key: String,
) {
    let (mut sink, mut stream) = socket.split();
    let challenge = nonce();
    let text = serde_json::to_string(&ToNode::Challenge {
        nonce: challenge.clone(),
    })
    .unwrap_or_default();
    if sink.send(Message::Text(text)).await.is_err() {
        return;
    }
    let answered = tokio::time::timeout(HANDSHAKE_WAIT, async {
        while let Some(Ok(message)) = stream.next().await {
            if let Message::Text(text) = message {
                return serde_json::from_str::<ToRelay>(&text).ok();
            }
        }
        None
    })
    .await;
    let Ok(Some(ToRelay::Auth { signature })) = answered else {
        let _ = sink.send(Message::Close(None)).await;
        return;
    };
    if !signed(&public_key, &machine_id, &challenge, &signature) {
        tracing::warn!(%machine_id, "a node failed the challenge");
        let _ = sink
            .send(Message::Close(Some(axum::extract::ws::CloseFrame {
                code: 4401,
                reason: "the signature is not this machine's key".into(),
            })))
            .await;
        return;
    }
    let welcome = serde_json::to_string(&ToNode::Welcome {
        machine_id: machine_id.clone(),
    })
    .unwrap_or_default();
    if sink.send(Message::Text(welcome)).await.is_err() {
        return;
    }

    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let conn = Arc::new(NodeConn {
        account_id,
        generation: relay.next(),
        tx,
        clients: Mutex::default(),
        kick: tokio::sync::Notify::new(),
    });
    let replaced = relay
        .0
        .nodes
        .lock()
        .expect("nodes")
        .insert(machine_id.clone(), Arc::clone(&conn));
    if let Some(old) = replaced {
        // Its clients go with it; they re-attach to this one.
        old.clients.lock().expect("clients").clear();
    }
    relay.presence(machine_id.clone(), true);
    tracing::info!(%machine_id, "node online");

    let ping = relay.0.cfg.ping;
    let kicked = Arc::clone(&conn);
    let writer = tokio::spawn(async move {
        let mut tick = tokio::time::interval(ping);
        tick.tick().await;
        loop {
            tokio::select! {
                message = rx.recv() => match message {
                    Some(text) => if sink.send(Message::Text(text)).await.is_err() { break },
                    None => break,
                },
                _ = tick.tick() => if sink.send(Message::Ping(Vec::new())).await.is_err() { break },
                () = kicked.kick.notified() => break,
            }
        }
        let _ = sink.send(Message::Close(None)).await;
    });

    while let Some(Ok(message)) = stream.next().await {
        let text = match message {
            Message::Text(text) => text,
            Message::Close(_) => break,
            _ => continue,
        };
        match serde_json::from_str::<ToRelay>(&text) {
            Ok(ToRelay::Data { ch, body }) => {
                let client = conn.clients.lock().expect("clients").get(&ch).cloned();
                if let Some(client) = client
                    && client.try_send(Some(body)).is_err()
                {
                    // Too far behind: dropped, not waited for.
                    conn.clients.lock().expect("clients").remove(&ch);
                    let _ = conn.send(&ToNode::Close { ch });
                }
            }
            Ok(ToRelay::Close { ch }) => {
                let client = conn.clients.lock().expect("clients").remove(&ch);
                if let Some(client) = client {
                    let _ = client.try_send(None);
                }
            }
            Ok(ToRelay::Auth { .. }) | Err(_) => {}
        }
    }

    writer.abort();
    conn.clients.lock().expect("clients").clear();
    let still_mine = {
        let mut nodes = relay.0.nodes.lock().expect("nodes");
        let mine = nodes
            .get(&machine_id)
            .is_some_and(|c| c.generation == conn.generation);
        if mine {
            nodes.remove(&machine_id);
        }
        mine
    };
    if still_mine {
        relay.presence(machine_id.clone(), false);
        tracing::info!(%machine_id, "node offline");
    }
}

type ClientSink = futures_util::stream::SplitSink<WebSocket, Message>;

/// A refused acknowledgement, then the close.
async fn say_no(sink: &mut ClientSink, why: String) {
    let _ = sink.send(Message::Text(refusal(why))).await;
    let _ = sink.send(Message::Close(None)).await;
}

#[derive(Debug, Default, Deserialize)]
struct ClientQuery {
    #[serde(default)]
    token: Option<String>,
}

/// A client that names its token on the upgrade (`Authorization: Bearer`, or
/// `?token=`) is checked before the WebSocket opens: a refused token or an
/// offline machine is an HTTP error with what to do, not an open socket
/// that closes at once. A token only in the `Hello` (a browser that can set
/// neither) is checked after the upgrade, as before.
async fn precheck(
    relay: &Relay,
    token: Option<&str>,
    machine: &str,
    session: Option<&str>,
) -> Option<Response> {
    let token = token?;
    let who = match relay.verify(token).await {
        Ok(v) if v.scope == "client" || v.scope == "web" => v,
        Ok(_) => {
            return Some(refuse(
                StatusCode::FORBIDDEN,
                "a node token cannot attach as a client: use `orrery login <relay>`",
            ));
        }
        Err(e) if e.is_unauthorized() => {
            return Some(refuse(
                StatusCode::UNAUTHORIZED,
                "your client token was not accepted (revoked or expired): sign in again with `orrery login <relay>`",
            ));
        }
        Err(e) => {
            return Some(refuse(
                StatusCode::BAD_GATEWAY,
                format!("the relay could not check your token: {e}"),
            ));
        }
    };
    if let Some(why) = who.bound_elsewhere(machine, session) {
        return Some(refuse(StatusCode::FORBIDDEN, why));
    }
    let online = relay
        .0
        .nodes
        .lock()
        .expect("nodes")
        .get(machine)
        .is_some_and(|n| n.account_id == who.account_id);
    (!online).then(|| {
        refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            format!(
                "machine `{machine}` is offline (no node of yours is connected to this relay as it): start it there with `orrery node up`; `orrery machines` lists yours"
            ),
        )
    })
}

async fn client_default(
    State(relay): State<Relay>,
    Path(machine): Path<String>,
    headers: HeaderMap,
    Query(query): Query<ClientQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let token = bearer(&headers).or(query.token);
    if let Some(refused) = precheck(&relay, token.as_deref(), &machine, None).await {
        return refused;
    }
    ws.on_upgrade(move |socket| client_socket(relay, socket, machine, None, token))
}

async fn client_upgrade(
    State(relay): State<Relay>,
    Path((machine, session)): Path<(String, String)>,
    headers: HeaderMap,
    Query(query): Query<ClientQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let token = bearer(&headers).or(query.token);
    let session = Some(session).filter(|s| !s.trim().is_empty());
    if let Some(refused) = precheck(&relay, token.as_deref(), &machine, session.as_deref()).await {
        return refused;
    }
    ws.on_upgrade(move |socket| client_socket(relay, socket, machine, session, token))
}

async fn client_socket(
    relay: Relay,
    socket: WebSocket,
    machine: String,
    session: Option<String>,
    token: Option<String>,
) {
    let (mut sink, mut stream) = socket.split();
    let first = tokio::time::timeout(HANDSHAKE_WAIT, async {
        while let Some(Ok(message)) = stream.next().await {
            match message {
                Message::Text(text) => return Some(text),
                Message::Binary(bytes) => return String::from_utf8(bytes).ok(),
                Message::Close(_) => return None,
                _ => {}
            }
        }
        None
    })
    .await;
    let Ok(Some(hello_text)) = first else {
        return;
    };
    let mut hello: serde_json::Value = match serde_json::from_str(&hello_text) {
        Ok(v @ serde_json::Value::Object(_)) => v,
        _ => {
            return say_no(&mut sink, "the first message must be a Hello (harness decision 0045)".into()).await;
        }
    };
    let token = token.or_else(|| hello["token"].as_str().map(str::to_owned));
    let Some(token) = token.filter(|t| !t.trim().is_empty()) else {
        return say_no(&mut sink, 
            "the relay needs your client token: sign in with `orrery login <relay>`".into(),
        )
        .await;
    };
    let who = match relay.verify(&token).await {
        Ok(v) if v.scope == "client" || v.scope == "web" => v,
        Ok(_) => {
            return say_no(&mut sink, "a node token cannot attach as a client: use `orrery login <relay>`".into()).await;
        }
        Err(e) if e.is_unauthorized() => {
            return say_no(&mut sink, 
                "your client token was not accepted (revoked or expired): sign in again with `orrery login <relay>`".into(),
            )
            .await;
        }
        Err(e) => return say_no(&mut sink, format!("the relay could not check your token: {e}")).await,
    };
    if let Some(why) = who.bound_elsewhere(&machine, session.as_deref()) {
        return say_no(&mut sink, why).await;
    }
    let node = relay
        .0
        .nodes
        .lock()
        .expect("nodes")
        .get(&machine)
        .cloned()
        .filter(|n| n.account_id == who.account_id);
    let Some(node) = node else {
        return say_no(&mut sink, format!(
            "machine `{machine}` is offline (no node of yours is connected to this relay as it): start it there with `orrery node up`; `orrery machines` lists yours"
        ))
        .await;
    };
    // The one thing the relay changes: a control plane credential does not
    // travel to the machine (module docs).
    let body = match hello.as_object_mut().and_then(|o| o.remove("token")) {
        Some(_) => serde_json::to_string(&hello).unwrap_or(hello_text),
        None => hello_text,
    };

    let ch = relay.next();
    let (to_client, mut from_node) = mpsc::channel::<Option<String>>(CLIENT_BACKLOG);
    node.clients.lock().expect("clients").insert(ch, to_client);
    if !node.send(&ToNode::Open { ch, session }) || !node.send(&ToNode::Data { ch, body }) {
        node.clients.lock().expect("clients").remove(&ch);
        return say_no(&mut sink, format!("machine `{machine}` went offline as you connected; try again")).await;
    }

    loop {
        tokio::select! {
            message = stream.next() => match message {
                Some(Ok(Message::Text(text))) => {
                    if !node.send(&ToNode::Data { ch, body: text }) { break }
                }
                Some(Ok(Message::Binary(bytes))) => {
                    if let Ok(text) = String::from_utf8(bytes)
                        && !node.send(&ToNode::Data { ch, body: text })
                    {
                        break;
                    }
                }
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
            message = from_node.recv() => match message {
                Some(Some(text)) => if sink.send(Message::Text(text)).await.is_err() { break },
                // The node closed this channel, or went away.
                Some(None) | None => break,
            },
        }
    }
    node.clients.lock().expect("clients").remove(&ch);
    let _ = node.send(&ToNode::Close { ch });
    let _ = sink.send(Message::Close(None)).await;
}

#[derive(Debug, Deserialize)]
struct Hint {
    machine_id: String,
    #[serde(default = "config")]
    what: String,
}

fn config() -> String {
    "config".to_owned()
}

/// `POST /hint`: the control plane tells a node to fetch something now.
async fn hint(State(relay): State<Relay>, headers: HeaderMap, body: axum::Json<Hint>) -> Response {
    if bearer(&headers).as_deref() != Some(relay.0.cfg.relay_token.as_str()) {
        return refuse(StatusCode::UNAUTHORIZED, "`/hint` takes the relay token");
    }
    let node = relay.0.nodes.lock().expect("nodes").get(&body.machine_id).cloned();
    match node {
        Some(node) if node.send(&ToNode::Hint { what: body.0.what }) => {
            axum::Json(serde_json::json!({ "sent": true })).into_response()
        }
        _ => refuse(StatusCode::NOT_FOUND, "that machine is not connected"),
    }
}
