//! No flashing cursor (decision 0033 §3): the terminal's own cursor is hidden
//! while a frame is written and shown only at the caret, after the frame.

use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;

use orrery_agui::Frame;
use orrery_client_ratatui::app::App;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use ratatui::{Terminal, TerminalOptions, Viewport};

fn frame(seq: u64, value: serde_json::Value) -> Frame {
    let mut value = value;
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

/// A declared screen with the banner (its mark spins while it opens) and a
/// running turn (its mark spins while the run is open).
fn busy_app() -> App {
    let mut app = App::new(60);
    let screen = serde_json::json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen",
                      "children": ["banner", "thread", "input", "footer"] },
            "banner": { "type": "banner", "name": "Orrery", "version": "0.1.0",
                        "workspace": "~/w", "trusted": true, "model": "local · m" },
            "thread": { "type": "thread" },
            "input": { "type": "input", "placeholder": "Say something", "mode": "prompt" },
            "footer": { "type": "footer", "children": ["status"] },
            "status": { "type": "status", "state": "idle", "title": "ready" }
        }
    });
    app.apply(&frame(
        1,
        serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": screen } }),
    ));
    app.apply(&frame(
        2,
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "r1" }),
    ));
    app.apply(&frame(
        3,
        serde_json::json!({ "type": "TEXT_MESSAGE_START", "messageId": "m", "role": "assistant" }),
    ));
    app.apply(&frame(
        4,
        serde_json::json!({ "type": "TEXT_MESSAGE_CONTENT", "messageId": "m", "delta": "working" }),
    ));
    app
}

/// The bytes a terminal would have received.
#[derive(Clone, Default)]
struct Tap(Rc<RefCell<Vec<u8>>>);

impl Write for Tap {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Tap {
    fn take(&self) -> Vec<u8> {
        std::mem::take(&mut self.0.borrow_mut())
    }
}

fn terminal(tap: &Tap) -> Terminal<CrosstermBackend<Tap>> {
    Terminal::with_options(
        CrosstermBackend::new(tap.clone()),
        TerminalOptions {
            viewport: Viewport::Fixed(Rect::new(0, 0, 60, 20)),
        },
    )
    .expect("a terminal over a byte buffer")
}

/// What a terminal reads in a frame: a control sequence, or text it prints.
#[derive(Debug, PartialEq)]
enum Tok {
    Csi(String),
    Osc,
    Text,
}

fn tokens(bytes: &[u8]) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1b && bytes.get(i + 1) == Some(&b'[') {
            let start = i + 2;
            let mut j = start;
            while j < bytes.len() && !(0x40..=0x7e).contains(&bytes[j]) {
                j += 1;
            }
            out.push(Tok::Csi(
                String::from_utf8_lossy(&bytes[start..=j.min(bytes.len() - 1)]).into_owned(),
            ));
            i = j + 1;
        } else if bytes[i] == 0x1b && bytes.get(i + 1) == Some(&b']') {
            while i < bytes.len() && bytes[i] != 0x07 {
                i += 1;
            }
            out.push(Tok::Osc);
            i += 1;
        } else {
            if out.last() != Some(&Tok::Text) {
                out.push(Tok::Text);
            }
            i += 1;
        }
    }
    out
}

const SHOW: &str = "?25h";
const HIDE: &str = "?25l";

fn csi(t: &Tok, s: &str) -> bool {
    matches!(t, Tok::Csi(c) if c == s)
}

/// The rule, for one frame's bytes: one synchronized update; hidden before the
/// first cell; shown at most once, last, right after the move to `caret`.
fn assert_no_flash(bytes: &[u8], caret: Option<(u16, u16)>) {
    let toks = tokens(bytes);
    let shown = format!(
        "{:?}",
        String::from_utf8_lossy(bytes).replace('\x1b', "ESC")
    );
    assert!(
        csi(&toks[0], "?2026h"),
        "the frame opens a synchronized update: {shown}"
    );
    assert!(
        csi(toks.last().expect("bytes"), "?2026l"),
        "the frame closes it: {shown}"
    );
    let first_text = toks
        .iter()
        .position(|t| *t == Tok::Text)
        .expect("the frame writes cells");
    let first_hide = toks
        .iter()
        .position(|t| csi(t, HIDE))
        .expect("the cursor is hidden");
    assert!(
        first_hide < first_text,
        "hidden before the first cell: {shown}"
    );
    let shows: Vec<usize> = toks
        .iter()
        .enumerate()
        .filter(|(_, t)| csi(t, SHOW))
        .map(|(i, _)| i)
        .collect();
    match caret {
        None => assert!(shows.is_empty(), "no caret, never shown: {shown}"),
        Some((x, y)) => {
            assert_eq!(shows.len(), 1, "shown once: {shown}");
            let at = shows[0];
            assert_eq!(
                at,
                toks.len() - 2,
                "shown last, nothing drawn after: {shown}"
            );
            assert_eq!(
                toks[at - 1],
                Tok::Csi(format!("{};{}H", y + 1, x + 1)),
                "shown right after it stands at the caret: {shown}"
            );
        }
    }
}

/// Decision 0033 §3: every frame of a busy screen - the banner's mark, a
/// running turn, the input changing - keeps the cursor hidden while cells are
/// written and shows it only at the caret.
#[test]
fn a_frame_never_moves_a_visible_cursor() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let mut app = busy_app();
    let tap = Tap::default();
    let mut t = terminal(&tap);
    for n in 0..4 {
        app.advance(50);
        if n > 0 {
            app.key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        }
        orrery_client_ratatui::terminal::draw_frame(&mut t, |buf| {
            app.draw(buf);
            app.caret()
        })
        .expect("draws");
        let caret = app.caret().map(|p| (p.x, p.y));
        assert!(caret.is_some(), "the prompt has a caret");
        assert_no_flash(&tap.take(), caret);
    }
}

/// While the keys answer something other than the input, the cursor stays
/// hidden through the frame and after it.
#[test]
fn no_caret_keeps_it_hidden() {
    let tap = Tap::default();
    let mut t = terminal(&tap);
    for n in 0..2u16 {
        orrery_client_ratatui::terminal::draw_frame(&mut t, |buf| {
            buf.set_string(n, 0, "a list", ratatui::style::Style::default());
            None
        })
        .expect("draws");
        assert_no_flash(&tap.take(), None);
    }
}

/// The way the loop drew before - ratatui's own cursor handling - breaks the
/// rule: the second frame writes its cells with the cursor still shown from
/// the first, and each frame shows it before moving it to the caret. The
/// check above catches that.
#[test]
fn ratatui_s_own_cursor_handling_flashes() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let mut app = busy_app();
    let tap = Tap::default();
    let mut t = terminal(&tap);
    for n in 0..2 {
        app.key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        t.draw(|f| {
            app.draw(f.buffer_mut());
            if let Some(at) = app.caret() {
                f.set_cursor_position(at);
            }
        })
        .expect("draws");
        let bytes = tap.take();
        let toks = tokens(&bytes);
        let first_text = toks.iter().position(|t| *t == Tok::Text).expect("cells");
        assert!(
            !toks[..first_text].iter().any(|t| csi(t, HIDE)),
            "frame {n}: cells written with the cursor as it was"
        );
        let show = toks.iter().position(|t| csi(t, SHOW)).expect("shown");
        assert!(
            matches!(&toks[show + 1], Tok::Csi(c) if c.ends_with('H')),
            "frame {n}: shown, then moved"
        );
    }
}
