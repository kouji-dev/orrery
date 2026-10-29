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
    next(
        &mut app,
        serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": screen_doc() } }),
    );
    for n in 0..turns {
        let run = format!("turn-{n}");
        let msg = format!("msg-{n}");
        next(
            &mut app,
            serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": run }),
        );
        next(
            &mut app,
            serde_json::json!({ "type": "TEXT_MESSAGE_START", "messageId": msg, "role": "assistant" }),
        );
        next(
            &mut app,
            serde_json::json!({ "type": "TEXT_MESSAGE_CONTENT", "messageId": msg, "delta": format!("answer {n}") }),
        );
        next(
            &mut app,
            serde_json::json!({ "type": "TEXT_MESSAGE_END", "messageId": msg }),
        );
        next(
            &mut app,
            serde_json::json!({ "type": "RUN_FINISHED", "threadId": "s", "runId": run }),
        );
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
    assert!(
        has(&lines, "v0.1.0") && has(&lines, "~/w"),
        "the banner opens the thread:
{}",
        lines.join(
            "
"
        )
    );
    assert!(
        has(&lines, "Say something"),
        "the input says what the host said"
    );
    assert!(
        has(&lines, "model m · local"),
        "the banner names the host model and provider"
    );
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
    assert!(
        took.as_millis() < 200,
        "one frame of a 500-turn session took {took:?}"
    );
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
    assert!(
        has(&lines, "v0.1.0"),
        "ctrl+home reaches the banner:\n{}",
        lines.join("\n")
    );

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
    assert_eq!(
        before[..8],
        after[..8],
        "the view moved while the person read"
    );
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
    assert!(
        !has(&lines, "sk-abc"),
        "a secret never reaches the screen:\n{}",
        lines.join("\n")
    );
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
    assert!(
        has(&lines, "❯ Not now"),
        "the declared cursor:\n{}",
        lines.join("\n")
    );

    // Down from the last wraps to the first; the disabled one is skipped.
    key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    let lines = draw(&mut app);
    assert!(has(&lines, "❯ Trust this f"), "{}", lines.join("\n"));
    key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    assert!(
        has(&draw(&mut app), "❯ Not now"),
        "the disabled item is skipped"
    );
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
    doc["nodes"]["root"]["children"] =
        serde_json::json!(["banner", "thread", "dock", "input", "footer"]);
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
    next(
        &mut app,
        serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": docked_doc() } }),
    );
    next(
        &mut app,
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "flow-1" }),
    );
    next(
        &mut app,
        serde_json::json!({ "type": "STATE_DELTA", "delta": [
            { "op": "replace", "path": "/surfaces/ask-1", "value": {
                "id": "ask-1", "status": "pending",
                "kind": { "t": "stack", "dir": "column", "title": "Set up gemini · step 2 of 3", "collapsed": false,
                          "children": [{ "kind": { "t": "form", "submit": "Save", "fields": [
                              { "name": "apiKey", "label": "Gemini API key", "kind": { "t": "secret" }, "required": true }
                          ]}}]}
            }}
        ]}),
    );
    next(
        &mut app,
        serde_json::json!({ "type": "STATE_DELTA", "delta": [
            { "op": "replace", "path": "/ui/nodes/input", "value": {
                "type": "input", "mode": "secret", "commands": [],
                "placeholder": "type the value · it is masked and never kept · esc to cancel",
                "label": "Gemini API key", "hint": "paste the key · enter to save · esc back"
            }},
            { "op": "replace", "path": "/ui/nodes/status", "value": {
                "type": "status", "state": "waiting", "title": "needs your answer" } }
        ]}),
    );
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
        let header = row_of(&lines, "Set up gemini")
            .unwrap_or_else(|| panic!("the step is the dock's header at {width}:\n{screen}"));
        let label = row_of(&lines, "Gemini API key ›")
            .unwrap_or_else(|| panic!("the input is labelled at {width}:\n{screen}"));
        let hint = row_of(&lines, "paste the key")
            .unwrap_or_else(|| panic!("the hint is under the box at {width}:\n{screen}"));
        assert!(header < label, "the dock is above the input:\n{screen}");
        // A placeholder longer than the box wraps inside it (design L1·8).
        let bottom = lines
            .iter()
            .skip(label)
            .position(|l| l.starts_with('╰'))
            .map(|k| label + k)
            .expect("the box closes");
        assert_eq!(
            hint,
            bottom + 1,
            "the hint is the line under the box:\n{screen}"
        );
        // A one-field form is answered in the input, which carries its label:
        // the dock says what is being set up, and the field is asked once —
        // in the box — not again as a row and a button above it.
        let asked = lines
            .iter()
            .filter(|l| l.contains("Gemini API key"))
            .count();
        assert_eq!(asked, 1, "the field is asked once, in the input:\n{screen}");
        assert!(
            !screen.contains("[ Save ]"),
            "no second submit button:\n{screen}"
        );
        for line in &lines {
            assert!(
                line.chars().count() <= usize::from(width),
                "no row is wider than the screen"
            );
        }
    }
}

#[test]
fn the_caret_is_after_what_is_typed_and_a_secret_stays_masked() {
    let (mut app, _) = asking_for_a_key(60);
    let (lines, _) = draw_at(&mut app, 60, 20);
    let row = row_of(&lines, "Gemini API key ›").expect("the labelled input");
    let caret = app
        .caret()
        .expect("typing goes into the box, so it shows a caret");
    let start = lines[row]
        .find('›')
        .map(|b| lines[row][..b].chars().count())
        .expect("the prompt mark");
    assert_eq!(
        usize::from(caret.y),
        row,
        "the caret is on the input's line"
    );
    assert_eq!(
        usize::from(caret.x),
        start + 2,
        "empty: right after `label › `"
    );

    app.paste("sk-abc");
    let (lines, _) = draw_at(&mut app, 60, 20);
    assert!(
        !lines.join("\n").contains("sk-abc"),
        "a secret never reaches the screen"
    );
    // Typed, the placeholder is gone and the box is one row: find it again.
    let row = row_of(&lines, "Gemini API key ›").expect("the labelled input");
    assert!(
        lines[row].contains("••-abc"),
        "dots, the last four shown: {}",
        lines[row]
    );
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
    assert!(
        !screen.contains("Set up gemini"),
        "the dock is empty:\n{screen}"
    );
    assert!(
        !screen.contains("paste the key"),
        "the hint went with the question:\n{screen}"
    );
    let done = row_of(&lines, "✓ Gemini API key").expect("one line in the thread");
    let input = row_of(&lines, "Say something").unwrap_or_else(|| {
        panic!(
            "the input takes a message again:
{screen}"
        )
    });
    assert!(done < input);
}

#[test]
fn a_list_the_host_waits_on_is_docked_and_takes_no_caret() {
    let mut app = App::new(60);
    app.apply(&frame(
        1,
        serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": docked_doc() } }),
    ));
    app.apply(&frame(2, serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/ui/nodes/pick", "value": {
            "type": "list", "action": "select", "items": [
                { "value": "ollama", "label": "ollama" }, { "value": "gemini", "label": "gemini" } ] } },
        { "op": "add", "path": "/ui/nodes/thread/children", "value": ["pick"] }
    ]})));
    app.advance(10_000);
    let (lines, _) = draw_at(&mut app, 60, 20);
    let screen = lines.join("\n");
    let rule = lines
        .iter()
        .position(|l| l.starts_with("────"))
        .expect(&screen);
    let pick = row_of(&lines, "❯ ollama").expect(&screen);
    let input = row_of(&lines, "Say something").expect(&screen);
    assert!(
        rule < pick && pick < input,
        "the list is in the dock:\n{screen}"
    );
    assert!(
        app.caret().is_none(),
        "the keys answer the list, not the box"
    );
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
    assert!(
        has(&lines, "✻ Thought for 3s ▸"),
        "folded by default:\n{}",
        lines.join("\n")
    );
    assert!(
        !has(&lines, "secret plan"),
        "the text is hidden while folded"
    );
    assert!(has(&lines, "the answer"));

    key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
    let lines = draw(&mut app);
    assert!(has(&lines, "✻ Thought for 3s ▾"), "{}", lines.join("\n"));
    assert!(
        has(&lines, "secret plan"),
        "open shows the text:\n{}",
        lines.join("\n")
    );

    key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
    let lines = draw(&mut app);
    assert!(
        !has(&lines, "secret plan"),
        "a second Ctrl+O folds it again"
    );
}

#[test]
fn a_click_on_the_folded_line_toggles_it_and_elsewhere_does_nothing() {
    let (mut app, _) = thinking_session();
    let lines = draw(&mut app);
    let row = row_of(&lines, "✻ Thought for").expect("the folded line is on screen");
    let row = u16::try_from(row).unwrap();
    assert!(
        !app.click(0, row.saturating_sub(1)),
        "a click beside it is not on it"
    );
    assert!(app.click(3, row), "a click on it toggles it");
    assert!(has(&draw(&mut app), "secret plan"));
    let lines = draw(&mut app);
    let row = u16::try_from(row_of(&lines, "✻ Thought for").unwrap()).unwrap();
    assert!(app.click(10, row));
    assert!(
        !has(&draw(&mut app), "secret plan"),
        "a second click folds it"
    );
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
    assert!(
        first.as_millis() < 400,
        "the first scrolled frame took {first:?}"
    );
    assert!(
        per_frame.as_millis() < 25,
        "a scrolled frame took {per_frame:?}"
    );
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
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
        [Outgoing::Cancel]
    );
}

#[test]
fn ctrl_d_quits_without_cancelling_busy_or_idle() {
    use orrery_client_ratatui::event::Outgoing;
    let (mut idle, _) = session(0);
    assert_eq!(
        idle.key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL)),
        [Outgoing::Exit]
    );
    let (mut app, seq) = session(0);
    app.apply(&frame(
        seq + 1,
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "r" }),
    ));
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL)),
        [Outgoing::Exit],
        "leaving is not cancelling: the host closes the run (decision 0028)"
    );
}

/// A message queued behind a turn that is then stopped stays in the
/// composer, marked kept, and is not sent on its own.
#[test]
fn a_message_queued_behind_a_stopped_turn_is_kept_not_sent() {
    let (mut app, mut seq) = session(0);
    seq += 1;
    app.apply(&frame(
        seq,
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "r" }),
    ));
    app.paste("next question");
    assert!(
        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .is_empty(),
        "queued"
    );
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
    assert!(
        has(&lines, "↳ steer: use vitest, not jest"),
        "{}",
        lines.join("\n")
    );
    assert!(!has(&lines, "queued:"), "{}", lines.join("\n"));
}

/// Decision 0021: an attached agent's result is drawn inside the call that
/// waited for it, folded — its name, how it ended and how long it took, over
/// the first line of what it said.
#[test]
fn an_attached_agents_result_is_a_folded_block_in_its_call() {
    let (mut app, mut seq) = session(0);
    let fixture = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../conformance/ui-agent-result.jsonl"),
    )
    .expect("the fixture");
    for line in fixture.lines().filter(|l| l.starts_with("{\"ev\"")) {
        let v: serde_json::Value = serde_json::from_str(line).expect("json");
        seq += 1;
        app.apply(&frame(seq, v["ev"].clone()));
    }
    let lines = draw(&mut app);
    assert!(
        has(&lines, "▸ code-reviewer · done · 12s"),
        "{}",
        lines.join("\n")
    );
    assert!(
        has(&lines, "Two findings."),
        "the first line shows: {}",
        lines.join("\n")
    );
    assert!(
        !has(&lines, "the error is swallowed"),
        "the rest waits: {}",
        lines.join("\n")
    );
    assert!(has(&lines, "+2 lines · ctrl+o"), "{}", lines.join("\n"));
}

/// Decision 0025: an attached agent is one block from spawn to end. The
/// host's `running` block under the agent's id is replaced in place as its
/// step changes, then by its result — folded into the call — and a block
/// published again in a later turn changes where it was drawn.
#[test]
fn an_attached_agent_is_one_block_from_spawn_to_end() {
    let (mut app, mut seq) = session(0);
    let fixture = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../conformance/ui-agent-block.jsonl"),
    )
    .expect("the fixture");
    let events: Vec<serde_json::Value> = fixture
        .lines()
        .filter(|l| l.starts_with("{\"ev\""))
        .map(|l| serde_json::from_str::<serde_json::Value>(l).expect("json")["ev"].clone())
        .collect();
    let blocks = |lines: &[String]| {
        lines
            .iter()
            .filter(|l| l.contains("code-reviewer ·"))
            .count()
    };
    // Apply the fixture's events up to `upto`, its own `seq`.
    let mut at = 0;
    let mut step = |app: &mut App, upto: u64| {
        while at < events.len() && events[at]["seq"].as_u64().unwrap_or(0) <= upto {
            seq += 1;
            app.apply(&frame(seq, events[at].clone()));
            at += 1;
        }
    };

    step(&mut app, 5);
    let lines = draw(&mut app);
    assert!(
        has(&lines, "● code-reviewer · running"),
        "drawn running: {}",
        lines.join(
            "
"
        )
    );
    assert!(
        has(&lines, "review the diff"),
        "over its step: {}",
        lines.join(
            "
"
        )
    );

    step(&mut app, 6);
    let lines = draw(&mut app);
    assert!(
        has(&lines, "running read"),
        "its new step: {}",
        lines.join(
            "
"
        )
    );
    assert_eq!(
        blocks(&lines),
        1,
        "the same block, not a second: {}",
        lines.join(
            "
"
        )
    );

    step(&mut app, 8);
    let lines = draw(&mut app);
    assert!(
        has(&lines, "▸ code-reviewer · done · 12s"),
        "ends as its result: {}",
        lines.join(
            "
"
        )
    );
    assert!(
        !has(&lines, "· running"),
        "no running block left: {}",
        lines.join(
            "
"
        )
    );
    assert_eq!(
        blocks(&lines),
        1,
        "{}",
        lines.join(
            "
"
        )
    );

    step(&mut app, 14);
    let lines = draw(&mut app);
    assert!(
        has(&lines, "■ code-reviewer · stopped · 4s"),
        "replaced where it was drawn: {}",
        lines.join(
            "
"
        )
    );
    assert!(
        !has(&lines, "review the tests"),
        "its running step is gone: {}",
        lines.join(
            "
"
        )
    );
    assert_eq!(
        blocks(&lines),
        2,
        "one per agent: {}",
        lines.join(
            "
"
        )
    );
}

/// The scrollbar takes the mouse: a click on it jumps the thread there — its
/// top row to the oldest, its last to the newest — and a drag that began on
/// it follows the pointer.
#[test]
fn a_click_or_a_drag_on_the_scrollbar_scrolls_the_thread_there() {
    let (mut app, _) = session(40);
    let _ = draw(&mut app);
    let (x, y, th) = app.scrollbar().expect("forty turns overflow twenty rows");
    assert_eq!(app.scroll_offset(), 0, "following the bottom");

    assert!(app.click(x, y), "a click on the bar is taken");
    let _ = draw(&mut app);
    let _ = draw(&mut app);
    let top = app.scroll_offset();
    assert!(top > 0, "the top row of the bar is the oldest: {top}");
    assert!(
        has(&draw(&mut app), "answer 0"),
        "the oldest turn is in view"
    );

    app.drag(x, y + th / 2);
    let _ = draw(&mut app);
    let mid = app.scroll_offset();
    assert!(
        mid > 0 && mid < top,
        "half way down the bar is half way: {mid} of {top}"
    );

    app.drag(x, y + th + 5);
    let _ = draw(&mut app);
    assert_eq!(
        app.scroll_offset(),
        0,
        "dragged past the end, the newest is in view"
    );

    app.release();
    app.drag(x, y);
    let _ = draw(&mut app);
    assert_eq!(app.scroll_offset(), 0, "released, a move is not a drag");
    assert!(
        !app.click(x.saturating_sub(10), y),
        "a click off the bar is not the bar's"
    );
}

/// Ctrl+O and a click on its header open and fold the newest foldable block
/// — here an attached agent's result — not only reasoning.
#[test]
fn ctrl_o_and_a_click_open_and_fold_an_agents_result() {
    let (mut app, mut seq) = session(0);
    let fixture = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../conformance/ui-agent-result.jsonl"),
    )
    .expect("the fixture");
    for line in fixture.lines().filter(|l| l.starts_with("{\"ev\"")) {
        let v: serde_json::Value = serde_json::from_str(line).expect("json");
        seq += 1;
        app.apply(&frame(seq, v["ev"].clone()));
    }
    assert!(
        has(&draw(&mut app), "+2 lines · ctrl+o"),
        "folded to begin with"
    );
    key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
    let open = draw(&mut app);
    assert!(
        has(&open, "▾ code-reviewer") && has(&open, "the error is swallowed"),
        "ctrl+o opens it: {}",
        open.join(
            "
"
        )
    );
    key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
    let folded = draw(&mut app);
    assert!(
        has(&folded, "▸ code-reviewer") && !has(&folded, "the error is swallowed"),
        "and folds it: {}",
        folded.join(
            "
"
        )
    );

    let row = u16::try_from(
        folded
            .iter()
            .position(|l| l.contains("▸ code-reviewer"))
            .expect("its header"),
    )
    .unwrap();
    assert!(app.click(3, row), "a click on its header is taken");
    let clicked = draw(&mut app);
    assert!(
        has(&clicked, "the error is swallowed"),
        "a click opens it: {}",
        clicked.join(
            "
"
        )
    );
}

/// A turn that thought, then ran two tools, each with output.
fn tools_session() -> (App, u64) {
    let (mut app, mut seq) = session(0);
    let call = |id: &str, name: &str, args: &str, out: &str| {
        vec![
            serde_json::json!({ "type": "TOOL_CALL_START", "toolCallId": id, "toolCallName": name }),
            serde_json::json!({ "type": "TOOL_CALL_ARGS", "toolCallId": id, "delta": args }),
            serde_json::json!({ "type": "TOOL_CALL_END", "toolCallId": id }),
            serde_json::json!({ "type": "TOOL_CALL_RESULT", "messageId": format!("{id}:result"), "toolCallId": id, "content": out,
                "outcome": { "t": "ok", "surface": { "status": "done", "kind": { "t": "text", "value": out } } } }),
        ]
    };
    let mut events = vec![
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "tools-1" }),
        serde_json::json!({ "type": "REASONING_START", "messageId": "r1", "timestamp": 1000 }),
        serde_json::json!({ "type": "REASONING_MESSAGE_START", "messageId": "r1", "role": "assistant" }),
        serde_json::json!({ "type": "REASONING_MESSAGE_CONTENT", "messageId": "r1", "delta": "secret plan of the model" }),
        serde_json::json!({ "type": "REASONING_MESSAGE_END", "messageId": "r1" }),
        serde_json::json!({ "type": "REASONING_END", "messageId": "r1", "timestamp": 2000 }),
    ];
    events.extend(call(
        "call-a",
        "builtin.read",
        r#"{"path":"notes.txt"}"#,
        "alpha-output\n",
    ));
    events.extend(call(
        "call-b",
        "builtin.bash",
        r#"{"command":"git status"}"#,
        "beta-output\n",
    ));
    events.push(serde_json::json!({ "type": "RUN_FINISHED", "threadId": "s", "runId": "tools-1" }));
    for value in events {
        seq += 1;
        app.apply(&frame(seq, value));
    }
    app.advance(10_000);
    (app, seq)
}

/// Decision 0024: every call is one folded line, its output not drawn;
/// Ctrl+O opens the *last* expandable item — here the bash call, after the
/// reasoning and the read — and a click opens the one clicked.
#[test]
fn tool_calls_are_folded_lines_ctrl_o_opens_the_last_and_a_click_opens_one() {
    let (mut app, _) = tools_session();
    let folded = draw(&mut app);
    assert!(
        has(&folded, "read notes.txt") && has(&folded, "bash git status"),
        "{}",
        folded.join("\n")
    );
    assert!(
        !has(&folded, "alpha-output") && !has(&folded, "beta-output"),
        "no output: {}",
        folded.join("\n")
    );

    key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
    let opened = draw(&mut app);
    assert!(
        has(&opened, "beta-output"),
        "ctrl+o opens the last call: {}",
        opened.join("\n")
    );
    assert!(
        !has(&opened, "alpha-output") && !has(&opened, "secret plan"),
        "and only it: {}",
        opened.join("\n")
    );
    key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
    assert!(!has(&draw(&mut app), "beta-output"), "and folds it again");

    let lines = draw(&mut app);
    let row = u16::try_from(
        lines
            .iter()
            .position(|l| l.contains("read notes.txt"))
            .expect("the read line"),
    )
    .unwrap();
    assert!(app.click(4, row), "a click on a call's line is taken");
    let clicked = draw(&mut app);
    assert!(
        has(&clicked, "alpha-output") && !has(&clicked, "beta-output"),
        "it opens that one: {}",
        clicked.join("\n")
    );
}

// ── Tasks (decision 0027) ───────────────────────────────────────────────────

/// A screen whose footer counts `running` background tasks and, when `open`,
/// whose dock holds the `/tasks` list: an agent and a dev server running, an
/// agent done.
fn tasks_session(width: u16, open: bool, running: u32, mono: bool) -> App {
    let mut app = App::new(width);
    if mono {
        app = app.with_theme_kind(orrery_client_ratatui::paint::ThemeKind::Mono);
    }
    let mut doc = docked_doc();
    doc["nodes"]["footer"]["tasks"] = running.into();
    if open {
        doc["nodes"]["dock"]["children"] = serde_json::json!(["tasks"]);
        doc["nodes"]["tasks"] = serde_json::json!({ "type": "element", "el": "tasks", "props": { "cursor": null, "items": [
            { "id": "t1", "kind": "agent", "label": "sub-1 · count the crates in the workspace", "state": "running", "age": "12s" },
            { "id": "t2", "kind": "process", "label": "pnpm dev", "state": "running", "age": "3m", "port": 5173 },
            { "id": "t3", "kind": "agent", "label": "sub-2 · read the tests", "state": "done", "age": "40s" }
        ]}});
    }
    app.apply(&frame(
        1,
        serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": doc } }),
    ));
    app.advance(10_000);
    app
}

#[test]
fn the_footer_counts_running_tasks_hidden_at_none_and_kept_at_40() {
    let mut app = tasks_session(80, false, 2, false);
    let (lines, _) = draw_at(&mut app, 80, 20);
    assert!(
        lines
            .last()
            .is_some_and(|l| l.contains("2 background tasks")),
        "{}",
        lines.join("\n")
    );
    let mut app = tasks_session(40, false, 1, false);
    let (lines, _) = draw_at(&mut app, 40, 20);
    assert!(
        has(&lines, "1bg"),
        "40 columns keep the count, short:\n{}",
        lines.join("\n")
    );
    let mut app = tasks_session(80, false, 0, false);
    let (lines, _) = draw_at(&mut app, 80, 20);
    assert!(
        !has(&lines, " task"),
        "nothing running, nothing counted:\n{}",
        lines.join("\n")
    );
}

#[test]
fn the_tasks_list_moves_stops_the_selected_row_and_closes() {
    let mut app = tasks_session(80, true, 2, false);
    let (lines, _) = draw_at(&mut app, 80, 24);
    let head = row_of(&lines, "Tasks 3").expect("the list is in the dock");
    assert!(
        lines[head + 1].starts_with("❯ ") && lines[head + 2].contains(":5173"),
        "{}",
        lines.join("\n")
    );
    assert!(
        has(&lines, "x stop") && has(&lines, "esc close"),
        "the footer says the keys"
    );
    // Typing goes nowhere while the list has the keys.
    assert!(
        app.key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE))
            .is_empty()
    );
    assert_eq!(app.composer().text(), "");
    assert!(
        app.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE))
            .is_empty()
    );
    let (lines, _) = draw_at(&mut app, 80, 24);
    assert!(
        lines[head + 2].starts_with("❯ "),
        "the cursor moved:\n{}",
        lines.join("\n")
    );
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE)),
        [Outgoing::Command {
            name: "tasks".into(),
            args: Some(serde_json::json!("stop t2"))
        }]
    );
    // A task that is done has nothing to stop.
    app.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    assert!(
        app.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE))
            .is_empty()
    );
    let close = [Outgoing::UiIntent {
        node: "tasks".into(),
        action: "close".into(),
        value: serde_json::Value::Null,
    }];
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
        close,
        "esc closes the list, it never cancels"
    );
}

// ── The task indicator (decision 0031 §1–§3) ────────────────────────────────

/// A screen whose footer says `agents` agents and `procs` background tasks
/// run, with one line already sent (so there is history to walk).
fn indicator_session(width: u16, agents: u32, procs: u32, mono: bool) -> App {
    let mut app = tasks_session(width, false, procs, mono);
    let mut doc = docked_doc();
    doc["nodes"]["footer"]["tasks"] = procs.into();
    doc["nodes"]["footer"]["agents"] = agents.into();
    app.apply(&frame(
        2,
        serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": doc } }),
    ));
    app.paste("hello");
    app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    app
}

fn press(app: &mut App, code: KeyCode) -> Vec<Outgoing> {
    app.key(KeyEvent::new(code, KeyModifiers::NONE))
}

#[test]
fn the_indicator_counts_agents_and_background_tasks_by_kind() {
    let mut app = indicator_session(100, 2, 1, false);
    let (lines, _) = draw_at(&mut app, 100, 20);
    assert!(
        has(&lines, "2 agents · 1 background task"),
        "{}",
        lines.join("\n")
    );
    let mut app = indicator_session(40, 2, 1, false);
    let (lines, _) = draw_at(&mut app, 40, 20);
    assert!(has(&lines, "2a · 1bg"), "40 columns:\n{}", lines.join("\n"));
    let mut app = indicator_session(100, 1, 0, false);
    let (lines, _) = draw_at(&mut app, 100, 20);
    assert!(
        has(&lines, "1 agent ") && !has(&lines, "background"),
        "{}",
        lines.join("\n")
    );
}

/// Decision 0031 §2: ↓ walks history first; only at the newest entry does
/// it reach the indicator. ↑ gives the keys back to the input.
#[test]
fn down_reaches_the_indicator_only_from_the_newest_history_and_up_returns() {
    let mut app = indicator_session(100, 2, 1, false);
    assert!(press(&mut app, KeyCode::Up).is_empty());
    assert_eq!(app.composer().text(), "hello", "↑ walks history");
    assert!(press(&mut app, KeyCode::Down).is_empty());
    assert_eq!(
        app.composer().text(),
        "",
        "↓ comes back to the newest first"
    );
    let (lines, _) = draw_at(&mut app, 100, 20);
    assert!(
        !has(&lines, "enter tasks"),
        "not yet on the indicator:\n{}",
        lines.join("\n")
    );
    assert!(press(&mut app, KeyCode::Down).is_empty());
    let (lines, buf) = draw_at(&mut app, 100, 20);
    assert!(
        has(&lines, "enter tasks") && has(&lines, "↑ input"),
        "the footer says the keys:\n{}",
        lines.join("\n")
    );
    let row = row_of(&lines, "2 agents").expect("the indicator");
    let col = lines[row]
        .find("2 agents")
        .map(|b| lines[row][..b].chars().count())
        .unwrap();
    let cell = &buf[(u16::try_from(col).unwrap(), u16::try_from(row).unwrap())];
    let plain = &buf[(0, u16::try_from(row).unwrap())];
    assert!(
        cell.bg != plain.bg && cell.fg != cell.bg,
        "focused: drawn inverse ({:?} on {:?})",
        cell.fg,
        cell.bg
    );
    assert!(
        press(&mut app, KeyCode::Up).is_empty(),
        "↑ back to the input"
    );
    let (lines, _) = draw_at(&mut app, 100, 20);
    assert!(!has(&lines, "enter tasks"));
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(app.composer().text(), "a", "the input has the keys again");
    // Text in the input does not stop ↓: the caret is on its last line.
    assert!(press(&mut app, KeyCode::Down).is_empty());
    let (lines, _) = draw_at(&mut app, 100, 20);
    assert!(has(&lines, "enter tasks"), "{}", lines.join("\n"));
    // Typing while it has focus gives the keys back and is typed.
    press(&mut app, KeyCode::Char('b'));
    assert_eq!(app.composer().text(), "ab");
}

#[test]
fn down_does_nothing_when_nothing_runs() {
    let mut app = indicator_session(100, 0, 0, false);
    assert!(press(&mut app, KeyCode::Down).is_empty());
    let (lines, _) = draw_at(&mut app, 100, 20);
    assert!(!has(&lines, "enter tasks"), "{}", lines.join("\n"));
}

#[test]
fn enter_or_a_click_on_the_indicator_opens_the_list() {
    let open = [Outgoing::UiIntent {
        node: "tasks".into(),
        action: "open".into(),
        value: serde_json::Value::Null,
    }];
    let mut app = indicator_session(100, 2, 1, false);
    press(&mut app, KeyCode::Down);
    assert_eq!(press(&mut app, KeyCode::Enter), open);
    let mut app = indicator_session(100, 2, 1, false);
    let (lines, _) = draw_at(&mut app, 100, 20);
    let row = row_of(&lines, "2 agents").expect("the indicator");
    let col = lines[row]
        .find("2 agents")
        .map(|b| lines[row][..b].chars().count())
        .unwrap();
    assert_eq!(
        app.click_at(u16::try_from(col + 3).unwrap(), u16::try_from(row).unwrap()),
        open
    );
}

#[test]
fn the_focused_indicator_without_colour_is_marked() {
    let mut app = indicator_session(100, 2, 1, true);
    press(&mut app, KeyCode::Down);
    let (lines, _) = draw_at(&mut app, 100, 20);
    assert!(
        has(&lines, "› 2 agents · 1 background task"),
        "{}",
        lines.join("\n")
    );
}

/// Decision 0031 §3: Enter on a row is `view.switch` — the agent for an
/// agent's row, the task for a process's.
#[test]
fn enter_on_a_row_asks_for_its_view() {
    let mut app = tasks_session(80, true, 2, false);
    let mut doc = docked_doc();
    doc["nodes"]["dock"]["children"] = serde_json::json!(["tasks"]);
    doc["nodes"]["tasks"] = serde_json::json!({ "type": "element", "el": "tasks", "props": { "cursor": null, "items": [
        { "id": "t1", "kind": "agent", "agent": "sub-1", "label": "sub-1 · count the crates", "state": "running", "age": "12s" },
        { "id": "t2", "kind": "process", "label": "pnpm dev", "state": "running", "age": "3m" }
    ]}});
    app.apply(&frame(
        2,
        serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": doc } }),
    ));
    let (lines, _) = draw_at(&mut app, 80, 24);
    assert!(
        has(&lines, "enter view"),
        "the footer says the keys:\n{}",
        lines.join("\n")
    );
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        [Outgoing::UiIntent {
            node: "tasks".into(),
            action: "view.switch".into(),
            value: serde_json::json!({ "agent": "sub-1", "task": "t1" })
        }]
    );
    press(&mut app, KeyCode::Down);
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        [Outgoing::UiIntent {
            node: "tasks".into(),
            action: "view.switch".into(),
            value: serde_json::json!({ "task": "t2" })
        }]
    );
}

#[test]
fn a_click_on_a_running_rows_cross_stops_it() {
    let mut app = tasks_session(80, true, 2, false);
    let (lines, _) = draw_at(&mut app, 80, 24);
    let head = row_of(&lines, "Tasks 3").expect("the list");
    let row = u16::try_from(head + 1).unwrap();
    let col = u16::try_from(
        lines[head + 1]
            .chars()
            .position(|c| c == '✕')
            .expect("a running row has ✕"),
    )
    .unwrap();
    assert_eq!(
        app.click_at(col, row),
        [Outgoing::Command {
            name: "tasks".into(),
            args: Some(serde_json::json!("stop t1"))
        }]
    );
    assert!(
        app.click_at(4, row).is_empty(),
        "elsewhere on the row stops nothing"
    );
    assert!(app.click_at(col, row + 2).is_empty(), "a done row has no ✕");
}

#[test]
fn the_tasks_list_at_40_columns_and_without_colour() {
    let mut app = tasks_session(40, true, 2, false);
    let (lines, _) = draw_at(&mut app, 40, 24);
    let head = row_of(&lines, "Tasks 3").expect("the list");
    assert!(
        lines[head + 1].contains('…') && lines[head + 1].trim_end().ends_with('✕'),
        "the label is cut, the stop kept:\n{}",
        lines.join("\n")
    );
    assert!(lines[head + 2].contains("proc") && lines[head + 2].contains(":5173"));
    let mut app = tasks_session(80, true, 2, true);
    let (lines, _) = draw_at(&mut app, 80, 24);
    assert!(
        has(&lines, "[running]") && has(&lines, "[done]"),
        "no colour: state words:\n{}",
        lines.join("\n")
    );
}

#[test]
fn an_empty_tasks_list_says_so_and_esc_closes_it() {
    let mut app = tasks_session(60, false, 0, false);
    let mut doc = docked_doc();
    doc["nodes"]["dock"]["children"] = serde_json::json!(["tasks"]);
    doc["nodes"]["tasks"] = serde_json::json!({ "type": "element", "el": "tasks", "props": { "items": [], "cursor": null } });
    app.apply(&frame(
        2,
        serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": doc } }),
    ));
    let (lines, _) = draw_at(&mut app, 60, 20);
    assert!(has(&lines, "no tasks running"), "{}", lines.join("\n"));
    assert!(
        app.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE))
            .is_empty()
    );
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
        [Outgoing::UiIntent {
            node: "tasks".into(),
            action: "close".into(),
            value: serde_json::Value::Null
        }]
    );
}

#[test]
fn tasks_typed_while_a_run_works_goes_at_once_not_queued() {
    let (mut app, seq) = session(0);
    app.apply(&frame(
        seq + 1,
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "r" }),
    ));
    app.paste("/tasks");
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        [Outgoing::Command {
            name: "tasks".into(),
            args: None
        }],
        "host chrome, not a run: never queued behind the one working"
    );
    assert!(!has(&draw(&mut app), "queued:"));
}

// ── A view per agent (decision 0031 §4) ─────────────────────────────────────

/// A screen on `dir-finder-1`'s view: main's thread holds one answered turn,
/// the host's `agentview` covers it, the input is labelled for the agent,
/// and the footer's switcher offers main and two agents; `agents` run.
fn view_session(width: u16, agents: u32, mono: bool, process: bool) -> App {
    let (mut app, seq) = session(1);
    if mono {
        app = app.with_theme_kind(orrery_client_ratatui::paint::ThemeKind::Mono);
        app.apply(&frame(
            seq + 1,
            serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": screen_doc() } }),
        ));
    }
    let _ = width;
    let mut doc = docked_doc();
    doc["nodes"]["root"]["children"] =
        serde_json::json!(["banner", "thread", "overlay", "dock", "input", "footer"]);
    doc["nodes"]["overlay"] = serde_json::json!({ "type": "overlay", "children": ["agent-view"] });
    doc["nodes"]["footer"]["agents"] = agents.into();
    doc["nodes"]["footer"]["views"] =
        serde_json::json!(["main", "dir-finder-1", "code-reviewer-1"]);
    let props = if process {
        doc["nodes"]["footer"]["views"] = serde_json::json!(["main", "dir-finder-1", "t3"]);
        doc["nodes"]["footer"]["view"] = "t3".into();
        doc["nodes"]["input"] = serde_json::json!({ "type": "input", "placeholder": "t3's log is read-only · ↓ to switch views", "mode": "disabled", "commands": [], "label": "log" });
        serde_json::json!({ "kind": "process", "id": "t3", "name": "pnpm dev", "state": "running", "age": "2m", "port": 5173,
            "items": [{ "t": "log", "text": "ready in 300ms" }, { "t": "log", "text": "GET / 200" }] })
    } else {
        doc["nodes"]["footer"]["view"] = "dir-finder-1".into();
        doc["nodes"]["input"] = serde_json::json!({ "type": "input", "placeholder": "Message dir-finder-1 · it steers the agent", "mode": "prompt", "commands": [],
            "label": "to dir-finder-1", "hint": "enter sends to dir-finder-1 · ↓ views" });
        serde_json::json!({ "kind": "agent", "id": "dir-finder-1", "name": "dir-finder-1", "state": "running", "age": "3m", "turns": 8,
            "items": [
                { "t": "brief", "text": "find the top 3 folders" },
                { "t": "tool", "name": "builtin.bash", "arg": "dir /s", "state": "ok" },
                { "t": "tool", "name": "builtin.glob", "arg": "**/*", "state": "running" },
                { "t": "text", "text": "Counting the sizes now." }
            ] })
    };
    doc["nodes"]["agent-view"] =
        serde_json::json!({ "type": "element", "el": "agentview", "props": props });
    app.apply(&frame(
        seq + 2,
        serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": doc } }),
    ));
    app
}

/// Decision 0031 §4: the view covers main's whole thread — its header
/// pinned on the top row, its thread under it, main's turn gone — the input
/// names who typing goes to, and the switcher over the footer names the view.
#[test]
fn an_agents_view_covers_the_thread_under_its_pinned_header() {
    let mut app = view_session(100, 1, false, false);
    let (lines, _) = draw_at(&mut app, 100, 24);
    let all = lines.join("\n");
    assert!(
        lines[0].starts_with("dir-finder-1 · running · 3m · 8 turns"),
        "{all}"
    );
    assert!(lines[1].starts_with("───"), "{all}");
    assert!(
        has(&lines, "> find the top 3 folders")
            && has(&lines, "dir /s")
            && has(&lines, "Counting the sizes now."),
        "{all}"
    );
    assert!(!has(&lines, "answer 0"), "main's thread is covered:\n{all}");
    assert!(
        has(&lines, "to dir-finder-1"),
        "the input names the agent:\n{all}"
    );
    assert!(
        has(&lines, "views main · dir-finder-1 · code-reviewer-1"),
        "the switcher:\n{all}"
    );
    // Typing in it is an ordinary message: the host routes it to the agent.
    app.paste("only count src");
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        [Outgoing::Submit("only count src".into())]
    );
    // 40 columns, no colour: nothing overflows, the state is a word, the
    // switcher's names keep 8 characters, the open view `›` (decision 0033).
    let mut app = view_session(40, 1, true, false);
    let (lines, _) = draw_at(&mut app, 40, 24);
    assert!(
        lines[0].starts_with("dir-finder-1 · running"),
        "{}",
        lines.join("\n")
    );
    assert!(
        has(&lines, "views main · ›dir-find · code-rev"),
        "{}",
        lines.join("\n")
    );
    assert!(lines.iter().all(|l| l.chars().count() <= 40));
}

/// Decision 0031 §4: the switcher is reached like the indicator — ↓ from the
/// input to the indicator, ↓ again to the switcher (straight there when
/// nothing runs); ←→ move, Enter switches, ↑ goes back.
#[test]
fn down_reaches_the_switcher_arrows_move_and_enter_switches() {
    let switch = |agent: &str| {
        [Outgoing::UiIntent {
            node: "tasks".into(),
            action: "view.switch".into(),
            value: serde_json::json!({ "agent": agent }),
        }]
    };
    let mut app = view_session(100, 1, false, false);
    assert!(press(&mut app, KeyCode::Down).is_empty());
    let (lines, _) = draw_at(&mut app, 100, 24);
    assert!(
        has(&lines, "↓ views"),
        "on the indicator, the way on:\n{}",
        lines.join("\n")
    );
    assert!(press(&mut app, KeyCode::Down).is_empty());
    let (lines, _) = draw_at(&mut app, 100, 24);
    assert!(
        has(&lines, "←→ move · enter switch · ↑ back"),
        "on the switcher, the footer says its keys:\n{}",
        lines.join("\n")
    );
    assert!(press(&mut app, KeyCode::Left).is_empty());
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        switch("main"),
        "back to main"
    );
    // Nothing runs: ↓ goes straight to the switcher; → wraps along it.
    let mut app = view_session(100, 0, false, false);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Right);
    assert_eq!(press(&mut app, KeyCode::Enter), switch("code-reviewer-1"));
    // ↑ gives the keys back; typing is typed.
    let mut app = view_session(100, 0, false, false);
    press(&mut app, KeyCode::Down);
    assert!(press(&mut app, KeyCode::Up).is_empty());
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(app.composer().text(), "a");
    // Without colour the open view is `›`, the cursor `[ ]` (decision 0033).
    let mut app = view_session(100, 0, true, false);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Right);
    let (lines, _) = draw_at(&mut app, 100, 24);
    assert!(
        has(&lines, "›dir-finder-1 · [code-reviewer-1]"),
        "{}",
        lines.join("\n")
    );
}

/// Decision 0033 §2: each view in the switcher is drawn in its state —
/// running plain, done green, failed red, stopped dim — the open one
/// inverse in its colour; the view's header the same. Without colour,
/// `name ✓`, `name ✗`, `name ■` and `›name`. When the host drops a finished
/// agent (its view left), the switcher does too.
#[test]
fn the_switcher_draws_each_view_in_its_state() {
    let states = |app: &mut App, seq: u64| {
        app.apply(&frame(seq, serde_json::json!({ "type": "STATE_DELTA", "delta": [
            { "op": "add", "path": "/ui/nodes/footer/views", "value": ["main", "dir-finder-1", "run-2", "bad-3", "halt-4"] },
            { "op": "add", "path": "/ui/nodes/footer/view_states", "value": { "dir-finder-1": "done", "run-2": "running", "bad-3": "failed", "halt-4": "stopped" } },
            { "op": "replace", "path": "/ui/nodes/agent-view/props/state", "value": "done" },
        ] })));
    };
    let mut app = view_session(100, 1, false, false)
        .with_theme_kind(orrery_client_ratatui::paint::ThemeKind::Ansi16);
    states(&mut app, 100);
    let (lines, buf) = draw_at(&mut app, 100, 24);
    let all = lines.join("\n");
    let row = row_of(&lines, "views main").expect("the switcher");
    let cell = |text: &str| {
        let col = lines[row]
            .find(text)
            .map(|b| lines[row][..b].chars().count())
            .unwrap_or_else(|| panic!("{text}:\n{all}"));
        buf[(u16::try_from(col).unwrap(), u16::try_from(row).unwrap())].clone()
    };
    use ratatui::style::{Color, Modifier};
    let open = cell("dir-finder-1");
    assert_eq!(open.fg, Color::Green, "done, open: green");
    assert!(
        open.modifier.contains(Modifier::REVERSED),
        "the open view is inverse"
    );
    assert_eq!(cell("run-2").fg, Color::Reset, "running: plain");
    assert_eq!(cell("bad-3").fg, Color::Red, "failed: red");
    assert_eq!(cell("halt-4").fg, Color::DarkGray, "stopped: dim");
    assert!(lines[0].starts_with("dir-finder-1 · done"), "{all}");
    let head = buf[(u16::try_from("dir-finder-1 · ".chars().count()).unwrap(), 0)].clone();
    assert_eq!(
        head.fg,
        Color::Green,
        "the header: the same state, the same colour"
    );

    let mut app = view_session(100, 1, true, false);
    states(&mut app, 100);
    let (lines, _) = draw_at(&mut app, 100, 24);
    assert!(
        has(
            &lines,
            "views main · ›dir-finder-1 ✓ · run-2 · bad-3 ✗ · halt-4 ■"
        ),
        "{}",
        lines.join("\n")
    );
    assert!(
        lines[0].starts_with("dir-finder-1 · done ✓"),
        "{}",
        lines.join("\n")
    );
    let (lines, _) = draw_at(&mut app, 40, 24);
    assert!(
        lines.iter().all(|l| l.chars().count() <= 40),
        "{}",
        lines.join("\n")
    );

    // Left for main: the host drops the finished agent, and so does the switcher.
    app.apply(&frame(
        101,
        serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/ui/nodes/footer/views", "value": ["main", "run-2"] },
        { "op": "add", "path": "/ui/nodes/footer/view_states", "value": { "run-2": "running" } },
        { "op": "remove", "path": "/ui/nodes/footer/view" },
    ] }),
    ));
    let (lines, _) = draw_at(&mut app, 100, 24);
    assert!(
        has(&lines, "views ›main · run-2") && !has(&lines, "dir-finder-1 ✓"),
        "{}",
        lines.join("\n")
    );
}

/// A process's view is its log, read-only; ↓ still reaches the switcher,
/// which is the way back.
#[test]
fn a_process_view_is_its_log_and_down_still_reaches_the_switcher() {
    let mut app = view_session(100, 0, false, true);
    let (lines, _) = draw_at(&mut app, 100, 24);
    assert!(
        lines[0].starts_with("pnpm dev · running · 2m · :5173 · log"),
        "{}",
        lines.join("\n")
    );
    assert!(has(&lines, "ready in 300ms") && has(&lines, "GET / 200"));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left);
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        [Outgoing::UiIntent {
            node: "tasks".into(),
            action: "view.switch".into(),
            value: serde_json::json!({ "agent": "main" })
        }]
    );
}

/// Typing in an agent's view goes at once while a run works — never queued
/// behind main's run: the host sends it into the agent's inbox.
#[test]
fn typing_in_an_agents_view_is_sent_at_once_while_a_run_works() {
    let mut app = view_session(100, 1, false, false);
    app.apply(&frame(
        50,
        serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "attached" }),
    ));
    app.paste("only count src");
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        [Outgoing::Submit("only count src".into())]
    );
    assert!(!has(&draw(&mut app), "queued:"));
}
