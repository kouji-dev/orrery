//! A permission question that appears while someone types does not take their keys: they stay in
//! the message until Tab hands the question the keys. With nobody typing, one key answers.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::event::Outgoing;
use orrery_client_ratatui::scrollback::lines_of;
use orrery_proto::ConsentAnswerKind::{self, AllowAlways, AllowOnce, Deny, DenyAlways};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde_json::{Value, json};

struct S {
    app: App,
    seq: u64,
}

impl S {
    /// A run in progress, in the full screen or not.
    fn new(fullscreen: bool) -> Self {
        let mut s = S {
            app: App::new(80),
            seq: 0,
        };
        if fullscreen {
            s.send(json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": {
                "root": "root",
                "nodes": {
                    "root": { "type": "layout", "mode": "fullscreen",
                              "children": ["thread", "overlay", "dock", "input", "footer"] },
                    "thread": { "type": "thread" },
                    "overlay": { "type": "overlay" },
                    "dock": { "type": "dock" },
                    "input": { "type": "input", "placeholder": "Type a message, or / for commands", "mode": "prompt",
                               "commands": [{ "name": "/model", "args": "", "summary": "switch model" }] },
                    "footer": { "type": "footer", "mode": "default", "children": [] },
                }
            } } }));
        }
        s.app.advance(10_000);
        s.send(json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "r" }));
        s
    }
    fn send(&mut self, mut v: Value) {
        self.seq += 1;
        v["seq"] = self.seq.into();
        let frame: Frame = serde_json::from_value(v).expect("a frame");
        self.app.apply(&frame);
    }
    fn ask(&mut self, id: &str) {
        self.send(json!({ "type": "CUSTOM", "name": "orrery.consent.request",
            "value": { "prompt": { "id": id, "subject": "ext:builtin", "capabilities": [], "reason": "npm test" }, "deadline_ms": 60000 } }));
        // Only a request that was on screen can be allowed.
        self.screen(80);
    }
    fn resolve(&mut self, id: &str) {
        self.send(json!({ "type": "CUSTOM", "name": "orrery.consent.resolved",
            "value": { "prompt_id": id, "answer": "allow-once", "by": "user" } }));
    }
    fn key(&mut self, code: KeyCode) -> Vec<Outgoing> {
        self.app.key(KeyEvent::new(code, KeyModifiers::NONE))
    }
    /// Type it, and nothing is answered on the way.
    fn write(&mut self, text: &str) {
        for c in text.chars() {
            assert_eq!(self.key(KeyCode::Char(c)), [], "`{c}` of `{text}`");
        }
    }
    fn text(&self) -> &str {
        self.app.composer().text()
    }
    fn screen(&mut self, width: u16) -> String {
        let mut buf = Buffer::empty(Rect::new(0, 0, width, 32));
        self.app.draw(&mut buf);
        lines_of(&buf).join("\n")
    }
}

fn answer(id: &str, answer: ConsentAnswerKind) -> Outgoing {
    Outgoing::Consent {
        prompt: id.into(),
        answer,
    }
}

const BOTH: [bool; 2] = [true, false];

#[test]
fn a_word_typed_across_the_question_stays_in_the_message() {
    for full in BOTH {
        let mut s = S::new(full);
        s.write("a");
        s.ask("p1");
        s.write("nd then");
        s.app.advance(5_000);
        s.write(" yes");
        assert_eq!(s.text(), "and then yes");
        // Tab hands the question the keys; the text waits where it was.
        assert_eq!(s.key(KeyCode::Tab), []);
        assert_eq!(s.key(KeyCode::Char('n')), [answer("p1", Deny)]);
        assert_eq!(s.text(), "and then yes");
    }
}

#[test]
fn with_nobody_typing_one_key_answers_after_half_a_second() {
    for full in BOTH {
        for (key, want) in [
            ('y', AllowOnce),
            ('a', AllowAlways),
            ('n', Deny),
            ('d', DenyAlways),
        ] {
            let mut s = S::new(full);
            s.ask("p1");
            s.app.advance(500);
            assert_eq!(s.key(KeyCode::Char(key)), [answer("p1", want)]);
        }
        let mut s = S::new(full);
        s.ask("p1");
        s.app.advance(499);
        assert_eq!(s.key(KeyCode::Enter), []);
        assert_eq!(s.key(KeyCode::Char('a')), []);
        assert_eq!(s.text(), "a", "a key on its way is not lost");
        // Taken back, the message is empty again, and the question has the keys once more.
        s.key(KeyCode::Backspace);
        s.app.advance(500);
        assert_eq!(s.key(KeyCode::Char('y')), [answer("p1", AllowOnce)]);
    }
}

#[test]
fn the_cursor_works_at_once_after_it_was_moved() {
    let mut s = S::new(true);
    s.ask("p1");
    s.app.advance(500);
    assert_eq!(s.key(KeyCode::Right), []);
    assert_eq!(s.key(KeyCode::Enter), [answer("p1", AllowAlways)]);
}

#[test]
fn a_letter_that_is_no_answer_starts_the_message() {
    for full in BOTH {
        let mut s = S::new(full);
        s.ask("p1");
        s.app.advance(5_000);
        s.write("then any day");
        assert_eq!(s.text(), "then any day");
    }
}

#[test]
fn shift_tab_gives_the_keys_back() {
    let mut s = S::new(true);
    s.write("go");
    s.ask("p1");
    s.app.advance(500);
    s.key(KeyCode::Tab);
    s.key(KeyCode::BackTab);
    s.write(" and");
    assert_eq!(s.text(), "go and");
}

#[test]
fn a_second_press_never_answers_the_next_question() {
    for full in BOTH {
        let mut s = S::new(full);
        s.ask("p1");
        s.ask("p2");
        s.app.advance(20_000);
        assert_eq!(s.key(KeyCode::Char('y')), [answer("p1", AllowOnce)]);
        // The host took its time to say the first one is closed.
        s.app.advance(3_000);
        s.resolve("p1");
        s.screen(80);
        s.write("y");
        assert_eq!(s.text(), "y");
        s.app.advance(500);
        s.key(KeyCode::Tab);
        assert_eq!(s.key(KeyCode::Char('y')), [answer("p2", AllowOnce)]);
    }
}

#[test]
fn a_question_behind_the_one_on_screen_does_not_take_its_keys() {
    let mut s = S::new(true);
    s.ask("p1");
    s.app.advance(500);
    s.ask("p2");
    assert_eq!(s.key(KeyCode::Char('y')), [answer("p1", AllowOnce)]);
}

#[test]
fn stopping_works_while_the_message_has_the_keys() {
    for full in BOTH {
        for text in ["stop it", "/mo", "/usr/bin"] {
            for (code, m) in [
                (KeyCode::Esc, KeyModifiers::NONE),
                (KeyCode::Char('c'), KeyModifiers::CONTROL),
            ] {
                let mut s = S::new(full);
                s.write(text);
                s.ask("p1");
                assert_eq!(
                    s.app.key(KeyEvent::new(code, m)),
                    [answer("p1", Deny), Outgoing::Cancel],
                    "{code:?} over `{text}`, full screen: {full}"
                );
            }
        }
    }
}

#[test]
fn tab_completes_a_command_first_and_is_never_stuck_on_a_path() {
    let mut s = S::new(true);
    s.write("/mo");
    s.ask("p1");
    s.app.advance(500);
    s.key(KeyCode::Tab);
    assert_eq!(s.text(), "/model ");
    s.key(KeyCode::Tab);
    assert_eq!(s.key(KeyCode::Char('n')), [answer("p1", Deny)]);

    let mut s = S::new(true);
    s.write("/usr/bin");
    s.ask("p1");
    s.app.advance(500);
    s.key(KeyCode::Tab);
    assert_eq!(s.key(KeyCode::Char('n')), [answer("p1", Deny)]);
}

#[test]
fn a_paste_goes_to_the_message_and_keeps_the_keys_there() {
    let mut s = S::new(true);
    s.ask("p1");
    s.app.advance(5_000);
    s.app.paste("a\ny\n");
    assert_eq!(s.key(KeyCode::Char('y')), []);
    assert_eq!(s.text(), "a\ny\ny");
}

/// The tasks list is open behind the question: `x` there stops a task.
#[test]
fn a_letter_at_the_bar_never_reaches_a_list_behind_it() {
    for left in ["", "go"] {
        let mut s = S::new(true);
        s.write(left);
        s.send(json!({ "type": "STATE_DELTA", "delta": [
        { "op": "replace", "path": "/ui/nodes/dock", "value": { "type": "dock", "children": ["tasks"] } },
        { "op": "add", "path": "/ui/nodes/tasks", "value": { "type": "element", "el": "tasks", "props": { "cursor": null, "items": [
            { "id": "p1", "name": "npm run dev", "kind": "process", "state": "running" } ] } } }
    ] }));
        s.app.advance(5_000);
        assert_ne!(
            s.key(KeyCode::Char('x')),
            [],
            "alone, the list takes the letter"
        );
        s.ask("p1");
        // A key the list used is no answer either, right after it.
        s.app.advance(400);
        s.key(KeyCode::Down);
        s.app.advance(400);
        assert!(
            !s.key(KeyCode::Enter)
                .iter()
                .any(|o| matches!(o, Outgoing::Consent { .. })),
            "enter was for the list"
        );
        s.app.advance(500);
        // With text left in the message the keys stay with the list until Tab.
        if left.is_empty() {
            assert_eq!(s.key(KeyCode::Char('x')), []);
        } else {
            assert!(s.screen(80).contains("or carry on"));
        }
        assert_eq!(s.key(KeyCode::Tab), []);
        assert_eq!(s.key(KeyCode::Char('n')), [answer("p1", Deny)]);
    }
}

#[test]
fn a_list_that_opens_in_mid_word_hands_nothing_to_the_question() {
    let mut s = S::new(true);
    s.write("an");
    s.ask("p1");
    s.app.advance(5_000);
    s.send(json!({ "type": "STATE_DELTA", "delta": [
        { "op": "replace", "path": "/surfaces/q-1", "value": { "id": "q-1", "status": "running", "kind": {
            "t": "question", "prompt": "Which crate?", "multi": false, "free": false,
            "choices": [{ "value": "a", "label": "a" }, { "value": "b", "label": "b" }] } } } ] }));
    assert_eq!(s.key(KeyCode::Char('a')), []);
}

#[test]
fn a_search_in_the_extensions_list_is_typing_too() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../conformance/design/props/extensions.json");
    let exts: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let mut s = S::new(true);
    s.send(json!({ "type": "STATE_DELTA", "delta": [
        { "op": "replace", "path": "/ui/nodes/overlay", "value": { "type": "overlay", "children": ["exts"] } },
        { "op": "add", "path": "/ui/nodes/exts", "value": { "type": "element", "el": "extensions", "props": exts["base"] } }
    ] }));
    s.key(KeyCode::Up);
    assert!(!s.key(KeyCode::Char('l')).is_empty(), "the search takes it");
    s.ask("p1");
    s.app.advance(5_000);
    assert!(s.screen(80).contains("or carry on"));
    assert!(
        !s.key(KeyCode::Char('a'))
            .iter()
            .any(|o| matches!(o, Outgoing::Consent { .. }))
    );
    s.key(KeyCode::Tab);
    assert_eq!(s.key(KeyCode::Char('n')), [answer("p1", Deny)]);
}

/// Tab means something in a list: pressed as the question appears, it hands over nothing.
#[test]
fn tab_in_the_first_moment_does_not_hand_over_the_keys() {
    let mut s = S::new(true);
    s.write("go");
    s.ask("p1");
    s.app.advance(499);
    s.key(KeyCode::Tab);
    s.key(KeyCode::Tab);
    assert_eq!(s.key(KeyCode::Char('a')), []);
    assert_eq!(s.text(), "goa");
}

/// An extension may put text in the input, but not empty it under someone's fingers.
#[test]
fn an_extension_cannot_empty_the_message_under_a_question() {
    let mut s = S::new(true);
    s.write("and");
    s.ask("p1");
    s.send(json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/ui/nodes/input/staged", "value": { "text": " ", "by": "ext:x", "seq": 1 } } ] }));
    s.app.advance(5_000);
    assert_eq!(s.text(), "and");
    assert_eq!(s.key(KeyCode::Char('a')), []);
}

/// A question behind it that ends elsewhere leaves the cursor and the keys of the one on screen.
#[test]
fn another_questions_end_moves_nothing() {
    let mut s = S::new(true);
    s.ask("p1");
    s.ask("p2");
    s.app.advance(500);
    s.key(KeyCode::Right);
    s.key(KeyCode::Right);
    s.resolve("p2");
    assert_eq!(s.key(KeyCode::Enter), [answer("p1", Deny)]);
}

#[test]
fn the_bar_says_who_has_the_keys() {
    for (full, width) in [(true, 80), (true, 40), (false, 80), (false, 40)] {
        let mut s = S::new(full);
        s.ask("p1");
        let watching = s.screen(width);
        assert!(watching.contains("allow once"), "{watching}");
        s.write("then");
        let typing = s.screen(width);
        assert!(!typing.contains("allow once"), "{typing}");
        assert!(typing.contains("answer"), "{typing}");
        assert!(
            typing.contains("then"),
            "the message is in sight:\n{typing}"
        );
        s.app.advance(500);
        s.key(KeyCode::Tab);
        let given = s.screen(width);
        assert!(given.contains("allow once"), "{given}");
        assert!(!full || given.contains("shift+tab back"), "{given}");
        assert!(
            !given.contains("enter steer"),
            "enter answers now:\n{given}"
        );
        assert!(
            given.contains("then"),
            "the message is still in sight:\n{given}"
        );
    }
}
