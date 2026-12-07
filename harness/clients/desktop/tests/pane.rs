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
    json!({ "terminal": id, "name": name, "command": command, "cwd": cwd, "state": "running" })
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

/// Shows the tab named `name` (the top bar's), whichever the start showed.
fn show(app: &mut Headless, name: &str) {
    app.wait_for(&format!("label:Tab {name}")).unwrap();
    app.press(&format!("label:Tab {name}")).unwrap();
}

/// Two running shells, `api server` in `payments` and `shell` in no folder, and `terraform` in `infra`, stopped.
fn three(tabs: Value) -> (Node, Headless, Saved) {
    open(
        json!([{ "name": "payments" }, { "name": "infra" }]),
        json!([
            { "name": "shell" },
            { "name": "api server", "folder": "payments", "dir": "C:/p/pay" },
            { "name": "terraform", "folder": "infra", "dir": "C:/p/infra" },
        ]),
        json!([term("t-01", "shell", HOME, "pwsh"), term("t-02", "api server", "C:/p/pay", "pwsh")]),
        tabs,
    )
}

#[test]
fn a_running_session_shows_stop_and_no_start() {
    let (_node, mut app, _) = three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "api server");
    app.wait_for("label:Pane api server").unwrap();
    app.wait_for("label:Stop session").unwrap();
    app.wait_for_gone("label:Start session", GONE).unwrap();
    app.wait_for_gone("text:Stopped", GONE).unwrap();
}

#[test]
fn a_stopped_shell_shows_start_and_the_placeholder_and_no_continue() {
    let (_node, mut app, _) = three(json!([{ "panes": ["api server"] }, { "panes": ["shell"] }, { "panes": ["terraform"], "shown": true }]));
    show(&mut app, "terraform");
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
        json!([]),
        json!([{ "name": "stripe-retry", "dir": "C:/p/pay", "run": "claude", "session": "abc-123" }]),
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
    show(&mut app, "api server");
    app.wait_for("label:Stop session").unwrap();
    app.press("label:Stop session").unwrap();
    assert_eq!(node.wait_call(&mut app, "request:terminal.close", |_| true)["terminal"], "t-02");
    node.never(&mut app, "sessionRemove", |_| true);
}

#[test]
fn the_placeholders_start_starts_the_session() {
    let (node, mut app, _) = three(json!([{ "panes": ["api server"] }, { "panes": ["shell"] }, { "panes": ["terraform"], "shown": true }]));
    show(&mut app, "terraform");
    app.wait_for("text:Stopped").unwrap();
    app.press("text:Start session").unwrap();
    node.wait_call(&mut app, "request:terminal.open", |d| d["name"] == "terraform" || d["cwd"] == "C:/p/infra" || d["folder"] == "C:/p/infra");
}

#[test]
fn the_switcher_lists_by_folder_with_states_filters_and_a_pick_swaps() {
    let (_node, mut app, _) = three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "api server");
    app.wait_for("label:Pane api server").unwrap();
    app.press("label:Pane api server").unwrap();
    app.wait_for("label:Show a session in this pane").unwrap();
    for t in ["text:NO FOLDER", "text:PAYMENTS", "text:INFRA", "text:here", "text:running · open in shell", "text:stopped", "text:New session…"] {
        app.wait_for(t).unwrap();
    }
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
    show(&mut app, "api server");
    app.wait_for("label:Pane api server").unwrap();
    app.press("label:Pane api server").unwrap();
    app.press("label:Session shell").unwrap();
    app.wait_for("label:Pane shell").unwrap();
    saved_when(&mut app, &saved, |t| t == [vec!["api server".to_owned()], vec!["shell".to_owned()]]);
}

#[test]
fn split_right_asks_the_switcher_then_shows_two_panes() {
    let (_node, mut app, saved) = three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "api server");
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
    show(&mut app, "api server +1");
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
    show(&mut app, "api server +1");
    app.wait_for("label:Pane shell").unwrap();
    app.press("label:Close pane >> nth=1").unwrap();
    saved_when(&mut app, &saved, |t| t == [vec!["api server".to_owned()]]);
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn a_tab_dropped_on_a_panes_right_edge_makes_a_group() {
    let (_node, mut app, saved) = three(json!([{ "panes": ["shell"] }, { "panes": ["api server"], "shown": true }]));
    show(&mut app, "api server");
    app.wait_for("label:Pane api server").unwrap();
    // The top bar's tab of `shell`, dragged into the right half of the centre's one pane.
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
        json!([]),
        json!([{ "name": "a" }, { "name": "b" }, { "name": "c" }, { "name": "d" }]),
        json!([term("t-01", "a", HOME, "pwsh"), term("t-02", "b", HOME, "pwsh"), term("t-03", "c", HOME, "pwsh"), term("t-04", "d", HOME, "pwsh")]),
        json!([{ "panes": ["d"] }, { "split": "row", "panes": ["a", "b", "c"], "shown": true }]),
    );
    show(&mut app, "a +2");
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
    show(&mut app, "api server");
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
