//! The rail's right-click menus, on a Windows desktop (the mouse's right button, the app's drawn menu), over the
//! fake sessions store (`common/sessions.rs`): what a session and a folder offer, and the call each item sends.

mod common;
#[path = "common/sessions.rs"]
mod store;

use common::*;
use serde_json::json;
use store::*;

/// An item of the open menu, by its words.
fn item(label: &str) -> String {
    format!("id:menu >> label:{label}")
}
/// An item of the open submenu.
fn sub(label: &str) -> String {
    format!("id:submenu >> label:{label}")
}
/// The items of the open menu named, top to bottom, are all there in that order.
fn in_order(app: &mut nsh_testing::Headless, labels: &[&str]) {
    app.wait_for(&item(labels[0])).unwrap();
    let ys: Vec<f32> = labels.iter().map(|l| rect(app, &item(l)).y).collect();
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "{labels:?} in order: {ys:?}");
}

/// The fixture, api's terminal running (an agent: Claude Code).
fn opened(node: &Node) -> (Store, nsh_testing::Headless) {
    node.terminals(json!([agent("t-01", "api", "C:/Users/me/code/payments-service", "running")]));
    let store = fixture(node);
    let mut app = start_desktop(node);
    app.wait_for("text:tf").unwrap();
    (store, app)
}

#[test]
fn a_sessions_menu_lists_its_acts_and_its_folders() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    app.right_click("id:rail >> text:api").unwrap();
    in_order(&mut app, &["Open in a new tab", "Open beside the current one", "Rename", "Edit session…", "Move to folder", "Stop session", "Delete session…"]);
    // It runs: no Start or Continue.
    assert!(app.screen().id(&item("Start session")).is_err());
    app.hover(&item("Move to folder")).unwrap();
    app.wait_for(&sub("payments")).unwrap();
    let subs = ["No folder", "payments", "infra", "New folder…"];
    let ys: Vec<f32> = subs.iter().map(|l| rect(&app, &sub(l)).y).collect();
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "the folders in order: {ys:?}");
    let checked: Vec<_> = subs
        .iter()
        .filter(|l| app.screen().accessibility_state(&sub(l)).unwrap().checked == Some(nsh_core::Checked::True))
        .collect();
    assert_eq!(checked, [&"payments"]);
    app.press_key("escape").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone(&item("Rename"), GONE).unwrap();
    // A shell that is stopped: Start, no Stop, and no Continue (a shell has none).
    app.right_click("text:tf").unwrap();
    in_order(&mut app, &["Rename", "Start session", "Delete session…"]);
    assert!(app.screen().id(&item("Stop session")).is_err());
    assert!(app.screen().id(&item("Continue last conversation")).is_err());
}

#[test]
fn move_to_folder_sends_the_folder_and_no_folder_sends_none() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    app.right_click("text:tf").unwrap();
    app.hover(&item("Move to folder")).unwrap();
    app.press(&sub("payments")).unwrap();
    assert_eq!(store.wait(&mut app, "sessionMove", |_| true), json!({ "name": "tf", "folder": "payments", "before": null }));
    app.right_click("text:tf").unwrap();
    app.hover(&item("Move to folder")).unwrap();
    app.press(&sub("No folder")).unwrap();
    store.wait(&mut app, "sessionMove", |d| *d == json!({ "name": "tf", "folder": null, "before": null }));
}

#[test]
fn move_to_a_new_folder_names_it_in_place_then_moves() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    app.right_click("text:tf").unwrap();
    app.hover(&item("Move to folder")).unwrap();
    app.press(&sub("New folder…")).unwrap();
    let field = "label:The new folder's name";
    app.type_text(field, "ops").unwrap();
    app.submit(field).unwrap();
    store.wait(&mut app, "folderSave", |d| d["name"] == "ops");
    store.wait(&mut app, "sessionMove", |d| *d == json!({ "name": "tf", "folder": "ops", "before": null }));
}

#[test]
fn rename_and_edit_session_open_the_field_and_the_dialog() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    app.right_click("text:tf").unwrap();
    app.press(&item("Rename")).unwrap();
    app.wait_for("label:The session's name").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("label:The session's name", GONE).unwrap();
    app.right_click("text:tf").unwrap();
    app.press(&item("Edit session…")).unwrap();
    app.wait_for("text:Edit session").unwrap();
}

#[test]
fn delete_asks_first_stops_and_removes_the_session() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    app.right_click("id:rail >> text:api").unwrap();
    app.press(&item("Delete session…")).unwrap();
    app.wait_for("text:Delete session api?").unwrap();
    store.never(&mut app, "sessionRemove");
    app.press("text:/^Delete$/").unwrap();
    node.wait_call(&mut app, "request:terminal.close", |d| d["terminal"] == "t-01");
    assert_eq!(store.wait(&mut app, "sessionRemove", |_| true), json!({ "name": "api" }));
    // Stopped: it asks too, and closes nothing.
    app.right_click("text:tf").unwrap();
    app.press(&item("Delete session…")).unwrap();
    app.wait_for("text:Delete session tf?").unwrap();
    app.press("text:/^Delete$/").unwrap();
    store.wait(&mut app, "sessionRemove", |d| *d == json!({ "name": "tf" }));
}

#[test]
fn the_menus_start_and_stop_keep_the_session() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    app.right_click("text:tf").unwrap();
    app.press(&item("Start session")).unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "tf");
    assert_eq!(open["cwd"], "C:/Users/me/code/infra");
    // api runs and reports no work: Stop closes it at once.
    app.right_click("id:rail >> text:api").unwrap();
    app.press(&item("Stop session")).unwrap();
    node.wait_call(&mut app, "request:terminal.close", |d| d["terminal"] == "t-01");
    store.never(&mut app, "sessionRemove");
}

#[test]
fn a_folders_menu_offers_new_session_here_rename_and_delete() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    app.right_click("text:infra").unwrap();
    in_order(&mut app, &["New session here…", "Rename", "Delete folder"]);
    app.press(&item("Rename")).unwrap();
    let field = "label:The folder's name";
    app.wait_for(field).unwrap();
    app.clear(field).unwrap();
    app.type_text(field, "ops").unwrap();
    app.submit(field).unwrap();
    assert_eq!(store.wait(&mut app, "folderSave", |_| true), json!({ "was": "infra", "name": "ops" }));
    app.wait_for("text:ops").unwrap();
}

#[test]
fn icons_only_a_folders_right_press_opens_its_menu() {
    let node = Node::new();
    let mut a = about();
    a["layout"]["rail"] = json!("icons");
    node.answer("about", a);
    let store = fixture(&node);
    let mut app = start_desktop(&node);
    app.wait_for("label:Folder infra").unwrap();
    app.right_click("label:Folder infra").unwrap();
    in_order(&mut app, &["New session here…", "Rename", "Delete folder"]);
    app.press(&item("Delete folder")).unwrap();
    store.wait(&mut app, "folderRemove", |d| *d == json!({ "name": "infra" }));
}
