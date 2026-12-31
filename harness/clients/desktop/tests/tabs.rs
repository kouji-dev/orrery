//! What is open (decisions 0167 and 0179): a session opened from the strip's list gets its own tab under its folder,
//! the strip holds the folder in front's tabs only, a group lays out its panes in a row or a column, closing a tab or a pane never stops a session, `close` (ctrl+w in VS Code's keys) closes the focused pane
//! only, the strip's drag reorders, and `[[tabs]]` is read at start and written as it changes (`orrery.tabs` and
//! `orrery.tabsSave`, faked here as `app/src/sessions.rs` answers them).

use crate::common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use nsh_core::{Points, geometry::point};
use nsh_testing::Headless;
use serde_json::{Value, json};

/// `orrery.sessions`: these shell sessions, in `home`, the one open folder.
fn sessions(node: &Node, names: &[&str]) {
    let list: Vec<Value> = names.iter().map(|n| json!({ "name": n })).collect();
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": list.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
}

/// `[[tabs]]` as the host answers it, and every `tabsSave` the shell sends.
fn tabs(node: &Node, saved: Value) -> Arc<Mutex<Vec<Value>>> {
    let log: Arc<Mutex<Vec<Value>>> = Arc::default();
    node.channel.handle("orrery.tabs", move |call| {
        call.resolve(json!({ "tabs": saved.clone(), "dropped": [] }))
    });
    let me = log.clone();
    node.channel.handle("orrery.tabsSave", move |call| {
        let list = call.data()["tabs"].clone();
        me.lock().unwrap().push(list.clone());
        call.resolve(json!({ "tabs": list, "dropped": [] }));
    });
    log
}

/// Waits for a `tabsSave` whose list is `want`.
fn saved(app: &mut Headless, log: &Arc<Mutex<Vec<Value>>>, want: Value) {
    for _ in 0..60 {
        if log.lock().unwrap().iter().any(|v| *v == want) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("no tabsSave of {want}; sent {:?}", log.lock().unwrap());
}

fn running(names: &[&str]) -> Value {
    Value::Array(
        names
            .iter()
            .enumerate()
            .map(|(i, n)| agent(&format!("t-0{}", i + 1), n, &format!("C:/p/{n}"), "running"))
            .collect(),
    )
}

/// Every `label:<l>` drawn, as rects.
fn all(app: &Headless, label: &str) -> Vec<Rect> {
    (0..8)
        .map(|i| format!("label:{label} >> nth={i}"))
        .take_while(|s| app.screen().id(s).is_ok())
        .map(|s| rect(app, &s))
        .collect()
}

/// Opens the session `name` from the strip's list of the folder's sessions that have no tab (`id:strip-more`).
fn open_from_strip(app: &mut Headless, name: &str) {
    app.press("id:strip-more").unwrap();
    app.press(&format!("id:menu >> label:{name} · stopped"))
        .unwrap();
}

/// A session opened from the strip's list gets its own tab (started when stopped), a second another tab; an open
/// session's tab pressed shows it again, with no third terminal and no third tab.
#[test]
fn a_session_opened_from_the_strips_list_gets_its_own_tab_and_a_second_another() {
    let node = Node::new();
    sessions(&node, &["alpha", "beta"]);
    let log = tabs(&node, json!([]));
    let mut app = start_desktop(&node);
    // Both sessions are in the folder and none has a tab: the strip says how many, and `+` is New session here.
    app.wait_for("label:2 more sessions").unwrap();
    app.wait_for("label:New session").unwrap();
    open_from_strip(&mut app, "alpha");
    app.wait_for("label:Tab alpha").unwrap();
    node.wait_call(&mut app, "request:terminal.open", |_| true);
    app.wait_for("label:1 more sessions").unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    open_from_strip(&mut app, "beta");
    app.wait_for("label:Tab beta").unwrap();
    // Nothing replaced: both tabs, beta in front; no session is left to list.
    app.wait_for("label:Tab alpha").unwrap();
    app.wait_for("label:Pane beta").unwrap();
    app.wait_for_gone("id:strip-more", GONE).unwrap();
    saved(
        &mut app,
        &log,
        json!([{ "panes": ["alpha"] }, { "panes": ["beta"], "shown": true }]),
    );
    app.wait(Duration::from_millis(500)).unwrap();
    app.press("label:Tab alpha").unwrap();
    app.wait_for("label:Pane alpha").unwrap();
    app.wait_for_gone("label:Pane beta", GONE).unwrap();
    assert_eq!(node.calls("request:terminal.open").len(), 2);
    assert_eq!(
        all(&app, "Tab alpha").len() + all(&app, "Tab beta").len(),
        2
    );
}

/// `orrery.sessions`: `home` and `work` open, `alpha` in `home` and `beta` in `work`.
fn two_folders(node: &Node) {
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({
            "folders": [{ "name": "home", "open": true }, { "name": "work", "open": true }],
            "sessions": [{ "name": "alpha", "folder": "home" }, { "name": "beta", "folder": "work" }],
            "shells": [], "shell": null, "home": "C:/Users/me", "found": []
        }))
    });
}

/// The strip under the top bar holds the tabs of the folder in front only; closing the folder's last shown tab keeps
/// that folder in front with its empty state, and never jumps to another folder.
#[test]
fn the_strip_holds_only_the_tabs_of_the_folder_in_front_and_closing_the_shown_tab_keeps_that_folder()
 {
    let node = Node::new();
    two_folders(&node);
    tabs(
        &node,
        json!([{ "panes": ["alpha"], "shown": true }, { "panes": ["beta"], "shown": true }]),
    );
    node.terminals(running(&["alpha", "beta"]));
    let mut app = start_desktop(&node);
    app.wait_for("id:folder-tab:home").unwrap();
    app.wait_for("id:folder-tab:work").unwrap();
    app.wait_for("label:Tab alpha").unwrap();
    assert!(
        app.screen().id("label:Tab beta").is_err(),
        "a tab of another folder is in the strip"
    );
    app.press("id:folder-tab:work").unwrap();
    app.wait_for("label:Tab beta").unwrap();
    app.wait_for_gone("label:Tab alpha", GONE).unwrap();
    app.press("label:Close tab beta").unwrap();
    app.wait_for("text:No session open in this folder").unwrap();
    app.wait_for("label:Close folder work").unwrap();
    app.wait_for_gone("label:Tab alpha", GONE).unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
}

/// A group restored from `[[tabs]]`, its sessions running: each pane's header rect, in the group's order.
fn group(names: &[&str], split: &str) -> Vec<Rect> {
    let node = Node::new();
    sessions(&node, names);
    tabs(
        &node,
        json!([{ "split": split, "panes": names, "shown": true }]),
    );
    node.terminals(running(names));
    let mut app = start_desktop(&node);
    for n in names {
        app.wait_for(&format!("label:Pane {n}")).unwrap();
    }
    app.wait(GONE / 3).unwrap();
    // One tab, named after its first session.
    app.wait_for(&format!("label:Tab {} +{}", names[0], names.len() - 1))
        .unwrap();
    names
        .iter()
        .map(|n| rect(&app, &format!("label:Pane {n}")))
        .collect()
}

#[test]
fn a_group_of_two_and_of_three_lays_out_in_a_row() {
    for names in [&["alpha", "beta"][..], &["alpha", "beta", "gamma"][..]] {
        let r = group(names, "row");
        assert!(
            r.windows(2)
                .all(|w| w[0].x + w[0].w <= w[1].x && (w[0].y - w[1].y).abs() < 1.0),
            "not side by side: {r:?}"
        );
    }
}

#[test]
fn a_group_of_two_and_of_three_lays_out_in_a_column() {
    for names in [&["alpha", "beta"][..], &["alpha", "beta", "gamma"][..]] {
        let r = group(names, "column");
        assert!(
            r.windows(2)
                .all(|w| w[0].y + w[0].h < w[1].y && (w[0].x - w[1].x).abs() < 1.0),
            "not one above the other: {r:?}"
        );
    }
}

#[test]
fn closing_a_tab_never_stops_its_session() {
    let node = Node::new();
    sessions(&node, &["alpha", "beta"]);
    let log = tabs(
        &node,
        json!([{ "panes": ["alpha"] }, { "panes": ["beta"], "shown": true }]),
    );
    node.terminals(running(&["alpha", "beta"]));
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab alpha").unwrap();
    app.press("label:Close tab alpha").unwrap();
    app.wait_for_gone("label:Tab alpha", GONE).unwrap();
    app.wait_for("label:Tab beta").unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
    saved(
        &mut app,
        &log,
        json!([{ "panes": ["beta"], "shown": true }]),
    );
}

#[test]
fn close_closes_the_focused_pane_only() {
    let node = Node::new();
    sessions(&node, &["alpha", "beta"]);
    tabs(
        &node,
        json!([{ "split": "row", "panes": ["alpha", "beta"], "shown": true }]),
    );
    node.terminals(running(&["alpha", "beta"]));
    let mut about = about();
    about["keys"] = json!({ "preset": "vscode", "bind": {} });
    node.answer("about", about);
    let mut app = start_desktop(&node);
    app.wait_for("label:Pane beta").unwrap();
    node.wait_call(&mut app, "about", |_| true);
    app.wait(Duration::from_millis(200)).unwrap();
    // The first pane has the keys at start.
    app.send_host_event("chord", json!({ "chord": "ctrl+w" }))
        .unwrap();
    app.wait_for_gone("label:Pane alpha", GONE).unwrap();
    app.wait_for("label:Pane beta").unwrap();
    app.wait_for("label:Tab beta").unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn a_tab_dragged_along_the_strip_moves_and_is_saved() {
    let node = Node::new();
    sessions(&node, &["alpha", "beta", "gamma"]);
    let log = tabs(
        &node,
        json!([{ "panes": ["alpha"], "shown": true }, { "panes": ["beta"] }, { "panes": ["gamma"] }]),
    );
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab gamma").unwrap();
    app.wait(GONE / 3).unwrap();
    let (a, g) = (rect(&app, "label:Tab alpha"), rect(&app, "label:Tab gamma"));
    // Onto gamma's left half: alpha lands before it.
    app.drag(
        "label:Tab alpha",
        point(Points(g.x + 10.0 - (a.x + a.w / 2.0)), Points(0.0)),
    )
    .unwrap();
    saved(
        &mut app,
        &log,
        json!([{ "panes": ["beta"] }, { "panes": ["alpha"], "shown": true }, { "panes": ["gamma"] }]),
    );
    assert!(rect(&app, "label:Tab beta").x < rect(&app, "label:Tab alpha").x);
}

#[test]
fn a_saved_tab_whose_session_is_gone_is_dropped() {
    let node = Node::new();
    sessions(&node, &["alpha"]);
    tabs(
        &node,
        json!([{ "panes": ["gone"] }, { "panes": ["alpha"], "shown": true }]),
    );
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab alpha").unwrap();
    app.wait(GONE / 3).unwrap();
    assert!(
        app.screen().id("label:Tab gone").is_err(),
        "a tab of a deleted session is shown"
    );
}

#[test]
fn a_session_tab_and_its_folders_tab_show_the_state() {
    let node = Node::new();
    sessions(&node, &["alpha"]);
    tabs(&node, json!([{ "panes": ["alpha"], "shown": true }]));
    node.terminals(running(&["alpha"]));
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab alpha").unwrap();
    app.wait(GONE / 3).unwrap();
    // Decision 0179 §8: the session's mark is on its tab in the strip (under the 32-point bar), the folder's strongest on its bar tab.
    let marks = all(&app, "running");
    assert!(
        marks.iter().any(|r| r.y >= 32.0 && r.y < 60.0),
        "no state on the session's tab: {marks:?}"
    );
    assert!(
        marks.iter().any(|r| r.y < 32.0),
        "no state on the folder's tab: {marks:?}"
    );
}

#[test]
fn the_splitter_between_two_panes_gives_one_the_others_room() {
    let node = Node::new();
    sessions(&node, &["alpha", "beta"]);
    tabs(
        &node,
        json!([{ "split": "row", "panes": ["alpha", "beta"], "shown": true }]),
    );
    node.terminals(running(&["alpha", "beta"]));
    let mut app = start_desktop(&node);
    app.wait_for("label:Pane beta").unwrap();
    app.wait(GONE / 3).unwrap();
    let (a, b) = (
        rect(&app, "label:Pane alpha"),
        rect(&app, "label:Pane beta"),
    );
    // The band is between the two cards, 4 wide, just left of the second's header.
    let grip = (1..16)
        .map(|d| at(&app, b.x - d as f32, 400.0))
        .find(|g| rect(&app, g).w == 4.0)
        .expect("no splitter between the panes");
    app.drag(&grip, point(Points(-100.0), Points(0.0))).unwrap();
    app.wait(GONE / 3).unwrap();
    let (a2, b2) = (
        rect(&app, "label:Pane alpha"),
        rect(&app, "label:Pane beta"),
    );
    // The second pane starts 100 further left; the first stays where it was.
    assert!(
        (b2.x - (b.x - 100.0)).abs() <= 10.0 && a2.x == a.x,
        "{a:?} {b:?} -> {a2:?} {b2:?}"
    );
}

/// A folder's tab takes the width its name needs (it was capped at 220 points and cut the name short while the bar had room).
#[test]
fn a_folder_tab_takes_the_room_its_name_needs_before_the_ellipsis() {
    let node = Node::new();
    let name = "a-folder-whose-name-is-long-enough-to-pass-the-old-220-point-cap";
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": name, "open": true }], "sessions": [{ "name": "alpha", "folder": name }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    tabs(&node, json!([]));
    let mut app = start_desktop(&node);
    app.wait_for(&format!("id:folder-tab:{name}")).unwrap();
    let tab = rect(&app, &format!("id:folder-tab:{name}"));
    let strip = rect(&app, "id:folderstrip");
    assert!(
        tab.w > 220.0,
        "the folder's tab stops at 220 points: {tab:?}"
    );
    assert!(
        tab.x >= strip.x && tab.x + tab.w <= strip.x + strip.w,
        "{tab:?} beyond the bar's strip {strip:?}"
    );
}

/// Closing the only open folder keeps it closed: the host answers the folder still closed (`folderOpen` with no
/// `open`), and no tab for it comes back. The host's own file rule is its spec's (`app/src/sessions.rs`).
#[test]
fn closing_the_last_open_folder_keeps_it_closed() {
    let node = Node::new();
    sessions(&node, &["alpha"]);
    tabs(&node, json!([{ "panes": ["alpha"], "shown": true }]));
    node.channel.handle("orrery.folderOpen", |call| {
        call.resolve(json!({ "folders": [{ "name": "home" }], "sessions": [{ "name": "alpha", "folder": "home" }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    let mut app = start_desktop(&node);
    app.wait_for("id:folder-tab:home").unwrap();
    app.press("label:Close folder home").unwrap();
    app.wait_for_gone("id:folder-tab:home", GONE).unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    assert!(
        app.screen().id("id:folder-tab:home").is_err(),
        "the closed last folder came back"
    );
}
