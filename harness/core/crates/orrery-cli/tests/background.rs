//! Plan 34 part B (decision 0032 §1), through the binary: a sub-agent runs in
//! the background. Main does not wait for it; its report reaches main — as a
//! run of its own when main is idle, or joining main's run in flight — and
//! main answers it. Non-interactive: `run -p` stays open until then, and
//! `serve` does the same for a client that asked over the pipe.
//!
//! Which of main's passes and the sub-agent's first pass comes first is not
//! fixed (they race for the fixture's passes), so the tests assert what holds
//! either way: the report is announced, main answers after it, and nothing is
//! left running.

mod common;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{args, base, home_with, orrery_in};

const RELAYED: &str = "sub-1 counted three crates.";

fn write(dir: &Path, name: &str, lines: &[String]) -> String {
    let path = dir.join(name);
    std::fs::write(&path, format!("{}\n", lines.join("\n"))).unwrap();
    path.display().to_string()
}

/// Main's first pass: one sub-agent. Then the brief, a quick answer, and
/// a slow one — the slow one is repeated for every pass after it.
fn streams(dir: &Path) -> Vec<String> {
    let input = serde_json::json!({ "tasks": ["count the crates"] }).to_string();
    let call = "0192f3a0-0000-7000-8000-0000000000b1";
    let spawn = write(
        dir,
        "spawn.jsonl",
        &[
            r#"{"t":"started","id":"msg_spawn"}"#.to_owned(),
            format!(r#"{{"t":"tool-use-start","call":"{call}","name":"spawn_agents"}}"#),
            format!(
                r#"{{"t":"tool-use-delta","call":"{call}","json_fragment":{}}}"#,
                serde_json::to_string(&input).unwrap()
            ),
            format!(r#"{{"t":"tool-use-end","call":"{call}"}}"#),
            r#"{"t":"done","stop":"tool-use"}"#.to_owned(),
        ],
    );
    let slow = write(
        dir,
        "slow.jsonl",
        &[
            r#"{"t":"started","id":"msg_slow","delay_ms":1200}"#.to_owned(),
            format!(r#"{{"t":"text-delta","text":"{RELAYED}"}}"#),
            r#"{"t":"done","stop":"end-turn"}"#.to_owned(),
        ],
    );
    vec![
        spawn,
        "text-turn.jsonl".to_owned(),
        "text-turn.jsonl".to_owned(),
        slow,
    ]
}

/// `run -p --json` ends only once the sub-agent has reported and main has
/// answered: the report is announced in main's thread, main's last words
/// come after it, and every run that started finished.
#[test]
fn run_p_stays_open_until_the_report_is_answered() {
    let home = home_with("");
    let dir = common::workspace();
    let passes = streams(dir.path());
    let refs: Vec<&str> = passes.iter().map(String::as_str).collect();
    let base = base(dir.path(), &refs);
    let out = orrery_in(
        home.path(),
        &args(
            &base,
            &["run", "-p", "in a sub-agent, count the crates", "--json"],
        ),
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    assert!(
        stdout.contains("in the background"),
        "the spawn says so: {stdout}"
    );
    assert!(
        !stdout.contains("\"wait_for\""),
        "main did not wait: {stdout}"
    );
    let announced = stdout
        .find("sub-1 finished · completed")
        .unwrap_or_else(|| panic!("announced: {stdout}"));
    let answered = stdout
        .rfind(RELAYED)
        .unwrap_or_else(|| panic!("main answered: {stdout}"));
    assert!(
        answered > announced,
        "main's answer comes after the report: {stdout}"
    );
    let started = stdout.matches("\"RUN_STARTED\"").count();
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

    // Without --json, the answer is main's last words.
    let out = orrery_in(
        home.path(),
        &args(&base, &["run", "-p", "in a sub-agent, count the crates"]),
    );
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), RELAYED);
}

/// `serve`: a client asks over the pipe; its run ends without waiting for
/// the sub-agent, and the report still reaches main, which answers it — with
/// no client attached.
#[test]
fn serve_carries_the_report_to_main_without_a_client() {
    let home = home_with("");
    let dir = common::workspace();
    let passes = streams(dir.path());
    let refs: Vec<&str> = passes.iter().map(String::as_str).collect();
    let mut serve_args = base(dir.path(), &refs);
    serve_args.push("serve".to_owned());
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
    let mut out = BufReader::new(serve.stdout.take().unwrap());
    let mut pipe = String::new();
    out.read_line(&mut pipe).unwrap();
    let pipe = pipe.trim().to_owned();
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

    let ws = dir.path().display().to_string();
    let asked = orrery_in(
        home.path(),
        &[
            "--workspace",
            &ws,
            "attach",
            &pipe,
            "--ui",
            "json",
            "-p",
            "in a sub-agent, count the crates",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect::<Vec<_>>(),
    );
    let first = String::from_utf8_lossy(&asked.stdout);
    assert!(
        first.contains("RUN_FINISHED"),
        "the client saw its run end: {first}"
    );
    assert!(first.contains("in the background"), "{first}");

    // With nobody attached, main's thread gets the report and the answer.
    let state = dir.path().join(".orrery").display().to_string();
    let started = Instant::now();
    let thread = loop {
        let shown = orrery_in(
            home.path(),
            &[
                "--workspace",
                &ws,
                "--state-dir",
                &state,
                "session",
                "show",
                &session,
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .collect::<Vec<_>>(),
        );
        let text = String::from_utf8_lossy(&shown.stdout).into_owned();
        let answered = text
            .find("[sub-1 finished")
            .is_some_and(|at| text[at..].contains(RELAYED));
        if answered {
            break text;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the report never reached main:\n{text}"
        );
        std::thread::sleep(Duration::from_millis(250));
    };
    assert_eq!(
        thread.matches("[sub-1 finished").count(),
        1,
        "once: {thread}"
    );
    // The process this test started, by its own handle.
    let _ = serve.kill();
    let _ = serve.wait();
}
