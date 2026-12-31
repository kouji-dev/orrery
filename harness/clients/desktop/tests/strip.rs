//! The bottom strip (decision 0165: one line of 22): the status items on the left, Performance's footer view at the
//! right end, and its details as a dialog, asserted through the blocks the shell posts (`orrery.blocks`).

use crate::common;

use common::*;
use nsh_core::{Points, Size};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::{Value, json};

const LONG: &str = "C:/p/a-folder-with-a-very-long-name-that-cannot-fit/and-deeper-still/the-shop";

/// One session running in `cwd`, and Performance installed: its line in the footer, its processes as a popup.
fn node(cwd: &str) -> Node {
    let node = Node::new();
    let dir = cwd.to_owned();
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": [{ "name": "claude · shop", "run": "claude", "dir": dir.clone() }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.terminals(json!([agent("t-01", "claude · shop", cwd, "running")]));
    node.answer(
        "views",
        json!([
            view("performance:line", "Performance", "footer"),
            view("performance:processes", "Processes", "popup")
        ]),
    );
    node
}

fn start_at(node: &Node, w: f32, h: f32) -> Headless {
    let mut config = EngineConfig::new(orrery_desktop::shell());
    config.host = node.channel.clone();
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(w), Points(h));
    Headless::start(config).expect("the desktop shell starts")
}

/// The last `blocks` posted, once the line's block is in it and the status items have settled.
fn settled(node: &Node, app: &mut Headless) -> Value {
    node.wait_call(app, "blocks", |b| {
        b["blocks"]
            .as_array()
            .is_some_and(|l| l.iter().any(|x| x["key"] == "performance:line"))
    });
    app.wait(GONE / 3).unwrap();
    node.calls("blocks").pop().unwrap()
}

fn block(b: &Value, key: &str) -> Value {
    b["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["key"] == key)
        .cloned()
        .unwrap_or_else(|| panic!("no block {key} in {b}"))
}

fn num(v: &Value, k: &str) -> f32 {
    v[k].as_f64().unwrap() as f32
}

#[test]
fn performance_is_one_line_at_the_strips_right_end() {
    let node = node("C:/p/shop");
    let mut app = start_at(&node, 1280.0, 800.0);
    app.wait_for("text:1/1 machine").unwrap();
    let b = settled(&node, &mut app);
    let line = block(&b, "performance:line");
    // One line: the strip's 22 under its 1-point rule; to the window's right edge, so details ends the strip.
    assert_eq!(
        (num(&line, "y"), num(&line, "h")),
        (800.0 - 21.0, 21.0),
        "{line}"
    );
    assert_eq!(num(&line, "x") + num(&line, "w"), 1280.0, "{line}");
    assert_eq!(b["footers"], json!(["performance:line"]));
    assert_eq!(b["body"]["h"], 800 - 32 - 22, "no second row");
    // Right of every status item, overlapping none.
    let keys = rect(&app, "text:keys");
    assert!(
        num(&line, "x") >= keys.x + keys.w,
        "the view covers the status items: {line}, keys at {keys:?}"
    );
    for item in ["text:1/1 machine", "text:keys"] {
        let r = rect(&app, item);
        assert!(
            r.y >= 800.0 - 22.0 && r.y + r.h <= 800.0,
            "{item} is not in the strip: {r:?}"
        );
    }
}

#[test]
fn at_1024_wide_the_status_items_are_cut_not_overlapped() {
    let node = node(LONG);
    let mut app = start_at(&node, 1024.0, 768.0);
    app.wait_for("text:1/1 machine").unwrap();
    let b = settled(&node, &mut app);
    let line = block(&b, "performance:line");
    let x = num(&line, "x");
    // The items keep to their share (55% of the width, then the 14-point gap); the view takes the rest.
    assert!(x <= (1024.0f32 * 0.55).floor() + 14.0, "{line}");
    assert_eq!(x + num(&line, "w"), 1024.0, "{line}");
    let machines = rect(&app, "text:1/1 machine");
    assert!(
        machines.x + machines.w <= x,
        "the machines under the view: {machines:?}, {line}"
    );
    // What does not fit is cut (the long directory); the keys hint stays, inside the items' room, never under the view.
    let shown = app.screen().texts();
    let keys = rect(&app, "text:keys");
    assert!(
        keys.x + keys.w <= x,
        "keys under the view: {keys:?}, {line}"
    );
    // Only the pane's header says the long directory, cut in the middle (UX C21): its start and its distinctive end.
    let said: Vec<_> = shown
        .iter()
        .filter(|t| t.starts_with("C:/p/a-folder") && t.ends_with("/and-deeper-still/the-shop"))
        .collect();
    assert_eq!(
        said.len(),
        1,
        "only the pane's header says the long directory: {shown:?}"
    );
    assert!(
        said[0].contains('…') && said[0].len() < LONG.len(),
        "cut in the middle: {}",
        said[0]
    );
}

#[test]
fn details_opens_a_centred_dialog_not_a_sheet() {
    let node = node("C:/p/shop");
    let mut app = start_at(&node, 1280.0, 800.0);
    settled(&node, &mut app);
    // The line's `details` asks to open its popup, as the view does (`orrery_view::open_tab("processes")`).
    node.channel
        .send("view.ask", json!({ "id": "", "ext": "performance", "key": "performance:line", "ask": { "op": "openTab", "surface": "processes", "props": {} } }))
        .unwrap();
    let b = node.wait_call(&mut app, "blocks", |b| !b["popup"].is_null());
    // 720 by 480, centred; the view under the frame's 40-point title row, inside its 1-point border.
    // The view's bottom corners are the frame's.
    assert_eq!(
        b["popup"],
        json!({ "key": "performance:processes", "x": 280, "y": 160, "w": 720, "h": 480, "round": [15, 15, 15, 15] })
    );
    assert_eq!(
        block(&b, "performance:processes"),
        json!({ "key": "performance:processes", "x": 281, "y": 200, "w": 718, "h": 439, "round": [0, 0, 14, 14] })
    );
    app.wait_for("text:Processes").unwrap();
}

#[test]
fn a_small_window_caps_the_dialog() {
    let node = node("C:/p/shop");
    let mut app = start_at(&node, 700.0, 420.0);
    settled(&node, &mut app);
    node.channel
        .send("view.ask", json!({ "id": "", "ext": "performance", "key": "performance:line", "ask": { "op": "openTab", "surface": "processes", "props": {} } }))
        .unwrap();
    let b = node.wait_call(&mut app, "blocks", |b| !b["popup"].is_null());
    // 24 in from each side, 32 from top and foot.
    assert_eq!(
        b["popup"],
        json!({ "key": "performance:processes", "x": 24, "y": 32, "w": 652, "h": 356, "round": [15, 15, 15, 15] })
    );
}

// ── The session strip (decision 0179, 28 under the 32-point top bar), crowded: tabs shrink to their minimum, then only those that fit are drawn and the
// overflow button lists them all; never a tab under the bar's buttons.

/// Twelve shell sessions in `home`, each in its own saved tab, the last shown.
fn twelve(w: f32) -> (Node, Headless) {
    let node = Node::new();
    let names: Vec<String> = (1..=12).map(|i| format!("s{i:02}")).collect();
    let list: Vec<Value> = names.iter().map(|n| json!({ "name": n })).collect();
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": list.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    let saved: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(i, n)| json!({ "panes": [n], "shown": i == 11 }))
        .collect();
    node.channel.handle("orrery.tabs", move |call| {
        call.resolve(json!({ "tabs": saved.clone(), "dropped": [] }))
    });
    node.channel.handle("orrery.tabsSave", |call| {
        let list = call.data()["tabs"].clone();
        call.resolve(json!({ "tabs": list, "dropped": [] }))
    });
    let mut config = EngineConfig::new(orrery_desktop::shell());
    config.host = node.channel.clone();
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(w), Points(800.0));
    config.environment.os = nsh_core::platform::Os::Windows;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    let mut app = Headless::start(config).expect("the desktop shell starts");
    app.wait_for("label:Tab s12").unwrap();
    app.wait(GONE / 3).unwrap();
    (node, app)
}

/// Every tab drawn in the strip, by name.
fn drawn(app: &Headless) -> Vec<(String, Rect)> {
    (1..=12)
        .map(|i| format!("s{i:02}"))
        .filter(|n| app.screen().id(&format!("label:Tab {n}")).is_ok())
        .map(|n| (n.clone(), rect(app, &format!("label:Tab {n}"))))
        .collect()
}

fn crowded_strip(w: f32) {
    let (_node, mut app) = twelve(w);
    let strip = rect(&app, "id:tabstrip");
    let tabs = drawn(&app);
    assert!(
        !tabs.is_empty() && tabs.len() < 12,
        "at {w}: {} tabs drawn",
        tabs.len()
    );
    for (n, r) in &tabs {
        assert!(
            r.x >= strip.x && r.x + r.w <= strip.x + strip.w,
            "at {w}: tab {n} {r:?} beyond the strip {strip:?}"
        );
        assert!(
            r.w >= 96.0 - 0.5 || tabs.len() == 1,
            "at {w}: tab {n} under its minimum: {r:?}"
        );
    }
    let more = rect(&app, "label:/^Every tab/");
    assert!(
        more.x + more.w <= strip.x + strip.w,
        "at {w}: the overflow button beyond the strip: {more:?}"
    );
    assert!(
        tabs.iter().any(|(n, _)| n == "s12"),
        "at {w}: the shown tab is not in view: {tabs:?}"
    );
    // The menu lists every tab, the shown one checked; a press shows that tab, scrolled into view.
    app.press("label:/^Every tab/").unwrap();
    app.wait_for("id:menu >> label:s01").unwrap();
    for i in 1..=12 {
        app.screen()
            .id(&format!("id:menu >> label:s{i:02}"))
            .unwrap_or_else(|e| panic!("at {w}: s{i:02} not listed: {e}"));
    }
    assert_eq!(
        app.screen()
            .accessibility_state("id:menu >> label:s12")
            .unwrap()
            .checked,
        Some(nsh_core::Checked::True)
    );
    app.press("id:menu >> label:s01").unwrap();
    app.wait_for("label:Pane s01").unwrap();
    app.wait(GONE / 3).unwrap();
    let r = rect(&app, "label:Tab s01");
    assert!(
        r.x >= strip.x && r.x + r.w <= strip.x + strip.w,
        "at {w}: s01 shown but not in view: {r:?}"
    );
}

#[test]
fn twelve_tabs_at_1296_stay_inside_the_strip() {
    crowded_strip(1296.0);
}

#[test]
fn twelve_tabs_at_900_stay_inside_the_strip() {
    crowded_strip(900.0);
}

#[test]
fn the_wheel_over_a_crowded_strip_moves_it() {
    let (_node, mut app) = twelve(1296.0);
    assert!(
        app.screen().id("label:Tab s01").is_err(),
        "s01 is in view before the wheel"
    );
    let strip = rect(&app, "id:tabstrip");
    // Up the wheel: toward the first tab; never past it.
    app.wheel(
        "id:tabstrip",
        nsh_core::geometry::point(Points(0.0), Points(-2000.0)),
    )
    .unwrap();
    app.wait_for("label:Tab s01").unwrap();
    let r = rect(&app, "label:Tab s01");
    assert!(
        r.x >= strip.x && r.x + r.w <= strip.x + strip.w,
        "{r:?} beyond {strip:?}"
    );
}

/// The session strip is 28 high right under the 32-point top bar, in the centre column, and the folders' strip is in the bar.
#[test]
fn the_session_strip_is_28_high_under_the_top_bar_and_the_folders_are_in_the_bar() {
    let (_node, app) = twelve(1296.0);
    let (strip, folders) = (rect(&app, "id:tabstrip"), rect(&app, "id:folderstrip"));
    assert_eq!((strip.y, strip.h), (32.0, 28.0), "{strip:?}");
    assert!(
        strip.x >= 48.0,
        "the strip is in the centre column, right of the rail: {strip:?}"
    );
    assert!(
        folders.y >= 0.0 && folders.y + folders.h <= 32.0,
        "the folders' tabs are not in the top bar: {folders:?}"
    );
    // Its panes start 28 lower: the card is 4 under the strip, its header the 28 inside the border.
    let pane = rect(&app, "label:Pane s12");
    assert!(pane.y >= 65.0 && pane.y + pane.h <= 93.0, "{pane:?}");
}
