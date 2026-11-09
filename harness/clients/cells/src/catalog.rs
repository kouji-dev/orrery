//! Our catalog drawn (plan 42 W3.1, plan 50 step 4), and the local view state
//! a client keeps for it (W3.2, decision 0092 §6).
//!
//! A [`NodeKind::Component`](orrery_proto::NodeKind::Component) names an A2UI
//! surface's structure (`/ui/components/<name>`) and its data model; [`bound`]
//! binds them with `orrery-bind` and [`draw`] draws the bound [`Node`]. Boards: `design/`
//! `H1-Content-14…30`, `-33-box`, `-34-divider`, `-35-tabs`, `-36-ci-watch`,
//! `H2-Input-38-keys`, `H2-Feedback-39-states`.
//!
//! What stays in the client ([`View`]): the focused control, the selected tab,
//! open or closed, a list's cursor. Keyed by the node's `key`, else its JSON
//! path in the bound tree. Never sent: only a committed action leaves, as
//! `ui.intent {node, action, value}` ([`Reply::Act`]).
//!
//! # Limits
//!
//! - A `column`'s `wrap` is ignored (a column already stacks); `maxRows` counts
//!   rows, not children.
//! - A focused `link` sends `ui.intent {action: "open", value: href}`; the
//!   host opens it (and shows the real target). Opening is the host's, not here.
//! - Typing (a `textfield`, a free `question`) is an inner mode: Esc leaves it first, then is the host's (it dismisses the
//!   focused surface, decision 0088). The host must send [`Key::Char`] while
//!   [`typing`] is true and map its submit chord to [`Key::Submit`]. The caret
//!   is always at the end: no cursor movement inside the text.
//! - An input (`textfield`, `checkbox`, `choicepicker`) writes what is typed
//!   or chosen into [`View::values`] under `$<path>` (decision 0122 §4): it is
//!   laid over the data model before binding ([`overlay`]), so `Show` and the
//!   input itself follow it, and a press reads it ([`press`]). Nothing leaves
//!   the client until a button is pressed. An input whose value is a literal
//!   keeps it under `$#<handle>`.
//! - A `textfield`'s `pattern` is checked as it is typed against the whole
//!   value (as HTML's): a mismatch shows its `error` (else "must match
//!   `<pattern>`") under it. The check is `orrery_bind::match_pattern`, the one
//!   Ink and the web shell call too. It does not stop a press.
//! - A table row's `key` is what `rowAction` sends; a row without one sends
//!   its index.
//! - A single `choicepicker` cycles with ←/→ in place; there is no open
//!   choice list. A multiple one moves with ←/→ and toggles with Space.
//! - `align: center` draws left; `priority` drops the lowest first, then the
//!   rightmost; the first column never drops.
//! - A `question` sends `answer`. A `deadline_ms` is not counted down here.
//! - A `stream`'s timestamp is `HH:MM:SS` in the local zone; lines are cut,
//!   never wrapped.
//! - A `stat` change leads with `▲`/`▼` from its sign (`+`, `-` or `−`); a
//!   change with no non-zero digit has none.
//! - A `row` without `wrap` or `weight` that overflows: one-row children keep
//!   their widths and the row ends in `…` at the edge; taller children are
//!   squeezed in proportion.
//! - A `custom` is drawn by the client's own component when it installed one
//!   ([`set_custom_draw`]), else by its fallback, else its props as text.
//! - Data is the value at the node's `/data/...` pointer in the client's
//!   [`Data`] (`null` until it arrives). A refused update keeps the last good
//!   data drawn, with the refusal and its age; no good data yet draws the
//!   structure's refusal. The owner is not told by the client: the host already
//!   answered its `ui/a2ui` with the same error, and the line says so.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, RwLock};

use orrery_proto::catalog::{
    Align, ButtonTone, Column, Component, FieldStyle, FileStatus, ListStyle, LogLevel, Node,
    SpanStyle, TableCell, TableRow, TaskStyle, TextFieldVariant, Tone,
};
use orrery_proto::{NodeId, NodeKind, Status, Surface, SurfaceKind, TreeNode, UiDoc};
use serde::Deserialize;
use serde_json::Value;

use crate::el::content::{self, TextItem};
use crate::{
    BoxKind, BoxOpts, Item, Line, boxed, flow, flow_flat, g, hfit, len, pad, para, pr, ps, rule,
    sel, sp, spin, t, tr,
};

/// One component's local state. Keyed by node handle: its `key`, else its path.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct View {
    /// The control with the keys while the component has focus.
    #[serde(default)]
    pub focus: Option<String>,
    /// A `tabs`' selected tab, by tab key.
    #[serde(default)]
    pub tabs: BTreeMap<String, String>,
    /// A `collapsible`'s open, once a person toggled it.
    #[serde(default)]
    pub open: BTreeMap<String, bool>,
    /// A `list`'s, `table`'s, `tree`'s, `files`', `question`'s or `form`'s
    /// cursor, by index.
    #[serde(default)]
    pub cursor: BTreeMap<String, usize>,
    /// What a person typed or chose: an input's value under `$<path>` (laid
    /// over the data model) or `$#<handle>`, a `question`'s answer or picks.
    #[serde(default)]
    pub values: BTreeMap<String, Value>,
    /// The input being typed into (its value key): the inner mode Esc leaves.
    #[serde(default)]
    pub typing: Option<String>,
    /// What was found wrong with an input, by its value key, shown under it
    /// until it is edited.
    #[serde(default)]
    pub errors: BTreeMap<String, String>,
}

/// An input is being typed into: the host sends characters as [`Key::Char`]
/// and Esc as [`Key::Esc`] rather than taking them itself.
#[must_use]
pub fn typing(view: &View) -> bool {
    view.typing.is_some()
}

/// Every component's view, by UI document node id.
pub type Views = BTreeMap<String, View>;

/// The `/data` carrier as this client holds it (decision 0092 §4).
#[derive(Clone, Debug, Default)]
pub struct Data {
    /// The state root a node's `/data/<owner>/<id>` pointer resolves against.
    pub root: Value,
    /// Each node's last data that bound, by node id, with its age (`4s`).
    pub good: BTreeMap<String, (Value, String)>,
}

thread_local! {
    static SCOPE: RefCell<(Views, Option<String>, Data)> =
        const { RefCell::new((Views::new(), None, Data { root: Value::Null, good: BTreeMap::new() })) };
}

/// While alive, drawing reads these views; `active` is the node id with the
/// keys (its focus is drawn). Restores the previous scope on drop.
pub struct Scope((Views, Option<String>, Data));

impl Drop for Scope {
    fn drop(&mut self) {
        let prev = std::mem::take(&mut self.0);
        SCOPE.with(|s| *s.borrow_mut() = prev);
    }
}

/// Draw with this client's views (the `soft` pattern: a thread-local for the
/// length of one draw, so every caller of [`crate::from::node`] sees them).
#[must_use]
pub fn scope(views: Views, active: Option<String>, data: Data) -> Scope {
    Scope(SCOPE.with(|s| std::mem::replace(&mut *s.borrow_mut(), (views, active, data))))
}

/// A node's data now, and its last good data with its age.
fn scoped_data(id: &str, pointer: &str) -> (Value, Option<(Value, String)>) {
    SCOPE.with(|s| {
        let s = s.borrow();
        (
            s.2.root.pointer(pointer).cloned().unwrap_or(Value::Null),
            s.2.good.get(id).cloned(),
        )
    })
}

fn scoped(id: &str) -> (View, bool) {
    SCOPE.with(|s| {
        let s = s.borrow();
        (
            s.0.get(id).cloned().unwrap_or_default(),
            s.1.as_deref() == Some(id),
        )
    })
}

// ── Binding ─────────────────────────────────────────────────────────────────

/// What a component node is, bound.
#[derive(Clone, Debug, PartialEq)]
pub enum Bound {
    /// Its structure has not arrived.
    Waiting,
    /// Its root is `visible: false`.
    Hidden,
    /// The structure or its data was refused: path and fix.
    Refused(String),
    /// The tree to draw.
    Node(Node),
}

/// Bind a component's structure (`doc.components[component]`) to its data
/// (the value its pointer names, `null` when nothing is there yet).
#[must_use]
pub fn bound(doc: &UiDoc, component: &str, values: &Value) -> Bound {
    let Some(structure) = doc.components.get(component) else {
        return Bound::Waiting;
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    match orrery_bind::bind_checked(structure, values, &orrery_bind::BindCtx::new(now)) {
        Ok(Some(n)) => Bound::Node(n),
        Ok(None) => Bound::Hidden,
        Err(e) => Bound::Refused(e.to_string()),
    }
}

/// `values` with the inputs' typed values (`$<path>` in `view.values`) laid
/// over it: what binding and a press read (decision 0122 §4).
#[must_use]
pub fn overlay(values: &Value, view: &View) -> Value {
    let mut out = if values.is_object() {
        values.clone()
    } else {
        Value::Object(serde_json::Map::new())
    };
    for (k, v) in &view.values {
        if let Some(path) = k.strip_prefix('$').filter(|p| p.starts_with('/')) {
            set_path(&mut out, path, v.clone());
        }
    }
    out
}

/// `v` at JSON Pointer `path`, making the objects on the way.
fn set_path(doc: &mut Value, path: &str, v: Value) {
    let mut at = doc;
    let tokens: Vec<String> = path[1..]
        .split('/')
        .map(|t| t.replace("~1", "/").replace("~0", "~"))
        .collect();
    let Some((last, parents)) = tokens.split_last() else {
        return;
    };
    for t in parents {
        if !at.is_object() && !at.is_array() {
            *at = Value::Object(serde_json::Map::new());
        }
        at = match at {
            Value::Array(a) => match t.parse::<usize>().ok().and_then(|i| a.get_mut(i)) {
                Some(x) => x,
                None => return,
            },
            Value::Object(m) => m.entry(t.clone()).or_insert(Value::Null),
            _ => return,
        };
    }
    match at {
        Value::Object(m) => {
            m.insert(last.clone(), v);
        }
        Value::Array(a) => {
            if let Some(slot) = last.parse::<usize>().ok().and_then(|i| a.get_mut(i)) {
                *slot = v;
            }
        }
        other => {
            let mut m = serde_json::Map::new();
            m.insert(last.clone(), v);
            *other = Value::Object(m);
        }
    }
}

/// A press resolved against the surface (decision 0122 §1): its event's name
/// and `{sourceComponentId, context}`, read from `values` (laid over with the
/// typed values) as they are now. An action that is no component's
/// (`open`, `answer`) is given back as it is.
#[must_use]
pub fn press(
    doc: &UiDoc,
    component: &str,
    values: &Value,
    action: String,
    value: Value,
) -> (String, Value) {
    let Some(structure) = doc.components.get(component) else {
        return (action, value);
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    match orrery_bind::action(
        structure,
        values,
        &action,
        &value,
        &orrery_bind::BindCtx::new(now),
    ) {
        Ok(p) => (
            p.name,
            serde_json::json!({ "sourceComponentId": p.source_component_id, "context": p.context }),
        ),
        Err(_) => (action, value),
    }
}

/// The surfaces attached at `place` (`after.tool`, `after.message`, decision
/// 0124 §3), each bound with `site` at `/site` and drawn under a `⎿` label
/// naming its mod, in install order. An `after.tool` one is drawn only under
/// the tools its `match` names (a name, the name's last part, or a `*` glob).
/// Each row is shortened rather than wrapped, so nothing above it moves.
#[must_use]
pub fn attached_lines(
    doc: &UiDoc,
    place: orrery_proto::Placement,
    site: &Value,
    w: usize,
    m: bool,
) -> Vec<Line> {
    let tool = site.get("tool").and_then(Value::as_str).unwrap_or_default();
    let mut out = Vec::new();
    for (id, placed) in &doc.placed {
        if placed.placement != place {
            continue;
        }
        if place == orrery_proto::Placement::AfterTool
            && let Some(pat) = &placed.matches
            && !tool_matches(pat, tool)
        {
            continue;
        }
        let Some(NodeKind::Component { component, data }) = doc.nodes.get(id).map(|n| &n.kind)
        else {
            continue;
        };
        let (mut values, _) = scoped_data(id.as_str(), data);
        if !values.is_object() {
            values = Value::Object(serde_json::Map::new());
        }
        values["site"] = site.clone();
        let Bound::Node(n) = bound(doc, component, &values) else {
            continue;
        };
        let label = placed
            .title
            .clone()
            .unwrap_or_else(|| owner(component).to_owned());
        let body = draw(&n, &View::default(), false, w.saturating_sub(4).max(1), m);
        for (i, row) in body.into_iter().enumerate() {
            let mut line = vec![t(if i == 0 { "  ⎿ " } else { "    " }, "dd")];
            line.extend(row);
            if i == 0 {
                line.push(t(format!("  {label}"), "dd"));
            }
            out.push(hfit(line, w));
        }
    }
    out
}

/// Whether an `after.tool` `match` names `tool`: the name, its last part
/// (`bash` for `builtin.bash`), or a `*` glob of either.
fn tool_matches(pat: &str, tool: &str) -> bool {
    let last = tool.rsplit('.').next().unwrap_or(tool);
    let glob = |name: &str| {
        let parts: Vec<&str> = pat.split('*').collect();
        if parts.len() == 1 {
            return pat == name;
        }
        let mut rest = name;
        for (i, part) in parts.iter().enumerate() {
            if i == 0 {
                match rest.strip_prefix(part) {
                    Some(r) => rest = r,
                    None => return false,
                }
            } else if i == parts.len() - 1 {
                return rest.ends_with(part);
            } else if let Some(at) = rest.find(part) {
                rest = &rest[at + part.len()..];
            } else {
                return false;
            }
        }
        true
    };
    glob(tool) || glob(last)
}

/// The component's owner, from its name: `ci-watch.panel` is `ci-watch`'s.
fn owner(component: &str) -> &str {
    let c = component.strip_prefix("ext:").unwrap_or(component);
    c.split(['.', '#']).next().unwrap_or(c)
}

/// A component node of the UI document as rows (board H2-39 for its states).
#[must_use]
pub fn component_lines(
    doc: &UiDoc,
    id: &NodeId,
    component: &str,
    data: &str,
    w: usize,
    m: bool,
) -> Vec<Line> {
    let (values, good) = scoped_data(id.as_str(), data);
    let values = overlay(&values, &scoped(id.as_str()).0);
    match bound(doc, component, &values) {
        Bound::Waiting => vec![vec![
            spin("lv"),
            t(format!(" {} loading", owner(component)), "d"),
        ]],
        Bound::Hidden => vec![],
        // A refused update: the last good data stays drawn, then what failed and its age (board H2-39 error).
        Bound::Refused(why) => {
            if let Some((last, age)) = good
                && let Bound::Node(n) = bound(doc, component, &last)
            {
                let (view, active) = scoped(id.as_str());
                let mut o = draw(&n, &view, active, w, m);
                o.extend(crate::el::err_lines(
                    &format!("update refused · {why}"),
                    w,
                    m,
                ));
                o.extend(para(
                    vec![sp(2)],
                    &format!(
                        "Showing data from {age} ago. {} got the same error.",
                        owner(component)
                    ),
                    w,
                    "d",
                    None,
                ));
                return o;
            }
            let mut o = crate::el::err_lines(&format!("{component} refused · {why}"), w, m);
            o.extend(para(
                vec![sp(2)],
                &format!(
                    "Nothing of it is drawn. Tell its author, or /ext disable {}.",
                    owner(component)
                ),
                w,
                "d",
                None,
            ));
            o
        }
        Bound::Node(n) => {
            let (view, active) = scoped(id.as_str());
            draw(&n, &view, active, w, m)
        }
    }
}

// ── Handles and controls ────────────────────────────────────────────────────

fn handle(n: &Node, path: &str) -> String {
    n.key.clone().unwrap_or_else(|| {
        if path.is_empty() {
            "/".into()
        } else {
            path.into()
        }
    })
}

fn is_open(n: &Node, h: &str, view: &View) -> bool {
    match &n.component {
        Component::Collapsible { open, .. } => view.open.get(h).copied().unwrap_or(*open),
        _ => false,
    }
}

fn tab_at(n: &Node, h: &str, view: &View) -> usize {
    let Component::Tabs { tabs, selected } = &n.component else {
        return 0;
    };
    let by = |k: &str| tabs.iter().position(|tb| tb.key == k);
    view.tabs
        .get(h)
        .and_then(|k| by(k))
        .or_else(|| selected.as_deref().and_then(by))
        .unwrap_or(0)
}

fn cursor_at(n: &Node, h: &str, view: &View) -> usize {
    let Component::List {
        items, selected, ..
    } = &n.component
    else {
        return 0;
    };
    view.cursor
        .get(h)
        .copied()
        .filter(|i| *i < items.len())
        .or_else(|| {
            selected
                .as_deref()
                .and_then(|s| items.iter().position(|i| i.value == s))
        })
        .or_else(|| items.iter().position(|i| !i.disabled))
        .unwrap_or(0)
}

/// The children drawn now, with their paths: a closed collapsible's are not,
/// a `tabs`' are its selected tab's.
fn kids<'a>(n: &'a Node, path: &str, view: &View) -> Vec<(&'a Node, String)> {
    let each = |c: &'a [Node], base: String| {
        c.iter()
            .enumerate()
            .map(|(i, k)| (k, format!("{base}/children/{i}")))
            .collect()
    };
    match &n.component {
        Component::Row { children, .. }
        | Component::Column { children, .. }
        | Component::Box { children, .. }
        | Component::Stack { children, .. } => each(children, path.to_owned()),
        Component::Collapsible { children, .. } if is_open(n, &handle(n, path), view) => {
            each(children, path.to_owned())
        }
        Component::Tabs { tabs, .. } => {
            let i = tab_at(n, &handle(n, path), view);
            tabs.get(i).map_or_else(Vec::new, |tb| {
                each(&tb.children, format!("{path}/tabs/{i}"))
            })
        }
        Component::Custom {
            fallback: Some(f), ..
        } => vec![(f.as_ref(), format!("{path}/fallback"))],
        _ => vec![],
    }
}

fn focusable(n: &Node) -> bool {
    match &n.component {
        Component::Button { disabled, .. } => !disabled,
        Component::List {
            items,
            style,
            action,
            ..
        } => {
            (*style == Some(ListStyle::Select) || (style.is_none() && action.is_some()))
                && items.iter().any(|i| !i.disabled)
        }
        Component::Collapsible { .. }
        | Component::Link { .. }
        | Component::TextField { .. }
        | Component::CheckBox { .. }
        | Component::Question { .. } => true,
        Component::ChoicePicker { options, .. } => !options.is_empty(),
        Component::Tabs { tabs, .. } => tabs.len() > 1,
        Component::Table {
            rows, row_action, ..
        } => row_action.is_some() && !rows.is_empty(),
        Component::Tree { nodes, action, .. } => action.is_some() && !nodes.is_empty(),
        Component::Files { files, action, .. } => action.is_some() && !files.is_empty(),
        _ => false,
    }
}

fn controls<'a>(n: &'a Node, path: &str, view: &View, out: &mut Vec<(String, &'a Node)>) {
    if focusable(n) {
        out.push((handle(n, path), n));
    }
    for (k, p) in kids(n, path, view) {
        controls(k, &p, view, out);
    }
}

/// The focusable controls in Tab order: buttons, select lists, collapsibles,
/// tabs strips.
#[must_use]
pub fn control_handles(root: &Node, view: &View) -> Vec<String> {
    let mut v = Vec::new();
    controls(root, "", view, &mut v);
    v.into_iter().map(|(h, _)| h).collect()
}

// ── Keys ────────────────────────────────────────────────────────────────────

/// A key inside a focused component (decision 0083's reserved keys stay the
/// host's; these are what it means by them here, board H2-38).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// `↑` or `k`.
    Up,
    /// `↓` or `j`.
    Down,
    /// `←` or `h`.
    Left,
    /// `→` or `l`.
    Right,
    /// Activate: press, choose, toggle.
    Enter,
    /// Press or toggle.
    Space,
    /// The next control.
    Tab,
    /// The previous control.
    BackTab,
    /// A typed character, while [`typing`] (or to start typing).
    Char(char),
    /// Delete the last typed character.
    Backspace,
    /// Leave typing; else the host's.
    Esc,
    /// The client's submit chord: send a `textarea`, a form, an answer.
    Submit,
}

/// What a key did.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    /// Local state moved: redraw, send nothing.
    Moved,
    /// A committed action: send `ui.intent {node, action, value}`.
    Act {
        /// The action id.
        action: String,
        /// The chosen item's value, or null for a press.
        value: Value,
    },
    /// Not this component's: the host's own meaning applies.
    Pass,
}

/// Focus the first control when none is focused (F6 entering the surface).
pub fn enter(root: &Node, view: &mut View) {
    let c = control_handles(root, view);
    if !view.focus.as_ref().is_some_and(|f| c.contains(f)) {
        view.focus = c.into_iter().next();
    }
}

/// Apply a key to the focused control.
pub fn key(root: &Node, view: &mut View, k: Key) -> Reply {
    let mut ctl = Vec::new();
    controls(root, "", view, &mut ctl);
    if ctl.is_empty() {
        return Reply::Pass;
    }
    let Some(i) = view
        .focus
        .as_ref()
        .and_then(|f| ctl.iter().position(|(h, _)| h == f))
    else {
        view.focus = Some(ctl[0].0.clone());
        return Reply::Moved;
    };
    let (h, n) = (ctl[i].0.clone(), ctl[i].1);
    let step = |view: &mut View, back: bool| {
        view.typing = None;
        let j = if back {
            (i + ctl.len() - 1) % ctl.len()
        } else {
            (i + 1) % ctl.len()
        };
        view.focus = Some(ctl[j].0.clone());
        Reply::Moved
    };
    let vk = value_key(n, &h);
    // Typing is an inner mode: it takes every key but Tab, Esc and Submit.
    if let Some(tk) = view.typing.clone().filter(|tk| *tk == h || *tk == vk) {
        let mut text = view
            .values
            .get(&tk)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| start_text(n, &h, &tk, view));
        match k {
            Key::Char(c) => text.push(c),
            Key::Space => text.push(' '),
            Key::Backspace => {
                text.pop();
            }
            Key::Enter
                if matches!(
                    n.component,
                    Component::TextField {
                        variant: Some(TextFieldVariant::LongText),
                        ..
                    }
                ) =>
            {
                text.push('\n')
            }
            Key::Enter | Key::Esc => {
                view.typing = None;
                return Reply::Moved;
            }
            Key::Submit if matches!(n.component, Component::TextField { .. }) => {
                view.typing = None;
                return Reply::Moved;
            }
            Key::Submit => return submit(n, &h, view),
            Key::Tab | Key::BackTab => return step(view, k == Key::BackTab),
            _ => return Reply::Moved,
        }
        view.errors.remove(&tk);
        view.values.insert(tk, Value::String(text));
        return Reply::Moved;
    }
    view.typing = None;
    match (&n.component, k) {
        (_, Key::Tab) => step(view, false),
        (_, Key::BackTab) => step(view, true),
        (_, Key::Esc | Key::Backspace) => Reply::Pass,
        (Component::Question { .. }, Key::Submit) => submit(n, &h, view),
        (Component::TextField { .. }, Key::Enter | Key::Char(_)) => {
            if let Key::Char(c) = k {
                let mut text = start_text(n, &h, &vk, view);
                text.push(c);
                view.values.insert(vk.clone(), Value::String(text));
            }
            view.typing = Some(vk);
            Reply::Moved
        }
        (Component::CheckBox { value, .. }, Key::Enter | Key::Space | Key::Left | Key::Right) => {
            let now = view
                .values
                .get(&vk)
                .and_then(Value::as_bool)
                .unwrap_or(*value);
            view.values.insert(vk, Value::Bool(!now));
            Reply::Moved
        }
        (
            Component::ChoicePicker {
                options,
                value,
                multi: true,
                ..
            },
            Key::Left | Key::Right | Key::Space | Key::Enter,
        ) => {
            let oc = format!("{h}#");
            let o = at(view, &oc, options.len());
            match k {
                Key::Left => {
                    view.cursor.insert(oc, o.saturating_sub(1));
                }
                Key::Right => {
                    view.cursor.insert(oc, (o + 1).min(options.len() - 1));
                }
                _ => {
                    let mut picks = view.values.get(&vk).cloned().unwrap_or_else(|| {
                        Value::Array(value.iter().map(|v| Value::String(v.clone())).collect())
                    });
                    toggle(&mut picks, &options[o].value);
                    view.values.insert(vk, picks);
                }
            }
            Reply::Moved
        }
        (Component::ChoicePicker { options, value, .. }, Key::Left | Key::Right | Key::Enter) => {
            let now_v = view
                .values
                .get(&vk)
                .and_then(|v| {
                    v.as_array()
                        .and_then(|a| a.first())
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .or_else(|| value.first().cloned());
            let now = now_v.and_then(|v| options.iter().position(|o| o.value == v));
            let j = match (now, k) {
                (None, _) => 0,
                (Some(i), Key::Left) => i.saturating_sub(1),
                (Some(i), Key::Enter) => (i + 1) % options.len(),
                (Some(i), _) => (i + 1).min(options.len() - 1),
            };
            view.values.insert(
                vk,
                Value::Array(vec![Value::String(options[j].value.clone())]),
            );
            Reply::Moved
        }
        (Component::Link { href, .. }, Key::Enter) => Reply::Act {
            action: "open".into(),
            value: Value::String(href.clone()),
        },
        (Component::Table { rows, .. }, Key::Up | Key::Down) => move_cursor(view, h, rows.len(), k),
        (Component::Files { files, .. }, Key::Up | Key::Down) => {
            move_cursor(view, h, files.len(), k)
        }
        (
            Component::Table {
                rows,
                row_action: Some(a),
                ..
            },
            Key::Enter,
        ) => {
            let i = at(view, &h, rows.len());
            Reply::Act {
                action: a.0.clone(),
                // The row's key names it (decision 0092 §6); else its index.
                value: rows[i].key().map_or_else(|| Value::from(i), Value::from),
            }
        }
        (
            Component::Files {
                files,
                action: Some(a),
                ..
            },
            Key::Enter,
        ) => Reply::Act {
            action: a.0.clone(),
            value: Value::String(files[at(view, &h, files.len())].path.clone()),
        },
        (
            Component::Tree { nodes, action, .. },
            Key::Up | Key::Down | Key::Left | Key::Right | Key::Enter,
        ) => {
            let mut vis = Vec::new();
            tree_visible(nodes, "", &h, view, &mut vis);
            let c = at(view, &h, vis.len());
            let (p, node) = (vis[c].0.clone(), vis[c].1);
            let open_key = format!("{h}#{p}");
            let open = view.open.get(&open_key).copied().unwrap_or(node.expanded);
            match k {
                Key::Up | Key::Down => move_cursor(view, h, vis.len(), k),
                Key::Right if !open && !node.children.is_empty() => {
                    view.open.insert(open_key, true);
                    Reply::Moved
                }
                Key::Left if open => {
                    view.open.insert(open_key, false);
                    Reply::Moved
                }
                Key::Enter => match action {
                    Some(a) => Reply::Act {
                        action: a.0.clone(),
                        value: Value::String(node.id.clone().unwrap_or_else(|| node.label.clone())),
                    },
                    None => Reply::Moved,
                },
                _ => Reply::Moved,
            }
        }
        (
            Component::Question {
                choices,
                multi,
                default,
                ..
            },
            Key::Up | Key::Down | Key::Space | Key::Enter,
        ) if !choices.is_empty() => {
            // The cursor starts on the default, as drawn.
            view.cursor.entry(h.clone()).or_insert_with(|| {
                default
                    .as_ref()
                    .and_then(|d| choices.iter().position(|c| &c.value == d))
                    .unwrap_or(0)
            });
            match k {
                Key::Up | Key::Down => move_cursor(view, h, choices.len(), k),
                Key::Space if *multi => {
                    let c = at(view, &h, choices.len());
                    toggle(
                        view.values.entry(h).or_insert_with(|| Value::Array(vec![])),
                        &choices[c].value,
                    );
                    Reply::Moved
                }
                Key::Enter => submit(n, &h, view),
                _ => Reply::Pass,
            }
        }
        (Component::Question { choices, .. }, Key::Enter | Key::Char(_)) if choices.is_empty() => {
            if let Key::Char(c) = k {
                view.values.insert(h.clone(), Value::String(c.to_string()));
            }
            view.typing = Some(h);
            Reply::Moved
        }
        (Component::List { items, .. }, Key::Up | Key::Down) => {
            let at = cursor_at(n, &h, view);
            let next = if k == Key::Up {
                (0..at).rev().find(|j| !items[*j].disabled)
            } else {
                (at + 1..items.len()).find(|j| !items[*j].disabled)
            };
            view.cursor.insert(h, next.unwrap_or(at));
            Reply::Moved
        }
        (
            Component::List {
                items,
                action: Some(a),
                ..
            },
            Key::Enter,
        ) => match items.get(cursor_at(n, &h, view)) {
            Some(it) if !it.disabled => Reply::Act {
                action: a.0.clone(),
                value: Value::String(it.value.clone()),
            },
            _ => Reply::Moved,
        },
        (Component::Tabs { tabs, .. }, Key::Left | Key::Right) => {
            let at = tab_at(n, &h, view);
            let j = if k == Key::Left {
                at.saturating_sub(1)
            } else {
                (at + 1).min(tabs.len() - 1)
            };
            view.tabs.insert(h, tabs[j].key.clone());
            Reply::Moved
        }
        (Component::Collapsible { .. }, Key::Enter | Key::Space) => {
            let open = is_open(n, &h, view);
            view.open.insert(h, !open);
            Reply::Moved
        }
        (Component::Button { action, .. }, Key::Enter | Key::Space) => Reply::Act {
            action: action.0.clone(),
            value: Value::Null,
        },
        (_, Key::Up) => step(view, true),
        (_, Key::Down) => step(view, false),
        _ => Reply::Pass,
    }
}

/// A cursor over `n` entries, kept in range.
fn at(view: &View, h: &str, n: usize) -> usize {
    view.cursor
        .get(h)
        .copied()
        .unwrap_or(0)
        .min(n.saturating_sub(1))
}

fn move_cursor(view: &mut View, h: String, n: usize, k: Key) -> Reply {
    let c = at(view, &h, n);
    view.cursor.insert(
        h,
        if k == Key::Up {
            c.saturating_sub(1)
        } else {
            (c + 1).min(n.saturating_sub(1))
        },
    );
    Reply::Moved
}

/// Add `v` to a list of picks, or take it out.
fn toggle(picks: &mut Value, v: &str) {
    if !picks.is_array() {
        *picks = Value::Array(vec![]);
    }
    if let Some(a) = picks.as_array_mut() {
        match a.iter().position(|x| x.as_str() == Some(v)) {
            Some(i) => {
                a.remove(i);
            }
            None => a.push(Value::String(v.to_owned())),
        }
    }
}

fn picked(v: Option<&Value>, value: &str) -> bool {
    v.and_then(Value::as_array)
        .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(value)))
}

/// Where an input's typed value is kept: `$<path>` (laid over the data
/// model), or `$#<handle>` for one whose value is a literal.
fn value_key(n: &Node, h: &str) -> String {
    match &n.component {
        Component::TextField { path, .. }
        | Component::CheckBox { path, .. }
        | Component::ChoicePicker { path, .. }
            if !path.is_empty() =>
        {
            format!("${path}")
        }
        _ => format!("$#{h}"),
    }
}

/// What a value key starts as before anything is typed: the node's own value.
fn start_text(n: &Node, _h: &str, tk: &str, view: &View) -> String {
    match &n.component {
        Component::TextField { value, .. } => view
            .values
            .get(tk)
            .and_then(Value::as_str)
            .map_or_else(|| value.clone(), str::to_owned),
        _ => String::new(),
    }
}

/// Send what the focused input holds: an answer.
fn submit(n: &Node, h: &str, view: &mut View) -> Reply {
    view.typing = None;
    match &n.component {
        Component::Question { choices, multi, .. } => {
            let value = if choices.is_empty() {
                view.values
                    .get(h)
                    .cloned()
                    .unwrap_or(Value::String(String::new()))
            } else if *multi {
                view.values.get(h).cloned().unwrap_or(Value::Array(vec![]))
            } else {
                Value::String(choices[at(view, h, choices.len())].value.clone())
            };
            Reply::Act {
                action: "answer".into(),
                value,
            }
        }
        _ => Reply::Moved,
    }
}

/// What is wrong with `text` against a field's `pattern` (whole value, by
/// `orrery_bind::match_pattern`, so Ink and the web shell agree), `None` when it
/// matches. A pattern that does not compile is shown with its fix.
fn pattern_error(pattern: &str, text: &str, error: Option<&str>) -> Option<String> {
    match orrery_bind::match_pattern(pattern, text) {
        Ok(true) => None,
        Ok(false) => Some(error.map_or_else(|| format!("must match `{pattern}`"), str::to_owned)),
        Err(fix) => Some(fix),
    }
}

/// A tree's rows as drawn now, with their index paths (`/0/2`).
fn tree_visible<'a>(
    nodes: &'a [TreeNode],
    p: &str,
    h: &str,
    view: &View,
    out: &mut Vec<(String, &'a TreeNode)>,
) {
    for (i, n) in nodes.iter().enumerate() {
        let q = format!("{p}/{i}");
        let open = view
            .open
            .get(&format!("{h}#{q}"))
            .copied()
            .unwrap_or(n.expanded);
        out.push((q.clone(), n));
        if open {
            tree_visible(&n.children, &q, h, view, out);
        }
    }
}

fn tree_v(n: &TreeNode, p: &str, h: &str, view: &View, cur: Option<&str>) -> content::TreeNodeV {
    let open = view
        .open
        .get(&format!("{h}#{p}"))
        .copied()
        .unwrap_or(n.expanded);
    content::TreeNodeV {
        label: n.label.clone(),
        meta: (!open && !n.children.is_empty()).then(|| n.children.len().to_string()),
        dir: !n.children.is_empty() || open,
        expanded: open,
        children: n
            .children
            .iter()
            .enumerate()
            .map(|(i, c)| tree_v(c, &format!("{p}/{i}"), h, view, cur))
            .collect(),
        state: if open && n.children.is_empty() {
            "empty".into()
        } else {
            "ready".into()
        },
        error: None,
        disabled: false,
        selected: cur == Some(p),
    }
}

// ── Drawing ─────────────────────────────────────────────────────────────────

struct Cx<'a> {
    view: &'a View,
    active: bool,
    m: bool,
    /// Boxes around this node: a nested box takes square corners.
    depth: usize,
}

impl Cx<'_> {
    fn on(&self, h: &str) -> bool {
        self.active && self.view.focus.as_deref() == Some(h)
    }
}

/// A bound catalog node as rows at `w`; `active` draws `view.focus`.
#[must_use]
pub fn draw(n: &Node, view: &View, active: bool, w: usize, m: bool) -> Vec<Line> {
    node(
        n,
        "",
        &Cx {
            view,
            active,
            m,
            depth: 0,
        },
        w,
    )
}

/// What `el::render` takes for a catalog id: the bound node and the view.
#[derive(Clone, Debug, Deserialize)]
pub struct CatalogView {
    /// The bound node.
    pub node: Node,
    /// This client's state for it.
    #[serde(default)]
    pub view: View,
    /// It has the keys: its focus is drawn.
    #[serde(default)]
    pub active: bool,
}

/// [`draw`] as an element.
#[must_use]
pub fn element(p: &CatalogView, w: usize, m: bool) -> Vec<Item> {
    crate::items(draw(&p.node, &p.view, p.active, w, m))
}

fn lines_of(items: Vec<Item>, w: usize) -> Vec<Line> {
    crate::flow_items(items, w)
        .into_iter()
        .filter_map(|i| match i {
            Item::Line(l) => Some(l),
            _ => None,
        })
        .collect()
}

fn loading_row() -> Line {
    vec![spin("lv"), t(" loading", "d")]
}

fn empty_row(empty: Option<&String>) -> Line {
    vec![t(empty.map_or("nothing yet", String::as_str), "d")]
}

/// A tone's glyph and class: the glyph carries it without colour.
fn tone(tn: Tone) -> (&'static str, &'static str, &'static str) {
    match tn {
        Tone::Success => ("✓", "ok", "ok"),
        Tone::Error => ("✗", "er", "error"),
        Tone::Warning => ("!", "at", "warn"),
        Tone::Info => ("●", "lv", "info"),
        _ => ("·", "d", "note"),
    }
}

fn node(n: &Node, path: &str, cx: &Cx, w: usize) -> Vec<Line> {
    let h = handle(n, path);
    let m = cx.m;
    let column = |gap: usize| -> Vec<Line> {
        let mut o = Vec::new();
        for (i, (k, p)) in kids(n, path, cx.view).into_iter().enumerate() {
            if i > 0 {
                o.extend(std::iter::repeat_n(Vec::new(), gap));
            }
            o.extend(node(k, &p, cx, w));
        }
        o
    };
    match &n.component {
        Component::Button {
            label,
            tone: bt,
            disabled,
            ..
        } => vec![hfit(button(label, *bt, *disabled, cx.on(&h)), w)],
        Component::List {
            items,
            style,
            action,
            empty,
            loading,
            ..
        } => {
            let style = style.unwrap_or(if action.is_some() {
                ListStyle::Select
            } else {
                ListStyle::Bullet
            });
            list(n, &h, items, style, empty.as_ref(), *loading, cx, w)
        }
        Component::Command {
            line,
            output,
            exit,
            status,
        } => command(line, output, *exit, *status, w, m),
        Component::Collapsible { title, .. } => {
            let open = is_open(n, &h, cx.view);
            let on = cx.on(&h);
            let body: Vec<Line> = match &n.component {
                Component::Collapsible { children, .. } => children
                    .iter()
                    .enumerate()
                    .flat_map(|(i, k)| {
                        node(k, &format!("{path}/children/{i}"), cx, w.saturating_sub(2))
                    })
                    .collect(),
                _ => vec![],
            };
            let count = if body.is_empty() {
                "  empty".to_owned()
            } else {
                format!("  {} lines", body.len())
            };
            let hd = hfit(
                vec![
                    t(if open { "▾ " } else { "▸ " }, "d"),
                    t(title, if on { "b" } else { "i" }),
                    t(count, "d"),
                ],
                w,
            );
            let mut o = vec![if on { sel(hd) } else { hd }];
            if open {
                o.extend(body.into_iter().map(|l| [vec![t("│ ", "dd")], l].concat()));
            }
            o
        }
        Component::Row {
            gap,
            wrap,
            max_rows,
            ..
        } => row(
            &kids(n, path, cx.view),
            gap.map_or(2, usize::from),
            *wrap,
            *max_rows,
            cx,
            w,
        ),
        Component::Column { gap, max_rows, .. } => {
            // shortcut: a column's `wrap` is ignored (it already stacks); maxRows cuts rows.
            let mut o = column(gap.map_or(0, usize::from));
            if let Some(max) = max_rows.map(|r| r.max(1) as usize)
                && o.len() > max
            {
                let more = o.len() - (max - 1);
                o.truncate(max - 1);
                o.push(vec![t(format!("+{more} more"), "d")]);
            }
            o
        }
        Component::Stack { title, .. } => {
            let mut o = title
                .as_ref()
                .map(|ti| vec![rule(w, Some(vec![t(ti, "b")]), None, "dd", '─')])
                .unwrap_or_default();
            o.extend(column(0));
            o
        }
        Component::Box { title, .. } => {
            let mut ctl = Vec::new();
            controls(n, path, cx.view, &mut ctl);
            let focus = cx.active
                && ctl
                    .iter()
                    .any(|(c, _)| cx.view.focus.as_deref() == Some(c.as_str()));
            let inner = Cx {
                view: cx.view,
                active: cx.active,
                m,
                depth: cx.depth + 1,
            };
            let mut body = Vec::new();
            for (k, p) in kids(n, path, cx.view) {
                body.extend(node(k, &p, &inner, w.saturating_sub(4)));
            }
            let k = if focus {
                BoxKind::Heavy
            } else if cx.depth > 0 {
                BoxKind::Square
            } else {
                BoxKind::Round
            };
            let c = if focus {
                if m { "i" } else { "ac" }
            } else {
                "dd"
            };
            boxed(
                body,
                w,
                &BoxOpts {
                    k,
                    c: c.into(),
                    t: title.as_ref().map(|ti| vec![t(ti, "b")]),
                    ..Default::default()
                },
            )
        }
        Component::Divider { label } => vec![rule(
            w,
            label.as_ref().map(|l| vec![t(l, "d")]),
            None,
            "dd",
            '─',
        )],
        Component::Tabs { tabs, .. } => {
            let labels: Vec<&str> = tabs.iter().map(|tb| tb.label.as_str()).collect();
            let mut o = tab_strip(&labels, tab_at(n, &h, cx.view), w, cx.on(&h)).to_vec();
            o.extend(column(0));
            o
        }
        Component::Heading { text, level } => {
            let level = level.unwrap_or(1);
            let mut o = para(vec![], text, w, "b ac", None);
            let n = o
                .iter()
                .map(|l| len(l))
                .max()
                .unwrap_or(0)
                .clamp(1, w.max(1));
            match level {
                1 => o.push(vec![t("━".repeat(n), "ac")]),
                2 => o.push(vec![t("─".repeat(n), "dd")]),
                _ => {}
            }
            o
        }
        Component::Text {
            value,
            style,
            spans,
        } => {
            if spans.is_empty() {
                return content::text_lines(
                    &TextItem {
                        value: value.clone(),
                        style: crate::from::text_style(*style).into(),
                    },
                    w,
                    m,
                );
            }
            let base = crate::from::cell_class(*style).unwrap_or("i");
            let mut l: Line = Vec::new();
            for s in spans {
                match s.style {
                    Some(SpanStyle::Bold) => l.push(t(&s.text, "b")),
                    Some(SpanStyle::Dim) => l.push(t(&s.text, "d")),
                    Some(SpanStyle::Code) if m => l.push(t(format!("`{}`", s.text), "b")),
                    Some(SpanStyle::Code) => l.push(t(&s.text, "ac")),
                    Some(SpanStyle::Kbd) => {
                        l.extend([t("[", "dd"), t(&s.text, "d2"), t("]", "dd")])
                    }
                    Some(SpanStyle::File) => l.push(t(&s.text, "ac u")),
                    Some(SpanStyle::Elapsed) => l.push(t(&s.text, "d")),
                    _ => l.push(t(&s.text, base)),
                }
            }
            // Continuations start at the text's left edge, not under its first word.
            flow_flat(l, w)
        }
        Component::Badge { text, tone: tn } => {
            let (gl, c, _) = tone(tn.unwrap_or(Tone::Neutral));
            vec![hfit(vec![t(format!("{gl} {text}"), c)], w)]
        }
        Component::Callout {
            tone: tn,
            title,
            text,
        } => {
            let (gl, c, word) = tone(*tn);
            let mark = vec![g(m, gl, word, c), sp(1)];
            match title {
                Some(ti) => {
                    let mut o = vec![hfit([mark, vec![t(ti, "b")]].concat(), w)];
                    o.extend(para(vec![sp(2)], text, w, "i", None));
                    o
                }
                None => para(mark, text, w, "i", None),
            }
        }
        Component::Kv {
            items,
            empty,
            loading,
        } => {
            if items.is_empty() {
                return vec![if *loading {
                    loading_row()
                } else {
                    empty_row(empty.as_ref())
                }];
            }
            let lw = items
                .iter()
                .map(|i| i.label.chars().count())
                .max()
                .unwrap_or(0)
                .min(w / 3)
                .max(1);
            // At 40 columns a value that would wrap under a narrow label column
            // goes under its label instead, for every pair alike.
            let stacked = w < 52 && items.iter().any(|i| lw + 2 + i.value.chars().count() > w);
            let mut o = Vec::new();
            for it in items {
                if stacked {
                    o.push(vec![t(tr(&it.label, w), "d")]);
                    o.extend(para(vec![sp(2)], &it.value, w, "i", None));
                } else {
                    o.extend(para(
                        vec![t(ps(&it.label, lw), "d"), sp(2)],
                        &it.value,
                        w,
                        "i",
                        None,
                    ));
                }
            }
            if *loading {
                o.push(loading_row());
            }
            o
        }
        Component::Link { label, href } => {
            let mut l = vec![t(label, "ac u")];
            if href != label {
                l.extend([sp(1), t(format!("({href})"), "d")]);
            }
            let l = hfit(l, w);
            vec![if cx.on(&h) { sel(l) } else { l }]
        }
        Component::Code {
            code,
            language,
            line_numbers,
            start,
            highlight,
        } => {
            let first = start.unwrap_or(1);
            let rows: Vec<&str> = code.trim_end_matches('\n').split('\n').collect();
            let nw = (first + rows.len() as u64)
                .saturating_sub(1)
                .max(1)
                .to_string()
                .len();
            let mut o = vec![vec![
                t("┌ ", "dd"),
                t(language.as_deref().unwrap_or(""), "d"),
            ]];
            for (i, r) in rows.iter().enumerate() {
                let num = first + i as u64;
                let hi = highlight.contains(&num);
                let mut l = vec![if hi {
                    t("┃ ", if m { "i" } else { "ac" })
                } else {
                    t("│ ", "dd")
                }];
                if *line_numbers {
                    l.push(t(
                        format!("{} ", pr(&num.to_string(), nw)),
                        if hi { "b" } else { "d" },
                    ));
                }
                l.push(t(*r, if hi { "b" } else { "i" }));
                o.push(hfit(l, w));
            }
            o.push(vec![t("└", "dd")]);
            o
        }
        Component::Markdown { value, complete } => lines_of(
            content::markdown(
                &content::MarkdownView {
                    source: value.clone(),
                    streaming: !complete,
                    link: None,
                    dim: false,
                },
                w,
                m,
            ),
            w,
        ),
        Component::Table {
            columns,
            rows,
            row_action,
            empty,
            loading,
        } => table(
            columns,
            rows,
            (cx.on(&h) && row_action.is_some()).then(|| at(cx.view, &h, rows.len())),
            empty,
            *loading,
            w,
            m,
        ),
        Component::Tree {
            nodes,
            action,
            empty,
            loading,
        } => {
            if nodes.is_empty() {
                return vec![if *loading {
                    loading_row()
                } else {
                    empty_row(empty.as_ref())
                }];
            }
            let mut vis = Vec::new();
            tree_visible(nodes, "", &h, cx.view, &mut vis);
            let cur =
                (cx.on(&h) && action.is_some()).then(|| vis[at(cx.view, &h, vis.len())].0.clone());
            let tv = content::TreeView {
                nodes: nodes
                    .iter()
                    .enumerate()
                    .map(|(i, c)| tree_v(c, &format!("/{i}"), &h, cx.view, cur.as_deref()))
                    .collect(),
            };
            let mut o: Vec<Line> = lines_of(content::tree(&tv, w, m), w)
                .into_iter()
                .map(|l| hfit(l, w))
                .collect();
            if *loading {
                o.push(loading_row());
            }
            o
        }
        Component::Stream {
            lines,
            empty,
            loading,
            ..
        } => {
            if lines.is_empty() {
                return vec![if *loading {
                    loading_row()
                } else {
                    empty_row(empty.as_ref())
                }];
            }
            let mut o: Vec<Line> = lines
                .iter()
                .map(|l| {
                    let mut r = Vec::new();
                    if let Some(ts) = l.ts {
                        r.extend([t(hms(ts), "dd"), sp(1)]);
                    }
                    let c = match l.level {
                        Some(lv) => {
                            let (gl, c, word) = level(lv);
                            r.extend([g(m, gl, word, c), sp(1)]);
                            if lv == LogLevel::Error {
                                "er"
                            } else if lv == LogLevel::Debug {
                                "d"
                            } else {
                                "d2"
                            }
                        }
                        None => "d2",
                    };
                    r.push(t(&l.text, c));
                    hfit(r, w)
                })
                .collect();
            if *loading {
                o.push(loading_row());
            }
            o
        }
        Component::Stat {
            label,
            value,
            change,
            tone: tn,
            empty,
            loading,
        } => {
            if value.is_empty() {
                return vec![
                    vec![t(tr(label, w), "d")],
                    if *loading {
                        loading_row()
                    } else {
                        empty_row(empty.as_ref())
                    },
                ];
            }
            let c = tn.map_or("d", |x| tone(x).1);
            let mut v = vec![t(value, "b")];
            if let Some(ch) = change {
                v.push(t(format!(" {}{ch}", trend(ch)), if m { "d" } else { c }));
            }
            let mut o = vec![vec![t(tr(label, w), "d")], hfit(v, w)];
            if *loading {
                o.push(loading_row());
            }
            o
        }
        Component::Files {
            files,
            action,
            empty,
            loading,
        } => {
            if files.is_empty() {
                return vec![if *loading {
                    loading_row()
                } else {
                    empty_row(empty.as_ref())
                }];
            }
            let cur = (cx.on(&h) && action.is_some()).then(|| at(cx.view, &h, files.len()));
            let mut o: Vec<Line> = files
                .iter()
                .enumerate()
                .map(|(i, f)| file_row(f, cur == Some(i), w, m))
                .collect();
            if *loading {
                o.push(loading_row());
            }
            o
        }
        Component::Task {
            items,
            style,
            empty,
            loading,
        } => {
            let its: Vec<content::TaskItemV> = items
                .iter()
                .map(|i| content::TaskItemV {
                    text: i.label.clone(),
                    state: crate::from::task_state(i.status).into(),
                    note: None,
                })
                .collect();
            if items.is_empty() {
                return vec![if *loading {
                    loading_row()
                } else {
                    empty_row(empty.as_ref())
                }];
            }
            let mut o = Vec::new();
            for (i, it) in its.iter().enumerate() {
                // A pipeline joins its steps with `│`, so the order reads top to bottom.
                if i > 0 && *style == Some(TaskStyle::Pipeline) {
                    o.push(vec![t("│", "dd")]);
                }
                o.push(content::task_row(it, w, m));
            }
            if *loading {
                o.push(loading_row());
            }
            o
        }
        Component::TextField {
            label,
            value,
            placeholder,
            variant,
            rows,
            pattern,
            error,
            ..
        } => {
            let vk = value_key(n, &h);
            let text = cx
                .view
                .values
                .get(&vk)
                .and_then(Value::as_str)
                .map_or_else(|| value.clone(), str::to_owned);
            let err = cx
                .view
                .errors
                .get(&vk)
                .cloned()
                .or_else(|| error.clone())
                .or_else(|| {
                    pattern
                        .as_deref()
                        .filter(|_| !text.is_empty())
                        .and_then(|p| pattern_error(p, &text, None))
                });
            if *variant == Some(TextFieldVariant::LongText) {
                let mut o = area(
                    label.as_deref(),
                    placeholder.as_deref(),
                    &text,
                    *rows,
                    &h,
                    &vk,
                    cx,
                    w,
                );
                if let Some(e) = err {
                    o.extend(crate::el::err_lines(&e, w, m));
                }
                return o;
            }
            let typing = cx.on(&h) && cx.view.typing.as_deref() == Some(vk.as_str());
            let kind = if *variant == Some(TextFieldVariant::Obscured) {
                "secret"
            } else {
                "text"
            };
            let mut shown = text;
            if typing {
                shown.push('▏');
            }
            one_field(
                label.clone().unwrap_or_default(),
                kind,
                shown,
                placeholder.clone().unwrap_or_default(),
                err,
                &h,
                cx,
                w,
                m,
            )
        }
        Component::CheckBox {
            label,
            value,
            style,
            ..
        } => {
            let b = cx
                .view
                .values
                .get(&value_key(n, &h))
                .and_then(Value::as_bool)
                .unwrap_or(*value);
            let text = match (style, m) {
                (Some(FieldStyle::Toggle), true) => if b { "[on]" } else { "[off]" }.to_owned(),
                (Some(FieldStyle::Toggle), false) => if b { "◉ on" } else { "○ off" }.to_owned(),
                _ => choice_text(&[(String::new(), b)], None, false, m)
                    .trim_end()
                    .to_owned(),
            };
            one_field(
                label.clone(),
                "text",
                text,
                String::new(),
                None,
                &h,
                cx,
                w,
                m,
            )
        }
        Component::ChoicePicker {
            label,
            options,
            value,
            multi,
            style,
            ..
        } => {
            let vk = value_key(n, &h);
            let picks: Vec<String> = cx
                .view
                .values
                .get(&vk)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_else(|| value.clone());
            let opts: Vec<(String, bool)> = options
                .iter()
                .map(|o| (o.label.clone(), picks.contains(&o.value)))
                .collect();
            let (kind, text) = if *multi {
                let cur = cx
                    .on(&h)
                    .then(|| at(cx.view, &format!("{h}#"), options.len()));
                ("text", choice_text(&opts, cur, false, m))
            } else if *style == Some(FieldStyle::Radio) {
                ("text", choice_text(&opts, None, true, m))
            } else {
                (
                    "select",
                    options
                        .iter()
                        .find(|o| picks.first() == Some(&o.value))
                        .map(|o| o.label.clone())
                        .unwrap_or_default(),
                )
            };
            one_field(
                label.clone().unwrap_or_default(),
                kind,
                text,
                String::new(),
                None,
                &h,
                cx,
                w,
                m,
            )
        }
        Component::Question {
            prompt,
            choices,
            multi,
            default,
            ..
        } => {
            let on = cx.on(&h);
            if choices.is_empty() {
                let typed = cx.view.values.get(&h).and_then(Value::as_str).unwrap_or("");
                let typing = on && cx.view.typing.as_deref() == Some(h.as_str());
                let mut o = para(vec![t("? ", "b ac")], prompt, w, "b", None);
                let mut a = vec![
                    sp(2),
                    t(
                        if typed.is_empty() && !typing {
                            "enter to type an answer"
                        } else {
                            typed
                        },
                        if typed.is_empty() { "d" } else { "i" },
                    ),
                ];
                if typing {
                    a.push(t(" ", "cur"));
                }
                o.push(hfit(a, w));
                return o;
            }
            let picks = cx.view.values.get(&h);
            let qv = content::QuestionView {
                prompt: prompt.clone(),
                choices: choices
                    .iter()
                    .map(|c| content::ChoiceV {
                        label: if *multi {
                            let on = picked(picks, &c.value);
                            format!(
                                "{} {}",
                                if m {
                                    if on { "[x]" } else { "[ ]" }
                                } else if on {
                                    "■"
                                } else {
                                    "□"
                                },
                                c.label
                            )
                        } else {
                            c.label.clone()
                        },
                        hint: (default.as_deref() == Some(c.value.as_str()))
                            .then(|| "default".to_owned()),
                    })
                    .collect(),
                selected: cx.view.cursor.get(&h).copied().unwrap_or_else(|| {
                    default
                        .as_ref()
                        .and_then(|d| choices.iter().position(|c| &c.value == d))
                        .unwrap_or(0)
                }),
                countdown: None,
                error: None,
                answered: None,
            };
            lines_of(content::question(&qv, w, m), w)
                .into_iter()
                .map(|l| hfit(l, w))
                .collect()
        }
        Component::Progress { label, done, total } => match total {
            None => vec![hfit(vec![spin("lv"), t(format!(" {label}"), "i")], w)],
            Some(tot) => lines_of(
                content::progress(
                    &content::ProgressView {
                        label: label.clone(),
                        done: done.unwrap_or(0),
                        total: Some(*tot),
                        state: if *tot == 0 {
                            "empty".into()
                        } else {
                            "running".into()
                        },
                        note: None,
                        error: None,
                    },
                    w,
                    m,
                ),
                w,
            ),
        },
        Component::Chart {
            kind,
            title,
            unit,
            series,
            labels,
            empty,
            loading,
        } => {
            if series.iter().all(|s| s.values.is_empty()) {
                return vec![if *loading {
                    loading_row()
                } else {
                    empty_row(empty.as_ref())
                }];
            }
            let p = crate::el::chart::ChartView {
                kind: *kind,
                title: title.clone(),
                unit: unit.clone(),
                series: series.clone(),
                labels: labels.clone(),
                dim: false,
            };
            let mut o = crate::el::chart::chart_lines(&p, w, m);
            if *loading {
                o.push(loading_row());
            }
            o
        }
        Component::Raster {
            w: pw,
            h: ph,
            cells,
            labels,
            legend,
            alt,
        } => crate::el::chart::raster_lines(
            &crate::el::chart::RasterView {
                w: *pw,
                h: *ph,
                cells: cells.clone(),
                labels: labels.clone(),
                legend: legend.clone(),
                alt: alt.clone(),
                dim: false,
            },
            w,
            m,
        ),
        Component::Image {
            mime,
            data,
            alt,
            title,
            w: pw,
            h: ph,
        } => crate::el::chart::image_lines(
            &crate::el::chart::ImageView {
                mime: mime.clone(),
                data: data.clone(),
                alt: alt.clone(),
                title: title.clone(),
                w: *pw,
                h: *ph,
                dim: false,
            },
            w,
            m,
        ),
        Component::Diff { path, hunks } => crate::from::surface_lines(
            &Surface::new(SurfaceKind::Diff {
                path: path.clone(),
                hunks: hunks.clone(),
            }),
            &crate::from::Local::default(),
            w,
            m,
        ),
        Component::Custom {
            kind,
            props,
            fallback,
        } => {
            if let Some(rows) = custom_draw(kind, props, w) {
                return rows;
            }
            // Drawn by its fallback (focus included), else its props as text (decision 0093).
            let rows: Vec<content::Runs> = fallback
                .as_deref()
                .map(|f| node(f, &format!("{path}/fallback"), cx, w.saturating_sub(4)))
                .unwrap_or_default()
                .into_iter()
                .map(|l| {
                    l.into_iter()
                        .filter_map(|s| match s {
                            crate::Seg::T(x, c) => Some((x, c)),
                            _ => None,
                        })
                        .collect()
                })
                .collect();
            let mut pr: Vec<(String, String)> = match (fallback, props) {
                (None, Value::Object(map)) => map
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            v.as_str().map_or_else(|| v.to_string(), str::to_owned),
                        )
                    })
                    .collect(),
                _ => vec![],
            };
            pr.sort();
            let cv = content::CustomView {
                ns: kind.clone(),
                fallback: rows,
                props: pr,
                state: "fallback".into(),
                note: None,
                keys: None,
            };
            lines_of(content::custom(&cv, w, m), w)
                .into_iter()
                .map(|l| hfit(l, w))
                .collect()
        }
        // A kind newer than this build: its text form (decision 0086).
        _ => orrery_proto::catalog::text_form(n)
            .lines()
            .flat_map(|l| flow(vec![t(l, "i")], w))
            .collect(),
    }
}

/// A log level's glyph, class and word: the glyph carries it without colour.
fn level(lv: LogLevel) -> (&'static str, &'static str, &'static str) {
    match lv {
        LogLevel::Error => ("✗", "er", "error"),
        LogLevel::Warn => ("!", "at", "warn"),
        LogLevel::Info => ("●", "lv", "info"),
        _ => ("·", "dd", "debug"),
    }
}

/// A fixed UTC offset in seconds for [`hms`], or `i32::MIN`: the local zone.
static UTC_OFFSET: AtomicI32 = AtomicI32::new(i32::MIN);

/// Draw `stream` times at a fixed UTC offset (seconds) rather than the local
/// zone, so a snapshot reads the same on every machine. For tests.
#[doc(hidden)]
pub fn fix_utc_offset(secs: i32) {
    UTC_OFFSET.store(secs, Ordering::Relaxed);
}

/// Epoch ms as `HH:MM:SS`, local time (the reader's clock, board H1-Content-49).
fn hms(ms: u64) -> String {
    use chrono::TimeZone;
    let ms = i64::try_from(ms).unwrap_or(i64::MAX);
    let off = match UTC_OFFSET.load(Ordering::Relaxed) {
        i32::MIN => chrono::Local
            .timestamp_millis_opt(ms)
            .single()
            .map_or(0, |d| d.offset().local_minus_utc()),
        o => o,
    };
    let s = (ms / 1000 + i64::from(off)).rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// `▲ ` up, `▼ ` down, nothing for zero: a `stat` change's direction from its
/// sign, so its tone survives no colour.
fn trend(change: &str) -> &'static str {
    if !change.chars().any(|c| c.is_ascii_digit() && c != '0') {
        return "";
    }
    match change.trim_start().chars().next() {
        Some('+') => "▲ ",
        Some('-' | '−') => "▼ ",
        _ => "",
    }
}

/// How a client draws its own `custom` kinds (decision 0093): the rows for a
/// kind's props at a width, `None` for a kind it does not know.
pub type CustomDraw = dyn Fn(&str, &Value, usize) -> Option<Vec<Line>> + Send + Sync;

static CUSTOM_DRAW: RwLock<Option<Arc<CustomDraw>>> = RwLock::new(None);

/// Install the client's own components: every `custom` node or surface of a
/// kind it draws is drawn by it, at the width it is given (inside a `box` or a
/// `row`, the child's), with its own classes. One per process; `None` removes it.
pub fn set_custom_draw(f: Option<Arc<CustomDraw>>) {
    if let Ok(mut g) = CUSTOM_DRAW.write() {
        *g = f;
    }
}

/// The installed hook's rows for `kind`, each cut to `w`; `None` when there
/// is no hook or it does not draw `kind` (the fallback order applies).
#[must_use]
pub fn custom_draw(kind: &str, props: &Value, w: usize) -> Option<Vec<Line>> {
    let f = CUSTOM_DRAW.read().ok()?.clone()?;
    Some(f(kind, props, w)?.into_iter().map(|l| hfit(l, w)).collect())
}

/// `❯ M src/webhooks/retry.rs      +12 −3`: the status as a letter (it reads
/// without colour), the path cut from the left so its end stays.
fn file_row(f: &orrery_proto::catalog::FileEntry, on: bool, w: usize, m: bool) -> Line {
    let (gl, c) = match f.status {
        FileStatus::Added => ("A", "ok"),
        FileStatus::Deleted => ("D", "er"),
        FileStatus::Renamed => ("R", "lv"),
        _ => ("M", "at"),
    };
    let mut right = Vec::new();
    if let Some(a) = f.add {
        right.push(t(format!("+{a}"), if m { "d" } else { "ok" }));
    }
    if let Some(d) = f.del {
        if !right.is_empty() {
            right.push(sp(1));
        }
        right.push(t(format!("−{d}"), if m { "d" } else { "er" }));
    }
    let room = w.saturating_sub(4 + len(&right) + usize::from(!right.is_empty()));
    let left = vec![
        t(if on { "❯ " } else { "  " }, "ac"),
        t(gl, if m { "b" } else { c }),
        sp(1),
        t(
            crate::tr_l(&f.path, room.max(1)),
            if on {
                "b"
            } else if f.status == FileStatus::Deleted {
                "d"
            } else {
                "i"
            },
        ),
    ];
    let l = crate::lr(left, right, w, true);
    if on { sel(l) } else { l }
}

/// A catalog table through the table element: priority drops the lowest
/// first, then the rightmost; the first column stays.
#[allow(clippy::too_many_arguments)]
fn table(
    columns: &[Column],
    rows: &[TableRow],
    cur: Option<usize>,
    empty: &Option<String>,
    loading: bool,
    w: usize,
    m: bool,
) -> Vec<Line> {
    let n = columns.len();
    let prio = |j: usize| match &columns[j] {
        Column::Full { priority, .. } => priority.unwrap_or(u32::MAX),
        Column::Title(_) => u32::MAX,
    };
    let mut order: Vec<usize> = (1..n).collect();
    order.sort_by_key(|&j| (prio(j), std::cmp::Reverse(j)));
    // The element drops the highest `priority` first and never drops 0.
    let mut drop = vec![0u32; n];
    for (k, j) in order.iter().enumerate() {
        drop[*j] = (n - k) as u32;
    }
    let cols = columns
        .iter()
        .enumerate()
        .map(|(j, c)| content::Column {
            label: c.title().to_owned(),
            width: rows
                .iter()
                .map(|r| r.cells().get(j).map_or(0, |x| x.text().chars().count()))
                .chain(std::iter::once(c.title().chars().count()))
                .max()
                .unwrap_or(1)
                .min(40),
            align: matches!(
                c,
                Column::Full {
                    align: Some(Align::Right),
                    ..
                }
            )
            .then(|| "right".to_owned()),
            priority: drop[j],
            flex: j == 0,
            trim_left: false,
        })
        .collect();
    let rows = rows
        .iter()
        .map(|r| content::RowV {
            cells: r
                .cells()
                .iter()
                .map(|c| match c {
                    TableCell::Cell(x) => match crate::from::cell_class(x.style) {
                        Some(k) => content::CellV::Styled(x.text.clone(), k.into()),
                        None => content::CellV::Plain(x.text.clone()),
                    },
                    TableCell::Text(x) => content::CellV::Plain(x.clone()),
                })
                .collect(),
            disabled: false,
        })
        .collect::<Vec<_>>();
    let (state, note) = match (rows.is_empty(), loading) {
        (_, true) => ("loading", Some("loading".to_owned())),
        (true, false) => (
            "empty",
            Some(empty.clone().unwrap_or_else(|| "nothing yet".into())),
        ),
        _ => ("ready", None),
    };
    let tv = content::TableView {
        columns: cols,
        rows,
        sort: None,
        selected: cur,
        column: None,
        state: state.into(),
        note,
        error: None,
    };
    lines_of(content::table(&tv, w, m), w)
        .into_iter()
        .map(|l| hfit(l, w))
        .collect()
}

/// `◉ on` or `○ off`; `■ a  □ b` for picks, `›` before the one under the cursor.
fn choice_text(opts: &[(String, bool)], cur: Option<usize>, radio: bool, m: bool) -> String {
    opts.iter()
        .enumerate()
        .map(|(i, (l, on))| {
            let mark = match (m, radio, on) {
                (true, true, true) => "(•)",
                (true, true, false) => "( )",
                (true, false, true) => "[x]",
                (true, false, false) => "[ ]",
                (false, true, true) => "●",
                (false, true, false) => "○",
                (false, false, true) => "■",
                (false, false, false) => "□",
            };
            format!("{}{mark} {l}", if cur == Some(i) { "›" } else { "" })
        })
        .collect::<Vec<_>>()
        .join("  ")
}

/// One input through the form element, with no submit row: what the old
/// form drew per field, so a standalone input looks the same.
#[allow(clippy::too_many_arguments)]
fn one_field(
    label: String,
    kind: &str,
    value: String,
    placeholder: String,
    error: Option<String>,
    h: &str,
    cx: &Cx,
    w: usize,
    m: bool,
) -> Vec<Line> {
    let p = content::FormView {
        fields: vec![content::FieldV {
            label,
            kind: kind.into(),
            value,
            options: vec![],
            placeholder,
            short: None,
            error,
        }],
        focused: cx.on(h).then_some(0),
        state: "editing".into(),
        submit: String::new(),
        busy: None,
        reason: None,
    };
    content::form_lines(&p, w, m, false)
        .into_iter()
        .map(|l| hfit(l, w))
        .collect()
}

/// A `longText` field: a box of `rows` lines, the end kept in view.
#[allow(clippy::too_many_arguments)]
fn area(
    label: Option<&str>,
    placeholder: Option<&str>,
    text: &str,
    rows: Option<u16>,
    h: &str,
    vk: &str,
    cx: &Cx,
    w: usize,
) -> Vec<Line> {
    let on = cx.on(h);
    let typing = on && cx.view.typing.as_deref() == Some(vk);
    let iw = w.saturating_sub(4).max(1);
    let mut body: Vec<Line> = if text.is_empty() && !typing {
        vec![vec![t(tr(placeholder.unwrap_or(""), iw), "d")]]
    } else {
        text.split('\n')
            .flat_map(|l| {
                if l.is_empty() {
                    vec![vec![]]
                } else {
                    para(vec![], l, iw, "i", None)
                }
            })
            .collect()
    };
    if typing && let Some(last) = body.last_mut() {
        if len(last) < iw {
            last.push(t(" ", "cur"));
        } else {
            body.push(vec![t(" ", "cur")]);
        }
    }
    let tall = rows.map_or(3, usize::from).max(1);
    // Taller than its rows: the end stays in view, the rest is counted.
    if body.len() > tall {
        let cut = body.len() - tall + 1;
        body.drain(..cut);
        body.insert(0, vec![t(format!("↑ {cut} more"), "d")]);
    }
    body.resize(tall, Vec::new());
    let k = if on {
        BoxKind::Heavy
    } else if cx.depth > 0 {
        BoxKind::Square
    } else {
        BoxKind::Round
    };
    let c = if on {
        if cx.m { "i" } else { "ac" }
    } else {
        "dd"
    };
    let mut o = boxed(
        body,
        w,
        &BoxOpts {
            k,
            c: c.into(),
            t: label.map(|l| vec![t(l, "b")]),
            ..Default::default()
        },
    );
    if on {
        o.push(crate::keys(
            if typing {
                "esc done|enter new line"
            } else {
                "enter type"
            },
            w,
            2,
        ));
    }
    o
}

/// `[ Label ]`; danger leads with `!`, focus fills it (board H1-Content-24).
fn button(label: &str, tn: Option<ButtonTone>, disabled: bool, on: bool) -> Line {
    let danger = tn == Some(ButtonTone::Danger);
    let lab = if danger {
        format!("! {label}")
    } else {
        label.to_owned()
    };
    if on {
        return vec![t(format!("[ {lab} ]"), "b sel")];
    }
    let c = if disabled {
        "dd"
    } else {
        match tn {
            Some(ButtonTone::Primary) => "b ac",
            Some(ButtonTone::Danger) => "er",
            _ => "i",
        }
    };
    vec![t("[ ", "dd"), t(lab, c), t(" ]", "dd")]
}

#[allow(clippy::too_many_arguments)]
fn list(
    n: &Node,
    h: &str,
    items: &[orrery_proto::ListItem],
    style: ListStyle,
    empty: Option<&String>,
    loading: bool,
    cx: &Cx,
    w: usize,
) -> Vec<Line> {
    if items.is_empty() {
        return vec![if loading {
            loading_row()
        } else {
            empty_row(empty)
        }];
    }
    let narrow = w < 52;
    let focus = cx.on(h);
    let at = cursor_at(n, h, cx.view);
    let mut o = Vec::new();
    for (i, it) in items.iter().enumerate() {
        let on = style == ListStyle::Select && focus && i == at;
        let lead = match style {
            ListStyle::Bullet => "• ".to_owned(),
            ListStyle::Number => format!("{}. ", pr(&(i + 1).to_string(), 2)),
            _ if on => "❯ ".to_owned(),
            _ => "  ".to_owned(),
        };
        let lw = lead.chars().count();
        let detail = match (&it.detail, it.disabled && cx.m) {
            (Some(d), true) => format!("{d} · disabled"),
            (None, true) => "disabled".to_owned(),
            (d, false) => d.clone().unwrap_or_default(),
        };
        let lc = if it.disabled {
            "dd"
        } else if on {
            "b"
        } else {
            "i"
        };
        let mut rows = if narrow || detail.is_empty() {
            let mut r = vec![hfit(
                vec![t(lead, if on { "ac" } else { "d" }), t(&it.label, lc)],
                w,
            )];
            if !detail.is_empty() {
                r.push(hfit(vec![sp(lw as isize), t(detail, "d")], w));
            }
            r
        } else {
            vec![hfit(
                vec![
                    t(lead, if on { "ac" } else { "d" }),
                    t(ps(&it.label, 18), lc),
                    t(detail, "d"),
                ],
                w,
            )]
        };
        if on {
            rows = rows.into_iter().map(sel).collect();
        }
        o.extend(rows);
    }
    if loading {
        o.push(loading_row());
    }
    o
}

fn command(
    line: &str,
    output: &str,
    exit: Option<i32>,
    status: Option<Status>,
    w: usize,
    m: bool,
) -> Vec<Line> {
    let state = match (status, exit) {
        (Some(Status::Running | Status::Pending), _) => "running",
        (Some(Status::Failed), _) => "error",
        (_, Some(e)) if e != 0 => "error",
        (Some(Status::Done), _) | (_, Some(0)) => "ok",
        // Nothing says how it went: no mark at all, rather than a guess.
        _ => "blocked",
    };
    let view = content::CommandView {
        cmd: line.to_owned(),
        state: state.into(),
        status: exit.map(|e| format!("exit {e}")).unwrap_or_default(),
        output: output
            .trim_end_matches('\n')
            .lines()
            .map(|l| content::OutLine::Plain(l.to_owned()))
            .collect(),
        note: None,
        selected: false,
    };
    lines_of(crate::soft(|| content::command(&view, w, m)), w)
}

/// Children side by side (board H1-Content-22 `rowL`): `wrap` packs them into
/// rows by natural width, `maxRows` keeps that many and counts the rest;
/// without wrap a `weight` shares the width, else natural widths, squeezed.
fn row(
    kids: &[(&Node, String)],
    gap: usize,
    wrap: bool,
    max_rows: Option<u32>,
    cx: &Cx,
    w: usize,
) -> Vec<Line> {
    if kids.is_empty() {
        return vec![];
    }
    let mut one_line = true;
    let nat: Vec<usize> = kids
        .iter()
        .map(|(k, p)| {
            let d = node(k, p, cx, w);
            one_line &= d.len() <= 1;
            d.iter()
                .map(|l| len(l))
                .max()
                .unwrap_or(0)
                .clamp(1, w.max(1))
        })
        .collect();
    let join = |idx: &[usize], ws: &[usize]| -> Vec<Line> {
        let drawn: Vec<Vec<Line>> = idx
            .iter()
            .zip(ws)
            .map(|(i, wi)| node(kids[*i].0, &kids[*i].1, cx, *wi))
            .collect();
        let h = drawn.iter().map(Vec::len).max().unwrap_or(0);
        (0..h)
            .map(|r| {
                let mut l = Vec::new();
                for (j, d) in drawn.iter().enumerate() {
                    if j > 0 {
                        l.push(sp(gap as isize));
                    }
                    let cell = hfit(d.get(r).cloned().unwrap_or_default(), ws[j]);
                    l.extend(if j + 1 < drawn.len() {
                        pad(cell, ws[j])
                    } else {
                        cell
                    });
                }
                l
            })
            .collect()
    };
    if wrap {
        let mut rows: Vec<Vec<usize>> = Vec::new();
        let mut cur: Vec<usize> = Vec::new();
        let mut used = 0;
        for (i, cw) in nat.iter().enumerate() {
            if !cur.is_empty() && used + gap + cw > w {
                rows.push(std::mem::take(&mut cur));
                used = 0;
            }
            used += if cur.is_empty() { 0 } else { gap } + cw;
            cur.push(i);
        }
        rows.push(cur);
        let keep = max_rows.map_or(rows.len(), |r| (r.max(1) as usize).min(rows.len()));
        let mut more: usize = rows[keep..].iter().map(Vec::len).sum();
        rows.truncate(keep);
        // `maxRows` is a ceiling: the `+N more` tag goes on the last kept row,
        // giving up its items until it fits.
        if more > 0 {
            if let Some(last) = rows.last_mut() {
                let width = |r: &[usize]| {
                    r.iter().map(|i| nat[*i]).sum::<usize>() + gap * r.len().saturating_sub(1)
                };
                while last.len() > 1 && width(last) + 2 + format!("+{} more", more + 1).len() > w {
                    last.pop();
                    more += 1;
                }
            }
        }
        let mut out: Vec<Line> = rows[..keep]
            .iter()
            .flat_map(|r| join(r, &r.iter().map(|i| nat[*i]).collect::<Vec<_>>()))
            .collect();
        if more > 0 {
            let tag = t(format!("+{more} more"), "d");
            match out.last_mut() {
                Some(last) if len(last) + 2 + tag.width() <= w => last.extend([sp(2), tag]),
                _ => out.push(vec![tag]),
            }
        }
        return out;
    }
    let avail = w.saturating_sub(gap * (kids.len() - 1));
    let weights: Vec<usize> = kids
        .iter()
        .map(|(k, _)| k.weight.unwrap_or(0) as usize)
        .collect();
    let tw: usize = weights.iter().sum();
    let fixed: usize = nat
        .iter()
        .zip(&weights)
        .filter(|(_, wt)| **wt == 0)
        .map(|(n, _)| *n)
        .sum();
    let total: usize = nat.iter().sum();
    let ws: Vec<usize> = if tw > 0 {
        // Unweighted children keep their natural width; the weighted share the rest.
        let rest = avail.saturating_sub(fixed);
        nat.iter()
            .zip(&weights)
            .map(|(n, wt)| if *wt == 0 { *n } else { rest * wt / tw })
            .collect()
    } else if total <= avail {
        nat.clone()
    } else if one_line {
        // One-row children keep their widths and the row is cut at the edge:
        // only the last one shown ends in `…` (board H1-Content-42).
        let all: Vec<usize> = (0..kids.len()).collect();
        return join(&all, &nat).into_iter().map(|l| hfit(l, w)).collect();
    } else {
        nat.iter().map(|n| n * avail / total.max(1)).collect()
    };
    join(&(0..kids.len()).collect::<Vec<_>>(), &ws)
}

/// The labels over a rule, `━` under the selected one (board H1-Content-35
/// `tabStrip`). Overflow keeps the selected tab in view and counts what it
/// cuts on each side: `‹ +1 … +2 ›`; it never wraps.
fn tab_strip(tabs: &[&str], s: usize, w: usize, focus: bool) -> [Line; 2] {
    let n = tabs.len();
    if n == 0 {
        return [vec![], vec![t("─".repeat(w), "dd")]];
    }
    let s = s.min(n - 1);
    let lab: Vec<String> = tabs.iter().map(|x| format!(" {x} ")).collect();
    let sum = |a: usize, b: usize| lab[a..=b].iter().map(|x| x.chars().count()).sum::<usize>();
    let room = |a: usize, b: usize| {
        w.saturating_sub(if a > 0 { 5 } else { 0 } + if b < n - 1 { 5 } else { 0 })
    };
    let (mut a, mut b) = (0, n - 1);
    while sum(a, b) > room(a, b) && b > a {
        if b > s {
            b -= 1;
        } else {
            a += 1;
        }
    }
    let mut top: Line = if a > 0 {
        vec![t(format!("‹ +{a} "), "d")]
    } else {
        vec![]
    };
    let mut bot: Line = if a > 0 {
        vec![t("─".repeat(5), "dd")]
    } else {
        vec![]
    };
    for (i, l) in lab.iter().enumerate().take(b + 1).skip(a) {
        let on = i == s;
        top.push(t(
            l,
            if on {
                if focus { "b ac" } else { "b" }
            } else {
                "d"
            },
        ));
        let k = l.chars().count();
        bot.push(if on {
            t("━".repeat(k), if focus { "ac" } else { "i" })
        } else {
            t("─".repeat(k), "dd")
        });
    }
    if b < n - 1 {
        top.push(t(format!(" +{} ›", n - 1 - b), "d"));
    }
    let fill = w.saturating_sub(len(&bot));
    bot.push(t("─".repeat(fill), "dd"));
    [hfit(top, w), hfit(bot, w)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn n(v: Value) -> Node {
        serde_json::from_value(v).expect("a catalog node")
    }

    fn rows(l: &[Line]) -> Vec<String> {
        l.iter()
            .map(|r| crate::plain(r).trim_end().to_owned())
            .collect()
    }

    #[test]
    fn tabs_overflow_keeps_the_selected_in_view_and_counts_the_rest() {
        let tabs = [
            "Runs",
            "Flaky (4)",
            "Logs",
            "Artifacts",
            "Settings",
            "History",
        ];
        let [top, _] = tab_strip(&tabs, 4, 40, true);
        let s = crate::plain(&top);
        assert!(
            s.contains("Settings") && s.contains('‹') && s.contains('›'),
            "{s}"
        );
        assert!(len(&top) <= 40);
    }

    #[test]
    fn a_wrapped_row_moves_what_does_not_fit_and_counts_past_max_rows() {
        let b = |l: &str| json!({"type": "badge", "text": l, "tone": "success"});
        let r = n(json!({"type": "row", "wrap": true, "maxRows": 1,
            "children": [b("lint"), b("unit"), b("e2e"), b("preview-deploy"), b("docs"), b("storybook")]}));
        let o = rows(&draw(&r, &View::default(), false, 40, false));
        assert_eq!(o.len(), 1, "{o:?}");
        assert!(o[0].contains("more"), "{o:?}");
    }

    #[test]
    fn keys_move_between_controls_and_send_only_committed_actions() {
        let root = n(json!({"type": "column", "children": [
            {"type": "list", "key": "runs", "style": "select", "action": "open",
             "items": [{"value": "a", "label": "a"}, {"value": "b", "label": "b", "disabled": true}, {"value": "c", "label": "c"}]},
            {"type": "button", "key": "rerun", "label": "Rerun", "action": "rerun"},
            {"type": "button", "label": "Off", "action": "x", "disabled": true}
        ]}));
        let mut v = View::default();
        enter(&root, &mut v);
        assert_eq!(v.focus.as_deref(), Some("runs"));
        assert_eq!(key(&root, &mut v, Key::Down), Reply::Moved);
        assert_eq!(
            v.cursor.get("runs"),
            Some(&2),
            "the disabled item is skipped"
        );
        assert_eq!(
            key(&root, &mut v, Key::Enter),
            Reply::Act {
                action: "open".into(),
                value: json!("c")
            }
        );
        assert_eq!(key(&root, &mut v, Key::Tab), Reply::Moved);
        assert_eq!(v.focus.as_deref(), Some("rerun"));
        assert_eq!(
            key(&root, &mut v, Key::Space),
            Reply::Act {
                action: "rerun".into(),
                value: Value::Null
            }
        );
        assert_eq!(
            key(&root, &mut v, Key::Tab),
            Reply::Moved,
            "the disabled button is skipped"
        );
        assert_eq!(v.focus.as_deref(), Some("runs"));
    }

    #[test]
    fn tabs_and_collapsibles_are_local() {
        let root = n(json!({"type": "column", "children": [
            {"type": "tabs", "key": "t", "tabs": [
                {"key": "a", "label": "A", "children": [{"type": "text", "value": "in a"}]},
                {"key": "b", "label": "B", "children": [{"type": "collapsible", "key": "c", "title": "More",
                    "children": [{"type": "text", "value": "inside"}]}]}]}
        ]}));
        let mut v = View::default();
        enter(&root, &mut v);
        assert_eq!(key(&root, &mut v, Key::Right), Reply::Moved);
        assert_eq!(v.tabs.get("t").map(String::as_str), Some("b"));
        assert_eq!(key(&root, &mut v, Key::Down), Reply::Moved);
        assert_eq!(v.focus.as_deref(), Some("c"));
        assert_eq!(key(&root, &mut v, Key::Enter), Reply::Moved);
        assert!(
            rows(&draw(&root, &v, true, 40, false))
                .iter()
                .any(|r| r.contains("inside"))
        );
    }

    #[test]
    fn kv_stacks_at_40_when_a_value_would_not_fit() {
        let kv = n(json!({"type": "kv", "items": [
            {"label": "branch", "value": "feat/retry-webhooks-against-the-test-clock"},
            {"label": "trigger", "value": "push"}]}));
        let narrow = rows(&draw(&kv, &View::default(), false, 40, false));
        assert_eq!(narrow[0], "branch");
        let wide = rows(&draw(&kv, &View::default(), false, 80, false));
        assert!(
            wide[0].starts_with("branch") && wide[0].contains("feat/"),
            "{wide:?}"
        );
    }

    #[test]
    fn nothing_runs_past_the_width() {
        let all = n(
            json!({"type": "box", "title": "Pipeline #1482 · feat/retry-webhooks · push by maya", "children": [
                {"type": "row", "children": [{"type": "button", "label": "Rerun failed", "action": "r", "tone": "primary"},
                                              {"type": "button", "label": "Cancel run", "action": "c", "tone": "danger"}]},
                {"type": "divider", "label": "Failed jobs on feat/retry-webhooks, last 20 runs"},
                {"type": "heading", "text": "A long heading that has to wrap at forty columns", "level": 2},
                {"type": "callout", "tone": "error", "title": "Deploy failed", "text": "upload: 403 from preview host; the token expired at 14:02"},
                {"type": "link", "label": "run 1482", "href": "https://ci.example.com/runs/1482/attempts/2"},
                {"type": "code", "code": "fn main() {\n    println!(\"a very long line that runs past forty columns\");\n}", "lineNumbers": true, "highlight": [2]},
                {"type": "text", "value": "", "spans": [{"text": "press "}, {"text": "Enter", "style": "kbd"}, {"text": " to open "}, {"text": "src/webhooks/retry.rs", "style": "file"}]}
            ]}),
        );
        for (w, m) in [(80, false), (40, false), (40, true)] {
            for l in draw(&all, &View::default(), false, w, m) {
                assert!(len(&l) <= w, "{w}: {}", crate::plain(&l));
            }
        }
    }

    #[test]
    fn a_table_drops_its_lowest_priority_first_and_a_row_sends_its_index() {
        let tb = n(
            json!({"type": "table", "key": "runs", "rowAction": "open-run",
            "columns": ["job", {"title": "duration", "align": "right", "priority": 2},
                        {"title": "triggered by someone", "priority": 1}, {"title": "status", "priority": 3}],
            "rows": [["lint", "0:41", "maya pushed feat/retry", "passed"], ["e2e", "7:02", "maya pushed feat/retry", "failed"]]}),
        );
        let narrow = rows(&draw(&tb, &View::default(), false, 40, false));
        assert!(
            !narrow[0].contains("triggered") && narrow[0].contains("status"),
            "{narrow:?}"
        );
        let mut v = View::default();
        enter(&tb, &mut v);
        assert_eq!(key(&tb, &mut v, Key::Down), Reply::Moved);
        assert_eq!(
            key(&tb, &mut v, Key::Enter),
            Reply::Act {
                action: "open-run".into(),
                value: json!(1)
            }
        );
        assert!(
            rows(&draw(&tb, &v, true, 80, false))
                .iter()
                .any(|r| r.starts_with("❯ e2e"))
        );
    }

    #[test]
    fn a_keyed_row_sends_its_key_and_an_old_row_its_index() {
        let tb = n(
            json!({"type": "table", "key": "runs", "rowAction": "open-run", "columns": ["job"],
            "rows": [["lint"], {"key": "run-1482", "cells": ["e2e"]}]}),
        );
        let mut v = View::default();
        enter(&tb, &mut v);
        assert_eq!(
            key(&tb, &mut v, Key::Enter),
            Reply::Act {
                action: "open-run".into(),
                value: json!(0)
            }
        );
        key(&tb, &mut v, Key::Down);
        assert_eq!(
            key(&tb, &mut v, Key::Enter),
            Reply::Act {
                action: "open-run".into(),
                value: json!("run-1482")
            }
        );
        assert!(
            rows(&draw(&tb, &v, true, 40, false))
                .iter()
                .any(|r| r.starts_with("❯ e2e"))
        );
    }

    #[test]
    fn a_pattern_is_checked_as_typed_and_its_error_shows_under_the_field() {
        let f = n(
            json!({"type": "textfield", "key": "t", "path": "/form/ticket", "label": "Ticket",
                         "pattern": "[A-Z]+-\\d+", "value": ""}),
        );
        let mut v = View::default();
        enter(&f, &mut v);
        for c in "eng-1".chars() {
            key(&f, &mut v, Key::Char(c));
        }
        assert_eq!(v.values.get("$/form/ticket"), Some(&json!("eng-1")));
        let drawn = rows(&draw(&f, &v, true, 60, false));
        assert!(drawn.iter().any(|r| r.contains("must match")), "{drawn:?}");
        v.values.insert("$/form/ticket".into(), json!("ENG-1"));
        let drawn = rows(&draw(&f, &v, true, 60, false));
        assert!(!drawn.iter().any(|r| r.contains("must match")), "{drawn:?}");
        // Not a regex: shown with the fix, never passed.
        assert!(
            pattern_error("(", "anything", None).is_some_and(|e| e.contains("validationRegexp"))
        );
        assert!(pattern_error("a", "ab", None).is_some(), "the whole value");
    }

    /// Decision 0122 §4: what is typed or chosen lands under `$<path>`, is
    /// laid over the data model, and a press reads it; nothing is sent until
    /// a button is pressed.
    #[test]
    fn inputs_write_the_data_model_a_press_reads() {
        let structure = json!({"catalogId": orrery_proto::a2ui::CATALOG_ID, "components": [
            {"id": "root", "component": "Column", "children": ["name", "draft", "sev", "go"]},
            {"id": "name", "component": "TextField", "label": "Name", "value": {"@path": "/form/name"}},
            {"id": "draft", "component": "CheckBox", "label": "Draft", "value": {"@path": "/form/draft"}},
            {"id": "sev", "component": "ChoicePicker", "label": "Severity", "value": {"@path": "/form/sev"},
             "options": [{"label": "low", "value": "low"}, {"label": "high", "value": "high"}]},
            {"id": "go", "component": "Button", "child": "go_l", "action": {"event": {"name": "create", "context": {
                "name": {"@path": "/form/name"}, "draft": {"@path": "/form/draft"}, "sev": {"@path": "/form/sev"}}}}},
            {"id": "go_l", "component": "Text", "text": "Create"}
        ]});
        let data = json!({"form": {"name": "", "draft": false, "sev": ["low"]}});
        let doc: UiDoc = serde_json::from_value(json!({
            "root": "root", "nodes": {}, "components": {"x#s": structure}
        }))
        .expect("a document");
        let mut v = View::default();
        let tree = |v: &View| match bound(&doc, "x#s", &overlay(&data, v)) {
            Bound::Node(n) => n,
            other => panic!("{other:?}"),
        };
        enter(&tree(&v), &mut v);
        for c in "ann".chars() {
            assert_eq!(key(&tree(&v), &mut v, Key::Char(c)), Reply::Moved);
        }
        key(&tree(&v), &mut v, Key::Tab);
        assert_eq!(key(&tree(&v), &mut v, Key::Space), Reply::Moved);
        key(&tree(&v), &mut v, Key::Tab);
        assert_eq!(key(&tree(&v), &mut v, Key::Right), Reply::Moved);
        key(&tree(&v), &mut v, Key::Tab);
        let Reply::Act { action, value } = key(&tree(&v), &mut v, Key::Enter) else {
            panic!("the button presses");
        };
        let typed = overlay(&data, &v);
        assert_eq!(
            typed["form"],
            json!({"name": "ann", "draft": true, "sev": ["high"]})
        );
        let drawn = rows(&draw(&tree(&v), &v, false, 60, false)).join("\n");
        assert!(drawn.contains("ann") && drawn.contains("high"), "{drawn}");
        let (name, sent) = press(&doc, "x#s", &typed, action, value);
        assert_eq!(name, "create");
        assert_eq!(
            sent,
            json!({"sourceComponentId": "go", "context": {"name": "ann", "draft": true, "sev": ["high"]}})
        );
        // An action that is no component's is given back as it is.
        assert_eq!(
            press(&doc, "x#s", &typed, "open".into(), json!("u")),
            ("open".into(), json!("u"))
        );
    }

    #[test]
    fn every_data_kind_says_empty_and_loading() {
        for kind in [
            json!({"type": "table", "columns": ["a"]}),
            json!({"type": "tree", "nodes": []}),
            json!({"type": "stream", "id": "log"}),
            json!({"type": "chart", "kind": "bars", "series": []}),
            json!({"type": "files", "files": []}),
            json!({"type": "list", "items": []}),
            json!({"type": "kv", "items": []}),
            json!({"type": "stat", "label": "p95", "value": ""}),
            json!({"type": "task", "items": []}),
        ] {
            let mut e = kind.clone();
            e["empty"] = json!("nothing here");
            assert!(
                rows(&draw(&n(e), &View::default(), false, 40, false))
                    .iter()
                    .any(|r| r.contains("nothing here")),
                "{kind}"
            );
            let mut l = kind.clone();
            l["loading"] = json!(true);
            assert!(
                rows(&draw(&n(l), &View::default(), false, 40, false))
                    .iter()
                    .any(|r| r.contains("loading")),
                "{kind}"
            );
        }
    }

    #[test]
    fn a_long_text_field_types_only_after_enter_and_esc_leaves_typing_first() {
        let ta = n(
            json!({"type": "textfield", "key": "msg", "path": "/body", "label": "Commit message",
                          "variant": "longText", "value": "fix"}),
        );
        let mut v = View::default();
        enter(&ta, &mut v);
        assert_eq!(key(&ta, &mut v, Key::Enter), Reply::Moved);
        assert!(typing(&v));
        for c in ": retry".chars() {
            key(&ta, &mut v, Key::Char(c));
        }
        key(&ta, &mut v, Key::Enter);
        key(&ta, &mut v, Key::Char('x'));
        key(&ta, &mut v, Key::Backspace);
        assert_eq!(
            key(&ta, &mut v, Key::Esc),
            Reply::Moved,
            "Esc leaves typing first"
        );
        assert!(!typing(&v));
        assert_eq!(
            key(&ta, &mut v, Key::Esc),
            Reply::Pass,
            "then Esc is the host's"
        );
        assert_eq!(v.values.get("$/body"), Some(&json!("fix: retry\n")));
        // A literal value is kept by its handle, never laid over the model.
        let lit = n(json!({"type": "textfield", "key": "t", "label": "Tag", "value": "v1"}));
        let mut w = View::default();
        enter(&lit, &mut w);
        key(&lit, &mut w, Key::Char('2'));
        assert_eq!(w.values.get("$#t"), Some(&json!("v12")));
        assert_eq!(overlay(&json!({}), &w), json!({}));
    }

    #[test]
    fn a_picker_and_a_checkbox_toggle_in_place_and_stay_inside_the_width() {
        let f = n(json!({"type": "column", "children": [
            {"type": "checkbox", "key": "d", "path": "/d", "label": "Draft", "value": false, "style": "toggle"},
            {"type": "choicepicker", "key": "l", "path": "/l", "label": "Labels", "multi": true,
             "options": [{"value": "bug", "label": "bug"}, {"value": "ci", "label": "ci"}], "value": []}
        ]}));
        let mut v = View::default();
        enter(&f, &mut v);
        key(&f, &mut v, Key::Space);
        assert_eq!(v.values.get("$/d"), Some(&json!(true)));
        key(&f, &mut v, Key::Tab);
        key(&f, &mut v, Key::Right);
        key(&f, &mut v, Key::Space);
        assert_eq!(v.values.get("$/l"), Some(&json!(["ci"])));
        for (w, m) in [(80, false), (40, true)] {
            for l in draw(&f, &v, true, w, m) {
                assert!(len(&l) <= w, "{w}: {}", crate::plain(&l));
            }
        }
    }

    #[test]
    fn files_tree_and_link_send_what_was_chosen() {
        let fl = n(json!({"type": "files", "action": "show-diff", "files": [
            {"path": "src/a.rs", "status": "modified", "add": 3, "del": 1}, {"path": "src/b.rs", "status": "added", "add": 9}]}));
        let mut v = View::default();
        enter(&fl, &mut v);
        key(&fl, &mut v, Key::Down);
        assert_eq!(
            key(&fl, &mut v, Key::Enter),
            Reply::Act {
                action: "show-diff".into(),
                value: json!("src/b.rs")
            }
        );

        let tr = n(json!({"type": "tree", "action": "pick", "nodes": [
            {"label": "src", "id": "src", "children": [{"label": "main.rs", "id": "src/main.rs"}]}]}));
        let mut v = View::default();
        enter(&tr, &mut v);
        assert_eq!(key(&tr, &mut v, Key::Right), Reply::Moved);
        key(&tr, &mut v, Key::Down);
        assert_eq!(
            key(&tr, &mut v, Key::Enter),
            Reply::Act {
                action: "pick".into(),
                value: json!("src/main.rs")
            }
        );

        let ln = n(
            json!({"type": "link", "label": "run 1482", "href": "https://ci.example.com/runs/1482"}),
        );
        let mut v = View::default();
        enter(&ln, &mut v);
        assert_eq!(
            key(&ln, &mut v, Key::Enter),
            Reply::Act {
                action: "open".into(),
                value: json!("https://ci.example.com/runs/1482")
            }
        );
    }

    #[test]
    fn a_question_answers_and_a_custom_draws_its_fallback() {
        let q = n(
            json!({"type": "question", "prompt": "Push now?", "choices": [
            {"value": "yes", "label": "Yes"}, {"value": "no", "label": "No"}], "default": "no"}),
        );
        let mut v = View::default();
        enter(&q, &mut v);
        assert_eq!(
            key(&q, &mut v, Key::Enter),
            Reply::Act {
                action: "answer".into(),
                value: json!("no")
            },
            "the default"
        );
        key(&q, &mut v, Key::Up);
        assert_eq!(
            key(&q, &mut v, Key::Enter),
            Reply::Act {
                action: "answer".into(),
                value: json!("yes")
            }
        );

        let c = n(
            json!({"type": "custom", "kind": "linear.issue", "props": {"id": "ENG-1"},
            "fallback": {"type": "text", "value": "ENG-1 · retry webhooks"}}),
        );
        let o = rows(&draw(&c, &View::default(), false, 40, false));
        assert!(
            o.iter().any(|r| r.contains("ENG-1 · retry")) && o[0].contains("linear.issue"),
            "{o:?}"
        );
    }

    #[test]
    fn the_new_kinds_stay_inside_the_width() {
        let all = n(json!({"type": "column", "children": [
            {"type": "stat", "label": "p95 latency over the last twenty runs", "value": "1,240 ms", "change": "+12% vs main", "tone": "warning"},
            {"type": "stream", "id": "log", "lines": [{"text": "retrying webhook delivery to https://hooks.example.com/a/very/long/path", "level": "warn", "ts": 1_700_000_000_000u64}]},
            {"type": "files", "files": [{"path": "harness/clients/cells/src/a/very/deep/path/to/catalog.rs", "status": "renamed", "add": 120, "del": 48}]},
            {"type": "task", "style": "pipeline", "items": [{"label": "build", "status": "done"}, {"label": "deploy to the preview host", "status": "running"}]},
            {"type": "progress", "label": "uploading artifacts", "done": 3, "total": 8},
            {"type": "progress", "label": "waiting for a runner"},
            {"type": "textfield", "variant": "longText", "rows": 2, "value": "a long line that has to wrap inside the box at forty columns\nand more\nand more"}
        ]}));
        for (w, m) in [(80, false), (40, false), (40, true)] {
            for l in draw(&all, &View::default(), false, w, m) {
                assert!(len(&l) <= w, "{w}: {}", crate::plain(&l));
            }
        }
    }

    #[test]
    fn a_stat_change_carries_its_direction_without_colour() {
        let stat =
            |c: &str| n(json!({"type": "stat", "label": "p95", "value": "1 s", "change": c}));
        assert_eq!(
            rows(&draw(&stat("+12%"), &View::default(), false, 40, true))[1],
            "1 s ▲ +12%"
        );
        assert_eq!(
            rows(&draw(&stat("−41s"), &View::default(), false, 40, true))[1],
            "1 s ▼ −41s"
        );
        assert_eq!(
            rows(&draw(&stat("-3"), &View::default(), false, 40, true))[1],
            "1 s ▼ -3"
        );
        assert_eq!(
            rows(&draw(&stat("±0%"), &View::default(), false, 40, true))[1],
            "1 s ±0%"
        );
        assert_eq!(trend("+0.0"), "", "zero has no direction");
    }

    #[test]
    fn wrapped_span_text_starts_at_the_left_edge() {
        let tx = n(
            json!({"type": "text", "value": "e2e is running and the next words wrap", "spans": [{"text": "e2e is running and the next words wrap"}]}),
        );
        let r = rows(&draw(&tx, &View::default(), false, 20, false));
        assert!(
            r.len() > 1 && r[1..].iter().all(|l| !l.starts_with(' ')),
            "{r:?}"
        );
    }

    #[test]
    fn an_unwrapped_row_cuts_only_its_last_child() {
        let row = n(json!({"type": "row", "children": [
            {"type": "badge", "text": "passed", "tone": "success"}, {"type": "badge", "text": "failing", "tone": "error"},
            {"type": "badge", "text": "skipped"}]}));
        let r = rows(&draw(&row, &View::default(), false, 24, false));
        assert_eq!(r, vec!["✓ passed  ✗ failing  · …"]);
    }

    #[test]
    fn stream_times_are_in_the_given_zone() {
        fix_utc_offset(3600);
        assert_eq!(hms(1_761_900_000_000), "09:40:00");
        fix_utc_offset(0);
        assert_eq!(hms(1_761_900_000_000), "08:40:00");
    }

    #[test]
    fn a_custom_draw_hook_draws_its_kind_at_the_childs_width() {
        set_custom_draw(Some(Arc::new(|kind: &str, _: &Value, w: usize| {
            (kind == "test.hook").then(|| vec![vec![t("x".repeat(w + 5), "rgb:ff0000")]])
        })));
        let b = n(
            json!({"type": "box", "children": [{"type": "custom", "kind": "test.hook", "props": {}}]}),
        );
        let r = draw(&b, &View::default(), false, 20, false);
        assert_eq!(crate::plain(&r[1]), format!("│ {}… │", "x".repeat(15)));
        assert!(
            r[1].iter()
                .any(|s| matches!(s, crate::Seg::T(_, c) if c == "rgb:ff0000")),
            "its class is kept"
        );
        let other = n(json!({"type": "custom", "kind": "other.kind", "props": {"a": "b"}}));
        assert!(
            rows(&draw(&other, &View::default(), false, 40, false))
                .iter()
                .any(|l| l.contains('b'))
        );
        set_custom_draw(None);
    }
}
