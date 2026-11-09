//! Plan 42 W3.1–W3.2: the catalog `orrery/1`, rows 1–30, in the TUI (boards
//! `H1-Content-14…30`, `-33-box`, `-34-divider`, `-35-tabs`, `-36-ci-watch`,
//! `H2-Input-38-keys`, `H2-Feedback-39-states`).
//!
//! Every kind is drawn from its conformance fixture (`catalog-<id>.jsonl`)
//! and every state of its props fixture (`design/props/<id>.json`), at 80 and
//! 40 columns and without colour; nothing runs past the width. Then a placed
//! component takes F6, moves locally, and sends only committed actions.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_cells::catalog::{View, draw};
use orrery_cells::{len, plain};
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::event::Outgoing;
use orrery_proto::catalog::Node;
use serde_json::{Map, Value, json};

/// The ids with a conformance fixture: rows 1–16 (`row` and `column` share
/// row 5) and the new kinds of rows 17–30.
const IDS: &[&str] = &[
    "button",
    "list",
    "command",
    "collapsible",
    "row",
    "column",
    "box",
    "divider",
    "tabs",
    "heading",
    "text",
    "badge",
    "callout",
    "kv",
    "link",
    "code",
    "markdown",
    "stat",
    "files",
    "textfield",
];

/// The kinds new to the TUI, with a props fixture each.
const NEW: &[&str] = &[
    "row",
    "column",
    "box",
    "divider",
    "tabs",
    "heading",
    "link",
    "badge",
    "callout",
    "kv",
    "code",
    "stat",
    "files",
    "textfield",
    "checkbox",
    "choicepicker",
];

fn conformance() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformance")
}

fn read(p: std::path::PathBuf) -> String {
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The structure a `catalog-<id>.jsonl` fixture declares.
fn structure(id: &str) -> Value {
    let text = read(conformance().join(format!("catalog-{id}.jsonl")));
    let ev: Value = text
        .lines()
        .find(|l| l.starts_with("{\"ev\""))
        .map(|l| serde_json::from_str(l).expect("a JSON line"))
        .expect("a snapshot line");
    ev["ev"]["snapshot"]["ui"]["components"][format!("ci-watch.{id}")].clone()
}

fn bound(v: &Value) -> Node {
    orrery_bind::bind_checked(v, &Value::Null, &orrery_bind::BindCtx::new(0))
        .unwrap_or_else(|e| panic!("binds: {e}"))
        .expect("visible")
}

/// 80, 40 and 40 without colour, one snapshot.
fn three(node: &Node, view: &View, active: bool) -> String {
    let mut out = String::new();
    for (w, m) in [(80, false), (40, false), (40, true)] {
        out.push_str(&format!("── {w}{} ──\n", if m { " mono" } else { "" }));
        for l in draw(node, view, active, w, m) {
            assert!(len(&l) <= w, "a row runs past {w}: {}", plain(&l));
            out.push_str(plain(&l).trim_end());
            out.push('\n');
        }
    }
    out
}

#[test]
fn every_kind_draws_from_its_conformance_fixture() {
    for id in IDS {
        let node = bound(&structure(id));
        insta::assert_snapshot!(
            format!("catalog-{id}"),
            three(&node, &View::default(), false)
        );
    }
}

#[test]
fn every_state_of_the_new_kinds_draws() {
    for id in NEW {
        let props: Value =
            serde_json::from_str(&read(conformance().join(format!("design/props/{id}.json"))))
                .expect("JSON");
        for (state, over) in props["states"].as_object().expect("states") {
            let mut p: Map<String, Value> = props["base"].as_object().cloned().unwrap_or_default();
            p.extend(over.as_object().cloned().unwrap_or_default());
            let node: Node = serde_json::from_value(p["node"].clone()).expect("a catalog node");
            let view: View = p
                .get("view")
                .cloned()
                .map(|v| serde_json::from_value(v).expect("a view"))
                .unwrap_or_default();
            let active = p.get("active").and_then(Value::as_bool).unwrap_or(false);
            insta::assert_snapshot!(
                format!("catalog-{id}-{}", state.replace(' ', "-")),
                three(&node, &view, active)
            );
        }
    }
}

/// The host nodes' focused and open states, which only the client's view has.
#[test]
fn focus_open_and_cursor_are_the_clients() {
    let list = bound(&structure("list"));
    let view = View {
        // An A2UI surface draws the component called `root` (the old `flaky`).
        focus: Some("root".into()),
        ..View::default()
    };
    let s = three(&list, &view, true);
    assert!(s.contains("❯ webhooks.retry"), "{s}");
    insta::assert_snapshot!("catalog-list-focused", s);

    let fold = bound(&structure("collapsible"));
    let open = View {
        focus: Some("root".into()),
        open: [("root".to_owned(), true)].into(),
        ..View::default()
    };
    let s = three(&fold, &open, true);
    assert!(s.contains("▾ Failed job") && s.contains("│ "), "{s}");
    insta::assert_snapshot!("catalog-collapsible-open", s);

    let buttons = bound(&structure("button"));
    let s = three(
        &buttons,
        &View {
            focus: Some("rerun".into()),
            ..View::default()
        },
        true,
    );
    assert!(
        s.contains("[ Rerun failed ]") && s.contains("[ ! Cancel run ]"),
        "{s}"
    );
    insta::assert_snapshot!("catalog-button-focused", s);
}

/// Rows 17–30 that widen a kind the TUI already drew: each from a catalog
/// node, in its states (the element's own props fixtures are not catalog
/// nodes).
#[test]
fn every_widened_kind_draws_from_a_catalog_node() {
    // `stream` times are local; the snapshot is held in UTC.
    orrery_cells::catalog::fix_utc_offset(0);
    let n = |v: Value| -> Node { serde_json::from_value(v).expect("a catalog node") };
    let focus = |k: &str| View {
        focus: Some(k.into()),
        ..View::default()
    };
    let cases: Vec<(&str, Node, View, bool)> = vec![
        (
            "table",
            n(
                json!({"type": "table", "key": "runs", "rowAction": "open-run",
            "columns": ["job", {"title": "time", "align": "right", "priority": 2}, {"title": "triggered by", "priority": 1}, {"title": "status", "priority": 3}],
            "rows": [["lint", "0:41", "maya pushed feat/retry-webhooks", "passed"],
                     ["e2e", "7:02", "maya pushed feat/retry-webhooks", {"text": "failed", "style": "error"}]]}),
            ),
            focus("runs"),
            true,
        ),
        (
            "table-empty",
            n(
                json!({"type": "table", "columns": ["job", "status"], "empty": "no runs on this branch yet"}),
            ),
            View::default(),
            false,
        ),
        (
            "table-keyed",
            n(
                json!({"type": "table", "key": "runs", "rowAction": "open-run", "columns": ["job", "status"],
            "rows": [["lint", "passed"], {"key": "run-1482", "cells": ["e2e", {"text": "failed", "style": "error"}]}]}),
            ),
            View {
                cursor: [("runs".to_owned(), 1)].into(),
                ..focus("runs")
            },
            true,
        ),
        (
            "task-empty",
            n(json!({"type": "task", "items": [], "empty": "no steps yet"})),
            View::default(),
            false,
        ),
        (
            "task-loading",
            n(
                json!({"type": "task", "items": [{"label": "build", "status": "done"}], "loading": true}),
            ),
            View::default(),
            false,
        ),
        (
            "table-loading",
            n(
                json!({"type": "table", "columns": ["job", "status"], "rows": [["lint", "passed"]], "loading": true}),
            ),
            View::default(),
            false,
        ),
        (
            "tree",
            n(
                json!({"type": "tree", "key": "t", "action": "open", "nodes": [
            {"label": "src", "id": "src", "expanded": true, "children": [{"label": "webhooks", "id": "src/webhooks", "children": [{"label": "retry.rs"}]}, {"label": "main.rs", "id": "src/main.rs"}]}]}),
            ),
            View {
                cursor: [("t".to_owned(), 2)].into(),
                ..focus("t")
            },
            true,
        ),
        (
            "tree-empty",
            n(json!({"type": "tree", "nodes": [], "empty": "no files match"})),
            View::default(),
            false,
        ),
        (
            "stream",
            n(json!({"type": "stream", "id": "deploy", "lines": [
            {"text": "uploading 14 artifacts", "level": "info", "ts": 1_761_900_000_000u64},
            {"text": "token expires in 2m", "level": "warn", "ts": 1_761_900_004_000u64},
            {"text": "upload: 403 from preview host", "level": "error", "ts": 1_761_900_009_000u64},
            {"text": "retry 1 of 3"}]})),
            View::default(),
            false,
        ),
        (
            "stream-loading",
            n(json!({"type": "stream", "id": "deploy", "loading": true})),
            View::default(),
            false,
        ),
        (
            "inputs",
            n(json!({"type": "column", "children": [
                {"type": "textfield", "key": "title", "path": "/f/title", "label": "Title", "placeholder": "what broke", "error": "a title is needed", "value": ""},
                {"type": "checkbox", "key": "draft", "path": "/f/draft", "label": "Draft", "style": "toggle", "value": true},
                {"type": "choicepicker", "key": "sev", "path": "/f/sev", "label": "Severity", "style": "radio",
                 "options": [{"value": "low", "label": "low"}, {"value": "high", "label": "high"}], "value": ["high"]},
                {"type": "choicepicker", "key": "labels", "path": "/f/labels", "label": "Labels", "multi": true,
                 "options": [{"value": "bug", "label": "bug"}, {"value": "ci", "label": "ci"}], "value": ["ci"]}]})),
            focus("labels"),
            true,
        ),
        (
            "question",
            n(
                json!({"type": "question", "key": "q", "prompt": "Push to origin?", "choices": [{"value": "yes", "label": "Yes, push"}, {"value": "no", "label": "No"}], "default": "yes"}),
            ),
            focus("q"),
            true,
        ),
        (
            "progress",
            n(
                json!({"type": "column", "children": [{"type": "progress", "label": "uploading", "done": 3, "total": 8}, {"type": "progress", "label": "waiting for a runner"}]}),
            ),
            View::default(),
            false,
        ),
        (
            "task-pipeline",
            n(json!({"type": "task", "style": "pipeline", "items": [
            {"label": "build", "status": "done"}, {"label": "test", "status": "running"}, {"label": "deploy", "status": "pending"}]})),
            View::default(),
            false,
        ),
        (
            "chart",
            n(
                json!({"type": "chart", "kind": "bars", "title": "Failures by job", "series": [{"label": "failures", "values": [7, 4, 2]}], "labels": ["e2e", "unit", "lint"]}),
            ),
            View::default(),
            false,
        ),
        (
            "chart-empty",
            n(
                json!({"type": "chart", "kind": "bars", "series": [], "empty": "no failures in 20 runs"}),
            ),
            View::default(),
            false,
        ),
        (
            "diff",
            n(
                json!({"type": "diff", "path": "src/webhooks/retry.rs", "hunks": [{"old_start": 10, "old_lines": 2, "new_start": 10, "new_lines": 2,
            "lines": [{"kind": "context", "text": "let delay = backoff(n);"}, {"kind": "remove", "text": "let now = Instant::now();"}, {"kind": "add", "text": "let now = clock.now();"}]}]}),
            ),
            View::default(),
            false,
        ),
        (
            "custom",
            n(
                json!({"type": "custom", "kind": "linear.issue", "props": {"id": "ENG-1482", "state": "In progress"}}),
            ),
            View::default(),
            false,
        ),
        (
            "custom-fallback",
            n(
                json!({"type": "custom", "kind": "linear.issue", "fallback": {"type": "kv", "items": [{"label": "ENG-1482", "value": "retry webhooks"}]}}),
            ),
            View::default(),
            false,
        ),
    ];
    for (name, node, view, active) in cases {
        insta::assert_snapshot!(
            format!("catalog-widened-{name}"),
            three(&node, &view, active)
        );
    }
}

fn frame(seq: u64, mut value: Value) -> Frame {
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

/// ci-watch's panel placed in the right pane at 120 columns.
fn placed_panel() -> App {
    let structure = json!({"catalogId": orrery_proto::a2ui::CATALOG_ID, "components": [
        {"id": "root", "component": "Card", "title": "Pipeline #1482", "children": ["jobs", "views", "buttons"]},
        {"id": "jobs", "component": "List", "style": "select", "action": {"event": {"name": "open"}},
         "items": [{"value": "lint", "label": "lint"}, {"value": "e2e", "label": "e2e"}]},
        {"id": "views", "component": "Tabs", "tabs": [
            {"key": "runs", "title": "Runs", "child": "runs_t"}, {"key": "logs", "title": "Logs", "child": "logs_t"}]},
        {"id": "runs_t", "component": "Text", "text": "runs"},
        {"id": "logs_t", "component": "Text", "text": "logs"},
        {"id": "buttons", "component": "Row", "children": ["rerun", "cancel"]},
        {"id": "rerun", "component": "Button", "child": "rerun_l", "variant": "primary", "action": {"event": {"name": "rerun"}}},
        {"id": "rerun_l", "component": "Text", "text": "Rerun"},
        {"id": "cancel", "component": "Button", "child": "cancel_l", "variant": "danger", "disabled": true, "action": {"event": {"name": "cancel"}}},
        {"id": "cancel_l", "component": "Text", "text": "Cancel"}]});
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
    app.apply(&frame(
        1,
        json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": ui } }),
    ));
    app.advance(10_000);
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 120, 30));
    app.draw(&mut buf);
    app
}

fn press(app: &mut App, code: KeyCode) -> Vec<Outgoing> {
    app.key(KeyEvent::new(code, KeyModifiers::NONE))
}

#[test]
fn a_placed_component_takes_keys_only_after_f6_and_sends_only_actions() {
    let mut app = placed_panel();
    // Arriving never takes focus: Enter is the prompt's until F6.
    assert!(
        !press(&mut app, KeyCode::Enter)
            .iter()
            .any(|o| matches!(o, Outgoing::UiIntent { .. }))
    );
    assert!(press(&mut app, KeyCode::F(6)).is_empty());
    // F6 focused the list; ↓ moves locally, Enter chooses.
    assert!(press(&mut app, KeyCode::Down).is_empty(), "moving is local");
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        vec![Outgoing::UiIntent {
            node: "ci".into(),
            action: "open".into(),
            value: json!({"sourceComponentId": "jobs", "context": {"value": "e2e"}})
        }]
    );
    // Tab to the tabs, → switches locally; Tab to the button, Space presses.
    assert!(press(&mut app, KeyCode::Tab).is_empty());
    assert!(
        press(&mut app, KeyCode::Right).is_empty(),
        "the selected tab is never sent"
    );
    assert!(press(&mut app, KeyCode::Tab).is_empty());
    assert_eq!(
        press(&mut app, KeyCode::Char(' ')),
        vec![Outgoing::UiIntent {
            node: "ci".into(),
            action: "rerun".into(),
            value: json!({"sourceComponentId": "rerun", "context": {}})
        }]
    );
    // The disabled button is skipped: Tab wraps to the list.
    assert!(press(&mut app, KeyCode::Tab).is_empty());
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        vec![Outgoing::UiIntent {
            node: "ci".into(),
            action: "open".into(),
            value: json!({"sourceComponentId": "jobs", "context": {"value": "e2e"}})
        }],
        "the cursor stayed where it was moved"
    );
}

#[test]
fn shift_f6_goes_back_to_the_prompt_and_esc_dismisses() {
    let mut app = placed_panel();
    app.key(KeyEvent::new(KeyCode::F(6), KeyModifiers::SHIFT));
    assert_eq!(
        press(&mut app, KeyCode::Down),
        Vec::new(),
        "shift+F6 from the prompt focuses the last surface"
    );
    app.key(KeyEvent::new(KeyCode::F(6), KeyModifiers::SHIFT));
    // Back at the prompt: Enter is not the component's.
    assert!(
        !press(&mut app, KeyCode::Enter)
            .iter()
            .any(|o| matches!(o, Outgoing::UiIntent { .. }))
    );
    press(&mut app, KeyCode::F(6));
    press(&mut app, KeyCode::Esc);
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 120, 30));
    app.draw(&mut buf);
    let s = orrery_client_ratatui::scrollback::lines_of(&buf).join("\n");
    assert!(
        !s.contains("Pipeline #1482"),
        "Esc dismissed the pane for this session: {s}"
    );
}
