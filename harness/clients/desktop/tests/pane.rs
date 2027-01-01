//! The pane (decision 0167, plan 61 step T3): its header by state (Start, Continue, Stop), the stopped placeholder,
//! the switcher (by folder, states, filter, a pick, a swap), its menu (Split right, Move to a new tab), its close,
//! and a group made by a drop on a pane's edge. Against the fake node; `[[tabs]]` answered and recorded here.

use crate::common;

use std::sync::{Arc, Mutex};

use common::*;
use nsh_core::{Points, geometry::point};
use nsh_testing::Headless;
use serde_json::{Value, json};

const HOME: &str = "C:/Users/me";

fn term(id: &str, name: &str, cwd: &str, command: &str) -> Value {
    json!({ "terminal": id, "name": name, "command": command, "cwd": cwd, "state": "running", "started": -1 })
}

/// Every `tabsSave` the shell wrote, in order.
type Saved = Arc<Mutex<Vec<Value>>>;

/// The shell over these folders, sessions, running terminals and `[[tabs]]`.
fn open(folders: Value, list: Value, terminals: Value, tabs: Value) -> (Node, Headless, Saved) {
    open_with(folders, list, terminals, tabs, |_| {})
}

/// As `open`, with `setup` run on the node before the shell starts.
fn open_with(
    folders: Value,
    list: Value,
    terminals: Value,
    tabs: Value,
    setup: impl FnOnce(&Node),
) -> (Node, Headless, Saved) {
    let node = Node::new();
    setup(&node);
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": folders.clone(), "sessions": list.clone(), "shells": [], "shell": null, "home": HOME, "found": [] }))
    });
    node.channel.handle("orrery.tabs", move |call| {
        call.resolve(json!({ "tabs": tabs.clone() }))
    });
    let saved: Saved = Arc::default();
    let log = saved.clone();
    node.channel.handle("orrery.tabsSave", move |call| {
        log.lock().unwrap().push(call.data()["tabs"].clone());
        call.resolve(json!({ "file": "C:/Users/me/.orrery/config-ade.toml" }))
    });
    node.terminals(terminals);
    let app = start(&node);
    (node, app, saved)
}

/// Waits for a `[[tabs]]` written that `pred` takes (each tab's panes, by session name).
fn saved_when(app: &mut Headless, saved: &Saved, pred: impl Fn(&[Vec<String>]) -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let all = saved.lock().unwrap().clone();
        let found = all.iter().any(|tabs| {
            let panes: Vec<Vec<String>> = tabs
                .as_array()
                .into_iter()
                .flatten()
                .map(|t| {
                    t["panes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|p| p.as_str().map(str::to_owned))
                        .collect()
                })
                .collect();
            pred(&panes)
        });
        if found {
            return;
        }
        assert!(
            std::time::Instant::now() < end,
            "no matching [[tabs]] written; written: {all:?}"
        );
        app.wait(std::time::Duration::from_millis(50)).unwrap();
    }
}

/// Shows the tab named `name` of the folder `folder` (its tab in the top bar, then the strip's tab under it).
fn show(app: &mut Headless, folder: &str, name: &str) {
    app.wait_for(&format!("id:folder-tab:{folder}")).unwrap();
    app.press(&format!("id:folder-tab:{folder}")).unwrap();
    app.wait_for(&format!("label:Tab {name}")).unwrap();
    app.press(&format!("label:Tab {name}")).unwrap();
}

/// `shell` in `home` and `api server` in `payments`, both running, and `terraform` in `infra`, stopped: every
/// folder open, each tab under its session's folder.
fn three(tabs: Value) -> (Node, Headless, Saved) {
    open(
        json!([{ "name": "home", "open": true }, { "name": "payments", "open": true }, { "name": "infra", "open": true }]),
        json!([
            { "name": "shell", "folder": "home" },
            { "name": "api server", "folder": "payments", "dir": "C:/p/pay" },
            { "name": "terraform", "folder": "infra", "dir": "C:/p/infra" },
        ]),
        json!([
            term("t-01", "shell", HOME, "pwsh"),
            term("t-02", "api server", "C:/p/pay", "pwsh")
        ]),
        tabs,
    )
}

/// `three`, with the Browser extension installed as the host lists it (decision 0184 §9): its `browser:page` kind, its
/// globe on a session's header, and `browser.open`, the command its always-loaded view declares.
fn three_web(tabs: Value) -> (Node, Headless, Saved) {
    open_with(
        json!([{ "name": "home", "open": true }, { "name": "payments", "open": true }, { "name": "infra", "open": true }]),
        json!([
            { "name": "shell", "folder": "home" },
            { "name": "api server", "folder": "payments", "dir": "C:/p/pay" },
            { "name": "terraform", "folder": "infra", "dir": "C:/p/infra" },
        ]),
        json!([
            term("t-01", "shell", HOME, "pwsh"),
            term("t-02", "api server", "C:/p/pay", "pwsh")
        ]),
        tabs,
        |node| {
            node.channel.handle("orrery.paneKinds", |call| {
                call.resolve(json!({
                    "kinds": [{ "kind": "browser:page", "ext": "browser", "pane": "page", "title": "Web page", "icon": "globe", "items": false }],
                    "actions": [{ "id": "open", "ext": "browser", "on": "pane:terminal", "icon": "globe", "title": "Open a web page beside this session", "run": "browser.open" }],
                }))
            });
            node.answer(
                "viewCommands",
                json!([{ "key": "browser:open", "ext": "browser", "name": "browser.open" }]),
            );
        },
    )
}

/// The id of the `browser:page` pane the shell keeps a copy of (its `viewProps` key is `browser:page@<id>`).
fn web_pane_id(node: &Node, app: &mut Headless) -> String {
    let props = node.wait_call(app, "viewProps", |d| {
        d["key"]
            .as_str()
            .is_some_and(|k| k.starts_with("browser:page@"))
    });
    props["key"]
        .as_str()
        .unwrap()
        .trim_start_matches("browser:page@")
        .to_owned()
}

/// `shell` and `api server`, both running, in the one open folder `home`: their tabs side by side in the strip.
fn pair(tabs: Value) -> (Node, Headless, Saved) {
    open(
        json!([{ "name": "home", "open": true }]),
        json!([{ "name": "shell", "folder": "home" }, { "name": "api server", "folder": "home", "dir": "C:/p/pay" }]),
        json!([
            term("t-01", "shell", HOME, "pwsh"),
            term("t-02", "api server", "C:/p/pay", "pwsh")
        ]),
        tabs,
    )
}

#[test]
fn a_running_session_shows_stop_and_no_start() {
    let (_node, mut app, _) =
        three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.wait_for("label:Pane api server").unwrap();
    app.wait_for("label:Stop session").unwrap();
    app.wait_for_gone("label:Start session", GONE).unwrap();
    app.wait_for_gone("text:Stopped", GONE).unwrap();
}

#[test]
fn a_stopped_shell_shows_start_and_the_placeholder_and_no_continue() {
    let (_node, mut app, _) = three(
        json!([{ "panes": ["api server"] }, { "panes": ["shell"] }, { "panes": ["terraform"], "shown": true }]),
    );
    show(&mut app, "infra", "terraform");
    app.wait_for("label:Pane terraform").unwrap();
    app.wait_for("label:Start session").unwrap();
    app.wait_for("text:Stopped").unwrap();
    app.wait_for("text:C:/p/infra").unwrap();
    app.wait_for_gone("label:Stop session", GONE).unwrap();
    app.wait_for_gone("label:Continue the last conversation", GONE)
        .unwrap();
    app.wait_for_gone("text:Continue", GONE).unwrap();
}

#[test]
fn a_stopped_agent_whose_launcher_can_shows_continue() {
    // Claude Code resumes with its CLI's session id (`resume = ["--resume", "{session}"]` in the fake's launchers).
    let (_node, mut app, _) = open(
        json!([{ "name": "home", "open": true }]),
        json!([{ "name": "stripe-retry", "folder": "home", "dir": "C:/p/pay", "run": "claude", "session": "abc-123" }]),
        json!([]),
        json!([{ "panes": ["stripe-retry"], "shown": true }]),
    );
    app.wait_for("label:Pane stripe-retry").unwrap();
    app.wait_for("label:Start session").unwrap();
    app.wait_for("label:Continue the last conversation")
        .unwrap();
    app.wait_for("text:Continue").unwrap();
}

#[test]
fn stop_closes_the_terminal_and_keeps_the_session() {
    let (node, mut app, _) =
        three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.wait_for("label:Stop session").unwrap();
    app.press("label:Stop session").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "request:terminal.close", |_| true)["terminal"],
        "t-02"
    );
    node.never(&mut app, "sessionRemove", |_| true);
}

#[test]
fn the_placeholders_start_starts_the_session() {
    let (node, mut app, _) = three(
        json!([{ "panes": ["api server"] }, { "panes": ["shell"] }, { "panes": ["terraform"], "shown": true }]),
    );
    show(&mut app, "infra", "terraform");
    app.wait_for("text:Stopped").unwrap();
    app.press("text:Start session").unwrap();
    node.wait_call(&mut app, "request:terminal.open", |d| {
        d["name"] == "terraform" || d["cwd"] == "C:/p/infra" || d["folder"] == "C:/p/infra"
    });
}

#[test]
fn a_stopped_session_is_the_one_its_views_follow() {
    let (node, mut app, _) = three(
        json!([{ "panes": ["api server"] }, { "panes": ["shell"] }, { "panes": ["terraform"], "shown": true }]),
    );
    show(&mut app, "infra", "terraform");
    app.wait_for("text:Stopped").unwrap();
    // Changes and Files read the folder of the session shown, not of the last one that ran, and nothing starts.
    let f = node.wait_call(&mut app, "focus", |d| d["tab"]["name"] == "terraform");
    assert_eq!(f["tab"]["state"], "exited");
    assert!(
        f["tab"]["cwd"].as_str().is_some_and(|c| !c.is_empty()),
        "its folder: {f}"
    );
    // Its node is told the folders sessions are in, so a view may read this one with nothing running in it.
    node.wait_call(&mut app, "request:sessions.folders", |d| {
        d["from"] == "desktop"
            && d["folders"]
                .as_array()
                .is_some_and(|a| a.contains(&f["tab"]["cwd"]))
    });
    node.never(&mut app, "request:terminal.open", |_| true);
}

/// The keys in a page or a file beside it: a stopped session stays the one its views follow, as a running one does.
#[test]
fn a_stopped_session_stays_followed_from_the_pane_beside_it() {
    let (node, mut app, _) = three_web(
        json!([{ "panes": ["terraform", "https://a.test"], "split": "row", "shown": true }, { "panes": ["api server"] }]),
    );
    show(&mut app, "infra", "terraform +1");
    let id = web_pane_id(&node, &mut app);
    app.send_host_event("view.focus", json!({ "key": format!("browser:page@{id}") }))
        .unwrap();
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    let f = node.calls("focus").pop().unwrap();
    assert_eq!(f["tab"]["name"], "terraform", "{f}");
}

/// Each tab remembers its own: back on a tab whose page has the focus, the views are on the session they had there.
#[test]
fn each_tab_keeps_the_session_its_views_follow() {
    let (node, mut app, _) = three_web(json!([
        { "panes": ["https://a.test", "api server", "terraform"], "split": "row", "shown": true },
        { "panes": ["shell"] }
    ]));
    app.wait_for("label:Pane terraform").unwrap();
    let id = web_pane_id(&node, &mut app);
    let step = std::time::Duration::from_millis(200);
    for _ in 0..2 {
        app.send_host_event("chord", json!({ "chord": "ctrl+alt+right" }))
            .unwrap();
        app.wait(step).unwrap();
    }
    let page = json!({ "key": format!("browser:page@{id}") });
    app.send_host_event("view.focus", page).unwrap();
    app.wait(step).unwrap();
    let on = |node: &Node| node.calls("focus").pop().unwrap()["tab"]["name"].clone();
    assert_eq!(on(&node), "terraform");
    show(&mut app, "home", "shell");
    app.wait(step).unwrap();
    assert_eq!(on(&node), "shell");
    app.press("id:folder-tab:payments").unwrap();
    app.wait_for("label:Pane terraform").unwrap();
    app.wait(step).unwrap();
    assert_eq!(on(&node), "terraform");
}

#[test]
fn the_switcher_lists_by_folder_with_states_filters_and_a_pick_swaps() {
    let (_node, mut app, _) =
        three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.wait_for("label:Pane api server").unwrap();
    app.press("label:Pane api server").unwrap();
    app.wait_for("label:Show a session in this pane").unwrap();
    for t in [
        "text:HOME",
        "text:PAYMENTS",
        "text:INFRA",
        "text:here",
        "text:running · open in shell",
        "text:stopped",
        "text:New session…",
    ] {
        app.wait_for(t).unwrap();
    }
    assert!(
        app.screen().id("text:NO FOLDER").is_err(),
        "every session is in a folder: no NO FOLDER group"
    );
    app.type_text("label:Filter sessions", "terra").unwrap();
    app.wait_for_gone("text:PAYMENTS", GONE).unwrap();
    app.wait_for("text:INFRA").unwrap();
    app.press("label:Session terraform").unwrap();
    app.wait_for_gone("label:Show a session in this pane", GONE)
        .unwrap();
    app.wait_for("label:Pane terraform").unwrap();
    app.wait_for("text:Stopped").unwrap();
}

#[test]
fn a_pick_of_a_session_open_elsewhere_swaps_the_two() {
    let (_node, mut app, saved) =
        three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.wait_for("label:Pane api server").unwrap();
    app.press("label:Pane api server").unwrap();
    app.press("label:Session shell").unwrap();
    app.wait_for("label:Pane shell").unwrap();
    saved_when(&mut app, &saved, |t| {
        t == [vec!["api server".to_owned()], vec!["shell".to_owned()]]
    });
}

#[test]
fn split_right_asks_the_switcher_then_shows_two_panes() {
    let (_node, mut app, saved) =
        three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.wait_for("label:Pane actions").unwrap();
    app.press("label:Pane actions").unwrap();
    app.press("id:menu >> label:Split right").unwrap();
    app.wait_for("label:Show a session in this pane").unwrap();
    app.press("label:Session shell").unwrap();
    app.wait_for("label:Pane shell").unwrap();
    app.wait_for("label:Pane api server").unwrap();
    saved_when(&mut app, &saved, |t| {
        t.iter().any(|p| p == &["api server", "shell"])
    });
}

#[test]
fn move_to_a_new_tab_takes_the_pane_out_of_its_group() {
    let (_node, mut app, saved) =
        three(json!([{ "split": "row", "panes": ["api server", "shell"], "shown": true }]));
    show(&mut app, "payments", "api server +1");
    app.wait_for("label:Pane shell").unwrap();
    app.press("label:Pane actions >> nth=1").unwrap();
    app.wait_for("id:menu >> label:Move to a new tab").unwrap();
    // The fourth item, by the keys (a press in a drawn menu takes the item the keys are on).
    for k in ["home", "down", "down", "down", "enter"] {
        app.press_key(k).unwrap();
    }
    saved_when(&mut app, &saved, |t| {
        t.len() == 2 && t.iter().all(|p| p.len() == 1)
    });
}

#[test]
fn the_close_closes_the_pane_only() {
    let (node, mut app, saved) =
        three(json!([{ "split": "row", "panes": ["api server", "shell"], "shown": true }]));
    show(&mut app, "payments", "api server +1");
    app.wait_for("label:Pane shell").unwrap();
    app.press("label:Close pane >> nth=1").unwrap();
    saved_when(&mut app, &saved, |t| t == [vec!["api server".to_owned()]]);
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn a_tab_dropped_on_a_panes_right_edge_makes_a_group() {
    let (_node, mut app, saved) =
        pair(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "home", "api server");
    app.wait_for("label:Pane api server").unwrap();
    // The strip's tab of `shell` (the strip is 28 under the bar), dragged into the right half of the centre's one pane.
    let from = rect(&app, "label:Tab shell");
    let (x, y) = (from.x + from.w / 2.0, from.y + from.h / 2.0);
    app.drag_and_hold(
        "label:Tab shell",
        point(Points(1180.0 - x), Points(400.0 - y)),
    )
    .unwrap();
    app.wait_for("text:Group · right").unwrap();
    app.drop_held().unwrap();
    saved_when(&mut app, &saved, |t| {
        t.len() == 1 && t[0] == ["api server", "shell"]
    });
}

#[test]
fn a_fourth_pane_is_refused_with_its_words() {
    let (_node, mut app, saved) = open(
        json!([{ "name": "home", "open": true }]),
        json!([{ "name": "a", "folder": "home" }, { "name": "b", "folder": "home" }, { "name": "c", "folder": "home" }, { "name": "d", "folder": "home" }]),
        json!([
            term("t-01", "a", HOME, "pwsh"),
            term("t-02", "b", HOME, "pwsh"),
            term("t-03", "c", HOME, "pwsh"),
            term("t-04", "d", HOME, "pwsh")
        ]),
        json!([{ "panes": ["d"] }, { "split": "row", "panes": ["a", "b", "c"], "shown": true }]),
    );
    show(&mut app, "home", "a +2");
    app.wait_for("label:Pane c").unwrap();
    let from = rect(&app, "label:Tab d");
    let (x, y) = (from.x + from.w / 2.0, from.y + from.h / 2.0);
    app.drag_and_hold("label:Tab d", point(Points(1200.0 - x), Points(400.0 - y)))
        .unwrap();
    app.wait_for("text:A tab holds three at most").unwrap();
    app.drop_held().unwrap();
    app.wait(std::time::Duration::from_millis(500)).unwrap();
    assert!(
        saved
            .lock()
            .unwrap()
            .iter()
            .all(|t| t.as_array().map_or(true, |l| l
                .iter()
                .all(|x| x["panes"].as_array().map_or(0, |p| p.len()) <= 3)))
    );
    // Split right on a full tab says why, as the tabs' own move does.
    app.press("label:Pane actions >> nth=0").unwrap();
    app.press("id:menu >> label:Split right").unwrap();
    app.press("label:Session d").unwrap();
    app.wait_for("text:/A tab holds 3 panes at most/").unwrap();
}

#[test]
fn the_menu_reveals_the_sessions_directory_and_copies_its_path() {
    let (node, mut app, _) =
        three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.press("label:Pane actions").unwrap();
    // Icon first, as every menu: the two items after Move to a new tab.
    app.wait_for("id:menu >> label:Reveal in file manager")
        .unwrap();
    app.wait_for("id:menu >> label:Copy path").unwrap();
    // The fifth item, by the keys (a press in a drawn menu takes the item the keys are on).
    for k in ["home", "down", "down", "down", "down", "enter"] {
        app.press_key(k).unwrap();
    }
    node.wait_call(&mut app, "fs", |d| {
        d["name"] == "reveal" && d["args"] == json!(["C:/p/pay"])
    });
    app.press("label:Pane actions").unwrap();
    app.wait_for("id:menu >> label:Copy path").unwrap();
    for k in ["home", "down", "down", "down", "down", "down", "enter"] {
        app.press_key(k).unwrap();
    }
    app.wait_for("text:/Copied C:.p.pay/").unwrap();
}

// ── Web pages (decision 0178; the Browser extension's pane, 0184 §9) ──────────────────────────────────────
// The page itself (its bar, History, its keys, a local file) is the extension's view: `web_page.rs`.

#[test]
fn the_globe_runs_the_web_extensions_command_and_its_pane_is_saved_beside_the_session() {
    let (node, mut app, saved) = three_web(json!([{ "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    // The globe is the extension's `[action.open]`: it runs `browser.open` with the session's pane.
    app.wait_for("label:Open a web page beside this session")
        .unwrap();
    app.press("label:Open a web page beside this session")
        .unwrap();
    let asked = node.wait_call(&mut app, "viewCommand", |d| {
        d["key"] == "browser:open" && d["name"] == "browser.open"
    });
    let of = asked["args"][0]
        .as_str()
        .expect("the session's pane")
        .to_owned();
    assert!(!of.is_empty(), "{asked}");
    // The extension opens its pane beside that one: no address yet, saved as its kind, right of the session.
    app.send_host_event("view.ask", json!({ "id": "w1", "key": "browser:open", "ext": "browser", "ask": "tabs", "what": "openPane", "args": { "kind": "browser:page", "where": "beside", "of": of } })).unwrap();
    let opened = node.wait_call(&mut app, "answer", |d| d["id"] == "w1");
    let pane = opened["value"]["pane"]
        .as_str()
        .expect("the new pane")
        .to_owned();
    app.wait_for("label:Tab api server +1").unwrap();
    saved_when(&mut app, &saved, |t| {
        t.first() == Some(&vec!["api server".to_owned(), "browser:page".to_owned()])
    });
    // An address entered in the page is its state: saved after its kind.
    app.send_host_event("view.ask", json!({ "id": "w2", "key": format!("browser:page@{pane}"), "ext": "browser", "ask": "tabs", "what": "setPane", "args": { "pane": pane, "state": "http://localhost:3000", "title": "localhost:3000" } })).unwrap();
    saved_when(&mut app, &saved, |t| {
        t.first()
            == Some(&vec![
                "api server".to_owned(),
                "browser:page http://localhost:3000".to_owned(),
            ])
    });
    // Its close closes the pane only (the terminal's close is the first): the session runs on.
    app.press("label:Close pane >> nth=1").unwrap();
    saved_when(&mut app, &saved, |t| {
        t.first() == Some(&vec!["api server".to_owned()])
    });
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn the_globe_is_not_there_without_the_web_extension() {
    let (_node, mut app, _) = three(json!([{ "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.wait_for("label:Stop session").unwrap();
    app.wait_for_gone("label:Open a web page beside this session", GONE)
        .unwrap();
}

#[test]
fn a_saved_address_comes_back_as_a_web_page_and_leaves_for_its_own_tab() {
    // An address saved before decision 0184 is the Browser extension's pane at that address.
    let (node, mut app, saved) = three_web(
        json!([{ "split": "row", "panes": ["api server", "https://example.com/docs"], "shown": true }]),
    );
    show(&mut app, "payments", "api server +1");
    let pane = web_pane_id(&node, &mut app);
    let props = node.wait_call(&mut app, "viewProps", |d| {
        d["key"] == format!("browser:page@{pane}")
    });
    assert_eq!(
        props["props"]["__pane"]["state"], "https://example.com/docs",
        "{props}"
    );
    // The header is the app's: the kind's title and icon, and its close.
    app.wait_for("text:Web page").unwrap();
    // The session leaves for a tab of its own: the web page is alone in the first, saved with its kind.
    app.press("label:Pane actions").unwrap();
    app.wait_for("id:menu >> label:Move to a new tab").unwrap();
    for k in ["home", "down", "down", "down", "enter"] {
        app.press_key(k).unwrap();
    }
    saved_when(&mut app, &saved, |t| {
        t.iter()
            .any(|p| p == &["browser:page https://example.com/docs".to_owned()])
            && t.iter().any(|p| p == &["api server".to_owned()])
    });
    // The page names its tab (`desk.self.setTitle`); the title is not saved.
    app.send_host_event("view.ask", json!({ "id": "w3", "key": format!("browser:page@{pane}"), "ext": "browser", "ask": "tabs", "what": "setPane", "args": { "pane": pane, "title": "example.com/docs" } })).unwrap();
    app.wait_for("label:Tab example.com/docs").unwrap();
    saved_when(&mut app, &saved, |t| {
        t.iter()
            .any(|p| p == &["browser:page https://example.com/docs".to_owned()])
    });
}

/// Typing in a session's terminal while the web page beside it is the focused one gives the keys back to the
/// session: the keys the window adds for a terminal (Shift+Enter, Shift and an arrow, Alt and a letter) work again.
#[test]
fn typing_in_a_terminal_beside_a_focused_web_pane_takes_the_keys_back() {
    let (node, mut app, _) = three_web(
        json!([{ "split": "row", "panes": ["api server", "browser:page https://example.com/docs"], "shown": true }]),
    );
    show(&mut app, "payments", "api server +1");
    let pane = web_pane_id(&node, &mut app);
    // The web page is the focused one.
    app.send_host_event("view.ask", json!({ "id": "w4", "key": format!("browser:page@{pane}"), "ext": "browser", "ask": "tabs", "what": "focusPane", "args": { "pane": pane } })).unwrap();
    node.wait_call(&mut app, "answer", |d| d["id"] == "w4");
    app.type_text("id:term:t-02", "A1?").unwrap();
    for c in ["A", "1", "?"] {
        node.wait_call(&mut app, "input", |d| {
            d["terminal"] == "t-02" && d["text"] == c
        });
    }
    // The window's own keys are bound only for the terminal that has the keys: Shift+Enter is a new line again.
    app.press_key("shift+enter").unwrap();
    node.wait_call(&mut app, "input", |d| {
        d["terminal"] == "t-02" && d["text"] == "\x1b\r"
    });
}

/// A window on `api server` with a web page beside it, the terminal in front, and the page's key.
fn page_beside() -> (Node, Headless, String) {
    let (node, mut app, _) = three_web(
        json!([{ "split": "row", "panes": ["api server", "browser:page https://example.com/docs"], "shown": true }]),
    );
    show(&mut app, "payments", "api server +1");
    let pane = web_pane_id(&node, &mut app);
    app.wait(STEP).unwrap();
    let key = format!("browser:page@{pane}");
    (node, app, key)
}
const STEP: std::time::Duration = std::time::Duration::from_millis(300);

/// The window's `view.focus`: where the person pressed (`Pass::pressed`).
fn pressed(app: &mut Headless, told: Value) {
    app.send_host_event("view.focus", told).unwrap();
    app.wait(STEP).unwrap();
}

/// Shift+Enter is the window's own key for the terminal that has the keys: whether it reached it.
fn terminal_has_the_keys(node: &Node, app: &mut Headless) -> bool {
    let sent = |node: &Node| {
        let new_line = |d: &&Value| d["terminal"] == "t-02" && d["text"] == "\x1b\r";
        node.calls("input").iter().filter(new_line).count()
    };
    let before = sent(node);
    app.press_key("shift+enter").unwrap();
    app.wait(STEP).unwrap();
    sent(node) > before
}

/// The pane in front, as the views read it.
fn front(node: &Node) -> Value {
    let desk = node.calls("focus").last().unwrap()["desk"].clone();
    let panes = desk["panes"].as_array().unwrap();
    panes.iter().find(|p| p["focused"] == true).unwrap()["id"].clone()
}

/// `Fmyb3p8s6zqxb`: a press in a view beside a terminal moves the frame and the keys to it, and a press on the
/// terminal takes them back at once, not from the first key typed there.
#[test]
fn a_press_in_a_view_beside_a_terminal_and_one_back_on_it_move_the_frame() {
    let (node, mut app, key) = page_beside();
    let session = front(&node);
    assert!(terminal_has_the_keys(&node, &mut app));
    pressed(&mut app, json!({ "key": key }));
    assert_eq!(front(&node), json!(key.rsplit('@').next()));
    assert!(!terminal_has_the_keys(&node, &mut app));
    let b = rect(&app, "id:term:t-02");
    let given = node.calls("viewFocus").len();
    pressed(
        &mut app,
        json!({ "key": null, "x": b.x + 20.0, "y": b.y + 20.0 }),
    );
    assert_eq!(front(&node), session);
    assert!(terminal_has_the_keys(&node, &mut app));
    // The press gave them: the host is not asked to.
    assert_eq!(node.calls("viewFocus").len(), given);
}

/// Two terminals side by side, the program in the left one reading the mouse: a text marked in it, and a right click on
/// it, bring the keys with the frame. (What is typed goes to the control nsh focused, not to the one framed.)
#[test]
fn a_drag_and_a_right_click_in_the_other_terminal_bring_its_keys() {
    let (node, mut app, _) =
        pair(json!([{ "split": "row", "panes": ["shell", "api server"], "shown": true }]));
    let (left, right) = ("id:mouse:t-01", "id:term:t-02");
    app.wait_for(right).unwrap();
    app.send_host_event(
        "terminal.output",
        json!({ "terminal": "t-01", "seq": 0, "text": "\x1bc\x1b[?1000h\x1b[?1006h$ ", "reset": true }),
    )
    .unwrap();
    app.wait_for(left).unwrap();
    // The window tells of the press, then nsh of what it was.
    let framed = |app: &mut Headless, term: &str| {
        let b = rect(app, term);
        pressed(
            app,
            json!({ "key": null, "x": b.x + 20.0, "y": b.y + 20.0 }),
        );
    };
    let typed = |node: &Node, app: &mut Headless, key: &str, terminal: &str| {
        app.press_key(key).unwrap();
        node.wait_call(app, "input", |d| d["text"] == key)["terminal"] == terminal
    };
    framed(&mut app, right);
    app.press(right).unwrap();
    assert!(typed(&node, &mut app, "a", "t-02"));
    framed(&mut app, left);
    app.drag(left, point(Points(-60.0), Points(0.0))).unwrap();
    app.wait(STEP).unwrap();
    assert!(typed(&node, &mut app, "b", "t-01"), "after the drag");
    framed(&mut app, right);
    app.press(right).unwrap();
    assert!(typed(&node, &mut app, "c", "t-02"));
    framed(&mut app, left);
    app.right_click(left).unwrap();
    app.wait(STEP).unwrap();
    assert!(typed(&node, &mut app, "d", "t-01"), "after the right click");
    // The right terminal's program reads no mouse: its right click pastes, and brings the keys as well.
    framed(&mut app, right);
    app.right_click(right).unwrap();
    app.wait(STEP).unwrap();
    assert!(typed(&node, &mut app, "e", "t-02"), "after a paste");
}

/// A menu opened from the shell has the keys while it is open, and the view in front has them again after it.
#[test]
fn a_menu_gives_the_keys_back_to_the_view_in_front() {
    let (node, mut app, key) = page_beside();
    pressed(&mut app, json!({ "key": key }));
    pressed(&mut app, json!({ "key": null, "x": 4.0, "y": 4.0 }));
    assert_eq!(front(&node), json!(key.rsplit('@').next()));
    node.never(&mut app, "viewFocus", |d| d["key"] == *key);
    app.press("label:Pane actions").unwrap();
    app.wait_for("text:Find in terminal").unwrap();
    app.press("text:Find in terminal").unwrap();
    // It opened a field: the field keeps them.
    app.wait_for("label:Find in the terminal").unwrap();
    node.never(&mut app, "viewFocus", |d| d["key"] == *key);
    app.press_key("escape").unwrap();
    pressed(&mut app, json!({ "key": key }));
    pressed(&mut app, json!({ "key": null, "x": 4.0, "y": 4.0 }));
    app.press("label:Pane actions").unwrap();
    app.wait_for("text:Find in terminal").unwrap();
    app.press_key("escape").unwrap();
    node.wait_call(&mut app, "viewFocus", |d| d["key"] == *key);
}

/// A view that is in no pane (a sidebar section) gives the keys to the session shown after it; one that has them
/// keeps them until then.
#[test]
fn a_session_shown_takes_the_keys_from_a_sidebar_view() {
    let (node, mut app, _) = page_beside();
    pressed(&mut app, json!({ "key": "notes:list" }));
    assert!(!terminal_has_the_keys(&node, &mut app));
    node.never(&mut app, "viewFocus", |_| true);
    show(&mut app, "home", "shell");
    node.wait_call(&mut app, "viewFocus", |d| d["key"].is_null());
}
