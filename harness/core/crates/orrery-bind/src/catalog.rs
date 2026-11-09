//! Our catalog in A2UI's catalog format (decision 0123 §1), generated from the types: one
//! source. `cargo xtask catalog` writes it to `harness/protocol/a2ui/catalog.json`, and the
//! site publishes it at its `catalogId`.
//!
//! Each component's JSON Schema is its bound variant's (`orrery_proto::catalog::Component`),
//! turned into what a sender writes: the A2UI name, the props it renames, children by id,
//! actions as A2UI actions, and every value prop also taking `@path` or `@call`.
//!
//! Limits:
//! - A prop's schema is checked as JSON Schema draft 2020-12 by the host; the generated
//!   `anyOf` accepts an expression wherever a value goes, so the value's type is checked
//!   again after binding (`check_bound`).
//! - `instructions` is plain text for a model: how to compose, in a few lines.

use orrery_proto::a2ui::{CATALOG_ID, EXTENSION_KEY};
use orrery_proto::catalog::{CATALOG_IDS, Component, FUNCTIONS};
use serde_json::{Map, Value, json};

/// What a model is told about composing with this catalog.
pub const INSTRUCTIONS: &str = "Compose a surface from these components with A2UI v1.0. \
Components are flat, each with a unique `id`; the one with id `root` is drawn. Name children by id \
(`children: [\"a\", \"b\"]`, `child: \"a\"`), or repeat one over a list in the data model with \
`children: {\"componentId\": \"row\", \"path\": \"/items\"}` (paths inside it are relative to the item, \
like `{\"@path\": \"name\"}`). A value is a literal, `{\"@path\": \"/a/b\"}`, or `{\"@call\": \"<function>\", \
\"args\": {...}}`. A plain string is always literal text: put values in text with \
`{\"@call\": \"formatString\", \"args\": {\"value\": \"${/count} runs\"}}`. Hide a part with `Show` \
(`when`, `child`). Inputs (`TextField`, `CheckBox`, `ChoicePicker`) write to the data model at their \
`value`'s `@path`; a `Button`'s `action` `{\"event\": {\"name\": \"…\", \"context\": {...}}}` reads them \
when pressed. Prefer few components: a Card or a Column of Text, KeyValue, Table and a Button or two.";

/// The arguments each function takes, and what it gives.
fn function_args(f: &str) -> (Value, &'static str) {
    let any = json!({});
    let v = |extra: Value| {
        let mut p = json!({ "value": any.clone() });
        if let (Some(m), Value::Object(e)) = (p.as_object_mut(), extra) {
            m.extend(e);
        }
        json!({ "type": "object", "properties": p })
    };
    match f {
        "formatString" => (
            json!({ "type": "object", "required": ["value"], "properties": { "value": { "type": "string", "description": "text with ${/path} or ${relative} placed; \\${ is a literal ${" } } }),
            "string",
        ),
        "formatNumber" => (
            v(json!({ "decimals": { "type": "integer", "minimum": 0 } })),
            "string",
        ),
        "formatDate" | "formatDuration" | "formatBytes" | "formatPercent" | "formatRelative" => {
            (v(json!({})), "string")
        }
        "pluralize" => (
            v(
                json!({ "count": {}, "zero": { "type": "string" }, "one": { "type": "string" }, "other": { "type": "string", "description": "# is the count" } }),
            ),
            "string",
        ),
        "and" | "or" => (
            json!({ "type": "object", "properties": { "values": { "type": "array" } } }),
            "boolean",
        ),
        // `url` may be bound (a row's link): the binder resolves it, and the host opens only a link the surface draws.
        "openUrl" => (
            json!({ "type": "object", "required": ["url"], "properties": { "url": { "description": "the address, written or bound" } } }),
            "void",
        ),
        "regex" => (v(json!({ "pattern": { "type": "string" } })), "boolean"),
        "length" | "numeric" => (
            v(json!({ "min": { "type": "number" }, "max": { "type": "number" } })),
            "boolean",
        ),
        "eq" | "ne" | "gt" | "ge" | "lt" | "le" => (v(json!({ "to": {} })), "boolean"),
        "in" => (v(json!({ "of": { "type": "array" } })), "boolean"),
        "if" => (
            json!({ "type": "object", "properties": { "cond": {}, "then": {}, "else": {} } }),
            "any",
        ),
        _ => (v(json!({})), "boolean"),
    }
}

/// The bound kind a catalog name becomes, and the props renamed on the way (sender's name
/// first). Mirrors the binder.
fn bound(name: &str) -> (&'static str, &'static [(&'static str, &'static str)]) {
    match name {
        "Row" => ("row", &[]),
        "Column" => ("column", &[]),
        "Card" => ("box", &[]),
        "Tabs" => ("tabs", &[]),
        "Collapsible" => ("collapsible", &[]),
        "Divider" => ("divider", &[]),
        "Text" => ("text", &[("text", "value")]),
        "Heading" => ("heading", &[]),
        "Link" => ("link", &[]),
        "Badge" => ("badge", &[]),
        "Callout" => ("callout", &[]),
        "KeyValue" => ("kv", &[]),
        "Code" => ("code", &[]),
        "Markdown" => ("markdown", &[("text", "value")]),
        "Table" => ("table", &[]),
        "List" => ("list", &[]),
        "Tree" => ("tree", &[]),
        "Stream" => ("stream", &[("channel", "id")]),
        "Chart" => ("chart", &[]),
        "Stat" => ("stat", &[]),
        "Task" => ("task", &[]),
        "Button" => ("button", &[]),
        "TextField" => ("textfield", &[("validationRegexp", "pattern")]),
        "CheckBox" => ("checkbox", &[]),
        "ChoicePicker" => ("choicepicker", &[]),
        "Question" => ("question", &[]),
        "Progress" => ("progress", &[]),
        "Image" => ("image", &[]),
        "Raster" => ("raster", &[]),
        "Files" => ("files", &[]),
        "Diff" => ("diff", &[]),
        "Command" => ("command", &[]),
        _ => ("", &[]),
    }
}

/// A value, or an expression giving one.
fn dynamic(schema: Value) -> Value {
    json!({ "anyOf": [schema, { "$ref": "#/$defs/DataBinding" }, { "$ref": "#/$defs/FunctionCall" }] })
}

/// `#/definitions/X` (schemars) as `#/$defs/X`.
fn refs(v: &mut Value) {
    match v {
        Value::Object(m) => {
            if let Some(Value::String(r)) = m.get_mut("$ref") {
                *r = r.replace("#/definitions/", "#/$defs/");
            }
            m.values_mut().for_each(refs);
        }
        Value::Array(a) => a.iter_mut().for_each(refs),
        _ => {}
    }
}

/// Our catalog, as an A2UI catalog definition: `catalogId`, `components`, `functions`,
/// `instructions`, and the `$defs` they share.
#[must_use]
pub fn definition() -> Value {
    let mut root = serde_json::to_value(schemars::schema_for!(Component)).unwrap_or_default();
    refs(&mut root);
    let variants = root
        .get("oneOf")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut defs = root
        .get("definitions")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for gone in ["CatalogNode", "Tab", "Component"] {
        defs.remove(gone);
    }
    defs.insert(
        "ComponentId".into(),
        json!({ "type": "string", "description": "a component's id in this surface" }),
    );
    defs.insert("DataBinding".into(), json!({ "type": "object", "required": ["@path"], "additionalProperties": false,
        "properties": { "@path": { "type": "string", "description": "a JSON Pointer into the data model; without a leading / it is relative to the template item" } } }));
    defs.insert(
        "FunctionCall".into(),
        json!({ "type": "object", "required": ["@call"], "additionalProperties": false,
        "properties": { "@call": { "enum": FUNCTIONS }, "args": { "type": "object" } } }),
    );
    defs.insert("ChildList".into(), json!({ "oneOf": [
        { "type": "array", "items": { "$ref": "#/$defs/ComponentId" } },
        { "type": "object", "required": ["componentId", "path"], "additionalProperties": false,
          "properties": { "componentId": { "$ref": "#/$defs/ComponentId" }, "path": { "type": "string" } } }
    ] }));
    defs.insert("Action".into(), json!({ "oneOf": [
        { "type": "object", "required": ["event"], "properties": { "event": { "type": "object", "required": ["name"],
            "properties": { "name": { "type": "string" }, "context": { "type": "object" } } } } },
        { "type": "object", "required": ["functionCall"], "properties": { "functionCall": { "$ref": "#/$defs/FunctionCall" } } }
    ] }));
    let mut components = Map::new();
    for name in CATALOG_IDS {
        components.insert((*name).to_owned(), component(name, &variants));
    }
    // Each function as A2UI v1.0 writes it: a JSON Schema of the call itself.
    let functions: Map<String, Value> = FUNCTIONS
        .iter()
        .map(|f| {
            let (args, returns) = function_args(f);
            let def = json!({ "type": "object", "returnType": returns, "required": ["@call"],
                "properties": { "@call": { "const": f }, "args": args } });
            ((*f).to_owned(), def)
        })
        .collect();
    // A2UI's two unions of everything in the catalog.
    let any = |key: &str, names: &mut dyn Iterator<Item = &&str>| json!({ "oneOf": names.map(|n| json!({ "$ref": format!("#/{key}/{n}") })).collect::<Vec<_>>() });
    defs.insert(
        "anyComponent".into(),
        any("components", &mut CATALOG_IDS.iter()),
    );
    defs.insert(
        "anyFunction".into(),
        any("functions", &mut FUNCTIONS.iter()),
    );
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "protocolVersion": orrery_proto::a2ui::A2UI_VERSION,
        "title": "Orrery",
        "description": "Orrery's catalog: layout, content, data and inputs that every Orrery client draws, the terminal first.",
        "catalogId": CATALOG_ID,
        "instructions": INSTRUCTIONS,
        "components": components,
        "functions": functions,
        "$defs": defs,
    })
}

fn component(name: &str, variants: &[Value]) -> Value {
    let mut props = Map::new();
    let mut required: Vec<String> = vec!["id".into(), "component".into()];
    props.insert("id".into(), json!({ "$ref": "#/$defs/ComponentId" }));
    props.insert("component".into(), json!({ "const": name }));
    props.insert("weight".into(), json!({ "type": "integer", "minimum": 0, "description": "inside a Row or a Column: this child's share of the space" }));
    props.insert("accessibility".into(), json!({ "type": "object" }));
    props.insert("metadata".into(), json!({ "type": "object", "description": format!("A2UI metadata; ours in extensions.{EXTENSION_KEY}") }));
    let child = || json!({ "$ref": "#/$defs/ComponentId" });
    let children = || json!({ "$ref": "#/$defs/ChildList" });
    if name == "Show" {
        props.insert("when".into(), dynamic(json!({ "type": "boolean" })));
        props.insert("child".into(), child());
        required.extend(["when".into(), "child".into()]);
        return schema(
            name,
            props,
            required,
            "Draws its child only while `when` is true; a hidden child takes no space and keeps its inputs' values.",
        );
    }
    let (kind, renames) = bound(name);
    let variant = variants
        .iter()
        .find(|v| v.pointer("/properties/type/enum/0").and_then(Value::as_str) == Some(kind))
        .cloned()
        .unwrap_or_default();
    let about = variant
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let mut vreq: Vec<String> = variant
        .get("required")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    for (k, s) in variant
        .get("properties")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let sender = renames
            .iter()
            .find(|(_, to)| to == k)
            .map_or(k.as_str(), |(from, _)| *from);
        match (name, k.as_str()) {
            (_, "type" | "path") => {}
            ("Card" | "Collapsible", "children") => {
                props.insert("child".into(), child());
                props.insert("children".into(), children());
            }
            (_, "children") => {
                props.insert("children".into(), children());
            }
            ("Tabs", "tabs") => {
                props.insert("tabs".into(), json!({ "type": "array", "items": { "type": "object", "required": ["title"],
                    "properties": { "title": dynamic(json!({ "type": "string" })), "key": { "type": "string" }, "child": child(), "children": children() } } }));
            }
            ("Button", "label") => {
                props.insert("child".into(), child());
                props.insert("label".into(), dynamic(json!({ "type": "string" })));
                vreq.retain(|r| r != "label");
            }
            ("Button", "tone") => {
                props.insert(
                    "variant".into(),
                    dynamic(json!({ "enum": ["default", "primary", "borderless", "danger"] })),
                );
            }
            (_, "action" | "rowAction") => {
                props.insert(k.clone(), json!({ "$ref": "#/$defs/Action" }));
            }
            ("ChoicePicker", "multi") => {
                props.insert(
                    "variant".into(),
                    dynamic(json!({ "enum": ["mutuallyExclusive", "multipleSelection"] })),
                );
                props.insert(
                    "maxAllowedSelections".into(),
                    dynamic(json!({ "type": "integer", "minimum": 1 })),
                );
            }
            ("TextField" | "CheckBox" | "ChoicePicker", "value") => {
                props.insert("value".into(), dynamic(s.clone()));
            }
            ("List", "items") => {
                props.insert("items".into(), dynamic(s.clone()));
                props.insert("children".into(), children());
                vreq.retain(|r| r != "items");
            }
            _ => {
                props.insert(sender.to_owned(), dynamic(s.clone()));
            }
        }
    }
    if name == "Text" {
        props.insert(
            "variant".into(),
            dynamic(json!({ "enum": ["h1", "h2", "h3", "h4", "h5", "caption", "body"] })),
        );
    }
    for r in vreq {
        let r = renames
            .iter()
            .find(|(_, to)| *to == r)
            .map_or(r.clone(), |(from, _)| (*from).to_owned());
        if !matches!(r.as_str(), "type" | "path") && !required.contains(&r) {
            required.push(r);
        }
    }
    schema(name, props, required, &about)
}

fn schema(name: &str, props: Map<String, Value>, required: Vec<String>, about: &str) -> Value {
    json!({
        "type": "object",
        "title": name,
        "description": about,
        "required": required,
        "properties": props,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_component_has_a_schema_with_its_name_and_id() {
        let def = definition();
        assert_eq!(def["catalogId"], CATALOG_ID);
        let comps = def["components"].as_object().unwrap();
        assert_eq!(comps.len(), 33);
        for (name, s) in comps {
            assert_eq!(s["properties"]["component"]["const"], json!(name), "{name}");
            assert!(
                s["required"].as_array().unwrap().contains(&json!("id")),
                "{name}"
            );
            assert!(
                s["properties"].as_object().unwrap().len() > 5,
                "{name} has no props: {s}"
            );
        }
        // The sender's names, not the bound tree's.
        assert!(comps["Text"]["properties"].get("text").is_some());
        assert!(comps["Text"]["properties"].get("value").is_none());
        assert!(comps["Button"]["properties"].get("child").is_some());
        assert_eq!(
            comps["Button"]["properties"]["action"]["$ref"],
            "#/$defs/Action"
        );
        assert!(
            comps["TextField"]["properties"]
                .get("validationRegexp")
                .is_some()
        );
        assert_eq!(def["functions"].as_object().unwrap().len(), FUNCTIONS.len());
        // A2UI v1.0's shape (checked against its own schema by `@getorrery/bind`'s tests).
        assert_eq!(def["protocolVersion"], "1.0");
        let fmt = &def["functions"]["formatString"];
        assert_eq!(fmt["properties"]["@call"]["const"], "formatString");
        assert_eq!(fmt["returnType"], "string");
        assert_eq!(
            def["$defs"]["anyFunction"]["oneOf"]
                .as_array()
                .unwrap()
                .len(),
            FUNCTIONS.len()
        );
        assert_eq!(
            def["$defs"]["anyComponent"]["oneOf"][0]["$ref"],
            "#/components/Row"
        );
        // No reference left dangling.
        let text = def.to_string();
        for r in text.split("\"$ref\":\"#/$defs/").skip(1) {
            let name = &r[..r.find('"').unwrap()];
            assert!(def["$defs"].get(name).is_some(), "dangling $ref {name}");
        }
    }
}
