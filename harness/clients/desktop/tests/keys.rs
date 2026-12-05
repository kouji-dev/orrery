//! The desktop's chords: a preset's (`[keys] preset = "vscode"`), one of `[keys.bind]`, and the leader then `f`.

mod common;

use common::*;
use serde_json::{Value, json};
use std::time::Duration;

const GOTO: &str = "text:Go to an agent, a view, a command, a file or a project";

/// One agent open, `[keys]` as given; the chords bound once `orrery.about` was read.
fn with_keys(keys: Value) -> nsh_testing::Headless {
    let node = Node::new();
    node.terminals(json!([agent("t-01", "claude · shop", "C:/p/shop", "running")]));
    let mut about = about();
    about["keys"] = keys;
    node.answer("about", about);
    let mut app = start(&node);
    app.wait_for("text:Spawn").unwrap();
    node.wait_call(&mut app, "about", |_| true);
    app.wait(Duration::from_millis(200)).unwrap();
    app
}

#[test]
fn vscodes_ctrl_p_opens_go_to() {
    let mut app = with_keys(json!({ "preset": "vscode", "bind": {} }));
    // The window catches the chord (an agent's terminal has the keys) and tells the shell which.
    app.send_host_event("chord", json!({ "chord": "ctrl+p" })).unwrap();
    app.wait_for(GOTO).unwrap();
}

#[test]
fn a_bound_chord_runs_its_command() {
    let mut app = with_keys(json!({ "preset": "orrery", "bind": { "settings": "alt+s" } }));
    app.send_host_event("chord", json!({ "chord": "alt+s" })).unwrap();
    app.wait_for("text:[keys] leader").unwrap();
}

#[test]
fn the_leader_then_f_opens_go_to() {
    let mut app = with_keys(json!({ "preset": "orrery", "bind": {} }));
    // The host catches the leader, then the next key.
    app.send_host_event("leader", json!({ "key": null })).unwrap();
    app.wait_for("text:leader…").unwrap();
    app.send_host_event("leader", json!({ "key": "f" })).unwrap();
    app.wait_for(GOTO).unwrap();
    app.wait_for_gone("text:leader…", GONE).unwrap();
}
