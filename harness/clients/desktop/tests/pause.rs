//! The top bar's Pause and Run all, against the fake node (`common`): one question first, every running agent's
//! terminal closed (never a plain terminal of the dock), then opened again in its folder.

mod common;

use common::*;
use serde_json::json;

/// Two running agents and a plain terminal of the dock.
fn three(node: &Node) -> nsh_testing::Headless {
    node.terminals(json!([
        agent("t-01", "claude · alpha", "C:/p/alpha", "running"),
        agent("t-02", "claude · beta", "C:/p/beta", "working"),
        { "terminal": "t-03", "name": "terminal:pwsh", "command": "pwsh", "cwd": "C:/p/shop", "state": "running" },
    ]));
    let mut app = start(node);
    app.wait_for("text:Spawn").unwrap();
    app.wait_for("text:claude · beta").unwrap();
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
    app.wait_for("text:claude · alpha").unwrap();
}

#[test]
fn yes_closes_every_running_agent_and_run_all_opens_them_again() {
    let node = Node::new();
    let mut app = three(&node);
    app.press(&bar_icon(&app, "Pause all")).unwrap();
    app.wait_for("text:Stop 2 agents?").unwrap();
    app.press("text:/^Pause all$/").unwrap();
    node.wait_call(&mut app, "request:terminal.close", |d| d["terminal"] == "t-01");
    node.wait_call(&mut app, "request:terminal.close", |d| d["terminal"] == "t-02");
    // The dock's plain terminal is not an agent: it keeps running.
    node.never(&mut app, "request:terminal.close", |d| d["terminal"] == "t-03");
    app.wait_for_gone("text:claude · alpha", GONE).unwrap();

    // The button is Run all now: each opens again in its folder, with its launcher's command.
    app.press(&bar_icon(&app, "Run all")).unwrap();
    let alpha = node.wait_call(&mut app, "request:terminal.open", |d| d["cwd"] == "C:/p/alpha");
    assert_eq!(alpha["command"], "claude");
    node.wait_call(&mut app, "request:terminal.open", |d| d["cwd"] == "C:/p/beta");
    app.wait_for("text:claude · alpha").unwrap();
    // Nothing left to run: the pause button again.
    app.wait_for("label:Pause all").unwrap();
}
