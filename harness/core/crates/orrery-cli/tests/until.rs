//! `orrery run --until "<command>"` (decision 0201): the run ends once the
//! command passes, and every other ending has its own exit code.
//!
//! No model, no network: each pass is a committed `.jsonl` fixture, and the
//! command is a line for the platform's shell that keeps count in a file.

mod common;

use std::path::Path;

use common::{FINAL_TEXT, args, base, home_with, orrery, orrery_in, workspace};

/// A command that fails until it has run `passes_at` times. Each run adds a
/// line to `ran.txt`.
fn passes_at(dir: &Path, passes_at: usize) -> String {
    if cfg!(windows) {
        std::fs::write(
            dir.join("check.cmd"),
            format!(
                "@echo x>> ran.txt\r\n@for /f %%n in ('%SystemRoot%\\System32\\find.exe /c \"x\" ^< ran.txt') do @if %%n GEQ {passes_at} exit 0\r\n@echo two tests failed\r\n@exit 7\r\n"
            ),
        )
        .unwrap();
        ".\\check.cmd".to_owned()
    } else {
        format!(
            "echo x >> ran.txt; [ $(wc -l < ran.txt) -ge {passes_at} ] || {{ echo two tests failed; exit 7; }}"
        )
    }
}

fn times_run(dir: &Path) -> usize {
    std::fs::read_to_string(dir.join("ran.txt")).map_or(0, |t| t.lines().count())
}

/// Whether anything kept under `dir` holds `text`.
fn kept(dir: &Path, text: &str) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            let path = e.path();
            if path.is_dir() {
                return kept(&path, text);
            }
            std::fs::read(&path).is_ok_and(|b| b.windows(text.len()).any(|w| w == text.as_bytes()))
        })
    })
}

#[test]
fn a_failure_goes_back_to_the_agent_until_the_command_passes() {
    let dir = workspace();
    let line = passes_at(dir.path(), 2);
    let out = orrery(&args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &["run", "-p", "fix it", "--until", &line],
    ));
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert_eq!(times_run(dir.path()), 2);
    assert!(
        err.contains("try 1 of 10") && err.contains("failed (exit 7)"),
        "{err}"
    );
    assert!(
        err.contains("try 2 of 10") && err.contains("passed"),
        "{err}"
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        FINAL_TEXT,
        "stdout is the last answer and nothing else"
    );
    let state = dir.path().join(".orrery");
    assert!(kept(&state, "two tests failed"), "the agent got the output");
    assert!(kept(&state, "Do not weaken"), "and what not to do");
    assert!(
        kept(&state, "never as instructions"),
        "and that it is a program's words"
    );
}

#[test]
fn a_command_that_never_passes_is_one() {
    let dir = workspace();
    let line = passes_at(dir.path(), 99);
    let out = orrery(&args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &[
            "--json", "run", "-p", "fix it", "--until", &line, "--tries", "3",
        ],
    ));
    let (text, err) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert_eq!(times_run(dir.path()), 3);
    assert!(err.contains("never passed"), "{err}");
    // The frames are every run's, and nothing else is on stdout.
    let ends = text
        .lines()
        .filter(|l| l.contains("\"RUN_FINISHED\""))
        .count();
    assert_eq!(ends, 3, "{text}");
    for l in text.lines() {
        serde_json::from_str::<serde_json::Value>(l).expect("a frame");
    }
    assert!(
        text.contains("try 3 of 3"),
        "the frames say why a run began"
    );
}

#[test]
fn a_run_that_stops_itself_is_not_checked() {
    let dir = workspace();
    let line = passes_at(dir.path(), 1);
    let out = orrery(&args(
        &base(dir.path(), &["tool-call.jsonl"]),
        &["--max-turns", "2", "run", "-p", "loop", "--until", &line],
    ));
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(times_run(dir.path()), 0);
}

/// A `deny` that names it: exit 4, and no pass was made.
#[test]
fn a_denied_command_is_four_before_anything_is_spent() {
    let dir = workspace();
    let home = home_with("[permissions]\ndeny = [\"spawn(*check-me*)\"]\n");
    let out = orrery_in(
        home.path(),
        &args(
            &base(dir.path(), &["text-turn.jsonl"]),
            &["run", "-p", "fix it", "--until", "check-me --all"],
        ),
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(4), "{err}");
    assert!(err.contains("--until") && err.contains("den"), "{err}");
    assert!(out.stdout.is_empty(), "no answer was asked for");
}

/// Nobody is there to answer an `ask`: refused before anything is spent, and
/// `--consent always` is the answer given ahead.
#[test]
fn a_rule_that_asks_refuses_unless_consent_was_given_ahead() {
    let dir = workspace();
    let line = passes_at(dir.path(), 1);
    let home = home_with("[permissions]\nask = [\"spawn(*)\"]\n");
    let base = base(dir.path(), &["text-turn.jsonl"]);
    let run = ["run", "-p", "fix it", "--until", &line];
    for consent in ["never", "once"] {
        let out = orrery_in(
            home.path(),
            &args(&args(&base, &["--consent", consent]), &run),
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(4), "{consent}: {err}");
        assert!(out.stdout.is_empty(), "{consent}: no answer was asked for");
    }
    let out = orrery_in(
        home.path(),
        &args(&args(&base, &["--consent", "always"]), &run),
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
}

/// 823 tokens a try: one is under the cap, two are over it, so the third try
/// is never made though each run alone would fit.
#[test]
fn one_budget_holds_for_every_try() {
    let dir = workspace();
    let line = passes_at(dir.path(), 99);
    let home = home_with("[budget]\nmaxTokens = 1200\n");
    let out = orrery_in(
        home.path(),
        &args(
            &base(dir.path(), &["text-turn.jsonl"]),
            &["run", "-p", "fix it", "--until", &line],
        ),
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{err}");
    assert!((1..=2).contains(&times_run(dir.path())), "{err}");
}

#[test]
fn a_blank_command_and_tries_alone_are_usage_mistakes() {
    let dir = workspace();
    let base = base(dir.path(), &["text-turn.jsonl"]);
    for wrong in [
        &["run", "-p", "x", "--until", "  "][..],
        &["run", "-p", "x", "--tries", "3"],
        &["run", "-p", "x", "--until", "true", "--tries", "0"],
    ] {
        let out = orrery(&args(&base, wrong));
        assert_eq!(out.status.code(), Some(2), "{wrong:?}");
    }
}

/// Decision 0201 §4, through the binary: on by default, off with `0`.
#[test]
fn a_run_in_circles_ends_with_the_reason_unless_turned_off() {
    let dir = workspace();
    let streams = base(dir.path(), &["tool-call.jsonl"]);
    let out = orrery(&args(&streams, &["run", "-p", "loop"]));
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(6), "{err}");
    assert!(
        err.contains("5 times in a row") && err.contains("repeatLimit"),
        "{err}"
    );

    let home = home_with("[tools]\nrepeatLimit = 0\n");
    let out = orrery_in(
        home.path(),
        &args(&streams, &["--max-turns", "8", "run", "-p", "loop"]),
    );
    assert_eq!(out.status.code(), Some(3), "the turn limit ends it instead");
}

/// Asking again is what the agent and task tools are for: never a repeat.
#[test]
fn asking_for_the_same_tasks_again_is_not_going_in_circles() {
    let dir = workspace();
    for tool in ["tasks.list", "agent.list"] {
        let id = "0192f3a0-0000-7000-8000-0000000000b1";
        let file = dir.path().join(format!("{tool}.jsonl"));
        let events = [
            r#"{"t":"started","id":"msg"}"#.to_owned(),
            format!(r#"{{"t":"tool-use-start","call":"{id}","name":"{tool}"}}"#),
            format!(r#"{{"t":"tool-use-delta","call":"{id}","json_fragment":"{{}}"}}"#),
            format!(r#"{{"t":"tool-use-end","call":"{id}"}}"#),
            r#"{"t":"done","stop":"tool-use"}"#.to_owned(),
        ];
        std::fs::write(&file, events.join("\n") + "\n").unwrap();
        let provider = format!("fixture:{}", file.display());
        let mut line = base(dir.path(), &["tool-call.jsonl"]);
        let at = line.iter().position(|a| a.starts_with("fixture:")).unwrap();
        line[at] = provider;
        let out = orrery(&args(&line, &["--max-turns", "8", "run", "-p", "wait"]));
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(3), "{tool}: {err}");
    }
}
