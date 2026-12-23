//! `[notifications] sound`, `cue` and `volume` (Settings › Notifications: Sound, Play, Volume; a notification with
//! Orrery's cue plays it) and `[log] trace` (Settings › About: Trace events). Sound goes to Headless's fake speaker,
//! never a device: the shell's `Sound` is the seam.

mod common;

use std::time::Duration;

use common::*;
use serde_json::{Value, json};

fn about_with(notifications: Value, trace: bool) -> Value {
    let mut a = about();
    a["notifications"] = notifications;
    a["log"] = json!({ "trace": trace });
    a
}

fn opened(node: &Node, section: &str, shows: &str) -> nsh_testing::Headless {
    node.terminals(json!([agent(
        "t-01",
        "claude · shop",
        "C:/p/shop",
        "running"
    )]));
    let mut app = start(node);
    app.wait_for("text:Commands").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    if app.shows("Create") {
        app.press_key("escape").unwrap();
        app.wait_for_gone("text:Create", GONE).unwrap();
    }
    app.press(&bar_icon(&app, SETTINGS)).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
    app.press(&format!("text:/^{section}$/")).unwrap();
    app.wait_for(shows).unwrap();
    app
}

fn setting(node: &Node, app: &mut nsh_testing::Headless, key: Value, value: &str) {
    node.wait_call(app, "setting", |d| d["key"] == key && d["value"] == value);
}

/// The fake speaker's `play` calls, waited for when `want` is more than none.
fn plays(app: &mut nsh_testing::Headless, want: usize) -> Vec<nsh_testing::AudioCall> {
    for _ in 0..60 {
        let p: Vec<_> = app
            .audio_calls()
            .into_iter()
            .filter(|c| c.command == "play")
            .collect();
        if p.len() >= want {
            return p;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("no play: {:?}", app.audio_calls());
}

#[test]
fn sound_picks_a_cue_play_plays_it_at_its_volume_and_none_turns_sound_off() {
    let node = Node::new();
    node.answer("about", about_with(json!({ "needs-you": true, "done": true, "when": "unfocused", "sound": true, "cue": "chime", "volume": 40 }), false));
    let mut app = opened(&node, "Notifications", "text:[notifications] sound, cue");
    app.wait_for("text:[notifications] volume").unwrap();
    app.press("text:/^Play$/").unwrap();
    let p = plays(&mut app, 1);
    assert!(
        (p[0].volume.unwrap() - 0.16).abs() < 1e-4,
        "40 squared: {p:?}"
    );
    assert!(
        app.audio_calls().iter().any(|c| c.command == "load"),
        "the cue's WAV loaded"
    );
    app.press("label:Volume").unwrap();
    app.press("text:/^50$/").unwrap();
    setting(&node, &mut app, json!(["notifications", "volume"]), "50");
    app.press("label:Sound").unwrap();
    app.press("text:/^Pop$/").unwrap();
    setting(&node, &mut app, json!(["notifications", "cue"]), "pop");
    app.press("label:Sound").unwrap();
    app.press("text:/^None$/").unwrap();
    setting(&node, &mut app, json!(["notifications", "sound"]), "false");
}

#[test]
fn none_and_system_show_no_play_or_volume_and_a_cue_turns_sound_on_again() {
    let node = Node::new();
    node.answer("about", about_with(json!({ "needs-you": true, "done": true, "when": "unfocused", "sound": false, "cue": "system", "volume": 70 }), false));
    let mut app = opened(&node, "Notifications", "text:[notifications] sound, cue");
    assert!(
        app.wait_for_gone("text:[notifications] volume", GONE)
            .is_ok(),
        "None: no Volume"
    );
    assert!(!app.shows("Play"));
    app.press("label:Sound").unwrap();
    app.press("text:/^Ping$/").unwrap();
    setting(&node, &mut app, json!(["notifications", "cue"]), "ping");
    setting(&node, &mut app, json!(["notifications", "sound"]), "true");
}

#[test]
fn a_notification_with_a_cue_plays_it_and_one_without_plays_nothing() {
    let node = Node::new();
    let mut app = opened(&node, "Notifications", "text:[notifications] sound, cue");
    node.channel.send("notify.show", json!({ "id": "agent:t-01", "title": "shop is done", "body": "C:/p/shop", "silent": false })).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(
        app.audio_calls().is_empty(),
        "system: the toast's own sound only"
    );
    node.channel
        .send("notify.show", json!({ "id": "agent:t-01", "title": "shop needs you", "body": "C:/p/shop", "silent": true, "cue": "submarine", "volume": 100 }))
        .unwrap();
    assert_eq!(plays(&mut app, 1)[0].volume, Some(1.0));
}

#[test]
fn trace_events_writes_its_key_and_shows_what_is_in_force() {
    let node = Node::new();
    let mut app = opened(&node, "About", "text:[log] trace");
    app.press("text:/^Off$/").unwrap();
    setting(&node, &mut app, json!(["log", "trace"]), "true");

    let node = Node::new();
    node.answer(
        "about",
        about_with(
            json!({ "needs-you": true, "done": true, "when": "unfocused" }),
            true,
        ),
    );
    let mut app = opened(&node, "About", "text:[log] trace");
    app.press("text:/^On$/").unwrap();
    setting(&node, &mut app, json!(["log", "trace"]), "false");
}

/// Copy on select is on unless the file says no; its switch writes `[terminal] copy-on-select`.
#[test]
fn copy_on_select_writes_its_key() {
    let node = Node::new();
    let mut app = opened(&node, "Terminals", "text:[terminal] copy-on-select");
    app.press("text:/^On$/").unwrap();
    setting(
        &node,
        &mut app,
        json!(["terminal", "copy-on-select"]),
        "false",
    );
}

/// Send error reports (decision 0182): on unless the file says no; the switch writes `[feedback] errors`.
#[test]
fn send_error_reports_is_on_and_the_switch_writes_its_key() {
    let node = Node::new();
    let mut app = opened(&node, "About", "text:[feedback] errors");
    app.press("text:Sending").unwrap();
    setting(&node, &mut app, json!(["feedback", "errors"]), "false");
}
