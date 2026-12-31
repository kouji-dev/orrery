//! The window's chrome, pressed: the mode, the rail, previous and next tab (inside the folder), the strip's tabs, closing a tab or a pane (never
//! the session), the Needs-you bell and the bars' counts, against the fake node (`common`). A pane's header names its
//! session (`label:Pane <name>`). The tabs and groups themselves: `tabs.rs`.

use crate::common;

use common::*;
use serde_json::{Value, json};

/// `orrery.sessions`: these sessions, each an agent (`run`), in `home`, the one open folder.
fn sessions(node: &Node, names: &[&str]) {
    let list: Vec<Value> = names
        .iter()
        .map(|n| json!({ "name": n, "run": "claude" }))
        .collect();
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": list.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    // `[[tabs]]`: each session in its own tab, the first in front; what the shell writes back is answered.
    let saved: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            if i == 0 {
                json!({ "panes": [n], "shown": true })
            } else {
                json!({ "panes": [n] })
            }
        })
        .collect();
    node.channel.handle("orrery.tabs", move |call| {
        call.resolve(json!({ "tabs": saved.clone(), "dropped": [] }))
    });
    node.channel.handle("orrery.tabsSave", move |call| {
        let tabs = call.data()["tabs"].clone();
        call.resolve(json!({ "tabs": tabs, "dropped": [] }))
    });
}

fn two(node: &Node, beta: &str) {
    sessions(node, &["claude · alpha", "claude · beta"]);
    node.terminals(json!([
        agent("t-01", "claude · alpha", "C:/p/alpha", "running"),
        agent("t-02", "claude · beta", "C:/p/beta", beta),
    ]));
}

/// `[layout] mode` as `setting` was asked to write it.
fn mode_saved(node: &Node, app: &mut nsh_testing::Headless, mode: &str) {
    node.wait_call(app, "setting", |d| {
        d["key"] == json!(["layout", "mode"]) && d["value"] == mode
    });
}

#[test]
fn ide_mode_is_the_default_and_the_switch_saves_the_mode() {
    let node = Node::new();
    two(&node, "running");
    let mut app = start(&node);
    // No `[layout] mode`: IDE mode, its tabs in the strip under the top bar.
    app.wait_for("label:Tab claude · alpha").unwrap();
    app.wait_for_gone("text:Agent mode", GONE).unwrap();
    // Both modes draw the session's pane and its header.
    app.wait_for("label:Pane claude · alpha").unwrap();
    node.never(&mut app, "setting", |d| {
        d["key"] == json!(["layout", "mode"])
    });
    app.press("text:Agent").unwrap();
    app.wait_for("text:Agent mode").unwrap();
    mode_saved(&node, &mut app, "agent");
    app.wait_for("label:Pane claude · alpha").unwrap();
    app.press("text:IDE").unwrap();
    app.wait_for_gone("text:Agent mode", GONE).unwrap();
    mode_saved(&node, &mut app, "ide");
}

#[test]
fn a_saved_agent_mode_opens_in_agent_mode_and_writes_nothing() {
    let node = Node::new();
    two(&node, "running");
    let mut about = about();
    about["layout"]["mode"] = json!("agent");
    node.answer("about", about);
    let mut app = start(&node);
    app.wait_for("text:Agent mode").unwrap();
    app.wait_for_gone("label:Tab claude · alpha", GONE).unwrap();
    node.never(&mut app, "setting", |d| {
        d["key"] == json!(["layout", "mode"])
    });
}

#[test]
fn a_tab_fits_its_name_and_its_close_at_its_right_end_closes_it() {
    let node = Node::new();
    let long = "claude · a much longer session name than fits";
    sessions(&node, &["ab", long]);
    node.terminals(json!([
        agent("t-01", "ab", "C:/p/ab", "running"),
        agent("t-02", long, "C:/p/long", "running")
    ]));
    let mut app = start(&node);
    app.wait_for("label:Tab ab").unwrap();
    app.wait(GONE / 3).unwrap();
    let short = rect(&app, "label:Tab ab");
    let wide = rect(&app, &format!("label:Tab {long}"));
    // As wide as the content needs, from 96 to 220: not an even share of the strip.
    assert!(
        short.w < wide.w,
        "the short name's tab is not narrower: {short:?} vs {wide:?}"
    );
    assert!(short.w >= 96.0 && wide.w <= 220.0, "{short:?} {wide:?}");
    // The ✕: a 24-point press area at the tab's right end (2 of padding and the 1-point rule after it).
    let x = rect(&app, "label:Close tab ab");
    assert!(x.w >= 24.0 && x.h >= 24.0, "{x:?}");
    let gap = short.x + short.w - (x.x + x.w);
    assert!(
        (0.0..=3.0).contains(&gap),
        "the close is not at the right end: tab {short:?}, close {x:?}"
    );
    // Pressed: the tab goes, its session runs on (no question, nothing to the node), the other tab stays.
    app.press("label:Close tab ab").unwrap();
    app.wait_for_gone("label:Tab ab", GONE).unwrap();
    app.wait_for(&format!("label:Tab {long}")).unwrap();
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn the_sidebar_button_folds_the_rail_to_its_icons_and_opens_it_again() {
    let node = Node::new();
    two(&node, "running");
    let mut app = start(&node);
    app.wait_for("label:Pane claude · alpha").unwrap();
    let with_rail = rect(&app, "label:Pane claude · alpha").x;
    // The full rail (256 points) has its splitter at its edge.
    assert_eq!(rect(&app, &at(&app, 254.0, 400.0)).w, 4.0);
    app.press(&bar_icon(&app, SIDEBAR)).unwrap();
    app.wait(GONE / 3).unwrap();
    // Folded: the icons-only rail, 48 wide, not hidden; the pane takes the rest; no splitter on it.
    let folded = rect(&app, "label:Pane claude · alpha").x;
    assert_eq!(
        with_rail - folded,
        256.0 - 48.0,
        "the rail is not 48 wide: {with_rail} -> {folded}"
    );
    assert_ne!(
        rect(&app, &at(&app, 46.0, 400.0)).w,
        4.0,
        "the icons-only rail has a splitter"
    );
    // Over it the logo, the button that opens the rail in its place (`rail_logo.rs`), in its 48 points.
    let button = rect(&app, "label:Open the sidebar");
    assert!(
        button.x >= 0.0 && button.x + button.w <= 48.0,
        "the button is not over the icons: {button:?}"
    );
    app.press("label:Open the sidebar").unwrap();
    app.wait(GONE / 3).unwrap();
    assert_eq!(rect(&app, "label:Pane claude · alpha").x, with_rail);
}

#[test]
fn the_top_bar_is_32_high_and_the_brand_one_line() {
    let node = Node::new();
    two(&node, "running");
    let mut app = start(&node);
    app.wait_for("label:Pane claude · alpha").unwrap();
    // The strip (28) is under the bar's 32; the pane's card starts 4 under it; its header is the 28 inside its border (65 to 93).
    let pane = rect(&app, "label:Pane claude · alpha");
    assert!(
        pane.y >= 65.0 && pane.y + pane.h <= 93.0,
        "the pane's header is not under a 32-point bar and a 28-point strip: {pane:?}"
    );
    // Every control of the bar fits it, and none of its press areas is under 24.
    for b in [SIDEBAR, NEXT, PREVIOUS, BELL, SETTINGS, ADDONS, MACHINES] {
        let r = rect(&app, &bar_icon(&app, b));
        assert!(
            r.y >= 0.0 && r.y + r.h <= 32.0 && r.h >= 24.0 && r.w >= 24.0,
            "{b}: {r:?}"
        );
    }
    // The counts line under the name is gone: the folders and sessions are said once, in the bottom strip.
    app.wait_for("text:1 folder · 2 sessions").unwrap();
    let said = app
        .screen()
        .texts()
        .iter()
        .filter(|t| t.contains("folder · ") || t.contains("folders · "))
        .count();
    assert_eq!(said, 1, "the folders and sessions are said {said} times");
}

#[test]
fn one_bottom_strip_holds_the_status_and_the_footer_views() {
    let node = Node::new();
    two(&node, "running");
    node.answer(
        "views",
        json!([view("performance:line", "Performance", "footer")]),
    );
    let mut app = start(&node);
    app.wait_for("text:1/1 machine").unwrap();
    // The footer view's block: in the strip's 22 points (under its rule), right of the status items, to the edge.
    node.wait_call(&mut app, "blocks", |b| {
        b["blocks"]
            .as_array()
            .is_some_and(|l| l.iter().any(|x| x["key"] == "performance:line"))
    });
    // The items settle as the counts come in: the strip's last word is what counts.
    app.wait(GONE / 3).unwrap();
    let b = node.calls("blocks").pop().unwrap();
    let line = b["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["key"] == "performance:line")
        .unwrap()
        .clone();
    assert_eq!(
        (line["y"].as_f64(), line["h"].as_f64()),
        (Some(800.0 - 22.0 + 1.0), Some(21.0)),
        "{line}"
    );
    let keys = rect(&app, "text:keys");
    assert!(
        line["x"].as_f64().unwrap() > (keys.x + keys.w) as f64,
        "the view covers the status items: {line}, keys at {keys:?}"
    );
    assert_eq!(
        line["x"].as_f64().unwrap() + line["w"].as_f64().unwrap(),
        1280.0,
        "{line}"
    );
    // No second row: the body is the window less the bar and the one strip.
    assert_eq!(b["body"]["h"], 800 - 32 - 22);
    let status = rect(&app, "text:1/1 machine");
    assert!(
        status.y >= 778.0 && status.y + status.h <= 800.0,
        "the status items are not in the strip: {status:?}"
    );
}

#[test]
fn next_and_previous_session_go_round_the_tabs() {
    let node = Node::new();
    two(&node, "running");
    let mut app = start(&node);
    // The pane's header: its session's name, then its directory.
    app.wait_for("label:Pane claude · alpha").unwrap();
    app.wait_for("text:C:/p/alpha").unwrap();
    app.press(&bar_icon(&app, NEXT)).unwrap();
    app.wait_for("label:Pane claude · beta").unwrap();
    app.wait_for("text:C:/p/beta").unwrap();
    // Past the last, round to the first.
    app.press(&bar_icon(&app, NEXT)).unwrap();
    app.wait_for("label:Pane claude · alpha").unwrap();
    app.press(&bar_icon(&app, PREVIOUS)).unwrap();
    app.wait_for("label:Pane claude · beta").unwrap();
}

#[test]
fn a_tab_pressed_is_shown() {
    let node = Node::new();
    two(&node, "running");
    let mut app = start(&node);
    app.wait_for("label:Pane claude · alpha").unwrap();
    // The strip's tab (IDE mode, the default).
    app.press("label:Tab claude · beta").unwrap();
    app.wait_for("label:Pane claude · beta").unwrap();
    app.wait_for_gone("label:Pane claude · alpha", GONE)
        .unwrap();
}

#[test]
fn closing_a_working_sessions_pane_asks_nothing_and_stops_nothing() {
    let node = Node::new();
    sessions(&node, &["claude · alpha"]);
    node.terminals(json!([agent(
        "t-01",
        "claude · alpha",
        "C:/p/alpha",
        "working"
    )]));
    let mut app = start(&node);
    app.wait_for("label:Close pane").unwrap();
    // A pane's close closes the view: the agent works on (Stop is the session's own act).
    app.press("label:Close pane").unwrap();
    app.wait_for_gone("label:Pane claude · alpha", GONE)
        .unwrap();
    assert!(
        app.screen().id("text:Stop claude · alpha?").is_err(),
        "it asked"
    );
    node.never(&mut app, "request:terminal.close", |_| true);
}

#[test]
fn the_bell_lists_who_needs_you_and_a_press_goes_there() {
    let node = Node::new();
    two(&node, "needs-you");
    let mut app = start(&node);
    // The shell opens on the session that waits; the person goes to the other one.
    app.wait_for("label:Pane claude · beta").unwrap();
    app.press(&bar_icon(&app, NEXT)).unwrap();
    app.wait_for("label:Pane claude · alpha").unwrap();

    app.press(&bar_icon(&app, BELL)).unwrap();
    app.wait_for("text:NEEDS YOU").unwrap();
    app.wait_for("text:/A permission, a question or a reply that failed · beta/")
        .unwrap();
    app.press("text:/A permission, a question or a reply that failed · beta/")
        .unwrap();
    app.wait_for_gone("text:NEEDS YOU", GONE).unwrap();
    app.wait_for("label:Pane claude · beta").unwrap();
}

#[test]
fn the_bars_count_what_runs_and_what_waits() {
    let node = Node::new();
    sessions(
        &node,
        &["claude · alpha", "claude · beta", "claude · gamma"],
    );
    node.terminals(json!([
        agent("t-01", "claude · alpha", "C:/p/alpha", "running"),
        agent("t-02", "claude · beta", "C:/p/beta", "needs-you"),
        agent("t-03", "claude · gamma", "C:/p/gamma", "exited"),
    ]));
    let mut app = start(&node);
    // The status bar: running (not counting the one that waits), waiting, the folders and sessions, the machines.
    app.wait_for("text:1 running").unwrap();
    app.wait_for("text:1 needs you").unwrap();
    app.wait_for("text:1 folder · 3 sessions").unwrap();
    app.wait_for("text:1/1 machine").unwrap();
    // The top bar (Agent mode): the sessions, and the agent that waits. Three tabs squeeze the bar: the mode
    // switch is its icons, named by their labels.
    app.press("label:Agent mode").unwrap();
    app.wait_for("text:/^3 sessions/").unwrap();
    app.wait_for("text:/1 need you/").unwrap();
}

#[test]
fn the_top_bar_has_no_commands_box_and_the_leader_colon_opens_the_palette() {
    let node = Node::new();
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    let mut app = start(&node);
    ready(&mut app);
    app.wait_for_gone("text:Commands", GONE).unwrap();
    commands(&mut app);
    app.wait_for("text:Type a command").unwrap();
}
