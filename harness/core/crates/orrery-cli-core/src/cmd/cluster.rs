//! What the command tree needs of the node and Cloud commands, which live in
//! `orrery-node` and depend on this crate: their plain items, and the calls
//! into them the binary hands over once, at start ([`set`]).

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use orrery_transport::node::{NodeSession, RepoInfo};
use serde::{Deserialize, Serialize};

use crate::args::Cli;
use crate::exit::{Exit, fail};
use crate::session::{Session, Setup};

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

/// Whether `f`'s process is still that node: alive, and started before the
/// record was written. Windows hands a dead node's pid to the next process
/// (found 2026-10-20: `msrdc.exe` held it, and `node up` said "already
/// running" and started nothing), which always started after.
#[must_use]
pub fn is_node(f: &NodeFile) -> bool {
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

#[cfg(test)]
mod tests {
    #[test]
    fn a_reused_pid_is_not_the_node() {
        use super::{NodeFile, is_node, started_before};
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        // This process, recorded as it starts: it is the node.
        let me = NodeFile {
            pid: std::process::id(),
            pipe: String::new(),
            http: String::new(),
            fingerprint: String::new(),
            started_ms: now_ms,
            version: String::new(),
            workspace: String::new(),
        };
        assert!(is_node(&me));
        // The same pid named by a record written before it started: reused.
        assert!(!is_node(&NodeFile {
            started_ms: 1_000,
            ..me
        }));
        assert!(started_before(100, 100_500), "same second");
        assert!(!started_before(200, 100_000), "started after the record");
    }
}
