//! `extensions/status` (decision 0066 §9): every extension a kernel knows,
//! from each host's supervisor, and the kernel's own process.
//!
//! One answer for every asker: `orrery ext list|ps` through a node's
//! `POST /control`, and a client through `extensions/status` on its channel.

use std::collections::HashMap;
use std::sync::Arc;

use orrery_host::ExtStatus;
use orrery_host::table::ExtensionTable;
use orrery_proto::ExtId;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

/// Each installed extension's runtime, by id, whether it loaded or not.
pub(crate) type Runtimes = Arc<RwLock<HashMap<ExtId, String>>>;

/// What one session's rows are read from: its extension table, and the
/// runtimes the table's ledger does not keep.
#[derive(Clone)]
pub(crate) struct Source {
    table: Arc<ExtensionTable>,
    runtimes: Runtimes,
}

impl Source {
    pub(crate) fn new(table: Arc<ExtensionTable>, runtimes: Runtimes) -> Self {
        Self { table, runtimes }
    }

    /// The table's rows, each not-loaded one given the runtime its manifest
    /// named.
    pub(crate) fn rows(&self) -> Vec<ExtStatus> {
        let runtimes = self.runtimes.read();
        let mut rows = self.table.status();
        for row in &mut rows {
            if row.runtime.is_empty()
                && let Some(runtime) = runtimes.get(&row.id)
            {
                row.runtime.clone_from(runtime);
            }
        }
        rows
    }
}

/// The answer to `extensions/status`. The field names are the wire's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExtensionsStatus {
    /// Every extension: loaded, linked, or known and not loaded.
    pub extensions: Vec<ExtStatus>,
    /// The kernel's own process, which linked extensions share.
    pub kernel: KernelProcess,
}

/// The kernel's process, as `orrery ext ps` shows it first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KernelProcess {
    /// Its pid.
    pub pid: u32,
    /// Always `kernel`.
    pub runtime: String,
    /// Private memory, bytes.
    pub memory_bytes: Option<u64>,
    /// CPU since the last ask, percent of one core.
    pub cpu_percent: Option<f32>,
    /// How long it has run, seconds.
    pub uptime_secs: Option<u64>,
    /// Left empty: a listing groups the extensions that share its pid.
    #[serde(default)]
    pub extensions: Vec<String>,
}

/// The kernel's process now.
#[must_use]
pub fn kernel() -> KernelProcess {
    let pid = std::process::id();
    #[cfg(feature = "rpc-extensions")]
    let stats = orrery_host_rpc::stats::sample(&[pid]).get(&pid).copied();
    #[cfg(not(feature = "rpc-extensions"))]
    let stats: Option<Sampled> = None;
    KernelProcess {
        pid,
        runtime: "kernel".to_owned(),
        memory_bytes: stats.map(|s| s.memory_bytes),
        cpu_percent: stats.and_then(|s| s.cpu_percent),
        uptime_secs: stats.map(|s| s.uptime_secs),
        extensions: Vec::new(),
    }
}

/// Stands in for the sampler's figures in a build without it.
#[cfg(not(feature = "rpc-extensions"))]
#[derive(Clone, Copy)]
struct Sampled {
    memory_bytes: u64,
    cpu_percent: Option<f32>,
    uptime_secs: u64,
}

/// One answer over several sessions' rows (a node holds many): a row two
/// sessions both report (a linked extension, in the one kernel) is listed once.
#[must_use]
pub fn aggregate(sessions: impl IntoIterator<Item = Vec<ExtStatus>>) -> ExtensionsStatus {
    let mut extensions: Vec<ExtStatus> = Vec::new();
    for row in sessions.into_iter().flatten() {
        if !extensions
            .iter()
            .any(|r| r.id == row.id && r.pid == row.pid && r.state == row.state)
        {
            extensions.push(row);
        }
    }
    ExtensionsStatus {
        extensions,
        kernel: kernel(),
    }
}

#[cfg(test)]
mod tests {
    use orrery_proto::{LoadOutcome, SkipReason};

    use super::*;

    fn id(s: &str) -> ExtId {
        s.parse().expect("a valid id")
    }

    #[test]
    fn the_answer_has_the_kernel_and_what_did_not_load() {
        let table = ExtensionTable::new();
        table.ledger().record(LoadOutcome::Skipped {
            ext: id("lsp"),
            reason: SkipReason::Unsupported,
        });
        let runtimes: Runtimes = Arc::default();
        runtimes.write().insert(id("lsp"), "python".to_owned());
        let source = Source::new(table, runtimes);

        let linked = ExtStatus {
            pid: Some(std::process::id()),
            ..ExtStatus::new(id("builtin"), "native", "linked")
        };
        // Two sessions of one node: the linked row once, the skipped row once.
        let answer = aggregate([
            [source.rows(), vec![linked.clone()]].concat(),
            [source.rows(), vec![linked]].concat(),
        ]);

        assert_eq!(answer.kernel.pid, std::process::id());
        assert_eq!(answer.kernel.runtime, "kernel");
        let skipped: Vec<_> = answer
            .extensions
            .iter()
            .filter(|r| r.id == id("lsp"))
            .collect();
        assert_eq!(skipped.len(), 1, "{answer:?}");
        assert_eq!(skipped[0].state, "skipped");
        assert_eq!(
            skipped[0].runtime, "python",
            "the runtime the manifest named"
        );
        assert_eq!(skipped[0].pid, None);
        assert_eq!(
            answer
                .extensions
                .iter()
                .filter(|r| r.state == "linked")
                .count(),
            1
        );
    }

    #[test]
    fn the_answer_reads_as_the_cli_expects() {
        let answer = aggregate([vec![ExtStatus::new(id("git"), "node", "running")]]);
        let wire = serde_json::to_value(&answer).expect("serialisable");
        assert_eq!(wire["extensions"][0]["id"], "git");
        assert_eq!(wire["extensions"][0]["state"], "running");
        assert_eq!(wire["kernel"]["runtime"], "kernel");
        assert!(wire["kernel"]["pid"].is_u64());
    }
}
