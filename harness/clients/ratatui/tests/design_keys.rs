//! The keys and effects the design gives the fullscreen elements (decision
//! 0007): the help sheet and theme picker overlays, the slash popup's
//! cursor, ctrl+c armed to quit, the consent bar's letters, a picker element
//! answered with `choose`, a selected message's actions, and what a turn that
//! ends tells the terminal.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client_ratatui::app::{App, Effect};
use orrery_client_ratatui::event::Outgoing;
use orrery_client_ratatui::paint::ThemeKind;
use orrery_client_ratatui::scrollback::lines_of;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

fn frame(seq: u64, value: serde_json::Value) -> Frame {
    let mut value = value;
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

fn doc() -> serde_json::Value {
    serde_json::json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen",
                      "children": ["banner", "thread", "overlay", "dock", "input", "footer"] },
            "banner": { "type": "banner", "name": "Orrery", "version": "0.1.0",
                        "workspace": "~/w", "trusted": true, "model": "local · m" },
            "thread": { "type": "thread" },
            "overlay": { "type": "overlay" },
            "dock": { "type": "dock" },
            "input": { "type": "input", "placeholder": "Type a message, or / for commands", "mode": "prompt",
                       "commands": [
                           { "name": "/model", "args": "[provider]", "summary": "switch model" },
                           { "name": "/mcp", "args": "", "summary": "MCP servers" },
                           { "name": "/help", "args": "", "summary": "keys and commands" }
                       ] },
            "footer": { "type": "footer", "mode": "default", "children": ["status"] },
            "status": { "type": "status", "state": "idle", "title": "ready" }
        }
    })
}

struct S {
    app: App,
    seq: u64,
}

impl S {
    fn new() -> Self {
        let mut s = S {
            app: App::new(80),
            seq: 0,
        };
        s.send(serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": doc() } }));
        s.app.advance(10_000);
        s
    }
    fn send(&mut self, v: serde_json::Value) -> Vec<Outgoing> {
        self.seq += 1;
        self.app.apply(&frame(self.seq, v))
    }
    fn key(&mut self, code: KeyCode) -> Vec<Outgoing> {
        self.app.key(KeyEvent::new(code, KeyModifiers::NONE))
    }
    fn chord(&mut self, code: KeyCode, m: KeyModifiers) -> Vec<Outgoing> {
        self.app.key(KeyEvent::new(code, m))
    }
    fn screen(&mut self) -> String {
        let mut buf = Buffer::empty(Rect::new(0, 0, 80, 32));
        self.app.draw(&mut buf);
        lines_of(&buf).join("\n")
    }
    fn turn(&mut self, run: &str, prompt: &str, answer: &str) {
        self.app.paste(prompt);
        let _ = self.key(KeyCode::Enter);
        self.send(serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": run }));
        let m = format!("m-{run}");
        self.send(serde_json::json!({ "type": "TEXT_MESSAGE_START", "messageId": m, "role": "assistant" }));
        self.send(
            serde_json::json!({ "type": "TEXT_MESSAGE_CONTENT", "messageId": m, "delta": answer }),
        );
        self.send(serde_json::json!({ "type": "TEXT_MESSAGE_END", "messageId": m }));
        self.send(serde_json::json!({ "type": "RUN_FINISHED", "threadId": "s", "runId": run }));
    }
}

#[test]
fn question_mark_opens_the_key_sheet_typing_filters_and_esc_closes() {
    let mut s = S::new();
    assert!(s.key(KeyCode::Char('?')).is_empty());
    let screen = s.screen();
    assert!(
        screen.contains("─ keys ─") && screen.contains("? or esc"),
        "the sheet is open:\n{screen}"
    );
    assert!(screen.contains("shift+enter") && screen.contains("newline"));
    assert!(
        screen.contains("type filter · esc close"),
        "the footer says its keys:\n{screen}"
    );
    let _ = s.key(KeyCode::Char('h'));
    let _ = s.key(KeyCode::Char('i'));
    let screen = s.screen();
    assert!(screen.contains("filter › hi"), "{screen}");
    assert!(
        screen.contains("history") && !screen.contains("palette"),
        "only matching keys:\n{screen}"
    );
    let _ = s.key(KeyCode::Esc);
    assert!(!s.screen().contains("─ keys ─"), "esc closes it");
    assert_eq!(s.app.composer().text(), "", "nothing reached the input");
}

#[test]
fn the_theme_picker_previews_as_you_move_and_esc_restores() {
    let mut s = S::new();
    s.app.paste("/theme");
    assert!(
        s.key(KeyCode::Enter).is_empty(),
        "the palette is this client's: nothing is sent"
    );
    let screen = s.screen();
    assert!(
        screen.contains("❯ graphite") && screen.contains("─ preview ─"),
        "{screen}"
    );
    let _ = s.key(KeyCode::Down);
    assert_eq!(
        s.app.theme_kind(),
        ThemeKind::Paper,
        "the screen redraws in the highlighted theme"
    );
    let _ = s.key(KeyCode::Down);
    let _ = s.key(KeyCode::Down);
    assert_eq!(s.app.theme_kind(), ThemeKind::Mono);
    let _ = s.key(KeyCode::Esc);
    assert_eq!(
        s.app.theme_kind(),
        ThemeKind::Graphite,
        "esc restores the one in use"
    );
    s.app.paste("/theme");
    let _ = s.key(KeyCode::Enter);
    let _ = s.key(KeyCode::Down);
    let _ = s.key(KeyCode::Enter);
    assert_eq!(s.app.theme_kind(), ThemeKind::Paper, "enter keeps it");
    assert!(s.screen().contains("theme set to paper"), "a toast says so");
}

/// Decisions 0015/0016: a theme extension registers `/theme`, so the host
/// runs it (`/theme` says the theme, `/theme toggle` switches it); the host
/// loop's watch on `theme.current` hands each value to `follow_ext_theme`;
/// ctrl+k's `ui.theme` still opens the palette picker.
#[test]
fn a_theme_extension_owns_slash_theme_and_the_client_follows_its_state() {
    let mut s = S::new();
    assert_eq!(
        s.app.ext_theme(),
        None,
        "no theme extension, nothing to follow"
    );
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/ui/nodes/input/commands/-",
          "value": { "name": "/theme", "args": "", "summary": "Say the theme · `toggle` switches light and dark" } }
    ]}));
    s.app.follow_ext_theme(Some("light".into()));
    assert_eq!(s.app.ext_theme(), Some("light"));
    s.app.paste("/theme toggle");
    assert_eq!(
        s.key(KeyCode::Enter),
        [Outgoing::Command {
            name: "theme".into(),
            args: Some("toggle".into())
        }],
        "the host runs it"
    );
    s.app.follow_ext_theme(Some("dark".into()));
    assert_eq!(s.app.ext_theme(), Some("dark"), "the change is followed");
    let _ = s.chord(KeyCode::Char('k'), KeyModifiers::CONTROL);
    for c in "ui.theme".chars() {
        let _ = s.key(KeyCode::Char(c));
    }
    assert!(s.key(KeyCode::Enter).is_empty());
    assert!(
        s.screen().contains("❯ graphite"),
        "the settings entry still opens the picker"
    );
}

/// Decision 0017: the theme extension's `light` is paper, `dark` graphite;
/// mono stays mono; a palette the person named at start is not overridden by
/// the extension's first value, only by its changes.
#[test]
fn the_theme_extension_switches_graphite_and_paper() {
    let mut s = S::new();
    assert_eq!(s.app.theme_kind(), ThemeKind::Graphite);
    s.app.follow_ext_theme(Some("light".into()));
    assert_eq!(s.app.theme_kind(), ThemeKind::Paper);
    s.app.follow_ext_theme(Some("dark".into()));
    assert_eq!(s.app.theme_kind(), ThemeKind::Graphite);

    let mut mono = App::new(80).with_theme_kind(ThemeKind::Mono);
    mono.follow_ext_theme(Some("light".into()));
    assert_eq!(
        mono.theme_kind(),
        ThemeKind::Mono,
        "mono is what the terminal can do"
    );
    let mut ansi = App::new(80).with_theme_kind(ThemeKind::Ansi16);
    ansi.follow_ext_theme(Some("light".into()));
    assert_eq!(ansi.theme_kind(), ThemeKind::Ansi16);

    let mut named = App::new(80)
        .with_theme_kind(ThemeKind::Paper)
        .with_theme_named(true);
    named.follow_ext_theme(Some("dark".into()));
    assert_eq!(
        named.theme_kind(),
        ThemeKind::Paper,
        "ORRERY_THEME wins at start"
    );
    named.follow_ext_theme(Some("light".into()));
    named.follow_ext_theme(Some("dark".into()));
    assert_eq!(
        named.theme_kind(),
        ThemeKind::Graphite,
        "a later change applies"
    );
}

/// Decision 0019: the exit names the session and the command that resumes
/// it, and a cost under a cent keeps its digits.
#[test]
fn the_exit_summary_has_the_cost_and_the_command_that_resumes() {
    let mut s = S::new();
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/ui/nodes/banner/session", "value": "0192abcd" },
        { "op": "add", "path": "/ui/nodes/footer/tokens", "value": 823 },
        { "op": "add", "path": "/ui/nodes/footer/micro_usd", "value": 834 }
    ]}));
    s.turn("t1", "hi", "hello");
    let lines = s.app.exit_summary(80).expect("a summary");
    let text: Vec<String> = lines.iter().map(|l| orrery_cells::plain(l)).collect();
    let text = text.join(
        "
",
    );
    assert!(text.contains("$0.0008 · 823 tokens"), "{text}");
    assert!(text.contains("orrery --resume 0192abcd"), "{text}");
}

/// The footer keeps a cost under a cent whole, beside the model.
#[test]
fn the_footer_shows_a_cost_under_a_cent_whole() {
    let mut s = S::new();
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/ui/nodes/footer/tokens", "value": 823 },
        { "op": "add", "path": "/ui/nodes/footer/micro_usd", "value": 834 }
    ]}));
    let screen = s.screen();
    assert!(screen.contains("823 · $0.0008  m"), "{screen}");
}

/// Decision 0020's multi-word commands: typed whole, `/agents` runs
/// `/agents`, not the `/agents create` the host happened to list first.
#[test]
fn a_command_typed_whole_runs_before_the_longer_ones_it_leads() {
    let mut s = S::new();
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/ui/nodes/input/commands/-", "value": { "name": "/agents create", "args": "", "summary": "write one" } },
        { "op": "add", "path": "/ui/nodes/input/commands/-", "value": { "name": "/agents", "args": "", "summary": "list them" } }
    ]}));
    for c in "/agents".chars() {
        let _ = s.key(KeyCode::Char(c));
    }
    assert_eq!(
        s.key(KeyCode::Enter),
        [Outgoing::Command {
            name: "agents".into(),
            args: None
        }]
    );
}

#[test]
fn the_slash_popup_moves_its_cursor_and_tab_completes_the_one_under_it() {
    let mut s = S::new();
    s.app.paste("/m");
    let screen = s.screen();
    assert!(
        screen.contains("─ commands ─") && screen.contains("tab complete"),
        "{screen}"
    );
    assert!(
        screen.contains("❯ /mcp"),
        "alphabetical: /mcp before /model\n{screen}"
    );
    let _ = s.key(KeyCode::Down);
    assert!(s.screen().contains("❯ /model"));
    let _ = s.key(KeyCode::Tab);
    assert_eq!(s.app.composer().text(), "/model ");
    assert!(
        !s.screen().contains("─ commands ─"),
        "a space closes the popup"
    );
}

/// More commands than the popup shows: they are sorted alphabetically, the
/// window follows the cursor past the sixth, and Enter runs the one under it.
#[test]
fn the_slash_popup_scrolls_to_every_command_in_alphabetical_order() {
    let mut s = S::new();
    let delta: Vec<serde_json::Value> = [
        "/zeta", "/alpha", "/kappa", "/delta", "/omega", "/beta", "/gamma",
    ]
    .iter()
    .map(|n| {
        serde_json::json!({ "op": "add", "path": "/ui/nodes/input/commands/-",
                                     "value": { "name": n, "args": "", "summary": "x" } })
    })
    .collect();
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": delta }));
    let _ = s.key(KeyCode::Char('/'));
    let screen = s.screen();
    assert!(
        screen.contains("❯ /alpha"),
        "alphabetical, /alpha first:\n{screen}"
    );
    // The host's (the doc's three and the seven above) and this client's own
    // (`/cost`, `/theme`), alphabetical.
    let names = [
        "/alpha", "/beta", "/cost", "/delta", "/gamma", "/help", "/kappa", "/mcp", "/model",
        "/omega", "/theme", "/zeta",
    ];
    let last = names.len() - 1;
    for _ in 0..last {
        let _ = s.key(KeyCode::Down);
    }
    let screen = s.screen();
    assert!(
        screen.contains(&format!("❯ {}", names[last])),
        "the last is reachable and shown:\n{screen}"
    );
    assert!(
        !screen.contains("❯ /alpha") && !screen.contains("  /alpha "),
        "the window scrolled:\n{screen}"
    );
    let bare = names[last].trim_start_matches('/').to_owned();
    assert_eq!(
        s.key(KeyCode::Enter),
        [Outgoing::Command {
            name: bare,
            args: None
        }]
    );
}

#[test]
fn ctrl_c_on_an_empty_input_arms_and_a_second_quits() {
    let mut s = S::new();
    assert!(
        s.chord(KeyCode::Char('c'), KeyModifiers::CONTROL)
            .is_empty(),
        "armed, not gone"
    );
    assert!(s.screen().contains("press ctrl+c again to quit"));
    assert_eq!(
        s.chord(KeyCode::Char('c'), KeyModifiers::CONTROL),
        [Outgoing::Exit]
    );

    let mut s = S::new();
    let _ = s.chord(KeyCode::Char('c'), KeyModifiers::CONTROL);
    s.app.advance(2_500);
    assert!(
        !s.screen().contains("press ctrl+c again"),
        "it disarms after two seconds"
    );
    assert!(
        s.chord(KeyCode::Char('c'), KeyModifiers::CONTROL)
            .is_empty(),
        "armed again, not quit"
    );
}

#[test]
fn a_second_ctrl_c_quits_while_a_run_goes_or_with_text_typed() {
    let mut s = S::new();
    s.send(serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "r1" }));
    assert!(
        !s.chord(KeyCode::Char('c'), KeyModifiers::CONTROL)
            .contains(&Outgoing::Exit),
        "the first stops the run"
    );
    assert_eq!(
        s.chord(KeyCode::Char('c'), KeyModifiers::CONTROL),
        [Outgoing::Cancel, Outgoing::Exit]
    );

    let mut s = S::new();
    s.key(KeyCode::Char('h'));
    s.key(KeyCode::Char('i'));
    assert!(
        !s.chord(KeyCode::Char('c'), KeyModifiers::CONTROL)
            .contains(&Outgoing::Exit),
        "the first clears the input"
    );
    assert_eq!(
        s.chord(KeyCode::Char('c'), KeyModifiers::CONTROL),
        [Outgoing::Exit]
    );
}

/// A Bash call the policy stops to ask about.
fn ask_consent(s: &mut S) {
    s.send(serde_json::json!({ "type": "RUN_STARTED", "threadId": "s", "runId": "r" }));
    s.send(serde_json::json!({ "type": "TOOL_CALL_START", "toolCallId": "c1", "toolCallName": "Bash" }));
    s.send(serde_json::json!({ "type": "CUSTOM", "name": "orrery.consent.request",
        "value": { "prompt": { "id": "p1", "subject": "ext:builtin", "capabilities": [], "reason": "npm test" }, "deadline_ms": 60000 } }));
    s.screen();
}

#[test]
fn the_consent_bar_answers_with_the_designs_letters() {
    use orrery_proto::ConsentAnswerKind;
    for (key, want) in [
        ('y', ConsentAnswerKind::AllowOnce),
        ('a', ConsentAnswerKind::AllowAlways),
        ('n', ConsentAnswerKind::Deny),
    ] {
        let mut s = S::new();
        ask_consent(&mut s);
        s.app.advance(500);
        let screen = s.screen();
        assert!(
            screen.contains("Allow Bash?") && screen.contains("npm test"),
            "the bar names the tool and command:\n{screen}"
        );
        assert!(
            screen.contains("y allow once")
                && screen.contains("a always")
                && screen.contains("n deny"),
            "{screen}"
        );
        assert_eq!(
            s.key(KeyCode::Char(key)),
            [Outgoing::Consent {
                prompt: "p1".into(),
                answer: want
            }]
        );
    }
    let mut s = S::new();
    ask_consent(&mut s);
    s.app.advance(500);
    let _ = s.key(KeyCode::Right);
    assert_eq!(
        s.key(KeyCode::Enter),
        [Outgoing::Consent {
            prompt: "p1".into(),
            answer: ConsentAnswerKind::AllowAlways
        }]
    );
}

fn models_element() -> serde_json::Value {
    serde_json::json!({ "type": "element", "el": "models", "props": {
        "groups": [{ "provider": "local", "status": "on this machine", "models": [
            { "id": "qwen3-coder:30b", "note": "in use" }, { "id": "qwen3:8b" } ] }],
        "selected": 0 } })
}

#[test]
fn a_picker_in_the_overlay_takes_the_keys_and_answers_with_choose() {
    let mut s = S::new();
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/ui/nodes/models", "value": models_element() },
        { "op": "add", "path": "/ui/nodes/overlay/children", "value": ["models"] }
    ]}));
    let screen = s.screen();
    assert!(
        screen.contains("─ Models ─") && screen.contains("❯ qwen3-coder:30b"),
        "{screen}"
    );
    assert_eq!(
        screen.matches("─ Models ─").count(),
        1,
        "drawn once, in the overlay"
    );
    let _ = s.key(KeyCode::Down);
    assert!(s.screen().contains("❯ qwen3:8b"));
    assert_eq!(
        s.key(KeyCode::Enter),
        [Outgoing::UiIntent {
            node: "models".into(),
            action: "choose".into(),
            value: serde_json::json!(1)
        }]
    );
    assert_eq!(
        s.key(KeyCode::Char('1')),
        [Outgoing::UiIntent {
            node: "models".into(),
            action: "choose".into(),
            value: serde_json::json!(0)
        }],
        "a number picks directly"
    );
}

#[test]
fn an_element_left_in_the_thread_is_a_record_not_a_question() {
    let mut s = S::new();
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/ui/nodes/models", "value": models_element() },
        { "op": "add", "path": "/ui/nodes/thread/children", "value": ["models"] }
    ]}));
    s.app.paste("hi");
    let _ = s.key(KeyCode::Backspace);
    let _ = s.key(KeyCode::Backspace);
    assert!(s.key(KeyCode::Down).is_empty());
    assert!(
        !s.key(KeyCode::Enter)
            .iter()
            .any(|o| matches!(o, Outgoing::UiIntent { .. })),
        "enter is not an answer to it"
    );
}

#[test]
fn a_selected_message_copies_edits_and_retries() {
    let mut s = S::new();
    s.turn("t1", "first question", "first answer");
    s.turn("t2", "second question", "second answer");
    let _ = s.chord(KeyCode::Up, KeyModifiers::SHIFT);
    let screen = s.screen();
    assert!(
        screen.contains("c copy · r retry · e edit"),
        "the actions show:\n{screen}"
    );
    let _ = s.key(KeyCode::Char('c'));
    assert!(
        s.app
            .take_effects()
            .contains(&Effect::Copy("second answer".into()))
    );
    assert!(s.screen().contains("copied 1 line"), "a toast confirms it");

    let _ = s.chord(KeyCode::Up, KeyModifiers::SHIFT);
    let _ = s.key(KeyCode::Up);
    let _ = s.key(KeyCode::Char('e'));
    assert_eq!(
        s.app.composer().text(),
        "first question",
        "e puts the prompt back in the input"
    );

    let mut s = S::new();
    s.turn("t1", "again please", "ok");
    let _ = s.chord(KeyCode::Up, KeyModifiers::SHIFT);
    assert_eq!(
        s.key(KeyCode::Char('r')),
        [Outgoing::Submit("again please".into())]
    );
}

#[test]
fn a_turn_that_ends_away_from_the_window_rings_and_says_so() {
    let mut s = S::new();
    s.app.focus(false);
    s.turn("t1", "do the thing", "done it");
    let fx = s.app.take_effects();
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::Title(t) if t.starts_with("✓ orrery — done"))),
        "{fx:?}"
    );
    assert!(fx.contains(&Effect::Bell));
    assert!(fx.iter().any(|e| matches!(e, Effect::Notify(_))));

    let mut s = S::new();
    s.turn("t1", "do the thing", "done it");
    let fx = s.app.take_effects();
    assert!(
        fx.iter().any(|e| matches!(e, Effect::Title(_))),
        "focused: the title still says so"
    );
    assert!(!fx.contains(&Effect::Bell), "but no bell: {fx:?}");
}

#[test]
fn the_outcome_line_says_what_the_host_counted() {
    let mut s = S::new();
    s.turn("t1", "count", "counted");
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/ui/turns", "value": { "t1": { "echo": "count", "ms": 112000, "tools": 9, "tokens": 41200, "micro_usd": 460000 } } }
    ]}));
    let screen = s.screen();
    assert!(
        screen.contains("✓ done · 1m 52s · 9 tools · 41.2k tok · $0.46"),
        "{screen}"
    );
}

#[test]
fn ctrl_k_opens_the_palette_filters_and_runs_what_is_picked() {
    let mut s = S::new();
    let _ = s.chord(KeyCode::Char('k'), KeyModifiers::CONTROL);
    let screen = s.screen();
    assert!(
        screen.contains("─ ctrl+k ─") && screen.contains("search commands, settings, sessions"),
        "{screen}"
    );
    assert!(
        screen.contains("commands") && screen.contains("settings") && screen.contains("ui.theme"),
        "{screen}"
    );
    for c in "mcp".chars() {
        let _ = s.key(KeyCode::Char(c));
    }
    let screen = s.screen();
    assert!(
        screen.contains("❯ /mcp") && !screen.contains("switch model"),
        "typing filters:\n{screen}"
    );
    assert_eq!(
        s.key(KeyCode::Enter),
        [Outgoing::Command {
            name: "mcp".into(),
            args: None
        }],
        "a command without arguments runs"
    );
}

#[test]
fn ctrl_r_searches_prompt_history_in_the_input() {
    let mut s = S::new();
    s.turn("t1", "add retries to the stripe webhook", "ok");
    s.turn("t2", "run the tests", "ok");
    let _ = s.chord(KeyCode::Char('r'), KeyModifiers::CONTROL);
    for c in "retr".chars() {
        let _ = s.key(KeyCode::Char(c));
    }
    let screen = s.screen();
    assert!(
        screen.contains("history › add retries to the stripe webhook"),
        "{screen}"
    );
    assert!(screen.contains("1 of 1"), "{screen}");
    let _ = s.key(KeyCode::Enter);
    assert_eq!(s.app.composer().text(), "add retries to the stripe webhook");
}

#[test]
fn slash_cost_lists_what_each_turn_cost() {
    let mut s = S::new();
    s.turn("t1", "count", "counted");
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "add", "path": "/ui/turns", "value": { "t1": { "echo": "count", "ms": 2000, "tools": 0, "tokens": 18200, "micro_usd": 210000 } } }
    ]}));
    s.app.paste("/cost");
    assert!(
        s.key(KeyCode::Enter).is_empty(),
        "the client's own command: nothing is sent"
    );
    let screen = s.screen();
    assert!(
        screen.contains("─ cost ─") && screen.contains("Usage") && screen.contains("per turn"),
        "{screen}"
    );
    assert!(
        screen.contains("1 count") && screen.contains("18.2k") && screen.contains("$0.21"),
        "{screen}"
    );
}

#[test]
fn a_big_paste_is_a_chip_and_a_huge_one_is_refused_with_what_to_do() {
    let mut s = S::new();
    let block: String = (0..30).map(|i| format!("line {i}\n")).collect();
    s.app.paste(&block);
    s.app.paste("why does this fail?");
    let screen = s.screen();
    assert!(
        screen.contains("[pasted 30 lines]") && screen.contains("why does this fail?"),
        "{screen}"
    );
    assert!(
        !screen.contains("line 29"),
        "the block itself is not drawn:\n{screen}"
    );
    assert!(
        s.app.composer().text().contains("line 29"),
        "but it is sent whole"
    );

    let mut s = S::new();
    s.app.paste(&"x".repeat(2_100_000));
    let screen = s.screen();
    assert!(
        screen.contains("over the 1 MB limit") && screen.contains("@mention it"),
        "{screen}"
    );
    assert_eq!(s.app.composer().text(), "", "nothing was inserted");
    let _ = s.key(KeyCode::Esc);
    assert!(!s.screen().contains("over the 1 MB limit"), "esc clears it");
}
