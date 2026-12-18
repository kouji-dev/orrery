//! `[new-session] model` and `effort`: Settings › New session shows them for Run's agent and writes them (a new Run
//! clears both), New session opens with them picked, and a value that does not hold falls back and is said.

mod common;

use std::sync::{Arc, Mutex};

use common::*;
use serde_json::{Value, json};

type Log = Arc<Mutex<Vec<(String, Value)>>>;

/// Claude Code lists models and efforts; Codex lists neither; Pi is not installed.
fn launchers(node: &Node) {
    node.answer(
        "launchers",
        json!([{ "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "install": null, "state": "hooks", "glyph": "C", "color": "#d97757", "found": true,
                 "models": ["sonnet", "opus"], "model": ["--model", "{model}"], "efforts": ["low", "medium", "high"], "effort": ["--effort", "{effort}"] },
               { "ext": "codex", "id": "codex", "title": "Codex", "command": "codex", "args": [], "install": null, "state": "bell", "found": true },
               { "ext": "pi", "id": "pi", "title": "Pi", "command": "pi", "args": [], "install": "https://example.test/pi", "found": false }]),
    );
}

/// `orrery.sessions` and `newSessionDefaults` as `app/src/sessions.rs` answers them: a key given is written, null or
/// blank clears it, a key left out stays.
fn host(node: &Node, defaults: Value) -> Log {
    launchers(node);
    let all = Arc::new(Mutex::new(json!({
        "folders": [], "sessions": [], "shells": [], "shell": null, "home": "C:/Users/me", "found": [], "defaults": defaults,
    })));
    let log = Log::default();
    for name in ["sessions", "sessionSave", "newSessionDefaults"] {
        let (log, all) = (log.clone(), all.clone());
        node.channel.handle(format!("orrery.{name}"), move |call| {
            let d = call.data().clone();
            log.lock().unwrap().push((name.to_owned(), d.clone()));
            let mut all = all.lock().unwrap();
            if name == "newSessionDefaults" {
                for (k, v) in d.as_object().unwrap() {
                    match v.as_str().filter(|s| !s.trim().is_empty()) {
                        Some(s) => all["defaults"][k] = json!(s),
                        None => _ = all["defaults"].as_object_mut().unwrap().remove(k),
                    }
                }
            }
            if name == "sessionSave" {
                all["sessions"]
                    .as_array_mut()
                    .unwrap()
                    .push(d["session"].clone());
            }
            call.reply(Ok(all.clone()));
        });
    }
    log
}

fn sent(app: &mut nsh_testing::Headless, log: &Log, name: &str) -> Value {
    for _ in 0..100 {
        if let Some((_, d)) = log.lock().unwrap().iter().rev().find(|(n, _)| n == name) {
            return d.clone();
        }
        app.wait(std::time::Duration::from_millis(50)).unwrap();
    }
    panic!("the shell never sent `{name}`: {:?}", log.lock().unwrap());
}

fn terminals(node: &Node) -> nsh_testing::Headless {
    let mut app = start(node);
    app.wait_for("text:Commands").unwrap();
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    if app.shows("Create") {
        app.press_key("escape").unwrap();
        app.wait_for_gone("text:Create", GONE).unwrap();
    }
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app.press("text:/^New session$/ >> nth=0").unwrap();
    app.wait_for("text:[new-session] run").unwrap();
    app
}

/// No session open: the rail's + opens New session, its launchers read.
fn dialog(node: &Node) -> nsh_testing::Headless {
    let mut app = start(node);
    app.wait_for("text:No session open").unwrap();
    app.press("id:rail >> label:New session").unwrap();
    app.wait_for("text:Codex").unwrap();
    app
}

#[test]
fn model_and_effort_rows_follow_runs_agent_and_a_new_run_clears_them() {
    let node = Node::new();
    let log = host(&node, json!({ "run": "claude" }));
    let mut app = terminals(&node);
    app.wait_for("text:[new-session] model").unwrap();
    app.wait_for("text:[new-session] effort").unwrap();
    app.press("label:Model").unwrap();
    app.press("text:opus").unwrap();
    assert_eq!(
        sent(&mut app, &log, "newSessionDefaults"),
        json!({ "model": "opus" })
    );
    app.press("label:Effort").unwrap();
    app.press("text:high").unwrap();
    assert_eq!(
        sent(&mut app, &log, "newSessionDefaults"),
        json!({ "effort": "high" })
    );
    // Codex lists neither: a new Run clears both, and the rows go.
    log.lock().unwrap().clear();
    app.press("label:Run").unwrap();
    app.press("text:Codex").unwrap();
    assert_eq!(
        sent(&mut app, &log, "newSessionDefaults"),
        json!({ "model": null, "effort": null, "run": "codex" })
    );
    app.wait_for_gone("text:[new-session] model", GONE).unwrap();
    app.wait_for_gone("text:[new-session] effort", GONE)
        .unwrap();
}

#[test]
fn a_shell_run_shows_no_model_or_effort_and_a_saved_model_gone_is_marked() {
    let node = Node::new();
    let _log = host(&node, json!({}));
    let mut app = terminals(&node);
    assert!(
        app.wait_for_gone("text:[new-session] model", GONE).is_ok(),
        "no agent: no Model row"
    );

    let node = Node::new();
    let _log = host(&node, json!({ "run": "claude", "model": "gpt-9" }));
    let mut app = terminals(&node);
    app.wait_for("text:gpt-9 (not here)").unwrap();
}

#[test]
fn new_session_opens_with_the_default_model_and_effort_and_starts_with_them() {
    let node = Node::new();
    let log = host(
        &node,
        json!({ "run": "claude", "model": "opus", "effort": "high" }),
    );
    let mut app = dialog(&node);
    app.wait_for("text:Runs Claude Code in ~").unwrap();
    app.wait_for("text:opus").unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        sent(&mut app, &log, "sessionSave")["session"],
        json!({ "name": "claude", "run": "claude" })
    );
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["args"], json!(["--model", "opus", "--effort", "high"]));
}

#[test]
fn a_model_the_agent_does_not_list_falls_back_and_is_said_with_the_fix() {
    let node = Node::new();
    let _log = host(
        &node,
        json!({ "run": "claude", "model": "gpt-9", "effort": "high" }),
    );
    let mut app = dialog(&node);
    app.wait_for("text:/model = \"gpt-9\" is not one Claude Code offers.*Settings › New session/")
        .unwrap();
    app.press("text:Create").unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(
        open["args"],
        json!(["--effort", "high"]),
        "the effort still holds"
    );
}

#[test]
fn a_run_not_installed_falls_back_to_the_shell_and_is_said() {
    let node = Node::new();
    let _log = host(&node, json!({ "run": "pi", "model": "opus" }));
    let mut app = dialog(&node);
    app.wait_for("text:Opens your shell in ~").unwrap();
    app.wait_for("text:/run = \"pi\" is not an agent installed here.*Install it/")
        .unwrap();
}
