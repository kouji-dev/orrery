//! The binder (decision 0092 §2, plan 42 W1.2), the only one (decision 0095).
//!
//! A component is a *structure* (a tree of catalog nodes) plus *data*. This crate puts the
//! data into the structure, so every first-party client draws the same bound tree: the host
//! and ratatui link this crate, Ink and the web shell load it as WebAssembly (`@getorrery/bind`,
//! the `wasm` feature and module). Held to the fixtures in `harness/clients/conformance/binding/`.
//!
//! - [`bind`] resolves every binding form and returns a tree with no `$`-keys left.
//! - [`check_structure`] refuses an unknown node `type` and a malformed binding, naming the
//!   JSON path and the fix.
//! - [`apply_defaults`] fills a JSON Schema's `default`s into the data before binding.
//! - [`bind_checked`] runs all of the above and checks the bound tree against the typed
//!   `orrery_proto::catalog::Node` ([`check_bound`]); [`text`] gives its text form.
//!
//! Limits:
//! - [`bind`] works on `serde_json::Value` and checks shape only; use [`bind_checked`] for
//!   what a client draws.
//! - A wrong prop inside a node is reported at the node's path: serde buffers flattened and
//!   tagged nodes, so the path stops there. The message names the type problem.
//! - Item-relative pointers inside `each` cannot reach the outer data; compute it into the items.
//! - Condition operands are literals, never bindings.
//! - Nodes come from the structure only: `children` is a literal array or an `each` over data
//!   with a node template, never a raw `$data` (data cannot smuggle in unchecked nodes).
//! - Structures past [`MAX_DEPTH`] levels or [`MAX_NODES`] nodes are refused; a big `each`
//!   over values (table rows) is bounded by the host's data-size limit, not here.

mod format;
#[cfg(feature = "wasm")]
pub mod wasm;

use orrery_proto::catalog::{CATALOG_IDS, Node, text_form};
use serde_json::{Map, Value};
use serde_path_to_error::Segment;

/// Deepest structure accepted, in JSON levels (an object or array is one level each), so
/// about half as many nested nodes. Bounds recursion; a real component is under 20.
pub const MAX_DEPTH: usize = 64;

/// Most nodes in one structure, and in one bound tree (after `each` expands). Past this a
/// client cannot draw it usefully anyway; split the component or page the data.
pub const MAX_NODES: usize = 10_000;

/// The size limits; [`Limits::default`] is [`MAX_DEPTH`] and [`MAX_NODES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_depth: usize,
    pub max_nodes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_depth: MAX_DEPTH,
            max_nodes: MAX_NODES,
        }
    }
}

/// What binding needs besides the structure and data.
#[derive(Debug, Clone, Copy, Default)]
pub struct BindCtx {
    /// "Now" in epoch ms, for `format: "relative"`. An input so binding is deterministic.
    pub now_ms: i64,
    pub limits: Limits,
}

impl BindCtx {
    pub fn new(now_ms: i64) -> Self {
        Self {
            now_ms,
            limits: Limits::default(),
        }
    }
}

/// A refused structure or a binding the data cannot satisfy. `path` is the JSON Pointer of
/// the offending place in the structure (`""` is the root); from [`check_bound`] it is a
/// place in the bound tree instead. `message` says the fix.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}: {message}", if path.is_empty() { "(root)" } else { path.as_str() })]
pub struct BindError {
    pub path: String,
    pub message: String,
}

type Result<T> = std::result::Result<T, BindError>;

fn err<T>(path: &str, message: impl Into<String>) -> Result<T> {
    Err(BindError {
        path: path.to_owned(),
        message: message.into(),
    })
}

fn child(path: &str, key: &str) -> String {
    format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"))
}

const OPS: &[&str] = &["eq", "ne", "gt", "ge", "lt", "le", "in", "empty"];
const COMBINATOR_KEYS: &[&str] = &["all", "any", "then", "else"];

fn has_op(m: &Map<String, Value>) -> bool {
    OPS.iter().any(|op| m.contains_key(*op))
}

/// `{"all": …}` / `{"any": …}`, optionally with `then`/`else`, and nothing else.
fn is_combinator(m: &Map<String, Value>) -> bool {
    (m.contains_key("all") || m.contains_key("any"))
        && m.keys().all(|k| COMBINATOR_KEYS.contains(&k.as_str()))
}

// ---------------------------------------------------------------------------------------
// check

/// Check a structure: every node's `type` is in `catalog_ids`, `children` are node arrays,
/// bindings are well formed. Uses [`Limits::default`].
pub fn check_structure(
    structure: &Value,
    catalog_ids: &[&str],
) -> std::result::Result<(), BindError> {
    check_structure_with_limits(structure, catalog_ids, Limits::default())
}

/// [`check_structure`] with explicit limits (the host passes its `[limits]` keys).
pub fn check_structure_with_limits(
    structure: &Value,
    catalog_ids: &[&str],
    limits: Limits,
) -> std::result::Result<(), BindError> {
    Checker {
        ids: Some(catalog_ids),
        limits,
        nodes: 0,
    }
    .node(structure, "", 0)
}

struct Checker<'a> {
    /// `None` when binding: shape and bindings are checked, catalog membership is not.
    ids: Option<&'a [&'a str]>,
    limits: Limits,
    nodes: usize,
}

impl Checker<'_> {
    fn depth(&self, path: &str, depth: usize) -> Result<()> {
        if depth > self.limits.max_depth {
            return err(
                path,
                format!(
                    "structure is deeper than {} levels; flatten it",
                    self.limits.max_depth
                ),
            );
        }
        Ok(())
    }

    fn node(&mut self, v: &Value, path: &str, depth: usize) -> Result<()> {
        self.depth(path, depth)?;
        let Value::Object(m) = v else {
            return err(
                path,
                r#"expected a node: an object with a `type`, like {"type": "text", "value": "…"}"#,
            );
        };
        self.nodes += 1;
        if self.nodes > self.limits.max_nodes {
            return err(
                path,
                format!(
                    "more than {} nodes; split the component",
                    self.limits.max_nodes
                ),
            );
        }
        let ty = match m.get("type") {
            Some(Value::String(t)) => t.as_str(),
            Some(_) => {
                return err(
                    &child(path, "type"),
                    "`type` must be a string naming a catalog id",
                );
            }
            None => {
                return err(
                    path,
                    r#"a node needs a `type`, like {"type": "text", "value": "…"}"#,
                );
            }
        };
        if let Some(ids) = self.ids {
            if !ids.contains(&ty) {
                return err(
                    &child(path, "type"),
                    format!(
                        "unknown type `{ty}`; use a catalog id ({}), or `custom` with a `fallback`",
                        ids.join(", ")
                    ),
                );
            }
        }
        for (k, val) in m {
            let p = child(path, k);
            match k.as_str() {
                "type" => {}
                "visible" => self.cond(val, &p, depth + 1)?,
                "children" => self.node_list(val, &p, depth + 1, false)?,
                "fallback" => self.node(val, &p, depth + 1)?,
                "tabs" if ty == "tabs" => self.node_list(val, &p, depth + 1, true)?,
                k if k.starts_with('$') => return reserved(&p, k),
                _ => self.value(val, &p, depth + 1)?,
            }
        }
        Ok(())
    }

    /// `children` (or, with `tabs`, a tab list): a literal array, or `each` over data.
    fn node_list(&mut self, v: &Value, path: &str, depth: usize, tabs: bool) -> Result<()> {
        self.depth(path, depth)?;
        let what = if tabs { "tab" } else { "node" };
        match v {
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    self.list_item(x, &child(path, &i.to_string()), depth + 1, tabs)?;
                }
                Ok(())
            }
            Value::Object(m) if m.contains_key("$data") => {
                self.pointer(m, path)?;
                if let Some(k) = m.keys().find(|k| *k != "$data" && *k != "each") {
                    return err(
                        &child(path, k),
                        format!("a {what} list from data takes only `$data` and `each`"),
                    );
                }
                let Some(t) = m.get("each") else {
                    return err(
                        path,
                        format!(
                            r#"a {what} list from data needs `each`: {{"$data": "/items", "each": <{what}>}}"#
                        ),
                    );
                };
                self.list_item(t, &child(path, "each"), depth + 1, tabs)
            }
            _ => err(
                path,
                format!(
                    r#"expected an array of {what}s, or {{"$data": "/items", "each": <{what}>}}"#
                ),
            ),
        }
    }

    fn list_item(&mut self, v: &Value, path: &str, depth: usize, tab: bool) -> Result<()> {
        if !tab {
            return self.node(v, path, depth);
        }
        self.depth(path, depth)?;
        let Value::Object(m) = v else {
            return err(
                path,
                r#"expected a tab: {"key": "…", "label": "…", "children": [ … ]}"#,
            );
        };
        for (k, val) in m {
            let p = child(path, k);
            match k.as_str() {
                "children" => self.node_list(val, &p, depth + 1, false)?,
                k if k.starts_with('$') => return reserved(&p, k),
                _ => self.value(val, &p, depth + 1)?,
            }
        }
        Ok(())
    }

    fn value(&mut self, v: &Value, path: &str, depth: usize) -> Result<()> {
        self.depth(path, depth)?;
        match v {
            Value::String(s) => parse_interp(s).map(|_| ()).or_else(|m| err(path, m)),
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    self.value(x, &child(path, &i.to_string()), depth + 1)?;
                }
                Ok(())
            }
            Value::Object(m) if m.contains_key("$data") => self.binding(m, path, depth, true),
            Value::Object(m) if is_combinator(m) => self.combinator(m, path, depth, true),
            Value::Object(m) => {
                if m.contains_key("each") {
                    return err(
                        path,
                        r#"`each` needs `$data`: {"$data": "/items", "each": <template>}"#,
                    );
                }
                for (k, val) in m {
                    let p = child(path, k);
                    if k.starts_with('$') {
                        return reserved(&p, k);
                    }
                    self.value(val, &p, depth + 1)?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn pointer(&self, m: &Map<String, Value>, path: &str) -> Result<()> {
        let p = child(path, "$data");
        match m.get("$data") {
            Some(Value::String(s)) => check_pointer(s).or_else(|m| err(&p, m)),
            _ => err(
                &p,
                "`$data` must be a JSON Pointer string, like \"/runs/0/name\"",
            ),
        }
    }

    /// A `$data` object. `choice` is false where only a condition fits (`visible`, `all`/`any`).
    fn binding(
        &mut self,
        m: &Map<String, Value>,
        path: &str,
        depth: usize,
        choice: bool,
    ) -> Result<()> {
        self.pointer(m, path)?;
        for (k, val) in m {
            let p = child(path, k);
            match k.as_str() {
                "$data" => {}
                "each" | "then" | "else" | "format" if !choice => {
                    return err(
                        &p,
                        format!("a condition takes ops only; `{k}` is not allowed here"),
                    );
                }
                "format" => match val.as_str() {
                    Some(f) if format::FORMATS.contains(&f) => {}
                    _ => {
                        return err(
                            &p,
                            format!(
                                "unknown format {val}; use one of {}",
                                format::FORMATS.join(", ")
                            ),
                        );
                    }
                },
                "in" if !val.is_array() => {
                    return err(&p, "`in` takes an array, like [\"queued\", \"running\"]");
                }
                "empty" if !val.is_boolean() => return err(&p, "`empty` takes true or false"),
                op if OPS.contains(&op) => {}
                "each" | "then" | "else" => self.value(val, &p, depth + 1)?,
                k if k.starts_with('$') => return reserved(&p, k),
                _ => {
                    return err(
                        &p,
                        format!(
                            "unknown op `{k}`; a binding takes format, each, then, else and the ops {}",
                            OPS.join(" ")
                        ),
                    );
                }
            }
        }
        let tested = has_op(m) || m.contains_key("then") || m.contains_key("else");
        if m.contains_key("each") && (tested || m.contains_key("format")) {
            return err(
                path,
                "`each` cannot be combined with `format`, ops or `then`/`else`; split it",
            );
        }
        if m.contains_key("format") && tested {
            return err(
                path,
                "`format` cannot be combined with ops; put the formatted binding in `then`/`else`",
            );
        }
        Ok(())
    }

    fn combinator(
        &mut self,
        m: &Map<String, Value>,
        path: &str,
        depth: usize,
        choice: bool,
    ) -> Result<()> {
        for (k, val) in m {
            let p = child(path, k);
            match k.as_str() {
                "all" | "any" => {
                    let Value::Array(a) = val else {
                        return err(&p, format!("`{k}` takes an array of conditions"));
                    };
                    for (i, c) in a.iter().enumerate() {
                        self.cond(c, &child(&p, &i.to_string()), depth + 2)?;
                    }
                }
                _ if !choice => {
                    return err(
                        &p,
                        format!("a condition takes ops only; `{k}` is not allowed here"),
                    );
                }
                _ => self.value(val, &p, depth + 1)?,
            }
        }
        Ok(())
    }

    fn cond(&mut self, v: &Value, path: &str, depth: usize) -> Result<()> {
        self.depth(path, depth)?;
        match v {
            Value::Bool(_) => Ok(()),
            Value::Object(m) if m.contains_key("$data") => self.binding(m, path, depth, false),
            Value::Object(m) if is_combinator(m) => self.combinator(m, path, depth, false),
            _ => err(
                path,
                r#"expected a condition: true, false, {"$data": "/f", "gt": 0} or {"all": [ … ]}"#,
            ),
        }
    }
}

fn reserved<T>(path: &str, key: &str) -> Result<T> {
    err(
        path,
        format!("`{key}`: keys starting with `$` are reserved; only `$data` is used, rename it"),
    )
}

fn check_pointer(p: &str) -> std::result::Result<(), String> {
    let bad_escape = p
        .split('~')
        .skip(1)
        .any(|s| !(s.starts_with('0') || s.starts_with('1')));
    if !(p.is_empty() || p.starts_with('/')) || bad_escape {
        return Err(format!(
            "`{p}` is not a JSON Pointer; write it like \"/runs/0/name\" (`~0` is ~, `~1` is /)"
        ));
    }
    Ok(())
}

enum Piece<'a> {
    Lit(String),
    Ptr(&'a str),
}

/// Split `"${/a} of $${x}"` into literals and pointers. `$${` is a literal `${`.
fn parse_interp(s: &str) -> std::result::Result<Vec<Piece<'_>>, String> {
    let (b, mut out, mut lit) = (s.as_bytes(), Vec::new(), String::new());
    let (mut i, mut start) = (0, 0);
    while i < b.len() {
        // Only ever sliced at a `$`, which is ASCII, so always a char boundary.
        if b[i] == b'$' && s[i..].starts_with("$${") {
            lit.push_str(&s[start..i]);
            lit.push_str("${");
            i += 3;
            start = i;
        } else if b[i] == b'$' && s[i..].starts_with("${") {
            lit.push_str(&s[start..i]);
            let close = s[i + 2..]
                .find('}')
                .ok_or("unterminated `${`; close it with `}`, or write `$${` for a literal `${`")?;
            let ptr = &s[i + 2..i + 2 + close];
            check_pointer(ptr)?;
            out.push(Piece::Lit(std::mem::take(&mut lit)));
            out.push(Piece::Ptr(ptr));
            i += 3 + close;
            start = i;
        } else {
            i += 1;
        }
    }
    lit.push_str(&s[start..]);
    out.push(Piece::Lit(lit));
    Ok(out)
}

// ---------------------------------------------------------------------------------------
// bind

/// Bind `structure` to `data`. The structure is checked first (shape and bindings, not
/// catalog membership: use [`check_structure`] for that), so a malformed structure fails the
/// same way whatever the data. Returns `Value::Null` when the root's `visible` is false.
pub fn bind(
    structure: &Value,
    data: &Value,
    ctx: &BindCtx,
) -> std::result::Result<Value, BindError> {
    Checker {
        ids: None,
        limits: ctx.limits,
        nodes: 0,
    }
    .node(structure, "", 0)?;
    Ok(Binder { ctx, nodes: 0 }
        .node(structure, data, "")?
        .unwrap_or(Value::Null))
}

// ---------------------------------------------------------------------------------------
// typed

/// Check a bound tree against the typed catalog: every prop has its catalog type, and
/// [`Node::validate`] passes (heading levels, neutral callouts, duplicate tabs, custom kinds).
///
/// # Errors
///
/// The path is into the bound tree. A number bound into a string prop is refused: format it
/// (`format`) or interpolate it (`${…}`) in the structure.
pub fn check_bound(bound: &Value) -> std::result::Result<Node, BindError> {
    let node: Node = serde_path_to_error::deserialize(bound).map_err(|e| BindError {
        path: pointer(e.path()),
        message: format!(
            "{}: the bound node does not match the catalog; \
             format a number, or interpolate it, before it reaches a string prop",
            e.inner()
        ),
    })?;
    node.validate().map_err(|e| BindError {
        message: format!("`{}`: {}", e.component, e.problem),
        path: e.path,
    })?;
    Ok(node)
}

/// The JSON Pointer of a serde path: `children[0].value` is `/children/0/value`.
fn pointer(path: &serde_path_to_error::Path) -> String {
    path.iter().fold(String::new(), |p, seg| match seg {
        Segment::Seq { index } => child(&p, &index.to_string()),
        Segment::Map { key } | Segment::Enum { variant: key } => child(&p, key),
        Segment::Unknown => p,
    })
}

/// [`check_structure`] (catalog ids, with `ctx.limits`), then [`bind`], then [`check_bound`]:
/// the typed node a client draws. `Ok(None)` when the root's `visible` is false.
///
/// # Errors
///
/// A structure error (path into the structure), or a bound-tree error from [`check_bound`].
pub fn bind_checked(
    structure: &Value,
    data: &Value,
    ctx: &BindCtx,
) -> std::result::Result<Option<Node>, BindError> {
    check_structure_with_limits(structure, CATALOG_IDS, ctx.limits)?;
    match bind(structure, data, ctx)? {
        Value::Null => Ok(None),
        bound => check_bound(&bound).map(Some),
    }
}

/// The text form (decision 0086) of [`bind_checked`]'s node: plain lines for headless output
/// and `session/read`. A hidden root gives `""`. Errors as [`bind_checked`].
pub fn text(
    structure: &Value,
    data: &Value,
    ctx: &BindCtx,
) -> std::result::Result<String, BindError> {
    Ok(bind_checked(structure, data, ctx)?
        .as_ref()
        .map(text_form)
        .unwrap_or_default())
}

static NULL: Value = Value::Null;

fn lookup<'a>(scope: &'a Value, m: &Map<String, Value>) -> &'a Value {
    let p = m.get("$data").and_then(Value::as_str).unwrap_or("");
    scope.pointer(p).unwrap_or(&NULL)
}

struct Binder<'a> {
    ctx: &'a BindCtx,
    nodes: usize,
}

impl Binder<'_> {
    /// `None` when the node's `visible` is false.
    fn node(&mut self, v: &Value, scope: &Value, path: &str) -> Result<Option<Value>> {
        let Some(m) = v.as_object() else {
            return Ok(None);
        };
        if let Some(c) = m.get("visible") {
            if !self.cond(c, scope) {
                return Ok(None);
            }
        }
        self.nodes += 1;
        if self.nodes > self.ctx.limits.max_nodes {
            return err(
                path,
                format!(
                    "the bound tree has more than {} nodes; page the data",
                    self.ctx.limits.max_nodes
                ),
            );
        }
        let ty = m.get("type").and_then(Value::as_str).unwrap_or("");
        let mut out = Map::new();
        for (k, val) in m {
            let p = child(path, k);
            let bound = match k.as_str() {
                "visible" => continue,
                "type" => val.clone(),
                "children" => Value::Array(self.node_list(val, scope, &p, false)?),
                "tabs" if ty == "tabs" => Value::Array(self.node_list(val, scope, &p, true)?),
                "fallback" => match self.node(val, scope, &p)? {
                    Some(n) => n,
                    None => continue,
                },
                _ => self.value(val, scope, &p)?,
            };
            out.insert(k.clone(), bound);
        }
        Ok(Some(Value::Object(out)))
    }

    fn node_list(
        &mut self,
        v: &Value,
        scope: &Value,
        path: &str,
        tabs: bool,
    ) -> Result<Vec<Value>> {
        let mut out = Vec::new();
        match v {
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    out.extend(self.list_item(x, scope, &child(path, &i.to_string()), tabs)?);
                }
            }
            Value::Object(m) => {
                let t = &m["each"];
                let p = child(path, "each");
                for item in items(m, scope, path)? {
                    out.extend(self.list_item(t, item, &p, tabs)?);
                }
            }
            _ => {}
        }
        Ok(out)
    }

    fn list_item(
        &mut self,
        v: &Value,
        scope: &Value,
        path: &str,
        tab: bool,
    ) -> Result<Option<Value>> {
        if !tab {
            return self.node(v, scope, path);
        }
        let Some(m) = v.as_object() else {
            return Ok(None);
        };
        let mut out = Map::new();
        for (k, val) in m {
            let p = child(path, k);
            let bound = match k.as_str() {
                "children" => Value::Array(self.node_list(val, scope, &p, false)?),
                _ => self.value(val, scope, &p)?,
            };
            out.insert(k.clone(), bound);
        }
        Ok(Some(Value::Object(out)))
    }

    fn value(&mut self, v: &Value, scope: &Value, path: &str) -> Result<Value> {
        Ok(match v {
            Value::String(s) => Value::String(interpolate(s, scope)),
            Value::Array(a) => {
                let mut out = Vec::with_capacity(a.len());
                for (i, x) in a.iter().enumerate() {
                    out.push(self.value(x, scope, &child(path, &i.to_string()))?);
                }
                Value::Array(out)
            }
            Value::Object(m) if m.contains_key("$data") => self.binding(m, scope, path)?,
            Value::Object(m) if is_combinator(m) => {
                let ok = self.combinator(m, scope);
                self.choose(m, ok, scope, path)?
            }
            Value::Object(m) => {
                let mut out = Map::new();
                for (k, x) in m {
                    out.insert(k.clone(), self.value(x, scope, &child(path, k))?);
                }
                Value::Object(out)
            }
            other => other.clone(),
        })
    }

    fn binding(&mut self, m: &Map<String, Value>, scope: &Value, path: &str) -> Result<Value> {
        if has_op(m) || m.contains_key("then") || m.contains_key("else") {
            let ok = test(m, scope);
            return self.choose(m, ok, scope, path);
        }
        if let Some(t) = m.get("each") {
            let p = child(path, "each");
            let mut out = Vec::new();
            for item in items(m, scope, path)? {
                out.push(self.value(t, item, &p)?);
            }
            return Ok(Value::Array(out));
        }
        let d = lookup(scope, m);
        Ok(match m.get("format").and_then(Value::as_str) {
            Some(f) => Value::String(format::format(f, d, self.ctx.now_ms)),
            None => d.clone(),
        })
    }

    /// `then`/`else` when present (a missing branch is `null`), else the bool itself.
    fn choose(
        &mut self,
        m: &Map<String, Value>,
        ok: bool,
        scope: &Value,
        path: &str,
    ) -> Result<Value> {
        if !m.contains_key("then") && !m.contains_key("else") {
            return Ok(Value::Bool(ok));
        }
        let key = if ok { "then" } else { "else" };
        match m.get(key) {
            Some(b) => self.value(b, scope, &child(path, key)),
            None => Ok(Value::Null),
        }
    }

    fn cond(&self, v: &Value, scope: &Value) -> bool {
        match v {
            Value::Bool(b) => *b,
            Value::Object(m) if m.contains_key("$data") => test(m, scope),
            Value::Object(m) => self.combinator(m, scope),
            _ => false,
        }
    }

    fn combinator(&self, m: &Map<String, Value>, scope: &Value) -> bool {
        let list = |k: &str| m.get(k).and_then(Value::as_array).map(Vec::as_slice);
        list("all").is_none_or(|a| a.iter().all(|c| self.cond(c, scope)))
            && list("any").is_none_or(|a| a.iter().any(|c| self.cond(c, scope)))
    }
}

/// The array `each` walks: `null`/missing is empty, anything else not an array is refused.
fn items<'a>(m: &Map<String, Value>, scope: &'a Value, path: &str) -> Result<&'a [Value]> {
    match lookup(scope, m) {
        Value::Null => Ok(&[]),
        Value::Array(a) => Ok(a),
        other => err(
            path,
            format!(
                "`each` needs an array, but `{}` holds {}; put an array there or drop `each`",
                m["$data"].as_str().unwrap_or(""),
                kind(other)
            ),
        ),
    }
}

fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

fn interpolate(s: &str, scope: &Value) -> String {
    if !s.contains("${") {
        return s.to_owned();
    }
    // Checked before binding, so the parse cannot fail here.
    let pieces = parse_interp(s).unwrap_or_default();
    let mut out = String::new();
    for p in pieces {
        match p {
            Piece::Lit(l) => out.push_str(&l),
            Piece::Ptr(p) => out.push_str(&format::stringify(scope.pointer(p).unwrap_or(&NULL))),
        }
    }
    out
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

fn truthy(v: &Value) -> bool {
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

/// A `$data` condition: every op present holds; with no op, the value is truthy.
fn test(m: &Map<String, Value>, scope: &Value) -> bool {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let d = lookup(scope, m);
    if !has_op(m) {
        return truthy(d);
    }
    OPS.iter()
        .filter_map(|op| m.get(*op).map(|x| (*op, x)))
        .all(|(op, x)| match op {
            "eq" => json_eq(d, x),
            "ne" => !json_eq(d, x),
            "gt" => order(d, x) == Some(Greater),
            "ge" => matches!(order(d, x), Some(Greater | Equal)),
            "lt" => order(d, x) == Some(Less),
            "le" => matches!(order(d, x), Some(Less | Equal)),
            "in" => x
                .as_array()
                .is_some_and(|a| a.iter().any(|y| json_eq(d, y))),
            _ => is_empty(d) == x.as_bool().unwrap_or(true),
        })
}

// ---------------------------------------------------------------------------------------
// defaults

/// Fill a JSON Schema's `default`s into `data`: a missing object property gets its
/// `default`, recursively through `properties` and `items`.
///
/// Limits: no `$ref`, `allOf`/`oneOf`/`anyOf`, or `if`/`then`; a property present as `null`
/// is kept (null is a value); a missing object is not created unless it has its own
/// `default` (a `null` root counts as missing).
pub fn apply_defaults(schema: &Value, data: &Value) -> Value {
    let mut out = match (data, schema.get("default")) {
        (Value::Null, Some(d)) => d.clone(),
        _ => data.clone(),
    };
    fill(schema, &mut out);
    out
}

fn fill(schema: &Value, v: &mut Value) {
    match v {
        Value::Object(m) => {
            let Some(Value::Object(props)) = schema.get("properties") else {
                return;
            };
            for (k, s) in props {
                match m.get_mut(k) {
                    Some(x) => fill(s, x),
                    None => {
                        if let Some(d) = s.get("default") {
                            let mut d = d.clone();
                            fill(s, &mut d);
                            m.insert(k.clone(), d);
                        }
                    }
                }
            }
        }
        Value::Array(a) => {
            if let Some(items) = schema.get("items").filter(|i| i.is_object()) {
                a.iter_mut().for_each(|x| fill(items, x));
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------------------
// pattern

/// Whether `value` matches a form field's `pattern` whole, as HTML's `pattern` attribute
/// (decision 0095: one check for ratatui, Ink and the web shell).
///
/// Limits: `regex-lite` syntax (no look-around, no backreferences, no Unicode classes such as
/// `\p{L}`); compiled on every call.
/// A pattern that does not compile is `Err` with the fix, so a client shows it rather than
/// passing the value.
pub fn match_pattern(pattern: &str, value: &str) -> std::result::Result<bool, String> {
    regex_lite::Regex::new(&format!("^(?:{pattern})$")).map(|re| re.is_match(value)).map_err(|e| {
        format!("the field's pattern `{pattern}` is not a valid regex ({e}); fix `pattern` in the form's structure")
    })
}

#[cfg(test)]
mod tests;
