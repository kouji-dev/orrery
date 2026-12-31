//! `[layout] motion` (and, unset, the computer's reduce-motion setting): off, the rail lands at its new width at
//! once, with no slide drawn over the centre; on, it slides whatever the computer says.

use crate::common;

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use common::*;
use nsh_testing::Headless;
use serde_json::json;

const OPEN: &str = "label:Open the sidebar";

/// One session, the icons-only rail, `[layout] motion` as given (`None`: unset).
fn icons(node: &Node, motion: Option<&str>) -> Headless {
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
    a["layout"]["rail"] = json!("icons");
    if let Some(m) = motion {
        a["layout"]["motion"] = json!(m);
    }
    node.answer("about", a);
    let mut app = start_desktop(node);
    app.wait_for("label:Pane claude · alpha").unwrap();
    app.wait(GONE / 2).unwrap();
    app
}

/// Presses `OPEN` and answers how many frames the shell drew for it (a slide draws one every 16 ms or so).
fn frames_to_open(app: &mut Headless) -> usize {
    let frames = Arc::new(AtomicUsize::new(0));
    let seen = frames.clone();
    app.observe(move |_, _| {
        seen.fetch_add(1, Ordering::SeqCst);
    });
    app.press(OPEN).unwrap();
    frames.load(Ordering::SeqCst)
}

/// The full rail, laid out at its width, with no motion running (its rows are drawn only at rest).
fn at_rest_full(app: &Headless) -> bool {
    app.screen().id("text:FOLDERS").is_ok() && rect(app, "id:rail").w == 256.0
}

#[test]
fn motion_off_opens_the_rail_at_its_width_at_once() {
    let node = Node::new();
    let mut app = icons(&node, Some("off"));
    let frames = frames_to_open(&mut app);
    assert!(at_rest_full(&app));
    assert!(
        frames <= 3,
        "the rail moved with motion off: {frames} frames"
    );
}

#[test]
fn unset_follows_the_computers_reduce_motion() {
    let node = Node::new();
    let mut app = icons(&node, None);
    app.set_environment("reduce motion", |e| e.reduce_motion = true)
        .unwrap();
    let frames = frames_to_open(&mut app);
    assert!(at_rest_full(&app));
    assert!(
        frames <= 3,
        "the rail moved while the computer asks for less motion: {frames} frames"
    );
}

#[test]
fn motion_on_slides_even_when_the_computer_reduces_it() {
    let node = Node::new();
    let mut app = icons(&node, Some("on"));
    app.set_environment("reduce motion", |e| e.reduce_motion = true)
        .unwrap();
    let frames = frames_to_open(&mut app);
    assert!(at_rest_full(&app));
    assert!(
        frames >= 6,
        "the rail did not slide with motion on: {frames} frames"
    );
}

#[test]
fn settings_appearance_writes_layout_motion_and_applies_it() {
    let node = Node::new();
    let mut app = icons(&node, None);
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.press("text:Appearance").unwrap();
    app.wait_for("text:[layout] motion").unwrap();
    app.press("text:Off").unwrap();
    node.wait_call(&mut app, "setting", |d| {
        d["key"] == json!(["layout", "motion"]) && d["value"] == "off"
    });
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:[layout] motion", GONE).unwrap();
    let frames = frames_to_open(&mut app);
    assert!(at_rest_full(&app));
    assert!(
        frames <= 3,
        "the rail moved after Off was chosen: {frames} frames"
    );
}
