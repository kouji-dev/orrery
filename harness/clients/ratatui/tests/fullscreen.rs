//! The `fullscreen` layout (decision 0002): the host declares the screen, the
//! client draws it, and the thread scrolls in the client, virtualized.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::event::Outgoing;
use orrery_client_ratatui::scrollback::lines_of;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

fn frame(seq: u64, value: serde_json::Value) -> Frame {
    let mut value = value;
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

fn screen_doc() -> serde_json::Value {
    serde_json::json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen",
                      "children": ["banner", "thread", "input", "footer"] },
            "banner": { "type": "banner", "name": "Orrery", "version": "0.1.0",
                        "workspace": "~/w", "trusted": true, "model": "local · m" },
            "thread": { "type": "thread" },
            "input": { "type": "input", "placeholder": "Say something", "mode": "prompt",
                       "commands": [{ "name": "/model", "args": "", "summary": "pick a model" }] },
            "footer": { "type": "footer", "children": ["status"] },
            "status": { "type": "status", "state": "idle", "title": "ready" }
        }
    })
}

/// An app holding a declared screen and `turns` settled turns, `turn-N` saying
/// `answer N`.
fn session(turns: u64) -> (App, u64) {
    let mut app = App::new(60);
    let mut seq = 0;
    let mut next = |app: &mut App, value: serde_json::Value| {
        seq += 1;
        app.apply(&frame(seq, value));
    };
    next(&mut app, serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": screen_doc() } }));
    for n in 0..turns {
        let run = format!("turn-{n}");
        let msg = format!("msg-{n}");
        next(&mut app, serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": run }));
        next(&mut app, serde_json::json!({ "type": "TEXT_MESSAGE_START", "messageId": msg, "role": "assistant" }));
        next(&mut app, serde_json::json!({ "type": "TEXT_MESSAGE_CONTENT", "messageId": msg, "delta": format!("answer {n}") }));
        next(&mut app, serde_json::json!({ "type": "TEXT_MESSAGE_END", "messageId": msg }));
        next(&mut app, serde_json::json!({ "type": "RUN_FINISHED", "threadId": "s", "runId": run }));
    }
    // Past the banner's opening, so its mark is still.
    app.advance(10_000);
    (app, seq)
}

fn draw(app: &mut App) -> Vec<String> {
    let mut buf = Buffer::empty(Rect::new(0, 0, 60, 20));
    app.draw(&mut buf);
    lines_of(&buf)
}

fn has(lines: &[String], text: &str) -> bool {
    lines.iter().any(|l| l.contains(text))
}

fn key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.key(KeyEvent::new(code, modifiers));
}

#[test]
fn the_screen_is_the_declared_layout() {
    let (mut app, _) = session(0);
    let lines = draw(&mut app);
    assert!(has(&lines, "v0.1.0") && has(&lines, "~/w"), "the banner opens the thread:
{}", lines.join("
"));
    assert!(has(&lines, "Say something"), "the input says what the host said");
    assert!(has(&lines, "model m · local"), "the banner names the host model and provider");
}

#[test]
fn a_long_session_follows_its_newest_turn_and_draws_fast() {
    let (mut app, _) = session(500);
    let started = std::time::Instant::now();
    let lines = draw(&mut app);
    let took = started.elapsed();
    assert!(has(&lines, "answer 499"), "{}", lines.join("\n"));
    assert!(!has(&lines, "answer 400"), "only the window is drawn");
    // Virtualized: the draw costs what the screen shows, not what the session
    // holds. Generous, so a slow CI box does not flap; unvirtualized it is
    // hundreds of turns measured and drawn every frame.
    assert!(took.as_millis() < 200, "one frame of a 500-turn session took {took:?}");
}

#[test]
fn paging_up_goes_back_and_ctrl_end_follows_again() {
    let (mut app, _) = session(60);
    draw(&mut app);
    key(&mut app, KeyCode::PageUp, KeyModifiers::NONE);
    key(&mut app, KeyCode::PageUp, KeyModifiers::NONE);
    let lines = draw(&mut app);
    assert!(app.scrolled() > 0);
    assert!(!has(&lines, "answer 59"), "scrolled away from the newest");
    assert!(has(&lines, "↓ end"), "and says so:\n{}", lines.join("\n"));

    key(&mut app, KeyCode::Home, KeyModifiers::CONTROL);
    let lines = draw(&mut app);
    assert!(has(&lines, "v0.1.0"), "ctrl+home reaches the banner:\n{}", lines.join("\n"));

    key(&mut app, KeyCode::End, KeyModifiers::CONTROL);
    let lines = draw(&mut app);
    assert_eq!(app.scrolled(), 0);
    assert!(has(&lines, "answer 59"));
}

#[test]
fn scrolled_up_the_view_holds_while_a_turn_streams_below() {
    let (mut app, mut seq) = session(40);
    draw(&mut app);
    app.scroll_by(30);
    let before = draw(&mut app);
    for (n, value) in [
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "turn-new" }),
        serde_json::json!({ "type": "TEXT_MESSAGE_START", "messageId": "m-new", "role": "assistant" }),
        serde_json::json!({ "type": "TEXT_MESSAGE_CONTENT", "messageId": "m-new", "delta": "a\n\nb\n\nc\n\nd" }),
    ]
    .into_iter()
    .enumerate()
    {
        seq += 1;
        let _ = n;
        app.apply(&frame(seq, value));
    }
    let after = draw(&mut app);
    // The rows above the input are the same rows of the transcript.
    assert_eq!(before[..8], after[..8], "the view moved while the person read");
}

#[test]
fn a_secret_input_is_masked_as_typed() {
    let (mut app, seq) = session(0);
    app.apply(&frame(
        seq + 1,
        serde_json::json!({ "type": "STATE_DELTA", "delta": [
            { "op": "replace", "path": "/ui/nodes/input/mode", "value": "secret" },
            { "op": "replace", "path": "/ui/nodes/input/placeholder", "value": "paste the key" }
        ]}),
    ));
    app.paste("sk-abc");
    let lines = draw(&mut app);
    assert!(!has(&lines, "sk-abc"), "a secret never reaches the screen:\n{}", lines.join("\n"));
}

/// A list the host waits on takes the keys: arrows skip what cannot be
/// chosen, Enter sends the node's action with the chosen value. A button
/// under it, newer, takes them instead.
#[test]
fn a_list_and_a_button_the_host_waits_on_answer_with_node_intents() {
    use orrery_client_ratatui::event::Outgoing;
    let (mut app, seq) = session(0);
    app.apply(&frame(
        seq + 1,
        serde_json::json!({ "type": "STATE_DELTA", "delta": [
            { "op": "add", "path": "/ui/nodes/trust", "value": {
                "type": "list", "action": "select", "selected": "no", "items": [
                    { "value": "yes", "label": "Trust this folder" },
                    { "value": "later", "label": "Ask me later", "disabled": true },
                    { "value": "no", "label": "Not now" }
                ]
            }},
            { "op": "add", "path": "/ui/nodes/thread/children", "value": ["trust"] }
        ]}),
    ));
    let lines = draw(&mut app);
    assert!(has(&lines, "❯ Not now"), "the declared cursor:\n{}", lines.join("\n"));

    // Down from the last wraps to the first; the disabled one is skipped.
    key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    let lines = draw(&mut app);
    assert!(has(&lines, "❯ Trust this f"), "{}", lines.join("\n"));
    key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    assert!(has(&draw(&mut app), "❯ Not now"), "the disabled item is skipped");
    key(&mut app, KeyCode::Up, KeyModifiers::NONE);
    let out = app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(
        out,
        [Outgoing::UiIntent {
            node: "trust".into(),
            action: "select".into(),
            value: serde_json::json!("yes"),
        }]
    );

    app.apply(&frame(
        seq + 2,
        serde_json::json!({ "type": "STATE_DELTA", "delta": [
            { "op": "add", "path": "/ui/nodes/retry", "value": { "type": "button", "label": "Retry", "action": "press" } },
            { "op": "add", "path": "/ui/nodes/thread/children/-", "value": "retry" }
        ]}),
    ));
    let out = app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(
        out,
        [Outgoing::UiIntent {
            node: "retry".into(),
            action: "press".into(),
            value: serde_json::Value::Null,
        }],
        "the newest node takes the keys"
    );
}

// ── Decision 0004: the dock, the input's label and hint, the caret ─────────

/// A screen whose layout declares the dock.
fn docked_doc() -> serde_json::Value {
    let mut doc = screen_doc();
    doc["nodes"]["root"]["children"] = serde_json::json!(["banner", "thread", "dock", "input", "footer"]);
    doc["nodes"]["dock"] = serde_json::json!({ "type": "dock" });
    doc
}

/// A flow asking for a key: a run, the step's stack holding a one-field
/// secret form, and the input labelled for it.
fn asking_for_a_key(width: u16) -> (App, u64) {
    let mut app = App::new(width);
    let mut seq = 0;
    let mut next = |app: &mut App, value: serde_json::Value| {
        seq += 1;
        app.apply(&frame(seq, value));
    };
    next(&mut app, serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": docked_doc() } }));
    next(&mut app, serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "flow-1" }));
    next(&mut app, serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "replace", "path": "/surfaces/ask-1", "value": {
            "id": "ask-1", "status": "pending",
            "kind": { "t": "stack", "dir": "column", "title": "Set up gemini · step 2 of 3", "collapsed": false,
                      "children": [{ "kind": { "t": "form", "submit": "Save", "fields": [
                          { "name": "apiKey", "label": "Gemini API key", "kind": { "t": "secret" }, "required": true }
                      ]}}]}
        }}
    ]}));
    next(&mut app, serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "replace", "path": "/ui/nodes/input", "value": {
            "type": "input", "mode": "secret", "commands": [],
            "placeholder": "type the value · it is masked and never kept · esc to cancel",
            "label": "Gemini API key", "hint": "paste the key · enter to save · esc back"
        }},
        { "op": "replace", "path": "/ui/nodes/status", "value": {
            "type": "status", "state": "waiting", "title": "needs your answer" } }
    ]}));
    app.advance(10_000);
    (app, seq)
}

fn draw_at(app: &mut App, width: u16, height: u16) -> (Vec<String>, Buffer) {
    let mut buf = Buffer::empty(Rect::new(0, 0, width, height));
    app.draw(&mut buf);
    (lines_of(&buf), buf)
}

fn row_of(lines: &[String], text: &str) -> Option<usize> {
    lines.iter().position(|l| l.contains(text))
}

#[test]
fn a_flow_question_waits_in_the_dock_directly_above_the_input() {
    for width in [80u16, 40] {
        let (mut app, _) = asking_for_a_key(width);
        let (lines, _) = draw_at(&mut app, width, 24);
        let screen = lines.join("\n");
        let header = row_of(&lines, "Set up gemini").unwrap_or_else(|| panic!("the step is the dock's header at {width}:\n{screen}"));
        let label = row_of(&lines, "Gemini API key ›").unwrap_or_else(|| panic!("the input is labelled at {width}:\n{screen}"));
        let hint = row_of(&lines, "paste the key").unwrap_or_else(|| panic!("the hint is under the box at {width}:\n{screen}"));
        assert!(header < label, "the dock is above the input:\n{screen}");
        // A placeholder longer than the box wraps inside it (design L1·8).
        let bottom = lines.iter().skip(label).position(|l| l.starts_with('╰')).map(|k| label + k).expect("the box closes");
        assert_eq!(hint, bottom + 1, "the hint is the line under the box:\n{screen}");
        // A one-field form is answered in the input, which carries its label:
        // the dock says what is being set up, and the field is asked once —
        // in the box — not again as a row and a button above it.
        let asked = lines.iter().filter(|l| l.contains("Gemini API key")).count();
        assert_eq!(asked, 1, "the field is asked once, in the input:\n{screen}");
        assert!(!screen.contains("[ Save ]"), "no second submit button:\n{screen}");
        for line in &lines {
            assert!(line.chars().count() <= usize::from(width), "no row is wider than the screen");
        }
    }
}

#[test]
fn the_caret_is_after_what_is_typed_and_a_secret_stays_masked() {
    let (mut app, _) = asking_for_a_key(60);
    let (lines, _) = draw_at(&mut app, 60, 20);
    let row = row_of(&lines, "Gemini API key ›").expect("the labelled input");
    let caret = app.caret().expect("typing goes into the box, so it shows a caret");
    let start = lines[row].find('›').map(|b| lines[row][..b].chars().count()).expect("the prompt mark");
    assert_eq!(usize::from(caret.y), row, "the caret is on the input's line");
    assert_eq!(usize::from(caret.x), start + 2, "empty: right after `label › `");

    app.paste("sk-abc");
    let (lines, _) = draw_at(&mut app, 60, 20);
    assert!(!lines.join("\n").contains("sk-abc"), "a secret never reaches the screen");
    // Typed, the placeholder is gone and the box is one row: find it again.
    let row = row_of(&lines, "Gemini API key ›").expect("the labelled input");
    assert!(lines[row].contains("••-abc"), "dots, the last four shown: {}", lines[row]);
    let moved = app.caret().expect("still typing");
    assert_eq!(usize::from(moved.y), row);
    assert_eq!(moved.x, caret.x + 6, "the caret moves with what is typed");
}

#[test]
fn answered_the_question_leaves_the_dock_for_one_line_in_the_thread() {
    let (mut app, seq) = asking_for_a_key(60);
    app.apply(&frame(seq + 1, serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "replace", "path": "/surfaces/ask-1", "value": {
            "id": "ask-1", "status": "done", "kind": { "t": "text", "value": "✓ Gemini API key: ••••••", "style": "muted" } } },
        { "op": "replace", "path": "/ui/nodes/input", "value": {
            "type": "input", "mode": "prompt", "commands": [], "placeholder": "Say something" } }
    ]})));
    let (lines, _) = draw_at(&mut app, 60, 20);
    let screen = lines.join("\n");
    assert!(!screen.contains("Set up gemini"), "the dock is empty:\n{screen}");
    assert!(!screen.contains("paste the key"), "the hint went with the question:\n{screen}");
    let done = row_of(&lines, "✓ Gemini API key").expect("one line in the thread");
    let input = row_of(&lines, "Say something").unwrap_or_else(|| panic!("the input takes a message again:
{screen}"));
    assert!(done < input);
}

#[test]
fn a_list_the_host_waits_on_is_docked_and_takes_no_caret() {
    let mut app = App::new(60);
    app.apply(&frame(1, serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": docked_doc() } })));
    app.apply(&frame(2, serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/ui/nodes/pick", "value": {
            "type": "list", "action": "select", "items": [
                { "value": "ollama", "label": "ollama" }, { "value": "gemini", "label": "gemini" } ] } },
        { "op": "add", "path": "/ui/nodes/thread/children", "value": ["pick"] }
    ]})));
    app.advance(10_000);
    let (lines, _) = draw_at(&mut app, 60, 20);
    let screen = lines.join("\n");
    let rule = lines.iter().position(|l| l.starts_with("────")).expect(&screen);
    let pick = row_of(&lines, "❯ ollama").expect(&screen);
    let input = row_of(&lines, "Say something").expect(&screen);
    assert!(rule < pick && pick < input, "the list is in the dock:\n{screen}");
    assert!(app.caret().is_none(), "the keys answer the list, not the box");
}

// ── Decision 0005: reasoning folded, Ctrl+O and a click, instant stop ──────

/// A session whose newest turn thought for three seconds, then answered.
fn thinking_session() -> (App, u64) {
    let (mut app, mut seq) = session(3);
    for value in [
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "think-1" }),
        serde_json::json!({ "type": "REASONING_START", "messageId": "r1", "timestamp": 1000 }),
        serde_json::json!({ "type": "REASONING_MESSAGE_START", "messageId": "r1", "role": "assistant" }),
        serde_json::json!({ "type": "REASONING_MESSAGE_CONTENT", "messageId": "r1", "delta": "secret plan of the model" }),
        serde_json::json!({ "type": "REASONING_MESSAGE_END", "messageId": "r1" }),
        serde_json::json!({ "type": "REASONING_END", "messageId": "r1", "timestamp": 4000 }),
        serde_json::json!({ "type": "TEXT_MESSAGE_START", "messageId": "m-t", "role": "assistant" }),
        serde_json::json!({ "type": "TEXT_MESSAGE_CONTENT", "messageId": "m-t", "delta": "the answer" }),
        serde_json::json!({ "type": "TEXT_MESSAGE_END", "messageId": "m-t" }),
        serde_json::json!({ "type": "RUN_FINISHED", "threadId": "s", "runId": "think-1" }),
    ] {
        seq += 1;
        app.apply(&frame(seq, value));
    }
    app.advance(10_000);
    (app, seq)
}

#[test]
fn reasoning_is_one_folded_line_and_ctrl_o_opens_and_closes_it() {
    let (mut app, _) = thinking_session();
    let lines = draw(&mut app);
    assert!(has(&lines, "✻ Thought for 3s ▸"), "folded by default:\n{}", lines.join("\n"));
    assert!(!has(&lines, "secret plan"), "the text is hidden while folded");
    assert!(has(&lines, "the answer"));

    key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
    let lines = draw(&mut app);
    assert!(has(&lines, "✻ Thought for 3s ▾"), "{}", lines.join("\n"));
    assert!(has(&lines, "secret plan"), "open shows the text:\n{}", lines.join("\n"));

    key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
    let lines = draw(&mut app);
    assert!(!has(&lines, "secret plan"), "a second Ctrl+O folds it again");
}

#[test]
fn a_click_on_the_folded_line_toggles_it_and_elsewhere_does_nothing() {
    let (mut app, _) = thinking_session();
    let lines = draw(&mut app);
    let row = row_of(&lines, "✻ Thought for").expect("the folded line is on screen");
    let row = u16::try_from(row).unwrap();
    assert!(!app.click(0, row.saturating_sub(1)), "a click beside it is not on it");
    assert!(app.click(3, row), "a click on it toggles it");
    assert!(has(&draw(&mut app), "secret plan"));
    let lines = draw(&mut app);
    let row = u16::try_from(row_of(&lines, "✻ Thought for").unwrap()).unwrap();
    assert!(app.click(10, row));
    assert!(!has(&draw(&mut app), "secret plan"), "a second click folds it");
}

/// The render cache is keyed by fold as well as turn and width: a settled
/// turn drawn folded is not what it shows open, nor at another width.
#[test]
fn a_settled_turn_is_redrawn_when_its_fold_or_the_width_changes() {
    let (mut app, _) = thinking_session();
    let folded = draw(&mut app);
    app.toggle_newest_thought();
    let open = draw(&mut app);
    assert_ne!(folded, open);
    app.toggle_newest_thought();
    assert_eq!(draw(&mut app), folded, "folded again reads as before");
    let (narrow, _) = draw_at(&mut app, 40, 20);
    assert!(has(&narrow, "✻ Thought for 3s ▸"), "{}", narrow.join("\n"));
}

/// Scrolling a 500-turn session at 80x40: a burst of wheel notches is one
/// draw, and holding the view while scrolled up does not re-measure the
/// whole session each frame.
#[test]
fn a_scroll_batch_over_500_turns_is_one_cheap_draw() {
    let (mut app, _) = session(500);
    let mut buf = Buffer::empty(Rect::new(0, 0, 80, 40));
    app.resize(80);
    app.draw(&mut buf);
    let draws = app.draws();
    // What the host loop does with a flick of the wheel: thirty notches
    // folded into one offset, then one draw.
    for _ in 0..30 {
        app.scroll_by(3);
    }
    let started = std::time::Instant::now();
    assert!(app.draw_if_dirty(&mut buf));
    let first = started.elapsed();
    assert_eq!(app.draws(), draws + 1, "thirty notches, one draw");
    assert_eq!(app.scrolled(), 90);

    // Scrolled up, frame after frame: each one costs the screen, not the
    // session.
    let started = std::time::Instant::now();
    for _ in 0..20 {
        app.scroll_by(1);
        app.draw(&mut buf);
    }
    let per_frame = started.elapsed() / 20;
    assert!(first.as_millis() < 400, "the first scrolled frame took {first:?}");
    assert!(per_frame.as_millis() < 25, "a scrolled frame took {per_frame:?}");
}

/// Esc stops what runs even when the one flag says nothing does: a refused
/// run (`flow.busy`) settling beside a live turn must not hide it.
#[test]
fn esc_stops_a_run_a_refused_run_settled_beside() {
    use orrery_client_ratatui::event::Outgoing;
    let (mut app, mut seq) = session(0);
    for value in [
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "real" }),
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "refused" }),
        serde_json::json!({ "type": "RUN_ERROR", "message": "a turn is running", "code": "turn:flow.busy" }),
    ] {
        seq += 1;
        app.apply(&frame(seq, value));
    }
    assert!(app.busy(), "the real run is still going");
    assert_eq!(app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)), [Outgoing::Cancel]);
}

#[test]
fn ctrl_d_stops_then_quits_while_busy_and_just_quits_when_idle() {
    use orrery_client_ratatui::event::Outgoing;
    let (mut idle, _) = session(0);
    assert_eq!(
        idle.key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL)),
        [Outgoing::Exit]
    );
    let (mut app, seq) = session(0);
    app.apply(&frame(seq + 1, serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "r" })));
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL)),
        [Outgoing::Cancel, Outgoing::Exit]
    );
}

/// A message queued behind a turn that is then stopped stays in the
/// composer, marked kept, and is not sent on its own.
#[test]
fn a_message_queued_behind_a_stopped_turn_is_kept_not_sent() {
    let (mut app, mut seq) = session(0);
    seq += 1;
    app.apply(&frame(seq, serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "r" })));
    app.paste("next question");
    assert!(app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)).is_empty(), "queued");
    let mut out = Vec::new();
    for value in [
        serde_json::json!({ "type": "CUSTOM", "name": "orrery.turn.cancelled", "value": { "run_id": "r", "reason": "user" } }),
        serde_json::json!({ "type": "RUN_FINISHED", "threadId": "s", "runId": "r" }),
    ] {
        seq += 1;
        out.extend(app.apply(&frame(seq, value)));
    }
    assert!(out.is_empty(), "nothing was sent: {out:?}");
    assert_eq!(app.composer().text(), "next question");
    let lines = draw(&mut app);
    assert!(has(&lines, "⎿ kept: next question"), "{}", lines.join("\n"));
    assert!(has(&lines, "× interrupted"), "{}", lines.join("\n"));
}

/// Decision 0008: a prompt typed while a steerable run works goes to the host
/// at once — it steers the run — and a steer the host echoes back is drawn
/// inside the turn as `↳ steer: …`.
#[test]
fn a_prompt_typed_while_a_steerable_run_works_steers_it() {
    let (mut app, mut seq) = session(0);
    for value in [
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "r" }),
        serde_json::json!({ "type": "STATE_DELTA", "delta": [
            { "op": "add", "path": "/ui/turns", "value": { "r": { "steerable": true } } }
        ] }),
    ] {
        seq += 1;
        app.apply(&frame(seq, value));
    }
    app.paste("use vitest, not jest");
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        [Outgoing::Submit("use vitest, not jest".to_owned())],
        "sent now, not queued behind the run"
    );
    seq += 1;
    app.apply(&frame(seq, serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/surfaces/st-1", "value": {
            "id": "st-1", "status": "done",
            "kind": { "t": "custom", "kind": "orrery.steer",
                      "payload": { "text": "use vitest, not jest", "target": "steer" },
                      "fallback": { "kind": { "t": "text", "value": "steer: use vitest, not jest" } } }
        } }
    ] })));
    let lines = draw(&mut app);
    assert!(has(&lines, "↳ steer: use vitest, not jest"), "{}", lines.join("\n"));
    assert!(!has(&lines, "queued:"), "{}", lines.join("\n"));
}
