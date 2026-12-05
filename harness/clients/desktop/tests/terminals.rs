//! The bottom dock's plain terminals, pressed: Terminal opens the dock and the shell in the agent's folder, a
//! plain terminal is never counted as an agent, split opens a second, closing a running one asks first.

mod common;

use common::*;
use serde_json::json;

/// One agent in `C:/p/shop/api`; Terminal pressed in its action bar: the first plain terminal open.
fn docked() -> (Node, nsh_testing::Headless) {
    let node = Node::new();
    node.terminals(json!([agent("t-01", "claude · api", "C:/p/shop/api", "running")]));
    let mut app = start(&node);
    app.wait_for("text:/1 agent running/").unwrap();
    app.press("text:Terminal").unwrap();
    app.wait_for("text:pwsh 1").unwrap();
    (node, app)
}

#[test]
fn terminal_opens_the_dock_on_the_shell_in_the_agents_folder() {
    let (node, mut app) = docked();
    let open = node.wait_call(&mut app, "request:terminal.open", |_| true);
    assert_eq!(open["command"], "pwsh");
    assert_eq!(open["args"], json!(["-NoLogo"]));
    assert_eq!(open["cwd"], "C:/p/shop/api");
    assert_eq!(open["name"], "terminal:pwsh 1");
    assert!(open["cols"].as_u64().unwrap() >= 20 && open["rows"].as_u64().unwrap() >= 3, "{open}");
    // Never an agent: not in the counts, the rail or the tabs.
    app.wait_for("text:/1 agent running/").unwrap();
    app.wait_for("text:1 running").unwrap();
    app.wait_for_gone("text:/2 agents/", GONE).unwrap();
    app.wait_for_gone("text:/terminal:/", GONE).unwrap();
}

#[test]
fn split_opens_a_second_terminal_beside_the_first() {
    let (node, mut app) = docked();
    // The dock's row: its + then its split.
    let buttons = squares_near(&app, 24.0, "text:pwsh 1");
    let split = buttons.last().expect("the dock's split button").clone();
    app.press(&split).unwrap();
    let second = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "terminal:pwsh 2");
    assert_eq!(second["cwd"], "C:/p/shop/api");
    app.wait_for("text:/pwsh 1 +│ +pwsh 2/").unwrap();
    assert_eq!(node.calls("request:terminal.open").len(), 2);
}

#[test]
fn closing_a_running_terminal_asks_first() {
    let (node, mut app) = docked();
    // The entry's ✕.
    let close = squares_near(&app, 20.0, "text:pwsh 1");
    let close = close.first().expect("the terminal's close button").clone();
    app.press(&close).unwrap();
    app.wait_for("text:Close pwsh 1?").unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
    app.press("text:Close the terminal").unwrap();
    let shut = node.wait_call(&mut app, "request:terminal.close", |_| true);
    assert_eq!(shut["terminal"], "t-11");
    app.wait_for_gone("text:pwsh 1", GONE).unwrap();
    // The agent stays.
    app.wait_for("text:claude · api").unwrap();
}
