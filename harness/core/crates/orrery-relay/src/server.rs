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
//! `since`, as on every other transport. A node that stops reading drops the
//! client whose message found [`NODE_BACKLOG`] already waiting.
//!
//! # Limits
//!
//! [`Limits`], all configurable (`orrery-relay --help`) and shown by
//! `GET /info`. A socket closed for breaking one gets a close frame with a
//! code and a reason that names the limit and the setting that moves it:
//!
//! | Limit | Default | When broken |
//! |---|---|---|
//! | message size | 16 MiB | close [`CLOSE_TOO_BIG`] (`1009`); over twice that, the connection is cut |
//! | messages a second from a client / a node | 100 / 2000 (burst ×2) | close [`CLOSE_RATE`] (`4429`) |
//! | clients per (machine, session) | 32 | refused at attach |
//! | sessions per node socket | 64 | refused at attach |
//! | sockets per address | 64 | `429` before the upgrade |
//! | new sockets per address per minute | 120 | `429` with `Retry-After`, before the upgrade |
//! | `Hello` / challenge answer | 10 s | close [`CLOSE_TIMEOUT`] (`4408`) |
//! | idle (nothing heard; pinged every `ping`) | 90 s | close [`CLOSE_TIMEOUT`] (`4408`) |
//!
//! Verifications are cached for [`VERIFY_TTL`], refusals included (a junk
//! token costs the control plane one call a minute, not one per attempt).

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Path, Query, State};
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

/// How long a token's verification (or refusal) is reused.
pub const VERIFY_TTL: Duration = Duration::from_secs(60);

/// How many verifications the cache holds before it is emptied.
const VERIFY_CACHE_MAX: usize = 10_000;

/// How many messages may wait for one client before it is dropped.
pub const CLIENT_BACKLOG: usize = 4096;

/// How many messages may wait for one node before the client sending is dropped.
pub const NODE_BACKLOG: usize = 8192;

/// Close code: too many messages a second.
pub const CLOSE_RATE: u16 = 4429;
/// Close code: no `Hello` (or challenge answer) in time, or idle too long.
pub const CLOSE_TIMEOUT: u16 = 4408;
/// Close code: a message over the size limit (RFC 6455 "message too big").
pub const CLOSE_TOO_BIG: u16 = 1009;

/// What the relay allows each socket (module docs, "Limits"). A count or a
/// rate of `0` turns that limit off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The largest message (and frame) a client or a node may send, in bytes.
    pub max_message_bytes: usize,
    /// Messages a second one client socket may send (bursts of twice that).
    pub client_rate: u32,
    /// Messages a second one node socket may send (it carries every client).
    pub node_rate: u32,
    /// Clients attached to one (machine, session) through this relay.
    pub clients_per_session: usize,
    /// Distinct sessions open on one node socket.
    pub sessions_per_node: usize,
    /// Open sockets (nodes and clients) from one address.
    pub connections_per_ip: usize,
    /// New sockets (nodes and clients) one address may open a minute, bursts
    /// of the same: a reconnect loop or a scan is refused before the upgrade.
    pub connects_per_minute: u32,
    /// How long a client has to say `Hello`, and a node to answer the challenge.
    pub hello_timeout: Duration,
    /// A socket that sends nothing (not even a pong) this long is closed.
    pub idle_timeout: Duration,
    /// Count addresses by the last `X-Forwarded-For` hop (behind a proxy that
    /// sets it, as Caddy does), not by the peer.
    pub trust_forwarded: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_message_bytes: 16 << 20,
            client_rate: 100,
            node_rate: 2000,
            clients_per_session: 32,
            sessions_per_node: 64,
            connections_per_ip: 64,
            connects_per_minute: 120,
            hello_timeout: Duration::from_secs(10),
            idle_timeout: Duration::from_secs(90),
            trust_forwarded: false,
        }
    }
}

impl Limits {
    /// As `GET /info` shows them.
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "max_message_bytes": self.max_message_bytes,
            "client_msgs_per_sec": self.client_rate,
            "node_msgs_per_sec": self.node_rate,
            "clients_per_session": self.clients_per_session,
            "sessions_per_node": self.sessions_per_node,
            "connections_per_ip": self.connections_per_ip,
            "connects_per_minute": self.connects_per_minute,
            "hello_timeout_secs": self.hello_timeout.as_secs(),
            "idle_timeout_secs": self.idle_timeout.as_secs(),
            "trust_forwarded": self.trust_forwarded,
        })
    }
}

/// A token bucket: `rate` a second, bursts of twice that.
struct Bucket {
    rate: f64,
    tokens: f64,
    at: Instant,
}

impl Bucket {
    /// `None` when the rate is `0` (off).
    fn new(rate: u32) -> Option<Self> {
        (rate > 0).then(|| Self {
            rate: f64::from(rate),
            tokens: f64::from(rate) * 2.0,
            at: Instant::now(),
        })
    }

    fn take(&mut self) -> bool {
        let now = Instant::now();
        let burst = self.rate * 2.0;
        self.tokens =
            (self.tokens + now.duration_since(self.at).as_secs_f64() * self.rate).min(burst);
        self.at = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

fn take(bucket: &mut Option<Bucket>) -> bool {
    bucket.as_mut().is_none_or(Bucket::take)
}

fn close(code: u16, reason: impl Into<String>) -> CloseFrame<'static> {
    CloseFrame {
        code,
        reason: reason.into().into(),
    }
}

fn rate_close(rate: u32, who: &str, knob: &str) -> CloseFrame<'static> {
    close(
        CLOSE_RATE,
        format!(
            "too many messages: a {who} may send {rate} a second ({knob}); slow down and reconnect"
        ),
    )
}

fn idle_close(limits: &Limits) -> CloseFrame<'static> {
    close(
        CLOSE_TIMEOUT,
        format!(
            "idle: nothing heard for {} s (RELAY_IDLE_TIMEOUT_SECS); reconnect",
            limits.idle_timeout.as_secs()
        ),
    )
}

/// The size the WebSocket layer cuts a connection at: twice the limit, so a
/// message over the limit is read whole and refused with a reason (a cut
/// leaves unread bytes, and the peer sees a reset instead of the close frame).
fn hard_cap(limits: &Limits) -> usize {
    limits.max_message_bytes.saturating_mul(2)
}

fn too_big(limits: &Limits) -> CloseFrame<'static> {
    close(
        CLOSE_TOO_BIG,
        format!(
            "message too big: at most {} bytes (RELAY_MAX_MESSAGE_BYTES)",
            limits.max_message_bytes
        ),
    )
}

/// What a read error closes the socket with: [`CLOSE_TOO_BIG`] when the
/// message was over the size limit, nothing otherwise.
fn read_close(e: axum::Error, limits: &Limits) -> Option<CloseFrame<'static>> {
    use tokio_tungstenite::tungstenite::Error as WsError;
    let inner = e.into_inner();
    let too_big = inner
        .downcast_ref::<WsError>()
        .is_some_and(|e| matches!(e, WsError::Capacity(_)));
    too_big.then(|| self::too_big(limits))
}

/// SHA-256: the verification cache's key, and secrets compared in constant time.
fn digest(s: &str) -> [u8; 32] {
    let d = ring::digest::digest(&ring::digest::SHA256, s.as_bytes());
    let mut out = [0u8; 32];
    out.copy_from_slice(d.as_ref());
    out
}

/// Whether two secrets are equal, in time that does not depend on where they differ.
fn same_secret(a: &str, b: &str) -> bool {
    digest(a)
        .iter()
        .zip(digest(b).iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

/// How the relay is set up.
#[derive(Clone, Debug)]
pub struct RelayConfig {
    /// The control plane it asks about tokens and tells about presence.
    pub cloud_url: String,
    /// The control plane's address as clients reach it, for `GET /info`
    /// (`orrery login <relay>`, `orrery node join <relay>`). `None`: `cloud_url`.
    /// Set when the relay reaches the cloud on a private address, as in the
    /// one-image compose (`http://cloud:8787` inside, `https://<domain>` outside).
    pub public_cloud_url: Option<String>,
    /// Its bearer for `/relay/*` (the control plane's `RELAY_TOKEN`).
    pub relay_token: String,
    /// How often it pings each node and client (and how a dead one is noticed).
    pub ping: Duration,
    /// What each socket is allowed (module docs, "Limits").
    pub limits: Limits,
}

impl RelayConfig {
    /// A relay in front of `cloud_url`, with the default ping.
    #[must_use]
    pub fn new(cloud_url: impl Into<String>, relay_token: impl Into<String>) -> Self {
        Self {
            cloud_url: cloud_url.into(),
            public_cloud_url: None,
            relay_token: relay_token.into(),
            ping: Duration::from_secs(25),
            limits: Limits::default(),
        }
    }
}

/// One client attached through a node's socket.
struct Attached {
    tx: mpsc::Sender<Option<String>>,
    /// The session its path named (`""` for the node's default).
    session: String,
}

/// One connected node.
struct NodeConn {
    account_id: String,
    generation: u64,
    tx: mpsc::Sender<String>,
    clients: Mutex<HashMap<u64, Attached>>,
    /// Close this node's socket (the machine was removed, a limit, or a test).
    kick: tokio::sync::Notify,
    /// The close frame the writer sends when kicked.
    closing: Mutex<Option<CloseFrame<'static>>>,
}

impl NodeConn {
    /// False when the node is gone or [`NODE_BACKLOG`] messages already wait for it.
    fn send(&self, message: &ToNode) -> bool {
        serde_json::to_string(message)
            .ok()
            .is_some_and(|text| self.tx.try_send(text).is_ok())
    }

    fn client(&self, ch: u64) -> Option<mpsc::Sender<Option<String>>> {
        self.clients
            .lock()
            .expect("clients")
            .get(&ch)
            .map(|a| a.tx.clone())
    }
}

/// A verification, or the control plane's refusal, as cached.
#[derive(Clone)]
enum Checked {
    Ok(Verified),
    Refused,
}

struct Inner {
    cloud: Cloud,
    cfg: RelayConfig,
    nodes: Mutex<HashMap<String, Arc<NodeConn>>>,
    /// By the token's SHA-256: no token is held in memory past its call.
    verified: Mutex<HashMap<[u8; 32], (Checked, Instant)>>,
    /// Open sockets per address.
    per_ip: Mutex<HashMap<IpAddr, usize>>,
    /// New sockets per address: a token bucket (tokens, last refill).
    connects: Mutex<HashMap<IpAddr, (f64, Instant)>>,
    next: AtomicU64,
}

/// One address's socket, counted while it is open.
struct IpSlot {
    relay: Relay,
    ip: IpAddr,
}

impl Drop for IpSlot {
    fn drop(&mut self) {
        let mut per_ip = self.relay.0.per_ip.lock().expect("per_ip");
        if let Some(n) = per_ip.get_mut(&self.ip) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                per_ip.remove(&self.ip);
            }
        }
    }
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
            per_ip: Mutex::default(),
            connects: Mutex::default(),
            next: AtomicU64::new(1),
        }))
    }

    /// The machines connected right now.
    #[must_use]
    pub fn online(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .0
            .nodes
            .lock()
            .expect("nodes")
            .keys()
            .cloned()
            .collect();
        ids.sort();
        ids
    }

    /// Every route (module docs).
    pub fn router(&self) -> Router {
        Router::new()
            .route(
                "/health",
                get(|| async { axum::Json(serde_json::json!({ "ok": true })) }),
            )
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

    /// The limits it enforces.
    #[must_use]
    pub fn limits(&self) -> &Limits {
        &self.0.cfg.limits
    }

    /// Who holds `token`, from the cache or the control plane. A refusal is
    /// cached as long as an answer; a failure to ask is not.
    async fn verify(&self, token: &str) -> Result<Verified, CloudError> {
        let key = digest(token);
        if let Some((checked, at)) = self.0.verified.lock().expect("verified").get(&key)
            && at.elapsed() < VERIFY_TTL
        {
            return match checked {
                Checked::Ok(v) => Ok(v.clone()),
                Checked::Refused => Err(CloudError::Api {
                    status: 401,
                    code: "unauthorized".into(),
                    message: "unknown, revoked or expired token".into(),
                }),
            };
        }
        let answer = self.0.cloud.verify(&self.0.cfg.relay_token, token).await;
        let checked = match &answer {
            Ok(v) => Checked::Ok(v.clone()),
            Err(e) if e.is_unauthorized() => Checked::Refused,
            Err(_) => return answer,
        };
        let mut cache = self.0.verified.lock().expect("verified");
        if cache.len() >= VERIFY_CACHE_MAX {
            cache.retain(|_, (_, at)| at.elapsed() < VERIFY_TTL);
            if cache.len() >= VERIFY_CACHE_MAX {
                cache.clear();
            }
        }
        cache.insert(key, (checked, Instant::now()));
        answer
    }

    /// The address a socket counts against: the peer, or the last
    /// `X-Forwarded-For` hop when the relay trusts its proxy.
    fn address(&self, peer: Option<SocketAddr>, headers: &HeaderMap) -> Option<IpAddr> {
        if self.0.cfg.limits.trust_forwarded
            && let Some(ip) = headers
                .get_all("x-forwarded-for")
                .iter()
                .filter_map(|v| v.to_str().ok())
                .flat_map(|v| v.split(','))
                .next_back()
                .and_then(|hop| hop.trim().parse::<IpAddr>().ok())
        {
            return Some(ip);
        }
        peer.map(|p| p.ip())
    }

    /// One more new socket from `ip` this minute, or how long to wait
    /// (`limits.connects_per_minute`; `0` is off).
    fn connect_rate(&self, ip: IpAddr) -> Result<(), Duration> {
        let per_minute = self.0.cfg.limits.connects_per_minute;
        if per_minute == 0 {
            return Ok(());
        }
        let cap = f64::from(per_minute);
        let per_sec = cap / 60.0;
        let now = Instant::now();
        let mut connects = self.0.connects.lock().expect("connects");
        if connects.len() > 50_000 {
            // Full buckets carry no state: forget them.
            connects
                .retain(|_, (t, at)| *t + now.duration_since(*at).as_secs_f64() * per_sec < cap);
        }
        let (tokens, at) = connects.entry(ip).or_insert((cap, now));
        let refilled = (*tokens + now.duration_since(*at).as_secs_f64() * per_sec).min(cap);
        *at = now;
        if refilled >= 1.0 {
            *tokens = refilled - 1.0;
            Ok(())
        } else {
            *tokens = refilled;
            Err(Duration::from_secs_f64((1.0 - refilled) / per_sec))
        }
    }

    /// A slot for one more socket from `ip`, or why not (a `429`, with the
    /// seconds to wait when it was the connection rate).
    fn admit(&self, ip: Option<IpAddr>) -> Result<Option<IpSlot>, Refusal> {
        let Some(ip) = ip else {
            return Ok(None);
        };
        if let Err(wait) = self.connect_rate(ip) {
            let secs = wait.as_secs().max(1);
            return Err(Refusal {
                why: format!(
                    "too many new connections from your address: {} a minute (RELAY_MAX_CONNECTS_PER_MINUTE); wait {secs} s and try again",
                    self.0.cfg.limits.connects_per_minute
                ),
                retry_after: Some(secs),
            });
        }
        let max = self.0.cfg.limits.connections_per_ip;
        if max == 0 {
            return Ok(None);
        }
        let mut per_ip = self.0.per_ip.lock().expect("per_ip");
        let n = per_ip.entry(ip).or_insert(0);
        if *n >= max {
            return Err(Refusal {
                why: format!(
                    "too many connections from your address: {max} open (RELAY_MAX_CONNECTIONS_PER_IP); close some and try again"
                ),
                retry_after: None,
            });
        }
        *n += 1;
        Ok(Some(IpSlot {
            relay: self.clone(),
            ip,
        }))
    }

    /// Why one more client may not attach to `session` on this node, if it may not.
    fn full(
        &self,
        clients: &HashMap<u64, Attached>,
        machine: &str,
        session: &str,
    ) -> Option<String> {
        let limits = &self.0.cfg.limits;
        let here = clients.values().filter(|a| a.session == session).count();
        if limits.clients_per_session > 0 && here >= limits.clients_per_session {
            return Some(format!(
                "session `{session}` on `{machine}` already has {here} clients through this relay, the most it takes (RELAY_MAX_CLIENTS_PER_SESSION); close one and attach again"
            ));
        }
        let open: HashSet<&str> = clients.values().map(|a| a.session.as_str()).collect();
        if limits.sessions_per_node > 0 && here == 0 && open.len() >= limits.sessions_per_node {
            return Some(format!(
                "machine `{machine}` already has {} sessions open through this relay, the most it takes (RELAY_MAX_SESSIONS_PER_NODE); close one and attach again",
                open.len()
            ));
        }
        None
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
        format!(
            "{}://{}",
            if self.tls { "https" } else { "http" },
            self.addr
        )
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
        let _ = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });
    Ok(RelayServer {
        addr,
        tls: false,
        relay,
        task,
    })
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
            let Ok((tcp, peer)) = listener.accept().await else {
                continue;
            };
            let acceptor = acceptor.clone();
            let app = app.clone();
            tokio::spawn(async move {
                let Ok(stream) = acceptor.accept(tcp).await else {
                    return;
                };
                let service = hyper::service::service_fn(
                    move |req: hyper::Request<hyper::body::Incoming>| {
                        let mut app = app.clone();
                        let mut req = req.map(axum::body::Body::new);
                        req.extensions_mut().insert(ConnectInfo(peer));
                        async move {
                            use tower_service::Service as _;
                            app.call(req).await
                        }
                    },
                );
                let _ = hyper_util::server::conn::auto::Builder::new(
                    hyper_util::rt::TokioExecutor::new(),
                )
                .serve_connection_with_upgrades(hyper_util::rt::TokioIo::new(stream), service)
                .await;
            });
        }
    });
    Ok(RelayServer {
        addr,
        tls: true,
        relay,
        task,
    })
}

// ---------------------------------------------------------------- routes

async fn info(State(relay): State<Relay>) -> Response {
    axum::Json(serde_json::json!({
        "cloud_url": relay.0.cfg.public_cloud_url.as_deref().unwrap_or(&relay.0.cfg.cloud_url),
        "version": env!("CARGO_PKG_VERSION"),
        "limits": relay.limits().to_json(),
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

/// Why an address may not open one more socket: a `429` before the upgrade.
struct Refusal {
    why: String,
    /// Seconds until the connection rate lets it in (`Retry-After`).
    retry_after: Option<u64>,
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let mut resp = refuse(StatusCode::TOO_MANY_REQUESTS, self.why);
        if let Some(secs) = self.retry_after
            && let Ok(v) = axum::http::HeaderValue::from_str(&secs.to_string())
        {
            resp.headers_mut()
                .insert(axum::http::header::RETRY_AFTER, v);
        }
        resp
    }
}

async fn node_upgrade(
    State(relay): State<Relay>,
    peer: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let slot = match relay.admit(relay.address(peer.map(|p| p.0), &headers)) {
        Ok(slot) => slot,
        Err(refusal) => return refusal.into_response(),
    };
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
        Err(e) => {
            return refuse(
                StatusCode::BAD_GATEWAY,
                format!("the relay could not check the token: {e}"),
            );
        }
    };
    let (Some(machine_id), Some(public_key)) = (v.machine_id.clone(), v.public_key.clone()) else {
        return refuse(
            StatusCode::FORBIDDEN,
            "this is not a node token, or its machine has no paired key: `/node` is for nodes (`orrery node join`)",
        );
    };
    if v.scope != "node" {
        return refuse(
            StatusCode::FORBIDDEN,
            "`/node` takes a node token, not a client's",
        );
    }
    let max = hard_cap(relay.limits());
    ws.max_message_size(max)
        .max_frame_size(max)
        .on_upgrade(move |socket| async move {
            node_socket(relay, socket, machine_id, v.account_id, public_key).await;
            drop(slot);
        })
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
    let limits = relay.limits().clone();
    let answered = tokio::time::timeout(limits.hello_timeout, async {
        while let Some(Ok(message)) = stream.next().await {
            if let Message::Text(text) = message {
                return serde_json::from_str::<ToRelay>(&text).ok();
            }
        }
        None
    })
    .await;
    let signature = match answered {
        Ok(Some(ToRelay::Auth { signature })) => signature,
        Ok(_) => {
            let _ = sink.send(Message::Close(None)).await;
            return;
        }
        Err(_) => {
            let why = format!(
                "no answer to the challenge within {} s (RELAY_HELLO_TIMEOUT_SECS)",
                limits.hello_timeout.as_secs()
            );
            let _ = sink
                .send(Message::Close(Some(close(CLOSE_TIMEOUT, why))))
                .await;
            return;
        }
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

    let (tx, mut rx) = mpsc::channel::<String>(NODE_BACKLOG);
    let conn = Arc::new(NodeConn {
        account_id,
        generation: relay.next(),
        tx,
        clients: Mutex::default(),
        kick: tokio::sync::Notify::new(),
        closing: Mutex::default(),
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
        let frame = kicked.closing.lock().expect("closing").take();
        let _ = sink.send(Message::Close(frame)).await;
    });

    let mut bucket = Bucket::new(limits.node_rate);
    let mut ended: Option<CloseFrame<'static>> = None;
    loop {
        let message = match tokio::time::timeout(limits.idle_timeout, stream.next()).await {
            Err(_) => {
                ended = Some(idle_close(&limits));
                break;
            }
            Ok(Some(Ok(message))) => message,
            Ok(Some(Err(e))) => {
                ended = read_close(e, &limits);
                break;
            }
            Ok(None) => break,
        };
        let text = match message {
            Message::Text(text) => text,
            Message::Close(_) => break,
            _ => continue,
        };
        if text.len() > limits.max_message_bytes {
            ended = Some(too_big(&limits));
            break;
        }
        if !take(&mut bucket) {
            tracing::warn!(%machine_id, "a node sent too many messages");
            ended = Some(rate_close(limits.node_rate, "node", "RELAY_MAX_NODE_RATE"));
            break;
        }
        match serde_json::from_str::<ToRelay>(&text) {
            Ok(ToRelay::Data { ch, body }) => {
                let client = conn.client(ch);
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
                    let _ = client.tx.try_send(None);
                }
            }
            Ok(ToRelay::Auth { .. }) | Err(_) => {}
        }
    }

    if let Some(frame) = ended {
        // The writer owns the sink: it sends the reason, then ends.
        *conn.closing.lock().expect("closing") = Some(frame);
        conn.kick.notify_one();
        let abort = writer.abort_handle();
        if tokio::time::timeout(Duration::from_secs(2), writer)
            .await
            .is_err()
        {
            abort.abort();
        }
        linger(&mut stream).await;
    } else {
        writer.abort();
    }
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
    peer: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
    Query(query): Query<ClientQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let at = Attach {
        machine,
        session: None,
        peer: peer.map(|p| p.0),
        token: query.token,
    };
    client_upgrade_to(relay, at, &headers, ws).await
}

async fn client_upgrade(
    State(relay): State<Relay>,
    Path((machine, session)): Path<(String, String)>,
    peer: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
    Query(query): Query<ClientQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let session = Some(session).filter(|s| !s.trim().is_empty());
    let at = Attach {
        machine,
        session,
        peer: peer.map(|p| p.0),
        token: query.token,
    };
    client_upgrade_to(relay, at, &headers, ws).await
}

/// Where a client asked to go, from where, with the `?token=` it named.
struct Attach {
    machine: String,
    session: Option<String>,
    peer: Option<SocketAddr>,
    token: Option<String>,
}

async fn client_upgrade_to(
    relay: Relay,
    at: Attach,
    headers: &HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let slot = match relay.admit(relay.address(at.peer, headers)) {
        Ok(slot) => slot,
        Err(refusal) => return refusal.into_response(),
    };
    let Attach {
        machine,
        session,
        token,
        ..
    } = at;
    let token = bearer(headers).or(token);
    if let Some(refused) = precheck(&relay, token.as_deref(), &machine, session.as_deref()).await {
        return refused;
    }
    let max = hard_cap(relay.limits());
    ws.max_message_size(max)
        .max_frame_size(max)
        .on_upgrade(move |socket| async move {
            client_socket(relay, socket, machine, session, token).await;
            drop(slot);
        })
}

async fn client_socket(
    relay: Relay,
    socket: WebSocket,
    machine: String,
    session: Option<String>,
    token: Option<String>,
) {
    let (mut sink, mut stream) = socket.split();
    let limits = relay.limits().clone();
    let first = tokio::time::timeout(limits.hello_timeout, async {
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
    let hello_text = match first {
        Ok(Some(text)) => text,
        Ok(None) => return,
        Err(_) => {
            let why = format!(
                "no Hello within {} s (RELAY_HELLO_TIMEOUT_SECS): send it first (harness decision 0045)",
                limits.hello_timeout.as_secs()
            );
            let _ = sink
                .send(Message::Close(Some(close(CLOSE_TIMEOUT, why))))
                .await;
            return;
        }
    };
    let mut hello: serde_json::Value = match serde_json::from_str(&hello_text) {
        Ok(v @ serde_json::Value::Object(_)) => v,
        _ => {
            return say_no(
                &mut sink,
                "the first message must be a Hello (harness decision 0045)".into(),
            )
            .await;
        }
    };
    let token = token.or_else(|| hello["token"].as_str().map(str::to_owned));
    let Some(token) = token.filter(|t| !t.trim().is_empty()) else {
        return say_no(
            &mut sink,
            "the relay needs your client token: sign in with `orrery login <relay>`".into(),
        )
        .await;
    };
    let who = match relay.verify(&token).await {
        Ok(v) if v.scope == "client" || v.scope == "web" => v,
        Ok(_) => {
            return say_no(
                &mut sink,
                "a node token cannot attach as a client: use `orrery login <relay>`".into(),
            )
            .await;
        }
        Err(e) if e.is_unauthorized() => {
            return say_no(&mut sink,
                "your client token was not accepted (revoked or expired): sign in again with `orrery login <relay>`".into(),
            )
            .await;
        }
        Err(e) => {
            return say_no(
                &mut sink,
                format!("the relay could not check your token: {e}"),
            )
            .await;
        }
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
    let full = {
        let mut clients = node.clients.lock().expect("clients");
        let key = session.clone().unwrap_or_default();
        let full = relay.full(&clients, &machine, &key);
        if full.is_none() {
            clients.insert(
                ch,
                Attached {
                    tx: to_client,
                    session: key,
                },
            );
        }
        full
    };
    if let Some(why) = full {
        return say_no(&mut sink, why).await;
    }
    if !node.send(&ToNode::Open { ch, session }) || !node.send(&ToNode::Data { ch, body }) {
        node.clients.lock().expect("clients").remove(&ch);
        return say_no(
            &mut sink,
            format!("machine `{machine}` went offline as you connected; try again"),
        )
        .await;
    }

    let mut bucket = Bucket::new(limits.client_rate);
    let mut ping = tokio::time::interval(relay.0.cfg.ping);
    ping.tick().await;
    let mut heard = Instant::now();
    let mut ended: Option<CloseFrame<'static>> = None;
    loop {
        tokio::select! {
            message = stream.next() => {
                heard = Instant::now();
                let text = match message {
                    Some(Ok(Message::Text(text))) => Some(text),
                    Some(Ok(Message::Binary(bytes))) => String::from_utf8(bytes).ok(),
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(e)) => {
                        ended = read_close(e, &limits);
                        break;
                    }
                    Some(Ok(_)) => None,
                };
                if let Some(text) = text {
                    if text.len() > limits.max_message_bytes {
                        ended = Some(too_big(&limits));
                        break;
                    }
                    if !take(&mut bucket) {
                        ended = Some(rate_close(limits.client_rate, "client", "RELAY_MAX_CLIENT_RATE"));
                        break;
                    }
                    if !node.send(&ToNode::Data { ch, body: text }) {
                        ended = Some(close(1013, format!("machine `{machine}` is not keeping up, or went away; attach again")));
                        break;
                    }
                }
            },
            message = from_node.recv() => match message {
                Some(Some(text)) => if sink.send(Message::Text(text)).await.is_err() { break },
                // The node closed this channel, or went away.
                Some(None) | None => break,
            },
            _ = ping.tick() => {
                if heard.elapsed() >= limits.idle_timeout {
                    ended = Some(idle_close(&limits));
                    break;
                }
                if sink.send(Message::Ping(Vec::new())).await.is_err() { break }
            },
        }
    }
    node.clients.lock().expect("clients").remove(&ch);
    let _ = node.send(&ToNode::Close { ch });
    let reason = ended.is_some();
    let _ = sink.send(Message::Close(ended)).await;
    if reason {
        linger(&mut stream).await;
    }
}

/// After a close with a reason, read until the peer closes too (at most a
/// second): dropping a socket with bytes unread resets it, and the peer would
/// see the reset instead of the reason.
async fn linger(stream: &mut futures_util::stream::SplitStream<WebSocket>) {
    let _ = tokio::time::timeout(Duration::from_secs(1), async {
        while let Some(Ok(message)) = stream.next().await {
            if matches!(message, Message::Close(_)) {
                break;
            }
        }
    })
    .await;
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
    if !bearer(&headers).is_some_and(|t| same_secret(&t, &relay.0.cfg.relay_token)) {
        return refuse(StatusCode::UNAUTHORIZED, "`/hint` takes the relay token");
    }
    let node = relay
        .0
        .nodes
        .lock()
        .expect("nodes")
        .get(&body.machine_id)
        .cloned();
    match node {
        Some(node) if node.send(&ToNode::Hint { what: body.0.what }) => {
            axum::Json(serde_json::json!({ "sent": true })).into_response()
        }
        _ => refuse(StatusCode::NOT_FOUND, "that machine is not connected"),
    }
}
