//! The connection to this machine's node (decision 0145, plan 53 wire): the
//! node's WebSocket, a `Hello` in and a `HelloAck` out as `orrery attach`
//! speaks, then one JSON object per message both ways. Replies (`t: reply`)
//! answer requests by id; every other message (`terminal.output`,
//! `terminal.exit`, `view.changed`, AG-UI frames) goes to the listener.
//!
//! Another machine's node speaks the same wire over `ssh <host> orrery node
//! --stdio` ([`Node::lines`], `machines.rs`): one JSON object per line.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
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

/// What a request got back when it was not carried out: the reply as the
/// node wrote it (`error`, `refused: { why, fix }`, `code`).
pub type Refusal = Value;

type Pending = Arc<Mutex<HashMap<String, oneshot::Sender<Value>>>>;
/// Everything that is not a reply, as it arrived.
pub type Listener = Arc<dyn Fn(Value) + Send + Sync>;

/// A connected node. Cheap to clone.
#[derive(Clone)]
pub struct Node {
    out: mpsc::UnboundedSender<String>,
    pending: Pending,
    next: Arc<AtomicU64>,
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
                    if let Some(waiter) = replies.lock().expect("pending").remove(id) {
                        let _ = waiter.send(value);
                    }
                } else {
                    listen(value);
                }
            }
            // Everybody still waiting hears that the node went.
            replies.lock().expect("pending").clear();
            listen(json!({ "t": "node.lost" }));
        });
        Self {
            out,
            pending,
            next: Arc::new(AtomicU64::new(1)),
        }
    }

    /// Send `request` and wait for nothing: what is typed. The node answers one connection's requests in the
    /// order sent, so keys stay in order; its reply (and a refusal, an exited terminal's) is dropped. Waiting for
    /// each reply before the next key held a burst back by a round trip a key.
    pub fn post(&self, request: &Value) {
        let _ = self.out.send(request.to_string());
    }

    /// Send `request` (an object with `t`; its `id` is set here) and wait for
    /// its reply: the reply's `value`, or the whole reply when it was not
    /// carried out.
    ///
    /// # Errors
    ///
    /// The reply (`ok: false`), or a made-up one when the node went.
    pub async fn request(&self, mut request: Value) -> Result<Value, Refusal> {
        let id = format!("app-{}", self.next.fetch_add(1, Ordering::Relaxed));
        if let Some(o) = request.as_object_mut() {
            o.insert("id".into(), Value::String(id.clone()));
        } else {
            return Err(json!({ "error": "a request is a JSON object with `t`" }));
        }
        let (tx, rx) = oneshot::channel();
        self.pending.lock().expect("pending").insert(id.clone(), tx);
        if self.out.send(request.to_string()).is_err() {
            self.pending.lock().expect("pending").remove(&id);
            return Err(lost());
        }
        let reply = match tokio::time::timeout(Duration::from_secs(30), rx).await {
            Ok(Ok(reply)) => reply,
            Ok(Err(_)) => return Err(lost()),
            Err(_) => {
                self.pending.lock().expect("pending").remove(&id);
                return Err(
                    json!({ "error": "the node did not answer within 30 s: `orrery node status` says whether it runs" }),
                );
            }
        };
        if reply["ok"] == true {
            Ok(reply.get("value").cloned().unwrap_or(Value::Null))
        } else {
            Err(reply)
        }
    }
}

fn lost() -> Value {
    json!({ "error": "not connected: the node went away; start it again with `orrery node up`" })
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
/// One that does not answer in 15 s is let through (a slow disk), and said in the log.
async fn harness_fits() -> bool {
    let bin = harness_bin();
    let mut c = tokio::process::Command::new(&bin);
    c.args(["ade", "import", "--help"]).stdin(std::process::Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);
    match tokio::time::timeout(Duration::from_secs(15), c.output()).await {
        Ok(Ok(out)) if out.status.success() => true,
        Ok(Ok(out)) => {
            let said = String::from_utf8_lossy(&out.stderr);
            crate::log::warn("node", &format!(
                "`{}` is older than this app needs: it refused `ade import --help` ({}): {}",
                bin.display(), out.status, said.lines().find(|l| !l.trim().is_empty()).unwrap_or("it said nothing").trim()
            ));
            false
        }
        Ok(Err(e)) => {
            crate::log::warn("node", &format!("`{}` does not run ({e}): Orrery's own `orrery` is missing or broken", bin.display()));
            false
        }
        Err(_) => {
            crate::log::warn("node", &format!("`{} ade import --help` did not answer within 15 s: going on without the check", bin.display()));
            true
        }
    }
}

/// `<home>/node`, where the node keeps its record.
fn user_node_dir() -> PathBuf {
    orrery_config::layer::user_dir().unwrap_or_default().join("node")
}

/// The `orrery` the app runs, as a mark: its size and when it was written. An update of the app changes it.
fn stamp() -> Option<String> {
    let meta = std::fs::metadata(harness_bin()).ok()?;
    let at = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(format!("{}-{at}", meta.len()))
}

/// Whether the node recorded in `dir` was started by this very `orrery` ([`start`] leaves its mark there).
fn ours(dir: &Path) -> bool {
    let mark = stamp();
    mark.is_some() && std::fs::read_to_string(dir.join("started-by")).ok().map(|s| s.trim().to_owned()) == mark
}

/// The terminals of `node` whose program still runs. `None`: it did not say.
async fn running_terminals(node: &Node) -> Option<u64> {
    let reply = node.request(json!({ "t": "terminal.list" })).await.ok()?;
    Some(reply["terminals"].as_array()?.iter().filter(|t| t["exit"].is_null()).count() as u64)
}

/// Whether the node serves this app: one from before the terminal service refuses `terminal.list` by name.
/// By what it answers, not its version: the harness released as 0.5.0 and the one inside the app say the same number.
async fn fits(node: &Node) -> bool {
    match node.request(json!({ "t": "terminal.list" })).await {
        Err(reply) => !reply["error"].as_str().is_some_and(|e| e.contains("unknown variant")),
        Ok(_) => true,
    }
}

/// `<orrery> node <what>`, its output read, for 15 s at most; no console window over the app.
async fn node_command(what: &str) -> Option<std::process::Output> {
    let mut c = tokio::process::Command::new(harness_bin());
    c.args(["node", what]).stdin(std::process::Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);
    tokio::time::timeout(Duration::from_secs(15), c.output()).await.ok()?.ok()
}

/// The sessions `orrery node status` lists that someone would lose: every one under its `sessions N` line but those
/// idle with no client (a node keeps one such session from its start). `None`: no such line.
fn sessions_line(status: &str) -> Option<u64> {
    let mut lines = status.lines().skip_while(|l| !l.trim_start().starts_with("sessions "));
    let total: u64 = lines.next()?.split_whitespace().nth(1)?.parse().ok()?;
    let unused = lines.take_while(|l| l.starts_with(' ')).filter(|l| l.contains(" idle ") && l.contains(" 0 clients")).count() as u64;
    Some(total.saturating_sub(unused))
}

/// This machine's node, reached as the app starts: `--node` as given, else the one `node.json` records, started
/// when none runs or the recorded one is gone. `step` hears each step as it begins (`service`, `starting` only when
/// a node is started, `connecting`, `replacing` only when an older node is stopped): the desktop's boot screen shows
/// them. A node from an older Orrery (see [`fits`]) with nothing running in it is replaced without asking; with
/// sessions in it, or when it would not say, only with `replace`.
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
    // In order: the `orrery` the app runs, then the node recorded here, then starting one. A node given by
    // `--node` runs elsewhere, with its own `orrery`: this one starts nothing, so it is not asked.
    if given.is_none() && !harness_fits().await {
        return Err(Unreached::Outdated);
    }
    // An older node is let go without a word: its `node.lost` is not this app's node going away.
    let quiet = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let gated: Listener = {
        let (quiet, listen) = (Arc::clone(&quiet), Arc::clone(&listen));
        Arc::new(move |frame| {
            if !quiet.load(Ordering::SeqCst) {
                listen(frame);
            }
        })
    };
    let (node, url) = reach_any(given, token, gated, &step).await?;
    let fit = fits(&node).await;
    // A node this app's own `orrery` did not start (an earlier version of the app did, or a terminal): it runs
    // older code and has the environment of that start (its PATH), so it is replaced, but never under a session
    // that runs: then it stays until none does.
    let left_over = fit && given.is_none() && !ours(&user_node_dir());
    let running = if left_over { running_terminals(&node).await } else { None };
    if fit && (!left_over || running != Some(0)) {
        if left_over {
            crate::log::warn("node", &format!(
                "the node at {url} was not started by this version of the app; {} session(s) run in it, so it stays: it is replaced at a start with none running (or stop it: `orrery node down`)",
                running.map_or_else(|| "it did not say how many".to_owned(), |n| n.to_string())
            ));
        }
        return Ok(node);
    }
    if given.is_some() {
        return Err(Unreached::Failed(format!(
            "the node at {url} is from an older Orrery and cannot run this app's sessions: update Orrery there, or start without `--node`"
        )));
    }
    // Let go of it first: while this app is connected, the node counts it as a client of its idle session.
    quiet.store(true, Ordering::SeqCst);
    drop(node);
    let sessions = if left_over {
        crate::log::info("node", &format!("the node at {url} was not started by this version of the app and nothing runs in it: replacing it"));
        Some(0)
    } else {
        let status = node_command("status").await;
        let sessions = status.as_ref().and_then(|o| sessions_line(&String::from_utf8_lossy(&o.stdout)));
        crate::log::warn("node", &format!("the node at {url} is from an older Orrery (no terminal service); sessions in it: {sessions:?}"));
        sessions
    };
    if !replace && sessions != Some(0) {
        return Err(Unreached::Old { sessions });
    }
    step("replacing");
    match node_command("down").await {
        Some(out) if out.status.success() => crate::log::info("node", "the older node was stopped (`orrery node down`)"),
        out => {
            let said = out.map(|o| String::from_utf8_lossy(&o.stderr).trim().to_owned()).unwrap_or_default();
            crate::log::warn("node", &format!("`orrery node down` failed: {said}"));
            return Err(Unreached::Failed("the older background service did not stop: stop it with `orrery node down`".to_owned()));
        }
    }
    step("starting");
    let url = start(Some(&url)).await?;
    crate::log::info("node", &format!("replaced the older node; started one at {url}"));
    step("connecting");
    Ok(Node::connect(&url, token, listen).await?)
}

/// [`reach`] before it asks whether the node fits: the node and where it was reached.
async fn reach_any(given: Option<&str>, token: Option<&str>, listen: Listener, step: &impl Fn(&str)) -> Result<(Node, String), String> {
    step("service");
    let url = match given {
        Some(given) => ws_url(given)?,
        None => {
            let dir = orrery_config::layer::user_dir()
                .ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?
                .join("node");
            // Which `orrery` answers, said once per start and off the start's own path (it is a process to run).
            tokio::spawn(async {
                let bin = harness_bin();
                let mut c = tokio::process::Command::new(&bin);
                c.arg("--version").stdin(std::process::Stdio::null()).kill_on_drop(true);
                #[cfg(windows)]
                c.creation_flags(0x0800_0000);
                match tokio::time::timeout(Duration::from_secs(15), c.output()).await {
                    Ok(Ok(out)) => crate::log::info("node", &format!("`{} --version`: {}", bin.display(), String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or("nothing"))),
                    Ok(Err(e)) => crate::log::warn("node", &format!("`{}` does not run ({e})", bin.display())),
                    Err(_) => crate::log::warn("node", &format!("`{} --version` did not answer within 15 s", bin.display())),
                }
            });
            match recorded(&dir) {
                Some(url) => {
                    let record = std::fs::read_to_string(dir.join("node.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or_default();
                    crate::log::info("node", &format!(
                        "a node is recorded in {}: {url}, pid {}, version {}, started in {}",
                        dir.display(), record["pid"], record["version"].as_str().unwrap_or("unknown"), record["workspace"].as_str().unwrap_or("an unknown folder")
                    ));
                    url
                }
                None => {
                    crate::log::info("node", &format!("no node is recorded in {}: starting one", dir.display()));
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
            crate::log::warn("node", &format!("the recorded node at {url} did not answer ({why}): starting one"));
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
        other => other.inspect(|_| crate::log::info("node", &format!("connected to {url}"))).map(|n| (n, url)),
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
    let dir = orrery_config::layer::user_dir()
        .ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?
        .join("node");
    if let Some(url) = recorded(&dir) {
        return Ok(url);
    }
    start(None).await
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
    let home = dir.parent().unwrap_or(&dir);
    match std::fs::create_dir_all(home) {
        Ok(()) => {
            up.current_dir(home);
        }
        Err(e) => crate::log::warn("node", &format!("{} cannot be made ({e}): the node starts in the app's own folder", home.display())),
    }
    crate::log::info("node", &format!("starting a node: `{} node up` in {}", orrery.display(), home.display()));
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
            crate::log::warn("node", &format!("`{} node up` failed ({}): {}", orrery.display(), out.status, said.trim()));
            // What the node itself wrote before it stopped, whole: `up` quotes only its last lines.
            if let Ok(log) = std::fs::read_to_string(dir.join("node.log")) {
                let tail: Vec<&str> = log.lines().rev().take(40).collect();
                crate::log::warn("node", &format!("the end of {}:\n{}", dir.join("node.log").display(), tail.into_iter().rev().collect::<Vec<_>>().join("\n")));
            }
            return Err(up_failure(&said));
        }
        Ok(_) => {}
    }
    for _ in 0..50 {
        if let Some(url) = recorded(&dir).filter(|url| Some(url.as_str()) != stale) {
            // Whose node this is: a later version of the app sees it is not its own (`ours`).
            if let Some(mark) = stamp() {
                let _ = std::fs::write(dir.join("started-by"), mark);
            }
            return Ok(url);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    crate::log::warn("node", &format!("`{} node up` ended well, but no new address was written to {} within 10 s", orrery.display(), dir.join("node.json").display()));
    Err("the node did not start within 10 s: `orrery node status` says why".into())
}

/// Why `orrery node up` failed, from what it wrote: [`NO_START`] and its first line (`orrery: <what>`). The log has
/// the rest and the program's path. When the node itself stopped as it started, `up` quotes the end of the node's log
/// under its own line: the node's last `orrery: …` there is the reason, and it is said in place of `up`'s.
fn up_failure(said: &str) -> String {
    let mut lines = said.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or("it said nothing");
    let first = lines.filter(|l| l.starts_with("orrery: ")).last().unwrap_or(first);
    let what = first.strip_prefix("orrery: ").unwrap_or(first).trim_end_matches(['.', ':']);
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

/// The harness: `ORRERY_HARNESS_BIN` (what `orrery --ade` passes), else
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
    use super::{ours, stamp, ws_url};

    #[test]
    fn a_failed_start_says_the_nodes_own_first_line_and_the_command() {
        let why = super::up_failure("\norrery: could not open /x/node.log: denied\n  fix  chmod\n");
        assert_eq!(why, "orrery could not start its background service: could not open /x/node.log: denied");
        assert!(super::up_failure("").contains("it said nothing"));
        // The node stopped as it started: its own last words, quoted from its log, are the reason.
        let stopped = "orrery: the node stopped as it started (exit code: 1)
  run it in the foreground to see why  orrery node run
  loading
  orrery: the extension `git` needs an Orrery newer than 0.3.3: update Orrery
";
        assert_eq!(super::up_failure(stopped), "orrery could not start its background service: the extension `git` needs an Orrery newer than 0.3.3: update Orrery");
    }

    /// Only the mark of this very `orrery` makes a node the app's own: none, or another version's, does not.
    #[test]
    fn a_node_is_the_apps_own_only_with_this_orrerys_mark() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!ours(dir.path()), "no mark");
        std::fs::write(dir.path().join("started-by"), "1-1").unwrap();
        assert!(!ours(dir.path()), "another version's mark");
        if let Some(mark) = stamp() {
            std::fs::write(dir.path().join("started-by"), format!("{mark}
")).unwrap();
            assert!(ours(dir.path()));
        }
    }

    #[test]
    fn the_sessions_line_of_node_status_is_read() {
        let status = "node     LdZa · pid 5 · v0.3.3\npipe     pipe:x\nsessions 1\n  01a2  idle  0 clients  /Users/x\n";
        assert_eq!(super::sessions_line(status), Some(0), "idle with no client: nothing to lose");
        assert_eq!(super::sessions_line("sessions 2
  a  running  1 clients  /x
  b  idle  0 clients  /y
"), Some(1));
        assert_eq!(super::sessions_line("sessions 0\n"), Some(0));
        assert_eq!(super::sessions_line("orrery: no node is running"), None);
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
        use std::sync::{Arc, Mutex};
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
            Arc::new(move |f| {
                log.lock()
                    .unwrap()
                    .push(f["t"].as_str().unwrap_or("").to_owned())
            }),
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
            if heard.lock().unwrap().iter().any(|t| t == "node.lost") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(*heard.lock().unwrap(), ["terminal.exit", "node.lost"]);
    }
}
