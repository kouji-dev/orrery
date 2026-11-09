//! A2UI expressions (decision 0122 §2): a literal, `{"@path": …}` or `{"@call": …, "args":
//! {…}}`, and the catalog's functions (decision 0123 §5). Nothing else runs.
//!
//! Limits:
//! - A function given the wrong kind of value answers `null` (or `false` for a check) rather
//!   than failing: data is live, and one odd value should not blank the surface.
//! - `formatString` places paths only (`${/a}`, `${rel}`); a call inside `${…}` is not taken.
//! - `formatDate` is `YYYY-MM-DD` in UTC; there is no pattern argument yet.
//! - `email` is a shape check (`a@b.c`), not deliverability.

use serde_json::{Map, Value, json};

use crate::format;
use crate::{BindError, Result, child, err};

/// Where an expression reads: the data model, and the template item relative paths start at
/// (`""` at the top).
#[derive(Debug, Clone)]
pub struct Scope<'a> {
    pub data: &'a Value,
    pub base: String,
    pub now_ms: i64,
}

impl Scope<'_> {
    /// A path made absolute: `/a` as is, `a` under the template item, `""` the item itself.
    pub fn absolute(&self, p: &str) -> String {
        if p.starts_with('/') {
            p.to_owned()
        } else if p.is_empty() {
            self.base.clone()
        } else {
            format!("{}/{p}", self.base)
        }
    }

    fn get(&self, p: &str) -> Value {
        self.data
            .pointer(&self.absolute(p))
            .cloned()
            .unwrap_or(Value::Null)
    }
}

/// Resolve `expr` against `data` (relative paths start at `base`, `""` for the top).
pub fn eval(expr: &Value, data: &Value, base: &str, now_ms: i64) -> Value {
    resolve(
        expr,
        &Scope {
            data,
            base: base.to_owned(),
            now_ms,
        },
    )
}

/// Every expression inside `v` resolved; literals as they are.
pub(crate) fn resolve(v: &Value, sc: &Scope<'_>) -> Value {
    match v {
        Value::Object(m) => {
            if let Some(Value::String(p)) = m.get("@path") {
                return sc.get(p);
            }
            if let Some(Value::String(f)) = m.get("@call") {
                let args = m
                    .get("args")
                    .map_or_else(|| json!({}), |a| resolve_args(f, a, sc));
                return call(f, &args, sc);
            }
            if let Some(items) = template(m) {
                let at = sc.absolute(items);
                let t = &m["template"];
                return match sc.data.pointer(&at) {
                    Some(Value::Array(a)) => Value::Array(
                        (0..a.len())
                            .map(|j| {
                                resolve(
                                    t,
                                    &Scope {
                                        data: sc.data,
                                        base: format!("{at}/{j}"),
                                        now_ms: sc.now_ms,
                                    },
                                )
                            })
                            .collect(),
                    ),
                    _ => json!([]),
                };
            }
            Value::Object(m.iter().map(|(k, x)| (k.clone(), resolve(x, sc))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| resolve(x, sc)).collect()),
        other => other.clone(),
    }
}

/// `formatString`'s `value` stays a template: only its `${…}` are read, by the function.
fn resolve_args(f: &str, a: &Value, sc: &Scope<'_>) -> Value {
    match (f, a) {
        ("formatString", Value::Object(m)) => Value::Object(
            m.iter()
                .map(|(k, x)| {
                    (
                        k.clone(),
                        if k == "value" && x.is_string() {
                            x.clone()
                        } else {
                            resolve(x, sc)
                        },
                    )
                })
                .collect(),
        ),
        _ => resolve(a, sc),
    }
}

/// A value template, `{"path": "<list>", "template": <value>}`: the list's path.
fn template(m: &Map<String, Value>) -> Option<&str> {
    (m.len() == 2 && m.contains_key("template"))
        .then(|| m.get("path").and_then(Value::as_str))
        .flatten()
}

fn arg<'a>(args: &'a Value, k: &str) -> &'a Value {
    args.get(k).unwrap_or(&Value::Null)
}

fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn call(f: &str, args: &Value, sc: &Scope<'_>) -> Value {
    let v = arg(args, "value");
    let cmp =
        |want: fn(std::cmp::Ordering) -> bool| json!(order(v, arg(args, "to")).is_some_and(want));
    match f {
        "formatString" => json!(format_string(v.as_str().unwrap_or_default(), sc)),
        "formatNumber" => match (num(v), arg(args, "decimals").as_u64()) {
            (Some(n), Some(d)) => json!(format::fixed(n, d)),
            (Some(n), None) => json!(format::format("number", &json!(n), sc.now_ms)),
            _ => json!(stringify(v)),
        },
        "formatDate" => json!(format::format("date", v, sc.now_ms)),
        "formatDuration" => json!(format::format("duration", v, sc.now_ms)),
        "formatBytes" => json!(format::format("bytes", v, sc.now_ms)),
        "formatPercent" => json!(format::format("percent", v, sc.now_ms)),
        "formatRelative" => json!(format::format("relative", v, sc.now_ms)),
        "pluralize" => {
            let n = num(arg(args, "count")).or_else(|| num(v)).unwrap_or(0.0);
            let pick = if n == 0.0 && !arg(args, "zero").is_null() {
                "zero"
            } else if n == 1.0 {
                "one"
            } else {
                "other"
            };
            let word = arg(args, pick);
            let word = if word.is_null() {
                arg(args, "other")
            } else {
                word
            };
            let count = if n.fract() == 0.0 {
                json!(n as i64)
            } else {
                json!(n)
            };
            json!(stringify(word).replace('#', &stringify(&count)))
        }
        "and" => json!(
            arg(args, "values")
                .as_array()
                .is_some_and(|a| a.iter().all(truthy))
        ),
        "or" => json!(
            arg(args, "values")
                .as_array()
                .is_some_and(|a| a.iter().any(truthy))
        ),
        "not" => json!(!truthy(v)),
        "openUrl" => arg(args, "url").clone(),
        "required" => json!(!is_empty(v)),
        "regex" => json!(
            crate::match_pattern(
                arg(args, "pattern").as_str().unwrap_or_default(),
                &stringify(v)
            )
            .unwrap_or(false)
        ),
        "length" => {
            let n = match v {
                Value::String(s) => s.chars().count(),
                Value::Array(a) => a.len(),
                _ => 0,
            } as f64;
            json!(in_range(n, args))
        }
        "numeric" => json!(num(v).is_some_and(|n| in_range(n, args))),
        "email" => {
            let s = stringify(v);
            json!(s.split_once('@').is_some_and(|(a, b)| !a.is_empty()
                && b.contains('.')
                && !b.starts_with('.')
                && !b.ends_with('.')
                && !s.contains(char::is_whitespace)))
        }
        "eq" => json!(json_eq(v, arg(args, "to"))),
        "ne" => json!(!json_eq(v, arg(args, "to"))),
        "gt" => cmp(std::cmp::Ordering::is_gt),
        "ge" => cmp(std::cmp::Ordering::is_ge),
        "lt" => cmp(std::cmp::Ordering::is_lt),
        "le" => cmp(std::cmp::Ordering::is_le),
        "in" => json!(
            arg(args, "of")
                .as_array()
                .is_some_and(|a| a.iter().any(|x| json_eq(v, x)))
        ),
        "empty" => json!(is_empty(v)),
        "if" => {
            if truthy(arg(args, "cond")) {
                arg(args, "then").clone()
            } else {
                arg(args, "else").clone()
            }
        }
        _ => Value::Null,
    }
}

fn in_range(n: f64, args: &Value) -> bool {
    num(arg(args, "min")).is_none_or(|lo| n >= lo) && num(arg(args, "max")).is_none_or(|hi| n <= hi)
}

/// `${path}` placed, `\${` a literal `${`.
fn format_string(t: &str, sc: &Scope<'_>) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(i) = rest.find("${") {
        if rest[..i].ends_with('\\') {
            out.push_str(&rest[..i - 1]);
            out.push_str("${");
            rest = &rest[i + 2..];
            continue;
        }
        out.push_str(&rest[..i]);
        let Some(close) = rest[i + 2..].find('}') else {
            out.push_str(&rest[i..]);
            return out;
        };
        out.push_str(&stringify(&sc.get(rest[i + 2..i + 2 + close].trim())));
        rest = &rest[i + 3 + close..];
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------------------------
// check

pub(crate) fn check_pointer(p: &str) -> std::result::Result<(), String> {
    let bad_escape = p
        .split('~')
        .skip(1)
        .any(|s| !(s.starts_with('0') || s.starts_with('1')));
    if bad_escape {
        return Err(format!(
            "`{p}` is not a JSON Pointer; write it like \"/runs/0/name\", or \"name\" inside a template (`~0` is ~, `~1` is /)"
        ));
    }
    Ok(())
}

/// Every expression inside `v` well formed, every function ours.
pub(crate) fn check(v: &Value, path: &str) -> Result<()> {
    match v {
        Value::Object(m) if m.contains_key("@path") => {
            let p = child(path, "@path");
            let Some(Value::String(s)) = m.get("@path") else {
                return err(
                    &p,
                    "`@path` is a JSON Pointer string, like \"/runs/0/name\"",
                );
            };
            check_pointer(s).or_else(|e| err(&p, e))?;
            match m.keys().find(|k| *k != "@path") {
                Some(k) => err(
                    &child(path, k),
                    "a `@path` stands alone: put other values beside it, not in it",
                ),
                None => Ok(()),
            }
        }
        Value::Object(m) if m.contains_key("@call") => {
            let p = child(path, "@call");
            let Some(Value::String(f)) = m.get("@call") else {
                return err(&p, "`@call` names a function, like \"formatString\"");
            };
            if !crate::functions().contains(&f.as_str()) {
                return err(
                    &p,
                    format!(
                        "unknown function `{f}`; use one of {}",
                        crate::functions().join(", ")
                    ),
                );
            }
            if let Some(k) = m.keys().find(|k| *k != "@call" && *k != "args") {
                return err(&child(path, k), "a `@call` takes only `args`");
            }
            match m.get("args") {
                None => Ok(()),
                Some(Value::Object(a)) => {
                    let ap = child(path, "args");
                    if f == "formatString" {
                        if let Some(t) = a.get("value").and_then(Value::as_str) {
                            check_template(t, &child(&ap, "value"))?;
                        }
                    }
                    for (k, x) in a {
                        if !(f == "formatString" && k == "value" && x.is_string()) {
                            check(x, &child(&ap, k))?;
                        }
                    }
                    Ok(())
                }
                Some(_) => err(
                    &child(path, "args"),
                    "`args` is an object of named arguments, like {\"value\": …}",
                ),
            }
        }
        Value::Object(m) => {
            if let Some(items) = template(m) {
                check_pointer(items).or_else(|e| err(&child(path, "path"), e))?;
                return check(&m["template"], &child(path, "template"));
            }
            for (k, x) in m {
                if k.starts_with('@') {
                    return err(
                        &child(path, k),
                        format!("`{k}`: only `@path` and `@call` start with `@`"),
                    );
                }
                check(x, &child(path, k))?;
            }
            Ok(())
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                check(x, &child(path, &i.to_string()))?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn check_template(t: &str, path: &str) -> Result<()> {
    let mut rest = t;
    while let Some(i) = rest.find("${") {
        if rest[..i].ends_with('\\') {
            rest = &rest[i + 2..];
            continue;
        }
        let Some(close) = rest[i + 2..].find('}') else {
            return err(
                path,
                "unterminated `${`; close it with `}`, or write `\\${` for a literal `${`",
            );
        };
        check_pointer(rest[i + 2..i + 2 + close].trim()).map_err(|m| BindError {
            path: path.to_owned(),
            message: m,
        })?;
        rest = &rest[i + 3 + close..];
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// values

/// Strings raw, `null` empty, whole numbers without `.0`, everything else as JSON.
pub fn stringify(v: &Value) -> String {
    format::stringify(v)
}

pub(crate) fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

fn is_empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}

/// `false`, `0`, `null`, `""`, `[]` and `{}` are false; everything else true.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        other => !is_empty(other),
    }
}

/// Equal, with numbers compared by value (`1` equals `1.0`) at the top level.
fn json_eq(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

fn order(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64()?.partial_cmp(&y.as_f64()?),
        (Value::String(x), Value::String(y)) => Some(x.cmp(y)),
        _ => None,
    }
}
