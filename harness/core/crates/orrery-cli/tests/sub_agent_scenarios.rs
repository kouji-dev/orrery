//! Plan 35 part C (decision 0034), through the binary: the sub-agent cases
//! that reach the wire, in each non-interactive mode — `run -p --json`, the
//! stdin pipe, and `serve` with the json client watching. The interactive
//! half is the ConPTY script in the manual-testing skill
//! (`.claude/skills/manual-testing/scripts/sub_agents.py`); the harness half
//! is `orrery-harness/tests/sub_agent_scenarios.rs`. The table of every case
//! and its test is `docs/reference/sub-agent-scenarios.md`.
//!
//! Cases already proven through the binary are not repeated here:
//!
//! | Case | Test |
//! | --- | --- |
//! | one background agent; `run -p` waits for its report; `serve` routes it with nobody attached | `background.rs` |
//! | explicit `wait_for`; budget stop with found-so-far; `session show --agent` | `reports.rs` |
//! | `max_children` cap stops the run, exit 3 | `subagents.rs` |
//! | brief recorded and first on the agent's branch | `subagents.rs` |
//! | briefs empty twice → plain task, `no brief:`, audit (plan 35 A) | `subagents.rs` |
//! | attached agent (`agents.spawn`, `/code-reviewer`) as one block | `agents.rs` |
//! | `view.switch` refusals; an attached agent's view and steer | `serve.rs` |
//! | `/tasks` down a pipe; process tasks | `tasks.rs` |
//! | quit with agents running → `--continue` | `resume.rs` |
//!
//! Every pass comes from one fixture queue, and main, the briefs and the
//! agents race for it: every pass after the spawn is the same, so no order
//! of the race changes what a test sees.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{args, base, home_with};
use serde_json::{Value, json};

/// Every pass after a spawn says this: main's answers, the briefs, the
/// agents' own words.
const SAID: &str = "Noted, carrying on.";

/// The three tasks of session `01a0e974`.
const THREE: [&str; 3] = ["a random colour", "the time now", "Fibonacci in JS"];

/// The spawn call's id in every fixture here.
const SPAWN_CALL: &str = "0192f3a0-0000-7000-8000-0000000035c1";

/// A fixture pass written into `dir`.
fn pass(dir: &Path, name: &str, lines: &[Value]) -> String {
    let path = dir.join(name);
    let body: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&path, body).unwrap();
    path.display().to_string()
}

/// Main's first pass: one `spawn_agents` call with `tasks`.
fn spawning(dir: &Path, tasks: &[&str]) -> String {
    let input = json!({ "tasks": tasks }).to_string();
    pass(
        dir,
        "spawn.jsonl",
        &[
            json!({ "t": "started", "id": "msg_spawn" }),
            json!({ "t": "tool-use-start", "call": SPAWN_CALL, "name": "spawn_agents" }),
            json!({ "t": "tool-use-delta", "call": SPAWN_CALL, "json_fragment": input }),
            json!({ "t": "tool-use-end", "call": SPAWN_CALL }),
            json!({ "t": "done", "stop": "tool-use" }),
        ],
    )
}

/// A pass that says [`SAID`] after `delay_ms`. As the last pass, it is
/// every pass after it.
fn saying(dir: &Path, delay_ms: u64) -> String {
    pass(
        dir,
        "said.jsonl",
        &[
            json!({ "t": "started", "id": "msg_said", "delay_ms": delay_ms }),
            json!({ "t": "text-delta", "text": SAID }),
            json!({ "t": "done", "stop": "end-turn" }),
        ],
    )
}

/// One line of output and when it arrived.
type Line = (Instant, String);

/// A child's stdout, read on a thread into a shared list as it comes.
fn follow(child: &mut Child) -> Arc<Mutex<Vec<Line>>> {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let out = child.stdout.take().expect("stdout is piped");
    let sink = Arc::clone(&lines);
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            sink.lock().unwrap().push((Instant::now(), l));
        }
    });
    lines
}

fn text_of(lines: &Arc<Mutex<Vec<Line>>>) -> String {
    lines
        .lock()
        .unwrap()
        .iter()
        .map(|(_, l)| format!("{l}\n"))
        .collect()
}

/// Wait until `done` holds for what was read, or fail after `within`
/// showing it.
fn until(lines: &Arc<Mutex<Vec<Line>>>, within: Duration, what: &str, done: impl Fn(&str) -> bool) {
    let started = Instant::now();
    loop {
        let seen = text_of(lines);
        if done(&seen) {
            return;
        }
        assert!(
            started.elapsed() < within,
            "{what}, not seen in {within:?}:\n{seen}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Wait for a child this test started to exit, at most `within`; one that
/// does not is killed by its own handle and the test fails.
fn exits(
    child: &mut Child,
    within: Duration,
    seen: &Arc<Mutex<Vec<Line>>>,
) -> std::process::ExitStatus {
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().expect("its status") {
            // The reader thread drains what is left.
            std::thread::sleep(Duration::from_millis(200));
            return status;
        }
        if started.elapsed() > within {
            let _ = child.kill();
            let _ = child.wait();
            panic!("did not exit within {within:?}:\n{}", text_of(seen));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A child this test started, killed by its own handle when the test ends
/// early: a failed wait never leaves it running.
struct Own(Child);

impl std::ops::Deref for Own {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.0
    }
}

impl std::ops::DerefMut for Own {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

/// The binary with a sandboxed home and piped stdout.
fn orrery_piped(home: &Path, args: &[String], stdin: Stdio) -> Child {
    Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(args)
        .env("COLUMNS", "100")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the orrery binary runs")
}

fn frame(line: &str) -> Value {
    serde_json::from_str(line).unwrap_or_default()
}

/// The spawn call's result, as the line that carries it.
fn spawn_result(lines: &[Line]) -> Option<&Line> {
    lines
        .iter()
        .find(|(_, l)| l.contains(SPAWN_CALL) && frame(l)["type"] == "TOOL_CALL_RESULT")
}

/// Every `orrery.task` row for an agent: `(when, agent, state, task id)`.
fn agent_rows(lines: &[Line]) -> Vec<(Instant, String, String, String)> {
    lines
        .iter()
        .filter_map(|(at, l)| {
            let f = frame(l);
            let v = &f["value"];
            (f["type"] == "CUSTOM" && f["name"] == "orrery.task" && v["agent"].is_string()).then(
                || {
                    (
                        *at,
                        v["agent"].as_str().unwrap_or_default().to_owned(),
                        v["state"].as_str().unwrap_or_default().to_owned(),
                        v["id"].as_str().unwrap_or_default().to_owned(),
                    )
                },
            )
        })
        .collect()
}

/// Every run that started finished, and the stream ends on one.
fn every_run_finished(stdout: &str) {
    let started = stdout.matches("\"RUN_STARTED\"").count();
    assert!(started >= 1, "{stdout}");
    assert_eq!(
        started,
        stdout.matches("\"RUN_FINISHED\"").count(),
        "every run finished: {stdout}"
    );
    let last = stdout
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .unwrap_or_default();
    assert!(
        last.contains("RUN_FINISHED"),
        "the stream ends on a finished run: {last}"
    );
}

/// The session this workspace's store holds (the only one).
fn session_id(dir: &Path) -> String {
    let store = orrery_harness::features::open_store(&dir.join(".orrery")).expect("the store");
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    rt.block_on(store.list_sessions()).unwrap()[0]
        .session
        .to_string()
}

/// `orrery session show <id> [extra]`, as text.
fn show(home: &Path, dir: &Path, session: &str, extra: &[&str]) -> String {
    let ws = dir.display().to_string();
    let state = dir.join(".orrery").display().to_string();
    let mut a = vec![
        "--workspace",
        &ws,
        "--state-dir",
        &state,
        "session",
        "show",
        session,
    ];
    a.extend_from_slice(extra);
    let out = common::orrery_in(home, &a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Decision 0034 §1, `run -p --json`: three tasks in one call. The call
/// answers at once — before any brief could have been written — with one
/// `started` entry per task; the three briefs are written side by side; each
/// agent reports; `run -p` ends only after main has answered the last
/// report. Without `--json`, stdout is main's last answer.
#[test]
fn three_tasks_in_one_call_start_at_once_and_all_report() {
    const BRIEF_MS: u64 = 2000;
    let home = home_with("");
    let dir = common::workspace();
    let passes = [spawning(dir.path(), &THREE), saying(dir.path(), BRIEF_MS)];
    let refs: Vec<&str> = passes.iter().map(String::as_str).collect();
    let flags = base(dir.path(), &refs);
    let prompt = "Run three sub-agents: a random colour, the time, Fibonacci in JS";
    let mut child = orrery_piped(
        home.path(),
        &args(&flags, &["run", "-p", prompt, "--json"]),
        Stdio::null(),
    );
    let asked = Instant::now();
    let seen = follow(&mut child);
    let status = exits(&mut child, Duration::from_secs(60), &seen);
    let lines = seen.lock().unwrap().clone();
    let stdout = text_of(&seen);
    assert!(status.success(), "{stdout}");

    // One entry per task, all started; nothing half-spawned.
    let (answered, result) =
        spawn_result(&lines).unwrap_or_else(|| panic!("the spawn's result: {stdout}"));
    for id in ["sub-1", "sub-2", "sub-3"] {
        assert!(
            result.contains(&format!("started {id}")),
            "{id} started: {result}"
        );
    }
    assert!(
        !result.contains("refused") && !result.contains(" of 3"),
        "{result}"
    );
    // At once: every pass after the spawn waits BRIEF_MS before its first
    // word, so a call that wrote even one brief would answer after it.
    let called = lines
        .iter()
        .find(|(_, l)| l.contains(SPAWN_CALL))
        .map_or(asked, |(at, _)| *at);
    let took = answered.duration_since(called);
    assert!(
        took < Duration::from_millis(BRIEF_MS * 3 / 4),
        "the spawn answered in {took:?}: a brief blocked it"
    );
    assert!(
        !stdout.contains("\"wait_for\""),
        "main did not wait: {stdout}"
    );

    // Side by side: brief then one pass each, so ~2 × BRIEF_MS after the
    // spawn; briefs written one after another would take 4 ×.
    let rows = agent_rows(&lines);
    for id in ["sub-1", "sub-2", "sub-3"] {
        let done = rows
            .iter()
            .find(|(_, a, s, _)| a == id && s == "done")
            .unwrap_or_else(|| panic!("{id} done: {rows:?}\n{stdout}"));
        let after = done.0.duration_since(*answered);
        assert!(
            after < Duration::from_millis(BRIEF_MS * 3 + BRIEF_MS / 4),
            "{id} done {after:?} after the spawn: the briefs were not written at once"
        );
    }
    // The first report finds main idle and starts a run of its own; the
    // others start one or join it. Main answers after the last.
    assert!(
        stdout.contains("finished · completed"),
        "a report started a run: {stdout}"
    );
    // Each report's headline is drawn, whichever way it reached main: one
    // that arrives while main's woken run is still starting joins that run
    // and is said in it too.
    for id in ["sub-1", "sub-2", "sub-3"] {
        let headline = format!("\"{id} finished · completed\"");
        assert!(
            stdout.contains(&headline),
            "{id}'s headline was drawn: {stdout}"
        );
    }
    let last_done = lines
        .iter()
        .rposition(|(_, l)| l.contains("orrery.task") && l.contains("\"state\":\"done\""))
        .unwrap();
    let last_said = lines.iter().rposition(|(_, l)| l.contains(SAID)).unwrap();
    assert!(
        last_said > last_done,
        "main answered after the last report: {stdout}"
    );
    every_run_finished(&stdout);

    // Main's thread: each report once.
    let session = session_id(dir.path());
    let thread = show(home.path(), dir.path(), &session, &[]);
    for id in ["sub-1", "sub-2", "sub-3"] {
        assert_eq!(
            thread.matches(&format!("[{id} finished")).count(),
            1,
            "{id} once: {thread}"
        );
    }

    // Without --json: main's last words.
    let out = common::orrery_in(home.path(), &args(&flags, &["run", "-p", prompt]));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), SAID);
}

/// Decision 0034 §4: a spawn where one task is refused and the others start
/// is `ok`, listing each — the model never guesses which ran. The refused
/// task takes no id; the started ones report.
#[test]
fn a_partial_refusal_is_a_result_listing_each_task() {
    // Main and two agents: the third task is past the tree's ceiling.
    let home = home_with("[tree]\nmaxAgents = 3\n");
    let dir = common::workspace();
    let passes = [spawning(dir.path(), &THREE), saying(dir.path(), 200)];
    let refs: Vec<&str> = passes.iter().map(String::as_str).collect();
    let flags = base(dir.path(), &refs);
    let mut child = orrery_piped(
        home.path(),
        &args(&flags, &["run", "-p", "three sub-agents", "--json"]),
        Stdio::null(),
    );
    let seen = follow(&mut child);
    let status = exits(&mut child, Duration::from_secs(60), &seen);
    let lines = seen.lock().unwrap().clone();
    let stdout = text_of(&seen);
    assert!(
        status.success(),
        "a partial refusal is not a failure: {stdout}"
    );
    let (_, result) =
        spawn_result(&lines).unwrap_or_else(|| panic!("the spawn's result: {stdout}"));
    assert!(
        result.contains("started sub-1") && result.contains("started sub-2"),
        "{result}"
    );
    assert!(result.contains("refused: "), "the third, refused: {result}");
    assert!(
        result.contains("tree.maxAgents"),
        "naming the key: {result}"
    );
    assert!(
        !result.contains("spawned 2 of 3"),
        "not a half-failed call: {result}"
    );
    let rows = agent_rows(&lines);
    let agents: std::collections::BTreeSet<&str> =
        rows.iter().map(|(_, a, _, _)| a.as_str()).collect();
    assert_eq!(
        agents.into_iter().collect::<Vec<_>>(),
        ["sub-1", "sub-2"],
        "only the started ones are tasks: {rows:?}"
    );
    assert!(
        !stdout.contains("sub-3"),
        "the refused task took no id: {stdout}"
    );
    every_run_finished(&stdout);
    let thread = show(home.path(), dir.path(), &session_id(dir.path()), &[]);
    for id in ["sub-1", "sub-2"] {
        assert_eq!(
            thread
                .matches(&format!("[{id} finished · completed"))
                .count(),
            1,
            "{id} reported once: {thread}"
        );
    }
}

/// Down a pipe (the json client on stdin/stdout): the prompt's run ends at
/// once; each report reaches main as a run of its own on the same stdout
/// while the pipe stays open; `/tasks` then lists the three agents `done`;
/// closing stdin leaves.
#[test]
fn down_a_pipe_each_report_is_a_run_of_its_own() {
    let home = home_with("");
    let dir = common::workspace();
    let passes = [spawning(dir.path(), &THREE), saying(dir.path(), 300)];
    let refs: Vec<&str> = passes.iter().map(String::as_str).collect();
    let flags = base(dir.path(), &refs);
    let mut child = Own(orrery_piped(home.path(), &flags, Stdio::piped()));
    let mut stdin = child.stdin.take().expect("stdin");
    let seen = follow(&mut child);
    writeln!(
        stdin,
        "Run three sub-agents: a random colour, the time, Fibonacci in JS"
    )
    .unwrap();
    stdin.flush().unwrap();
    // Every agent done, and main settled after a run a report started.
    until(
        &seen,
        Duration::from_secs(45),
        "three reports, main settled after them",
        |s| {
            let done = ["sub-1", "sub-2", "sub-3"].iter().all(|id| {
                s.lines().any(|l| {
                    l.contains("orrery.task")
                        && l.contains(&format!("\"agent\":\"{id}\""))
                        && l.contains("\"state\":\"done\"")
                })
            });
            let settled =
                s.matches("\"RUN_STARTED\"").count() == s.matches("\"RUN_FINISHED\"").count();
            done && settled && s.matches("\"RUN_STARTED\"").count() >= 2
        },
    );
    let text = text_of(&seen);
    assert!(
        text.matches("\"RUN_STARTED\"").count() >= 2,
        "a report found main idle and started a run: {text}"
    );
    assert!(text.contains("finished · completed"), "and led it: {text}");
    writeln!(stdin, "/tasks").unwrap();
    stdin.flush().unwrap();
    until(&seen, Duration::from_secs(15), "the list", |s| {
        s.lines()
            .rev()
            .any(|l| l.contains("sub-3") && l.contains("done") && !l.contains("orrery.task"))
    });
    drop(stdin);
    let status = exits(&mut child, Duration::from_secs(30), &seen);
    let stdout = text_of(&seen);
    assert!(status.success(), "{stdout}");
    let thread = show(home.path(), dir.path(), &session_id(dir.path()), &[]);
    for id in ["sub-1", "sub-2", "sub-3"] {
        assert_eq!(
            thread
                .matches(&format!("[{id} finished · completed"))
                .count(),
            1,
            "{id} reported once: {thread}"
        );
    }
}

/// A running `orrery serve` and its endpoints, killed by its own handle
/// when dropped.
struct Served {
    child: Child,
    pipe: String,
    http: String,
    session: String,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn serve(home: &Path, dir: &Path, streams: &[&str]) -> Served {
    let mut a = base(dir, streams);
    a.push("serve".to_owned());
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(&a)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("serve runs");
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let (mut pipe, mut http) = (String::new(), String::new());
    out.read_line(&mut pipe).unwrap();
    out.read_line(&mut http).unwrap();
    let mut session = String::new();
    for line in BufReader::new(child.stderr.take().unwrap())
        .lines()
        .map_while(Result::ok)
    {
        if let Some(id) = line.trim().strip_prefix("orrery: session ") {
            session = id.to_owned();
            break;
        }
    }
    assert!(!session.is_empty(), "serve names its session");
    Served {
        child,
        pipe: pipe.trim().to_owned(),
        http: http.trim().to_owned(),
        session,
    }
}

/// The json client watching every run of the session: `attach` follows one
/// run and leaves, so it is attached again from the last frame it drew
/// until `watching` is cleared, from the last frame it drew (a replay that
/// included that run's end would leave at once). Frames are kept once
/// each, by `seq`.
///
/// Returns what it read, the switch that stops it, and how many times it has
/// attached and read a first frame.
fn watch(
    home: &Path,
    ws: &str,
    pipe: &str,
) -> (
    Arc<Mutex<Vec<Line>>>,
    Arc<std::sync::atomic::AtomicBool>,
    Arc<std::sync::atomic::AtomicUsize>,
) {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    let lines = Arc::new(Mutex::new(Vec::<Line>::new()));
    let watching = Arc::new(AtomicBool::new(true));
    let attached = Arc::new(AtomicUsize::new(0));
    let (sink, on, count) = (
        Arc::clone(&lines),
        Arc::clone(&watching),
        Arc::clone(&attached),
    );
    let (home, ws, pipe) = (home.to_owned(), ws.to_owned(), pipe.to_owned());
    std::thread::spawn(move || {
        let mut last: u64 = 0;
        let mut kept = std::collections::HashSet::new();
        while on.load(Ordering::SeqCst) {
            let Ok(mut child) = Command::new(env!("CARGO_BIN_EXE_orrery"))
                .env("ORRERY_SHIPPED_DIR", common::shipped())
                .args([
                    "--workspace",
                    &ws,
                    "attach",
                    &pipe,
                    "--ui",
                    "json",
                    "--since",
                    &last.to_string(),
                ])
                .env("HOME", &home)
                .env("USERPROFILE", &home)
                .env("ProgramData", home.join("ProgramData"))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            else {
                return;
            };
            let out = child.stdout.take().expect("stdout is piped");
            let mut first = true;
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                if std::mem::take(&mut first) {
                    count.fetch_add(1, Ordering::SeqCst);
                }
                // Not always in order: two publishers share the counter.
                let seq = frame(&l)["metadata"]["orrery"]["seq"].as_u64().unwrap_or(0);
                if kept.insert(seq) {
                    last = last.max(seq);
                    sink.lock().unwrap().push((Instant::now(), l));
                }
            }
            let _ = child.wait();
        }
    });
    (lines, watching, attached)
}

/// `POST /control` over a plain socket.
fn post_control(http: &str, body: &Value) -> String {
    use std::io::Read;
    let host = http
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap();
    let body = body.to_string();
    let mut socket = std::net::TcpStream::connect(host).expect("the HTTP listener answers");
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

/// `serve`, with the json client watching: main spawns three and answers;
/// the person talks to main while they work — a run of its own, not a steer
/// into theirs; one is stopped from the tasks list and main hears it was;
/// the person opens another's view and steers it, then goes back to main;
/// every report reaches main, and one that finds main idle starts a run.
#[test]
fn serve_the_person_talks_stops_one_and_steers_another() {
    const PASS_MS: u64 = 5000;
    let home = home_with("");
    let dir = common::workspace();
    let passes = [spawning(dir.path(), &THREE), saying(dir.path(), PASS_MS)];
    let refs: Vec<&str> = passes.iter().map(String::as_str).collect();
    let served = serve(home.path(), dir.path(), &refs);
    let ws = dir.path().display().to_string();
    let (seen, watching, attached) = watch(home.path(), &ws, &served.pipe);
    let control = |mut body: Value| {
        body["id"] = json!(orrery_proto::ReqId::new().to_string());
        body["session"] = json!(served.session);
        post_control(&served.http, &body)
    };
    let send = |text: &str| {
        control(json!({ "t": "run.send", "input": { "text": text }, "target": "steer" }))
    };

    let first = send("Run three sub-agents: a random colour, the time, Fibonacci in JS");
    assert!(first.contains("\"started\""), "{first}");
    until(
        &seen,
        Duration::from_secs(30),
        "main's first run ends while they work",
        |s| s.contains("RUN_FINISHED"),
    );
    // The watcher leaves with that run and attaches again; what happens
    // before it is back reaches it compacted, so the view below would never
    // be seen drawn.
    let started = Instant::now();
    while attached.load(std::sync::atomic::Ordering::SeqCst) < 2 {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the watcher never attached again"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let rows = agent_rows(&seen.lock().unwrap());
    let agents: std::collections::BTreeSet<&str> =
        rows.iter().map(|(_, a, _, _)| a.as_str()).collect();
    assert_eq!(agents.len(), 3, "three started: {rows:?}");

    // The person talks to main: its own run, while all three still work.
    let hello = send("hello");
    assert!(
        hello.contains("\"started\""),
        "a run of its own, not a steer into theirs: {hello}"
    );

    // Stop sub-3 from the list, by its row.
    let row = rows
        .iter()
        .find(|(_, a, _, _)| a == "sub-3")
        .map(|(_, _, _, t)| t.clone())
        .expect("sub-3's row");
    let stopped = control(
        json!({ "t": "ui.intent", "node": "tasks", "action": "stop", "value": { "id": row } }),
    );
    assert!(stopped.contains("\"accepted\":true"), "{stopped}");

    // Open sub-1's view and steer it; then back to main.
    // A person's pace between steps: the UI document goes out once per
    // tick, and a view opened and closed inside one is never drawn.
    let pause = || std::thread::sleep(Duration::from_millis(600));
    let switched = control(
        json!({ "t": "ui.intent", "node": "tasks", "action": "view.switch", "value": { "agent": "sub-1" } }),
    );
    assert!(switched.contains("\"accepted\":true"), "{switched}");
    pause();
    let steered = send("only the colour's hex code");
    assert!(
        steered.contains("\"delivered\"") || steered.contains("\"queued\""),
        "into sub-1's inbox: {steered}"
    );
    pause();
    let back = control(
        json!({ "t": "ui.intent", "node": "tasks", "action": "view.switch", "value": { "agent": "main" } }),
    );
    assert!(back.contains("\"accepted\":true"), "{back}");

    // Every agent ended, and main settled after them. Main is busy for most
    // of this (`hello`, then each report), so the reports join its run: the
    // idle route is `run -p`'s and the pipe's test above.
    until(
        &seen,
        Duration::from_secs(60),
        "every agent ended, main settled after them",
        |s| {
            let ended = |id: &str, state: &str| {
                s.lines().any(|l| {
                    l.contains("orrery.task")
                        && l.contains(&format!("\"agent\":\"{id}\""))
                        && l.contains(&format!("\"state\":\"{state}\""))
                })
            };
            let settled =
                s.matches("\"RUN_STARTED\"").count() == s.matches("\"RUN_FINISHED\"").count();
            ended("sub-1", "done") && ended("sub-2", "done") && ended("sub-3", "stopped") && settled
        },
    );
    let stdout = text_of(&seen);
    assert!(
        stdout.contains("sub-3 finished · cancelled"),
        "main's thread says sub-3 was stopped: {stdout}"
    );
    let views: Vec<Value> = stdout
        .lines()
        .map(frame)
        .filter(|f| f["type"] == "STATE_DELTA")
        .flat_map(|f| f["delta"].as_array().cloned().unwrap_or_default())
        .filter(|op| op["path"] == "/ui/nodes/agent-view" && op["value"]["el"] == "agentview")
        .map(|op| op["value"]["props"].clone())
        .collect();
    assert!(
        views.first().is_some_and(|v| v["name"] == "sub-1"),
        "sub-1's view was drawn: {stdout}"
    );
    assert!(
        views.iter().any(|v| v["items"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["text"] == "only the colour's hex code"))),
        "the steer is in its view: {views:?}"
    );
    assert!(
        stdout.contains("to sub-1"),
        "the input's label named it: {stdout}"
    );

    let session = served.session.clone();
    watching.store(false, std::sync::atomic::Ordering::SeqCst);
    drop(served);
    let thread = show(home.path(), dir.path(), &session, &[]);
    assert!(
        thread.contains("a stop from the task list"),
        "main was told who stopped sub-3: {thread}"
    );
    for id in ["sub-1", "sub-2", "sub-3"] {
        assert_eq!(
            thread.matches(&format!("[{id} finished")).count(),
            1,
            "{id} reported once: {thread}"
        );
    }
    let sub1 = show(home.path(), dir.path(), &session, &["--agent", "sub-1"]);
    assert!(
        sub1.contains("only the colour's hex code"),
        "the steer is in sub-1's thread: {sub1}"
    );
}

/// Esc with main idle (item 56): the sub-agents its last run started are
/// still working, and a `turn.cancel` naming that run stops them all.
#[test]
fn esc_with_main_idle_stops_its_working_sub_agents() {
    const PASS_MS: u64 = 8000;
    let home = home_with("");
    let dir = common::workspace();
    let passes = [spawning(dir.path(), &THREE), saying(dir.path(), PASS_MS)];
    let refs: Vec<&str> = passes.iter().map(String::as_str).collect();
    let served = serve(home.path(), dir.path(), &refs);
    let ws = dir.path().display().to_string();
    let (seen, watching, _) = watch(home.path(), &ws, &served.pipe);
    let control = |mut body: Value| {
        body["id"] = json!(orrery_proto::ReqId::new().to_string());
        body["session"] = json!(served.session);
        post_control(&served.http, &body)
    };
    let first = control(
        json!({ "t": "run.send", "input": { "text": "Run three sub-agents" }, "target": "steer" }),
    );
    assert!(first.contains("\"started\""), "{first}");
    until(
        &seen,
        Duration::from_secs(30),
        "main's run ends while they work",
        |s| s.contains("RUN_FINISHED"),
    );
    let run = text_of(&seen)
        .lines()
        .map(frame)
        .find(|f| f["type"] == "RUN_FINISHED")
        .and_then(|f| f["runId"].as_str().map(str::to_owned))
        .expect("the run's id");
    let stopped_at = Instant::now();
    let cancel = control(json!({ "t": "turn.cancel", "turn": run }));
    assert!(cancel.contains("200 OK"), "{cancel}");
    until(
        &seen,
        Duration::from_secs(30),
        "every sub-agent stopped",
        |s| {
            THREE.iter().enumerate().all(|(i, _)| {
                s.lines().any(|l| {
                    l.contains("orrery.task")
                        && l.contains(&format!("\"agent\":\"sub-{}\"", i + 1))
                        && l.contains("\"state\":\"stopped\"")
                })
            })
        },
    );
    assert!(
        stopped_at.elapsed() < Duration::from_millis(PASS_MS / 2),
        "stopped by the cancel, not run out: {:?}",
        stopped_at.elapsed()
    );
    watching.store(false, std::sync::atomic::Ordering::SeqCst);
    drop(served);
}
