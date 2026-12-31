//! The right-click menus of folders and session tabs, on a Windows desktop (the mouse's right button, the app's drawn
//! menu), over the fake sessions store (`common/sessions.rs`), decision 0179: what a folder (a sidebar row, a top-bar
//! tab) offers, and what a session's tab in the strip offers (the session's own acts, now that the sidebar has no
//! session rows), and the call each item sends.

use crate::common;
use crate::common::sessions as store;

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
    assert!(
        ys.windows(2).all(|w| w[0] < w[1]),
        "{labels:?} in order: {ys:?}"
    );
}

/// Every session is in a folder: home (shell, docs), payments (api), infra (tf); all three open in the top bar.
fn homed(node: &Node) -> Store {
    Store::new(
        node,
        json!([{ "name": "home", "open": true }, { "name": "payments", "open": true }, { "name": "infra", "open": true }]),
        json!([
            { "name": "shell", "folder": "home" },
            { "name": "docs", "folder": "home", "dir": "C:/Users/me/code/docs-site", "branch": "main" },
            { "name": "api", "folder": "payments", "dir": "C:\\Users\\me\\code\\payments-service", "branch": "main", "run": "claude" },
            { "name": "tf", "folder": "infra", "dir": "C:/Users/me/code/infra" },
        ]),
    )
}

/// The fixture, api's terminal running (an agent: Claude Code, its tab opens in payments), and tf's tab saved in
/// infra with no terminal (a stopped session with a tab).
fn opened(node: &Node) -> (Store, nsh_testing::Headless) {
    node.terminals(json!([agent(
        "t-01",
        "api",
        "C:/Users/me/code/payments-service",
        "running"
    )]));
    node.answer(
        "tabs",
        json!({ "tabs": [{ "panes": ["tf"] }], "dropped": [] }),
    );
    let store = homed(node);
    let mut app = start_desktop(node);
    app.wait_for("id:rail >> text:infra").unwrap();
    (store, app)
}

/// Brings `folder` in front from the sidebar and waits for the session tab `name` in its strip.
fn show(app: &mut nsh_testing::Headless, folder: &str, tab: &str) {
    app.press(&format!("id:rail >> text:{folder}")).unwrap();
    app.wait_for(&format!("id:tabstrip >> label:Tab {tab}"))
        .unwrap();
}

/// A running session's tab menu lists the tab's own items, then the session's acts (Rename, Edit, Move to folder,
/// Stop, Delete) and the folders to move it to, its own checked, with no "No folder" and no "New folder…"; a stopped
/// one offers Start and no Stop or Continue (a shell has none), and no "Open" items (the tab is open).
#[test]
fn a_session_tabs_menu_lists_its_acts_and_its_folders() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    show(&mut app, "payments", "api");
    app.right_click("label:Tab api").unwrap();
    in_order(
        &mut app,
        &[
            "Close tab",
            "Close others",
            "Close to the right",
            "Rename",
            "Edit session…",
            "Move to folder",
            "Stop session",
            "Delete session…",
        ],
    );
    // It runs: no Start or Continue; the tab is open: no Open items.
    for gone in [
        "Start session",
        "Open in a new tab",
        "Open beside the current one",
    ] {
        assert!(
            app.screen().id(&item(gone)).is_err(),
            "{gone} is offered on a tab"
        );
    }
    app.hover(&item("Move to folder")).unwrap();
    app.wait_for(&sub("payments")).unwrap();
    let subs = ["home", "payments", "infra"];
    let ys: Vec<f32> = subs.iter().map(|l| rect(&app, &sub(l)).y).collect();
    assert!(
        ys.windows(2).all(|w| w[0] < w[1]),
        "the folders in order: {ys:?}"
    );
    assert!(
        app.screen().id(&sub("No folder")).is_err()
            && app.screen().id(&sub("New folder…")).is_err()
    );
    let checked: Vec<_> = subs
        .iter()
        .filter(|l| {
            app.screen().accessibility_state(&sub(l)).unwrap().checked
                == Some(nsh_core::Checked::True)
        })
        .collect();
    assert_eq!(checked, [&"payments"]);
    app.press_key("escape").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone(&item("Rename"), GONE).unwrap();
    // A shell that is stopped: Start, no Stop, and no Continue (a shell has none).
    show(&mut app, "infra", "tf");
    app.right_click("label:Tab tf").unwrap();
    in_order(&mut app, &["Rename", "Start session", "Delete session…"]);
    assert!(app.screen().id(&item("Stop session")).is_err());
    assert!(
        app.screen()
            .id(&item("Continue last conversation"))
            .is_err()
    );
}

/// Move to folder sends the session, the folder and no `before`.
#[test]
fn move_to_folder_sends_the_folder() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    show(&mut app, "infra", "tf");
    app.right_click("label:Tab tf").unwrap();
    app.hover(&item("Move to folder")).unwrap();
    app.press(&sub("payments")).unwrap();
    assert_eq!(
        store.wait(&mut app, "sessionMove", |_| true),
        json!({ "name": "tf", "folder": "payments", "before": null })
    );
}

/// Rename on a session's tab types the new name in the tab (Esc leaves it); Edit session… opens the dialog.
#[test]
fn rename_and_edit_session_open_the_field_and_the_dialog() {
    let node = Node::new();
    let (_store, mut app) = opened(&node);
    show(&mut app, "infra", "tf");
    app.right_click("label:Tab tf").unwrap();
    app.press(&item("Rename")).unwrap();
    app.wait_for("label:The session's name").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("label:The session's name", GONE).unwrap();
    app.right_click("label:Tab tf").unwrap();
    app.press(&item("Edit session…")).unwrap();
    app.wait_for("text:Edit session").unwrap();
}

/// Delete asks first, then stops a running session's terminal and removes the session; a stopped one goes at once with Undo and
/// closes nothing.
#[test]
fn delete_asks_first_stops_and_removes_the_session() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    show(&mut app, "payments", "api");
    app.right_click("label:Tab api").unwrap();
    app.press(&item("Delete session…")).unwrap();
    app.wait_for("text:Delete session api?").unwrap();
    store.never(&mut app, "sessionRemove");
    app.press("text:/^Delete$/").unwrap();
    node.wait_call(&mut app, "request:terminal.close", |d| {
        d["terminal"] == "t-01"
    });
    assert_eq!(
        store.wait(&mut app, "sessionRemove", |_| true),
        json!({ "name": "api" })
    );
    // Stopped: deleted at once with Undo, no question, and closes nothing.
    show(&mut app, "infra", "tf");
    app.right_click("label:Tab tf").unwrap();
    app.press(&item("Delete session…")).unwrap();
    app.wait_for("text:Deleted session tf").unwrap();
    app.wait_for("text:Undo").unwrap();
    store.wait(&mut app, "sessionRemove", |d| *d == json!({ "name": "tf" }));
}

/// Start runs a stopped session's terminal in its directory; Stop closes a running one and keeps the session.
#[test]
fn the_menus_start_and_stop_keep_the_session() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    show(&mut app, "infra", "tf");
    app.right_click("label:Tab tf").unwrap();
    app.press(&item("Start session")).unwrap();
    let open = node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "tf");
    assert_eq!(open["cwd"], "C:/Users/me/code/infra");
    // api runs and reports no work: Stop closes it at once.
    show(&mut app, "payments", "api");
    app.right_click("label:Tab api").unwrap();
    app.press(&item("Stop session")).unwrap();
    node.wait_call(&mut app, "request:terminal.close", |d| {
        d["terminal"] == "t-01"
    });
    store.never(&mut app, "sessionRemove");
}

/// A folder's menu (a sidebar row) offers New session here, Rename and Delete folder; Rename types in the row.
#[test]
fn a_folders_menu_offers_new_session_here_rename_and_delete() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    app.right_click("id:rail >> text:infra").unwrap();
    in_order(&mut app, &["New session here…", "Rename", "Delete folder"]);
    app.press(&item("Rename")).unwrap();
    let field = "label:The folder's name";
    app.wait_for(field).unwrap();
    app.clear(field).unwrap();
    app.type_text(field, "ops").unwrap();
    app.submit(field).unwrap();
    assert_eq!(
        store.wait(&mut app, "folderSave", |_| true),
        json!({ "was": "infra", "name": "ops" })
    );
    app.wait_for("id:rail >> text:ops").unwrap();
}

/// A folder's tab in the top bar offers the same menu as its row in the sidebar.
#[test]
fn a_folder_tab_in_the_top_bar_offers_the_same_menu() {
    let node = Node::new();
    let (store, mut app) = opened(&node);
    app.right_click("id:folder-tab:infra").unwrap();
    in_order(&mut app, &["New session here…", "Rename", "Delete folder"]);
    app.press(&item("Delete folder")).unwrap();
    store.wait(&mut app, "folderRemove", |d| {
        *d == json!({ "name": "infra" })
    });
}

/// Icons only: a plate's right press opens the folder's menu.
#[test]
fn icons_only_a_folders_right_press_opens_its_menu() {
    let node = Node::new();
    let mut a = about();
    a["layout"]["rail"] = json!("icons");
    node.answer("about", a);
    let store = homed(&node);
    let mut app = start_desktop(&node);
    app.wait_for("id:rail >> label:/^Folder infra,/").unwrap();
    app.right_click("id:rail >> label:/^Folder infra,/")
        .unwrap();
    in_order(&mut app, &["New session here…", "Rename", "Delete folder"]);
    app.press(&item("Delete folder")).unwrap();
    store.wait(&mut app, "folderRemove", |d| {
        *d == json!({ "name": "infra" })
    });
}
