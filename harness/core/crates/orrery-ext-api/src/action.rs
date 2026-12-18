//! A described action (decision 0186): a view's command with a title, a description, its input's named and typed
//! fields, what it returns and whether `orrery command` reaches it (decision 0188, `exposed`). One structure, given in
//! the manifest (`[action.<id>]`) or in code (`command(descriptor, handler)`); [`descriptor`] reads both.
//!
//! Limits: a field's type is one of [`FieldKind::ALL`], one level deep (an `object` or `array` field is not looked
//! into); no version rule yet, so a changed input breaks its callers until the check refuses them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One described action: the shape of a tool's description.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionDescriptor {
    /// The command's name, as `run` names it: `review.comment` (`[action.comment]` of extension `review`).
    pub id: String,
    /// What a menu, the palette and `orrery command list` show.
    pub title: String,
    /// One sentence on what it does, for a person and an agent.
    pub description: String,
    /// Its input's fields, by name. Empty: it takes none.
    #[serde(default)]
    pub input: BTreeMap<String, ActionField>,
    /// The result's fields, checked when given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<BTreeMap<String, ActionField>>,
    /// `orrery command` lists, shows and runs it (decision 0188). Default false.
    #[serde(default)]
    pub exposed: bool,
}

/// One field of an input or a result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionField {
    /// Its JSON type.
    #[serde(rename = "type")]
    pub kind: FieldKind,
    /// What it holds, for the caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// It may be left out. Default false: every field is needed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
}

/// A field's JSON type.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    /// Text.
    String,
    /// Any JSON number.
    Number,
    /// `true` or `false`.
    Boolean,
    /// A JSON object, not looked into.
    Object,
    /// A JSON array, not looked into.
    Array,
}

impl FieldKind {
    /// Every type, as written.
    pub const ALL: &'static [&'static str] = &["string", "number", "boolean", "object", "array"];

    /// As written.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            FieldKind::String => "string",
            FieldKind::Number => "number",
            FieldKind::Boolean => "boolean",
            FieldKind::Object => "object",
            FieldKind::Array => "array",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "string" => FieldKind::String,
            "number" => FieldKind::Number,
            "boolean" => FieldKind::Boolean,
            "object" => FieldKind::Object,
            "array" => FieldKind::Array,
            _ => return None,
        })
    }

    /// Whether `v` is of this type.
    #[must_use]
    pub fn fits(self, v: &Value) -> bool {
        match self {
            FieldKind::String => v.is_string(),
            FieldKind::Number => v.is_number(),
            FieldKind::Boolean => v.is_boolean(),
            FieldKind::Object => v.is_object(),
            FieldKind::Array => v.is_array(),
        }
    }
}

/// The JSON type of `v`, in the words a refusal uses.
fn type_of(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

/// The keys a described action takes.
const KEYS: &str = "`title`, `description`, `input`, `returns` and `exposed`";

/// Reads a descriptor for the command `id` from its JSON (a manifest's `[action.<id>]` turned into JSON, or the
/// object a view passes to `command`). `at` names where it is written in the messages: `[action.comment]`,
/// `command("review.comment")`.
///
/// # Errors
///
/// What is wrong, naming the key and the fix.
pub fn descriptor(id: &str, at: &str, v: &Value) -> Result<ActionDescriptor, String> {
    let Some(o) = v.as_object() else {
        return Err(format!("`{at}` is a table of {KEYS}"));
    };
    // `id` is the command's name: code may repeat it, and it must agree.
    if let Some(k) = o.keys().find(|k| {
        !matches!(
            k.as_str(),
            "id" | "title" | "description" | "input" | "returns" | "exposed"
        )
    }) {
        return Err(format!(
            "`{at}` has the key `{k}`, which a described action does not take: it takes {KEYS}"
        ));
    }
    if let Some(given) = o.get("id").filter(|g| g.as_str() != Some(id)) {
        return Err(format!(
            "`{at}` says `id = {given}`: the id is the command's name, `{id}`; remove `id` or write that"
        ));
    }
    let text = |k: &str, fix: &str| match o.get(k).and_then(Value::as_str).map(str::trim) {
        Some(s) if !s.is_empty() => Ok(s.to_owned()),
        _ => Err(format!("`{at}` needs a non-empty `{k}`: {fix}")),
    };
    let title = text(
        "title",
        "what a menu, the palette and `orrery command list` show, like `title = \"Comment on a line\"`",
    )?;
    let description = text(
        "description",
        "one sentence on what it does, for a person and an agent",
    )?;
    let exposed = match o.get("exposed") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(other) => {
            return Err(format!(
                "`{at}` has `exposed = {other}`: write `exposed = true` or `exposed = false`"
            ));
        }
    };
    let input = match o.get("input") {
        None => BTreeMap::new(),
        Some(v) => fields(at, "input", v)?,
    };
    let returns = o
        .get("returns")
        .map(|v| fields(at, "returns", v))
        .transpose()?;
    Ok(ActionDescriptor {
        id: id.to_owned(),
        title,
        description,
        input,
        returns,
        exposed,
    })
}

/// `input` or `returns`: a table of fields, each `"string"` or `{ type = "string", description = "…", optional = true }`.
fn fields(at: &str, key: &str, v: &Value) -> Result<BTreeMap<String, ActionField>, String> {
    let types = FieldKind::ALL.join(", ");
    let Some(o) = v.as_object() else {
        return Err(format!(
            "`{at} {key}` is a table of fields, like `{key} = {{ path = \"string\" }}`"
        ));
    };
    let mut out = BTreeMap::new();
    for (name, f) in o {
        let at = format!("{at} {key}.{name}");
        let kind = |s: &str| {
            FieldKind::parse(s).ok_or_else(|| {
                format!("`{at}` has the type \"{s}\", which is not one: use {types}")
            })
        };
        let field = match f {
            Value::String(s) => ActionField {
                kind: kind(s)?,
                description: None,
                optional: false,
            },
            Value::Object(t) => {
                if let Some(k) = t
                    .keys()
                    .find(|k| !matches!(k.as_str(), "type" | "description" | "optional"))
                {
                    return Err(format!(
                        "`{at}` has the key `{k}`: a field takes `type`, `description` and `optional`"
                    ));
                }
                let Some(s) = t.get("type").and_then(Value::as_str) else {
                    return Err(format!(
                        "`{at}` needs `type`, like `{{ type = \"string\" }}`: one of {types}"
                    ));
                };
                let optional = match t.get("optional") {
                    None => false,
                    Some(Value::Bool(b)) => *b,
                    Some(_) => {
                        return Err(format!(
                            "`{at}` has an `optional` that is not true or false: write `optional = true`"
                        ));
                    }
                };
                let description = match t.get("description") {
                    None => None,
                    Some(Value::String(d)) => Some(d.clone()),
                    Some(_) => {
                        return Err(format!(
                            "`{at}` has a `description` that is not text: write it in quotes"
                        ));
                    }
                };
                ActionField {
                    kind: kind(s)?,
                    description,
                    optional,
                }
            }
            _ => {
                return Err(format!(
                    "`{at}` is a type (`\"string\"`) or a table (`{{ type = \"string\", optional = true }}`)"
                ));
            }
        };
        out.insert(name.clone(), field);
    }
    Ok(out)
}

/// The fields as a caller reads them: `path (string), note (string, optional)`; `nothing` when there are none.
#[must_use]
pub fn shape(fields: &BTreeMap<String, ActionField>) -> String {
    if fields.is_empty() {
        return "nothing".to_owned();
    }
    fields
        .iter()
        .map(|(n, f)| {
            format!(
                "{n} ({}{})",
                f.kind.as_str(),
                if f.optional { ", optional" } else { "" }
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The first part of `value` that does not fit `fields`: the field's name and what it wants. `null` reads as no
/// fields. A field the descriptor does not name does not fit either (a typo must not pass silently).
#[must_use]
pub fn misfit(fields: &BTreeMap<String, ActionField>, value: &Value) -> Option<(String, String)> {
    let empty = serde_json::Map::new();
    let o = match value {
        Value::Null => &empty,
        Value::Object(o) => o,
        other => {
            return Some((
                String::new(),
                format!("an object of fields, not {}", type_of(other)),
            ));
        }
    };
    for (name, f) in fields {
        match o.get(name) {
            None | Some(Value::Null) if f.optional => {}
            None => {
                return Some((
                    name.clone(),
                    format!("a {}, and it is missing", f.kind.as_str()),
                ));
            }
            Some(v) if !f.kind.fits(v) => {
                return Some((
                    name.clone(),
                    format!("a {}, not {}", f.kind.as_str(), type_of(v)),
                ));
            }
            Some(_) => {}
        }
    }
    o.keys().find(|k| !fields.contains_key(*k)).map(|k| {
        (
            k.clone(),
            format!("no such field: it takes {}", shape(fields)),
        )
    })
}

/// Where a manifest's and a code's descriptor of one command differ, naming both lines; `None` when they agree.
#[must_use]
pub fn disagreement(manifest: &ActionDescriptor, code: &ActionDescriptor) -> Option<String> {
    let (m, c) = (
        serde_json::to_value(manifest).ok()?,
        serde_json::to_value(code).ok()?,
    );
    let key = ["title", "description", "input", "returns", "exposed"]
        .into_iter()
        .find(|k| m.get(*k) != c.get(*k))?;
    let said = |v: &Value| {
        v.get(key)
            .map_or_else(|| "(none)".to_owned(), Value::to_string)
    };
    Some(format!(
        "`{id}` is described twice, and differently: orrery.toml says `{key} = {}`, the code says `{key} = {}`; make them the same, or describe it in one place",
        said(&m),
        said(&c),
        id = manifest.id
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn comment() -> Value {
        json!({
            "title": "Comment on a line",
            "description": "Adds a review comment on one line of a file.",
            "input": { "path": "string", "line": { "type": "number" }, "note": { "type": "string", "optional": true } },
            "returns": { "id": "string" },
            "exposed": true,
        })
    }

    #[test]
    fn a_descriptor_reads_its_fields_and_defaults() {
        let d = descriptor("review.comment", "[action.comment]", &comment()).unwrap();
        assert_eq!(d.id, "review.comment");
        assert!(d.exposed);
        assert_eq!(d.input["line"].kind, FieldKind::Number);
        assert!(d.input["note"].optional && !d.input["path"].optional);
        assert_eq!(
            shape(&d.input),
            "line (number), note (string, optional), path (string)"
        );
        let bare = descriptor(
            "x.y",
            "[action.y]",
            &json!({ "title": "Y", "description": "Does y." }),
        )
        .unwrap();
        assert!(!bare.exposed && bare.input.is_empty() && bare.returns.is_none());
        // What serialises reads back the same (the host passes descriptors as JSON).
        let back = descriptor("review.comment", "c", &serde_json::to_value(&d).unwrap()).unwrap();
        assert_eq!(back, d);
    }

    #[test]
    fn each_mistake_names_the_key_and_the_fix() {
        let cases = [
            (json!({ "description": "D." }), "needs a non-empty `title`"),
            (json!({ "title": "T" }), "needs a non-empty `description`"),
            (
                json!({ "title": "T", "description": "D.", "colour": 1 }),
                "has the key `colour`",
            ),
            (
                json!({ "title": "T", "description": "D.", "exposed": "yes" }),
                "write `exposed = true` or `exposed = false`",
            ),
            (
                json!({ "title": "T", "description": "D.", "input": { "a": "text" } }),
                "use string, number, boolean, object, array",
            ),
            (
                json!({ "title": "T", "description": "D.", "input": { "a": {} } }),
                "needs `type`",
            ),
            (
                json!({ "title": "T", "description": "D.", "input": { "a": { "type": "string", "x": 1 } } }),
                "a field takes `type`, `description` and `optional`",
            ),
            (
                json!({ "title": "T", "description": "D.", "input": "path" }),
                "is a table of fields",
            ),
            (
                json!({ "title": "T", "description": "D.", "id": "other" }),
                "the id is the command's name",
            ),
        ];
        for (v, fix) in cases {
            let msg = descriptor("e.a", "[action.a]", &v).unwrap_err();
            assert!(
                msg.contains(fix) && msg.contains("[action.a]"),
                "`{fix}` missing from: {msg}"
            );
        }
    }

    #[test]
    fn misfit_names_the_field_and_what_it_wants() {
        let d = descriptor("review.comment", "c", &comment()).unwrap();
        assert_eq!(
            misfit(&d.input, &json!({ "path": "a.rs", "line": 3 })),
            None
        );
        assert_eq!(
            misfit(
                &d.input,
                &json!({ "path": "a.rs", "line": 3, "note": null })
            ),
            None
        );
        assert_eq!(
            misfit(&d.input, &json!({ "path": "a.rs" })),
            Some(("line".into(), "a number, and it is missing".into()))
        );
        assert_eq!(
            misfit(&d.input, &json!({ "path": "a.rs", "line": "3" })),
            Some(("line".into(), "a number, not a string".into()))
        );
        let (field, wants) =
            misfit(&d.input, &json!({ "path": "a.rs", "line": 3, "lnie": 4 })).unwrap();
        assert_eq!(field, "lnie");
        assert!(wants.contains("line (number)"), "{wants}");
        assert!(misfit(&d.input, &json!([1])).is_some());
        assert_eq!(misfit(&BTreeMap::new(), &Value::Null), None);
    }

    #[test]
    fn a_disagreement_names_both_lines() {
        let m = descriptor("review.comment", "m", &comment()).unwrap();
        assert_eq!(disagreement(&m, &m.clone()), None);
        let mut c = m.clone();
        c.exposed = false;
        let msg = disagreement(&m, &c).unwrap();
        assert!(
            msg.contains("orrery.toml says `exposed = true`")
                && msg.contains("the code says `exposed = false`"),
            "{msg}"
        );
    }
}
