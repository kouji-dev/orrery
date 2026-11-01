//! Transcript blocks: the pieces a turn is made of, shared by the thread, the
//! message element and every screen.

use serde::Deserialize;

use crate::{Line, Outcome, ToolState, keys, outcome, para, prose, res, sp, t, tool, user};

use super::chrome::{FoldView, fold};

/// How a turn ended, as the fixtures spell it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum OutcomeKind {
    /// `✓ done`.
    Done,
    /// `× interrupted`.
    #[serde(alias = "int")]
    Interrupted,
    /// `✗ error`.
    #[serde(alias = "err")]
    Error,
}

impl From<OutcomeKind> for Outcome {
    fn from(k: OutcomeKind) -> Self {
        match k {
            OutcomeKind::Done => Outcome::Done,
            OutcomeKind::Interrupted => Outcome::Interrupted,
            OutcomeKind::Error => Outcome::Error,
        }
    }
}

/// A tool call's state, as the fixtures spell it.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ToolSt {
    /// Finished well.
    #[default]
    Ok,
    /// Running.
    Run,
    /// Failed.
    Err,
    /// Waiting on consent.
    Wait,
    /// Denied.
    Deny,
    /// Dim.
    Dim,
}

impl From<ToolSt> for ToolState {
    fn from(s: ToolSt) -> Self {
        match s {
            ToolSt::Ok => ToolState::Ok,
            ToolSt::Run => ToolState::Run,
            ToolSt::Err => ToolState::Err,
            ToolSt::Wait => ToolState::Wait,
            ToolSt::Deny => ToolState::Deny,
            ToolSt::Dim => ToolState::Dim,
        }
    }
}

fn yes() -> bool {
    true
}

fn d() -> String {
    "d".into()
}

/// One piece of a turn.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "b", rename_all = "kebab-case")]
pub enum Block {
    /// The prompt, echoed on a band.
    User {
        /// What was sent.
        text: String,
    },
    /// Model prose under `●`.
    Prose {
        /// The text.
        text: String,
        /// Still streaming: the caret follows it.
        #[serde(default)]
        caret: bool,
        /// Dimmed.
        #[serde(default)]
        dim: bool,
    },
    /// A tool call's head row.
    Tool {
        /// Its name.
        name: String,
        /// Its argument summary.
        #[serde(default)]
        args: String,
        /// Its state.
        #[serde(default)]
        st: ToolSt,
        /// How long it took, or has run.
        #[serde(default)]
        dur: Option<String>,
        /// Selected.
        #[serde(default)]
        sel: bool,
    },
    /// A result under `⎿`.
    Res {
        /// The text.
        text: String,
        /// Its class.
        #[serde(default = "d")]
        c: String,
        /// The first result row (with `⎿`), or a continuation.
        #[serde(default = "yes")]
        first: bool,
    },
    /// The line that closes a turn.
    Outcome {
        /// How it ended.
        k: OutcomeKind,
        /// Time, tools, cost.
        detail: String,
    },
    /// A dim note, indented two cells.
    Note {
        /// The text.
        text: String,
        /// Its class.
        #[serde(default = "d")]
        c: String,
    },
    /// `● (empty response)`.
    Empty,
    /// A blank row.
    Blank,
    /// Key hints.
    Keys {
        /// `key label|key label`.
        spec: String,
        /// Cells before them.
        #[serde(default)]
        lead: usize,
    },
    /// A reasoning fold.
    Fold(FoldView),
    /// `↳ steer: …` — a message steered into the running turn.
    Steer {
        /// What was sent.
        text: String,
        /// Not yet delivered.
        #[serde(default)]
        pending: bool,
    },
    /// `✓ …` — something finished, in one dim line.
    Done {
        /// What finished.
        text: String,
    },
    /// `⎿ queued: …`.
    Queued {
        /// What was typed.
        text: String,
    },
    /// `▲ …` or `✗ …`, indented two cells.
    Alert {
        /// `warn` or `error`.
        kind: String,
        /// The text.
        text: String,
    },
    /// A line of rows given as runs: `[[text, class], …]`.
    Raw {
        /// The runs.
        runs: Vec<(String, String)>,
    },
}

/// Draw blocks at `w` columns.
#[must_use]
pub fn blocks(bs: &[Block], w: usize, m: bool) -> Vec<Line> {
    let mut o = Vec::new();
    for b in bs {
        match b {
            Block::User { text } => o.extend(user(text, w)),
            Block::Prose { text, caret, dim } => o.extend(prose(text, w, *dim, *caret)),
            Block::Tool {
                name,
                args,
                st,
                dur,
                sel,
            } => {
                o.extend(tool(name, args, w, m, (*st).into(), dur.as_deref(), *sel));
            }
            Block::Res { text, c, first } => o.extend(res(text, w, c, *first)),
            Block::Outcome { k, detail } => o.push(outcome((*k).into(), detail, w, m)),
            Block::Note { text, c } => o.extend(para(vec![sp(2)], text, w, c, None)),
            Block::Empty => o.push(vec![t("● ", "d"), t("(empty response)", "d")]),
            Block::Blank => o.push(Vec::new()),
            Block::Keys { spec, lead } => o.push(keys(spec, w, *lead)),
            Block::Fold(f) => o.extend(fold(f, w, m).into_iter().filter_map(|i| match i {
                crate::Item::Line(l) => Some(l),
                _ => None,
            })),
            Block::Steer { text, pending } => o.push(crate::fit(
                vec![
                    t("↳ ", "ac"),
                    t(
                        if *pending {
                            "steer pending: "
                        } else {
                            "steer: "
                        },
                        "d",
                    ),
                    t(text, "i"),
                ],
                w,
            )),
            Block::Done { text } => o.push(crate::fit(
                vec![crate::g(m, "✓", "done", "ok"), t(format!(" {text}"), "d")],
                w,
            )),
            Block::Queued { text } => o.push(crate::fit(
                vec![t("⎿ ", "dd"), t("queued: ", "d"), t(text, "i")],
                w,
            )),
            Block::Alert { kind, text } => {
                let (glyph, word, c) = if kind == "error" {
                    ("✗", "error", "er")
                } else {
                    ("▲", "warn", "at")
                };
                o.extend(para(
                    vec![sp(2), crate::g(m, glyph, word, c), sp(1)],
                    text,
                    w,
                    c,
                    None,
                ));
            }
            Block::Raw { runs } => o.push(runs.iter().map(|(x, c)| t(x.clone(), c)).collect()),
        }
    }
    o
}
