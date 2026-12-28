//! Decision 0205: this client says what it is doing (OSC 7501), and rings when it asks.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_client_ratatui::app::{App, Effect};
use serde_json::{Value, json};

struct S(App, u64);

impl S {
    fn new() -> Self {
        let mut s = S(App::new(80), 0);
        s.send(json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": {
            "root": "root",
            "nodes": {
                "root": { "type": "layout", "mode": "fullscreen", "children": ["thread", "dock", "input"] },
                "thread": { "type": "thread" },
                "dock": { "type": "dock" },
                "input": { "type": "input", "placeholder": "Type", "mode": "prompt",
                    "commands": [{ "name": "/model", "args": "", "summary": "models" }] }
            }
        } } }));
        s.0.advance(10_000);
        s
    }
    fn send(&mut self, mut frame: Value) {
        self.1 += 1;
        frame["seq"] = self.1.into();
        self.0
            .apply(&serde_json::from_value(frame).expect("a frame"));
    }
    fn starts(&mut self, run: &str, line: &str) {
        self.0.paste(line);
        self.0
            .key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        self.send(json!({ "type": "RUN_STARTED", "threadId": "s", "runId": run }));
    }
    fn ends(&mut self, run: &str) {
        self.send(json!({ "type": "RUN_FINISHED", "threadId": "s", "runId": run }));
    }
    fn consent(&mut self, id: &str) {
        self.send(json!({ "type": "CUSTOM", "name": "orrery.consent.request", "value": {
            "prompt": { "id": id, "subject": "ext:builtin", "capabilities": [], "reason": "rm -rf secret-folder" },
            "deadline_ms": 30000
        } }));
    }
    fn allowed(&mut self, id: &str) {
        self.send(json!({ "type": "CUSTOM", "name": "orrery.consent.resolved",
            "value": { "prompt_id": id, "answer": "allow-once", "by": "user" } }));
    }
    fn question(&mut self) {
        self.send(json!({ "type": "STATE_DELTA", "delta": [
            { "op": "replace", "path": "/surfaces/q-1", "value": { "id": "q-1", "status": "pending",
                "kind": { "t": "question", "prompt": "Which?", "multi": false, "free": false,
                          "choices": [{ "value": "a", "label": "A" }] } } }
        ] }));
    }
    /// The records sent since the last look, and how often it rang.
    fn said(&mut self) -> (Vec<&'static str>, usize, Vec<String>) {
        let (mut records, mut bells, mut told) = (Vec::new(), 0, Vec::new());
        for e in self.0.take_effects() {
            match e {
                Effect::Status(r) => records.push(r),
                Effect::Bell => bells += 1,
                Effect::Notify(t) => told.push(t),
                _ => {}
            }
        }
        (records, bells, told)
    }
}

#[test]
fn each_state_is_said_once() {
    let mut s = S::new();
    assert_eq!(s.said().0, ["state=idle:app=orrery"]);
    s.starts("t1", "do it");
    assert_eq!(s.said().0, ["state=working:app=orrery"]);
    s.consent("p1");
    let (records, bells, _) = s.said();
    assert_eq!(
        records,
        [
            "state=working:app=orrery",
            "state=blocked:app=orrery:kind=permission"
        ]
    );
    assert_eq!(bells, 0, "the window is in front");
    s.allowed("p1");
    assert_eq!(s.said().0, ["state=working:app=orrery"]);
    s.question();
    assert_eq!(
        s.said().0.last(),
        Some(&"state=blocked:app=orrery:kind=question")
    );
    s.ends("t1");
    assert_eq!(s.said().0.last(), Some(&"state=done:app=orrery"));
    s.starts("t2", "again");
    s.send(json!({ "type": "RUN_ERROR", "message": "no network" }));
    assert_eq!(
        s.said().0,
        ["state=error:app=orrery"],
        "only the last of a batch"
    );
    // A panel after it changes nothing.
    s.starts("t3", "/model");
    s.ends("t3");
    assert_eq!(s.said().0, ["state=error:app=orrery"]);
}

#[test]
fn a_skill_loaded_by_name_is_a_prompt() {
    let mut s = S::new();
    s.0.focus(false);
    s.starts("t1", "/skill:review the diff");
    s.question();
    let (records, bells, _) = s.said();
    assert_eq!(
        records.last(),
        Some(&"state=blocked:app=orrery:kind=question")
    );
    assert_eq!(bells, 1);
    s.ends("t1");
    assert_eq!(s.said().0.last(), Some(&"state=done:app=orrery"));
}

#[test]
fn the_next_question_in_the_last_ones_place_is_said() {
    let mut s = S::new();
    s.starts("t1", "do it");
    s.consent("p1");
    s.consent("p2");
    let _ = s.said();
    s.allowed("p1");
    let next = [
        "state=working:app=orrery",
        "state=blocked:app=orrery:kind=permission",
    ];
    assert_eq!(s.said().0, next);
    // Answered, and the next one asked, in one batch.
    s.allowed("p2");
    s.consent("p3");
    assert_eq!(s.said().0, next);
}

#[test]
fn it_rings_for_each_question_while_the_window_is_away() {
    let mut s = S::new();
    s.0.focus(false);
    s.starts("t1", "do it");
    let _ = s.said();
    s.consent("p1");
    let (_, bells, told) = s.said();
    assert_eq!((bells, told), (1, vec!["Needs your approval".to_owned()]));
    s.allowed("p1");
    s.consent("p2");
    assert_eq!(s.said().1, 1, "the next one rings too");
    s.allowed("p2");
    s.question();
    let (_, bells, told) = s.said();
    assert_eq!((bells, told), (1, vec!["Asks you a question".to_owned()]));
}

#[test]
fn a_panel_the_person_opened_needs_nobody() {
    let mut s = S::new();
    s.0.focus(false);
    s.starts("t1", "/model");
    s.question();
    let (records, bells, _) = s.said();
    assert_eq!(records.last(), Some(&"state=idle:app=orrery"));
    assert_eq!(bells, 0);
    // One drawn outside any run (`/extensions`).
    let mut s = S::new();
    s.0.focus(false);
    s.question();
    assert_eq!(
        s.said(),
        (vec!["state=idle:app=orrery"], 0, Vec::<String>::new())
    );
}
