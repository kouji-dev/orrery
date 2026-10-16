//! What a container node enforces and notices by itself (platform decision
//! 0009, `docs/limits.md` §2–§4): admission against `node.max_sessions`,
//! removal of long-hibernated sessions (`node.retain_days`), and the
//! diagnosis rules — every one a counter or a timer, never a model.
//!
//! Everything here is pure: the node ([`super::node_sessions`]) reads Docker,
//! git and the frames, hands the numbers in, and does what comes back. Each
//! [`Diagnosis`] is one line in the session (the `orrery.session.setup`
//! event, phase `diagnosis`, which every client folds), one line in the
//! session's log, and — when the person is needed — the "needs you" push.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A day, in seconds.
pub const DAY: i64 = 24 * 60 * 60;

/// How long before removal a hibernated session's person is told.
pub const WARN_BEFORE: i64 = 2 * DAY;

/// A crash loop: this many unplanned `serve` exits …
pub const CRASHES: usize = 2;
/// … within this long.
pub const CRASH_WINDOW: Duration = Duration::from_secs(5 * 60);

/// Failed runs in a row (429 / 5xx after the provider's own retries) that
/// fail the session.
pub const RUN_FAILURES: u32 = 3;

/// Consent prompts expired unanswered in one session that hibernate it.
pub const CONSENT_EXPIRIES: u32 = 3;

/// The disk share is measured this often (`ORRERY_NODE_DISK_SECS`).
pub const DISK_EVERY: Duration = Duration::from_secs(5 * 60);

const GIB: f64 = (1u64 << 30) as f64;

#[allow(clippy::cast_precision_loss)]
fn gib(bytes: u64) -> String {
    format!("{:.2} GiB", bytes as f64 / GIB)
}

// ------------------------------------------------------------- admission

/// Whether one more container session may start (or resume): `running` is
/// how many are setting up or ready now. `disk` is the instance's free
/// space, in percent, when it was measured.
///
/// # Errors
///
/// The refusal, naming the key, the count and the fix.
pub fn admit(running: usize, max_sessions: u32, disk_free: Option<u8>) -> Result<(), String> {
    if let Some(free) = disk_free.filter(|f| *f < 10) {
        return Err(format!(
            "instance disk full: {free}% free (no new session below 10%)\n  fix: end sessions you no longer need, or push their work so the node can remove them"
        ));
    }
    let max = usize::try_from(max_sessions).unwrap_or(usize::MAX);
    if running >= max {
        return Err(format!(
            "`node.max_sessions = {max_sessions}`: {running} session{} already running on this machine\n  fix: wait for one to go idle (it hibernates after `node.idle_minutes`), end one, or raise `node.max_sessions` (each session then gets less memory)",
            if running == 1 { " is" } else { "s are" }
        ));
    }
    Ok(())
}

/// Whether a session asking `asked` bytes fits beside `running` (the sum of
/// the running sessions' memory limits) in `room` (`RAM − reserve`).
#[must_use]
pub fn fits(running: u64, asked: u64, room: u64) -> bool {
    running.saturating_add(asked) <= room
}

/// The line a session waiting for memory shows (decision 0009 §2: nothing
/// is killed to make room).
#[must_use]
pub fn waiting_for_room(running_sessions: usize, asked: u64, free: u64) -> Diagnosis {
    Diagnosis {
        cause: "waiting",
        level: "warn",
        text: format!(
            "waiting for room: {running_sessions} session{} running, this repo asks {} and {} is free — it starts when one hibernates or ends (`[resources] memory`, `node.max_sessions`)",
            if running_sessions == 1 { "" } else { "s" },
            gib(asked),
            gib(free)
        ),
        key: Some("[resources] memory"),
        notify: false,
        action: Action::None,
    }
}

// -------------------------------------------------------------- creating

/// The sessions the node is creating and not yet holding, so a client that
/// attaches early is told what is happening (the relay link's `pending`).
#[derive(Default)]
pub struct Starting {
    table: Mutex<HashMap<String, (String, Instant)>>,
}

/// The node's [`Starting`].
#[must_use]
pub fn starting() -> &'static Starting {
    static STARTING: std::sync::OnceLock<Starting> = std::sync::OnceLock::new();
    STARTING.get_or_init(Starting::default)
}

/// How long a failed start is remembered for a late attach.
const FAILED_KEPT: Duration = Duration::from_secs(10 * 60);

impl Starting {
    /// The node began to create `id`.
    pub fn begin(&self, id: &str, state: &str) {
        self.table
            .lock()
            .expect("starting")
            .insert(id.to_owned(), (state.to_owned(), Instant::now()));
    }

    /// It is in the table now.
    pub fn done(&self, id: &str) {
        self.table.lock().expect("starting").remove(id);
    }

    /// It could not be made.
    pub fn fail(&self, id: &str, why: &str) {
        self.begin(id, &format!("failed: {why}"));
    }

    /// What the node is doing about `id` (`failed: …` once it gave up).
    #[must_use]
    pub fn state(&self, id: &str) -> Option<String> {
        let mut table = self.table.lock().expect("starting");
        table.retain(|_, (s, at)| !s.starts_with("failed: ") || at.elapsed() < FAILED_KEPT);
        table.get(id).map(|(s, _)| s.clone())
    }
}

// -------------------------------------------------------------- retention

/// What the sweep does with a hibernated session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sweep {
    /// Nothing yet.
    Keep,
    /// Tell the person once: removed in [`WARN_BEFORE`].
    Warn,
    /// Remove it: old enough, and nothing unpushed.
    Remove,
    /// Old enough, but it holds work that is not pushed: flag it, keep it.
    Flag(String),
}

/// The sweep's rule (decision 0009 §3): a session hibernated `age` seconds
/// with `unpushed` work (None: none).
#[must_use]
pub fn sweep(age: i64, retain_days: u64, unpushed: Option<&str>) -> Sweep {
    let limit = i64::try_from(retain_days)
        .unwrap_or(i64::MAX / DAY)
        .saturating_mul(DAY);
    if age >= limit {
        return match unpushed {
            None => Sweep::Remove,
            Some(what) => Sweep::Flag(what.to_owned()),
        };
    }
    if unpushed.is_none() && age >= limit - WARN_BEFORE {
        return Sweep::Warn;
    }
    Sweep::Keep
}

/// The line a flagged session shows.
#[must_use]
pub fn flagged(what: &str, days: i64, retain_days: u64) -> Diagnosis {
    Diagnosis {
        cause: "unpushed",
        level: "warn",
        text: format!(
            "unpushed work, {days} days hibernated ({what}) — push it or end the session; it is not removed while it holds work (`node.retain_days = {retain_days}`)"
        ),
        key: Some("node.retain_days"),
        notify: true,
        action: Action::None,
    }
}

/// The line a session about to be removed shows.
#[must_use]
pub fn removal_soon(retain_days: u64) -> Diagnosis {
    Diagnosis {
        cause: "retention",
        level: "warn",
        text: format!(
            "hibernated for {} days: removed in 2 days unless it gets a message (`node.retain_days = {retain_days}`)",
            retain_days.saturating_sub(2)
        ),
        key: Some("node.retain_days"),
        notify: true,
        action: Action::None,
    }
}

/// What in `workspace` is not pushed: uncommitted changes, or commits no
/// remote has. `None` when everything is pushed (or it is not a git
/// repository: nothing of git's to lose). When git cannot read the state
/// (security review L9: a root node reading a workspace owned by uid 1000),
/// the answer is "unknown", which counts as work: a session whose state could
/// not be read is never removed.
#[must_use]
pub fn unpushed(workspace: &Path) -> Option<String> {
    read_unpushed(workspace, false)
}

/// `-c safe.directory=<this>`: the workspace's real path, as git compares it
/// (forward slashes, no `\\?\` prefix on Windows). Exact, never `*`.
#[must_use]
pub fn safe_directory(workspace: &Path) -> String {
    let real = workspace
        .canonicalize()
        .unwrap_or_else(|_| workspace.to_path_buf());
    let text = real.display().to_string();
    if cfg!(windows) {
        text.trim_start_matches(r"\\?\").replace('\\', "/")
    } else {
        text
    }
}

/// A host-side git command on a session's workspace: trusted for this one
/// directory only, with no fsmonitor or hooks of the repository's own.
#[must_use]
pub fn host_git(workspace: &Path) -> std::process::Command {
    let mut cmd = orrery_ext_api::proc::command("git");
    cmd.arg("-c")
        .arg(format!("safe.directory={}", safe_directory(workspace)))
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .arg("-C")
        .arg(workspace)
        .env("GIT_TERMINAL_PROMPT", "0");
    cmd
}

fn read_unpushed(workspace: &Path, other_owner: bool) -> Option<String> {
    if !workspace.join(".git").exists() {
        return None;
    }
    let git = |args: &[&str]| -> Result<String, String> {
        let mut cmd = host_git(workspace);
        if other_owner {
            cmd.env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1");
        }
        let out = cmd.args(args).output().map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
        } else {
            Err(String::from_utf8_lossy(&out.stderr)
                .lines()
                .next()
                .unwrap_or("git failed")
                .trim()
                .to_owned())
        }
    };
    let unknown = |why: String| Some(format!("its git state could not be read: {why}"));
    if let Err(why) = git(&["rev-parse", "--git-dir"]) {
        return unknown(why);
    }
    let dirty = match git(&["status", "--porcelain"]) {
        Ok(d) => d,
        Err(why) => return unknown(why),
    };
    let files = dirty.lines().filter(|l| !l.trim().is_empty()).count();
    // No commit yet (an unborn branch): nothing ahead of anything.
    let ahead = if git(&["rev-parse", "-q", "--verify", "HEAD"]).is_err() {
        0
    } else {
        match git(&["rev-list", "--count", "HEAD", "--not", "--remotes"])
            .and_then(|n| n.parse::<u64>().map_err(|e| e.to_string()))
        {
            Ok(n) => n,
            Err(why) => return unknown(why),
        }
    };
    match (files, ahead) {
        (0, 0) => None,
        (0, n) => Some(format!(
            "{n} commit{} not pushed",
            if n == 1 { "" } else { "s" }
        )),
        (f, 0) => Some(format!("{f} file{} changed", if f == 1 { "" } else { "s" })),
        (f, n) => Some(format!(
            "{f} file{} changed, {n} commit{} not pushed",
            if f == 1 { "" } else { "s" },
            if n == 1 { "" } else { "s" }
        )),
    }
}

// -------------------------------------------------------------- diagnosis

/// What the node does after a diagnosis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// The line (and the push) only.
    None,
    /// Cancel the run in flight; the session stays.
    CancelRun,
    /// Hibernate the session.
    Hibernate,
    /// Restart the session's `serve` once, from its layer.
    Restart,
    /// The session is `failed`; its container is kept stopped for a look.
    Fail,
}

/// One thing the node noticed: one line in the session naming the cause,
/// the limit and the key that changes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnosis {
    /// A short word: `oom`, `pids`, `disk`, `instance-disk`, `stall`,
    /// `provider`, `run-failures`, `consent`, `crash-loop`, `setup`,
    /// `waiting`, `unpushed`, `retention`.
    pub cause: &'static str,
    /// `warn` or `error`.
    pub level: &'static str,
    /// The line.
    pub text: String,
    /// The key that changes it, if one does.
    pub key: Option<&'static str>,
    /// Whether the person is pushed "needs you".
    pub notify: bool,
    /// What the node does.
    pub action: Action,
}

impl Diagnosis {
    /// The `orrery.session.setup` body it rides as.
    #[must_use]
    pub fn body(&self) -> serde_json::Value {
        serde_json::json!({
            "phase": "diagnosis",
            "cause": self.cause,
            "level": self.level,
            "text": self.text,
            "key": self.key,
        })
    }
}

/// Is a run's error the provider refusing the key (401/403)? `code` is the
/// `RUN_ERROR`'s (`<scope>:<ProviderError::code>`): `…:auth` is every
/// provider's 401/403 whatever its message says. Found on the stack: an
/// OpenAI-style "Incorrect API key provided" carried none of the words
/// below and was counted as a run failure.
#[must_use]
pub fn is_auth_error(message: &str, code: Option<&str>) -> bool {
    if code.is_some_and(|c| c == "auth" || c.ends_with(":auth")) {
        return true;
    }
    let m = message.to_ascii_lowercase();
    m.contains("401")
        || m.contains("403")
        || m.contains("unauthorized")
        || m.contains("forbidden")
        || m.contains("invalid api key")
        || m.contains("invalid x-api-key")
        || m.contains("authentication_error")
}

/// What one session's counters and timers have seen.
#[derive(Debug)]
pub struct Watch {
    oom_kill: Option<u64>,
    pids_max: Option<u64>,
    pids_said: bool,
    disk_warned: bool,
    disk_over: bool,
    run_failures: u32,
    expired: u32,
    consent_hibernated: bool,
    exits: VecDeque<Instant>,
    restarted_for_oom: bool,
    healing: Option<String>,
    stalled_run: Option<String>,
}

impl Default for Watch {
    fn default() -> Self {
        Self::new()
    }
}

impl Watch {
    /// Nothing seen yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            oom_kill: None,
            pids_max: None,
            pids_said: false,
            disk_warned: false,
            disk_over: false,
            run_failures: 0,
            expired: 0,
            consent_hibernated: false,
            exits: VecDeque::new(),
            restarted_for_oom: false,
            healing: None,
            stalled_run: None,
        }
    }

    /// A fresh reading of the container's cgroup counters. The first one is
    /// the baseline (a resumed container's counters are its own again).
    pub fn cgroup(
        &mut self,
        oom_kill: u64,
        pids_max: u64,
        memory_limit: u64,
        pids_limit: i64,
    ) -> Vec<Diagnosis> {
        let mut out = Vec::new();
        if let Some(before) = self.oom_kill
            && oom_kill > before
        {
            out.push(Diagnosis {
                cause: "oom",
                level: "error",
                text: format!(
                    "killed: out of memory (limit {}) — a process in the session was stopped; raise `[resources] memory` in .orrery/environment.toml or lower `node.max_sessions`",
                    gib(memory_limit)
                ),
                key: Some("[resources] memory"),
                notify: false,
                action: Action::None,
            });
        }
        if let Some(before) = self.pids_max
            && pids_max > before
            && !self.pids_said
        {
            self.pids_said = true;
            out.push(pids_reached(pids_limit));
        }
        self.oom_kill = Some(oom_kill);
        self.pids_max = Some(pids_max);
        out
    }

    /// Docker's own count of the container's processes against its limit
    /// (no exec needed: one into a full container fails, and leaks a PID).
    /// At the limit the line is said once — by this or by the counter,
    /// whichever sees it first — and said again only after the count fell
    /// below three quarters of the limit (a fork storm that retries hovers
    /// at the limit: found live, it was said twice in five seconds).
    pub fn pids_reading(&mut self, current: u64, limit: u64) -> Option<Diagnosis> {
        if current < limit {
            if current < limit / 4 * 3 {
                self.pids_said = false;
            }
            return None;
        }
        if self.pids_said {
            return None;
        }
        self.pids_said = true;
        Some(pids_reached(i64::try_from(limit).unwrap_or(i64::MAX)))
    }

    /// The container was replaced or restarted: counters start again.
    pub fn reset_counters(&mut self) {
        self.oom_kill = None;
        self.pids_max = None;
    }

    /// The disk share measured: `used` bytes (layer + workspace) of `share`.
    pub fn disk(&mut self, used: u64, share: u64, biggest: &str) -> Option<Diagnosis> {
        if share == 0 {
            return None;
        }
        let pct = used.saturating_mul(100) / share;
        if pct >= 100 {
            if self.disk_over {
                return None;
            }
            self.disk_over = true;
            return Some(Diagnosis {
                cause: "disk",
                level: "error",
                text: format!(
                    "disk share used up: {} of {} (layer + workspace) — the run was stopped; biggest: {biggest}. Free some space, or raise `session.disk`",
                    gib(used),
                    gib(share)
                ),
                key: Some("session.disk"),
                notify: true,
                action: Action::CancelRun,
            });
        }
        self.disk_over = false;
        if pct >= 90 {
            if self.disk_warned {
                return None;
            }
            self.disk_warned = true;
            return Some(Diagnosis {
                cause: "disk",
                level: "warn",
                text: format!(
                    "disk share {pct}% used: {} of {} (layer + workspace) — raise `session.disk` or free some space",
                    gib(used),
                    gib(share)
                ),
                key: Some("session.disk"),
                notify: false,
                action: Action::None,
            });
        }
        self.disk_warned = false;
        None
    }

    /// A run has had no frame for `quiet` while running. `run` names it, so
    /// one stall is said once.
    pub fn stall(&mut self, run: &str, quiet: Duration, stall_minutes: u64) -> Option<Diagnosis> {
        if quiet < Duration::from_secs(stall_minutes.saturating_mul(60))
            || self.stalled_run.as_deref() == Some(run)
        {
            return None;
        }
        self.stalled_run = Some(run.to_owned());
        Some(Diagnosis {
            cause: "stall",
            level: "error",
            text: format!(
                "the run was cancelled: nothing happened for {stall_minutes} minutes (`session.stall_minutes`) — the session is still here; send a message to carry on"
            ),
            key: Some("session.stall_minutes"),
            notify: true,
            action: Action::CancelRun,
        })
    }

    /// A run finished cleanly.
    pub fn run_finished(&mut self) {
        self.run_failures = 0;
        self.healing = None;
    }

    /// The self-heal brief was sent after setup failed; `first` is what the
    /// setup said.
    pub fn healing(&mut self, first: &str) {
        self.healing = Some(first.to_owned());
    }

    /// A run ended in an error: its message and its code (`RUN_ERROR.code`).
    pub fn run_error(&mut self, message: &str, code: Option<&str>) -> Option<Diagnosis> {
        if let Some(first) = self.healing.take() {
            return Some(Diagnosis {
                cause: "setup",
                level: "error",
                text: format!(
                    "setup failed twice: the environment did not set up ({first}), and the agent's repair failed too ({message}) — nothing is guessed a third time; fix `.orrery/environment.toml` and start a new session"
                ),
                key: Some(".orrery/environment.toml"),
                notify: true,
                action: Action::Fail,
            });
        }
        if is_auth_error(message, code) {
            self.run_failures = 0;
            return Some(Diagnosis {
                cause: "provider",
                level: "error",
                text: format!(
                    "provider key refused ({message}) — the run was stopped; fix the key in Orrery Cloud (Providers), then send a message"
                ),
                key: Some("providers"),
                notify: true,
                action: Action::None,
            });
        }
        self.run_failures += 1;
        (self.run_failures >= RUN_FAILURES).then(|| {
            self.run_failures = 0;
            Diagnosis {
                cause: "run-failures",
                level: "error",
                text: format!(
                    "{RUN_FAILURES} runs failed in a row (last: {message}) — the session is marked failed; check the provider's status, then start a new session"
                ),
                key: None,
                notify: true,
                action: Action::Fail,
            }
        })
    }

    /// A consent prompt settled by its fallback at the deadline: nobody
    /// answered.
    pub fn consent_expired(&mut self) -> Option<Diagnosis> {
        self.expired += 1;
        if self.expired < CONSENT_EXPIRIES || self.consent_hibernated {
            return None;
        }
        self.consent_hibernated = true;
        Some(Diagnosis {
            cause: "consent",
            level: "warn",
            text: format!(
                "waiting for you: {CONSENT_EXPIRIES} questions expired unanswered — the session was hibernated; the next message resumes it"
            ),
            key: None,
            notify: true,
            action: Action::Hibernate,
        })
    }

    /// The person is back (a message arrived): the expiry count starts again.
    pub fn person_back(&mut self) {
        self.expired = 0;
        self.consent_hibernated = false;
    }

    /// The `serve` inside stopped without the node asking; `oom` when the
    /// cgroup counted an OOM kill since the last reading.
    pub fn serve_exited(&mut self, now: Instant, oom: bool, memory_limit: u64) -> Diagnosis {
        self.exits.push_back(now);
        while self
            .exits
            .front()
            .is_some_and(|t| now.duration_since(*t) > CRASH_WINDOW)
        {
            self.exits.pop_front();
        }
        if oom && !self.restarted_for_oom {
            self.restarted_for_oom = true;
            return Diagnosis {
                cause: "oom",
                level: "error",
                text: format!(
                    "the session's agent was killed: out of memory (limit {}) — restarted once from its layer; raise `[resources] memory` or lower `node.max_sessions`",
                    gib(memory_limit)
                ),
                key: Some("[resources] memory"),
                notify: false,
                action: Action::Restart,
            };
        }
        if oom || self.exits.len() >= CRASHES {
            let why = if oom {
                format!("out of memory again (limit {})", gib(memory_limit))
            } else {
                format!("it stopped {} times within 5 minutes", self.exits.len())
            };
            return Diagnosis {
                cause: if oom { "oom" } else { "crash-loop" },
                level: "error",
                text: format!(
                    "the session failed: {why} — its container is kept stopped for a look (`orrery node` log); start a new session"
                ),
                key: if oom {
                    Some("[resources] memory")
                } else {
                    None
                },
                notify: true,
                action: Action::Fail,
            };
        }
        Diagnosis {
            cause: "crash",
            level: "warn",
            text: "the session's agent stopped unexpectedly; it restarts on the next message"
                .to_owned(),
            key: None,
            notify: false,
            action: Action::None,
        }
    }
}

/// The line a session at its process limit shows.
fn pids_reached(pids_limit: i64) -> Diagnosis {
    Diagnosis {
        cause: "pids",
        level: "error",
        text: format!(
            "process limit reached ({pids_limit}): a fork was refused — raise `session.pids` (or `[resources] pids`)"
        ),
        key: Some("session.pids"),
        notify: false,
        action: Action::None,
    }
}

/// What the instance's free disk calls for (`docs/limits.md` §4): `level`
/// is the last one acted on (0 none, 1 below 15 %, 2 below 10 %, 3 below
/// 5 %), so each step is taken once on the way down.
#[must_use]
pub fn instance_disk(free_pct: u8, level: u8) -> (u8, Option<Diagnosis>) {
    let now = match free_pct {
        0..=4 => 3,
        5..=9 => 2,
        10..=14 => 1,
        _ => 0,
    };
    if now <= level {
        return (now, None);
    }
    let (lvl, text, action, notify) = match now {
        1 => (
            "warn",
            format!(
                "instance disk {free_pct}% free: unused cache images are being removed, oldest first"
            ),
            Action::None,
            false,
        ),
        2 => (
            "error",
            format!(
                "instance disk full ({free_pct}% free): no new session starts; hibernated sessions with nothing unpushed are removed, oldest first"
            ),
            Action::None,
            true,
        ),
        _ => (
            "error",
            format!(
                "instance disk almost full ({free_pct}% free): running sessions are hibernated — end sessions or push their work"
            ),
            Action::Hibernate,
            true,
        ),
    };
    (
        now,
        Some(Diagnosis {
            cause: "instance-disk",
            level: lvl,
            text,
            key: None,
            notify,
            action,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admission_names_the_key_and_the_running_count() {
        assert!(admit(1, 2, None).is_ok());
        let why = admit(2, 2, Some(40)).unwrap_err();
        assert!(
            why.contains("node.max_sessions = 2") && why.contains("2 sessions are already running"),
            "{why}"
        );
        assert!(why.contains("fix:"), "{why}");
        let why = admit(0, 3, Some(8)).unwrap_err();
        assert!(why.contains("instance disk full"), "{why}");
        assert!(fits(2 << 30, 2 << 30, 5 << 30));
        assert!(!fits(4 << 30, 2 << 30, 5 << 30));
    }

    #[test]
    fn sweep_removes_only_what_is_pushed() {
        assert_eq!(sweep(15 * DAY, 14, None), Sweep::Remove);
        assert_eq!(
            sweep(15 * DAY, 14, Some("2 commits not pushed")),
            Sweep::Flag("2 commits not pushed".into())
        );
        assert_eq!(sweep(12 * DAY + 1, 14, None), Sweep::Warn);
        assert_eq!(
            sweep(12 * DAY + 1, 14, Some("x")),
            Sweep::Keep,
            "flagged at the limit, not warned"
        );
        assert_eq!(sweep(DAY, 14, None), Sweep::Keep);
    }

    #[test]
    fn unpushed_sees_changes_and_local_commits() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path();
        let git = |args: &[&str]| {
            assert!(
                orrery_ext_api::proc::command("git")
                    .arg("-C")
                    .arg(ws)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.email", "t@t"]);
        git(&["config", "user.name", "t"]);
        assert_eq!(unpushed(ws), None, "an empty repository holds nothing");
        std::fs::write(ws.join("a.txt"), "a").unwrap();
        assert_eq!(unpushed(ws).as_deref(), Some("1 file changed"));
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "a"]);
        assert_eq!(unpushed(ws).as_deref(), Some("1 commit not pushed"));
        assert_eq!(unpushed(&ws.join("nowhere")), None);
    }

    /// Security review L9: a root node reads a workspace owned by uid 1000.
    /// git's ownership check is passed for that one directory, and a state
    /// git cannot read counts as work, never as "nothing to lose".
    #[test]
    fn unpushed_reads_another_owners_workspace_and_unknown_counts_as_work() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path();
        let git = |args: &[&str]| {
            assert!(
                orrery_ext_api::proc::command("git")
                    .arg("-C")
                    .arg(ws)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        git(&["init", "-q", "-b", "main"]);
        std::fs::write(ws.join("a.txt"), "a").unwrap();
        // Owned by someone else: still read, thanks to the exact safe.directory.
        assert_eq!(read_unpushed(ws, true).as_deref(), Some("1 file changed"));
        let safe = safe_directory(ws);
        assert_ne!(safe, "*");
        assert!(!safe.contains('\\'), "{safe}");
        // A repository git cannot read: unknown, which keeps the session.
        let broken = tempfile::tempdir().unwrap();
        std::fs::write(broken.path().join(".git"), "gitdir: /nowhere/at/all\n").unwrap();
        let said = unpushed(broken.path()).expect("unknown is work");
        assert!(said.contains("could not be read"), "{said}");
        assert_eq!(sweep(30 * DAY, 14, Some(&said)), Sweep::Flag(said.clone()));
    }

    #[test]
    fn starting_says_what_the_node_does_until_the_session_is_held() {
        let s = Starting::default();
        assert_eq!(s.state("x"), None);
        s.begin("x", "preparing the workspace");
        assert_eq!(s.state("x").as_deref(), Some("preparing the workspace"));
        s.fail("x", "no such repo");
        assert_eq!(s.state("x").as_deref(), Some("failed: no such repo"));
        s.done("x");
        assert_eq!(s.state("x"), None);
    }

    #[test]
    fn oom_and_pids_are_said_when_their_counters_rise() {
        let mut w = Watch::new();
        assert!(
            w.cgroup(0, 0, 2 << 30, 4096).is_empty(),
            "the first reading is the baseline"
        );
        let d = w.cgroup(1, 0, 2 << 30, 4096);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].cause, "oom");
        assert!(
            d[0].text.contains("limit 2.00 GiB") && d[0].text.contains("[resources] memory"),
            "{}",
            d[0].text
        );
        let d = w.cgroup(1, 5, 2 << 30, 4096);
        assert_eq!(d[0].cause, "pids");
        assert!(d[0].text.contains("session.pids"));
        assert!(
            w.cgroup(1, 5, 2 << 30, 4096).is_empty(),
            "said once per rise"
        );
    }

    #[test]
    fn the_disk_share_warns_at_90_and_stops_the_run_at_100() {
        let mut w = Watch::new();
        let share = 10u64 << 30;
        assert!(w.disk(5 << 30, share, "node_modules").is_none());
        let d = w.disk(9_800_000_000, share, "node_modules").unwrap();
        assert_eq!((d.level, d.action.clone()), ("warn", Action::None));
        assert!(
            w.disk(9_900_000_000, share, "node_modules").is_none(),
            "once"
        );
        let d = w.disk(11 << 30, share, "target 8 GiB").unwrap();
        assert_eq!(d.action, Action::CancelRun);
        assert!(d.notify && d.text.contains("target 8 GiB") && d.text.contains("session.disk"));
    }

    #[test]
    fn a_full_process_table_is_said_from_dockers_count_once() {
        let mut w = Watch::new();
        assert!(w.pids_reading(40, 128).is_none());
        let d = w.pids_reading(128, 128).expect("at the limit");
        assert_eq!((d.cause, d.key), ("pids", Some("session.pids")));
        assert!(d.text.contains("(128)"), "{}", d.text);
        assert!(w.pids_reading(128, 128).is_none(), "once while full");
        // The counter seen afterwards says nothing more for the same episode.
        w.cgroup(0, 3, 1 << 30, 128);
        assert!(w.cgroup(0, 9, 1 << 30, 128).is_empty());
        // Hovering just under it is the same storm.
        assert!(w.pids_reading(120, 128).is_none());
        assert!(w.pids_reading(128, 128).is_none());
        // Well below it again: the next time is said again.
        assert!(w.pids_reading(30, 128).is_none());
        assert!(w.pids_reading(128, 128).is_some());
    }

    #[test]
    fn a_stalled_run_is_cancelled_once() {
        let mut w = Watch::new();
        assert!(w.stall("r1", Duration::from_secs(9 * 60), 10).is_none());
        let d = w.stall("r1", Duration::from_secs(10 * 60), 10).unwrap();
        assert_eq!(d.action, Action::CancelRun);
        assert!(d.text.contains("session.stall_minutes"));
        assert!(w.stall("r1", Duration::from_secs(11 * 60), 10).is_none());
        assert!(w.stall("r2", Duration::from_secs(11 * 60), 10).is_some());
    }

    #[test]
    fn provider_refusals_stop_at_once_and_three_failures_fail_the_session() {
        let mut w = Watch::new();
        let d = w.run_error("provider said 401 Unauthorized", None).unwrap();
        assert_eq!(d.cause, "provider");
        assert!(d.notify && d.text.contains("Orrery Cloud"));
        assert!(w.run_error("529 overloaded", None).is_none());
        assert!(w.run_error("529 overloaded", None).is_none());
        let d = w.run_error("529 overloaded", None).unwrap();
        assert_eq!((d.cause, d.action.clone()), ("run-failures", Action::Fail));
        w.run_error("500", None);
        w.run_finished();
        assert!(
            w.run_error("500", None).is_none(),
            "a clean run resets the count"
        );
        // What the kernel sends for any provider's 401/403: the code says it.
        let said = "authentication: Incorrect API key provided (after 1 attempt(s))";
        assert!(!is_auth_error(said, None));
        let d = w.run_error(said, Some("turn:auth")).unwrap();
        assert_eq!((d.cause, d.action.clone()), ("provider", Action::None));
    }

    #[test]
    fn three_expired_consents_hibernate_with_one_notice() {
        let mut w = Watch::new();
        assert!(w.consent_expired().is_none());
        assert!(w.consent_expired().is_none());
        let d = w.consent_expired().unwrap();
        assert_eq!(d.action, Action::Hibernate);
        assert!(d.notify && d.text.contains("3 questions"));
        assert!(
            w.consent_expired().is_none(),
            "one notification, not one per prompt"
        );
        w.person_back();
        assert!(w.consent_expired().is_none());
    }

    #[test]
    fn a_crash_loop_fails_the_session_and_oom_restarts_once() {
        let mut w = Watch::new();
        let t = Instant::now();
        assert_eq!(w.serve_exited(t, true, 2 << 30).action, Action::Restart);
        let d = w.serve_exited(t + Duration::from_secs(60), true, 2 << 30);
        assert_eq!((d.action, d.notify), (Action::Fail, true));
        let mut w = Watch::new();
        assert_eq!(w.serve_exited(t, false, 0).action, Action::None);
        let d = w.serve_exited(t + Duration::from_secs(120), false, 0);
        assert_eq!((d.cause, d.action), ("crash-loop", Action::Fail));
        let mut w = Watch::new();
        w.serve_exited(t, false, 0);
        assert_eq!(
            w.serve_exited(t + Duration::from_secs(6 * 60), false, 0)
                .action,
            Action::None,
            "not within 5 minutes"
        );
    }

    #[test]
    fn setup_failing_twice_fails_with_both_outputs() {
        let mut w = Watch::new();
        w.healing("`npm ci` exit 1");
        let d = w.run_error("the build still fails", None).unwrap();
        assert_eq!((d.cause, d.action.clone()), ("setup", Action::Fail));
        assert!(d.text.contains("npm ci") && d.text.contains("the build still fails"));
        let mut w = Watch::new();
        w.healing("x");
        w.run_finished();
        assert!(
            w.run_error("later", None).is_none(),
            "a repair that worked is not a second failure"
        );
    }

    #[test]
    fn the_instance_disk_steps_are_taken_once_on_the_way_down() {
        assert_eq!(instance_disk(40, 0), (0, None));
        let (l, d) = instance_disk(14, 0);
        assert_eq!((l, d.unwrap().notify), (1, false));
        assert!(instance_disk(13, 1).1.is_none());
        let (l, d) = instance_disk(9, 1);
        assert_eq!(l, 2);
        assert!(d.unwrap().text.contains("no new session"));
        let (l, d) = instance_disk(4, 2);
        assert_eq!((l, d.unwrap().action), (3, Action::Hibernate));
        assert_eq!(
            instance_disk(30, 3).0,
            0,
            "room again: the steps can be taken again"
        );
    }

    #[test]
    fn a_diagnosis_rides_the_setup_event() {
        let d = waiting_for_room(2, 6 << 30, 1 << 30);
        let b = d.body();
        assert_eq!(b["phase"], "diagnosis");
        assert_eq!(b["cause"], "waiting");
        assert!(
            b["text"]
                .as_str()
                .unwrap()
                .contains("this repo asks 6.00 GiB")
        );
    }
}
