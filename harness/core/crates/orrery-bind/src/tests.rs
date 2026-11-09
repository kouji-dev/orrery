use super::*;
use serde_json::json;

fn surf(components: Value) -> Value {
    json!({ "catalogId": CATALOG_ID, "components": components })
}

fn b(components: Value, data: Value) -> Value {
    bind(&surf(components), &data, &BindCtx::new(0)).unwrap()
}

fn b_err(components: Value, data: Value) -> BindError {
    bind(&surf(components), &data, &BindCtx::new(0)).unwrap_err()
}

#[test]
fn a_text_reads_a_path_and_a_plain_string_is_literal() {
    let got = b(
        json!([{"id": "root", "component": "Column", "children": ["a", "b"]},
               {"id": "a", "component": "Text", "text": {"@path": "/name"}},
               {"id": "b", "component": "Text", "text": "${/name} stays"}]),
        json!({"name": "build"}),
    );
    assert_eq!(
        got,
        json!({"type": "column", "key": "root", "children": [
            {"type": "text", "key": "a", "value": "build"},
            {"type": "text", "key": "b", "value": "${/name} stays"}]})
    );
}

#[test]
fn format_string_places_absolute_and_relative_paths_and_escapes() {
    let got = b(
        json!([{"id": "root", "component": "List", "children": {"componentId": "row", "path": "/prs"}},
               {"id": "row", "component": "Text", "text": {"@call": "formatString",
                 "args": {"value": "#${number} ${title} of ${/total} \\${x}"}}}]),
        json!({"total": 2, "prs": [{"number": 7, "title": "fix"}, {"number": 8, "title": "feat"}]}),
    );
    assert_eq!(got["type"], "column");
    assert_eq!(got["children"][0]["value"], "#7 fix of 2 ${x}");
    assert_eq!(got["children"][1]["value"], "#8 feat of 2 ${x}");
    assert_eq!(got["children"][1]["key"], "row@/prs/1");
}

#[test]
fn functions_format_compare_and_choose() {
    let s = |call: Value| {
        eval(
            &call,
            &json!({"n": 1234.5, "b": 2048, "ms": 90_000, "xs": [1]}),
            "",
            0,
        )
    };
    assert_eq!(
        s(json!({"@call": "formatNumber", "args": {"value": {"@path": "/n"}}})),
        "1,234.5"
    );
    assert_eq!(
        s(json!({"@call": "formatNumber", "args": {"value": {"@path": "/n"}, "decimals": 2}})),
        "1,234.50"
    );
    assert_eq!(
        s(json!({"@call": "formatBytes", "args": {"value": {"@path": "/b"}}})),
        "2.0 KB"
    );
    assert_eq!(
        s(json!({"@call": "formatDuration", "args": {"value": {"@path": "/ms"}}})),
        "1m 30s"
    );
    assert_eq!(
        s(json!({"@call": "gt", "args": {"value": {"@path": "/n"}, "to": 1000}})),
        true
    );
    assert_eq!(
        s(json!({"@call": "in", "args": {"value": "a", "of": ["a", "b"]}})),
        true
    );
    assert_eq!(
        s(
            json!({"@call": "not", "args": {"value": {"@call": "empty", "args": {"value": {"@path": "/xs"}}}}})
        ),
        true
    );
    assert_eq!(
        s(json!({"@call": "if", "args": {"cond": false, "then": "y", "else": "n"}})),
        "n"
    );
    assert_eq!(
        s(json!({"@call": "pluralize", "args": {"count": 3, "one": "# run", "other": "# runs"}})),
        "3 runs"
    );
    assert_eq!(
        s(json!({"@call": "email", "args": {"value": "a@b.co"}})),
        true
    );
    assert_eq!(
        s(json!({"@call": "length", "args": {"value": "abc", "max": 2}})),
        false
    );
}

#[test]
fn show_drops_its_child_and_a_hidden_root_is_null() {
    let comps = json!([{"id": "root", "component": "Column", "children": ["s", "t"]},
                       {"id": "s", "component": "Show", "when": {"@path": "/open"}, "child": "body"},
                       {"id": "body", "component": "Text", "text": "shown"},
                       {"id": "t", "component": "Text", "text": "always"}]);
    assert_eq!(
        b(comps.clone(), json!({"open": false}))["children"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        b(comps, json!({"open": true}))["children"][0]["value"],
        "shown"
    );
    let root = json!([{"id": "root", "component": "Show", "when": false, "child": "x"},
                      {"id": "x", "component": "Text", "text": "x"}]);
    assert_eq!(b(root.clone(), json!({})), Value::Null);
    assert_eq!(text(&surf(root), &json!({}), &BindCtx::new(0)).unwrap(), "");
}

#[test]
fn a_button_takes_its_childs_text_and_its_action_names_it() {
    let got = b(
        json!([{"id": "root", "component": "Button", "child": "l", "variant": "primary",
                "action": {"event": {"name": "state.inc", "context": {"path": "/n"}}}},
               {"id": "l", "component": "Text", "text": "Add"}]),
        json!({}),
    );
    assert_eq!(
        got,
        json!({"type": "button", "key": "root", "label": "Add", "tone": "primary", "action": "root"})
    );
    check_bound(&got).unwrap();
}

#[test]
fn a_press_resolves_its_context_in_its_template_item() {
    let s = surf(
        json!([{"id": "root", "component": "List", "children": {"componentId": "go", "path": "/prs"}},
                        {"id": "go", "component": "Button", "child": "l",
                         "action": {"event": {"name": "prompt.send", "context": {
                            "text": {"@call": "formatString", "args": {"value": "Review PR #${number}."}},
                            "typed": {"@path": "/form/note"}}}}},
                        {"id": "l", "component": "Text", "text": "Review"}]),
    );
    let data = json!({"prs": [{"number": 7}, {"number": 8}], "form": {"note": "soon"}});
    let tree = bind(&s, &data, &BindCtx::new(0)).unwrap();
    let handle = tree["children"][1]["action"].as_str().unwrap();
    let p = action(&s, &data, handle, &Value::Null, &BindCtx::new(0)).unwrap();
    assert_eq!(p.name, "prompt.send");
    assert_eq!(p.source_component_id, "go");
    assert_eq!(p.context, json!({"text": "Review PR #8.", "typed": "soon"}));
    let chosen = action(&s, &data, handle, &json!("row-3"), &BindCtx::new(0)).unwrap();
    assert_eq!(chosen.context["value"], "row-3");
    assert!(action(&s, &data, "gone", &Value::Null, &BindCtx::new(0)).is_err());
}

#[test]
fn inputs_carry_the_path_they_write_and_their_value() {
    let got = b(
        json!([{"id": "root", "component": "Column", "children": ["t", "c", "p"]},
               {"id": "t", "component": "TextField", "label": "Name", "value": {"@path": "/form/name"},
                "validationRegexp": "[a-z]+", "variant": "shortText"},
               {"id": "c", "component": "CheckBox", "label": "Draft", "value": {"@path": "/form/draft"}},
               {"id": "p", "component": "ChoicePicker", "label": "Pick", "variant": "multipleSelection",
                "options": [{"label": "A", "value": "a"}, {"label": "B", "value": "b"}],
                "value": {"@path": "/form/pick"}}]),
        json!({"form": {"name": "ann", "draft": true, "pick": ["b"]}}),
    );
    assert_eq!(got["children"][0]["path"], "/form/name");
    assert_eq!(got["children"][0]["value"], "ann");
    assert_eq!(got["children"][0]["pattern"], "[a-z]+");
    assert_eq!(
        got["children"][1],
        json!({"type": "checkbox", "key": "c", "label": "Draft", "path": "/form/draft", "value": true})
    );
    assert_eq!(got["children"][2]["multi"], true);
    assert_eq!(got["children"][2]["value"], json!(["b"]));
    let n = check_bound(&got).unwrap();
    assert_eq!(text_form(&n), "Name: ann\n[x] Draft\nPick: B");
}

#[test]
fn a_value_template_makes_table_rows() {
    let got = b(
        json!([{"id": "root", "component": "Table", "columns": ["job", "status"],
                "rows": {"path": "/runs", "template": {"key": {"@path": "id"}, "cells": [{"@path": "name"}, {"@path": "status"}]}}}]),
        json!({"runs": [{"id": "r1", "name": "lint", "status": "passed"}]}),
    );
    assert_eq!(
        got["rows"],
        json!([{"key": "r1", "cells": ["lint", "passed"]}])
    );
    check_bound(&got).unwrap();
}

#[test]
fn tabs_card_and_heading_variants_bind_to_the_clients_kinds() {
    let got = b(
        json!([{"id": "root", "component": "Tabs", "tabs": [{"title": "One", "child": "c"}, {"title": "Two", "child": "h"}]},
               {"id": "c", "component": "Card", "title": "Box", "child": "t"},
               {"id": "t", "component": "Text", "text": "in"},
               {"id": "h", "component": "Text", "text": "Big", "variant": "h1"}]),
        json!({}),
    );
    assert_eq!(got["tabs"][0]["key"], "c");
    assert_eq!(got["tabs"][0]["children"][0]["type"], "box");
    assert_eq!(
        got["tabs"][1]["children"][0],
        json!({"type": "heading", "key": "h", "text": "Big", "level": 1})
    );
    check_bound(&got).unwrap();
}

#[test]
fn a_component_not_in_the_catalog_needs_a_fallback() {
    let e = b_err(
        json!([{"id": "root", "component": "Gauge", "value": 3}]),
        json!({}),
    );
    assert_eq!(e.path, "/components/0/component");
    assert!(e.message.contains("fallback"), "{e}");
    let got = b(
        json!([{"id": "root", "component": "Gauge", "value": {"@path": "/v"},
                "metadata": {"extensions": {"dev_getorrery": {"fallback": "fb"}}}},
               {"id": "fb", "component": "Text", "text": "3 of 10"}]),
        json!({"v": 3}),
    );
    assert_eq!(got["type"], "custom");
    assert_eq!(got["kind"], "Gauge");
    assert_eq!(got["props"], json!({"value": 3}));
    assert_eq!(got["fallback"]["value"], "3 of 10");
}

#[test]
fn a_bad_structure_names_its_path_and_the_fix() {
    let cases = [
        (
            json!([{"id": "a", "component": "Text", "text": "x"}]),
            "/components",
        ),
        (
            json!([{"id": "root", "component": "Text", "text": "x"}, {"id": "root", "component": "Text"}]),
            "/components/1/id",
        ),
        (
            json!([{"id": "root", "component": "Row", "children": ["nope"]}]),
            "/components/0/children/0",
        ),
        (
            json!([{"id": "root", "component": "Text", "text": {"@path": 3}}]),
            "/components/0/text/@path",
        ),
        (
            json!([{"id": "root", "component": "Text", "text": {"@call": "eval"}}]),
            "/components/0/text/@call",
        ),
        (
            json!([{"id": "root", "component": "Text", "text": {"@call": "formatString", "args": {"value": "${/a"}}}]),
            "/components/0/text/args/value",
        ),
        (
            json!([{"id": "root", "component": "Button", "action": {"go": 1}}]),
            "/components/0/action",
        ),
        (
            json!([{"id": "root", "component": "Show", "child": "root", "when": true}]),
            "/components/0",
        ),
        (
            json!([{"id": "a@b", "component": "Text"}]),
            "/components/0/id",
        ),
    ];
    for (comps, at) in cases {
        let e = b_err(comps.clone(), json!({}));
        assert_eq!(e.path, at, "{comps}: {e}");
        assert!(e.message.len() > 20, "{e}");
    }
}

#[test]
fn children_from_data_need_a_list() {
    let comps = json!([{"id": "root", "component": "Column", "children": {"componentId": "t", "path": "/xs"}},
                       {"id": "t", "component": "Text", "text": "x"}]);
    assert_eq!(b(comps.clone(), json!({}))["children"], json!([]));
    assert!(b_err(comps, json!({"xs": 3})).message.contains("list"));
}

#[test]
fn limits_are_enforced() {
    let comps = json!([{"id": "root", "component": "Column", "children": {"componentId": "t", "path": "/xs"}},
                       {"id": "t", "component": "Text", "text": "x"}]);
    let ctx = BindCtx {
        now_ms: 0,
        limits: Limits {
            max_depth: 64,
            max_nodes: 5,
        },
    };
    let e = bind(&surf(comps), &json!({"xs": [1, 2, 3, 4, 5, 6]}), &ctx).unwrap_err();
    assert!(e.message.contains("page the data"), "{e}");
}

#[test]
fn check_bound_refuses_a_number_in_a_text_prop() {
    let e = check_bound(&json!({"type": "stat", "label": "n", "value": 3})).unwrap_err();
    assert!(e.message.contains("formatNumber"), "{e}");
}

#[test]
fn pattern_matches_the_whole_value() {
    assert_eq!(match_pattern("[a-z]+", "abc"), Ok(true));
    assert_eq!(match_pattern("[a-z]+", "abc1"), Ok(false));
    assert!(
        match_pattern("(", "x")
            .unwrap_err()
            .contains("validationRegexp")
    );
}

#[test]
fn a_streams_channel_is_its_bound_id_and_never_the_components() {
    let got = b(
        json!([{"id": "root", "component": "Stream", "channel": "deploy", "lines": [{"text": "up"}]}]),
        json!({}),
    );
    assert_eq!(got["id"], "deploy");
    assert_eq!(got["key"], "root");
    check_bound(&got).unwrap();
    let props = &catalog::definition()["components"]["Stream"];
    assert!(
        props.to_string().contains("\"channel\""),
        "the catalog names it `channel`: {props}"
    );
}

#[test]
fn a_secret_text_field_is_drawn_obscured_and_named_secret() {
    let surface = json!([{"id": "root", "component": "TextField", "label": "API key", "value": {"@path": "/key"},
        "metadata": {"extensions": {"dev_getorrery": {"secret": true}}}}]);
    let got = b(surface.clone(), json!({"key": "sk-live-123"}));
    assert_eq!(got["secret"], true);
    assert_eq!(got["variant"], "obscured", "whatever its variant says");
    check_bound(&got).unwrap();
    let structure = json!({"catalogId": CATALOG_ID, "components": surface});
    assert!(crate::holds_secret(&structure));
    let shown = crate::text(&structure, &json!({"key": "sk-live-123"}), &BindCtx::new(0)).unwrap();
    assert!(
        !shown.contains("sk-live-123") && shown.contains("•••"),
        "{shown}"
    );
    assert!(!crate::holds_secret(
        &json!({"components": [{"id": "root", "component": "TextField"}]})
    ));
}
