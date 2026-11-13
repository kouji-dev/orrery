//! `/extensions` in the overlay (plan 39 T3.5, decision 0100 §1): one list of
//! every extension, installed or not. Tab asks for the next filter, `/` and
//! typing send the search, `r` retries the list, `p` asks for the processes,
//! Enter for a row's details, Esc to close (the host backs out of a detail
//! and the search first). Every state of the board (H2·40, read-only for
//! now) is drawn from the shared props fixture at 80, 40 and 40 without
//! colour: the snapshots Ink's `extensions.test.tsx` is held to.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_cells::{len, plain};
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::event::Outgoing;
use orrery_client_ratatui::scrollback::lines_of;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde_json::Value;

fn frame(seq: u64, value: Value) -> Frame {
    let mut value = value;
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

/// The board's props: `{ base, states }`, merged shallowly.
fn fixture() -> Value {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../conformance/design/props/extensions.json");
    serde_json::from_str(&std::fs::read_to_string(&file).expect("the props fixture")).expect("JSON")
}

fn state(name: &str) -> Value {
    let f = fixture();
    let mut p = f["base"].as_object().cloned().expect("base");
    for (k, v) in f["states"][name]
        .as_object()
        .unwrap_or_else(|| panic!("no state {name}"))
    {
        p.insert(k.clone(), v.clone());
    }
    Value::Object(p)
}

fn doc(props: Value) -> Value {
    serde_json::json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen",
                      "children": ["banner", "thread", "overlay", "dock", "input", "footer"] },
            "banner": { "type": "banner", "name": "Orrery", "version": "0.1.0",
                        "workspace": "~/w", "trusted": true, "model": "local · m" },
            "thread": { "type": "thread" },
            "overlay": { "type": "overlay", "children": ["extensions"] },
            "dock": { "type": "dock" },
            "input": { "type": "input", "placeholder": "Type a message, or / for commands", "mode": "prompt", "commands": [] },
            "footer": { "type": "footer", "mode": "default", "children": ["status"] },
            "status": { "type": "status", "state": "idle", "title": "ready" },
            "extensions": { "type": "element", "el": "extensions", "props": props }
        }
    })
}

struct S {
    app: App,
    seq: u64,
}

impl S {
    fn new(cols: u16, props: Value) -> Self {
        let mut s = S {
            app: App::new(cols),
            seq: 0,
        };
        s.send(serde_json::json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": doc(props) } }));
        s.app.advance(10_000);
        s
    }
    fn send(&mut self, v: Value) -> Vec<Outgoing> {
        self.seq += 1;
        self.app.apply(&frame(self.seq, v))
    }
    fn props(&mut self, props: Value) {
        self.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
            { "op": "replace", "path": "/ui/nodes/extensions/props", "value": props }
        ]}));
    }
    fn key(&mut self, code: KeyCode) -> Vec<Outgoing> {
        self.app.key(KeyEvent::new(code, KeyModifiers::NONE))
    }
    fn screen(&mut self, cols: u16) -> String {
        let mut buf = Buffer::empty(Rect::new(0, 0, cols, 40));
        self.app.draw(&mut buf);
        lines_of(&buf).join("\n")
    }
}

fn intent(action: &str, value: Value) -> Outgoing {
    Outgoing::UiIntent {
        node: "extensions".into(),
        action: action.into(),
        value,
    }
}

/// The element alone at 80, 40 and 40 without colour, one text: what the
/// overlay draws, and what Ink must draw the same.
fn three(props: &Value) -> String {
    let mut out = String::new();
    for (w, m) in [(80, false), (40, false), (40, true)] {
        out.push_str(&format!("── {w}{} ──\n", if m { " mono" } else { "" }));
        for item in orrery_cells::el::render("extensions", props.clone(), w, m).expect("it draws") {
            if let orrery_cells::Item::Line(l) = item {
                assert!(len(&l) <= w, "a row runs past {w}: {}", plain(&l));
                out.push_str(plain(&l).trim_end());
                out.push('\n');
            }
        }
    }
    if cfg!(not(windows)) {
        out = out
            .replace("~/.orrery/extensions", "~\\.orrery\\extensions")
            .replace(".orrery/extensions", ".orrery\\extensions");
    }
    out
}

/// Every state of board H2·40 the read-only list draws.
#[test]
fn every_state_of_the_board_draws() {
    let f = fixture();
    for name in f["states"].as_object().expect("states").keys() {
        insta::assert_snapshot!(
            format!("extensions-{}", name.replace(' ', "-")),
            three(&state(name))
        );
    }
}

/// The list draws in the overlay: the filters, the marks, the subtitles.
#[test]
fn the_list_draws_in_the_overlay() {
    let mut s = S::new(80, state("default"));
    let screen = s.screen(80);
    assert!(
        screen.contains("All 10") && screen.contains("Updates 2"),
        "{screen}"
    );
    assert!(
        screen.contains("↑ ci-watch") && screen.contains("○ jira"),
        "{screen}"
    );
    assert!(screen.contains("comes with Orrery"), "{screen}");
}

/// Tab asks for the next filter by name; `r` retries the list; `p` the processes; Enter a row; Esc closes.
#[test]
fn the_keys_ask_the_host() {
    let mut s = S::new(80, state("default"));
    assert_eq!(
        s.key(KeyCode::Tab),
        [intent("filter", serde_json::json!("installed"))]
    );
    assert_eq!(s.key(KeyCode::Char('r')), [intent("retry", Value::Null)]);
    assert_eq!(
        s.key(KeyCode::Enter),
        [intent("choose", serde_json::json!(0))]
    );
    assert_eq!(s.key(KeyCode::Char('p')), [intent("view", Value::Null)]);
    s.props(state("processes"));
    assert!(s.screen(80).contains("Processes 2"), "{}", s.screen(80));
    assert_eq!(
        s.key(KeyCode::Tab),
        [],
        "Tab on the processes is swallowed, never completion"
    );
    assert_eq!(s.key(KeyCode::Esc), [intent("close", Value::Null)]);
}

/// ↑ from the first row is the search box: every printable key types (`p`,
/// Space, `i`, `j`, `k` included) and sends the whole query; Backspace too;
/// ←→ there never switch the filter; Esc empties the search, a second Esc
/// gives the list the keys back (decision 0107 §3); after it, `p` is the
/// processes again, and `/` on the list is nothing.
#[test]
fn the_search_box_types_and_esc_leaves_it() {
    let mut s = S::new(80, state("default"));
    assert_eq!(s.key(KeyCode::Char('/')), [], "no key opens the search");
    assert_eq!(s.key(KeyCode::Up), []);
    let mut q = String::new();
    for c in ['m', 'c', 'p', ' ', 'i', 'j', 'k'] {
        q.push(c);
        assert_eq!(
            s.key(KeyCode::Char(c)),
            [intent("search", serde_json::json!(q))]
        );
    }
    assert_eq!(s.key(KeyCode::Left), [], "←→ in the box: not the filter");
    assert_eq!(s.key(KeyCode::Right), []);
    for _ in 0..4 {
        s.key(KeyCode::Backspace);
    }
    assert_eq!(
        s.key(KeyCode::Backspace),
        [intent("search", serde_json::json!("mc"))]
    );
    s.props(state("search"));
    assert!(
        s.screen(80).contains("│ mcp") && s.screen(80).contains("1 of 10"),
        "{}",
        s.screen(80)
    );
    assert_eq!(
        s.key(KeyCode::Esc),
        [intent("search", serde_json::json!(""))]
    );
    assert_eq!(s.key(KeyCode::Esc), []);
    s.props(state("default"));
    assert_eq!(s.key(KeyCode::Char('p')), [intent("view", Value::Null)]);
}

/// At 40 columns the list keeps every row within the width, in the overlay.
#[test]
fn forty_columns_fit_in_the_overlay() {
    let mut s = S::new(40, state("default"));
    let screen = s.screen(40);
    assert!(
        screen.contains("ci-watch") && screen.contains("All 10"),
        "{screen}"
    );
    assert!(screen.lines().all(|l| l.chars().count() <= 40), "{screen}");
}

/// The details: the facts, and Esc names the way back.
#[test]
fn the_details_draw_and_name_the_way_back() {
    let mut s = S::new(80, state("details"));
    let screen = s.screen(80);
    assert!(
        screen.contains("jira") && screen.contains("esc back"),
        "{screen}"
    );
    assert!(
        screen.contains("0.4.2 · by example · not installed"),
        "{screen}"
    );
}

/// More rows than the screen has (the ConPTY bug: 19 installed + 2 listed at
/// 80x36): the default rows twice, the cursor mid-list. Ink builds the same.
fn overflow() -> Value {
    let mut p = state("default");
    let rows = p["rows"].as_array().cloned().expect("rows");
    p["rows"] = Value::Array([rows.clone(), rows].concat());
    p["cursor"] = 10.into();
    p
}

/// Overflow at 20 rows: the head, totals and keys stay; the rows are a
/// window around the cursor with `N more above` and `N more below`.
#[test]
fn overflow_windows_the_rows() {
    let mut p = overflow();
    p["height"] = 20.into();
    insta::assert_snapshot!("extensions-overflow", three(&p));
}

/// In the overlay at 80x24: the totals and the keys are on screen, the rows
/// windowed; ↓ moves the cursor and the window follows it.
#[test]
fn the_overlay_windows_to_the_screen_and_scrolls() {
    // The host sends no cursor: the client's starts on the first row.
    let mut p = overflow();
    p.as_object_mut().expect("props").remove("cursor");
    let mut s = S::new(80, p);
    let draw = |s: &mut S| {
        let mut buf = Buffer::empty(Rect::new(0, 0, 80, 24));
        s.app.draw(&mut buf);
        lines_of(&buf).join("\n")
    };
    let screen = draw(&mut s);
    assert!(
        screen.contains("Extensions") && screen.contains("10 listed · 6 installed"),
        "{screen}"
    );
    assert!(screen.contains("p processes"), "the keys stay: {screen}");
    let more = |s: &str, side: &str| {
        s.lines()
            .any(|l| l.trim_end().ends_with(&format!(" more {side}")))
    };
    assert!(
        more(&screen, "below") && !more(&screen, "above"),
        "{screen}"
    );
    for _ in 0..12 {
        s.key(KeyCode::Down);
    }
    let after = draw(&mut s);
    assert!(
        after.contains("❯") && more(&after, "above"),
        "the window follows the cursor: {after}"
    );
    assert!(
        after.contains("10 listed · 6 installed") && after.contains("p processes"),
        "{after}"
    );
}

/// ← → send the previous and next filter by name, wrapping (decision 0107 §5).
#[test]
fn left_and_right_send_the_filter_by_name() {
    let mut s = S::new(80, state("default"));
    assert_eq!(
        s.key(KeyCode::Right),
        [intent("filter", serde_json::json!("installed"))]
    );
    assert_eq!(
        s.key(KeyCode::Left),
        [intent("filter", serde_json::json!("updates"))],
        "← from all wraps to updates"
    );
    s.props(state("filter updates"));
    assert_eq!(
        s.key(KeyCode::Right),
        [intent("filter", serde_json::json!("all"))]
    );
    assert_eq!(
        s.key(KeyCode::Left),
        [intent("filter", serde_json::json!("installed"))]
    );
}

/// Top to bottom: the filters, the search box, the list. ↑ on the first row
/// goes to the search box, ↑ again to the filters (led by `❯`), ↓ back down.
#[test]
fn up_from_the_first_row_moves_the_focus() {
    let mut s = S::new(80, state("default"));
    let filters = |s: &mut S| {
        s.screen(80)
            .lines()
            .find(|l| l.contains("All 10"))
            .unwrap_or_default()
            .trim_start()
            .starts_with("❯")
    };
    assert_eq!(s.key(KeyCode::Up), []);
    assert!(!filters(&mut s), "{}", s.screen(80));
    assert_eq!(
        s.key(KeyCode::Char('g')),
        [intent("search", serde_json::json!("g"))],
        "the search box types"
    );
    assert_eq!(s.key(KeyCode::Up), []);
    assert!(filters(&mut s), "{}", s.screen(80));
    assert_eq!(s.key(KeyCode::Char('g')), [], "the filters do not type");
    assert_eq!(s.key(KeyCode::Down), []);
    assert_eq!(
        s.key(KeyCode::Char('i')),
        [intent("search", serde_json::json!("gi"))],
        "↓ from the filters is the box"
    );
    assert_eq!(s.key(KeyCode::Down), []);
    assert_eq!(
        s.key(KeyCode::Down),
        [],
        "the list has the keys again: ↓ moves the cursor"
    );
    assert_eq!(s.key(KeyCode::Up), []);
    assert_eq!(s.key(KeyCode::Up), []);
    assert_eq!(s.key(KeyCode::Up), []);
    assert!(filters(&mut s), "{}", s.screen(80));
    assert_eq!(
        s.key(KeyCode::Enter),
        [],
        "Enter on the filters is the list"
    );
    assert_eq!(
        s.key(KeyCode::Enter),
        [intent("choose", serde_json::json!(0))]
    );
}

/// Space marks the row under the cursor (✓ on screen); `i` sends `act` with
/// the marked ids, in the order marked; without marks, the row's id.
#[test]
fn space_marks_and_i_acts_on_the_marks() {
    let mut s = S::new(80, state("default"));
    assert_eq!(s.key(KeyCode::Char(' ')), []);
    s.key(KeyCode::Down);
    s.key(KeyCode::Down);
    assert_eq!(s.key(KeyCode::Char(' ')), []);
    assert!(s.screen(80).contains("✓ ↑ ci-watch"), "{}", s.screen(80));
    assert_eq!(
        s.key(KeyCode::Char('i')),
        [intent(
            "act",
            serde_json::json!({ "do": "install", "ids": ["ci-watch", "anthropic"] })
        )]
    );
    assert!(
        !s.screen(80).contains("✓ ↑ ci-watch"),
        "the marks are spent"
    );
    assert_eq!(
        s.key(KeyCode::Char('x')),
        [intent(
            "act",
            serde_json::json!({ "do": "remove", "ids": ["anthropic"] })
        )]
    );
}

/// Esc on the list drops the marks first, then asks to close.
#[test]
fn esc_drops_the_marks_then_closes() {
    let mut s = S::new(80, state("default"));
    s.key(KeyCode::Char(' '));
    assert!(s.screen(80).contains("✓ ↑ ci-watch"), "{}", s.screen(80));
    assert_eq!(s.key(KeyCode::Esc), []);
    assert!(!s.screen(80).contains("✓ ↑ ci-watch"), "{}", s.screen(80));
    assert_eq!(s.key(KeyCode::Esc), [intent("close", Value::Null)]);
}

/// Props an element cannot read (here `rows` is not a list) draw the error;
/// they never trap the keyboard: typing reaches the input, Esc asks to close.
#[test]
fn bad_props_never_trap_the_keyboard() {
    let mut s = S::new(
        80,
        serde_json::json!({ "view": "extensions", "rows": "bad", "summary": 3 }),
    );
    assert!(s.screen(80).contains("do not fit"), "{}", s.screen(80));
    for c in ['h', 'i', ' ', 'j'] {
        s.key(KeyCode::Char(c));
    }
    let screen = s.screen(80);
    assert_eq!(s.app.composer().text(), "hi j", "{screen}");
    assert_eq!(s.key(KeyCode::Esc), [intent("close", Value::Null)]);
}

/// The person's flow: Space toggles a mark, Enter opens a row's details, `i`
/// with marks sends one `act` with every marked id (the marks are spent), and
/// a batch where one fails draws the others done, with the fix.
#[test]
fn mark_open_act_and_a_batch_with_one_failure() {
    let mut s = S::new(80, state("default"));
    s.key(KeyCode::Char(' '));
    s.key(KeyCode::Char(' '));
    assert!(!s.screen(80).contains("✓ ↑ ci-watch"), "Space toggles");
    s.key(KeyCode::Char(' '));
    s.key(KeyCode::Down);
    s.key(KeyCode::Char(' '));
    assert_eq!(
        s.key(KeyCode::Enter),
        [intent("choose", serde_json::json!(1))]
    );
    assert_eq!(
        s.key(KeyCode::Char('i')),
        [intent(
            "act",
            serde_json::json!({ "do": "install", "ids": ["ci-watch", "mail"] })
        )]
    );
    let mut p = state("default");
    p["batch"] = serde_json::json!({ "items": [
        { "id": "ci-watch", "step": "installed", "state": "done", "fix": null },
        { "id": "mail", "step": "verify", "state": "failed", "fix": "The checksum differs: r retries the list." },
        { "id": "anthropic", "step": "installed", "state": "done", "fix": null }
    ], "summary": null });
    s.props(p);
    let screen = s.screen(80);
    assert!(!screen.contains("do not fit"), "{screen}");
    assert!(screen.contains("✓ ci-watch · installed"), "{screen}");
    assert!(screen.contains("✓ anthropic · installed"), "{screen}");
    assert!(screen.contains("✗ mail · verify"), "{screen}");
    assert!(screen.contains("The checksum differs"), "{screen}");
    assert!(
        !screen.contains("✓ ↑ ci-watch"),
        "the marks are spent: {screen}"
    );
}

/// `i` with the list open: the host runs the batch and asks one consent
/// (`ask_consent` → `Flows::ask_kind`: a pending `question` surface, the
/// status `waiting`, the input in answer mode) while the overlay stays.
/// The question is on screen, its keys answer it, and after it the list
/// is back and the input types.
#[test]
fn a_consent_over_the_open_list_is_seen_and_answered() {
    let mut s = S::new(80, state("default"));
    s.key(KeyCode::Down);
    s.key(KeyCode::Down);
    assert_eq!(
        s.key(KeyCode::Char('i')),
        [intent(
            "act",
            serde_json::json!({ "do": "install", "ids": ["anthropic"] })
        )]
    );
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "replace", "path": "/surfaces/ask-1", "value": {
            "id": "ask-1", "status": "pending",
            "kind": { "t": "question", "prompt": "Install 1 extension? It asks for:\n  anthropic 0.3.0: network", "multi": false, "free": false,
                      "choices": [ { "value": "Install", "label": "Install" }, { "value": "Cancel", "label": "Cancel" } ] } } },
        { "op": "replace", "path": "/ui/nodes/status/props/state", "value": "waiting" },
        { "op": "replace", "path": "/ui/nodes/input/mode", "value": "answer" }
    ]}));
    let screen = s.screen(80);
    assert!(
        screen.contains("Install 1 extension?"),
        "the question is seen: {screen}"
    );
    assert!(screen.contains("Cancel"), "{screen}");
    assert_eq!(
        s.key(KeyCode::Enter),
        [Outgoing::Intent {
            surface: "ask-1".into(),
            value: serde_json::json!({ "choice": "Install" })
        }],
        "Enter answers the question, not the list"
    );
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "replace", "path": "/surfaces/ask-1/status", "value": "done" },
        { "op": "replace", "path": "/ui/nodes/status/props/state", "value": "idle" },
        { "op": "replace", "path": "/ui/nodes/input/mode", "value": "prompt" }
    ]}));
    let screen = s.screen(80);
    assert!(screen.contains("All 10"), "the list is back: {screen}");
    assert_eq!(s.key(KeyCode::Esc), [intent("close", Value::Null)]);
    s.send(serde_json::json!({ "type": "STATE_DELTA", "delta": [
        { "op": "replace", "path": "/ui/nodes/overlay/children", "value": [] }
    ]}));
    s.key(KeyCode::Char('h'));
    s.key(KeyCode::Char('i'));
    assert_eq!(s.app.composer().text(), "hi", "the input types");
}
