//! List 2 · Agent work & control: permission mode, the plan card, pinned
//! todos, edit approval, tool call cards, background tasks (`/tasks`),
//! background processes, steering.

use serde::Deserialize;

use crate::{
    BoxOpts, Item, Line, Seg, boxed, dim, fit, keys, lr, pad, para, pr, ps, sel, sp, spin, t, wrap,
};

use super::block::{Block, ToolSt, blocks};
use super::chrome::{FooterView, InputView, footer_lines, input_lines, mode_badge};
use super::content::{OutLine, TaskItemV, task_row};
use super::{arrow, err_lines, out, panel_head, warn_lines};

// ── L2·9 · Permission-mode switcher ─────────────────────────────────────────

const MODES: [&str; 4] = ["default", "accept", "plan", "bypass"];

fn mode_desc(m: &str) -> &'static str {
    match m {
        "accept" => "edits apply, commands ask",
        "plan" => "read-only; proposes a plan",
        "bypass" => "nothing asks",
        _ => "ask before edits",
    }
}

/// The mode notice over the footer, or every mode.
#[derive(Clone, Debug, Deserialize)]
pub struct ModeView {
    /// The mode now.
    #[serde(default = "dflt")]
    pub mode: String,
    /// Where shift+tab goes next; the next in the cycle when `None`.
    #[serde(default)]
    pub next: Option<String>,
    /// `changed`, `all`, `error`, `locked`.
    #[serde(default = "changed")]
    pub state: String,
    /// Why the change was refused, or why the mode is locked.
    #[serde(default)]
    pub note: Option<String>,
    /// The footer under it.
    pub footer: FooterView,
}

fn dflt() -> String {
    "default".into()
}

fn changed() -> String {
    "changed".into()
}

/// shift+tab: a one-row notice naming the mode and the next one.
#[must_use]
pub fn mode(p: &ModeView, w: usize, m: bool) -> Vec<Item> {
    if p.state == "all" {
        return out(MODES
            .iter()
            .map(|x| {
                let (glyph, c, word) = mode_badge(x);
                fit(
                    vec![
                        if m {
                            t(format!("[{word}]"), "b")
                        } else {
                            t(ps(glyph, 17), &format!("b {c}"))
                        },
                        t(format!("  {}", mode_desc(x)), "d"),
                    ],
                    w,
                )
            })
            .collect());
    }
    let mut o: Vec<Line> = match p.state.as_str() {
        "error" => err_lines(p.note.as_deref().unwrap_or(""), w, m),
        "locked" => vec![fit(vec![t(p.note.as_deref().unwrap_or(""), "d")], w)],
        _ => {
            let (glyph, c, word) = mode_badge(&p.mode);
            let next = p.next.clone().unwrap_or_else(|| {
                let i = MODES.iter().position(|x| *x == p.mode).unwrap_or(0);
                MODES[(i + 1) % 4].to_owned()
            });
            let (ng, _, nw) = mode_badge(&next);
            vec![fit(
                vec![
                    t("mode → ", "d"),
                    if m {
                        t(format!("[{word}]"), "b")
                    } else {
                        t(glyph, &format!("b {c}"))
                    },
                    t(format!("  {} · next: ", mode_desc(&p.mode)), "d"),
                    t(if m { nw } else { ng }, "d2"),
                ],
                w,
            )]
        }
    };
    o.extend(footer_lines(&p.footer, w, m));
    out(o)
}

// ── L2·10 · Plan-mode proposal card ─────────────────────────────────────────

/// The plan the agent proposes in plan mode.
#[derive(Clone, Debug, Deserialize)]
pub struct PlanView {
    /// Its steps.
    #[serde(default)]
    pub steps: Vec<String>,
    /// The action under the cursor: approve, edit, reject.
    #[serde(default)]
    pub selected: usize,
    /// `proposed`, `approving`, `stale`, `rejected`.
    #[serde(default = "proposed")]
    pub state: String,
    /// Why it is stale.
    #[serde(default)]
    pub note: Option<String>,
}

fn proposed() -> String {
    "proposed".into()
}

/// Numbered steps and a/e/r in a box titled with the step count.
#[must_use]
pub fn plan(p: &PlanView, w: usize, m: bool) -> Vec<Item> {
    let mut rows: Vec<Line> = Vec::new();
    if p.steps.is_empty() {
        rows.push(vec![t("The agent found nothing to change.", "i")]);
        rows.push(vec![t("r ask again · shift+tab leave plan mode", "d")]);
    }
    let rejected = p.state == "rejected";
    for (i, s) in p.steps.iter().enumerate() {
        rows.extend(para(
            vec![t(format!("{}. ", i + 1), "d")],
            s,
            w - 4,
            if rejected { "dd" } else { "i" },
            None,
        ));
    }
    rows.push(vec![]);
    match p.state.as_str() {
        "approving" => rows.push(vec![
            spin("lv"),
            t(" approved · switching to accept edits", "d"),
        ]),
        "stale" => rows.extend(warn_lines(
            p.note.as_deref().unwrap_or(""),
            w - 4,
            m,
            "stale",
        )),
        "rejected" => rows.push(vec![t("rejected · your feedback went to the agent", "d")]),
        _ if !p.steps.is_empty() => {
            let mut l = Vec::new();
            for (i, (k, lab)) in [("a", "approve"), ("e", "edit"), ("r", "reject")]
                .into_iter()
                .enumerate()
            {
                if i > 0 {
                    l.push(sp(3));
                }
                if i == p.selected {
                    l.extend([t("❯ ", "ac"), t(format!("{k} {lab}"), "btn")]);
                } else {
                    l.extend([sp(2), t(k, "b"), t(format!(" {lab}"), "i")]);
                }
            }
            rows.push(l);
        }
        _ => {}
    }
    out(boxed(
        rows,
        w,
        &BoxOpts {
            t: Some(vec![
                t("Plan", "b ch"),
                t(format!(" · {} steps", p.steps.len()), "d"),
            ]),
            r: Some(vec![t("⏸ plan mode", "d")]),
            c: if m { "i".into() } else { "ch".into() },
            ..Default::default()
        },
    ))
}

// ── L2·11 · Pinned todo panel ───────────────────────────────────────────────

/// The agent's task list, pinned in the dock slot.
#[derive(Clone, Debug, Deserialize)]
pub struct TodosView {
    /// The items.
    #[serde(default)]
    pub items: Vec<TaskItemV>,
    /// Expanded.
    #[serde(default)]
    pub open: bool,
    /// The panel has focus.
    #[serde(default)]
    pub focused: bool,
    /// How long the current item has run.
    #[serde(default)]
    pub working: Option<String>,
}

/// A rule with the count; expanded, the items (two per row at ≥64 columns).
#[must_use]
pub fn todos(p: &TodosView, w: usize, m: bool) -> Vec<Item> {
    if p.items.is_empty() {
        return out(vec![
            panel_head(w, "Todos", vec![t("0", "d")], Some("ctrl+t"), false, m),
            vec![sp(1), t("no tasks yet", "d")],
        ]);
    }
    let done = p.items.iter().filter(|i| i.state == "done").count();
    let cur = p
        .items
        .iter()
        .find(|i| i.state == "active")
        .map(|i| i.text.clone())
        .unwrap_or_default();
    let mut count = vec![t(format!("{done}/{}", p.items.len()), "d")];
    if !p.open {
        count.push(t(format!("  ◼ {cur}"), "i"));
        return out(vec![panel_head(
            w,
            "Todos",
            count,
            Some("ctrl+t"),
            p.focused,
            m,
        )]);
    }
    let mut rows = vec![panel_head(w, "Todos", count, Some("ctrl+t"), p.focused, m)];
    let cw = if w >= 64 { (w - 4) / 2 } else { w - 2 };
    let cells: Vec<Line> = p.items.iter().map(|i| task_row(i, cw, m)).collect();
    if w >= 64 {
        for pair in cells.chunks(2) {
            let mut l = vec![sp(1)];
            l.extend(pad(pair[0].clone(), cw));
            l.push(sp(2));
            if let Some(b) = pair.get(1) {
                l.extend(b.clone());
            }
            rows.push(l);
        }
    } else {
        for c in cells {
            let mut l = vec![sp(1)];
            l.extend(c);
            rows.push(l);
        }
    }
    if let Some(x) = &p.working {
        rows.push(vec![sp(1), spin("ac"), t(format!(" {cur} · {x}"), "d")]);
    }
    out(rows)
}

// ── L2·12 · Edit approval ───────────────────────────────────────────────────

/// A proposed hunk.
#[derive(Clone, Debug, Deserialize)]
pub struct ReviewHunk {
    /// `@@ 59 dispatch`.
    pub header: String,
    /// `(sign, text)` pairs.
    pub lines: Vec<(String, String)>,
    /// `pending`, `accept`, `reject`.
    #[serde(default = "pending")]
    pub decision: String,
}

fn pending() -> String {
    "pending".into()
}

/// Proposed edits to one file, per hunk.
#[derive(Clone, Debug, Deserialize)]
pub struct EditApprovalView {
    /// The file.
    pub path: String,
    /// `+3 −1`.
    #[serde(default)]
    pub stat: String,
    /// The hunks.
    #[serde(default)]
    pub hunks: Vec<ReviewHunk>,
    /// Focus: `0` the file header, `n` the n-th hunk.
    #[serde(default)]
    pub focus: usize,
    /// `review`, `applying`, `error`, `readonly`, `empty`.
    #[serde(default = "review")]
    pub state: String,
    /// While applying: what; what failed.
    #[serde(default)]
    pub note: Option<String>,
}

fn review() -> String {
    "review".into()
}

fn decision_mark(d: &str, m: bool) -> Seg {
    match (d, m) {
        ("accept", true) => t("[y]", "b"),
        ("reject", true) => t("[n]", "b"),
        (_, true) => t("[ ]", "d"),
        ("accept", false) => t("✓", "ok"),
        ("reject", false) => t("✗", "er"),
        _ => t("○", "dd"),
    }
}

/// A diff with accept/reject per file and per hunk.
#[must_use]
pub fn edit_approval(p: &EditApprovalView, w: usize, m: bool) -> Vec<Item> {
    if p.state == "empty" {
        return out(vec![fit(
            vec![t(&p.path, "b"), t("  no changes proposed", "d")],
            w,
        )]);
    }
    let fh = lr(
        vec![t(&p.path, "b"), t(format!("  {}", p.stat), "d")],
        if w >= 60 {
            vec![t("a all · r none", "d")]
        } else {
            vec![]
        },
        w,
        true,
    );
    let note = p.note.as_deref().unwrap_or("");
    match p.state.as_str() {
        "applying" => {
            return out(vec![
                fh,
                fit(vec![spin("lv"), t(format!(" {note}"), "d")], w),
            ]);
        }
        "error" => {
            let mut o = vec![fh];
            o.extend(err_lines(note, w, m));
            return out(o);
        }
        _ => {}
    }
    let mut o = vec![if p.focus == 0 { sel(fh) } else { fh }];
    for (i, h) in p.hunks.iter().enumerate() {
        let l = fit(
            vec![
                decision_mark(&h.decision, m),
                t(format!(" {}", h.header), "ch"),
            ],
            w,
        );
        o.push(if p.focus == i + 1 { sel(l) } else { l });
        for (s, text) in &h.lines {
            let c = if s == "+" { "addb" } else { "delb" };
            for (j, x) in wrap(text, w as isize - 4).into_iter().enumerate() {
                o.push(vec![
                    sp(2),
                    t(format!("{} ", if j > 0 { "↪" } else { s.as_str() }), c),
                    t(ps(&x, w - 4), c),
                ]);
            }
        }
    }
    if p.state == "readonly" {
        let mut o: Vec<Line> = o.into_iter().map(dim).collect();
        o.push(vec![t("read-only file · edits are proposals only", "d")]);
        return out(o);
    }
    o.push(keys(
        if p.focus > 0 {
            "y accept hunk|n reject hunk|j next"
        } else {
            "a accept file|r reject file|j next hunk"
        },
        w,
        0,
    ));
    out(o)
}

// ── L2·13 · Tool call card ──────────────────────────────────────────────────

/// A tool call as the thread shows it.
#[derive(Clone, Debug, Deserialize)]
pub struct ToolCardView {
    /// The tool (`linear.get_issue` for an MCP tool).
    pub name: String,
    /// Its argument summary.
    #[serde(default)]
    pub args: String,
    /// Its state.
    #[serde(default)]
    pub state: ToolSt,
    /// Its duration, right-aligned.
    #[serde(default)]
    pub dur: Option<String>,
    /// The result preview, capped.
    #[serde(default)]
    pub output: Vec<OutLine>,
    /// `+34 lines · ctrl+o`.
    #[serde(default)]
    pub more: Option<String>,
    /// The cursor is on it.
    #[serde(default)]
    pub selected: bool,
}

/// The tool card: the head row, `⎿` preview, `+N lines`.
#[must_use]
pub fn toolcard(p: &ToolCardView, w: usize, m: bool) -> Vec<Item> {
    let mut o = blocks(
        &[Block::Tool {
            name: p.name.clone(),
            args: p.args.clone(),
            st: p.state,
            dur: p.dur.clone(),
            sel: p.selected,
        }],
        w,
        m,
    );
    let run = p.state == ToolSt::Run;
    for (i, x) in p.output.iter().enumerate() {
        let (text, c) = match x {
            OutLine::Plain(s) => (s.clone(), "d".to_owned()),
            OutLine::Styled(s, c) => (s.clone(), c.clone()),
        };
        if run && i > 0 && i + 1 == p.output.len() {
            o.push(vec![sp(4), t(text, &c), t(" ", "cur")]);
        } else {
            o.extend(crate::res(&text, w, &c, i == 0));
        }
    }
    if let Some(x) = &p.more {
        o.push(vec![sp(4), t(x, "d")]);
    }
    if p.selected {
        o.push(keys("ctrl+o expand|c copy output|r rerun", w, 4));
    }
    out(o)
}

// ── Tasks (decision 0027) ───────────────────────────────────────────────────
//
// The subagents panel (L2·14) is gone: an attached task is one block in the
// thread, and the background tasks — sub-agents, dev servers, watchers — are
// a count in the footer and this list, which `/tasks` puts in the dock.

/// A task's state: the glyph and its class in colour, the word in mono.
fn run_mark(state: &str, m: bool) -> Seg {
    let (glyph, c, word) = match state {
        "done" => ("✓", "ok", "done"),
        "error" => ("✗", "er", "error"),
        "failed" => ("✗", "er", "failed"),
        "stopped" => ("■", "dd", "stopped"),
        "exited" => ("✗", "er", "exited"),
        "killed" => ("■", "dd", "killed"),
        "lost" => ("▲", "at", "lost"),
        _ => ("●", "lv blink", "running"),
    };
    if m {
        t(format!("[{word}]"), "b")
    } else {
        t(glyph, c)
    }
}

/// The class a row's `✕` carries, naming the task it stops: a zero-width run
/// just before the `✕`, so a client finds where it landed for a click.
pub const STOP_MARK: &str = "stop:";

/// Where a row's `✕` is and the task it stops: its column and the id.
#[must_use]
pub fn stop_mark(l: &[Seg]) -> Option<(usize, &str)> {
    let mut col = 0;
    for s in l {
        if let Seg::T(text, c) = s
            && text.is_empty()
            && let Some(id) = c
                .split_whitespace()
                .find_map(|k| k.strip_prefix(STOP_MARK))
                .filter(|id| !id.is_empty())
        {
            return Some((col, id));
        }
        col += s.width();
    }
    None
}

/// A background task: a sub-agent or a process.
#[derive(Clone, Debug, Deserialize)]
pub struct TaskRow {
    /// Its id: what `tasks.stop` is given.
    pub id: String,
    /// `agent` or `process`.
    #[serde(default)]
    pub kind: String,
    /// What it is: the agent's name and task, the command.
    #[serde(default)]
    pub label: String,
    /// `running`, `done`, `stopped`, `killed`, `failed`, `exited`, `lost`.
    #[serde(default)]
    pub state: String,
    /// How long it has run, formatted.
    #[serde(default)]
    pub age: String,
    /// The port it listens on.
    #[serde(default)]
    pub port: Option<u16>,
}

/// `/tasks`: the session's background tasks, in the dock.
#[derive(Clone, Debug, Deserialize)]
pub struct TasksView {
    /// The tasks.
    #[serde(default)]
    pub items: Vec<TaskRow>,
    /// The row under the cursor (the client's).
    #[serde(default, alias = "selected")]
    pub cursor: Option<usize>,
}

/// State, kind, label, `:port`, age and `✕` on a running row; the cursor's
/// row selected. Empty, it says so.
#[must_use]
pub fn tasks(p: &TasksView, w: usize, m: bool) -> Vec<Item> {
    let head = |n: usize| {
        panel_head(
            w,
            "Tasks",
            vec![t(n.to_string(), "d")],
            Some("esc close"),
            true,
            m,
        )
    };
    if p.items.is_empty() {
        return out(vec![head(0), vec![sp(2), t("no tasks running", "d")]]);
    }
    let mut rows = vec![head(p.items.len())];
    let wide = w >= 64;
    for (i, r) in p.items.iter().enumerate() {
        let on = p.cursor == Some(i);
        let live = r.state == "running";
        let kind = match (r.kind.as_str(), wide) {
            ("process", false) => "proc",
            (k, _) => k,
        };
        let mut right = Vec::new();
        if let Some(port) = r.port {
            right.push(t(format!(":{port}"), "d"));
            right.push(sp(2));
        }
        right.push(t(pr(&r.age, 4), "d"));
        right.push(sp(2));
        if live {
            right.push(Seg::T(String::new(), format!("{STOP_MARK}{}", r.id)));
            right.push(t("✕", if on { "er" } else { "d" }));
        } else {
            right.push(sp(1));
        }
        let label = if live {
            if on { "b" } else { "i" }
        } else {
            "d"
        };
        let l = lr(
            vec![
                arrow(on),
                run_mark(&r.state, m),
                t(format!(" {} ", ps(kind, if wide { 7 } else { 5 })), "d"),
                t(&r.label, label),
            ],
            right,
            w,
            true,
        );
        rows.push(if on { sel(l) } else { l });
    }
    out(rows)
}

// ── 0031 §4 · A view per agent ──────────────────────────────────────────────

/// One item of an agent's thread in its view: its brief, a message that
/// reached it, what it said, a tool call (one folded line, decision 0024),
/// a message typed into the view and not yet in its thread, a note — or a
/// line of a process's log.
#[derive(Clone, Debug, Deserialize)]
pub struct ViewItem {
    /// `brief`, `user`, `text`, `tool`, `sent`, `note`, `log`.
    pub t: String,
    /// Its text.
    #[serde(default)]
    pub text: String,
    /// A tool's name.
    #[serde(default)]
    pub name: String,
    /// A tool's main argument.
    #[serde(default)]
    pub arg: String,
    /// A tool's state: `running`, `ok`, `failed`, `denied`, `cancelled`.
    #[serde(default)]
    pub state: String,
}

/// An agent's view (decision 0031 §4), as the host declares it: whose
/// thread, how it stands, and the thread itself. A process's is its log.
#[derive(Clone, Debug, Deserialize)]
pub struct AgentViewV {
    /// `agent` or `process`.
    #[serde(default)]
    pub kind: String,
    /// The agent's id, or the process's command.
    #[serde(default)]
    pub name: String,
    /// `running`, `done`, `failed`, `stopped`, …
    #[serde(default)]
    pub state: String,
    /// How long it has run, formatted.
    #[serde(default)]
    pub age: String,
    /// Its model passes so far; an agent's.
    #[serde(default)]
    pub turns: Option<u32>,
    /// The port a process serves on.
    #[serde(default)]
    pub port: Option<u16>,
    /// Its thread, oldest first.
    #[serde(default)]
    pub items: Vec<ViewItem>,
}

/// The view's header, pinned over its thread: `dir-finder-1 · running · 3m
/// · 8 turns` in bold and dim, the state a word in the switcher's colour —
/// `done ✓`, `failed ✗`, `stopped ■` in mono (decision 0033 §2) — then a
/// rule.
#[must_use]
pub fn agent_view_head(p: &AgentViewV, w: usize, m: bool) -> Vec<Line> {
    // The switcher's state and colour (decision 0033 §2); the glyph in mono.
    let (c, glyph) = super::chrome::view_state(&p.state);
    let mut l = vec![t(&p.name, "b"), t(" · ", "dd")];
    if m {
        l.push(t(
            if glyph.is_empty() {
                p.state.clone()
            } else {
                format!("{} {glyph}", p.state)
            },
            "b",
        ));
    } else {
        l.push(t(&p.state, c));
    }
    if !p.age.is_empty() {
        l.push(t(format!(" · {}", p.age), "d"));
    }
    if let Some(n) = p.turns {
        l.push(t(
            format!(" · {n} turn{}", if n == 1 { "" } else { "s" }),
            "d",
        ));
    }
    if let Some(port) = p.port {
        l.push(t(format!(" · :{port}"), "d"));
    }
    if p.kind == "process" {
        l.push(t(" · log", "d"));
    }
    vec![
        fit(l, w),
        crate::rule(w, None, None, if m { "d" } else { "dd" }, '─'),
    ]
}

fn view_tool_st(state: &str) -> ToolSt {
    match state {
        "running" | "" => ToolSt::Run,
        "failed" => ToolSt::Err,
        "denied" | "cancelled" => ToolSt::Deny,
        _ => ToolSt::Ok,
    }
}

/// The view's thread: each item as the main thread draws its kind — the
/// brief and messages on the prompt's band, what the agent said as prose,
/// each call as one folded line — a blank row between kinds. A log is its
/// lines as written. Empty, it says what it waits for.
#[must_use]
pub fn agent_view_body(p: &AgentViewV, w: usize, m: bool) -> Vec<Line> {
    let mut o: Vec<Line> = Vec::new();
    if p.items.is_empty() {
        let what = if p.kind == "process" {
            "nothing written to its log yet"
        } else {
            "nothing in its thread yet"
        };
        o.push(vec![sp(2), t(what, "d")]);
        return o;
    }
    let mut last: Option<&str> = None;
    for it in &p.items {
        let group = it.t.as_str();
        if last.is_some() && (last != Some(group) || !matches!(group, "tool" | "log")) {
            o.push(Vec::new());
        }
        last = Some(group);
        match it.t.as_str() {
            "brief" | "user" => o.extend(crate::user(&it.text, w)),
            "text" => o.extend(crate::from::prose_md(&it.text, false, w, m)),
            "tool" => o.extend(blocks(
                &[Block::Tool {
                    name: crate::from::tool_name(&it.name).into(),
                    args: it.arg.clone(),
                    st: view_tool_st(&it.state),
                    dur: None,
                    sel: false,
                }],
                w,
                m,
            )),
            "sent" => o.extend(blocks(
                &[Block::Steer {
                    text: it.text.clone(),
                    pending: true,
                }],
                w,
                m,
            )),
            "log" => o.extend(
                wrap(&it.text, w as isize)
                    .into_iter()
                    .map(|x| vec![t(x, "i")]),
            ),
            _ => o.extend(para(vec![sp(2)], &it.text, w, "d", None)),
        }
    }
    o
}

/// The whole view: its header over its thread. Clients that pin the header
/// draw [`agent_view_head`] and [`agent_view_body`] apart.
#[must_use]
pub fn agent_view(p: &AgentViewV, w: usize, m: bool) -> Vec<Item> {
    let mut rows = agent_view_head(p, w, m);
    rows.extend(agent_view_body(p, w, m));
    out(rows)
}

#[cfg(test)]
mod agent_view_tests {
    use super::*;

    fn view(v: serde_json::Value) -> AgentViewV {
        serde_json::from_value(v).unwrap()
    }

    /// Decision 0031 §4: the header says whose thread and how it stands;
    /// the thread is its brief, its folded calls, what it said, and a
    /// message typed and not yet taken; at 40 columns nothing overflows;
    /// in mono, the state stays a word.
    #[test]
    fn an_agents_view_is_its_header_over_its_thread() {
        let p = view(serde_json::json!({
            "kind": "agent", "name": "dir-finder-1", "state": "running", "age": "3m", "turns": 8,
            "items": [
                { "t": "brief", "text": "find the top 3 folders" },
                { "t": "tool", "name": "builtin.bash", "arg": "dir /s", "state": "ok" },
                { "t": "tool", "name": "builtin.glob", "arg": "**/*", "state": "running" },
                { "t": "text", "text": "The top 3: **src**, docs, tests." },
                { "t": "sent", "text": "only count src" },
            ],
        }));
        let head: Vec<String> = agent_view_head(&p, 100, false)
            .iter()
            .map(|l| crate::plain(l))
            .collect();
        assert_eq!(head[0], "dir-finder-1 · running · 3m · 8 turns");
        assert!(head[1].starts_with("───"));
        let body: Vec<String> = agent_view_body(&p, 100, false)
            .iter()
            .map(|l| crate::plain(l))
            .collect();
        let all = body.join("\n");
        assert!(body[0].starts_with("> find the top 3 folders"), "{all}");
        assert!(all.contains("bash") && all.contains("dir /s"), "{all}");
        assert!(all.contains("glob") && all.contains("**/*"), "{all}");
        assert!(all.contains("The top 3: src, docs, tests."), "{all}");
        assert!(all.contains("steer pending: only count src"), "{all}");
        let tool_rows: Vec<usize> = body
            .iter()
            .enumerate()
            .filter(|(_, r)| r.contains("dir /s") || r.contains("**/*"))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(tool_rows.len(), 2, "one line per call: {all}");
        assert_eq!(
            tool_rows[1],
            tool_rows[0] + 1,
            "calls in a row, no gap: {all}"
        );
        for w in [40, 100] {
            for l in agent_view(&p, w, true).iter().filter_map(|i| match i {
                Item::Line(l) => Some(l),
                _ => None,
            }) {
                assert!(crate::len(l) <= w, "{w}: {}", crate::plain(l));
            }
        }
        let mono = crate::plain(&agent_view_head(&p, 40, true)[0]);
        assert!(mono.starts_with("dir-finder-1 · running"), "{mono}");
    }

    /// Decision 0033 §2: the header's state is drawn as the switcher draws
    /// it — done green, failed (a kill too) red, stopped dim, running plain;
    /// in mono the word and its glyph.
    #[test]
    fn the_header_uses_the_switchers_state_and_colour() {
        for (state, cls, mono) in [
            ("running", "i", "a-1 · running"),
            ("done", "ok", "a-1 · done ✓"),
            ("failed", "er", "a-1 · failed ✗"),
            ("killed", "er", "a-1 · killed ✗"),
            ("stopped", "dd", "a-1 · stopped ■"),
        ] {
            let p = view(
                serde_json::json!({ "kind": "agent", "name": "a-1", "state": state, "items": [] }),
            );
            let head = &agent_view_head(&p, 80, false)[0];
            assert!(
                head.iter()
                    .any(|s| matches!(s, Seg::T(x, c) if x == state && c == cls)),
                "{state}: {head:?}"
            );
            assert_eq!(crate::plain(&agent_view_head(&p, 80, true)[0]), mono);
        }
    }

    /// A process's view is its log, and an empty one says so.
    #[test]
    fn a_process_view_is_its_log() {
        let p = view(serde_json::json!({
            "kind": "process", "name": "pnpm dev", "state": "running", "age": "2m", "port": 5173,
            "items": [{ "t": "log", "text": "ready in 300ms" }, { "t": "log", "text": "GET /" }],
        }));
        assert_eq!(
            crate::plain(&agent_view_head(&p, 80, false)[0]),
            "pnpm dev · running · 2m · :5173 · log"
        );
        let body: Vec<String> = agent_view_body(&p, 80, false)
            .iter()
            .map(|l| crate::plain(l))
            .collect();
        assert_eq!(body, ["ready in 300ms", "GET /"]);
        let empty = view(
            serde_json::json!({ "kind": "agent", "name": "a-1", "state": "running", "items": [] }),
        );
        assert!(
            crate::plain(&agent_view_body(&empty, 40, false)[0])
                .contains("nothing in its thread yet")
        );
    }
}

// ── L2·15 · Background processes ────────────────────────────────────────────

/// A background process.
#[derive(Clone, Debug, Deserialize)]
pub struct ProcRow {
    /// Its command.
    pub cmd: String,
    /// The port it listens on.
    #[serde(default)]
    pub port: String,
    /// Its uptime.
    pub uptime: String,
    /// Its last line.
    #[serde(default)]
    pub last: String,
    /// `running`, `exited`, `killed`.
    pub state: String,
}

/// Background shells and servers, pinned in the dock slot.
#[derive(Clone, Debug, Deserialize)]
pub struct ProcsView {
    /// The processes.
    #[serde(default)]
    pub items: Vec<ProcRow>,
    /// The cursor, when the panel has focus.
    #[serde(default)]
    pub selected: Option<usize>,
    /// While one stops: what.
    #[serde(default)]
    pub busy: Option<String>,
}

/// Command, port, last line, uptime.
#[must_use]
pub fn background(p: &ProcsView, w: usize, m: bool) -> Vec<Item> {
    if p.items.is_empty() {
        return out(vec![
            panel_head(w, "Background", vec![t("0", "d")], None, false, m),
            vec![
                sp(1),
                t("nothing running · ctrl+b moves a running command here", "d"),
            ],
        ]);
    }
    let mut rows = vec![panel_head(
        w,
        "Background",
        vec![t(p.items.len().to_string(), "d")],
        Some("ctrl+b"),
        p.selected.is_some(),
        m,
    )];
    for (i, x) in p.items.iter().enumerate() {
        let on = p.selected == Some(i);
        let mk = match (x.state.as_str(), m) {
            ("running", false) => t("●", "lv"),
            _ => run_mark(&x.state, m),
        };
        let l = lr(
            vec![
                arrow(on),
                mk,
                t(format!(" {}", ps(&x.cmd, 14)), if on { "b" } else { "i" }),
                t(ps(&x.port, 6), "d"),
                t(
                    if w >= 64 {
                        x.last.clone()
                    } else {
                        String::new()
                    },
                    if x.state == "exited" { "er" } else { "d" },
                ),
            ],
            vec![t(&x.uptime, "d")],
            w,
            true,
        );
        rows.push(if on { sel(l) } else { l });
    }
    if p.selected.is_some() {
        rows.push(keys("enter tail|k kill|K kill all|r restart", w, 2));
    }
    if let Some(b) = &p.busy {
        rows.push(vec![sp(2), spin("d"), t(format!(" {b}"), "d")]);
    }
    out(rows)
}

// ── L2·16 · Steering / interject ────────────────────────────────────────────

/// A steer, where it landed, and the input when it has focus.
#[derive(Clone, Debug, Deserialize)]
pub struct SteerView {
    /// The thread around it.
    #[serde(default)]
    pub blocks: Vec<Block>,
    /// The input, when the steer is being typed.
    #[serde(default)]
    pub input: Option<InputView>,
}

/// `↳ steer: …` inside the turn it changed.
#[must_use]
pub fn steer(p: &SteerView, w: usize, m: bool) -> Vec<Item> {
    let mut o = blocks(&p.blocks, w, m);
    if let Some(i) = &p.input {
        o.extend(input_lines(i, w, m));
    }
    out(o)
}

#[cfg(test)]
mod tasks_list {
    use super::*;

    fn view(v: serde_json::Value) -> TasksView {
        serde_json::from_value(v).unwrap()
    }

    fn rows(p: &TasksView, w: usize, m: bool) -> Vec<Line> {
        tasks(p, w, m)
            .into_iter()
            .filter_map(|i| match i {
                crate::Item::Line(l) => Some(l),
                _ => None,
            })
            .collect()
    }

    fn two() -> TasksView {
        view(serde_json::json!({
            "items": [
                { "id": "t1", "kind": "agent", "label": "sub-1 · count the crates", "state": "running", "age": "12s" },
                { "id": "t2", "kind": "process", "label": "pnpm dev", "state": "running", "age": "3m", "port": 5173 },
                { "id": "t3", "kind": "agent", "label": "sub-2 · read the tests", "state": "stopped", "age": "40s" }
            ],
            "cursor": 1
        }))
    }

    /// Kind, label, `:port`, age, and `✕` on the rows that still run.
    #[test]
    fn a_row_shows_what_the_task_is_and_a_stop_on_the_running_ones() {
        let r = rows(&two(), 80, false);
        let text: Vec<String> = r.iter().map(|l| crate::plain(l)).collect();
        assert!(
            text[0].contains("Tasks 3") && text[0].contains("esc close"),
            "{text:?}"
        );
        assert!(
            text[1].contains("agent")
                && text[1].contains("sub-1 · count the crates")
                && text[1].trim_end().ends_with('✕'),
            "{}",
            text[1]
        );
        assert!(
            text[2].starts_with("❯ ")
                && text[2].contains("process")
                && text[2].contains(":5173")
                && text[2].contains("3m"),
            "{}",
            text[2]
        );
        assert!(
            !text[3].contains('✕'),
            "a stopped task has nothing to stop: {}",
            text[3]
        );
        assert_eq!(stop_mark(&r[2]).map(|(_, id)| id), Some("t2"));
        let (col, _) = stop_mark(&r[1]).unwrap();
        assert_eq!(
            text[1].chars().nth(col),
            Some('✕'),
            "the mark sits on the ✕"
        );
        assert_eq!(stop_mark(&r[3]), None);
    }

    /// Mono says the state in words; 40 columns keep the port, the age and
    /// the stop, and cut the label.
    #[test]
    fn mono_says_the_state_and_forty_columns_cut_the_label() {
        let mono: Vec<String> = rows(&two(), 80, true)
            .iter()
            .map(|l| crate::plain(l))
            .collect();
        assert!(
            mono[1].contains("[running]") && mono[3].contains("[stopped]"),
            "{mono:?}"
        );
        let narrow = rows(&two(), 40, false);
        for l in &narrow {
            assert!(crate::len(l) <= 40, "{}", crate::plain(l));
        }
        let text: Vec<String> = narrow.iter().map(|l| crate::plain(l)).collect();
        assert!(
            text[1].contains('…') && text[1].trim_end().ends_with('✕'),
            "{}",
            text[1]
        );
        assert!(
            text[2].contains("proc") && text[2].contains(":5173"),
            "{}",
            text[2]
        );
    }

    /// The footer counts what runs by kind (decision 0031), hidden at 0,
    /// and keeps it at 40 columns in its short form.
    #[test]
    fn the_footer_counts_running_tasks_and_hides_none() {
        let f = |n: Option<u32>, w: usize| -> String {
            let v: FooterView = serde_json::from_value(serde_json::json!({ "model": "claude-sonnet-4-5-long-name", "tokens": "1.2k", "cost": "$0.01", "tasks": n })).unwrap();
            footer_lines(&v, w, false)
                .iter()
                .map(|l| crate::plain(l))
                .collect::<Vec<_>>()
                .join(
                    "
",
                )
        };
        assert!(
            f(Some(2), 80).contains("2 background tasks"),
            "{}",
            f(Some(2), 80)
        );
        assert!(
            f(Some(1), 80).contains("1 background task "),
            "{}",
            f(Some(1), 80)
        );
        assert!(!f(Some(0), 80).contains("task") && !f(None, 80).contains("task"));
        assert!(f(Some(2), 40).contains("2bg"), "{}", f(Some(2), 40));
    }

    /// Nothing running says so.
    #[test]
    fn an_empty_list_says_no_tasks_running() {
        let text: Vec<String> = rows(&view(serde_json::json!({ "items": [] })), 60, false)
            .iter()
            .map(|l| crate::plain(l))
            .collect();
        assert!(text[0].contains("Tasks 0"), "{text:?}");
        assert_eq!(text[1].trim(), "no tasks running");
    }
}
