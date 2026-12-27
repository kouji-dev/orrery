//! List 1 · Chrome, Tier 1: banner, thread, turn, status pin, reasoning fold,
//! dock, consent bar, input, slash completion, queued messages, footer.

use serde::Deserialize;

use crate::{
    Blk, BoxKind, BoxOpts, Fill, Item, Line, Seg, boxed, center, dim, fit, g, keys, len, lr, pad,
    para, ps, request_rows, rule_d, sel, sp, spin, t, tr_l, wrap,
};

use super::block::{Block, blocks};
use super::{de_flag, out};

fn accent_box(m: bool) -> BoxOpts {
    BoxOpts {
        c: if m { "i".into() } else { "ac".into() },
        k: if m { BoxKind::Heavy } else { BoxKind::Round },
        ..Default::default()
    }
}

/// The input's own box: `› typed▏`, accent (heavy in mono).
pub(crate) fn input_box(row: Line, w: usize, m: bool) -> Vec<Line> {
    boxed(vec![row], w, &accent_box(m))
}

// ── 1 · Banner ──────────────────────────────────────────────────────────────

/// What the banner shows.
#[derive(Clone, Debug, Deserialize)]
pub struct BannerView {
    /// The harness's name.
    pub harness: String,
    /// The harness's version.
    pub version: String,
    /// The workspace.
    pub path: String,
    /// Its git branch.
    #[serde(default)]
    pub branch: Option<String>,
    /// Whether the workspace is trusted.
    #[serde(default, deserialize_with = "de_flag")]
    pub trusted: bool,
    /// The model, when there is one.
    #[serde(default)]
    pub model: Option<String>,
    /// Its provider.
    #[serde(default)]
    pub provider: Option<String>,
    /// `idle`, `loading` or `error`.
    #[serde(default = "idle")]
    pub state: String,
    /// What failed, with its fix.
    #[serde(default)]
    pub error: Option<String>,
    /// The client drawing it (`ratatui`, `ink`), shown beside the version.
    #[serde(default)]
    pub client: Option<String>,
}

/// The version, with the client drawing it when it says: `v0.1.0 · ink`.
fn version_label(p: &BannerView) -> String {
    match &p.client {
        Some(c) => format!("v{} · {c}", p.version),
        None => format!("v{}", p.version),
    }
}

fn idle() -> String {
    "idle".into()
}

/// The banner: the pixel logo beside the facts at ≥64 columns in colour, a
/// box below that.
#[must_use]
pub fn banner(p: &BannerView, w: usize, m: bool) -> Vec<Item> {
    let tl = if p.trusted {
        vec![g(m, "✓", "trusted", "ok"), t(" trusted workspace", "d")]
    } else {
        vec![
            g(m, "▲", "untrusted", "at"),
            t(" untrusted · tools off · /trust", "at"),
        ]
    };
    let ml = if p.state == "loading" {
        vec![spin("lv"), t(" resolving model…", "d")]
    } else if let Some(model) = &p.model {
        vec![
            t("model ", "d"),
            t(model, "i"),
            t(format!(" · {}", p.provider.as_deref().unwrap_or("")), "d"),
        ]
    } else {
        vec![
            g(m, "▲", "no model", "at"),
            t(" none · /model to pick one", "at"),
        ]
    };
    // At rest the banner is the logo, in brand colours; grey `idle` is the status line's.
    let mark = crate::AnimRef::orrery(if p.state == "idle" {
        "static"
    } else {
        p.state.as_str()
    });
    let br = p.branch.as_deref();
    if w >= 64 && !m {
        let rw = w - 17;
        // A long path gives way from the left before the branch does.
        let room = br.map_or(rw, |b| rw.saturating_sub(crate::chars(b) + 4));
        let mut where_ = vec![t(tr_l(&p.path, room), "d2")];
        if let Some(b) = br {
            where_.push(t(format!("  ⎇ {b}"), "d"));
        }
        let last = match &p.error {
            Some(e) => vec![t(format!("✗ {e}"), "er")],
            None => vec![t("/help · /model · /providers · ? keys", "d")],
        };
        let ls: Vec<Line> = vec![
            vec![],
            vec![t("orrery", "b"), t(format!("  {}", p.harness), "i")],
            vec![t(format!("harness {}", version_label(p)), "d")],
            vec![],
            where_,
            tl,
            ml,
            last,
        ];
        return vec![Item::Blk(Blk {
            w: 17,
            h: Some(8),
            fill: Fill::Pixel(mark),
            lines: ls.into_iter().map(|l| fit(l, rw)).collect(),
        })];
    }
    let iw = w - 4;
    let mut body: Vec<Line> = vec![vec![t(&p.harness, "i")], vec![t(tr_l(&p.path, iw), "d2")]];
    if let Some(b) = br {
        body.push(vec![t(format!("⎇ {b}"), "d")]);
    }
    body.push(tl);
    body.push(ml);
    if let Some(e) = &p.error {
        for x in wrap(&format!("✗ {e}"), iw as isize) {
            body.push(vec![t(x, "er")]);
        }
    }
    let title = if m {
        vec![t("orrery", "b")]
    } else {
        vec![crate::Seg::Px(mark), t(" orrery", "b")]
    };
    out(boxed(
        body,
        w,
        &BoxOpts {
            t: Some(title),
            r: Some(vec![t(version_label(p), "d")]),
            c: if p.error.is_some() {
                "er".into()
            } else {
                "dd".into()
            },
            ..Default::default()
        },
    ))
}

// ── 2 · Thread ──────────────────────────────────────────────────────────────

/// How the thread's viewport stands.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ThreadMode {
    /// Following the bottom.
    #[default]
    Follow,
    /// Scrolled up while content arrived below.
    Scrolled,
    /// Older turns paging in above.
    Loading,
    /// Nothing yet.
    Empty,
    /// Earlier turns could not be restored.
    Error,
    /// Under an overlay: dimmed.
    Dim,
}

/// The thread's viewport.
#[derive(Clone, Debug, Deserialize)]
pub struct ThreadView {
    /// How it stands.
    #[serde(default)]
    pub mode: ThreadMode,
    /// Its content.
    #[serde(default)]
    pub blocks: Vec<Block>,
    /// Rows in view.
    #[serde(default = "ten")]
    pub height: usize,
    /// First row in view, when scrolled.
    #[serde(default)]
    pub top: usize,
    /// The scroll thumb: first row and length.
    #[serde(default)]
    pub track: Option<(usize, usize)>,
    /// Items that arrived below while scrolled.
    #[serde(default)]
    pub new_count: usize,
    /// Why earlier turns are missing.
    #[serde(default)]
    pub error: Option<String>,
}

fn ten() -> usize {
    10
}

/// The `── ↓ N new · end ──` row.
#[must_use]
pub fn new_pill(n: usize, w: usize) -> Line {
    if n == 0 {
        return center(vec![t("── ", "ac"), t("↓ end", "b ac"), t(" ──", "ac")], w);
    }
    center(
        vec![
            t("── ", "ac"),
            t(format!("↓ {n} new"), "b ac"),
            t(" · end ──", "ac"),
        ],
        w,
    )
}

/// The thread: a window on its rows, the last column kept for the scroll
/// track.
#[must_use]
pub fn thread(p: &ThreadView, w: usize, m: bool) -> Vec<Item> {
    let cw = w - 1;
    let h = p.height;
    let src = blocks(&p.blocks, cw, m);
    let tail = |n: usize| src[src.len().saturating_sub(n)..].to_vec();
    let mut rows: Vec<Line> = match p.mode {
        ThreadMode::Empty => vec![
            vec![],
            vec![],
            vec![],
            center(vec![t("No messages yet", "d")], cw),
            center(vec![t("type below · / commands · ? keys", "d")], cw),
            vec![],
        ],
        ThreadMode::Error => {
            let mut r = para(
                vec![g(m, "✗", "error", "er"), sp(1)],
                p.error.as_deref().unwrap_or(""),
                cw,
                "er",
                None,
            );
            r.push(vec![]);
            r.extend(tail(h.saturating_sub(4)));
            r
        }
        ThreadMode::Scrolled => {
            let mut r: Vec<Line> = src.iter().skip(p.top).take(h - 1).cloned().collect();
            r.push(new_pill(p.new_count, cw));
            r
        }
        ThreadMode::Loading => {
            let mut r = vec![vec![spin("d"), t(" loading earlier turns…", "d")]];
            r.extend(tail(h - 1));
            r
        }
        ThreadMode::Follow | ThreadMode::Dim => tail(h),
    };
    if p.mode == ThreadMode::Dim {
        rows = rows.into_iter().map(dim).collect();
    }
    let trk = if p.mode == ThreadMode::Scrolled {
        p.track
    } else {
        None
    };
    out(rows
        .into_iter()
        .enumerate()
        .map(|(i, l)| {
            let tk = match trk {
                Some((s, n)) if i >= s && i < s + n => t("┃", if m { "i" } else { "ac" }),
                Some(_) => t("│", "dd"),
                None => t(" ", ""),
            };
            let mut l = pad(l, cw);
            l.push(tk);
            l
        })
        .collect())
}

// ── 3 · Message / turn ──────────────────────────────────────────────────────

/// One turn.
#[derive(Clone, Debug, Deserialize)]
pub struct MessageView {
    /// What it is made of: the prompt first.
    pub blocks: Vec<Block>,
    /// Selected (↑ from an empty input, or a click): the prompt is banded and
    /// the actions follow.
    #[serde(default)]
    pub selected: bool,
    /// Undone by a rewind: dim until the next prompt drops it.
    #[serde(default)]
    pub rewound: bool,
}

/// A turn: the prompt, what came back, the outcome.
#[must_use]
pub fn message(p: &MessageView, w: usize, m: bool) -> Vec<Item> {
    let mut rows = Vec::new();
    for b in &p.blocks {
        let r = blocks(std::slice::from_ref(b), w, m);
        if p.selected && matches!(b, Block::User { .. }) {
            rows.extend(r.into_iter().map(sel));
        } else {
            rows.extend(r);
        }
    }
    if p.selected {
        rows.push(keys("c copy|r retry|e edit|f fork|esc", w, 2));
    }
    if p.rewound {
        rows = rows.into_iter().map(dim).collect();
        rows.push(vec![t("  (rewound · esc esc to restore)", "d")]);
    }
    out(rows)
}

// ── 4 · Agent status pin ────────────────────────────────────────────────────

/// The agent's state, pinned to the newest turn.
#[derive(Clone, Debug, Deserialize)]
pub struct StatusView {
    /// `idle`, `loading`, `thinking`, `executing`, `waiting`, `done`, `error`.
    pub state: String,
    /// What it is doing.
    pub title: String,
    /// How long, or how long ago.
    pub elapsed: String,
    /// What exactly.
    #[serde(default)]
    pub detail: String,
    /// `↑ 1.2k  ↓ 340`.
    #[serde(default)]
    pub tokens: Option<String>,
    /// The spinner instead of the pixel mark (no truecolor).
    #[serde(default)]
    pub spinner: bool,
}

/// The class of an agent state.
#[must_use]
pub fn state_class(st: &str) -> &'static str {
    match st {
        "loading" | "executing" => "lv",
        "thinking" => "ac",
        "waiting" => "at",
        "done" => "ok",
        "error" => "er",
        _ => "d",
    }
}

/// Two rows: mark, title and time (tokens on the right); the detail under.
#[must_use]
pub fn status(p: &StatusView, w: usize, m: bool) -> Vec<Item> {
    let c = state_class(&p.state);
    let mk = if m {
        t(format!("[{}]", p.state), "b")
    } else if p.spinner {
        spin(c)
    } else {
        crate::Seg::Px(crate::AnimRef::orrery(p.state.clone()))
    };
    let l1 = vec![
        mk,
        t(format!(" {}", p.title), if m { "b" } else { c }),
        t(format!(" · {}", p.elapsed), "d"),
    ];
    let right = match p.tokens.as_deref() {
        Some(x) if !x.is_empty() => vec![t(x, "d")],
        _ => vec![],
    };
    out(vec![
        lr(l1, right, w, false),
        fit(vec![sp(if m { 1 } else { 3 }), t(&p.detail, "d")], w),
    ])
}

// ── 5 · Reasoning fold ──────────────────────────────────────────────────────

/// A turn's reasoning.
#[derive(Clone, Debug, Deserialize)]
pub struct FoldView {
    /// `streaming`, `done`, `hidden`, `redacted`, `cut`.
    #[serde(default = "done")]
    pub state: String,
    /// Seconds spent.
    #[serde(default)]
    pub seconds: u64,
    /// Open.
    #[serde(default, deserialize_with = "de_flag")]
    pub open: bool,
    /// Selected.
    #[serde(default)]
    pub selected: bool,
    /// The reasoning.
    #[serde(default)]
    pub text: String,
    /// Rows of it shown when open; all when `None`.
    #[serde(default)]
    pub rows: Option<usize>,
}

fn done() -> String {
    "done".into()
}

/// `✻ Thought for Ns ▸`, and the text under a `│` when open.
#[must_use]
pub fn fold(p: &FoldView, w: usize, m: bool) -> Vec<Item> {
    let run = p.state == "streaming";
    let ic = if m {
        if run {
            t("[thinking]", "b")
        } else {
            t("[thought]", "i")
        }
    } else if run {
        spin("ac")
    } else {
        t("✻", "ac")
    };
    let s = p.seconds;
    let lab = match p.state.as_str() {
        "streaming" => format!(" Thinking… {s}s"),
        "hidden" => format!(" Thought for {s}s · provider hides reasoning"),
        "redacted" => " Reasoning redacted by provider".into(),
        "cut" => format!(" Thinking stopped at {s}s · stream cut"),
        _ => format!(" Thought for {s}s"),
    };
    let ar = if matches!(p.state.as_str(), "hidden" | "redacted") {
        ""
    } else if p.open {
        " ▾"
    } else {
        " ▸"
    };
    let mut l = vec![ic, t(lab, "it d"), t(ar, "d")];
    if p.selected {
        l = sel(lr(l, vec![t("ctrl+o", "d2")], w, false));
    }
    let mut o = vec![l];
    if p.open {
        let ws = wrap(&p.text, w as isize - 4);
        let n = p.rows.unwrap_or(ws.len()).min(ws.len());
        for (i, x) in ws.into_iter().take(n).enumerate() {
            let mut row = vec![t("  │ ", "dd"), t(x, "it d")];
            if run && i == n - 1 {
                row.push(t(" ", "cur"));
            }
            o.push(row);
        }
    }
    if p.state == "cut" {
        o.push(vec![
            sp(2),
            t("network dropped; the turn will retry · r retry now", "d"),
        ]);
    }
    out(o)
}

// ── 6 · Dock ────────────────────────────────────────────────────────────────

/// An option in the dock's list.
#[derive(Clone, Debug, Deserialize)]
pub struct DockItem {
    /// What it is.
    pub label: String,
    /// Facts about it; below 60 columns only the part after the first ` · `.
    #[serde(default)]
    pub detail: String,
}

/// What a flow is asking, above the input.
#[derive(Clone, Debug, Deserialize)]
pub struct DockView {
    /// What is being set up.
    pub title: String,
    /// `2/3`.
    #[serde(default)]
    pub step: Option<String>,
    /// `asking`, `busy`, `empty`, `error`, `locked`, `answered`.
    #[serde(default = "asking")]
    pub state: String,
    /// The question.
    #[serde(default)]
    pub prompt: String,
    /// Options to pick from.
    #[serde(default)]
    pub items: Vec<DockItem>,
    /// The cursor.
    #[serde(default)]
    pub selected: usize,
    /// While busy: what it is doing.
    #[serde(default)]
    pub busy: Option<String>,
    /// Why there is nothing, and what to do; why it is locked.
    #[serde(default)]
    pub note: Option<String>,
    /// What failed, and the fix.
    #[serde(default)]
    pub error: Option<String>,
    /// Once answered, the one line left in the thread.
    #[serde(default)]
    pub summary: Option<String>,
    /// A form, instead of a list: its fields under the rule, the input
    /// below taking the focused one.
    #[serde(default)]
    pub form: Option<super::content::FormView>,
}

fn asking() -> String {
    "asking".into()
}

/// The dock: a rule with title and step, the question, its body.
#[must_use]
pub fn dock(p: &DockView, w: usize, m: bool) -> Vec<Item> {
    let step = p.step.as_ref().map(|s| vec![t(s, "d")]);
    let hd = rule_d(
        w,
        vec![t(&p.title, "b")],
        step.clone(),
        if p.state == "error" { "er" } else { "ac" },
    );
    let q = vec![sp(2), t(&p.prompt, "i")];
    let rows: Vec<Line> = match p.state.as_str() {
        "answered" => vec![vec![
            g(m, "✓", "done", "ok"),
            t(format!(" {}", p.title), "i"),
            t(format!(" · {}", p.summary.as_deref().unwrap_or("")), "d"),
        ]],
        "busy" => vec![
            hd,
            q,
            vec![
                sp(2),
                spin("lv"),
                t(format!(" {}", p.busy.as_deref().unwrap_or("")), "d"),
            ],
        ],
        "empty" => {
            let mut r = vec![hd, q];
            r.extend(para(
                vec![sp(2)],
                p.note.as_deref().unwrap_or(""),
                w,
                "d",
                None,
            ));
            r
        }
        "error" => {
            let mut r = vec![hd, q];
            r.extend(para(
                vec![sp(2), g(m, "✗", "error", "er"), sp(1)],
                p.error.as_deref().unwrap_or(""),
                w,
                "er",
                None,
            ));
            r
        }
        "locked" => vec![
            rule_d(w, vec![t(&p.title, "d")], step, "dd"),
            vec![sp(2), t(&p.prompt, "dd")],
            vec![sp(2), t(p.note.as_deref().unwrap_or(""), "d")],
        ],
        _ if p.form.is_some() => {
            let mut r = vec![hd];
            if !p.prompt.is_empty() {
                r.push(q.clone());
            }
            r.extend(super::content::form_lines(
                p.form.as_ref().expect("checked"),
                w,
                m,
                false,
            ));
            r
        }
        _ => {
            let mut r = vec![hd];
            if !p.prompt.is_empty() || !p.items.is_empty() {
                r.push(q);
            }
            // The label column fits the longest label (a model id is never
            // cut) up to the width; at least the column the short lists use.
            let base = if w < 60 { 17 } else { 20 };
            let longest = p
                .items
                .iter()
                .map(|it| crate::chars(&it.label))
                .max()
                .unwrap_or(0);
            let lw = (longest + 1).max(base).min(w.saturating_sub(4).max(base));
            // A long list (a provider's models) is a window around the cursor,
            // the rest counted.
            let n = p.items.len();
            let (from, to) = if n > DOCK_ROWS {
                let cur = p.selected.min(n - 1);
                let from = cur.saturating_sub(DOCK_ROWS / 2).min(n - DOCK_ROWS);
                (from, from + DOCK_ROWS)
            } else {
                (0, n)
            };
            if from > 0 {
                r.push(vec![sp(4), t(format!("{from} more above"), "d")]);
            }
            for (i, it) in p.items.iter().enumerate().take(to).skip(from) {
                let on = i == p.selected;
                let detail = if w < 60 {
                    it.detail
                        .split(" · ")
                        .nth(1)
                        .unwrap_or(&it.detail)
                        .to_owned()
                } else {
                    it.detail.clone()
                };
                let l = vec![
                    sp(2),
                    t(if on { "❯ " } else { "  " }, if on { "ac" } else { "" }),
                    t(ps(&it.label, lw), if on { "b" } else { "i" }),
                    t(detail, "d"),
                ];
                r.push(if on { sel(l) } else { l });
            }
            if to < n {
                r.push(vec![sp(4), t(format!("{} more below", n - to), "d")]);
            }
            r
        }
    };
    out(rows)
}

/// The most choices the dock shows at once; a longer list scrolls.
pub const DOCK_ROWS: usize = 10;

// ── 7 · Consent bar ─────────────────────────────────────────────────────────

/// A choice on the consent bar.
#[derive(Clone, Debug, Deserialize)]
pub struct ConsentChoice {
    /// Its key.
    pub key: String,
    /// What it does.
    pub label: String,
}

/// A permission request, minted by the host.
#[derive(Clone, Debug, Deserialize)]
pub struct ConsentView {
    /// The tool.
    pub tool: String,
    /// What it will run.
    pub command: String,
    /// What it does, where; or what blocks it.
    pub detail: String,
    /// `y` allow once, `a` always (scoped), `n` deny, `e` explain.
    pub choices: Vec<ConsentChoice>,
    /// `asking`, `held` (someone is typing: Tab gives it the keys), `busy`, `blocked`, `no-allow`.
    #[serde(default = "asking")]
    pub state: String,
    /// The cursor.
    #[serde(default)]
    pub selected: usize,
    /// Requests queued behind this one.
    #[serde(default)]
    pub queued: usize,
    /// Seconds left to answer, when the request has a deadline (plan 37).
    #[serde(default)]
    pub seconds: Option<u64>,
    /// The part of a long command on screen (run9 §11); unset: the command is shown whole.
    #[serde(default)]
    pub more: Option<More>,
}

/// Rows `first` to `last` (1-based, inclusive) of a command of `total` rows are on screen.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct More {
    /// The first row shown.
    pub first: usize,
    /// The last row shown.
    pub last: usize,
    /// The rows in the whole command.
    pub total: usize,
    /// No answer before the end was seen: `y` and `a` are dim.
    pub wait: bool,
}

/// The consent bar: a box, the command, why, and the choices.
#[must_use]
pub fn consent(p: &ConsentView, w: usize, m: bool) -> Vec<Item> {
    let block = p.state == "blocked";
    let c = if block { "er" } else { "at" };
    let wide = w >= 64;
    let title = if m {
        vec![
            t("[permission]", "b"),
            t(format!(" Allow {}?", p.tool), "b"),
        ]
    } else {
        vec![t(format!("Allow {}?", p.tool), &format!("b {c}"))]
    };
    let hint = if p.queued > 0 {
        Some(format!("+{} queued", p.queued))
    } else if wide {
        Some("esc deny & stop".to_owned())
    } else {
        None
    };
    let right = match (p.seconds.filter(|_| wide), hint) {
        (Some(s), Some(h)) => Some(vec![t(format!("{s} s left · {h}"), "d")]),
        (Some(s), None) => Some(vec![t(format!("{s} s left"), "d")]),
        (None, Some(h)) => Some(vec![t(h, "d")]),
        (None, None) => None,
    };
    // The box's inner width is `w - 4`: a row is never wider, so the box never re-wraps it.
    let mut body: Vec<Line> = request_rows(&p.command, w.saturating_sub(4))
        .into_iter()
        .map(|r| vec![t(r, "i")])
        .collect();
    if let Some(more) = p.more {
        let rest = if more.last == more.total {
            "↑ for the start"
        } else {
            "↓ for the rest"
        };
        let row = format!(
            "rows {}-{} of {} · {rest}",
            more.first, more.last, more.total
        );
        body.push(vec![t(row, "d")]);
    }
    let why = vec![t(&p.detail, "d")];
    let off = p.state == "no-allow";
    let wait = p.more.is_some_and(|m| m.wait);
    let item = |i: usize, ch: &ConsentChoice| -> Line {
        let on = i == p.selected;
        let dis = (off || wait) && i < 2;
        let s = vec![
            t(&ch.key, if dis { "dd" } else { "b" }),
            t(format!(" {}", ch.label), if dis { "dd" } else { "i" }),
        ];
        if on && !dis {
            let mut l = vec![t("❯ ", "ac")];
            l.extend(s);
            sel(l)
        } else {
            let mut l = vec![sp(2)];
            l.extend(s);
            l
        }
    };
    if p.state == "busy" {
        body.push(vec![spin("lv"), t(" allowed once · starting", "d")]);
    } else {
        body.push(why);
        body.push(vec![]);
        if block {
            body.push(vec![t(
                "Edit the policy, or tell Orrery another way. esc dismisses.",
                "d",
            )]);
        } else if p.state == "held" {
            let answer = vec![sp(2), t("tab", "b"), t(" answer", "i")];
            let typing = t("or carry on", "d");
            if wide {
                body.push([answer, vec![t(" · ", "d"), typing]].concat());
            } else {
                body.push(answer);
                body.push(vec![sp(2), typing]);
                if let Some(s) = p.seconds {
                    body.push(vec![t(format!("{s} s left"), "d")]);
                }
            }
        } else if wide {
            let mut l = Vec::new();
            for (i, ch) in p.choices.iter().enumerate() {
                if i > 0 {
                    l.push(sp(2));
                }
                l.extend(item(i, ch));
            }
            body.push(l);
        } else {
            // Under 64 columns two choices a row (`y a` / `n d` / `e`) when both fit the box, else one.
            let inner = w.saturating_sub(4);
            let mut i = 0;
            while i < p.choices.len() {
                let mut l = item(i, &p.choices[i]);
                if i + 1 < p.choices.len() {
                    let b = item(i + 1, &p.choices[i + 1]);
                    if len(&l) + 2 + len(&b) <= inner {
                        l.push(sp(2));
                        l.extend(b);
                        body.push(l);
                        i += 2;
                        continue;
                    }
                }
                body.push(l);
                i += 1;
            }
            // Too narrow for the title to carry the countdown: it goes last.
            if let Some(s) = p.seconds {
                body.push(vec![t(format!("{s} s left"), "d")]);
            }
        }
    }
    if off {
        body.push(vec![t("allow is disabled by org policy · n or esc", "d")]);
    }
    out(boxed(
        body,
        w,
        &BoxOpts {
            t: Some(title),
            r: right,
            c: if m && !block { "i".into() } else { c.into() },
            k: if m { BoxKind::Heavy } else { BoxKind::Round },
            ..Default::default()
        },
    ))
}

// ── 8 · Input ───────────────────────────────────────────────────────────────

/// The input box.
#[derive(Clone, Debug, Deserialize)]
pub struct InputView {
    /// Focus is in it: caret shown, accent border.
    #[serde(default, deserialize_with = "de_flag")]
    pub focus: bool,
    /// Nothing can be typed.
    #[serde(default)]
    pub disabled: bool,
    /// What is being typed: `Gemini API key ›`.
    #[serde(default)]
    pub label: Option<String>,
    /// What is typed, on one row.
    #[serde(default)]
    pub text: Option<String>,
    /// Masked: dots, the last four shown.
    #[serde(default)]
    pub secret: bool,
    /// What is typed, on several rows.
    #[serde(default)]
    pub lines: Option<Vec<String>>,
    /// What the empty box says.
    #[serde(default)]
    pub placeholder: String,
    /// Key hints under it.
    #[serde(default)]
    pub hint: String,
    /// What is wrong with what was typed, and the fix.
    #[serde(default)]
    pub error: Option<String>,
    /// A collapsed paste.
    #[serde(default)]
    pub chip: Option<String>,
    /// `NORMAL` or `INSERT`, when vim mode is on.
    #[serde(default)]
    pub vim: Option<String>,
}

/// The input: a box with its prefix, the text or placeholder, the caret, and
/// the hint row (or the error) under it.
#[must_use]
pub fn input(p: &InputView, w: usize, m: bool) -> Vec<Item> {
    out(input_lines(p, w, m))
}

/// [`input`] as lines.
#[must_use]
pub fn input_lines(p: &InputView, w: usize, m: bool) -> Vec<Line> {
    let f = p.focus && !p.disabled;
    let c = if p.error.is_some() {
        "er"
    } else if f {
        if m { "i" } else { "ac" }
    } else {
        "dd"
    };
    let prefix = match &p.label {
        Some(l) => format!("{l} ›"),
        None => "›".into(),
    };
    let pc = if p.disabled {
        "dd"
    } else if f {
        if p.label.is_some() { "b ac" } else { "ac" }
    } else {
        "d"
    };
    let pre = vec![t(prefix, pc), sp(1)];
    let iw = w as isize - 4 - len(&pre) as isize;
    let cur = if f { vec![t(" ", "cur")] } else { vec![] };
    let mut body: Vec<Line> = if p.disabled {
        let mut l = pre.clone();
        l.push(t(&p.placeholder, "dd"));
        vec![l]
    } else if let Some(lines) = &p.lines {
        lines
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let mut l = if i == 0 {
                    pre.clone()
                } else {
                    vec![sp(len(&pre) as isize)]
                };
                l.push(t(x, "i"));
                if i == lines.len() - 1 {
                    l.extend(cur.clone());
                }
                l
            })
            .collect()
    } else if let Some(text) = &p.text {
        let shown = if p.secret {
            let n = text.chars().count();
            let tail: String = text.chars().skip(n.saturating_sub(4)).collect();
            "•".repeat(n.saturating_sub(4)) + &tail
        } else {
            text.clone()
        };
        let mut l = pre.clone();
        l.push(t(tr_l(&shown, (iw - 1).max(0) as usize), "i"));
        l.extend(cur.clone());
        vec![l]
    } else {
        let mut l = pre.clone();
        l.extend(cur.clone());
        l.push(t(&p.placeholder, "d"));
        vec![l]
    };
    if let Some(chip) = &p.chip {
        body.insert(
            0,
            vec![t(format!(" {chip} "), "chip"), sp(1), t("ctrl+o view", "d")],
        );
    }
    let bl = p
        .vim
        .as_ref()
        .map(|v| vec![t(v, if v == "NORMAL" { "b ac" } else { "d" })]);
    let r = p
        .lines
        .as_ref()
        .map(|ls| vec![t(format!("{} lines", ls.len()), "d")]);
    let mut o = boxed(
        body,
        w,
        &BoxOpts {
            k: if f && m {
                BoxKind::Heavy
            } else {
                BoxKind::Round
            },
            c: c.into(),
            t: bl,
            r,
            ..Default::default()
        },
    );
    match &p.error {
        Some(e) => o.extend(para(
            vec![sp(2), g(m, "✗", "error", "er"), sp(1)],
            e,
            w,
            "er",
            None,
        )),
        None => o.push(keys(&p.hint, w, 2)),
    }
    o
}

// ── 9 · Slash-command completion ────────────────────────────────────────────

/// A command in the completion list.
#[derive(Clone, Debug, Deserialize)]
pub struct CmdItem {
    /// `/model`.
    pub name: String,
    /// `[name]`.
    #[serde(default)]
    pub usage: String,
    /// One line.
    #[serde(default)]
    pub desc: String,
    /// Unavailable right now (listed, dim).
    #[serde(default)]
    pub disabled: bool,
    /// When it will be available: `after this turn`.
    #[serde(default)]
    pub when: String,
    /// The same, short, for narrow widths: `after turn`.
    #[serde(default)]
    pub when_short: String,
}

/// The completion popup above the input.
#[derive(Clone, Debug, Deserialize)]
pub struct SlashView {
    /// What is typed.
    pub query: String,
    /// Every command; the list shows those the query starts.
    #[serde(default)]
    pub items: Vec<CmdItem>,
    /// The cursor.
    #[serde(default)]
    pub selected: usize,
    /// `ready`, `loading`, `error`, `shell`.
    #[serde(default = "ready")]
    pub state: String,
    /// What failed to load.
    #[serde(default)]
    pub error: Option<String>,
    /// While `loading`: what.
    #[serde(default)]
    pub loading: Option<String>,
    /// The shell line, in `shell`.
    #[serde(default)]
    pub shell: Option<String>,
}

fn ready() -> String {
    "ready".into()
}

/// How many commands the popup shows at once; the rest scroll.
pub const SLASH_ROWS: usize = 6;

/// The completion popup and the input under it.
#[must_use]
pub fn slash(p: &SlashView, w: usize, m: bool) -> Vec<Item> {
    let wide = w >= 60;
    let iw = w - 4;
    let q = p.query.as_str();
    let k = q.chars().count();
    let it: Vec<&CmdItem> = p.items.iter().filter(|c| c.name.starts_with(q)).collect();
    let mut rows: Vec<Line> = Vec::new();
    let name = |n: &str| -> Line {
        let head: String = n.chars().take(k).collect();
        let rest: String = n.chars().skip(k).collect();
        vec![t(head, if m { "b u" } else { "b ac" }), t(rest, "i")]
    };
    if p.state == "shell" {
        rows.push(vec![
            t("!", "b ac"),
            t(format!(" {}", p.shell.as_deref().unwrap_or("")), "i"),
        ]);
        rows.push(vec![t(
            "runs in your shell · output goes to the thread",
            "d",
        )]);
    } else if it.is_empty() && p.state == "ready" {
        rows.push(vec![
            g(m, "✗", "none", "d"),
            t(format!(" no command {q}"), "d"),
        ]);
        rows.push(vec![t("tab clears · ! runs a shell command", "d")]);
    } else {
        // A window of `SLASH_ROWS` that follows the cursor, so every
        // command is reachable. The design has no "more" marker yet.
        let top = p
            .selected
            .saturating_sub(SLASH_ROWS - 1)
            .min(it.len().saturating_sub(SLASH_ROWS));
        for (i, c) in it.iter().enumerate().skip(top).take(SLASH_ROWS) {
            let on = i == p.selected;
            let nl = crate::chars(&c.name);
            let mut l = vec![t(if on { "❯ " } else { "  " }, if on { "ac" } else { "" })];
            if c.disabled {
                l.push(t(&c.name, "dd"));
            } else {
                l.extend(name(&c.name));
            }
            if wide {
                let u = if c.usage.is_empty() {
                    String::new()
                } else {
                    format!(" {}", c.usage)
                };
                l.push(t(ps(&u, 22usize.saturating_sub(nl)), "d"));
                // One row per command: a long description is cut, not wrapped.
                let room = iw.saturating_sub(len(&l));
                if c.disabled {
                    l.push(t(crate::tr(&c.when, room), "dd"));
                } else {
                    l.push(t(crate::tr(&c.desc, room), "d"));
                }
            } else {
                l.push(sp(12 - nl as isize));
                if c.disabled {
                    l.push(t(&c.when_short, "dd"));
                }
            }
            rows.push(if on { sel(l) } else { l });
        }
        if !wide
            && p.state != "loading"
            && let Some(c) = it.get(p.selected)
        {
            let u = if c.usage.is_empty() {
                String::new()
            } else {
                format!("{} · ", c.usage)
            };
            rows.push(vec![t(format!("  {u}{}", c.desc), "d")]);
        }
        if p.state == "loading" {
            rows.push(vec![
                spin("d"),
                t(format!(" {}", p.loading.as_deref().unwrap_or("")), "d"),
            ]);
        }
        if p.state == "error" {
            rows.extend(para(
                vec![g(m, "✗", "error", "er"), sp(1)],
                p.error.as_deref().unwrap_or(""),
                iw,
                "er",
                None,
            ));
        }
    }
    let mut o = boxed(
        rows,
        w,
        &BoxOpts {
            t: Some(vec![t("commands", "d")]),
            b: Some(vec![t("tab complete", "d")]),
            ..Default::default()
        },
    );
    o.extend(input_box(
        vec![t("› ", "ac"), t(q, "i"), t(" ", "cur")],
        w,
        m,
    ));
    out(o)
}

// ── 10 · Queued messages ────────────────────────────────────────────────────

/// A message typed while a turn runs.
#[derive(Clone, Debug, Deserialize)]
pub struct QueueItem {
    /// What was typed.
    pub text: String,
    /// `queued`, `held`, `sending`, `dropped`.
    #[serde(default = "queued")]
    pub state: String,
}

fn queued() -> String {
    "queued".into()
}

/// The queue under the thread.
#[derive(Clone, Debug, Deserialize)]
pub struct QueueView {
    /// In order.
    pub items: Vec<QueueItem>,
    /// The cursor, when the queue has focus.
    #[serde(default)]
    pub selected: Option<usize>,
    /// A line under the queue: why it waits, what to do.
    #[serde(default)]
    pub note: Option<String>,
}

/// `⎿ queued: …`, one row each.
#[must_use]
pub fn queue(p: &QueueView, w: usize, m: bool) -> Vec<Item> {
    let mut o = Vec::new();
    for (i, q) in p.items.iter().enumerate() {
        let l = match q.state.as_str() {
            "sending" => vec![
                t("⎿ ", "dd"),
                spin("lv"),
                t(" sending: ", "d"),
                t(&q.text, "i"),
            ],
            "dropped" => vec![
                t("⎿ ", "dd"),
                g(m, "✗", "dropped", "er"),
                t(" dropped: ", "er"),
                t(&q.text, "i"),
            ],
            "held" => vec![t("⎿ ", "dd"), t("held: ", "at"), t(&q.text, "i")],
            "kept" => vec![t("⎿ ", "dd"), t("kept: ", "at"), t(&q.text, "i")],
            _ => vec![t("⎿ ", "dd"), t("queued: ", "d"), t(&q.text, "i")],
        };
        let l = fit(l, w);
        o.push(if p.selected == Some(i) {
            sel(lr(l, vec![t("e edit · x drop", "d2")], w, false))
        } else {
            l
        });
    }
    if p.selected.is_some() {
        o.push(vec![]);
    }
    if let Some(n) = &p.note {
        o.extend(para(vec![sp(2)], n, w, "d", None));
    }
    out(o)
}

// ── 11 · Footer ─────────────────────────────────────────────────────────────

/// The bottom row.
#[derive(Clone, Debug, Deserialize)]
pub struct FooterView {
    /// `default`, `accept`, `plan`, `bypass`.
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Key hints of whatever holds focus.
    #[serde(default)]
    pub hints: String,
    /// Tokens so far, formatted; `None` before any.
    #[serde(default)]
    pub tokens: Option<String>,
    /// Cost so far, formatted.
    #[serde(default)]
    pub cost: String,
    /// The model.
    #[serde(default)]
    pub model: Option<String>,
    /// The model is unreachable.
    #[serde(default, deserialize_with = "de_flag")]
    pub model_error: bool,
    /// Context used, percent; `None` when the limit is unknown.
    #[serde(default)]
    pub ctx: Option<u32>,
    /// ctrl+c pressed once on an empty input.
    #[serde(default, deserialize_with = "de_flag")]
    pub armed: bool,
    /// Background tasks running — processes (decisions 0027, 0031).
    #[serde(default)]
    pub tasks: Option<u32>,
    /// Agents running, attached ones included (decision 0031).
    #[serde(default)]
    pub agents: Option<u32>,
    /// The indicator has focus (the client's): drawn inverse, or `›` in mono.
    #[serde(default, deserialize_with = "de_flag")]
    pub indicator: bool,
    /// The views the switcher offers (decisions 0031 §4, 0033 §1), from the
    /// host: `main`, the agents that run, the view on screen; empty (or
    /// main's alone) hides it.
    #[serde(default)]
    pub views: Vec<String>,
    /// The view on screen, from the host; `None` is main's.
    #[serde(default)]
    pub view: Option<String>,
    /// How each view is doing, by name (decision 0033 §2), from the host:
    /// `running`, `done`, `failed`, `stopped`; missing is running.
    #[serde(default)]
    pub view_states: std::collections::HashMap<String, String>,
    /// The switcher has focus, with its cursor on this view (the client's).
    #[serde(default)]
    pub switcher: Option<usize>,
}

/// How a view's state is drawn (decision 0033 §2), for the switcher and the
/// view's header: its class and its no-colour glyph. Running is plain, done
/// green `✓`, failed — a budget stop, a kill, a lost process — red `✗`,
/// stopped by a person dim `■`.
#[must_use]
pub fn view_state(state: &str) -> (&'static str, &'static str) {
    match state {
        "" | "running" => ("i", ""),
        "done" | "exited" => ("ok", "✓"),
        "stopped" => ("dd", "■"),
        "failed" | "error" | "killed" | "lost" => ("er", "✗"),
        _ => ("d", ""),
    }
}

/// How many characters of a view's name the switcher keeps under 64
/// columns (plan 34 part C).
pub const SWITCHER_NARROW: usize = 8;

/// The view switcher (decisions 0031 §4, 0033 §2): every view in its
/// state's colour — running plain, done green, failed red, stopped dim; in
/// mono `name ✓`, `name ✗`, `name ■` — the one on screen selected: inverse,
/// `›name` in mono. While it has focus the cursor is underlined, `[name]` in
/// mono. Under 64 columns each name keeps its first 8 characters; when even
/// that does not fit, only the cursor's (or the screen's) view is drawn,
/// between `‹ ›`, with where it is in the list. `None` while there is one
/// view.
#[must_use]
pub fn switcher(
    views: &[String],
    view: Option<&str>,
    states: &std::collections::HashMap<String, String>,
    cursor: Option<usize>,
    w: usize,
    m: bool,
) -> Option<Line> {
    if views.len() < 2 {
        return None;
    }
    let on = view.unwrap_or("main");
    let at = views.iter().position(|v| v == on).unwrap_or(0);
    let narrow = w < 64;
    let seg = |i: usize, v: &str| {
        let (c, glyph) = view_state(states.get(v).map_or("running", String::as_str));
        let name: String = if narrow {
            v.chars().take(SWITCHER_NARROW).collect()
        } else {
            v.to_owned()
        };
        let (open, focused) = (i == at, cursor == Some(i));
        if m {
            let mut x = if glyph.is_empty() {
                name
            } else {
                format!("{name} {glyph}")
            };
            if open {
                x = format!("›{x}");
            }
            if focused {
                x = format!("[{x}]");
            }
            return t(x, if open || focused { "b" } else { c });
        }
        let mut cls = if open {
            format!("inv {c}")
        } else {
            c.to_owned()
        };
        if focused {
            cls.push_str(" u b");
        }
        t(name, &cls)
    };
    let head = t("views ", if cursor.is_some() { "ac" } else { "dd" });
    let mut l = vec![head.clone()];
    for (i, v) in views.iter().enumerate() {
        if i > 0 {
            l.push(t(" · ", "dd"));
        }
        l.push(seg(i, v));
    }
    if !narrow || len(&l) <= w {
        // Its keys are the footer's hints while it has focus.
        return Some(fit(l, w));
    }
    let i = cursor.unwrap_or(at).min(views.len() - 1);
    let edge = if cursor.is_some() { "ac" } else { "dd" };
    let l = vec![
        head,
        t("‹ ", edge),
        seg(i, &views[i]),
        t(" ›", edge),
        t(format!("  {}/{}", i + 1, views.len()), "dd"),
    ];
    Some(fit(l, w))
}

/// The zero-width run in front of the task indicator, so a client finds it
/// for a click (decision 0031 §3).
pub const INDICATOR_MARK: &str = "open:tasks";

/// Where the task indicator is on a row: its column and its width.
#[must_use]
pub fn indicator_mark(l: &[Seg]) -> Option<(usize, usize)> {
    let mut col = 0;
    let mut at = None;
    for s in l {
        if let Some(start) = at {
            if matches!(s, Seg::T(x, c) if x.is_empty() && c == INDICATOR_MARK) {
                continue;
            }
            return Some((start, s.width()));
        }
        if let Seg::T(x, c) = s
            && x.is_empty()
            && c.split_whitespace().any(|k| k == INDICATOR_MARK)
        {
            at = Some(col);
        }
        col += s.width();
    }
    None
}

/// The task indicator (decision 0031 §1): what runs, by kind —
/// `2 agents · 1 background task`, `2a · 1bg` under 64 columns — hidden when
/// nothing does. Focused, it is inverse, or `›` in mono.
#[must_use]
pub fn indicator(
    agents: Option<u32>,
    tasks: Option<u32>,
    w: usize,
    focused: bool,
    m: bool,
) -> Option<Line> {
    let a = agents.unwrap_or(0);
    let b = tasks.unwrap_or(0);
    if a == 0 && b == 0 {
        return None;
    }
    let wide = w >= 64;
    let s = |n: u32| if n == 1 { "" } else { "s" };
    let mut parts = Vec::new();
    if a > 0 {
        parts.push(if wide {
            format!("{a} agent{}", s(a))
        } else {
            format!("{a}a")
        });
    }
    if b > 0 {
        parts.push(if wide {
            format!("{b} background task{}", s(b))
        } else {
            format!("{b}bg")
        });
    }
    let text = parts.join(" · ");
    let seg = match (focused, m) {
        (true, true) => t(format!("› {text}"), "b"),
        (true, false) => t(text, "inv"),
        (false, _) => t(text, "i"),
    };
    Some(vec![Seg::T(String::new(), INDICATOR_MARK.to_owned()), seg])
}

fn default_mode() -> String {
    "default".into()
}

/// A permission mode's badge: glyph and label, class, and its mono word.
#[must_use]
pub fn mode_badge(mode: &str) -> (&'static str, &'static str, &'static str) {
    match mode {
        "accept" => ("⏵⏵ accept edits", "ac", "accept-edits"),
        "plan" => ("⏸ plan", "ch", "plan"),
        "bypass" => ("⚠ bypass", "er", "bypass"),
        _ => ("default", "d", "default"),
    }
}

/// A 10-cell meter: `━` in colour, `[####......]` in mono.
#[must_use]
pub fn ctx_meter(pct: u32, m: bool) -> Line {
    let f = ((f64::from(pct) / 10.0).round() as usize).min(10);
    if m {
        vec![t(
            format!("ctx [{}{}] {pct}%", "#".repeat(f), ".".repeat(10 - f)),
            "d",
        )]
    } else {
        let c = if pct >= 80 { "at" } else { "ac" };
        vec![
            t("ctx ", "d"),
            t("━".repeat(f), c),
            t("━".repeat(10 - f), "dd"),
            t(format!(" {pct}%"), if pct >= 80 { "at" } else { "d" }),
        ]
    }
}

/// The footer rows: one at ≥64 columns, two below; the view switcher's row
/// above them while there is more than one view (decision 0031 §4).
#[must_use]
pub fn footer_lines(p: &FooterView, w: usize, m: bool) -> Vec<Line> {
    let mut rows = footer_rows(p, w, m);
    if let Some(l) = switcher(
        &p.views,
        p.view.as_deref(),
        &p.view_states,
        p.switcher,
        w,
        m,
    ) {
        rows.insert(0, l);
    }
    rows
}

fn footer_rows(p: &FooterView, w: usize, m: bool) -> Vec<Line> {
    let (glyph, c, word) = mode_badge(&p.mode);
    let badge = if m {
        t(format!("[{word}]"), "b")
    } else {
        t(glyph, c)
    };
    let tok = match &p.tokens {
        None => "— tok · $ —".to_owned(),
        Some(x) => format!("{x} · {}", p.cost),
    };
    let model_seg = || match &p.model {
        Some(x) => t(x, "d2"),
        None => t("no model", "at"),
    };
    let mut right = vec![t(tok, "d"), sp(2)];
    if p.model_error {
        right.push(g(m, "✗", "offline", "er"));
        right.push(t(format!(" {}", p.model.as_deref().unwrap_or("")), "er"));
    } else {
        right.push(model_seg());
    }
    let extra = p.ctx.map(|x| ctx_meter(x, m)).unwrap_or_default();
    let count = indicator(p.agents, p.tasks, w, p.indicator, m);
    if p.armed {
        let q = vec![t("press ctrl+c again to quit", "at")];
        return if w >= 64 {
            vec![lr(q, right, w, true)]
        } else {
            vec![q, lr(vec![], right, w, true)]
        };
    }
    if w >= 64 {
        let left = vec![badge, sp(2)];
        let mut rr = Vec::new();
        if let Some(c) = count {
            rr.extend(c);
            rr.push(sp(2));
        }
        if !extra.is_empty() {
            rr.extend(extra);
            rr.push(sp(2));
        }
        rr.extend(right);
        let room = w as isize - len(&left) as isize - len(&rr) as isize - 2;
        let hk = keys(&p.hints, room.max(0) as usize, 0);
        let mut l = left;
        l.extend(hk);
        return vec![lr(l, rr, w, true)];
    }
    let bw = badge.width();
    let mut first = vec![badge, sp(2)];
    first.extend(keys(
        &p.hints,
        (w as isize - bw as isize - 2).max(0) as usize,
        0,
    ));
    let mut left = if extra.is_empty() {
        vec![t(
            if p.tokens.is_none() {
                "— tok".to_owned()
            } else {
                p.tokens.clone().unwrap_or_default()
            },
            "d",
        )]
    } else {
        extra
    };
    // At 40 columns the count leads the second row: the model is cut first.
    if let Some(mut c) = count {
        c.push(sp(2));
        left.splice(0..0, c);
    }
    vec![fit(first, w), lr(left, vec![model_seg()], w, true)]
}

/// The footer.
#[must_use]
pub fn footer(p: &FooterView, w: usize, m: bool) -> Vec<Item> {
    out(footer_lines(p, w, m))
}

#[cfg(test)]
mod slash_window {
    use super::*;

    fn items(n: usize) -> Vec<CmdItem> {
        (0..n)
            .map(|i| CmdItem {
                name: format!("/c{i:02}"),
                usage: String::new(),
                desc: String::new(),
                disabled: false,
                when: String::new(),
                when_short: String::new(),
            })
            .collect()
    }

    fn shown(selected: usize) -> String {
        let view = SlashView {
            query: "/".into(),
            items: items(10),
            selected,
            state: "ready".into(),
            error: None,
            loading: None,
            shell: None,
        };
        slash(&view, 80, false)
            .iter()
            .filter_map(|i| match i {
                crate::Item::Line(l) => Some(crate::plain(l)),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_window_follows_the_cursor_so_every_command_is_reachable() {
        let first = shown(0);
        assert!(
            first.contains("❯ /c00") && first.contains("/c05") && !first.contains("/c06"),
            "{first}"
        );
        let last = shown(9);
        assert!(
            last.contains("❯ /c09") && last.contains("/c04") && !last.contains("/c03"),
            "{last}"
        );
    }
}

#[cfg(test)]
mod task_indicator {
    use super::*;

    fn row(v: serde_json::Value, w: usize, m: bool) -> Vec<Line> {
        footer_lines(&serde_json::from_value(v).unwrap(), w, m)
    }

    /// Decision 0031 §1–2: by kind, hidden at none, short under 64 columns,
    /// inverse when focused or `›` in mono, findable for a click.
    #[test]
    fn the_indicator_counts_by_kind_and_shows_focus() {
        let base = serde_json::json!({ "model": "m" });
        assert!(
            !crate::plain(&row(base.clone(), 80, false)[0]).contains("agent"),
            "hidden at none"
        );
        let v = serde_json::json!({ "model": "m", "agents": 2, "tasks": 1 });
        let wide = &row(v.clone(), 100, false)[0];
        assert!(
            crate::plain(wide).contains("2 agents · 1 background task"),
            "{}",
            crate::plain(wide)
        );
        let (col, w) = indicator_mark(wide).expect("marked");
        assert_eq!(w, "2 agents · 1 background task".chars().count());
        assert_eq!(
            crate::plain(wide)
                .chars()
                .skip(col)
                .take(w)
                .collect::<String>(),
            "2 agents · 1 background task"
        );
        let narrow = row(v.clone(), 40, false);
        assert!(
            crate::plain(&narrow[1]).starts_with("2a · 1bg"),
            "{}",
            crate::plain(&narrow[1])
        );
        assert!(
            crate::plain(&row(serde_json::json!({ "agents": 1 }), 100, false)[0])
                .contains("1 agent ")
        );
        let mut f = v.clone();
        f["indicator"] = serde_json::json!(true);
        let on = &row(f.clone(), 100, false)[0];
        assert!(
            on.iter()
                .any(|s| matches!(s, Seg::T(x, c) if x.starts_with("2 agents") && c == "inv")),
            "inverse"
        );
        let mono = &row(f, 100, true)[0];
        assert!(
            crate::plain(mono).contains("› 2 agents · 1 background task"),
            "{}",
            crate::plain(mono)
        );
    }
}

#[cfg(test)]
mod view_switcher {
    use super::*;

    fn rows(v: serde_json::Value, w: usize, m: bool) -> Vec<String> {
        footer_lines(&serde_json::from_value(v).unwrap(), w, m)
            .iter()
            .map(|l| crate::plain(l))
            .collect()
    }

    /// Decision 0031 §4: the switcher's row sits over the footer while
    /// there is more than one view; decision 0033 §2: the view on screen is
    /// inverse (`›name` in mono), the cursor underlined (`[name]` in mono);
    /// under 64 columns names keep their first 8 characters, and when even
    /// that does not fit, `‹ view ›  i/n`.
    #[test]
    fn the_switcher_names_every_view_and_marks_the_one_on_screen() {
        assert_eq!(
            rows(
                serde_json::json!({ "model": "m", "views": ["main"] }),
                100,
                false
            )
            .len(),
            1,
            "one view: no switcher"
        );
        let v = serde_json::json!({ "model": "m", "views": ["main", "dir-finder-1", "dir-finder-win-2"], "view": "dir-finder-1" });
        let wide = rows(v.clone(), 100, false);
        assert_eq!(wide.len(), 2);
        assert!(
            wide[0].starts_with("views main · dir-finder-1 · dir-finder-win-2"),
            "{}",
            wide[0]
        );
        let line = &footer_lines(&serde_json::from_value(v.clone()).unwrap(), 100, false)[0];
        assert!(
            line.iter()
                .any(|s| matches!(s, Seg::T(x, c) if x == "dir-finder-1" && c == "inv i")),
            "the view on screen: {line:?}"
        );
        assert!(
            rows(v.clone(), 100, true)[0].contains("›dir-finder-1 "),
            "mono marks it with `›`"
        );
        let mut f = v.clone();
        f["switcher"] = serde_json::json!(2);
        let line = &footer_lines(&serde_json::from_value(f.clone()).unwrap(), 100, false)[0];
        assert!(
            line.iter()
                .any(|s| matches!(s, Seg::T(x, c) if x == "dir-finder-win-2" && c == "i u b")),
            "the cursor"
        );
        assert!(
            rows(f.clone(), 100, true)[0].contains("[dir-finder-win-2]"),
            "mono focus"
        );
        let narrow = rows(f.clone(), 40, true);
        assert_eq!(narrow.len(), 3, "the switcher, then the footer's two rows");
        assert_eq!(
            narrow[0], "views main · ›dir-find · [dir-find]",
            "cut to 8 characters"
        );
        assert!(narrow.iter().all(|r| r.chars().count() <= 40));
        let mut many = f;
        many["views"] = serde_json::json!([
            "main",
            "alpha-agent-1",
            "beta-agent-2",
            "gamma-agent-3",
            "delta-agent-4"
        ]);
        many["view"] = serde_json::json!("beta-agent-2");
        many["switcher"] = serde_json::Value::Null;
        assert_eq!(
            rows(many, 40, false)[0],
            "views ‹ beta-age ›  3/5",
            "too many to fit: the one on screen"
        );
    }

    /// Decision 0033 §2: each entry in its state's colour — running plain,
    /// done green, failed red, stopped dim — and in mono its glyph; the
    /// open view keeps its state's colour under the inverse.
    #[test]
    fn each_view_is_drawn_in_its_state() {
        let v = serde_json::json!({
            "model": "m",
            "views": ["main", "run-1", "ok-2", "bad-3", "halt-4"],
            "view": "ok-2",
            "view_states": { "run-1": "running", "ok-2": "done", "bad-3": "failed", "halt-4": "stopped" },
        });
        let line = &footer_lines(&serde_json::from_value(v.clone()).unwrap(), 100, false)[0];
        let cls = |name: &str| {
            line.iter()
                .find_map(|s| match s {
                    Seg::T(x, c) if x == name => Some(c.clone()),
                    _ => None,
                })
                .unwrap()
        };
        assert_eq!(
            [
                cls("main"),
                cls("run-1"),
                cls("ok-2"),
                cls("bad-3"),
                cls("halt-4")
            ],
            ["i", "i", "inv ok", "er", "dd"].map(String::from)
        );
        assert_eq!(
            rows(v.clone(), 100, true)[0],
            "views main · run-1 · ›ok-2 ✓ · bad-3 ✗ · halt-4 ■"
        );
        assert_eq!(
            rows(v, 40, true)[0],
            "views ‹ ›ok-2 ✓ ›  3/5",
            "too many for 40 columns: the one on screen"
        );
    }
}
