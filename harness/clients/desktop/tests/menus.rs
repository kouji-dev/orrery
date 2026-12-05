//! The rail's right-click menus, on a Windows desktop (the mouse's right button, the system's menu): which items a
//! running and a saved agent offer, and that Stop and Remove ask before anything reaches the node or the file.

mod common;

use common::*;
use serde_json::json;

fn labels(app: &nsh_testing::Headless) -> Vec<String> {
    app.menu().expect("a menu is open").into_iter().map(|e| e.label).filter(|l| !l.is_empty()).collect()
}

#[test]
fn a_running_agents_row_offers_its_acts_and_stop_asks_first() {
    let node = Node::new();
    node.terminals(json!([agent("t-01", "claude · shop", "C:/p/shop", "running")]));
    let mut app = start_desktop(&node);
    app.wait_for("text:claude · shop").unwrap();
    app.right_click("text:claude · shop").unwrap();
    assert_eq!(
        labels(&app),
        ["Go to", "Rename", "New agent in this folder", "Open a terminal here", "Copy folder path", "Reveal in the file manager", "Stop"]
    );
    app.choose_menu_item("Stop").unwrap();
    app.wait_for("text:Stop claude · shop?").unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
    app.press("text:Stop and close").unwrap();
    let close = node.wait_call(&mut app, "request:terminal.close", |_| true);
    assert_eq!(close["terminal"], "t-01");
}

#[test]
fn a_saved_agents_row_offers_open_and_remove_asks_first() {
    let node = Node::new();
    node.terminals(json!([agent("t-01", "claude · shop", "C:/p/shop", "running")]));
    node.answer(
        "saved",
        json!({ "projects": [], "savedAgents": [{ "name": "api-fix", "launcher": "claude", "folder": "C:/p/api", "branch": "fix/x", "session": true, "missing": false }] }),
    );
    let mut app = start_desktop(&node);
    app.wait_for("text:api-fix").unwrap();
    app.right_click("text:api-fix").unwrap();
    assert_eq!(labels(&app), ["Open", "Open as new session", "Copy folder path", "Remove from saved"]);
    app.choose_menu_item("Remove from saved").unwrap();
    app.wait_for("text:Remove api-fix?").unwrap();
    node.never(&mut app, "savedRemove", |_| true);
    app.press("text:Remove").unwrap();
    let removed = node.wait_call(&mut app, "savedRemove", |_| true);
    assert_eq!(removed, json!({ "kind": "agent", "name": "api-fix" }));
}
