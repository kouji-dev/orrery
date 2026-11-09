//! Plan 42 W3.3 (decision 0093): the client as a library. A registered
//! component draws its kind, inline and in the full screen; an unknown kind
//! keeps the fallback; and a placed component that is typing gets its keys.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::event::Outgoing;
use orrery_client_ratatui::scrollback::lines_of;
use orrery_client_ratatui::theme::Theme;
use orrery_client_ratatui::{Client, components, widgets};
use orrery_proto::{Surface, SurfaceKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use serde_json::{Value, json};

/// One registry per process: every test registers the same, idempotently.
fn gantt() {
    Client::builder()
        .component("acme.gantt", |props: &Value, _w: u16| {
            let n = props["tasks"].as_array().map_or(0, Vec::len);
            vec![Line::from(format!("GANTT {n} tasks"))]
        })
        // Red, and as wide as the width it is given: shows both in a box.
        .component("acme.bar", |_: &Value, w: u16| {
            vec![Line::from(Span::styled(
                format!("{w:<3}{}", "#".repeat(usize::from(w))),
                Style::default().fg(Color::Rgb(255, 0, 0)),
            ))]
        })
        .build()
        .expect("a namespaced kind registers");
}

fn custom(kind: &str) -> Surface {
    Surface::new(SurfaceKind::Custom {
        kind: kind.into(),
        payload: json!({"tasks": [{"name": "build"}, {"name": "ship"}]}),
        fallback: Some(Box::new(Surface::new(SurfaceKind::Text {
            value: "the fallback".into(),
            style: None,
        }))),
    })
}

fn inline(surface: &Surface) -> String {
    let h = widgets::measure(surface, 40).max(1);
    let mut buf = Buffer::empty(Rect::new(0, 0, 40, h));
    widgets::render(surface, buf.area, &mut buf, &Theme::default());
    lines_of(&buf).join("\n")
}

#[test]
fn the_builder_registers_and_draws_a_custom_kind() {
    gantt();
    assert!(components::has("acme.gantt"));
    let s = inline(&custom("acme.gantt"));
    assert!(s.contains("GANTT 2 tasks"), "{s}");
    assert!(
        !s.contains("the fallback"),
        "a drawn kind is not a stand-in: {s}"
    );
}

#[test]
fn an_unknown_kind_falls_back() {
    gantt();
    let s = inline(&custom("other.thing"));
    assert!(
        s.contains("<other.thing>") && s.contains("the fallback"),
        "{s}"
    );
}

#[test]
fn a_kind_that_is_not_an_element_id_is_refused_with_the_fix() {
    let e = Client::builder()
        .component("gantt", |_: &Value, _: u16| Vec::new())
        .build()
        .expect_err("not namespaced");
    assert!(e.contains("<ext>.<name>"), "{e}");
}

#[test]
fn the_fixture_probe_counts_a_registered_kind_as_drawn() {
    gantt();
    assert!(orrery_client_ratatui::client::probe_case("acme.gantt", &json!({"tasks": []})).is_ok());
    assert!(orrery_client_ratatui::client::probe_case("other.thing", &json!({})).is_err());
}

fn frame(seq: u64, mut value: Value) -> Frame {
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

/// One component placed in the right pane at 120 columns.
fn placed(structure: Value) -> App {
    let ui = json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen", "children": ["thread", "dock", "input", "footer"], "right": ["p"] },
            "thread": { "type": "thread" },
            "dock": { "type": "dock" },
            "input": { "type": "input", "placeholder": "Say something", "mode": "prompt" },
            "footer": { "type": "footer" },
            "p": { "type": "component", "component": "acme.panel", "data": "/data/acme/plan" }
        },
        "placed": { "p": { "id": "plan", "placement": "pane.right", "owner": "ext:acme", "title": "Plan" } },
        "components": { "acme.panel": structure }
    });
    let mut app = App::new(120);
    app.apply(&frame(
        1,
        json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": ui } }),
    ));
    app.advance(10_000);
    app
}

fn screen(app: &mut App) -> String {
    let mut buf = Buffer::empty(Rect::new(0, 0, 120, 30));
    app.draw(&mut buf);
    lines_of(&buf).join("\n")
}

#[test]
fn a_placed_custom_node_draws_its_component_in_the_full_screen() {
    gantt();
    // A component outside our catalog, with a fallback from it (decision 0123 §7).
    let node = |kind: &str| {
        json!({"catalogId": orrery_proto::a2ui::CATALOG_ID, "components": [
            {"id": "root", "component": kind, "tasks": [{"name": "build"}],
             "metadata": {"extensions": {"dev_getorrery": {"fallback": "fb"}}}},
            {"id": "fb", "component": "Text", "text": "the fallback"}]})
    };
    let s = screen(&mut placed(node("acme.gantt")));
    assert!(
        s.contains("GANTT 1 tasks") && !s.contains("the fallback"),
        "{s}"
    );
    let s = screen(&mut placed(node("other.thing")));
    assert!(
        s.contains("the fallback"),
        "an unknown kind keeps the fallback: {s}"
    );
}

fn press(app: &mut App, code: KeyCode, mods: KeyModifiers) -> Vec<Outgoing> {
    app.key(KeyEvent::new(code, mods))
}

#[test]
fn typing_keys_reach_the_component_and_a_press_reads_them() {
    let mut app = placed(
        json!({"catalogId": orrery_proto::a2ui::CATALOG_ID, "components": [
            {"id": "root", "component": "Column", "children": ["body", "send"]},
            {"id": "body", "component": "TextField", "label": "Note", "variant": "longText", "value": {"@path": "/body"}},
            {"id": "send", "component": "Button", "child": "send_l",
             "action": {"event": {"name": "note", "context": {"body": {"@path": "/body"}}}}},
            {"id": "send_l", "component": "Text", "text": "Send"}]}),
    );
    screen(&mut app);
    let none = KeyModifiers::NONE;
    assert!(press(&mut app, KeyCode::F(6), none).is_empty());
    // Enter starts typing; `h`, `j` and Space are text now, not moves.
    assert!(press(&mut app, KeyCode::Enter, none).is_empty());
    for c in ['h', 'j', ' ', 'x'] {
        assert!(
            press(&mut app, KeyCode::Char(c), none).is_empty(),
            "{c} is typed, not a key"
        );
    }
    assert!(press(&mut app, KeyCode::Backspace, none).is_empty());
    // Shift+Enter is a newline, as in the prompt; Enter, the submit chord,
    // leaves typing: the text stays in the client until a button is pressed.
    assert!(press(&mut app, KeyCode::Enter, KeyModifiers::SHIFT).is_empty());
    assert!(press(&mut app, KeyCode::Char('k'), none).is_empty());
    assert!(
        press(&mut app, KeyCode::Enter, none).is_empty(),
        "nothing is sent by typing"
    );
    assert!(press(&mut app, KeyCode::Tab, none).is_empty());
    assert_eq!(
        press(&mut app, KeyCode::Enter, none),
        vec![Outgoing::UiIntent {
            node: "p".into(),
            action: "note".into(),
            value: json!({"sourceComponentId": "send", "context": {"body": "hj 
k"}})
        }],
        "the press reads what was typed (decision 0122 §4)"
    );
}

#[test]
fn esc_leaves_typing_before_it_dismisses() {
    let mut app = placed(
        json!({"catalogId": orrery_proto::a2ui::CATALOG_ID, "components": [
            {"id": "root", "component": "Column", "children": ["body", "send"]},
            {"id": "body", "component": "TextField", "label": "Note", "variant": "longText", "value": {"@path": "/body"}},
            {"id": "send", "component": "Button", "child": "send_l",
             "action": {"event": {"name": "note", "context": {"body": {"@path": "/body"}}}}},
            {"id": "send_l", "component": "Text", "text": "Send"}]}),
    );
    screen(&mut app);
    let none = KeyModifiers::NONE;
    press(&mut app, KeyCode::F(6), none);
    press(&mut app, KeyCode::Enter, none);
    press(&mut app, KeyCode::Char('a'), none);
    press(&mut app, KeyCode::Esc, none);
    assert!(
        screen(&mut app).contains("Plan"),
        "the first Esc only left typing"
    );
    press(&mut app, KeyCode::Esc, none);
    assert!(
        !screen(&mut app).contains("Plan"),
        "the second Esc dismissed the pane"
    );
}

#[test]
fn a_component_in_a_box_draws_at_its_own_width_and_keeps_its_colours() {
    gantt();
    let mut app = placed(
        json!({"catalogId": orrery_proto::a2ui::CATALOG_ID, "components": [
            {"id": "root", "component": "Card", "title": "Bars", "child": "bar"},
            {"id": "bar", "component": "acme.bar",
             "metadata": {"extensions": {"dev_getorrery": {"fallback": "fb"}}}},
            {"id": "fb", "component": "Text", "text": "no bar"}]}),
    );
    let mut buf = Buffer::empty(Rect::new(0, 0, 120, 30));
    app.draw(&mut buf);
    let rows = lines_of(&buf);
    let (y, row) = rows
        .iter()
        .enumerate()
        .find(|(_, r)| r.contains("###"))
        .unwrap_or_else(|| {
            panic!(
                "the bar is drawn: {}",
                rows.join(
                    "
"
                )
            )
        });
    // The pane's body is 28 wide; the box leaves its child 4 fewer, and the
    // component, drawn at that width, is cut with `…`.
    let x = row.find('#').expect("the bar");
    let w: usize = row[..x]
        .split_whitespace()
        .last()
        .and_then(|n| n.parse().ok())
        .expect("the width it was given");
    assert!(
        w <= 24,
        "drawn at the box's inner width, not the pane's: {row}"
    );
    assert!(row.contains("#…"), "{row}");
    let col = u16::try_from(row[..x].chars().count()).unwrap();
    assert_eq!(
        buf[(col, u16::try_from(y).unwrap())].fg,
        Color::Rgb(255, 0, 0),
        "its colour is kept"
    );
}
