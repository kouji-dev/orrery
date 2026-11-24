//! `node.processes` (harness decision 0160 §8): what Orrery runs on the
//! node's machine, read when asked.
//!
//! ```json
//! { "app": { "pid": 24608, "cpu": 1.3, "memory": 220200960 },
//!   "agents": [ { "terminal": "t-01", "name": "claude · shop", "pid": 17564, "cpu": 2.0,
//!                 "memory": 362807296, "children": [ { "name": "node", "pid": 18002, "cpu": 0.2, "memory": 63963136 } ] } ],
//!   "extensions": [ { "name": "lsp", "pid": 18344, "cpu": 0.3, "memory": 92274688 } ] }
//! ```
//!
//! # Limits
//!
//! - `cpu` is percent of one core since the previous call (over 100 on more
//!   than one core); the first call answers 0 for every process.
//! - Numbers are this machine's only: a remote agent is not read here.
//! - An extension is found by its program's name (`orrery-ext-*`) among the
//!   node's descendants; one started by another program name is not listed.
//! - A process that ended between two refreshes is left out, and a
//!   descendant whose parent ended is no longer found under it.
//! - A name drops `.exe` only: `python3.11` stays as it is.
//! - Each call refreshes every process on the machine: tens of milliseconds
//!   on Windows, so ask every few seconds, not every frame.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::Value;
use sysinfo::{ProcessesToUpdate, System};

/// The program prefix of an extension's process.
pub const EXT_PREFIX: &str = "orrery-ext-";

/// One process, as the tree is read.
#[derive(Clone, Debug, PartialEq)]
pub struct Proc {
    /// Its id.
    pub pid: u32,
    /// Its parent's id.
    pub parent: Option<u32>,
    /// Its program's name, `.exe` cut.
    pub name: String,
    /// Percent of one core since the last refresh.
    pub cpu: f32,
    /// Resident bytes.
    pub memory: u64,
}

/// A terminal whose process is read.
#[derive(Clone, Debug)]
pub struct TermProc {
    /// Its id (`t-01`).
    pub terminal: String,
    /// What to call it.
    pub name: String,
    /// Its process.
    pub pid: u32,
}

#[derive(Serialize)]
struct Row<'a> {
    name: &'a str,
    pid: u32,
    cpu: f32,
    memory: u64,
}

impl<'a> From<&'a Proc> for Row<'a> {
    fn from(p: &'a Proc) -> Self {
        Row {
            name: &p.name,
            pid: p.pid,
            cpu: p.cpu,
            memory: p.memory,
        }
    }
}

/// `name` without a trailing `.exe`.
#[must_use]
pub fn program_name(name: &str) -> &str {
    let n = name.len();
    if n > 4 && name.is_char_boundary(n - 4) && name[n - 4..].eq_ignore_ascii_case(".exe") {
        &name[..n - 4]
    } else {
        name
    }
}

/// The extension an `orrery-ext-<name>` program runs, if it is one.
#[must_use]
pub fn ext_name(program: &str) -> Option<&str> {
    program_name(program)
        .strip_prefix(EXT_PREFIX)
        .filter(|n| !n.is_empty())
}

/// Every descendant of `root`, at any depth, nearest first; `root` left out.
#[must_use]
pub fn descendants(procs: &[Proc], root: u32) -> Vec<&Proc> {
    let mut kids: HashMap<u32, Vec<&Proc>> = HashMap::new();
    for p in procs {
        if let Some(parent) = p.parent.filter(|&parent| parent != p.pid) {
            kids.entry(parent).or_default().push(p);
        }
    }
    let (mut out, mut seen, mut next) = (Vec::new(), HashSet::from([root]), vec![root]);
    while !next.is_empty() {
        let mut level = Vec::new();
        for pid in next {
            for &kid in kids.get(&pid).into_iter().flatten() {
                // A reused pid can make a loop: each process once.
                if seen.insert(kid.pid) {
                    out.push(kid);
                    level.push(kid.pid);
                }
            }
        }
        next = level;
    }
    out
}

/// The answer, from a list of processes: `app` (the app's process and the
/// node's, added up, each counted once), `agents` and `extensions`.
#[must_use]
pub fn answer(procs: &[Proc], app: Option<u32>, node: u32, terminals: &[TermProc]) -> Value {
    let by_pid: HashMap<u32, &Proc> = procs.iter().map(|p| (p.pid, p)).collect();
    let mut summed: Vec<u32> = app.into_iter().chain([node]).collect();
    summed.dedup();
    let (cpu, memory) = summed
        .iter()
        .filter_map(|pid| by_pid.get(pid))
        .fold((0.0_f32, 0_u64), |(c, m), p| (c + p.cpu, m + p.memory));
    let mut in_terminals = HashSet::new();
    let agents: Vec<Value> = terminals
        .iter()
        .filter_map(|t| {
            let own = by_pid.get(&t.pid)?;
            let children = descendants(procs, t.pid);
            in_terminals.insert(t.pid);
            in_terminals.extend(children.iter().map(|c| c.pid));
            Some(serde_json::json!({
                "terminal": t.terminal,
                "name": t.name,
                "pid": own.pid,
                "cpu": own.cpu,
                "memory": own.memory,
                "children": children.into_iter().map(Row::from).collect::<Vec<_>>(),
            }))
        })
        .collect();
    let extensions: Vec<Row<'_>> = descendants(procs, node)
        .into_iter()
        .filter(|p| !in_terminals.contains(&p.pid))
        .filter_map(|p| {
            Some(Row {
                name: ext_name(&p.name)?,
                ..Row::from(p)
            })
        })
        .collect();
    serde_json::json!({
        "app": { "pid": app.unwrap_or(node), "cpu": cpu, "memory": memory },
        "agents": agents,
        "extensions": extensions,
    })
}

/// The machine's processes, kept between calls so `cpu` is since the last one.
#[derive(Default)]
pub struct Sampler {
    system: Option<System>,
}

impl std::fmt::Debug for Sampler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sampler").finish_non_exhaustive()
    }
}

impl Sampler {
    /// Refresh every process and read them.
    pub fn read(&mut self) -> Vec<Proc> {
        let system = self.system.get_or_insert_with(System::new);
        system.refresh_processes(ProcessesToUpdate::All, true);
        system
            .processes()
            .values()
            .map(|p| Proc {
                pid: p.pid().as_u32(),
                parent: p.parent().map(sysinfo::Pid::as_u32),
                name: program_name(&p.name().to_string_lossy()).to_owned(),
                cpu: p.cpu_usage(),
                memory: p.memory(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent: u32, name: &str, cpu: f32, memory: u64) -> Proc {
        Proc {
            pid,
            parent: Some(parent),
            name: name.to_owned(),
            cpu,
            memory,
        }
    }

    #[test]
    fn names_lose_exe_and_extensions_their_prefix() {
        assert_eq!(program_name("node.exe"), "node");
        assert_eq!(program_name("NODE.EXE"), "NODE");
        assert_eq!(program_name("python3.11"), "python3.11");
        assert_eq!(ext_name("orrery-ext-lsp.exe"), Some("lsp"));
        assert_eq!(ext_name("orrery-ext-git"), Some("git"));
        assert_eq!(ext_name("orrery-ext-"), None);
        assert_eq!(ext_name("orrery"), None);
    }

    #[test]
    fn descendants_are_flat_at_any_depth_and_survive_a_loop() {
        let procs = [
            p(10, 1, "cmd", 0.0, 0),
            p(11, 10, "node", 0.0, 0),
            p(12, 11, "rg", 0.0, 0),
            p(20, 1, "other", 0.0, 0),
            // A loop through a reused pid.
            p(13, 12, "x", 0.0, 0),
            p(10, 13, "dup", 0.0, 0),
        ];
        let got: Vec<u32> = descendants(&procs, 10).iter().map(|p| p.pid).collect();
        assert_eq!(got, [11, 12, 13]);
        assert!(descendants(&procs, 99).is_empty());
    }

    #[test]
    fn the_answer_sums_the_app_and_sorts_agents_from_extensions() {
        let procs = [
            p(1, 0, "orrery", 1.0, 100),
            p(2, 0, "orrery", 0.5, 50),
            p(3, 2, "cmd", 2.0, 300),
            p(4, 3, "node", 0.2, 60),
            p(5, 4, "orrery-ext-inside", 0.1, 10),
            p(6, 2, "orrery-ext-lsp", 0.3, 90),
            p(7, 2, "conhost", 0.0, 5),
        ];
        let terms = [
            TermProc {
                terminal: "t-01".into(),
                name: "claude · shop".into(),
                pid: 3,
            },
            TermProc {
                terminal: "t-02".into(),
                name: "gone".into(),
                pid: 99,
            },
        ];
        let v = answer(&procs, Some(1), 2, &terms);
        assert_eq!(v["app"]["pid"], 1);
        assert_eq!(v["app"]["memory"], 150);
        assert!((v["app"]["cpu"].as_f64().unwrap() - 1.5).abs() < 1e-6);
        assert_eq!(
            v["agents"].as_array().unwrap().len(),
            1,
            "an ended one is left out"
        );
        let agent = &v["agents"][0];
        assert_eq!(agent["terminal"], "t-01");
        assert_eq!(agent["memory"], 300);
        let kids: Vec<&str> = agent["children"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap())
            .collect();
        assert_eq!(kids, ["node", "orrery-ext-inside"]);
        let exts = v["extensions"].as_array().unwrap();
        assert_eq!(exts.len(), 1, "inside a terminal is the agent's: {v}");
        assert_eq!(exts[0]["name"], "lsp");
        assert_eq!(exts[0]["pid"], 6);

        let alone = answer(&procs, None, 2, &[]);
        assert_eq!(alone["app"]["pid"], 2);
        assert_eq!(alone["app"]["memory"], 50);
        let same = answer(&procs, Some(2), 2, &[]);
        assert_eq!(same["app"]["memory"], 50, "the node counted once");
    }
}
