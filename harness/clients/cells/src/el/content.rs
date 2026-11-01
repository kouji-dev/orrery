//! List 1 · Content, Tier 2: what the host or an extension puts in a turn.

use serde::Deserialize;

use crate::{
    BoxKind, BoxOpts, Col, Line, Seg, TRow, TableOpts, boxed, fit, g, keys, len, lr, para, pr, ps,
    rule, sel, sp, spin, t, table as draw_table, wrap,
};

use super::block::{Block, blocks};
use super::out;
use crate::Item;

/// A line given as runs: `[[text, class], …]`.
pub type Runs = Vec<(String, String)>;

pub(crate) fn runs(r: &Runs) -> Line {
    r.iter().map(|(x, c)| t(x.clone(), c)).collect()
}

fn err_para(e: &str, w: usize, m: bool, lead: Line) -> Vec<Line> {
    let mut first = lead;
    first.push(g(m, "✗", "error", "er"));
    first.push(sp(1));
    para(first, e, w, "er", None)
}

// ── 12 · text ───────────────────────────────────────────────────────────────

/// One run of text in a style mode.
#[derive(Clone, Debug, Deserialize)]
pub struct TextItem {
    /// The text.
    pub value: String,
    /// `normal`, `dim`, `success`, `warning`, `error`, `accent`.
    #[serde(default = "normal")]
    pub style: String,
}

fn normal() -> String {
    "normal".into()
}

/// Text nodes, in order.
#[derive(Clone, Debug, Deserialize)]
pub struct TextView {
    /// The nodes.
    pub items: Vec<TextItem>,
    /// Streaming: the caret follows the last.
    #[serde(default)]
    pub caret: bool,
}

/// A text node: in mono, success/warning/error gain a `[word]` and accent
/// turns bold.
#[must_use]
pub fn text_lines(it: &TextItem, w: usize, m: bool) -> Vec<Line> {
    let (c, word) = match it.style.as_str() {
        "dim" => ("d", ""),
        "success" => ("ok", "ok"),
        "warning" => ("at", "warn"),
        "error" => ("er", "error"),
        "accent" => ("ac", ""),
        _ => ("i", ""),
    };
    let pre = if m && !word.is_empty() {
        vec![t(format!("[{word}] "), "b")]
    } else {
        vec![]
    };
    para(
        pre,
        &it.value,
        w,
        if m && it.style == "accent" { "b" } else { c },
        None,
    )
}

/// Text nodes, one after another.
#[must_use]
pub fn text(p: &TextView, w: usize, m: bool) -> Vec<Item> {
    let mut o: Vec<Line> = p.items.iter().flat_map(|i| text_lines(i, w, m)).collect();
    if p.caret
        && let Some(l) = o.last_mut()
    {
        l.push(t(" ", "cur"));
    }
    out(o)
}

// ── 13 · markdown ───────────────────────────────────────────────────────────

/// Markdown, possibly still streaming.
#[derive(Clone, Debug, Deserialize)]
pub struct MarkdownView {
    /// The source so far.
    pub source: String,
    /// Still arriving: the caret follows the last character.
    #[serde(default)]
    pub streaming: bool,
    /// The link that has focus, by order.
    #[serde(default)]
    pub link: Option<usize>,
    /// Dimmed (its turn was rewound).
    #[serde(default)]
    pub dim: bool,
}

/// Markdown as rows.
#[must_use]
pub fn markdown(p: &MarkdownView, w: usize, m: bool) -> Vec<Item> {
    let mut o = super::markdown::render(&p.source, w, m, p.streaming, p.link);
    if p.link.is_some() {
        o.push(keys("enter open|c copy url", w, 2));
    }
    if p.dim {
        o = o.into_iter().map(crate::dim).collect();
    }
    out(o)
}

// ── 14 · table ──────────────────────────────────────────────────────────────

/// A column.
#[derive(Clone, Debug, Deserialize)]
pub struct Column {
    /// Its header.
    pub label: String,
    /// Its width in cells.
    pub width: usize,
    /// `left` or `right`.
    #[serde(default)]
    pub align: Option<String>,
    /// Drop priority; the highest drops first when the table is too wide.
    #[serde(default)]
    pub priority: u32,
    /// Takes the slack.
    #[serde(default)]
    pub flex: bool,
    /// Cuts from the left, so the end of a path stays.
    #[serde(default)]
    pub trim_left: bool,
}

/// A cell: text, and a style when it has one.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum CellV {
    /// Plain.
    Plain(String),
    /// With a class: `["added", "ok"]`.
    Styled(String, String),
}

/// A row.
#[derive(Clone, Debug, Deserialize)]
pub struct RowV {
    /// Its cells.
    pub cells: Vec<CellV>,
    /// Dimmed and skipped by the cursor.
    #[serde(default)]
    pub disabled: bool,
}

/// A table node.
#[derive(Clone, Debug, Deserialize)]
pub struct TableView {
    /// The columns.
    pub columns: Vec<Column>,
    /// The rows.
    #[serde(default)]
    pub rows: Vec<RowV>,
    /// The sorted column and whether descending.
    #[serde(default)]
    pub sort: Option<(usize, bool)>,
    /// The row cursor.
    #[serde(default)]
    pub selected: Option<usize>,
    /// The column cursor.
    #[serde(default)]
    pub column: Option<usize>,
    /// `ready`, `loading`, `empty`, `error`.
    #[serde(default = "super::chrome_ready")]
    pub state: String,
    /// While loading or empty: the line under the header.
    #[serde(default)]
    pub note: Option<String>,
    /// What failed.
    #[serde(default)]
    pub error: Option<String>,
}

/// The table's columns and rows as the drawing primitive takes them.
#[must_use]
pub fn table_parts(p: &TableView, m: bool) -> (Vec<Col>, Vec<TRow>) {
    let cols = p
        .columns
        .iter()
        .map(|c| Col {
            h: c.label.clone(),
            w: c.width,
            right: c.align.as_deref() == Some("right"),
            p: c.priority,
            flex: c.flex,
            trl: c.trim_left,
        })
        .collect();
    let rows = p
        .rows
        .iter()
        .map(|r| TRow {
            c: r.cells
                .iter()
                .map(|c| match c {
                    CellV::Plain(x) => (x.clone(), None),
                    CellV::Styled(x, k) => (x.clone(), if m { None } else { Some(k.clone()) }),
                })
                .collect(),
            dis: r.disabled,
            cls: None,
        })
        .collect();
    (cols, rows)
}

/// A table: drops columns by priority; a spinner or a reason under it.
#[must_use]
pub fn table(p: &TableView, w: usize, m: bool) -> Vec<Item> {
    let (cols, rows) = table_parts(p, m);
    let o = TableOpts {
        sort: p.sort,
        sel: p.selected,
        hfocus: p.column,
        ..Default::default()
    };
    let mut l = draw_table(&cols, &rows, w, &o);
    match p.state.as_str() {
        "loading" => l.push(vec![
            sp(2),
            spin("d"),
            t(format!(" {}", p.note.as_deref().unwrap_or("")), "d"),
        ]),
        "empty" => l.push(vec![sp(2), t(p.note.as_deref().unwrap_or(""), "d")]),
        "error" => l.extend(err_para(
            p.error.as_deref().unwrap_or(""),
            w,
            m,
            vec![sp(2)],
        )),
        _ => {}
    }
    out(l)
}

// ── 15 · tree ───────────────────────────────────────────────────────────────

/// A tree node.
#[derive(Clone, Debug, Deserialize)]
pub struct TreeNodeV {
    /// What it is called.
    pub label: String,
    /// A dim count or diffstat after it.
    #[serde(default)]
    pub meta: Option<String>,
    /// A folder (has, or may have, children).
    #[serde(default)]
    pub dir: bool,
    /// Open.
    #[serde(default)]
    pub expanded: bool,
    /// Its children.
    #[serde(default)]
    pub children: Vec<TreeNodeV>,
    /// `ready`, `loading`, `empty`, `error`.
    #[serde(default = "super::chrome_ready")]
    pub state: String,
    /// What failed.
    #[serde(default)]
    pub error: Option<String>,
    /// Ignored, unreadable: dimmed and skipped.
    #[serde(default)]
    pub disabled: bool,
    /// The cursor is on it.
    #[serde(default)]
    pub selected: bool,
}

/// A tree node's view.
#[derive(Clone, Debug, Deserialize)]
pub struct TreeView {
    /// The roots.
    pub nodes: Vec<TreeNodeV>,
}

fn tree_rows(n: &TreeNodeV, d: usize, w: usize, m: bool, o: &mut Vec<Line>) {
    let ic = if n.dir {
        if n.expanded { "▾" } else { "▸" }
    } else {
        "·"
    };
    let mut l = vec![
        t("│ ".repeat(d), "dd"),
        t(format!("{ic} "), if d == 0 { "d" } else { "dd" }),
        t(&n.label, if n.disabled { "dd" } else { "i" }),
    ];
    if let Some(meta) = &n.meta {
        l.push(t(format!("  {meta}"), "d"));
    }
    let l = fit(l, w);
    o.push(if n.selected { sel(l) } else { l });
    if !(n.dir && n.expanded) {
        return;
    }
    let guide = t("│ ".repeat(d + 1), "dd");
    match n.state.as_str() {
        "loading" => o.push(vec![guide, spin("d"), t(" loading…", "d")]),
        "empty" => o.push(vec![guide, t("(empty)", "d")]),
        "error" => o.extend(err_para(
            n.error.as_deref().unwrap_or(""),
            w,
            m,
            vec![guide],
        )),
        _ => {
            for c in &n.children {
                tree_rows(c, d + 1, w, m, o);
            }
        }
    }
}

/// A tree with `▸ ▾` and `│` guides.
#[must_use]
pub fn tree(p: &TreeView, w: usize, m: bool) -> Vec<Item> {
    let mut o = Vec::new();
    for n in &p.nodes {
        tree_rows(n, 0, w, m, &mut o);
    }
    out(o)
}

// ── 16 · diff ───────────────────────────────────────────────────────────────

/// A diff line.
#[derive(Clone, Debug, Deserialize)]
pub struct DiffLineV {
    /// Its line number.
    pub n: String,
    /// `+`, `-` or ` `.
    pub sign: String,
    /// Its text.
    pub text: String,
}

/// A hunk.
#[derive(Clone, Debug, Deserialize)]
pub struct HunkV {
    /// `@@ -58,4 +58,5 @@`.
    pub header: String,
    /// The enclosing symbol.
    #[serde(default)]
    pub context: String,
    /// Its lines.
    pub lines: Vec<DiffLineV>,
}

/// A file shown as a summary rather than lines.
#[derive(Clone, Debug, Deserialize)]
pub struct DiffSummary {
    /// The path.
    pub path: String,
    /// `binary · 48 KB → 51 KB`.
    pub note: String,
}

/// A diff node.
#[derive(Clone, Debug, Deserialize)]
pub struct DiffView {
    /// The file.
    pub path: String,
    /// Lines added.
    #[serde(default)]
    pub add: usize,
    /// Lines removed.
    #[serde(default)]
    pub del: usize,
    /// The hunks.
    #[serde(default)]
    pub hunks: Vec<HunkV>,
    /// `ready`, `streaming`, `empty`, `summary`, `error`.
    #[serde(default = "super::chrome_ready")]
    pub state: String,
    /// The hunk under the cursor.
    #[serde(default)]
    pub selected: Option<usize>,
    /// What failed.
    #[serde(default)]
    pub error: Option<String>,
    /// Files shown as a summary (binary, oversize).
    #[serde(default)]
    pub summaries: Vec<DiffSummary>,
}

/// A class for a diff sign.
#[must_use]
pub fn sign_class(s: &str) -> &'static str {
    match s {
        "+" => "addb",
        "-" => "delb",
        _ => "",
    }
}

/// A diff line: number, sign, text on a tinted band; long lines wrap under a
/// `↪` gutter.
#[must_use]
pub fn diff_line(n: &str, s: &str, text: &str, w: usize, nw: usize) -> Vec<Line> {
    let c = sign_class(s);
    let pre = vec![
        t(format!("{} ", pr(n, nw)), "dd"),
        t(format!("{s} "), if c.is_empty() { "dd" } else { c }),
    ];
    let tw = w as isize - len(&pre) as isize;
    wrap(text, tw)
        .into_iter()
        .enumerate()
        .map(|(i, x)| {
            let mut l = if i == 0 {
                pre.clone()
            } else {
                vec![
                    t(format!("{} ", " ".repeat(nw)), "dd"),
                    t("↪ ", if c.is_empty() { "dd" } else { c }),
                ]
            };
            l.push(t(
                ps(&x, tw.max(0) as usize),
                if c.is_empty() { "i" } else { c },
            ));
            l
        })
        .collect()
}

/// A unified diff at every width.
#[must_use]
pub fn diff(p: &DiffView, w: usize, m: bool) -> Vec<Item> {
    let nw = if w >= 60 { 4 } else { 3 };
    let hd = vec![
        t(&p.path, "b"),
        t("  ", ""),
        t(format!("+{}", p.add), "ok"),
        t(" ", ""),
        t(format!("−{}", p.del), "er"),
    ];
    match p.state.as_str() {
        "empty" => return out(vec![fit(vec![t(&p.path, "b"), t("  no changes", "d")], w)]),
        "summary" => {
            return out(p
                .summaries
                .iter()
                .map(|s| fit(vec![t(&s.path, "b"), t(format!("  {}", s.note), "d")], w))
                .collect());
        }
        "error" => {
            let mut o = vec![fit(hd, w)];
            o.extend(err_para(p.error.as_deref().unwrap_or(""), w, m, vec![]));
            return out(o);
        }
        _ => {}
    }
    let streaming = p.state == "streaming";
    let mut first = hd.clone();
    if streaming {
        first.push(t("  writing…", "d"));
    }
    let mut o = vec![fit(first, w)];
    let total: usize = p.hunks.iter().map(|h| h.lines.len()).sum();
    let mut k = 0;
    for (hi, h) in p.hunks.iter().enumerate() {
        let l = fit(
            vec![t(format!("{} ", h.header), "ch"), t(&h.context, "d")],
            w,
        );
        o.push(if p.selected == Some(hi) { sel(l) } else { l });
        for dl in &h.lines {
            k += 1;
            if streaming && k == total {
                let c = sign_class(&dl.sign);
                o.push(vec![
                    t(format!("{} ", pr(&dl.n, nw)), "dd"),
                    t(format!("{} ", dl.sign), c),
                    t(&dl.text, c),
                    t(" ", "cur"),
                ]);
            } else {
                o.extend(diff_line(&dl.n, &dl.sign, &dl.text, w, nw));
            }
        }
    }
    if p.selected.is_some() {
        o.push(keys("enter fold|] next hunk|[ prev", w, nw + 1));
    }
    out(o)
}

// ── 17 · progress ───────────────────────────────────────────────────────────

/// A bar `w` wide: `━` in colour, `[####....]` in mono.
#[must_use]
pub fn bar(n: f64, total: f64, w: usize, m: bool, c: &str) -> Line {
    let f = if total > 0.0 {
        ((n / total * w as f64).round() as usize).min(w)
    } else {
        0
    };
    if m {
        vec![t(format!("[{}{}]", "#".repeat(f), ".".repeat(w - f)), "i")]
    } else {
        vec![t("━".repeat(f), c), t("━".repeat(w - f), "dd")]
    }
}

/// A progress node.
#[derive(Clone, Debug, Deserialize)]
pub struct ProgressView {
    /// What is progressing.
    pub label: String,
    /// Done so far.
    #[serde(default)]
    pub done: u64,
    /// Of how many; `None` is indeterminate.
    #[serde(default)]
    pub total: Option<u64>,
    /// `running`, `paused`, `error`, `empty`.
    #[serde(default = "running")]
    pub state: String,
    /// A word after an indeterminate bar, or the line under it.
    #[serde(default)]
    pub note: Option<String>,
    /// What failed.
    #[serde(default)]
    pub error: Option<String>,
}

fn running() -> String {
    "running".into()
}

/// Label, bar, `done/total`.
#[must_use]
pub fn progress(p: &ProgressView, w: usize, m: bool) -> Vec<Item> {
    let lw = if w >= 60 { 12 } else { 9 };
    let bw = w.saturating_sub(lw + 12);
    let mut l = vec![t(ps(&p.label, lw), "i")];
    let note = p.note.as_deref().unwrap_or("");
    let Some(total) = p.total else {
        if m {
            l.push(t(
                format!("[..####{}]", ".".repeat(bw.saturating_sub(6))),
                "i",
            ));
        } else {
            l.extend([
                t("━━", "dd"),
                t("━━━━", "ac"),
                t("━".repeat(bw.saturating_sub(6)), "dd"),
            ]);
        }
        l.push(t(format!("  {note}"), "d"));
        return out(vec![fit(l, w)]);
    };
    if p.state == "empty" {
        l.extend(bar(0.0, 1.0, bw, m, "ac"));
        l.push(t("   0/0", "d"));
        return out(vec![fit(l, w), vec![t(note, "d")]]);
    }
    let c = match p.state.as_str() {
        "error" => "er",
        "paused" => "dd",
        _ => "ac",
    };
    l.extend(bar(p.done as f64, total as f64, bw, m, c));
    l.push(t(pr(&format!("{}/{}", p.done, total), 9), "d"));
    let mut o = vec![fit(l, w)];
    match p.state.as_str() {
        "error" => o.extend(err_para(p.error.as_deref().unwrap_or(""), w, m, vec![])),
        "paused" => o.push(vec![t(note, "d")]),
        _ => {}
    }
    out(o)
}

// ── 18 · stream ─────────────────────────────────────────────────────────────

/// A named output channel.
#[derive(Clone, Debug, Deserialize)]
pub struct StreamView {
    /// Its name.
    pub name: String,
    /// `stdout`, `stderr`, `log`.
    #[serde(default = "stdout")]
    pub channel: String,
    /// `running`, `closed`, `error`, `detached`, `empty`.
    #[serde(default = "running")]
    pub state: String,
    /// The right side: `running · 12s`, `exit 0 · 48 lines`.
    #[serde(default)]
    pub status: String,
    /// The tail.
    #[serde(default)]
    pub lines: Vec<String>,
    /// What to do, or where the rest went.
    #[serde(default)]
    pub note: Option<String>,
    /// The cursor is on it.
    #[serde(default)]
    pub selected: bool,
}

fn stdout() -> String {
    "stdout".into()
}

/// Header with state; the tail under a `│`.
#[must_use]
pub fn stream(p: &StreamView, w: usize, m: bool) -> Vec<Item> {
    let run = p.state == "running";
    let gc = if run {
        if m { "d" } else { "lv" }
    } else {
        "dd"
    };
    let head = vec![t(&p.name, "b"), t(format!(" · {}", p.channel), "d")];
    let st = match p.state.as_str() {
        "running" | "empty" => vec![spin("lv"), t(format!(" {}", p.status), "lv")],
        "error" => vec![g(m, "■", "exit 1", "er"), t(format!(" {}", p.status), "er")],
        "detached" => vec![t(&p.status, "d")],
        _ => vec![g(m, "■", "closed", "d"), t(format!(" {}", p.status), "d")],
    };
    let mut hd = lr(head, st, w, true);
    if p.selected {
        hd = sel(hd);
    }
    let lc = if p.state == "error" { "er" } else { "d2" };
    let row = |x: &str, c: &str| fit(vec![t("│ ", gc), t(x, c)], w);
    let mut o = vec![hd];
    if p.state == "empty" {
        o.push(row("no output yet", "d"));
        return out(o);
    }
    for x in &p.lines {
        o.push(row(x, lc));
    }
    if run && let Some(last) = o.last_mut() {
        last.push(t(" ", "cur"));
    }
    if let Some(n) = &p.note {
        o.extend(para(vec![sp(2)], n, w, "d", None));
    }
    if p.selected {
        o.push(keys("ctrl+o full log|f follow|ctrl+b background", w, 2));
    }
    out(o)
}

// ── 19 · task ───────────────────────────────────────────────────────────────

/// A task item.
#[derive(Clone, Debug, Deserialize)]
pub struct TaskItemV {
    /// What it is.
    pub text: String,
    /// `pending`, `active`, `done`, `failed`, `skipped`.
    #[serde(default = "pending")]
    pub state: String,
    /// A dim note after it.
    #[serde(default)]
    pub note: Option<String>,
}

fn pending() -> String {
    "pending".into()
}

/// A checklist.
#[derive(Clone, Debug, Deserialize)]
pub struct TaskView {
    /// Its items.
    #[serde(default)]
    pub items: Vec<TaskItemV>,
    /// The cursor.
    #[serde(default)]
    pub selected: Option<usize>,
    /// While working: `working · 8s`.
    #[serde(default)]
    pub working: Option<String>,
}

/// A task's mark.
#[must_use]
pub fn tick(state: &str, m: bool) -> Seg {
    if m {
        match state {
            "done" => t("[x]", "i"),
            "active" => t("[>]", "b"),
            "failed" => t("[!]", "b"),
            "skipped" => t("[-]", "d"),
            _ => t("[ ]", "d"),
        }
    } else {
        match state {
            "done" => t("✓", "ok"),
            "active" => t("◼", "ac"),
            "failed" => t("✗", "er"),
            "skipped" => t("–", "dd"),
            _ => t("○", "dd"),
        }
    }
}

/// A task row: mark, text, note.
#[must_use]
pub fn task_row(it: &TaskItemV, w: usize, m: bool) -> Line {
    let c = match it.state.as_str() {
        "active" => "b",
        "done" => "d",
        "skipped" => "dd",
        "failed" => "er",
        _ => "i",
    };
    let mut l = vec![tick(&it.state, m), t(format!(" {}", it.text), c)];
    if let Some(n) = it.note.as_deref().filter(|n| !n.is_empty()) {
        l.push(t(format!("  {n}"), "d"));
    }
    fit(l, w)
}

/// `Tasks n/m` and the items, ticking in place.
#[must_use]
pub fn task(p: &TaskView, w: usize, m: bool) -> Vec<Item> {
    let done = p.items.iter().filter(|i| i.state == "done").count();
    let mut o = vec![fit(
        vec![
            t("Tasks ", "b"),
            t(format!("{done}/{}", p.items.len()), "d"),
        ],
        w,
    )];
    if p.items.is_empty() {
        o.push(vec![
            sp(2),
            t("no tasks yet · the agent adds them as it plans", "d"),
        ]);
        return out(o);
    }
    for (i, it) in p.items.iter().enumerate() {
        let mut r = vec![sp(2)];
        r.extend(task_row(it, w - 2, m));
        o.push(if p.selected == Some(i) { sel(r) } else { r });
    }
    if let Some(x) = &p.working {
        o.push(vec![sp(4), spin("ac"), t(format!(" {x}"), "d")]);
    }
    out(o)
}

// ── 20 · question ───────────────────────────────────────────────────────────

/// A choice.
#[derive(Clone, Debug, Deserialize)]
pub struct ChoiceV {
    /// What it says.
    pub label: String,
    /// `default`, or another dim word after it.
    #[serde(default)]
    pub hint: Option<String>,
}

/// How a question was answered, once it was.
#[derive(Clone, Debug, Deserialize)]
pub struct Answered {
    /// The question, short.
    pub prompt: String,
    /// The answer.
    pub answer: String,
    /// By whom or why.
    #[serde(default)]
    pub note: Option<String>,
}

/// A question.
#[derive(Clone, Debug, Deserialize)]
pub struct QuestionView {
    /// What is asked.
    pub prompt: String,
    /// The choices; none means type the answer.
    #[serde(default)]
    pub choices: Vec<ChoiceV>,
    /// The cursor.
    #[serde(default)]
    pub selected: usize,
    /// A countdown on the default: `enter picks "Yes, push" in 24s`.
    #[serde(default)]
    pub countdown: Option<String>,
    /// What was wrong with the answer.
    #[serde(default)]
    pub error: Option<String>,
    /// Once answered.
    #[serde(default)]
    pub answered: Option<Answered>,
}

/// `? prompt`, numbered choices, the default named.
#[must_use]
pub fn question(p: &QuestionView, w: usize, m: bool) -> Vec<Item> {
    if let Some(a) = &p.answered {
        return out(vec![fit(
            vec![
                g(m, "✓", "done", "ok"),
                t(format!(" {} ", a.prompt), "d"),
                t(&a.answer, "i"),
                t(
                    a.note
                        .as_deref()
                        .map(|n| format!("  · {n}"))
                        .unwrap_or_default(),
                    "d",
                ),
            ],
            w,
        )]);
    }
    let q = fit(vec![t("? ", "b ac"), t(&p.prompt, "b")], w);
    if p.choices.is_empty() {
        return out(vec![
            q,
            vec![sp(2), t("type an answer in the input below", "d")],
        ]);
    }
    let mut o = vec![q];
    for (i, c) in p.choices.iter().enumerate() {
        let on = i == p.selected;
        let mut l = vec![
            sp(2),
            t(if on { "❯ " } else { "  " }, if on { "ac" } else { "" }),
            t(format!("{}. ", i + 1), "d"),
            t(&c.label, if on { "b" } else { "i" }),
        ];
        if let Some(h) = c.hint.as_deref().filter(|h| !h.is_empty()) {
            l.push(t(format!("  {h}"), "d"));
        }
        let l = fit(l, w);
        o.push(if on { sel(l) } else { l });
    }
    if let Some(c) = &p.countdown {
        o.push(vec![sp(4), t(c, "d")]);
    }
    if let Some(e) = &p.error {
        o.push(vec![
            sp(2),
            g(m, "✗", "error", "er"),
            t(format!(" {e}"), "er"),
        ]);
    }
    out(o)
}

// ── 21 · form ───────────────────────────────────────────────────────────────

/// An option of a select or multi-select field.
#[derive(Clone, Debug, Deserialize)]
pub struct Opt {
    /// What it says.
    pub label: String,
    /// Chosen.
    #[serde(default)]
    pub on: bool,
}

/// A form field.
#[derive(Clone, Debug, Deserialize)]
pub struct FieldV {
    /// Its label.
    pub label: String,
    /// `text`, `secret`, `select`, `multi`, `confirm`.
    #[serde(default = "text_kind")]
    pub kind: String,
    /// Its value (a secret's raw value; masked when drawn).
    #[serde(default)]
    pub value: String,
    /// The options of a `multi` or `confirm` field.
    #[serde(default)]
    pub options: Vec<Opt>,
    /// What the empty field says.
    #[serde(default)]
    pub placeholder: String,
    /// The value in the sequential fallback, when it differs.
    #[serde(default)]
    pub short: Option<String>,
    /// What is wrong with it.
    #[serde(default)]
    pub error: Option<String>,
}

fn text_kind() -> String {
    "text".into()
}

/// A form.
#[derive(Clone, Debug, Deserialize)]
pub struct FormView {
    /// The fields.
    pub fields: Vec<FieldV>,
    /// The focused field.
    #[serde(default)]
    pub focused: Option<usize>,
    /// `editing`, `saving`, `disabled`, `sequential`.
    #[serde(default = "editing")]
    pub state: String,
    /// The submit label.
    #[serde(default = "save")]
    pub submit: String,
    /// While saving: what.
    #[serde(default)]
    pub busy: Option<String>,
    /// Why it is disabled.
    #[serde(default)]
    pub reason: Option<String>,
}

fn editing() -> String {
    "editing".into()
}

fn save() -> String {
    "Save".into()
}

/// A secret, masked: a fixed run of dots and the last four.
#[must_use]
pub fn mask(v: &str, dots: usize) -> String {
    let n = v.chars().count();
    let tail: String = v.chars().skip(n.saturating_sub(4)).collect();
    "•".repeat(dots) + &tail
}

fn field_value(f: &FieldV, m: bool) -> String {
    match f.kind.as_str() {
        "secret" if !f.value.is_empty() => mask(&f.value, 12),
        "select" => format!("{} ▾", f.value),
        "multi" => {
            let parts: Vec<String> = f
                .options
                .iter()
                .map(|o| {
                    if m {
                        format!("[{}] {}", if o.on { "x" } else { " " }, o.label)
                    } else {
                        format!("{} {}", if o.on { "■" } else { "□" }, o.label)
                    }
                })
                .collect();
            parts.join(if m { " " } else { "  " })
        }
        "confirm" => {
            let parts: Vec<String> = f
                .options
                .iter()
                .map(|o| {
                    if m {
                        format!("({}) {}", if o.on { "•" } else { " " }, o.label)
                    } else {
                        format!("{} {}", if o.on { "●" } else { "○" }, o.label)
                    }
                })
                .collect();
            parts.join(if m { " " } else { "  " })
        }
        _ => f.value.clone(),
    }
}

/// Every field at once (a label column at ≥60 columns, stacked below), or one
/// question per line in the sequential fallback.
#[must_use]
pub fn form(p: &FormView, w: usize, m: bool) -> Vec<Item> {
    out(form_lines(p, w, m, true))
}

/// [`form`] as lines; `submit` false leaves the submit row off (the dock
/// shows the input instead).
#[must_use]
pub fn form_lines(p: &FormView, w: usize, m: bool, submit: bool) -> Vec<Line> {
    if p.state == "sequential" {
        let n = p.focused.unwrap_or(p.fields.len());
        return p
            .fields
            .iter()
            .take(n + 1)
            .enumerate()
            .map(|(i, f)| {
                let mut l = vec![t("? ", "b ac"), t(format!("{} ", f.label), "b")];
                if i < n {
                    let v = if f.kind == "secret" {
                        mask(&f.value, 8)
                    } else {
                        f.short.clone().unwrap_or_else(|| f.value.clone())
                    };
                    l.push(t(v, "i"));
                } else {
                    l.push(t(
                        format!("({}) ", f.short.as_deref().unwrap_or(&f.value)),
                        "d",
                    ));
                    l.push(t(" ", "cur"));
                }
                l
            })
            .collect();
    }
    let wide = w >= 60;
    let lw = 14;
    let dis = p.state == "disabled";
    let mut o = Vec::new();
    for (i, f) in p.fields.iter().enumerate() {
        let on = p.focused == Some(i) && !dis;
        let v = field_value(f, m);
        let shown = if v.is_empty() {
            f.placeholder.clone()
        } else {
            v.clone()
        };
        let vc = if dis {
            "dd"
        } else if v.is_empty() {
            "d"
        } else {
            "i"
        };
        let arrow = t(if on { "❯ " } else { "  " }, if on { "ac" } else { "" });
        if wide {
            let mut r = vec![
                arrow,
                t(ps(&f.label, lw), if on { "b" } else { "d" }),
                t(shown, vc),
            ];
            if on && p.state != "saving" {
                r.push(t(" ", "cur"));
            }
            let r = fit(r, w);
            o.push(if on { sel(r) } else { r });
        } else {
            o.push(fit(vec![arrow, t(&f.label, if on { "b" } else { "d" })], w));
            let r = fit(vec![sp(4), t(shown, vc)], w);
            o.push(if on { sel(r) } else { r });
        }
        if let Some(e) = &f.error {
            o.extend(err_para(
                e,
                w,
                m,
                vec![sp(if wide { lw as isize + 2 } else { 4 })],
            ));
        }
    }
    if submit {
        o.push(if p.state == "saving" {
            vec![
                sp(2),
                spin("lv"),
                t(format!(" {}", p.busy.as_deref().unwrap_or("")), "d"),
            ]
        } else {
            vec![
                sp(2),
                t(format!("[ {} ]", p.submit), if dis { "dd" } else { "b" }),
                if dis {
                    t(format!("  {}", p.reason.as_deref().unwrap_or("")), "d")
                } else {
                    sp(0)
                },
            ]
        });
    }
    o
}

// ── 22 · stack / section ────────────────────────────────────────────────────

/// A titled group of calls.
#[derive(Clone, Debug, Deserialize)]
pub struct StackView {
    /// The section's title.
    pub title: String,
    /// `2 calls`.
    #[serde(default)]
    pub count: Option<String>,
    /// What it holds.
    #[serde(default)]
    pub blocks: Vec<Block>,
}

/// A rule with the title, then the calls under it.
#[must_use]
pub fn stack(p: &StackView, w: usize, m: bool) -> Vec<Item> {
    let mut o = vec![rule(
        w,
        Some(vec![t(&p.title, "b")]),
        p.count.as_ref().map(|c| vec![t(c, "d")]),
        "dd",
        '─',
    )];
    if p.blocks.is_empty() {
        o.push(vec![sp(2), t("no calls yet", "d")]);
    } else {
        o.extend(blocks(&p.blocks, w, m));
    }
    out(o)
}

// ── 23 · list ───────────────────────────────────────────────────────────────

/// A list item.
#[derive(Clone, Debug, Deserialize)]
pub struct ListItemV {
    /// What it is.
    pub label: String,
    /// A dim column after it; for a disabled item, why.
    #[serde(default)]
    pub detail: String,
    /// Shown, dim, skipped by the cursor.
    #[serde(default)]
    pub disabled: bool,
}

/// A navigable list.
#[derive(Clone, Debug, Deserialize)]
pub struct ListView {
    /// The items.
    #[serde(default)]
    pub items: Vec<ListItemV>,
    /// The cursor.
    #[serde(default)]
    pub selected: usize,
    /// `ready`, `loading`, `empty`, `error`, `disabled`.
    #[serde(default = "super::chrome_ready")]
    pub state: String,
    /// While loading or empty: what.
    #[serde(default)]
    pub note: Option<String>,
    /// What failed.
    #[serde(default)]
    pub error: Option<String>,
}

/// `❯` and a band on the cursor; disabled rows dim with their reason.
#[must_use]
pub fn list(p: &ListView, w: usize, m: bool) -> Vec<Item> {
    if p.state == "empty" {
        return out(vec![vec![sp(2), t(p.note.as_deref().unwrap_or(""), "d")]]);
    }
    let dis_all = p.state == "disabled";
    let lw = if w >= 60 { 16 } else { 13 };
    let mut o: Vec<Line> = p
        .items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let on = i == p.selected && !it.disabled && !dis_all;
            let off = it.disabled || dis_all;
            let l = fit(
                vec![
                    t(if on { "❯ " } else { "  " }, if on { "ac" } else { "" }),
                    t(
                        ps(&it.label, lw),
                        if off {
                            "dd"
                        } else if on {
                            "b"
                        } else {
                            "i"
                        },
                    ),
                    t(&it.detail, if off { "dd" } else { "d" }),
                ],
                w,
            );
            if on { sel(l) } else { l }
        })
        .collect();
    match p.state.as_str() {
        "loading" => o.push(vec![
            sp(2),
            spin("d"),
            t(format!(" {}", p.note.as_deref().unwrap_or("")), "d"),
        ]),
        "error" => o.extend(err_para(
            p.error.as_deref().unwrap_or(""),
            w,
            m,
            vec![sp(2)],
        )),
        _ => {}
    }
    out(o)
}

// ── 24 · button ─────────────────────────────────────────────────────────────

/// A button.
#[derive(Clone, Debug, Deserialize)]
pub struct ButtonV {
    /// What it says.
    pub label: String,
    /// The primary action: bold.
    #[serde(default)]
    pub primary: bool,
    /// While pressed: what it says instead.
    #[serde(default)]
    pub busy: Option<String>,
    /// Cannot be pressed.
    #[serde(default)]
    pub disabled: bool,
}

/// A row of buttons.
#[derive(Clone, Debug, Deserialize)]
pub struct ButtonView {
    /// The buttons.
    pub buttons: Vec<ButtonV>,
    /// The focused one.
    #[serde(default)]
    pub focused: Option<usize>,
    /// The one working.
    #[serde(default)]
    pub pressed: Option<usize>,
    /// What failed.
    #[serde(default)]
    pub error: Option<String>,
    /// Why one is disabled.
    #[serde(default)]
    pub note: Option<String>,
}

/// `[ Label ]`s; focus fills one with the accent.
#[must_use]
pub fn button(p: &ButtonView, w: usize, m: bool) -> Vec<Item> {
    let mut l = Vec::new();
    for (i, b) in p.buttons.iter().enumerate() {
        if i > 0 {
            l.push(sp(2));
        }
        if p.focused == Some(i) {
            l.push(t(format!("[ {} ]", b.label), "btn"));
        } else if p.pressed == Some(i) {
            l.extend([
                t("[ ", "dd"),
                spin("ac"),
                t(format!(" {} ", b.busy.as_deref().unwrap_or("")), "d"),
                t(" ]", "dd"),
            ]);
        } else {
            let c = if b.disabled {
                "dd"
            } else if b.primary {
                "b"
            } else {
                "i"
            };
            l.extend([t("[ ", "dd"), t(&b.label, c), t(" ]", "dd")]);
        }
    }
    let mut o = vec![fit(l, w)];
    if let Some(e) = &p.error {
        o.extend(err_para(e, w, m, vec![]));
    } else if let Some(n) = &p.note {
        o.push(vec![t(n, "d")]);
    }
    out(o)
}

// ── 25 · command ────────────────────────────────────────────────────────────

/// An output line: text and class.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum OutLine {
    /// Plain, in the default class.
    Plain(String),
    /// With a class.
    Styled(String, String),
}

impl OutLine {
    fn parts(&self, dflt: &str) -> (String, String) {
        match self {
            OutLine::Plain(x) => (x.clone(), dflt.to_owned()),
            OutLine::Styled(x, c) => (x.clone(), c.clone()),
        }
    }
}

/// A shell line.
#[derive(Clone, Debug, Deserialize)]
pub struct CommandView {
    /// What runs.
    pub cmd: String,
    /// `running`, `ok`, `error`, `blocked`.
    #[serde(default = "running")]
    pub state: String,
    /// The right side: `2.1s`, `exit 0 · 2.4s`.
    #[serde(default)]
    pub status: String,
    /// The output tail.
    #[serde(default)]
    pub output: Vec<OutLine>,
    /// Why it is blocked, what to do.
    #[serde(default)]
    pub note: Option<String>,
    /// The cursor is on it.
    #[serde(default)]
    pub selected: bool,
}

/// `$ command`, the output tail, exit status and time.
#[must_use]
pub fn command(p: &CommandView, w: usize, m: bool) -> Vec<Item> {
    let st = match p.state.as_str() {
        "running" => vec![spin("lv"), t(format!(" {}", p.status), "lv")],
        "error" => vec![g(m, "✗", "exit 1", "er"), t(format!(" {}", p.status), "er")],
        "blocked" => vec![t(&p.status, "d")],
        _ => vec![g(m, "✓", "exit 0", "ok"), t(format!(" {}", p.status), "d")],
    };
    let mut hd = lr(vec![t("$ ", "d"), t(&p.cmd, "b")], st, w, true);
    if p.selected {
        hd = sel(hd);
    }
    let mut o = vec![hd];
    if let Some(n) = &p.note {
        o.extend(para(vec![sp(2)], n, w, "d", None));
        return out(o);
    }
    if p.output.is_empty() {
        o.push(fit(vec![t("  ", ""), t("(no output)", "d")], w));
    }
    let run = p.state == "running";
    for (i, x) in p.output.iter().enumerate() {
        let (text, c) = x.parts("d2");
        if run && i + 1 == p.output.len() {
            o.push(vec![sp(2), t(text, &c), t(" ", "cur")]);
        } else {
            o.push(fit(vec![t("  ", ""), t(text, &c)], w));
        }
    }
    if p.selected {
        o.push(keys("ctrl+o full output|r rerun|c copy", w, 2));
    }
    out(o)
}

// ── 26 · collapsible ────────────────────────────────────────────────────────

/// A titled group that opens and closes.
#[derive(Clone, Debug, Deserialize)]
pub struct CollapsibleView {
    /// The title.
    pub title: String,
    /// `48 lines`.
    #[serde(default)]
    pub count: String,
    /// Open.
    #[serde(default)]
    pub open: bool,
    /// `ready`, `loading`, `empty`, `error`, `disabled`.
    #[serde(default = "super::chrome_ready")]
    pub state: String,
    /// The body's rows.
    #[serde(default)]
    pub body: Vec<OutLine>,
    /// What failed; why it is disabled.
    #[serde(default)]
    pub note: Option<String>,
    /// The cursor is on it.
    #[serde(default)]
    pub selected: bool,
}

/// `▸ Title  count`, one row closed.
#[must_use]
pub fn collapsible(p: &CollapsibleView, w: usize, m: bool) -> Vec<Item> {
    let o = match p.state.as_str() {
        "loading" => vec![fit(
            vec![
                t("▾ ", "d"),
                t(&p.title, "i"),
                t("  ", ""),
                spin("d"),
                t(" loading", "d"),
            ],
            w,
        )],
        "empty" => vec![fit(
            vec![t("▸ ", "dd"), t(&p.title, "d"), t("  empty", "d")],
            w,
        )],
        "error" => {
            let mut o = vec![fit(vec![t("▾ ", "d"), t(&p.title, "i")], w)];
            o.extend(err_para(p.note.as_deref().unwrap_or(""), w, m, vec![sp(2)]));
            o
        }
        "disabled" => vec![fit(
            vec![
                t("▸ ", "dd"),
                t(&p.title, "dd"),
                t(format!("  {}", p.note.as_deref().unwrap_or("")), "d"),
            ],
            w,
        )],
        _ => {
            let mut hd = fit(
                vec![
                    t(if p.open { "▾ " } else { "▸ " }, "d"),
                    t(&p.title, "i"),
                    t(format!("  {}", p.count), "d"),
                ],
                w,
            );
            if p.selected {
                hd = sel(hd);
            }
            let mut o = vec![hd];
            if p.open {
                for x in &p.body {
                    let (text, c) = x.parts("d2");
                    o.push(vec![t("│ ", "dd"), t(text, &c)]);
                }
            }
            o
        }
    };
    out(o)
}

// ── 27 · custom ─────────────────────────────────────────────────────────────

/// An extension's node, drawn by its fallback.
#[derive(Clone, Debug, Deserialize)]
pub struct CustomView {
    /// Its namespace: `linear.issue`.
    pub ns: String,
    /// The fallback rows the extension supplied.
    #[serde(default)]
    pub fallback: Vec<Runs>,
    /// Without a fallback: its props, as `key value`.
    #[serde(default)]
    pub props: Vec<(String, String)>,
    /// `fallback`, `loading`, `error`, `disabled`.
    #[serde(default = "fallback")]
    pub state: String,
    /// What the extension is doing, what failed, or why it is off.
    #[serde(default)]
    pub note: Option<String>,
    /// The cursor is on it: its keys.
    #[serde(default)]
    pub keys: Option<String>,
}

fn fallback() -> String {
    "fallback".into()
}

/// A dashed box titled with the namespace.
#[must_use]
pub fn custom(p: &CustomView, w: usize, m: bool) -> Vec<Item> {
    let focused = p.keys.is_some();
    let c = if focused {
        if m { "i" } else { "ac" }
    } else if p.state == "error" {
        "er"
    } else {
        "dd"
    };
    let mut body: Vec<Line> = if p.fallback.is_empty() {
        let mut b: Vec<Line> = p
            .props
            .iter()
            .map(|(k, v)| vec![t(format!("{k} "), "d"), t(v, "i")])
            .collect();
        b.push(vec![t("(no fallback supplied · showing props)", "d")]);
        b
    } else {
        p.fallback.iter().map(runs).collect()
    };
    let note = p.note.as_deref().unwrap_or("");
    match p.state.as_str() {
        "loading" => body.push(vec![spin("d"), t(format!(" {note}"), "d")]),
        "error" => body.extend(err_para(note, w - 4, m, vec![])),
        "disabled" => body.push(vec![t(note, "d")]),
        _ => {}
    }
    if let Some(k) = &p.keys {
        body.push(keys(k, w - 4, 0));
    }
    out(boxed(
        body,
        w,
        &BoxOpts {
            k: BoxKind::Dashed,
            t: Some(vec![t(&p.ns, "d")]),
            r: Some(vec![t("ext", "d")]),
            c: c.into(),
            ..Default::default()
        },
    ))
}
