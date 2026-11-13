//! `--continue` and `--resume` through the binary (decision 0011, plan 27
//! step 6): the second run lands in the first run's session, and a prefix
//! that names nothing says what to do. Decision 0028, both modes: a quit or
//! a kill mid-run is carried on by `--continue`; a cancel is not; an empty
//! session is skipped.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use common::{args, base, home_with, orrery, orrery_in};

fn sessions(dir: &std::path::Path) -> String {
    let out = orrery(&args(&base(dir, &[]), &["session", "list", "--json"]));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn continue_runs_in_the_latest_session() {
    let dir = common::workspace();
    let run = base(dir.path(), &["text-turn.jsonl"]);
    let first = orrery(&args(&run, &["run", "-p", "first"]));
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let listed = sessions(dir.path());
    let one: Vec<serde_json::Value> = listed
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    assert_eq!(one.len(), 1, "{listed}");

    let second = orrery(&args(&run, &["--continue", "run", "-p", "second"]));
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    let listed = sessions(dir.path());
    let still: Vec<serde_json::Value> = listed
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    assert_eq!(
        still.len(),
        1,
        "the second run continued the first session: {listed}"
    );

    let bad = orrery(&args(&run, &["--resume", "zzzz", "run", "-p", "third"]));
    assert!(!bad.status.success());
    let err = String::from_utf8_lossy(&bad.stderr);
    assert!(err.contains("no session starts with `zzzz`"), "{err}");
    assert!(
        err.contains("orrery session list"),
        "says where to look: {err}"
    );
}

/// What the main agent is told when agents it made were cut off (decision
/// 0014 §7): the proof the run was carried on, agents and all.
const RESUMED: &str = "were interrupted when the session closed";

/// A run began: nobody typed anything, so the session started it itself.
const STARTED: &str = "RUN_STARTED";

/// A first pass that asks the `subagents` extension for one sub-agent. The
/// pass after it writes the agent's brief (decision 0026); give it one that
/// ends, and `never-ends.jsonl` after that keeps everyone working.
fn spawning(dir: &std::path::Path) -> String {
    let path = dir.join("spawn.jsonl");
    let input = serde_json::json!({ "tasks": ["count the crates"] }).to_string();
    let fragment = serde_json::to_string(&input).unwrap();
    std::fs::write(
        &path,
        format!(
            "{{\"t\":\"started\",\"id\":\"msg_spawn\"}}\n\
             {{\"t\":\"tool-use-start\",\"call\":\"0192f3a0-0000-7000-8000-0000000000d1\",\"name\":\"spawn_agents\"}}\n\
             {{\"t\":\"tool-use-delta\",\"call\":\"0192f3a0-0000-7000-8000-0000000000d1\",\"json_fragment\":{fragment}}}\n\
             {{\"t\":\"tool-use-end\",\"call\":\"0192f3a0-0000-7000-8000-0000000000d1\"}}\n\
             {{\"t\":\"done\",\"stop\":\"tool-use\"}}\n"
        ),
    )
    .unwrap();
    path.display().to_string()
}

/// An `orrery` this test started, its stdout read as it comes.
struct Live {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<String>,
    seen: String,
}

impl Live {
    fn start(home: &std::path::Path, args: &[String]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
            .env("ORRERY_SHIPPED_DIR", common::shipped())
            .args(args)
            .env("COLUMNS", "100")
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("ProgramData", home.join("ProgramData"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the orrery binary runs");
        let stdout = child.stdout.take().expect("stdout is piped");
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    return;
                }
            }
        });
        let stdin = child.stdin.take();
        Self {
            child,
            stdin,
            lines,
            seen: String::new(),
        }
    }

    fn say(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().expect("stdin is open");
        writeln!(stdin, "{line}").expect("stdin is writable");
        stdin.flush().expect("stdin flushes");
    }

    fn take(&mut self, wait: Duration) {
        if let Ok(line) = self.lines.recv_timeout(wait) {
            self.seen.push_str(&line);
            self.seen.push('\n');
        }
    }

    /// Read until `want` has been printed.
    fn wait_for(&mut self, want: &str) {
        let started = Instant::now();
        while !self.seen.contains(want) {
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "never printed `{want}`:\n{}",
                self.seen
            );
            self.take(Duration::from_millis(100));
        }
    }

    /// Read for `long`, whatever comes.
    fn read_for(&mut self, long: Duration) {
        let started = Instant::now();
        while started.elapsed() < long {
            self.take(Duration::from_millis(50));
        }
    }

    /// It exits on its own, promptly.
    fn exits(mut self) -> std::process::ExitStatus {
        drop(self.stdin.take());
        let started = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().expect("waitable") {
                return status;
            }
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "it did not leave:\n{}",
                self.seen
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        // The process this test started, by its own handle.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Interactive (the linked client down a pipe): `/quit` while an agent
/// works, then `orrery --continue` — the session carries on at once, and the
/// main agent is told which agents were cut off.
#[test]
fn a_quit_mid_agent_is_carried_on_by_continue() {
    let home = home_with("");
    let dir = common::workspace();
    let first = spawning(dir.path());
    let mut live = Live::start(
        home.path(),
        &base(dir.path(), &[&first, "text-turn.jsonl", "never-ends.jsonl"]),
    );
    live.say("split it");
    live.wait_for("spawned sub-1");
    live.say("/quit");
    assert!(
        live.exits().success(),
        "`/quit` leaves at once, the run going or not"
    );

    let mut again = Live::start(
        home.path(),
        &args(&base(dir.path(), &["text-turn.jsonl"]), &["--continue"]),
    );
    again.wait_for(STARTED);
    again.wait_for(RESUMED);
    again.wait_for("RUN_FINISHED");
    assert!(
        again.seen.contains("sub-1"),
        "names the agent:\n{}",
        again.seen
    );
    again.say("/quit");
    assert!(again.exits().success());
}

/// Non-interactive: `run -p` killed mid-run, then `--continue run -p` — the
/// cut-off run and its agent are carried on.
#[test]
fn a_run_killed_mid_agent_is_carried_on_by_continue() {
    let home = home_with("");
    let dir = common::workspace();
    let first = spawning(dir.path());
    let mut live = Live::start(
        home.path(),
        &args(
            &base(dir.path(), &[&first, "text-turn.jsonl", "never-ends.jsonl"]),
            &["run", "-p", "split it", "--json"],
        ),
    );
    live.wait_for("spawned sub-1");
    drop(live);

    let out = orrery_in(
        home.path(),
        &args(
            &base(dir.path(), &["text-turn.jsonl"]),
            &["--continue", "run", "-p", "go on", "--json"],
        ),
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains(RESUMED) && text.contains("sub-1"),
        "carried on, agents and all:\n{text}"
    );
}

/// `POST /control` on a `serve`, answered.
fn post(http: &str, body: &serde_json::Value) -> String {
    use std::io::Read;
    let host = http
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap();
    let body = body.to_string();
    let mut socket = std::net::TcpStream::connect(host).expect("the listener answers");
    write!(
        socket,
        "POST /control HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    socket.read_to_string(&mut answer).unwrap();
    answer
}

/// A cancel is the person choosing to stop (Esc, `turn.cancel`): the run
/// ends `cancelled`, and `--continue` does not start it again.
#[test]
fn a_cancelled_run_is_not_carried_on() {
    let home = home_with("");
    let dir = common::workspace();
    let first = spawning(dir.path());
    let serve_args = args(
        &base(dir.path(), &[&first, "text-turn.jsonl", "never-ends.jsonl"]),
        &["serve", "--listen", "127.0.0.1:0"],
    );
    let mut serve = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(&serve_args)
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("serve runs");
    let mut http = String::new();
    BufReader::new(serve.stdout.take().unwrap())
        .read_line(&mut http)
        .unwrap();
    let http = http.trim().to_owned();
    let mut session = String::new();
    for line in BufReader::new(serve.stderr.take().unwrap())
        .lines()
        .map_while(Result::ok)
    {
        if let Some(id) = line.trim().strip_prefix("orrery: session ") {
            session = id.to_owned();
            break;
        }
    }
    let sent = post(
        &http,
        &serde_json::json!({
            "t": "run.send",
            "id": orrery_proto::ReqId::new().to_string(),
            "session": session,
            "input": { "text": "split it" },
            "target": "steer",
        }),
    );
    assert!(sent.contains("\"started\""), "{sent}");
    let turn = sent
        .split("\"turn\":\"")
        .nth(1)
        .and_then(|t| t.split('"').next())
        .expect("the run's id")
        .to_owned();
    // The sub-agent spawns in the first pass; then the person stops it —
    // twice, as a second Esc forces a close that waits (decision 0014 §6).
    std::thread::sleep(Duration::from_millis(1500));
    for _ in 0..2 {
        post(
            &http,
            &serde_json::json!({
                "t": "turn.cancel",
                "id": orrery_proto::ReqId::new().to_string(),
                "session": session,
                "turn": turn,
            }),
        );
        std::thread::sleep(Duration::from_millis(300));
    }
    std::thread::sleep(Duration::from_millis(1000));
    // The process this test started, by its own handle.
    let _ = serve.kill();
    let _ = serve.wait();

    let mut again = Live::start(
        home.path(),
        &args(&base(dir.path(), &["text-turn.jsonl"]), &["--continue"]),
    );
    again.read_for(Duration::from_secs(3));
    assert!(
        !again.seen.contains(STARTED),
        "a cancelled run is not continued:\n{}",
        again.seen
    );
    again.say("/quit");
    // It leaves promptly. Down a pipe having drawn nothing, that is the usage
    // exit, never 0 (decision 0040 §2.3).
    assert_eq!(again.exits().code(), Some(2));
}

/// `--continue` skips a session with no turn — a bare `orrery` opened and
/// left makes one — and lands on the last one with something in it.
#[test]
fn continue_skips_an_empty_session() {
    let dir = common::workspace();
    let run = base(dir.path(), &["text-turn.jsonl"]);
    let first = orrery(&args(&run, &["run", "-p", "first"]));
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    // Opened and left: stdin is closed at once. Down a pipe with nothing to
    // read that is a usage error (decision 0040 §2.3), but the session it
    // opened is still made.
    let empty = orrery(&run);
    assert_eq!(
        empty.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&empty.stderr)
    );
    let turns = |listed: &str| -> Vec<u64> {
        let mut t: Vec<u64> = listed
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .map(|v| v["turns"].as_u64().unwrap_or(0))
            .collect();
        t.sort_unstable();
        t
    };
    let before = turns(&sessions(dir.path()));
    assert_eq!(before.len(), 2, "one with turns, one empty: {before:?}");
    assert_eq!(before[0], 0);

    let second = orrery(&args(&run, &["--continue", "run", "-p", "second"]));
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    let after = turns(&sessions(dir.path()));
    assert_eq!(after.len(), 2, "no new session: {after:?}");
    assert_eq!(after[0], 0, "the empty one was skipped: {after:?}");
    assert!(
        after[1] > before[1],
        "the continued one grew: {before:?} -> {after:?}"
    );
}

/// Decision 0032: main's run ended while its sub-agent worked on, then the
/// person quit. `--continue` carries the tree on with main idle — nothing
/// asks the agent back (decision 0014 §7), so main is woken at once and told
/// which agent was cut off. Main's own run is not re-run.
#[test]
fn a_quit_while_only_agents_work_is_carried_on_by_continue() {
    let home = home_with("");
    let dir = common::workspace();
    let first = spawning(dir.path());
    let mut live = Live::start(
        home.path(),
        &base(
            dir.path(),
            &[
                &first,
                "text-turn.jsonl",
                "text-turn.jsonl",
                "never-ends.jsonl",
            ],
        ),
    );
    live.say("split it");
    live.wait_for("RUN_FINISHED");
    live.read_for(Duration::from_millis(500));
    live.say("/quit");
    assert!(live.exits().success());

    let mut again = Live::start(
        home.path(),
        &args(&base(dir.path(), &["text-turn.jsonl"]), &["--continue"]),
    );
    // Woken, not asked: the run is led by what happened.
    again.wait_for(STARTED);
    again.wait_for("sub-1 interrupted · not restarted");
    again.wait_for("RUN_FINISHED");
    assert!(
        !again.seen.contains(CONTINUE_LINE),
        "main had finished: its run is not continued:\n{}",
        again.seen
    );
    again.say("/quit");
    assert!(again.exits().success());
}

/// Non-interactive: `run -p` killed while it waits for its sub-agent, main's
/// run done — `--continue run -p` carries the agent's tree on.
#[test]
fn a_run_killed_while_its_agents_work_is_carried_on_by_continue() {
    let home = home_with("");
    let dir = common::workspace();
    let first = spawning(dir.path());
    let mut live = Live::start(
        home.path(),
        &args(
            &base(
                dir.path(),
                &[
                    &first,
                    "text-turn.jsonl",
                    "text-turn.jsonl",
                    "never-ends.jsonl",
                ],
            ),
            &["run", "-p", "split it", "--json"],
        ),
    );
    live.wait_for("RUN_FINISHED");
    live.read_for(Duration::from_millis(500));
    drop(live);

    let out = orrery_in(
        home.path(),
        &args(
            &base(dir.path(), &["text-turn.jsonl"]),
            &["--continue", "run", "-p", "go on", "--json"],
        ),
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains(RESUMED) && text.contains("sub-1"),
        "carried on, agents and all:\n{text}"
    );
}

/// What a continued main run is started with (`interactive::CONTINUE`).
const CONTINUE_LINE: &str = "Continue where you left off.";

/// Item 82a: `/resume <id>` in a running session switches to that session in
/// place, and says which; the model gets its history from the next message.
#[test]
fn slash_resume_switches_to_a_named_session() {
    let dir = common::workspace();
    let run = base(dir.path(), &["text-turn.jsonl"]);
    let first = orrery(&args(&run, &["run", "-p", "the first prompt"]));
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let listed = sessions(dir.path());
    let id = listed
        .lines()
        .find_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .and_then(|s| s["session"].as_str().map(str::to_owned))
        .unwrap_or_else(|| panic!("one session: {listed}"));

    let out = common::orrery_with_stdin(&args(&run, &["--json"]), &format!("/resume {id}\n"));
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("resumed") && said.contains("the first prompt"),
        "{said}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let none = common::orrery_with_stdin(&args(&run, &["--json"]), "/resume zzzz\n");
    let said = String::from_utf8_lossy(&none.stdout);
    assert!(
        said.contains("no session starts with `zzzz`"),
        "a prefix that names nothing says what to do: {said}"
    );
}

/// Item 82a: with no other session in the workspace, one line says so.
#[test]
fn slash_resume_with_no_other_session_says_so() {
    let dir = common::workspace();
    let run = base(dir.path(), &["text-turn.jsonl"]);
    let out = common::orrery_with_stdin(&args(&run, &["--json"]), "/resume\n");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("No other session in this workspace"),
        "{said}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
