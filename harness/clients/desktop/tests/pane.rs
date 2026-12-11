//! The pane (decision 0167, plan 61 step T3): its header by state (Start, Continue, Stop), the stopped placeholder,
//! the switcher (by folder, states, filter, a pick, a swap), its menu (Split right, Move to a new tab), its close,
//! and a group made by a drop on a pane's edge. Against the fake node; `[[tabs]]` answered and recorded here.

mod common;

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
    let node = Node::new();
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": folders.clone(), "sessions": list.clone(), "shells": [], "shell": null, "home": HOME, "found": [] }))
    });
    node.channel.handle("orrery.tabs", move |call| call.resolve(json!({ "tabs": tabs.clone() })));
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
                .map(|t| t["panes"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect())
                .collect();
            pred(&panes)
        });
        if found {
            return;
        }
        assert!(std::time::Instant::now() < end, "no matching [[tabs]] written; written: {all:?}");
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
        json!([term("t-01", "shell", HOME, "pwsh"), term("t-02", "api server", "C:/p/pay", "pwsh")]),
        tabs,
    )
}

/// `shell` and `api server`, both running, in the one open folder `home`: their tabs side by side in the strip.
fn pair(tabs: Value) -> (Node, Headless, Saved) {
    open(
        json!([{ "name": "home", "open": true }]),
        json!([{ "name": "shell", "folder": "home" }, { "name": "api server", "folder": "home", "dir": "C:/p/pay" }]),
        json!([term("t-01", "shell", HOME, "pwsh"), term("t-02", "api server", "C:/p/pay", "pwsh")]),
        tabs,
    )
}

#[test]
fn a_running_session_shows_stop_and_no_start() {
    let (_node, mut app, _) = three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.wait_for("label:Pane api server").unwrap();
    app.wait_for("label:Stop session").unwrap();
    app.wait_for_gone("label:Start session", GONE).unwrap();
    app.wait_for_gone("text:Stopped", GONE).unwrap();
}

#[test]
fn a_stopped_shell_shows_start_and_the_placeholder_and_no_continue() {
    let (_node, mut app, _) = three(json!([{ "panes": ["api server"] }, { "panes": ["shell"] }, { "panes": ["terraform"], "shown": true }]));
    show(&mut app, "infra", "terraform");
    app.wait_for("label:Pane terraform").unwrap();
    app.wait_for("label:Start session").unwrap();
    app.wait_for("text:Stopped").unwrap();
    app.wait_for("text:C:/p/infra").unwrap();
    app.wait_for("text:Start opens a shell in this directory again").unwrap();
    app.wait_for_gone("label:Stop session", GONE).unwrap();
    app.wait_for_gone("label:Continue the last conversation", GONE).unwrap();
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
    app.wait_for("label:Continue the last conversation").unwrap();
    app.wait_for("text:Continue").unwrap();
}

#[test]
fn stop_closes_the_terminal_and_keeps_the_session() {
    let (node, mut app, _) = three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.wait_for("label:Stop session").unwrap();
    app.press("label:Stop session").unwrap();
    assert_eq!(node.wait_call(&mut app, "request:terminal.close", |_| true)["terminal"], "t-02");
    node.never(&mut app, "sessionRemove", |_| true);
}

#[test]
fn the_placeholders_start_starts_the_session() {
    let (node, mut app, _) = three(json!([{ "panes": ["api server"] }, { "panes": ["shell"] }, { "panes": ["terraform"], "shown": true }]));
    show(&mut app, "infra", "terraform");
    app.wait_for("text:Stopped").unwrap();
    app.press("text:Start session").unwrap();
    node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "terraform" || d["cwd"] == "C:/p/infra" || d["folder"] == "C:/p/infra");
}

#[test]
fn a_stopped_session_is_the_one_its_views_follow() {
    let (node, mut app, _) = three(json!([{ "panes": ["api server"] }, { "panes": ["shell"] }, { "panes": ["terraform"], "shown": true }]));
    show(&mut app, "infra", "terraform");
    app.wait_for("text:Stopped").unwrap();
    // Changes and Files read the folder of the session shown, not of the last one that ran, and nothing starts.
    let f = node.wait_call(&mut app, "focus", |d| d["tab"]["name"] == "terraform");
    assert_eq!(f["tab"]["state"], "exited");
    assert!(f["tab"]["cwd"].as_str().is_some_and(|c| !c.is_empty()), "its folder: {f}");
    // Its node is told the folders sessions are in, so a view may read this one with nothing running in it.
    node.wait_call(&mut app, "request:sessions.folders", |d| d["from"] == "desktop" && d["folders"].as_array().is_some_and(|a| a.contains(&f["tab"]["cwd"])));
    node.never(&mut app, "request:terminal.open", |_| true);
}

#[test]
fn the_switcher_lists_by_folder_with_states_filters_and_a_pick_swaps() {
    let (_node, mut app, _) = three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.wait_for("label:Pane api server").unwrap();
    app.press("label:Pane api server").unwrap();
    app.wait_for("label:Show a session in this pane").unwrap();
    for t in ["text:HOME", "text:PAYMENTS", "text:INFRA", "text:here", "text:running · open in shell", "text:stopped", "text:New session…"] {
        app.wait_for(t).unwrap();
    }
    assert!(app.screen().id("text:NO FOLDER").is_err(), "every session is in a folder: no NO FOLDER group");
    app.type_text("label:Filter sessions", "terra").unwrap();
    app.wait_for_gone("text:PAYMENTS", GONE).unwrap();
    app.wait_for("text:INFRA").unwrap();
    app.press("label:Session terraform").unwrap();
    app.wait_for_gone("label:Show a session in this pane", GONE).unwrap();
    app.wait_for("label:Pane terraform").unwrap();
    app.wait_for("text:Stopped").unwrap();
}

#[test]
fn a_pick_of_a_session_open_elsewhere_swaps_the_two() {
    let (_node, mut app, saved) = three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.wait_for("label:Pane api server").unwrap();
    app.press("label:Pane api server").unwrap();
    app.press("label:Session shell").unwrap();
    app.wait_for("label:Pane shell").unwrap();
    saved_when(&mut app, &saved, |t| t == [vec!["api server".to_owned()], vec!["shell".to_owned()]]);
}

#[test]
fn split_right_asks_the_switcher_then_shows_two_panes() {
    let (_node, mut app, saved) = three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.wait_for("label:Pane actions").unwrap();
    app.press("label:Pane actions").unwrap();
    app.press("id:menu >> label:Split right").unwrap();
    app.wait_for("label:Show a session in this pane").unwrap();
    app.press("label:Session shell").unwrap();
    app.wait_for("label:Pane shell").unwrap();
    app.wait_for("label:Pane api server").unwrap();
    saved_when(&mut app, &saved, |t| t.iter().any(|p| p == &["api server", "shell"]));
}

#[test]
fn move_to_a_new_tab_takes_the_pane_out_of_its_group() {
    let (_node, mut app, saved) = three(json!([{ "split": "row", "panes": ["api server", "shell"], "shown": true }]));
    show(&mut app, "payments", "api server +1");
    app.wait_for("label:Pane shell").unwrap();
    app.press("label:Pane actions >> nth=1").unwrap();
    app.wait_for("id:menu >> label:Move to a new tab").unwrap();
    // The fourth item, by the keys (a press in a drawn menu takes the item the keys are on).
    for k in ["home", "down", "down", "down", "enter"] {
        app.press_key(k).unwrap();
    }
    saved_when(&mut app, &saved, |t| t.len() == 2 && t.iter().all(|p| p.len() == 1));
}

#[test]
fn the_close_closes_the_pane_only() {
    let (node, mut app, saved) = three(json!([{ "split": "row", "panes": ["api server", "shell"], "shown": true }]));
    show(&mut app, "payments", "api server +1");
    app.wait_for("label:Pane shell").unwrap();
    app.press("label:Close pane >> nth=1").unwrap();
    saved_when(&mut app, &saved, |t| t == [vec!["api server".to_owned()]]);
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn a_tab_dropped_on_a_panes_right_edge_makes_a_group() {
    let (_node, mut app, saved) = pair(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "home", "api server");
    app.wait_for("label:Pane api server").unwrap();
    // The strip's tab of `shell` (the strip is 28 under the bar), dragged into the right half of the centre's one pane.
    let from = rect(&app, "label:Tab shell");
    let (x, y) = (from.x + from.w / 2.0, from.y + from.h / 2.0);
    app.drag_and_hold("label:Tab shell", point(Points(1180.0 - x), Points(400.0 - y))).unwrap();
    app.wait_for("text:Group · right").unwrap();
    app.drop_held().unwrap();
    saved_when(&mut app, &saved, |t| t.len() == 1 && t[0] == ["api server", "shell"]);
}

#[test]
fn a_fourth_pane_is_refused_with_its_words() {
    let (_node, mut app, saved) = open(
        json!([{ "name": "home", "open": true }]),
        json!([{ "name": "a", "folder": "home" }, { "name": "b", "folder": "home" }, { "name": "c", "folder": "home" }, { "name": "d", "folder": "home" }]),
        json!([term("t-01", "a", HOME, "pwsh"), term("t-02", "b", HOME, "pwsh"), term("t-03", "c", HOME, "pwsh"), term("t-04", "d", HOME, "pwsh")]),
        json!([{ "panes": ["d"] }, { "split": "row", "panes": ["a", "b", "c"], "shown": true }]),
    );
    show(&mut app, "home", "a +2");
    app.wait_for("label:Pane c").unwrap();
    let from = rect(&app, "label:Tab d");
    let (x, y) = (from.x + from.w / 2.0, from.y + from.h / 2.0);
    app.drag_and_hold("label:Tab d", point(Points(1200.0 - x), Points(400.0 - y))).unwrap();
    app.wait_for("text:A tab holds three at most").unwrap();
    app.drop_held().unwrap();
    app.wait(std::time::Duration::from_millis(500)).unwrap();
    assert!(saved.lock().unwrap().iter().all(|t| t.as_array().map_or(true, |l| l.iter().all(|x| x["panes"].as_array().map_or(0, |p| p.len()) <= 3))));
    // Split right on a full tab says why, as the tabs' own move does.
    app.press("label:Pane actions >> nth=0").unwrap();
    app.press("id:menu >> label:Split right").unwrap();
    app.press("label:Session d").unwrap();
    app.wait_for("text:/A tab holds 3 panes at most/").unwrap();
}

#[test]
fn the_menu_reveals_the_sessions_directory_and_copies_its_path() {
    let (node, mut app, _) = three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.press("label:Pane actions").unwrap();
    // Icon first, as every menu: the two items after Move to a new tab.
    app.wait_for("id:menu >> label:Reveal in file manager").unwrap();
    app.wait_for("id:menu >> label:Copy path").unwrap();
    // The fifth item, by the keys (a press in a drawn menu takes the item the keys are on).
    for k in ["home", "down", "down", "down", "down", "enter"] {
        app.press_key(k).unwrap();
    }
    node.wait_call(&mut app, "fs", |d| d["name"] == "reveal" && d["args"] == json!(["C:/p/pay"]));
    app.press("label:Pane actions").unwrap();
    app.wait_for("id:menu >> label:Copy path").unwrap();
    for k in ["home", "down", "down", "down", "down", "down", "enter"] {
        app.press_key(k).unwrap();
    }
    app.wait_for("text:/Copied C:.p.pay/").unwrap();
}

// ── Web panes (decision 0178) ───────────────────────────────────────────────────────────────────────────────

#[test]
fn the_globe_opens_a_web_pane_beside_the_session_and_its_address_is_saved() {
    let (node, mut app, saved) = three(json!([{ "panes": ["api server"], "shown": true }]));
    show(&mut app, "payments", "api server");
    app.wait_for("label:Open a web page beside").unwrap();
    app.press("label:Open a web page beside").unwrap();
    // No address yet: the pane asks for one, and nothing of it is saved.
    app.wait_for("text:No page yet").unwrap();
    app.wait_for("label:Tab api server +1").unwrap();
    app.press("label:Address").unwrap();
    app.type_text("label:Address", "localhost:3000").unwrap();
    app.press_key("enter").unwrap();
    // A typed address gets its scheme; the pane is saved as its address, right of the session.
    saved_when(&mut app, &saved, |t| t.first() == Some(&vec!["api server".to_owned(), "http://localhost:3000".to_owned()]));
    app.wait_for_gone("text:No page yet", GONE).unwrap();
    // Its close closes the pane only: the session runs on.
    app.press("label:Close pane >> nth=0").unwrap();
    saved_when(&mut app, &saved, |t| t.first() == Some(&vec!["api server".to_owned()]));
    app.wait_for_gone("label:Address", GONE).unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn a_saved_address_comes_back_as_a_web_pane_and_leaves_for_its_own_tab() {
    let (_node, mut app, saved) = three(json!([{ "split": "row", "panes": ["api server", "https://example.com/docs"], "shown": true }]));
    show(&mut app, "payments", "api server +1");
    app.wait_for("label:Address").unwrap();
    for b in ["label:Back", "label:Forward", "label:Reload", "label:History", "label:Open in your browser"] {
        app.wait_for(b).unwrap();
    }
    // The session leaves for a tab of its own: the web pane is alone in the first.
    app.press("label:Pane actions").unwrap();
    app.wait_for("id:menu >> label:Move to a new tab").unwrap();
    for k in ["home", "down", "down", "down", "enter"] {
        app.press_key(k).unwrap();
    }
    saved_when(&mut app, &saved, |t| t.iter().any(|p| p == &["https://example.com/docs".to_owned()]) && t.iter().any(|p| p == &["api server".to_owned()]));
    // A tab of its own is named by its address.
    app.wait_for("label:Tab example.com/docs").unwrap();
    app.press("label:Tab example.com/docs").unwrap();
    app.wait_for("label:Address").unwrap();
    // History drops over the page: the pages this pane showed, and Clear. Esc closes it.
    app.press("label:History").unwrap();
    app.wait_for("label:History of this pane").unwrap();
    app.wait_for("label:Clear this pane's history").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("label:History of this pane", GONE).unwrap();
    // The pane's keys while it is the focused one: Ctrl+H opens History too.
    app.press("label:Address").unwrap();
    app.press_key("ctrl+h").unwrap();
    app.wait_for("label:History of this pane").unwrap();
    app.press("label:History").unwrap();
    app.wait_for_gone("label:History of this pane", GONE).unwrap();
    // What is typed is matched against the pane's history; a press takes the row.
    app.press("label:Address").unwrap();
    // The test window's field keeps no selection: the address is deleted by hand.
    for _ in 0.."https://example.com/docs".len() {
        app.press_key("backspace").unwrap();
    }
    app.type_text("label:Address", "exam").unwrap();
    app.wait_for("label:From history").unwrap();
    app.press("label:Go to https://example.com/docs").unwrap();
    app.wait_for_gone("label:From history", GONE).unwrap();
}

/// Typing in a session's terminal while the web pane beside it is the focused one gives the keys back to the
/// session: the keys the window adds for a terminal (Shift+Enter, Shift and an arrow, Alt and a letter) work again.
#[test]
fn typing_in_a_terminal_beside_a_focused_web_pane_takes_the_keys_back() {
    let (node, mut app, _) = three(json!([{ "split": "row", "panes": ["api server", "https://example.com/docs"], "shown": true }]));
    show(&mut app, "payments", "api server +1");
    app.wait_for("label:Address").unwrap();
    // The web pane is the focused one.
    app.press("label:Address").unwrap();
    app.type_text("id:term:t-02", "A1?").unwrap();
    for c in ["A", "1", "?"] {
        node.wait_call(&mut app, "input", |d| d["terminal"] == "t-02" && d["text"] == c);
    }
    // The window's own keys are bound only for the terminal that has the keys: Shift+Enter is a new line again.
    app.press_key("shift+enter").unwrap();
    node.wait_call(&mut app, "input", |d| d["terminal"] == "t-02" && d["text"] == "\x1b\r");
}
