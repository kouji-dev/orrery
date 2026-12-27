//! The sessions a node starts on request (platform plan 07, harness decision
//! 0046): on a repository (`sessions.new { repo }`), in a container when the
//! node says so (`[node] sessions = "container"`), with the workspace's live
//! changes on the wire (`orrery.session.changes`).
//!
//! # A session on a repository
//!
//! `repo` is a git URL or a path on the machine. A URL is cloned once under
//! `<workspaces>/repos/` and fetched on the next session; a path is used where
//! it is. Either way the session gets a worktree of its own,
//! `<workspaces>/worktrees/<session>`, on the branch `agent/<session>`, from
//! `branch` (or the repository's default) — as the desktop app does. Ending the
//! session (`sessions.end`) removes the worktree and its branch unless
//! `[node] keep_workspace = true`.
//!
//! # A session in a container
//!
//! [`Containers`] starts one Docker container per session from the universal
//! image (`orrery-runner`), runs the repository's setup, then `orrery serve`
//! **inside** it from the node's own binary mounted read-only at
//! `/opt/orrery`, and bridges that serve's frames into a hub on the node: a
//! client attached to the node sees one session as usual, consent and
//! late-join included. A setup that fails seeds the first turn with a brief
//! to fix the environment and propose `.orrery/environment.toml`. Idle for
//! `[node] idle_minutes`, the container hibernates; the next message resumes
//! it.
//!
//! # What a container session is told (security review H2)
//!
//! Never the node's whole `config.toml`. Each time its `serve` starts, the
//! node renders a configuration for that session alone
//! ([`render_session_config`]): the provider in use (`[provider]`, or
//! `[providers] default` and the ones `--provider` names), and every other
//! table but `[cloud]` and `[node]`. No other provider's table reaches the
//! container. Each key the rendered file keeps is taken out of it and handed
//! to the `serve` process as an environment variable, the file saying only
//! `apiKey = "$ORRERY_KEY_…"` (decision 0003's secret rule). The file is
//! written owner-only to the container user's `~/.orrery/config.toml` when
//! `serve` starts, after the setup's cache commit, and holds no secret.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use orrery_transport::Hub;
use orrery_transport::node::Sessions;
use serde::{Deserialize, Serialize};

use super::node_limits;

/// The port `orrery serve` listens on inside a session container.
pub const SERVE_PORT: u16 = 7700;

/// Where the node's binary is mounted in a session container.
pub const BINARY_DIR: &str = "/opt/orrery";

/// The variable a session's rendered configuration rides into its container
/// on; `serve`'s shell line writes it to `~/.orrery/config.toml` (0600) and
/// unsets it. It holds no secret ([`render_session_config`]).
pub const SESSION_CONFIG_ENV: &str = "ORRERY_SESSION_CONFIG";

/// The prefix of the variables a session's provider keys ride on.
pub const KEY_ENV_PREFIX: &str = "ORRERY_KEY_";

/// Where a fixture stream the node was started with is mounted.
pub const FIXTURE_DIR: &str = "/opt/orrery-fixture";

/// Where a session pod mounts the extension cache, read-only.
pub const EXTENSION_CACHE_DIR: &str = "/opt/orrery-ext";

/// The variable naming a session's copy in the extension cache.
pub const EXTENSION_HASH_ENV: &str = "ORRERY_EXTENSION_HASH";

/// The `CUSTOM` event a container session's setup is reported under.
pub const SETUP_EVENT: &str = "orrery.session.setup";

/// How long the node waits for the `serve` in a container to answer.
pub(super) const SERVE_WAIT: Duration = Duration::from_secs(60);

/// PIDs kept free before the node execs into a container: a `sh -lc` and
/// what it runs, with room for the session's own next fork.
pub(super) const PIDS_MARGIN: u64 = 4;

pub use super::containers::*;
pub use super::repo::*;
pub use super::session_config::*;

// --------------------------------------------------------------- changes

/// Watch `workspace` and publish its change set on `hub` as
/// `orrery.session.changes` (decision 0046 §2). `None` when it is not a git
/// repository (counts are against the index) or cannot be watched.
///
/// The set starts from the workspace as it is: a session resumed (or
/// re-attached after a node restart) on a worktree that holds work publishes
/// it at once.
///
/// Once the session's own `git.push` (or `git.pr`) succeeds, the event says
/// so (`pushed: {branch, pr_url?}`): published at once with the last change
/// set, and carried by every later one. The person's own commit and push
/// (decision 0051) reach it through [`after_person_action`].
#[must_use]
pub fn watch_changes(workspace: &Path, hub: &Hub) -> Option<orrery_runner::Watch> {
    if !workspace.join(".git").exists() {
        return None;
    }
    let pushed: Arc<Mutex<Option<orrery_proto::Pushed>>> = Arc::default();
    let last: Arc<Mutex<orrery_proto::SessionChanges>> = Arc::default();
    hub.tap(push_tap(
        workspace.to_path_buf(),
        hub.clone(),
        Arc::clone(&pushed),
        Arc::clone(&last),
    ));
    let live = Live {
        workspace: workspace.to_path_buf(),
        hub: hub.clone(),
        pushed: Arc::clone(&pushed),
        last: Arc::clone(&last),
        rescan: None,
    };
    let hub = hub.clone();
    match orrery_runner::watch::watch(workspace, orrery_runner::watch::DEBOUNCE, move |batch| {
        let mut changes = batch.to_changes();
        changes.pushed.clone_from(&pushed.lock().expect("pushed"));
        last.lock().expect("last").clone_from(&changes);
        hub.publish_agui(vec![orrery_agui::changes_event(&changes)]);
    }) {
        Ok(watch) => {
            let live = Live {
                rescan: Some(watch.rescanner()),
                ..live
            };
            let mut all = live_changes().lock().expect("live changes");
            all.retain(Live::alive);
            all.push(live);
            Some(watch)
        }
        Err(e) => {
            tracing::warn!(error = %e, workspace = %workspace.display(), "live changes are off for this session");
            None
        }
    }
}

/// One watched workspace, for what the person does in it.
struct Live {
    workspace: PathBuf,
    hub: Hub,
    pushed: Arc<Mutex<Option<orrery_proto::Pushed>>>,
    last: Arc<Mutex<orrery_proto::SessionChanges>>,
    rescan: Option<orrery_runner::watch::Rescan>,
}

impl Live {
    /// Whether its watch still runs (a dead one is dropped from the list).
    fn alive(&self) -> bool {
        self.rescan.as_ref().is_some_and(|r| r.alive())
    }
}

/// Every watched workspace in this process.
fn live_changes() -> &'static Mutex<Vec<Live>> {
    static LIVE: OnceLock<Mutex<Vec<Live>>> = OnceLock::new();
    LIVE.get_or_init(Mutex::default)
}

/// The person's own `workspace.commit` or `workspace.push` succeeded in
/// `workspace` (decision 0051): what no file event shows reaches the live
/// changes. A commit reads the workspace whole again (it moved only `.git`,
/// and a worktree's `.git` is a file pointing elsewhere); a push says
/// `pushed` with the branch, published at once with the set. `answer` is
/// what the request answered: a push the remote refused (`ok: false`) is not
/// a push.
pub fn after_person_action(
    workspace: &Path,
    request: &orrery_proto::WorkspaceRequest,
    answer: &serde_json::Value,
) {
    let all = live_changes().lock().expect("live changes");
    for live in all.iter().filter(|l| l.workspace == workspace) {
        match request {
            orrery_proto::WorkspaceRequest::Commit { .. } => {
                if let Some(r) = &live.rescan {
                    let _ = r.request();
                }
            }
            orrery_proto::WorkspaceRequest::Push { .. }
                if answer.get("ok").and_then(serde_json::Value::as_bool) == Some(true) =>
            {
                mark_pushed(&live.workspace, &live.hub, &live.pushed, &live.last, None);
            }
            _ => {}
        }
    }
}

/// Record a push of the workspace's current branch (`pr_url` when `git.pr`
/// opened one, else the last one known) and publish the last set with it.
fn mark_pushed(
    workspace: &Path,
    hub: &Hub,
    pushed: &Mutex<Option<orrery_proto::Pushed>>,
    last: &Mutex<orrery_proto::SessionChanges>,
    pr_url: Option<String>,
) {
    let branch = orrery_ext_api::proc::command("git")
        .arg("-C")
        .arg(workspace)
        .args(["symbolic-ref", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let now = {
        let mut held = pushed.lock().expect("pushed");
        let pr_url = pr_url.or_else(|| held.as_ref().and_then(|p| p.pr_url.clone()));
        let next = orrery_proto::Pushed { branch, pr_url };
        held.replace(next.clone());
        next
    };
    let mut changes = last.lock().expect("last").clone();
    changes.pushed = Some(now);
    hub.publish_agui(vec![orrery_agui::changes_event(&changes)]);
}

/// A `git.push` or `git.pr` tool call, by its name on the wire.
fn push_verb(tool: &str) -> Option<&'static str> {
    let verb = tool.rsplit(['.', '_', ':', '/']).next()?;
    let git = tool.to_ascii_lowercase().contains("git");
    match verb {
        "push" if git => Some("push"),
        "pr" if git => Some("pr"),
        _ => None,
    }
}

/// The first `https://` URL in a tool's result: the pull request `git.pr` opened.
fn first_url(text: &str) -> Option<String> {
    let at = text.find("https://")?;
    let url: String = text[at..]
        .chars()
        .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | ')' | '>' | ']' | ','))
        .collect();
    // A sentence's full stop or colon is not part of the link.
    let url = url.trim_end_matches(['.', ':', ';', '!', '?']).to_owned();
    (url.len() > "https://".len()).then_some(url)
}

/// Sees the session's `git.push` / `git.pr` succeed and publishes the change
/// set again with `pushed`.
fn push_tap(
    workspace: PathBuf,
    hub: Hub,
    pushed: Arc<Mutex<Option<orrery_proto::Pushed>>>,
    last: Arc<Mutex<orrery_proto::SessionChanges>>,
) -> orrery_transport::Tap {
    let calls: Mutex<std::collections::HashMap<String, &'static str>> = Mutex::default();
    Arc::new(move |event: &orrery_agui::AguiEvent| match event {
        orrery_agui::AguiEvent::ToolCallStart {
            tool_call_id,
            tool_call_name,
            ..
        } => {
            if let Some(verb) = push_verb(tool_call_name) {
                calls
                    .lock()
                    .expect("calls")
                    .insert(tool_call_id.clone(), verb);
            }
        }
        orrery_agui::AguiEvent::ToolCallResult {
            tool_call_id,
            content,
            outcome,
            ..
        } => {
            let Some(verb) = calls.lock().expect("calls").remove(tool_call_id) else {
                return;
            };
            let ok = outcome
                .as_ref()
                .is_none_or(|o| o.get("t").and_then(serde_json::Value::as_str) == Some("ok"));
            if !ok {
                return;
            }
            let pr_url = if verb == "pr" {
                first_url(content)
            } else {
                None
            };
            mark_pushed(&workspace, &hub, &pushed, &last, pr_url);
        }
        _ => {}
    })
}

// --------------------------------------------------------- host sessions

/// Where a node keeps its host sessions across a restart, in its directory.
pub const HOST_SESSIONS: &str = "host-sessions.json";

/// What a node remembers about a host session, so a restart, an upgrade or a
/// crash finds it again, hibernated: the next attach or message resumes it
/// from its session store (`orrery --resume`'s path).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostRecord {
    /// Its id, as clients name it.
    pub id: String,
    /// The id its session store knows it by (the kernel's).
    pub kernel: String,
    /// Its workspace, and the worktree the node made for it, if it did.
    pub prepared: Prepared,
    /// The agent (profile) it runs.
    pub agent: String,
    /// The folder it started in, when the node wrote it: relative names start
    /// there again. A row without it is from an older node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<PathBuf>,
    /// The model it talked to, as the node named it (`fixture`,
    /// `ollama:qwen3`), for a listing. A resumed session talks to the node's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The directory of its session store.
    pub store: PathBuf,
    /// When it started, in Unix milliseconds.
    pub started_ms: u64,
    /// When it last did anything (Unix seconds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_activity: Option<i64>,
    /// Whether a run ever started in it. A session where nothing ran and
    /// that is on no repository is not brought back (decision 0028 §3, as
    /// `--continue` reads it): the new node opens a fresh one anyway.
    #[serde(default)]
    pub ran: bool,
    /// When it hibernated (Unix seconds), for `node.retain_days`. `None`
    /// while its kernel runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hibernated_at: Option<i64>,
}

/// The host sessions a node holds, written to [`HOST_SESSIONS`] on every
/// start, end, finished run and wake, and at shutdown: a crash loses nothing
/// a clean `node down` would have kept.
#[derive(Debug)]
pub struct HostLedger {
    path: PathBuf,
    rows: Mutex<Vec<HostRecord>>,
    /// Sessions the retention sweep already warned about or flagged.
    told: Mutex<std::collections::HashSet<String>>,
}

impl HostLedger {
    /// The ledger in `node_dir`, with what the last node left there.
    #[must_use]
    pub fn open(node_dir: &Path) -> Self {
        let path = node_dir.join(HOST_SESSIONS);
        Self {
            rows: Mutex::new(Self::read(&path)),
            path,
            told: Mutex::new(std::collections::HashSet::new()),
        }
    }

    /// The rows in a ledger file; none when it is missing or unreadable (a
    /// torn write is never seen: the file is replaced whole).
    #[must_use]
    pub fn read(path: &Path) -> Vec<HostRecord> {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Every row, as held now.
    #[must_use]
    pub fn rows(&self) -> Vec<HostRecord> {
        self.rows.lock().expect("ledger").clone()
    }

    /// What a starting node brings back, hibernated ([`restorable`]). The
    /// ledger keeps exactly these.
    pub fn restore(&self, now: i64) -> Vec<HostRecord> {
        let kept = restorable(self.rows(), now);
        (*self.rows.lock().expect("ledger")).clone_from(&kept);
        self.write();
        kept
    }

    /// Add a session, or replace the row with its id.
    pub fn put(&self, row: HostRecord) {
        {
            let mut rows = self.rows.lock().expect("ledger");
            match rows.iter_mut().find(|r| r.id == row.id) {
                Some(r) => *r = row,
                None => rows.push(row),
            }
        }
        self.write();
    }

    /// Change one row and write the ledger; nothing when there is none.
    pub fn update(&self, id: &str, change: impl FnOnce(&mut HostRecord)) {
        let changed = {
            let mut rows = self.rows.lock().expect("ledger");
            rows.iter_mut().find(|r| r.id == id).map(change).is_some()
        };
        if changed {
            self.write();
        }
    }

    /// A session ended: it is not brought back.
    pub fn forget(&self, id: &str) {
        self.rows.lock().expect("ledger").retain(|r| r.id != id);
        self.told.lock().expect("told").remove(id);
        self.write();
    }

    /// The node is leaving: every session hibernates now (one already
    /// hibernated keeps its time).
    pub fn hibernate_all(&self, now: i64) {
        for r in self.rows.lock().expect("ledger").iter_mut() {
            r.hibernated_at.get_or_insert(now);
        }
        self.write();
    }

    /// Whether the sweep has said something about `id` already (and it is
    /// counted as said now).
    fn told_once(&self, id: &str) -> bool {
        !self.told.lock().expect("told").insert(id.to_owned())
    }

    fn write(&self) {
        let rows = self.rows();
        let Ok(text) = serde_json::to_string_pretty(&rows) else {
            return;
        };
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Whole or not at all: a crash mid-write leaves the last ledger, and
        // a second process never shares this one's temp file.
        let _ = orrery_config::atomic::write(&self.path, text);
    }

    /// One pass of the retention sweep over the hibernated host sessions
    /// (decision 0009 §3, as for containers): past `node.retain_days` with
    /// nothing unpushed, ended through `end`; holding work, flagged once;
    /// two days short, announced once. `limit` is the retention in seconds
    /// (`ORRERY_NODE_RETAIN_SECS` shortens it for a test).
    pub fn sweep_now(&self, retain: u64, limit: i64, now: i64, end: &dyn Fn(&str) -> bool) {
        let mut hibernated: Vec<(i64, HostRecord)> = self
            .rows()
            .into_iter()
            .filter_map(|r| r.hibernated_at.map(|at| (at, r)))
            .collect();
        hibernated.sort_by_key(|(at, _)| *at);
        for (at, r) in hibernated {
            let age = now - at;
            let scaled = if limit == 0 {
                0
            } else {
                age.saturating_mul(node_limits::DAY)
                    .saturating_mul(i64::try_from(retain).unwrap_or(1))
                    / limit
            };
            // A session in the node's own workspace (no worktree of its own)
            // holds nothing the sweep could lose: ending it removes nothing.
            let unpushed = if r.prepared.made {
                node_limits::unpushed(&r.prepared.workspace)
            } else {
                None
            };
            let said = match node_limits::sweep(scaled, retain, unpushed.as_deref()) {
                node_limits::Sweep::Keep => None,
                node_limits::Sweep::Warn => Some(node_limits::removal_soon(retain)),
                node_limits::Sweep::Flag(what) => {
                    Some(node_limits::flagged(&what, age / node_limits::DAY, retain))
                }
                node_limits::Sweep::Remove => {
                    let why = format!(
                        "removed: hibernated {} days with nothing unpushed (`node.retain_days = {retain}`)",
                        age / node_limits::DAY
                    );
                    tracing::info!(session = %r.id, %why, "retention");
                    activity().log(&r.id, "info", "node", &why);
                    if !end(&r.id) {
                        self.forget(&r.id);
                    }
                    None
                }
            };
            if let Some(d) = said
                && !self.told_once(&r.id)
            {
                activity().log(&r.id, d.level, "node", &d.text);
                if d.notify {
                    activity().notify(&r.id, "needs");
                }
            }
        }
    }
}

/// What a starting node brings back from the rows the last one left: every
/// session but those where nothing ran on no repository, and those whose
/// workspace is gone. A row without `hibernated_at` (the last node crashed)
/// hibernated `now`.
#[must_use]
pub fn restorable(rows: Vec<HostRecord>, now: i64) -> Vec<HostRecord> {
    rows.into_iter()
        .filter(|r| r.ran || r.prepared.repo.is_some())
        .filter(|r| r.prepared.workspace.is_dir())
        .map(|mut r| {
            r.hibernated_at.get_or_insert(now);
            r
        })
        .collect()
}

/// The retention sweep over a host node's hibernated sessions, every
/// `ORRERY_NODE_SWEEP_SECS` (an hour), on a thread of its own for the life
/// of the node: [`HostLedger::sweep_now`], ending through the table.
pub fn host_sweep(ledger: &Arc<HostLedger>, table: &Arc<Sessions>, retain: u64) {
    let every = secs_env("ORRERY_NODE_SWEEP_SECS").unwrap_or(Duration::from_secs(3600));
    let limit = secs_env("ORRERY_NODE_RETAIN_SECS").map_or_else(
        || {
            i64::try_from(retain)
                .unwrap_or(i64::MAX / node_limits::DAY)
                .saturating_mul(node_limits::DAY)
        },
        |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
    );
    let (ledger, table) = (Arc::downgrade(ledger), Arc::downgrade(table));
    let _ = std::thread::Builder::new()
        .name("orrery-node-sweep".to_owned())
        .spawn(move || {
            loop {
                std::thread::sleep(every);
                let (Some(ledger), Some(table)) = (ledger.upgrade(), table.upgrade()) else {
                    return;
                };
                ledger.sweep_now(retain, limit, unix_secs(), &|id| table.end(id).is_ok());
            }
        });
}

/// One `orrery.session.setup` event (`hibernated`, `resumed`) for a host
/// session's hub: clients already draw them for container sessions.
#[must_use]
pub fn phase_event(phase: &str) -> orrery_agui::AguiEvent {
    setup_event(serde_json::json!({ "phase": phase }))
}

/// Seconds since the epoch, for a ledger row.
#[must_use]
pub fn now_secs() -> i64 {
    unix_secs()
}

// ------------------------------------------------------------- activity

/// Log lines a node keeps per session (the control plane keeps as many).
pub const LOG_RING: usize = 500;

/// How much of the `serve`'s stderr one read takes, in bytes.
pub(super) const SERVE_LOG_CHUNK: u64 = 64 * 1024;

/// Where the `serve` inside a session container writes its stderr.
pub const SERVE_LOG: &str = "/tmp/orrery-serve.log";

/// One line of a session's log on the node (platform plan 07: per-session
/// logs). What it says is the node's own words, setup output and the
/// `serve`'s stderr: never the transcript.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LogLine {
    /// Increasing for the node's life and past a restart (it starts at the
    /// node's start in Unix milliseconds), so a `since` never goes backwards.
    pub seq: u64,
    /// Unix seconds.
    pub at: i64,
    /// `error`, `warn` or `info`.
    pub level: &'static str,
    /// `node` (its events), `setup` (a container's setup output) or `serve`
    /// (the stderr of the `orrery serve` inside a container).
    pub source: &'static str,
    /// The line.
    pub text: String,
}

#[derive(Default)]
struct Track {
    started_at: i64,
    turns: u64,
    input: u64,
    output: u64,
    micro_usd: Option<u64>,
    last_activity_at: Option<i64>,
    last_error: Option<String>,
    usage: Option<orrery_runner::runner::ContainerUsage>,
    needs_you: bool,
    serve_offset: u64,
    ring: std::collections::VecDeque<LogLine>,
}

/// Asks a container session to read its `serve`'s stderr now; the handle
/// finishes when it has.
pub type Refresh = Arc<dyn Fn(&str) -> Option<tokio::task::JoinHandle<()>> + Send + Sync>;

/// What every session on this node has done: turns, tokens, cost, when it
/// last did anything, its container's CPU and memory, its last error, and a
/// ring of [`LOG_RING`] log lines. The heartbeat reads the numbers; a `logs`
/// command reads the ring.
pub struct Activity {
    next: std::sync::atomic::AtomicU64,
    table: Mutex<std::collections::HashMap<String, Track>>,
    refresh: Mutex<Option<Refresh>>,
    /// Pushes a diagnosis asked for (`needs`, `failed`), until the
    /// heartbeat sends them.
    notices: Mutex<Vec<(String, &'static str)>>,
    /// What was pushed for each session, and when: [`Activity::may_push`].
    pushed: Mutex<std::collections::HashMap<String, std::time::Instant>>,
    /// Sessions whose consent prompts expire unanswered: the heartbeat's
    /// `needs` push is held for their next prompts, until the person is back.
    held: Mutex<std::collections::HashSet<String>>,
}

/// One push per session within this long, whichever path asks
/// ([`Activity::may_push`]).
pub const PUSH_WINDOW: Duration = Duration::from_secs(10);

impl Default for Activity {
    fn default() -> Self {
        Self::new()
    }
}

/// The node's [`Activity`].
#[must_use]
pub fn activity() -> &'static Activity {
    static ACTIVITY: std::sync::OnceLock<Activity> = std::sync::OnceLock::new();
    ACTIVITY.get_or_init(Activity::new)
}

pub(super) fn unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

/// A log line without terminal colours or control characters.
#[must_use]
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\t' || !c.is_control() {
            out.push(c);
        }
    }
    out.trim_end().to_owned()
}

/// The level a `tracing` line was written at.
pub(super) fn level_of(line: &str) -> &'static str {
    if line.contains(" ERROR ") || line.starts_with("ERROR") {
        "error"
    } else if line.contains(" WARN ") || line.starts_with("WARN") {
        "warn"
    } else {
        "info"
    }
}

impl Activity {
    /// An empty table. The node has one ([`activity`]).
    #[must_use]
    pub fn new() -> Self {
        let start = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
            .unwrap_or_default();
        Self {
            next: std::sync::atomic::AtomicU64::new(start.max(1)),
            table: Mutex::new(std::collections::HashMap::new()),
            refresh: Mutex::new(None),
            notices: Mutex::new(Vec::new()),
            pushed: Mutex::new(std::collections::HashMap::new()),
            held: Mutex::new(std::collections::HashSet::new()),
        }
    }

    /// Ask for one push to the person's devices about a session (`needs`,
    /// `failed`): the node's heartbeat sends it through `/node/notify`.
    pub fn notify(&self, id: &str, kind: &'static str) {
        let mut n = self.notices.lock().expect("notices");
        if !n.iter().any(|(i, k)| i == id && *k == kind) {
            n.push((id.to_owned(), kind));
        }
    }

    /// Whether a push of `kind` for session `id` may go now, and if so it is
    /// counted as sent. A diagnosis and the heartbeat's state change often
    /// see one event (a run that failed; a session marked failed): found
    /// live, the person got two pushes for one crash loop. And after a
    /// consent prompt expired unanswered, the next prompts do not push
    /// `needs` one by one; the consent diagnosis pushes once for all of them.
    pub fn may_push(&self, id: &str, kind: &str, from_heartbeat: bool) -> bool {
        if from_heartbeat && kind == "needs" && self.held.lock().expect("held").contains(id) {
            return false;
        }
        let mut pushed = self.pushed.lock().expect("pushed");
        let now = std::time::Instant::now();
        if pushed
            .get(id)
            .is_some_and(|at| now.duration_since(*at) < PUSH_WINDOW)
        {
            return false;
        }
        pushed.insert(id.to_owned(), now);
        true
    }

    /// A consent prompt in `id` expired unanswered (`true`), or the person
    /// is back (`false`): see [`Activity::may_push`].
    pub fn hold_needs(&self, id: &str, on: bool) {
        let mut held = self.held.lock().expect("held");
        if on {
            held.insert(id.to_owned());
        } else {
            held.remove(id);
        }
    }

    /// The pushes asked for since the last call.
    #[must_use]
    pub fn take_notices(&self) -> Vec<(String, &'static str)> {
        std::mem::take(&mut *self.notices.lock().expect("notices"))
    }

    /// Follow a session from now: its numbers and its log, read off every
    /// frame its hub publishes. `note` is the first line (`started`, …).
    pub fn track(&'static self, id: &str, hub: &Hub, note: &str) {
        self.table
            .lock()
            .expect("activity")
            .entry(id.to_owned())
            .or_insert_with(|| Track {
                started_at: unix_secs(),
                ..Track::default()
            });
        self.log(id, "info", "node", note);
        let id = id.to_owned();
        hub.tap(Arc::new(move |event| self.observe(&id, event)));
    }

    /// One frame of a tracked session.
    pub fn observe(&self, id: &str, event: &orrery_agui::AguiEvent) {
        use orrery_agui::AguiEvent;
        let mut table = self.table.lock().expect("activity");
        let Some(t) = table.get_mut(id) else { return };
        t.last_activity_at = Some(unix_secs());
        let line: Option<(&'static str, &'static str, String)> = match event {
            AguiEvent::RunStarted { .. } => {
                t.turns += 1;
                Some(("info", "node", format!("turn {} started", t.turns)))
            }
            AguiEvent::RunFinished { result, .. } => {
                let usage = tally(t, result.as_ref());
                Some((
                    "info",
                    "node",
                    match usage {
                        Some(u) => format!(
                            "turn {} finished · {} in / {} out tokens",
                            t.turns, u.input_tokens, u.output_tokens
                        ),
                        None => format!("turn {} finished", t.turns),
                    },
                ))
            }
            AguiEvent::RunError {
                message, result, ..
            } => {
                // A failed turn still cost what it spent (decision 0072).
                tally(t, result.as_ref());
                t.last_error = Some(message.clone());
                Some(("error", "node", format!("turn failed: {message}")))
            }
            AguiEvent::Custom { name, value } if name == orrery_agui::CONSENT_REQUEST => Some((
                "info",
                "node",
                match value["prompt"]["rule"].as_str() {
                    Some(rule) => format!("consent asked ({rule})"),
                    None => "consent asked".to_owned(),
                },
            )),
            AguiEvent::Custom { name, value } if name == SETUP_EVENT => setup_line(t, value),
            _ => None,
        };
        if let Some((level, source, text)) = line {
            self.push(t, level, source, text);
        }
    }

    fn push(&self, t: &mut Track, level: &'static str, source: &'static str, text: String) {
        let seq = self.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        t.ring.push_back(LogLine {
            seq,
            at: unix_secs(),
            level,
            source,
            text,
        });
        while t.ring.len() > LOG_RING {
            t.ring.pop_front();
        }
    }

    /// Add a line to a tracked session's log.
    pub fn log(&self, id: &str, level: &'static str, source: &'static str, text: &str) {
        let mut table = self.table.lock().expect("activity");
        if let Some(t) = table.get_mut(id) {
            self.push(t, level, source, text.to_owned());
        }
    }

    /// What the heartbeat saw: a consent that closed is logged as answered.
    pub fn note_waiting(&self, id: &str, needs_you: bool) {
        let mut table = self.table.lock().expect("activity");
        let Some(t) = table.get_mut(id) else { return };
        let answered = t.needs_you && !needs_you;
        t.needs_you = needs_you;
        if answered {
            self.push(t, "info", "node", "consent answered".to_owned());
        }
    }

    /// The lines after `since` (the whole ring without one). `None`: the
    /// node does not know that session.
    #[must_use]
    pub fn lines_since(&self, id: &str, since: Option<u64>) -> Option<Vec<LogLine>> {
        let table = self.table.lock().expect("activity");
        let t = table.get(id)?;
        Some(
            t.ring
                .iter()
                .filter(|l| since.is_none_or(|s| l.seq > s))
                .cloned()
                .collect(),
        )
    }

    /// The container's CPU and memory now; `None` while it is not running.
    pub fn set_usage(&self, id: &str, usage: Option<orrery_runner::runner::ContainerUsage>) {
        if let Some(t) = self.table.lock().expect("activity").get_mut(id) {
            t.usage = usage;
        }
    }

    pub(super) fn serve_offset(&self, id: &str) -> u64 {
        self.table
            .lock()
            .expect("activity")
            .get(id)
            .map_or(0, |t| t.serve_offset)
    }

    pub(super) fn set_serve_offset(&self, id: &str, at: u64) {
        if let Some(t) = self.table.lock().expect("activity").get_mut(id) {
            t.serve_offset = at;
        }
    }

    /// The heartbeat's numbers for a session: tokens, cost, the rest.
    #[must_use]
    pub fn report(
        &self,
        id: &str,
    ) -> Option<(
        orrery_relay::cloud::TokenCounts,
        Option<f64>,
        orrery_relay::cloud::SessionMetrics,
    )> {
        let table = self.table.lock().expect("activity");
        let t = table.get(id)?;
        #[allow(clippy::cast_precision_loss)]
        let cost = t.micro_usd.map(|m| m as f64 / 1_000_000.0);
        Some((
            orrery_relay::cloud::TokenCounts {
                input: t.input,
                output: t.output,
            },
            cost,
            orrery_relay::cloud::SessionMetrics {
                turns: Some(t.turns),
                started_at: Some(t.started_at),
                last_activity_at: t.last_activity_at,
                cpu_pct: t.usage.and_then(|u| u.cpu_pct),
                mem_bytes: t.usage.and_then(|u| u.mem_bytes),
                mem_limit_bytes: t.usage.and_then(|u| u.mem_limit_bytes),
                last_error: t.last_error.clone(),
            },
        ))
    }

    /// Forget every session the node no longer holds.
    pub fn retain(&self, ids: &[&str]) {
        self.table
            .lock()
            .expect("activity")
            .retain(|k, _| ids.contains(&k.as_str()));
    }

    /// How a container node reads a session's `serve` stderr on demand.
    pub fn set_refresh(&self, refresh: Refresh) {
        *self.refresh.lock().expect("refresh") = Some(refresh);
    }

    /// Read a container session's `serve` stderr now, when the node has
    /// containers; the handle finishes when it has.
    #[must_use]
    pub fn refresh(&self, id: &str) -> Option<tokio::task::JoinHandle<()>> {
        let hook = self.refresh.lock().expect("refresh").clone();
        hook.and_then(|f| f(id))
    }
}

/// Add a run's [`orrery_proto::Usage`] (its `result`) to the session's totals.
fn tally(t: &mut Track, result: Option<&serde_json::Value>) -> Option<orrery_proto::Usage> {
    let u = serde_json::from_value::<orrery_proto::Usage>(result?.clone()).ok()?;
    t.input = t.input.saturating_add(u.input_tokens);
    t.output = t.output.saturating_add(u.output_tokens);
    if let Some(m) = u.micro_usd {
        t.micro_usd = Some(t.micro_usd.unwrap_or(0).saturating_add(m));
    }
    Some(u)
}

/// A setup event's line in the log, if it is worth one.
fn setup_line(
    t: &mut Track,
    value: &serde_json::Value,
) -> Option<(&'static str, &'static str, String)> {
    let phase = value["phase"].as_str().unwrap_or_default();
    Some(match phase {
        "install" => (
            "info",
            "setup",
            plain(value["line"].as_str().unwrap_or_default()),
        ),
        "failed" => {
            let why = value["error"].as_str().unwrap_or("unknown").to_owned();
            t.last_error = Some(why.clone());
            ("error", "node", format!("container session failed: {why}"))
        }
        "setup" => {
            if value["report"]["ok"].as_bool() == Some(false) {
                (
                    "warn",
                    "node",
                    "setup failed; the first turn asks the agent to fix it".to_owned(),
                )
            } else {
                ("info", "node", "setup done".to_owned())
            }
        }
        "started" => (
            "info",
            "node",
            if value["from_cache"].as_bool() == Some(true) {
                "container started from the repo's cache".to_owned()
            } else {
                "container started".to_owned()
            },
        ),
        "self-heal" => (
            "info",
            "node",
            "self-heal brief sent to the agent".to_owned(),
        ),
        "diagnosis" => {
            let text = value["text"].as_str().unwrap_or_default().to_owned();
            if value["level"].as_str() == Some("error") {
                t.last_error = Some(text.clone());
                ("error", "node", text)
            } else {
                ("warn", "node", text)
            }
        }
        "hibernated" | "resumed" | "ready" | "starting" | "resolving" => {
            ("info", "node", format!("container {phase}"))
        }
        _ => return None,
    })
}

/// The shell line that reads the `serve`'s stderr from byte `offset`: a
/// header `@@ <from> <size>` (from 0 again when the file is shorter, a new
/// container), then at most [`SERVE_LOG_CHUNK`] bytes.
#[must_use]
pub fn serve_log_read(offset: u64) -> String {
    format!(
        "f={SERVE_LOG}; n=$(wc -c < \"$f\" 2>/dev/null || echo 0); o={offset}; [ \"$n\" -lt \"$o\" ] && o=0; echo \"@@ $o $n\"; tail -c +$((o+1)) \"$f\" 2>/dev/null | head -c {SERVE_LOG_CHUNK}"
    )
}

#[cfg(test)]
mod gap_tests {
    use super::*;

    #[test]
    fn a_successful_push_marks_the_changes_pushed() {
        let repo = tempfile::tempdir().unwrap();
        let ok = |args: &[&str]| {
            assert!(
                orrery_ext_api::proc::command("git")
                    .arg("-C")
                    .arg(repo.path())
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        ok(&["init", "-q", "-b", "agent/s1"]);
        let hub = Hub::new("s1");
        let _watch = watch_changes(repo.path(), &hub);
        let seen: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();
        let kept = Arc::clone(&seen);
        hub.tap(Arc::new(move |e| {
            if let orrery_agui::AguiEvent::Custom { name, value } = e
                && name == orrery_agui::SESSION_CHANGES
            {
                kept.lock().unwrap().push(value.clone());
            }
        }));
        let call = |id: &str, name: &str, content: &str, t: &str| {
            hub.publish_agui(vec![
                orrery_agui::AguiEvent::ToolCallStart {
                    tool_call_id: id.into(),
                    tool_call_name: name.into(),
                    parent_message_id: None,
                    subagent_run_id: None,
                },
                orrery_agui::AguiEvent::ToolCallResult {
                    message_id: format!("m-{id}"),
                    tool_call_id: id.into(),
                    content: content.into(),
                    outcome: Some(serde_json::json!({ "t": t })),
                },
            ]);
        };
        call("c0", "git.push", "denied", "denied");
        assert!(
            seen.lock().unwrap().is_empty(),
            "a refused push is not a push"
        );
        call("c1", "git.push", "pushed", "ok");
        call(
            "c2",
            "git.pr",
            "opened https://github.com/o/r/pull/7.",
            "ok",
        );
        let seen = seen.lock().unwrap();
        assert_eq!(
            seen[0]["pushed"],
            serde_json::json!({ "branch": "agent/s1" })
        );
        assert_eq!(
            seen[1]["pushed"],
            serde_json::json!({ "branch": "agent/s1", "pr_url": "https://github.com/o/r/pull/7" })
        );
    }

    #[test]
    fn push_and_pr_are_known_by_name() {
        assert_eq!(push_verb("git.push"), Some("push"));
        assert_eq!(push_verb("git__pr"), Some("pr"));
        assert_eq!(push_verb("builtin.shell"), None);
        assert_eq!(push_verb("npm.push"), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_transport::node::RepoInfo;

    fn host_row(id: &str, workspace: &Path, ran: bool) -> HostRecord {
        HostRecord {
            id: id.to_owned(),
            kernel: format!("k-{id}"),
            prepared: Prepared {
                workspace: workspace.to_path_buf(),
                ..Prepared::default()
            },
            agent: "default".to_owned(),
            cwd: None,
            model: Some("fixture".to_owned()),
            store: workspace.join("state"),
            started_ms: 1_700_000_000_000,
            last_activity: Some(1_700_000_100),
            ran,
            hibernated_at: None,
        }
    }

    #[test]
    fn the_host_ledger_round_trips_through_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = HostLedger::open(dir.path());
        assert!(ledger.rows().is_empty(), "no file yet: nothing held");
        let mut on_repo = host_row("r1", dir.path(), false);
        on_repo.prepared.repo = Some(RepoInfo {
            repo: "https://example.com/a.git".into(),
            branch: "agent/r1".into(),
            workspace: dir.path().display().to_string(),
        });
        on_repo.prepared.made = true;
        ledger.put(host_row("s1", dir.path(), true));
        ledger.put(on_repo.clone());
        ledger.update("s1", |r| r.last_activity = Some(42));
        // Replacing a row by its id, not appending a second.
        ledger.put(on_repo.clone());

        let read = HostLedger::read(&dir.path().join(HOST_SESSIONS));
        assert_eq!(read.len(), 2, "{read:?}");
        assert_eq!(read[0].last_activity, Some(42));
        assert_eq!(read[1], on_repo, "every field survives the file");
        // A second ledger on the same directory (the next node) reads it.
        assert_eq!(HostLedger::open(dir.path()).rows(), read);

        ledger.forget("s1");
        let read = HostLedger::read(&dir.path().join(HOST_SESSIONS));
        assert_eq!(
            read.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["r1"]
        );
        assert!(
            !dir.path().join("host-sessions.json.tmp").exists(),
            "written whole, through a temporary file"
        );
    }

    #[test]
    fn a_clean_down_hibernates_every_host_session_and_keeps_earlier_times() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = HostLedger::open(dir.path());
        let mut earlier = host_row("old", dir.path(), true);
        earlier.hibernated_at = Some(100);
        ledger.put(earlier);
        ledger.put(host_row("live", dir.path(), true));
        ledger.hibernate_all(500);
        let read = HostLedger::read(&dir.path().join(HOST_SESSIONS));
        assert_eq!(read[0].hibernated_at, Some(100));
        assert_eq!(read[1].hibernated_at, Some(500));
    }

    #[test]
    fn a_crash_recovers_host_sessions_from_the_last_write() {
        let dir = tempfile::tempdir().unwrap();
        {
            // The node that crashed: rows written on start and on each run,
            // never `hibernate_all`.
            let ledger = HostLedger::open(dir.path());
            ledger.put(host_row("ran", dir.path(), false));
            ledger.update("ran", |r| r.ran = true);
            ledger.put(host_row("empty", dir.path(), false));
            ledger.put(host_row("gone", &dir.path().join("deleted"), true));
            let mut repo = host_row("repo", dir.path(), false);
            repo.prepared.repo = Some(RepoInfo::default());
            ledger.put(repo);
        }
        let next = HostLedger::open(dir.path());
        let back = next.restore(900);
        let ids: Vec<&str> = back.iter().map(|r| r.id.as_str()).collect();
        // Nothing ran on no repository: not brought back (the new node opens
        // a fresh session anyway). Its workspace gone: nothing to resume in.
        assert_eq!(ids, ["ran", "repo"]);
        assert!(
            back.iter().all(|r| r.hibernated_at == Some(900)),
            "a crash leaves no hibernation time: it is the restart's"
        );
        // The ledger keeps exactly what came back.
        assert_eq!(HostLedger::read(&dir.path().join(HOST_SESSIONS)), back);
        // A row a clean `down` stamped keeps its time.
        next.update("ran", |r| r.hibernated_at = Some(10));
        assert_eq!(next.restore(2000)[0].hibernated_at, Some(10));
    }

    #[test]
    fn the_sweep_ends_host_sessions_hibernated_past_retention() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = HostLedger::open(dir.path());
        let mut old = host_row("old", dir.path(), true);
        old.hibernated_at = Some(0);
        let mut young = host_row("young", dir.path(), true);
        young.hibernated_at = Some(1_000_000 - 60);
        ledger.put(old);
        ledger.put(young);
        ledger.put(host_row("awake", dir.path(), true));
        let ended = Mutex::new(Vec::new());
        let end = |id: &str| {
            ended.lock().unwrap().push(id.to_owned());
            false
        };
        // 14 days of retention, one day per 1000 s.
        ledger.sweep_now(14, 14_000, 1_000_000, &end);
        assert_eq!(*ended.lock().unwrap(), ["old"]);
        let ids: Vec<String> = ledger.rows().into_iter().map(|r| r.id).collect();
        assert_eq!(
            ids,
            ["young", "awake"],
            "an end the table refused still forgets it"
        );
    }

    fn leaked() -> &'static Activity {
        Box::leak(Box::new(Activity::new()))
    }

    #[test]
    fn one_push_per_session_and_none_per_prompt_after_an_expiry() {
        let a = leaked();
        // A crash loop: the diagnosis and the heartbeat both see `failed`.
        assert!(a.may_push("s", "failed", false));
        assert!(!a.may_push("s", "failed", true), "one push for one event");
        assert!(a.may_push("t", "needs", true), "another session is its own");
        // Consent: a prompt expired unanswered; the next prompts are held,
        // the diagnosis is not, and the person's message lifts the hold.
        a.hold_needs("u", true);
        assert!(!a.may_push("u", "needs", true));
        assert!(a.may_push("u", "needs", false));
        a.hold_needs("u", false);
        a.pushed.lock().unwrap().clear();
        assert!(a.may_push("u", "needs", true));
    }

    #[test]
    fn activity_counts_turns_tokens_cost_and_errors_off_the_frames() {
        let a = leaked();
        let hub = Hub::new("s1");
        a.track("s1", &hub, "started");
        hub.publish_agui(vec![
            orrery_agui::AguiEvent::RunStarted {
                thread_id: "s1".into(),
                run_id: "1".into(),
            },
            orrery_agui::AguiEvent::RunFinished {
                thread_id: "s1".into(),
                run_id: "1".into(),
                result: Some(serde_json::json!({
                    "input_tokens": 120, "output_tokens": 30, "cache_hits": 0, "micro_usd": 2500
                })),
                outcome: None,
                usage: None,
            },
            orrery_agui::AguiEvent::RunStarted {
                thread_id: "s1".into(),
                run_id: "2".into(),
            },
            orrery_agui::AguiEvent::RunError {
                message: "provider said 529".into(),
                code: None,
                result: None,
                usage: None,
            },
        ]);
        let (tokens, cost, m) = a.report("s1").expect("tracked");
        assert_eq!((tokens.input, tokens.output), (120, 30));
        assert_eq!(cost, Some(0.0025));
        assert_eq!(m.turns, Some(2));
        assert_eq!(m.last_error.as_deref(), Some("provider said 529"));
        assert!(m.last_activity_at.is_some());
        let lines: Vec<String> = a
            .lines_since("s1", None)
            .unwrap()
            .into_iter()
            .map(|l| l.text)
            .collect();
        assert_eq!(
            lines,
            [
                "started",
                "turn 1 started",
                "turn 1 finished · 120 in / 30 out tokens",
                "turn 2 started",
                "turn failed: provider said 529",
            ]
        );
    }

    #[test]
    fn the_log_ring_is_bounded_and_read_after_a_seq() {
        let a = leaked();
        let hub = Hub::new("s2");
        a.track("s2", &hub, "started");
        for i in 0..(LOG_RING + 20) {
            a.log("s2", "info", "node", &format!("line {i}"));
        }
        let all = a.lines_since("s2", None).unwrap();
        assert_eq!(all.len(), LOG_RING);
        assert_eq!(all.last().unwrap().text, format!("line {}", LOG_RING + 19));
        assert!(all.windows(2).all(|w| w[0].seq < w[1].seq));
        let since = all[all.len() - 3].seq;
        let tail = a.lines_since("s2", Some(since)).unwrap();
        assert_eq!(tail.len(), 2);
        assert!(a.lines_since("nobody", None).is_none());
        // A node that restarts starts its numbers past the old ones.
        assert!(
            Activity::new()
                .next
                .load(std::sync::atomic::Ordering::SeqCst)
                > 1_600_000_000_000
        );
    }

    #[test]
    fn setup_consent_and_hibernation_reach_the_log() {
        let a = leaked();
        let hub = Hub::new("s3");
        a.track("s3", &hub, "started in a container");
        let setup = |v: serde_json::Value| orrery_agui::AguiEvent::Custom {
            name: SETUP_EVENT.into(),
            value: v,
        };
        hub.publish_agui(vec![
            setup(serde_json::json!({ "phase": "started", "from_cache": true })),
            setup(
                serde_json::json!({ "phase": "install", "line": "\u{1b}[32mok\u{1b}[0m pnpm i" }),
            ),
            orrery_agui::AguiEvent::Custom {
                name: orrery_agui::CONSENT_REQUEST.into(),
                value: serde_json::json!({ "prompt": { "rule": "tool(builtin.shell)" } }),
            },
            setup(serde_json::json!({ "phase": "hibernated" })),
        ]);
        a.note_waiting("s3", true);
        a.note_waiting("s3", false);
        let lines: Vec<(String, &str)> = a
            .lines_since("s3", None)
            .unwrap()
            .into_iter()
            .map(|l| (l.text, l.source))
            .collect();
        assert_eq!(
            lines,
            [
                ("started in a container".to_owned(), "node"),
                ("container started from the repo's cache".to_owned(), "node"),
                ("ok pnpm i".to_owned(), "setup"),
                ("consent asked (tool(builtin.shell))".to_owned(), "node"),
                ("container hibernated".to_owned(), "node"),
                ("consent answered".to_owned(), "node"),
            ]
        );
        a.retain(&[]);
        assert!(a.report("s3").is_none());
    }

    #[test]
    fn the_serve_log_read_restarts_on_a_shorter_file() {
        let line = serve_log_read(4096);
        assert!(line.contains("o=4096"), "{line}");
        assert!(line.contains("[ \"$n\" -lt \"$o\" ] && o=0"), "{line}");
        assert!(line.contains("head -c 65536"), "{line}");
        assert_eq!(level_of("2026-10-13T10:00:00Z  WARN orrery: slow"), "warn");
        assert_eq!(level_of("2026-10-13T10:00:00Z ERROR orrery: no"), "error");
        assert_eq!(
            plain("\u{1b}[2m10:00\u{1b}[0m  INFO hi\r"),
            "10:00  INFO hi"
        );
    }
}
