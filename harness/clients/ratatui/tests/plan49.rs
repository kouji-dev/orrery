//! Plan 49's states (boards `H2-Context-18`, `-21`, `H2-Sessions-26`,
//! `H2-Agent-13`): every entry of `conformance/design/plan49.json` at 80 and 40
//! columns and without colour; nothing runs past the width. Ink compares its
//! own draw with these snapshots (`ink/test/catalog.test.tsx`). Then the fold
//! and the composer: `ctrl+o` on a marker, `/skill:<name>` as a command.

use orrery_cells::from::{self, Local};
use orrery_cells::{Item, Line, len, plain};
use orrery_client::ToolNote;
use orrery_client_ratatui::composer;
use orrery_client_ratatui::event::Outgoing;
use orrery_proto::{Status, Surface, SurfaceKind, TextStyle};
use serde_json::Value;

fn text(value: &str, style: Option<TextStyle>) -> Surface {
    Surface::new(SurfaceKind::Text {
        value: value.to_owned(),
        style,
    })
}

fn rows(c: &Value, w: usize, m: bool) -> Vec<Line> {
    let s = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or_default();
    if let Some(el) = c.get("el").and_then(Value::as_str) {
        return orrery_cells::el::render(el, c["props"].clone(), w, m)
            .expect("the props are the element's")
            .into_iter()
            .filter_map(|i| match i {
                Item::Line(l) => Some(l),
                _ => None,
            })
            .collect();
    }
    let note: Option<ToolNote> =
        serde_json::from_value(c.get("note").cloned().unwrap_or(Value::Null)).expect("a note");
    let local = Local {
        expanded: c.get("expanded").and_then(Value::as_bool).unwrap_or(false),
        dur: Some(s("dur").to_owned()),
        ..Local::default()
    };
    from::tool_call(
        s("tool"),
        Some(Status::Done),
        &[
            text(s("args"), Some(TextStyle::Code)),
            text(s("output"), None),
        ],
        &local,
        w,
        m,
        note.as_ref(),
    )
}

#[test]
fn every_state_is_drawn_at_80_and_40_and_without_colour() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformance/design/plan49.json");
    let cases: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the fixture")).expect("JSON");
    for c in &cases {
        let mut out = String::new();
        for (w, m) in [(80, false), (40, false), (40, true)] {
            out.push_str(&format!("── {w}{} ──\n", if m { " mono" } else { "" }));
            for l in rows(c, w, m) {
                assert!(len(&l) <= w, "a row runs past {w}: {}", plain(&l));
                out.push_str(plain(&l).trim_end());
                out.push('\n');
            }
        }
        insta::assert_snapshot!(c["name"].as_str().expect("a name").to_owned(), out);
    }
}

#[test]
fn a_named_marker_keeps_who_and_the_key_at_40() {
    let c = serde_json::json!({
        "el": "compact",
        "props": { "who": "by you", "stats": "14 turns · 118k → 2.1k tok" },
    });
    let drawn: Vec<String> = rows(&c, 40, false).iter().map(|l| plain(l)).collect();
    assert!(
        drawn[0].starts_with("── summarized · by you · ctrl+o ─"),
        "{drawn:?}"
    );
    assert_eq!(drawn[1].trim_end(), "  14 turns · 118k → 2.1k tok");
}

/// The doc with one marker in its thread, by the id the host gives it.
fn doc_with_marker(id: &str) -> orrery_proto::UiDoc {
    serde_json::from_value(serde_json::json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen", "children": ["thread"] },
            "thread": { "type": "thread", "children": [id] },
            id: { "type": "element", "el": "compact", "props": { "who": "by you", "stats": "1 turn", "summary": "the summary" } },
        },
    }))
    .expect("a document")
}

#[test]
fn the_marker_opens_only_until_a_turn_comes_after_it() {
    let doc = doc_with_marker("compact-0192f3a0-0000-7000-8000-000000000000");
    assert!(from::newest_marker(&doc, &[]).is_some());
    let turn = |id: &str| -> orrery_client::TurnView {
        serde_json::from_value(serde_json::json!({
            "id": id, "settled": true, "cancelled": false, "error": null, "surfaces": [], "prompts": [],
        }))
        .expect("a turn")
    };
    let older = [turn("0192f39f-0000-7000-8000-000000000000")];
    assert!(from::newest_marker(&doc, &older).is_some());
    let newer = [turn("0192f3a1-0000-7000-8000-000000000000")];
    assert!(from::newest_marker(&doc, &newer).is_none());
}

#[test]
fn an_open_marker_shows_its_summary_and_carries_its_fold() {
    let id = "compact-0192f3a0-0000-7000-8000-000000000000";
    let doc = doc_with_marker(id);
    let node = orrery_proto::NodeId::new(id);
    let shut = from::notice(&doc, &node, None, false, 80, false);
    assert_eq!(shut.len(), 1);
    assert_eq!(from::fold_mark(&shut[0]), Some(id));
    let open = from::notice(&doc, &node, None, true, 80, false);
    assert!(open.iter().any(|l| plain(l).contains("the summary")));
    assert!(!plain(&open[0]).contains("ctrl+o"));
}

#[test]
fn a_skill_line_is_a_command() {
    let Some(Outgoing::Command { name, args }) = composer::command("/skill:review-checklist now")
    else {
        panic!("a command");
    };
    assert_eq!(name, "skill:review-checklist");
    assert_eq!(args, Some(Value::String("now".to_owned())));
    assert!(
        composer::command("/a:b").is_none(),
        "any other colon is text"
    );
}
