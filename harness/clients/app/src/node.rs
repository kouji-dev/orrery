//! The connection to this machine's node (decision 0145, plan 53 wire): the
//! node's WebSocket, a `Hello` in and a `HelloAck` out as `orrery attach`
//! speaks, then one JSON object per message both ways. Replies (`t: reply`)
//! answer requests by id; every other message (`terminal.output`,
//! `terminal.exit`, `view.changed`, AG-UI frames) goes to the listener.
//!
//! Another machine's node speaks the same wire over `ssh <host> orrery node
//! --stdio` ([`Node::lines`], `machines.rs`): one JSON object per line.

use parking_lot::Mutex;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncRead, AsyncWrite, AsyncWriteExt as _, BufReader},
    sync::{mpsc, oneshot},
};
use tokio_tungstenite::tungstenite::Message;

/// Why a node or view call was not carried out, by kind (audit 2026-12-17 A5): read once where the node's reply is
/// read ([`Node::request`]), branched on by its variant, and written as JSON only at the channel's edge (its
/// `Display`, [`CallError::wire`]), the shape views and the shell have always read:
/// `{ refused: { why, fix, outside? } }`, `{ error, unsupported: true }`, `{ error, code? }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallError {
    /// The policy said no (decisions 0143, 0177): an answer, not a fault. `outside`: refused only because no running
    /// session's folder holds the path, so the shell tries the view again once a session starts there.
    Refused {
        refused: orrery_proto::view::Refused,
        outside: bool,
    },
    /// This node does not have the request (decision 0180 §3): not sent, or refused by name once.
    Unsupported(String),
    /// No node, or its link is lost: every call until it is back fails the same way.
    Away(String),
    /// Anything else the node or the app said, with the node's stable `code` when it sent one.
    Fault { error: String, code: Option<String> },
}

impl CallError {
    /// A refusal made in the app, with why and the fix.
    pub fn refused(why: impl Into<String>, fix: impl Into<String>) -> Self {
        Self::Refused {
            refused: orrery_proto::view::Refused::new(why, fix),
            outside: false,
        }
    }

    /// An error with no code.
    pub fn fault(error: impl Into<String>) -> Self {
        Self::Fault {
            error: error.into(),
            code: None,
        }
    }

    /// The node's `ok: false` reply to `t`, by kind: `refused`, then `code`. Only a node that sends no code is read by
    /// its words, and only to find a request it does not know.
    #[must_use]
    pub fn read(reply: &Value, t: &str) -> Self {
        if let Some(r) = reply.get("refused").filter(|r| r.is_object()) {
            let text = |k: &str| r[k].as_str().unwrap_or_default().to_owned();
            return Self::Refused {
                refused: orrery_proto::view::Refused::new(text("why"), text("fix")),
                outside: r["outside"] == true,
            };
        }
        let error = reply["error"].as_str().unwrap_or("it failed").to_owned();
        let code = reply["code"].as_str().map(str::to_owned);
        if reply["unsupported"] == true
            || code.as_deref() == Some(orrery_transport::reply::UNSUPPORTED)
        {
            return Self::Unsupported(error);
        }
        // shortcut: a node from before `code` says it lacks a request only in serde's words
        // ("unknown variant `t`, expected one of …"); drop this once no such node is about (decision 0180 §4).
        if code.is_none() && !t.is_empty() && error.contains(&format!("unknown variant `{t}`")) {
            return Self::Unsupported(error);
        }
        Self::Fault { error, code }
    }

    /// The JSON views and the shell read (the type's docs).
    #[must_use]
    pub fn wire(&self) -> Value {
        match self {
            Self::Refused { refused, outside } => {
                let mut r = json!({ "why": refused.why, "fix": refused.fix });
                if *outside {
                    r["outside"] = Value::Bool(true);
                }
                json!({ "refused": r })
            }
            Self::Unsupported(error) => json!({ "error": error, "unsupported": true }),
            Self::Away(error) => json!({ "error": error }),
            Self::Fault { error, code: None } => json!({ "error": error }),
            Self::Fault {
                error,
                code: Some(code),
            } => json!({ "error": error, "code": code }),
        }
    }

    /// The wire's JSON read back, where an answer still travels as a string (the host's `Reply`). Words that are no
    /// JSON are the app's own error. An `Away` comes back as a `Fault`: the wire does not say it.
    #[must_use]
    pub fn from_wire(text: &str) -> Self {
        match serde_json::from_str::<Value>(text) {
            Ok(v) if v.get("refused").is_some_and(Value::is_object) || v["error"].is_string() => {
                Self::read(&v, "")
            }
            _ => Self::fault(text),
        }
    }

    /// One line for a notice: `why: fix`, or the error.
    #[must_use]
    pub fn said(&self) -> String {
        match self {
            Self::Refused { refused, .. } => format!("{}: {}", refused.why, refused.fix),
            Self::Unsupported(e) | Self::Away(e) | Self::Fault { error: e, .. } => e.clone(),
        }
    }
}

/// The wire's JSON: what goes into a channel's rejection.
impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.wire().fmt(f)
    }
}

type Pending = Arc<Mutex<HashMap<String, oneshot::Sender<Value>>>>;
/// Everything that is not a reply, as it arrived.
pub type Listener = Arc<dyn Fn(Value) + Send + Sync>;

/// A connected node. Cheap to clone.
#[derive(Clone)]
pub struct Node {
    out: mpsc::UnboundedSender<String>,
    pending: Pending,
    next: Arc<AtomicU64>,
    known: Arc<Mutex<Known>>,
    /// Set: its frames and its `node.lost` no longer reach the listener (a node let go on purpose).
    hushed: Arc<std::sync::atomic::AtomicBool>,
    /// Set once its messages stopped: the link is lost.
    ended: Arc<std::sync::atomic::AtomicBool>,
    /// Set by [`reach`]: another build than this app's, kept because sessions run in it (decision 0180 §4).
    pub older: bool,
}

/// What a node said of itself (`node.info`, decision 0180 §1), and the requests it refused by name.
#[derive(Default)]
struct Known {
    build: Option<String>,
    /// `None`: it did not answer `node.info` (an older node).
    requests: Option<std::collections::HashSet<String>>,
    refused: std::collections::HashSet<String>,
}

impl Known {
    fn lacks(&self, t: &str) -> bool {
        self.refused.contains(t) || self.requests.as_ref().is_some_and(|r| !r.contains(t))
    }
}

/// The answer to a request the node does not have (decision 0180 §3): not sent, not a fault.
fn unsupported(t: &str) -> CallError {
    CallError::Unsupported(format!(
        "this node does not answer `{t}`: update Orrery there"
    ))
}

impl Node {
    /// Connect to `url` (`ws://host:port/ws`), say hello, and hand every
    /// non-reply message to `listen`.
    ///
    /// # Errors
    ///
    /// The node refused the client or could not be reached, in words that say
    /// what to do.
    pub async fn connect(url: &str, token: Option<&str>, listen: Listener) -> Result<Self, String> {
        let socket = orrery_transport::listener::ws::open(url, token)
            .await
            .map_err(|e| {
                format!("could not reach the node at {url} ({e}): start it with `orrery node up`")
            })?;
        let (mut sink, mut stream) = socket.split();
        let hello = orrery_transport::frame::Hello {
            client: Some("orrery-app".to_owned()),
            token: token.map(str::to_owned),
            ..Default::default()
        };
        let hello = serde_json::to_string(&hello).map_err(|e| e.to_string())?;
        sink.send(Message::Text(hello))
            .await
            .map_err(|e| e.to_string())?;
        let ack = loop {
            match stream.next().await {
                Some(Ok(Message::Text(text))) => break text,
                Some(Ok(Message::Binary(bytes))) => {
                    break String::from_utf8_lossy(&bytes).into_owned();
                }
                Some(Ok(Message::Close(_))) | None => {
                    return Err("the node closed the connection before answering: is it the same version as this app? `orrery node status`".into());
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(format!("the node's connection failed: {e}")),
            }
        };
        let ack: orrery_transport::listener::pipe::HelloAck = serde_json::from_str(&ack)
            .map_err(|e| format!("the node answered something else than a HelloAck ({e})"))?;
        if let Some(why) = ack.refused {
            return Err(why);
        }
        // The socket's text, as lines on the shared path below.
        let (in_tx, in_rx) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Some(message) = stream.next().await {
                let text = match message {
                    Ok(Message::Text(text)) => text,
                    Ok(Message::Binary(bytes)) => String::from_utf8_lossy(&bytes).into_owned(),
                    Ok(Message::Close(_)) | Err(_) => break,
                    Ok(_) => continue,
                };
                if in_tx.send(text).is_err() {
                    break;
                }
            }
        });
        let (out, mut rx) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Some(text) = rx.recv().await {
                if sink.send(Message::Text(text)).await.is_err() {
                    return;
                }
            }
            let _ = sink.send(Message::Close(None)).await;
        });
        Ok(Self::over(in_rx, out, listen))
    }

    /// The same wire over a pair of byte streams, one JSON object per line
    /// (`orrery node --stdio`, decision 0146 §5): a `Hello` out, the
    /// `HelloAck` in, then requests and frames as on the WebSocket.
    ///
    /// # Errors
    ///
    /// The other side closed before its `HelloAck`, or refused the client.
    pub async fn lines<R, W>(reader: R, mut writer: W, listen: Listener) -> Result<Self, String>
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let hello = orrery_transport::frame::Hello {
            client: Some("orrery-app".to_owned()),
            ..Default::default()
        };
        let mut hello = serde_json::to_string(&hello).map_err(|e| e.to_string())?;
        hello.push('\n');
        writer
            .write_all(hello.as_bytes())
            .await
            .map_err(|e| format!("could not write to the connection: {e}"))?;
        writer.flush().await.map_err(|e| e.to_string())?;
        let mut lines = BufReader::new(reader).lines();
        let ack = loop {
            match lines.next_line().await {
                Ok(Some(line)) if line.trim().is_empty() => {}
                Ok(Some(line)) => break line,
                Ok(None) | Err(_) => {
                    return Err("the connection closed before the node answered".into());
                }
            }
        };
        let ack: orrery_transport::listener::pipe::HelloAck =
            serde_json::from_str(&ack).map_err(|e| {
                format!(
                    "the other side answered something else than a HelloAck ({e}): `{}`",
                    ack.chars().take(200).collect::<String>()
                )
            })?;
        if let Some(why) = ack.refused {
            return Err(why);
        }
        let (in_tx, in_rx) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Ok(Some(line)) = lines.next_line().await {
                if !line.trim().is_empty() && in_tx.send(line).is_err() {
                    break;
                }
            }
        });
        let (out, mut rx) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Some(mut text) = rx.recv().await {
                text.push('\n');
                if writer.write_all(text.as_bytes()).await.is_err() || writer.flush().await.is_err()
                {
                    return;
                }
            }
        });
        Ok(Self::over(in_rx, out, listen))
    }

    /// Replies to their requests, everything else to `listen`, whatever
    /// carries the messages; `node.lost` once they stop.
    fn over(
        mut incoming: mpsc::UnboundedReceiver<String>,
        out: mpsc::UnboundedSender<String>,
        listen: Listener,
    ) -> Self {
        let pending: Pending = Arc::default();
        let replies = Arc::clone(&pending);
        let hushed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let quiet = Arc::clone(&hushed);
        let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let over = Arc::clone(&ended);
        let listen = move |frame: Value| {
            if !quiet.load(Ordering::SeqCst) {
                listen(frame);
            }
        };
        tokio::spawn(async move {
            while let Some(text) = incoming.recv().await {
                let Ok(value) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                if value["t"] == "reply" {
                    let id = value["reqId"]
                        .as_str()
                        .or_else(|| value["id"].as_str())
                        .unwrap_or_default();
                    if let Some(waiter) = replies.lock().remove(id) {
                        let _ = waiter.send(value);
                    }
                } else {
                    listen(value);
                }
            }
            // Everybody still waiting hears that the node went.
            over.store(true, Ordering::SeqCst);
            replies.lock().clear();
            listen(json!({ "t": "node.lost" }));
        });
        Self {
            out,
            pending,
            next: Arc::new(AtomicU64::new(1)),
            known: Arc::default(),
            hushed,
            ended,
            older: false,
        }
    }

    /// Stops handing this node's frames to the listener, `node.lost` included: it is being let go on purpose.
    pub fn hush(&self) {
        self.hushed.store(true, Ordering::SeqCst);
    }

    /// Asks `node.info` and keeps what it says: its build and the requests it answers. A node that refuses it is an
    /// older one: its build and its list stay unknown (decision 0180 §1).
    pub async fn learn(&self) {
        if let Ok(info) = self.request(json!({ "t": "node.info" })).await {
            let mut known = self.known.lock();
            known.build = info["build"].as_str().map(str::to_owned);
            known.requests = info["requests"].as_array().map(|r| {
                r.iter()
                    .filter_map(|t| t.as_str().map(str::to_owned))
                    .collect()
            });
        }
    }

    /// The build the node said it is (`node.info`); `None` for an older node.
    #[must_use]
    pub fn build(&self) -> Option<String> {
        self.known.lock().build.clone()
    }

    /// Whether the node is known not to answer `t`: missing from its `node.info`, or refused by name before.
    #[must_use]
    pub fn lacks(&self, t: &str) -> bool {
        self.known.lock().lacks(t)
    }

    /// Whether the node said that it knows `name`. One that has not said what it knows does not.
    #[must_use]
    pub fn lists(&self, name: &str) -> bool {
        let known = self.known.lock();
        known.requests.as_ref().is_some_and(|r| r.contains(name))
    }

    /// Send `request` and wait for nothing: what is typed. The node answers one connection's requests in the
    /// order sent, so keys stay in order; its reply (and a refusal, an exited terminal's) is dropped. Waiting for
    /// each reply before the next key held a burst back by a round trip a key.
    pub fn post(&self, request: &Value) {
        if self.lacks(request["t"].as_str().unwrap_or_default()) {
            return;
        }
        let _ = self.out.send(request.to_string());
    }

    /// Send `request` (an object with `t`; its `id` is set here) and wait for
    /// its reply: the reply's `value`, or the whole reply when it was not
    /// carried out.
    ///
    /// # Errors
    ///
    /// The reply (`ok: false`) by kind ([`CallError::read`]), or [`CallError::Away`] when the node went.
    pub async fn request(&self, mut request: Value) -> Result<Value, CallError> {
        let t = request["t"].as_str().unwrap_or_default().to_owned();
        if self.lacks(&t) {
            return Err(unsupported(&t));
        }
        let id = format!("app-{}", self.next.fetch_add(1, Ordering::Relaxed));
        if let Some(o) = request.as_object_mut() {
            o.insert("id".into(), Value::String(id.clone()));
        } else {
            return Err(CallError::fault("a request is a JSON object with `t`"));
        }
        let (tx, rx) = oneshot::channel();
        self.pending.lock().insert(id.clone(), tx);
        if self.out.send(request.to_string()).is_err() {
            self.pending.lock().remove(&id);
            return Err(lost());
        }
        let reply = match tokio::time::timeout(Duration::from_secs(30), rx).await {
            Ok(Ok(reply)) => reply,
            Ok(Err(_)) => return Err(lost()),
            Err(_) => {
                self.pending.lock().remove(&id);
                return Err(CallError::fault(
                    "the node did not answer within 30 s: `orrery node status` says whether it runs",
                ));
            }
        };
        if reply["ok"] == true {
            return Ok(reply.get("value").cloned().unwrap_or(Value::Null));
        }
        let e = CallError::read(&reply, &t);
        // A node with no `node.info` says what it lacks only by refusing it: remembered, never sent again.
        if matches!(e, CallError::Unsupported(_))
            && !t.is_empty()
            && self.known.lock().refused.insert(t.clone())
        {
            crate::log::info(
                "node",
                &format!("the node does not answer `{t}`: not sent again on this connection"),
            );
        }
        Err(e)
    }
}

impl Node {
    /// Whether this node is no longer the app's: its link is lost, or it was let go on purpose ([`Self::hush`],
    /// a node being replaced). What it held for the app (a view's watches) is gone with it.
    pub fn gone(&self) -> bool {
        self.ended.load(Ordering::SeqCst) || self.hushed.load(Ordering::SeqCst)
    }
}

fn lost() -> CallError {
    CallError::Away(
        "not connected: the node went away; start it again with `orrery node up`".to_owned(),
    )
}

/// Why [`reach`] handed no node back.
#[derive(Debug, PartialEq, Eq)]
pub enum Unreached {
    /// In the node's or the app's own words, with what to do.
    Failed(String),
    /// A node runs here, started by an older Orrery: it knows no terminals, so this app cannot use it. `sessions`:
    /// how many run in it (`None`: it would not say). [`reach`] with `replace` stops it and starts the app's own.
    Old { sessions: Option<u64> },
    /// The `orrery` the app runs is missing, does not run, or is from before this app (see [`harness_fits`]): nothing
    /// else is tried. Orrery installed again brings the right one.
    Outdated,
}

impl std::fmt::Display for Unreached {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Failed(why) => f.write_str(why),
            Self::Old { .. } => f.write_str("the node running here is from an older Orrery: stop it with `orrery node down`, then start again"),
            Self::Outdated => f.write_str("this `orrery` is older than the app needs: install the latest Orrery from getorrery.dev"),
        }
    }
}

impl From<String> for Unreached {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

/// How a start failure begins when the app's own `orrery` refused to start a node: the rest is its first line.
pub const NO_START: &str = "orrery could not start its background service: ";

/// The first check of a start, before any node: whether the `orrery` the app runs ([`harness_bin`]) is one this app
/// can use. It must run, and know `ade import` (there since the desktop app: an older one refuses the name). By what
/// it answers, not its version: the harness released as 0.5.0 and the one inside the app say the same number.
/// One that does not answer in 15 s is let through (a slow disk), and said in the log, with its `--version`.
async fn harness_fits() -> bool {
    tokio::join!(said_version(), fits_harness()).1
}

/// Whether a start asks [`harness_fits`]: never for a `--node` given (it runs elsewhere, with its own `orrery`), else
/// only when the node was not reached (`kept` none) or is not this app's to keep (`Some(false)`).
fn ask_harness(given: bool, kept: Option<bool>) -> bool {
    !given && kept != Some(true)
}

/// Which `orrery` answers, in the log: said when the start has a doubt about it.
async fn said_version() {
    let bin = harness_bin();
    let mut c = tokio::process::Command::new(&bin);
    c.arg("--version")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);
    match tokio::time::timeout(Duration::from_secs(15), c.output()).await {
        Ok(Ok(out)) => crate::log::info(
            "node",
            &format!(
                "`{} --version`: {}",
                bin.display(),
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .next()
                    .unwrap_or("nothing")
            ),
        ),
        Ok(Err(e)) => crate::log::warn("node", &format!("`{}` does not run ({e})", bin.display())),
        Err(_) => crate::log::warn(
            "node",
            &format!("`{} --version` did not answer within 15 s", bin.display()),
        ),
    }
}

async fn fits_harness() -> bool {
    let bin = harness_bin();
    let mut c = tokio::process::Command::new(&bin);
    c.args(["ade", "import", "--help"])
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);
    match tokio::time::timeout(Duration::from_secs(15), c.output()).await {
        Ok(Ok(out)) if out.status.success() => true,
        Ok(Ok(out)) => {
            let said = String::from_utf8_lossy(&out.stderr);
            crate::log::warn(
                "node",
                &format!(
                    "`{}` is older than this app needs: it refused `ade import --help` ({}): {}",
                    bin.display(),
                    out.status,
                    said.lines()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("it said nothing")
                        .trim()
                ),
            );
            false
        }
        Ok(Err(e)) => {
            crate::log::warn(
                "node",
                &format!(
                    "`{}` does not run ({e}): Orrery's own `orrery` is missing or broken",
                    bin.display()
                ),
            );
            false
        }
        Err(_) => {
            crate::log::warn(
                "node",
                &format!(
                    "`{} ade import --help` did not answer within 15 s: going on without the check",
                    bin.display()
                ),
            );
            true
        }
    }
}

/// `<home>/node`, where the node keeps its record (and the desktop its restart note).
#[must_use]
pub fn user_node_dir() -> PathBuf {
    orrery_config::layer::user_dir()
        .unwrap_or_default()
        .join("node")
}

/// The `orrery` the app runs, as a mark: its size and when it was written. Only for a build with no id (`unknown`,
/// built outside git), where nothing else tells two builds apart.
fn stamp() -> Option<String> {
    let meta = std::fs::metadata(harness_bin()).ok()?;
    let at = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(format!("{}-{at}", meta.len()))
}

/// Whether a node of build `theirs` is this app's (decision 0180 §2): the same build id; `unknown` matches nothing.
fn same_build(mine: &str, theirs: Option<&str>) -> bool {
    mine != "unknown" && theirs == Some(mine)
}

/// Whether `node` is this app's own: its build id, or for an app with none (a build outside git) the mark of this
/// very `orrery` that [`start`] leaves in `dir`.
fn ours(node: &Node, dir: &Path) -> bool {
    // A `-dirty` id names no build (two builds of an edited tree share it): the mark decides, as with none.
    if orrery_transport::BUILD != "unknown" && !orrery_transport::BUILD.ends_with("-dirty") {
        return same_build(orrery_transport::BUILD, node.build().as_deref());
    }
    let mark = stamp();
    mark.is_some()
        && std::fs::read_to_string(dir.join("started-by"))
            .ok()
            .map(|s| s.trim().to_owned())
            == mark
}

/// The terminals of `node` whose program still runs. `None`: it did not say.
async fn running_terminals(node: &Node) -> Option<u64> {
    let reply = node.request(json!({ "t": "terminal.list" })).await.ok()?;
    Some(
        reply["terminals"]
            .as_array()?
            .iter()
            .filter(|t| t["exit"].is_null())
            .count() as u64,
    )
}

/// Whether the node serves this app: one from before the terminal service refuses `terminal.list` by name.
/// By what it answers, not its version: the harness released as 0.5.0 and the one inside the app say the same number.
async fn fits(node: &Node) -> bool {
    match node.request(json!({ "t": "terminal.list" })).await {
        Err(e) => !matches!(e, CallError::Unsupported(_)),
        Ok(_) => true,
    }
}

/// `<orrery> node <what>`, its output read, for 15 s at most; no console window over the app.
async fn node_command(what: &[&str]) -> Option<std::process::Output> {
    let mut c = tokio::process::Command::new(harness_bin());
    c.arg("node")
        .args(what)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);
    tokio::time::timeout(Duration::from_secs(15), c.output())
        .await
        .ok()?
        .ok()
}

/// What the app reads of `orrery node status --json` (`Status` in orrery-node's `cmd/node.rs`); the rest is ignored.
#[derive(serde::Deserialize)]
struct NodeStatus {
    #[serde(default)]
    running: bool,
    #[serde(default)]
    sessions: Vec<StatusSession>,
    /// Set when the node did not answer: its sessions are not known.
    #[serde(default)]
    unreachable: Option<String>,
}

#[derive(serde::Deserialize)]
struct StatusSession {
    #[serde(default)]
    state: String,
    #[serde(default)]
    clients: usize,
}

/// The sessions `orrery node status --json` lists that someone would lose: every one but those idle with no client
/// (a node keeps one such session from its start). `None`: not JSON, no node running, or it did not answer.
fn sessions_at_risk(status: &[u8]) -> Option<u64> {
    let s: NodeStatus = serde_json::from_slice(status).ok()?;
    if !s.running || s.unreachable.is_some() {
        return None;
    }
    let idle = |x: &StatusSession| (x.state.is_empty() || x.state == "idle") && x.clients == 0;
    Some(s.sessions.iter().filter(|x| !idle(x)).count() as u64)
}

/// This machine's node, reached as the app starts: `--node` as given, else the one `node.json` records, started
/// when none runs or the recorded one is gone. `step` hears each step as it begins (`service`, `starting` only when
/// a node is started, `connecting`, `replacing` only when an older node is stopped): the desktop's boot screen shows
/// them. A node from an older Orrery (see [`fits`]) or of another build (see [`ours`]) with nothing running in it is
/// replaced without asking; with sessions in it, or when it would not say, only with `replace`. Without `replace`, one
/// of another build that holds sessions is handed back with [`Node::older`] set.
///
/// # Errors
///
/// No node could be found, started or reached, or it refused the client, in its own words with what to do; or the
/// node is an older Orrery's ([`Unreached::Old`]).
pub async fn reach(
    given: Option<&str>,
    token: Option<&str>,
    listen: Listener,
    replace: bool,
    step: impl Fn(&str),
) -> Result<Node, Unreached> {
    // The node recorded here, else one started, is reached first; the `orrery` the app runs is asked whether it fits
    // only when that fails or the node is not this app's to keep (audit 2026-12-17 P13): a start that connects to its
    // own node spawns no probe.
    let (mut node, url) = match reach_any(given, token, Arc::clone(&listen), &step).await {
        Ok(reached) => reached,
        Err(why) => {
            if ask_harness(given.is_some(), None) && !harness_fits().await {
                return Err(Unreached::Outdated);
            }
            return Err(why.into());
        }
    };
    node.learn().await;
    let fit = fits(&node).await;
    // A node of another build than this app's (an earlier version of the app started it, or a terminal): it runs
    // other code and has the environment of that start (its PATH), so it is replaced; with sessions running in it,
    // only with `replace`, else it stays and says so (`older`).
    let left_over = fit && given.is_none() && !ours(&node, &user_node_dir());
    if fit && !left_over {
        return Ok(node);
    }
    // Before keeping or replacing a node that is not ours: the `orrery` that would start the new one must fit.
    if ask_harness(given.is_some(), Some(false)) && !harness_fits().await {
        return Err(Unreached::Outdated);
    }
    let running = if left_over {
        running_terminals(&node).await
    } else {
        None
    };
    if left_over && running != Some(0) && !replace {
        crate::log::warn(
            "node",
            &format!(
                "the node at {url} is another build than this app's (it says {}); {} session(s) run in it, so it stays until it is replaced (or stop it: `orrery node down`)",
                node.build().unwrap_or_else(|| "nothing".to_owned()),
                running.map_or_else(|| "it did not say how many".to_owned(), |n| n.to_string())
            ),
        );
        node.older = true;
        return Ok(node);
    }
    if given.is_some() {
        return Err(Unreached::Failed(format!(
            "the node at {url} is from an older Orrery and cannot run this app's sessions: update Orrery there, or start without `--node`"
        )));
    }
    // Let go of it first, without a word (its `node.lost` is not this app's node going away): while this app is
    // connected, the node counts it as a client of its idle session.
    node.hush();
    drop(node);
    let sessions = if left_over {
        crate::log::info(
            "node",
            &format!(
                "the node at {url} is another build than this app's: replacing it ({} session(s) in it)",
                running.map_or_else(|| "unknown".to_owned(), |n| n.to_string())
            ),
        );
        running
    } else {
        let status = node_command(&["status", "--json"]).await;
        let sessions = status.as_ref().and_then(|o| sessions_at_risk(&o.stdout));
        crate::log::warn(
            "node",
            &format!(
                "the node at {url} is from an older Orrery (no terminal service); sessions in it: {sessions:?}"
            ),
        );
        sessions
    };
    if !replace && sessions != Some(0) {
        return Err(Unreached::Old { sessions });
    }
    step("replacing");
    match node_command(&["down"]).await {
        Some(out) if out.status.success() => {
            crate::log::info("node", "the older node was stopped (`orrery node down`)")
        }
        out => {
            let said = out
                .map(|o| String::from_utf8_lossy(&o.stderr).trim().to_owned())
                .unwrap_or_default();
            crate::log::warn("node", &format!("`orrery node down` failed: {said}"));
            return Err(Unreached::Failed(
                "the older background service did not stop: stop it with `orrery node down`"
                    .to_owned(),
            ));
        }
    }
    step("starting");
    let url = start(Some(&url)).await?;
    crate::log::info(
        "node",
        &format!("replaced the older node; started one at {url}"),
    );
    step("connecting");
    let node = Node::connect(&url, token, listen).await?;
    node.learn().await;
    Ok(node)
}

/// [`reach`] before it asks whether the node fits: the node and where it was reached.
async fn reach_any(
    given: Option<&str>,
    token: Option<&str>,
    listen: Listener,
    step: &impl Fn(&str),
) -> Result<(Node, String), String> {
    step("service");
    let url = match given {
        Some(given) => ws_url(given)?,
        None => {
            let dir = orrery_config::layer::user_dir()
                .ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?
                .join("node");
            match recorded(&dir) {
                Some(url) => {
                    let record = std::fs::read_to_string(dir.join("node.json"))
                        .ok()
                        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                        .unwrap_or_default();
                    crate::log::info(
                        "node",
                        &format!(
                            "a node is recorded in {}: {url}, pid {}, version {}, started in {}",
                            dir.display(),
                            record["pid"],
                            record["version"].as_str().unwrap_or("unknown"),
                            record["workspace"].as_str().unwrap_or("an unknown folder")
                        ),
                    );
                    url
                }
                None => {
                    crate::log::info(
                        "node",
                        &format!("no node is recorded in {}: starting one", dir.display()),
                    );
                    step("starting");
                    start(None).await?
                }
            }
        }
    };
    step("connecting");
    match Node::connect(&url, token, Arc::clone(&listen)).await {
        // The record of a node that is gone (the computer restarted, the node crashed): start one.
        Err(why) if given.is_none() => {
            crate::log::warn(
                "node",
                &format!("the recorded node at {url} did not answer ({why}): starting one"),
            );
            step("starting");
            match start(Some(&url)).await {
                Ok(url) => {
                    crate::log::info("node", &format!("started a node at {url}"));
                    step("connecting");
                    Node::connect(&url, token, listen).await.map(|n| (n, url))
                }
                // Nothing new was recorded: the node is there and refused us, so its own words stand.
                Err(_) => Err(why),
            }
        }
        other => other
            .inspect(|_| crate::log::info("node", &format!("connected to {url}")))
            .map(|n| (n, url)),
    }
}

/// The node's WebSocket for this machine: `--node` as given, else the one
/// `<home>/node/node.json` names, starting the node first when none runs
/// (as `orrery attach` reaches it, decision 0146).
///
/// # Errors
///
/// No node could be found or started, with the command that fixes it.
pub async fn address(given: Option<&str>) -> Result<String, String> {
    if let Some(given) = given {
        return ws_url(given);
    }
    match known(None) {
        Some(url) => Ok(url),
        None => start(None).await,
    }
}

/// [`address`] without starting a node: none when none is recorded.
#[must_use]
pub fn known(given: Option<&str>) -> Option<String> {
    match given {
        Some(given) => ws_url(given).ok(),
        None => recorded(&orrery_config::layer::user_dir()?.join("node")),
    }
}

/// Starts this machine's node (`orrery node up`) and waits for the address it records. `stale` is an address
/// that answered nothing (the record of a node that is gone): only another one is taken.
///
/// # Errors
///
/// No node could be started, with the command that fixes it.
pub async fn start(stale: Option<&str>) -> Result<String, String> {
    let dir = orrery_config::layer::user_dir()
        .ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?
        .join("node");
    let orrery = harness_bin();
    let mut up = tokio::process::Command::new(&orrery);
    // The node keeps its session store in the folder it starts in. An app opened from the Finder starts in `/`
    // (read-only: the node stopped at once), one installed on Windows in its program folder: Orrery's home instead.
    // When that home cannot be made, the app's folder if it takes files, else the user's home.
    let home = dir.parent().unwrap_or(&dir);
    let folder = match std::fs::create_dir_all(home) {
        Ok(()) => Some(home.to_path_buf()),
        Err(e) => {
            let cwd = std::env::current_dir().ok();
            let folder = crate::start_folder(
                cwd.as_deref(),
                cwd.as_deref().is_some_and(crate::writable),
                crate::user_home().as_deref(),
            );
            let said = folder.as_deref().map_or_else(
                || "the app's own folder".to_owned(),
                |f| f.display().to_string(),
            );
            crate::log::warn(
                "node",
                &format!(
                    "{} cannot be made ({e}): the node starts in {said}",
                    home.display()
                ),
            );
            folder
        }
    };
    if let Some(folder) = &folder {
        up.current_dir(folder);
    }
    crate::log::info(
        "node",
        &format!(
            "starting a node: `{} node up` in {}",
            orrery.display(),
            folder.as_deref().map_or_else(
                || "the app's own folder".to_owned(),
                |f| f.display().to_string()
            )
        ),
    );
    up.args(["node", "up"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    // No console window flashes up over the app (window mode) while it runs.
    #[cfg(windows)]
    up.creation_flags(0x0800_0000);
    match up.output().await {
        Err(e) => {
            return Err(format!(
                "no node runs and `{}` could not start one ({e}): run `orrery node up`, or pass `--node <url>`",
                orrery.display()
            ));
        }
        // It said why on its way out: those words, not ten seconds of waiting for a node that is not coming.
        Ok(out) if !out.status.success() => {
            let said = String::from_utf8_lossy(&out.stderr);
            crate::log::warn(
                "node",
                &format!(
                    "`{} node up` failed ({}): {}",
                    orrery.display(),
                    out.status,
                    said.trim()
                ),
            );
            // What the node itself wrote before it stopped, whole: `up` quotes only its last lines.
            if let Ok(log) = std::fs::read_to_string(dir.join("node.log")) {
                let tail: Vec<&str> = log.lines().rev().take(40).collect();
                crate::log::warn(
                    "node",
                    &format!(
                        "the end of {}:\n{}",
                        dir.join("node.log").display(),
                        tail.into_iter().rev().collect::<Vec<_>>().join("\n")
                    ),
                );
            }
            return Err(up_failure(&said));
        }
        Ok(_) => {}
    }
    for _ in 0..50 {
        if let Some(url) = recorded(&dir).filter(|url| Some(url.as_str()) != stale) {
            // Whose node this is, for a build with no id (`ours`).
            if let Some(mark) = stamp() {
                let _ = std::fs::write(dir.join("started-by"), mark);
            }
            return Ok(url);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    crate::log::warn(
        "node",
        &format!(
            "`{} node up` ended well, but no new address was written to {} within 10 s",
            orrery.display(),
            dir.join("node.json").display()
        ),
    );
    Err("the node did not start within 10 s: `orrery node status` says why".into())
}

/// Why `orrery node up` failed, from what it wrote: [`NO_START`] and its first line (`orrery: <what>`). The log has
/// the rest and the program's path. When the node itself stopped as it started, `up` quotes the end of the node's log
/// under its own line: the node's last `orrery: …` there is the reason, and it is said in place of `up`'s.
fn up_failure(said: &str) -> String {
    let mut lines = said.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or("it said nothing");
    let first = lines.rfind(|l| l.starts_with("orrery: ")).unwrap_or(first);
    let what = first
        .strip_prefix("orrery: ")
        .unwrap_or(first)
        .trim_end_matches(['.', ':']);
    format!("{NO_START}{what}")
}

/// The `http` a node's `node.json` records, as its WebSocket.
fn recorded(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("node.json")).ok()?;
    let file: Value = serde_json::from_str(&text).ok()?;
    ws_url(file["http"].as_str()?).ok()
}

/// `http://a:1` -> `ws://a:1/ws`; a `ws://` URL is kept as given.
fn ws_url(given: &str) -> Result<String, String> {
    let (scheme, rest) = given.split_once("://").ok_or_else(|| {
        format!("`{given}` is not a node address: `http://127.0.0.1:<port>` or `ws://…/ws`")
    })?;
    let scheme = match scheme {
        "http" | "ws" => "ws",
        "https" | "wss" => "wss",
        other => {
            return Err(format!(
                "`{other}://` is not a node address: use http(s):// or ws(s)://"
            ));
        }
    };
    let rest = rest.trim_end_matches('/');
    Ok(if rest.contains('/') {
        format!("{scheme}://{rest}")
    } else {
        format!("{scheme}://{rest}/ws")
    })
}

/// The harness: `ORRERY_HARNESS_BIN` (what `pnpm desktop:dev` passes), else
/// `orrery` beside this binary, else the one on `PATH`.
pub fn harness_bin() -> PathBuf {
    if let Some(bin) = std::env::var_os("ORRERY_HARNESS_BIN").filter(|b| !b.is_empty()) {
        return PathBuf::from(bin);
    }
    let name = if cfg!(windows) {
        "orrery.exe"
    } else {
        "orrery"
    };
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join(name)))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("orrery"))
}

#[cfg(test)]
mod tests {
    use super::{same_build, ws_url};

    #[test]
    fn a_failed_start_says_the_nodes_own_first_line_and_the_command() {
        let why = super::up_failure("\norrery: could not open /x/node.log: denied\n  fix  chmod\n");
        assert_eq!(
            why,
            "orrery could not start its background service: could not open /x/node.log: denied"
        );
        assert!(super::up_failure("").contains("it said nothing"));
        // The node stopped as it started: its own last words, quoted from its log, are the reason.
        let stopped = "orrery: the node stopped as it started (exit code: 1)
  run it in the foreground to see why  orrery node run
  loading
  orrery: the extension `git` needs an Orrery newer than 0.3.3: update Orrery
";
        assert_eq!(
            super::up_failure(stopped),
            "orrery could not start its background service: the extension `git` needs an Orrery newer than 0.3.3: update Orrery"
        );
    }

    /// Only the same build id makes a node the app's own (decision 0180 §2); `unknown` matches nothing.
    #[test]
    fn a_node_is_the_apps_own_only_with_the_same_build_id() {
        assert!(same_build("abc123", Some("abc123")));
        assert!(!same_build("abc123", Some("def456")), "another build");
        assert!(!same_build("abc123", None), "an older node: no node.info");
        assert!(
            !same_build("unknown", Some("unknown")),
            "a build outside git is nobody's"
        );
    }

    /// A node reached after the shell sent the sessions' folders is told them, and the views refused for a folder
    /// load again (the Mac report at 0.30.20: every stopped session's folder refused until the sessions changed).
    #[tokio::test]
    async fn a_node_reached_later_is_told_the_folders_the_shell_sent() {
        let core = crate::host::Core::new(tokio::runtime::Handle::current(), std::env::temp_dir());
        let (node, fake) =
            fake_node(|_| Some(serde_json::json!({ "ok": true, "value": {} }))).await;
        core.tell_folders(&node).await;
        assert!(
            fake.lock().is_empty(),
            "nothing sent by the shell yet: nothing told"
        );
        core.shared.lock().folders = Some(
            serde_json::json!({ "t": "sessions.folders", "from": "desktop", "folders": ["/w/shop"] }),
        );
        core.tell_folders(&node).await;
        assert_eq!(*fake.lock(), ["sessions.folders"]);
        assert!(
            core.shared.lock().folders_told,
            "the views refused outside load again"
        );
        // As the desktop's start takes a node: told first, then the app's node.
        assert!(core.node.lock().is_none());
        core.take_node(node).await;
        assert_eq!(*fake.lock(), ["sessions.folders", "sessions.folders"]);
        assert!(core.node.lock().is_some());
    }

    /// A fake node over lines: the hello, then each request answered by `answer` (`None`: no reply); the `t` of
    /// every request it received comes back when the app side hangs up.
    async fn fake_node(
        answer: fn(&str) -> Option<serde_json::Value>,
    ) -> (super::Node, std::sync::Arc<parking_lot::Mutex<Vec<String>>>) {
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
        let (app_side, node_side) = tokio::io::duplex(4096);
        let (app_r, app_w) = tokio::io::split(app_side);
        let (node_r, mut node_w) = tokio::io::split(node_side);
        // Written before each reply is sent, and read after the last awaited request: a split in-memory stream
        // never hangs up while the app's reader lives, so nothing waits for that.
        let seen = std::sync::Arc::new(parking_lot::Mutex::new(Vec::new()));
        let fake = std::sync::Arc::clone(&seen);
        tokio::spawn(async move {
            let mut lines = BufReader::new(node_r).lines();
            lines.next_line().await.unwrap().unwrap();
            node_w
                .write_all(b"{\"format\":\"json\",\"protocol\":\"1.0\"}\n")
                .await
                .unwrap();
            while let Ok(Some(line)) = lines.next_line().await {
                let ask: serde_json::Value = serde_json::from_str(&line).unwrap();
                let t = ask["t"].as_str().unwrap().to_owned();
                seen.lock().push(t.clone());
                if let Some(mut reply) = answer(&t) {
                    reply["t"] = "reply".into();
                    reply["reqId"] = ask["id"].clone();
                    node_w
                        .write_all(format!("{reply}\n").as_bytes())
                        .await
                        .unwrap();
                }
            }
        });
        let node = super::Node::lines(app_r, app_w, std::sync::Arc::new(|_| {}))
            .await
            .unwrap();
        (node, fake)
    }

    /// A request missing from the node's `node.info` is not sent: it is answered `unsupported` at once.
    #[tokio::test]
    async fn a_request_the_node_does_not_list_is_not_sent() {
        let (node, fake) = fake_node(|t| match t {
            "node.info" => Some(serde_json::json!({ "ok": true, "value": { "build": "b1", "requests": ["node.info", "terminal.list"] } })),
            _ => Some(serde_json::json!({ "ok": true, "value": {} })),
        })
        .await;
        node.learn().await;
        assert_eq!(node.build().as_deref(), Some("b1"));
        let no = node
            .request(serde_json::json!({ "t": "sessions.folders" }))
            .await
            .unwrap_err();
        assert_eq!(
            no,
            super::CallError::Unsupported(
                "this node does not answer `sessions.folders`: update Orrery there".into()
            )
        );
        assert_eq!(no.wire()["unsupported"], true, "the wire still says it");
        node.post(&serde_json::json!({ "t": "sessions.folders" }));
        node.request(serde_json::json!({ "t": "terminal.list" }))
            .await
            .unwrap();
        assert_eq!(*fake.lock(), ["node.info", "terminal.list"]);
    }

    /// A node with no `node.info` (an older one): a request it refuses by name is remembered and not sent again.
    #[tokio::test]
    async fn a_request_an_older_node_refused_by_name_is_not_sent_again() {
        let (node, fake) = fake_node(|t| match t {
            "terminal.list" => Some(serde_json::json!({ "ok": true, "value": { "terminals": [] } })),
            other => Some(serde_json::json!({ "ok": false, "error": format!("unknown variant `{other}`, expected one of `terminal.list`") })),
        })
        .await;
        node.learn().await;
        assert_eq!(node.build(), None, "an older node says no build");
        let first = node
            .request(serde_json::json!({ "t": "sessions.folders" }))
            .await
            .unwrap_err();
        assert!(matches!(first, super::CallError::Unsupported(_)), "{first}");
        let again = node
            .request(serde_json::json!({ "t": "sessions.folders" }))
            .await
            .unwrap_err();
        assert!(matches!(again, super::CallError::Unsupported(_)), "{again}");
        assert!(node.lacks("sessions.folders") && !node.lacks("terminal.list"));
        node.request(serde_json::json!({ "t": "terminal.list" }))
            .await
            .unwrap();
        assert_eq!(
            *fake.lock(),
            ["node.info", "sessions.folders", "terminal.list"]
        );
    }

    /// Audit 2026-12-17 A5: a reply's kind comes from its fields, never its words: rewording the message does not
    /// change it. Only a node that sends no `code` is read by serde's words, to find a request it does not know.
    #[test]
    fn a_call_error_is_read_by_its_kind_not_its_words() {
        use super::CallError;
        use serde_json::json;
        let read = |v: serde_json::Value| CallError::read(&v, "view.read");
        let refused = read(
            json!({ "ok": false, "error": "not connected: unknown variant `view.read`", "refused": { "why": "w", "fix": "f" } }),
        );
        assert_eq!(refused, CallError::refused("w", "f"));
        let outside = read(json!({ "refused": { "why": "w", "fix": "f", "outside": true } }));
        assert_eq!(
            outside.wire(),
            json!({ "refused": { "why": "w", "fix": "f", "outside": true } }),
            "kept on the wire"
        );
        for words in ["this node does not answer `view.read`", "anything at all"] {
            let coded =
                read(json!({ "error": words, "code": orrery_transport::reply::UNSUPPORTED }));
            assert!(matches!(coded, CallError::Unsupported(_)), "{words}");
            assert!(
                matches!(
                    read(json!({ "error": words, "unsupported": true })),
                    CallError::Unsupported(_)
                ),
                "{words}"
            );
        }
        // A coded reply is its code, whatever its words say.
        let coded = read(json!({ "error": "unknown variant `view.read`", "code": "too_large" }));
        assert_eq!(
            coded,
            CallError::Fault {
                error: "unknown variant `view.read`".into(),
                code: Some("too_large".into())
            }
        );
        assert_eq!(
            coded.wire(),
            json!({ "error": "unknown variant `view.read`", "code": "too_large" })
        );
        // The shortcut's fallback: an uncoded older node, by serde's words for this request only.
        assert!(matches!(
            read(json!({ "error": "unknown variant `view.read`, expected one of `x`" })),
            CallError::Unsupported(_)
        ));
        assert!(matches!(
            read(json!({ "error": "unknown variant `view.list`" })),
            CallError::Fault { .. }
        ));
        // Away is made, not read: its words are free, and the wire is as before.
        assert_eq!(
            super::lost().wire(),
            json!({ "error": "not connected: the node went away; start it again with `orrery node up`" })
        );
        // The host's string answers read back to the same kind.
        assert_eq!(
            CallError::from_wire(&CallError::refused("w", "f").to_string()),
            CallError::refused("w", "f")
        );
        assert_eq!(
            CallError::from_wire("it broke"),
            CallError::fault("it broke")
        );
        assert_eq!(CallError::refused("w", "f").said(), "w: f");
    }

    #[test]
    fn node_status_json_says_the_sessions_at_risk() {
        let at = |v: serde_json::Value| super::sessions_at_risk(v.to_string().as_bytes());
        let s = |id: &str, state: &str, clients: u32| serde_json::json!({ "id": id, "state": state, "clients": clients, "started_ms": 1 });
        assert_eq!(
            at(
                serde_json::json!({ "running": true, "pid": 5, "sessions": [s("01a2", "idle", 0)] })
            ),
            Some(0),
            "idle with no client: nothing to lose"
        );
        assert_eq!(
            at(
                serde_json::json!({ "running": true, "sessions": [s("a", "running", 1), s("b", "", 0), s("c", "idle", 2)] })
            ),
            Some(2)
        );
        assert_eq!(
            at(serde_json::json!({ "running": true, "sessions": [] })),
            Some(0),
            "none: nothing to lose"
        );
        assert_eq!(
            at(
                serde_json::json!({ "running": true, "sessions": [], "unreachable": "it did not answer" })
            ),
            None
        );
        assert_eq!(
            at(serde_json::json!({ "running": false, "sessions": [] })),
            None
        );
        assert_eq!(
            super::sessions_at_risk(b"orrery: no node is running"),
            None,
            "not JSON"
        );
    }

    #[test]
    fn the_harness_is_asked_only_when_the_node_is_not_reached_or_not_kept() {
        assert!(
            !super::ask_harness(false, Some(true)),
            "reached, fits, ours: no probe at start"
        );
        assert!(
            super::ask_harness(false, Some(false)),
            "another build or an older node: asked before replacing it"
        );
        assert!(
            super::ask_harness(false, None),
            "not reached: asked, to say why"
        );
        assert!(
            !super::ask_harness(true, None),
            "`--node` runs elsewhere: never asked"
        );
    }

    #[test]
    fn a_node_address_becomes_its_websocket() {
        assert_eq!(
            ws_url("http://127.0.0.1:7400").unwrap(),
            "ws://127.0.0.1:7400/ws"
        );
        assert_eq!(ws_url("https://box:1/").unwrap(), "wss://box:1/ws");
        assert_eq!(ws_url("ws://a:2/ws").unwrap(), "ws://a:2/ws");
        assert!(ws_url("pipe:x").is_err());
        assert!(ws_url("ftp://x").is_err());
    }

    /// A fake node on the other end of a pipe, as `orrery node --stdio` is:
    /// the hello first, a reply by `reqId`, a frame, then it hangs up.
    #[tokio::test]
    async fn the_wire_over_lines_says_hello_first_and_hears_replies_by_req_id() {
        use parking_lot::Mutex;
        use std::sync::Arc;
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};

        let (app_side, node_side) = tokio::io::duplex(4096);
        let (app_r, app_w) = tokio::io::split(app_side);
        let (node_r, mut node_w) = tokio::io::split(node_side);
        let fake = tokio::spawn(async move {
            let mut lines = BufReader::new(node_r).lines();
            let hello: serde_json::Value =
                serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(hello["client"], "orrery-app");
            node_w
                .write_all(b"{\"format\":\"json\",\"protocol\":\"1.0\"}\n")
                .await
                .unwrap();
            let ask: serde_json::Value =
                serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(ask["t"], "terminal.list");
            let reply = serde_json::json!({ "t": "reply", "reqId": ask["id"], "ok": true, "value": { "terminals": [] } });
            node_w
                .write_all(
                    format!(
                        "{{\"t\":\"terminal.exit\",\"terminal\":\"t-01\",\"code\":0}}\n{reply}\n"
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
            // Hanging up is the connection lost.
        });
        let heard = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&heard);
        let node = super::Node::lines(
            app_r,
            app_w,
            Arc::new(move |f| log.lock().push(f["t"].as_str().unwrap_or("").to_owned())),
        )
        .await
        .unwrap();
        let value = node
            .request(serde_json::json!({ "t": "terminal.list" }))
            .await
            .unwrap();
        assert_eq!(value, serde_json::json!({ "terminals": [] }));
        fake.await.unwrap();
        for _ in 0..50 {
            if heard.lock().iter().any(|t| t == "node.lost") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(*heard.lock(), ["terminal.exit", "node.lost"]);
        assert!(node.gone(), "a node whose messages stopped is gone");
    }
}
