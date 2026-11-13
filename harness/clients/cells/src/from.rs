//! From what the host sent to what the design draws.
//!
//! The protocol carries surfaces, turns and UI nodes; the design draws
//! elements. This is the one place a Rust client turns the first into the
//! second, so two clients cannot map a diff or a tool call differently.

use orrery_client::{SurfaceView, ToolNote, TurnView};
use orrery_proto::{
    DiffLineKind, FieldKind, NodeId, NodeKind, Status, Surface, SurfaceKind, TextStyle, TreeNode,
    TurnMeta, UiDoc,
};

use crate::el::block::{Block, OutcomeKind, ToolSt, blocks};
use crate::el::chrome::FoldView;
use crate::el::content::{
    self, CellV, ChoiceV, Column, CustomView, DiffLineV, DiffView, FieldV, FormView, HunkV,
    ListItemV, ListView, Opt, ProgressView, QuestionView, RowV, StreamView, TableView, TaskItemV,
    TaskView, TextItem, TextView, TreeNodeV, TreeView,
};
use crate::{Item, Line, flow, items, para, sp, t};

/// What the client knows about a surface that the host does not: the cursor
/// in a question, the focused field, whether a tool call is expanded.
#[derive(Clone, Debug, Default)]
pub struct Local {
    /// The choice under the cursor in a question.
    pub choice: Option<usize>,
    /// The field with focus in a form, and what is typed in it.
    pub field: Option<(usize, String)>,
    /// A tool call's whole result, not its preview.
    pub expanded: bool,
    /// The row under the cursor in a list or table.
    pub row: Option<usize>,
    /// How long a tool call took, or has run: `0.4s`.
    pub dur: Option<String>,
}

pub(crate) fn text_style(s: Option<TextStyle>) -> &'static str {
    match s {
        Some(TextStyle::Muted) => "dim",
        Some(TextStyle::Emphasis | TextStyle::Code) => "accent",
        Some(TextStyle::Error) => "error",
        Some(TextStyle::Success) => "success",
        Some(TextStyle::Warning) => "warning",
        _ => "normal",
    }
}

pub(crate) fn cell_class(s: Option<TextStyle>) -> Option<&'static str> {
    match s {
        Some(TextStyle::Muted) => Some("d"),
        Some(TextStyle::Emphasis) => Some("b"),
        Some(TextStyle::Code) => Some("ac"),
        Some(TextStyle::Error) => Some("er"),
        Some(TextStyle::Success) => Some("ok"),
        Some(TextStyle::Warning) => Some("at"),
        _ => None,
    }
}

pub(crate) fn task_state(s: Status) -> &'static str {
    match s {
        Status::Running => "active",
        Status::Done => "done",
        Status::Failed => "failed",
        Status::Cancelled => "skipped",
        _ => "pending",
    }
}

fn tree_node(n: &TreeNode) -> TreeNodeV {
    TreeNodeV {
        label: n.label.clone(),
        meta: (!n.expanded && !n.children.is_empty()).then(|| n.children.len().to_string()),
        dir: !n.children.is_empty() || n.expanded,
        expanded: n.expanded,
        children: n.children.iter().map(tree_node).collect(),
        state: if n.expanded && n.children.is_empty() {
            "empty".into()
        } else {
            "ready".into()
        },
        error: None,
        disabled: false,
        selected: false,
    }
}

/// Model prose, markdown, under a `●` gutter; the caret after it while it
/// streams.
#[must_use]
pub fn prose_md(src: &str, streaming: bool, w: usize, m: bool) -> Vec<Line> {
    use crate::el::markdown::{Mark, render_from};
    let src = src.trim_end_matches('\n');
    let gutter = |i: usize, l: Line| {
        let mut row = vec![if i == 0 { t("● ", "i") } else { sp(2) }];
        row.extend(l);
        flow(row, w)
    };
    if !streaming {
        let body = crate::el::markdown::render(src, w.saturating_sub(2), m, false, None);
        return body
            .into_iter()
            .enumerate()
            .flat_map(|(i, l)| gutter(i, l))
            .collect();
    }
    // A live answer is drawn every frame: its finished lines are laid out once, only the
    // lines from the last open group on are parsed again.
    let soft = crate::is_soft();
    LIVE.with(|live| {
        let mut live = live.borrow_mut();
        let memo = live
            .take()
            .filter(|c| c.w == w && c.m == m && c.soft == soft && src.starts_with(&c.done))
            .unwrap_or_else(|| LiveMd {
                w,
                m,
                soft,
                done: String::new(),
                mark: Mark::default(),
                rows: Vec::new(),
            });
        let (body, next) = render_from(src, &memo.mark, w.saturating_sub(2), m, true, None);
        let settled = next.rows - memo.mark.rows;
        let mut out = memo.rows.clone();
        let mut done_rows = Vec::new();
        for (j, l) in body.into_iter().enumerate() {
            let rows = gutter(memo.mark.rows + j, l);
            if j < settled {
                done_rows.extend(rows.iter().cloned());
            }
            out.extend(rows);
        }
        let LiveMd {
            mut done, mut rows, ..
        } = memo;
        done.push_str(&src[done.len()..next.byte]);
        rows.extend(done_rows);
        *live = Some(LiveMd {
            w,
            m,
            soft,
            done,
            mark: next,
            rows,
        });
        out
    })
}

/// The finished lines of the answer streaming now, laid out ([`prose_md`]).
struct LiveMd {
    w: usize,
    m: bool,
    soft: bool,
    /// The source those lines came from: a new frame of the same answer starts with it.
    done: String,
    mark: crate::el::markdown::Mark,
    rows: Vec<Line>,
}

thread_local! {
    // shortcut: one answer at a time; two streaming at once take turns re-parsing in full.
    static LIVE: std::cell::RefCell<Option<LiveMd>> = const { std::cell::RefCell::new(None) };
}

/// A tool call's argument summary: the first string argument (a path, a
/// command), else the arguments compacted.
#[must_use]
pub fn args_summary(raw: &str) -> String {
    let raw = raw.trim();
    match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(serde_json::Value::Object(o)) => o
            .values()
            .find_map(|v| {
                v.as_str()
                    .map(|s| s.lines().next().unwrap_or("").to_owned())
            })
            .unwrap_or_else(|| serde_json::Value::Object(o.clone()).to_string()),
        Ok(v) => v.to_string(),
        Err(_) => raw.lines().next().unwrap_or("").to_owned(),
    }
}

/// How many result rows a folded tool call previews. Decision 0024 folds a
/// call to its head row alone; kept for elements that still preview.
pub const PREVIEW_ROWS: usize = 3;

/// The class of the zero-width mark a foldable surface's first row carries:
/// `fold:<surface id>`. Clients find it to map a click to the fold it opens.
pub const FOLD_MARK: &str = "fold:";

/// The surface id a row's fold mark names, when it has one.
#[must_use]
pub fn fold_mark(l: &[crate::Seg]) -> Option<&str> {
    l.iter().find_map(|s| match s {
        crate::Seg::T(text, c) if text.is_empty() => c
            .split_whitespace()
            .find_map(|k| k.strip_prefix(FOLD_MARK))
            .filter(|id| !id.is_empty()),
        _ => None,
    })
}

/// A tool's short name for its line: `builtin.bash` is `bash`.
#[must_use]
pub fn tool_name(name: &str) -> &str {
    name.strip_prefix("builtin.").unwrap_or(name)
}

/// A tool's word on its line: core's `skill.load` is `Skill` and `tools.search`
/// is `Search` (board H2-Agent-13); anything else, its short name.
#[must_use]
pub fn tool_label(name: &str) -> &str {
    match name {
        "skill.load" => "Skill",
        "tools.search" => "Search",
        other => tool_name(other),
    }
}

/// A call's main argument, for its one line (decision 0024): `bash` → the
/// command, `read` / `write` / `edit` → the path, `glob` / `grep` → the
/// pattern, a skill's load → its name, a search → its query, anything else →
/// its first string argument. First line only.
#[must_use]
pub fn main_arg(name: &str, raw: &str) -> String {
    let key = match tool_name(name) {
        "bash" => Some("command"),
        "read" | "write" | "edit" => Some("path"),
        "glob" | "grep" => Some("pattern"),
        "skill.load" => Some("name"),
        "tools.search" => Some("query"),
        _ => None,
    };
    if let Some(k) = key
        && let Ok(serde_json::Value::Object(o)) =
            serde_json::from_str::<serde_json::Value>(raw.trim())
        && let Some(v) = o.get(k).and_then(serde_json::Value::as_str)
    {
        return v.lines().next().unwrap_or("").to_owned();
    }
    args_summary(raw)
}

/// A tool call. Folded (the default, decision 0024): one row — its state,
/// its name, its main argument — and nothing of its output, which is not
/// even laid out; an attached agent's result block still shows, folded.
/// Open: the head, the arguments, then the result under `⎿`. A note says what
/// happened to the context, folded or not; it takes the `⎿` when nothing else
/// has, but a cut sits under the preview it speaks of.
#[must_use]
pub fn tool_call(
    name: &str,
    status: Option<Status>,
    children: &[Surface],
    local: &Local,
    w: usize,
    m: bool,
    note: Option<&ToolNote>,
) -> Vec<Line> {
    let raw = match children.first().map(|c| &c.kind) {
        Some(SurfaceKind::Text { value, .. }) => value.as_str(),
        _ => "",
    };
    let args = main_arg(name, raw);
    let st = match status {
        Some(Status::Running | Status::Pending) | None => ToolSt::Run,
        Some(Status::Failed) => ToolSt::Err,
        Some(Status::Cancelled) => ToolSt::Deny,
        _ => ToolSt::Ok,
    };
    let mut o = blocks(
        &[Block::Tool {
            name: tool_label(name).into(),
            args,
            st,
            dur: local.dur.clone(),
            sel: false,
        }],
        w,
        m,
    );
    let head = o.len();
    let c = if st == ToolSt::Err { "er" } else { "d" };
    if local.expanded && !raw.trim().is_empty() {
        for l in raw.trim().lines() {
            o.extend(crate::para(vec![sp(4)], l, w, "dd", None));
        }
    }
    for (k, r) in children.iter().skip(1).enumerate() {
        // Folded, a call is its head row: its output is not laid out.
        let agent =
            matches!(&r.kind, SurfaceKind::Custom { kind, .. } if kind == AGENT_RESULT_KIND);
        if !local.expanded && !agent {
            continue;
        }
        match &r.kind {
            SurfaceKind::Text { value, style } => {
                let lines: Vec<&str> = value.trim_end().lines().collect();
                let cls = cell_class(*style).unwrap_or(c);
                for (i, l) in lines.iter().enumerate() {
                    o.extend(crate::res(l, w, cls, i == 0 && k == 0));
                }
            }
            // An attached agent's result unfolds with its call (decision 0021).
            SurfaceKind::Custom { kind, payload, .. } if kind == AGENT_RESULT_KIND => {
                for (i, l) in agent_result(payload, local.expanded, w.saturating_sub(4))
                    .into_iter()
                    .enumerate()
                {
                    let mut row = vec![t(if i == 0 && k == 0 { "  ⎿ " } else { "    " }, "dd")];
                    // Its header opens the same fold as the call's line: an
                    // unnamed mark the turn names (see `marked`).
                    if i == 0 {
                        row.insert(0, crate::Seg::T(String::new(), FOLD_MARK.to_owned()));
                    }
                    row.extend(l);
                    o.push(row);
                }
            }
            _ => {
                for (i, l) in surface_lines(r, &Local::default(), w.saturating_sub(4), m)
                    .into_iter()
                    .enumerate()
                {
                    let mut row = vec![t(if i == 0 && k == 0 { "  ⎿ " } else { "    " }, "dd")];
                    row.extend(l);
                    o.push(row);
                }
            }
        }
    }
    if let Some(n) = note {
        let elbow = o.len() == head && n.kind != "cut";
        let text = if w >= 64 { &n.text } else { &n.short };
        o.push(vec![
            t(if elbow { "  ⎿ " } else { "    " }, "dd"),
            t(crate::tr(text, w.saturating_sub(4)), "d"),
        ]);
    }
    o
}

fn lines_of(items: Vec<Item>) -> Vec<Line> {
    items
        .into_iter()
        .filter_map(|i| match i {
            Item::Line(l) => Some(l),
            _ => None,
        })
        .collect()
}

/// The custom surface kind the host uses for input that joined a run.
pub const STEER_KIND: &str = "orrery.steer";

/// The custom surface kind an attached agent's result is (decision 0021):
/// `{ name, state, ms, text }`, drawn folded — `▸ code-reviewer · done · 12s`
/// — over the first line of what it said; unfolded, all of it.
pub const AGENT_RESULT_KIND: &str = "orrery.agent-result";

/// An attached agent's result, folded or not.
fn agent_result(payload: &serde_json::Value, expanded: bool, w: usize) -> Vec<Line> {
    let s = |k: &str| {
        payload
            .get(k)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let (name, state, text) = (s("name"), s("state"), s("text"));
    let elapsed = payload
        .get("ms")
        .and_then(serde_json::Value::as_u64)
        .map(|ms| format!(" · {}", took(ms)))
        .unwrap_or_default();
    // While it runs the block is `● name · running` over its step; stopped,
    // `■ name · stopped`; ended, its result, folded (decision 0025: one
    // block from spawn to end). The state is always a word, for no colour.
    let (mark, mark_cls, cls, elapsed) = match state.as_str() {
        "running" => ("● ", "lv", "d", String::new()),
        "stopped" | "cancelled" => ("■ ", "dd", "d", elapsed),
        "done" => (if expanded { "▾ " } else { "▸ " }, "dd", "d", elapsed),
        _ => (if expanded { "▾ " } else { "▸ " }, "dd", "er", elapsed),
    };
    let mut o = vec![vec![
        t(mark, mark_cls),
        t(&name, "b"),
        t(format!(" · {state}{elapsed}"), cls),
    ]];
    if state == "running" {
        if let Some(step) = text.trim().lines().next() {
            o.push(vec![sp(2), t(crate::tr(step, w.saturating_sub(2)), "d")]);
        }
        return o;
    }
    let lines: Vec<&str> = text.trim_end().lines().collect();
    let cap = if expanded { lines.len() } else { 1 };
    for l in lines.iter().take(cap) {
        o.push(vec![sp(2), t(crate::tr(l, w.saturating_sub(2)), "d")]);
    }
    if lines.len() > cap {
        o.push(vec![
            sp(2),
            t(format!("+{} lines · ctrl+o", lines.len() - cap), "dd"),
        ]);
    }
    o
}

/// A surface as the element that draws its kind.
#[must_use]
pub fn surface_lines(s: &Surface, local: &Local, w: usize, m: bool) -> Vec<Line> {
    kind_lines(&s.kind, s.status, local, w, m)
}

// By reference: a turn's streaming answer is drawn every frame and was cloned whole for it.
fn kind_lines(
    kind: &SurfaceKind,
    status: Option<Status>,
    local: &Local,
    w: usize,
    m: bool,
) -> Vec<Line> {
    crate::soft(|| {
        lines_of(crate::flow_items(
            surface_items(kind, status, local, w, m),
            w,
        ))
    })
}

fn surface_items(
    kind: &SurfaceKind,
    status: Option<Status>,
    local: &Local,
    w: usize,
    m: bool,
) -> Vec<Item> {
    match kind {
        SurfaceKind::Text { value, style } => content::text(
            &TextView {
                items: vec![TextItem {
                    value: value.clone(),
                    style: text_style(*style).into(),
                }],
                caret: false,
            },
            w,
            m,
        ),
        SurfaceKind::Markdown { value, complete } => items(prose_md(value, !complete, w, m)),
        SurfaceKind::Table { columns, rows } => {
            let n = columns.len();
            let widths: Vec<usize> = (0..n)
                .map(|j| {
                    rows.iter()
                        .map(|r| r.get(j).map_or(0, |c| crate::chars(&c.text)))
                        .chain(std::iter::once(crate::chars(&columns[j])))
                        .max()
                        .unwrap_or(1)
                        .min(40)
                })
                .collect();
            let cols = columns
                .iter()
                .enumerate()
                .map(|(j, h)| Column {
                    label: h.clone(),
                    width: widths[j],
                    align: None,
                    priority: u32::try_from(j).unwrap_or(0),
                    flex: j == 0,
                    trim_left: j == 0,
                })
                .collect();
            let rows = rows
                .iter()
                .map(|r| RowV {
                    cells: r
                        .iter()
                        .map(|c| match cell_class(c.style) {
                            Some(k) => CellV::Styled(c.text.clone(), k.into()),
                            None => CellV::Plain(c.text.clone()),
                        })
                        .collect(),
                    disabled: false,
                })
                .collect();
            content::table(
                &TableView {
                    columns: cols,
                    rows,
                    sort: None,
                    selected: local.row,
                    column: None,
                    state: "ready".into(),
                    note: None,
                    error: None,
                },
                w,
                m,
            )
        }
        SurfaceKind::Tree { nodes } => content::tree(
            &TreeView {
                nodes: nodes.iter().map(tree_node).collect(),
            },
            w,
            m,
        ),
        SurfaceKind::Diff { path, hunks } => {
            let mut add = 0;
            let mut del = 0;
            let hs = hunks
                .iter()
                .map(|h| {
                    let (mut old, mut new) = (h.old_start, h.new_start);
                    let lines = h
                        .lines
                        .iter()
                        .map(|l| {
                            let (n, sign) = match l.kind {
                                DiffLineKind::Add => {
                                    add += 1;
                                    new += 1;
                                    (new - 1, "+")
                                }
                                DiffLineKind::Remove => {
                                    del += 1;
                                    old += 1;
                                    (old - 1, "-")
                                }
                                _ => {
                                    old += 1;
                                    new += 1;
                                    (new - 1, " ")
                                }
                            };
                            DiffLineV {
                                n: n.to_string(),
                                sign: sign.into(),
                                text: l.text.clone(),
                            }
                        })
                        .collect();
                    HunkV {
                        header: format!(
                            "@@ -{},{} +{},{} @@",
                            h.old_start, h.old_lines, h.new_start, h.new_lines
                        ),
                        context: String::new(),
                        lines,
                    }
                })
                .collect::<Vec<_>>();
            content::diff(
                &DiffView {
                    path: path.clone(),
                    add,
                    del,
                    state: if hs.is_empty() {
                        "empty".into()
                    } else if status == Some(Status::Running) {
                        "streaming".into()
                    } else {
                        "ready".into()
                    },
                    hunks: hs,
                    selected: None,
                    error: None,
                    summaries: vec![],
                },
                w,
                m,
            )
        }
        SurfaceKind::Progress { label, done, total } => content::progress(
            &ProgressView {
                label: label.clone(),
                done: done.unwrap_or(0),
                total: *total,
                state: match status {
                    Some(Status::Failed) => "error".into(),
                    _ => "running".into(),
                },
                note: total.is_none().then(|| "working".to_owned()),
                error: None,
            },
            w,
            m,
        ),
        SurfaceKind::Stream { id } => content::stream(
            &StreamView {
                name: id.clone(),
                channel: "stdout".into(),
                state: match status {
                    Some(Status::Running | Status::Pending) | None => "empty".into(),
                    Some(Status::Failed) => "error".into(),
                    _ => "closed".into(),
                },
                status: String::new(),
                lines: vec![],
                note: None,
                selected: false,
            },
            w,
            m,
        ),
        SurfaceKind::Task { items: it } => content::task(
            &TaskView {
                items: it
                    .iter()
                    .map(|i| TaskItemV {
                        text: i.label.clone(),
                        state: task_state(i.status).into(),
                        note: None,
                    })
                    .collect(),
                selected: None,
                working: None,
            },
            w,
            m,
        ),
        SurfaceKind::Question {
            prompt,
            choices,
            default,
            ..
        } => content::question(
            &QuestionView {
                prompt: prompt.clone(),
                choices: choices
                    .iter()
                    .map(|c| ChoiceV {
                        label: c.label.clone(),
                        hint: (default.as_deref() == Some(c.value.as_str()))
                            .then(|| "default".to_owned()),
                    })
                    .collect(),
                selected: local
                    .choice
                    .or_else(|| {
                        default
                            .as_ref()
                            .and_then(|d| choices.iter().position(|c| &c.value == d))
                    })
                    .unwrap_or(0),
                countdown: None,
                error: None,
                answered: None,
            },
            w,
            m,
        ),
        SurfaceKind::Form { fields, submit } => {
            content::form(&form_view(fields, submit, local), w, m)
        }
        SurfaceKind::Stack {
            title,
            children,
            collapsed,
            ..
        } => {
            let mut o = Vec::new();
            if let Some(tl) = title {
                o.push(crate::rule(w, Some(vec![t(tl, "b")]), None, "dd", '─'));
            }
            if !collapsed {
                for c in children {
                    o.extend(surface_lines(c, local, w, m));
                }
            }
            items(o)
        }
        SurfaceKind::Custom { kind, payload, .. } if kind == AGENT_RESULT_KIND => {
            items(agent_result(payload, local.expanded, w))
        }
        // Input that joined the running turn (decision 0008): the design's
        // `↳ steer: …` (L2·16), or `⎿ queued: …` for a task that runs next.
        SurfaceKind::Custom { kind, payload, .. } if kind == STEER_KIND => {
            let text = payload
                .get("text")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let block =
                if payload.get("target").and_then(serde_json::Value::as_str) == Some("queue") {
                    Block::Queued { text }
                } else {
                    Block::Steer {
                        text,
                        pending: false,
                    }
                };
            items(blocks(&[block], w, m))
        }
        SurfaceKind::Custom {
            kind,
            fallback,
            payload,
        } => {
            // The client's own component first (decision 0093).
            if let Some(rows) = crate::catalog::custom_draw(kind, payload, w) {
                return items(rows);
            }
            // Without a fallback, the payload's props as `key value` lines
            // (decision 0086).
            let mut props: Vec<(String, String)> = match (fallback, payload) {
                (None, serde_json::Value::Object(map)) => map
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
            props.sort();
            let rows = fallback
                .as_deref()
                .map(|f| surface_lines(f, local, w.saturating_sub(4), m))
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
            content::custom(
                &CustomView {
                    ns: kind.clone(),
                    fallback: rows,
                    props,
                    state: "fallback".into(),
                    note: None,
                    keys: None,
                },
                w,
                m,
            )
        }
        SurfaceKind::Chart {
            kind,
            title,
            unit,
            series,
            labels,
        } => crate::el::chart::chart(
            &crate::el::chart::ChartView {
                kind: *kind,
                title: title.clone(),
                unit: unit.clone(),
                series: series.clone(),
                labels: labels.clone(),
                dim: false,
            },
            w,
            m,
        ),
        SurfaceKind::Raster {
            w: pw,
            h: ph,
            cells,
            labels,
            legend,
            alt,
        } => crate::el::chart::raster(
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
        SurfaceKind::Image {
            mime,
            data,
            alt,
            title,
            w: pw,
            h: ph,
        } => crate::el::chart::image(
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
        // A kind newer than this build: its text form (decision 0086).
        other => items(
            orrery_proto::surface::text_form(&Surface {
                id: None,
                status,
                kind: other.clone(),
                requester: None,
            })
            .lines()
            .map(|l| vec![t(l, "i")])
            .collect(),
        ),
    }
}

/// A form surface's view model, with the client's focus and typing.
#[must_use]
pub fn form_view(fields: &[orrery_proto::Field], submit: &str, local: &Local) -> FormView {
    FormView {
        fields: fields
            .iter()
            .enumerate()
            .map(|(i, f)| {
                // Nothing typed yet shows the field's pre-filled value: it is
                // what Enter keeps (decision 0020, `x-seed`).
                let typed = local
                    .field
                    .as_ref()
                    .filter(|(k, v)| *k == i && !v.is_empty())
                    .map(|(_, v)| v.clone());
                let value = typed.or_else(|| f.default.clone()).unwrap_or_default();
                let (kind, options) = match &f.kind {
                    FieldKind::Secret {} => ("secret", vec![]),
                    FieldKind::Bool {} => (
                        "confirm",
                        vec![
                            Opt {
                                label: "yes".into(),
                                on: value == "true",
                            },
                            Opt {
                                label: "no".into(),
                                on: value != "true",
                            },
                        ],
                    ),
                    FieldKind::Choice { .. } => ("select", vec![]),
                    _ => ("text", vec![]),
                };
                FieldV {
                    label: f.label.clone(),
                    kind: kind.into(),
                    value,
                    options,
                    placeholder: String::new(),
                    short: None,
                    error: None,
                }
            })
            .collect(),
        focused: local.field.as_ref().map(|(i, _)| *i),
        state: "editing".into(),
        submit: submit.into(),
        busy: None,
        reason: None,
    }
}

/// A turn's rows: the prompt, the reasoning fold, what came back, the
/// outcome.
#[derive(Clone, Default)]
pub struct TurnOpts<'a> {
    /// The line that started it.
    pub echo: Option<&'a str>,
    /// Its reasoning is open.
    pub fold_open: bool,
    /// The host's clock now, for a fold still thinking.
    pub now_ms: u64,
    /// The host's facts about it.
    pub meta: Option<&'a TurnMeta>,
    /// Surfaces not drawn here (the dock has them).
    pub hidden: Option<&'a str>,
    /// Per-surface client state, by surface id.
    pub local: Option<&'a dyn Fn(&str) -> Local>,
    /// The prompt is selected: banded, the actions under it.
    pub selected: bool,
    /// Close a turn that ended well with its outcome line. A prompt's turn
    /// does; a command's (a flow, a setup step) says how it ended itself.
    pub outcome: bool,
    /// The UI document, for the surfaces attached under a tool row or an
    /// answer (`after.tool`, `after.message`, decision 0124 §3). `None` draws
    /// none.
    pub doc: Option<&'a orrery_proto::UiDoc>,
}

fn money(micro: u64) -> String {
    usd(micro)
}

/// Micro-USD as a person reads it (decision 0019): two decimals, or four
/// under a cent, so a real cost never reads `$0.00`.
#[must_use]
pub fn usd(micro: u64) -> String {
    let dollars = micro as f64 / 1_000_000.0;
    if micro > 0 && micro < 10_000 {
        format!("${dollars:.4}")
    } else {
        format!("${dollars:.2}")
    }
}

/// `1.2k`, `41.2k`, `340`.
#[must_use]
pub fn kilo(n: u64) -> String {
    if n >= 1000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

/// A tool call's duration: `0.4s`, `12s`, `1m 5s`.
#[must_use]
pub fn dur(ms: u64) -> String {
    if ms < 10_000 {
        format!("{:.1}s", ms as f64 / 1000.0)
    } else {
        took(ms)
    }
}

/// `4s`, `1m 52s`, `1h 12m`.
#[must_use]
pub fn took(ms: u64) -> String {
    let s = ms / 1000;
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m {}s", s / 60, s % 60)
    } else {
        format!("{}h {}m", s / 3600, (s % 3600) / 60)
    }
}

/// The outcome line's detail: time, tools, tokens, cost.
#[must_use]
pub fn outcome_detail(meta: Option<&TurnMeta>, tools: usize) -> String {
    let mut parts = Vec::new();
    if let Some(ms) = meta.and_then(|m| m.ms) {
        parts.push(took(ms));
    }
    let n = meta.and_then(|m| m.tools).map_or(tools, |x| x as usize);
    parts.push(format!("{n} tool{}", if n == 1 { "" } else { "s" }));
    if let Some(tk) = meta.and_then(|m| m.tokens).filter(|x| *x > 0) {
        parts.push(format!("{} tok", kilo(tk)));
    }
    if let Some(c) = meta.and_then(|m| m.micro_usd) {
        parts.push(money(c));
    }
    parts.join(" · ")
}

/// A turn as rows at `w` columns.
#[must_use]
pub fn turn(turn: &TurnView, o: &TurnOpts<'_>, w: usize, m: bool) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    if let Some(e) = o.echo {
        let u = crate::user(e, w);
        out.extend(if o.selected {
            u.into_iter().map(crate::sel).collect()
        } else {
            u
        });
        out.push(vec![]);
    }
    if let Some(r) = &turn.reasoning {
        let secs = match r.thought_ms() {
            Some(ms) if r.complete => ms / 1000,
            _ => r
                .started_ms
                .map_or(0, |s| o.now_ms.saturating_sub(s) / 1000),
        };
        let f = FoldView {
            state: if r.complete {
                "done".into()
            } else {
                "streaming".into()
            },
            seconds: secs,
            open: o.fold_open,
            selected: false,
            text: r.text.trim().to_owned(),
            rows: None,
        };
        out.extend(lines_of(crate::soft(|| crate::el::chrome::fold(&f, w, m))));
    }
    let mut tools = 0;
    let visible: Vec<&SurfaceView> = turn
        .surfaces
        .iter()
        .filter(|s| Some(s.id.as_str()) != o.hidden)
        .collect();
    for (i, s) in visible.iter().enumerate() {
        let local = o.local.map(|f| f(&s.id)).unwrap_or_default();
        let after_something = i > 0 || turn.reasoning.is_some() && !out.is_empty();
        if after_something && !out.last().is_some_and(Vec::is_empty) {
            out.push(vec![]);
        }
        match &s.kind {
            SurfaceKind::Stack {
                title: Some(name),
                children,
                ..
            } if is_tool_call(children) => {
                tools += 1;
                out.extend(marked(
                    tool_call(name, s.status, children, &local, w, m, s.note.as_ref()),
                    &s.id,
                ));
                // Under a finished row: the mods attached to it, filled from its `/site`.
                if let (Some(doc), Some(st @ (Status::Done | Status::Failed))) = (o.doc, s.status) {
                    let output = children
                        .get(1)
                        .map(orrery_proto::surface::text_form)
                        .unwrap_or_default();
                    // A command's exit code: its failure's `exit-<n>`, else an `exit <n>`
                    // last line, else 0 once it succeeded.
                    let exit = s
                        .code
                        .as_deref()
                        .and_then(|c| c.strip_prefix("exit-")?.parse::<i64>().ok())
                        .or_else(|| {
                            output.lines().rev().find_map(|l| {
                                l.trim()
                                    .strip_prefix("exit ")
                                    .and_then(|n| n.trim().parse::<i64>().ok())
                            })
                        })
                        .or((st == Status::Done).then_some(0));
                    let site = serde_json::json!({
                        "tool": name,
                        "status": if st == Status::Done { "ok" } else { "failed" },
                        "exit": exit,
                        "took": local.dur,
                        "output": output.chars().take(2000).collect::<String>(),
                    });
                    out.extend(crate::catalog::attached_lines(
                        doc,
                        orrery_proto::Placement::AfterTool,
                        &site,
                        w,
                        m,
                    ));
                }
            }
            SurfaceKind::Custom { kind, .. } if kind == AGENT_RESULT_KIND => {
                out.extend(marked(kind_lines(&s.kind, s.status, &local, w, m), &s.id));
            }
            _ => out.extend(kind_lines(&s.kind, s.status, &local, w, m)),
        }
    }
    // Under a finished answer: the mods attached to it, filled from its `/site`.
    if turn.settled
        && let Some(doc) = o.doc
        && let Some(text) = turn.surfaces.iter().rev().find_map(|s| match &s.kind {
            SurfaceKind::Markdown { value, .. } | SurfaceKind::Text { value, .. } => {
                Some(value.clone())
            }
            _ => None,
        })
    {
        let site = serde_json::json!({
            "text": text.chars().take(4000).collect::<String>(),
            "words": text.split_whitespace().count(),
            "tools": tools,
            "turn": turn.id,
        });
        out.extend(crate::catalog::attached_lines(
            doc,
            orrery_proto::Placement::AfterMessage,
            &site,
            w,
            m,
        ));
    }
    let quiet = !o.outcome && !turn.cancelled && turn.error.is_none();
    if turn.settled && !quiet {
        if !out.last().is_some_and(Vec::is_empty) {
            out.push(vec![]);
        }
        let (k, detail) = if turn.cancelled {
            (OutcomeKind::Interrupted, outcome_detail(o.meta, tools))
        } else if let Some(e) = &turn.error {
            (OutcomeKind::Error, e.message.clone())
        } else {
            (OutcomeKind::Done, outcome_detail(o.meta, tools))
        };
        out.extend(blocks(&[Block::Outcome { k, detail }], w, m));
    }
    if o.selected {
        out.push(crate::keys("c copy|r retry|e edit|f fork|esc", w, 2));
    }
    out
}

/// A foldable surface's rows, the first carrying the zero-width fold mark
/// that names it.
fn marked(mut rows: Vec<Line>, id: &str) -> Vec<Line> {
    let named = format!("{FOLD_MARK}{id}");
    // Rows inside it that open the same fold carry an unnamed mark: name it.
    for row in &mut rows {
        for s in row.iter_mut() {
            if let crate::Seg::T(text, c) = s
                && text.is_empty()
                && c == FOLD_MARK
            {
                c.clone_from(&named);
            }
        }
    }
    if let Some(first) = rows.first_mut()
        && fold_mark(first).is_none()
    {
        first.insert(0, crate::Seg::T(String::new(), named));
    }
    rows
}

/// Whether a stack is a tool call: its first child is the arguments, as
/// code.
#[must_use]
pub fn is_tool_call(children: &[Surface]) -> bool {
    matches!(
        children.first().map(|c| &c.kind),
        Some(SurfaceKind::Text {
            style: Some(TextStyle::Code),
            ..
        })
    )
}

/// A UI node (Tier 2, or an element) as rows. `cursor` is where this client
/// moved a list's cursor.
#[must_use]
pub fn node(doc: &UiDoc, id: &NodeId, cursor: Option<&str>, w: usize, m: bool) -> Vec<Line> {
    let Some(n) = doc.nodes.get(id) else {
        return vec![];
    };
    let mut out = match &n.kind {
        NodeKind::Surface { surface } => surface_lines(surface, &Local::default(), w, m),
        NodeKind::Element { el, props } => {
            match crate::el::render(el, with_cursor(el, props, cursor), w, m) {
                Ok(i) => lines_of(i),
                Err(e) => para(
                    vec![crate::g(m, "✗", "error", "er"), sp(1)],
                    &e.to_string(),
                    w,
                    "er",
                    None,
                ),
            }
        }
        NodeKind::List {
            items: it,
            selected,
            ..
        } => {
            let at = cursor
                .or(selected.as_deref())
                .or_else(|| it.iter().find(|i| !i.disabled).map(|i| i.value.as_str()));
            let sel = it
                .iter()
                .position(|i| Some(i.value.as_str()) == at)
                .unwrap_or(usize::MAX);
            lines_of(crate::soft(|| {
                content::list(
                    &ListView {
                        items: it
                            .iter()
                            .map(|i| ListItemV {
                                label: i.label.clone(),
                                detail: i.detail.clone().unwrap_or_default(),
                                disabled: i.disabled,
                            })
                            .collect(),
                        selected: sel,
                        state: if it.is_empty() {
                            "empty".into()
                        } else {
                            "ready".into()
                        },
                        note: it.is_empty().then(|| "nothing to choose".to_owned()),
                        error: None,
                    },
                    w,
                    m,
                )
            }))
        }
        NodeKind::Button { label, .. } => lines_of(content::button(
            &content::ButtonView {
                buttons: vec![content::ButtonV {
                    label: label.clone(),
                    primary: true,
                    busy: None,
                    disabled: false,
                }],
                focused: Some(0),
                pressed: None,
                error: None,
                note: None,
            },
            w,
            m,
        )),
        NodeKind::Command {
            line,
            output,
            exit,
            status,
        } => lines_of(crate::soft(|| {
            content::command(
                &content::CommandView {
                    cmd: line.clone(),
                    state: match status {
                        Status::Running | Status::Pending => "running".into(),
                        Status::Failed => "error".into(),
                        _ => "ok".into(),
                    },
                    status: exit.map(|e| format!("exit {e}")).unwrap_or_default(),
                    output: output
                        .lines()
                        .rev()
                        .take(6)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .map(|l| content::OutLine::Plain(l.to_owned()))
                        .collect(),
                    note: None,
                    selected: false,
                },
                w,
                m,
            )
        })),
        NodeKind::Collapsible { title, open } => lines_of(content::collapsible(
            &content::CollapsibleView {
                title: title.clone(),
                count: String::new(),
                open: *open,
                state: "ready".into(),
                body: vec![],
                note: None,
                selected: false,
            },
            w,
            m,
        )),
        // Plan 42: a structure over the catalog, bound to its data.
        NodeKind::Component { component, data } => {
            crate::catalog::component_lines(doc, id, component, data, w, m)
        }
        _ => vec![],
    };
    if let NodeKind::Collapsible { open: true, .. } | NodeKind::Surface { .. } = &n.kind {
        let inner = if matches!(n.kind, NodeKind::Collapsible { .. }) {
            w.saturating_sub(2)
        } else {
            w
        };
        for c in &n.children {
            let mut sub = node(doc, c, None, inner, m);
            if matches!(n.kind, NodeKind::Collapsible { .. }) {
                sub = sub
                    .into_iter()
                    .map(|l| [vec![t("│ ", "dd")], l].concat())
                    .collect();
            }
            out.extend(sub);
        }
    }
    out
}

/// Whether a node's props are a finished compaction marker: `ctrl+o` opens it.
#[must_use]
pub fn is_marker(el: &str, props: &serde_json::Value) -> bool {
    el == "compact"
        && props
            .get("state")
            .and_then(serde_json::Value::as_str)
            .is_none_or(|s| s == "done")
}

/// The newest marker in the thread, when no turn has started since it: what
/// `ctrl+o` opens before a tool call. The ids sort by time: a marker's is
/// `compact-<uuid v7>`, and a turn's is a uuid v7.
#[must_use]
pub fn newest_marker<'a>(doc: &'a UiDoc, turns: &[TurnView]) -> Option<&'a str> {
    let thread = doc
        .nodes
        .values()
        .find(|n| matches!(n.kind, NodeKind::Thread {}))?;
    let id = thread.children.iter().rev().find(|id| {
        doc.nodes.get(*id).is_some_and(
            |n| matches!(&n.kind, NodeKind::Element { el, props } if is_marker(el, props)),
        )
    })?;
    let at = id.as_str().strip_prefix("compact-").unwrap_or(id.as_str());
    turns
        .iter()
        .all(|t| t.id.as_str() < at)
        .then_some(id.as_str())
}

/// A node in the thread, with its fold: a finished marker shows its summary
/// while open, and its first row carries the fold mark a click finds.
#[must_use]
pub fn notice(
    doc: &UiDoc,
    id: &NodeId,
    cursor: Option<&str>,
    open: bool,
    w: usize,
    m: bool,
) -> Vec<Line> {
    if let Some(NodeKind::Element { el, props }) = doc.nodes.get(id).map(|n| &n.kind)
        && is_marker(el, props)
    {
        let mut p = props.clone();
        if let Some(o) = p.as_object_mut() {
            o.insert("open".into(), serde_json::json!(open));
        }
        if let Ok(items) = crate::el::render(el, p, w, m) {
            return marked(lines_of(items), id.as_str());
        }
    }
    node(doc, id, cursor, w, m)
}

/// How many options an element offers to choose from, when it is one a
/// person chooses in (decision 0007): the trust answers, the models, the
/// sessions to resume, the servers, the skills, the turns to rewind to, the
/// themes, the forks, the suggestions.
#[must_use]
pub fn options(el: &str, props: &serde_json::Value) -> Option<usize> {
    let len = |k: &str| {
        props
            .get(k)
            .and_then(serde_json::Value::as_array)
            .map(Vec::len)
    };
    match el {
        "trust" => Some(len("options").filter(|n| *n > 0).unwrap_or(3)),
        "models" => Some(
            props
                .get("groups")
                .and_then(serde_json::Value::as_array)
                .map_or(0, |gs| {
                    gs.iter()
                        .map(|g| {
                            g.get("models")
                                .and_then(serde_json::Value::as_array)
                                .map_or(0, Vec::len)
                        })
                        .sum()
                }),
        ),
        "resume" | "skills" => len("items"),
        "mcp" => len("servers"),
        // `/extensions`: the rows of the table on screen, or none in the details.
        "extensions" if props.get("detail").is_some_and(|d| !d.is_null()) => Some(0),
        "extensions"
            if props.get("view").and_then(serde_json::Value::as_str) == Some("processes") =>
        {
            len("procs")
        }
        "extensions" => len("rows"),
        "rewind" | "tree2" => len("turns"),
        "theme" => len("themes"),
        "firstrun" => len("suggestions"),
        "list" | "question" => len("items").or_else(|| len("choices")),
        _ => None,
    }
}

/// An element's props with this client's cursor put in them.
#[must_use]
pub fn with_cursor(el: &str, props: &serde_json::Value, cursor: Option<&str>) -> serde_json::Value {
    let Some(at) = cursor.and_then(|c| c.parse::<usize>().ok()) else {
        return props.clone();
    };
    // The tasks list (decision 0027) and `/extensions` name their cursor
    // `cursor`: inserting the `selected` alias beside a host's `cursor` is a
    // duplicate field.
    if el == "tasks" || el == "extensions" {
        let mut p = props.clone();
        if let Some(o) = p.as_object_mut() {
            o.insert("cursor".into(), serde_json::json!(at));
        }
        return p;
    }
    if options(el, props).is_none() {
        return props.clone();
    }
    let mut p = props.clone();
    if let Some(o) = p.as_object_mut() {
        o.insert("selected".into(), serde_json::json!(at));
    }
    p
}

/// An overlay's child as rows: as [`node`], and an element that windows its
/// rows (`/extensions`) is told the `rows` the overlay has and gets the
/// client's own state merged in (`view`, an object: its focus and marks).
#[must_use]
pub fn overlay_node(
    doc: &UiDoc,
    id: &NodeId,
    cursor: Option<&str>,
    view: &serde_json::Value,
    rows: usize,
    w: usize,
    m: bool,
) -> Vec<Line> {
    if let Some(NodeKind::Element { el, props }) = doc.nodes.get(id).map(|n| &n.kind)
        && el == "extensions"
    {
        let mut p = with_cursor(el, props, cursor);
        if let Some(o) = p.as_object_mut() {
            o.insert("height".into(), serde_json::json!(rows));
            if let Some(v) = view.as_object() {
                o.extend(v.clone());
            }
        }
        return match crate::el::render(el, p, w, m) {
            Ok(i) => lines_of(i),
            Err(e) => para(
                vec![crate::g(m, "✗", "error", "er"), sp(1)],
                &e.to_string(),
                w,
                "er",
                None,
            ),
        };
    }
    node(doc, id, cursor, w, m)
}

/// Blank the rows of a node's children that are drawn by the node itself.
#[must_use]
pub fn children_drawn_inline(kind: &NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Collapsible { .. } | NodeKind::Surface { .. }
    )
}

#[cfg(test)]
mod pre_filled {
    use super::*;

    /// Decision 0020's `x-seed`: a pre-filled field shows its value while
    /// nothing is typed in it — focused or not — since that is what Enter
    /// keeps; typing replaces it.
    #[test]
    fn a_pre_filled_field_shows_its_value_until_something_is_typed() {
        let field = orrery_proto::Field {
            name: "name".into(),
            label: "Name".into(),
            kind: FieldKind::Text {},
            required: true,
            default: Some("personal-trainer".into()),
        };
        let focused = |typed: &str| Local {
            field: Some((0, typed.to_owned())),
            ..Local::default()
        };
        let fields = std::slice::from_ref(&field);
        assert_eq!(
            form_view(fields, "Run", &focused("")).fields[0].value,
            "personal-trainer"
        );
        assert_eq!(
            form_view(fields, "Run", &Local::default()).fields[0].value,
            "personal-trainer"
        );
        assert_eq!(
            form_view(fields, "Run", &focused("coach")).fields[0].value,
            "coach"
        );
    }
}

#[cfg(test)]
mod live_answer {
    use super::*;

    /// Streamed a piece at a time, the remembered rows equal a fresh layout at every step:
    /// fences, tables and headings that the next piece can still change included.
    #[test]
    fn a_streaming_answer_lays_out_as_a_fresh_one_at_every_step() {
        let src = "# Title\nsome **bold** text\n```rs\nlet a = 1;\n```\n| a | b |\n|---|---|\n| 1 | 2 |\nend 日本語 and more words to wrap";
        for w in [80, 20] {
            for end in (0..=src.len()).filter(|i| src.is_char_boundary(*i)) {
                let part = &src[..end];
                let fresh = crate::soft(|| {
                    LIVE.with(|l| l.borrow_mut().take());
                    prose_md(part, true, w, false)
                });
                let kept = crate::soft(|| {
                    LIVE.with(|l| l.borrow_mut().take());
                    for k in (0..=end).filter(|i| src.is_char_boundary(*i)) {
                        let _ = prose_md(&src[..k], true, w, false);
                    }
                    prose_md(part, true, w, false)
                });
                assert_eq!(kept, fresh, "at byte {end}, {w} columns");
            }
        }
    }

    /// A long line costs a slice per character, not a copy of the rest of it.
    #[test]
    fn one_long_line_is_parsed_in_linear_time() {
        let line = "word ".repeat(40_000);
        let at = std::time::Instant::now();
        let rows = crate::soft(|| prose_md(&line, true, 80, false));
        assert!(rows.len() > 2000);
        assert!(
            at.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            at.elapsed()
        );
    }
}

#[cfg(test)]
mod folded_calls {
    use super::*;

    fn call(args: &str, output: &str) -> Vec<Surface> {
        vec![
            Surface {
                id: None,
                status: None,
                requester: None,
                kind: SurfaceKind::Text {
                    value: args.into(),
                    style: Some(TextStyle::Code),
                },
            },
            Surface {
                id: None,
                status: None,
                requester: None,
                kind: SurfaceKind::Text {
                    value: output.into(),
                    style: None,
                },
            },
        ]
    }

    fn rows(lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|l| crate::plain(l).trim_end().to_owned())
            .collect()
    }

    /// Decision 0024: each tool's main argument, and the first string
    /// argument for anything else.
    #[test]
    fn the_main_argument_is_the_tools_own() {
        assert_eq!(
            main_arg(
                "builtin.bash",
                r#"{"command":"git diff --stat\nmore","timeout":5}"#
            ),
            "git diff --stat"
        );
        assert_eq!(
            main_arg("builtin.read", r#"{"limit":3,"path":"src/lib.rs"}"#),
            "src/lib.rs"
        );
        assert_eq!(
            main_arg("builtin.glob", r#"{"max_results":9,"pattern":"**/*.rs"}"#),
            "**/*.rs"
        );
        assert_eq!(
            main_arg(
                "agents.spawn",
                r#"{"name":"code-reviewer","task":"review"}"#
            ),
            "code-reviewer"
        );
        assert_eq!(tool_name("builtin.bash"), "bash");
        assert_eq!(tool_name("agents.spawn"), "agents.spawn");
    }

    /// Folded, a call is one row and its output is not laid out; open, its
    /// arguments and its whole output follow.
    #[test]
    fn a_call_is_one_row_until_it_is_opened() {
        let listing: String = (0..300).map(|i| format!("file-{i}.rs\n")).collect();
        let children = call(r#"{"pattern":"**"}"#, &listing);
        let folded = rows(&tool_call(
            "builtin.glob",
            Some(orrery_proto::Status::Done),
            &children,
            &Local::default(),
            60,
            false,
            None,
        ));
        assert_eq!(folded.len(), 1, "{folded:?}");
        assert!(folded[0].starts_with("● glob **"), "{folded:?}");
        let open = Local {
            expanded: true,
            ..Local::default()
        };
        let opened = rows(&tool_call(
            "builtin.glob",
            Some(orrery_proto::Status::Done),
            &children,
            &open,
            60,
            false,
            None,
        ));
        assert!(
            opened.iter().any(|r| r.contains(r#"{"pattern":"**"}"#)),
            "the arguments"
        );
        assert!(
            opened.iter().any(|r| r.contains("file-299.rs")),
            "the whole output"
        );
    }

    /// A long main argument is cut to the row, ending in `…`.
    #[test]
    fn a_long_argument_is_cut() {
        let long = format!(r#"{{"command":"echo {}"}}"#, "x".repeat(200));
        let folded = rows(&tool_call(
            "builtin.bash",
            None,
            &call(&long, "")[..1],
            &Local::default(),
            40,
            false,
            None,
        ));
        assert_eq!(folded.len(), 1);
        assert!(
            folded[0].chars().count() <= 40 && folded[0].contains('…'),
            "{folded:?}"
        );
    }

    /// The mark a client maps a click by: the call's first row names it.
    #[test]
    fn a_call_row_carries_its_fold_mark() {
        let marked_rows = marked(vec![vec![t("● glob", "b")], vec![t("x", "d")]], "call-7");
        assert_eq!(fold_mark(&marked_rows[0]), Some("call-7"));
        assert_eq!(fold_mark(&marked_rows[1]), None);
    }
}
