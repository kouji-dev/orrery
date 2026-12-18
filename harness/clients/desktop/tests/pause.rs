//! Stop all agents and Run all, from Commands (`pause`, `run-all`), against the fake node (`common`): one question
//! first, every running agent session stopped (never a shell session or a plain terminal of the dock; the session
//! kept), then started again (`lifecycle.ts`). The top bar has no button for them; its Review queue chip says its name.

mod common;

use common::*;
use serde_json::json;

/// Two agent sessions running, a shell session running, and a plain terminal of the dock.
fn three(node: &Node) -> nsh_testing::Headless {
    let sessions = json!({
        "folders": [{ "name": "home", "open": true, "shown": true }],
        "sessions": [{ "name": "alpha", "folder": "home", "dir": "C:/p/alpha", "run": "claude" }, { "name": "beta", "folder": "home", "dir": "C:/p/beta", "run": "claude" }, { "name": "shop", "folder": "home", "dir": "C:/p/shop" }],
        "shells": [], "shell": null, "home": "C:/Users/me", "found": [],
    });
    node.channel.handle("orrery.sessions", move |call| {
        call.reply(Ok(sessions.clone()))
    });
    node.terminals(json!([
        agent("t-01", "alpha", "C:/p/alpha", "running"),
        agent("t-02", "beta", "C:/p/beta", "working"),
        { "terminal": "t-03", "name": "shop", "command": "pwsh", "cwd": "C:/p/shop", "state": "running" },
        { "terminal": "t-04", "name": "terminal:pwsh", "command": "pwsh", "cwd": "C:/p/shop", "state": "running" },
    ]));
    let mut app = start(node);
    // The sidebar lists folders only (decision 0179): the session with a tab says the list is in.
    app.wait_for("label:Tab alpha").unwrap();
    app
}

/// Runs a command of the palette by its title.
fn command(app: &mut nsh_testing::Headless, title: &str) {
    app.press("text:Commands").unwrap();
    app.wait_for("text:Type a command").unwrap();
    app.type_text("text:Type a command", title).unwrap();
    app.wait_for(&format!("text:{title}")).unwrap();
    app.press_key("enter").unwrap();
}

#[test]
fn the_top_bar_has_no_stop_all_button() {
    let node = Node::new();
    let app = three(&node);
    for gone in ["label:Pause all", "label:Run all", "label:Stop all agents"] {
        assert!(
            app.screen().id(gone).is_err(),
            "{gone} is still in the top bar"
        );
    }
}

#[test]
fn stop_all_asks_first_and_cancel_sends_nothing() {
    let node = Node::new();
    let mut app = three(&node);
    command(&mut app, "Stop all agents");
    app.wait_for("text:Stop 2 agents?").unwrap();
    app.wait_for("text:/Their work so far stays in their folders/")
        .unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:Stop 2 agents?", GONE).unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn yes_closes_every_running_agent_session_and_run_all_opens_them_again() {
    let node = Node::new();
    let mut app = three(&node);
    command(&mut app, "Stop all agents");
    app.wait_for("text:Stop 2 agents?").unwrap();
    app.press("text:/^Stop all$/").unwrap();
    node.wait_call(&mut app, "request:terminal.close", |d| {
        d["terminal"] == "t-01"
    });
    node.wait_call(&mut app, "request:terminal.close", |d| {
        d["terminal"] == "t-02"
    });
    // A shell session and the dock's terminal are no agents: they keep running.
    node.never(&mut app, "request:terminal.close", |d| {
        d["terminal"] == "t-03" || d["terminal"] == "t-04"
    });
    // Stopped, never deleted.
    node.never(&mut app, "sessionRemove", |_| true);

    // Run all: each session starts again through its launcher, in its directory, by its name.
    command(&mut app, "Run all paused agents");
    let alpha = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "alpha");
    assert_eq!(alpha["command"], "claude");
    assert_eq!(alpha["cwd"], "C:/p/alpha");
    node.wait_call(&mut app, "request:terminal.open", |d| {
        d["name"] == "beta" && d["cwd"] == "C:/p/beta"
    });
}

#[test]
fn queued_review_comments_show_as_the_review_queue() {
    let node = Node::new();
    let mut app = three(&node);
    app.send_host_event(
        "view.shared",
        json!({ "ext": "review", "key": "queued", "value": 2 }),
    )
    .unwrap();
    // "Feedback" is the footer's bug report: the top bar's chip is the Review queue.
    app.wait_for("label:Review queue").unwrap();
}
