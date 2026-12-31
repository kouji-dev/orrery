//! A view placed `tab` (Git graph, Search…) is a desk tab: opened by the leader key or the pane's … menu
//! (Open view), it adds one tab to the strip and fills the centre; opened again it shows the same tab; closed, it goes
//! with the app's tab of it; it never joins a group. A file is not a tab (decision 0184): it is an item of the tab's
//! one Files pane, right of the session; an old `[[tabs]] file = …` opens as that pane. Against the fake node.

use crate::common;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use common::*;
use nsh_core::{Points, geometry::point};
use nsh_testing::Headless;
use serde_json::{Value, json};

const GRAPH: &str = "git-graph:graph";

/// `api` in a repository (`C:/p/pay`), `sh` in the home folder, each in its own tab, `api` shown; both running.
/// Views: Git graph (a repository's), Search (any session's).
fn opened() -> (Node, Headless) {
    let node = Node::new();
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": [{ "name": "api", "dir": "C:/p/pay" }, { "name": "sh", "dir": "C:/Users/me" }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.channel.handle("orrery.tabs", |call| call.resolve(json!({ "tabs": [{ "panes": ["api"], "shown": true }, { "panes": ["sh"] }], "dropped": [] })));
    node.channel
        .handle("orrery.tabsSave", |call| call.resolve(json!({})));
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
    node.answer("views", json!([graph, view("search:tab", "Search", "tab")]));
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
    app.send_host_event("leader", json!({ "key": null }))
        .unwrap();
    app.send_host_event("leader", json!({ "key": key }))
        .unwrap();
}

/// How many strip tabs are labelled `l`.
fn count(app: &Headless, l: &str) -> usize {
    (0..4)
        .take_while(|i| app.screen().id(&format!("label:{l} >> nth={i}")).is_ok())
        .count()
}

/// The last `blocks` the shell posted once `pred` holds for it.
fn blocks_when(node: &Node, app: &mut Headless, pred: impl Fn(&Value) -> bool) -> Value {
    let end = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let last = node.calls("blocks").pop().unwrap_or(Value::Null);
        if pred(&last) {
            return last;
        }
        assert!(
            std::time::Instant::now() < end,
            "the blocks never matched; the last: {last}"
        );
        app.wait(Duration::from_millis(50)).unwrap();
    }
}
fn block(b: &Value, key: &str) -> Option<Value> {
    b["blocks"]
        .as_array()
        .and_then(|l| l.iter().find(|x| x["key"] == key).cloned())
}

#[test]
fn a_tab_view_opens_one_strip_tab_that_holds_the_view_and_closes_with_it() {
    let (node, mut app) = opened();
    leader(&mut app, "h");
    app.wait_for("label:Tab Git graph · api").unwrap();
    // The centre is the view: its block fills the panes' room (right of the rail, under the top bar).
    let b = blocks_when(&node, &mut app, |b| block(b, GRAPH).is_some());
    let g = block(&b, GRAPH).unwrap();
    assert!(
        g["w"].as_f64().unwrap() > 900.0 && g["y"].as_f64().unwrap() > 32.0,
        "not the centre: {g}"
    );
    app.wait_for_gone("label:Pane api", GONE).unwrap();
    // Opened again (another way in, a session shown meanwhile): the same tab, shown.
    app.press("label:Tab api").unwrap();
    app.wait_for("label:Pane api").unwrap();
    blocks_when(&node, &mut app, |b| block(b, GRAPH).is_none());
    app.send_host_event("dev.run", json!({ "line": format!("open {GRAPH}") }))
        .unwrap();
    blocks_when(&node, &mut app, |b| block(b, GRAPH).is_some());
    assert_eq!(count(&app, "Tab Git graph · api"), 1);
    // The leader's w closes it: the tab and the view go, the sessions' tabs stay.
    leader(&mut app, "w");
    app.wait_for_gone("label:Tab Git graph · api", GONE)
        .unwrap();
    blocks_when(&node, &mut app, |b| block(b, GRAPH).is_none());
    app.wait_for("label:Tab api").unwrap();
    // And it opens again, once.
    leader(&mut app, "h");
    app.wait_for("label:Tab Git graph · sh").unwrap();
    blocks_when(&node, &mut app, |b| block(b, GRAPH).is_some());
    app.press("label:Close tab Git graph · sh").unwrap();
    app.wait_for_gone("label:Tab Git graph · sh", GONE).unwrap();
    blocks_when(&node, &mut app, |b| block(b, GRAPH).is_none());
}

#[test]
fn a_view_tab_never_joins_a_group() {
    let (_node, mut app) = opened();
    leader(&mut app, "h");
    app.wait_for("label:Tab Git graph · api").unwrap();
    app.press("label:Tab api").unwrap();
    app.wait_for("label:Pane api").unwrap();
    app.wait(GONE / 3).unwrap();
    // Dragged onto the pane's left edge: it stays a tab of its own.
    let (t, p) = (
        rect(&app, "label:Tab Git graph · api"),
        rect(&app, "label:Pane api"),
    );
    app.drag(
        "label:Tab Git graph · api",
        point(
            Points(p.x + 20.0 - (t.x + t.w / 2.0)),
            Points(p.y + 200.0 - (t.y + t.h / 2.0)),
        ),
    )
    .unwrap();
    app.wait(GONE / 3).unwrap();
    assert_eq!(count(&app, "Tab Git graph · api"), 1);
    assert!(
        app.screen().id("label:Tab api +1").is_err(),
        "the view joined a group"
    );
    app.wait_for("label:Pane api").unwrap();
}

#[test]
fn the_pane_menu_opens_the_tab_views_that_apply_to_its_session() {
    let (node, mut app) = opened();
    app.press("label:Pane actions").unwrap();
    app.hover("id:menu >> label:Open view").unwrap();
    app.wait_for("id:submenu >> label:Git graph").unwrap();
    app.wait_for("id:submenu >> label:Search").unwrap();
    app.press("id:submenu >> label:Git graph").unwrap();
    app.wait_for("label:Tab Git graph · api").unwrap();
    blocks_when(&node, &mut app, |b| block(b, GRAPH).is_some());
    // A shell in a plain folder: Search, no Git graph.
    app.press("label:Tab sh").unwrap();
    app.wait_for("label:Pane sh").unwrap();
    app.wait(GONE / 3).unwrap();
    app.press("label:Pane actions").unwrap();
    app.hover("id:menu >> label:Open view").unwrap();
    app.wait_for("id:submenu >> label:Search").unwrap();
    assert!(
        app.screen().id("id:submenu >> label:Git graph").is_err(),
        "Git graph offered outside a repository"
    );
}

// ── Files' editor pane (decision 0184): a file is an item of the tab's one Files pane, never a tab of its own ─────

const EDITOR: &str = "files:editor";

/// `sh` (in `C:/Users/me`) saved, running when `running`; `[[tabs]]` holds `tabs`; Files' `[pane.editor]` as the
/// host lists it (`paneKinds`). Every `tabsSave` is logged by the fake node; every `panes` post (the copies the shell
/// asks the host for) is kept in the third value.
fn files_desk(tabs: Value, running: bool) -> (Node, Headless, Arc<Mutex<Vec<Value>>>) {
    let node = Node::new();
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": [{ "name": "sh", "dir": "C:/Users/me" }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.answer("tabs", json!({ "tabs": tabs, "dropped": [] }));
    node.channel.handle("orrery.paneKinds", |call| {
        call.resolve(json!({ "kinds": [{ "kind": EDITOR, "ext": "files", "pane": "editor", "title": "Files", "icon": "file", "items": true, "once": "tab" }], "actions": [] }))
    });
    node.answer("views", json!([view("files:tree", "Files", "pane.left")]));
    node.terminals(if running { json!([{ "terminal": "t-01", "name": "sh", "command": "pwsh", "cwd": "C:/Users/me", "state": "running" }]) } else { json!([]) });
    let panes: Arc<Mutex<Vec<Value>>> = Arc::default();
    let kept = Arc::clone(&panes);
    node.channel.handle("orrery.panes", move |call| {
        kept.lock().unwrap().push(call.data().clone())
    });
    let mut app = start_desktop(&node);
    app.wait(GONE / 3).unwrap();
    (node, app, panes)
}

/// Files' tree opens `path` (its `desk.openItem`, as the host relays it to the shell) and the shell's answer is ok.
fn open_item(node: &Node, app: &mut Headless, id: &str, path: &str) -> Value {
    let name = path.rsplit('/').next().unwrap_or(path);
    let item =
        json!({ "id": path, "title": name, "props": { "path": path, "root": "C:/Users/me" } });
    app.send_host_event("view.ask", json!({ "id": id, "key": "files:tree", "ext": "files", "ask": "tabs", "what": "openItem", "args": { "kind": EDITOR, "item": item, "once": "tab" } })).unwrap();
    let a = node.wait_call(app, "answer", |d| d["id"] == id);
    assert_eq!(a["ok"], true, "openItem {path} was not done: {a}");
    a
}

#[test]
fn a_file_opens_as_an_item_of_one_files_pane_beside_its_session() {
    let (node, mut app, _) = files_desk(json!([{ "panes": ["sh"], "shown": true }]), true);
    app.wait_for("label:Pane sh").unwrap();
    let a = open_item(&node, &mut app, "a1", "C:/Users/me/retry.ts");
    // Its name on the pane's strip; the pane right of the session, in its tab: no tab of its own.
    app.wait_for("label:retry.ts").unwrap();
    app.wait_for("label:Tab sh +1").unwrap();
    app.wait_for("label:Pane sh").unwrap();
    // A second file: a second item of the same pane.
    let b = open_item(&node, &mut app, "a2", "C:/Users/me/notes.md");
    assert_eq!(
        b["value"]["pane"], a["value"]["pane"],
        "a second Files pane opened"
    );
    app.wait_for("label:notes.md").unwrap();
    assert!(
        app.screen().id("label:retry.ts").is_ok(),
        "the first file left the strip"
    );
    assert!(
        app.screen().id("label:Tab sh +2").is_err(),
        "a second pane joined the tab"
    );
    // Saved as the pane's kind with its items, the shown one last opened; never a `file =` tab.
    let save = node.wait_call(&mut app, "tabsSave", |d| {
        d["tabs"][0]["items"][EDITOR]
            .as_array()
            .is_some_and(|l| l.len() == 2)
    });
    let t = &save["tabs"][0];
    assert_eq!(t["panes"], json!(["sh", EDITOR]), "{save}");
    assert_eq!(
        t["items"][EDITOR],
        json!(["C:/Users/me/retry.ts", "C:/Users/me/notes.md"])
    );
    assert_eq!(t["item"][EDITOR], "C:/Users/me/notes.md");
    assert!(
        save["tabs"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t.get("file").is_none()),
        "{save}"
    );
}

#[test]
fn an_old_file_tab_is_restored_as_a_files_pane_holding_the_file() {
    // `[[tabs]] file = …` as an app before decision 0184 wrote it; no session running (seen once: a file tab stayed empty).
    let (_node, mut app, panes) = files_desk(
        json!([{ "panes": ["sh"] }, { "file": "C:/Users/me/retry.ts", "from": "sh", "shown": true }]),
        false,
    );
    app.wait_for("label:retry.ts").unwrap();
    // Its pane gets a running copy from the host: the shell names it in `panes`, keyed `files:editor@<pane>`.
    let end = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let last = panes.lock().unwrap().last().cloned().unwrap_or(Value::Null);
        let list = last
            .get("panes")
            .unwrap_or(&last)
            .as_array()
            .cloned()
            .unwrap_or_default();
        if list.iter().any(|p| {
            p["ext"] == "files"
                && p["pane"] == "editor"
                && p["key"]
                    .as_str()
                    .is_some_and(|k| k.starts_with("files:editor@"))
        }) {
            break;
        }
        assert!(
            std::time::Instant::now() < end,
            "no Files pane copy was asked for: {last}"
        );
        app.wait(Duration::from_millis(50)).unwrap();
    }
}
