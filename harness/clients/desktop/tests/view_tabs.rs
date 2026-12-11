//! A view placed `tab` (Git graph, Search…) is a desk tab, as a file is: opened by the leader key or the pane's … menu
//! (Open view), it adds one tab to the strip and fills the centre; opened again it shows the same tab; closed, it goes
//! with the app's tab of it; it never joins a group. Against the fake node.

mod common;

use std::time::Duration;

use common::*;
use nsh_core::{Points, geometry::point};
use nsh_testing::Headless;
use serde_json::{Value, json};

const GRAPH: &str = "git-graph:graph";

/// `api` in a repository (`C:/p/pay`), `sh` in the home folder, each in its own tab, `api` shown; both running.
/// Views: Git graph (a repository's), Search (any session's), Files' file view (never offered).
fn opened() -> (Node, Headless) {
    let node = Node::new();
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": [{ "name": "api", "dir": "C:/p/pay" }, { "name": "sh", "dir": "C:/Users/me" }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.channel.handle("orrery.tabs", |call| call.resolve(json!({ "tabs": [{ "panes": ["api"], "shown": true }, { "panes": ["sh"] }], "dropped": [] })));
    node.channel.handle("orrery.tabsSave", |call| call.resolve(json!({})));
    node.on("git", |d: &Value| {
        let folder = d["folder"].as_str().unwrap_or_default();
        Ok(if folder.starts_with("C:/p/") {
            json!({ "code": 0, "out": format!("{folder}\nmain\n"), "err": "" })
        } else {
            json!({ "code": 128, "out": "", "err": "fatal: not a git repository" })
        })
    });
    let mut graph = view(GRAPH, "Git graph", "tab");
    graph["shows"] = json!("repository");
    node.answer("views", json!([graph, view("search:tab", "Search", "tab"), view("files:file", "File", "tab")]));
    node.terminals(json!([
        { "terminal": "t-01", "name": "api", "command": "pwsh", "cwd": "C:/p/pay", "state": "running" },
        { "terminal": "t-02", "name": "sh", "command": "pwsh", "cwd": "C:/Users/me", "state": "running" },
    ]));
    let mut app = start_desktop(&node);
    app.wait_for("label:Pane api").unwrap();
    app.wait(GONE / 3).unwrap();
    (node, app)
}

fn leader(app: &mut Headless, key: &str) {
    app.send_host_event("leader", json!({ "key": null })).unwrap();
    app.send_host_event("leader", json!({ "key": key })).unwrap();
}

/// How many strip tabs are labelled `l`.
fn count(app: &Headless, l: &str) -> usize {
    (0..4).take_while(|i| app.screen().id(&format!("label:{l} >> nth={i}")).is_ok()).count()
}

/// The last `blocks` the shell posted once `pred` holds for it.
fn blocks_when(node: &Node, app: &mut Headless, pred: impl Fn(&Value) -> bool) -> Value {
    let end = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let last = node.calls("blocks").pop().unwrap_or(Value::Null);
        if pred(&last) {
            return last;
        }
        assert!(std::time::Instant::now() < end, "the blocks never matched; the last: {last}");
        app.wait(Duration::from_millis(50)).unwrap();
    }
}
fn block(b: &Value, key: &str) -> Option<Value> {
    b["blocks"].as_array().and_then(|l| l.iter().find(|x| x["key"] == key).cloned())
}

#[test]
fn a_tab_view_opens_one_strip_tab_that_holds_the_view_and_closes_with_it() {
    let (node, mut app) = opened();
    leader(&mut app, "h");
    app.wait_for("label:Tab Git graph").unwrap();
    // The centre is the view: its block fills the panes' room (right of the rail, under the top bar).
    let b = blocks_when(&node, &mut app, |b| block(b, GRAPH).is_some());
    let g = block(&b, GRAPH).unwrap();
    assert!(g["w"].as_f64().unwrap() > 900.0 && g["y"].as_f64().unwrap() > 32.0, "not the centre: {g}");
    app.wait_for_gone("label:Pane api", GONE).unwrap();
    // Opened again (another way in, a session shown meanwhile): the same tab, shown.
    app.press("label:Tab api").unwrap();
    app.wait_for("label:Pane api").unwrap();
    blocks_when(&node, &mut app, |b| block(b, GRAPH).is_none());
    app.send_host_event("dev.run", json!({ "line": format!("open {GRAPH}") })).unwrap();
    blocks_when(&node, &mut app, |b| block(b, GRAPH).is_some());
    assert_eq!(count(&app, "Tab Git graph"), 1);
    // The leader's w closes it: the tab and the view go, the sessions' tabs stay.
    leader(&mut app, "w");
    app.wait_for_gone("label:Tab Git graph", GONE).unwrap();
    blocks_when(&node, &mut app, |b| block(b, GRAPH).is_none());
    app.wait_for("label:Tab api").unwrap();
    // And it opens again, once.
    leader(&mut app, "h");
    app.wait_for("label:Tab Git graph").unwrap();
    blocks_when(&node, &mut app, |b| block(b, GRAPH).is_some());
    app.press("label:Close tab Git graph").unwrap();
    app.wait_for_gone("label:Tab Git graph", GONE).unwrap();
    blocks_when(&node, &mut app, |b| block(b, GRAPH).is_none());
}

#[test]
fn a_view_tab_never_joins_a_group() {
    let (_node, mut app) = opened();
    leader(&mut app, "h");
    app.wait_for("label:Tab Git graph").unwrap();
    app.press("label:Tab api").unwrap();
    app.wait_for("label:Pane api").unwrap();
    app.wait(GONE / 3).unwrap();
    // Dragged onto the pane's left edge: it stays a tab of its own.
    let (t, p) = (rect(&app, "label:Tab Git graph"), rect(&app, "label:Pane api"));
    app.drag("label:Tab Git graph", point(Points(p.x + 20.0 - (t.x + t.w / 2.0)), Points(p.y + 200.0 - (t.y + t.h / 2.0)))).unwrap();
    app.wait(GONE / 3).unwrap();
    assert_eq!(count(&app, "Tab Git graph"), 1);
    assert!(app.screen().id("label:Tab api +1").is_err(), "the view joined a group");
    app.wait_for("label:Pane api").unwrap();
}

#[test]
fn the_pane_menu_opens_the_tab_views_that_apply_to_its_session() {
    let (node, mut app) = opened();
    app.press("label:Pane actions").unwrap();
    app.hover("id:menu >> label:Open view").unwrap();
    app.wait_for("id:submenu >> label:Git graph").unwrap();
    app.wait_for("id:submenu >> label:Search").unwrap();
    assert!(app.screen().id("id:submenu >> label:File").is_err(), "the file view is offered");
    app.press("id:submenu >> label:Git graph").unwrap();
    app.wait_for("label:Tab Git graph").unwrap();
    blocks_when(&node, &mut app, |b| block(b, GRAPH).is_some());
    // A shell in a plain folder: Search, no Git graph.
    app.press("label:Tab sh").unwrap();
    app.wait_for("label:Pane sh").unwrap();
    app.wait(GONE / 3).unwrap();
    app.press("label:Pane actions").unwrap();
    app.hover("id:menu >> label:Open view").unwrap();
    app.wait_for("id:submenu >> label:Search").unwrap();
    assert!(app.screen().id("id:submenu >> label:Git graph").is_err(), "Git graph offered outside a repository");
}

/// A file opened by Files (its `openTab` then what it shares): the file view's block, whatever runs.
fn file_block(terminals: Value) -> Value {
    let node = Node::new();
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": [{ "name": "sh", "dir": "C:/Users/me" }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.channel.handle("orrery.tabs", |call| call.resolve(json!({ "tabs": [{ "panes": ["sh"], "shown": true }], "dropped": [] })));
    node.channel.handle("orrery.tabsSave", |call| call.resolve(json!({})));
    node.answer("views", json!([view("files:file", "File", "tab")]));
    node.terminals(terminals);
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab sh").unwrap();
    app.wait(GONE / 3).unwrap();
    app.send_host_event("view.ask", json!({ "key": "files:tree", "ext": "files", "ask": { "op": "openTab", "surface": "file", "props": { "title": "retry.ts" } } })).unwrap();
    app.send_host_event("view.shared", json!({ "ext": "files", "key": "open", "value": { "path": "C:/p/retry.ts", "root": "C:/p" } })).unwrap();
    app.wait_for("label:Tab retry.ts").unwrap();
    let b = blocks_when(&node, &mut app, |b| block(b, "files:file").is_some());
    block(&b, "files:file").unwrap()
}

#[test]
fn a_file_tab_shows_its_file_with_no_session_running() {
    // Seen in the real window: with every session stopped, a file's tab stayed empty.
    let with = file_block(json!([{ "terminal": "t-01", "name": "sh", "command": "pwsh", "cwd": "C:/Users/me", "state": "running" }]));
    let without = file_block(json!([]));
    assert!(without["w"].as_f64().unwrap() > 300.0 && without["h"].as_f64().unwrap() > 200.0, "{without}");
    assert_eq!(with["w"], without["w"]);
}

/// The file `C:/else/a.md` in its tab, its view refused with `detail`; `sh` (in `C:/else`) saved, not running.
fn refused_file_tab(detail: Value) -> (Node, Headless) {
    let node = Node::new();
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": [{ "name": "sh", "dir": "C:/else" }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.channel.handle("orrery.tabs", |call| call.resolve(json!({ "tabs": [{ "panes": ["sh"], "shown": true }], "dropped": [] })));
    node.channel.handle("orrery.tabsSave", |call| call.resolve(json!({})));
    let mut file = view("files:file", "File", "tab");
    file["state"] = json!("refused");
    file["detail"] = detail;
    node.answer("views", json!([file]));
    node.terminals(json!([]));
    let mut app = start_desktop(&node);
    app.wait_for("label:Tab sh").unwrap();
    app.send_host_event("view.ask", json!({ "key": "files:tree", "ext": "files", "ask": { "op": "openTab", "surface": "file", "props": { "title": "a.md" } } })).unwrap();
    app.send_host_event("view.shared", json!({ "ext": "files", "key": "open", "value": { "path": "C:/else/a.md", "root": "C:/else" } })).unwrap();
    app.wait_for("label:Tab a.md").unwrap();
    (node, app)
}

#[test]
fn a_file_tab_whose_view_is_refused_says_why() {
    // Seen in the real window: a file outside every session's folder is refused to Files, and its tab stayed empty.
    let (_node, mut app) = refused_file_tab(json!({ "why": "`files` may not read `c:/else/a.md`", "fix": "add the path to [requires] read" }));
    app.wait_for("text:/may not read/").unwrap();
    app.wait_for("text:Reload").unwrap();
}

#[test]
fn a_file_tab_refused_for_want_of_a_running_session_loads_again_once_one_starts() {
    // Seen in the real window: the session holding the file started, and the tab stayed refused until Reload.
    let (node, mut app) = refused_file_tab(json!({
        "why": "no running session's folder holds C:/else/a.md",
        "fix": "Start the session that works in this folder, or open the file from a session",
        "outside": true,
    }));
    app.wait_for("text:/no running session's folder holds/").unwrap();
    app.wait_for("text:/Start the session that works in this folder/").unwrap();
    node.never(&mut app, "reload", |d| d["key"] == "files:file");
    app.send_host_event("dev.run", json!({ "line": "open-session sh" })).unwrap();
    node.wait_call(&mut app, "request:terminal.open", |_| true);
    node.wait_call(&mut app, "reload", |d| d["key"] == "files:file");
    // Once for that change: nothing more while nothing else changes.
    app.wait(GONE / 3).unwrap();
    assert_eq!(node.calls("reload").len(), 1, "{:?}", node.calls("reload"));
}

#[test]
fn a_file_tab_refused_for_its_requires_is_not_tried_again_when_a_session_starts() {
    let (node, mut app) = refused_file_tab(json!({ "why": "`files` may not read `c:/else/a.md`: it asks for no [requires] read", "fix": "add the path to [requires] read in its orrery.toml, then accept the consent again" }));
    app.wait_for("text:/may not read/").unwrap();
    app.send_host_event("dev.run", json!({ "line": "open-session sh" })).unwrap();
    node.wait_call(&mut app, "request:terminal.open", |_| true);
    node.never(&mut app, "reload", |_| true);
}
