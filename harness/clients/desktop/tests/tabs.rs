//! What is open (decision 0167): a press on a session opens its own tab, a group lays out its panes in a row or a
//! column, closing a tab or a pane never stops a session, `close` (ctrl+w in VS Code's keys) closes the focused pane
//! only, the strip's drag reorders, and `[[tabs]]` is read at start and written as it changes (`orrery.tabs` and
//! `orrery.tabsSave`, faked here as `app/src/sessions.rs` answers them).

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use nsh_core::{Points, geometry::point};
use nsh_testing::Headless;
use serde_json::{Value, json};

/// `orrery.sessions`: these shell sessions, no folder.
fn sessions(node: &Node, names: &[&str]) {
    let list: Vec<Value> = names.iter().map(|n| json!({ "name": n })).collect();
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [], "sessions": list.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
}

/// `[[tabs]]` as the host answers it, and every `tabsSave` the shell sends.
fn tabs(node: &Node, saved: Value) -> Arc<Mutex<Vec<Value>>> {
    let log: Arc<Mutex<Vec<Value>>> = Arc::default();
    node.channel.handle("orrery.tabs", move |call| call.resolve(json!({ "tabs": saved.clone(), "dropped": [] })));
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
    Value::Array(names.iter().enumerate().map(|(i, n)| agent(&format!("t-0{}", i + 1), n, &format!("C:/p/{n}"), "running")).collect())
}

/// The rail's row of `name` (left of the centre, under the top bar), not its tab.
fn row(app: &Headless, name: &str) -> String {
    (0..4)
        .map(|i| format!("text:{name} >> nth={i}"))
        .find(|s| app.screen().id(s).is_ok() && { let r = rect(app, s); r.y > 40.0 && r.x < 250.0 })
        .unwrap_or_else(|| panic!("no rail row {name}"))
}

/// Every `label:<l>` drawn, as rects.
fn all(app: &Headless, label: &str) -> Vec<Rect> {
    (0..8).map(|i| format!("label:{label} >> nth={i}")).take_while(|s| app.screen().id(s).is_ok()).map(|s| rect(app, &s)).collect()
}

#[test]
fn a_press_on_a_session_opens_its_own_tab_and_a_second_another() {
    let node = Node::new();
    sessions(&node, &["alpha", "beta"]);
    let log = tabs(&node, json!([]));
    let mut app = start_desktop(&node);
    app.wait_for("text:alpha").unwrap();
    app.press(&row(&app, "alpha")).unwrap();
    app.wait_for("label:Tab alpha").unwrap();
    node.wait_call(&mut app, "request:terminal.open", |_| true);
    app.wait(Duration::from_millis(500)).unwrap();
    app.press(&row(&app, "beta")).unwrap();
    app.wait_for("label:Tab beta").unwrap();
    // Nothing replaced: both tabs, beta in front.
    app.wait_for("label:Tab alpha").unwrap();
    app.wait_for("label:Pane beta").unwrap();
    saved(&mut app, &log, json!([{ "panes": ["alpha"] }, { "panes": ["beta"], "shown": true }]));
    // An open session pressed again shows its tab: no third terminal, no third tab.
    app.wait(Duration::from_millis(500)).unwrap();
    app.press(&row(&app, "alpha")).unwrap();
    app.wait_for("label:Pane alpha").unwrap();
    app.wait_for_gone("label:Pane beta", GONE).unwrap();
    assert_eq!(node.calls("request:terminal.open").len(), 2);
    assert_eq!(all(&app, "Tab alpha").len() + all(&app, "Tab beta").len(), 2);
}

/// A group restored from `[[tabs]]`, its sessions running: each pane's header rect, in the group's order.
fn group(names: &[&str], split: &str) -> Vec<Rect> {
    let node = Node::new();
    sessions(&node, names);
    tabs(&node, json!([{ "split": split, "panes": names, "shown": true }]));
    node.terminals(running(names));
    let mut app = start_desktop(&node);
    for n in names {
        app.wait_for(&format!("label:Pane {n}")).unwrap();
    }
    app.wait(GONE / 3).unwrap();
    // One tab, named after its first session.
    app.wait_for(&format!("label:Tab {} +{}", names[0], names.len() - 1)).unwrap();
    names.iter().map(|n| rect(&app, &format!("label:Pane {n}"))).collect()
}

#[test]
fn a_group_of_two_and_of_three_lays_out_in_a_row() {
    for names in [&["alpha", "beta"][..], &["alpha", "beta", "gamma"][..]] {
        let r = group(names, "row");
        assert!(r.windows(2).all(|w| w[0].x + w[0].w <= w[1].x && (w[0].y - w[1].y).abs() < 1.0), "not side by side: {r:?}");
    }
}

#[test]
fn a_group_of_two_and_of_three_lays_out_in_a_column() {
    for names in [&["alpha", "beta"][..], &["alpha", "beta", "gamma"][..]] {
        let r = group(names, "column");
        assert!(r.windows(2).all(|w| w[0].y + w[0].h < w[1].y && (w[0].x - w[1].x).abs() < 1.0), "not one above the other: {r:?}");
    }
}

#[test]
fn closing_a_tab_never_stops_its_session() {
    let node = Node::new();
    sessions(&node, &["alpha", "beta"]);
    let log = tabs(&node, json!([{ "panes": ["alpha"] }, { "panes": ["beta"], "shown": true }]));
    node.terminals(running(&["alpha", "beta"]));
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab alpha").unwrap();
    app.press("label:Close tab alpha").unwrap();
    app.wait_for_gone("label:Tab alpha", GONE).unwrap();
    app.wait_for("label:Tab beta").unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
    saved(&mut app, &log, json!([{ "panes": ["beta"], "shown": true }]));
}

#[test]
fn close_closes_the_focused_pane_only() {
    let node = Node::new();
    sessions(&node, &["alpha", "beta"]);
    tabs(&node, json!([{ "split": "row", "panes": ["alpha", "beta"], "shown": true }]));
    node.terminals(running(&["alpha", "beta"]));
    let mut about = about();
    about["keys"] = json!({ "preset": "vscode", "bind": {} });
    node.answer("about", about);
    let mut app = start_desktop(&node);
    app.wait_for("label:Pane beta").unwrap();
    node.wait_call(&mut app, "about", |_| true);
    app.wait(Duration::from_millis(200)).unwrap();
    // The first pane has the keys at start.
    app.send_host_event("chord", json!({ "chord": "ctrl+w" })).unwrap();
    app.wait_for_gone("label:Pane alpha", GONE).unwrap();
    app.wait_for("label:Pane beta").unwrap();
    app.wait_for("label:Tab beta").unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn a_tab_dragged_along_the_strip_moves_and_is_saved() {
    let node = Node::new();
    sessions(&node, &["alpha", "beta", "gamma"]);
    let log = tabs(&node, json!([{ "panes": ["alpha"], "shown": true }, { "panes": ["beta"] }, { "panes": ["gamma"] }]));
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab gamma").unwrap();
    app.wait(GONE / 3).unwrap();
    let (a, g) = (rect(&app, "label:Tab alpha"), rect(&app, "label:Tab gamma"));
    // Onto gamma's left half: alpha lands before it.
    app.drag("label:Tab alpha", point(Points(g.x + 10.0 - (a.x + a.w / 2.0)), Points(0.0))).unwrap();
    saved(&mut app, &log, json!([{ "panes": ["beta"] }, { "panes": ["alpha"], "shown": true }, { "panes": ["gamma"] }]));
    assert!(rect(&app, "label:Tab beta").x < rect(&app, "label:Tab alpha").x);
}

#[test]
fn a_saved_tab_whose_session_is_gone_is_dropped() {
    let node = Node::new();
    sessions(&node, &["alpha"]);
    tabs(&node, json!([{ "panes": ["gone"] }, { "panes": ["alpha"], "shown": true }]));
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab alpha").unwrap();
    app.wait(GONE / 3).unwrap();
    assert!(app.screen().id("label:Tab gone").is_err(), "a tab of a deleted session is shown");
}

#[test]
fn a_tab_shows_no_state() {
    let node = Node::new();
    sessions(&node, &["alpha"]);
    tabs(&node, json!([{ "panes": ["alpha"], "shown": true }]));
    node.terminals(running(&["alpha"]));
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab alpha").unwrap();
    app.wait(GONE / 3).unwrap();
    // The rail's row says "running"; nothing in the top bar does.
    assert!(all(&app, "running").iter().all(|r| r.y > 32.0), "a state drawn in the top bar");
}

#[test]
fn a_file_the_files_view_opens_gets_its_tab() {
    let node = Node::new();
    sessions(&node, &["alpha"]);
    let log = tabs(&node, json!([{ "panes": ["alpha"], "shown": true }]));
    node.terminals(running(&["alpha"]));
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab alpha").unwrap();
    app.send_host_event("view.shared", json!({ "ext": "files", "key": "open", "value": { "path": "C:/p/alpha/retry.ts", "root": "C:/p/alpha" } })).unwrap();
    app.wait_for("label:Tab retry.ts").unwrap();
    // The same file again (another call of the view's): still one tab.
    app.send_host_event("view.shared", json!({ "ext": "files", "key": "open", "value": { "path": "C:/p/alpha/retry.ts", "root": "C:/p/alpha", "at": 2 } })).unwrap();
    app.wait(GONE / 3).unwrap();
    assert_eq!(all(&app, "Tab retry.ts").len(), 1);
    // Unsaved edits in it (Files shares the list): its tab wears the dot.
    app.send_host_event("view.shared", json!({ "ext": "files", "key": "unsaved", "value": ["C:/p/alpha/retry.ts"] })).unwrap();
    app.wait_for("label:unsaved").unwrap();
    saved(&mut app, &log, json!([{ "panes": ["alpha"] }, { "file": "C:/p/alpha/retry.ts", "from": "alpha", "shown": true }]));
}

#[test]
fn the_splitter_between_two_panes_gives_one_the_others_room() {
    let node = Node::new();
    sessions(&node, &["alpha", "beta"]);
    tabs(&node, json!([{ "split": "row", "panes": ["alpha", "beta"], "shown": true }]));
    node.terminals(running(&["alpha", "beta"]));
    let mut app = start_desktop(&node);
    app.wait_for("label:Pane beta").unwrap();
    app.wait(GONE / 3).unwrap();
    let (a, b) = (rect(&app, "label:Pane alpha"), rect(&app, "label:Pane beta"));
    // The band is between the two cards, 4 wide, just left of the second's header.
    let grip = (1..16)
        .map(|d| at(&app, b.x - d as f32, 400.0))
        .find(|g| rect(&app, g).w == 4.0)
        .expect("no splitter between the panes");
    app.drag(&grip, point(Points(-100.0), Points(0.0))).unwrap();
    app.wait(GONE / 3).unwrap();
    let (a2, b2) = (rect(&app, "label:Pane alpha"), rect(&app, "label:Pane beta"));
    // The second pane starts 100 further left; the first stays where it was.
    assert!((b2.x - (b.x - 100.0)).abs() <= 10.0 && a2.x == a.x, "{a:?} {b:?} -> {a2:?} {b2:?}");
}
