//! What the command tree needs of the node and Cloud commands, which live in
//! `orrery-node` and depend on this crate: their plain items, and the calls
//! into them the binary hands over once, at start ([`set`]).

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use orrery_platform::{Os, Processes};
use orrery_transport::node::{NodeSession, RepoInfo};
use serde::{Deserialize, Serialize};

use crate::args::Cli;
use crate::exit::{Exit, fail, fail_with};
use crate::session::{Session, Setup};
use crate::style::Report;

/// What builds and keeps a node's sessions, as `orrery acp` uses it.
#[async_trait::async_trait]
pub trait Host: Send + Sync {
    /// The setup every session starts from.
    fn setup(&self) -> &Setup;
    /// Read `setup` again for a session in `workspace`, under `profile`.
    ///
    /// # Errors
    ///
    /// When the named profile does not resolve.
    fn refresh(
        &self,
        setup: &mut Setup,
        workspace: &Path,
        profile: Option<&str>,
    ) -> Result<(), String>;
    /// Keep `session`, opened in `workspace`, and hand back its table entry.
    fn host_in(&self, session: Session, workspace: &Path, repo: Option<&RepoInfo>) -> NodeSession;
    /// End what runs in every session `closed` (decision 0028).
    async fn leave(&self);
}

/// `/handoff`'s flow, as `orrery-node` runs it.
#[cfg(feature = "cloud")]
pub type HandoffFlow = for<'a> fn(
    &'a crate::flows::Flows,
    Option<&'a str>,
) -> std::pin::Pin<
    Box<dyn Future<Output = Result<String, crate::flows::FlowError>> + Send + 'a>,
>;

/// The calls into the node and Cloud commands, set once by the binary.
pub struct Hooks {
    /// The node's session host, from the flags and a setup already read.
    pub hosting: fn(&Cli, Setup) -> Arc<dyn Host>,
    /// `<machine>/<session>` through Orrery Cloud, or exit saying why not.
    #[cfg(feature = "cloud")]
    pub relay_route: fn(&Cli, &str, Option<&str>) -> crate::cmd::attach::WsRoute,
    /// Whether the relay lists that machine: false with no sign-in, or when its list does not read.
    #[cfg(feature = "cloud")]
    pub relay_lists: fn(&str) -> bool,
    /// The relay URL and client token `orrery login` stored, when there are.
    #[cfg(feature = "cloud")]
    pub client_login: fn() -> Option<(String, String)>,
    /// Why this session refuses new work while it moves, if it is moving.
    #[cfg(feature = "cloud")]
    pub moving: fn(&orrery_transport::Hub) -> Option<String>,
    /// `/handoff [<machine>] [include | skip]`.
    #[cfg(feature = "cloud")]
    pub handoff: HandoffFlow,
}

static HOOKS: OnceLock<Hooks> = OnceLock::new();

/// Hand the node and Cloud commands to the command tree; the first call wins.
pub fn set(hooks: Hooks) {
    let _ = HOOKS.set(hooks);
}

/// The hooks [`set`] was given, if it was called (a unit test may not).
pub(crate) fn get() -> Option<&'static Hooks> {
    HOOKS.get()
}

/// The hooks, which every binary sets before it runs a command.
pub(crate) fn hooks() -> &'static Hooks {
    get().expect("the binary sets the node hooks before running a command")
}

/// The code a moving session refuses new work with.
pub const MOVING: &str = "moving";

/// `HH:MM UTC`, for "Moved to … at …".
#[must_use]
pub fn clock(at: i64) -> String {
    let day = at.rem_euclid(86_400);
    format!("{:02}:{:02} UTC", day / 3600, (day % 3600) / 60)
}

/// The banner the source shows: under 40 columns for short names, no colour needed.
#[must_use]
pub fn banner(machine: &str, by: &str, at: i64) -> String {
    format!("Moved to {machine} by {by} at {}", clock(at))
}

/// `~/.orrery/node`.
#[must_use]
pub fn node_dir() -> PathBuf {
    orrery_config::layer::user_dir()
        .map(|d| d.join("node"))
        .unwrap_or_else(|| {
            fail(
                Exit::Usage,
                "no home directory: a node keeps its key under ~/.orrery/node (set HOME or USERPROFILE)",
            )
        })
}

/// This machine's running node, started first (`orrery node up`, run from
/// `exe`) when none runs. Writes nothing to stdout: `orrery node --stdio`
/// carries its protocol there.
pub fn node_or_start(exe: &Path) -> NodeFile {
    let dir = node_dir();
    if let Some(node) = running(&dir) {
        return node;
    }
    let up = std::process::Command::new(exe)
        .args(["node", "up"])
        .stdin(std::process::Stdio::null())
        .output();
    match (up, running(&dir)) {
        (Ok(_), Some(node)) => node,
        (up, _) => {
            let why = match up {
                Ok(out) => String::from_utf8_lossy(&out.stderr).trim().to_owned(),
                Err(e) => e.to_string(),
            };
            fail_with(
                Exit::Usage,
                &Report::failure(
                    "`orrery node --stdio` needs this machine's node, and it did not start",
                )
                .note(why)
                .step("start it and see why", "orrery node up"),
            )
        }
    }
}

/// What a running node writes about itself, for `status`, `attach` and `down`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeFile {
    /// Its process id.
    pub pid: u32,
    /// `pipe:<name>`.
    pub pipe: String,
    /// `http://<addr>`.
    pub http: String,
    /// Its key's fingerprint: what its tokens name.
    pub fingerprint: String,
    /// When it started, Unix milliseconds.
    pub started_ms: u64,
    /// The `orrery` version it runs.
    pub version: String,
    /// The workspace its first session opened in.
    pub workspace: String,
    /// Its process's [`Processes::birth_mark`]. A record written before this
    /// field, or on a system that did not say, has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub born: Option<String>,
}

/// `node.json` in the node directory `dir`.
#[must_use]
pub fn node_file(dir: &Path) -> PathBuf {
    dir.join("node.json")
}

/// What `node.json` says, whether or not that process still runs.
#[must_use]
pub fn read_node_file(dir: &Path) -> Option<NodeFile> {
    let text = std::fs::read_to_string(node_file(dir)).ok()?;
    serde_json::from_str(&text).ok()
}

/// The node running on this machine, if one is.
#[must_use]
pub fn running(dir: &Path) -> Option<NodeFile> {
    read_node_file(dir).filter(is_node)
}

/// Whether `f`'s process is still that node: alive, with the birth mark the
/// record holds. Windows hands a dead node's pid to the next process
/// (found 2026-10-20: `msrdc.exe` held it, and `node up` said "already
/// running" and started nothing). Without a mark to compare, the process must
/// have started before the record was written: Linux works that time out from
/// the clock, so a corrected clock can hide a live node.
#[must_use]
pub fn is_node(f: &NodeFile) -> bool {
    if let (Some(born), Ok(mark)) = (&f.born, Os::birth_mark(f.pid)) {
        return mark.as_ref() == Some(born);
    }
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let mut system = System::new();
    let pid = Pid::from_u32(f.pid);
    system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    system
        .process(pid)
        .is_some_and(|p| started_before(p.start_time(), f.started_ms))
}

/// A process started at `start_secs` (Unix seconds, whole) could have written
/// a record stamped `written_ms`.
fn started_before(start_secs: u64, written_ms: u64) -> bool {
    start_secs.saturating_mul(1000) <= written_ms.saturating_add(1000)
}

// Which node and which session a command acts on (decision 0187).
//
// A node's id is its key's fingerprint (`NodeFile::fingerprint`, what its
// tokens name): made once with `node.key`, so it survives restarts and
// upgrades, and changes only when the key is deleted.
//
// shortcut: one node per home (`~/.orrery/node`); several nodes on one
// machine take one home each (`ORRERY_HOME`) until plan 64's follow-up gives
// a home several node directories.

pub use orrery_config::node::DEFAULT_NODE_KEY;
pub use orrery_proto::terminal::{NODE_ID_ENV, SESSION_ENV};

/// Programs whose server keeps the variables of whoever started it, for every pane it opens later: the variable that says
/// a program runs inside one, and its name.
pub const MULTIPLEXERS: [(&str, &str); 3] =
    [("TMUX", "tmux"), ("STY", "screen"), ("ZELLIJ", "zellij")];

/// Where the node a command reaches was named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeFrom {
    /// `--node <id>`.
    Flag,
    /// `ORRERY_NODE_ID`, set in every terminal a node starts.
    Env,
    /// `node.default` in `config.toml`.
    Default,
}

/// A node this home knows: its id, and its record while it runs.
#[derive(Clone, Debug)]
pub struct KnownNode {
    /// Its id: its key's fingerprint.
    pub id: String,
    /// Its `node.json`, when that process still runs.
    pub running: Option<NodeFile>,
}

/// The node a command reaches, found running.
#[derive(Clone, Debug)]
pub struct ResolvedNode {
    /// Its id.
    pub id: String,
    /// Where it was named.
    pub from: NodeFrom,
    /// Its record: where it listens.
    pub file: NodeFile,
}

/// The user's `config.toml`, where `node.default` lives.
#[must_use]
pub fn user_config_file() -> Option<PathBuf> {
    orrery_config::layer::user_dir().map(|d| d.join(orrery_config::layer::CONFIG_FILE))
}

/// The nodes this home knows (today at most one: `~/.orrery/node`), running or not.
#[must_use]
pub fn known_nodes() -> Vec<KnownNode> {
    let Some(dir) = orrery_config::layer::user_dir().map(|d| d.join("node")) else {
        return Vec::new();
    };
    known_in(&dir).into_iter().collect()
}

/// The node of the directory `dir`, if it ever made a key.
#[must_use]
pub fn known_in(dir: &Path) -> Option<KnownNode> {
    let running = running(dir);
    let id = match &running {
        Some(f) => f.fingerprint.clone(),
        None => {
            use orrery_transport::auth::NodeKey;
            if !NodeKey::key_file(dir).is_file() {
                return None;
            }
            NodeKey::load_or_create(dir).ok()?.fingerprint()
        }
    };
    Some(KnownNode { id, running })
}

/// `node.default`, from the user's `config.toml`.
///
/// # Errors
///
/// The file does not parse or the key is not an id: naming the fix.
pub fn default_node_id() -> Result<Option<String>, String> {
    match user_config_file() {
        Some(path) => orrery_config::node::default_node(&path),
        None => Ok(None),
    }
}

/// Which node, most specific first: `flag` (`--node`), `env` (`ORRERY_NODE_ID`),
/// then `default` (`node.default`). Empty values count as absent.
///
/// # Errors
///
/// None of the three names one: how to name one.
pub fn pick_node(
    flag: Option<&str>,
    env: Option<&str>,
    default: Option<&str>,
) -> Result<(String, NodeFrom), String> {
    let given = |v: Option<&str>| {
        v.map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };
    given(flag)
        .map(|id| (id, NodeFrom::Flag))
        .or_else(|| given(env).map(|id| (id, NodeFrom::Env)))
        .or_else(|| given(default).map(|id| (id, NodeFrom::Default)))
        .ok_or_else(|| {
            format!(
                "no node to reach: no `--node`, no `{NODE_ID_ENV}` and no `{DEFAULT_NODE_KEY}`; \
                 start one with `orrery node up` (the first one started becomes the default), \
                 or pass `--node <id>` (`orrery node list` shows them)"
            )
        })
}

/// Which session: `flag` (`--session`), then `env` (`ORRERY_SESSION`). Empty values count as absent.
///
/// # Errors
///
/// Neither names one: both ways to give it.
pub fn pick_session(flag: Option<&str>, env: Option<&str>) -> Result<String, String> {
    [flag, env]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|v| !v.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            format!(
                "no session named: pass `--session <id>`, or run this from a terminal of an Orrery session, \
                 which sets `{SESSION_ENV}`"
            )
        })
}

/// The node `id` named from `from`, among `known`, when it runs.
///
/// # Errors
///
/// It is not known, or not running: the fix for where it was named.
pub fn find_node(known: &[KnownNode], id: &str, from: NodeFrom) -> Result<NodeFile, String> {
    let named = match from {
        NodeFrom::Flag => format!("`--node {id}`"),
        NodeFrom::Env => format!("`{NODE_ID_ENV}={id}`"),
        NodeFrom::Default => format!("`{DEFAULT_NODE_KEY} = \"{id}\"`"),
    };
    let Some(node) = known.iter().find(|n| n.id == id) else {
        let fix = match from {
            NodeFrom::Flag => "pass an id `orrery node list` shows".to_owned(),
            NodeFrom::Env => "this terminal outlived its node: start the session again, or pass `--node <id>` (`orrery node list` shows them)".to_owned(),
            NodeFrom::Default => "name another with `orrery node default <id>` (`orrery node list` shows them)".to_owned(),
        };
        return Err(format!("{named}: no such node on this machine; {fix}"));
    };
    node.running.clone().ok_or_else(|| {
        format!("{named}: node {id} is not running; start it with `orrery node up`, or pass `--node <id>` of a running one (`orrery node list`)")
    })
}

/// The node a command reaches (decision 0187 §4, §6): `flag` (`--node`), else
/// `ORRERY_NODE_ID`, else `node.default`; refused, with the fix, when none is
/// named or the one named is gone or stopped. Nothing falls back silently.
///
/// # Errors
///
/// Why no node, saying what to do.
pub fn resolve_node(flag: Option<&str>) -> Result<ResolvedNode, String> {
    let env = std::env::var(NODE_ID_ENV).ok();
    // A broken `config.toml` matters only when the default is what is used.
    let default = if flag.is_some_and(|f| !f.trim().is_empty())
        || env.as_deref().is_some_and(|e| !e.trim().is_empty())
    {
        None
    } else {
        default_node_id()?
    };
    let (id, from) = pick_node(flag, env.as_deref(), default.as_deref())?;
    let file = find_node(&known_nodes(), &id, from)?;
    Ok(ResolvedNode { id, from, file })
}

/// The session a command acts for (decision 0187 §5): `flag` (`--session`), else `ORRERY_SESSION`.
///
/// # Errors
///
/// Neither names one: both ways to give it.
pub fn resolve_session(flag: Option<&str>) -> Result<String, String> {
    pick_session(flag, std::env::var(SESSION_ENV).ok().as_deref())
}

#[cfg(test)]
mod tests {
    use orrery_platform::{Os, Processes};

    use super::{KnownNode, NodeFile, NodeFrom, find_node, is_node, pick_node, pick_session};

    fn file(id: &str) -> NodeFile {
        NodeFile {
            pid: 1,
            pipe: String::new(),
            http: "http://127.0.0.1:1".into(),
            fingerprint: id.into(),
            started_ms: 0,
            version: String::new(),
            workspace: String::new(),
            born: None,
        }
    }

    /// This process, as a node recorded at `started_ms` with `born`.
    fn me(started_ms: u64, born: Option<String>) -> NodeFile {
        NodeFile {
            pid: std::process::id(),
            started_ms,
            born,
            ..file("me")
        }
    }

    fn now_ms() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
    }

    #[test]
    fn the_node_is_the_flag_then_the_variable_then_the_default() {
        let pick = pick_node;
        assert_eq!(
            pick(Some("f"), Some("e"), Some("d")).unwrap(),
            ("f".into(), NodeFrom::Flag)
        );
        assert_eq!(
            pick(None, Some("e"), Some("d")).unwrap(),
            ("e".into(), NodeFrom::Env)
        );
        assert_eq!(
            pick(Some(" "), Some(""), Some("d")).unwrap(),
            ("d".into(), NodeFrom::Default)
        );
        let why = pick(None, None, None).unwrap_err();
        assert!(
            why.contains("orrery node up") && why.contains("--node <id>"),
            "{why}"
        );
    }

    #[test]
    fn the_session_is_the_flag_then_the_variable() {
        assert_eq!(pick_session(Some("s1"), Some("s2")).unwrap(), "s1");
        assert_eq!(pick_session(None, Some("s2")).unwrap(), "s2");
        let why = pick_session(Some(""), None).unwrap_err();
        assert!(
            why.contains("--session <id>") && why.contains("ORRERY_SESSION"),
            "{why}"
        );
    }

    #[test]
    fn a_node_gone_or_stopped_is_refused_with_the_fix_for_where_it_was_named() {
        let known = [
            KnownNode {
                id: "up".into(),
                running: Some(file("up")),
            },
            KnownNode {
                id: "down".into(),
                running: None,
            },
        ];
        assert_eq!(
            find_node(&known, "up", NodeFrom::Env).unwrap().fingerprint,
            "up"
        );
        let stopped = find_node(&known, "down", NodeFrom::Default).unwrap_err();
        assert!(
            stopped.contains("not running") && stopped.contains("orrery node up"),
            "{stopped}"
        );
        let stale = find_node(&known, "gone", NodeFrom::Env).unwrap_err();
        assert!(
            stale.contains("ORRERY_NODE_ID=gone") && stale.contains("outlived"),
            "{stale}"
        );
        let default = find_node(&known, "gone", NodeFrom::Default).unwrap_err();
        assert!(default.contains("orrery node default <id>"), "{default}");
        let flag = find_node(&known, "gone", NodeFrom::Flag).unwrap_err();
        assert!(flag.contains("orrery node list"), "{flag}");
    }

    #[test]
    fn a_reused_pid_is_not_the_node() {
        use super::started_before;
        // This process, recorded as it starts: it is the node.
        assert!(is_node(&me(now_ms(), None)));
        // The same pid named by a record written before it started: reused.
        assert!(!is_node(&me(1_000, None)));
        assert!(started_before(100, 100_500), "same second");
        assert!(!started_before(200, 100_000), "started after the record");
    }

    #[test]
    fn a_corrected_clock_does_not_hide_the_node() {
        let mark = Os::birth_mark(std::process::id()).unwrap();
        assert!(mark.is_some(), "this process runs");
        // By the clock, the record is older than its process.
        assert!(is_node(&me(1_000, mark)));
    }

    #[test]
    fn another_mark_is_not_the_node() {
        assert!(!is_node(&me(now_ms(), Some("another".into()))));
    }

    #[test]
    fn a_record_without_a_mark_keeps_the_old_rule() {
        // As an older node writes it, and as this one does when it has no mark.
        let old = serde_json::to_string(&me(now_ms(), None)).unwrap();
        assert!(!old.contains("born"), "{old}");
        let read: NodeFile = serde_json::from_str(&old).unwrap();
        assert!(is_node(&read));
        assert!(!is_node(&NodeFile {
            started_ms: 1_000,
            ..read
        }));
    }
}
