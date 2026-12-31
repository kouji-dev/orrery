//! The compact rail's logo: always shown over the icons-only rail, the button that opens the rail in its place under
//! the pointer; the rail opens and closes in a motion drawn over the centre, which is resized once per toggle.

use crate::common;

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};

const OPEN: &str = "label:Open the sidebar";
const LOGO: &str = "label:Orrery >> nth=0";

/// One session running, the rail as `[layout] rail` says (`icons` or `full`).
fn with_rail(node: &Node, rail: &str) -> Headless {
    let list = vec![json!({ "name": "claude · alpha", "run": "claude", "folder": "home" })];
    node.channel.handle("orrery.sessions", move |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true }], "sessions": list.clone(), "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.terminals(json!([agent(
        "t-01",
        "claude · alpha",
        "C:/p/alpha",
        "running"
    )]));
    let mut a = about();
    a["layout"]["rail"] = json!(rail);
    node.answer("about", a);
    let mut app = start_desktop(node);
    app.wait_for("label:Pane claude · alpha").unwrap();
    node.wait_call(&mut app, "request:terminal.resize", |r| {
        r["terminal"] == "t-01"
    });
    // Settled: the start's sizes are all out.
    app.wait(GONE / 2).unwrap();
    app
}

fn resizes(node: &Node) -> Vec<Value> {
    node.calls("request:terminal.resize")
        .into_iter()
        .filter(|r| r["terminal"] == "t-01")
        .collect()
}
fn rail_saved(node: &Node) -> usize {
    node.calls("setting")
        .iter()
        .filter(|d| d["key"] == json!(["layout", "rail"]))
        .count()
}
fn opacity(app: &Headless, selector: &str) -> f32 {
    app.screen()
        .view_style(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("no {selector}"))
        .effective_opacity
}

#[test]
fn icons_only_shows_the_logo_and_the_toggle_in_its_place_under_the_pointer() {
    let node = Node::new();
    let mut app = with_rail(&node, "icons");
    // The logo, alone in the brand block over the 48-point rail; no wordmark.
    let logo = rect(&app, LOGO);
    assert!(
        logo.x >= 0.0 && logo.x + logo.w <= 48.0 && logo.y + logo.h <= 32.0,
        "{logo:?}"
    );
    assert!(
        app.screen().id("text:rrery").is_err(),
        "the wordmark is drawn over the icons"
    );
    assert!(opacity(&app, LOGO) > 0.99);
    // The toggle is the same box: a press target of 24 square.
    let button = rect(&app, OPEN);
    assert_eq!(
        (button.x, button.y, button.w, button.h),
        (logo.x, logo.y, logo.w, logo.h)
    );
    assert!(button.w >= 24.0 && button.h >= 24.0);
    // Under the pointer the logo fades out (the toggle's icon in), nothing moves.
    app.hover(OPEN).unwrap();
    app.wait(GONE / 4).unwrap();
    assert!(
        opacity(&app, LOGO) < 0.01,
        "the logo still shows under the pointer"
    );
    let after = rect(&app, OPEN);
    assert_eq!((after.x, after.w), (button.x, button.w));
}

#[test]
fn a_press_opens_the_rail_the_logo_stays_put_and_the_terminal_is_resized_once() {
    let node = Node::new();
    let mut app = with_rail(&node, "icons");
    let logo = rect(&app, LOGO);
    let pane = rect(&app, "label:Pane claude · alpha").x;
    let before = resizes(&node).len();
    app.press(OPEN).unwrap();
    app.wait(GONE / 2).unwrap();
    // The full rail: its rows, the wordmark back, the logo where it was.
    app.wait_for("text:FOLDERS").unwrap();
    app.wait_for("id:rail >> text:home").unwrap();
    app.wait_for("text:rrery").unwrap();
    assert_eq!(
        rect(&app, LOGO).x,
        logo.x,
        "the logo moved as the rail opened"
    );
    assert_eq!(
        rect(&app, "label:Pane claude · alpha").x - pane,
        256.0 - 48.0
    );
    // One size for the terminal per toggle, never one per frame; the form written once.
    assert_eq!(resizes(&node).len() - before, 1, "{:?}", resizes(&node));
    assert_eq!(rail_saved(&node), 1);
    // Compacted again (the bar's button): the same, the other way.
    app.press(&bar_icon(&app, SIDEBAR)).unwrap();
    app.wait(GONE / 2).unwrap();
    app.wait_for(OPEN).unwrap();
    assert_eq!(rect(&app, LOGO).x, logo.x);
    assert_eq!(rect(&app, "label:Pane claude · alpha").x, pane);
    assert_eq!(resizes(&node).len() - before, 2, "{:?}", resizes(&node));
    assert_eq!(rail_saved(&node), 2);
}

#[test]
fn ctrl_b_runs_the_same_motion_with_one_resize_each_way() {
    let node = Node::new();
    let mut app = with_rail(&node, "full");
    node.wait_call(&mut app, "about", |_| true);
    let logo = rect(&app, LOGO);
    let before = resizes(&node).len();
    app.send_host_event("chord", json!({ "chord": "ctrl+b" }))
        .unwrap();
    app.wait(GONE / 2).unwrap();
    app.wait_for(OPEN).unwrap();
    assert_eq!(rect(&app, LOGO).x, logo.x);
    assert_eq!(resizes(&node).len() - before, 1, "{:?}", resizes(&node));
    app.send_host_event("chord", json!({ "chord": "ctrl+b" }))
        .unwrap();
    app.wait(GONE / 2).unwrap();
    app.wait_for("text:FOLDERS").unwrap();
    assert_eq!(resizes(&node).len() - before, 2, "{:?}", resizes(&node));
    assert_eq!(rail_saved(&node), 2);
}
