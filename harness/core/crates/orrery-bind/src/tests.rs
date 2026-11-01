use super::*;
use serde_json::json;

const IDS: &[&str] = &[
    "row", "column", "box", "tabs", "text", "badge", "table", "list", "custom", "kv", "stat",
];

fn b(structure: Value, data: Value) -> Value {
    bind(&structure, &data, &BindCtx::new(0)).unwrap()
}

fn b_err(structure: Value, data: Value) -> BindError {
    bind(&structure, &data, &BindCtx::new(0)).unwrap_err()
}

fn text(value: Value) -> Value {
    json!({ "type": "text", "value": value })
}

#[test]
fn pointer_reads_and_missing_is_null() {
    let d = json!({ "a": { "b": [10, 20] }, "x/y": 1, "t~": 2 });
    assert_eq!(
        b(text(json!({ "$data": "/a/b/1" })), d.clone())["value"],
        20
    );
    assert_eq!(b(text(json!({ "$data": "/x~1y" })), d.clone())["value"], 1);
    assert_eq!(b(text(json!({ "$data": "/t~0" })), d.clone())["value"], 2);
    assert_eq!(
        b(text(json!({ "$data": "/nope/deeper" })), d.clone())["value"],
        Value::Null
    );
    assert_eq!(b(text(json!({ "$data": "" })), json!(5))["value"], 5);
}

#[test]
fn literals_pass_through_untouched() {
    let s =
        json!({ "type": "kv", "items": [{ "label": "n", "value": 3 }], "weight": 2, "x": null });
    assert_eq!(b(s.clone(), json!({})), s);
}

#[test]
fn interpolation() {
    let d = json!({ "f": 3, "s": "ok", "n": null, "x": 2.0, "b": false, "o": { "k": 1 } });
    assert_eq!(
        b(text(json!("${/f} failed")), d.clone())["value"],
        "3 failed"
    );
    assert_eq!(
        b(text(json!("[${/n}] ${/x} ${/b} ${/s}")), d.clone())["value"],
        "[] 2 false ok"
    );
    assert_eq!(
        b(text(json!("$${/f} is ${/f}")), d.clone())["value"],
        "${/f} is 3"
    );
    assert_eq!(
        b(text(json!("$5 and $$ and }")), d.clone())["value"],
        "$5 and $$ and }"
    );
    assert_eq!(b(text(json!("${/o}")), d.clone())["value"], "{\"k\":1}");
    assert_eq!(b(text(json!("é${/s}ü")), d)["value"], "éokü");
}

#[test]
fn interpolation_errors_name_the_path() {
    let e = b_err(
        json!({ "type": "row", "children": [text(json!("${/x"))] }),
        json!({}),
    );
    assert_eq!(e.path, "/children/0/value");
    assert!(e.message.contains("$${"), "{e}");
    assert_eq!(b_err(text(json!("${x}")), json!({})).path, "/value");
}

#[test]
fn formats() {
    let d = json!({ "ms": 65000, "t": 1000 });
    let s = text(json!({ "$data": "/ms", "format": "duration" }));
    assert_eq!(b(s, d.clone())["value"], "1m 05s");
    let s = text(json!({ "$data": "/t", "format": "relative" }));
    let got = bind(&s, &d, &BindCtx::new(181_000)).unwrap();
    assert_eq!(got["value"], "3m ago");
    let e = b_err(text(json!({ "$data": "/t", "format": "money" })), d);
    assert_eq!(e.path, "/value/format");
}

#[test]
fn each_over_nodes_and_values() {
    let d = json!({ "runs": [{ "n": "a", "ms": 450 }, { "n": "b", "ms": 2000 }] });
    let s =
        json!({ "type": "column", "children": { "$data": "/runs", "each": text(json!("${/n}")) } });
    assert_eq!(
        b(s, d.clone()),
        json!({ "type": "column", "children": [text(json!("a")), text(json!("b"))] })
    );
    let s = json!({ "type": "table", "columns": ["n"], "rows": { "$data": "/runs", "each": [{ "$data": "/n" }, { "$data": "/ms", "format": "duration" }] } });
    assert_eq!(
        b(s, d.clone())["rows"],
        json!([["a", "450ms"], ["b", "2s"]])
    );
    let s = json!({ "type": "list", "items": { "$data": "/runs" } });
    assert_eq!(b(s, d)["items"][1]["n"], "b");
}

#[test]
fn each_missing_is_empty_and_non_array_fails() {
    let s = json!({ "type": "column", "children": { "$data": "/none", "each": text(json!("x")) } });
    assert_eq!(b(s.clone(), json!({}))["children"], json!([]));
    let e = b_err(s, json!({ "none": 4 }));
    assert_eq!(e.path, "/children");
    assert!(e.message.contains("a number"), "{e}");
}

#[test]
fn nested_each_is_relative_to_the_inner_item() {
    let d = json!({ "g": [{ "name": "x", "files": [{ "p": "a.rs" }, { "p": "b.rs" }] }] });
    let s = json!({ "type": "column", "children": { "$data": "/g", "each": {
        "type": "box", "title": "${/name}", "children": { "$data": "/files", "each": text(json!("${/p} in ${/name}")) } } } });
    let out = b(s, d);
    assert_eq!(out["children"][0]["title"], "x");
    assert_eq!(out["children"][0]["children"][1]["value"], "b.rs in ");
}

#[test]
fn conditions() {
    let d = json!({ "n": 3, "s": "run", "e": [], "z": 0, "o": {}, "f": 1.0 });
    let c = |cond: Value| b(text(cond), d.clone())["value"].clone();
    assert_eq!(c(json!({ "$data": "/n", "eq": 3 })), true);
    assert_eq!(c(json!({ "$data": "/f", "eq": 1 })), true);
    assert_eq!(c(json!({ "$data": "/n", "ne": 3 })), false);
    assert_eq!(c(json!({ "$data": "/n", "gt": 2, "lt": 4 })), true);
    assert_eq!(c(json!({ "$data": "/n", "ge": 3 })), true);
    assert_eq!(c(json!({ "$data": "/n", "le": 2 })), false);
    assert_eq!(c(json!({ "$data": "/s", "gt": "abc" })), true);
    assert_eq!(c(json!({ "$data": "/s", "gt": 1 })), false);
    assert_eq!(c(json!({ "$data": "/missing", "lt": 1 })), false);
    assert_eq!(c(json!({ "$data": "/s", "in": ["queued", "run"] })), true);
    assert_eq!(c(json!({ "$data": "/e", "empty": true })), true);
    assert_eq!(c(json!({ "$data": "/o", "empty": true })), true);
    assert_eq!(c(json!({ "$data": "/missing", "empty": true })), true);
    assert_eq!(c(json!({ "$data": "/z", "empty": true })), false);
    assert_eq!(c(json!({ "$data": "/s", "empty": false })), true);
    assert_eq!(
        c(json!({ "all": [{ "$data": "/n", "gt": 0 }, { "$data": "/s", "eq": "run" }] })),
        true
    );
    assert_eq!(
        c(json!({ "any": [{ "$data": "/n", "gt": 9 }, { "all": [] }] })),
        true
    );
    assert_eq!(c(json!({ "any": [] })), false);
    assert_eq!(c(json!({ "all": [true, false] })), false);
}

#[test]
fn then_else() {
    let d = json!({ "failed": 2, "ok": 0 });
    let tone = |c: Value| {
        b(
            json!({ "type": "badge", "text": "x", "tone": c }),
            d.clone(),
        )["tone"]
            .clone()
    };
    assert_eq!(
        tone(json!({ "$data": "/failed", "gt": 0, "then": "error", "else": "success" })),
        "error"
    );
    assert_eq!(
        tone(json!({ "$data": "/ok", "gt": 0, "then": "error", "else": "success" })),
        "success"
    );
    assert_eq!(
        tone(json!({ "$data": "/ok", "gt": 0, "then": "error" })),
        Value::Null
    );
    assert_eq!(
        tone(json!({ "$data": "/failed", "then": "${/failed} failed" })),
        "2 failed"
    );
    assert_eq!(
        tone(json!({ "any": [{ "$data": "/ok" }], "then": 1, "else": { "$data": "/failed" } })),
        2
    );
}

#[test]
fn visible_drops_nodes() {
    let s = json!({ "type": "row", "children": [
        { "type": "text", "value": "a", "visible": false },
        { "type": "text", "value": "b", "visible": { "$data": "/on" } },
        { "type": "text", "value": "c", "visible": { "$data": "/n", "gt": 1 } } ] });
    assert_eq!(
        b(s.clone(), json!({ "on": true, "n": 0 }))["children"],
        json!([text(json!("b"))])
    );
    assert_eq!(
        b(s, json!({ "on": 0, "n": 2 }))["children"],
        json!([text(json!("c"))])
    );
    assert_eq!(
        b(
            json!({ "type": "text", "value": "a", "visible": false }),
            json!({})
        ),
        Value::Null
    );
    let s = json!({ "type": "custom", "kind": "x.y", "fallback": { "type": "text", "value": "f", "visible": false } });
    assert_eq!(b(s, json!({})), json!({ "type": "custom", "kind": "x.y" }));
}

#[test]
fn tabs_children_are_nodes() {
    let s = json!({ "type": "tabs", "tabs": { "$data": "/t", "each": { "key": "${/k}", "label": "${/k}",
        "children": [{ "type": "text", "value": "${/k}", "visible": { "$data": "/show" } }] } } });
    let out = b(
        s,
        json!({ "t": [{ "k": "a", "show": true }, { "k": "b" }] }),
    );
    assert_eq!(out["tabs"][0]["children"], json!([text(json!("a"))]));
    assert_eq!(out["tabs"][1]["children"], json!([]));
}

#[test]
fn check_catalog_and_shape() {
    let ok = json!({ "type": "row", "children": [{ "type": "text", "value": "${/a}" }] });
    assert!(check_structure(&ok, IDS).is_ok());
    let e = check_structure(
        &json!({ "type": "row", "children": [text(json!(1)), { "type": "chartz" }] }),
        IDS,
    )
    .unwrap_err();
    assert_eq!(e.path, "/children/1/type");
    assert!(e.message.contains("custom"), "{e}");
    assert_eq!(
        check_structure(&json!({ "value": 1 }), IDS)
            .unwrap_err()
            .path,
        ""
    );
    assert_eq!(check_structure(&json!([]), IDS).unwrap_err().path, "");
    assert_eq!(
        check_structure(&json!({ "type": 3 }), IDS)
            .unwrap_err()
            .path,
        "/type"
    );
    let e =
        check_structure(&json!({ "type": "row", "children": text(json!(1)) }), IDS).unwrap_err();
    assert_eq!(e.path, "/children");
    let e = check_structure(&json!({ "type": "row", "children": [1] }), IDS).unwrap_err();
    assert_eq!(e.path, "/children/0");
    let e = check_structure(
        &json!({ "type": "row", "children": { "$data": "/n" } }),
        IDS,
    )
    .unwrap_err();
    assert_eq!(e.path, "/children");
    let e = check_structure(
        &json!({ "type": "row", "children": { "$data": "/n", "each": { "type": "nope" } } }),
        IDS,
    )
    .unwrap_err();
    assert_eq!(e.path, "/children/each/type");
}

#[test]
fn check_bindings() {
    let path = |v: Value| check_structure(&text(v), IDS).unwrap_err().path;
    assert_eq!(path(json!({ "$data": "/x", "gte": 1 })), "/value/gte");
    assert_eq!(path(json!({ "$data": "runs" })), "/value/$data");
    assert_eq!(path(json!({ "$data": "/a~2" })), "/value/$data");
    assert_eq!(path(json!({ "$data": 3 })), "/value/$data");
    assert_eq!(path(json!({ "each": { "x": 1 } })), "/value");
    assert_eq!(path(json!({ "$data": "/x", "in": "a" })), "/value/in");
    assert_eq!(path(json!({ "$data": "/x", "empty": 1 })), "/value/empty");
    assert_eq!(
        path(json!({ "$data": "/x", "each": 1, "format": "bytes" })),
        "/value"
    );
    assert_eq!(
        path(json!({ "$data": "/x", "gt": 1, "format": "bytes" })),
        "/value"
    );
    assert_eq!(path(json!({ "$foo": 1 })), "/value/$foo");
    assert_eq!(
        path(json!({ "all": [{ "$data": "/x", "then": 1 }] })),
        "/value/all/0/then"
    );
    assert_eq!(path(json!({ "all": 1 })), "/value/all");
    assert_eq!(path(json!({ "any": ["yes"] })), "/value/any/0");
    assert_eq!(path(json!({ "$data": "/x", "then": "${/" })), "/value/then");
    assert_eq!(
        path(json!({ "$data": "/x", "each": { "$data": "/y", "lt": "z", "le": [] , "bad": 0 } })),
        "/value/each/bad"
    );
    let e = check_structure(
        &json!({ "type": "text", "value": "", "visible": { "$data": "/x", "format": "bytes" } }),
        IDS,
    )
    .unwrap_err();
    assert_eq!(e.path, "/visible/format");
    let e = check_structure(
        &json!({ "type": "text", "value": "", "visible": "yes" }),
        IDS,
    )
    .unwrap_err();
    assert_eq!(e.path, "/visible");
    let e = check_structure(&json!({ "type": "text", "$value": "" }), IDS).unwrap_err();
    assert_eq!(e.path, "/$value");
    let e = check_structure(
        &json!({ "type": "text", "value": { "a/b": { "$x": 1 } } }),
        IDS,
    )
    .unwrap_err();
    assert_eq!(e.path, "/value/a~1b/$x");
    assert!(e.to_string().starts_with("/value/a~1b/$x: "));
}

#[test]
fn bind_checks_shape_but_not_catalog() {
    assert_eq!(
        b(json!({ "type": "anything" }), json!({})),
        json!({ "type": "anything" })
    );
    assert_eq!(
        b_err(
            json!({ "type": "text", "value": { "$data": "/x", "gte": 1 } }),
            json!({})
        )
        .path,
        "/value/gte"
    );
    assert_eq!(b_err(json!("text"), json!({})).path, "");
}

#[test]
fn limits_are_enforced_and_overridable() {
    let mut deep = text(json!("leaf"));
    for _ in 0..40 {
        deep = json!({ "type": "column", "children": [deep] });
    }
    let e = check_structure(&deep, IDS).unwrap_err();
    assert!(e.message.contains("deeper than 64"), "{e}");
    let big = Limits {
        max_depth: 200,
        ..Limits::default()
    };
    assert!(check_structure_with_limits(&deep, IDS, big).is_ok());

    let wide = json!({ "type": "row", "children": [text(json!(1)), text(json!(2))] });
    let small = Limits {
        max_nodes: 2,
        ..Limits::default()
    };
    assert_eq!(
        check_structure_with_limits(&wide, IDS, small)
            .unwrap_err()
            .path,
        "/children/1"
    );

    // `each` can blow up a small structure: the bound tree is counted too.
    let s = json!({ "type": "row", "children": { "$data": "", "each": text(json!(1)) } });
    let ctx = BindCtx {
        now_ms: 0,
        limits: Limits {
            max_nodes: 3,
            ..Limits::default()
        },
    };
    assert!(bind(&s, &json!([1, 2]), &ctx).is_ok());
    assert_eq!(
        bind(&s, &json!([1, 2, 3]), &ctx).unwrap_err().path,
        "/children/each"
    );
}

#[test]
fn defaults_fill_missing_properties() {
    let schema = json!({ "type": "object", "properties": {
        "title": { "type": "string", "default": "Runs" },
        "kept": { "default": 1 },
        "nested": { "type": "object", "default": {}, "properties": { "n": { "default": 0 } } },
        "absent": { "type": "object", "properties": { "n": { "default": 0 } } },
        "list": { "type": "array", "items": { "properties": { "on": { "default": true } } } } } });
    let out = apply_defaults(
        &schema,
        &json!({ "kept": null, "list": [{}, { "on": false }] }),
    );
    assert_eq!(
        out,
        json!({ "title": "Runs", "kept": null, "nested": { "n": 0 }, "list": [{ "on": true }, { "on": false }] })
    );
    assert_eq!(
        apply_defaults(&json!({ "default": { "a": 1 } }), &Value::Null),
        json!({ "a": 1 })
    );
    assert_eq!(apply_defaults(&schema, &json!(5)), json!(5));
}

// The typed catalog. `text` is this file's helper above, so the public one is `crate::text`.

#[test]
fn check_bound_takes_a_catalog_node() {
    let node =
        check_bound(&json!({ "type": "text", "value": "a", "key": "k", "weight": 2 })).unwrap();
    assert_eq!(node.key.as_deref(), Some("k"));
    assert_eq!(node.weight, Some(2));
    assert_eq!(node.id(), "text");
    assert!(check_bound(&json!({ "type": "column", "children": [{ "type": "divider" }] })).is_ok());
}

#[test]
fn check_bound_refuses_a_number_in_a_string_prop_at_its_node() {
    let e = check_bound(&json!({ "type": "text", "value": 5 })).unwrap_err();
    assert_eq!(e.path, "", "{e}");
    assert!(e.message.contains("format"), "{e}");
    let e = check_bound(&json!({ "type": "chartz" })).unwrap_err();
    assert_eq!(e.path, "", "{e}");
}

#[test]
fn check_bound_runs_validate_with_the_path_into_the_bound_tree() {
    let e = check_bound(&json!({ "type": "column", "children": [
        { "type": "heading", "text": "a", "level": 1 },
        { "type": "heading", "text": "b", "level": 9 } ] }))
    .unwrap_err();
    assert_eq!(e.path, "/children/1");
    assert!(e.message.contains("heading level 9"), "{e}");
    let e = check_bound(&json!({ "type": "callout", "tone": "neutral", "text": "x" })).unwrap_err();
    assert_eq!(e.path, "");
    let e = check_bound(&json!({ "type": "tabs", "tabs": [
        { "key": "a", "label": "a" }, { "key": "a", "label": "b" } ] }))
    .unwrap_err();
    assert_eq!(e.path, "/tabs/1");
    assert!(e.message.contains("share the key `a`"), "{e}");
}

#[test]
fn bind_checked_returns_the_node_or_none_when_hidden() {
    let s = json!({ "type": "row", "children": [{ "type": "text", "value": { "$data": "/n" } }] });
    let node = bind_checked(&s, &json!({ "n": "x" }), &BindCtx::new(0))
        .unwrap()
        .unwrap();
    assert_eq!(node.id(), "row");
    let hidden = json!({ "type": "text", "value": "a", "visible": false });
    assert_eq!(
        bind_checked(&hidden, &json!({}), &BindCtx::new(0)).unwrap(),
        None
    );
}

#[test]
fn bind_checked_checks_the_structure_then_the_bound_tree() {
    let unknown = json!({ "type": "row", "children": [{ "type": "chartz" }] });
    assert_eq!(
        bind_checked(&unknown, &json!({}), &BindCtx::new(0))
            .unwrap_err()
            .path,
        "/children/0/type"
    );
    // Shape passes and the catalog is not yet involved; the typed check refuses the number.
    let number = json!({ "type": "text", "value": { "$data": "/n" } });
    let e = bind_checked(&number, &json!({ "n": 5 }), &BindCtx::new(0)).unwrap_err();
    assert_eq!(e.path, "", "{e}");
    assert_eq!(
        bind(&number, &json!({ "n": 5 }), &BindCtx::new(0)).unwrap()["value"],
        5
    );
    let formatted = json!({ "type": "text", "value": { "$data": "/n", "format": "number" } });
    assert!(bind_checked(&formatted, &json!({ "n": 5 }), &BindCtx::new(0)).is_ok());
}

#[test]
fn bind_checked_uses_the_ctx_limits() {
    let s = json!({ "type": "row", "children": [{ "type": "text", "value": "a" }, { "type": "text", "value": "b" }] });
    let ctx = BindCtx {
        now_ms: 0,
        limits: Limits {
            max_nodes: 2,
            ..Limits::default()
        },
    };
    assert_eq!(
        bind_checked(&s, &json!({}), &ctx).unwrap_err().path,
        "/children/1"
    );
}

#[test]
fn text_is_the_text_form_and_hidden_is_empty() {
    let ctx = BindCtx::new(0);
    let s = json!({ "type": "column", "children": [
        { "type": "heading", "text": "Runs", "level": 2 },
        { "type": "text", "value": "${/n}" },
        { "type": "kv", "items": [{ "label": "n", "value": { "$data": "/n", "format": "number" } }] } ] });
    assert_eq!(
        crate::text(&s, &json!({ "n": 1234 }), &ctx).unwrap(),
        "Runs\n1234\nn: 1,234"
    );
    let hidden = json!({ "type": "text", "value": "a", "visible": false });
    assert_eq!(crate::text(&hidden, &json!({}), &ctx).unwrap(), "");
    assert_eq!(
        crate::text(
            &json!({ "type": "row", "children": [{ "type": "nope" }] }),
            &json!({}),
            &ctx
        )
        .unwrap_err()
        .path,
        "/children/0/type"
    );
}

#[test]
fn pattern_matches_the_whole_value() {
    assert_eq!(match_pattern(r"[A-Z]+-\d+", "ENG-12"), Ok(true));
    assert_eq!(match_pattern("a", "ab"), Ok(false), "the whole value");
    assert_eq!(
        match_pattern("a|b", "b"),
        Ok(true),
        "alternation stays grouped"
    );
    let e = match_pattern("(", "x").unwrap_err();
    assert!(e.contains("fix `pattern`"), "{e}");
}
