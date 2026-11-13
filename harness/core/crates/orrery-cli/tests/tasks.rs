//! Plan 32 part D (decision 0027) through the binary, with the fixture
//! provider. Non-interactive: the model starts a process with `tasks.start`,
//! lists it and stops it (`run -p --json`); one it leaves running dies when
//! `run -p` exits. Down a pipe, `/tasks` is `tasks.list`'s command.

mod common;

use std::path::Path;
use std::time::Duration;

use common::{args, base, orrery_with_stdin};

/// Run the binary with a home whose user layer allows every process start:
/// the floor asks, and `run -p` refuses an ask.
fn orrery(args: &[String]) -> std::process::Output {
    let home = common::home_with("[permissions]\nallow = [\"spawn(*)\"]\n");
    common::orrery_in(home.path(), args)
}

/// A command that says `tick` about once a second, from a child of the
/// shell, until its tree is killed.
fn ticking() -> &'static str {
    if cfg!(windows) {
        "for /L %i in (1,1,600) do @(echo tick & ping -n 2 127.0.0.1 > nul)"
    } else {
        "while true; do echo tick; sleep 1; done"
    }
}

/// A pass that calls `tool` with `input`, written into `dir`.
fn calling(dir: &Path, n: u32, tool: &str, input: &serde_json::Value) -> String {
    let path = dir.join(format!("call-{n}.jsonl"));
    let call = format!("0192f3a0-0000-7000-8000-0000000000{n:02}");
    let fragment = serde_json::to_string(&input.to_string()).unwrap();
    std::fs::write(
        &path,
        format!(
            "{{\"t\":\"started\",\"id\":\"msg_{n}\"}}\n\
             {{\"t\":\"tool-use-start\",\"call\":\"{call}\",\"name\":\"{tool}\"}}\n\
             {{\"t\":\"tool-use-delta\",\"call\":\"{call}\",\"json_fragment\":{fragment}}}\n\
             {{\"t\":\"tool-use-end\",\"call\":\"{call}\"}}\n\
             {{\"t\":\"done\",\"stop\":\"tool-use\"}}\n"
        ),
    )
    .unwrap();
    path.display().to_string()
}

/// Every `orrery.task` row on stdout, in order.
fn task_events(stdout: &[u8]) -> Vec<serde_json::Value> {
    common::jsonl(stdout)
        .into_iter()
        .filter(|e| e["type"] == "CUSTOM" && e["name"] == "orrery.task")
        .map(|e| e["value"].clone())
        .collect()
}

/// Every tool result's text on stdout, in order.
fn results(stdout: &[u8]) -> Vec<String> {
    common::jsonl(stdout)
        .into_iter()
        .filter(|e| e["type"] == "TOOL_CALL_RESULT")
        .map(|e| e.to_string())
        .collect()
}

/// A killed tree stops writing: its log does not grow any more.
fn assert_gone(log: &str) {
    std::thread::sleep(Duration::from_millis(500));
    let len = || std::fs::metadata(log).map(|m| m.len()).unwrap_or(0);
    let before = len();
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(len(), before, "the tree still writes to {log}");
}

/// `run -p --json`: the model starts a dev server, lists it and stops it;
/// every change is an `orrery.task` event, and the tree is gone.
#[test]
fn the_model_starts_lists_and_stops_a_process() {
    let dir = common::workspace();
    let start = calling(
        dir.path(),
        1,
        "tasks.start",
        &serde_json::json!({ "command": ticking(), "port": 5173 }),
    );
    // A real second between start and stop, so the child has said `tick`:
    // the fixture turns are faster than a shell starts.
    let wait = calling(
        dir.path(),
        4,
        "builtin.bash",
        &serde_json::json!({ "command": if cfg!(windows) { "ping -n 2 127.0.0.1" } else { "sleep 1" } }),
    );
    let list = calling(dir.path(), 2, "tasks.list", &serde_json::json!({}));
    let stop = calling(
        dir.path(),
        3,
        "tasks.stop",
        &serde_json::json!({ "id": "t1" }),
    );
    let base = base(
        dir.path(),
        &[&start, &wait, &list, &stop, "text-turn.jsonl"],
    );
    let out = orrery(&args(
        &base,
        &["run", "-p", "start the dev server", "--json"],
    ));
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let events = task_events(&out.stdout);
    let states: Vec<&str> = events
        .iter()
        .map(|e| e["state"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(states, ["running", "stopped"], "{events:?}");
    assert_eq!(events[0]["id"], "t1");
    assert_eq!(events[0]["kind"], "process");
    assert_eq!(events[0]["port"], 5173);
    let results = results(&out.stdout);
    assert!(results[0].contains("started t1"), "{results:?}");
    assert!(
        results[2].contains("t1")
            && results[2].contains("running")
            && results[2].contains("port 5173"),
        "{results:?}"
    );
    assert!(results[3].contains("stopped t1"), "{results:?}");
    let log = events[0]["log"].as_str().expect("a log").to_owned();
    assert!(
        std::fs::read_to_string(&log).is_ok_and(|l| l.contains("tick")),
        "its output is in {log}"
    );
    assert_gone(&log);
}

/// A process the model leaves running belongs to the session: `run -p`
/// exiting ends the session, and its tree with it.
#[test]
fn a_process_left_running_dies_when_run_exits() {
    let dir = common::workspace();
    let start = calling(
        dir.path(),
        1,
        "tasks.start",
        &serde_json::json!({ "command": ticking() }),
    );
    // The answer waits a moment, so the watcher has printed before the run
    // ends and takes it down: a fast run would otherwise beat `cmd` starting.
    let slow = dir.path().join("slow-text.jsonl");
    std::fs::write(
        &slow,
        "{\"t\":\"started\",\"id\":\"msg_slow\",\"delay_ms\":1500}
         {\"t\":\"text-delta\",\"text\":\"Started.\"}
         {\"t\":\"done\",\"stop\":\"end-turn\"}
",
    )
    .unwrap();
    let base = base(dir.path(), &[&start, &slow.display().to_string()]);
    let out = orrery(&args(&base, &["run", "-p", "start the watcher", "--json"]));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let events = task_events(&out.stdout);
    assert_eq!(
        events.len(),
        1,
        "started, and still running when the run ended: {events:?}"
    );
    let log = events[0]["log"].as_str().expect("a log").to_owned();
    assert!(
        std::fs::read_to_string(&log).is_ok_and(|l| l.contains("tick")),
        "it ran: {log} holds {:?}; events {events:?}",
        std::fs::read_to_string(&log)
    );
    assert_gone(&log);
}

/// Down a pipe, `/tasks` is `tasks.list`'s command and prints; `/tasks stop`
/// with an id nothing has is refused, in words.
#[test]
fn tasks_down_a_pipe_prints_the_list() {
    let dir = common::workspace();
    let base = base(dir.path(), &["text-turn.jsonl"]);
    // One command per pipe: a second one sent before the first is done is
    // refused as busy, as every command down a pipe is.
    let out = orrery_with_stdin(&base, "/tasks\n");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("no tasks"), "{text}");
    let out = orrery_with_stdin(&base, "/tasks stop t9\n");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("no task `t9`"), "{text}");
}
