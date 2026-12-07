//! A session's lifecycle (`ui/lifecycle.ts`, plan 61 T2) and the rail's states, over the fake node and a fake sessions
//! store: Start, Continue, Stop (asks while its agent works; the session stays), Delete (asks, stops, removes); each
//! state's mark in the full rail and the icons-only rail, a folder's strongest state, and the hover actions by state.

mod common;
#[path = "common/sessions.rs"]
mod store;

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};
use store::*;

/// Claude Code continues (`--continue`); Codex has no `continue`.
fn launchers() -> Value {
    json!([
        { "ext": "claude-code", "id": "claude", "title": "Claude Code", "command": "claude", "args": [], "state": "hooks", "resume": ["--resume", "{session}"], "continue": ["--continue"], "glyph": "C", "found": true },
        { "ext": "codex", "id": "codex", "title": "Codex", "command": "codex", "args": [], "resume": [], "glyph": "X", "found": true },
    ])
}

/// sh (a shell) and ag (Claude Code, with a CLI session) stopped; cx (Codex) stopped; in `work`: wk working, rn
/// running, nd needing you.
fn opened(node: &Node, icons: bool) -> (Store, Headless) {
    node.answer("launchers", launchers());
    if icons {
        let mut a = about();
        a["layout"]["rail"] = json!("icons");
        node.answer("about", a);
    }
    node.terminals(json!([
        agent("t-01", "wk", "C:/p/wk", "working"),
        agent("t-02", "rn", "C:/p/rn", "running"),
        agent("t-03", "nd", "C:/p/nd", "needs-you"),
    ]));
    let store = Store::new(
        node,
        json!([{ "name": "work" }]),
        json!([
            { "name": "sh", "dir": "C:/p/sh" },
            { "name": "ag", "dir": "C:/p/ag", "run": "claude" },
            { "name": "re", "dir": "C:/p/re", "run": "claude", "session": "abc" },
            { "name": "cx", "dir": "C:/p/cx", "run": "codex" },
            { "name": "wk", "folder": "work", "dir": "C:/p/wk", "run": "claude" },
            { "name": "rn", "folder": "work", "dir": "C:/p/rn", "run": "claude" },
            { "name": "nd", "folder": "work", "dir": "C:/p/nd", "run": "claude" },
        ]),
    );
    let mut app = start_desktop(node);
    app.wait_for(if icons { "label:Folder work" } else { "id:rail >> text:nd" }).unwrap();
    (store, app)
}

/// `label` is drawn on `row`'s line.
fn on_row(app: &Headless, label: &str, row: &str) {
    let (l, r) = (rect(app, label), rect(app, row));
    assert!((l.y + l.h / 2.0 - (r.y + r.h / 2.0)).abs() < 12.0, "{label} is not on {row}'s line: {l:?} {r:?}");
}

#[test]
fn each_state_draws_its_mark() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, false);
    app.wait_for("label:working").unwrap();
    let count = |app: &Headless, l: &str| app.screen().count(&format!("id:rail >> label:{l}")).unwrap();
    assert_eq!((count(&app, "working"), count(&app, "running"), count(&app, "needs you"), count(&app, "stopped")), (1, 1, 1, 4));
    on_row(&app, "id:rail >> label:working", "id:rail >> text:wk");
    on_row(&app, "id:rail >> label:running", "id:rail >> text:rn");
    on_row(&app, "id:rail >> label:needs you", "id:rail >> text:nd");
    // Needs you also has its badge.
    app.wait_for("text:needs you").unwrap();
    // A stopped session pressed starts and opens in a tab: one more open bar, its row's.
    let before = count(&app, "open");
    app.press("id:rail >> text:sh").unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while count(&app, "open") <= before {
        assert!(std::time::Instant::now() < end, "sh never showed as open");
        app.wait(std::time::Duration::from_millis(50)).unwrap();
    }
    assert_eq!(count(&app, "stopped"), 3, "sh runs now");
}

#[test]
fn the_hover_actions_follow_the_state() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, false);
    // A stopped shell: Start only.
    app.hover("id:rail >> text:sh").unwrap();
    app.wait_for("label:Start sh").unwrap();
    for gone in ["label:Stop sh", "label:Continue the last conversation of sh"] {
        assert!(app.screen().id(gone).is_err(), "{gone} on a stopped shell");
    }
    // A stopped agent whose launcher continues: Start and Continue.
    app.hover("id:rail >> text:ag").unwrap();
    app.wait_for("label:Continue the last conversation of ag").unwrap();
    app.wait_for("label:Start ag").unwrap();
    // A launcher without `continue`: no Continue.
    app.hover("id:rail >> text:cx").unwrap();
    app.wait_for("label:Start cx").unwrap();
    assert!(app.screen().id("label:Continue the last conversation of cx").is_err());
    // Running: Stop only.
    app.hover("id:rail >> text:rn").unwrap();
    app.wait_for("label:Stop rn").unwrap();
    assert!(app.screen().id("label:Start rn").is_err());
}

#[test]
fn start_runs_the_launcher_fresh_in_its_directory() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, false);
    app.hover("id:rail >> text:ag").unwrap();
    app.press("label:Start ag").unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "ag");
    assert_eq!((open["command"].as_str(), open["cwd"].as_str()), (Some("claude"), Some("C:/p/ag")));
    assert_eq!(open["args"], json!([]), "Start is fresh: no continue, no resume");
    // A shell starts its shell, in its directory.
    app.hover("id:rail >> text:sh").unwrap();
    app.press("label:Start sh").unwrap();
    let sh = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "sh");
    assert_eq!(sh["cwd"], "C:/p/sh");
}

#[test]
fn continue_adds_the_launchers_continue_or_resumes_its_session() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, false);
    app.hover("id:rail >> text:ag").unwrap();
    app.press("label:Continue the last conversation of ag").unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "ag");
    assert_eq!(open["args"], json!(["--continue"]));
    // A session with its CLI's id resumes it.
    app.hover("id:rail >> text:re").unwrap();
    app.press("label:Continue the last conversation of re").unwrap();
    let re = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "re");
    assert_eq!(re["args"], json!(["--resume", "abc"]));
}

#[test]
fn stop_closes_the_terminal_and_keeps_the_session() {
    let node = Node::new();
    let (store, mut app) = opened(&node, false);
    app.hover("id:rail >> text:rn").unwrap();
    app.press("label:Stop rn").unwrap();
    node.wait_call(&mut app, "request:terminal.close", |d| d["terminal"] == "t-02");
    store.never(&mut app, "sessionRemove");
    // Stopped now: its row offers Start again.
    app.hover("id:rail >> text:rn").unwrap();
    app.wait_for("label:Start rn").unwrap();
}

#[test]
fn stop_asks_first_while_the_agent_works() {
    let node = Node::new();
    let (store, mut app) = opened(&node, false);
    app.hover("id:rail >> text:wk").unwrap();
    app.press("label:Stop wk").unwrap();
    app.wait_for("text:Stop wk?").unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
    app.press("text:/^Stop$/").unwrap();
    node.wait_call(&mut app, "request:terminal.close", |d| d["terminal"] == "t-01");
    store.never(&mut app, "sessionRemove");
}

#[test]
fn icons_only_draws_the_states_and_a_folders_strongest() {
    let node = Node::new();
    let (_store, mut app) = opened(&node, true);
    // The loose sessions are all stopped; the folder takes its strongest: needs you (over working and running).
    let folder = "label:Folder work";
    app.wait_for("id:rail >> label:needs you").unwrap();
    on_row(&app, "id:rail >> label:needs you", folder);
    assert_eq!(app.screen().count("id:rail >> label:working").unwrap(), 0, "the folder shows one state");
    assert_eq!(app.screen().count("id:rail >> label:stopped").unwrap(), 4);
    // Its popover's rows read as the full rail's, with their actions.
    app.hover(folder).unwrap();
    // The popover is drawn over the window, outside the rail.
    app.wait_for("text:wk").unwrap();
    app.wait_for("label:working").unwrap();
    app.hover("text:rn").unwrap();
    app.wait_for("label:Stop rn").unwrap();
}

#[test]
fn starting_again_closes_the_ended_terminal_in_the_node() {
    // A terminal that ended by itself stays in the node with its screen: started again, it is closed there, or
    // the next start of the window brings both back under one name.
    let node = Node::new();
    node.answer("launchers", launchers());
    // `zz` is the one shown: the double's attach would say `ag` runs.
    node.terminals(json!([agent("t-01", "zz", "C:/p/zz", "running"), agent("t-09", "ag", "C:/p/ag", "exited")]));
    let _store = Store::new(
        &node,
        json!([]),
        json!([{ "name": "zz", "dir": "C:/p/zz", "run": "claude" }, { "name": "ag", "dir": "C:/p/ag", "run": "claude" }]),
    );
    let mut app = start_desktop(&node);
    app.wait_for("id:rail >> text:ag").unwrap();
    app.hover("id:rail >> text:ag").unwrap();
    app.press("label:Start ag").unwrap();
    node.wait_call(&mut app, "request:terminal.close", |d| d["terminal"] == "t-09");
    node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "ag");
}

#[test]
fn deleting_a_session_closes_its_ended_terminal_too() {
    // Left in the node, an ended terminal comes back as a tab at the next start, with no session to delete it from.
    let node = Node::new();
    node.answer("launchers", launchers());
    node.terminals(json!([agent("t-01", "zz", "C:/p/zz", "running"), agent("t-09", "ag", "C:/p/ag", "exited")]));
    let store = Store::new(
        &node,
        json!([]),
        json!([{ "name": "zz", "dir": "C:/p/zz", "run": "claude" }, { "name": "ag", "dir": "C:/p/ag", "run": "claude" }]),
    );
    let mut app = start_desktop(&node);
    app.wait_for("id:rail >> text:ag").unwrap();
    app.right_click("id:rail >> text:ag").unwrap();
    app.press_key("end").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:Delete session ag?").unwrap();
    app.press("text:/^Delete$/").unwrap();
    node.wait_call(&mut app, "request:terminal.close", |d| d["terminal"] == "t-09");
    store.wait(&mut app, "sessionRemove", |d| *d == json!({ "name": "ag" }));
}
