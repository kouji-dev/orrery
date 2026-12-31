//! The old ADE's next blocked and Back / Forward: `next-waiting` (alt+n in VS Code's keys, the leader's b in Orrery's)
//! shows the next session that needs you, around the end, and says so when none does; `back` and `forward` (alt+← and
//! alt+→ in every preset) walk what was shown, over a tab closed since.

use crate::common;

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};
use std::time::Duration;

/// Sessions `a`, `b`, `c`, each in its own tab, `a` shown (pressed: at start the shell shows one that waits); `states` their terminals' states; `[keys]` as given.
fn three(states: [&str; 3], keys: Value) -> (Node, Headless) {
    let node = Node::new();
    let names = ["a", "b", "c"];
    let list: Vec<Value> = names
        .iter()
        .map(|n| json!({ "name": n, "run": "claude" }))
        .collect();
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": list.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    let saved = json!([{ "panes": ["a"], "shown": true }, { "panes": ["b"] }, { "panes": ["c"] }]);
    node.channel.handle("orrery.tabs", move |call| {
        call.resolve(json!({ "tabs": saved.clone(), "dropped": [] }))
    });
    node.channel.handle("orrery.tabsSave", |call| {
        let tabs = call.data()["tabs"].clone();
        call.resolve(json!({ "tabs": tabs, "dropped": [] }))
    });
    let terms: Vec<Value> = names
        .iter()
        .zip(states)
        .enumerate()
        .map(|(i, (n, s))| agent(&format!("t-0{}", i + 1), n, &format!("C:/p/{n}"), s))
        .collect();
    node.terminals(json!(terms));
    let mut about = about();
    about["keys"] = keys;
    node.answer("about", about);
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab c").unwrap();
    node.wait_call(&mut app, "about", |_| true);
    app.wait(Duration::from_millis(300)).unwrap();
    app.press("label:Tab a").unwrap();
    shown(&mut app, "a");
    (node, app)
}

const VSCODE: fn() -> Value = || json!({ "preset": "vscode", "bind": {} });

fn chord(app: &mut Headless, c: &str) {
    app.send_host_event("chord", json!({ "chord": c })).unwrap();
    app.wait(Duration::from_millis(150)).unwrap();
}

/// Only `name`'s pane is drawn: its tab is the one shown.
fn shown(app: &mut Headless, name: &str) {
    app.wait_for(&format!("label:Pane {name}")).unwrap();
    for other in ["a", "b", "c"].iter().filter(|o| **o != name) {
        app.wait_for_gone(&format!("label:Pane {other}"), GONE)
            .unwrap();
    }
}

/// The waiting session drawn now, of `b` and `c` (they wait in the order they began to: the same millisecond or not).
fn waiting_shown(app: &mut Headless) -> &'static str {
    app.wait(Duration::from_millis(200)).unwrap();
    let now = ["b", "c"]
        .into_iter()
        .find(|n| app.screen().id(&format!("label:Pane {n}")).is_ok())
        .expect("a waiting session is shown");
    shown(app, now);
    now
}

#[test]
fn next_waiting_goes_to_each_waiting_session_and_wraps() {
    let (_node, mut app) = three(["running", "needs-you", "needs-you"], VSCODE());
    chord(&mut app, "alt+n");
    let first = waiting_shown(&mut app);
    chord(&mut app, "alt+n");
    assert_ne!(
        waiting_shown(&mut app),
        first,
        "the next one, not the same again"
    );
    chord(&mut app, "alt+n");
    assert_eq!(waiting_shown(&mut app), first, "around the end");
}

#[test]
fn the_leader_then_b_is_next_waiting() {
    let (_node, mut app) = three(
        ["running", "needs-you", "needs-you"],
        json!({ "preset": "orrery", "bind": {} }),
    );
    let mut seen = Vec::new();
    for _ in 0..2 {
        app.send_host_event("leader", json!({ "key": null }))
            .unwrap();
        app.send_host_event("leader", json!({ "key": "b" }))
            .unwrap();
        seen.push(waiting_shown(&mut app));
    }
    assert_ne!(seen[0], seen[1], "each waiting session in turn");
}

#[test]
fn next_waiting_with_none_waiting_says_so() {
    let (_node, mut app) = three(["running", "running", "running"], VSCODE());
    chord(&mut app, "alt+n");
    app.wait_for("text:No session is waiting for you.").unwrap();
    shown(&mut app, "a");
}

#[test]
fn back_returns_to_the_session_shown_before_and_forward_comes_back() {
    let (_node, mut app) = three(["running"; 3], VSCODE());
    chord(&mut app, "alt+2");
    shown(&mut app, "b");
    chord(&mut app, "alt+shift+left");
    shown(&mut app, "a");
    chord(&mut app, "alt+shift+right");
    shown(&mut app, "b");
}

#[test]
fn back_skips_a_tab_closed_since() {
    // Orrery's own keys: back and forward are in every preset.
    let (_node, mut app) = three(["running"; 3], json!({ "preset": "orrery", "bind": {} }));
    app.press("label:Tab b").unwrap();
    shown(&mut app, "b");
    app.press("label:Tab c").unwrap();
    shown(&mut app, "c");
    app.press("label:Close tab b").unwrap();
    app.wait_for_gone("label:Tab b", GONE).unwrap();
    chord(&mut app, "alt+shift+left");
    shown(&mut app, "a");
}

/// A pressed notification (`terminal.show`, by the terminal's id) shows that session in its own folder: `c` has no
/// tab and its folder is closed, so the leader's third tab (what a press used to pick) is not it.
#[test]
fn a_pressed_notification_shows_its_session_in_its_folder() {
    let node = Node::new();
    let list = json!([{ "name": "a", "run": "claude", "folder": "home" }, { "name": "b", "run": "claude", "folder": "home" }, { "name": "c", "run": "claude", "folder": "work" }]);
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }, { "name": "work", "open": false }], "sessions": list.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    let saved = json!([{ "panes": ["a"], "shown": true }, { "panes": ["b"] }]);
    node.channel.handle("orrery.tabs", move |call| {
        call.resolve(json!({ "tabs": saved.clone(), "dropped": [] }))
    });
    node.channel.handle("orrery.tabsSave", |call| {
        let tabs = call.data()["tabs"].clone();
        call.resolve(json!({ "tabs": tabs, "dropped": [] }))
    });
    // The whole list again, as the host answers every change of it.
    let opened = json!([{ "name": "a", "run": "claude", "folder": "home" }, { "name": "b", "run": "claude", "folder": "home" }, { "name": "c", "run": "claude", "folder": "work" }]);
    node.channel.handle("orrery.folderOpen", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }, { "name": "work", "open": true }], "sessions": opened.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.terminals(json!([
        agent("t-01", "a", "C:/p/a", "running"),
        agent("t-02", "b", "C:/p/b", "running"),
        agent("t-03", "c", "C:/p/c", "done")
    ]));
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab b").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.send_host_event("terminal.show", json!({ "terminal": "t-03" }))
        .unwrap();
    shown(&mut app, "c");
    app.send_host_event("terminal.show", json!({ "terminal": "t-01" }))
        .unwrap();
    shown(&mut app, "a");
}
