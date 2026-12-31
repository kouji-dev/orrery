//! Go to, typed through, over the fake sessions store (`common/sessions.rs`): sessions (by name, folder or
//! directory), folders, commands and the shown session's files (a fake `orrery.files`) ranked by what is typed, the
//! prefixes, and enter on a session (it opens), a folder (it comes to the front) or a file (`open-file` to Files, which
//! opens it in the tab's Files pane).

use crate::common;
use crate::common::sessions as store;

use common::*;
use serde_json::json;
use store::*;

const GOTO: &str = "text:Go to a session, a folder, a view, a command or a file";

/// The fixture (shell and docs in the open folder home); shell and docs running, shell shown; its folder holds three files; the Files view opens files.
fn opened() -> (Node, nsh_testing::Headless) {
    let node = Node::new();
    node.terminals(json!([
        agent("t-01", "shell", "C:/Users/me", "running"),
        agent("t-03", "docs", "C:/Users/me/code/docs-site", "running"),
    ]));
    fixture_folders(&node);
    node.answer(
        "files",
        json!({ "paths": ["src/main.rs", "src/shop/cart.ts", "README.md"], "capped": false }),
    );
    node.answer(
        "viewCommands",
        json!([{ "key": "files:tree", "ext": "files", "name": "open-file" }]),
    );
    let mut app = start_desktop(&node);
    app.wait_for("label:Pane shell").unwrap();
    app.send_host_event("leader", json!({ "key": null }))
        .unwrap();
    app.send_host_event("leader", json!({ "key": "f" }))
        .unwrap();
    app.wait_for(GOTO).unwrap();
    // The shown session's directory, on its machine.
    let files = node.wait_call(&mut app, "files", |_| true);
    assert_eq!(
        files,
        json!({ "folder": "C:/Users/me", "machine": orrery_app::machines::LOCAL })
    );
    (node, app)
}

#[test]
fn enter_on_a_session_opens_it() {
    let (_node, mut app) = opened();
    app.type_text(GOTO, "docs").unwrap();
    app.wait_for("text:Sessions").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_gone(GOTO, GONE).unwrap();
    app.wait_for("label:Pane docs").unwrap();
}

#[test]
fn a_session_is_found_by_its_folder() {
    let (_node, mut app) = opened();
    // api is in payments; payments is a folder too.
    app.type_text(GOTO, "payments").unwrap();
    app.wait_for("text:Sessions").unwrap();
    app.wait_for("text:Folders").unwrap();
    app.wait_for("text:/^payments · ~/").unwrap();
}

/// Go to over folders and sessions that have lines, opened on nothing typed.
fn lined() -> (Node, nsh_testing::Headless) {
    let node = Node::new();
    Store::new(
        &node,
        json!([{ "name": "home", "open": true, "shown": true }, { "name": "payments", "description": "Card work and refunds" }]),
        json!([
            { "name": "shell", "folder": "home" },
            { "name": "api", "folder": "payments", "dir": "C:/Users/me/code/pay", "run": "claude", "line": "Rework partial captures" },
        ]),
    );
    let mut app = start_desktop(&node);
    app.wait_for("id:rail >> text:payments").unwrap();
    app.send_host_event("leader", json!({ "key": null }))
        .unwrap();
    app.send_host_event("leader", json!({ "key": "f" }))
        .unwrap();
    app.wait_for(GOTO).unwrap();
    (node, app)
}

#[test]
fn a_session_is_found_by_its_line() {
    let (_node, mut app) = lined();
    app.type_text(GOTO, "partial capt").unwrap();
    app.wait_for("text:Sessions").unwrap();
    app.wait_for("text:Rework partial captures · payments · ~/code/pay")
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("label:Pane api").unwrap();
}

#[test]
fn a_folder_is_found_by_its_description() {
    let (_node, mut app) = lined();
    app.type_text(GOTO, "card work").unwrap();
    app.wait_for("text:Folders").unwrap();
    app.wait_for("text:Card work and refunds · 1 session")
        .unwrap();
    app.wait_for_gone("text:Sessions", GONE).unwrap();
}

#[test]
fn the_at_prefix_lists_sessions_only() {
    let (_node, mut app) = opened();
    app.type_text(GOTO, "@").unwrap();
    app.wait_for("text:tf").unwrap();
    // No command listed: Extensions is one.
    app.wait_for_gone("text:Extensions", GONE).unwrap();
    app.wait_for_gone("text:Folders", GONE).unwrap();
}

#[test]
fn enter_on_a_folder_shows_the_folder() {
    let (_node, mut app) = opened();
    app.type_text(GOTO, "#infra").unwrap();
    app.wait_for("text:Folders").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_gone(GOTO, GONE).unwrap();
    // UX A26: the folder comes to the front (its tf has no tab: the empty state), no New session dialog.
    app.wait_for("text:No session open in this folder").unwrap();
    app.wait_for("text:/start a new one in infra\\.$/").unwrap();
    app.wait_for_gone("text:/^New session$/", GONE).unwrap();
}

#[test]
fn the_greater_than_prefix_lists_commands_only() {
    let (_node, mut app) = opened();
    app.type_text(GOTO, ">ext").unwrap();
    ready(&mut app);
    app.wait_for("text:Extensions").unwrap();
    app.wait_for_gone("text:Sessions", GONE).unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:Extensions for your workspace and for Orrery's agent")
        .unwrap();
}

#[test]
fn enter_on_a_file_asks_the_files_view_to_open_it() {
    let (node, mut app) = opened();
    app.type_text(GOTO, "cart").unwrap();
    app.wait_for("text:Files").unwrap();
    app.wait_for_gone("text:Sessions", GONE).unwrap();
    app.press_key("enter").unwrap();
    let open = node.wait_call(&mut app, "viewCommand", |d| d["name"] == "open-file");
    assert_eq!(open["key"], "files:tree");
    assert_eq!(
        open["args"],
        json!(["C:/Users/me/src/shop/cart.ts", "C:/Users/me"])
    );
    app.wait_for_gone(GOTO, GONE).unwrap();
}

/// Another view (Changes) opens a file with `run("open-file", [path, folder])`: on the desktop it goes to Files'
/// `open-file`, which opens it in the tab's Files pane (decision 0184); the shell makes no file tab of its own.
#[test]
fn open_file_from_another_view_goes_to_files() {
    let (node, mut app) = opened();
    let ask = json!({ "op": "run", "name": "open-file", "args": ["C:/Users/me/src/shop/cart.ts", "C:/Users/me"] });
    app.send_host_event(
        "view.ask",
        json!({ "id": "c1", "key": "changes:panel", "ext": "changes", "ask": ask }),
    )
    .unwrap();
    let open = node.wait_call(&mut app, "viewCommand", |d| d["name"] == "open-file");
    assert_eq!(open["key"], "files:tree");
    assert_eq!(
        open["args"],
        json!(["C:/Users/me/src/shop/cart.ts", "C:/Users/me"])
    );
    let a = node.wait_call(&mut app, "answer", |d| d["id"] == "c1");
    assert_eq!(a["ok"], true, "{a}");
    assert!(
        app.screen().id("label:Tab cart.ts").is_err(),
        "a file tab opened"
    );
}
