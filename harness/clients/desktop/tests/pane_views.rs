//! Views on a session (decision 0164 §6, §7): the pane's header offers a button per view that applies (`shows`),
//! a press opens it on the right inside the pane and a second closes it, each pane of a group keeps its own, Changes
//! opens as the dialog, IDE mode has no left column, and what a view is told of the session. Against the fake node.

use crate::common;

use common::*;
use serde_json::{Value, json};

const HOME: &str = "C:/Users/me";

/// `orrery.sessions` as `sessions.rs` answers it: these sessions in the open folder `home`; `[[tabs]]` each in its own
/// tab, the first shown (`tabs` given: those).
fn sessions(node: &Node, list: Value, tabs: Option<Value>) {
    let tabs = tabs.unwrap_or_else(|| {
        let names = list
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["name"].as_str());
        Value::Array(
            names
                .enumerate()
                .map(|(i, n)| json!({ "panes": [n], "shown": i == 0 }))
                .collect(),
        )
    });
    let (folders, list) = homed(list);
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": folders.clone(), "sessions": list.clone(), "shells": [], "shell": null, "home": HOME, "found": [] }))
    });
    node.channel.handle("orrery.tabs", move |call| {
        call.resolve(json!({ "tabs": tabs.clone() }))
    });
    node.channel
        .handle("orrery.tabsSave", |call| call.resolve(json!({})));
}

/// `git rev-parse` answers a repository on `main` for every folder under `C:/p`, none elsewhere.
fn repos(node: &Node) {
    node.on("git", |d: &Value| {
        let folder = d["folder"].as_str().unwrap_or_default();
        Ok(if folder.starts_with("C:/p/") {
            json!({ "code": 0, "out": format!("{folder}\nmain\n"), "err": "" })
        } else {
            json!({ "code": 128, "out": "", "err": "fatal: not a git repository" })
        })
    });
}

/// The views of the board: Files for an agent, Changes for a repository, Review for an agent.
fn views(node: &Node) {
    let with = |key: &str, title: &str, place: &str, shows: &str| {
        let mut v = view(key, title, place);
        v["shows"] = json!(shows);
        v
    };
    node.answer(
        "views",
        json!([
            with("files:tree", "Files", "pane.left", "agent"),
            with("changes:panel", "Changes", "pane.right", "repository"),
            with("review:panel", "Review", "pane.right", "agent"),
            with("graph:graph", "Git graph", "tab", "repository"),
        ]),
    );
}

fn term(id: &str, name: &str, cwd: &str, command: &str) -> Value {
    json!({ "terminal": id, "name": name, "command": command, "cwd": cwd, "state": "running" })
}

/// The shell over `terminals`, with `list` as the configured sessions, each open in its own tab.
fn open(list: Value, terminals: Value) -> (Node, nsh_testing::Headless) {
    open_tabs(list, terminals, None)
}
fn open_tabs(list: Value, terminals: Value, tabs: Option<Value>) -> (Node, nsh_testing::Headless) {
    let node = Node::new();
    sessions(&node, list, tabs);
    repos(&node);
    views(&node);
    node.terminals(terminals);
    let app = start(&node);
    (node, app)
}

fn agent_session() -> (Node, nsh_testing::Headless) {
    open(
        json!([{ "name": "stripe-retry", "dir": "C:/p/pay", "branch": "agent/stripe-retry", "run": "claude" }]),
        json!([term("t-01", "stripe-retry", "C:/p/pay", "claude")]),
    )
}

/// The keys of the views the shell asks the host to draw now.
fn drawn(b: &Value) -> Vec<String> {
    b["blocks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x["key"].as_str().map(str::to_owned))
        .collect()
}
fn block<'a>(b: &'a Value, key: &str) -> Option<&'a Value> {
    b["blocks"]
        .as_array()
        .and_then(|l| l.iter().find(|x| x["key"] == key))
}
/// The last `blocks` the shell posted, once `pred` holds for it.
fn blocks_when(
    node: &Node,
    app: &mut nsh_testing::Headless,
    pred: impl Fn(&Value) -> bool,
) -> Value {
    node.wait_call(app, "blocks", |_| true);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let last = node.calls("blocks").pop().unwrap_or(Value::Null);
        if pred(&last) {
            return last;
        }
        assert!(
            std::time::Instant::now() < end,
            "the blocks never matched; the last: {last}"
        );
        app.wait(std::time::Duration::from_millis(50)).unwrap();
    }
}

#[test]
fn a_plain_shell_in_the_home_folder_shows_no_view_button() {
    let (_node, mut app) = open(
        json!([{ "name": "shell" }]),
        json!([term("t-01", "shell", HOME, "pwsh")]),
    );
    app.wait_for("label:Pane shell").unwrap();
    app.wait_for("text:~").unwrap();
    app.wait(std::time::Duration::from_millis(400)).unwrap();
    for v in ["Files", "Changes", "Review"] {
        app.wait_for_gone(&format!("label:{v}"), GONE).unwrap();
    }
}

#[test]
fn a_shell_in_a_repository_shows_changes_only() {
    let (_node, mut app) = open(
        json!([{ "name": "terraform", "dir": "C:/p/infra" }]),
        json!([term("t-01", "terraform", "C:/p/infra", "pwsh")]),
    );
    app.wait_for("label:Changes").unwrap();
    app.wait_for("text:C:/p/infra · main").unwrap();
    app.wait_for_gone("label:Files", GONE).unwrap();
    app.wait_for_gone("label:Review", GONE).unwrap();
}

#[test]
fn an_agent_session_shows_files_changes_and_review_and_where_it_is() {
    let (_node, mut app) = agent_session();
    app.wait_for("label:Files").unwrap();
    app.wait_for("label:Changes").unwrap();
    app.wait_for("label:Review").unwrap();
    // No chip for the agent (its mark is on the switcher and the tab); the directory and the branch configured.
    assert!(!app.screen().shows("Claude Code · running"));
    app.wait_for("text:C:/p/pay · agent/stripe-retry").unwrap();
}

#[test]
fn a_button_opens_its_view_on_the_right_and_a_second_press_closes_it() {
    let (node, mut app) = agent_session();
    app.wait_for("label:Files").unwrap();
    node.never(&mut app, "blocks", |b| block(b, "files:tree").is_some());
    app.press("label:Files").unwrap();
    let b = blocks_when(&node, &mut app, |b| block(b, "files:tree").is_some());
    let f = block(&b, "files:tree").unwrap();
    // Inside the pane, on its right: it ends at the card's inside edge (the window's, less 4 of padding and 1 of
    // border), under the strip, the pane's header and the panel's title row (32 + 28 + 4 + 1 + 28 + 28).
    let (x, w, y) = (
        f["x"].as_f64().unwrap(),
        f["w"].as_f64().unwrap(),
        f["y"].as_f64().unwrap(),
    );
    assert!(
        x > 640.0 && x + w == 1275.0 && y == 121.0,
        "Files is not on the right: {f}"
    );
    // One at a time: Review takes its place.
    app.press("label:Review").unwrap();
    blocks_when(&node, &mut app, |b| {
        block(b, "review:panel").is_some() && block(b, "files:tree").is_none()
    });
    app.press("label:Review").unwrap();
    blocks_when(&node, &mut app, |b| drawn(b).is_empty());
}

#[test]
fn each_pane_of_a_group_keeps_its_own_panel() {
    let (node, mut app) = open_tabs(
        json!([
            { "name": "alpha", "dir": "C:/p/alpha", "run": "claude" },
            { "name": "beta", "dir": "C:/p/beta", "run": "claude" },
        ]),
        json!([
            term("t-01", "alpha", "C:/p/alpha", "claude"),
            term("t-02", "beta", "C:/p/beta", "claude")
        ]),
        Some(json!([{ "split": "row", "panes": ["alpha", "beta"], "shown": true }])),
    );
    app.wait_for("label:Pane alpha").unwrap();
    app.wait_for("label:Pane beta").unwrap();
    app.press("label:Files >> nth=0").unwrap();
    app.press("label:Review >> nth=1").unwrap();
    let b = blocks_when(&node, &mut app, |b| {
        block(b, "files:tree").is_some() && block(b, "review:panel").is_some()
    });
    let files = block(&b, "files:tree").unwrap()["x"].as_f64().unwrap();
    let review = block(&b, "review:panel").unwrap()["x"].as_f64().unwrap();
    assert!(
        files < review,
        "each panel sits in its own pane: Files at {files}, Review at {review}"
    );
    // Closing one pane's panel leaves the other's.
    app.press("label:Files >> nth=0").unwrap();
    blocks_when(&node, &mut app, |b| {
        block(b, "files:tree").is_none() && block(b, "review:panel").is_some()
    });
}

#[test]
fn changes_opens_as_the_dialog_and_esc_closes_it() {
    let (node, mut app) = agent_session();
    app.wait_for("label:Changes").unwrap();
    app.press("label:Changes").unwrap();
    app.wait_for("text:Changes · stripe-retry").unwrap();
    let b = blocks_when(&node, &mut app, |b| b["popup"]["key"] == "changes:panel");
    // Large: about 86% of the 1280 by 800 window, centred; nothing else drawn under it.
    assert!(
        b["popup"]["w"].as_f64().unwrap() > 1000.0,
        "the dialog is small: {}",
        b["popup"]
    );
    assert_eq!(drawn(&b), ["changes:panel"]);
    // Esc: the window catches it while the popup is open, whichever window has the keys (`window.rs`).
    app.send_host_event("popup.close", json!({})).unwrap();
    app.wait_for_gone("text:Changes · stripe-retry", GONE)
        .unwrap();
    blocks_when(&node, &mut app, |b| b["popup"].is_null());
}

/// Decision 0219: what is discarded there is the session's whose changes are shown.
#[test]
fn changes_stays_on_the_session_it_opened_on() {
    let (node, mut app) = open(
        json!([{ "name": "alpha", "dir": "C:/p/alpha", "run": "claude" }, { "name": "beta", "dir": "C:/p/beta", "run": "claude" }]),
        json!([
            term("t-01", "alpha", "C:/p/alpha", "claude"),
            term("t-02", "beta", "C:/p/beta", "claude")
        ]),
    );
    app.wait_for("label:Changes").unwrap();
    app.press("label:Changes").unwrap();
    app.wait_for("text:Changes · alpha").unwrap();
    node.wait_call(&mut app, "focus", |f| {
        f["own"]["changes:panel"]["name"] == "alpha"
    });
    app.send_host_event("session.show", json!({ "name": "beta" }))
        .unwrap();
    node.wait_call(&mut app, "focus", |f| f["tab"]["name"] == "beta");
    let last = node.calls("focus").pop().unwrap();
    assert_eq!(last["own"]["changes:panel"]["name"], "alpha");
    app.wait_for("text:Changes · alpha").unwrap();
    app.send_host_event("popup.close", json!({})).unwrap();
    node.wait_call(&mut app, "focus", |f| {
        f["own"].as_object().is_some_and(serde_json::Map::is_empty) && f["tab"]["name"] == "beta"
    });
}

/// A view's tab read back from `[[tabs]]` draws its view when it is shown, not an empty page.
#[test]
fn a_restored_view_tab_draws_its_view() {
    let (node, mut app) = open_tabs(
        json!([{ "name": "alpha", "dir": "C:/p/alpha", "run": "claude" }]),
        json!([]),
        Some(json!([{ "panes": ["alpha"], "shown": true }, { "view": "graph:graph" }])),
    );
    app.wait_for("text:Git graph").unwrap();
    app.press("text:Git graph").unwrap();
    blocks_when(&node, &mut app, |b| block(b, "graph:graph").is_some());
    // It reads the session that was in front, stopped here, and says so, as one opened from it.
    app.wait_for("text:Git graph · alpha").unwrap();
    node.wait_call(&mut app, "focus", |f| f["tab"]["name"] == "alpha");
    assert_eq!(node.calls("focus").pop().unwrap()["tab"]["name"], "alpha");
}

/// The session the shell last told the host for the view `key`.
fn on(node: &Node, key: &str) -> Value {
    node.calls("focus")
        .pop()
        .map_or(Value::Null, |f| f["own"][key].clone())
}
/// `ask` of the view `key`, as the host relays it.
fn asked(app: &mut nsh_testing::Headless, key: &str, ask: Value) {
    let ext = key.split(':').next().unwrap();
    let mut event = json!({ "id": "a-1", "key": key, "ext": ext });
    event
        .as_object_mut()
        .unwrap()
        .extend(ask.as_object().unwrap().clone());
    app.send_host_event("view.ask", event).unwrap();
}
fn front(node: &Node, app: &mut nsh_testing::Headless, name: &str) {
    app.send_host_event("session.show", json!({ "name": name }))
        .unwrap();
    app.wait(GONE / 4).unwrap();
    assert_eq!(node.calls("focus").pop().unwrap()["tab"]["name"], name);
}
fn two() -> (Value, Value) {
    (
        json!([{ "name": "alpha", "dir": "C:/p/alpha", "run": "claude" }, { "name": "beta", "dir": "C:/p/beta", "run": "claude" }]),
        json!([
            term("t-01", "alpha", "C:/p/alpha", "claude"),
            term("t-02", "beta", "C:/p/beta", "claude")
        ]),
    )
}

/// The first tab in front at start is a view's: no session was in front before it, and it is on one all the same.
#[test]
fn a_view_tab_in_front_at_start_stays_on_one_session() {
    let (list, terminals) = two();
    let (node, mut app) = open_tabs(
        list,
        terminals,
        Some(json!([{ "view": "graph:graph", "shown": true }, { "panes": ["beta"] }])),
    );
    app.wait_for("text:Git graph · alpha").unwrap();
    app.wait(GONE / 4).unwrap();
    assert_eq!(on(&node, "graph:graph")["name"], "alpha");
    front(&node, &mut app, "beta");
    assert_eq!(on(&node, "graph:graph")["name"], "alpha");
}

/// A view that holds unsaved text stays on its session: there, the same path is another session's file.
#[test]
fn a_view_tab_with_unsaved_text_keeps_its_session() {
    let (list, terminals) = two();
    let (node, mut app) = open(list, terminals);
    app.wait_for("label:Pane alpha").unwrap();
    let graph = || json!({ "ask": { "op": "openTab", "surface": "graph" } });
    asked(&mut app, "graph:graph", graph());
    app.wait_for("text:Git graph · alpha").unwrap();
    let unsaved = |names: Value| json!({ "ext": "graph", "key": "unsaved", "value": names });
    app.send_host_event("view.shared", unsaved(json!(["a.ts"])))
        .unwrap();
    front(&node, &mut app, "beta");
    asked(&mut app, "graph:graph", graph());
    app.wait_for("text:✗ Git graph stays on alpha: a.ts has unsaved changes. Save first, then open it again from beta.")
        .unwrap();
    assert_eq!(on(&node, "graph:graph")["name"], "alpha");
    app.send_host_event("view.shared", unsaved(json!([])))
        .unwrap();
    front(&node, &mut app, "beta");
    asked(&mut app, "graph:graph", graph());
    app.wait_for("text:Git graph · beta").unwrap();
    app.wait(GONE / 4).unwrap();
    assert_eq!(on(&node, "graph:graph")["name"], "beta");
}

/// A Files pane alone in its tab: the tree still lists the session last in front, so what is pressed there is that one's.
/// Its session closed and none left, what the tree still shows of another machine is never opened on this computer.
#[test]
fn a_file_pressed_beside_a_pane_alone_opens_on_the_session_the_tree_lists() {
    const EDITOR: &str = "files:editor";
    let node = Node::new();
    sessions(
        &node,
        json!([
            { "name": "near", "dir": "C:/p/near", "run": "claude" },
            { "name": "far", "dir": "/home/me/far", "machine": "devbox", "run": "claude" }
        ]),
        Some(
            json!([{ "panes": ["near"] }, { "panes": ["far"], "shown": true }, { "panes": [EDITOR] }]),
        ),
    );
    views(&node);
    node.answer("paneKinds", json!({ "kinds": [{ "kind": EDITOR, "ext": "files", "pane": "editor", "title": "Editor", "items": true }], "actions": [] }));
    node.answer("machines", json!([
        { "name": orrery_app::machines::LOCAL, "ssh": null, "how": "local", "detail": null, "unused": false, "local": true, "state": "connected" },
        { "name": "devbox", "ssh": "me@devbox.example", "how": "ssh", "detail": "me@devbox.example", "unused": false, "local": false, "state": "connected" },
    ]));
    node.channel.handle("orrery.machineRequest", |call| {
        let answer = match call.data()["request"]["t"].as_str() {
            Some("terminal.list") => {
                json!({ "terminals": [term("t-07", "far", "/home/me/far", "claude")] })
            }
            Some("terminal.attach") => json!({ "terminal": "t-07", "sub": 1, "seq": 0 }),
            _ => json!({}),
        };
        call.resolve(answer);
    });
    node.terminals(json!([term("t-01", "near", "C:/p/near", "claude")]));
    let mut app = start(&node);
    app.wait_for("label:Pane far").unwrap();
    node.wait_call(&mut app, "focus", |f| f["tab"]["machine"] == "devbox");
    app.press(&format!("label:Tab {EDITOR}")).unwrap();
    app.wait(GONE / 4).unwrap();
    assert_eq!(node.calls("focus").pop().unwrap()["tab"]["name"], "far");
    let open = |app: &mut nsh_testing::Headless, path: &str| {
        let before = node.calls("answer").len();
        let args = json!({ "kind": EDITOR, "item": { "id": path }, "once": "folder", "from": "files:tree" });
        asked(
            app,
            "files:tree",
            json!({ "ask": "tabs", "what": "openItem", "args": args }),
        );
        app.wait(GONE / 4).unwrap();
        let answer = node.calls("answer")[before].clone();
        assert_eq!(answer["ok"], true, "{answer}");
        format!("{EDITOR}@{}", answer["value"]["pane"].as_str().unwrap())
    };
    let key = open(&mut app, "/home/me/far/a.ts");
    assert_eq!(
        (&on(&node, &key)["name"], &on(&node, &key)["machine"]),
        (&json!("far"), &json!("devbox"))
    );
    // devbox went, and its name is another computer's now: the pane is on none, its text goes nowhere.
    app.send_host_event("machine.state", json!({ "name": "devbox", "ssh": "me@other.example", "how": "ssh", "detail": "me@other.example", "unused": false, "local": false, "state": "connecting" }))
        .unwrap();
    app.wait(GONE / 4).unwrap();
    assert_eq!(on(&node, &key)["gone"], true, "{}", on(&node, &key));
    let other = open(&mut app, "/home/me/far/b.ts");
    assert_ne!(other, key, "a file of the other computer has its own pane");
}

/// With nothing running (after a restart), the dialog still says whose changes these are, and where.
#[test]
fn changes_of_a_stopped_session_names_it() {
    let (_node, mut app) = open_tabs(
        json!([{ "name": "alpha", "dir": "C:/p/alpha", "run": "claude" }]),
        json!([]),
        Some(json!([{ "panes": ["alpha"], "shown": true }])),
    );
    app.wait_for("label:Changes").unwrap();
    app.press("label:Changes").unwrap();
    app.wait_for("text:Changes · alpha").unwrap();
    app.wait_for("text:C:/p/alpha").unwrap();
}

/// A Mac's pointer moves by fractions of a point: the dialog's size stays whole points, else the host drops the
/// block (`host.rs` reads whole numbers only) and the dialog's view vanishes mid-drag and after the release.
#[test]
fn the_changes_dialog_sized_by_a_fraction_of_a_point_keeps_its_view() {
    let (node, mut app) = agent_session();
    app.wait_for("label:Changes").unwrap();
    app.press("label:Changes").unwrap();
    app.wait_for("text:Changes · stripe-retry").unwrap();
    // 1232 by 736 at 24, 32 in the 1280 by 800 window: its right edge's handle is 6 wide from x 1256.
    blocks_when(&node, &mut app, |b| b["popup"]["w"] == 1232 + 6);
    let grip = at(&app, 1259.0, 400.0);
    app.drag(
        &grip,
        nsh_core::geometry::point(nsh_core::Points(-80.3), nsh_core::Points(0.0)),
    )
    .unwrap();
    // Centred, so 80.3 in sizes it by 160.6: 1071 rounded.
    let b = blocks_when(&node, &mut app, |b| b["popup"]["w"] == 1071 + 6);
    assert_eq!(
        block(&b, "changes:panel").map(|x| x["w"].clone()),
        Some(json!(1069))
    );
    let n = |v: &Value| v.as_f64().is_some_and(|f| f.fract() == 0.0);
    for b in node
        .calls("blocks")
        .iter()
        .filter(|b| !b["popup"].is_null())
    {
        let view = block(b, "changes:panel")
            .unwrap_or_else(|| panic!("the dialog's view was dropped: {b}"));
        assert!(
            ["x", "y", "w", "h"]
                .iter()
                .all(|k| n(&view[*k]) && n(&b["popup"][*k])),
            "not whole points: {b}"
        );
    }
}

#[test]
fn a_changed_file_pressed_in_files_opens_changes_on_it() {
    let (node, mut app) = agent_session();
    app.wait_for("label:Changes").unwrap();
    app.send_host_event("view.shared", json!({ "ext": "files", "key": "changes", "value": { "path": "C:/p/pay/src/a.ts", "at": 1 } })).unwrap();
    app.wait_for("text:Changes · stripe-retry").unwrap();
    node.wait_call(&mut app, "viewProps", |d| {
        d["key"] == "changes:panel" && d["props"]["path"] == "C:/p/pay/src/a.ts"
    });
}

#[test]
fn ide_mode_has_no_left_views_column() {
    let (node, mut app) = agent_session();
    app.wait_for("label:Files").unwrap();
    app.press("text:IDE").unwrap();
    // Files is placed left: not drawn until its button is pressed, then on the right.
    node.never(&mut app, "blocks", |b| block(b, "files:tree").is_some());
    app.press("label:Files").unwrap();
    let b = blocks_when(&node, &mut app, |b| block(b, "files:tree").is_some());
    assert!(block(&b, "files:tree").unwrap()["x"].as_f64().unwrap() > 640.0);
}

#[test]
fn the_focus_post_carries_what_runs_and_the_branch() {
    let (node, mut app) = agent_session();
    node.wait_call(&mut app, "focus", |d| {
        d["tab"]["run"] == "claude" && d["tab"]["branch"] == "agent/stripe-retry"
    });
}

#[test]
fn a_start_that_finds_sessions_running_says_so() {
    let (_node, mut app) = agent_session();
    app.wait_for("text:restored · 1 session was running")
        .unwrap();
}

#[test]
fn a_start_with_nothing_running_says_nothing_restored() {
    let (_node, mut app) = open(json!([{ "name": "shell" }]), json!([]));
    app.wait_for("text:shell").unwrap();
    app.wait(std::time::Duration::from_millis(400)).unwrap();
    assert!(app.wait_for_gone("text:/^restored/", GONE).is_ok());
}

#[test]
fn the_empty_state_opens_the_new_session_dialog() {
    let (_node, mut app) = open(json!([]), json!([]));
    app.wait_for("text:No session open").unwrap();
    app.press("text:New session…").unwrap();
    app.wait_for("text:/^New session$/").unwrap();
}

#[test]
fn the_header_says_what_a_waiting_agent_asked_for() {
    let mut waiting = term("t-01", "stripe-retry", "C:/p/pay", "claude");
    waiting["state"] = json!("needs-you");
    let (_node, mut app) = open(
        json!([{ "name": "stripe-retry", "dir": "C:/p/pay", "run": "claude" }]),
        json!([waiting]),
    );
    app.wait_for("label:Pane stripe-retry").unwrap();
    // The rail's row no longer says it: the pane's header does, after the directory (the queue is closed).
    app.wait_for("text:Needs you").unwrap();
    let close = rect(&app, "label:Close pane");
    let note = rect(&app, "text:Needs you");
    assert!(
        (note.y + note.h / 2.0 - close.y - close.h / 2.0).abs() < 4.0 && note.x < close.x,
        "the note is not in the header: {note:?} {close:?}"
    );
}

#[test]
fn the_header_is_28_points_and_its_buttons_24() {
    let (_node, mut app) = agent_session();
    app.wait_for("label:Files").unwrap();
    for b in [
        "label:Files",
        "label:Changes",
        "label:Review",
        "label:Stop session",
        "label:Pane actions",
        "label:Close pane",
    ] {
        assert_eq!(rect(&app, b).h, 24.0, "{b}");
    }
    for b in [
        "label:Stop session",
        "label:Pane actions",
        "label:Close pane",
    ] {
        assert_eq!(rect(&app, b).w, 24.0, "{b}");
    }
    // The header's row (the pressable name and where it is sits in it, 28 high less its rule).
    let pane = rect(&app, "label:Pane stripe-retry");
    assert!(pane.h <= 27.0, "the header is taller than 28: {pane:?}");
}
