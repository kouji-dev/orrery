//! The top bar's Pause and Run all, against the fake node (`common`): one question first, every running agent
//! session stopped (never a shell session or a plain terminal of the dock; the session kept), then started again
//! (`lifecycle.ts`).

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
    node.channel.handle("orrery.sessions", move |call| call.reply(Ok(sessions.clone())));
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

#[test]
fn pause_asks_first_and_cancel_sends_nothing() {
    let node = Node::new();
    let mut app = three(&node);
    app.press(&bar_icon(&app, "Pause all")).unwrap();
    app.wait_for("text:Stop 2 agents?").unwrap();
    app.wait_for("text:/Their work so far stays in their folders/").unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone("text:Stop 2 agents?", GONE).unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn yes_closes_every_running_agent_session_and_run_all_opens_them_again() {
    let node = Node::new();
    let mut app = three(&node);
    app.press(&bar_icon(&app, "Pause all")).unwrap();
    app.wait_for("text:Stop 2 agents?").unwrap();
    app.press("text:/^Pause all$/").unwrap();
    node.wait_call(&mut app, "request:terminal.close", |d| d["terminal"] == "t-01");
    node.wait_call(&mut app, "request:terminal.close", |d| d["terminal"] == "t-02");
    // A shell session and the dock's terminal are no agents: they keep running.
    node.never(&mut app, "request:terminal.close", |d| d["terminal"] == "t-03" || d["terminal"] == "t-04");
    // Paused is stopped, never deleted.
    node.never(&mut app, "sessionRemove", |_| true);

    // The button is Run all now: each session starts again through its launcher, in its directory, by its name.
    app.press(&bar_icon(&app, "Run all")).unwrap();
    let alpha = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "alpha");
    assert_eq!(alpha["command"], "claude");
    assert_eq!(alpha["cwd"], "C:/p/alpha");
    node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "beta" && d["cwd"] == "C:/p/beta");
    app.wait_for("label:Pause all").unwrap();
}
