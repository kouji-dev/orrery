//! List 2 · Agent work & control: permission mode, the plan card, pinned
//! todos, edit approval, tool call cards, subagents, background processes,
//! steering.

use serde::Deserialize;

use crate::{BoxOpts, Item, Line, Seg, boxed, dim, fit, keys, lr, pad, para, pr, ps, sel, sp, spin, t, wrap};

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
                fit(vec![if m { t(format!("[{word}]"), "b") } else { t(ps(glyph, 17), &format!("b {c}")) }, t(format!("  {}", mode_desc(x)), "d")], w)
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
                    if m { t(format!("[{word}]"), "b") } else { t(glyph, &format!("b {c}")) },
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
        rows.extend(para(vec![t(format!("{}. ", i + 1), "d")], s, w - 4, if rejected { "dd" } else { "i" }, None));
    }
    rows.push(vec![]);
    match p.state.as_str() {
        "approving" => rows.push(vec![spin("lv"), t(" approved · switching to accept edits", "d")]),
        "stale" => rows.extend(warn_lines(p.note.as_deref().unwrap_or(""), w - 4, m, "stale")),
        "rejected" => rows.push(vec![t("rejected · your feedback went to the agent", "d")]),
        _ if !p.steps.is_empty() => {
            let mut l = Vec::new();
            for (i, (k, lab)) in [("a", "approve"), ("e", "edit"), ("r", "reject")].into_iter().enumerate() {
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
            t: Some(vec![t("Plan", "b ch"), t(format!(" · {} steps", p.steps.len()), "d")]),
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
        return out(vec![panel_head(w, "Todos", vec![t("0", "d")], Some("ctrl+t"), false, m), vec![sp(1), t("no tasks yet", "d")]]);
    }
    let done = p.items.iter().filter(|i| i.state == "done").count();
    let cur = p.items.iter().find(|i| i.state == "active").map(|i| i.text.clone()).unwrap_or_default();
    let mut count = vec![t(format!("{done}/{}", p.items.len()), "d")];
    if !p.open {
        count.push(t(format!("  ◼ {cur}"), "i"));
        return out(vec![panel_head(w, "Todos", count, Some("ctrl+t"), p.focused, m)]);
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
        return out(vec![fit(vec![t(&p.path, "b"), t("  no changes proposed", "d")], w)]);
    }
    let fh = lr(vec![t(&p.path, "b"), t(format!("  {}", p.stat), "d")], if w >= 60 { vec![t("a all · r none", "d")] } else { vec![] }, w, true);
    let note = p.note.as_deref().unwrap_or("");
    match p.state.as_str() {
        "applying" => return out(vec![fh, fit(vec![spin("lv"), t(format!(" {note}"), "d")], w)]),
        "error" => {
            let mut o = vec![fh];
            o.extend(err_lines(note, w, m));
            return out(o);
        }
        _ => {}
    }
    let mut o = vec![if p.focus == 0 { sel(fh) } else { fh }];
    for (i, h) in p.hunks.iter().enumerate() {
        let l = fit(vec![decision_mark(&h.decision, m), t(format!(" {}", h.header), "ch")], w);
        o.push(if p.focus == i + 1 { sel(l) } else { l });
        for (s, text) in &h.lines {
            let c = if s == "+" { "addb" } else { "delb" };
            for (j, x) in wrap(text, w as isize - 4).into_iter().enumerate() {
                o.push(vec![sp(2), t(format!("{} ", if j > 0 { "↪" } else { s.as_str() }), c), t(ps(&x, w - 4), c)]);
            }
        }
    }
    if p.state == "readonly" {
        let mut o: Vec<Line> = o.into_iter().map(dim).collect();
        o.push(vec![t("read-only file · edits are proposals only", "d")]);
        return out(o);
    }
    o.push(keys(if p.focus > 0 { "y accept hunk|n reject hunk|j next" } else { "a accept file|r reject file|j next hunk" }, w, 0));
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
        &[Block::Tool { name: p.name.clone(), args: p.args.clone(), st: p.state, dur: p.dur.clone(), sel: p.selected }],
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

// ── L2·14 · Subagents panel ─────────────────────────────────────────────────

fn run_mark(state: &str, m: bool) -> Seg {
    let (glyph, c, word) = match state {
        "done" => ("✓", "ok", "done"),
        "error" => ("✗", "er", "error"),
        "stopped" => ("■", "dd", "stopped"),
        "exited" => ("✗", "er", "exited"),
        "killed" => ("■", "dd", "killed"),
        _ => ("●", "lv blink", "running"),
    };
    if m { t(format!("[{word}]"), "b") } else { t(glyph, c) }
}

/// A subagent.
#[derive(Clone, Debug, Deserialize)]
pub struct AgentRow {
    /// Its name.
    pub name: String,
    /// `running`, `done`, `error`, `stopped`.
    pub state: String,
    /// What it is doing.
    pub step: String,
    /// Tokens so far.
    pub tokens: String,
    /// Time so far.
    pub elapsed: String,
}

/// The subagents, pinned in the dock slot.
#[derive(Clone, Debug, Deserialize)]
pub struct AgentsView {
    /// The agents.
    #[serde(default)]
    pub items: Vec<AgentRow>,
    /// The cursor, when the panel has focus.
    #[serde(default)]
    pub selected: Option<usize>,
    /// A line under the rows: one starting, or what to do.
    #[serde(default)]
    pub note: Option<(String, bool)>,
}

/// Name, state, step, tokens, time — fixed columns.
#[must_use]
pub fn agents(p: &AgentsView, w: usize, m: bool) -> Vec<Item> {
    if p.items.is_empty() {
        return out(vec![panel_head(w, "Agents", vec![t("0", "d")], None, false, m), vec![sp(1), t("none running · the agent starts them with Task", "d")]]);
    }
    let mut rows = vec![panel_head(w, "Agents", vec![t(p.items.len().to_string(), "d")], Some("ctrl+a"), p.selected.is_some(), m)];
    // The name column fits the longest name (`agent-creator-1`), never
    // narrower than the design's 9 and never more than a third of the row,
    // so the step keeps its room.
    let longest = p.items.iter().map(|a| a.name.chars().count()).max().unwrap_or(0);
    // `+ 1`: the gap before the step is inside the column, as in the design.
    let nw = (longest + 1).clamp(9, (w / 3).max(9));
    for (i, a) in p.items.iter().enumerate() {
        let on = p.selected == Some(i);
        let right = if w >= 64 { format!("{}  {}", pr(&a.tokens, 5), pr(&a.elapsed, 4)) } else { pr(&a.elapsed, 4) };
        let l = lr(
            vec![arrow(on), run_mark(&a.state, m), t(format!(" {}", ps(&a.name, nw)), if on { "b" } else { "i" }), t(&a.step, if a.state == "error" { "er" } else { "d" })],
            vec![t(right, "d")],
            w,
            true,
        );
        rows.push(if on { sel(l) } else { l });
    }
    if let Some((n, busy)) = &p.note {
        rows.push(if *busy { vec![sp(2), spin("d"), t(format!(" {n}"), "d")] } else { vec![sp(2), t(n, "d")] });
    }
    out(rows)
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
            vec![sp(1), t("nothing running · ctrl+b moves a running command here", "d")],
        ]);
    }
    let mut rows = vec![panel_head(w, "Background", vec![t(p.items.len().to_string(), "d")], Some("ctrl+b"), p.selected.is_some(), m)];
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
                t(if w >= 64 { x.last.clone() } else { String::new() }, if x.state == "exited" { "er" } else { "d" }),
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
mod agent_names {
    use super::*;

    fn row(name: &str, w: usize) -> String {
        let view: AgentsView = serde_json::from_value(serde_json::json!({
            "items": [{ "name": name, "state": "running", "step": "Create this agent: code reviewer", "tokens": "", "elapsed": "3s" }]
        }))
        .unwrap();
        match &agents(&view, w, false)[1] {
            crate::Item::Line(l) => crate::plain(l),
            _ => String::new(),
        }
    }

    /// A long agent name is shown whole when the row has room for it.
    #[test]
    fn a_long_name_is_not_cut_when_there_is_room() {
        let wide = row("agent-creator-1", 120);
        assert!(wide.contains("agent-creator-1 Create this agent"), "{wide}");
        let narrow = row("agent-creator-1", 24);
        assert!(narrow.contains('…'), "a third of a narrow row still cuts it: {narrow}");
    }
}
