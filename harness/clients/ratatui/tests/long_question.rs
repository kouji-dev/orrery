//! A question longer than the screen (a hosted provider lists dozens of
//! models): every choice is reachable, the cursor stays on screen, and what is
//! out of view is counted. A model id is never cut.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::scrollback::lines_of;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

fn frame(seq: u64, mut value: serde_json::Value) -> Frame {
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

fn app(width: u16, n: usize) -> App {
    let doc = serde_json::json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen",
                      "children": ["banner", "thread", "overlay", "dock", "input", "footer"] },
            "banner": { "type": "banner", "name": "Orrery", "version": "0.1.0",
                        "workspace": "~/w", "trusted": true, "model": "local · m" },
            "thread": { "type": "thread" },
            "overlay": { "type": "overlay" },
            "dock": { "type": "dock" },
            "input": { "type": "input", "placeholder": "Type a message", "mode": "prompt", "commands": [] },
            "footer": { "type": "footer", "mode": "default", "children": ["status"] },
            "status": { "type": "status", "state": "idle", "title": "ready" }
        }
    });
    let choices: Vec<serde_json::Value> = (1..=n)
        .map(|i| serde_json::json!({ "value": format!("m{i}"), "label": format!("claude-sonnet-4-5-202509{i:02}") }))
        .collect();
    let frames = [
        serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": doc } }),
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "flow-1" }),
        serde_json::json!({ "type": "STATE_DELTA", "delta": [
            { "op": "replace", "path": "/surfaces/q-1", "value": {
                "id": "q-1", "status": "pending",
                "kind": { "t": "question", "prompt": "Which model to use?", "multi": false, "free": false,
                          "choices": choices }
            }}
        ]}),
    ];
    let mut app = App::new(width);
    for (i, f) in frames.into_iter().enumerate() {
        app.apply(&frame(i as u64 + 1, f));
    }
    app.advance(10_000);
    app
}

fn screen(app: &mut App, width: u16, height: u16) -> String {
    let mut buf = Buffer::empty(Rect::new(0, 0, width, height));
    app.draw(&mut buf);
    lines_of(&buf).join("\n")
}

#[test]
fn a_long_question_scrolls_with_the_cursor() {
    let (w, h) = (80, 24);
    let mut app = app(w, 40);
    let first = screen(&mut app, w, h);

    assert!(first.contains("Which model to use?"), "{first}");
    assert!(first.contains("claude-sonnet-4-5-20250901"), "{first}");
    assert!(first.contains("30 more below"), "counted: {first}");
    for _ in 0..39 {
        app.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    }
    let last = screen(&mut app, w, h);

    assert!(
        last.contains("claude-sonnet-4-5-20250940"),
        "the last is reachable: {last}"
    );
    assert!(
        last.contains("Which model to use?"),
        "the prompt stays: {last}"
    );
    assert!(last.contains("30 more above"), "counted: {last}");
}
