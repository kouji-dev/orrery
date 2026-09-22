//! The host's flows, from the client's side: `/model` and `/login` typed into
//! the composer, and the questions and forms they put up answered with keys.
//!
//! Nothing here knows what a flow does — that is the host's. What is pinned is
//! the client's half: a slash line becomes a command, a question with choices
//! is answered with arrows, one without is answered by typing, a form is
//! answered one field at a time, a secret is never drawn and never kept, and
//! Esc closes whichever is up.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::composer::{Composer, command};
use orrery_client_ratatui::event::Outgoing;
use orrery_client_ratatui::scrollback::lines_of;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

fn frame(value: serde_json::Value) -> Frame {
    serde_json::from_value(value).expect("a frame")
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn typed(app: &mut App, text: &str) {
    for c in text.chars() {
        app.key(key(KeyCode::Char(c)));
    }
}

/// An app with a run open and one surface up, as a flow puts it there.
fn asking(surface: serde_json::Value) -> App {
    let mut app = App::new(60);
    app.apply(&frame(serde_json::json!({
        "seq": 1, "type": "RUN_STARTED", "threadId": "s", "runId": "flow-1"
    })));
    app.apply(&frame(serde_json::json!({
        "seq": 2, "type": "STATE_DELTA",
        "delta": [{ "op": "replace", "path": "/surfaces/ask-1", "value": surface }]
    })));
    app
}

fn screen(app: &mut App) -> String {
    let mut buf = Buffer::empty(Rect::new(0, 0, 60, 14));
    app.draw(&mut buf);
    lines_of(&buf).join("\n")
}

#[test]
fn a_slash_line_is_a_command_and_anything_else_is_a_prompt() {
    assert_eq!(
        command("/model"),
        Some(Outgoing::Command {
            name: "model".to_owned(),
            args: None
        })
    );
    assert_eq!(
        command("  /login ollama "),
        Some(Outgoing::Command {
            name: "login".to_owned(),
            args: Some(serde_json::json!("ollama"))
        })
    );
    assert_eq!(command("/usr/local/bin is a path"), None);
    assert_eq!(command("// a comment"), None);
    assert_eq!(command("hello"), None);

    let mut composer = Composer::new();
    for c in "/model".chars() {
        composer.key(key(KeyCode::Char(c)), false);
    }
    assert!(matches!(
        composer.key(key(KeyCode::Enter), false),
        orrery_client_ratatui::composer::Action::Send(Outgoing::Command { .. })
    ));
}

#[test]
fn tab_completes_a_command_and_the_hint_says_what_fits() {
    let mut app = App::new(60);
    typed(&mut app, "/mo");
    assert_eq!(app.composer().completions(), ["/model"]);
    assert!(screen(&mut app).contains("/model"), "the hint is drawn");
    app.key(key(KeyCode::Tab));
    assert_eq!(app.composer().text(), "/model ");
    assert!(
        app.composer().completions().is_empty(),
        "a finished word has no hint"
    );
}

#[test]
fn a_choice_starts_on_its_default_and_enter_answers_it() {
    let mut app = asking(serde_json::json!({
        "id": "ask-1", "status": "pending",
        "kind": { "t": "question", "prompt": "Which model?", "multi": false, "free": false,
                  "choices": [
                      { "value": "ollama a", "label": "ollama · a" },
                      { "value": "ollama b", "label": "ollama · b" },
                      { "value": "\u{0}login", "label": "+ add a provider" }
                  ],
                  "default": "ollama b" }
    }));
    assert_eq!(
        app.key(key(KeyCode::Enter)),
        [Outgoing::Intent {
            surface: "ask-1".to_owned(),
            value: serde_json::json!({ "choice": "ollama b" })
        }],
        "the cursor starts on what is in use, so Enter keeps it"
    );
    app.key(key(KeyCode::Up));
    assert_eq!(
        app.key(key(KeyCode::Enter)),
        [Outgoing::Intent {
            surface: "ask-1".to_owned(),
            value: serde_json::json!({ "choice": "ollama a" })
        }]
    );
}

#[test]
fn a_question_with_no_choices_is_answered_by_typing() {
    let mut app = asking(serde_json::json!({
        "id": "ask-1", "status": "pending",
        "kind": { "t": "question", "prompt": "Model id for vllm", "multi": false, "free": true,
                  "choices": [] }
    }));
    assert!(
        app.key(key(KeyCode::Enter)).is_empty(),
        "nothing typed, nothing sent"
    );
    typed(&mut app, "qwen2.5-coder");
    assert_eq!(
        app.key(key(KeyCode::Enter)),
        [Outgoing::Intent {
            surface: "ask-1".to_owned(),
            value: serde_json::json!({ "text": "qwen2.5-coder" })
        }],
        "an answer, not a prompt"
    );
    assert!(
        app.composer().history().is_empty(),
        "and not history either"
    );
}

#[test]
fn a_form_is_answered_one_field_at_a_time_and_a_secret_is_never_drawn() {
    let mut app = asking(serde_json::json!({
        "id": "ask-1", "status": "pending",
        "kind": { "t": "form", "submit": "Sign in",
                  "fields": [
                      { "name": "baseUrl", "label": "Endpoint", "kind": { "t": "text" },
                        "required": false, "default": "http://h:1/v1" },
                      { "name": "key", "label": "API key", "kind": { "t": "secret" },
                        "required": true }
                  ] }
    }));
    // An empty first field takes its default, and moves on.
    assert!(app.key(key(KeyCode::Enter)).is_empty());
    // A required field will not take nothing.
    assert!(app.key(key(KeyCode::Enter)).is_empty());

    typed(&mut app, "sk-secret-123");
    let drawn = screen(&mut app);
    assert!(!drawn.contains("sk-secret"), "a secret is masked: {drawn}");
    assert!(drawn.contains("•••"), "but its length shows: {drawn}");

    assert_eq!(
        app.key(key(KeyCode::Enter)),
        [Outgoing::Intent {
            surface: "ask-1".to_owned(),
            value: serde_json::json!({ "baseUrl": "http://h:1/v1", "key": "sk-secret-123" })
        }]
    );
    assert!(
        app.composer().history().is_empty(),
        "a key typed into a form never enters history"
    );
}

#[test]
fn a_pasted_key_lands_in_the_field() {
    let mut app = asking(serde_json::json!({
        "id": "ask-1", "status": "pending",
        "kind": { "t": "form", "submit": "Sign in",
                  "fields": [{ "name": "key", "label": "API key", "kind": { "t": "secret" },
                               "required": true }] }
    }));
    app.paste("sk-pasted");
    assert_eq!(
        app.key(key(KeyCode::Enter)),
        [Outgoing::Intent {
            surface: "ask-1".to_owned(),
            value: serde_json::json!({ "key": "sk-pasted" })
        }]
    );
}

#[test]
fn esc_closes_the_question_and_a_closed_one_takes_no_keys() {
    let mut app = asking(serde_json::json!({
        "id": "ask-1", "status": "pending",
        "kind": { "t": "question", "prompt": "Which provider?", "multi": false, "free": false,
                  "choices": [{ "value": "ollama", "label": "ollama" }] }
    }));
    assert_eq!(app.key(key(KeyCode::Esc)), [Outgoing::Cancel]);

    // The host marks it cancelled; from then on Enter is the composer's.
    app.apply(&frame(serde_json::json!({
        "seq": 3, "type": "STATE_DELTA",
        "delta": [{ "op": "replace", "path": "/surfaces/ask-1", "value": {
            "id": "ask-1", "status": "cancelled",
            "kind": { "t": "question", "prompt": "Which provider?", "multi": false,
                      "free": false, "choices": [{ "value": "ollama", "label": "ollama" }] }
        } }]
    })));
    assert!(app.asking().is_none());
    typed(&mut app, "hi");
    assert_eq!(
        app.key(key(KeyCode::Enter)),
        [Outgoing::Submit("hi".to_owned())]
    );
}
