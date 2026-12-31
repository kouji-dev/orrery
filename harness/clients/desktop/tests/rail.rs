//! The rail around its list (the list itself: `sessions_rail.rs`): the same in both modes, a store that cannot be
//! read, the empty states (no folder, a folder with no tab open), and the top bar's theme button.

use crate::common;
use crate::common::sessions as store;

use common::*;
use serde_json::json;
use store::*;

/// The sidebar lists the same folders in IDE mode as in the other mode, with its header and its New session button.
#[test]
fn the_rail_lists_the_same_folders_in_ide_mode() {
    let node = Node::new();
    fixture(&node);
    let mut app = start_desktop(&node);
    app.wait_for("id:rail >> text:infra").unwrap();
    app.press("text:IDE").unwrap();
    app.wait_for("text:FOLDERS").unwrap();
    app.wait_for("id:rail >> text:payments").unwrap();
    app.wait_for("id:rail >> text:infra").unwrap();
    app.wait_for("id:rail >> label:New session").unwrap();
}

/// A store that cannot be read says so with the fix (the file's line, then reopen), in the sidebar.
#[test]
fn sessions_that_cannot_be_read_say_so_with_the_fix() {
    let node = Node::new();
    node.channel.handle("orrery.sessions", |call| {
        call.reply(Err(refused(
            "config-ade.toml does not parse",
            "Fix line 3, then reopen the window",
        )))
    });
    let mut app = start_desktop(&node);
    app.wait_for("text:The folders could not be read").unwrap();
    app.wait_for("text:/Fix line 3, then reopen the window/")
        .unwrap();
}

/// No folder at all: the sidebar says "No folders yet" and how to make one, the status bar counts zero, and the
/// centre says "No session open" (no folder to say "in this folder" of).
#[test]
fn no_folder_reads_no_folders_yet() {
    let node = Node::new();
    Store::new(&node, json!([]), json!([]));
    let mut app = start_desktop(&node);
    app.wait_for("text:No folders yet").unwrap();
    app.wait_for("text:0 folders · 0 sessions").unwrap();
    app.wait_for("text:/^No session open$/").unwrap();
}

/// A folder in front with no tab open in it says "No session open in this folder", and its strip offers its sessions.
#[test]
fn a_folder_with_no_tab_open_says_so() {
    let node = Node::new();
    Store::new(
        &node,
        json!([{ "name": "home", "open": true }, { "name": "payments", "open": true }]),
        json!([{ "name": "shell", "folder": "home" }, { "name": "api", "folder": "payments", "dir": "C:/p/api" }]),
    );
    let mut app = start_desktop(&node);
    app.wait_for("text:No session open in this folder").unwrap();
    assert!(app.screen().id("text:/^No session open$/").is_err());
    app.wait_for("label:1 more sessions").unwrap();
    // Another folder in front: the same, for it.
    app.press("id:rail >> text:payments").unwrap();
    app.wait_for("text:No session open in this folder").unwrap();
}

/// The theme button shows light and writes it, and back.
#[test]
fn the_theme_button_shows_light_and_writes_it() {
    let node = Node::new();
    fixture(&node);
    let mut app = start(&node);
    app.wait_for("id:rail >> label:New session").unwrap();
    app.press(&bar_icon(&app, "Theme")).unwrap();
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["look", "theme"]) && d["value"] == "light"
    });
    // And back.
    app.press(&bar_icon(&app, "Theme")).unwrap();
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["look", "theme"]) && d["value"] == "dark"
    });
}
