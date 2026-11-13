//! Every element of the design, as a view model and a function drawing it.
//!
//! A view model is what a client knows when it draws an element: the host's
//! node (from the UI document) plus the client's own view state — which row
//! the cursor is on, what is typed, whether a fold is open. Each is plain
//! serde data, so the same props drive this crate, the TypeScript port and
//! the fixtures under `harness/clients/conformance/design/props/`.
//!
//! [`render`] draws one by the design's id; the element functions are also
//! public for a client that already holds the typed view model.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{Item, Line, flow_items, items, soft};

pub mod agent;
pub mod block;
pub mod chart;
pub mod chrome;
pub mod content;
pub mod context;
pub mod extensions;
pub mod feedback;
pub mod highlight;
pub mod input;
pub mod markdown;
pub mod sessions;

pub use block::{Block, blocks};

/// Every element id, in the design's order.
pub const ELEMENTS: &[&str] = &[
    // List 1 · chrome
    "banner",
    "thread",
    "message",
    "status",
    "fold",
    "dock",
    "consent",
    "input",
    "slash",
    "queue",
    "footer",
    // List 1 · content
    "text",
    "markdown",
    "table",
    "tree",
    "diff",
    "progress",
    "stream",
    "task",
    "question",
    "form",
    "stack",
    "list",
    "button",
    "command",
    "collapsible",
    "custom",
    // List 2 · input & navigation
    "mention",
    "attach",
    "palette",
    "search",
    "help",
    "vim",
    "actions",
    "rewind",
    // List 2 · agent work & control
    "mode",
    "plan",
    "todos",
    "editapprove",
    "toolcard",
    "bg",
    "steer",
    // List 2 · context, cost & model
    "ctxmeter",
    "context",
    "cost",
    "models",
    "compact",
    // List 2 · sessions & setup
    "resume",
    "tree2",
    "oauth",
    "mcp",
    "skills",
    "trust",
    "firstrun",
    "theme",
    // List 2 · system feedback
    "toast",
    "retry",
    "update",
    "git",
    "statusline",
    "exit",
    "notify",
    // Host chrome the design sheet does not draw (decisions 0027, 0031 §4,
    // plan 39 T3.5): drawn from their props, with no golden.
    "tasks",
    "agentview",
    "extensions",
    // Decision 0090, drawn ahead of the sheet (plan 41 W3.1): no golden until
    // `tui-sheet-next.js` moves into the conformance source (W4.4).
    "chart",
    "raster",
    "image",
    // Plan 42 W3.1: the catalog `orrery/1` kinds new to the TUI (rows 5–15),
    // drawn from a bound node (`catalog::CatalogView`); no golden yet.
    "row",
    "column",
    "box",
    "tabs",
    "divider",
    "heading",
    "link",
    "badge",
    "callout",
    "kv",
    "code",
    // Rows 20, 21, 23.
    "stat",
    "files",
    // Plan 50: the standalone inputs (decision 0123 §3).
    "textfield",
    "checkbox",
    "choicepicker",
];

/// An element's props did not match its view model.
#[derive(Debug)]
pub struct BadProps {
    /// Which element.
    pub id: String,
    /// What serde said.
    pub reason: String,
}

impl std::fmt::Display for BadProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "props for `{}` do not fit its view model: {}",
            self.id, self.reason
        )
    }
}

fn props<T: DeserializeOwned>(id: &str, mut v: Value) -> Result<T, BadProps> {
    drop_nulls(&mut v);
    serde_json::from_value(v).map_err(|e| BadProps {
        id: id.into(),
        reason: e.to_string(),
    })
}

/// A `null` object member is the member absent: every `#[serde(default)]`
/// field takes its default rather than failing on `null` (a host that sends
/// `"summary": null` must not break the view). Nulls in arrays stay.
fn drop_nulls(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.retain(|_, x| !x.is_null());
            o.values_mut().for_each(drop_nulls);
        }
        Value::Array(a) => a.iter_mut().for_each(drop_nulls),
        _ => {}
    }
}

/// Draw element `id` from its props at `w` columns, in mono when `m`.
///
/// # Errors
///
/// [`BadProps`] when the props do not deserialize, or the id is unknown.
pub fn render(id: &str, v: Value, w: usize, m: bool) -> Result<Vec<Item>, BadProps> {
    macro_rules! el {
        ($f:path) => {{
            let p = props(id, v)?;
            soft(|| $f(&p, w, m))
        }};
    }
    let out: Vec<Item> = match id {
        "banner" => el!(chrome::banner),
        "thread" => el!(chrome::thread),
        "message" => el!(chrome::message),
        "status" => el!(chrome::status),
        "fold" => el!(chrome::fold),
        "dock" => el!(chrome::dock),
        "consent" => el!(chrome::consent),
        "input" => el!(chrome::input),
        "slash" => el!(chrome::slash),
        "queue" => el!(chrome::queue),
        "footer" => el!(chrome::footer),
        "text" => el!(content::text),
        "markdown" => el!(content::markdown),
        "table" => el!(content::table),
        "tree" => el!(content::tree),
        "diff" => el!(content::diff),
        "progress" => el!(content::progress),
        "stream" => el!(content::stream),
        "task" => el!(content::task),
        "question" => el!(content::question),
        "form" => el!(content::form),
        "stack" => el!(content::stack),
        "list" => el!(content::list),
        "button" => el!(content::button),
        "command" => el!(content::command),
        "collapsible" => el!(content::collapsible),
        "custom" => el!(content::custom),
        "mention" => el!(input::mention),
        "attach" => el!(input::attach),
        "palette" => el!(input::palette),
        "search" => el!(input::search),
        "help" => el!(input::help),
        "vim" => el!(chrome::input),
        "actions" => el!(input::actions),
        "rewind" => el!(input::rewind),
        "mode" => el!(agent::mode),
        "plan" => el!(agent::plan),
        "todos" => el!(agent::todos),
        "editapprove" => el!(agent::edit_approval),
        "toolcard" => el!(agent::toolcard),
        "bg" => el!(agent::background),
        "steer" => el!(agent::steer),
        "ctxmeter" => el!(context::ctxmeter),
        "context" => el!(context::context),
        "cost" => el!(context::cost),
        "models" => el!(context::models),
        "compact" => el!(context::compaction),
        "resume" => el!(sessions::resume),
        "tree2" => el!(sessions::session_tree),
        "oauth" => el!(sessions::oauth),
        "mcp" => el!(sessions::mcp),
        "skills" => el!(sessions::skills),
        "trust" => el!(sessions::trust),
        "firstrun" => el!(sessions::welcome),
        "theme" => el!(sessions::theme),
        "toast" => el!(feedback::toast),
        "retry" => el!(feedback::retry),
        "update" => el!(feedback::update),
        "git" => el!(feedback::git),
        "statusline" => el!(feedback::statusline),
        "exit" => el!(feedback::exit),
        "notify" => el!(feedback::notify),
        "chart" => el!(chart::chart),
        "raster" => el!(chart::raster),
        "image" => el!(chart::image),
        "row" | "column" | "box" | "tabs" | "divider" | "heading" | "link" | "badge"
        | "callout" | "kv" | "code" | "stat" | "files" | "textfield" | "checkbox"
        | "choicepicker" => {
            el!(crate::catalog::element)
        }
        // Host chrome from decision 0027, which the design sheet does not
        // draw (no golden): the background tasks, `/tasks`.
        "tasks" => el!(agent::tasks),
        // `/extensions` (plan 39 T3.5): the extensions and their processes, live.
        "extensions" => el!(extensions::extensions),
        // A view per agent (decision 0031 §4): an agent's thread, or a
        // process's log, over the whole thread area.
        "agentview" => el!(agent::agent_view),
        "blocks" => {
            #[derive(serde::Deserialize)]
            struct B {
                blocks: Vec<Block>,
            }
            let b: B = props(id, v)?;
            out(soft(|| blocks(&b.blocks, w, m)))
        }
        other => {
            return Err(BadProps {
                id: other.into(),
                reason: "no such element".into(),
            });
        }
    };
    Ok(flow_items(out, w))
}

/// Lines as an element's rows.
pub(crate) fn out(lines: Vec<Line>) -> Vec<Item> {
    items(lines)
}

/// A selection flag that reads `true`, `1` or a string.
pub(crate) fn de_flag<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Bool(b) => b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => false,
    })
}

pub(crate) fn chrome_ready() -> String {
    "ready".into()
}

/// An overlay: a titled box, accent (heavy in mono), an optional label on the
/// right of its top edge.
pub(crate) fn ov(
    rows: Vec<Line>,
    w: usize,
    m: bool,
    title: &str,
    right: Option<&str>,
) -> Vec<Line> {
    crate::boxed(
        rows,
        w,
        &crate::BoxOpts {
            t: Some(vec![crate::t(title, "b")]),
            r: right.map(|r| vec![crate::t(r, "d")]),
            c: if m { "i".into() } else { "ac".into() },
            k: if m {
                crate::BoxKind::Heavy
            } else {
                crate::BoxKind::Round
            },
            ..Default::default()
        },
    )
}

/// `✗ text`, wrapped, in the error class.
pub(crate) fn err_lines(text: &str, w: usize, m: bool) -> Vec<Line> {
    crate::para(
        vec![crate::g(m, "✗", "error", "er"), crate::sp(1)],
        text,
        w,
        "er",
        None,
    )
}

/// `▲ text`, wrapped, in the attention class.
pub(crate) fn warn_lines(text: &str, w: usize, m: bool, word: &str) -> Vec<Line> {
    crate::para(
        vec![crate::g(m, "▲", word, "at"), crate::sp(1)],
        text,
        w,
        "at",
        None,
    )
}

/// `s` with the first match of `q` (case-insensitive) marked.
pub(crate) fn hl(s: &str, q: &str, m: bool) -> Line {
    let lower = s.to_lowercase();
    let ql = q.to_lowercase();
    let hit = if q.is_empty() { None } else { lower.find(&ql) };
    let Some(b) = hit else {
        return vec![crate::t(s, "i")];
    };
    let i = lower[..b].chars().count();
    let n = ql.chars().count();
    let head: String = s.chars().take(i).collect();
    let mid: String = s.chars().skip(i).take(n).collect();
    let tail: String = s.chars().skip(i + n).collect();
    vec![
        crate::t(head, "i"),
        crate::t(mid, if m { "b u" } else { "b ac" }),
        crate::t(tail, "i"),
    ]
}

/// `❯ ` on the cursor's row, two spaces elsewhere.
pub(crate) fn arrow(on: bool) -> crate::Seg {
    crate::t(if on { "❯ " } else { "  " }, if on { "ac" } else { "" })
}

/// A dock panel's head: a rule with the title and count, the key on the right.
pub(crate) fn panel_head(
    w: usize,
    title: &str,
    count: Line,
    key: Option<&str>,
    focused: bool,
    m: bool,
) -> Line {
    let mut l = vec![crate::t(
        if count.is_empty() {
            title.to_owned()
        } else {
            format!("{title} ")
        },
        "b",
    )];
    l.extend(count);
    let c = if focused {
        if m { "i" } else { "ac" }
    } else {
        "dd"
    };
    crate::rule(w, Some(l), key.map(|k| vec![crate::t(k, "d")]), c, '─')
}

#[cfg(test)]
mod null_props {
    /// `null` in a defaulted String field is the field absent, in any view:
    /// a running batch's `summary` (the bug) and a status's `detail`.
    #[test]
    fn a_null_member_draws_as_absent() {
        let ext = serde_json::json!({ "view": "extensions", "rows": [],
            "batch": { "items": [{ "id": "anthropic", "step": "download", "state": "running", "fix": null }], "summary": null } });
        assert!(super::render("extensions", ext, 80, false).is_ok());
        let st = serde_json::json!({ "state": "idle", "title": "ready", "elapsed": "1s", "detail": null, "tokens": null });
        assert!(super::render("status", st, 80, false).is_ok());
    }
}
