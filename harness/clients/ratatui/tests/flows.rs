//! The host's flows, from the client's side: `/model` and `/providers` typed into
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
        command("  /providers ollama "),
        Some(Outgoing::Command {
            name: "providers".to_owned(),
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
    let mut app = App::new(80);
    typed(&mut app, "/pr");
    assert!(
        app.suggestions().is_empty(),
        "nothing to complete until the host says what it runs"
    );

    // The host publishes its registry with the banner.
    app.apply(&frame(serde_json::json!({
        "seq": 1, "type": "RUN_STARTED", "threadId": "s", "runId": "banner"
    })));
    app.apply(&frame(serde_json::json!({
        "seq": 2, "type": "STATE_DELTA",
        "delta": [{ "op": "replace", "path": "/surfaces/b", "value": {
            "id": "b", "status": "done",
            "kind": { "t": "custom", "kind": "orrery.banner",
                      "payload": { "version": "0.0.0", "commands": [
                          { "name": "/providers", "args": "[name]", "summary": "set a provider up" },
                          { "name": "/profile", "args": "[name]", "summary": "switch the profile" },
                          { "name": "/model", "args": "[provider]", "summary": "switch the model" },
                          { "name": "!", "args": "<command>", "summary": "run a shell command" }
                      ] },
                      "fallback": { "kind": { "t": "text", "value": "banner" } } }
        } }]
    })));
    let names: Vec<&str> = app.suggestions().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["/providers", "/profile"],
        "every command it could be"
    );
    let drawn = screen(&mut app);
    assert!(
        drawn.contains("/profile [name]"),
        "with its arguments: {drawn}"
    );
    assert!(
        drawn.contains("switch the profile"),
        "and what it does: {drawn}"
    );

    app.key(key(KeyCode::Tab));
    assert_eq!(app.composer().text(), "/providers ", "Tab takes the first");
    let one: Vec<&str> = app.suggestions().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(one, ["/providers"], "a whole name hints its own arguments");
    assert!(screen(&mut app).contains("/providers [name]"));

    // And the shell is hinted from its own sigil.
    for _ in 0.."/providers ".len() {
        app.key(key(KeyCode::Backspace));
    }
    typed(&mut app, "!git");
    assert!(screen(&mut app).contains("!<command>"));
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
    // The run is still live, so what is typed now waits for it rather than
    // opening a second run inside it…
    assert!(app.key(key(KeyCode::Enter)).is_empty());
    assert!(screen(&mut app).contains("queued: hi"));
    // …and goes the moment it ends.
    assert_eq!(
        app.apply(&frame(serde_json::json!({
            "seq": 4, "type": "RUN_FINISHED", "threadId": "s", "runId": "flow-1"
        }))),
        [Outgoing::Submit("hi".to_owned())]
    );
}

/// The trust prompt is a stack: what it is about, then the question. Arrows and
/// Enter reach the question inside it, and the answer is addressed to the stack
/// — the surface whoever asked is waiting on.
#[test]
fn a_question_inside_a_stack_takes_the_keys() {
    let mut app = asking(serde_json::json!({
        "id": "ask-1", "status": "running",
        "kind": { "t": "stack", "dir": "column", "collapsed": false, "children": [
            { "kind": { "t": "text", "value": "its configuration would run as you" } },
            { "kind": { "t": "question", "prompt": "Do you trust this workspace?",
                        "multi": false, "free": false, "default": "no",
                        "choices": [
                            { "value": "yes", "label": "Yes, load its configuration" },
                            { "value": "no", "label": "No, run on my user configuration alone" }
                        ] } }
        ] }
    }));
    let drawn = screen(&mut app);
    assert!(
        drawn.contains("> No, run"),
        "the cursor starts on the default: {drawn}"
    );
    app.key(key(KeyCode::Up));
    assert!(
        screen(&mut app).contains("> Yes, load"),
        "and moves where it is seen"
    );
    assert_eq!(
        app.key(key(KeyCode::Enter)),
        [Outgoing::Intent {
            surface: "ask-1".to_owned(),
            value: serde_json::json!({ "choice": "yes" })
        }]
    );
}

/// After the banner, a form a command put up still takes what is typed.
#[test]
fn a_form_after_the_banner_takes_the_keys() {
    let mut app = App::new(80);
    for f in [
        serde_json::json!({ "seq": 1, "type": "RUN_STARTED", "threadId": "s", "runId": "banner" }),
        serde_json::json!({ "seq": 2, "type": "STATE_DELTA", "delta": [{ "op": "replace", "path": "/surfaces/b", "value": {
            "id": "b", "status": "done",
            "kind": { "t": "custom", "kind": "orrery.banner", "payload": { "version": "0" },
                      "fallback": { "kind": { "t": "text", "value": "banner" } } } } }] }),
        serde_json::json!({ "seq": 3, "type": "RUN_FINISHED", "threadId": "s", "runId": "banner" }),
        serde_json::json!({ "seq": 4, "type": "RUN_STARTED", "threadId": "s", "runId": "flow" }),
        serde_json::json!({ "seq": 5, "type": "STATE_DELTA", "delta": [{ "op": "replace", "path": "/surfaces/f", "value": {
            "id": "f", "status": "pending",
            "kind": { "t": "form", "submit": "Add", "fields": [
                { "name": "name", "label": "Name", "kind": { "t": "text" }, "required": true },
                { "name": "d", "label": "D", "kind": { "t": "text" }, "required": true } ] } } }] }),
    ] {
        app.apply(&frame(f));
    }
    assert!(app.asking().is_some(), "the form is asking");
    typed(&mut app, "x");
    assert!(
        app.key(key(KeyCode::Enter)).is_empty(),
        "the first field took it"
    );
    typed(&mut app, "y");
    assert_eq!(
        app.key(key(KeyCode::Enter)),
        [Outgoing::Intent {
            surface: "f".to_owned(),
            value: serde_json::json!({ "name": "x", "d": "y" })
        }]
    );
}

/// At a list of choices, typing jumps to a choice and never waits in the input
/// box to become the answer to the next question.
#[test]
fn typing_at_a_list_jumps_and_leaves_the_input_box_empty() {
    let mut app = asking(serde_json::json!({
        "id": "ask-1", "status": "pending",
        "kind": { "t": "question", "prompt": "Which provider?", "multi": false, "free": false,
                  "choices": [
                      { "value": "anthropic", "label": "anthropic — Anthropic" },
                      { "value": "gemini", "label": "gemini — Google Gemini" },
                      { "value": "ollama", "label": "ollama — Ollama, on its own machine" }
                  ] }
    }));
    typed(&mut app, "oll");
    app.paste("hi");
    assert_eq!(
        app.composer().text(),
        "",
        "nothing typed waits in the input box"
    );
    assert_eq!(
        app.key(key(KeyCode::Enter)),
        [Outgoing::Intent {
            surface: "ask-1".to_owned(),
            value: serde_json::json!({ "choice": "ollama" })
        }],
        "typing went to the list"
    );
}
