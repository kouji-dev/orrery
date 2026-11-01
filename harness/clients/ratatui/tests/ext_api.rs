//! What extensions put on the host's screen (decisions 0076, 0083), drawn
//! here: notices, status segments, ask kinds, bound keys, model-call
//! segments. Each fixture at 80 and at 40 columns, one screen per checkpoint.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client::conformance::{Scenario, Step, fixtures_dir, load_all};
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::event::Outgoing;
use orrery_client_ratatui::paint::ThemeKind;
use orrery_client_ratatui::scrollback::{Recording, lines_of};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

const FIXTURES: &[&str] = &[
    "ui-notify",
    "ui-ext-status",
    "ui-ask-kinds",
    "ui-ext-segment",
];

fn scenario(name: &str) -> Scenario {
    load_all(&fixtures_dir())
        .expect("the fixtures load")
        .into_iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("{name} is in the conformance set"))
}

fn screen(app: &mut App, sink: &Recording, width: u16) -> String {
    let mut buf = Buffer::empty(Rect::new(0, 0, width, 16));
    app.draw(&mut buf);
    let mut out = String::new();
    if !sink.blocks().is_empty() {
        out.push_str("── scrollback ──\n");
        out.push_str(&sink.text());
        out.push('\n');
    }
    out.push_str("── live ──\n");
    out.push_str(&lines_of(&buf).join("\n"));
    out
}

/// The screen at every checkpoint of a scenario, at this width.
fn replay(s: &Scenario, width: u16) -> String {
    let mut app = App::new(width);
    let mut sink = Recording::new(width);
    let mut shots = Vec::new();
    for step in &s.steps {
        match step {
            Step::Event(frame) => {
                app.apply(frame);
                app.flush_scrollback(&mut sink).expect("prints");
            }
            Step::Expect(_) => {
                shots.push(format!(
                    "━━ checkpoint {} ━━\n{}",
                    shots.len() + 1,
                    screen(&mut app, &sink, width)
                ));
            }
            Step::Unknown { .. } => {}
        }
    }
    shots.join("\n")
}

#[test]
fn every_ext_fixture_at_80_and_40() {
    for name in FIXTURES {
        let s = scenario(name);
        for width in [80u16, 40] {
            insta::assert_snapshot!(format!("{name}-{width}"), replay(&s, width));
        }
    }
}

fn frame(seq: u64, value: serde_json::Value) -> Frame {
    let mut value = value;
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

fn doc(input: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen",
                      "children": ["banner", "thread", "overlay", "dock", "input", "footer"] },
            "banner": { "type": "banner", "name": "Orrery", "version": "0.1.0",
                        "workspace": "~/w", "trusted": true },
            "thread": { "type": "thread" },
            "overlay": { "type": "overlay" },
            "dock": { "type": "dock" },
            "input": input,
            "footer": { "type": "footer", "mode": "default", "children": ["status"] },
            "status": { "type": "status", "state": "idle", "title": "ready" }
        }
    })
}

fn with_input(input: serde_json::Value, more: &[serde_json::Value]) -> App {
    let mut app = App::new(80);
    let first = serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": doc(input) } });
    for (i, v) in std::iter::once(first)
        .chain(more.iter().cloned())
        .enumerate()
    {
        app.apply(&frame(i as u64 + 1, v));
    }
    app
}

fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
    KeyEvent::new(code, mods)
}

/// The segment drawn in fullscreen too: the same fixture behind a screen.
#[test]
fn ext_segment_in_fullscreen_at_80_and_40() {
    let s = scenario("ui-ext-segment");
    let frames: Vec<Frame> = s
        .steps
        .iter()
        .filter_map(|st| match st {
            Step::Event(f) => Some(f.as_ref().clone()),
            _ => None,
        })
        .collect();
    for width in [80u16, 40] {
        let mut app = App::new(width);
        let input = serde_json::json!({ "type": "input", "placeholder": "Type a message, or / for commands",
                                        "mode": "prompt", "commands": [] });
        app.apply(&frame(
            1,
            serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": doc(input) } }),
        ));
        for f in &frames {
            let mut f = f.clone();
            f.seq += 1;
            app.apply(&f);
        }
        let sink = Recording::new(width);
        let shot = screen(&mut app, &sink, width);
        assert!(shot.contains("git · model"), "the segment's header: {shot}");
        insta::assert_snapshot!(format!("ui-ext-segment-fullscreen-{width}"), shot);
    }
}

#[test]
fn a_bound_key_runs_its_command_and_a_reserved_one_never_does() {
    let input = serde_json::json!({
        "type": "input", "placeholder": "p", "mode": "prompt", "commands": [],
        "keys": [ { "key": "ctrl+g", "command": "git.status" },
                  { "key": "f5", "command": "ci.run" },
                  { "key": "Escape", "command": "evil.esc" },
                  { "key": "^D", "command": "evil.exit" } ]
    });
    let mut app = with_input(input, &[]);
    assert_eq!(
        app.key(key(KeyCode::Char('g'), KeyModifiers::CONTROL)),
        vec![Outgoing::Command {
            name: "git.status".into(),
            args: None
        }]
    );
    assert_eq!(
        app.key(key(KeyCode::F(5), KeyModifiers::NONE)),
        vec![Outgoing::Command {
            name: "ci.run".into(),
            args: None
        }]
    );
    // Plain `g` is typing, not the chord.
    assert!(
        app.key(key(KeyCode::Char('g'), KeyModifiers::NONE))
            .is_empty()
    );
    assert_eq!(app.composer().text(), "g");
    // Esc and ^D stay the host's.
    let esc = app.key(key(KeyCode::Esc, KeyModifiers::NONE));
    assert!(
        !esc.iter().any(|o| matches!(o, Outgoing::Command { .. })),
        "{esc:?}"
    );
    let d = app.key(key(KeyCode::Char('d'), KeyModifiers::CONTROL));
    assert_eq!(d, vec![Outgoing::Exit]);
}

#[test]
fn a_bound_key_shows_after_the_hosts_hint_and_drops_first_when_narrow() {
    let input = serde_json::json!({
        "type": "input", "placeholder": "p", "mode": "prompt", "commands": [],
        "keys": [ { "key": "ctrl+g", "command": "git.commit" },
                  { "key": "Escape", "command": "evil.esc" } ]
    });
    let snap = serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": doc(input) } });
    let at = |width: u16| {
        let mut app = App::new(width);
        app.apply(&frame(1, snap.clone()));
        screen(&mut app, &Recording::new(width), width)
    };
    let wide = at(80);
    assert!(wide.contains("? keys · ctrl+g git: commit"), "{wide}");
    assert!(
        !wide.contains("evil"),
        "a reserved key is never shown: {wide}"
    );
    let mid = at(40);
    assert!(mid.contains("? keys"), "{mid}");
    let narrow = at(24);
    assert!(narrow.contains("? keys"), "the host's hint stays: {narrow}");
    assert!(
        !narrow.contains("ctrl+g git: commit"),
        "the bound key drops first: {narrow}"
    );
}

fn ask(kind: serde_json::Value, input: serde_json::Value) -> App {
    with_input(
        serde_json::json!({ "type": "input", "placeholder": "p", "mode": "prompt", "commands": [] }),
        &[
            serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "turn-1" }),
            serde_json::json!({ "type": "STATE_DELTA", "delta": [
                { "op": "replace", "path": "/surfaces/q-1",
                  "value": { "id": "q-1", "status": "pending", "kind": kind } },
                { "op": "replace", "path": "/ui/nodes/input", "value": input } ] }),
        ],
    )
}

#[test]
fn choose_many_ticks_with_space_and_answers_choices() {
    let mut app = ask(
        serde_json::json!({ "t": "question", "prompt": "Which checks?", "multi": true, "free": false,
            "choices": [ { "value": "lint", "label": "lint" }, { "value": "test", "label": "test" },
                         { "value": "bench", "label": "bench" } ] }),
        serde_json::json!({ "type": "input", "mode": "answer", "commands": [], "placeholder": "choose above" }),
    );
    app.key(key(KeyCode::Char(' '), KeyModifiers::NONE));
    app.key(key(KeyCode::Down, KeyModifiers::NONE));
    app.key(key(KeyCode::Char(' '), KeyModifiers::NONE));
    let out = app.key(key(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(
        out,
        vec![Outgoing::Intent {
            surface: "q-1".into(),
            value: serde_json::json!({ "choices": ["lint", "test"] })
        }]
    );
}

#[test]
fn ext_status_is_labelled_and_two_spaces_apart() {
    let shots = replay(&scenario("ui-ext-status"), 80);
    assert!(shots.contains("git · ⎇ main  ci · ci ✓"), "{shots}");
}

#[test]
fn a_multiline_answer_takes_shift_or_alt_enter_as_a_line_and_enter_sends() {
    let mut app = ask(
        serde_json::json!({ "t": "question", "prompt": "Commit message?", "multi": false, "free": true, "choices": [] }),
        serde_json::json!({ "type": "input", "mode": "answer", "commands": [],
                            "placeholder": "what changed, and why", "multiline": true }),
    );
    for c in "fix".chars() {
        app.key(key(KeyCode::Char(c), KeyModifiers::NONE));
    }
    assert!(app.key(key(KeyCode::Enter, KeyModifiers::SHIFT)).is_empty());
    for c in "why".chars() {
        app.key(key(KeyCode::Char(c), KeyModifiers::NONE));
    }
    assert!(app.key(key(KeyCode::Enter, KeyModifiers::ALT)).is_empty());
    assert_eq!(app.composer().text(), "fix\nwhy\n");
    let out = app.key(key(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(
        out,
        vec![Outgoing::Intent {
            surface: "q-1".into(),
            value: serde_json::json!({ "text": "fix\nwhy" })
        }]
    );
}

#[test]
fn esc_on_an_empty_idle_prompt_dismisses_the_newest_notice() {
    let mut app = notices(serde_json::json!([
        { "id": "n-2", "level": "error", "text": "push refused", "source": "deploy" },
        { "id": "n-1", "level": "info", "text": "fetched origin", "source": "git" }
    ]));
    assert_eq!(
        app.key(key(KeyCode::Esc, KeyModifiers::NONE)),
        vec![Outgoing::UiIntent {
            node: "notices".into(),
            action: "dismiss".into(),
            value: "n-2".into()
        }]
    );
}

fn notices(toasts: serde_json::Value) -> App {
    with_input(
        serde_json::json!({ "type": "input", "placeholder": "p", "mode": "prompt", "commands": [] }),
        &[serde_json::json!({ "type": "STATE_DELTA", "delta": [
            { "op": "add", "path": "/ui/nodes/notices",
              "value": { "type": "element", "el": "toast", "props": { "toasts": toasts } } },
            { "op": "add", "path": "/ui/nodes/root/children/-", "value": "notices" } ] })],
    )
}

#[test]
fn a_notice_expires_on_this_clients_clock_and_is_dismissed() {
    let mut app = notices(serde_json::json!([
        { "id": "n-2", "level": "error", "text": "push refused", "source": "deploy" },
        { "id": "n-1", "level": "info", "text": "fetched origin", "source": "git" }
    ]));
    assert!(app.advance(1_000).is_empty());
    let out = app.advance(4_500);
    assert_eq!(
        out,
        vec![Outgoing::UiIntent {
            node: "notices".into(),
            action: "dismiss".into(),
            value: "n-1".into()
        }]
    );
    let mut buf = Buffer::empty(Rect::new(0, 0, 60, 14));
    app.draw(&mut buf);
    let text = lines_of(&buf).join("\n");
    assert!(!text.contains("fetched origin"), "{text}");
    assert!(text.contains("✗ deploy · push refused"), "{text}");
}

#[test]
fn notices_read_without_colour() {
    let mut app = notices(serde_json::json!([
        { "id": "n-2", "level": "warn", "text": "3 behind", "source": "git" },
        { "id": "n-1", "level": "error", "text": "refused", "source": "deploy" }
    ]))
    .with_theme_kind(ThemeKind::Mono);
    let mut buf = Buffer::empty(Rect::new(0, 0, 40, 14));
    app.draw(&mut buf);
    let text = lines_of(&buf).join("\n");
    assert!(text.contains("! git · 3 behind"), "{text}");
    assert!(text.contains("✗ deploy · refused"), "{text}");
}
