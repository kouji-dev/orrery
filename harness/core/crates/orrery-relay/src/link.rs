//! The node's end of the relay: dial out, prove the key, serve every client
//! the relay opens, and dial again when the socket drops (platform plan 02).
//!
//! The node needs no inbound port (platform decision 0008 section 2): it
//! keeps one outbound WebSocket to `<relay>/node`. Each client the relay
//! opens on it is served exactly as a client of the node's own `/ws`
//! ([`serve_channel`]), with `Admission::Relayed`: the relay has already
//! checked that the client's account owns this machine.
//!
//! A dropped socket is dialled again after 1 s, then 2, 4, … up to
//! [`MAX_BACKOFF`]; a socket that got as far as `welcome` resets the wait. A
//! node token the relay refuses is traded for a fresh one through the
//! [`Reauth`] hook (the control plane's `/node/auth`, signed by the node's
//! key) before the next dial.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use orrery_transport::TransportError;
use orrery_transport::auth::NodeKey;
use orrery_transport::listener::channel::{Admission, ChannelOpts, serve_channel};
use orrery_transport::node::Sessions;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

use crate::protocol::{ToNode, ToRelay};

/// The longest wait between two dials.
pub const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// How long the socket may be silent before it is taken for dead: the relay
/// pings every 25 s.
pub const SILENCE: Duration = Duration::from_secs(75);

/// A fresh node token, when the relay refused the one held.
pub type Reauth =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Option<String>> + Send>> + Send + Sync>;

/// Something the relay asked the node to do (`hint`).
pub type OnHint = Arc<dyn Fn(&str) + Send + Sync>;

/// What the node is doing about a session it does not hold yet: `Some(state
/// in words)` while it creates it (a start fetched from the control plane,
/// its repository being cloned), `Some("failed: <why>")` once it gave up,
/// `None` when it knows nothing of it.
pub type Pending = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// How long a client naming a session the node is still creating is held
/// before it is told so: the session normally appears in a second or two.
pub const HOLD_CREATING: Duration = Duration::from_secs(45);

/// How long a client naming a session the node knows nothing of is held,
/// after the node was told to fetch its commands now: a start the control
/// plane queued a moment ago arrives in this time.
pub const HOLD_UNKNOWN: Duration = Duration::from_secs(10);

/// What a link is made of.
#[derive(Clone)]
pub struct LinkConfig {
    /// The relay, `ws(s)://` or `http(s)://` (made `ws` here).
    pub relay_url: String,
    /// This machine's id at the control plane.
    pub machine_id: String,
    /// The node token it presents.
    pub token: Arc<Mutex<String>>,
    /// The key it paired with, which signs the challenge.
    pub key: Arc<NodeKey>,
    /// The sessions it serves.
    pub sessions: Arc<Sessions>,
    /// Each client's coalescing tick.
    pub tick: Duration,
    /// Trades a refused token for a fresh one.
    pub reauth: Option<Reauth>,
    /// What to do on a `hint`.
    pub on_hint: Option<OnHint>,
    /// What the node knows of a session it does not hold yet ([`Pending`]).
    pub pending: Option<Pending>,
    /// The first wait after a drop. 1 s; a test makes it shorter.
    pub backoff: Duration,
}

impl std::fmt::Debug for LinkConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinkConfig")
            .field("relay_url", &self.relay_url)
            .field("machine_id", &self.machine_id)
            .finish_non_exhaustive()
    }
}

/// A running link.
#[derive(Debug)]
pub struct Link {
    online: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}

impl Link {
    /// Whether the relay has welcomed this node on the current socket.
    #[must_use]
    pub fn is_online(&self) -> bool {
        self.online.load(Ordering::SeqCst)
    }

    /// Stop dialling, and drop the socket.
    pub fn stop(self) {
        self.task.abort();
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Start the link: it dials now and keeps dialling.
#[must_use]
pub fn spawn(cfg: LinkConfig) -> Link {
    let online = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&online);
    let task = tokio::spawn(async move {
        let mut wait = cfg.backoff;
        loop {
            match session(&cfg, &flag).await {
                Ok(()) => wait = cfg.backoff,
                Err(Ended::Refused(why)) => {
                    tracing::warn!(%why, "the relay refused this node");
                    if let Some(reauth) = &cfg.reauth
                        && let Some(token) = reauth().await
                    {
                        *cfg.token.lock().expect("token") = token;
                    }
                }
                Err(Ended::Dropped(why)) => tracing::debug!(%why, "relay link dropped"),
            }
            flag.store(false, Ordering::SeqCst);
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(MAX_BACKOFF);
        }
    });
    Link { online, task }
}

enum Ended {
    Refused(String),
    Dropped(String),
}

/// One socket's life: `Ok` when it got as far as `welcome` and then ended.
async fn session(cfg: &LinkConfig, online: &AtomicBool) -> Result<(), Ended> {
    let url = format!("{}/node", crate::cloud::ws_url(&cfg.relay_url));
    let token = cfg.token.lock().expect("token").clone();
    let socket = match orrery_transport::listener::ws::open(&url, Some(&token)).await {
        Ok(socket) => socket,
        Err(TransportError::Refused(why)) => return Err(Ended::Refused(why)),
        Err(e) => return Err(Ended::Dropped(e.to_string())),
    };
    let (mut sink, mut stream) = socket.split();

    // challenge → auth → welcome
    let nonce = loop {
        match tokio::time::timeout(Duration::from_secs(10), stream.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                if let Ok(ToNode::Challenge { nonce }) = serde_json::from_str(&text) {
                    break nonce;
                }
            }
            Ok(Some(Ok(_))) => {}
            _ => return Err(Ended::Dropped("no challenge".into())),
        }
    };
    let signature = base64::engine::general_purpose::STANDARD.encode(
        cfg.key
            .sign(crate::challenge_message(&cfg.machine_id, &nonce).as_bytes()),
    );
    let auth = serde_json::to_string(&ToRelay::Auth { signature }).unwrap_or_default();
    sink.send(Message::Text(auth))
        .await
        .map_err(|e| Ended::Dropped(e.to_string()))?;
    loop {
        match tokio::time::timeout(Duration::from_secs(10), stream.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                if let Ok(ToNode::Welcome { .. }) = serde_json::from_str(&text) {
                    break;
                }
            }
            Ok(Some(Ok(Message::Close(frame)))) => {
                return Err(Ended::Refused(frame.map_or_else(
                    || "closed at the challenge".to_owned(),
                    |f| f.reason.into_owned(),
                )));
            }
            Ok(Some(Ok(_))) => {}
            _ => return Err(Ended::Dropped("no welcome".into())),
        }
    }
    online.store(true, Ordering::SeqCst);
    tracing::info!(relay = %cfg.relay_url, "the node is reachable through the relay");

    // Everything to the relay goes through one writer.
    let (out, mut out_rx) = mpsc::unbounded_channel::<ToRelay>();
    let writer = tokio::spawn(async move {
        while let Some(message) = out_rx.recv().await {
            let Ok(text) = serde_json::to_string(&message) else {
                continue;
            };
            if sink.send(Message::Text(text)).await.is_err() {
                return;
            }
        }
    });

    let mut channels: HashMap<u64, mpsc::UnboundedSender<String>> = HashMap::new();
    let (closed_tx, mut closed_rx) = mpsc::unbounded_channel::<u64>();
    loop {
        let message = tokio::select! {
            m = tokio::time::timeout(SILENCE, stream.next()) => m,
            Some(ch) = closed_rx.recv() => {
                channels.remove(&ch);
                continue;
            }
        };
        let text = match message {
            Ok(Some(Ok(Message::Text(text)))) => text,
            Ok(Some(Ok(Message::Close(_)) | Err(_)) | None) => break,
            Ok(Some(Ok(_))) => continue,
            Err(_) => {
                tracing::debug!("the relay went quiet; dialling again");
                break;
            }
        };
        match serde_json::from_str::<ToNode>(&text) {
            Ok(ToNode::Open { ch, session }) => {
                let (tx, rx) = mpsc::unbounded_channel::<String>();
                channels.insert(ch, tx);
                open_channel(cfg, ch, session, rx, out.clone(), closed_tx.clone());
            }
            Ok(ToNode::Data { ch, body }) => {
                if let Some(tx) = channels.get(&ch) {
                    let _ = tx.send(body);
                }
            }
            Ok(ToNode::Close { ch }) => {
                // Its inbound ends; the channel's server sees the client go.
                channels.remove(&ch);
            }
            Ok(ToNode::Hint { what }) => {
                if let Some(hint) = &cfg.on_hint {
                    hint(&what);
                }
            }
            Ok(ToNode::Challenge { .. } | ToNode::Welcome { .. }) | Err(_) => {}
        }
    }
    channels.clear();
    writer.abort();
    Ok(())
}

/// Serve one relayed client until either side is done with it.
///
/// Before the client reaches the session table, two cases the table alone
/// would refuse are handled here (found running the stack against a
/// container node):
///
/// - **No session named, and the node holds none** (a container node before
///   its first session): the client is let in on no session, so it can ask
///   `sessions.list` / `sessions.new` — the way the ADE starts a session on
///   another machine. A request about a session is refused naming the fix.
/// - **A session the node does not hold yet** (a client attaching right after
///   the control plane queued its start): the client is held until the node
///   has it — [`HOLD_CREATING`] while the node says it is creating it,
///   [`HOLD_UNKNOWN`] otherwise, after asking the node to fetch its commands
///   now — and then served as usual; past that, refused with what the node
///   knows of it.
fn open_channel(
    cfg: &LinkConfig,
    ch: u64,
    session: Option<String>,
    inbound: mpsc::UnboundedReceiver<String>,
    out: mpsc::UnboundedSender<ToRelay>,
    closed: mpsc::UnboundedSender<u64>,
) {
    let sessions = Arc::clone(&cfg.sessions);
    let (pending, on_hint) = (cfg.pending.clone(), cfg.on_hint.clone());
    let opts = ChannelOpts {
        tick: cfg.tick,
        admission: Admission::Relayed,
        token: None,
        session,
    };
    let (to_client, mut from_server) = mpsc::channel::<String>(256);
    let forward_out = out.clone();
    let forward = tokio::spawn(async move {
        while let Some(body) = from_server.recv().await {
            if forward_out.send(ToRelay::Data { ch, body }).is_err() {
                return;
            }
        }
    });
    tokio::spawn(async move {
        serve_relayed(sessions, opts, inbound, to_client, pending, on_hint, ch).await;
        // Let what was queued (a refusal, the last frames) go first.
        let _ = forward.await;
        let _ = out.send(ToRelay::Close { ch });
        let _ = closed.send(ch);
    });
}

/// The body of [`open_channel`]: look at the `Hello`, then serve.
async fn serve_relayed(
    sessions: Arc<Sessions>,
    opts: ChannelOpts,
    mut inbound: mpsc::UnboundedReceiver<String>,
    to_client: mpsc::Sender<String>,
    pending: Option<Pending>,
    on_hint: Option<OnHint>,
    ch: u64,
) {
    let Some(first) = inbound.recv().await else {
        return;
    };
    let rest =
        futures_util::stream::unfold(
            inbound,
            |mut rx| async move { rx.recv().await.map(|m| (m, rx)) },
        );
    let named = serde_json::from_str::<orrery_transport::frame::Hello>(&first)
        .ok()
        .map(|h| h.session.or_else(|| opts.session.clone()))
        .map(|s| s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()));
    match named {
        Some(None) if sessions.find(None).is_err() => {
            node_only(&sessions, rest.boxed(), &to_client).await;
            return;
        }
        Some(Some(id)) if id != orrery_transport::node::NEW => {
            if let Err(why) = hold_for(&sessions, &id, pending.as_ref(), on_hint.as_ref()).await {
                let _ = to_client
                    .send(orrery_transport::listener::channel::refusal(why))
                    .await;
                return;
            }
        }
        _ => {}
    }
    let inbound = futures_util::stream::once(async move { first })
        .chain(rest)
        .boxed();
    if let Err(err) = serve_channel(sessions, opts, inbound, to_client).await {
        tracing::debug!(ch, ?err, "relayed client ended");
    }
}

/// Wait for the node to hold session `id` (see [`open_channel`]).
///
/// # Errors
///
/// It did not appear in time: what the node knows of it, and what to do.
pub async fn hold_for(
    sessions: &Sessions,
    id: &str,
    pending: Option<&Pending>,
    on_hint: Option<&OnHint>,
) -> Result<(), String> {
    hold_for_within(sessions, id, pending, on_hint, HOLD_CREATING, HOLD_UNKNOWN).await
}

/// [`hold_for`] with the two waits given (a test's are short).
///
/// # Errors
///
/// As [`hold_for`].
pub async fn hold_for_within(
    sessions: &Sessions,
    id: &str,
    pending: Option<&Pending>,
    on_hint: Option<&OnHint>,
    creating: Duration,
    unknown: Duration,
) -> Result<(), String> {
    if sessions.find(Some(id)).is_ok() {
        return Ok(());
    }
    // A start queued a moment ago may not have been fetched yet: now.
    if pending.and_then(|p| p(id)).is_none()
        && let Some(hint) = on_hint
    {
        hint("commands");
    }
    let started = tokio::time::Instant::now();
    let mut last: Option<String> = None;
    loop {
        if sessions.find(Some(id)).is_ok() {
            return Ok(());
        }
        let now = pending.and_then(|p| p(id));
        if let Some(why) = now.as_deref().and_then(|s| s.strip_prefix("failed: ")) {
            return Err(format!(
                "the session `{id}` did not start on this machine: {why}"
            ));
        }
        if now.is_some() {
            last.clone_from(&now);
        }
        let limit = if last.is_some() { creating } else { unknown };
        if started.elapsed() >= limit {
            return Err(match (now, last) {
                (Some(state), _) => format!(
                    "the session `{id}` is still being created on this machine ({state}); attach again in a moment"
                ),
                (None, Some(state)) => format!(
                    "the session `{id}` did not start on this machine ({state}); `orrery sessions` (or the web app) says why — start it again"
                ),
                (None, None) => format!(
                    "this machine has no session `{id}` and is not creating one (waited {}s): if it was just started, the machine has not picked the start up — is its node online and up to date? `sessions.list` names what it holds",
                    limit.as_secs()
                ),
            });
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A client let in on no session (the node holds none): node requests only,
/// until it hangs up.
async fn node_only(
    sessions: &Sessions,
    mut inbound: futures_util::stream::BoxStream<'static, String>,
    out: &mpsc::Sender<String>,
) {
    use orrery_transport::reply::Reply;
    let ack = orrery_transport::listener::pipe::HelloAck {
        format: orrery_transport::WireFormat::Json,
        protocol: orrery_agui::AGUI_PROTOCOL_VERSION.to_owned(),
        last_seq: None,
        replay_too_old: None,
        session: None,
        machine: sessions.machine(),
        refused: None,
    };
    let Ok(text) = serde_json::to_string(&ack) else {
        return;
    };
    if out.send(text).await.is_err() {
        return;
    }
    while let Some(text) = inbound.next().await {
        let reply = match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(raw) => match sessions.node_request(&raw).await {
                Some(reply) => reply,
                None => Reply::err(
                    raw.get("id")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned),
                    "this machine holds no session yet, so this connection is on none: start one with `sessions.new`, then attach to its id",
                ),
            },
            Err(e) => Reply::err(None, format!("not JSON: {e}")),
        };
        let Ok(text) = serde_json::to_string(&reply) else {
            continue;
        };
        if out.send(text).await.is_err() {
            return;
        }
    }
}
