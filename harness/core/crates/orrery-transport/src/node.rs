//! The sessions table: one node, many sessions (platform plan 01).
//!
//! A listener used to be handed one [`Hub`] and one [`ControlHandler`]: one
//! process, one session. A node holds many. Each is a [`NodeSession`] in a
//! [`Sessions`] table; a client names the one it wants (`Hello.session` on a
//! pipe, `?session=` on `GET /events`, `threadId` on `POST /run`, the request's
//! own `session` on `POST /control`), and `new` starts one through the
//! table's [`SessionFactory`].
//!
//! # Which session a name selects
//!
//! - Nothing named: the node's first session, the one it opened at start.
//! - `new`: a session made now, by the factory.
//! - An id the table holds: that one.
//! - An id it does not hold: refused, naming `sessions.list`, **unless** the
//!   table has exactly one session. Then it is that one, as it was when a
//!   kernel served one session and answered on it whatever id a client named.
//!   With two or more there is no right guess, so nothing is guessed.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use indexmap::IndexMap;
use orrery_agui::Frame;
use orrery_proto::{QueryOf, Request, SessionId};
use serde::Serialize;

use crate::Hub;
use crate::auth::Authenticator;
use crate::error::TransportError;
use crate::listener::ControlHandler;
use crate::listener::http::AttachGate;

/// The selector that starts a new session.
pub const NEW: &str = "new";

/// A future a [`ColdReplay`] returns.
pub type HistoryFuture<'a> = Pin<Box<dyn Future<Output = Vec<Frame>> + Send + 'a>>;

/// A session's history from its store, for a joiner the ring no longer
/// reaches (harness decision 0006, plan 08 open question 3): the turn rows,
/// re-encoded the way `orrery replay` draws them.
pub trait ColdReplay: Send + Sync {
    /// Every settled turn, as frames. Their `seq` is restamped by the caller.
    fn history(&self) -> HistoryFuture<'_>;
}

/// One session a node holds.
#[derive(Clone)]
pub struct NodeSession {
    /// Its id, as clients name it.
    pub id: String,
    /// Its fan-out.
    pub hub: Hub,
    /// Its control surface.
    pub control: Arc<dyn ControlHandler>,
    /// Who may attach and answer consent (decision 0041 §2). `None` takes
    /// every client as it comes, and puts none on the consent board.
    pub gate: Option<Arc<dyn AttachGate>>,
    /// Its history past the ring.
    pub cold: Option<Arc<dyn ColdReplay>>,
    /// What to call it in a listing: its workspace, usually.
    pub label: Option<String>,
    /// When it started, in Unix milliseconds.
    pub started_ms: u64,
    /// The repository and branch it works on, when it was started on one
    /// (`sessions.new { repo }`).
    pub repo: Option<RepoInfo>,
    /// The session a host node opens on its own when it starts: where a bare
    /// `attach` lands. A client listing what people started can leave it out
    /// until it has run (platform decision 0011).
    pub default: bool,
    /// What ending it does beyond leaving the table: stop its container,
    /// remove its worktree (`sessions.end`).
    pub on_end: Option<Arc<dyn Fn() + Send + Sync>>,
    /// What the session is, when its hub cannot say: `hibernated` for one
    /// the node holds without a kernel or a container running (a host
    /// session after a node restart, a container session gone idle). `None`,
    /// or a `None` answer, and the listing reads the hub's run state.
    pub status: Option<Arc<dyn Fn() -> Option<&'static str> + Send + Sync>>,
    /// The directory it works in, on this node's disk: what `workspace.read`,
    /// `workspace.commit` and `workspace.push` act on (harness decision
    /// 0051). `None`: those are refused with `no_workspace`, unless
    /// [`NodeSession::workspace_via`] answers them.
    pub workspace: Option<std::path::PathBuf>,
    /// Where those go when the workspace is not on this node's disk: a pod's
    /// `/work`, answered by its own `serve` over the node's bridge (decision
    /// 0011: the person's actions run where the session's workspace is).
    pub workspace_via: Option<WorkspaceVia>,
    /// The folder it was asked to work in (`sessions.new { folder }`), as the
    /// node really uses it.
    pub folder: Option<std::path::PathBuf>,
}

/// Answers a workspace request (the raw `workspace.*` request) elsewhere.
pub type WorkspaceVia = Arc<
    dyn Fn(
            serde_json::Value,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<
                        Output = Result<serde_json::Value, orrery_proto::WorkspaceFailure>,
                    > + Send,
            >,
        > + Send
        + Sync,
>;

fn no_session(id: &str) -> String {
    format!("this node has no session `{id}`; `sessions.list` names them")
}

/// The repository a session was started on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct RepoInfo {
    /// What the client named: a git URL or a path on the machine.
    pub repo: String,
    /// The session's own branch (`agent/<session>`).
    pub branch: String,
    /// Where its worktree is.
    pub workspace: String,
}

impl std::fmt::Debug for NodeSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NodeSession")
            .field("id", &self.id)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl NodeSession {
    /// A session with nothing but a hub and a control surface.
    #[must_use]
    pub fn new(id: impl Into<String>, hub: Hub, control: Arc<dyn ControlHandler>) -> Self {
        Self {
            id: id.into(),
            hub,
            control,
            gate: None,
            cold: None,
            label: None,
            started_ms: unix_ms(),
            repo: None,
            default: false,
            on_end: None,
            status: None,
            workspace: None,
            workspace_via: None,
            folder: None,
        }
    }

    /// What it is doing, as `sessions.list` and the heartbeat say it:
    /// [`NodeSession::status`] when it answers, the hub's run state otherwise.
    #[must_use]
    pub fn state(&self) -> String {
        self.status
            .as_ref()
            .and_then(|s| s())
            .map_or_else(|| self.hub.state().as_str().to_owned(), str::to_owned)
    }
}

/// What `sessions.new` asks for (platform plan 07, harness decision 0046).
///
/// ```json
/// {"t":"sessions.new","id":"r1","repo":"https://github.com/o/r.git","branch":"main","prompt":"fix the build"}
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct NewSession {
    /// The id to give the session, when the asker already chose one (the
    /// control plane's `start_session`). Absent: the node mints one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// A git URL or a path on the machine. Absent: the node's workspace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// The branch the session's worktree starts from. Absent: the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The agent the session runs. Absent: the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// A first turn to submit once the session is up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// An absolute path on the machine to work in as it is, on that folder's
    /// own settings. Never with `repo` or `branch`. Absent: the node's
    /// workspace, or `repo`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

impl NewSession {
    /// Whether it asks for anything beyond a bare session.
    #[must_use]
    pub fn is_bare(&self) -> bool {
        self == &Self::default()
    }
}

/// Makes a session when a client asks for `new`.
///
/// Called on a thread of its own, never on the listener's runtime: building
/// a kernel may start and block on a runtime of its own.
pub trait SessionFactory: Send + Sync {
    /// Build one.
    ///
    /// # Errors
    ///
    /// Why it could not be built, in words a refusal can quote.
    fn create(&self) -> Result<NodeSession, String>;

    /// Build one as `sessions.new` describes it. The default takes only a
    /// bare request.
    ///
    /// # Errors
    ///
    /// As [`SessionFactory::create`].
    fn create_with(&self, spec: &NewSession) -> Result<NodeSession, String> {
        if spec.is_bare() {
            return self.create();
        }
        Err(
            "this listener starts bare sessions only; `orrery node` starts one on a repository"
                .to_owned(),
        )
    }
}

/// One row of `sessions.list` and `orrery node status --json`.
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
pub struct SessionInfo {
    /// The session's id.
    pub id: String,
    /// What it is about: its workspace, usually.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// How many clients are attached right now.
    pub clients: usize,
    /// The last `seq` it has handed out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seq: Option<u64>,
    /// When it started, in Unix milliseconds.
    pub started_ms: u64,
    /// What it is doing: `idle`, `running`, `waiting`, `done`, `failed`, or
    /// `hibernated` (held, nothing running; the next attach or message
    /// resumes it).
    #[serde(default)]
    pub state: String,
    /// Whether a person has to answer something.
    #[serde(default)]
    pub needs_you: bool,
    /// What it has cost so far, in USD, as its footer says
    /// ([`crate::Hub::usage`]); `null` when the provider does not price it.
    #[serde(default)]
    pub cost_usd: Option<f64>,
    /// How full its context window is, 0–100, as its footer says; `null`
    /// when the host does not know the limit.
    #[serde(default)]
    pub ctx_pct: Option<u8>,
    /// The repository it works on, when it was started on one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<RepoInfo>,
    /// The node's own session, opened when it started (where a bare `attach`
    /// lands); absent when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
}

/// Carries out the person's own actions on a session's workspace
/// (`workspace.read`, `workspace.commit`, `workspace.push`; harness decision
/// 0051). The node supplies it ([`Sessions::with_workspace`]): the git and
/// file work is an extension's, reached through the composition root, and
/// this crate names none.
///
/// Called on a blocking thread, never on the listener's runtime.
pub trait WorkspaceOps: Send + Sync {
    /// Answer `request` for `session`, whose workspace is `workspace`.
    ///
    /// # Errors
    ///
    /// The refusal, with its stable code and the fix.
    fn answer(
        &self,
        session: &str,
        workspace: &std::path::Path,
        request: &orrery_proto::WorkspaceRequest,
    ) -> Result<serde_json::Value, orrery_proto::WorkspaceFailure>;
}

/// Every session a node holds.
#[derive(Default)]
pub struct Sessions {
    table: Mutex<IndexMap<String, NodeSession>>,
    factory: Option<Arc<dyn SessionFactory>>,
    auth: Option<Arc<dyn Authenticator>>,
    /// Whether the table answers the `sessions` query itself. A
    /// single-session listener forwards it to its kernel, as it always did.
    node: bool,
    /// What `node.stop` does, when the node can be stopped over the wire.
    stop: Option<Arc<dyn Fn() + Send + Sync>>,
    /// What the node is called on its account (its machine id), for the
    /// answer to `sessions.new`.
    machine: Mutex<Option<String>>,
    /// The browser origins a socket listener lets past its `Origin` check
    /// (`[node] allowed_origins`, default none). Held to a token all the same.
    allowed_origins: Vec<String>,
    /// What answers `workspace.*`, when anything does.
    workspace: Option<Arc<dyn WorkspaceOps>>,
    /// The folders of a client's sessions, running or stopped ([`SESSIONS_FOLDERS`]), by the client that sent
    /// them. shortcut: held in memory, so a node that restarts has none until its client sends them again.
    folders: Mutex<std::collections::HashMap<String, Vec<std::path::PathBuf>>>,
    /// The connections on the node, numbered as they are let in.
    conns: Arc<Conns>,
    /// The secret a bridge's `Hello` presents ([`BRIDGE_ENV`]), when this
    /// table is a container's `serve`.
    bridge: Option<String>,
    /// What answers the bridge's own requests ([`BRIDGE_PREFIX`]).
    bridge_ops: Option<Arc<dyn BridgeOps>>,
    /// What answers [`EXTENSIONS_STATUS`], when anything does.
    extensions: Option<Arc<dyn Fn() -> serde_json::Value + Send + Sync>>,
    /// Ids asked for by `sessions.new` whose session is still being built.
    starting: Mutex<std::collections::HashSet<String>>,
    /// Ids whose session ended or moved away in this run of the node: what still means that session (a window's tab, the
    /// proof its commands carry) must not mean another. One id for each, until the node stops.
    gone: Mutex<std::collections::HashSet<String>>,
    /// What answers `terminal.*` (decision 0145), when anything does.
    terminals: Option<Arc<dyn Terminals>>,
    /// What answers `view.*` (decision 0143), when anything does.
    views: Option<Arc<crate::view::Views>>,
    /// The app windows holding the actions, for `orrery command` (decision 0188).
    actions: Arc<crate::actions::Relay>,
    /// What a caller's proof is checked against; the terminals of the node have theirs from the same.
    proofs: Arc<crate::actions::Proofs>,
}

/// Frames a node-level request streams on its own connection after its
/// reply (`terminal.output`, `terminal.exit`, `view.changed`), and the
/// replies of requests answered later (`view.*`). Each listener that carries
/// frames makes one per connection and writes what arrives; a closed one is
/// a connection gone.
pub type Push = tokio::sync::mpsc::Sender<serde_json::Value>;

/// How many pushed messages a connection holds before its senders wait (a
/// terminal's forwarder) or drop (a watch's changes).
pub const PUSH_DEPTH: usize = 256;

/// What [`Sessions::node_request_on`] did with a request.
#[derive(Debug)]
pub enum NodeAnswer {
    /// Answered now.
    Reply(crate::reply::Reply),
    /// Taken; its reply comes later through the connection's [`Push`], or
    /// never for a post (`terminal.ack` without an `id`).
    Pushed,
}

/// The node's terminals (decision 0145), answered by the composition root
/// (`orrery-node`'s terminal table). Called on a blocking thread.
pub trait Terminals: Send + Sync {
    /// Answer one `terminal.*` request, or `node.processes`. `push` is the connection's, for
    /// `terminal.attach`; `None` on a transport that cannot stream.
    ///
    /// # Errors
    ///
    /// Why not, saying what to do.
    fn answer(
        &self,
        raw: &serde_json::Value,
        push: Option<Push>,
    ) -> Result<serde_json::Value, String>;

    /// The folders its terminals run in: workspaces, for a view's
    /// `[requires] read = ["workspace"]`.
    fn cwds(&self) -> Vec<std::path::PathBuf>;
}

/// An id held for a session being built; let go when the build ends.
#[must_use = "the id is held only while this lives"]
pub struct Reserved<'a>(&'a Sessions, String);

impl Drop for Reserved<'_> {
    fn drop(&mut self) {
        self.0.starting.lock().expect("starting").remove(&self.1);
    }
}

/// The tag prefix of the requests only the node's bridge may send to a
/// container's `serve` (harness decision 0064): `bridge.outbox`,
/// `bridge.extensions`.
pub const BRIDGE_PREFIX: &str = "bridge.";

/// Answers the node's bridge's own requests ([`BRIDGE_PREFIX`]) in a
/// container's `serve`: the composition root supplies it
/// ([`Sessions::with_bridge_ops`]). Called on a blocking thread.
pub trait BridgeOps: Send + Sync {
    /// The answer to `raw` (its `t` starts with [`BRIDGE_PREFIX`]), or why not.
    ///
    /// # Errors
    ///
    /// What the request could not do, said for the node's log.
    fn answer(&self, raw: &serde_json::Value) -> Result<serde_json::Value, String>;
}

/// The variable a node starts a container's `serve` with: the secret its
/// bridge connection presents in `Hello.bridge`, so that connection alone may
/// forward its clients' senders (decision 0058 §3).
pub const BRIDGE_ENV: &str = "ORRERY_BRIDGE_SECRET";

/// A fresh bridge secret: 32 random bytes, hex.
#[must_use]
pub fn bridge_secret() -> String {
    use ring::rand::SecureRandom as _;
    let mut bytes = [0u8; 32];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .expect("the system's random source");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The connections a node has let in (decision 0058): each one's number, and
/// who the open `GET /events` subscriptions are, by number.
#[derive(Debug, Default)]
pub struct Conns {
    issued: std::sync::atomic::AtomicU64,
    open: Mutex<std::collections::HashMap<orrery_proto::ConnId, orrery_proto::Sender>>,
}

impl Conns {
    fn next(&self) -> orrery_proto::ConnId {
        let n = self
            .issued
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        orrery_proto::ConnId(orrery_proto::ConnId::FIRST + n)
    }

    pub(crate) fn remove(&self, conn: orrery_proto::ConnId) {
        self.open.lock().expect("conns").remove(&conn);
    }
}

impl std::fmt::Debug for Sessions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sessions")
            .field("ids", &self.ids())
            .field("auth", &self.auth.is_some())
            .finish_non_exhaustive()
    }
}

impl Sessions {
    /// An empty table that cannot make sessions and checks no token.
    #[must_use]
    pub fn new() -> Self {
        Self {
            node: true,
            ..Self::default()
        }
    }

    /// A table holding one session: what a single-session listener serves.
    #[must_use]
    pub fn single(session: NodeSession) -> Self {
        let table = Self::default();
        table.insert(session);
        table
    }

    /// Make sessions with `factory` when a client asks for `new`.
    #[must_use]
    pub fn with_factory(mut self, factory: Arc<dyn SessionFactory>) -> Self {
        self.factory = Some(factory);
        self
    }

    /// Take `from` on requests only from a connection whose `Hello.bridge`
    /// is `secret` (the node's bridge into a container).
    #[must_use]
    pub fn with_bridge(mut self, secret: Option<String>) -> Self {
        self.bridge = secret.filter(|s| !s.is_empty());
        self
    }

    /// Answer the bridge's own requests with `ops` (harness decision 0064).
    #[must_use]
    pub fn with_bridge_ops(mut self, ops: Arc<dyn BridgeOps>) -> Self {
        self.bridge_ops = Some(ops);
        self
    }

    /// Answer a [`BRIDGE_PREFIX`] request, or `None` when `raw` is not one.
    /// Only the node's bridge (`bridge`) is answered; anyone else is refused.
    pub async fn bridge_request(
        &self,
        raw: &serde_json::Value,
        bridge: bool,
    ) -> Option<crate::reply::Reply> {
        use crate::reply::Reply;
        let t = raw.get("t").and_then(serde_json::Value::as_str)?;
        if !t.starts_with(BRIDGE_PREFIX) {
            return None;
        }
        let req_id = raw
            .get("id")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let ops = match (&self.bridge_ops, bridge) {
            (Some(ops), true) => Arc::clone(ops),
            (_, false) => {
                return Some(Reply::err(
                    req_id,
                    format!("`{t}` comes from the node's bridge only"),
                ));
            }
            (None, true) => {
                return Some(Reply::err(
                    req_id,
                    format!("this `serve` does not answer `{t}`"),
                ));
            }
        };
        let raw = raw.clone();
        Some(
            match tokio::task::spawn_blocking(move || ops.answer(&raw)).await {
                Ok(Ok(value)) => Reply::ok(req_id, value),
                Ok(Err(why)) => Reply::err(req_id, why),
                Err(e) => Reply::err(req_id, format!("stopped before it finished: {e}")),
            },
        )
    }

    /// Whether this is a container's or a pod's `serve` (a bridge secret is
    /// set): then only its node's bridge connects, whoever reaches the port.
    #[must_use]
    pub fn bridge_only(&self) -> bool {
        self.bridge.is_some()
    }

    /// Why a connection that is not the node's bridge is refused here.
    pub const BRIDGE_ONLY: &'static str = "refused: this `orrery serve` runs a node's session, and only that node's bridge connects to it; attach through the node (`orrery attach <machine>/<session>`)";

    /// Whether a `Hello` presenting `presented` is the node's bridge.
    #[must_use]
    pub fn is_bridge(&self, presented: Option<&str>) -> bool {
        match (self.bridge.as_deref(), presented) {
            // Every byte compared, so the time says nothing about the secret.
            (Some(want), Some(got)) if want.len() == got.len() => {
                want.bytes()
                    .zip(got.bytes())
                    .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                    == 0
            }
            _ => false,
        }
    }

    /// Check tokens with `auth` (see [`crate::auth`]).
    #[must_use]
    pub fn with_auth(mut self, auth: Arc<dyn Authenticator>) -> Self {
        self.auth = Some(auth);
        self
    }

    /// Let browser pages from `origins` past the `Origin` check
    /// ([`crate::auth::Peer`]); they still need a token.
    #[must_use]
    pub fn with_allowed_origins(mut self, origins: Vec<String>) -> Self {
        self.allowed_origins = origins;
        self
    }

    /// Answer `workspace.read`, `workspace.commit` and `workspace.push` with
    /// `ops` (harness decision 0051). Without it they are refused,
    /// `unavailable`.
    #[must_use]
    pub fn with_workspace(mut self, ops: Arc<dyn WorkspaceOps>) -> Self {
        self.workspace = Some(ops);
        self
    }

    /// The browser origins let past the `Origin` check.
    #[must_use]
    pub fn allowed_origins(&self) -> &[String] {
        &self.allowed_origins
    }

    /// Answer [`EXTENSIONS_STATUS`] with `status` (decision 0066 §9). Called
    /// on a blocking thread: it samples the OS.
    #[must_use]
    pub fn with_extensions_status(
        mut self,
        status: Arc<dyn Fn() -> serde_json::Value + Send + Sync>,
    ) -> Self {
        self.extensions = Some(status);
        self
    }

    /// Answer `terminal.*` with `terminals` (decision 0145).
    #[must_use]
    pub fn with_terminals(mut self, terminals: Arc<dyn Terminals>) -> Self {
        self.terminals = Some(terminals);
        self
    }

    /// Answer `view.*` with `views` (decision 0143).
    #[must_use]
    pub fn with_views(mut self, views: Arc<crate::view::Views>) -> Self {
        self.views = Some(views);
        self
    }

    /// The folders a view's `"workspace"` means: every session's workspace,
    /// every terminal's folder, and the folders a client holds sessions in
    /// ([`SESSIONS_FOLDERS`]), so a view reads a stopped session's folder.
    #[must_use]
    pub fn workspaces(&self) -> Vec<std::path::PathBuf> {
        let mut all: Vec<_> = self
            .table
            .lock()
            .expect("sessions")
            .values()
            .filter_map(|s| s.workspace.clone())
            .collect();
        if let Some(terminals) = &self.terminals {
            all.extend(terminals.cwds());
        }
        all.extend(
            self.folders
                .lock()
                .expect("folders")
                .values()
                .flatten()
                .cloned(),
        );
        all
    }

    /// Check callers against `proofs`, the ones this node's terminals get; without, no caller's proof holds.
    #[must_use]
    pub fn with_proofs(mut self, proofs: Arc<crate::actions::Proofs>) -> Self {
        self.proofs = proofs;
        self
    }

    /// Stop the node with `stop` when `node.stop` arrives from its own
    /// machine (`orrery node down`).
    #[must_use]
    pub fn with_stop(mut self, stop: Arc<dyn Fn() + Send + Sync>) -> Self {
        self.stop = Some(stop);
        self
    }

    /// Name the machine this node is (its id on the account, once joined).
    pub fn set_machine(&self, machine: impl Into<String>) {
        *self.machine.lock().expect("machine") = Some(machine.into());
    }

    /// The machine this node is, when it has been named.
    #[must_use]
    pub fn machine(&self) -> Option<String> {
        self.machine.lock().expect("machine").clone()
    }

    /// Ask the node to stop. False when it cannot be stopped this way.
    pub fn stop(&self) -> bool {
        match &self.stop {
            Some(stop) => {
                stop();
                true
            }
            None => false,
        }
    }

    /// What checks tokens, if anything does.
    #[must_use]
    pub fn auth(&self) -> Option<&dyn Authenticator> {
        self.auth.as_deref()
    }

    /// Hold `id` while a session under it is built outside [`Sessions::start`]
    /// (`orrery acp` opening a stored one), until the guard drops.
    ///
    /// # Errors
    ///
    /// A session `id` is already on this node, or being built: a second one
    /// would replace it in the table, leaving it running with nothing able to
    /// end it.
    pub fn reserve(&self, id: &str) -> Result<Reserved<'_>, String> {
        // As the session is built: an id in capitals or without dashes is the same one.
        let id = &id
            .parse::<SessionId>()
            .map_or_else(|_| id.to_owned(), |id| id.to_string());
        // Only a free id is marked: one already held must not stay marked.
        let free = !self.table.lock().expect("sessions").contains_key(id)
            && self
                .starting
                .lock()
                .expect("starting")
                .insert(id.to_owned());
        if !free {
            return Err(format!(
                "a session `{id}` is already on this node: attach to it, or ask for a new one without an id"
            ));
        }
        Ok(Reserved(self, id.to_owned()))
    }

    /// Add a session. The first one added is the default.
    pub fn insert(&self, session: NodeSession) {
        self.table
            .lock()
            .expect("sessions")
            .insert(session.id.clone(), session);
    }

    /// Put `session` in the place of the one held under its id with its hub.
    /// False, and nothing changes, when that one has ended or moved away.
    #[must_use]
    pub fn replace(&self, session: NodeSession) -> bool {
        match self.table.lock().expect("sessions").get_mut(&session.id) {
            Some(held) if held.hub.same(&session.hub) => {
                *held = session;
                true
            }
            _ => false,
        }
    }

    /// One session, by id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<NodeSession> {
        self.table.lock().expect("sessions").get(id).cloned()
    }

    /// Every session's id, oldest first.
    #[must_use]
    pub fn ids(&self) -> Vec<String> {
        self.table
            .lock()
            .expect("sessions")
            .keys()
            .cloned()
            .collect()
    }

    /// How many sessions there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.table.lock().expect("sessions").len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Every session, as `sessions.list` answers.
    #[must_use]
    pub fn list(&self) -> Vec<SessionInfo> {
        self.table
            .lock()
            .expect("sessions")
            .values()
            .map(|s| {
                let usage = s.hub.usage();
                SessionInfo {
                    id: s.id.clone(),
                    label: s.label.clone(),
                    clients: s.hub.client_count(),
                    last_seq: s.hub.last_seq(),
                    started_ms: s.started_ms,
                    state: s.state(),
                    needs_you: s.hub.needs_you(),
                    cost_usd: usage.cost_usd,
                    ctx_pct: usage.ctx_pct,
                    repo: s.repo.clone(),
                    default: s.default,
                }
            })
            .collect()
    }

    /// The session a name selects, without making one (module docs).
    ///
    /// # Errors
    ///
    /// The refusal, naming `sessions.list`.
    pub fn find(&self, selector: Option<&str>) -> Result<NodeSession, String> {
        let table = self.table.lock().expect("sessions");
        let selector = selector.map(str::trim).filter(|s| !s.is_empty());
        let found = match selector {
            None => table.values().next().cloned(),
            // A single-session listener (`serve`, no factory) answers any id
            // on its one session, as it always did. A node starts sessions
            // and names them: an id it does not hold is refused, never
            // answered by whichever session happens to be alone.
            Some(id) => table.get(id).cloned().or_else(|| {
                (table.len() == 1 && self.factory.is_none())
                    .then(|| table.values().next().cloned())
                    .flatten()
            }),
        };
        found.ok_or_else(|| match selector {
            None => "this node holds no session yet; ask for `new`".to_owned(),
            Some(id) => format!(
                "this node has no session `{id}`; `sessions.list` (or `orrery node status`) names them, and `new` starts one"
            ),
        })
    }

    /// The session a name selects, making it when the name is `new`.
    ///
    /// # Errors
    ///
    /// The refusal: no such session, or one that could not be made.
    pub async fn select(&self, selector: Option<&str>) -> Result<NodeSession, String> {
        if selector.map(str::trim) != Some(NEW) {
            return self.find(selector);
        }
        self.start(NewSession::default()).await
    }

    /// Start a session as `sessions.new` describes it, and hold it.
    ///
    /// # Errors
    ///
    /// The refusal: no factory, or one that could not build it.
    pub async fn start(&self, spec: NewSession) -> Result<NodeSession, String> {
        let Some(factory) = self.factory.clone() else {
            return Err("this listener serves one session and cannot start another".to_owned());
        };
        // An id already held, or being built, is refused: a second session
        // under it would replace the live one in the table, leaving it
        // running with nothing able to end it.
        let reserved = match spec
            .session
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(id) => Some(self.reserve(id)?),
            None => None,
        };
        // Here and not in `reserve`: a stored session opened again under its own id is the same one.
        if let Some(Reserved(_, id)) = &reserved
            && self.gone.lock().expect("gone").contains(id)
        {
            return Err(format!(
                "the id `{id}` was another session's since this node started: choose a new one, or ask without an id"
            ));
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        // A thread of its own: a kernel build starts a runtime and blocks on
        // it, which a runtime's own threads may not do.
        std::thread::Builder::new()
            .name("orrery-node-new-session".to_owned())
            .spawn(move || {
                let _ = tx.send(factory.create_with(&spec));
            })
            .map_err(|e| format!("could not start a session: {e}"))?;
        let session = rx
            .await
            .map_err(|_| "the new session's builder stopped before it finished".to_owned())??;
        self.insert(session.clone());
        drop(reserved);
        Ok(session)
    }

    /// Take a session off the table **without** its `on_end`: it moved to
    /// another machine (platform decision 0014), and what it made here stays.
    pub fn take(&self, id: &str) -> Option<NodeSession> {
        let mut table = self.table.lock().expect("sessions");
        let gone = table.shift_remove(id)?;
        // Under the table's lock: no new session gets the id in between.
        self.gone.lock().expect("gone").insert(gone.id.clone());
        Some(gone)
    }

    /// End a session: out of the table, and whatever its `on_end` does. That
    /// blocks until what ran is over: from a runtime's own threads, use
    /// [`Self::end_and_wait`].
    ///
    /// # Errors
    ///
    /// No such session.
    pub fn end(&self, id: &str) -> Result<(), String> {
        let gone = self.take(id).ok_or_else(|| no_session(id))?;
        if let Some(on_end) = &gone.on_end {
            on_end();
        }
        Ok(())
    }

    /// [`Self::end`], its `on_end` on a blocking thread; answers once it is over.
    ///
    /// # Errors
    ///
    /// No such session, or its `on_end` panicked.
    pub async fn end_and_wait(&self, id: &str) -> Result<(), String> {
        let gone = self.take(id).ok_or_else(|| no_session(id))?;
        if let Some(on_end) = gone.on_end.clone() {
            tokio::task::spawn_blocking(move || on_end())
                .await
                .map_err(|e| format!("session `{id}` left the node but did not end well: {e}"))?;
        }
        Ok(())
    }

    /// Answer a node-level request the table owns (`node.info`, `sessions.list`,
    /// `sessions.new`, `sessions.end`, `workspace.*`, `terminal.*`,
    /// `view.*`), or `None` when it is a session's. On a transport that
    /// cannot stream (`POST /control`), `terminal.attach` and `view.watch`
    /// are refused.
    ///
    /// `node.stop` is not here: who may ask for it depends on where the
    /// client is, which each listener knows.
    pub async fn node_request(&self, raw: &serde_json::Value) -> Option<crate::reply::Reply> {
        match self.node_request_on(raw, None).await? {
            NodeAnswer::Reply(reply) => Some(reply),
            NodeAnswer::Pushed => None,
        }
    }

    /// [`Self::node_request`] on a connection that carries frames: `push`
    /// takes what `terminal.attach` and `view.watch` stream, and the replies
    /// of `view.*`, `terminal.left` and a `terminal.close` with `tree`, which
    /// run beside the connection's other requests (a slow `view.exec`, a
    /// program that takes its time to end, holds up no keystroke) and answer
    /// when they finish.
    pub async fn node_request_on(
        &self,
        raw: &serde_json::Value,
        push: Option<&Push>,
    ) -> Option<NodeAnswer> {
        use crate::reply::Reply;
        let t = raw.get("t").and_then(serde_json::Value::as_str)?;
        let req_id = raw
            .get("id")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        // `node.processes` reads the terminals' process trees: the terminal table answers it.
        if t.starts_with(orrery_proto::terminal::TERMINAL_PREFIX)
            || t == orrery_proto::terminal::NODE_PROCESSES
        {
            let Some(terminals) = self.terminals.clone() else {
                return Some(NodeAnswer::Reply(Reply::err(
                    req_id,
                    format!(
                        "this listener hosts no terminals, so `{t}` has nothing to act on: connect to the node (`orrery node up`)"
                    ),
                )));
            };
            // `terminal.ack` without an `id` is a post: nothing is written back (decision 0166).
            let post =
                t == orrery_proto::terminal::TERMINAL_ACK && req_id.is_none() && push.is_some();
            // Ending what a session started takes seconds when a program does not go at once.
            let ends = t == orrery_proto::terminal::TERMINAL_LEFT
                || (t == orrery_proto::terminal::TERMINAL_CLOSE && raw["tree"] == true);
            let beside = push.filter(|_| ends).cloned();
            let (t, raw, push) = (t.to_owned(), raw.clone(), push.cloned());
            let answer = async move {
                match tokio::task::spawn_blocking(move || terminals.answer(&raw, push)).await {
                    Ok(Ok(value)) => Reply::ok(req_id, value),
                    Ok(Err(why)) => match orrery_proto::terminal::refusal_code(&why) {
                        Some(code) => Reply::failed(req_id, code, why),
                        None => Reply::err(req_id, why),
                    },
                    Err(e) => Reply::err(req_id, format!("{t} stopped before it finished: {e}")),
                }
            };
            if let Some(push) = beside {
                tokio::spawn(async move {
                    if let Ok(value) = serde_json::to_value(answer.await) {
                        let _ = push.send(value).await;
                    }
                });
                return Some(NodeAnswer::Pushed);
            }
            let reply = answer.await;
            return Some(if post {
                NodeAnswer::Pushed
            } else {
                NodeAnswer::Reply(reply)
            });
        }
        if t.starts_with(orrery_proto::view::VIEW_PREFIX) {
            let Some(views) = self.views.clone() else {
                return Some(NodeAnswer::Reply(Reply::err(
                    req_id,
                    format!(
                        "this listener runs no view calls, so `{t}` is refused: connect to the node (`orrery node up`)"
                    ),
                )));
            };
            let workspaces = self.workspaces();
            let Some(push) = push.cloned() else {
                let answered = views.answer(raw, &workspaces, None).await;
                return Some(NodeAnswer::Reply(view_reply(req_id, answered)));
            };
            let raw = raw.clone();
            tokio::spawn(async move {
                let answered = views.answer(&raw, &workspaces, Some(&push)).await;
                if let Ok(value) = serde_json::to_value(view_reply(req_id, answered)) {
                    let _ = push.send(value).await;
                }
            });
            return Some(NodeAnswer::Pushed);
        }
        if t.starts_with("actions.") {
            return Some(self.actions_request(t, req_id, raw, push).await);
        }
        self.table_request(raw).await.map(NodeAnswer::Reply)
    }

    /// `actions.*` (decision 0188, [`crate::actions`]): a window holds them, a caller's ask is relayed to it. On a
    /// connection that carries frames the ask runs beside its other requests and answers through `push`.
    async fn actions_request(
        &self,
        t: &str,
        req_id: Option<String>,
        raw: &serde_json::Value,
        push: Option<&Push>,
    ) -> NodeAnswer {
        use crate::actions::{self as a, Failure};
        use crate::reply::Reply;
        let wait = match t {
            a::ACTIONS_SERVE => {
                let Some(push) = push else {
                    return NodeAnswer::Reply(Reply::err(
                        req_id,
                        "`actions.serve` comes from an app window on a connection that carries frames (the node's WebSocket or pipe)",
                    ));
                };
                let sessions = raw["sessions"]
                    .as_array()
                    .map(|s| {
                        s.iter()
                            .filter_map(|x| x.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                let seal = raw["seal"].as_str().map(str::to_owned);
                self.actions.serve(push.clone(), sessions, seal);
                return NodeAnswer::Reply(Reply::ok(
                    req_id,
                    serde_json::json!({ "serving": true, "proves": true }),
                ));
            }
            a::ACTIONS_ANSWER => {
                let waited = self.actions.answer(raw);
                // Posted without an `id`: nothing is written back.
                if req_id.is_none() && push.is_some() {
                    return NodeAnswer::Pushed;
                }
                return NodeAnswer::Reply(Reply::ok(
                    req_id,
                    serde_json::json!({ "waited": waited }),
                ));
            }
            a::ACTIONS_LIST | a::ACTIONS_SHOW => a::ASK_WAIT,
            a::ACTIONS_RUN => a::RUN_WAIT,
            _ => {
                return NodeAnswer::Reply(Reply::err(
                    req_id,
                    format!("this node does not answer `{t}`: `node.info` lists what it does"),
                ));
            }
        };
        let proved = raw["session"]
            .as_str()
            .zip(raw["proof"].as_str())
            .is_some_and(|(session, proof)| self.proofs.holds(session, proof));
        let relay = Arc::clone(&self.actions);
        let raw = raw.clone();
        let answer = async move {
            match relay.ask(&raw, proved, wait).await {
                Ok(value) => Reply::ok(req_id, value),
                Err(Failure::Refused(r)) => Reply::refused(req_id, r),
                Err(Failure::Error(why)) => Reply::err(req_id, why),
            }
        };
        let Some(push) = push.cloned() else {
            return NodeAnswer::Reply(answer.await);
        };
        tokio::spawn(async move {
            if let Ok(value) = serde_json::to_value(answer.await) {
                let _ = push.send(value).await;
            }
        });
        NodeAnswer::Pushed
    }

    /// The requests the sessions table answers itself.
    async fn table_request(&self, raw: &serde_json::Value) -> Option<crate::reply::Reply> {
        use crate::reply::Reply;
        let req_id = raw
            .get("id")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let t = raw.get("t").and_then(serde_json::Value::as_str)?;
        // `node.info` lists TABLE: an arm missing from it is never reached.
        if !TABLE.contains(&t) && !orrery_proto::WorkspaceRequest::is_tag(t) {
            return None;
        }
        match t {
            NODE_INFO => Some(Reply::ok(
                req_id,
                serde_json::json!({ "build": crate::BUILD, "requests": self.requests() }),
            )),
            SESSIONS_LIST => Some(Reply::ok(req_id, self.list_value())),
            SESSIONS_NEW => {
                let spec: NewSession = match serde_json::from_value(raw.clone()) {
                    Ok(spec) => spec,
                    Err(e) => return Some(Reply::err(req_id, format!("sessions.new: {e}"))),
                };
                Some(match self.start(spec).await {
                    Ok(made) => Reply::ok(req_id, self.started_value(&made)),
                    Err(why) => Reply::err(req_id, why),
                })
            }
            SESSIONS_END => {
                let Some(id) = raw.get("session").and_then(serde_json::Value::as_str) else {
                    return Some(Reply::err(
                        req_id,
                        "sessions.end names the `session` to end",
                    ));
                };
                Some(match self.end_and_wait(id).await {
                    Ok(()) => Reply::ok(req_id, serde_json::json!({ "ended": id })),
                    Err(why) => Reply::err(req_id, why),
                })
            }
            SESSIONS_FOLDERS => {
                let Some(list) = raw.get("folders").and_then(serde_json::Value::as_array) else {
                    return Some(Reply::err(
                        req_id,
                        "sessions.folders takes `folders`: the list of the folders your sessions are in",
                    ));
                };
                // A path that is not absolute names no folder on this machine: left out, and counted.
                let folders: Vec<_> = list
                    .iter()
                    .filter_map(|f| f.as_str().map(std::path::PathBuf::from))
                    .filter(|p| p.is_absolute())
                    .collect();
                let (kept, skipped) = (folders.len(), list.len() - folders.len());
                let from = raw
                    .get("from")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("client");
                // Bounded: `from` is the sender's own word, so without a limit a local program could grow the map (or
                // one list) for the node's whole life. A known client's list is always replaced.
                let mut told = self.folders.lock().expect("folders");
                if folders.len() > MAX_FOLDERS
                    || (!told.contains_key(from) && told.len() >= MAX_FOLDER_CLIENTS)
                {
                    return Some(Reply::err(
                        req_id,
                        format!(
                            "sessions.folders takes at most {MAX_FOLDERS} folders from at most {MAX_FOLDER_CLIENTS} clients: send fewer folders, or restart the node (`orrery node down`, then `orrery node up`) to forget clients that are gone"
                        ),
                    ));
                }
                told.insert(from.to_owned(), folders);
                drop(told);
                Some(Reply::ok(
                    req_id,
                    serde_json::json!({ "folders": kept, "skipped": skipped }),
                ))
            }
            EXTENSIONS_STATUS => {
                let status = self.extensions.clone()?;
                Some(match tokio::task::spawn_blocking(move || status()).await {
                    Ok(value) => Reply::ok(req_id, value),
                    Err(e) => Reply::err(req_id, format!("extensions/status: {e}")),
                })
            }
            t if orrery_proto::WorkspaceRequest::is_tag(t) => {
                Some(match self.workspace_request(raw).await {
                    Ok(value) => Reply::ok(req_id, value),
                    Err(f) => Reply::failed(req_id, f.code.as_str(), f.message),
                })
            }
            _ => None,
        }
    }

    /// Every request this node answers, for `node.info` (decision 0180): the
    /// table's own, `workspace.*`, `node.stop`, `terminal.*` (and that
    /// `terminal.open` takes an account, and its key) and `view.*` when this listener hosts
    /// them, and every session request.
    fn requests(&self) -> Vec<String> {
        let mut all: Vec<String> = TABLE
            .iter()
            .filter(|t| **t != EXTENSIONS_STATUS || self.extensions.is_some())
            .map(|t| (*t).to_owned())
            .collect();
        all.extend(tags::<orrery_proto::WorkspaceRequest>());
        all.push(crate::listener::http::NODE_STOP.to_owned());
        if self.terminals.is_some() {
            all.extend(tags::<orrery_proto::terminal::TerminalRequest>());
            all.push(orrery_proto::terminal::NODE_PROCESSES.to_owned());
            all.push(orrery_proto::terminal::TERMINAL_OPEN_ACCOUNT.to_owned());
            all.push(orrery_proto::terminal::TERMINAL_OPEN_ACCOUNT_KEY.to_owned());
        }
        if self.views.is_some() {
            all.extend(tags::<orrery_proto::view::ViewRequest>());
        }
        all.extend(crate::actions::REQUESTS.iter().map(|t| (*t).to_owned()));
        all.extend(tags::<Request>());
        all
    }

    /// `workspace.read`, `workspace.commit`, `workspace.push` (harness
    /// decision 0051): the person's own action on a session's workspace.
    ///
    /// # Errors
    ///
    /// The refusal: a malformed request, no such session, no workspace, or
    /// what the action said.
    pub async fn workspace_request(
        &self,
        raw: &serde_json::Value,
    ) -> Result<serde_json::Value, orrery_proto::WorkspaceFailure> {
        use orrery_proto::{WorkspaceErrorCode as Code, WorkspaceFailure as Failure};
        let t = raw
            .get("t")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let request: orrery_proto::WorkspaceRequest = serde_json::from_value(raw.clone())
            .map_err(|e| {
                Failure::new(
                    Code::BadRequest,
                    format!("{t}: {e}; it names the `session` (and for a read the `path`, for a commit the `message`)"),
                )
            })?;
        let named = request.session().trim().to_owned();
        if named.is_empty() {
            return Err(Failure::new(
                Code::BadRequest,
                format!(
                    "{t} names the `session` whose workspace it acts on; `sessions.list` names them"
                ),
            ));
        }
        let session = self
            .table
            .lock()
            .expect("sessions")
            .get(&named)
            .cloned()
            .ok_or_else(|| {
                Failure::new(
                    Code::NoSession,
                    format!("this node has no session `{named}`; `sessions.list` names them"),
                )
            })?;
        // A commit or a push runs git, and git runs the repo's hooks: where the
        // session has its own place to act (a container), they run there and
        // never as this node's user, whose disk holds the folder too.
        if matches!(
            request,
            orrery_proto::WorkspaceRequest::Commit { .. }
                | orrery_proto::WorkspaceRequest::Push { .. }
        ) && let Some(via) = session.workspace_via.clone()
        {
            return via(raw.clone()).await;
        }
        let Some(workspace) = session.workspace.clone() else {
            if let Some(via) = session.workspace_via.clone() {
                return via(raw.clone()).await;
            }
            return Err(Failure::new(
                Code::NoWorkspace,
                format!("session `{named}` has no workspace on this node to act on"),
            ));
        };
        let Some(ops) = self.workspace.clone() else {
            return Err(Failure::new(
                Code::Unavailable,
                "this listener does not act on workspaces: `orrery node` (or `orrery serve`) does",
            ));
        };
        tokio::task::spawn_blocking(move || ops.answer(&named, &workspace, &request))
            .await
            .map_err(|e| Failure::new(Code::Io, format!("{t} stopped before it finished: {e}")))?
    }

    /// The answer to `sessions.new`: `{ id, machine, repo, branch, workspace, folder }`.
    #[must_use]
    pub fn started_value(&self, made: &NodeSession) -> serde_json::Value {
        serde_json::json!({
            "id": made.id,
            "machine": self.machine(),
            "repo": made.repo.as_ref().map(|r| r.repo.clone()),
            "branch": made.repo.as_ref().map(|r| r.branch.clone()),
            "workspace": made
                .repo
                .as_ref()
                .map(|r| r.workspace.clone())
                .or_else(|| made.label.clone()),
            "folder": made.folder.as_ref().map(|f| f.display().to_string()),
        })
    }

    /// A number for a connection being let in.
    #[must_use]
    pub fn next_conn(&self) -> orrery_proto::ConnId {
        self.conns.next()
    }

    /// A connection on `session` from now until the guard drops, when the
    /// session's control is told it left. `listed`: it can be named by
    /// [`Self::sender`] meanwhile (a `GET /events` subscription).
    #[must_use]
    pub fn connected(
        &self,
        sender: orrery_proto::Sender,
        session: &NodeSession,
        listed: bool,
    ) -> crate::listener::Connected {
        if listed {
            self.conns
                .open
                .lock()
                .expect("conns")
                .insert(sender.conn, sender.clone());
        }
        crate::listener::Connected::new(
            sender,
            Arc::clone(&session.control),
            listed.then(|| Arc::clone(&self.conns)),
        )
    }

    /// Who the open subscription numbered `conn` is.
    #[must_use]
    pub fn sender(&self, conn: orrery_proto::ConnId) -> Option<orrery_proto::Sender> {
        self.conns.open.lock().expect("conns").get(&conn).cloned()
    }

    /// The session a control request is about: the id it names, or for a
    /// consent answer (which names only its prompt) the session that asked.
    ///
    /// # Errors
    ///
    /// As [`Sessions::find`].
    pub fn route(&self, request: &Request) -> Result<NodeSession, String> {
        if let Request::ConsentAnswer { prompt, .. } = request {
            let prompt = prompt.to_string();
            let asked = self
                .table
                .lock()
                .expect("sessions")
                .values()
                .find(|s| s.hub.consent_state(&prompt).is_some())
                .cloned();
            return asked.map_or_else(|| self.find(None), Ok);
        }
        self.find(session_of(request).as_deref())
    }

    /// Answer one control request for the node: `sessions.list` here, the
    /// rest by the session it routes to.
    ///
    /// # Errors
    ///
    /// The session's own error, or [`TransportError::Refused`] when the
    /// request names no session this node has.
    pub fn control(&self, request: Request) -> Result<serde_json::Value, TransportError> {
        self.control_from(&orrery_proto::Sender::anonymous(), request)
    }

    /// [`Self::control`], from `sender` (decision 0058).
    ///
    /// # Errors
    ///
    /// As [`Self::control`].
    pub fn control_from(
        &self,
        sender: &orrery_proto::Sender,
        request: Request,
    ) -> Result<serde_json::Value, TransportError> {
        if let Request::Query {
            of: QueryOf::Sessions {},
            ..
        } = &request
            && self.node
        {
            return Ok(self.list_value());
        }
        let session = self.route(&request).map_err(TransportError::Refused)?;
        session.control.control_from(sender, request)
    }

    /// `{"sessions": [...]}`: the answer to `sessions.list`.
    #[must_use]
    pub fn list_value(&self) -> serde_json::Value {
        serde_json::json!({ "sessions": self.list() })
    }
}

/// A view call's answer as a reply: a refusal carries `refused`.
fn view_reply(
    req_id: Option<String>,
    answered: Result<serde_json::Value, crate::view::ViewFailure>,
) -> crate::reply::Reply {
    use crate::reply::Reply;
    match answered {
        Ok(value) => Reply::ok(req_id, value),
        Err(crate::view::ViewFailure::Error(why)) => Reply::err(req_id, why),
        Err(crate::view::ViewFailure::Missing(why)) => {
            Reply::failed(req_id, crate::reply::MISSING, why)
        }
        Err(crate::view::ViewFailure::Refused(refused)) => Reply::refused(req_id, refused),
    }
}

/// The node-level request that lists its sessions.
pub const SESSIONS_LIST: &str = "sessions.list";

/// The node-level request for every extension's process, state and cost,
/// and the kernel's (decision 0066 §9): what `orrery ext list|ps` asks.
pub const EXTENSIONS_STATUS: &str = "extensions/status";

/// The node-level request that starts a session, on a repository or not.
pub const SESSIONS_NEW: &str = "sessions.new";

/// The node-level request that ends a session (its container, its worktree).
pub const SESSIONS_END: &str = "sessions.end";

/// The node-level request that names the folders a client holds sessions in,
/// running or stopped: `{ from, folders }`, the whole list each time (it
/// replaces what `from` sent before). They count as workspaces for a view's
/// `[requires] read` / `write = ["workspace"]`, as a terminal's folder does.
pub const SESSIONS_FOLDERS: &str = "sessions.folders";
/// The most folders one client's [`SESSIONS_FOLDERS`] may name, and the most clients the node keeps a list for.
const MAX_FOLDERS: usize = 4096;
const MAX_FOLDER_CLIENTS: usize = 16;

/// The node-level request a client asks first (decision 0180): which build
/// the node is and every request it answers, `{ build, requests }`. A node
/// that does not know it is older than that decision.
pub const NODE_INFO: &str = "node.info";

/// The requests [`Sessions::table_request`] answers itself (with `workspace.*`).
const TABLE: &[&str] = &[
    NODE_INFO,
    SESSIONS_LIST,
    SESSIONS_NEW,
    SESSIONS_END,
    SESSIONS_FOLDERS,
    EXTENSIONS_STATUS,
];

/// The `t` tags an internally tagged request enum accepts, read from serde's
/// refusal of an unknown one, so the list is the routing's own.
fn tags<T: serde::de::DeserializeOwned>() -> Vec<String> {
    let Err(e) = serde_json::from_value::<T>(serde_json::json!({ "t": "?" })) else {
        return Vec::new();
    };
    // shortcut: parses serde's "unknown variant `?`, expected one of `a`, `b`"; the node.info test fails if it changes.
    e.to_string()
        .split_once("expected")
        .map(|(_, rest)| {
            rest.split('`')
                .skip(1)
                .step_by(2)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The session id a request names, if it names one.
#[must_use]
pub fn session_of(request: &Request) -> Option<String> {
    match request {
        Request::SessionAttach { session, .. }
        | Request::TurnSubmit { session, .. }
        | Request::RunSend { session, .. }
        | Request::StateWatch { session, .. }
        | Request::StateUnwatch { session, .. }
        | Request::TurnCancel { session, .. }
        | Request::Intent { session, .. }
        | Request::UiIntent { session, .. }
        | Request::Command { session, .. }
        | Request::SessionHandoff { session, .. } => Some(session.to_string()),
        _ => None,
    }
}

/// Put a session's history in front of what the ring still holds.
///
/// History frames are numbered just below the ring's earliest frame — all of
/// them the same number — because they come from the store, not from this
/// run of the encoder, and claiming live numbers for them would be a lie a
/// client could act on (re-attaching `since` one of them).
#[must_use]
pub fn with_history(history: Vec<Frame>, held: Vec<Frame>) -> Vec<Frame> {
    let before = held.first().map_or(0, |f| f.seq.saturating_sub(1));
    history
        .into_iter()
        .map(|f| Frame {
            seq: before,
            merged_from: None,
            event: f.event,
        })
        .chain(held)
        .collect()
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_proto::{ReqId, SessionId, TurnId, UserInput};

    fn session(id: &str, answers: &'static str) -> NodeSession {
        NodeSession::new(
            id,
            Hub::new(id),
            Arc::new(move |_: Request| Ok(serde_json::json!(answers))),
        )
    }

    fn submit(to: &str) -> Request {
        Request::TurnSubmit {
            id: ReqId::new(),
            session: to.parse().unwrap(),
            input: UserInput::text("hi"),
        }
    }

    struct Factory;
    impl SessionFactory for Factory {
        fn create(&self) -> Result<NodeSession, String> {
            Ok(session(&SessionId::new().to_string(), "made"))
        }
    }

    #[test]
    fn the_nodes_own_session_is_listed_as_default_and_others_are_not() {
        let table = Sessions::new();
        let (a, b) = (SessionId::new().to_string(), SessionId::new().to_string());
        let mut own = session(&a, "a");
        own.default = true;
        table.insert(own);
        table.insert(session(&b, "b"));
        let rows = table.list();
        let row = |id: &str| rows.iter().find(|r| r.id == id).expect("row");
        assert!(row(&a).default);
        assert!(!row(&b).default);
        let json = serde_json::to_value(row(&b)).expect("json");
        assert!(
            json.get("default").is_none(),
            "false is left off the wire: {json}"
        );
        assert_eq!(
            serde_json::to_value(row(&a)).expect("json")["default"],
            true
        );
    }

    #[test]
    fn nothing_named_selects_the_first_session() {
        let table = Sessions::new();
        let (a, b) = (SessionId::new().to_string(), SessionId::new().to_string());
        table.insert(session(&a, "a"));
        table.insert(session(&b, "b"));
        assert_eq!(table.find(None).unwrap().id, a);
        assert_eq!(table.find(Some(&b)).unwrap().id, b);
    }

    #[test]
    fn an_unknown_id_is_refused_when_there_are_two() {
        let table = Sessions::new();
        table.insert(session(&SessionId::new().to_string(), "a"));
        table.insert(session(&SessionId::new().to_string(), "b"));
        let why = table.find(Some(&SessionId::new().to_string())).unwrap_err();
        assert!(why.contains("sessions.list"), "{why}");
    }

    #[test]
    fn with_one_session_any_id_answers_on_it() {
        let only = SessionId::new().to_string();
        let table = Sessions::single(session(&only, "a"));
        assert_eq!(
            table.find(Some(&SessionId::new().to_string())).unwrap().id,
            only
        );
    }

    /// Found running the web app against the stack: a node holding one
    /// session answered a Hello for an unknown id with that session.
    #[test]
    fn a_node_refuses_an_unknown_id_even_with_one_session() {
        let table = Sessions::new().with_factory(Arc::new(Factory));
        let only = SessionId::new().to_string();
        table.insert(session(&only, "a"));
        let why = table.find(Some(&SessionId::new().to_string())).unwrap_err();
        assert!(why.contains("sessions.list"), "{why}");
        assert_eq!(table.find(Some(&only)).unwrap().id, only);
        assert_eq!(
            table.find(None).unwrap().id,
            only,
            "naming none still picks it"
        );
    }

    /// Builds whatever id `sessions.new` asked for.
    struct Named;
    impl SessionFactory for Named {
        fn create(&self) -> Result<NodeSession, String> {
            Ok(session(&SessionId::new().to_string(), "made"))
        }
        fn create_with(&self, spec: &NewSession) -> Result<NodeSession, String> {
            Ok(session(spec.session.as_deref().unwrap_or("x"), "made"))
        }
    }

    /// An id already on the node is refused, not swapped under the live one.
    #[tokio::test]
    async fn new_with_an_id_already_held_is_refused() {
        let table = Sessions::new().with_factory(Arc::new(Named));
        let id = SessionId::new().to_string();
        let spec = || NewSession {
            session: Some(id.clone()),
            ..NewSession::default()
        };
        table.start(spec()).await.expect("the first");
        let why = table.start(spec()).await.expect_err("the second");
        assert!(why.contains("already on this node"), "{why}");
        let capitals = NewSession {
            session: Some(id.to_uppercase()),
            ..NewSession::default()
        };
        let why = table.start(capitals).await.expect_err("the same id");
        assert!(why.contains(&id), "{why}");
        assert_eq!(table.list().len(), 1);
    }

    /// The proof of an id is good for the node's whole run: a new session under the id of an ended one would speak for it.
    #[tokio::test]
    async fn the_id_of_an_ended_session_is_given_to_no_other() {
        let table = Sessions::new().with_factory(Arc::new(Named));
        let id = SessionId::new().to_string();
        let start = |id: &str| {
            table.start(NewSession {
                session: Some(id.to_owned()),
                ..NewSession::default()
            })
        };
        start(&id).await.expect("the first");
        table.end(&id).expect("ended");
        for form in [id.clone(), id.to_uppercase()] {
            let why = start(&form).await.expect_err("another one");
            assert!(why.contains("choose a new one"), "{why}");
        }
        assert!(table.is_empty());
        assert!(table.reserve(&id).is_ok(), "the stored one may come back");
        start(&SessionId::new().to_string()).await.expect("free");
    }

    /// An id whose session never came to be is still free.
    #[tokio::test]
    async fn an_id_whose_session_did_not_start_can_be_asked_for_again() {
        struct Second(std::sync::atomic::AtomicBool);
        impl SessionFactory for Second {
            fn create(&self) -> Result<NodeSession, String> {
                unreachable!()
            }
            fn create_with(&self, spec: &NewSession) -> Result<NodeSession, String> {
                if !self.0.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    return Err("no provider".into());
                }
                Named.create_with(spec)
            }
        }
        let table = Sessions::new().with_factory(Arc::new(Second(false.into())));
        let spec = NewSession {
            session: Some(SessionId::new().to_string()),
            ..NewSession::default()
        };
        table.start(spec.clone()).await.expect_err("the first try");
        table.start(spec).await.expect("the second");
    }

    #[tokio::test]
    async fn a_clients_session_folders_are_workspaces_and_a_new_list_replaces_the_old() {
        let table = Sessions::new();
        let root = std::env::temp_dir();
        let (a, b) = (root.join("a"), root.join("b"));
        let send = |folders: serde_json::Value| serde_json::json!({ "t": SESSIONS_FOLDERS, "id": "1", "from": "desktop", "folders": folders });
        let r = table
            .table_request(&send(serde_json::json!([a, "not/absolute"])))
            .await
            .expect("answered");
        assert!(r.ok, "{r:?}");
        assert_eq!(
            table.workspaces(),
            vec![a.clone()],
            "a relative path is left out"
        );
        table
            .table_request(&send(serde_json::json!([b])))
            .await
            .expect("answered");
        assert_eq!(table.workspaces(), vec![b], "the whole list each time");
        let none = table
            .table_request(&serde_json::json!({ "t": SESSIONS_FOLDERS, "id": "2" }))
            .await
            .expect("answered");
        assert!(!none.ok, "no list is refused with what to send");
        // Bounded (security wave): a 17th client, or a list past the limit, is refused; a known client still replaces.
        let from = |who: String, n: usize| {
            let folders: Vec<_> = (0..n).map(|i| root.join(format!("f{i}"))).collect();
            serde_json::json!({ "t": SESSIONS_FOLDERS, "id": "3", "from": who, "folders": folders })
        };
        for i in 1..MAX_FOLDER_CLIENTS {
            assert!(
                table
                    .table_request(&from(format!("c{i}"), 1))
                    .await
                    .expect("answered")
                    .ok
            );
        }
        let extra = table
            .table_request(&from("one-more".to_owned(), 1))
            .await
            .expect("answered");
        assert!(!extra.ok, "a 17th client is refused");
        let big = table
            .table_request(&from("desktop".to_owned(), MAX_FOLDERS + 1))
            .await
            .expect("answered");
        assert!(!big.ok, "a list past the limit is refused");
        assert!(
            table
                .table_request(&from("desktop".to_owned(), 2))
                .await
                .expect("answered")
                .ok
        );
    }

    struct NoTerminals;
    impl Terminals for NoTerminals {
        fn answer(
            &self,
            _: &serde_json::Value,
            _: Option<Push>,
        ) -> Result<serde_json::Value, String> {
            Ok(serde_json::json!([]))
        }
        fn cwds(&self) -> Vec<std::path::PathBuf> {
            Vec::new()
        }
    }

    /// A program that takes seconds to end holds back no key typed in another terminal of the same connection.
    #[tokio::test]
    async fn a_slow_close_holds_back_no_other_request() {
        use std::sync::mpsc;
        /// Its close with `tree` ends only once something was typed after it.
        struct Slow(Mutex<mpsc::Receiver<()>>, mpsc::Sender<()>);
        impl Terminals for Slow {
            fn answer(
                &self,
                raw: &serde_json::Value,
                _: Option<Push>,
            ) -> Result<serde_json::Value, String> {
                if raw["tree"] == true {
                    let wait = std::time::Duration::from_secs(20);
                    let typed = self.0.lock().unwrap().recv_timeout(wait);
                    return Ok(serde_json::json!({ "typed": typed.is_ok() }));
                }
                let _ = self.1.send(());
                Ok(serde_json::json!({}))
            }
            fn cwds(&self) -> Vec<std::path::PathBuf> {
                Vec::new()
            }
        }
        let (typed, waits) = mpsc::channel();
        let table = Sessions::new().with_terminals(Arc::new(Slow(Mutex::new(waits), typed)));
        let (push, mut pushed) = tokio::sync::mpsc::channel(PUSH_DEPTH);
        let close = serde_json::json!({ "t": "terminal.close", "id": "c", "terminal": "t-01", "tree": true });
        assert!(matches!(
            table.node_request_on(&close, Some(&push)).await,
            Some(NodeAnswer::Pushed)
        ));
        let key =
            serde_json::json!({ "t": "terminal.input", "id": "k", "terminal": "t-02", "data": "" });
        assert!(matches!(
            table.node_request_on(&key, Some(&push)).await,
            Some(NodeAnswer::Reply(reply)) if reply.ok
        ));
        let closed = pushed.recv().await.expect("the close answers");
        assert_eq!(
            (closed["reqId"].as_str(), &closed["value"]["typed"]),
            (Some("c"), &serde_json::json!(true)),
            "{closed}"
        );
        // Without `tree`, in its turn, as before; so is one with it on a transport that cannot stream.
        let plain = serde_json::json!({ "t": "terminal.close", "id": "p", "terminal": "t-01" });
        assert!(matches!(
            table.node_request_on(&plain, Some(&push)).await,
            Some(NodeAnswer::Reply(_))
        ));
        assert!(table.node_request(&close).await.expect("answered").ok);
    }

    /// Decision 0180: `node.info` answers the build and every request, asked the way a client asks.
    #[tokio::test]
    async fn an_action_call_is_relayed_to_the_window_that_serves_them() {
        let table = Arc::new(Sessions::new());
        // No window: refused at once, with the fix, over a transport that cannot stream.
        let none = table
            .node_request(&serde_json::json!({ "t": "actions.list", "id": "l1" }))
            .await
            .expect("answered");
        assert!(
            none.refused
                .as_ref()
                .is_some_and(|r| r.fix.contains("open Orrery")),
            "{none:?}"
        );
        // `actions.serve` needs a connection that carries frames.
        let bare = table
            .node_request(&serde_json::json!({ "t": "actions.serve", "id": "s0" }))
            .await
            .expect("answered");
        assert!(!bare.ok, "{bare:?}");
        // A window serves them; it answers the call it is pushed with `actions.answer`, posted.
        let (push, mut frames) = tokio::sync::mpsc::channel(8);
        let served = table
            .node_request_on(
                &serde_json::json!({ "t": "actions.serve", "id": "s1", "sessions": ["t-01"] }),
                Some(&push),
            )
            .await;
        assert!(matches!(served, Some(NodeAnswer::Reply(r)) if r.ok));
        let window = Arc::clone(&table);
        let push2 = push.clone();
        tokio::spawn(async move {
            let call = frames.recv().await.expect("a call");
            assert_eq!(
                (
                    call["t"].as_str(),
                    call["ask"].as_str(),
                    call["session"].as_str()
                ),
                (Some("actions.call"), Some("actions.run"), Some("t-01"))
            );
            let answer = serde_json::json!({ "t": "actions.answer", "call": call["call"], "ok": true, "value": { "done": true } });
            assert!(matches!(
                window.node_request_on(&answer, Some(&push2)).await,
                Some(NodeAnswer::Pushed)
            ));
        });
        let run = table
            .node_request(&serde_json::json!({ "t": "actions.run", "id": "r1", "action": "a.b", "session": "t-01" }))
            .await
            .expect("answered");
        assert_eq!(
            (run.ok, run.req_id.as_deref(), run.value.clone()),
            (true, Some("r1"), Some(serde_json::json!({ "done": true }))),
            "{run:?}"
        );
    }

    #[tokio::test]
    async fn node_info_answers_the_build_and_every_request_it_routes() {
        let table = Sessions::new().with_terminals(Arc::new(NoTerminals));
        let info = table
            .node_request(&serde_json::json!({ "t": NODE_INFO, "id": "1" }))
            .await
            .expect("answered");
        assert!(info.ok, "{info:?}");
        let value = info.value.expect("a value");
        assert_eq!(value["build"], crate::BUILD);
        assert!(!crate::BUILD.is_empty());
        let requests: Vec<String> =
            serde_json::from_value(value["requests"].clone()).expect("names");
        for known in [
            NODE_INFO,
            SESSIONS_LIST,
            SESSIONS_FOLDERS,
            "terminal.list",
            "terminal.open",
            "terminal.open.account",
            "terminal.open.account.key",
            "terminal.ack",
            "node.processes",
            "node.stop",
            "workspace.read",
            "session.create",
            "turn.submit",
            "actions.serve",
            "actions.run",
        ] {
            assert!(
                requests.iter().any(|r| r == known),
                "{known} missing from {requests:?}"
            );
        }
        assert!(
            !requests.iter().any(|r| r == EXTENSIONS_STATUS),
            "no extensions here, so not listed"
        );
        assert!(
            !requests.iter().any(|r| r.starts_with("view.")),
            "no views here, so not listed"
        );
        let mut unique = requests.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(
            unique.len(),
            requests.len(),
            "listed once each: {requests:?}"
        );
        // Each node-level name listed reaches its answer, never "not ours" (`None`).
        for t in requests.iter().filter(|t| {
            TABLE.contains(&t.as_str())
                || t.starts_with("workspace.")
                || t.starts_with(orrery_proto::terminal::TERMINAL_PREFIX)
        }) {
            let reply = table
                .node_request(&serde_json::json!({ "t": t, "id": "2" }))
                .await
                .unwrap_or_else(|| panic!("{t} is listed but not answered"));
            assert!(
                !reply.error.unwrap_or_default().contains("unknown variant"),
                "{t}"
            );
        }
    }

    /// An id held for a build elsewhere (`orrery acp`) refuses a second hold
    /// until the first guard drops.
    #[test]
    fn a_reserved_id_is_held_until_its_guard_drops() {
        let table = Sessions::new();
        let held = table.reserve("s1").expect("free");
        assert!(table.reserve("s1").is_err(), "held");
        drop(held);
        let _again = table.reserve("s1").expect("let go");
        table.insert(session("s2", "a"));
        assert!(table.reserve("s2").is_err(), "already on the node");
    }

    /// The same id in another form is the same session: the factory reads it as one.
    #[test]
    fn an_id_is_held_in_every_form_of_it() {
        let id = SessionId::new().to_string();
        let forms = [
            id.to_uppercase(),
            id.replace('-', ""),
            format!("{{{id}}}"),
            format!("urn:uuid:{id}"),
        ];
        let table = Sessions::new();
        let held = table.reserve(&id).expect("free");
        for form in &forms {
            assert!(table.reserve(form).is_err(), "being built: {form}");
        }
        drop(held);
        table.insert(session(&id, "a"));
        for form in &forms {
            let why = table.reserve(form).err().expect(form);
            assert!(why.contains(&id), "names the one on the node: {why}");
        }
    }

    #[tokio::test]
    async fn new_starts_a_session_and_lists_it() {
        let table = Sessions::new().with_factory(Arc::new(Factory));
        table.insert(session(&SessionId::new().to_string(), "first"));
        let made = table.select(Some(NEW)).await.unwrap();
        assert_eq!(table.len(), 2);
        assert_eq!(table.list()[1].id, made.id);
        assert_eq!(
            table.control(submit(&made.id)).unwrap(),
            serde_json::json!("made"),
            "a request naming the new session reaches it"
        );
    }

    /// Remembers what `sessions.new` asked for.
    struct Spec(Mutex<Option<NewSession>>);
    impl SessionFactory for Spec {
        fn create(&self) -> Result<NodeSession, String> {
            self.create_with(&NewSession::default())
        }
        fn create_with(&self, spec: &NewSession) -> Result<NodeSession, String> {
            *self.0.lock().unwrap() = Some(spec.clone());
            let mut made = session(&SessionId::new().to_string(), "made");
            made.repo = spec.repo.as_ref().map(|r| RepoInfo {
                repo: r.clone(),
                branch: format!("agent/{}", made.id),
                workspace: "/w".into(),
            });
            Ok(made)
        }
    }

    #[tokio::test]
    async fn sessions_new_passes_the_spec_and_answers_where() {
        let factory = Arc::new(Spec(Mutex::new(None)));
        let table = Sessions::new().with_factory(Arc::clone(&factory) as Arc<dyn SessionFactory>);
        table.set_machine("m-1");
        let reply = table
            .node_request(&serde_json::json!({
                "t": "sessions.new", "id": "r1",
                "repo": "https://example.com/o/r.git", "branch": "main",
                "agent": "reviewer", "prompt": "go",
            }))
            .await
            .expect("the table answers it");
        assert!(reply.ok, "{reply:?}");
        let value = reply.value.unwrap();
        assert_eq!(value["machine"], "m-1");
        assert_eq!(value["repo"], "https://example.com/o/r.git");
        let id = value["id"].as_str().unwrap();
        assert_eq!(value["branch"], format!("agent/{id}"));
        assert_eq!(reply.req_id.as_deref(), Some("r1"));
        let asked = factory.0.lock().unwrap().clone().unwrap();
        assert_eq!(asked.branch.as_deref(), Some("main"));
        assert_eq!(asked.agent.as_deref(), Some("reviewer"));
        assert_eq!(asked.prompt.as_deref(), Some("go"));
        assert_eq!(table.len(), 1);
        let listed = table.list();
        assert_eq!(listed[0].state, "idle");
        assert!(listed[0].repo.is_some());

        let ended = table
            .node_request(&serde_json::json!({ "t": "sessions.end", "id": "e1", "session": id }))
            .await
            .unwrap();
        assert!(ended.ok, "{ended:?}");
        assert!(table.is_empty());
        let again = table
            .node_request(&serde_json::json!({ "t": "sessions.end", "id": "e2", "session": id }))
            .await
            .unwrap();
        assert!(!again.ok);
        assert!(
            table
                .node_request(&serde_json::json!({ "t": "turn.submit" }))
                .await
                .is_none()
        );
    }

    /// Works in the folder below the one asked for, so an answer that only
    /// repeats the request is told from what was really used.
    struct InFolder;
    impl SessionFactory for InFolder {
        fn create(&self) -> Result<NodeSession, String> {
            self.create_with(&NewSession::default())
        }
        fn create_with(&self, spec: &NewSession) -> Result<NodeSession, String> {
            let mut made = session(&SessionId::new().to_string(), "made");
            made.folder = spec
                .folder
                .as_ref()
                .map(|f| std::path::Path::new(f).join("used"));
            Ok(made)
        }
    }

    #[tokio::test]
    async fn sessions_new_answers_the_folder_really_used() {
        let table = Sessions::new().with_factory(Arc::new(InFolder));
        let ask = async |raw: serde_json::Value| {
            let reply = table.node_request(&raw).await.expect("answered");
            assert!(reply.ok, "{reply:?}");
            reply.value.unwrap()
        };
        let value =
            ask(serde_json::json!({ "t": SESSIONS_NEW, "id": "1", "folder": "/picked" })).await;
        let used = std::path::Path::new("/picked").join("used");
        assert_eq!(value["folder"], used.display().to_string());
        let value = ask(serde_json::json!({ "t": SESSIONS_NEW, "id": "2" })).await;
        assert!(value["folder"].is_null(), "none asked for: {value}");
        assert!(
            serde_json::to_value(NewSession::default())
                .unwrap()
                .get("folder")
                .is_none(),
            "a request without one is what it was"
        );
    }

    /// Ending waits for what runs, which blocks: never on the listener's own
    /// threads, where blocking on a runtime panics. The answer comes after.
    #[tokio::test]
    async fn sessions_end_answers_after_an_on_end_that_blocks() {
        let table = Sessions::new();
        let id = SessionId::new().to_string();
        let over = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut held = session(&id, "held");
        let done = Arc::clone(&over);
        held.on_end = Some(Arc::new(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(tokio::time::sleep(std::time::Duration::from_millis(50)));
            done.store(true, std::sync::atomic::Ordering::SeqCst);
        }));
        table.insert(held);
        let ended = table
            .node_request(&serde_json::json!({ "t": SESSIONS_END, "id": "e1", "session": id }))
            .await
            .expect("answered");
        assert!(ended.ok, "{ended:?}");
        assert!(
            over.load(std::sync::atomic::Ordering::SeqCst),
            "answered before it was over"
        );
    }

    #[test]
    fn a_missing_path_answers_the_code_missing_and_other_failures_none() {
        let gone = view_reply(
            Some("v".into()),
            Err(crate::view::ViewFailure::Missing("not there".into())),
        );
        assert!(!gone.ok);
        assert_eq!(gone.code.as_deref(), Some(crate::reply::MISSING));
        assert_eq!(
            serde_json::to_value(&gone).unwrap()["code"],
            "missing",
            "on the wire"
        );
        let other = view_reply(
            Some("v".into()),
            Err(crate::view::ViewFailure::Error("denied".into())),
        );
        assert_eq!(other.code, None);
    }

    #[tokio::test]
    async fn extensions_status_is_answered_only_when_something_reports_it() {
        let ask = serde_json::json!({ "t": EXTENSIONS_STATUS });
        assert!(
            Sessions::new().node_request(&ask).await.is_none(),
            "no reporter: falls through, as before"
        );
        let table = Sessions::new().with_extensions_status(Arc::new(
            || serde_json::json!({ "extensions": [], "kernel": { "pid": 7 } }),
        ));
        let reply = table.node_request(&ask).await.expect("answered");
        assert!(reply.ok, "{reply:?}");
        assert_eq!(reply.value.unwrap()["kernel"]["pid"], 7);
    }

    /// Answers every workspace request with what it was asked, and where.
    struct Echo;
    impl WorkspaceOps for Echo {
        fn answer(
            &self,
            session: &str,
            workspace: &std::path::Path,
            request: &orrery_proto::WorkspaceRequest,
        ) -> Result<serde_json::Value, orrery_proto::WorkspaceFailure> {
            if let orrery_proto::WorkspaceRequest::Read { path, .. } = request
                && path == "big.bin"
            {
                return Err(orrery_proto::WorkspaceFailure::new(
                    orrery_proto::WorkspaceErrorCode::TooLarge,
                    "too large: open it on the machine",
                ));
            }
            Ok(serde_json::json!({
                "t": request.tag(), "session": session, "workspace": workspace,
            }))
        }
    }

    /// A container session: its folder is read here, but a commit or a push
    /// runs git, and so its hooks, in the container.
    #[tokio::test]
    async fn writes_go_where_the_session_runs_and_reads_stay_here() {
        let id = SessionId::new().to_string();
        let mut held = session(&id, "a");
        held.workspace = Some("/w/one".into());
        held.workspace_via = Some(Arc::new(|raw: serde_json::Value| {
            Box::pin(async move { Ok(serde_json::json!({ "via": raw["t"] })) })
        }));
        let table = Sessions::new().with_workspace(Arc::new(Echo));
        table.insert(held);
        for t in ["workspace.commit", "workspace.push"] {
            let r = table
                .node_request(&serde_json::json!({ "t": t, "id": "x", "session": id, "message": "m", "paths": ["a"] }))
                .await
                .expect("answered");
            assert_eq!(r.value.unwrap()["via"], t, "{t} runs in the container");
        }
        let r = table
            .node_request(&serde_json::json!({ "t": "workspace.read", "id": "r", "session": id, "path": "a" }))
            .await
            .expect("answered");
        assert_eq!(r.value.unwrap()["workspace"], "/w/one", "a read stays here");
    }

    #[tokio::test]
    async fn workspace_requests_reach_the_session_workspace_or_say_why_not() {
        let id = SessionId::new().to_string();
        let mut held = session(&id, "a");
        held.workspace = Some("/w/one".into());
        let bare = SessionId::new().to_string();
        async fn ask(table: &Sessions, raw: serde_json::Value) -> crate::reply::Reply {
            table
                .node_request(&raw)
                .await
                .expect("the table answers it")
        }

        // No ops: refused, `unavailable`.
        let without = Sessions::new();
        without.insert(held.clone());
        let r = ask(
            &without,
            serde_json::json!({ "t": "workspace.push", "id": "p0", "session": id }),
        )
        .await;
        assert_eq!(r.code.as_deref(), Some("unavailable"), "{r:?}");

        let table = Sessions::new().with_workspace(Arc::new(Echo));
        table.insert(held);
        table.insert(session(&bare, "b"));
        let r = ask(&table, serde_json::json!({ "t": "workspace.read", "id": "r1", "session": id, "path": "a.txt" })).await;
        assert!(r.ok, "{r:?}");
        assert_eq!(r.req_id.as_deref(), Some("r1"));
        let v = r.value.unwrap();
        assert_eq!(v["t"], "workspace.read");
        assert_eq!(v["session"], id.as_str());
        assert_eq!(v["workspace"], "/w/one");

        let r = ask(&table, serde_json::json!({ "t": "workspace.commit", "id": "c1", "session": id, "message": "m", "paths": ["a"] })).await;
        assert!(r.ok, "{r:?}");
        let r = ask(
            &table,
            serde_json::json!({ "t": "workspace.push", "id": "p1", "session": id }),
        )
        .await;
        assert!(r.ok, "{r:?}");

        let r = ask(&table, serde_json::json!({ "t": "workspace.read", "id": "r2", "session": id, "path": "big.bin" })).await;
        assert!(!r.ok);
        assert_eq!(r.code.as_deref(), Some("too_large"));
        assert!(r.error.unwrap().contains("open it"));
        let wire = serde_json::to_value(crate::reply::Reply::failed(
            Some("x".into()),
            "too_large",
            "w",
        ))
        .unwrap();
        assert_eq!(wire["code"], "too_large", "the code is on the wire: {wire}");

        let r = ask(&table, serde_json::json!({ "t": "workspace.read", "id": "r3", "session": SessionId::new().to_string(), "path": "a" })).await;
        assert_eq!(r.code.as_deref(), Some("no_session"), "{r:?}");
        assert!(r.error.unwrap().contains("sessions.list"));
        let r = ask(
            &table,
            serde_json::json!({ "t": "workspace.read", "id": "r4", "session": bare, "path": "a" }),
        )
        .await;
        assert_eq!(r.code.as_deref(), Some("no_workspace"), "{r:?}");
        let r = ask(
            &table,
            serde_json::json!({ "t": "workspace.read", "id": "r5", "session": id }),
        )
        .await;
        assert_eq!(r.code.as_deref(), Some("bad_request"), "{r:?}");
        assert!(r.error.unwrap().contains("`path`"));
        let r = ask(
            &table,
            serde_json::json!({ "t": "workspace.push", "id": "r6", "session": " " }),
        )
        .await;
        assert_eq!(r.code.as_deref(), Some("bad_request"), "{r:?}");
    }

    #[tokio::test]
    async fn a_listener_with_one_session_refuses_a_repo() {
        let table = Sessions::single(session(&SessionId::new().to_string(), "a"))
            .with_factory(Arc::new(Factory));
        let reply = table
            .node_request(&serde_json::json!({ "t": "sessions.new", "id": "r", "repo": "/x" }))
            .await
            .unwrap();
        assert!(!reply.ok);
        assert!(reply.error.unwrap().contains("orrery node"));
    }

    #[test]
    fn the_hub_reads_what_a_session_is_doing() {
        let hub = Hub::new("s");
        assert_eq!(hub.state(), crate::RunState::Idle);
        hub.publish_agui(vec![orrery_agui::AguiEvent::RunStarted {
            thread_id: "s".into(),
            run_id: "r".into(),
        }]);
        assert_eq!(hub.state(), crate::RunState::Running);
        assert!(hub.idle_ms().is_some());
        hub.publish_agui(vec![orrery_agui::AguiEvent::RunFinished {
            thread_id: "s".into(),
            run_id: "r".into(),
            result: None,
            outcome: None,
            usage: None,
        }]);
        assert_eq!(hub.state(), crate::RunState::Done);
        assert_eq!(
            hub.last_seq(),
            Some(2),
            "bridged frames are numbered by this hub"
        );
    }

    #[test]
    fn a_session_failed_outside_a_run_reads_failed_until_one_starts() {
        let hub = Hub::new("s");
        hub.publish_agui(vec![orrery_agui::AguiEvent::RunFinished {
            thread_id: "s".into(),
            run_id: "r".into(),
            result: None,
            outcome: None,
            usage: None,
        }]);
        hub.mark_failed();
        assert_eq!(hub.state(), crate::RunState::Failed);
        let table = Sessions::new();
        table.insert(NodeSession::new(
            "s",
            hub.clone(),
            Arc::new(|_: Request| Ok(serde_json::Value::Null)),
        ));
        assert_eq!(
            table.list()[0].state,
            "failed",
            "the listing (and the heartbeat) say so"
        );
        hub.publish_agui(vec![orrery_agui::AguiEvent::RunStarted {
            thread_id: "s".into(),
            run_id: "r2".into(),
        }]);
        assert_eq!(hub.state(), crate::RunState::Running);
    }

    #[tokio::test]
    async fn new_without_a_factory_is_refused() {
        let table = Sessions::single(session(&SessionId::new().to_string(), "a"));
        assert!(table.select(Some(NEW)).await.is_err());
    }

    #[test]
    fn requests_route_by_the_session_they_name() {
        let table = Sessions::new();
        let (a, b) = (SessionId::new().to_string(), SessionId::new().to_string());
        table.insert(session(&a, "a"));
        table.insert(session(&b, "b"));
        assert_eq!(table.control(submit(&b)).unwrap(), serde_json::json!("b"));
        assert_eq!(table.control(submit(&a)).unwrap(), serde_json::json!("a"));
        let listed = table
            .control(Request::Query {
                id: ReqId::new(),
                of: QueryOf::Sessions {},
            })
            .unwrap();
        assert_eq!(listed["sessions"].as_array().unwrap().len(), 2);
        let cancel = Request::TurnCancel {
            id: ReqId::new(),
            session: SessionId::new(),
            turn: TurnId::new(),
        };
        assert!(matches!(
            table.control(cancel),
            Err(TransportError::Refused(_))
        ));
    }

    #[test]
    fn history_sits_below_the_ring() {
        let hub = Hub::new("s");
        let ev = orrery_agui::AguiEvent::StateSnapshot {
            snapshot: serde_json::json!({}),
        };
        let held = vec![
            Frame {
                seq: 40,
                merged_from: None,
                event: ev.clone(),
            },
            Frame {
                seq: 41,
                merged_from: None,
                event: ev.clone(),
            },
        ];
        let history = vec![Frame {
            seq: 1,
            merged_from: None,
            event: ev,
        }];
        let all = with_history(history, held);
        assert_eq!(
            all.iter().map(|f| f.seq).collect::<Vec<_>>(),
            vec![39, 40, 41]
        );
        drop(hub);
    }
}
