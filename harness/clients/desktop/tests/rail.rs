//! The rail around its list (the list itself: `sessions_rail.rs`): the same in both modes, a store that cannot be
//! read, the empty state, and the top bar's theme button.

mod common;
#[path = "common/sessions.rs"]
mod store;

use common::*;
use serde_json::json;
use store::*;

#[test]
fn the_rail_lists_the_same_sessions_in_ide_mode() {
    let node = Node::new();
    fixture(&node);
    let mut app = start_desktop(&node);
    app.wait_for("text:tf").unwrap();
    app.press("text:IDE").unwrap();
    app.wait_for("text:SESSIONS").unwrap();
    app.wait_for("text:payments").unwrap();
    app.wait_for("text:tf").unwrap();
    app.wait_for("id:rail >> label:New session").unwrap();
}

#[test]
fn sessions_that_cannot_be_read_say_so_with_the_fix() {
    let node = Node::new();
    node.channel.handle("orrery.sessions", |call| call.reply(Err(refused("config-ade.toml does not parse", "Fix line 3, then reopen the window"))));
    let mut app = start_desktop(&node);
    app.wait_for("text:The sessions could not be read").unwrap();
    app.wait_for("text:/Fix line 3, then reopen the window/").unwrap();
}

#[test]
fn no_session_and_no_folder_reads_no_sessions_yet() {
    let node = Node::new();
    Store::new(&node, json!([]), json!([]));
    let mut app = start_desktop(&node);
    app.wait_for("text:No sessions yet").unwrap();
    app.wait_for("text:0 folders · 0 sessions").unwrap();
}

#[test]
fn the_theme_button_shows_light_and_writes_it() {
    let node = Node::new();
    fixture(&node);
    let mut app = start(&node);
    app.wait_for("id:rail >> label:New session").unwrap();
    app.press(&bar_icon(&app, "Theme")).unwrap();
    node.wait_call(&mut app, "setting", |d| d["key"] == json!(["look", "theme"]) && d["value"] == "light");
    // And back.
    app.press(&bar_icon(&app, "Theme")).unwrap();
    node.wait_call(&mut app, "setting", |d| d["key"] == json!(["look", "theme"]) && d["value"] == "dark");
}
