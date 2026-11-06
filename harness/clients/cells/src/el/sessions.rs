//! List 2 · Sessions & setup: resume, the session tree, OAuth, MCP, skills,
//! workspace trust, the first run, the theme picker.

use serde::Deserialize;

use crate::{
    Blk, BoxKind, BoxOpts, Fill, Item, Line, boxed, center, dim, fit, g, keys, len, lr, pad, para,
    ps, sel, sp, spin, t,
};

use super::block::{Block, ToolSt, blocks};
use super::content::{Runs, bar, runs};
use super::{arrow, err_lines, out, ov, warn_lines};

// ── L2·22 · Session resume picker ───────────────────────────────────────────

/// A past session.
#[derive(Clone, Debug, Deserialize)]
pub struct SessionRow {
    /// Its first prompt.
    pub title: String,
    /// Its branch.
    pub branch: String,
    /// How long ago.
    pub at: String,
    /// What it cost.
    pub cost: String,
    /// How many turns.
    pub turns: String,
    /// Open elsewhere: listed, locked.
    #[serde(default)]
    pub locked: Option<String>,
}

/// `orrery --resume`, `/resume`.
#[derive(Clone, Debug, Deserialize)]
pub struct ResumeView {
    /// Sessions, newest first.
    #[serde(default)]
    pub items: Vec<SessionRow>,
    /// The cursor.
    #[serde(default)]
    pub selected: usize,
    /// The selected session's last turn, as rows (the preview pane at ≥64
    /// columns).
    #[serde(default)]
    pub preview: Vec<Runs>,
    /// The same in one line, under the row below 64 columns.
    #[serde(default)]
    pub last: String,
    /// Older sessions still loading.
    #[serde(default)]
    pub loading: Option<String>,
    /// What failed.
    #[serde(default)]
    pub error: Option<String>,
}

/// Title, branch, cost; a preview pane on the right at ≥64 columns.
#[must_use]
pub fn resume(p: &ResumeView, w: usize, m: bool) -> Vec<Item> {
    if let Some(e) = &p.error {
        return out(ov(err_lines(e, w - 4, m), w, m, "Resume", None));
    }
    if p.items.is_empty() {
        return out(ov(
            vec![
                vec![t("no sessions in this folder", "i")],
                vec![t("start one by typing a prompt", "d")],
            ],
            w,
            m,
            "Resume",
            None,
        ));
    }
    let wide = w >= 64;
    let lw = if wide { 38 } else { w - 4 };
    let mut l: Vec<Line> = Vec::new();
    for (i, s) in p.items.iter().enumerate() {
        let on = i == p.selected;
        let dis = s.locked.is_some();
        let top = lr(
            vec![
                arrow(on),
                t(
                    &s.title,
                    if dis {
                        "dd"
                    } else if on {
                        "b"
                    } else {
                        "i"
                    },
                ),
            ],
            vec![t(&s.at, "d")],
            lw,
            true,
        );
        let mut sub = vec![
            sp(4),
            t(
                format!("⎇ {} · {} · {} turns", s.branch, s.cost, s.turns),
                "d",
            ),
        ];
        if let Some(x) = &s.locked {
            sub.push(t(format!(" · {x}"), "d"));
        }
        let sub = fit(sub, lw);
        l.push(if on {
            sel(top)
        } else if dis {
            dim(top)
        } else {
            top
        });
        l.push(if dis { dim(sub) } else { sub });
        if !wide && on {
            l.push(fit(vec![sp(4), t("│ ", "dd"), t(&p.last, "it d")], lw));
        }
    }
    if let Some(x) = &p.loading {
        l.push(vec![spin("d"), t(format!(" {x}"), "d")]);
    }
    let rows: Vec<Line> = if wide {
        l.into_iter()
            .enumerate()
            .map(|(i, r)| {
                let mut o = pad(r, lw);
                o.push(t("│ ", "dd"));
                if let Some(x) = p.preview.get(i) {
                    o.extend(runs(x));
                }
                o
            })
            .collect()
    } else {
        l
    };
    out(ov(
        rows,
        w,
        m,
        "Resume",
        if wide { Some("/ filter") } else { None },
    ))
}

// ── L2·23 · Session tree / branches ─────────────────────────────────────────

/// A turn in the tree.
#[derive(Clone, Debug, Deserialize)]
pub struct TreeTurn {
    /// The lane drawn before it: `├─`, `│ `, `└─`.
    #[serde(default)]
    pub lane: String,
    /// Its number (`3′` on a fork).
    pub n: String,
    /// Its prompt.
    pub prompt: String,
    /// Its branch.
    #[serde(default)]
    pub branch: Option<String>,
    /// You are here.
    #[serde(default)]
    pub current: bool,
}

/// Forks, with box-drawing lanes.
#[derive(Clone, Debug, Deserialize)]
pub struct SessionTreeView {
    /// Turns, in tree order.
    #[serde(default)]
    pub turns: Vec<TreeTurn>,
    /// The cursor.
    #[serde(default)]
    pub selected: usize,
    /// While switching: what.
    #[serde(default)]
    pub busy: Option<String>,
    /// What failed.
    #[serde(default)]
    pub error: Option<String>,
}

/// `●` a turn, `◉` where you are.
#[must_use]
pub fn session_tree(p: &SessionTreeView, w: usize, m: bool) -> Vec<Item> {
    if p.turns.is_empty() {
        return out(vec![vec![t(
            "one branch · f on any turn forks from it",
            "d",
        )]]);
    }
    let mut o: Vec<Line> = p
        .turns
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let on = i == p.selected;
            let mk = match (x.current, m) {
                (true, true) => "(*)",
                (true, false) => "◉",
                (false, true) => "( )",
                (false, false) => "●",
            };
            let l = lr(
                vec![
                    arrow(on),
                    t(&x.lane, "dd"),
                    t(format!("{mk} "), if x.current { "ac" } else { "d" }),
                    t(format!("{}  ", x.n), "d"),
                    t(&x.prompt, if on { "b" } else { "i" }),
                ],
                x.branch
                    .as_ref()
                    .map(|b| vec![t(b, if x.current { "d2" } else { "d" })])
                    .unwrap_or_default(),
                w,
                true,
            );
            if on { sel(l) } else { l }
        })
        .collect();
    if let Some(e) = &p.error {
        o.extend(err_lines(e, w, m));
    } else if let Some(b) = &p.busy {
        o.push(vec![spin("lv"), t(format!(" {b}"), "d")]);
    }
    out(o)
}

// ── L2·24 · Provider / OAuth screen ─────────────────────────────────────────

/// Device-code sign-in.
#[derive(Clone, Debug, Deserialize)]
pub struct OAuthView {
    /// `Sign in to OpenAI`.
    pub title: String,
    /// `1/2`.
    #[serde(default)]
    pub step: Option<String>,
    /// Where to approve. Unused with `command`.
    #[serde(default)]
    pub url: String,
    /// The code. Unused with `command`.
    #[serde(default)]
    pub code: String,
    /// `waiting`, `approved`, `error`, `expired`.
    #[serde(default = "waiting")]
    pub state: String,
    /// The line under the code: the wait, who signed in, what failed.
    #[serde(default)]
    pub note: String,
    /// A command the person runs themselves, instead of a URL and a code.
    #[serde(default)]
    pub command: Option<String>,
    /// The title below 64 columns.
    #[serde(default)]
    pub short_title: Option<String>,
    /// The note below 64 columns.
    #[serde(default)]
    pub short_note: Option<String>,
    /// With `command`: what stands first, one paragraph each.
    #[serde(default)]
    pub lead: Vec<String>,
    /// With `command`: what the person must know before going on.
    #[serde(default)]
    pub warn: Option<String>,
    /// With `command`: the dim line above the keys.
    #[serde(default)]
    pub foot: Option<String>,
    /// With `command`: the key row, when a host binds other keys than the
    /// screen's own.
    #[serde(default)]
    pub keys: Option<String>,
}

fn waiting() -> String {
    "waiting".into()
}

/// The URL, the code large in a heavy box, a spinner with the expiry.
#[must_use]
pub fn oauth(p: &OAuthView, w: usize, m: bool) -> Vec<Item> {
    if let Some(command) = &p.command {
        return oauth_command(p, command, w, m);
    }
    let code = if w >= 64 {
        p.code
            .chars()
            .map(String::from)
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        p.code.clone()
    };
    let expired = p.state == "expired";
    let cw = len(&[t(&code, "")]) + 4;
    let cb = boxed(
        vec![vec![t(&code, "b")]],
        cw,
        &BoxOpts {
            k: BoxKind::Heavy,
            c: if expired {
                "dd".into()
            } else if m {
                "i".into()
            } else {
                "ac".into()
            },
            ..Default::default()
        },
    );
    let mut rows = vec![
        vec![t("Open this URL on any device:", "i")],
        vec![t(&p.url, "u ac")],
        vec![],
    ];
    rows.extend(cb.into_iter().map(|l| center(l, w - 4)));
    rows.push(vec![]);
    match p.state.as_str() {
        "approved" => rows.push(vec![
            g(m, "✓", "done", "ok"),
            t(format!(" {}", p.note), "i"),
        ]),
        "error" => rows.extend(err_lines(&p.note, w - 4, m)),
        "expired" => rows.push(vec![
            g(m, "▲", "expired", "at"),
            t(format!(" {}", p.note), "at"),
        ]),
        _ => rows.push(vec![spin("lv"), t(format!(" {}", p.note), "d")]),
    }
    rows.push(keys("c copy code|o open browser|esc cancel", w - 4, 0));
    out(ov(
        rows,
        w,
        m,
        &p.title,
        if w >= 64 { p.step.as_deref() } else { None },
    ))
}

/// A login the person runs themselves: no URL and no code, the command is the
/// large thing, and the state comes from watching for it.
fn oauth_command(p: &OAuthView, command: &str, w: usize, m: bool) -> Vec<Item> {
    let wide = w >= 64;
    let iw = w - 4;
    let title = p.short_title.as_ref().filter(|_| !wide).unwrap_or(&p.title);
    let note = p.short_note.as_ref().filter(|_| !wide).unwrap_or(&p.note);
    let mut rows: Vec<Line> = Vec::new();
    let lead = |rows: &mut Vec<Line>| {
        for l in &p.lead {
            rows.extend(para(vec![], l, iw, "i", None));
        }
    };
    match p.state.as_str() {
        "approved" => {
            rows.push(vec![g(m, "✓", "done", "ok"), t(format!(" {note}"), "i")]);
            rows.push(vec![]);
            lead(&mut rows);
            if let Some(warn) = &p.warn {
                rows.push(vec![]);
                rows.extend(warn_lines(warn, iw, m, "warn"));
            }
            if let Some(foot) = &p.foot {
                rows.push(vec![]);
                rows.extend(para(vec![], foot, iw, "d", None));
            }
            rows.push(keys(
                p.keys.as_deref().unwrap_or("enter continue|esc cancel"),
                iw,
                0,
            ));
        }
        "error" => {
            rows.push(vec![g(m, "✕", "missing", "er"), t(format!(" {note}"), "i")]);
            rows.push(vec![]);
            lead(&mut rows);
            rows.push(keys(
                p.keys.as_deref().unwrap_or("r check now|esc cancel"),
                iw,
                0,
            ));
        }
        _ => {
            lead(&mut rows);
            rows.push(vec![]);
            let run = if wide {
                "Run this in any terminal, then come back:"
            } else {
                "Run in any terminal, then come back:"
            };
            rows.extend(para(vec![], run, iw, "i", None));
            if wide {
                let c = if m { "i" } else { "ac" };
                let rule = "━".repeat(len(&[t(command, "")]));
                rows.push(vec![t(format!("┏━ {rule} ━┓"), c)]);
                rows.push(vec![t("┃  ", c), t(command, "b"), t("  ┃", c)]);
                rows.push(vec![t(format!("┗━ {rule} ━┛"), c)]);
            } else {
                rows.push(vec![t(command, "b")]);
            }
            rows.push(vec![]);
            rows.push(vec![spin("lv"), t(format!(" {note}"), "d")]);
            rows.push(keys(
                p.keys.as_deref().unwrap_or(if wide {
                    "c copy command|r check now|esc cancel"
                } else {
                    "c copy|r check|esc cancel"
                }),
                iw,
                0,
            ));
        }
    }
    out(ov(rows, w, m, title, p.step.as_deref()))
}

// ── L2·25 · MCP servers view ────────────────────────────────────────────────

/// A server.
#[derive(Clone, Debug, Deserialize)]
pub struct Server {
    /// Its name.
    pub name: String,
    /// `stdio` or `http`.
    pub transport: String,
    /// `ok`, `auth`, `failed`, `off`, `connecting`.
    pub state: String,
    /// Its tools, what it needs, or what failed.
    pub detail: String,
}

/// `/mcp`.
#[derive(Clone, Debug, Deserialize)]
pub struct McpView {
    /// The servers.
    #[serde(default)]
    pub servers: Vec<Server>,
    /// The cursor.
    #[serde(default)]
    pub selected: usize,
    /// The selected server's tools, when expanded.
    #[serde(default)]
    pub tools: Option<Vec<String>>,
    /// The fix for a failed server.
    #[serde(default)]
    pub note: Option<String>,
}

/// One row per server; its error and fix on the row.
#[must_use]
pub fn mcp(p: &McpView, w: usize, m: bool) -> Vec<Item> {
    if p.servers.is_empty() {
        return out(ov(
            vec![
                vec![t("no MCP servers configured", "i")],
                vec![t("add one in .orrery/mcp.toml, or /mcp add", "d")],
            ],
            w,
            m,
            "MCP",
            None,
        ));
    }
    let mut rows: Vec<Line> = Vec::new();
    for (i, s) in p.servers.iter().enumerate() {
        let on = i == p.selected;
        let (glyph, c, word) = match s.state.as_str() {
            "ok" => ("✓", "ok", "ok"),
            "auth" => ("▲", "at", "auth"),
            "failed" => ("✗", "er", "failed"),
            "off" => ("○", "dd", "off"),
            _ => ("◌", "lv", "…"),
        };
        let mut l = vec![
            arrow(on),
            if m {
                t(format!("[{word}]"), "b")
            } else {
                t(glyph, c)
            },
            t(
                format!(" {}", ps(&s.name, 10)),
                if on {
                    "b"
                } else if s.state == "off" {
                    "dd"
                } else {
                    "i"
                },
            ),
        ];
        if w >= 64 {
            l.push(t(ps(&s.transport, 6), "d"));
        }
        l.push(t(
            &s.detail,
            match s.state.as_str() {
                "failed" => "er",
                "auth" => "at",
                _ => "d",
            },
        ));
        let l = fit(l, w - 4);
        rows.push(if on { sel(l) } else { l });
        if on && let Some(tools) = &p.tools {
            for x in tools {
                rows.push(vec![sp(5), t(format!("· {x}"), "d")]);
            }
        }
    }
    if let Some(n) = &p.note {
        rows.push(vec![]);
        rows.extend(para(vec![sp(2)], n, w - 4, "d", None));
    }
    let count = format!("{} servers", p.servers.len());
    out(ov(
        rows,
        w,
        m,
        "MCP",
        if w >= 64 { Some(&count) } else { None },
    ))
}

// ── L2·26 · Skills / extensions manager ─────────────────────────────────────

/// A skill.
#[derive(Clone, Debug, Deserialize)]
pub struct SkillRow {
    /// Its name.
    pub name: String,
    /// Its version.
    pub version: String,
    /// `on`, `off`, `update`, `installing`; or what the model has of it:
    /// `loaded`, `in the index`, `name only`, `you only`.
    pub state: String,
    /// The version available, when `update`.
    #[serde(default)]
    pub latest: Option<String>,
    /// Install progress, percent.
    #[serde(default)]
    pub progress: Option<u32>,
}

/// `/skills`.
#[derive(Clone, Debug, Deserialize)]
pub struct SkillsView {
    /// `installed` or `available`.
    #[serde(default = "installed")]
    pub tab: String,
    /// The rows.
    #[serde(default)]
    pub items: Vec<SkillRow>,
    /// The cursor.
    #[serde(default)]
    pub selected: usize,
    /// What failed.
    #[serde(default)]
    pub error: Option<String>,
    /// A dim last row: `index 0.5k of 2k · 1 name only`.
    #[serde(default)]
    pub note: Option<String>,
}

fn installed() -> String {
    "installed".into()
}

/// The words for what the model has of a skill (decision 0117), when the
/// state says that.
fn has_word(state: &str, wide: bool) -> Option<&str> {
    match state {
        "in the index" if !wide => Some("index"),
        "loaded" | "in the index" | "name only" | "you only" | "gone" => Some(state),
        _ => None,
    }
}

/// Tabs, then name, version and state per row; install progress inline. Rows
/// that say what the model has drop the tabs and read `/skill:<name>`'s keys.
#[must_use]
pub fn skills(p: &SkillsView, w: usize, m: bool) -> Vec<Item> {
    if p.items.is_empty() {
        return out(ov(
            vec![
                vec![t("Installed", "btn")],
                vec![],
                vec![t("no skills installed · tab to Available", "d")],
            ],
            w,
            m,
            "Skills",
            None,
        ));
    }
    let tabs = vec![
        if m {
            t("[Installed]", "b")
        } else {
            t(" Installed ", "btn")
        },
        t("  Available", "d"),
    ];
    let wide = w >= 64;
    let has = p.items.iter().any(|s| has_word(&s.state, wide).is_some());
    let mut rows = if has { vec![] } else { vec![tabs, vec![]] };
    for (i, s) in p.items.iter().enumerate() {
        let on = i == p.selected;
        let st: Line = match s.state.as_str() {
            "update" => vec![t(format!("↑ {}", s.latest.as_deref().unwrap_or("")), "ac")],
            "installing" => {
                let pct = s.progress.unwrap_or(0);
                let mut b = bar(f64::from(pct), 100.0, 8, m, "ac");
                b.push(t(format!(" {pct}%"), "d"));
                b
            }
            "off" => vec![t("off", "dd")],
            state => match has_word(state, wide) {
                Some(word) => vec![t(word, if state == "loaded" { "ok" } else { "d" })],
                None => vec![if m { t("[on]", "i") } else { t("●", "ok") }],
            },
        };
        let l = lr(
            vec![
                arrow(on),
                t(
                    ps(
                        &s.name,
                        match (wide, has) {
                            (true, true) => 19,
                            (true, false) => 22,
                            _ => 16,
                        },
                    ),
                    if s.state == "off" {
                        "dd"
                    } else if on {
                        "b"
                    } else {
                        "i"
                    },
                ),
                t(
                    if wide {
                        s.version.clone()
                    } else {
                        String::new()
                    },
                    "d",
                ),
            ],
            st,
            w - 4,
            true,
        );
        rows.push(if on { sel(l) } else { l });
    }
    if let Some(e) = &p.error {
        rows.push(vec![]);
        rows.extend(err_lines(e, w - 4, m));
    }
    if let Some(n) = &p.note {
        rows.push(vec![]);
        rows.push(fit(vec![t(n, "d")], w - 4));
    }
    out(ov(
        rows,
        w,
        m,
        "Skills",
        match (wide, has) {
            (true, true) => Some("enter load · a add · esc close"),
            (false, true) => Some("esc close"),
            (true, false) => Some("space toggle · u update"),
            (false, false) => None,
        },
    ))
}

// ── L2·27 · Workspace trust prompt ──────────────────────────────────────────

/// The first run in a folder.
#[derive(Clone, Debug, Deserialize)]
pub struct TrustView {
    /// The folder.
    pub path: String,
    /// Hooks found in it.
    #[serde(default)]
    pub hooks: Vec<String>,
    /// MCP servers found in it.
    #[serde(default)]
    pub mcp: Vec<String>,
    /// Other files found that trust would load (configuration, extensions).
    #[serde(default)]
    pub files: Vec<String>,
    /// The answers, in order; the design's three when empty.
    #[serde(default)]
    pub options: Vec<String>,
    /// The cursor: trust, this session only, exit.
    #[serde(default)]
    pub selected: usize,
    /// What makes trusting unsafe, and the fix.
    #[serde(default)]
    pub error: Option<String>,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What trust enables, the hooks and servers by name, three choices.
#[must_use]
pub fn trust(p: &TrustView, w: usize, m: bool) -> Vec<Item> {
    let mut o = vec![
        vec![],
        fit(
            vec![
                sp(2),
                g(m, "▲", "trust", "at"),
                t(" Do you trust the files in this folder?", "b"),
            ],
            w,
        ),
        vec![],
        fit(vec![sp(4), t(&p.path, "b")], w),
        vec![],
    ];
    if !p.files.is_empty() {
        o.extend(para(
            vec![sp(4)],
            &format!("Orrery can read, edit and run files here. It found {} that will load with your permissions:", plural(p.files.len(), "file", "files")),
            w - 2,
            "d",
            None,
        ));
        for f in &p.files {
            o.push(fit(vec![sp(6), t(f, "i")], w));
        }
    } else if p.hooks.is_empty() && p.mcp.is_empty() {
        o.extend(para(
            vec![sp(4)],
            "Orrery can read, edit and run files here. It found no hooks or servers in .orrery/.",
            w - 2,
            "d",
            None,
        ));
    } else {
        let found = format!(
            "Orrery can read, edit and run files here. It found {} and {} in .orrery/ that will run with your permissions:",
            plural(p.hooks.len(), "hook", "hooks"),
            plural(p.mcp.len(), "MCP server", "MCP servers")
        );
        o.extend(para(vec![sp(4)], &found, w - 2, "d", None));
        if !p.hooks.is_empty() {
            o.push(fit(
                vec![sp(6), t("hooks  ", "d"), t(p.hooks.join(" · "), "i")],
                w,
            ));
        }
        if !p.mcp.is_empty() {
            o.push(fit(
                vec![sp(6), t("mcp    ", "d"), t(p.mcp.join(" · "), "i")],
                w,
            ));
        }
    }
    o.push(vec![]);
    if let Some(e) = &p.error {
        o.extend(para(
            vec![sp(4), g(m, "✗", "error", "er"), sp(1)],
            e,
            w,
            "er",
            None,
        ));
        o.push(vec![]);
    }
    let dflt = [
        "Yes, trust this folder",
        "Trust for this session only",
        "No, exit",
    ];
    let opts: Vec<&str> = if p.options.is_empty() {
        dflt.to_vec()
    } else {
        p.options.iter().map(String::as_str).collect()
    };
    let n = opts.len();
    for (i, opt) in opts.into_iter().enumerate() {
        let on = i == p.selected;
        let dis = p.error.is_some() && i == 0;
        let l = fit(
            vec![
                sp(2),
                arrow(on),
                t(format!("{}. ", i + 1), "d"),
                t(
                    opt,
                    if dis {
                        "dd"
                    } else if on {
                        "b"
                    } else {
                        "i"
                    },
                ),
            ],
            w,
        );
        o.push(if on && !dis { sel(l) } else { l });
    }
    o.push(vec![]);
    o.push(keys(&format!("1-{n} pick|enter confirm|esc exit"), w, 4));
    out(o)
}

// ── L2·28 · First-run / empty state ─────────────────────────────────────────

/// Under the banner on an empty thread.
#[derive(Clone, Debug, Deserialize)]
pub struct WelcomeView {
    /// Prompts derived from the repo.
    #[serde(default)]
    pub suggestions: Vec<String>,
    /// Tips.
    #[serde(default)]
    pub tips: Vec<String>,
    /// `ready`, `scanning`, `empty`.
    #[serde(default = "super::chrome_ready")]
    pub state: String,
    /// The suggestion under the cursor.
    #[serde(default)]
    pub selected: Option<usize>,
    /// What stands in the way of a first prompt.
    #[serde(default)]
    pub warn: Option<String>,
    /// One static line under the warning, as runs of text and class.
    #[serde(default)]
    pub hint: Runs,
}

/// Three suggestions, tips, and what is missing.
#[must_use]
pub fn welcome(p: &WelcomeView, w: usize, m: bool) -> Vec<Item> {
    let mut o = vec![fit(vec![t("Try", "b")], w)];
    match p.state.as_str() {
        "scanning" => o.push(vec![
            sp(2),
            spin("d"),
            t(" reading the repo for suggestions…", "d"),
        ]),
        "empty" => o.push(vec![
            sp(2),
            t(
                "This folder is empty. Ask for a new project, or /help.",
                "d",
            ),
        ]),
        _ => {
            for (i, s) in p.suggestions.iter().enumerate() {
                let on = p.selected == Some(i);
                let l = fit(
                    vec![
                        sp(2),
                        t(format!("{} ", i + 1), "b"),
                        t(s, if on { "b" } else { "i" }),
                    ],
                    w,
                );
                o.push(if on { sel(l) } else { l });
            }
        }
    }
    o.push(vec![]);
    o.push(fit(vec![t("Tips", "b")], w));
    for tip in &p.tips {
        o.extend(para(vec![t("  · ", "dd")], tip, w, "d", None));
    }
    if let Some(x) = &p.warn {
        o.push(vec![]);
        o.extend(warn_lines(x, w, m, "warn"));
    }
    if !p.hint.is_empty() {
        o.extend(hint_lines(&p.hint, w));
    }
    out(o)
}

/// Runs under the warning, indented; a run that does not fit starts a new row.
fn hint_lines(hint: &Runs, w: usize) -> Vec<Line> {
    let mut rows: Vec<Line> = Vec::new();
    let mut row: Line = vec![sp(2)];
    for (text, class) in hint {
        if row.len() > 1 && len(&row) + len(&[t(text, "")]) > w {
            rows.push(std::mem::replace(&mut row, vec![sp(2)]));
            row.push(t(text.trim_start(), class));
        } else {
            row.push(t(text, class));
        }
    }
    rows.push(row);
    rows
}

// ── L2·29 · Theme picker ────────────────────────────────────────────────────

/// A theme.
#[derive(Clone, Debug, Deserialize)]
pub struct ThemeRow {
    /// Its id: `graphite`, `paper`, `ansi-16`, `mono`.
    pub id: String,
    /// What it is.
    pub label: String,
}

/// `/theme`.
#[derive(Clone, Debug, Deserialize)]
pub struct ThemeView {
    /// The themes.
    pub themes: Vec<ThemeRow>,
    /// The cursor: the theme previewed.
    #[serde(default)]
    pub selected: usize,
    /// What is wrong with a theme file.
    #[serde(default)]
    pub error: Option<String>,
}

/// The fixed sample every theme is previewed with.
#[must_use]
pub fn theme_sample(w: usize, m: bool) -> Vec<Line> {
    let mut s = blocks(
        &[Block::Tool {
            name: "Update".into(),
            args: "src/webhooks/stripe.ts".into(),
            st: ToolSt::Ok,
            dur: Some("0.4s".into()),
            sel: false,
        }],
        w - 4,
        m,
    );
    s.push(vec![
        t("  ", ""),
        t("- ", "delb"),
        t("await dispatchEvent(event);", "delb"),
    ]);
    s.push(vec![
        t("  ", ""),
        t("+ ", "addb"),
        t("await withRetry(() => dispatch(e));", "addb"),
    ]);
    s.push(fit(
        vec![g(m, "✓", "done", "ok"), t(" done · 9 tools · $0.46", "d")],
        w - 4,
    ));
    boxed(
        s,
        w,
        &BoxOpts {
            t: Some(vec![t("preview", "d")]),
            ..Default::default()
        },
    )
}

/// The list; under it, a fixed sample redrawn in the highlighted theme.
#[must_use]
pub fn theme(p: &ThemeView, w: usize, m: bool) -> Vec<Item> {
    let mut o: Vec<Item> = p
        .themes
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let on = i == p.selected;
            let l = fit(
                vec![
                    arrow(on),
                    t(ps(&x.id, 10), if on { "b" } else { "i" }),
                    t(&x.label, "d"),
                ],
                w,
            );
            Item::Line(if on { sel(l) } else { l })
        })
        .collect();
    o.push(Item::Line(vec![]));
    if let Some(e) = &p.error {
        o.extend(err_lines(e, w, m).into_iter().map(Item::Line));
        return o;
    }
    let id = p
        .themes
        .get(p.selected)
        .map(|x| x.id.clone())
        .unwrap_or_default();
    let mono = id == "mono" || m;
    o.push(Item::Blk(Blk {
        w,
        h: None,
        fill: Fill::Preview {
            lines: theme_sample(w, mono).into_iter().map(Item::Line).collect(),
            theme: id,
        },
        lines: vec![],
    }));
    o
}
