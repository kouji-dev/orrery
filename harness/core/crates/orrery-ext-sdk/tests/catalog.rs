//! The builder in `orrery_ext_sdk::catalog` gives the same JSON as the
//! binding fixtures' hand-written `structure` (harness/clients/conformance/binding).

use orrery_ext_sdk::catalog::{self as c, Format, all, any, data, each};
use serde_json::Value;

fn fixture(name: &str) -> Value {
    let path = format!(
        "{}/../../../clients/conformance/binding/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut parsed: Value = serde_json::from_str(&text).expect("fixture is JSON");
    parsed["structure"].take()
}

#[test]
fn each_keyed_rows() {
    let built: Value = c::table(["job", "status"])
        .row_action("open-run")
        .rows(each(
            "/runs",
            serde_json::json!({ "key": "${/id}", "cells": [data("/name"), data("/status")] }),
        ))
        .into();
    assert_eq!(built, fixture("each-keyed-rows"));
}

#[test]
fn each_nodes() {
    let built: Value = c::column()
        .children(each("/runs", c::text("${/name}: ${/status}")))
        .into();
    assert_eq!(built, fixture("each-nodes"));
}

#[test]
fn then_else() {
    let built: Value = c::row()
        .child(
            c::badge("${/failed} failed")
                .tone(data("/failed").gt(0).then("error").otherwise("success")),
        )
        .child(c::badge("ok").tone(data("/ok").gt(0).then("error").otherwise("success")))
        .child(c::badge("x").tone(data("/ok").gt(0).then("error")))
        .child(c::text(
            data("/failed").then(data("/ms").format(Format::Duration)),
        ))
        .child(c::text(
            any([data("/ok")]).then("yes").otherwise("${/failed} left"),
        ))
        .into();
    assert_eq!(built, fixture("then-else"));
}

#[test]
fn visible() {
    let built: Value = c::column()
        .child(c::text("a").visible(false))
        .child(c::text("b").visible(data("/on")))
        .child(c::text("c").visible(data("/n").gt(1)))
        .child(c::column().children(each("/runs", c::text("${/name}").visible(data("/failed")))))
        .into();
    assert_eq!(built, fixture("visible"));
}

#[test]
fn conditions_all_any() {
    let pair = |label: &str, cond: c::Binding| serde_json::json!({ "label": label, "value": cond.then("true").otherwise("false") });
    let built: Value = c::kv([
        pair("all", all([data("/n").gt(0), data("/s").eq("run")])),
        pair("all-false", all([true, false])),
        pair("any", any([data("/n").gt(9), data("/on")])),
        pair("any-empty", any(Vec::<Value>::new())),
        pair("all-empty", all(Vec::<Value>::new())),
        pair(
            "nested",
            any([Value::from(false), all([data("/z")]).into()]),
        ),
    ])
    .into();
    assert_eq!(built, fixture("conditions-all-any"));
}
