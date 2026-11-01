//! List 2 · System feedback: toasts, the retry banner, the update notice,
//! the git slot, the status line, the exit summary, notifications.

use serde::Deserialize;

use crate::{BoxOpts, Item, Line, Seg, boxed, fit, g, keys, lr, para, pr, ps, sel, sp, spin, t};

use super::chrome::{FooterView, footer_lines, input_box};
use super::content::bar;
use super::{err_lines, out};

// ── L2·30 · Toasts ──────────────────────────────────────────────────────────

/// A toast.
#[derive(Clone, Debug, Deserialize)]
pub struct Toast {
    /// `success`, `info`, `warning`.
    pub kind: String,
    /// What it says.
    pub text: String,
}

/// Toasts over the input (at most two).
#[derive(Clone, Debug, Deserialize)]
pub struct ToastView {
    /// Oldest first.
    pub toasts: Vec<Toast>,
}

/// One toast row, right-aligned.
#[must_use]
pub fn toast_line(x: &Toast, w: usize, m: bool) -> Line {
    let (glyph, c, word) = match x.kind.as_str() {
        "info" => ("i", "ch", "info"),
        "warning" => ("▲", "at", "warn"),
        _ => ("✓", "ok", "ok"),
    };
    lr(
        vec![],
        vec![g(m, glyph, word, c), t(format!(" {}", x.text), "i")],
        w,
        true,
    )
}

/// Right-aligned on the row above the input; never focused.
#[must_use]
pub fn toast(p: &ToastView, w: usize, m: bool) -> Vec<Item> {
    let mut o: Vec<Line> = p.toasts.iter().map(|x| toast_line(x, w, m)).collect();
    o.extend(input_box(vec![t("› ", "ac"), t(" ", "cur")], w, m));
    out(o)
}

// ── L2·31 · Retry banner ────────────────────────────────────────────────────

/// A request backing off.
#[derive(Clone, Debug, Deserialize)]
pub struct RetryView {
    /// `waiting`, `retrying`, `gave-up`.
    #[serde(default = "waiting")]
    pub state: String,
    /// The mono word: `retry`, `rate limit`.
    #[serde(default = "retry_word")]
    pub word: String,
    /// What happened and which attempt: `network unreachable · retry 2/5 in`.
    #[serde(default)]
    pub text: String,
    /// The countdown: `8s`.
    #[serde(default)]
    pub countdown: String,
    /// How much of the wait is left, 0–10.
    #[serde(default)]
    pub left: u32,
}

fn waiting() -> String {
    "waiting".into()
}

fn retry_word() -> String {
    "retry".into()
}

/// One row and a draining bar above the input.
#[must_use]
pub fn retry(p: &RetryView, w: usize, m: bool) -> Vec<Item> {
    match p.state.as_str() {
        "retrying" => {
            return out(vec![
                fit(vec![spin("lv"), t(format!(" {}", p.text), "d")], w),
                vec![],
            ]);
        }
        "gave-up" => return out(err_lines(&p.text, w, m)),
        _ => {}
    }
    let bw = 20.min(w.saturating_sub(10));
    let mut b = bar(f64::from(p.left), 10.0, bw, m, "at");
    b.push(t("  r now · esc cancel", "d"));
    out(vec![
        fit(
            vec![
                g(m, "▲", &p.word, "at"),
                t(format!(" {} ", p.text), "at"),
                t(pr(&p.countdown, 3), "b"),
            ],
            w,
        ),
        fit(b, w),
    ])
}

// ── L2·32 · Update-available notice ─────────────────────────────────────────

/// A newer runtime.
#[derive(Clone, Debug, Deserialize)]
pub struct UpdateView {
    /// `available`, `installing`, `done`, `failed`, `managed`.
    #[serde(default = "available")]
    pub state: String,
    /// The version available.
    pub latest: String,
    /// The version running.
    #[serde(default)]
    pub current: String,
    /// Install progress, percent.
    #[serde(default)]
    pub progress: u32,
    /// What failed, and the fix.
    #[serde(default)]
    pub error: Option<String>,
    /// The cursor is on it.
    #[serde(default)]
    pub selected: bool,
}

fn available() -> String {
    "available".into()
}

/// One dim line under the banner at launch.
#[must_use]
pub fn update(p: &UpdateView, w: usize, m: bool) -> Vec<Item> {
    let v = &p.latest;
    let l = match p.state.as_str() {
        "installing" => {
            let mut l = vec![t("↑ ", "ac"), t(format!("installing {v} "), "d")];
            l.extend(bar(f64::from(p.progress), 100.0, 12, m, "ac"));
            l.push(t(format!(" {}%", p.progress), "d"));
            l
        }
        "failed" => return out(err_lines(p.error.as_deref().unwrap_or(""), w, m)),
        "managed" => vec![
            t("↑ ", "dd"),
            t(
                format!("{v} available · updates are managed by your org"),
                "d",
            ),
        ],
        "done" => vec![
            g(m, "✓", "done", "ok"),
            t(
                format!(" updated to {v} · restart to apply (ctrl+c, orrery --resume)"),
                "d",
            ),
        ],
        _ => vec![
            t("↑ ", "ac"),
            t(format!("orrery {v} available "), "i"),
            t(
                format!("(you have {}) · /update · x dismiss", p.current),
                "d",
            ),
        ],
    };
    let l = fit(l, w);
    out(vec![if p.selected { sel(l) } else { l }])
}

// ── L2·33 · Git status slot ─────────────────────────────────────────────────

/// The workspace's git state.
#[derive(Clone, Debug, Deserialize)]
pub struct GitView {
    /// `ok`, `loading`, `none`, `error`, `detached`.
    #[serde(default = "ok")]
    pub state: String,
    /// The branch (or the short sha when detached).
    #[serde(default)]
    pub branch: String,
    /// Files changed.
    #[serde(default)]
    pub dirty: u32,
    /// Commits ahead.
    #[serde(default)]
    pub ahead: u32,
    /// Commits behind.
    #[serde(default)]
    pub behind: u32,
    /// What is wrong, and the fix.
    #[serde(default)]
    pub error: Option<String>,
}

fn ok() -> String {
    "ok".into()
}

/// The git slot's runs.
#[must_use]
pub fn git_line(p: &GitView, m: bool) -> Line {
    match p.state.as_str() {
        "loading" => vec![t(format!("⎇ {} ", p.branch), "d"), spin("d")],
        "none" => vec![t("no git", "d")],
        "error" => vec![
            g(m, "✗", "git", "er"),
            t(format!(" {}", p.error.as_deref().unwrap_or("")), "er"),
        ],
        "detached" => vec![
            t("⎇ ", "d"),
            t(format!("@{}", p.branch), "at"),
            t(" detached", "d"),
        ],
        _ => vec![
            t("⎇ ", "d"),
            t(&p.branch, "d2"),
            t(format!(" *{}", p.dirty), "at"),
            t(format!(" ↑{}", p.ahead), "d"),
            t(format!(" ↓{}", p.behind), "d"),
        ],
    }
}

/// Branch, dirty count, ahead/behind, in plain marks.
#[must_use]
pub fn git(p: &GitView, w: usize, m: bool) -> Vec<Item> {
    out(vec![fit(git_line(p, m), w)])
}

// ── L2·34 · Customizable status line ────────────────────────────────────────

/// A slot on the status line.
#[derive(Clone, Debug, Deserialize)]
pub struct Slot {
    /// `mode`, `git`, `ctx`, `cmd`, `model`.
    pub kind: String,
    /// What it shows.
    #[serde(default)]
    pub text: String,
    /// What it shows in mono, when that differs.
    #[serde(default)]
    pub mono: Option<String>,
    /// A command slot's label.
    #[serde(default)]
    pub label: String,
    /// A command slot's state: `ok`, `loading`, `error`.
    #[serde(default = "ok")]
    pub state: String,
}

/// `statusline = [...]` and what it draws.
#[derive(Clone, Debug, Deserialize)]
pub struct StatusLineView {
    /// The config value, as written.
    pub config: String,
    /// The slots, drawn.
    #[serde(default)]
    pub slots: Vec<Slot>,
    /// The slot being edited, by index.
    #[serde(default)]
    pub editing: Option<usize>,
    /// Nothing configured: the default footer instead.
    #[serde(default)]
    pub footer: Option<FooterView>,
}

fn slot_runs(s: &Slot, m: bool) -> Vec<Seg> {
    match s.kind.as_str() {
        "mode" => vec![t(
            if m {
                s.mono.clone().unwrap_or_else(|| s.text.clone())
            } else {
                s.text.clone()
            },
            "ac",
        )],
        "model" => vec![t(&s.text, "d2")],
        "cmd" => match s.state.as_str() {
            "error" => vec![g(m, "✗", "cmd", "er"), t(format!(" {}", s.text), "er")],
            "loading" => vec![t(format!("{} ", s.label), "d"), spin("d")],
            _ => vec![t(format!("{}: ", s.label), "d"), t(&s.text, "i")],
        },
        _ => vec![t(&s.text, "d")],
    }
}

/// The slots, left to right.
#[must_use]
pub fn statusline(p: &StatusLineView, w: usize, m: bool) -> Vec<Item> {
    if let Some(f) = &p.footer {
        let first = footer_lines(f, w, m).into_iter().next().unwrap_or_default();
        return out(vec![
            fit(vec![t(&p.config, "d"), t("  → default layout", "d")], w),
            vec![],
            fit(first, w),
        ]);
    }
    let cfg = fit(vec![t("statusline = ", "d"), t(&p.config, "i")], w);
    if let Some(e) = p.editing {
        let mut l = Vec::new();
        for (i, s) in p.slots.iter().enumerate() {
            l.push(if i == e {
                t(format!(" {} ", s.kind), "btn")
            } else if m {
                t(format!("[{}]", s.kind), "chip")
            } else {
                t(format!(" {} ", s.kind), "chip")
            });
            l.push(sp(1));
        }
        return out(vec![
            cfg,
            vec![],
            fit(l, w),
            keys("←→ move slot|d remove|a add|enter save", w, 0),
        ]);
    }
    let mut l = Vec::new();
    for (i, s) in p.slots.iter().enumerate() {
        if i > 0 {
            l.push(sp(2));
        }
        l.extend(slot_runs(s, m));
    }
    out(vec![cfg, vec![], fit(l, w)])
}

// ── L2·35 · Exit summary ────────────────────────────────────────────────────

/// Printed to the normal screen on the way out.
#[derive(Clone, Debug, Deserialize)]
pub struct ExitView {
    /// The harness.
    #[serde(default)]
    pub harness: Option<String>,
    /// `(label, value)` rows: duration, cost, files.
    #[serde(default)]
    pub rows: Vec<(String, String)>,
    /// The resume command.
    #[serde(default)]
    pub resume: Option<String>,
    /// Why the session was not saved, and what to do.
    #[serde(default)]
    pub error: Option<String>,
}

/// Duration, cost, files changed, the exact resume command.
#[must_use]
pub fn exit(p: &ExitView, w: usize, m: bool) -> Vec<Item> {
    let Some(h) = &p.harness else {
        return out(vec![fit(
            vec![
                t("orrery ", "b"),
                t("· session ended · no turns · nothing to resume", "d"),
            ],
            w,
        )]);
    };
    let row = |k: &str, v: &str, c: &str| fit(vec![sp(2), t(ps(k, 10), "d"), t(v, c)], w);
    let mut o = vec![fit(
        vec![t("orrery ", "b"), t(format!("· {h} · session ended"), "d")],
        w,
    )];
    for (k, v) in &p.rows {
        o.push(row(k, v, "i"));
    }
    if let Some(e) = &p.error {
        o.extend(para(
            vec![sp(2), g(m, "✗", "error", "er"), sp(1)],
            e,
            w,
            "er",
            None,
        ));
    } else if let Some(r) = &p.resume {
        o.push(row("resume", r, "b"));
    }
    out(o)
}

// ── L2·36 · Turn-complete notification ──────────────────────────────────────

/// What the terminal is told when a turn ends or needs you.
#[derive(Clone, Debug, Deserialize)]
pub struct NotifyView {
    /// The window title.
    pub title: String,
    /// The OS notification's body.
    #[serde(default)]
    pub body: String,
    /// The window has focus: title only.
    #[serde(default)]
    pub focused: bool,
    /// Notifications off.
    #[serde(default)]
    pub off: bool,
}

/// Title, bell, OS notification.
#[must_use]
pub fn notify(p: &NotifyView, w: usize, _m: bool) -> Vec<Item> {
    let mut o = vec![fit(vec![t("title  ", "d"), t(&p.title, "i")], w)];
    if p.off {
        o.push(fit(
            vec![t("notify ", "d"), t("off · /config notify on", "d")],
            w,
        ));
    } else if p.focused {
        o.push(fit(
            vec![t("bell   ", "d"), t("— (window focused)", "d")],
            w,
        ));
    } else {
        o.push(fit(vec![t("bell   ", "d"), t("␇ BEL", "i")], w));
        o.extend(boxed(
            vec![vec![t("Orrery", "b")], vec![t(&p.body, "i")]],
            w.min(44),
            &BoxOpts {
                t: Some(vec![t("OS", "d")]),
                ..Default::default()
            },
        ));
    }
    out(o)
}
