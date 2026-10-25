//! Decision 0019, through the binary: a priced model's cost reaches every
//! place a person reads it, an unpriced one says so and what key prices it,
//! and every run says which session it was and how to resume it.
//!
//! No model, no network: the `text-turn` fixture reports 812 tokens in and
//! 11 out, and `[prices.fixture]` prices the fixture's model.

mod common;

use std::path::Path;

use common::stream;

fn run(home: &Path, ws: &Path, rest: &[&str]) -> std::process::Output {
    let mut argv = vec![
        "--workspace".to_owned(),
        ws.display().to_string(),
        "--state-dir".to_owned(),
        ws.join(".state").display().to_string(),
        "--provider".to_owned(),
        format!("fixture:{}", stream("text-turn.jsonl").display()),
    ];
    argv.extend(rest.iter().map(|s| (*s).to_owned()));
    std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(&argv)
        .env("COLUMNS", "100")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

fn home_with(config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temporary home");
    std::fs::create_dir_all(dir.path().join(".orrery")).expect("the user directory");
    std::fs::write(dir.path().join(".orrery/config.toml"), config).expect("the user config");
    dir
}

/// $1 in, $2 out, per million: 812 × 1 + 11 × 2 = 834 micro-USD.
const PRICED: &str = "\
[prices.fixture]
inputPerMillion = 1000000
outputPerMillion = 2000000
";

/// The session id the stderr line names.
fn session_of(stderr: &str) -> String {
    let line = stderr
        .lines()
        .find(|l| l.starts_with("session "))
        .unwrap_or_else(|| panic!("no session line:\n{stderr}"));
    line.split_whitespace().nth(1).expect("an id").to_owned()
}

#[test]
fn a_priced_run_prints_its_cost_its_session_and_how_to_resume() {
    let home = home_with(PRICED);
    let ws = tempfile::tempdir().unwrap();
    let out = run(home.path(), ws.path(), &["run", "-p", "hi"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(
        stdout.contains("three crates"),
        "stdout is the answer: {stdout}"
    );
    assert!(!stdout.contains("resume"), "and only the answer: {stdout}");
    assert!(
        stderr.contains("$0.0008"),
        "a cost under a cent keeps its digits: {stderr}"
    );
    assert!(stderr.contains("823 tokens"), "{stderr}");
    let id = session_of(&stderr);
    assert!(
        stderr.contains(&format!("resume: orrery --resume {id}")),
        "{stderr}"
    );

    // The id resumes: `--resume` takes it.
    let again = run(
        home.path(),
        ws.path(),
        &["--resume", &id, "run", "-p", "again"],
    );
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    assert_eq!(
        session_of(&String::from_utf8_lossy(&again.stderr)),
        id,
        "the same session"
    );

    // And the telemetry line has what it cost.
    let telemetry = run(home.path(), ws.path(), &["telemetry", "-n", "5"]);
    let text = String::from_utf8_lossy(&telemetry.stdout);
    assert!(
        text.contains("cost=$0.0008"),
        "{text}\n{}",
        String::from_utf8_lossy(&telemetry.stderr)
    );
}

#[test]
fn json_stays_ag_ui_with_the_cost_in_run_finished_and_the_session_on_stderr() {
    let home = home_with(PRICED);
    let ws = tempfile::tempdir().unwrap();
    let out = run(home.path(), ws.path(), &["run", "-p", "hi", "--json"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    let frames = common::jsonl(&out.stdout);
    for f in &frames {
        assert!(
            f.pointer("/metadata/orrery/seq").is_some(),
            "every frame is AG-UI with a seq: {f}"
        );
    }
    let finished = frames
        .iter()
        .find(|f| f["type"] == "RUN_FINISHED")
        .expect("the run finished");
    assert_eq!(finished["result"]["micro_usd"], 834, "{finished}");
    let id = session_of(&stderr);
    assert!(
        stderr.contains(&format!("orrery --resume {id}")),
        "{stderr}"
    );
}

#[test]
fn an_unpriced_model_is_a_dash_and_names_the_key_that_prices_it() {
    let home = home_with("");
    let ws = tempfile::tempdir().unwrap();
    let out = run(home.path(), ws.path(), &["run", "-p", "hi"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(stderr.contains("$ —"), "never a guess: {stderr}");
    assert!(
        stderr.contains("[prices.\"fixture\"]"),
        "says what to set: {stderr}"
    );
}
