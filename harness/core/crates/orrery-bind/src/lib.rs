//! The binder (decisions 0095, 0122 §4), the only one.
//!
//! A surface is A2UI: a structure (`{catalogId, components}`, flat components with ids) plus
//! its data model. This crate resolves the A2UI expressions, templates and `Show` against the
//! data, so every first-party client draws the same bound tree: the host and ratatui link this
//! crate, Ink and the web shell load it as WebAssembly (`@getorrery/bind`). Held to the
//! fixtures in `harness/clients/conformance/binding/`.
//!
//! - [`check_structure`] refuses an unknown component, a missing or duplicate id, a child that
//!   is not there, and a malformed expression, naming the JSON path and the fix.
//! - [`bind`] resolves everything and returns the bound tree as JSON, `null` when the root is a
//!   hidden `Show`.
//! - [`bind_checked`] runs both and checks the bound tree against the typed
//!   `orrery_proto::catalog::Node` ([`check_bound`]); [`text`] gives its text form.
//! - [`action`] resolves a press: the event's name and its context, read from the data as it
//!   is now (typed values included, as the client lays them over the model).
//! - [`eval`] resolves one expression, for the host's rules and feeds.
//! - [`catalog::definition`] is our catalog in A2UI's catalog format, generated from the types.
//!
//! Expressions (decision 0122 §2): a literal, `{"@path": "<pointer>"}` (relative inside a
//! template: no leading `/`), or `{"@call": "<function>", "args": {…}}`. A plain string is
//! always literal text; text with values in it is `formatString` (`${/a}`, `${rel}`, and
//! `\${` for a literal `${`).
//!
//! Limits:
//! - A wrong prop inside a component is reported at its path in the bound tree: serde buffers
//!   tagged nodes, so the path stops at the node. The message names the type problem.
//! - A template (`children: {componentId, path}`, or a value `{path, template}`) reaches the
//!   outer data only by absolute paths (`/…`); relative ones read the item.
//! - Structures past [`MAX_DEPTH`] nesting or [`MAX_NODES`] bound nodes are refused; a big
//!   template over values (table rows) is bounded by the host's data-size limit, not here.
//! - A component outside our catalog is drawn by its fallback (`metadata.extensions
//!   .dev_getorrery.fallback`, a component id) unless the client knows it: one without a
//!   fallback is refused.
//! - `openUrl` as an action is the host's `open`; as a value it is its `url`.

pub mod catalog;
mod expr;
mod format;
#[cfg(feature = "wasm")]
pub mod wasm;

use orrery_proto::a2ui::{CATALOG_ID, EXTENSION_KEY, ROOT};
use orrery_proto::catalog::{CATALOG_IDS, FUNCTIONS, Node, text_form};
use serde_json::{Map, Value, json};
use serde_path_to_error::Segment;

pub use expr::{eval, stringify, truthy};
pub use format::timestamp;

/// Deepest nesting of components accepted. Bounds recursion and catches a child cycle; a
/// real surface is under 20.
pub const MAX_DEPTH: usize = 64;

/// Most nodes in one bound tree (after templates expand). Past this a client cannot draw it
/// usefully anyway; split the surface or page the data.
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
    /// "Now" in epoch ms, for `formatRelative`. An input so binding is deterministic.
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

/// The keys every component may carry besides its props.
const COMMON: &[&str] = &["id", "component", "weight", "accessibility", "metadata"];

/// Props that hold text: one whose path resolves to nothing draws empty.
const TEXT_PROPS: &[&str] = &[
    "value",
    "text",
    "label",
    "title",
    "href",
    "code",
    "prompt",
    "placeholder",
];

/// Props that name other components rather than hold values.
const STRUCTURAL: &[&str] = &["children", "child", "tabs", "when"];

/// What a catalog component becomes in the bound tree, and the props it renames.
fn kind_of(component: &str) -> Option<(&'static str, &'static [(&'static str, &'static str)])> {
    Some(match component {
        "Row" => ("row", &[]),
        "Column" => ("column", &[]),
        "Card" => ("box", &[]),
        "Tabs" => ("tabs", &[]),
        "Collapsible" => ("collapsible", &[]),
        "Divider" => ("divider", &[]),
        "Show" => ("show", &[]),
        "Text" => ("text", &[("text", "value")]),
        "Heading" => ("heading", &[]),
        "Link" => ("link", &[("text", "label"), ("url", "href")]),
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
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------------
// the structure

/// A structure's components, by id, with each one's index (for paths).
struct Surface<'a> {
    ours: bool,
    by_id: std::collections::HashMap<&'a str, (usize, &'a Map<String, Value>)>,
}

fn surface(structure: &Value) -> Result<Surface<'_>> {
    let Some(m) = structure.as_object() else {
        return err(
            "",
            r#"a surface is {"catalogId": "…", "components": [ … ]}: send createSurface's catalogId and components"#,
        );
    };
    let ours = match m.get("catalogId") {
        Some(Value::String(c)) => c == CATALOG_ID,
        Some(_) => return err("/catalogId", "`catalogId` must be a string"),
        None => {
            return err(
                "",
                format!("a surface needs its `catalogId`: ours is \"{CATALOG_ID}\""),
            );
        }
    };
    let Some(Value::Array(list)) = m.get("components") else {
        return err(
            "/components",
            "`components` must be an array of components, like [{\"id\": \"root\", \"component\": \"Text\", \"text\": \"hi\"}]",
        );
    };
    let mut by_id = std::collections::HashMap::new();
    for (i, c) in list.iter().enumerate() {
        let at = format!("/components/{i}");
        let Some(cm) = c.as_object() else {
            return err(
                &at,
                "a component is an object with an `id` and a `component`",
            );
        };
        let Some(Value::String(id)) = cm.get("id") else {
            return err(
                &child(&at, "id"),
                "a component needs an `id` (a string): children name it",
            );
        };
        if id.contains('@') {
            return err(
                &child(&at, "id"),
                format!("the id `{id}` holds `@`, which marks a template item: rename it"),
            );
        }
        if !matches!(cm.get("component"), Some(Value::String(_))) {
            return err(
                &child(&at, "component"),
                "a component needs `component`, the catalog name (`Text`, `Row`, …)",
            );
        }
        if by_id.insert(id.as_str(), (i, cm)).is_some() {
            return err(
                &child(&at, "id"),
                format!("two components share the id `{id}`: give each its own"),
            );
        }
    }
    Ok(Surface { ours, by_id })
}

/// Check a structure: ids unique, a `root`, every component in our catalog (or with a
/// fallback), every child there, every expression well formed, every function known. Uses
/// [`Limits::default`]. `catalog_ids` are the names this catalog takes.
pub fn check_structure(structure: &Value, catalog_ids: &[&str]) -> Result<()> {
    check_structure_with_limits(structure, catalog_ids, Limits::default())
}

/// [`check_structure`] with explicit limits (the host passes its `[limits]` keys).
pub fn check_structure_with_limits(
    structure: &Value,
    catalog_ids: &[&str],
    limits: Limits,
) -> Result<()> {
    let s = surface(structure)?;
    if !s.by_id.contains_key(ROOT) {
        return err(
            "/components",
            "no component has the id `root`: the surface draws the one called `root`",
        );
    }
    let mut ids: Vec<_> = s.by_id.iter().collect();
    ids.sort_by_key(|(_, (i, _))| *i);
    for (id, (i, cm)) in ids {
        let at = format!("/components/{i}");
        let name = cm["component"].as_str().unwrap_or_default();
        let known = s.ours && catalog_ids.contains(&name);
        if !known && fallback_of(cm).is_none() {
            return err(
                &child(&at, "component"),
                format!(
                    "`{name}` is not in our catalog ({}): use one of them, or give `metadata.extensions.{EXTENSION_KEY}.fallback`, the id of a component that is",
                    catalog_ids.join(", ")
                ),
            );
        }
        for (k, v) in cm.iter() {
            let p = child(&at, k);
            match k.as_str() {
                "id" | "component" | "accessibility" => {}
                "metadata" => {
                    if let Some(f) = fallback_of(cm) {
                        let fp = format!("{p}/extensions/{EXTENSION_KEY}/fallback");
                        if !s.by_id.contains_key(f) {
                            return err(&fp, format!("the fallback `{f}` is no component's id"));
                        }
                        if f == *id {
                            return err(&fp, "a component cannot be its own fallback");
                        }
                    }
                }
                "weight" if !v.is_u64() => {
                    return err(
                        &p,
                        "`weight` is a whole number: this child's share of the space",
                    );
                }
                "children" if known => children_ref(&s, v, &p)?,
                "when" if known && name == "Show" => expr::check(v, &p)?,
                "child" if known => one_ref(&s, v, &p)?,
                "tabs" if known && name == "Tabs" => {
                    let Value::Array(tabs) = v else {
                        return err(&p, r#"`tabs` is a list of {"title": "…", "child": "<id>"}"#);
                    };
                    for (j, tab) in tabs.iter().enumerate() {
                        let tp = child(&p, &j.to_string());
                        let Some(tm) = tab.as_object() else {
                            return err(&tp, r#"a tab is {"title": "…", "child": "<id>"}"#);
                        };
                        for (tk, tv) in tm {
                            match tk.as_str() {
                                "child" => one_ref(&s, tv, &child(&tp, tk))?,
                                "children" => children_ref(&s, tv, &child(&tp, tk))?,
                                _ => expr::check(tv, &child(&tp, tk))?,
                            }
                        }
                    }
                }
                "action" | "rowAction" => action_check(v, &p)?,
                _ => expr::check(v, &p)?,
            }
        }
        if known && name == "Show" && !(cm.contains_key("when") && cm.contains_key("child")) {
            return err(
                &at,
                r#"a `Show` needs `when` (a condition) and `child` (an id): {"component": "Show", "when": {"@path": "/open"}, "child": "body"}"#,
            );
        }
    }
    // Every reachable component, nested no deeper than the limit, and no cycle.
    depth(&s, ROOT, &mut Vec::new(), limits.max_depth)
}

/// Whether a component carries the secret mark, `metadata.extensions.dev_getorrery.secret` (decision 0127).
#[must_use]
pub fn secret_of(cm: &Map<String, Value>) -> bool {
    cm.get("metadata")
        .and_then(|m| m.pointer(&format!("/extensions/{EXTENSION_KEY}/secret")))
        .and_then(Value::as_bool)
        == Some(true)
}

/// Whether a surface (`{components: [...]}` or a `createSurface` body) holds a secret
/// `TextField` (decision 0127): its presses go to its owner only.
#[must_use]
pub fn holds_secret(structure: &Value) -> bool {
    structure
        .get("components")
        .and_then(Value::as_array)
        .is_some_and(|cs| {
            cs.iter().filter_map(Value::as_object).any(|c| {
                c.get("component").and_then(Value::as_str) == Some("TextField") && secret_of(c)
            })
        })
}

fn fallback_of(cm: &Map<String, Value>) -> Option<&str> {
    cm.get("metadata")?
        .pointer(&format!("/extensions/{EXTENSION_KEY}/fallback"))?
        .as_str()
}

fn one_ref(s: &Surface<'_>, v: &Value, path: &str) -> Result<()> {
    match v {
        Value::String(id) if s.by_id.contains_key(id.as_str()) => Ok(()),
        Value::String(id) => err(
            path,
            format!("no component has the id `{id}`: add it, or fix the id"),
        ),
        _ => err(path, "a child is a component's id (a string)"),
    }
}

/// `children`: a list of ids, or a template `{componentId, path}`.
fn children_ref(s: &Surface<'_>, v: &Value, path: &str) -> Result<()> {
    match v {
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                one_ref(s, x, &child(path, &i.to_string()))?;
            }
            Ok(())
        }
        Value::Object(m) => {
            let (Some(t), Some(Value::String(p))) = (m.get("componentId"), m.get("path")) else {
                return err(
                    path,
                    r#"children from data are {"componentId": "<id>", "path": "/items"}"#,
                );
            };
            if let Some(k) = m.keys().find(|k| *k != "componentId" && *k != "path") {
                return err(
                    &child(path, k),
                    "children from data take only `componentId` and `path`",
                );
            }
            expr::check_pointer(p).or_else(|m| err(&child(path, "path"), m))?;
            one_ref(s, t, &child(path, "componentId"))
        }
        _ => err(
            path,
            r#"`children` is a list of ids, or {"componentId": "<id>", "path": "/items"}"#,
        ),
    }
}

fn action_check(v: &Value, path: &str) -> Result<()> {
    let Some(m) = v.as_object() else {
        return err(
            path,
            r#"an action is {"event": {"name": "…", "context": { … }}}"#,
        );
    };
    if let Some(e) = m.get("event") {
        let ep = child(path, "event");
        let Some(em) = e.as_object() else {
            return err(&ep, r#"`event` is {"name": "…", "context": { … }}"#);
        };
        if !matches!(em.get("name"), Some(Value::String(n)) if !n.is_empty()) {
            return err(&child(&ep, "name"), "an event needs a `name`");
        }
        if let Some(c) = em.get("context") {
            expr::check(c, &child(&ep, "context"))?;
        }
        return Ok(());
    }
    if let Some(f) = m.get("functionCall") {
        return expr::check(f, &child(path, "functionCall"));
    }
    err(
        path,
        r#"an action is {"event": {"name": "…", "context": { … }}} or {"functionCall": {"@call": "openUrl", "args": {"url": "…"}}}"#,
    )
}

fn depth<'a>(s: &'a Surface<'a>, id: &'a str, stack: &mut Vec<&'a str>, max: usize) -> Result<()> {
    let Some((i, cm)) = s.by_id.get(id) else {
        return Ok(());
    };
    let at = format!("/components/{i}");
    if stack.contains(&id) {
        return err(
            &at,
            format!(
                "`{id}` is its own child, through its children: a component cannot hold one of its parents"
            ),
        );
    }
    if stack.len() > max {
        return err(
            &at,
            format!("components nest deeper than {max}: flatten it"),
        );
    }
    let mut next = Vec::new();
    for k in STRUCTURAL {
        match cm.get(*k) {
            Some(Value::String(c)) if *k != "when" => next.push(c.as_str()),
            Some(Value::Array(a)) if *k == "children" => {
                next.extend(a.iter().filter_map(Value::as_str))
            }
            Some(Value::Object(m)) if *k == "children" => {
                next.extend(m.get("componentId").and_then(Value::as_str))
            }
            Some(Value::Array(tabs)) if *k == "tabs" => {
                for t in tabs {
                    next.extend(t.get("child").and_then(Value::as_str));
                    if let Some(Value::Array(a)) = t.get("children") {
                        next.extend(a.iter().filter_map(Value::as_str));
                    }
                }
            }
            _ => {}
        }
    }
    next.extend(fallback_of(cm));
    stack.push(id);
    for c in next {
        depth(s, c, stack, max)?;
    }
    stack.pop();
    Ok(())
}

// ---------------------------------------------------------------------------------------
// bind

/// Bind `structure` to `data`. The structure is checked first (shape and expressions; the
/// catalog too, as [`check_structure`]), so a malformed structure fails the same way whatever
/// the data. Returns `Value::Null` when the root is a hidden `Show`.
pub fn bind(structure: &Value, data: &Value, ctx: &BindCtx) -> Result<Value> {
    check_structure_with_limits(structure, CATALOG_IDS, ctx.limits)?;
    let s = surface(structure)?;
    let mut b = Binder {
        s: &s,
        data,
        ctx,
        nodes: 0,
    };
    Ok(b.node(ROOT, "", 0)?.unwrap_or(Value::Null))
}

/// Check a bound tree against the typed catalog: every prop has its catalog type, and
/// [`Node::validate`] passes (heading levels, neutral callouts, duplicate tabs).
///
/// # Errors
///
/// The path is into the bound tree. A number bound into a string prop is refused: format it
/// (`formatNumber`) or put it in text (`formatString`) in the structure.
pub fn check_bound(bound: &Value) -> Result<Node> {
    let node: Node = serde_path_to_error::deserialize(bound).map_err(|e| BindError {
        path: pointer(e.path()),
        message: format!(
            "{}: the bound component does not match the catalog; \
             format a number (formatNumber), or put it in text (formatString), before it reaches a text prop",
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

/// [`bind`], then [`check_bound`]: the typed node a client draws. `Ok(None)` when the root is
/// a hidden `Show`.
///
/// # Errors
///
/// A structure error (path into the structure), or a bound-tree error from [`check_bound`].
pub fn bind_checked(structure: &Value, data: &Value, ctx: &BindCtx) -> Result<Option<Node>> {
    match bind(structure, data, ctx)? {
        Value::Null => Ok(None),
        bound => check_bound(&bound).map(Some),
    }
}

/// The text form (decision 0086) of [`bind_checked`]'s node: plain lines for headless output
/// and `session/read`. A hidden root gives `""`. Errors as [`bind_checked`].
pub fn text(structure: &Value, data: &Value, ctx: &BindCtx) -> Result<String> {
    Ok(bind_checked(structure, data, ctx)?
        .as_ref()
        .map(text_form)
        .unwrap_or_default())
}

struct Binder<'a> {
    s: &'a Surface<'a>,
    data: &'a Value,
    ctx: &'a BindCtx,
    nodes: usize,
}

/// A handle for a component bound at `scope` (a template item's absolute pointer, `""` at
/// the top): `id`, or `id@scope`. It keys client-local state and names the source of a press.
fn handle(id: &str, scope: &str) -> String {
    if scope.is_empty() {
        id.to_owned()
    } else {
        format!("{id}@{scope}")
    }
}

impl<'a> Binder<'a> {
    fn scope(&self, base: &str) -> expr::Scope<'a> {
        expr::Scope {
            data: self.data,
            base: base.to_owned(),
            now_ms: self.ctx.now_ms,
        }
    }

    /// The component `id` bound at `scope`; `None` when it is a hidden `Show`.
    fn node(&mut self, id: &str, scope: &str, d: usize) -> Result<Option<Value>> {
        let Some(&(i, cm)) = self.s.by_id.get(id) else {
            return Ok(None);
        };
        let at = format!("/components/{i}");
        if d > self.ctx.limits.max_depth {
            return err(&at, "components nest too deep: flatten it");
        }
        let name = cm["component"].as_str().unwrap_or_default();
        let sc = self.scope(scope);
        let known = self.s.ours && CATALOG_IDS.contains(&name);
        if name == "Show" && known {
            if !truthy(&expr::resolve(&cm["when"], &sc)) {
                return Ok(None);
            }
            let c = cm["child"].as_str().unwrap_or_default();
            return self.node(c, scope, d + 1);
        }
        self.nodes += 1;
        if self.nodes > self.ctx.limits.max_nodes {
            return err(
                &at,
                format!(
                    "the bound tree has more than {} nodes; page the data",
                    self.ctx.limits.max_nodes
                ),
            );
        }
        let h = handle(id, scope);
        let mut out = Map::new();
        if !known {
            // Not ours: the client draws it by name, else its fallback (decision 0123 §7).
            let mut props = Map::new();
            for (k, v) in cm {
                if !COMMON.contains(&k.as_str()) && !STRUCTURAL.contains(&k.as_str()) {
                    props.insert(k.clone(), expr::resolve(v, &sc));
                }
            }
            out.insert("type".into(), json!("custom"));
            out.insert("kind".into(), json!(name));
            out.insert("props".into(), Value::Object(props));
            if let Some(f) = fallback_of(cm)
                && let Some(fb) = self.node(f, scope, d + 1)?
            {
                out.insert("fallback".into(), fb);
            }
            return Ok(Some(self.common(out, cm, h)));
        }
        let (kind, renames) = kind_of(name).unwrap_or(("text", &[]));
        out.insert("type".into(), json!(kind));
        for (k, v) in cm {
            if COMMON.contains(&k.as_str()) {
                continue;
            }
            let key = renames
                .iter()
                .find(|(from, _)| *from == k)
                .map_or(k.as_str(), |(_, to)| *to);
            match (name, key) {
                (_, "children") => {
                    out.insert(
                        "children".into(),
                        Value::Array(self.children(v, scope, d, &at)?),
                    );
                }
                ("Card" | "Collapsible", "child") => {
                    let kids: Vec<Value> = v
                        .as_str()
                        .map(|c| self.node(c, scope, d + 1))
                        .transpose()?
                        .flatten()
                        .into_iter()
                        .collect();
                    out.insert("children".into(), Value::Array(kids));
                }
                ("Tabs", "tabs") => {
                    let mut tabs = Vec::new();
                    for (j, tab) in v.as_array().into_iter().flatten().enumerate() {
                        let label = tab
                            .get("title")
                            .or_else(|| tab.get("label"))
                            .map(|x| stringify(&expr::resolve(x, &sc)))
                            .unwrap_or_default();
                        let key = tab
                            .get("key")
                            .map(|x| stringify(&expr::resolve(x, &sc)))
                            .or_else(|| tab.get("child").and_then(Value::as_str).map(str::to_owned))
                            .unwrap_or_else(|| j.to_string());
                        let mut kids = Vec::new();
                        if let Some(c) = tab.get("child").and_then(Value::as_str) {
                            kids.extend(self.node(c, scope, d + 1)?);
                        }
                        if let Some(c) = tab.get("children") {
                            kids.extend(self.children(c, scope, d, &at)?);
                        }
                        tabs.push(json!({ "key": key, "label": label, "children": kids }));
                    }
                    out.insert("tabs".into(), Value::Array(tabs));
                }
                ("Button", "child") => {
                    let label = match v
                        .as_str()
                        .map(|c| self.node(c, scope, d + 1))
                        .transpose()?
                        .flatten()
                    {
                        Some(b) => check_bound(&b).map(|n| text_form(&n)).unwrap_or_default(),
                        None => String::new(),
                    };
                    out.insert("label".into(), json!(label));
                }
                ("Button", "variant") => {
                    let tone = match stringify(&expr::resolve(v, &sc)).as_str() {
                        "primary" => "primary",
                        "danger" => "danger",
                        _ => "default",
                    };
                    out.insert("tone".into(), json!(tone));
                }
                (_, "action" | "rowAction") => {
                    out.insert(key.into(), json!(h));
                }
                ("TextField" | "CheckBox" | "ChoicePicker", "value") => {
                    let (path, value) = match v.get("@path").and_then(Value::as_str) {
                        Some(p) => (sc.absolute(p), expr::resolve(v, &sc)),
                        None => (String::new(), expr::resolve(v, &sc)),
                    };
                    let value = match name {
                        "TextField" => json!(stringify(&value)),
                        "CheckBox" => json!(truthy(&value)),
                        _ => match value {
                            Value::Array(a) => {
                                Value::Array(a.iter().map(|x| json!(stringify(x))).collect())
                            }
                            Value::Null => json!([]),
                            one => json!([stringify(&one)]),
                        },
                    };
                    out.insert("path".into(), json!(path));
                    out.insert("value".into(), value);
                }
                ("ChoicePicker", "variant") => {
                    let multi = stringify(&expr::resolve(v, &sc)) == "multipleSelection";
                    out.insert("multi".into(), json!(multi));
                }
                ("ChoicePicker", "maxAllowedSelections") => {
                    if expr::resolve(v, &sc).as_u64().is_some_and(|n| n > 1) {
                        out.insert("multi".into(), json!(true));
                    }
                }
                ("Text", "variant") => {
                    if let Some(level) = stringify(&expr::resolve(v, &sc))
                        .strip_prefix('h')
                        .and_then(|n| n.parse::<u8>().ok())
                    {
                        out.insert("type".into(), json!("heading"));
                        out.insert("level".into(), json!(level.clamp(1, 3)));
                    } else if stringify(&expr::resolve(v, &sc)) == "caption" {
                        out.insert("style".into(), json!("muted"));
                    }
                }
                _ => match expr::resolve(v, &sc) {
                    // A path with nothing there: text draws empty, anything
                    // else is as if it were not given.
                    Value::Null if TEXT_PROPS.contains(&key) => {
                        out.insert(key.into(), json!(""));
                    }
                    Value::Null => {}
                    bound => {
                        out.insert(key.into(), bound);
                    }
                },
            }
        }
        // A heading from Text's variant keeps its words under `text`.
        if out.get("type") == Some(&json!("heading"))
            && let Some(v) = out.remove("value")
        {
            out.insert("text".into(), v);
        }
        // A List of components is a column of them; a List of `items` is a list.
        if name == "List" && out.contains_key("children") {
            out.insert("type".into(), json!("column"));
            for k in ["style", "action", "selected"] {
                out.remove(k);
            }
            if out
                .get("children")
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
                && let Some(e) = out.remove("empty")
            {
                out.insert(
                    "children".into(),
                    json!([{ "type": "text", "value": stringify(&e), "style": "muted" }]),
                );
            }
            out.remove("empty");
            out.remove("loading");
        }
        // A secret (decision 0127): drawn obscured whatever its variant says.
        if name == "TextField" && secret_of(cm) {
            out.insert("secret".into(), json!(true));
            out.insert("variant".into(), json!("obscured"));
        }
        if name == "Button" && !out.contains_key("label") {
            out.insert("label".into(), json!(""));
        }
        Ok(Some(self.common(out, cm, h)))
    }

    /// `key` (the handle) and `weight` on a bound node.
    fn common(&self, mut out: Map<String, Value>, cm: &Map<String, Value>, h: String) -> Value {
        out.insert("key".into(), json!(h));
        if let Some(w) = cm.get("weight") {
            out.insert("weight".into(), w.clone());
        }
        Value::Object(out)
    }

    /// `children`: ids in order, or a template over a list in the data.
    fn children(&mut self, v: &Value, scope: &str, d: usize, at: &str) -> Result<Vec<Value>> {
        let mut out = Vec::new();
        match v {
            Value::Array(ids) => {
                for c in ids.iter().filter_map(Value::as_str) {
                    out.extend(self.node(c, scope, d + 1)?);
                }
            }
            Value::Object(m) => {
                let t = m["componentId"].as_str().unwrap_or_default();
                let sc = self.scope(scope);
                let list = sc.absolute(m["path"].as_str().unwrap_or_default());
                match self.data.pointer(&list) {
                    None | Some(Value::Null) => {}
                    Some(Value::Array(items)) => {
                        for j in 0..items.len() {
                            out.extend(self.node(t, &format!("{list}/{j}"), d + 1)?);
                        }
                    }
                    Some(other) => {
                        return err(
                            &format!("{at}/children/path"),
                            format!(
                                "children from data need a list, but `{list}` holds {}: put a list there",
                                expr::kind(other)
                            ),
                        );
                    }
                }
            }
            _ => {}
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------------------
// actions

/// A press, resolved: what the client sends the host (decision 0122 §1).
#[derive(Debug, Clone, PartialEq)]
pub struct Pressed {
    /// The event's name: `prompt.send`, `state.inc`, or the owner's own.
    pub name: String,
    /// The component pressed (its id, without the template item).
    pub source_component_id: String,
    /// The event's context, read from the data now; `value` (a row's key, a chosen item)
    /// added when there is one.
    pub context: Value,
}

/// Resolve the press of the bound action `handle` (what the bound tree carries in `action`
/// or `rowAction`) against `data` as it is now. `value` is what was chosen (a row's key, an
/// item's value), `null` for a press.
///
/// # Errors
///
/// The handle names no component with an action: the bound tree and the structure differ,
/// and the client should bind again.
pub fn action(
    structure: &Value,
    data: &Value,
    handle: &str,
    value: &Value,
    ctx: &BindCtx,
) -> Result<Pressed> {
    let s = surface(structure)?;
    let (id, scope) = handle.split_once('@').unwrap_or((handle, ""));
    let Some(&(i, cm)) = s.by_id.get(id) else {
        return err(
            "",
            format!("no component `{id}` in this surface: bind it again"),
        );
    };
    let at = format!("/components/{i}");
    let Some(a) = cm.get("action").or_else(|| cm.get("rowAction")) else {
        return err(&at, format!("`{id}` has no action: bind it again"));
    };
    let sc = expr::Scope {
        data,
        base: scope.to_owned(),
        now_ms: ctx.now_ms,
    };
    let (name, mut context) = if let Some(e) = a.get("event") {
        (
            e.get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            e.get("context")
                .map_or_else(|| json!({}), |c| expr::resolve(c, &sc)),
        )
    } else if let Some(f) = a.get("functionCall") {
        // `openUrl` is the host's `open`, which shows the real target.
        let call = f.get("@call").and_then(Value::as_str).unwrap_or_default();
        if call != "openUrl" {
            return err(
                &child(&at, "action"),
                format!("`{call}` is not an action: an action's function is `openUrl`"),
            );
        }
        let url = f
            .pointer("/args/url")
            .map_or(Value::Null, |u| expr::resolve(u, &sc));
        ("open".to_owned(), json!({ "url": url }))
    } else {
        return err(
            &child(&at, "action"),
            "an action is an `event` or a `functionCall`",
        );
    };
    if !value.is_null() {
        if !context.is_object() {
            context = json!({});
        }
        context["value"] = value.clone();
    }
    Ok(Pressed {
        name,
        source_component_id: id.to_owned(),
        context,
    })
}

/// The functions `@call` takes, for [`catalog::definition`] and the checks.
pub fn functions() -> &'static [&'static str] {
    FUNCTIONS
}

// ---------------------------------------------------------------------------------------
// pattern

/// Whether `value` matches a `TextField`'s `validationRegexp` whole, as HTML's `pattern`
/// (decision 0095: one check for ratatui, Ink and the web shell).
///
/// Limits: `regex-lite` syntax (no look-around, no backreferences, no Unicode classes such as
/// `\p{L}`); compiled on every call. A pattern that does not compile is `Err` with the fix,
/// so a client shows it rather than passing the value.
pub fn match_pattern(pattern: &str, value: &str) -> std::result::Result<bool, String> {
    regex_lite::Regex::new(&format!("^(?:{pattern})$")).map(|re| re.is_match(value)).map_err(|e| {
        format!("the pattern `{pattern}` is not a valid regex ({e}); fix `validationRegexp` in the surface")
    })
}

#[cfg(test)]
mod tests;
