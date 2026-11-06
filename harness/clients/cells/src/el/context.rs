//! List 2 · Context, cost & model: the context meter, `/context`, `/cost`,
//! the model picker, the compaction marker.

use serde::Deserialize;

use crate::{
    Col, Item, Line, TRow, TableOpts, chars, fit, flow, lr, para, pr, ps, rule, sel, sp, spin, t,
    table,
};

use super::chrome::{FooterView, footer_lines};
use super::content::CellV;
use super::{arrow, err_lines, out, ov, warn_lines};

// ── L2·17 · Context-window meter ────────────────────────────────────────────

/// A row over the footer: a warning, work in progress, or a failure.
#[derive(Clone, Debug, Deserialize)]
pub struct Notice {
    /// `warn`, `busy`, `error`.
    pub kind: String,
    /// What it says.
    pub text: String,
}

/// Draw a notice row.
#[must_use]
pub fn notice_lines(n: &Notice, w: usize, m: bool) -> Vec<Line> {
    match n.kind.as_str() {
        "busy" => vec![fit(vec![spin("ac"), t(format!(" {}", n.text), "d")], w)],
        "error" => err_lines(&n.text, w, m),
        _ => warn_lines(&n.text, w, m, "warn"),
    }
}

/// The footer's meter, and the notice above it near the limit.
#[derive(Clone, Debug, Deserialize)]
pub struct CtxMeterView {
    /// The footer.
    pub footer: FooterView,
    /// The notice, near the limit or while compacting.
    #[serde(default)]
    pub notice: Option<Notice>,
}

/// 10 cells in the footer; a notice row at 90%, compaction at 95%.
#[must_use]
pub fn ctxmeter(p: &CtxMeterView, w: usize, m: bool) -> Vec<Item> {
    let mut o = p
        .notice
        .as_ref()
        .map(|n| notice_lines(n, w, m))
        .unwrap_or_default();
    o.extend(footer_lines(&p.footer, w, m));
    out(o)
}

// ── L2·18 · Context breakdown ───────────────────────────────────────────────

/// A labelled row under an element: `focus  keep the webhook retry`.
#[derive(Clone, Debug, Deserialize)]
pub struct Detail {
    /// `focus`, `loaded`, `compaction`.
    pub label: String,
    /// What it says.
    pub text: String,
}

/// A share of the context window.
#[derive(Clone, Debug, Deserialize)]
pub struct Part {
    /// `system`, `tools`, `memory`, `messages`, `free`.
    pub label: String,
    /// Its letter in mono: `S`, `T`, `M`, `H`, `·`.
    pub letter: String,
    /// Its class in colour.
    pub class: String,
    /// Thousands of tokens.
    pub k: f64,
}

/// `/context`.
#[derive(Clone, Debug, Deserialize)]
pub struct ContextView {
    /// The model and how full: `claude-opus-4.1 · 62% used`.
    pub title: String,
    /// The shares, in order; the last is what is free.
    pub parts: Vec<Part>,
    /// `124.0k / 200k`.
    pub total: String,
    /// The window, thousands of tokens.
    #[serde(default = "two_hundred")]
    pub limit_k: f64,
    /// `ready`, `loading`, `error`.
    #[serde(default = "super::chrome_ready")]
    pub state: String,
    /// What failed.
    #[serde(default)]
    pub error: Option<String>,
    /// Cells filled before the rest reads free (a fresh session).
    #[serde(default)]
    pub filled: Option<usize>,
    /// What the grid cannot say: what is loaded, cleared, who answers the top.
    #[serde(default)]
    pub details: Vec<Detail>,
}

fn two_hundred() -> f64 {
    200.0
}

/// A grid of 100 cells, coloured (or lettered) by share, and its legend.
#[must_use]
pub fn context(p: &ContextView, w: usize, m: bool) -> Vec<Item> {
    let hd = fit(vec![t("Context ", "b"), t(&p.title, "d")], w);
    match p.state.as_str() {
        "loading" => return out(vec![hd, vec![spin("d"), t(" counting tokens…", "d")]]),
        "error" => {
            let mut o = vec![hd];
            o.extend(err_lines(p.error.as_deref().unwrap_or(""), w, m));
            return out(o);
        }
        _ => {}
    }
    let wide = w >= 64;
    let (cols, cell_w, n) = (
        if wide { 20 } else { 18 },
        if wide { 2 } else { 1 },
        100usize,
    );
    let per = p.limit_k / n as f64;
    let mut seq: Vec<(String, String)> = Vec::new();
    for x in &p.parts {
        for _ in 0..((x.k / per).round() as usize) {
            seq.push((x.letter.clone(), x.class.clone()));
        }
    }
    seq.truncate(n);
    while seq.len() < n {
        seq.push(("·".into(), "dd".into()));
    }
    if let Some(f) = p.filled {
        for x in seq.iter_mut().skip(f) {
            *x = ("·".into(), "dd".into());
        }
    }
    let pad_c = if cell_w > 1 { " " } else { "" };
    let grid: Vec<Line> = seq
        .chunks(cols)
        .map(|row| {
            row.iter()
                .map(|(l, c)| {
                    if m {
                        t(format!("{l}{pad_c}"), if l == "·" { "d" } else { "i" })
                    } else {
                        t(format!("■{pad_c}"), c)
                    }
                })
                .collect()
        })
        .collect();
    // Longer names than the board's first five take their own width.
    let longest = p.parts.iter().map(|x| chars(&x.label)).max().unwrap_or(0);
    let lw = match (longest <= 9, wide) {
        (true, _) => 9,
        (false, true) => longest,
        (false, false) => longest + 2,
    };
    let mut leg: Vec<Line> = p
        .parts
        .iter()
        .map(|x| {
            vec![
                if m {
                    t(&x.letter, "b")
                } else {
                    t("■", &x.class)
                },
                t(format!(" {}", ps(&x.label, lw)), "i"),
                t(pr(&format!("{:.1}k", x.k), 7), "d"),
            ]
        })
        .collect();
    // With details the title carries the total (board H2-Context-18, by part).
    if p.details.is_empty() {
        leg.push(vec![t("  total  ", "d"), t(&p.total, "i")]);
    }
    let mut o = vec![hd, vec![]];
    if wide {
        let rows = grid.len();
        for (i, g) in grid.into_iter().enumerate() {
            let mut l = g;
            l.push(sp(3));
            if let Some(x) = leg.get(i) {
                l.extend(x.clone());
            }
            o.push(l);
        }
        // Parts past the grid's rows stay in the legend's column.
        for x in leg
            .iter()
            .skip(rows)
            .take(p.parts.len().saturating_sub(rows))
        {
            let mut l = vec![sp((cols * cell_w + 3) as isize)];
            l.extend(x.clone());
            o.push(l);
        }
    } else {
        o.extend(grid);
        o.push(vec![]);
        o.extend(leg.into_iter().map(|l| fit(l, w)));
    }
    if !p.details.is_empty() {
        o.push(vec![]);
        let dw = p
            .details
            .iter()
            .map(|d| chars(&d.label) + 2)
            .fold(14, usize::max);
        for d in &p.details {
            o.extend(para(vec![t(ps(&d.label, dw), "d")], &d.text, w, "i", None));
        }
    }
    out(o)
}

// ── L2·19 · Cost / usage ────────────────────────────────────────────────────

/// `/cost`.
#[derive(Clone, Debug, Deserialize)]
pub struct CostView {
    /// Per turn: turn, model, tokens, cost (`—` when unknown).
    #[serde(default)]
    pub turns: Vec<Vec<CellV>>,
    /// Per model: model, tokens, cost.
    #[serde(default)]
    pub models: Vec<Vec<CellV>>,
    /// `1h 12m · 31.9k tok`.
    #[serde(default)]
    pub session: String,
    /// `$0.33`, or `≥ $0.33` when a price is missing.
    #[serde(default)]
    pub total: String,
    /// The turn under the cursor.
    #[serde(default)]
    pub selected: Option<usize>,
    /// `ready`, `loading`, `empty`.
    #[serde(default = "super::chrome_ready")]
    pub state: String,
    /// A price that is missing, and what to do.
    #[serde(default)]
    pub warn: Option<String>,
}

fn cost_cols() -> Vec<Col> {
    vec![
        Col {
            h: "turn".into(),
            w: 22,
            flex: true,
            ..Default::default()
        },
        Col {
            h: "model".into(),
            w: 10,
            p: 2,
            ..Default::default()
        },
        Col {
            h: "tokens".into(),
            w: 7,
            right: true,
            ..Default::default()
        },
        Col {
            h: "cost".into(),
            w: 6,
            right: true,
            ..Default::default()
        },
    ]
}

fn trows(rows: &[Vec<CellV>]) -> Vec<TRow> {
    rows.iter()
        .map(|r| TRow {
            c: r.iter()
                .map(|c| match c {
                    CellV::Plain(x) => (x.clone(), None),
                    CellV::Styled(x, k) => (x.clone(), Some(k.clone())),
                })
                .collect(),
            ..Default::default()
        })
        .collect()
}

/// Per turn, per model, session total; unknown prices read `—`.
#[must_use]
pub fn cost(p: &CostView, w: usize, m: bool) -> Vec<Item> {
    match p.state.as_str() {
        "empty" => {
            return out(vec![
                fit(vec![t("Usage", "b"), t("  this session", "d")], w),
                vec![sp(2), t("no turns yet · — tok · $ —", "d")],
            ]);
        }
        "loading" => {
            return out(vec![
                fit(vec![t("Usage", "b")], w),
                vec![spin("d"), t(" fetching prices…", "d")],
            ]);
        }
        _ => {}
    }
    let cols = cost_cols();
    let mut o = vec![fit(vec![t("Usage", "b"), t("  per turn", "d")], w)];
    o.extend(table(
        &cols,
        &trows(&p.turns),
        w,
        &TableOpts {
            sel: p.selected,
            ..Default::default()
        },
    ));
    o.push(vec![]);
    o.push(fit(vec![t("per model", "d")], w));
    o.extend(table(
        &cols,
        &trows(&p.models),
        w,
        &TableOpts {
            no_head: true,
            ..Default::default()
        },
    ));
    o.push(vec![]);
    o.push(lr(
        vec![t("session", "b"), t(format!("  {}", p.session), "d")],
        vec![t(&p.total, "b")],
        w,
        true,
    ));
    if let Some(x) = &p.warn {
        o.extend(warn_lines(x, w, m, "warn"));
    }
    out(o)
}

// ── L2·20 · Model picker ────────────────────────────────────────────────────

/// A model.
#[derive(Clone, Debug, Deserialize)]
pub struct ModelRow {
    /// Its id.
    pub id: String,
    /// Capabilities as letters: `T` tools, `V` vision, `R` reasoning.
    #[serde(default)]
    pub caps: String,
    /// Its context window.
    #[serde(default)]
    pub ctx: String,
    /// Price in/out per Mtok, or `sub`.
    #[serde(default)]
    pub price: String,
    /// Blocked, with why.
    #[serde(default)]
    pub blocked: Option<String>,
    /// A dim word after it: `in use`, `not on the server yet`.
    #[serde(default)]
    pub note: Option<String>,
}

/// A provider and its models.
#[derive(Clone, Debug, Deserialize)]
pub struct ModelGroup {
    /// The provider.
    pub provider: String,
    /// Signed in how, or what to do.
    pub status: String,
    /// The status needs attention (not signed in).
    #[serde(default)]
    pub attention: bool,
    /// Its models.
    #[serde(default)]
    pub models: Vec<ModelRow>,
    /// Its models still loading: what.
    #[serde(default)]
    pub loading: Option<String>,
}

/// `/model`.
#[derive(Clone, Debug, Deserialize)]
pub struct ModelsView {
    /// Providers, in order.
    #[serde(default)]
    pub groups: Vec<ModelGroup>,
    /// The cursor, counting models across groups.
    #[serde(default)]
    pub selected: usize,
    /// The effort row: which of low, medium, high.
    #[serde(default)]
    pub effort: Option<usize>,
    /// What failed.
    #[serde(default)]
    pub error: Option<String>,
}

/// Grouped by provider, capabilities as letters, an effort row under it.
#[must_use]
pub fn models(p: &ModelsView, w: usize, m: bool) -> Vec<Item> {
    if p.groups.is_empty() {
        return out(ov(
            vec![
                vec![t("no providers signed in", "i")],
                vec![t("/providers to sign in, or run Ollama locally", "d")],
            ],
            w,
            m,
            "Models",
            None,
        ));
    }
    let wide = w >= 64;
    let mut rows: Vec<Line> = Vec::new();
    let mut k = 0;
    for grp in &p.groups {
        rows.push(fit(
            vec![
                t(&grp.provider, "b"),
                t(
                    format!("  {}", grp.status),
                    if grp.attention { "at" } else { "d" },
                ),
            ],
            w - 4,
        ));
        if let Some(x) = &grp.loading {
            rows.push(vec![spin("d"), t(format!(" {x}"), "d")]);
        }
        for md in &grp.models {
            let on = k == p.selected;
            let dis = md.blocked.is_some();
            let mut l = vec![
                arrow(on),
                t(
                    ps(&md.id, if wide { 20 } else { 17 }),
                    if dis {
                        "dd"
                    } else if on {
                        "b"
                    } else {
                        "i"
                    },
                ),
            ];
            if wide {
                l.extend([
                    t(ps(&md.caps, 5), "d"),
                    t(pr(&md.ctx, 5), "d"),
                    t(pr(&md.price, 9), "d"),
                ]);
            } else {
                l.push(t(&md.caps, "d"));
            }
            if let Some(b) = &md.blocked {
                l.push(t(format!("  {b}"), "d"));
            }
            if let Some(n) = &md.note {
                l.push(t(format!("  {n}"), if n == "in use" { "ok" } else { "d" }));
            }
            rows.push(if on { sel(l) } else { l });
            k += 1;
        }
    }
    if let Some(e) = &p.error {
        rows.push(vec![]);
        rows.extend(err_lines(e, w - 4, m));
    }
    if let Some(e) = p.effort {
        let mut l = vec![t("effort ", "d")];
        for (i, x) in ["low", "medium", "high"].into_iter().enumerate() {
            let on = i == e;
            l.push(t(
                match (on, m) {
                    (true, true) => "(•) ",
                    (true, false) => "● ",
                    (false, true) => "( ) ",
                    (false, false) => "○ ",
                },
                if on { "ac" } else { "dd" },
            ));
            l.push(t(format!("{x}  "), if on { "b" } else { "d" }));
        }
        rows.push(vec![]);
        rows.push(l);
    }
    out(ov(
        rows,
        w,
        m,
        "Models",
        Some("T tools · V vision · R reasoning"),
    ))
}

// ── L2·21 · Compaction marker ───────────────────────────────────────────────

/// Where history was summarized.
#[derive(Clone, Debug, Deserialize)]
pub struct CompactView {
    /// `done`, `running`, `failed`.
    #[serde(default = "done")]
    pub state: String,
    /// `14 turns · 118k → 2.1k tok`.
    #[serde(default)]
    pub stats: String,
    /// While running: what.
    #[serde(default)]
    pub busy: Option<String>,
    /// The summary the model now sees.
    #[serde(default)]
    pub summary: String,
    /// The summary is shown.
    #[serde(default)]
    pub open: bool,
    /// The cursor is on it.
    #[serde(default)]
    pub selected: bool,
    /// What happened instead, and what to do.
    #[serde(default)]
    pub note: Option<String>,
    /// Who did it (`by you`, `by the agent`, a compactor's name), or who failed
    /// (`my-summariser failed`).
    #[serde(default)]
    pub who: Option<String>,
    /// Rows under the marker: `focus  …`.
    #[serde(default)]
    pub lines: Vec<Detail>,
}

fn done() -> String {
    "done".into()
}

/// A full-width rule in the thread.
#[must_use]
pub fn compaction(p: &CompactView, w: usize, m: bool) -> Vec<Item> {
    let r = |l: Line, c: &str| rule(w, Some(l), None, c, '─');
    let o = match p.state.as_str() {
        "running" => vec![r(
            vec![
                spin("ac"),
                t(format!(" {}", p.busy.as_deref().unwrap_or("")), "d"),
            ],
            "dd",
        )],
        "failed" => {
            let mut o = vec![r(
                vec![
                    crate::g(m, "✗", "error", "er"),
                    t(
                        format!(" {}", p.who.as_deref().unwrap_or("compaction failed")),
                        "er",
                    ),
                ],
                "er",
            )];
            o.extend(para(
                vec![sp(2)],
                p.note.as_deref().unwrap_or(""),
                w,
                "d",
                None,
            ));
            o
        }
        _ => {
            // Named, the marker keeps who and the key below 64 columns, and the
            // stats drop to a row of their own (board H2-Context-21).
            let short = w < 64 && p.who.is_some();
            let mut words: Vec<&str> = p.who.iter().map(String::as_str).collect();
            if !short {
                words.push(&p.stats);
            }
            if !p.open && (w >= 64 || short) {
                words.push("ctrl+o");
            }
            let l = r(
                vec![
                    t(
                        if short {
                            "summarized "
                        } else {
                            "history summarized "
                        },
                        "i",
                    ),
                    t(format!("· {}", words.join(" · ")), "d"),
                ],
                "dd",
            );
            let mut o = vec![if p.selected && !p.open { sel(l) } else { l }];
            if short && !p.stats.is_empty() {
                o.push(vec![sp(2), t(&p.stats, "d")]);
            }
            if p.open {
                o.extend(para(vec![t("  │ ", "dd")], &p.summary, w, "it d", None));
            }
            let lw = p
                .lines
                .iter()
                .map(|d| chars(&d.label) + 2)
                .max()
                .unwrap_or(0);
            for d in &p.lines {
                o.extend(flow(
                    vec![
                        sp(2),
                        t(ps(&d.label, lw), "d"),
                        t(d.text.replace('\n', " "), "i"),
                    ],
                    w,
                ));
            }
            o
        }
    };
    out(o)
}
