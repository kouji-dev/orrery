//! `config-ade.toml` that does not read (decision 0200), in the whole shell: the tabs of the setup before are shown and
//! never go over the file, and once it reads its own tabs win, with nothing that runs stopped or attached again.

use crate::common;

use common::*;
use nsh_testing::Headless;
use serde_json::{Value, json};
use std::time::Duration;

/// Sessions `a` and `b` run; `[[tabs]]` in force is `saved`, and the file is in trouble when `bad`.
fn open(saved: Value, bad: bool) -> (Node, Headless) {
    let node = Node::new();
    let (folders, sessions) =
        homed(json!([{ "name": "a", "run": "claude" }, { "name": "b", "run": "claude" }]));
    node.answer("sessions", json!({ "folders": folders, "sessions": sessions, "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }));
    node.on("tabsSave", |d| {
        Ok(json!({ "tabs": d["tabs"], "dropped": [] }))
    });
    node.answer("tabs", json!({ "tabs": saved, "dropped": [] }));
    node.terminals(json!([
        agent("t-01", "a", "C:/p/a", "running"),
        agent("t-02", "b", "C:/p/b", "running")
    ]));
    if bad {
        node.answer("configState", trouble());
    }
    let mut app = start(&node);
    app.wait_for("label:Pane a").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    (node, app)
}

fn trouble() -> Value {
    json!({ "problem": "line 41: expected `=`", "file": "C:/Users/me/.orrery/config-ade.toml", "yours": true, "kept": 1_798_000_000, "unknown": [] })
}

/// Both sessions in one group, as the file has them once it reads.
fn both() -> Value {
    json!({ "tabs": [{ "split": "row", "panes": ["a", "b"], "shown": true }], "dropped": [] })
}

#[test]
fn the_tabs_before_never_go_over_a_file_in_trouble_and_the_press_brings_the_files_own() {
    let (node, mut app) = open(
        json!([{ "panes": ["a"], "shown": true }, { "panes": ["b"] }]),
        true,
    );
    app.wait_for(
        "text:/config-ade.toml is not read: line 41: expected `=`. Showing your setup from/",
    )
    .unwrap();
    app.wait_for("label:Open the file").unwrap();
    // A change to the open tabs while it lasts: shown, and not saved.
    app.press("text:b").unwrap();
    app.wait_for("label:Pane b").unwrap();
    app.wait_for_gone("label:Pane a", GONE).unwrap();
    node.never(&mut app, "tabsSave", |_| true);

    node.answer("tabs", both());
    node.on("configState", |_| Ok(json!({ "unknown": [] })));
    app.press("label:Use that setup").unwrap();
    node.wait_call(&mut app, "configPutBack", |_| true);
    app.wait_for("label:Pane a").unwrap();
    app.wait_for("label:Pane b").unwrap();
    app.wait_for_gone("text:/config-ade.toml is not read/", GONE)
        .unwrap();
    // What is saved after, if anything, is the file's.
    node.never(&mut app, "tabsSave", |d| {
        d["tabs"][0]["panes"] != json!(["a", "b"])
    });
    for t in ["request:terminal.close", "request:terminal.open"] {
        node.never(&mut app, t, |_| true);
    }
}

#[test]
fn a_file_broken_and_fixed_by_hand_while_open_keeps_its_own_tabs() {
    let (node, mut app) = open(
        json!([{ "panes": ["a"], "shown": true }, { "panes": ["b"] }]),
        false,
    );
    let before = node.calls("tabsSave").len();
    node.channel.send("config.changed", trouble()).unwrap();
    app.wait_for("label:Use that setup").unwrap();
    node.answer("tabs", both());
    node.channel
        .send("config.changed", json!({ "unknown": [] }))
        .unwrap();
    app.wait_for("label:Pane b").unwrap();
    app.wait(Duration::from_millis(600)).unwrap();
    for d in &node.calls("tabsSave")[before..] {
        assert_eq!(d["tabs"][0]["panes"], json!(["a", "b"]), "{d}");
    }
}

#[test]
fn a_workspaces_bad_file_holds_the_tabs_too() {
    let (node, mut app) = open(
        json!([{ "panes": ["a"], "shown": true }, { "panes": ["b"] }]),
        false,
    );
    let mut theirs = trouble();
    theirs["yours"] = json!(false);
    node.channel.send("config.changed", theirs).unwrap();
    app.wait_for("text:/Your own setup applies, and open tabs are not saved/")
        .unwrap();
    let before = node.calls("tabsSave").len();
    app.press("text:b").unwrap();
    app.wait_for("label:Pane b").unwrap();
    app.wait(Duration::from_millis(600)).unwrap();
    assert_eq!(node.calls("tabsSave").len(), before);
}

#[test]
fn ignored_lines_are_one_notice_and_the_tabs_are_saved_as_ever() {
    let (node, mut app) = open(
        json!([{ "panes": ["a"], "shown": true }, { "panes": ["b"] }]),
        false,
    );
    node.channel
        .send(
            "config.changed",
            json!({ "unknown": ["layout.rihgt", "tabs.0.new"] }),
        )
        .unwrap();
    app.wait_for(
        "text:Orrery ignores 2 lines of config-ade.toml: layout.rihgt, tabs.0.new. The rest applies.",
    )
    .unwrap();
    app.press("text:b").unwrap();
    node.wait_call(&mut app, "tabsSave", |d| d["tabs"][1]["shown"] == true);
}
