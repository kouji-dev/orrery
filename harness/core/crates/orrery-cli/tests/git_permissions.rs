//! Git writes obey the permission lists (platform decision 0008 §4, harness
//! decision 0041), in the non-interactive mode: `orrery run -p … --json` with a
//! fixture model that calls `git.commit`. No network, no key.

mod common;

use std::path::Path;
use std::process::Command;

use common::{home_with, orrery_in};

/// Allow everything the floor allows, spelled out because naming any `allow`
/// for an aspect replaces that aspect's floor.
const BASE: &str = "\"tool(*)\", \"read(./**)\", \"write(./**)\", \"spawn(*)\"";

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A repository with one commit and one untracked file to commit.
fn repo() -> tempfile::TempDir {
    let ws = tempfile::tempdir().expect("workspace");
    let p = ws.path();
    git(p, &["init", "--initial-branch=main"]);
    git(p, &["config", "user.email", "t@example.test"]);
    git(p, &["config", "user.name", "T"]);
    git(p, &["config", "commit.gpgsign", "false"]);
    std::fs::write(p.join("base.txt"), "base\n").unwrap();
    git(p, &["add", "base.txt"]);
    git(p, &["commit", "-m", "base"]);
    std::fs::write(p.join("feature.txt"), "feature\n").unwrap();
    ws
}

/// A fixture stream where the model calls `git.commit`, and one that ends the turn.
fn streams(dir: &Path) -> Vec<String> {
    let call = "0192f3a0-0000-7000-8000-0000000000c1";
    let input = serde_json::json!({"message": "add feature", "paths": ["feature.txt"]}).to_string();
    let lines = [
        serde_json::json!({"t": "started", "id": "msg_git_commit"}),
        serde_json::json!({"t": "tool-use-start", "call": call, "name": "git.commit"}),
        serde_json::json!({"t": "tool-use-delta", "call": call, "json_fragment": input}),
        serde_json::json!({"t": "tool-use-end", "call": call}),
        serde_json::json!({"t": "usage", "usage": {"input_tokens": 10, "output_tokens": 5, "cache_hits": 0}}),
        serde_json::json!({"t": "done", "stop": "tool-use"}),
    ];
    let first = dir.join("commit-call.jsonl");
    let body: Vec<String> = lines.iter().map(ToString::to_string).collect();
    std::fs::write(&first, body.join("\n")).unwrap();
    vec![
        "--provider".to_owned(),
        format!("fixture:{}", first.display()),
        "--provider".to_owned(),
        format!("fixture:{}", common::stream("text-turn.jsonl").display()),
    ]
}

fn run(extra_allow: &str, deny: &str, ws: &Path) -> std::process::Output {
    let config = format!("[permissions]\nallow = [{BASE}{extra_allow}]\ndeny = [{deny}]\n");
    let home = home_with(&config);
    let scratch = tempfile::tempdir().expect("scratch");
    let mut argv = vec![
        "--workspace".to_owned(),
        ws.display().to_string(),
        "--state-dir".to_owned(),
        scratch.path().join("state").display().to_string(),
    ];
    argv.extend(streams(scratch.path()));
    argv.extend(["--json", "run", "-p", "commit it"].map(str::to_owned));
    orrery_in(home.path(), &argv)
}

fn commits(ws: &Path) -> usize {
    git(ws, &["rev-list", "--count", "HEAD"]).parse().unwrap()
}

#[test]
fn a_deny_refuses_and_names_the_key_and_the_fix() {
    let ws = repo();
    let out = run("", "\"tool(git.commit)\"", ws.path());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(4),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("tool(git.commit)"),
        "names the key: {stdout}"
    );
    assert!(stdout.contains("fix:"), "and the fix: {stdout}");
    assert_eq!(commits(ws.path()), 1, "nothing was committed");
}

#[test]
fn unnamed_asks_and_with_nobody_to_answer_is_refused() {
    let ws = repo();
    let out = run("", "", ws.path());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(4),
        "`tool(*)` alone must not allow a commit: {stdout}"
    );
    assert_eq!(commits(ws.path()), 1, "nothing was committed");
}

#[test]
fn naming_the_tool_allows_the_commit() {
    let ws = repo();
    let out = run(", \"tool(git.commit)\"", "", ws.path());
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(commits(ws.path()), 2);
    assert_eq!(git(ws.path(), &["log", "-1", "--format=%s"]), "add feature");
}
