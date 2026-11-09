//! Mods in ratatui (decision 0124): several surfaces in one pane are tabs, text
//! an extension staged goes in the composer once per seq, and an `after.tool`
//! surface draws under the tool rows its `match` names, from `/site`.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use orrery_agui::Frame;
use orrery_client::conformance::{fixtures_dir, load};
use orrery_client_ratatui::app::App;
use orrery_client_ratatui::scrollback::lines_of;
use orrery_client_ratatui::testing::frames_of;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde_json::{Value, json};

fn frame(seq: u64, mut value: Value) -> Frame {
    value["seq"] = seq.into();
    serde_json::from_value(value).expect("a frame")
}

/// `(id, placement, title, match, components)` placed by `ext:<id>`, over the
/// full-screen layout; `input` is laid over the input node.
fn app(list: &[(&str, &str, &str, Option<&str>, Value)], input: Value, after: &[Frame]) -> App {
    let mut nodes = json!({
        "root": { "type": "layout", "mode": "fullscreen", "children": ["thread", "dock", "input", "footer"], "right": [] },
        "thread": { "type": "thread" },
        "dock": { "type": "dock" },
        "input": { "type": "input", "placeholder": "Say something", "mode": "prompt" },
        "footer": { "type": "footer" }
    });
    let (mut placed, mut components, mut right) = (json!({}), json!({}), Vec::new());
    for (id, place, title, matches, comps) in list {
        let node = format!("placed:ext:{id}:{id}");
        let name = format!("ext:{id}#{id}");
        nodes[&node] = json!({ "type": "component", "component": name, "data": format!("/data/ext:{id}/{id}") });
        placed[&node] = json!({ "id": id, "placement": place, "owner": format!("ext:{id}"), "title": title, "match": matches });
        components[&name] =
            json!({ "catalogId": orrery_proto::a2ui::CATALOG_ID, "components": comps });
        if *place == "pane.right" {
            right.push(node);
        }
    }
    nodes["root"]["right"] = json!(right);
    if let (Some(n), Value::Object(over)) = (nodes["input"].as_object_mut(), input) {
        n.extend(over);
    }
    let ui = json!({ "root": "root", "nodes": nodes, "placed": placed, "components": components });
    let mut app = App::new(120);
    app.apply(&frame(
        1,
        json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": ui } }),
    ));
    for f in after {
        app.apply(f);
    }
    app.advance(10_000);
    app
}

fn text(t: &str) -> Value {
    json!([{ "id": "root", "component": "Text", "text": t }])
}

fn screen(app: &mut App, h: u16) -> String {
    let mut buf = Buffer::empty(Rect::new(0, 0, 120, h));
    app.draw(&mut buf);
    lines_of(&buf).join("\n")
}

#[test]
fn several_surfaces_in_one_pane_are_tabs_and_f6_switches_them() {
    let mut app = app(
        &[
            ("runs", "pane.right", "Runs", None, text("the runs body")),
            ("prs", "pane.right", "PRs", None, text("the prs body")),
        ],
        json!({}),
        &[],
    );
    let s = screen(&mut app, 30);
    assert!(
        s.contains("Runs") && s.contains("PRs"),
        "both tabs are named: {s}"
    );
    assert!(
        s.contains("the runs body") && !s.contains("the prs body"),
        "{s}"
    );
    app.key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
    app.key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
    let s = screen(&mut app, 30);
    assert!(
        s.contains("the prs body") && !s.contains("the runs body"),
        "{s}"
    );
}

#[test]
fn arrows_switch_tabs_and_the_pane_keeps_its_tab_out_of_focus() {
    let mut app = app(
        &[
            ("runs", "pane.right", "Runs", None, text("the runs body")),
            ("prs", "pane.right", "PRs", None, text("the prs body")),
        ],
        json!({}),
        &[],
    );
    screen(&mut app, 30);
    app.key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
    app.key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
    let s = screen(&mut app, 30);
    assert!(
        s.contains("the prs body") && !s.contains("the runs body"),
        "{s}"
    );
    // F6 past the last gives the keys back: the pane still shows PRs, as Ink.
    app.key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
    let s = screen(&mut app, 30);
    assert!(
        s.contains("the prs body") && !s.contains("the runs body"),
        "{s}"
    );
    // F6 steps through each surface: the first tab, then ← wraps to the last.
    app.key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
    assert!(screen(&mut app, 30).contains("the runs body"));
    app.key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
    let s = screen(&mut app, 30);
    assert!(
        s.contains("the prs body") && !s.contains("the runs body"),
        "{s}"
    );
}

#[test]
fn ctrl_p_hides_the_whole_right_pane_and_brings_it_back_on_its_tab() {
    let mut app = app(
        &[
            (
                "board",
                "pane.right",
                "PR board",
                None,
                text("20 open · 0 reviewed"),
            ),
            (
                "standup",
                "pane.right",
                "Standup",
                None,
                text("Today · 2026-11-08.md"),
            ),
        ],
        json!({}),
        &[],
    );
    // The second tab, then ctrl+p: the list names the pane and its mods.
    screen(&mut app, 30);
    app.key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
    app.key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
    let s = screen(&mut app, 30);
    assert!(s.contains("Today · 2026-11-08.md"), "{s}");
    // F6 past the last gives the keys back to the input (esc would close the mod).
    app.key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
    app.key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL));
    let s = screen(&mut app, 30);
    assert!(s.contains("◉ pane.right  PR board · Standup"), "{s}");
    assert!(
        s.contains("space show/hide"),
        "the footer says the keys: {s}"
    );
    // space hides it: the thread takes the width, the mods are not drawn.
    app.key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
    let s = screen(&mut app, 30);
    assert!(s.contains("○ pane.right  PR board · Standup"), "{s}");
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let s = screen(&mut app, 30);
    assert!(
        !s.contains("PR board") && !s.contains("Today · 2026"),
        "hidden: {s}"
    );
    // ctrl+p, space: back, on the tab it showed.
    app.key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL));
    app.key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let s = screen(&mut app, 30);
    assert!(s.contains("PR board") && s.contains("Standup"), "{s}");
}

#[test]
fn staged_text_goes_in_the_composer_once_per_seq() {
    let mut app = app(
        &[],
        json!({ "staged": { "text": "Review PR #12.", "by": "ext:pr", "seq": 1 } }),
        &[],
    );
    screen(&mut app, 30);
    assert_eq!(app.composer().text(), "Review PR #12.");
    app.composer_mut().set_text("my own words");
    app.apply(&frame(2, json!({ "type": "STATE_DELTA", "delta": [] })));
    screen(&mut app, 30);
    assert_eq!(
        app.composer().text(),
        "my own words",
        "the same seq is not put back"
    );
}

#[test]
fn an_after_tool_surface_draws_under_the_rows_its_match_names() {
    let scenario = load(&fixtures_dir().join("tool-call.jsonl")).expect("fixture loads");
    let tool: Vec<Frame> = frames_of(&scenario)
        .into_iter()
        .map(|mut f| {
            f.seq += 100;
            f
        })
        .collect();
    let line = json!([{ "id": "root", "component": "Text",
        "text": { "@call": "formatString", "args": { "value": "ran ${/site/tool}: ${/site/status}" } } }]);
    let mut hit = app(
        &[("x", "after.tool", "exit", Some("read"), line.clone())],
        json!({}),
        &tool,
    );
    let s = screen(&mut hit, 40);
    assert!(s.contains("⎿ ran builtin.read: ok"), "{s}");
    let mut miss = app(
        &[("x", "after.tool", "exit", Some("bash"), line)],
        json!({}),
        &tool,
    );
    let s = screen(&mut miss, 40);
    assert!(!s.contains("ran builtin.read"), "{s}");
}
