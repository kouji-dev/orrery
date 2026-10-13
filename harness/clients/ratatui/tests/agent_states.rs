//! The agent's state is pinned to the last thing in the live turn: its words
//! under that element, and beside them in the gutter the design's 13 px mark,
//! packed small as braille to the two lines the words take.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::scrollback::{Recording, lines_of};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// Columns the mark's gutter takes: the mark, then a space.
const GUTTER: usize = 5;

fn frame(value: serde_json::Value) -> Frame {
    serde_json::from_value(value).expect("a frame")
}

/// The screen's lines, and the rows the mark is drawn on in the gutter.
fn screen(app: &mut App) -> (Vec<String>, Vec<usize>) {
    let mut buf = Buffer::empty(Rect::new(0, 0, 80, 30));
    app.draw(&mut buf);
    let marked = (0..30u16)
        .filter(|&y| {
            (0..GUTTER as u16).any(|x| {
                buf[(x, y)]
                    .symbol()
                    .chars()
                    .any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
            })
        })
        .map(usize::from)
        .collect();
    (lines_of(&buf), marked)
}

fn row_of(lines: &[String], text: &str) -> usize {
    lines
        .iter()
        .position(|l| l.contains(text))
        .unwrap_or_else(|| panic!("{text:?} is on screen:\n{}", lines.join("\n")))
}

fn send(app: &mut App, line: &str) {
    app.paste(line);
    app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
}

#[test]
fn thinking_then_running_a_tool_pins_to_the_last_element() {
    let mut app = App::new(80);
    send(&mut app, "list the files");
    app.apply(&frame(
        serde_json::json!({"seq":1,"type":"RUN_STARTED","threadId":"s","runId":"t"}),
    ));
    app.advance(2_000);
    let (lines, marked) = screen(&mut app);
    let at = row_of(&lines, "thinking · 2s");
    assert!(
        marked.contains(&at),
        "the mark is beside the words: {marked:?}"
    );
    assert!(
        marked.len() <= 2,
        "a text line's mark: two rows at most: {marked:?}"
    );
    assert!(
        lines[at].find("thinking").unwrap() >= GUTTER,
        "the words are right of the gutter"
    );

    app.apply(&frame(serde_json::json!({
        "seq":2,"type":"TOOL_CALL_START","toolCallId":"c","toolCallName":"shell"
    })));
    app.apply(&frame(serde_json::json!({
        "seq":3,"type":"TOOL_CALL_ARGS","toolCallId":"c","delta":"{\"command\":\"dir\"}"
    })));
    let (lines, marked) = screen(&mut app);
    let call = row_of(&lines, "\"command\":\"dir\"");
    let words = row_of(&lines, "running  shell");
    assert_eq!(words, call + 1, "the state's words are under the element");
    assert_eq!(
        marked,
        [words, words + 1],
        "the mark moved to the call's foot, beside the words"
    );
    assert!(
        lines[call].find("command").unwrap() >= GUTTER,
        "the call is drawn right of the gutter"
    );
}

#[test]
fn done_plays_on_the_turn_then_it_goes_to_scrollback() {
    let mut app = App::new(80);
    let mut sink = Recording::new(80);
    send(&mut app, "hello");
    app.apply(&frame(
        serde_json::json!({"seq":1,"type":"RUN_STARTED","threadId":"s","runId":"t"}),
    ));
    app.advance(3_000);
    app.apply(&frame(
        serde_json::json!({"seq":2,"type":"RUN_FINISHED","threadId":"s","runId":"t"}),
    ));
    app.flush_scrollback(&mut sink).expect("prints");
    assert!(sink.blocks().is_empty(), "held live while done plays");
    let (lines, marked) = screen(&mut app);
    let at = row_of(&lines, "done · 3s");
    assert!(marked.contains(&at), "{marked:?}");
    row_of(&lines, "> hello");

    app.advance(5_000);
    app.flush_scrollback(&mut sink).expect("prints");
    assert_eq!(sink.blocks().len(), 1, "then it goes to scrollback");
    let (lines, marked) = screen(&mut app);
    assert!(!lines.join("\n").contains("done"), "{}", lines.join("\n"));
    assert!(marked.is_empty());
}

#[test]
fn a_failed_turn_says_error() {
    let mut app = App::new(80);
    send(&mut app, "hello");
    app.apply(&frame(
        serde_json::json!({"seq":1,"type":"RUN_STARTED","threadId":"s","runId":"t"}),
    ));
    app.apply(&frame(serde_json::json!({
        "seq":2,"type":"RUN_ERROR","message":"the model is not loaded"
    })));
    let (lines, _) = screen(&mut app);
    row_of(&lines, "error · the model is not loaded");
}

#[test]
fn a_long_turn_follows_its_tail() {
    let mut app = App::new(80);
    send(&mut app, "count");
    app.apply(&frame(
        serde_json::json!({"seq":1,"type":"RUN_STARTED","threadId":"s","runId":"t"}),
    ));
    app.apply(&frame(
        serde_json::json!({"seq":2,"type":"TEXT_MESSAGE_START","messageId":"m","role":"assistant"}),
    ));
    let text: String = (1..=60).map(|n| format!("line {n}\n\n")).collect();
    app.apply(&frame(serde_json::json!({
        "seq":3,"type":"TEXT_MESSAGE_CONTENT","messageId":"m","delta": text
    })));
    let (lines, marked) = screen(&mut app);
    row_of(&lines, "line 60");
    row_of(&lines, "thinking");
    assert!(!marked.is_empty(), "the mark is on screen with the tail");
}

#[test]
fn an_open_question_is_waiting() {
    let mut app = App::new(80);
    app.apply(&frame(
        serde_json::json!({"seq":1,"type":"RUN_STARTED","threadId":"s","runId":"t"}),
    ));
    app.apply(&frame(
        serde_json::json!({"seq":2,"type":"STATE_DELTA","delta":[{
            "op":"replace","path":"/surfaces/q-1","value":{"id":"q-1","status":"running","kind":{
                "t":"question","prompt":"Which crate?","multi":false,"free":false,
                "choices":[{"value":"a","label":"alpha"},{"value":"b","label":"beta"}]
            }}
        }]}),
    ));
    let (lines, marked) = screen(&mut app);
    row_of(&lines, "Which crate?");
    let beta = row_of(&lines, "beta");
    let at = row_of(&lines, "needs your answer");
    assert_eq!(at, beta + 1, "the words are under the question");
    assert!(
        marked.contains(&at),
        "the waiting mark is at the question's foot: {marked:?}"
    );
}
