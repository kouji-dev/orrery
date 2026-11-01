//! List 2 · Input & navigation: @-mentions, attachments, the palette,
//! search, help, message actions, rewind. (The vim indicator is a prop of the
//! input, element 8.)

use serde::Deserialize;

use crate::{BoxOpts, Item, Line, boxed, dim, fit, g, keys, lr, para, ps, sel, sp, spin, t, tr_l};

use super::chrome::input_box;
use super::content::{Runs, runs};
use super::{arrow, err_lines, hl, out, ov};

fn chip(text: &str, m: bool) -> crate::Seg {
    if m {
        t(format!("[{text}]"), "i")
    } else {
        t(format!(" {text} "), "chip")
    }
}

// ── L2·1 · @-mention picker ─────────────────────────────────────────────────

/// A match.
#[derive(Clone, Debug, Deserialize)]
pub struct MentionItem {
    /// The path or symbol.
    pub path: String,
    /// `file`, `dir`, or where a symbol is (`ƒ retry.ts:4`).
    pub meta: String,
}

/// The `@` picker above the input.
#[derive(Clone, Debug, Deserialize)]
pub struct MentionView {
    /// What follows the `@`.
    pub query: String,
    /// What is typed in the input.
    #[serde(default)]
    pub typed: String,
    /// The matches.
    #[serde(default)]
    pub items: Vec<MentionItem>,
    /// The cursor.
    #[serde(default)]
    pub selected: usize,
    /// `ready`, `indexing`, `error`, `outside`, `chip`.
    #[serde(default = "super::chrome_ready")]
    pub state: String,
    /// While indexing: what.
    #[serde(default)]
    pub note: Option<String>,
    /// What failed; the path outside the workspace.
    #[serde(default)]
    pub error: Option<String>,
    /// A picked mention, as a chip in the input.
    #[serde(default)]
    pub chip: Option<String>,
}

/// Fuzzy file and symbol search over the workspace; a pick becomes a chip.
#[must_use]
pub fn mention(p: &MentionView, w: usize, m: bool) -> Vec<Item> {
    if let Some(c) = &p.chip {
        let mut o = input_box(
            vec![chip(c, m), sp(1), t(&p.typed, "i"), t(" ", "cur")],
            w,
            m,
        );
        o.push(keys("backspace remove chip|← select chip", w, 2));
        return out(o);
    }
    let mut rows: Vec<Line> = Vec::new();
    match p.state.as_str() {
        "error" => rows.extend(err_lines(p.error.as_deref().unwrap_or(""), w - 4, m)),
        "outside" => {
            rows.push(vec![t(p.error.as_deref().unwrap_or(""), "dd")]);
            rows.push(vec![t("outside the workspace · /trust add a folder", "d")]);
        }
        _ if p.items.is_empty() => {
            rows.push(vec![t(format!("no file matches @{}", p.query), "d")]);
            rows.push(vec![t("esc closes · @@ types a literal @", "d")]);
        }
        _ => {
            for (i, it) in p.items.iter().enumerate() {
                let on = i == p.selected;
                let mut l = vec![arrow(on)];
                l.extend(hl(&it.path, &p.query, m));
                let l = lr(l, vec![t(&it.meta, "d")], w - 4, true);
                rows.push(if on { sel(l) } else { l });
            }
            if p.state == "indexing" {
                rows.push(vec![
                    spin("d"),
                    t(format!(" {}", p.note.as_deref().unwrap_or("")), "d"),
                ]);
            }
        }
    }
    let mut o = boxed(
        rows,
        w,
        &BoxOpts {
            t: Some(vec![t("@ files", "d")]),
            ..Default::default()
        },
    );
    o.extend(input_box(
        vec![t("› ", "ac"), t(&p.typed, "i"), t(" ", "cur")],
        w,
        m,
    ));
    out(o)
}

// ── L2·2 · Attachment chips ─────────────────────────────────────────────────

/// An attachment.
#[derive(Clone, Debug, Deserialize)]
pub struct AttachChip {
    /// `image #1 · 240 KB`.
    pub text: String,
    /// `ready`, `uploading`, `rejected`, `unsupported`.
    #[serde(default = "ready_s")]
    pub state: String,
}

fn ready_s() -> String {
    "ready".into()
}

/// The input with its attachments on the first row.
#[derive(Clone, Debug, Deserialize)]
pub struct AttachView {
    /// The chips.
    pub chips: Vec<AttachChip>,
    /// The chip under the cursor.
    #[serde(default)]
    pub selected: Option<usize>,
    /// What is typed.
    #[serde(default)]
    pub typed: String,
    /// What is wrong, and the fix: `error` or `warn`.
    #[serde(default)]
    pub message: Option<(String, String)>,
    /// Key hints under the box.
    #[serde(default)]
    pub hint: String,
}

/// Chips on their own row inside the input.
#[must_use]
pub fn attach(p: &AttachView, w: usize, m: bool) -> Vec<Item> {
    let mut r1 = Vec::new();
    for (i, c) in p.chips.iter().enumerate() {
        if i > 0 {
            r1.push(sp(1));
        }
        r1.push(if p.selected == Some(i) {
            if m {
                t(format!("[{}]", c.text), "inv")
            } else {
                t(format!(" {} ", c.text), "chip sel2")
            }
        } else {
            match c.state.as_str() {
                "rejected" => {
                    if m {
                        t(format!("[{}]", c.text), "b")
                    } else {
                        t(format!(" {} ", c.text), "chip er")
                    }
                }
                "unsupported" => {
                    if m {
                        t(format!("[{}]", c.text), "d")
                    } else {
                        t(format!(" {} ", c.text), "chip dd")
                    }
                }
                _ => chip(&c.text, m),
            }
        });
    }
    let mut o = boxed(
        vec![r1, vec![t("› ", "ac"), t(&p.typed, "i"), t(" ", "cur")]],
        w,
        &BoxOpts {
            c: if m { "i".into() } else { "ac".into() },
            k: if m {
                crate::BoxKind::Heavy
            } else {
                crate::BoxKind::Round
            },
            ..Default::default()
        },
    );
    match &p.message {
        Some((kind, text)) => {
            let (glyph, word, c) = if kind == "error" {
                ("✗", "error", "er")
            } else {
                ("▲", "warn", "at")
            };
            o.extend(para(
                vec![sp(2), g(m, glyph, word, c), sp(1)],
                text,
                w,
                c,
                None,
            ));
        }
        None => o.push(keys(&p.hint, w, 2)),
    }
    out(o)
}

// ── L2·3 · Command palette ──────────────────────────────────────────────────

/// A palette entry.
#[derive(Clone, Debug, Deserialize)]
pub struct PaletteItem {
    /// A command, a setting key, a session title.
    pub label: String,
    /// What it does, its value, when.
    #[serde(default)]
    pub detail: String,
    /// Listed, not runnable now.
    #[serde(default)]
    pub disabled: bool,
}

/// A group of entries.
#[derive(Clone, Debug, Deserialize)]
pub struct PaletteGroup {
    /// `commands`, `settings`, `sessions`.
    pub label: String,
    /// Its entries.
    #[serde(default)]
    pub items: Vec<PaletteItem>,
    /// Still loading: what.
    #[serde(default)]
    pub loading: Option<String>,
    /// What failed.
    #[serde(default)]
    pub error: Option<String>,
}

/// ctrl+k.
#[derive(Clone, Debug, Deserialize)]
pub struct PaletteView {
    /// What is typed.
    #[serde(default)]
    pub query: String,
    /// The groups.
    #[serde(default)]
    pub groups: Vec<PaletteGroup>,
    /// The entry under the cursor, by label.
    #[serde(default)]
    pub selected: Option<String>,
}

/// Every command, setting and recent session in one fuzzy list.
#[must_use]
pub fn palette(p: &PaletteView, w: usize, m: bool) -> Vec<Item> {
    let q = p.query.as_str();
    let mut first = vec![t("› ", "ac"), t(q, "i"), t(" ", "cur")];
    if q.is_empty() {
        first.push(t("search commands, settings, sessions", "d"));
    }
    let mut rows = vec![first, vec![]];
    let none = p
        .groups
        .iter()
        .all(|g| g.items.is_empty() && g.loading.is_none() && g.error.is_none());
    if none {
        rows.push(vec![t(format!("nothing matches \"{q}\""), "d")]);
        rows.push(vec![t(
            "try a command name, a setting key or a session title",
            "d",
        )]);
    }
    for grp in p.groups.iter().filter(|_| !none) {
        rows.push(vec![t(&grp.label, "d")]);
        for it in &grp.items {
            let on = p.selected.as_deref() == Some(it.label.as_str());
            let mut l = vec![arrow(on)];
            if it.disabled {
                l.push(t(&it.label, "dd"));
            } else {
                l.extend(hl(&it.label, q, m));
            }
            // A detail longer than the room left is cut, not dropped.
            let room = (w - 4).saturating_sub(crate::len(&l) + 2);
            let l = lr(
                l,
                vec![t(
                    crate::tr(&it.detail, room),
                    if it.disabled { "dd" } else { "d" },
                )],
                w - 4,
                true,
            );
            rows.push(if on { sel(l) } else { l });
        }
        if let Some(x) = &grp.loading {
            rows.push(vec![spin("d"), t(format!(" {x}"), "d")]);
        }
        if let Some(e) = &grp.error {
            rows.extend(err_lines(e, w - 4, m));
        }
    }
    out(boxed(
        rows,
        w,
        &BoxOpts {
            t: Some(vec![t("ctrl+k", "d")]),
            r: Some(vec![t("esc", "d")]),
            c: if m { "i".into() } else { "ac".into() },
            k: if m {
                crate::BoxKind::Heavy
            } else {
                crate::BoxKind::Round
            },
            ..Default::default()
        },
    ))
}

// ── L2·4 · History & transcript search ──────────────────────────────────────

/// ctrl+r in the input, or `/` in the thread.
#[derive(Clone, Debug, Deserialize)]
pub struct SearchView {
    /// `history` or `transcript`.
    pub scope: String,
    /// What is typed.
    pub query: String,
    /// `3 of 12`, `2/12`.
    #[serde(default)]
    pub count: String,
    /// `ready`, `searching`, `empty`, `error`.
    #[serde(default = "super::chrome_ready")]
    pub state: String,
    /// The history entry that matches.
    #[serde(default)]
    pub entry: String,
    /// The thread rows in view, matches marked `hl` (current) and `hl2`.
    #[serde(default)]
    pub rows: Vec<Runs>,
    /// While searching: what.
    #[serde(default)]
    pub note: Option<String>,
    /// What is wrong with the query, and the fix.
    #[serde(default)]
    pub error: Option<String>,
}

/// The search row, or the history label in the input.
#[must_use]
pub fn search(p: &SearchView, w: usize, m: bool) -> Vec<Item> {
    if p.scope == "history" {
        let h = if m { "inv" } else { "hl" };
        let mut row = vec![t("history › ", "b ac")];
        let lower = p.entry.to_lowercase();
        match lower
            .find(&p.query.to_lowercase())
            .filter(|_| !p.query.is_empty())
        {
            Some(b) => {
                let i = lower[..b].chars().count();
                let n = p.query.chars().count();
                row.push(t(p.entry.chars().take(i).collect::<String>(), "i"));
                row.push(t(p.entry.chars().skip(i).take(n).collect::<String>(), h));
                row.push(t(p.entry.chars().skip(i + n).collect::<String>(), "i"));
            }
            None => row.push(t(&p.entry, "i")),
        }
        row.push(t(" ", "cur"));
        let mut o = boxed(
            vec![row],
            w,
            &BoxOpts {
                c: if m { "i".into() } else { "ac".into() },
                k: if m {
                    crate::BoxKind::Heavy
                } else {
                    crate::BoxKind::Round
                },
                r: Some(vec![t(&p.count, "d")]),
                ..Default::default()
            },
        );
        o.push(keys("ctrl+r older|enter use|esc cancel", w, 2));
        return out(o);
    }
    let bar = |right: Line, c: &str| {
        fit(
            lr(
                vec![t("/ ", &format!("b {c}")), t(&p.query, "i"), t(" ", "cur")],
                right,
                w,
                true,
            ),
            w,
        )
    };
    let th: Vec<Line> = p.rows.iter().map(|r| fit(runs(r), w)).collect();
    let o = match p.state.as_str() {
        "error" => {
            let mut o = vec![bar(vec![g(m, "✗", "regex", "er")], "er")];
            o.extend(para(
                vec![sp(2)],
                p.error.as_deref().unwrap_or(""),
                w,
                "er",
                None,
            ));
            o
        }
        "searching" => {
            let mut o: Vec<Line> = th.into_iter().map(dim).collect();
            o.push(bar(
                vec![
                    spin("d"),
                    t(format!(" {}", p.note.as_deref().unwrap_or("")), "d"),
                ],
                "ac",
            ));
            o
        }
        "empty" => {
            let mut o: Vec<Line> = th.into_iter().map(dim).collect();
            o.push(bar(vec![t("no matches", "d")], "ac"));
            o.push(vec![t("  esc closes · ctrl+e toggles regex", "d")]);
            o
        }
        _ => {
            let mut o = th;
            o.push(bar(
                vec![t(&p.count, "d2"), t("  n next · N prev", "d")],
                "ac",
            ));
            o
        }
    };
    out(o)
}

// ── L2·5 · Help & key sheet ─────────────────────────────────────────────────

/// A key.
#[derive(Clone, Debug, Deserialize)]
pub struct KeyV {
    /// The key.
    pub key: String,
    /// What it does.
    pub action: String,
    /// Off in this state.
    #[serde(default)]
    pub disabled: bool,
}

/// `?` on an empty input.
#[derive(Clone, Debug, Deserialize)]
pub struct HelpView {
    /// Every key.
    pub keys: Vec<KeyV>,
    /// What is typed to filter them.
    #[serde(default)]
    pub filter: Option<String>,
    /// Why some keys are off.
    #[serde(default)]
    pub note: Option<String>,
    /// Rows in view below 64 columns.
    #[serde(default)]
    pub visible: Option<usize>,
}

/// Every key in two columns at ≥64 columns, one below; typing filters.
#[must_use]
pub fn help(p: &HelpView, w: usize, m: bool) -> Vec<Item> {
    let ks: Vec<&KeyV> = match &p.filter {
        Some(f) => p
            .keys
            .iter()
            .filter(|k| k.action.contains(f.as_str()))
            .collect(),
        None => p.keys.iter().collect(),
    };
    let two = w >= 64;
    let cw = if two { (w - 6) / 2 } else { w - 4 };
    let cell = |k: &KeyV| -> Line {
        vec![
            t(ps(&k.key, 12), if k.disabled { "dd" } else { "b" }),
            t(
                ps(&k.action, cw.saturating_sub(12)),
                if k.disabled { "dd" } else { "d" },
            ),
        ]
    };
    let mut rows: Vec<Line> = Vec::new();
    if let Some(f) = &p.filter {
        let mut l = vec![t("filter › ", "ac"), t(f, "i")];
        if !ks.is_empty() {
            l.push(t(" ", "cur"));
        }
        rows.push(l);
        rows.push(vec![]);
    }
    if ks.is_empty() {
        rows.push(vec![t("no key matches · backspace to edit", "d")]);
    } else if two {
        let h = ks.len().div_ceil(2);
        for i in 0..h {
            let mut l = cell(ks[i]);
            l.push(sp(2));
            if let Some(k) = ks.get(i + h) {
                l.extend(cell(k));
            }
            rows.push(l);
        }
    } else {
        for k in ks.iter().take(p.visible.unwrap_or(usize::MAX)) {
            rows.push(cell(k));
        }
    }
    if let Some(n) = &p.note {
        rows.push(vec![]);
        rows.push(vec![t(n, "d")]);
    }
    out(ov_keys(rows, w, m))
}

fn ov_keys(rows: Vec<Line>, w: usize, m: bool) -> Vec<Line> {
    ov(rows, w, m, "keys", Some("? or esc"))
}

// ── L2·6 · Vim-mode indicator ───────────────────────────────────────────────
// The input's `vim` prop (element 8); `el::render("vim", …)` draws the input.

// ── L2·7 · Message actions ──────────────────────────────────────────────────

/// An action on a message.
#[derive(Clone, Debug, Deserialize)]
pub struct ActionV {
    /// Its key.
    pub key: String,
    /// What it does.
    pub label: String,
    /// Off, with a note saying why.
    #[serde(default)]
    pub disabled: bool,
}

/// The row under a selected message.
#[derive(Clone, Debug, Deserialize)]
pub struct ActionsView {
    /// The selected message's first row.
    pub message: String,
    /// The actions.
    pub actions: Vec<ActionV>,
    /// The action with focus, by key.
    #[serde(default)]
    pub focused: Option<String>,
    /// While one runs: what.
    #[serde(default)]
    pub busy: Option<String>,
    /// What failed.
    #[serde(default)]
    pub error: Option<String>,
    /// Why one is off.
    #[serde(default)]
    pub note: Option<String>,
}

/// Copy, retry, edit & resend, fork — one row, single-letter keys.
#[must_use]
pub fn actions(p: &ActionsView, w: usize, m: bool) -> Vec<Item> {
    let mut o = vec![sel(fit(vec![t("● ", "i"), t(&p.message, "i")], w))];
    if let Some(b) = &p.busy {
        o.push(vec![sp(2), spin("d"), t(format!(" {b}"), "d")]);
    } else {
        let mut row = vec![sp(2)];
        for (i, a) in p.actions.iter().enumerate() {
            if i > 0 {
                row.push(sp(2));
            }
            if p.focused.as_deref() == Some(a.key.as_str()) {
                row.push(t(format!("{} {}", a.key, a.label), "btn"));
            } else {
                row.push(t(&a.key, if a.disabled { "dd" } else { "b" }));
                row.push(t(
                    format!(" {}", a.label),
                    if a.disabled { "dd" } else { "d" },
                ));
            }
        }
        o.push(fit(row, w));
    }
    if let Some(e) = &p.error {
        o.extend(para(
            vec![sp(2), g(m, "✗", "error", "er"), sp(1)],
            e,
            w,
            "er",
            None,
        ));
    }
    if let Some(n) = &p.note {
        o.push(vec![sp(2), t(n, "d")]);
    }
    out(o)
}

// ── L2·8 · Rewind / checkpoint picker ───────────────────────────────────────

/// A file a turn changed.
#[derive(Clone, Debug, Deserialize)]
pub struct FileStat {
    /// Its path.
    pub path: String,
    /// `+3 −1`.
    pub stat: String,
}

/// A turn to rewind to.
#[derive(Clone, Debug, Deserialize)]
pub struct RewindTurn {
    /// Its number.
    pub n: String,
    /// Its prompt, short.
    pub prompt: String,
    /// How long ago.
    pub at: String,
    /// The files it changed.
    #[serde(default)]
    pub files: Vec<FileStat>,
    /// Whether a checkpoint was made before it.
    #[serde(default = "yes")]
    pub checkpoint: bool,
}

fn yes() -> bool {
    true
}

/// esc esc on an empty input.
#[derive(Clone, Debug, Deserialize)]
pub struct RewindView {
    /// Turns, newest first.
    #[serde(default)]
    pub turns: Vec<RewindTurn>,
    /// The cursor.
    #[serde(default)]
    pub selected: usize,
    /// While restoring: what.
    #[serde(default)]
    pub busy: Option<String>,
    /// What failed, and the way out.
    #[serde(default)]
    pub error: Option<String>,
    /// Key hints under the list.
    #[serde(default)]
    pub hint: Option<String>,
}

/// Turns with the files each changed; enter restores code and chat.
#[must_use]
pub fn rewind(p: &RewindView, w: usize, m: bool) -> Vec<Item> {
    let mut rows: Vec<Line> = Vec::new();
    if p.turns.is_empty() {
        rows.push(vec![t(
            "no checkpoints yet · they are made before each edit",
            "d",
        )]);
    }
    for (i, tn) in p.turns.iter().enumerate() {
        let on = i == p.selected;
        let dis = !tn.checkpoint;
        let right = if dis {
            "no checkpoint".to_owned()
        } else if !tn.files.is_empty() {
            format!("{} files", tn.files.len())
        } else {
            tn.at.clone()
        };
        let l = lr(
            vec![
                arrow(on),
                t(format!("{}  ", tn.n), "d"),
                t(
                    &tn.prompt,
                    if dis {
                        "dd"
                    } else if on {
                        "b"
                    } else {
                        "i"
                    },
                ),
            ],
            vec![t(right, "d")],
            w - 4,
            true,
        );
        rows.push(if on {
            sel(l)
        } else if dis {
            dim(l)
        } else {
            l
        });
        if on {
            for f in &tn.files {
                let mk = g(m, "~", "mod", "ch");
                let crate::Seg::T(glyph, _) = mk else {
                    unreachable!()
                };
                rows.push(lr(
                    vec![
                        sp(5),
                        t(glyph, if m { "d" } else { "ch" }),
                        t(format!(" {}", tr_l(&f.path, w.saturating_sub(22))), "d"),
                    ],
                    vec![t(&f.stat, "d")],
                    w - 4,
                    true,
                ));
            }
        }
    }
    if let Some(b) = &p.busy {
        rows.push(vec![]);
        rows.push(vec![spin("lv"), t(format!(" {b}"), "d")]);
    }
    if let Some(e) = &p.error {
        rows.push(vec![]);
        rows.extend(err_lines(e, w - 4, m));
    }
    if let Some(h) = &p.hint {
        rows.push(vec![]);
        rows.push(keys(h, w - 4, 0));
    }
    out(ov(rows, w, m, "rewind", Some("esc esc")))
}
