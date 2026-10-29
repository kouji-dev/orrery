//! Plan 33 part C (decision 0030), non-interactive: through the binary, a
//! sub-agent stopped by its budget still reports — `wait_for`'s result carries
//! the budget stop and what it found so far — and `orrery session show <id>
//! --agent <agent>` prints that sub-agent's own thread.

mod common;

use std::path::Path;

use common::{args, base, home_with, orrery_in};

const FOUND: &str = "Largest so far: AppData (41 GB), .cargo (12 GB).";

fn write(dir: &Path, name: &str, lines: &[String]) -> String {
    let path = dir.join(name);
    std::fs::write(&path, format!("{}\n", lines.join("\n"))).unwrap();
    path.display().to_string()
}

fn call(id: u32, tool: &str, input: &serde_json::Value) -> Vec<String> {
    let call = format!("0192f3a0-0000-7000-8000-0000000000{id:02x}");
    let fragment = serde_json::to_string(&input.to_string()).unwrap();
    vec![
        format!(r#"{{"t":"tool-use-start","call":"{call}","name":"{tool}"}}"#),
        format!(r#"{{"t":"tool-use-delta","call":"{call}","json_fragment":{fragment}}}"#),
        format!(r#"{{"t":"tool-use-end","call":"{call}"}}"#),
    ]
}

fn text(t: &str) -> String {
    format!(
        r#"{{"t":"text-delta","text":{}}}"#,
        serde_json::to_string(t).unwrap()
    )
}

/// Main spawns one sub-agent capped at 2 turns and waits for it in the same
/// message; the brief; the sub-agent's two passes; main's answer.
fn streams(dir: &Path) -> Vec<String> {
    let start = r#"{"t":"started","id":"msg"}"#.to_owned();
    let tool_use = r#"{"t":"done","stop":"tool-use"}"#.to_owned();
    let end = r#"{"t":"done","stop":"end-turn"}"#.to_owned();
    let mut main = vec![start.clone()];
    main.extend(call(
        1,
        "spawn_agents",
        &serde_json::json!({ "name": "dir-finder", "tasks": ["Find the top 3 largest directories."], "max_turns": 2 }),
    ));
    main.extend(call(
        2,
        "wait_for",
        &serde_json::json!({ "agents": ["dir-finder-1"] }),
    ));
    main.push(tool_use.clone());
    let brief = vec![
        start.clone(),
        text("Find the three largest folders. Read only."),
        end.clone(),
    ];
    let mut child = vec![start.clone(), text(FOUND)];
    child.extend(call(3, "list_agents", &serde_json::json!({})));
    child.push(tool_use);
    let answer = vec![
        start,
        text("It ran out of turns; AppData is the largest so far."),
        end,
    ];
    vec![
        write(dir, "main.jsonl", &main),
        write(dir, "brief.jsonl", &brief),
        write(dir, "child.jsonl", &child),
        write(dir, "child.jsonl", &child),
        write(dir, "answer.jsonl", &answer),
    ]
}

fn session_id(dir: &Path) -> String {
    let store = orrery_harness::features::open_store(&dir.join(".orrery")).expect("the store");
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    rt.block_on(store.list_sessions()).unwrap()[0]
        .session
        .to_string()
}

#[test]
fn a_budget_stop_reaches_main_with_what_it_found_and_its_thread_is_shown() {
    let home = home_with("");
    let dir = common::workspace();
    let passes = streams(dir.path());
    let refs: Vec<&str> = passes.iter().map(String::as_str).collect();
    let base = base(dir.path(), &refs);
    let out = orrery_in(
        home.path(),
        &args(
            &base,
            &[
                "run",
                "-p",
                "find the top 3 dirs with a sub-agent",
                "--json",
            ],
        ),
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    assert!(stdout.contains("spawned dir-finder-1"), "{stdout}");
    // wait_for's own result: the budget stop and what was found, not `idle`.
    assert!(stdout.contains(r#"budget-stop"#), "{stdout}");
    assert!(stdout.contains("2 turns"), "which budget: {stdout}");
    assert!(stdout.contains(FOUND), "found so far: {stdout}");
    assert!(!stdout.contains("dir-finder-1 idle"), "{stdout}");

    // Its own thread, by hand.
    let session = session_id(dir.path());
    let state = dir.path().join(".orrery").display().to_string();
    let ws = dir.path().display().to_string();
    let show = |extra: &[&str]| {
        let mut a = vec![
            "--workspace",
            &ws,
            "--state-dir",
            &state,
            "session",
            "show",
            &session,
        ];
        a.extend_from_slice(extra);
        orrery_in(
            home.path(),
            &a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(),
        )
    };
    let out = show(&["--agent", "dir-finder-1"]);
    let thread = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{thread}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        thread.contains("dir-finder-1"),
        "the header names the agent: {thread}"
    );
    assert!(thread.contains(FOUND), "its own words: {thread}");
    assert!(thread.contains("list_agents"), "its tool calls: {thread}");

    let out = show(&["--agent", "dir-finder-1", "--json"]);
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("one JSON object");
    assert_eq!(json["agent"]["id"], "dir-finder-1");
    assert_eq!(json["agent"]["parent"], "main");
    assert!(json["messages"].to_string().contains(FOUND));

    // A wrong name is refused, saying which agents there are.
    let out = show(&["--agent", "dir-finder-9"]);
    assert_eq!(out.status.code(), Some(2), "a usage error");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("no agent `dir-finder-9`") && err.contains("dir-finder-1"),
        "{err}"
    );
}
