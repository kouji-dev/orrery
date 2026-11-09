//! The catalog `orrery/1` (decision 0094): every id round-trips, props are
//! camelCase, old shapes still parse, `validate` names the path, and every
//! kind has a plain text form.

use orrery_proto::catalog::{self, CatalogProblem, Component, Node};
use orrery_proto::{CATALOG_IDS, CATALOG_VERSION, NodeKind, SurfaceError, UiDoc};
use serde_json::{Value, json};

/// One bound node per catalog id, every optional prop set where it has one.
fn samples() -> Vec<Value> {
    vec![
        json!({"type": "row", "key": "r", "children": [{"type": "text", "value": "a", "weight": 2}], "gap": 1, "wrap": true, "maxRows": 2}),
        json!({"type": "column", "children": [{"type": "divider"}], "gap": 0}),
        json!({"type": "box", "title": "CI", "children": [{"type": "badge", "text": "red"}]}),
        json!({"type": "tabs", "tabs": [{"key": "a", "label": "A", "children": [{"type": "text", "value": "x"}]}, {"key": "b", "label": "B"}], "selected": "b"}),
        json!({"type": "collapsible", "title": "more", "open": true, "children": [{"type": "text", "value": "x"}]}),
        json!({"type": "divider", "label": "today"}),
        json!({"type": "text", "value": "v", "style": "muted", "spans": [{"text": "run "}, {"text": "ctrl+r", "style": "kbd"}]}),
        json!({"type": "heading", "text": "Runs", "level": 2}),
        json!({"type": "link", "label": "PR 12", "href": "https://example.test/pr/12"}),
        json!({"type": "badge", "text": "ok", "tone": "success"}),
        json!({"type": "callout", "tone": "warning", "title": "Slow", "text": "raise the limit"}),
        json!({"type": "kv", "items": [{"label": "branch", "value": "main"}], "empty": "none", "loading": true}),
        json!({"type": "code", "code": "fn x() {}", "language": "rust", "lineNumbers": true, "start": 10, "highlight": [10]}),
        json!({"type": "markdown", "value": "# h", "complete": false}),
        json!({"type": "table", "columns": ["a", {"title": "n", "align": "right", "priority": 1}], "rows": [["x", {"text": "1", "style": "error"}]], "rowAction": "open", "empty": "no runs"}),
        json!({"type": "list", "items": [{"value": "a", "label": "alpha", "detail": "first"}], "style": "number", "action": "pick", "selected": "a"}),
        json!({"type": "tree", "nodes": [{"label": "src", "id": "src", "expanded": true, "children": [{"label": "a.rs", "expanded": false, "children": []}]}], "action": "open"}),
        json!({"type": "stream", "id": "log", "lines": [{"text": "boot", "level": "info", "ts": 1}]}),
        json!({"type": "chart", "kind": "line", "title": "p95", "unit": "ms", "series": [{"label": "api", "values": [1.5, 2.0]}], "labels": ["mon", "tue"]}),
        json!({"type": "stat", "label": "failed", "value": "3", "change": "+1", "tone": "error"}),
        json!({"type": "task", "items": [{"id": "1", "label": "build", "status": "done"}], "style": "pipeline"}),
        json!({"type": "button", "label": "Retry", "action": "retry", "tone": "primary", "disabled": true}),
        json!({"type": "textfield", "path": "/f/n", "label": "N", "value": "3", "placeholder": "0", "variant": "number", "pattern": "[0-9]", "error": "too big"}),
        json!({"type": "textfield", "path": "/f/body", "label": "Body", "placeholder": "say", "value": "hi", "rows": 4, "variant": "longText"}),
        json!({"type": "checkbox", "path": "/f/d", "label": "Draft", "value": true, "style": "toggle"}),
        json!({"type": "choicepicker", "path": "/f/c", "label": "C", "options": [{"value": "a", "label": "A"}], "value": ["a"], "multi": true, "style": "radio"}),
        json!({"type": "question", "prompt": "go?", "choices": [{"value": "y", "label": "yes"}], "multi": false, "free": false, "deadline_ms": 1000, "default": "y"}),
        json!({"type": "progress", "label": "dl", "done": 1, "total": 4}),
        json!({"type": "image", "mime": "image/png", "data": "AAAA", "alt": "a dot", "title": "dot", "w": 1, "h": 1}),
        json!({"type": "raster", "w": 1, "h": 1, "cells": [255], "labels": {"rows": ["a"], "cols": ["x"]}, "legend": [{"colour": 255, "label": "ok"}], "alt": "one cell"}),
        json!({"type": "files", "files": [{"path": "a.rs", "status": "modified", "add": 3, "del": 1}], "action": "show"}),
        json!({"type": "diff", "path": "a.rs", "hunks": [{"old_start": 1, "old_lines": 1, "new_start": 1, "new_lines": 1, "lines": [{"kind": "add", "text": "x"}]}]}),
        json!({"type": "command", "line": "cargo test", "output": "ok", "exit": 0, "status": "done"}),
        json!({"type": "custom", "kind": "acme.gantt", "props": {"rows": 3}, "fallback": {"type": "text", "value": "3 rows"}}),
    ]
}

#[test]
fn the_catalog_is_ours_in_a2ui_names_with_33_components() {
    assert_eq!(CATALOG_VERSION, orrery_proto::a2ui::CATALOG_ID);
    assert_eq!(CATALOG_IDS.len(), 33);
    let unique: std::collections::BTreeSet<_> = CATALOG_IDS.iter().collect();
    assert_eq!(unique.len(), 33);
    // PascalCase, and none of what decision 0123 took out.
    assert!(
        CATALOG_IDS
            .iter()
            .all(|id| id.starts_with(char::is_uppercase))
    );
    for gone in [
        "Form",
        "Custom",
        "Textarea",
        "Box",
        "Stack",
        "Modal",
        "Video",
        "AudioPlayer",
    ] {
        assert!(!CATALOG_IDS.contains(&gone), "{gone}");
    }
}

#[test]
fn every_id_round_trips() {
    let samples = samples();
    let ids: Vec<&str> = samples
        .iter()
        .map(|v| v["type"].as_str().unwrap())
        .collect();
    let unique: std::collections::BTreeSet<_> = ids.iter().collect();
    assert_eq!(
        unique.len(),
        ids.len() - 1,
        "one sample per bound kind (textfield twice): {ids:?}"
    );
    for wire in samples {
        let node: Node =
            serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("{wire}: {e}"));
        assert_eq!(node.id(), wire["type"]);
        assert_eq!(serde_json::to_value(&node).unwrap(), wire, "round-trip");
        node.validate().unwrap_or_else(|e| panic!("{wire}: {e}"));
        let mut cbor = Vec::new();
        ciborium::into_writer(&node, &mut cbor).unwrap();
        let back: Node = ciborium::from_reader(cbor.as_slice()).unwrap();
        assert_eq!(back, node, "cbor");
    }
}

#[test]
fn new_props_are_camel_case() {
    let node = Node::new(Component::Code {
        code: "x".into(),
        language: None,
        line_numbers: true,
        start: None,
        highlight: vec![],
    });
    let wire = serde_json::to_string(&node).unwrap();
    assert!(
        wire.contains("\"lineNumbers\"") && !wire.contains("line_numbers"),
        "{wire}"
    );
    for (json, field) in [
        (json!({"type": "row", "maxRows": 1}), "maxRows"),
        (
            json!({"type": "table", "columns": [], "rowAction": "a"}),
            "rowAction",
        ),
    ] {
        let node: Node = serde_json::from_value(json).unwrap();
        assert!(serde_json::to_string(&node).unwrap().contains(field));
    }
    assert!(
        serde_json::from_value::<Node>(json!({"type": "row", "max_rows": 1}))
            .is_ok_and(|n| !serde_json::to_string(&n).unwrap().contains("max"))
    );
}

#[test]
fn old_shapes_still_parse() {
    // `stack` is the old name for row/column, and round-trips.
    let stack = json!({"type": "stack", "dir": "column", "title": "T", "collapsed": false, "children": [{"type": "text", "value": "a"}]});
    let node: Node = serde_json::from_value(stack.clone()).unwrap();
    assert_eq!(node.id(), "stack");
    assert_eq!(serde_json::to_value(&node).unwrap(), stack);
    assert_eq!(catalog::text_form(&node), "T\na");
    // Snake_case props kept from the surface library.
    let q: Node =
        serde_json::from_value(json!({"type": "question", "prompt": "p", "deadline_ms": 5}))
            .unwrap();
    assert!(matches!(
        q.component,
        Component::Question {
            deadline_ms: Some(5),
            ..
        }
    ));
    // A tree node without `expanded`, its handle as `value`; a task item without `id`.
    let tree: Node =
        serde_json::from_value(json!({"type": "tree", "nodes": [{"label": "a", "value": "x"}]}))
            .unwrap();
    let Component::Tree { nodes, .. } = &tree.component else {
        panic!()
    };
    assert_eq!(nodes[0].id.as_deref(), Some("x"));
    assert!(!nodes[0].expanded);
    serde_json::from_value::<Node>(
        json!({"type": "task", "items": [{"label": "a", "status": "running"}]}),
    )
    .unwrap();
    // Markdown without `complete` is complete.
    let md: Node = serde_json::from_value(json!({"type": "markdown", "value": "x"})).unwrap();
    assert!(matches!(
        md.component,
        Component::Markdown { complete: true, .. }
    ));
    // An old surface still parses with its own tag.
    serde_json::from_value::<orrery_proto::Surface>(
        json!({"kind": {"t": "tree", "nodes": [{"label": "a", "expanded": true}]}}),
    )
    .unwrap();
}

#[test]
fn an_unknown_type_is_refused() {
    assert!(serde_json::from_value::<Node>(json!({"type": "marquee", "text": "hi"})).is_err());
}

#[test]
fn validate_names_the_path() {
    let bad = |v: Value| {
        serde_json::from_value::<Node>(v)
            .unwrap()
            .validate()
            .unwrap_err()
    };

    let e = bad(json!({"type": "column", "children": [
        {"type": "text", "value": "a"}, {"type": "text", "value": "b"},
        {"type": "tabs", "tabs": [{"key": "a", "label": "A", "children": [{"type": "heading", "text": "h", "level": 4}]}]}]}));
    assert_eq!(e.path, "/children/2/tabs/0/children/0");
    assert_eq!(e.component, "heading");
    assert!(matches!(
        e.problem,
        CatalogProblem::HeadingLevel { level: 4 }
    ));
    assert!(
        e.to_string().contains("/children/2/tabs/0/children/0"),
        "{e}"
    );

    let e = bad(
        json!({"type": "tabs", "tabs": [{"key": "a", "label": "A"}, {"key": "a", "label": "B"}]}),
    );
    assert_eq!(e.path, "/tabs/1");
    assert!(matches!(e.problem, CatalogProblem::DuplicateTab { .. }));

    let e = bad(json!({"type": "callout", "tone": "neutral", "text": "x"}));
    assert_eq!(e.path, "");
    assert!(e.to_string().contains("at `/`"));

    let e = bad(
        json!({"type": "custom", "kind": "a.b", "fallback": {"type": "raster", "w": 2, "h": 2, "cells": [1], "alt": "x"}}),
    );
    assert_eq!(e.path, "/fallback");
    assert!(matches!(
        e.problem,
        CatalogProblem::Surface(SurfaceError::RasterCellCount { .. })
    ));

    let e = bad(
        json!({"type": "row", "children": [{"type": "box", "children": [{"type": "image", "mime": "text/plain", "data": "AAAA", "alt": "x"}]}]}),
    );
    assert_eq!(e.path, "/children/0/children/0");
    assert!(matches!(
        e.problem,
        CatalogProblem::Surface(SurfaceError::ImageMime { .. })
    ));

    let e = bad(json!({"type": "raster", "w": 1, "h": 1, "cells": [1], "alt": " "}));
    assert!(matches!(
        e.problem,
        CatalogProblem::Surface(SurfaceError::MissingAlt { kind: "raster" })
    ));
}

#[test]
fn every_kind_has_a_text_form() {
    let expected = [
        "a",
        "---",
        "CI\n[red]",
        "A\nx\nB",
        "more\nx",
        "--- today ---",
        "run ctrl+r",
        "Runs",
        "PR 12 (https://example.test/pr/12)",
        "[ok]",
        "warning: Slow\nraise the limit",
        "branch: main",
        "fn x() {}",
        "# h",
        "a | n\nx | 1",
        "1. alpha (first)",
        "src",
        "[info] boot",
        "p95\napi: mon 1.5ms, tue 2ms",
        "failed: 3 (+1)",
        "[Done] build",
        "[Retry]",
        "N: 3",
        "Body: hi",
        "[x] Draft",
        "C: A",
        "go? [yes]",
        "dl 1/4",
        "a dot",
        "one cell",
        "M a.rs +3 -1",
        "a.rs (1 hunks)",
        "$ cargo test\nok\nexit 0",
        "3 rows",
    ];
    for (wire, want) in samples().into_iter().zip(expected) {
        let node: Node = serde_json::from_value(wire.clone()).unwrap();
        let text = catalog::text_form(&node);
        assert_eq!(text, want, "{}", wire["type"]);
        assert!(!text.contains('\u{1b}'), "no colour");
    }
}

#[test]
fn empty_and_loading_data_kinds_say_so() {
    let t = |v: Value| catalog::text_form(&serde_json::from_value(v).unwrap());
    assert_eq!(
        t(json!({"type": "table", "columns": ["a"], "empty": "no runs"})),
        "no runs"
    );
    assert_eq!(
        t(json!({"type": "list", "items": [], "loading": true})),
        "loading..."
    );
    assert_eq!(t(json!({"type": "stream", "id": "out"})), "<stream out>");
    assert_eq!(
        t(json!({"type": "files", "files": [], "empty": "clean"})),
        "clean"
    );
    assert_eq!(
        t(json!({"type": "custom", "kind": "a.b", "props": {"n": 1}})),
        "n 1"
    );
    assert_eq!(
        t(json!({"type": "stat", "label": "p95", "value": "", "loading": true})),
        "p95: loading..."
    );
    assert_eq!(
        t(json!({"type": "stat", "label": "p95", "value": "", "empty": "no data", "change": "+1"})),
        "p95: no data"
    );
    assert_eq!(
        t(json!({"type": "task", "items": [], "loading": true})),
        "loading..."
    );
    assert_eq!(
        t(json!({"type": "task", "items": [], "empty": "no steps"})),
        "no steps"
    );
}

#[test]
fn stat_and_task_carry_empty_and_loading() {
    for wire in [
        json!({"type": "stat", "label": "p95", "value": "", "empty": "none", "loading": true}),
        json!({"type": "task", "items": [], "empty": "none", "loading": true}),
    ] {
        let node: Node = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&node).unwrap(), wire, "round-trip");
    }
}

#[test]
fn a_table_row_may_carry_a_key() {
    use orrery_proto::catalog::TableRow;
    // Old rows (`[cell…]`) and keyed rows (`{key, cells}`) mix and round-trip.
    let wire = json!({"type": "table", "columns": ["a"], "rows": [["x"], {"key": "run-7", "cells": ["y"]}], "rowAction": "open"});
    let node: Node = serde_json::from_value(wire.clone()).unwrap();
    let Component::Table { rows, .. } = &node.component else {
        panic!()
    };
    assert_eq!(rows[0].key(), None);
    assert_eq!(rows[1].key(), Some("run-7"));
    assert_eq!(rows[1].cells()[0].text(), "y");
    assert!(matches!(rows[0], TableRow::Cells(_)));
    assert_eq!(serde_json::to_value(&node).unwrap(), wire);
    assert_eq!(
        catalog::text_form(&node),
        "a
x
y"
    );
}

#[test]
fn the_component_node_and_roots() {
    assert_eq!(orrery_proto::COMPONENTS_ROOT, "/ui/components");
    assert_eq!(orrery_proto::DATA_ROOT, "/data");
    let wire = json!({"type": "component", "component": "ci.runs", "data": "/data/ext:ci/runs"});
    let node: orrery_proto::Node = serde_json::from_value(wire.clone()).unwrap();
    assert!(matches!(&node.kind, NodeKind::Component { component, .. } if component == "ci.runs"));
    assert!(!node.kind.is_structure(), "Tier 2");
    assert_eq!(serde_json::to_value(&node).unwrap(), wire);

    // `components` is additive: absent when empty, carried when set.
    let doc = json!({"root": "root", "nodes": {"root": {"type": "layout", "mode": "fullscreen"}}});
    let parsed: UiDoc = serde_json::from_value(doc.clone()).unwrap();
    assert!(parsed.components.is_empty());
    assert_eq!(serde_json::to_value(&parsed).unwrap(), doc);
    let mut with = parsed;
    with.components.insert(
        "ci.runs".into(),
        json!({"type": "text", "value": {"$data": "/n"}}),
    );
    let out = serde_json::to_value(&with).unwrap();
    assert_eq!(out["components"]["ci.runs"]["value"]["$data"], "/n");
}
