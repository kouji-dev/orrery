//! What a terminal's program started: found among the machine's processes, ended with it, or named when it stays.
//!
//! **Living parents end, the marker only names.** A Stop ends the program and what is under it by parents that still
//! run, which is what `node.processes` shows. A process whose parent is gone detached itself: the marker in its
//! environment ([`super::TERMINAL_RUN_ENV`]) says which run it comes from, and it is named, never ended, until the
//! person asks for that ([`Trees::end_left`]). The marker is inherited by everything a session ever started, a build
//! server another session uses included, and any program can change it.
//!
//! Never ended and never named: this node, the programs of its other terminals, and any `orrery node …` with what is
//! under it, which holds sessions of its own.
//!
//! Nothing here runs between two stops: no timer, no handle kept, no list kept.
//!
//! # Limits
//!
//! - Not found once its launcher is gone: a program started with an emptied environment, or that empties its own.
//! - Not seen at all: what runs in WSL, a container, a service or a scheduled task.
//! - Windows: a program run as another account does not say when it started, so it is neither ended nor named.
//! - Linux and macOS do not say which program has a window: one under the terminal's program ends with it.
//! - The marker says who started a program first: a helper that later sessions share is named by that one only.

use std::collections::{HashSet, VecDeque};
use std::ffi::OsStr;
use std::io;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use orrery_platform::{Os, Processes as _};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use super::pty::TERMINAL_RUN_ENV;
use crate::processes::program_name;

/// How long a program asked to end, or to close its window, has to do it.
const ASKED: Duration = Duration::from_secs(2);
/// How long one ended without asking has to be gone.
const ENDED: Duration = Duration::from_secs(1);
/// How often a process that is ending is looked at.
const LOOK_AGAIN: Duration = Duration::from_millis(50);
/// The closes whose left programs are kept for [`Trees::end_left`].
const CLOSES_KEPT: usize = 32;

/// Why a program still runs.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// It detached from the terminal's program.
    Running,
    /// It has a window of its own.
    Window,
    /// The system does not let this node end it.
    Refused,
    /// It was ended, and it is still there.
    Stayed,
}

/// A program a terminal's run started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub pid: u32,
    /// With the pid, what names it: a pid is used again. `None`: the system does not say, and it is never ended.
    pub(super) started: Option<u64>,
    pub name: String,
    pub why: Why,
}

impl Found {
    fn runs(&self) -> bool {
        match Os::born(self.pid) {
            Ok(born) => born.is_some_and(|b| self.started.is_none_or(|s| s == b.started)),
            Err(_) => true,
        }
    }
}

/// A process, as one look saw it.
#[derive(Clone, Debug, Default)]
struct Seen {
    pid: u32,
    parent: Option<u32>,
    /// `None`: the system does not say (another account's process on macOS).
    started: Option<u64>,
    name: String,
    /// Its marker, read only when its parent is gone.
    run: Option<String>,
    /// It is an `orrery node …`.
    node: bool,
    window: bool,
}

impl Seen {
    fn found(&self, why: Why) -> Found {
        Found {
            pid: self.pid,
            started: self.started,
            name: self.name.clone(),
            why,
        }
    }
}

/// Every process of the machine, once.
struct Look {
    began: Instant,
    all: Vec<Seen>,
}

impl Look {
    /// `None` when the processes or the windows cannot be read.
    fn take() -> Option<Self> {
        let began = Instant::now();
        let mut system = System::new();
        let bare = ProcessRefreshKind::nothing().without_tasks();
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, bare);
        let windows: HashSet<u32> = Os::windows().ok()?.into_iter().collect();
        let mut all: Vec<Seen> = system
            .processes()
            .values()
            .filter_map(|p| {
                let pid = p.pid().as_u32();
                let (parent, started) = match Os::born(pid) {
                    Ok(born) => {
                        let born = born?;
                        (Some(born.parent), Some(born.started))
                    }
                    // Its parent is really its parent, so it can be named.
                    Err(_) if Os::ORPHANS_ARE_ADOPTED => (p.parent().map(Pid::as_u32), None),
                    Err(_) => return None,
                };
                Some(Seen {
                    pid,
                    parent,
                    started,
                    name: program_name(&p.name().to_string_lossy()).to_owned(),
                    window: windows.contains(&pid),
                    ..Seen::default()
                })
            })
            .collect();
        let me = std::process::id();
        if !all.iter().any(|p| p.pid == me) {
            return None;
        }
        let adopters = if Os::ORPHANS_ARE_ADOPTED {
            line_of(&all, me)
        } else {
            HashSet::new()
        };
        let pids = |all: &[Seen], want: &dyn Fn(&Seen) -> bool| -> Vec<Pid> {
            all.iter()
                .filter(|p| want(p))
                .map(|p| Pid::from_u32(p.pid))
                .collect()
        };
        let orphans = pids(&all, &|p| is_orphan(&all, p, &adopters));
        let orrerys = pids(&all, &|p| is_orrery(&p.name));
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&orphans),
            false,
            bare.with_environ(UpdateKind::Always),
        );
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&orrerys),
            false,
            bare.with_cmd(UpdateKind::Always),
        );
        for p in &mut all {
            let Some(read) = system.process(Pid::from_u32(p.pid)) else {
                continue;
            };
            p.run = read.environ().iter().find_map(|v| marker(v));
            p.node = is_orrery(&p.name) && is_node(read.cmd());
        }
        Some(Self { began, all })
    }

    /// `seeds` and what is under them by living parents, nearest first: what may be ended, and what may not with why.
    /// `root`: the terminal's own program, ended whatever it is, as it always was.
    fn under(
        &self,
        seeds: impl Fn(&Seen) -> bool,
        root: Option<u32>,
        apart: &[u32],
    ) -> (Vec<Found>, Vec<Found>) {
        let (mut end, mut aside) = (Vec::new(), Vec::new());
        let mut next: VecDeque<&Seen> = self.all.iter().filter(|p| seeds(p)).collect();
        let mut met: HashSet<u32> = next.iter().map(|p| p.pid).collect();
        while let Some(p) = next.pop_front() {
            if root != Some(p.pid) {
                if apart.contains(&p.pid) || p.node || is_console(&p.name) {
                    continue;
                }
                if p.window {
                    aside.push(p.found(Why::Window));
                    continue;
                }
            }
            let Some(started) = p.started else {
                aside.push(p.found(Why::Refused));
                continue;
            };
            end.push(p.found(Why::Running));
            if p.node {
                continue;
            }
            // Windows keeps the pid of a parent that ended on its child: one older than the process that has the pid
            // now is not its child.
            next.extend(self.all.iter().filter(|kid| {
                kid.parent == Some(p.pid)
                    && kid.started.is_none_or(|k| k >= started)
                    && met.insert(kid.pid)
            }));
        }
        (end, aside)
    }
}

/// The marker's value, when `var` is that variable.
fn marker(var: &OsStr) -> Option<String> {
    let var = var.to_string_lossy();
    let (name, value) = var.split_once('=')?;
    (name == TERMINAL_RUN_ENV).then(|| value.to_owned())
}

fn is_orrery(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with("orrery")
}

/// Whether an Orrery program's command is `node`. One that cannot be read is taken for one: a node ended by mistake
/// ends all its sessions.
fn is_node(cmd: &[std::ffi::OsString]) -> bool {
    cmd.is_empty() || cmd.iter().skip(1).any(|arg| arg == "node")
}

/// Windows' console host, a child of the first program of its console: it goes with the last one, which may be a
/// program that detached and must go on.
fn is_console(name: &str) -> bool {
    name.eq_ignore_ascii_case("conhost") || name.eq_ignore_ascii_case("OpenConsole")
}

/// `pid` and its parents: on Unix a process whose parent ended is given to one of them.
fn line_of(all: &[Seen], pid: u32) -> HashSet<u32> {
    let (mut line, mut at) = (HashSet::new(), Some(pid));
    while let Some(pid) = at.filter(|p| *p != 0 && line.insert(*p)) {
        at = all.iter().find(|p| p.pid == pid).and_then(|p| p.parent);
    }
    line.insert(1);
    line
}

fn is_orphan(all: &[Seen], p: &Seen, adopters: &HashSet<u32>) -> bool {
    let Some(parent) = p.parent.and_then(|id| all.iter().find(|q| q.pid == id)) else {
        return true;
    };
    adopters.contains(&parent.pid) || parent.started > p.started
}

/// What a closed terminal left, for [`Trees::end_left`].
struct Closed {
    terminal: String,
    run: String,
    left: Mutex<Vec<Found>>,
}

type May = Arc<dyn Fn(u32) -> bool + Send + Sync>;

/// Ends what terminals started.
#[derive(Default)]
pub struct Trees {
    /// The last look, while a stop still reads it.
    look: Mutex<Weak<Look>>,
    closed: Mutex<VecDeque<Arc<Closed>>>,
    /// The processes a test lets it end.
    may: Option<May>,
}

impl Trees {
    pub fn ending_only(may: impl Fn(u32) -> bool + Send + Sync + 'static) -> Self {
        Self {
            may: Some(Arc::new(may)),
            ..Self::default()
        }
    }

    /// A look that began after this call: stops of one moment wait for each other here, and share it.
    fn look(&self) -> Option<Arc<Look>> {
        let asked = Instant::now();
        let mut last = self.look.lock().expect("processes");
        if let Some(look) = last.upgrade().filter(|l| l.began > asked) {
            return Some(look);
        }
        let look = Arc::new(Look::take()?);
        *last = Arc::downgrade(&look);
        Some(look)
    }

    /// End `root` (the terminal's program, while it runs) with `kill`, then what is under it. Answers what still runs
    /// of everything `run` started; `None` when the processes cannot be read, and `kill` alone was done.
    pub fn stop(
        &self,
        terminal: &str,
        run: &str,
        root: Option<(u32, u64)>,
        apart: &[u32],
        kill: impl FnOnce(),
    ) -> Option<Vec<Found>> {
        // Looked at first: the chain of parents breaks as its programs end.
        let look = self.look();
        kill();
        let look = look?;
        let is_root =
            |p: &Seen| root.is_some_and(|(pid, at)| p.pid == pid && p.started == Some(at));
        let pid = root.map(|(pid, _)| pid);
        let (end, mut left) = look.under(is_root, pid, apart);
        let mut after = None;
        if !end.is_empty() {
            left.extend(self.end(end, pid));
            after = self.look();
        }
        name_marked(&mut left, after.as_deref(), &look, run, apart);
        if !left.is_empty() {
            let mut closed = self.closed.lock().expect("closed terminals");
            if closed.len() == CLOSES_KEPT {
                closed.pop_front();
            }
            closed.push_back(Arc::new(Closed {
                terminal: terminal.to_owned(),
                run: run.to_owned(),
                left: Mutex::new(left.clone()),
            }));
        }
        Some(left)
    }

    /// End what [`Self::stop`] named for `terminal`, each looked at again by pid and start, with what is under it; ask
    /// the ones with a window to close it. Answers what still runs; `None`: nothing is kept for that terminal.
    pub fn end_left(&self, terminal: &str, apart: &[u32]) -> Option<Vec<Found>> {
        let closed = self
            .closed
            .lock()
            .expect("closed terminals")
            .iter()
            .find(|c| c.terminal == terminal)
            .cloned()?;
        // Held until it is over: a second press waits, and answers what is left then.
        let mut left = closed.left.lock().expect("left programs");
        if let Some(look) = self.look() {
            let named = |p: &Seen| {
                left.iter()
                    .any(|l| l.pid == p.pid && l.started == p.started)
            };
            let (mut end, aside) = look.under(named, None, apart);
            end.extend(aside);
            *left = self.end(end, None);
            name_marked(&mut left, self.look().as_deref(), &look, &closed.run, apart);
        } else {
            left.retain(Found::runs);
        }
        Some(left.clone())
    }

    fn may(&self, pid: u32) -> io::Result<()> {
        if self.may.as_ref().is_some_and(|may| !may(pid)) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }

    /// Ask each to end (a window, to close), wait, then end what did not, and wait again. Answers what is still there.
    /// `asked`: the one already asked.
    fn end(&self, mut found: Vec<Found>, asked: Option<u32>) -> Vec<Found> {
        for (now, wait) in [(false, ASKED), (true, ENDED)] {
            for p in &mut found {
                let done = match (p.started, p.why) {
                    (Some(at), Why::Window) if !now => {
                        self.may(p.pid).and_then(|()| Os::ask_close(p.pid, at))
                    }
                    (Some(at), Why::Running) if now || asked != Some(p.pid) => self
                        .may(p.pid)
                        .and_then(|()| Os::end_process(p.pid, at, now)),
                    _ => Ok(()),
                };
                if p.why == Why::Running
                    && done.is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied)
                {
                    p.why = Why::Refused;
                }
            }
            let until = Instant::now() + wait;
            loop {
                found.retain(Found::runs);
                let waits = |p: &Found| match p.why {
                    Why::Refused => false,
                    Why::Window => !now,
                    _ => true,
                };
                if !found.iter().any(waits) || Instant::now() >= until {
                    break;
                }
                std::thread::sleep(LOOK_AGAIN);
            }
        }
        for p in &mut found {
            if p.why == Why::Running {
                p.why = Why::Stayed;
            }
        }
        found
    }
}

/// Add to `left` what carries the marker `run`, and drop from it what has ended since. Seen in the look `after` the
/// ends, or in the `first` one when there is none: what detached is named either way.
fn name_marked(
    left: &mut Vec<Found>,
    after: Option<&Look>,
    first: &Look,
    run: &str,
    apart: &[u32],
) {
    let look = after.unwrap_or(first);
    let (running, aside) = look.under(|p| p.run.as_deref() == Some(run), None, apart);
    for p in running.into_iter().chain(aside) {
        if !left
            .iter()
            .any(|l| l.pid == p.pid && l.started == p.started)
        {
            left.push(p);
        }
    }
    left.retain(Found::runs);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent: u32, started: u64, name: &str) -> Seen {
        Seen {
            pid,
            parent: Some(parent),
            started: Some(started),
            name: name.to_owned(),
            ..Seen::default()
        }
    }

    fn look(all: Vec<Seen>) -> Look {
        Look {
            began: Instant::now(),
            all,
        }
    }

    fn pids(found: &[Found]) -> Vec<u32> {
        found.iter().map(|f| f.pid).collect()
    }

    /// What a Stop of the program 10 that started at 100 ends, and what it sets aside.
    fn stop(all: Vec<Seen>, apart: &[u32]) -> (Vec<u32>, Vec<u32>) {
        let root = |p: &Seen| p.pid == 10 && p.started == Some(100);
        let (end, aside) = look(all).under(root, Some(10), apart);
        (pids(&end), pids(&aside))
    }

    #[test]
    fn a_dead_parents_reused_pid_brings_nobody_in() {
        // 20 is older than 11, which has the pid its parent had. 12 started in the same tick as its parent.
        let all = vec![
            p(10, 1, 100, "cmd"),
            p(11, 10, 200, "node"),
            p(12, 11, 200, "esbuild"),
            p(20, 11, 150, "chrome"),
            p(21, 20, 300, "chrome"),
        ];
        assert_eq!(stop(all, &[]), (vec![10, 11, 12], vec![]));
    }

    #[test]
    fn an_exited_programs_pid_is_not_a_seed() {
        // The program's pid, and another start: somebody else's.
        assert_eq!(
            stop(vec![p(10, 1, 900, "code"), p(11, 10, 901, "node")], &[]),
            (vec![], vec![])
        );
    }

    #[test]
    fn this_node_and_another_terminals_programs_are_left_alone() {
        let all = vec![
            p(10, 1, 100, "sh"),
            p(11, 10, 101, "this-node"),
            p(12, 11, 102, "under-it"),
            p(13, 10, 103, "other-terminal"),
            p(14, 13, 104, "its-server"),
            p(15, 10, 105, "node"),
        ];
        assert_eq!(stop(all, &[11, 13]), (vec![10, 15], vec![]));
    }

    #[test]
    fn an_orrery_node_is_neither_ended_nor_named_nor_what_is_under_it() {
        let nested = |mut node: Seen| {
            node.node = true;
            vec![p(10, 1, 100, "sh"), node, p(12, 11, 102, "claude")]
        };
        assert_eq!(
            stop(nested(p(11, 10, 101, "orrery")), &[]),
            (vec![10], vec![])
        );
        // Detached, by a version that left the marker on it.
        let mut node = p(11, 1, 101, "orrery");
        node.run = Some("r".into());
        let (end, aside) = look(nested(node)).under(|p| p.run.as_deref() == Some("r"), None, &[]);
        assert!(end.is_empty() && aside.is_empty());
        let cmd = |args: &[&str]| args.iter().map(Into::into).collect::<Vec<_>>();
        assert!(is_node(&cmd(&[
            "orrery",
            "--workspace",
            "/p",
            "node",
            "run"
        ])));
        assert!(is_node(&[]), "not readable: not ended");
        assert!(!is_node(&cmd(&["orrery", "run", "-p", "hi"])));
        assert!(is_orrery("Orrery") && !is_orrery("node"));
    }

    #[test]
    fn a_session_whose_program_is_a_node_ends_that_program_alone() {
        let mut node = p(10, 1, 100, "orrery");
        node.node = true;
        assert_eq!(
            stop(vec![node, p(11, 10, 101, "claude")], &[]),
            (vec![10], vec![])
        );
    }

    #[test]
    fn a_window_and_what_is_under_it_are_set_aside() {
        let mut code = p(12, 11, 102, "Code");
        code.window = true;
        let all = vec![
            p(10, 1, 100, "cmd"),
            p(11, 10, 101, "node"),
            code,
            p(13, 12, 103, "Code"),
        ];
        assert_eq!(stop(all, &[]), (vec![10, 11], vec![12]));
        // The terminal's own program ends as it always did, window or not.
        let mut root = p(10, 1, 100, "notepad");
        root.window = true;
        assert_eq!(stop(vec![root], &[]), (vec![10], vec![]));
    }

    #[test]
    fn a_console_host_and_a_process_with_no_start_are_not_ended() {
        let mut sudo = p(12, 10, 0, "sudo");
        sudo.started = None;
        let all = vec![p(10, 1, 100, "sh"), p(11, 10, 101, "conhost"), sudo];
        let (end, aside) = look(all).under(|p| p.pid == 10, Some(10), &[]);
        assert_eq!(pids(&end), [10]);
        assert_eq!((aside[0].pid, aside[0].why), (12, Why::Refused));
    }

    #[test]
    fn what_detached_is_known_by_its_marker_and_a_stop_does_not_end_it() {
        let mut server = p(20, 19, 110, "node");
        server.run = Some("t-01.7.1".into());
        let mut other = p(30, 29, 111, "node");
        other.run = Some("t-02.7.1".into());
        let all = vec![
            p(10, 1, 100, "sh"),
            server,
            p(21, 20, 112, "esbuild"),
            other,
        ];
        assert_eq!(stop(all.clone(), &[]), (vec![10], vec![]));
        let (named, _) = look(all).under(|p| p.run.as_deref() == Some("t-01.7.1"), None, &[]);
        assert_eq!(pids(&named), [20, 21]);
    }

    #[test]
    fn an_orphan_is_one_whose_parent_is_gone_newer_or_adopted_it() {
        let all = [
            p(1, 0, 1, "init"),
            p(5, 1, 5, "systemd"),
            p(6, 5, 6, "orrery"),
            p(10, 6, 100, "sh"),
            p(11, 10, 101, "node"),
            p(12, 5, 102, "server"),
            p(13, 99, 103, "server"),
            p(14, 11, 50, "chrome"),
        ];
        let orphans = |adopters: &HashSet<u32>| -> Vec<u32> {
            all.iter()
                .filter(|p| is_orphan(&all, p, adopters))
                .map(|p| p.pid)
                .collect()
        };
        assert_eq!(orphans(&HashSet::new()), [1, 13, 14], "Windows");
        let line = line_of(&all, 6);
        assert_eq!(line, HashSet::from([1, 5, 6]));
        assert_eq!(orphans(&line), [1, 5, 6, 10, 12, 13, 14], "Unix");
    }

    #[test]
    fn the_marker_is_read_from_its_own_variable_only() {
        assert_eq!(
            marker(OsStr::new("ORRERY_TERMINAL_RUN=t-01.7.1")).as_deref(),
            Some("t-01.7.1")
        );
        assert_eq!(marker(OsStr::new("ORRERY_TERMINAL=t-01")), None);
        assert_eq!(marker(OsStr::new("X=ORRERY_TERMINAL_RUN=1")), None);
    }

    #[test]
    fn with_no_second_look_the_first_one_names_what_detached() {
        // This test's own process stands for the server: it runs, and nothing here ends it.
        let me = std::process::id();
        let mut server = p(me, 19, 0, "node");
        server.started = Os::born(me).unwrap().map(|b| b.started);
        server.run = Some("r".into());
        let mut left = Vec::new();
        name_marked(&mut left, None, &look(vec![server]), "r", &[]);
        assert_eq!(pids(&left), [me]);
    }

    /// The real machine, read only: this test's own process is there with its real start.
    #[test]
    fn a_look_finds_this_process() {
        let look = Look::take().expect("the processes are read");
        let me = std::process::id();
        let own = look.all.iter().find(|p| p.pid == me).expect("this process");
        assert_eq!(own.started, Os::born(me).unwrap().map(|b| b.started));
    }
}
