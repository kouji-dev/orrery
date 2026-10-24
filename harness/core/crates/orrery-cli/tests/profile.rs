//! Decision 0060: `orrery profile list | show` (non-interactive), and
//! `/profile new` in a session driven a line at a time (interactive), each
//! writing or reading the same `[profile.<name>]` keys.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use common::{args, home_with, jsonl, orrery_in, quiet, workspace};

#[test]
fn profile_list_json_shows_default_first_and_masks_a_literal_env() {
    let home = home_with(
        "[profile.work]\nmodel = \"m\"\nextensions = [\"mcp.jira\"]\nenv = { GH = \"$GH\", REGION = \"eu\" }\n",
    );
    let ws = workspace();
    let out = orrery_in(
        home.path(),
        &args(&quiet(ws.path()), &["--json", "profile", "list"]),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows = jsonl(&out.stdout);
    let names: Vec<&str> = rows.iter().filter_map(|r| r["name"].as_str()).collect();
    assert_eq!(names, ["default", "work"]);
    assert_eq!(rows[1]["env"]["GH"], "$GH", "a reference is only a name");
    assert_eq!(
        rows[1]["env"]["REGION"], "••••",
        "a literal is never printed"
    );
    assert_eq!(rows[1]["extensions"][0], "mcp.jira");

    let out = orrery_in(
        home.path(),
        &args(&quiet(ws.path()), &["profile", "show", "nope"]),
    );
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("work"),
        "names the ones there are"
    );
}

/// The pending form in a `STATE_DELTA`: its surface id and field names.
fn pending_form(event: &serde_json::Value) -> Option<(String, String)> {
    if event["type"] != "STATE_DELTA" {
        return None;
    }
    event["delta"].as_array()?.iter().find_map(|op| {
        let value = &op["value"];
        if value["status"] != "pending" || value["kind"]["t"] != "form" {
            return None;
        }
        let id = op["path"].as_str()?.strip_prefix("/surfaces/")?.to_owned();
        let fields = value["kind"]["fields"]
            .as_array()?
            .iter()
            .filter_map(|f| f["name"].as_str())
            .collect::<Vec<_>>()
            .join(",");
        Some((id, fields))
    })
}

#[test]
fn profile_new_in_a_session_writes_the_keys_profile_show_reads() {
    let ws = workspace();
    let home = home_with("");
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(quiet(ws.path()))
        .arg("--json")
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the binary runs");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut say = |line: &str| {
        stdin
            .write_all(format!("{line}\n").as_bytes())
            .expect("a line");
        stdin.flush().expect("flushed");
    };
    say("/profile new");
    let mut asked = None;
    for line in BufReader::new(child.stdout.take().expect("stdout")).lines() {
        let event: serde_json::Value = serde_json::from_str(&line.expect("a line")).expect("JSONL");
        if let Some((id, fields)) = pending_form(&event) {
            asked = Some(fields);
            let value = serde_json::json!({
                "name": "work", "model": "m1", "extensions": "git, mcp.jira",
                "skills": "", "env": "GITHUB_TOKEN=$GITHUB_TOKEN",
            });
            say(&serde_json::json!({ "intent": { "surface": id, "value": value } }).to_string());
        }
        assert_ne!(event["type"], "RUN_ERROR", "{event}");
        if event["type"] == "RUN_FINISHED" {
            break;
        }
    }
    drop(stdin);
    let _ = child.wait();
    assert_eq!(asked.as_deref(), Some("name,model,extensions,skills,env"));

    let saved = std::fs::read_to_string(home.path().join(".orrery/config.toml")).expect("written");
    assert!(
        saved.contains("[profile.work]") || saved.contains("profile.work"),
        "{saved}"
    );
    let out = orrery_in(
        home.path(),
        &args(&quiet(ws.path()), &["--json", "profile", "show", "work"]),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let row = &jsonl(&out.stdout)[0];
    assert_eq!(row["model"], "m1");
    assert_eq!(row["extensions"], serde_json::json!(["git", "mcp.jira"]));
    assert_eq!(row["env"]["GITHUB_TOKEN"], "$GITHUB_TOKEN");
    assert!(
        !ws.path().join(".orrery/config.toml").exists(),
        "only the user layer is written"
    );
}

/// Decision 0061: a hand-written `[profiles] default` and `/profile use`
/// in a session are the same choice, and `profile list` marks it.
#[test]
fn profile_use_and_a_hand_written_profiles_default_mark_the_same_profile() {
    let in_use = |home: &std::path::Path, ws: &std::path::Path| -> Vec<String> {
        let out = orrery_in(home, &args(&quiet(ws), &["--json", "profile", "list"]));
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        jsonl(&out.stdout)
            .iter()
            .filter(|r| r["inUse"] == true)
            .filter_map(|r| r["name"].as_str().map(str::to_owned))
            .collect()
    };
    let ws = workspace();
    let by_hand = home_with("[profiles]\ndefault = \"work\"\n\n[profile.work]\nmodel = \"m\"\n");
    assert_eq!(in_use(by_hand.path(), ws.path()), ["work"]);

    let home = home_with("[profile.work]\nmodel = \"m\"\n");
    assert_eq!(in_use(home.path(), ws.path()), ["default"]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(quiet(ws.path()))
        .arg("--json")
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the binary runs");
    let mut stdin = child.stdin.take().expect("stdin");
    stdin.write_all(b"/profile use work\n").expect("a line");
    stdin.flush().expect("flushed");
    for line in BufReader::new(child.stdout.take().expect("stdout")).lines() {
        let event: serde_json::Value = serde_json::from_str(&line.expect("a line")).expect("JSONL");
        assert_ne!(event["type"], "RUN_ERROR", "{event}");
        if event["type"] == "RUN_FINISHED" {
            break;
        }
    }
    drop(stdin);
    let _ = child.wait();
    let saved = std::fs::read_to_string(home.path().join(".orrery/config.toml")).expect("written");
    assert!(
        saved.contains("[profiles]") && saved.contains("default = \"work\""),
        "{saved}"
    );
    assert_eq!(
        in_use(home.path(), ws.path()),
        ["work"],
        "the flow wrote what a hand edit does"
    );
}
