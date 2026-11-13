//! Plan 33 part A through the binary, with the fixture provider: a shell
//! line reaches the shell as written (on Windows, `cmd /C` without the C
//! runtime's escaping), a timeout is its own outcome with the output so far,
//! and a background task's line gets the same treatment. `run -p --json`.

mod common;

use std::path::Path;

use common::{args, base};

/// The floor asks before a process starts and `run -p` refuses an ask, so
/// these runs allow it in a user layer.
const ALLOW_SPAWN: &str = "[permissions]\nallow = [\"spawn(*)\"]\n";

/// Run the binary with a home whose user layer allows every process start.
fn orrery(args: &[String]) -> std::process::Output {
    let home = common::home_with(ALLOW_SPAWN);
    common::orrery_in(home.path(), args)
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

/// Every tool result on stdout, in order, as the event's own JSON.
fn results(stdout: &[u8]) -> Vec<serde_json::Value> {
    common::jsonl(stdout)
        .into_iter()
        .filter(|e| e["type"] == "TOOL_CALL_RESULT")
        .collect()
}

/// A result's text: the event's content, or the `text` inside it when the
/// content is the tool's JSON value.
fn text(result: &serde_json::Value) -> String {
    let content = match &result["content"] {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    serde_json::from_str::<serde_json::Value>(&content)
        .ok()
        .and_then(|v| v["text"].as_str().map(str::to_owned))
        .unwrap_or(content)
}

/// Session `01a0e778`: `echo "hello"` printed `\"hello\"`. The model's line
/// reaches the shell as written.
#[test]
fn bash_passes_the_line_as_written() {
    let dir = common::workspace();
    let echo = calling(
        dir.path(),
        1,
        "builtin.bash",
        &serde_json::json!({ "command": "echo \"hello\"" }),
    );
    let base = base(dir.path(), &[&echo, "text-turn.jsonl"]);
    let out = orrery(&args(&base, &["run", "-p", "say hello", "--json"]));
    let all = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{all}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let results = results(&out.stdout);
    assert_eq!(results.len(), 1, "{all}");
    let said = text(&results[0]);
    if cfg!(windows) {
        assert!(said.contains("\"hello\""), "cmd echoes the quotes: {said}");
        assert!(
            !said.contains("\\\"hello\\\""),
            "no C-runtime escaping: {said}"
        );
    } else {
        assert!(said.contains("hello"), "{said}");
    }
}

/// PowerShell through `bash` on Windows gets its script whole.
#[cfg(windows)]
#[test]
fn bash_reaches_powershell_with_its_script() {
    let dir = common::workspace();
    let ps = calling(
        dir.path(),
        1,
        "builtin.bash",
        &serde_json::json!({ "command": "powershell -NoProfile -Command \"$x=1; $x\"" }),
    );
    let base = base(dir.path(), &[&ps, "text-turn.jsonl"]);
    let out = orrery(&args(&base, &["run", "-p", "run a script", "--json"]));
    let all = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{all}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let results = results(&out.stdout);
    assert_eq!(results.len(), 1, "{all}");
    let said = text(&results[0]);
    assert!(
        said.lines().any(|l| l.trim() == "1"),
        "PowerShell ran `$x=1; $x`: {said}"
    );
}

/// A command past its `timeout_ms` comes back timed out, with what it printed
/// and the hint — never `truncated, 0 bytes`.
#[test]
fn a_bash_timeout_says_so_with_the_output_so_far() {
    let dir = common::workspace();
    let line = if cfg!(windows) {
        "echo before& ping -n 30 127.0.0.1 > NUL"
    } else {
        "echo before; sleep 30"
    };
    let slow = calling(
        dir.path(),
        1,
        "builtin.bash",
        &serde_json::json!({ "command": line, "timeout_ms": 2000 }),
    );
    let base = base(dir.path(), &[&slow, "text-turn.jsonl"]);
    let started = std::time::Instant::now();
    let out = orrery(&args(&base, &["run", "-p", "wait", "--json"]));
    let all = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{all}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(25),
        "the timeout held"
    );
    let results = results(&out.stdout);
    assert_eq!(results.len(), 1, "{all}");
    let said = text(&results[0]);
    assert!(said.contains("timed out after 2s"), "{said}");
    assert!(said.contains("before"), "the output so far: {said}");
    assert!(said.contains("timeout_ms"), "the hint: {said}");
    assert!(!said.contains("truncated"), "{said}");
}

/// Decision 0032 §3 through the binary: `[budget] toolTimeoutMs` is the
/// wall clock of a call that names none, and `timeout_ms` may lengthen one
/// call past it. (The 300 s default itself is asserted in the kernel and in
/// `orrery_harness::config`; a real 5-minute wait has no place in a test.)
#[test]
fn tool_timeout_comes_from_config_and_timeout_ms_may_lengthen_it() {
    let home = common::home_with(&format!("[budget]\ntoolTimeoutMs = 1500\n\n{ALLOW_SPAWN}"));

    // The configured wall clock, when the call names none.
    let dir = common::workspace();
    let line = if cfg!(windows) {
        "echo before& ping -n 30 127.0.0.1 > NUL"
    } else {
        "echo before; sleep 30"
    };
    let slow = calling(
        dir.path(),
        1,
        "builtin.bash",
        &serde_json::json!({ "command": line }),
    );
    let b1 = base(dir.path(), &[&slow, "text-turn.jsonl"]);
    let out = common::orrery_in(home.path(), &args(&b1, &["run", "-p", "wait", "--json"]));
    let all = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{all}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let found = results(&out.stdout);
    assert_eq!(found.len(), 1, "{all}");
    let said = text(&found[0]);
    assert!(
        said.contains("timed out after 1.5s"),
        "the configured wall clock: {said}"
    );

    // A longer `timeout_ms` is honoured, not clamped to the configured 1.5 s.
    let dir = common::workspace();
    let line = if cfg!(windows) {
        "echo before& ping -n 4 127.0.0.1 > NUL& echo after"
    } else {
        "echo before; sleep 3; echo after"
    };
    let longer = calling(
        dir.path(),
        1,
        "builtin.bash",
        &serde_json::json!({ "command": line, "timeout_ms": 30_000 }),
    );
    let b2 = base(dir.path(), &[&longer, "text-turn.jsonl"]);
    let out = common::orrery_in(home.path(), &args(&b2, &["run", "-p", "wait", "--json"]));
    let all = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{all}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let found = results(&out.stdout);
    assert_eq!(found.len(), 1, "{all}");
    let said = text(&found[0]);
    assert!(
        said.contains("after") && !said.contains("timed out"),
        "it ran to the end: {said}"
    );

    // A misspelt key fails at load, naming the key it meant.
    let typo = common::home_with("[budget]\ntoolTimeoutMS = 1500\n");
    let dir = common::workspace();
    let b3 = base(dir.path(), &["text-turn.jsonl"]);
    let out = common::orrery_in(typo.path(), &args(&b3, &["run", "-p", "hi", "--json"]));
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success(), "a typo does not run: {err}");
    assert!(
        err.contains("toolTimeoutMS") && err.contains("toolTimeoutMs"),
        "{err}"
    );
    assert!(err.contains("config.toml"), "the file: {err}");
}

/// `tasks.start` hands its line over the same way, and `tasks.list` says
/// where its log is.
#[test]
fn a_task_line_is_passed_as_written_and_listed_with_its_log() {
    let dir = common::workspace();
    let start = calling(
        dir.path(),
        1,
        "tasks.start",
        &serde_json::json!({ "command": "echo \"from a task\"" }),
    );
    // A real second before the turn ends, or the session exiting kills the task
    // before cmd has written: the fixture turns are faster than a shell starts.
    let wait = calling(
        dir.path(),
        3,
        "builtin.bash",
        &serde_json::json!({ "command": if cfg!(windows) { "ping -n 2 127.0.0.1" } else { "sleep 1" } }),
    );
    let list = calling(dir.path(), 2, "tasks.list", &serde_json::json!({}));
    let base = base(dir.path(), &[&start, &wait, &list, "text-turn.jsonl"]);
    let out = orrery(&args(&base, &["run", "-p", "start it", "--json"]));
    let all = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{all}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let results = results(&out.stdout);
    assert_eq!(results.len(), 3, "{all}");
    let listed = text(&results[2]);
    let log = listed
        .split("log ")
        .nth(1)
        .map(|rest| {
            rest.lines()
                .next()
                .unwrap_or_default()
                .trim()
                .trim_end_matches('"')
                .to_owned()
        })
        .unwrap_or_else(|| panic!("tasks.list names the log: {listed}"));
    let log = log.replace("\\\\", "\\");
    let mut written = String::new();
    for _ in 0..50 {
        written = std::fs::read_to_string(&log).unwrap_or_default();
        if !written.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if cfg!(windows) {
        assert!(
            written.contains("\"from a task\""),
            "the line reached cmd as written: {written:?} in {log}"
        );
    } else {
        assert!(written.contains("from a task"), "{written:?} in {log}");
    }
}

/// Plan 33 part A, the `!command` route: a person's shell line reaches the
/// shell as typed too, down a pipe — `!echo "hi"` prints `"hi"`, not the C
/// runtime's `\"hi\"`.
#[test]
fn a_persons_bang_line_reaches_the_shell_as_typed() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let dir = common::workspace();
    let home = common::sandbox_home();
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(base(dir.path(), &[]))
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(b"!echo \"hi\"\n")
        .expect("writable");
    let out = child.wait_with_output().expect("it finishes");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // The flow's surface, decoded: `$ echo "hi"`, then what it printed.
    let shown: String = common::jsonl(&out.stdout)
        .iter()
        .filter_map(|e| e["delta"].as_array().cloned())
        .flatten()
        .filter_map(|op| op["value"]["kind"]["value"].as_str().map(str::to_owned))
        .collect();
    let printed: Vec<&str> = shown.lines().collect();
    let echoed = if cfg!(windows) { "\"hi\"" } else { "hi" };
    assert_eq!(
        printed.get(1).copied(),
        Some(echoed),
        "the line ran as typed: {shown}"
    );
}
