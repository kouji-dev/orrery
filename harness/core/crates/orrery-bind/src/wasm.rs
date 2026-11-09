//! The JSON-in, JSON-out surface `@getorrery/bind` loads as WebAssembly (decisions 0095, 0122).
//!
//! Every function takes JSON text and returns JSON text: `{"ok": <value>}` or
//! `{"err": {"path": "...", "message": "..."}}`. Nothing throws across the boundary; the
//! TypeScript wrapper turns `err` into its `BindError`. Plain functions, so they are tested
//! natively (`cargo test -p orrery-bind --features wasm`).
//!
//! `ctx` is `{"nowMs": 0, "limits": {"maxDepth": 64, "maxNodes": 10000}}`; `limits` and
//! either of its keys may be left out (the defaults).

use serde_json::{Value, json};
use wasm_bindgen::prelude::wasm_bindgen;

use crate::{BindCtx, BindError, Limits};

type Out = std::result::Result<Value, BindError>;

fn reply(out: Out) -> String {
    match out {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "err": { "path": e.path, "message": e.message } }),
    }
    .to_string()
}

fn parse(what: &str, s: &str) -> std::result::Result<Value, BindError> {
    serde_json::from_str(s).map_err(|e| BindError {
        path: String::new(),
        message: format!("the {what} is not JSON ({e}); pass JSON.stringify of it"),
    })
}

fn limits(v: Option<&Value>) -> Limits {
    let d = Limits::default();
    let n = |k: &str, d: usize| {
        v.and_then(|v| v.get(k))
            .and_then(Value::as_u64)
            .map_or(d, |n| n as usize)
    };
    Limits {
        max_depth: n("maxDepth", d.max_depth),
        max_nodes: n("maxNodes", d.max_nodes),
    }
}

fn ctx(s: &str) -> std::result::Result<BindCtx, BindError> {
    let v = parse("ctx", s)?;
    Ok(BindCtx {
        now_ms: v.get("nowMs").and_then(Value::as_f64).unwrap_or(0.0) as i64,
        limits: limits(v.get("limits")),
    })
}

fn node(n: Option<orrery_proto::catalog::Node>) -> Out {
    Ok(n.map_or(Value::Null, |n| {
        serde_json::to_value(n).expect("a catalog node serializes")
    }))
}

/// [`crate::bind`]: the bound tree, `null` when the root is hidden.
#[wasm_bindgen(js_name = bind)]
pub fn bind_json(structure: &str, data: &str, ctx_json: &str) -> String {
    reply((|| {
        crate::bind(
            &parse("structure", structure)?,
            &parse("data", data)?,
            &ctx(ctx_json)?,
        )
    })())
}

/// [`crate::bind_checked`]: the typed node, `null` when the root is hidden.
#[wasm_bindgen(js_name = bindChecked)]
pub fn bind_checked_json(structure: &str, data: &str, ctx_json: &str) -> String {
    reply((|| {
        node(crate::bind_checked(
            &parse("structure", structure)?,
            &parse("data", data)?,
            &ctx(ctx_json)?,
        )?)
    })())
}

/// [`crate::check_structure_with_limits`]: `{"ok": null}` when it passes. `catalog_ids` is a
/// JSON array of strings; `limits` is `{"maxDepth", "maxNodes"}` or `null`.
#[wasm_bindgen(js_name = checkStructure)]
pub fn check_structure_json(structure: &str, catalog_ids: &str, limits_json: &str) -> String {
    reply((|| {
        let ids = parse("catalog ids", catalog_ids)?;
        let ids: Vec<&str> = ids
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let l = parse("limits", limits_json)?;
        crate::check_structure_with_limits(
            &parse("structure", structure)?,
            &ids,
            limits(Some(&l)),
        )?;
        Ok(Value::Null)
    })())
}

/// [`crate::check_bound`]: the typed node, re-serialized (defaults filled in).
#[wasm_bindgen(js_name = checkBound)]
pub fn check_bound_json(bound: &str) -> String {
    reply((|| {
        node(Some(crate::check_bound(&parse("bound tree", bound)?)?))
    })())
}

/// [`crate::action`]: `{name, sourceComponentId, context}` for a press of `handle` (what the
/// bound tree carries in `action`), read from `data` as it is now; `value` is what was chosen
/// (`null` for a press).
#[wasm_bindgen(js_name = action)]
pub fn action_json(
    structure: &str,
    data: &str,
    handle: &str,
    value: &str,
    ctx_json: &str,
) -> String {
    reply((|| {
        let p = crate::action(
            &parse("structure", structure)?,
            &parse("data", data)?,
            handle,
            &parse("value", value)?,
            &ctx(ctx_json)?,
        )?;
        Ok(
            json!({ "name": p.name, "sourceComponentId": p.source_component_id, "context": p.context }),
        )
    })())
}

/// [`crate::catalog::definition`]: our catalog in A2UI's format.
#[wasm_bindgen(js_name = catalog)]
pub fn catalog_json() -> String {
    reply(Ok(crate::catalog::definition()))
}

/// [`crate::text`]: the text form of the bound structure, `""` when hidden.
#[wasm_bindgen(js_name = text)]
pub fn text_json(structure: &str, data: &str, ctx_json: &str) -> String {
    reply((|| {
        Ok(Value::String(crate::text(
            &parse("structure", structure)?,
            &parse("data", data)?,
            &ctx(ctx_json)?,
        )?))
    })())
}

/// `orrery_proto::catalog::text_form` of an already bound tree (checked first); `""` for `null`.
#[wasm_bindgen(js_name = textForm)]
pub fn text_form_json(bound: &str) -> String {
    reply((|| {
        let v = parse("bound tree", bound)?;
        if v.is_null() {
            return Ok(Value::String(String::new()));
        }
        Ok(Value::String(orrery_proto::catalog::text_form(
            &crate::check_bound(&v)?,
        )))
    })())
}

/// `orrery_proto::catalog::CATALOG_IDS`, so the TypeScript copy is tested against the crate.
#[wasm_bindgen(js_name = catalogIds)]
pub fn catalog_ids_json() -> String {
    reply(Ok(json!(orrery_proto::catalog::CATALOG_IDS)))
}

/// [`crate::match_pattern`]: `{"ok": true|false}`, or `{"err": {"path": "", "message"}}` when
/// the pattern does not compile.
#[wasm_bindgen(js_name = matchPattern)]
pub fn match_pattern_json(pattern: &str, value: &str) -> String {
    reply(
        crate::match_pattern(pattern, value)
            .map(Value::Bool)
            .map_err(|message| BindError {
                path: String::new(),
                message,
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: String) -> Value {
        serde_json::from_str(&s).unwrap()
    }

    const ROW: &str = r#"{"catalogId":"https://getorrery.dev/a2ui/catalog/v1.json","components":[
        {"id":"root","component":"Row","children":["t"]},
        {"id":"t","component":"Text","text":{"@path":"/name"}}]}"#;

    #[test]
    fn binds_and_checks() {
        let ctx = r#"{"nowMs":0}"#;
        assert_eq!(
            v(bind_json(ROW, r#"{"name":"a"}"#, ctx))["ok"]["children"][0]["value"],
            "a"
        );
        assert_eq!(
            v(bind_checked_json(ROW, r#"{"name":"a"}"#, ctx))["ok"]["type"],
            "row"
        );
        assert_eq!(v(text_json(ROW, r#"{"name":"a"}"#, ctx))["ok"], "a");
        let bound = v(bind_json(ROW, r#"{"name":"a"}"#, ctx))["ok"].to_string();
        assert_eq!(v(text_form_json(&bound))["ok"], "a");
        assert_eq!(v(check_bound_json(&bound))["ok"]["type"], "row");
        assert_eq!(v(text_form_json("null"))["ok"], "");
    }

    #[test]
    fn errors_carry_the_path() {
        let ids = v(catalog_ids_json())["ok"].to_string();
        let bad = ROW.replace(r#""component":"Text""#, r#""component":"Nope""#);
        let e = v(check_structure_json(&bad, &ids, "null"));
        assert_eq!(e["err"]["path"], "/components/1/component");
        assert_eq!(
            v(check_structure_json(ROW, &ids, "null"))["ok"],
            Value::Null
        );
        let e = v(bind_json("{", "null", "{}"));
        assert_eq!(e["err"]["path"], "");
        assert!(
            e["err"]["message"]
                .as_str()
                .unwrap()
                .contains("structure is not JSON")
        );
    }

    #[test]
    fn limits_from_ctx() {
        let e = v(bind_json(
            ROW,
            "{}",
            r#"{"nowMs":0,"limits":{"maxNodes":1}}"#,
        ));
        assert!(
            e["err"]["message"]
                .as_str()
                .unwrap()
                .contains("more than 1 nodes"),
            "{e}"
        );
    }

    #[test]
    fn resolves_a_press() {
        let s = r#"{"catalogId":"https://getorrery.dev/a2ui/catalog/v1.json","components":[
            {"id":"root","component":"Button","child":"l",
             "action":{"event":{"name":"save","context":{"name":{"@path":"/name"}}}}},
            {"id":"l","component":"Text","text":"Save"}]}"#;
        let p = v(action_json(s, r#"{"name":"typed"}"#, "root", "null", "{}"));
        assert_eq!(p["ok"]["name"], "save");
        assert_eq!(p["ok"]["sourceComponentId"], "root");
        assert_eq!(p["ok"]["context"]["name"], "typed");
    }

    #[test]
    fn matches_a_pattern_and_gives_the_catalog() {
        assert_eq!(v(match_pattern_json(r"v\d+", "v2"))["ok"], true);
        assert!(
            v(match_pattern_json("(", "x"))["err"]["message"]
                .as_str()
                .unwrap()
                .contains("not a valid regex")
        );
        assert_eq!(
            v(catalog_json())["ok"]["catalogId"],
            orrery_proto::a2ui::CATALOG_ID
        );
    }
}
