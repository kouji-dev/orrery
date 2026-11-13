//! Plan 37 · `--consent` and the profile's `consent` reach the engine, and a
//! run with nobody to ask never hangs. Every run replays a committed fixture
//! stream; no network, no key.

mod common;

use std::path::Path;

use common::{args, base, home_with, orrery_in};

/// A user layer whose `ask` list stops writes into `docs/`, plus `extra`.
fn home(extra: &str) -> tempfile::TempDir {
    home_with(&format!(
        "{extra}\n[permissions]\nallow = [\"tool(*)\", \"read(./**)\", \"write(./**)\"]\nask = [\"write(./docs/**)\"]\n"
    ))
}

fn workspace() -> tempfile::TempDir {
    let ws = common::workspace();
    std::fs::create_dir_all(ws.path().join("docs")).unwrap();
    ws
}

/// The fixture turn that writes `docs/notes.md`, with the given extra flags.
fn run(home: &Path, ws: &Path, flags: &[&str]) -> std::process::Output {
    let mut argv = base(ws, &["tool-call-write-docs.jsonl", "text-turn.jsonl"]);
    argv.extend(flags.iter().map(|s| (*s).to_owned()));
    argv.extend(["run".to_owned(), "-p".to_owned(), "write it".to_owned()]);
    orrery_in(home, &argv)
}

fn written(ws: &Path) -> bool {
    ws.join("docs/notes.md").exists()
}

#[test]
fn run_denies_an_ask_at_once_by_default_and_does_not_hang() {
    let (h, ws) = (home(""), workspace());
    let out = run(h.path(), ws.path(), &[]);
    assert_eq!(
        out.status.code(),
        Some(4),
        "denied: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!written(ws.path()));
}

#[test]
fn consent_always_writes_without_asking() {
    let (h, ws) = (home(""), workspace());
    let out = run(h.path(), ws.path(), &["--consent", "always"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(written(ws.path()), "always allows the ask");
}

#[test]
fn consent_once_under_run_has_nobody_to_ask_and_says_so() {
    let (h, ws) = (home(""), workspace());
    let mut argv = base(
        ws.path(),
        &["tool-call-write-docs.jsonl", "text-turn.jsonl"],
    );
    argv.extend(["--consent", "once", "--json", "run", "-p", "write it"].map(str::to_owned));
    let out = orrery_in(h.path(), &argv);
    assert_eq!(out.status.code(), Some(4));
    assert!(!written(ws.path()));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("no attached client can answer consent"),
        "the denial names why: {stdout}"
    );
    assert!(
        !stdout.contains("consent.request"),
        "nothing was asked of nobody"
    );
}

/// The file alone does what the flag does (decision 0003).
#[test]
fn the_profiles_consent_key_is_the_flag() {
    let (h, ws) = (home("consent = \"always\""), workspace());
    let out = run(h.path(), ws.path(), &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(written(ws.path()));
}

#[test]
#[cfg_attr(
    not(windows),
    ignore = "off Windows the managed layer is one system file: run alone, in order (see test.yml)"
)]
fn a_managed_never_is_a_ceiling_a_flag_cannot_lift() {
    let (h, ws) = (home(""), workspace());
    let _managed = common::managed(h.path(), "consent = \"never\"\n");
    let out = run(h.path(), ws.path(), &["--consent", "always"]);
    assert_eq!(out.status.code(), Some(4));
    assert!(!written(ws.path()));
}

#[test]
fn a_bad_mode_names_the_choices() {
    let (h, ws) = (home(""), workspace());
    let out = run(h.path(), ws.path(), &["--consent", "sometimes"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    for word in ["always", "once", "never"] {
        assert!(err.contains(word), "{err}");
    }
    let _ = args;
}

/// `builtin.write` shows what it wrote the way an edit does: a `diff`
/// surface on the wire (the edit card's shape), a new file as every line
/// added from `-0,0`, and the same surface on the call's outcome.
#[test]
fn a_write_puts_its_diff_on_the_wire() {
    let (h, ws) = (home(""), workspace());
    let out = run(h.path(), ws.path(), &["--consent", "always", "--json"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let frames = common::jsonl(&out.stdout);
    let diffs: Vec<&serde_json::Value> = frames
        .iter()
        .filter(|f| f["type"] == "STATE_DELTA")
        .flat_map(|f| f["delta"].as_array().into_iter().flatten())
        .map(|op| &op["value"]["kind"])
        .filter(|k| k["t"] == "diff")
        .collect();
    assert_eq!(diffs.len(), 1, "one diff surface: {frames:#?}");
    assert!(
        diffs[0]["path"].as_str().unwrap().ends_with("notes.md"),
        "{}",
        diffs[0]
    );
    assert_eq!(
        diffs[0]["hunks"],
        serde_json::json!([{
            "old_start": 0, "old_lines": 0, "new_start": 1, "new_lines": 1,
            "lines": [{ "kind": "add", "text": "hello" }]
        }])
    );
    let result = frames
        .iter()
        .find(|f| f["type"] == "TOOL_CALL_RESULT")
        .expect("the call settles");
    assert_eq!(
        result["metadata"]["orrery"]["outcome"]["surface"]["kind"]["t"], "diff",
        "{result}"
    );
    assert!(
        result["content"].as_str().unwrap().contains("(new file)"),
        "{result}"
    );
}
