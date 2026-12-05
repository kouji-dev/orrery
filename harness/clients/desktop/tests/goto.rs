//! Go to, typed through: agents, commands and the focused agent's files (a fake `orrery.files`) ranked by what is
//! typed, the `>` prefix, and enter on an agent (its tab) or a file (`open-file` to the Files view).

mod common;

use common::*;
use serde_json::json;

const GOTO: &str = "text:Go to an agent, a view, a command, a file or a project";

/// Two agents, the first shown; its folder holds three files; the Files view opens files.
fn opened() -> (Node, nsh_testing::Headless) {
    let node = Node::new();
    node.terminals(json!([
        agent("t-01", "claude · shop", "C:/p/shop", "running"),
        agent("t-03", "claude · api", "C:/p/api", "running"),
    ]));
    node.answer("files", json!({ "paths": ["src/main.rs", "src/shop/cart.ts", "README.md"], "capped": false }));
    node.answer("viewCommands", json!([{ "key": "files:tree", "ext": "files", "name": "open-file" }]));
    let mut app = start(&node);
    app.wait_for("text:/^claude · shop · C:/p/shop$/").unwrap();
    app.press(&bar_icon(&app, common::GOTO)).unwrap();
    app.wait_for(GOTO).unwrap();
    // The shown agent's folder, on its machine.
    let files = node.wait_call(&mut app, "files", |_| true);
    assert_eq!(files, json!({ "folder": "C:/p/shop", "machine": "this computer" }));
    (node, app)
}

#[test]
fn enter_on_an_agent_shows_its_tab() {
    let (_node, mut app) = opened();
    app.type_text(GOTO, "api").unwrap();
    // Only agents hold those letters: no file, no project.
    app.wait_for("text:Agents").unwrap();
    app.wait_for_gone("text:Files", GONE).unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_gone(GOTO, GONE).unwrap();
    app.wait_for("text:/^claude · api · C:/p/api$/").unwrap();
}

#[test]
fn the_greater_than_prefix_lists_commands_only() {
    let (_node, mut app) = opened();
    app.type_text(GOTO, ">ext").unwrap();
    app.wait_for("text:Commands").unwrap();
    app.wait_for("text:Extensions").unwrap();
    app.wait_for_gone("text:Agents", GONE).unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:Extensions for your workspace and for Orrery's agent").unwrap();
}

#[test]
fn enter_on_a_file_asks_the_files_view_to_open_it() {
    let (node, mut app) = opened();
    app.type_text(GOTO, "cart").unwrap();
    app.wait_for("text:Files").unwrap();
    app.wait_for_gone("text:Agents", GONE).unwrap();
    app.press_key("enter").unwrap();
    let open = node.wait_call(&mut app, "viewCommand", |d| d["name"] == "open-file");
    assert_eq!(open["key"], "files:tree");
    assert_eq!(open["args"], json!(["C:/p/shop/src/shop/cart.ts", "C:/p/shop"]));
    app.wait_for_gone(GOTO, GONE).unwrap();
}
