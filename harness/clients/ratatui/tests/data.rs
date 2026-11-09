//! Plan 42 W3.2: the `/data` carrier in the TUI (decision 0092 §4–§6, board
//! `H2-Feedback-39-states`). A component binds to the data at its pointer;
//! a `/data` op redraws it, a late snapshot draws at once, the selected tab
//! survives an update, and a refused update keeps the last good data drawn.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client_ratatui::app::App;
use serde_json::{Value, json};

fn frame(seq: u64, mut value: Value) -> Frame {
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

/// A thread holding ci-watch's runs, bound to `/data/ci-watch/runs`.
fn ui() -> Value {
    json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen", "children": ["thread", "input", "footer"] },
            "thread": { "type": "thread", "children": ["ci"] },
            "input": { "type": "input", "placeholder": "Say something", "mode": "prompt" },
            "footer": { "type": "footer" },
            "ci": { "type": "component", "component": "ci-watch.runs", "data": "/data/ci-watch/runs" }
        },
        "components": { "ci-watch.runs": { "catalogId": orrery_proto::a2ui::CATALOG_ID, "components": [
            { "id": "root", "component": "Column", "children": { "componentId": "run", "path": "/runs" } },
            { "id": "run", "component": "Text",
              "text": { "@call": "formatString", "args": { "value": "${name}: ${status}" } } } ] } }
    })
}

fn snapshot(seq: u64, ui: Value, data: Option<Value>) -> Frame {
    let mut snap = json!({ "ui": ui });
    if let Some(d) = data {
        snap["data"] = d;
    }
    frame(seq, json!({ "type": "STATE_SNAPSHOT", "snapshot": snap }))
}

fn delta(seq: u64, ops: Value) -> Frame {
    frame(seq, json!({ "type": "STATE_DELTA", "delta": ops }))
}

fn screen(app: &mut App) -> String {
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 100, 24));
    app.draw(&mut buf);
    orrery_client_ratatui::scrollback::lines_of(&buf).join("\n")
}

fn runs(list: Value) -> Value {
    json!({ "ci-watch": { "runs": { "runs": list } } })
}

#[test]
fn a_data_event_redraws_the_component() {
    let mut app = App::new(100);
    app.apply(&snapshot(
        1,
        ui(),
        Some(runs(json!([{ "name": "build", "status": "running" }]))),
    ));
    app.advance(10_000);
    let before = screen(&mut app);
    assert!(before.contains("build: running"), "{before}");

    app.apply(&delta(
        2,
        json!([
            { "op": "replace", "path": "/data/ci-watch/runs/runs/0/status", "value": "ok" },
            { "op": "add", "path": "/data/ci-watch/runs/runs/-", "value": { "name": "test", "status": "failed" } }
        ]),
    ));
    let after = screen(&mut app);
    assert!(
        after.contains("build: ok") && after.contains("test: failed"),
        "{after}"
    );
    insta::assert_snapshot!("data-event-redraws", after);
}

#[test]
fn a_late_snapshot_with_data_draws_at_once() {
    let mut app = App::new(100);
    // No data yet: the runs are empty, not refused.
    app.apply(&snapshot(1, ui(), None));
    app.advance(10_000);
    let empty = screen(&mut app);
    assert!(!empty.contains("refused"), "{empty}");
    // A later snapshot brings the data whole (a reattach).
    app.apply(&snapshot(
        2,
        ui(),
        Some(runs(json!([{ "name": "lint", "status": "ok" }]))),
    ));
    let s = screen(&mut app);
    assert!(s.contains("lint: ok"), "{s}");
    insta::assert_snapshot!("data-late-snapshot", s);
}

#[test]
fn a_refused_update_keeps_the_last_good_data() {
    let mut app = App::new(100);
    app.apply(&snapshot(
        1,
        ui(),
        Some(runs(json!([{ "name": "build", "status": "ok" }]))),
    ));
    app.advance(10_000);
    // `each` over a number is refused by the binder.
    app.apply(&delta(
        2,
        json!([{ "op": "replace", "path": "/data/ci-watch/runs/runs", "value": 5 }]),
    ));
    app.advance(4_000); // good since 0: 14s old
    let s = screen(&mut app);
    assert!(
        s.contains("build: ok"),
        "the last good data stays drawn: {s}"
    );
    assert!(s.contains("update refused ·"), "{s}");
    assert!(s.contains("Showing data from 14s ago."), "{s}");
    insta::assert_snapshot!("data-refused-update", s);
}

#[test]
fn an_update_keeps_the_selected_tab() {
    let structure = json!({ "catalogId": orrery_proto::a2ui::CATALOG_ID, "components": [
        { "id": "root", "component": "Tabs", "tabs": [
            { "title": "Runs", "child": "runs" }, { "title": "Logs", "child": "logs" }] },
        { "id": "runs", "component": "Text", "text": "runs" },
        { "id": "logs", "component": "Text", "text": { "@path": "/log" } }] });
    let ui = json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen", "children": ["thread", "dock", "input", "footer"], "right": ["ci"] },
            "thread": { "type": "thread" },
            "dock": { "type": "dock" },
            "input": { "type": "input", "placeholder": "Say something", "mode": "prompt" },
            "footer": { "type": "footer" },
            "ci": { "type": "component", "component": "ci-watch.panel", "data": "/data/ci-watch/run" }
        },
        "placed": { "ci": { "id": "run", "placement": "pane.right", "owner": "ext:ci-watch", "title": "CI" } },
        "components": { "ci-watch.panel": structure }
    });
    let mut app = App::new(120);
    app.apply(&snapshot(
        1,
        ui,
        Some(json!({ "ci-watch": { "run": { "log": "line one" } } })),
    ));
    app.advance(10_000);
    screen(&mut app);
    app.key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
    app.key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
    assert!(screen(&mut app).contains("line one"));
    app.apply(&delta(
        2,
        json!([{ "op": "replace", "path": "/data/ci-watch/run/log", "value": "line two" }]),
    ));
    let s = screen(&mut app);
    assert!(
        s.contains("line two"),
        "the Logs tab stayed selected through the update: {s}"
    );
}

/// Decision 0127: a secret `TextField` is drawn masked; what its data holds never
/// reaches the screen.
#[test]
fn a_secret_text_field_never_shows_its_value() {
    let mut ui = ui();
    ui["components"]["ci-watch.runs"] = json!({ "catalogId": orrery_proto::a2ui::CATALOG_ID, "components": [
        { "id": "root", "component": "TextField", "label": "API key", "value": { "@path": "/key" },
          "metadata": { "extensions": { "dev_getorrery": { "secret": true } } } } ] });
    let mut app = App::new(100);
    app.apply(&snapshot(
        1,
        ui,
        Some(json!({ "ci-watch": { "runs": { "key": "sk-live-123" } } })),
    ));
    app.advance(10_000);
    let shown = screen(&mut app);
    assert!(shown.contains("API key"), "{shown}");
    assert!(
        !shown.contains("sk-live-123"),
        "the secret is on the screen:\n{shown}"
    );
}
