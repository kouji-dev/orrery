//! A flow's question asked on another connection (harness decision 0058 §5):
//! drawn read-only, with the line "<client> is choosing…" where the keys
//! would be, and no key here sends an answer for it. The kernel would refuse
//! one `not_requester`; this client does not send it.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::event::Outgoing;
use orrery_client_ratatui::scrollback::lines_of;
use orrery_proto::ConnId;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

fn frame(seq: u64, value: serde_json::Value) -> Frame {
    let mut value = value;
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

fn doc() -> serde_json::Value {
    serde_json::json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen",
                      "children": ["banner", "thread", "overlay", "dock", "input", "footer"] },
            "banner": { "type": "banner", "name": "Orrery", "version": "0.1.0",
                        "workspace": "~/w", "trusted": true, "model": "local · m" },
            "thread": { "type": "thread" },
            "overlay": { "type": "overlay" },
            "dock": { "type": "dock" },
            "input": { "type": "input", "placeholder": "Type a message, or / for commands", "mode": "prompt",
                       "commands": [] },
            "footer": { "type": "footer", "mode": "default", "children": ["status"] },
            "status": { "type": "status", "state": "idle", "title": "ready" }
        }
    })
}

/// This client on connection `own`, with a declared screen and the frames
/// after it.
fn app(own: u64, width: u16, frames: &[serde_json::Value]) -> App {
    let mut app = App::new(width).with_conn(ConnId(own));
    let mut seq = 0;
    for v in std::iter::once(
        serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": doc() } }),
    )
    .chain(frames.iter().cloned())
    {
        seq += 1;
        app.apply(&frame(seq, v));
    }
    app.advance(10_000);
    app
}

/// `/model` asked on connection 7 by `ink`, as a flow's question.
fn question(client: Option<&str>) -> Vec<serde_json::Value> {
    let mut requester = serde_json::json!({ "conn": 7 });
    if let Some(c) = client {
        requester["client"] = c.into();
    }
    vec![
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "flow-1" }),
        serde_json::json!({ "type": "STATE_DELTA", "delta": [
            { "op": "replace", "path": "/surfaces/q-1", "value": {
                "id": "q-1", "status": "pending",
                "kind": { "t": "question", "prompt": "Which model?", "multi": false, "free": false,
                          "choices": [{ "value": "a", "label": "model-a" }, { "value": "b", "label": "model-b" }] },
                "requester": requester
            }}
        ]}),
    ]
}

/// `/model`'s picker, put in the overlay for connection 7.
fn picker() -> Vec<serde_json::Value> {
    vec![serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/ui/nodes/models", "value": { "type": "element", "el": "models", "props": {
            "groups": [{ "provider": "local", "status": "on this machine", "models": [
                { "id": "qwen3-coder:30b", "note": "in use" }, { "id": "qwen3:8b" } ] }],
            "selected": 0, "requester": { "conn": 7, "client": "ink" } } } },
        { "op": "add", "path": "/ui/nodes/overlay/children", "value": ["models"] },
        { "op": "replace", "path": "/ui/nodes/input", "value": {
            "type": "input", "mode": "answer", "commands": [], "placeholder": "choose above",
            "hint": "↑↓ move · enter choose · esc cancel" } }
    ]})]
}

fn screen(app: &mut App, width: u16) -> Vec<String> {
    let mut buf = Buffer::empty(Rect::new(0, 0, width, 24));
    app.draw(&mut buf);
    lines_of(&buf)
}

fn press(app: &mut App, code: KeyCode) -> Vec<Outgoing> {
    app.key(KeyEvent::new(code, KeyModifiers::NONE))
}

/// No key acts on somebody else's question: nothing an answer, nothing a
/// cancel.
fn keys_send_nothing(app: &mut App) {
    for code in [
        KeyCode::Down,
        KeyCode::Up,
        KeyCode::Enter,
        KeyCode::Char('1'),
        KeyCode::Esc,
    ] {
        let out = press(app, code);
        assert!(
            !out.iter().any(|o| matches!(
                o,
                Outgoing::Intent { .. } | Outgoing::UiIntent { .. } | Outgoing::Cancel
            )),
            "{code:?} sent {out:?}"
        );
    }
}

fn assert_fits(lines: &[String], width: u16) {
    for l in lines {
        assert!(
            l.chars().count() <= usize::from(width),
            "wider than {width}: {l}"
        );
    }
}

#[test]
fn another_connections_question_is_read_only_at_80_and_40() {
    for width in [80u16, 40] {
        let mut app = app(2, width, &question(Some("ink")));
        let lines = screen(&mut app, width);
        let s = lines.join("\n");
        assert!(s.contains("Which model?") && s.contains("model-b"), "{s}");
        assert_eq!(
            s.matches("ink is choosing…").count(),
            1,
            "said once, at {width}:\n{s}"
        );
        assert!(
            !s.contains('❯'),
            "no cursor on their choices at {width}:\n{s}"
        );
        assert!(
            !s.contains("enter choose"),
            "no keys for it at {width}:\n{s}"
        );
        assert_fits(&lines, width);
        insta::assert_snapshot!(format!("foreign_question_{width}"), s);
        keys_send_nothing(&mut app);
        assert!(
            screen(&mut app, width)
                .join("\n")
                .contains("ink is choosing…")
        );
    }
}

#[test]
fn inline_too_their_question_takes_no_keys() {
    let mut app = App::new(40).with_conn(ConnId(2));
    for (seq, v) in question(Some("ink")).into_iter().enumerate() {
        app.apply(&frame(seq as u64 + 1, v));
    }
    let lines = screen(&mut app, 40);
    let s = lines.join("\n");
    assert!(
        s.contains("ink is choosing…") && !s.contains("enter to select"),
        "{s}"
    );
    assert!(!s.contains("> model-a"), "no cursor:\n{s}");
    assert_fits(&lines, 40);
    keys_send_nothing(&mut app);
}

#[test]
fn a_requester_with_no_name_is_another_client() {
    let mut app = app(2, 40, &question(None));
    let s = screen(&mut app, 40).join("\n");
    assert!(s.contains("another client is choosing…"), "{s}");
}

#[test]
fn its_own_question_still_answers() {
    let mut app = app(7, 80, &question(Some("ink")));
    let s = screen(&mut app, 80).join("\n");
    assert!(!s.contains("is choosing"), "{s}");
    let _ = press(&mut app, KeyCode::Down);
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        [Outgoing::Intent {
            surface: "q-1".into(),
            value: serde_json::json!({ "choice": "b" })
        }]
    );
}

#[test]
fn another_connections_picker_is_read_only_at_80_and_40() {
    for width in [80u16, 40] {
        let mut app = app(2, width, &picker());
        let lines = screen(&mut app, width);
        let s = lines.join("\n");
        assert!(s.contains("qwen3-coder:30b"), "the picker is drawn:\n{s}");
        assert_eq!(
            s.matches("ink is choosing…").count(),
            1,
            "said once, at {width}:\n{s}"
        );
        assert!(
            !s.contains('❯'),
            "no cursor on their picker at {width}:\n{s}"
        );
        assert!(
            !s.contains("enter choose"),
            "no keys for it at {width}:\n{s}"
        );
        assert_fits(&lines, width);
        insta::assert_snapshot!(format!("foreign_picker_{width}"), s);
        keys_send_nothing(&mut app);
    }
}

#[test]
fn its_own_picker_still_chooses() {
    let mut app = app(7, 80, &picker());
    assert!(!screen(&mut app, 80).join("\n").contains("is choosing"));
    let _ = press(&mut app, KeyCode::Down);
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        [Outgoing::UiIntent {
            node: "models".into(),
            action: "choose".into(),
            value: serde_json::json!(1)
        }]
    );
}
