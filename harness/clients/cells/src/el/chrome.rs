//! List 1 · Chrome, Tier 1: banner, thread, turn, status pin, reasoning fold,
//! dock, consent bar, input, slash completion, queued messages, footer.

use serde::Deserialize;

use crate::{
    Blk, BoxKind, BoxOpts, Fill, Item, Line, boxed, center, dim, fit, g, keys, len, lr, pad, para, ps, rule_d, sel,
    sp, spin, t, tr_l, wrap,
};

use super::block::{Block, blocks};
use super::{de_flag, out};

fn accent_box(m: bool) -> BoxOpts {
    BoxOpts { c: if m { "i".into() } else { "ac".into() }, k: if m { BoxKind::Heavy } else { BoxKind::Round }, ..Default::default() }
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
        vec![g(m, "▲", "untrusted", "at"), t(" untrusted · tools off · /trust", "at")]
    };
    let ml = if p.state == "loading" {
        vec![spin("lv"), t(" resolving model…", "d")]
    } else if let Some(model) = &p.model {
        vec![t("model ", "d"), t(model, "i"), t(format!(" · {}", p.provider.as_deref().unwrap_or("")), "d")]
    } else {
        vec![g(m, "▲", "no model", "at"), t(" none · /model to pick one", "at")]
    };
    let br = p.branch.as_deref();
    if w >= 64 && !m {
        let rw = w - 17;
        // A long path gives way from the left before the branch does.
        let room = br.map_or(rw, |b| rw.saturating_sub(b.chars().count() + 4));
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
            fill: Fill::Pixel(p.state.clone()),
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
    let title = if m { vec![t("orrery", "b")] } else { vec![crate::Seg::Px(p.state.clone()), t(" orrery", "b")] };
    out(boxed(
        body,
        w,
        &BoxOpts {
            t: Some(title),
            r: Some(vec![t(version_label(p), "d")]),
            c: if p.error.is_some() { "er".into() } else { "dd".into() },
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
    center(vec![t("── ", "ac"), t(format!("↓ {n} new"), "b ac"), t(" · end ──", "ac")], w)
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
            let mut r = para(vec![g(m, "✗", "error", "er"), sp(1)], p.error.as_deref().unwrap_or(""), cw, "er", None);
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
    let trk = if p.mode == ThreadMode::Scrolled { p.track } else { None };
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
        crate::Seg::Px(p.state.clone())
    };
    let l1 = vec![mk, t(format!(" {}", p.title), if m { "b" } else { c }), t(format!(" · {}", p.elapsed), "d")];
    let right = match p.tokens.as_deref() {
        Some(x) if !x.is_empty() => vec![t(x, "d")],
        _ => vec![],
    };
    out(vec![lr(l1, right, w, false), fit(vec![sp(if m { 1 } else { 3 }), t(&p.detail, "d")], w)])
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
        if run { t("[thinking]", "b") } else { t("[thought]", "i") }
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
        o.push(vec![sp(2), t("network dropped; the turn will retry · r retry now", "d")]);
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
    let hd = rule_d(w, vec![t(&p.title, "b")], step.clone(), if p.state == "error" { "er" } else { "ac" });
    let q = vec![sp(2), t(&p.prompt, "i")];
    let rows: Vec<Line> = match p.state.as_str() {
        "answered" => vec![vec![
            g(m, "✓", "done", "ok"),
            t(format!(" {}", p.title), "i"),
            t(format!(" · {}", p.summary.as_deref().unwrap_or("")), "d"),
        ]],
        "busy" => vec![hd, q, vec![sp(2), spin("lv"), t(format!(" {}", p.busy.as_deref().unwrap_or("")), "d")]],
        "empty" => {
            let mut r = vec![hd, q];
            r.extend(para(vec![sp(2)], p.note.as_deref().unwrap_or(""), w, "d", None));
            r
        }
        "error" => {
            let mut r = vec![hd, q];
            r.extend(para(vec![sp(2), g(m, "✗", "error", "er"), sp(1)], p.error.as_deref().unwrap_or(""), w, "er", None));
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
            r.extend(super::content::form_lines(p.form.as_ref().expect("checked"), w, m, false));
            r
        }
        _ => {
            let mut r = vec![hd];
            if !p.prompt.is_empty() || !p.items.is_empty() {
                r.push(q);
            }
            let lw = if w < 60 { 17 } else { 20 };
            for (i, it) in p.items.iter().enumerate() {
                let on = i == p.selected;
                let detail = if w < 60 { it.detail.split(" · ").nth(1).unwrap_or(&it.detail).to_owned() } else { it.detail.clone() };
                let l = vec![
                    sp(2),
                    t(if on { "❯ " } else { "  " }, if on { "ac" } else { "" }),
                    t(ps(&it.label, lw), if on { "b" } else { "i" }),
                    t(detail, "d"),
                ];
                r.push(if on { sel(l) } else { l });
            }
            r
        }
    };
    out(rows)
}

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
    /// `asking`, `busy`, `blocked`, `no-allow`.
    #[serde(default = "asking")]
    pub state: String,
    /// The cursor.
    #[serde(default)]
    pub selected: usize,
    /// Requests queued behind this one.
    #[serde(default)]
    pub queued: usize,
}

/// The consent bar: a box, the command, why, and the choices.
#[must_use]
pub fn consent(p: &ConsentView, w: usize, m: bool) -> Vec<Item> {
    let block = p.state == "blocked";
    let c = if block { "er" } else { "at" };
    let wide = w >= 64;
    let title = if m {
        vec![t("[permission]", "b"), t(format!(" Allow {}?", p.tool), "b")]
    } else {
        vec![t(format!("Allow {}?", p.tool), &format!("b {c}"))]
    };
    let right = if p.queued > 0 {
        Some(vec![t(format!("+{} queued", p.queued), "d")])
    } else if wide {
        Some(vec![t("esc deny & stop", "d")])
    } else {
        None
    };
    let cmd = vec![t(&p.command, "i")];
    let why = vec![t(&p.detail, "d")];
    let off = p.state == "no-allow";
    let item = |i: usize, ch: &ConsentChoice| -> Line {
        let on = i == p.selected;
        let dis = off && i < 2;
        let s = vec![t(&ch.key, if dis { "dd" } else { "b" }), t(format!(" {}", ch.label), if dis { "dd" } else { "i" })];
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
    let mut body = vec![cmd.clone(), why.clone(), vec![]];
    if p.state == "busy" {
        body = vec![cmd, vec![spin("lv"), t(" allowed once · starting", "d")]];
    } else if block {
        body = vec![cmd, why, vec![], vec![t("Edit the policy, or tell Orrery another way. esc dismisses.", "d")]];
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
        for (i, ch) in p.choices.iter().enumerate() {
            body.push(item(i, ch));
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
                let mut l = if i == 0 { pre.clone() } else { vec![sp(len(&pre) as isize)] };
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
        body.insert(0, vec![t(format!(" {chip} "), "chip"), sp(1), t("ctrl+o view", "d")]);
    }
    let bl = p.vim.as_ref().map(|v| vec![t(v, if v == "NORMAL" { "b ac" } else { "d" })]);
    let r = p.lines.as_ref().map(|ls| vec![t(format!("{} lines", ls.len()), "d")]);
    let mut o = boxed(
        body,
        w,
        &BoxOpts { k: if f && m { BoxKind::Heavy } else { BoxKind::Round }, c: c.into(), t: bl, r, ..Default::default() },
    );
    match &p.error {
        Some(e) => o.extend(para(vec![sp(2), g(m, "✗", "error", "er"), sp(1)], e, w, "er", None)),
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
        rows.push(vec![t("!", "b ac"), t(format!(" {}", p.shell.as_deref().unwrap_or("")), "i")]);
        rows.push(vec![t("runs in your shell · output goes to the thread", "d")]);
    } else if it.is_empty() && p.state == "ready" {
        rows.push(vec![g(m, "✗", "none", "d"), t(format!(" no command {q}"), "d")]);
        rows.push(vec![t("tab clears · ! runs a shell command", "d")]);
    } else {
        // A window of `SLASH_ROWS` that follows the cursor, so every
        // command is reachable. The design has no "more" marker yet.
        let top = p.selected.saturating_sub(SLASH_ROWS - 1).min(it.len().saturating_sub(SLASH_ROWS));
        for (i, c) in it.iter().enumerate().skip(top).take(SLASH_ROWS) {
            let on = i == p.selected;
            let nl = c.name.chars().count();
            let mut l = vec![t(if on { "❯ " } else { "  " }, if on { "ac" } else { "" })];
            if c.disabled {
                l.push(t(&c.name, "dd"));
            } else {
                l.extend(name(&c.name));
            }
            if wide {
                let u = if c.usage.is_empty() { String::new() } else { format!(" {}", c.usage) };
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
            let u = if c.usage.is_empty() { String::new() } else { format!("{} · ", c.usage) };
            rows.push(vec![t(format!("  {u}{}", c.desc), "d")]);
        }
        if p.state == "loading" {
            rows.push(vec![spin("d"), t(format!(" {}", p.loading.as_deref().unwrap_or("")), "d")]);
        }
        if p.state == "error" {
            rows.extend(para(vec![g(m, "✗", "error", "er"), sp(1)], p.error.as_deref().unwrap_or(""), iw, "er", None));
        }
    }
    let mut o = boxed(
        rows,
        w,
        &BoxOpts { t: Some(vec![t("commands", "d")]), b: Some(vec![t("tab complete", "d")]), ..Default::default() },
    );
    o.extend(input_box(vec![t("› ", "ac"), t(q, "i"), t(" ", "cur")], w, m));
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
            "sending" => vec![t("⎿ ", "dd"), spin("lv"), t(" sending: ", "d"), t(&q.text, "i")],
            "dropped" => vec![t("⎿ ", "dd"), g(m, "✗", "dropped", "er"), t(" dropped: ", "er"), t(&q.text, "i")],
            "held" => vec![t("⎿ ", "dd"), t("held: ", "at"), t(&q.text, "i")],
            "kept" => vec![t("⎿ ", "dd"), t("kept: ", "at"), t(&q.text, "i")],
            _ => vec![t("⎿ ", "dd"), t("queued: ", "d"), t(&q.text, "i")],
        };
        let l = fit(l, w);
        o.push(if p.selected == Some(i) { sel(lr(l, vec![t("e edit · x drop", "d2")], w, false)) } else { l });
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
        vec![t(format!("ctx [{}{}] {pct}%", "#".repeat(f), ".".repeat(10 - f)), "d")]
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

/// The footer rows: one at ≥64 columns, two below.
#[must_use]
pub fn footer_lines(p: &FooterView, w: usize, m: bool) -> Vec<Line> {
    let (glyph, c, word) = mode_badge(&p.mode);
    let badge = if m { t(format!("[{word}]"), "b") } else { t(glyph, c) };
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
    if p.armed {
        let q = vec![t("press ctrl+c again to quit", "at")];
        return if w >= 64 { vec![lr(q, right, w, true)] } else { vec![q, lr(vec![], right, w, true)] };
    }
    if w >= 64 {
        let left = vec![badge, sp(2)];
        let mut rr = Vec::new();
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
    first.extend(keys(&p.hints, (w as isize - bw as isize - 2).max(0) as usize, 0));
    let left = if extra.is_empty() {
        vec![t(if p.tokens.is_none() { "— tok".to_owned() } else { p.tokens.clone().unwrap_or_default() }, "d")]
    } else {
        extra
    };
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
        assert!(first.contains("❯ /c00") && first.contains("/c05") && !first.contains("/c06"), "{first}");
        let last = shown(9);
        assert!(last.contains("❯ /c09") && last.contains("/c04") && !last.contains("/c03"), "{last}");
    }
}
