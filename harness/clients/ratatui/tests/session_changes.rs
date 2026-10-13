//! A cloud session's live changes and its container setup (platform plan 07,
//! decision 0046 §3, §6), drawn between the turn and the input.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client::conformance::{fixtures_dir, load};
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::event::Outgoing;
use orrery_client_ratatui::scrollback::lines_of;
use orrery_client_ratatui::testing::frames_of;
use orrery_client_ratatui::theme::Theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde_json::json;

fn frame(value: serde_json::Value) -> Frame {
    serde_json::from_value(value).expect("a frame")
}

fn setup(seq: u64, body: serde_json::Value) -> Frame {
    frame(json!({"seq": seq, "type": "CUSTOM", "name": "orrery.session.setup", "value": body}))
}

fn screen(app: &mut App, w: u16, h: u16) -> Vec<String> {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    app.draw(&mut buf);
    lines_of(&buf)
        .into_iter()
        .map(|l| l.trim_end().to_owned())
        .collect()
}

fn has(lines: &[String], text: &str) -> bool {
    lines.iter().any(|l| l.contains(text))
}

fn row(lines: &[String], text: &str) -> usize {
    lines
        .iter()
        .position(|l| l.contains(text))
        .unwrap_or_else(|| panic!("{text:?} is on screen:\n{}", lines.join("\n")))
}

/// The ui-changes fixture's frames, up to and including `seq`.
fn changes_frames() -> Vec<Frame> {
    let scenario = load(&fixtures_dir().join("ui-changes.jsonl")).expect("the fixture loads");
    frames_of(&scenario)
}

fn feed_to(app: &mut App, frames: &[Frame], seq: u64) {
    for f in frames.iter().filter(|f| f.seq <= seq) {
        app.apply(f);
    }
}

#[test]
fn nothing_is_drawn_before_the_first_changes_event() {
    let frames = changes_frames();
    let mut app = App::new(80);
    feed_to(&mut app, &frames, 2);
    let lines = screen(&mut app, 80, 24);
    assert!(
        !has(&lines, "changes"),
        "a plain session draws no change list:\n{}",
        lines.join("\n")
    );
    assert!(!has(&lines, "setup"), "{}", lines.join("\n"));
}

#[test]
fn changes_are_listed_above_the_input_and_follow_the_set() {
    let frames = changes_frames();
    let mut app = App::new(80);
    feed_to(&mut app, &frames, 3);
    let lines = screen(&mut app, 80, 24);
    let head = row(&lines, "± changes · 2 files  +14 −1");
    assert!(
        lines[head + 1].starts_with("  M src/a.rs") && lines[head + 1].ends_with("+2 −1"),
        "{}",
        lines[head + 1]
    );
    assert!(
        lines[head + 2].starts_with("  A new.rs") && lines[head + 2].ends_with("+12"),
        "{}",
        lines[head + 2]
    );
    assert!(
        head + 2 < row(&lines, "Type a message"),
        "the list sits above the input"
    );

    // The whole set replaces the last; a clean file drops out.
    feed_to(&mut app, &frames[3..], 4);
    let lines = screen(&mut app, 80, 24);
    assert!(
        has(&lines, "± changes · 1 file  +12"),
        "{}",
        lines.join("\n")
    );
    assert!(!has(&lines, "src/a.rs"), "{}", lines.join("\n"));
}

#[test]
fn a_pushed_pr_is_on_the_head_and_an_empty_set_says_no_changes_yet() {
    let frames = changes_frames();
    let mut app = App::new(80);
    feed_to(&mut app, &frames, 14);
    let lines = screen(&mut app, 80, 24);
    let head = row(&lines, "± changes · 1 file");
    assert!(lines[head].ends_with("pushed · PR #12"), "{}", lines[head]);

    feed_to(&mut app, &frames[14..], 15);
    let lines = screen(&mut app, 80, 24);
    let head = row(&lines, "± changes  no changes yet");
    assert!(lines[head].ends_with("pushed · PR #12"), "{}", lines[head]);
    assert!(!has(&lines, "new.rs"), "{}", lines.join("\n"));
}

#[test]
fn changes_fit_40_columns_and_mono() {
    let frames = changes_frames();
    let mut app = App::new(40).with_theme(Theme::monochrome());
    feed_to(&mut app, &frames, 3);
    let lines = screen(&mut app, 40, 20);
    assert!(lines.iter().all(|l| l.chars().count() <= 40));
    assert!(
        has(&lines, "[changes] changes · 2 files"),
        "{}",
        lines.join("\n")
    );
    assert!(has(&lines, "  M src/a.rs"), "{}", lines.join("\n"));
}

#[test]
fn a_long_change_list_is_capped_on_a_short_screen() {
    let files: Vec<_> = (0..12)
        .map(|i| json!({"path": format!("f{i}.rs"), "kind": "modified", "add": 1, "del": 0}))
        .collect();
    let mut app = App::new(80);
    app.apply(&frame(
        json!({"seq":1,"type":"CUSTOM","name":"orrery.session.changes",
        "value":{"changed":[],"files":files,"totals":{"files":12,"add":12,"del":0}}}),
    ));
    let tall = screen(&mut app, 80, 30);
    assert!(has(&tall, "  … 4 more"), "{}", tall.join("\n"));
    // 12 rows: 8 free, at most 4 of them for the list.
    let short = screen(&mut app, 80, 12);
    let head = row(&short, "± changes · 12 files");
    assert_eq!(
        short[head + 1].trim_start(),
        "M f0.rs                                                                     +1"
            .trim_start()
    );
    assert!(
        short[head + 3].contains("… 10 more"),
        "{}",
        short.join("\n")
    );
    assert!(
        short[head + 4].contains("Type a message") || short[head + 4].starts_with('╭'),
        "{}",
        short.join("\n")
    );
}

#[test]
fn setup_rows_show_until_the_first_turn_starts() {
    let mut app = App::new(80);
    app.apply(&setup(1, json!({"phase":"resolving"})));
    let lines = screen(&mut app, 80, 24);
    assert!(
        has(&lines, "● setup resolving the environment"),
        "{}",
        lines.join("\n")
    );

    app.apply(&setup(
        2,
        json!({"phase":"started","image":"orrery/universal","from_cache":false}),
    ));
    app.apply(&setup(
        3,
        json!({"phase":"install","line":"added 212 packages"}),
    ));
    let lines = screen(&mut app, 80, 24);
    let head = row(&lines, "● setup installing");
    assert_eq!(lines[head + 1], "  ⎿ added 212 packages");

    // A message typed now waits for the container: kept on screen, not lost.
    app.paste("fix the build");
    let out = app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(
        out.iter().any(|o| matches!(o, Outgoing::Submit(_))),
        "sent to the node, which queues it: {out:?}"
    );
    let lines = screen(&mut app, 80, 24);
    assert!(
        has(&lines, "queued: fix the build · runs once setup is ready"),
        "{}",
        lines.join("\n")
    );

    app.apply(&setup(
        4,
        json!({"phase":"setup","report":{"from_cache":false,"ok":true,
        "steps":[{"dir":".","cmd":"npm ci","exit_code":0}]}}),
    ));
    app.apply(&setup(5, json!({"phase":"ready"})));
    let lines = screen(&mut app, 80, 24);
    assert!(has(&lines, "● setup ready"), "{}", lines.join("\n"));

    app.apply(&frame(
        json!({"seq":6,"type":"RUN_STARTED","threadId":"s","runId":"t1"}),
    ));
    let lines = screen(&mut app, 80, 24);
    assert!(
        !has(&lines, "setup"),
        "hidden once the turn starts:\n{}",
        lines.join("\n")
    );
}

#[test]
fn a_failed_setup_stays_after_the_turn_starts() {
    let mut app = App::new(40);
    app.apply(&setup(
        1,
        json!({"phase":"starting","image":"orrery/universal"}),
    ));
    app.apply(&setup(
        2,
        json!({"phase":"failed","error":"docker: not running"}),
    ));
    app.apply(&frame(
        json!({"seq":3,"type":"RUN_STARTED","threadId":"s","runId":"t1"}),
    ));
    let lines = screen(&mut app, 40, 20);
    let head = row(&lines, "● setup failed");
    assert_eq!(lines[head + 1], "  ⎿ docker: not running");
    assert!(lines.iter().all(|l| l.chars().count() <= 40));
}

#[test]
fn the_fullscreen_layout_draws_them_between_the_thread_and_the_input() {
    let doc = json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen", "children": ["thread", "input", "footer"] },
            "thread": { "type": "thread" },
            "input": { "type": "input", "placeholder": "Say something", "mode": "prompt", "commands": [] },
            "footer": { "type": "footer", "children": ["status"] },
            "status": { "type": "status", "state": "idle", "title": "ready" }
        }
    });
    let mut app = App::new(60);
    app.apply(&frame(
        json!({"seq":1,"type":"STATE_SNAPSHOT","snapshot":{"ui":doc}}),
    ));
    app.apply(&setup(2, json!({"phase":"resolving"})));
    let lines = screen(&mut app, 60, 20);
    assert!(
        row(&lines, "● setup resolving the environment") < row(&lines, "Say something"),
        "{}",
        lines.join("\n")
    );
    app.apply(&frame(json!({"seq":3,"type":"CUSTOM","name":"orrery.session.changes",
        "value":{"changed":[],"files":[{"path":"a.rs","kind":"added","add":3,"del":0}],"totals":{"files":1,"add":3,"del":0}}})));
    let lines = screen(&mut app, 60, 20);
    let head = row(&lines, "± changes · 1 file  +3");
    assert!(
        lines[head + 1].starts_with("  A a.rs"),
        "{}",
        lines.join("\n")
    );
    assert!(
        head + 1 < row(&lines, "Say something"),
        "{}",
        lines.join("\n")
    );
}
