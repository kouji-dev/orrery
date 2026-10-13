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
//! | `POST /revoke` `{token_hash?, machine_id?, account_id?}` | the control plane, `RELAY_TOKEN` | close every open socket that matches, now ([`CLOSE_REVOKED`]); `{closed: n}` |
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
//!   Answers are cached for [`VERIFY_TTL`], or until the token's own
//!   `expires_at` when that is sooner. A relay ticket is single use: once it
//!   opened a socket, the relay refuses it from the cache.
//!
//! # Revocation (security review M1)
//!
//! An open socket outlives its check, so the relay checks again: every
//! `limits.reverify` (5 minutes) it asks the control plane about each open
//! socket's token (a ticket excepted: it opened its one socket), and closes
//! the socket with [`CLOSE_REVOKED`] (`4401`, reason `token_revoked: …`)
//! when the answer is a refusal, another account, or another machine. A
//! control plane it cannot reach closes nothing. For at once, the control
//! plane calls `POST /revoke` when it revokes a token (`token_hash`, the
//! SHA-256 hex it stores), removes a machine (`machine_id`: its node and the
//! clients on it) or closes an account (`account_id`): the matching sockets
//! close with the same code, and their cached answers are dropped.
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
//! | token re-checked with the control plane | every 300 s | close [`CLOSE_REVOKED`] (`4401`) when refused |
//!
//! Verifications are cached for [`VERIFY_TTL`], refusals included (a junk
//! token costs the control plane one call a minute, not one per attempt).
//! The cache holds [`VERIFY_CACHE_MAX`] answers, the least recently used
//! evicted first.
//!
//! An address is counted by itself for IPv4 (and IPv4-mapped IPv6), by its
//! `/64` for IPv6: one host's prefix is one address. New-socket buckets are
//! held for at most [`MAX_ADDRS`] addresses, the least recently used evicted
//! first (security review M7).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::Hash;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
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
use tokio::sync::{mpsc, watch};

use crate::cloud::{Cloud, CloudError, Verified};
use crate::protocol::{ToNode, ToRelay};
use orrery_transport::listener::channel::refusal;

/// How long a token's verification (or refusal) is reused.
pub const VERIFY_TTL: Duration = Duration::from_secs(60);

/// How many verifications the cache holds; past it the least recently used goes.
pub const VERIFY_CACHE_MAX: usize = 10_000;

/// How many addresses' new-socket buckets are held; past it the least
/// recently used goes (it comes back full, which an idle one is anyway).
pub const MAX_ADDRS: usize = 50_000;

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
/// Close code: the socket's token was revoked or expired, its machine was
/// removed or its account closed (reason `token_revoked: …`).
pub const CLOSE_REVOKED: u16 = 4401;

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
    /// How often each open socket's token is checked with the control plane
    /// again (a refused one is closed with [`CLOSE_REVOKED`]). Zero is off.
    pub reverify: Duration,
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
            reverify: Duration::from_secs(300),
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
            "reverify_secs": self.reverify.as_secs(),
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

/// The key an address is counted by: an IPv4 address (or an IPv4-mapped
/// IPv6 one) as is, an IPv6 address by its `/64` (security review M7).
#[must_use]
pub fn bucket_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6(Ipv6Addr::from(
                u128::from(v6) & 0xffff_ffff_ffff_ffff_0000_0000_0000_0000,
            )),
        },
    }
}

/// A map of at most `cap` entries; past it the least recently used goes.
struct Lru<K, V> {
    map: HashMap<K, (V, u64)>,
    /// Use counter → key: the first entry is the least recently used.
    order: BTreeMap<u64, K>,
    tick: u64,
    cap: usize,
}

impl<K: Eq + Hash + Clone, V> Lru<K, V> {
    fn new(cap: usize) -> Self {
        Self {
            map: HashMap::new(),
            order: BTreeMap::new(),
            tick: 0,
            cap: cap.max(1),
        }
    }

    fn len(&self) -> usize {
        self.map.len()
    }

    fn stamp(&mut self) -> u64 {
        self.tick += 1;
        self.tick
    }

    /// The value, marked as just used.
    fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let tick = self.stamp();
        let (_, at) = self.map.get_mut(key)?;
        let old = std::mem::replace(at, tick);
        self.order.remove(&old);
        self.order.insert(tick, key.clone());
        self.map.get_mut(key).map(|(v, _)| v)
    }

    /// Insert (or replace) as just used; the least recently used goes past `cap`.
    fn insert(&mut self, key: K, value: V) {
        let tick = self.stamp();
        if let Some((_, old)) = self.map.insert(key.clone(), (value, tick)) {
            self.order.remove(&old);
        }
        self.order.insert(tick, key);
        while self.map.len() > self.cap {
            let Some((_, oldest)) = self.order.pop_first() else {
                break;
            };
            self.map.remove(&oldest);
        }
    }

    /// The value for `key`, inserted by `make` when missing; marked as just used.
    fn get_or_insert_with(&mut self, key: K, make: impl FnOnce() -> V) -> &mut V {
        if !self.map.contains_key(&key) {
            self.insert(key.clone(), make());
        }
        self.get_mut(&key).expect("just inserted")
    }

    fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        let order = &mut self.order;
        self.map.retain(|k, (v, at)| {
            let kept = keep(k, v);
            if !kept {
                order.remove(at);
            }
            kept
        });
    }
}

/// Close one socket from outside its task (a revocation, a re-check, a
/// [`Relay::disconnect`]): the socket's loop waits on [`Kick::fired`].
struct Kick(watch::Sender<Option<CloseFrame<'static>>>);

impl Kick {
    fn new() -> Self {
        Self(watch::channel(None).0)
    }

    /// Close with `frame`; the first one fired wins (false: already fired).
    fn fire(&self, frame: CloseFrame<'static>) -> bool {
        self.0.send_if_modified(|f| {
            if f.is_some() {
                return false;
            }
            *f = Some(frame);
            true
        })
    }

    /// Once fired, the frame to close with.
    async fn fired(&self) -> CloseFrame<'static> {
        let mut rx = self.0.subscribe();
        let frame = rx
            .wait_for(Option::is_some)
            .await
            .ok()
            .and_then(|f| f.clone());
        match frame {
            Some(frame) => frame,
            None => std::future::pending().await,
        }
    }
}

/// What a socket is closed with when its access ends (module docs, "Revocation").
fn revoked(node: bool) -> CloseFrame<'static> {
    close(
        CLOSE_REVOKED,
        if node {
            "token_revoked: the node token was revoked or the machine removed; pair again with `orrery node join <relay>`"
        } else {
            "token_revoked: your token was revoked or expired, or the machine removed; sign in again with `orrery login <relay>`"
        },
    )
}

/// One open socket, as `POST /revoke` finds it.
struct Open {
    /// SHA-256 of the token it was let in with.
    token: [u8; 32],
    account_id: String,
    /// The node's machine, or the machine a client is attached to.
    machine_id: String,
    kick: Arc<Kick>,
}

/// Unregisters a socket (and stops its re-checks) when it ends.
struct Registered {
    relay: Relay,
    id: u64,
    watcher: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for Registered {
    fn drop(&mut self) {
        if let Some(w) = self.watcher.take() {
            w.abort();
        }
        self.relay
            .0
            .sockets
            .lock()
            .expect("sockets")
            .remove(&self.id);
    }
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
    /// Close this node's socket from outside (a revocation, a re-check,
    /// [`Relay::disconnect`]).
    kick: Arc<Kick>,
    /// Tell the writer to send `closing` and end.
    stop: tokio::sync::Notify,
    /// The close frame the writer sends when stopped.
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

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// How long an answer may be reused: [`VERIFY_TTL`], or until the token's
/// own `expires_at` when sooner (security review L4).
fn cache_for(checked: &Checked) -> Duration {
    match checked {
        Checked::Ok(Verified {
            expires_at: Some(at),
            ..
        }) => {
            let left = u64::try_from(at.saturating_sub(unix_now())).unwrap_or(0);
            VERIFY_TTL.min(Duration::from_secs(left))
        }
        _ => VERIFY_TTL,
    }
}

fn refused_error() -> CloudError {
    CloudError::Api {
        status: 401,
        code: "unauthorized".into(),
        message: "unknown, revoked or expired token".into(),
    }
}

/// A SHA-256 in hex (as the control plane stores tokens), as bytes.
fn unhex(hex: &str) -> Option<[u8; 32]> {
    let hex = hex.trim().as_bytes();
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, pair) in hex.chunks(2).enumerate() {
        let s = std::str::from_utf8(pair).ok()?;
        out[i] = u8::from_str_radix(s, 16).ok()?;
    }
    Some(out)
}

struct Inner {
    cloud: Cloud,
    cfg: RelayConfig,
    nodes: Mutex<HashMap<String, Arc<NodeConn>>>,
    /// By the token's SHA-256, each answer with when it stops being reused.
    /// A token is held in memory only by the socket it opened (to re-check it).
    verified: Mutex<Lru<[u8; 32], (Checked, Instant)>>,
    /// Open sockets per address ([`bucket_ip`]).
    per_ip: Mutex<HashMap<IpAddr, usize>>,
    /// New sockets per address ([`bucket_ip`]): a token bucket (tokens, last refill).
    connects: Mutex<Lru<IpAddr, (f64, Instant)>>,
    /// Every open node and client socket, for `POST /revoke`.
    sockets: Mutex<HashMap<u64, Open>>,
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
            verified: Mutex::new(Lru::new(VERIFY_CACHE_MAX)),
            per_ip: Mutex::default(),
            connects: Mutex::new(Lru::new(MAX_ADDRS)),
            sockets: Mutex::default(),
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
            .route("/revoke", post(revoke))
            .with_state(self.clone())
    }

    /// Close a node's socket. It is told nothing more: a node dials again
    /// (`link`), so this is a reconnect, not a ban; revoking its token at
    /// the control plane is the ban. False when it is not connected.
    pub fn disconnect(&self, machine_id: &str) -> bool {
        let node = self.0.nodes.lock().expect("nodes").get(machine_id).cloned();
        node.is_some_and(|n| {
            n.kick
                .fire(close(1012, "the relay closed this socket; dial again"));
            true
        })
    }

    /// Close every open socket let in with the token whose SHA-256 (hex) is
    /// `token_hash`, of `machine_id` (its node and the clients on it), or of
    /// `account_id`, with [`CLOSE_REVOKED`]; drop their cached answers. How
    /// many closed. `POST /revoke` (module docs, "Revocation").
    pub fn revoke(
        &self,
        token_hash: Option<&str>,
        machine_id: Option<&str>,
        account_id: Option<&str>,
    ) -> usize {
        let hash = token_hash.and_then(unhex);
        let hits = |token: &[u8; 32], account: &str, machine: Option<&str>| {
            hash.as_ref().is_some_and(|h| h == token)
                || account_id.is_some_and(|a| a == account)
                || machine_id.is_some_and(|m| machine == Some(m))
        };
        self.0
            .verified
            .lock()
            .expect("verified")
            .retain(|token, (checked, _)| match checked {
                Checked::Ok(v) => !hits(token, &v.account_id, v.machine_id.as_deref()),
                Checked::Refused => true,
            });
        let nodes = self.0.nodes.lock().expect("nodes");
        let sockets = self.0.sockets.lock().expect("sockets");
        let mut closed = 0;
        for open in sockets.values() {
            if hits(&open.token, &open.account_id, Some(&open.machine_id)) {
                let node = nodes
                    .get(&open.machine_id)
                    .is_some_and(|n| Arc::ptr_eq(&n.kick, &open.kick));
                // A socket already closing is not counted again.
                if open.kick.fire(revoked(node)) {
                    closed += 1;
                }
            }
        }
        closed
    }

    /// Register an open socket for [`revoke`](Self::revoke), and re-check its
    /// token every `limits.reverify` (not a ticket's: it is spent). The guard
    /// unregisters it.
    fn register(
        &self,
        token: &str,
        who: &Verified,
        machine_id: &str,
        kick: &Arc<Kick>,
    ) -> Registered {
        let id = self.next();
        self.0.sockets.lock().expect("sockets").insert(
            id,
            Open {
                token: digest(token),
                account_id: who.account_id.clone(),
                machine_id: machine_id.to_owned(),
                kick: Arc::clone(kick),
            },
        );
        let every = self.0.cfg.limits.reverify;
        let watcher = (!every.is_zero() && !who.is_ticket()).then(|| {
            let relay = self.clone();
            let token = token.to_owned();
            let who = who.clone();
            let kick = Arc::clone(kick);
            tokio::spawn(async move {
                let node = who.scope == "node";
                loop {
                    tokio::time::sleep(every).await;
                    match relay.recheck(&token).await {
                        Ok(v)
                            if v.account_id == who.account_id
                                && (!node || v.machine_id == who.machine_id) => {}
                        Err(e) if !e.is_unauthorized() => {
                            // The control plane is out of reach: keep it open.
                            tracing::warn!(error = %e, "a socket's token could not be re-checked");
                        }
                        _ => {
                            tracing::info!(machine_id = ?who.machine_id, node, "a socket's token was refused on re-check");
                            kick.fire(revoked(node));
                            return;
                        }
                    }
                }
            })
        });
        Registered {
            relay: self.clone(),
            id,
            watcher,
        }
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
        if let Some((checked, until)) = self.0.verified.lock().expect("verified").get_mut(&key)
            && Instant::now() < *until
        {
            return match checked {
                Checked::Ok(v) => Ok(v.clone()),
                Checked::Refused => Err(refused_error()),
            };
        }
        self.recheck(token).await
    }

    /// Who holds `token`, from the control plane (not the cache), and cache
    /// the answer.
    async fn recheck(&self, token: &str) -> Result<Verified, CloudError> {
        let answer = self.0.cloud.verify(&self.0.cfg.relay_token, token).await;
        let checked = match &answer {
            Ok(v) => Checked::Ok(v.clone()),
            Err(e) if e.is_unauthorized() => Checked::Refused,
            Err(_) => return answer,
        };
        let until = Instant::now() + cache_for(&checked);
        self.0
            .verified
            .lock()
            .expect("verified")
            .insert(digest(token), (checked, until));
        answer
    }

    /// A ticket opened its socket: from now on the relay refuses it too, for
    /// as long as it would have reused the answer (security review L4).
    fn spend(&self, token: &str) {
        let key = digest(token);
        let mut cache = self.0.verified.lock().expect("verified");
        let until = cache
            .get_mut(&key)
            .map_or_else(|| Instant::now() + VERIFY_TTL, |(_, until)| *until);
        cache.insert(key, (Checked::Refused, until));
    }

    /// How many node and client sockets are open (past their checks).
    #[must_use]
    pub fn open_sockets(&self) -> usize {
        self.0.sockets.lock().expect("sockets").len()
    }

    /// How many answers the verification cache holds.
    #[must_use]
    pub fn cached_verifications(&self) -> usize {
        self.0.verified.lock().expect("verified").len()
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
        let (tokens, at) = connects.get_or_insert_with(ip, || (cap, now));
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
        let Some(ip) = ip.map(bucket_ip) else {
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
            let node = NodeIn {
                machine_id,
                public_key,
                token,
                who: v,
            };
            node_socket(relay, socket, node).await;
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

/// A node the control plane vouched for, before its challenge.
struct NodeIn {
    machine_id: String,
    public_key: String,
    /// Kept to re-check it every `limits.reverify` (module docs, "Revocation").
    token: String,
    who: Verified,
}

async fn node_socket(relay: Relay, socket: WebSocket, node: NodeIn) {
    let NodeIn {
        machine_id,
        public_key,
        token,
        who,
    } = node;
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
        account_id: who.account_id.clone(),
        generation: relay.next(),
        tx,
        clients: Mutex::default(),
        kick: Arc::new(Kick::new()),
        stop: tokio::sync::Notify::new(),
        closing: Mutex::default(),
    });
    let _registered = relay.register(&token, &who, &machine_id, &conn.kick);
    drop(token);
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
                () = kicked.stop.notified() => break,
            }
        }
        let frame = kicked.closing.lock().expect("closing").take();
        let _ = sink.send(Message::Close(frame)).await;
    });

    let mut bucket = Bucket::new(limits.node_rate);
    let mut ended: Option<CloseFrame<'static>> = None;
    loop {
        let next = tokio::select! {
            next = tokio::time::timeout(limits.idle_timeout, stream.next()) => next,
            frame = conn.kick.fired() => {
                ended = Some(frame);
                break;
            }
        };
        let message = match next {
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
        conn.stop.notify_one();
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
    if who.is_ticket() {
        relay.spend(&token);
    }
    let kick = Arc::new(Kick::new());
    let _registered = relay.register(&token, &who, &machine, &kick);
    drop(token);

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
            frame = kick.fired() => {
                ended = Some(frame);
                break;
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

/// `POST /revoke` body: any of the three; a socket matching one is closed.
#[derive(Debug, Deserialize)]
struct Revoke {
    /// SHA-256 (hex) of the token revoked, as the control plane stores it.
    #[serde(default)]
    token_hash: Option<String>,
    /// A machine removed: its node and the clients attached to it.
    #[serde(default)]
    machine_id: Option<String>,
    /// An account closed: every socket of it.
    #[serde(default)]
    account_id: Option<String>,
}

/// `POST /revoke`: the control plane revoked a token, removed a machine or
/// closed an account; the matching sockets close now (module docs,
/// "Revocation").
async fn revoke(
    State(relay): State<Relay>,
    headers: HeaderMap,
    body: axum::Json<Revoke>,
) -> Response {
    if !bearer(&headers).is_some_and(|t| same_secret(&t, &relay.0.cfg.relay_token)) {
        return refuse(StatusCode::UNAUTHORIZED, "`/revoke` takes the relay token");
    }
    fn nonempty(v: Option<&str>) -> Option<&str> {
        v.map(str::trim).filter(|v| !v.is_empty())
    }
    let (hash, machine, account) = (
        nonempty(body.token_hash.as_deref()),
        nonempty(body.machine_id.as_deref()),
        nonempty(body.account_id.as_deref()),
    );
    if hash.is_none() && machine.is_none() && account.is_none() {
        return refuse(
            StatusCode::BAD_REQUEST,
            "`/revoke` takes `token_hash` (SHA-256 hex), `machine_id` or `account_id`",
        );
    }
    if hash.is_some_and(|h| unhex(h).is_none()) {
        return refuse(
            StatusCode::BAD_REQUEST,
            "`token_hash` is the token's SHA-256 in hex (64 characters)",
        );
    }
    let closed = relay.revoke(hash, machine, account);
    axum::Json(serde_json::json!({ "closed": closed })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv6_counts_by_its_64_and_mapped_ipv4_as_ipv4() {
        let a: IpAddr = "2001:db8:1:2:aaaa::1".parse().unwrap();
        let b: IpAddr = "2001:db8:1:2:ffff:1:2:3".parse().unwrap();
        let c: IpAddr = "2001:db8:1:3::1".parse().unwrap();
        assert_eq!(bucket_ip(a), bucket_ip(b));
        assert_ne!(bucket_ip(a), bucket_ip(c));
        assert_eq!(bucket_ip(a), "2001:db8:1:2::".parse::<IpAddr>().unwrap());
        let mapped: IpAddr = "::ffff:203.0.113.7".parse().unwrap();
        assert_eq!(bucket_ip(mapped), "203.0.113.7".parse::<IpAddr>().unwrap());
        let v4: IpAddr = "203.0.113.7".parse().unwrap();
        assert_eq!(bucket_ip(v4), v4);
    }

    #[test]
    fn lru_evicts_the_least_recently_used_not_everything() {
        let mut lru = Lru::new(3);
        lru.insert(1, "a");
        lru.insert(2, "b");
        lru.insert(3, "c");
        // 1 is used again: 2 is now the oldest.
        assert!(lru.get_mut(&1).is_some());
        lru.insert(4, "d");
        assert_eq!(lru.len(), 3, "full, not emptied");
        assert!(lru.get_mut(&2).is_none(), "the least recently used went");
        assert!(lru.get_mut(&1).is_some() && lru.get_mut(&3).is_some());
        *lru.get_or_insert_with(5, || "e") = "E";
        assert_eq!(lru.get_mut(&5), Some(&mut "E"));
        assert_eq!(lru.len(), 3);
        lru.retain(|k, _| *k == 3);
        assert_eq!(lru.len(), 1);
        assert_eq!(lru.order.len(), lru.map.len());
    }

    #[test]
    fn a_cached_answer_ends_with_its_token() {
        let soon = Verified {
            account_id: "a".into(),
            scope: "client".into(),
            machine_id: Some("m".into()),
            public_key: None,
            session_id: None,
            expires_at: Some(unix_now() + 5),
        };
        let left = cache_for(&Checked::Ok(soon.clone()));
        assert!(left <= Duration::from_secs(5), "{left:?}");
        let gone = Verified {
            expires_at: Some(unix_now() - 1),
            ..soon.clone()
        };
        assert_eq!(cache_for(&Checked::Ok(gone)), Duration::ZERO);
        let forever = Verified {
            expires_at: None,
            ..soon
        };
        assert_eq!(cache_for(&Checked::Ok(forever)), VERIFY_TTL);
        assert_eq!(cache_for(&Checked::Refused), VERIFY_TTL);
    }

    #[test]
    fn revoke_reasons_fit_a_close_frame() {
        for node in [true, false] {
            let f = revoked(node);
            assert_eq!(f.code, CLOSE_REVOKED);
            assert!(f.reason.len() <= 123, "{}", f.reason.len());
            assert!(f.reason.starts_with("token_revoked"));
        }
        assert_eq!(unhex(&"ab".repeat(32)), Some([0xab; 32]));
        assert_eq!(unhex("abc"), None);
    }
}
