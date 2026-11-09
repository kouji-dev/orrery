//! Placed surfaces: panes and the band (decisions 0086, 0087; boards
//! `H1-Chrome-31-pane`, `-32-band`, `HS-Screen-panes*`).
//!
//! A pane is a sticky, full-height column beside the thread: 25% of the
//! width, folded into one band row when it would be under [`PANE_MIN`]
//! columns or leave the thread under [`THREAD_MIN`]. The band is rows above
//! the input, one per placed surface, at most [`BAND_MAX`] and then
//! `+N more`; a component takes up to [`BAND_COMPONENT_ROWS`] rows of it, then
//! its own `+N more`. Everything placed names its owner; `loading` draws a spinner in
//! the owner's name, `stopped` draws dimmed with the fix.
//!
//! What a placed node draws follows decision 0086: natively, else the
//! fallback its sender stored, else its text form.

use orrery_proto::surface::text_form;
use orrery_proto::{NodeId, NodeKind, Placed, PlacedState, Surface, SurfaceKind, UiDoc};

use crate::el::err_lines;
use crate::from::{AGENT_RESULT_KIND, Local, STEER_KIND, node, surface_lines};
use crate::{Line, dim, flow, g, hfit, len, lr, para, plain, ps, sel, sp, spin, t, tr};

/// A pane narrower than this folds into the band.
pub const PANE_MIN: usize = 18;
/// A thread narrower than this folds the panes into the band.
pub const THREAD_MIN: usize = 40;
/// The band's rows before `+N more`.
pub const BAND_MAX: usize = 3;
/// A component's rows in its band row before `+N more` (plan 42 W0.2).
pub const BAND_COMPONENT_ROWS: usize = 3;

/// How a screen `w` wide shares its columns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Split {
    /// The left pane's width with its rule (0: none).
    pub left: usize,
    /// The right pane's width with its rule (0: none).
    pub right: usize,
    /// The thread column's width.
    pub thread: usize,
    /// The panes did not fit: they fold into band rows.
    pub folded: bool,
}

/// Split `w` between the thread and the panes that hold something: each pane
/// 25% of `w`, one column of gap; folded when a pane would be under
/// [`PANE_MIN`] or the thread under [`THREAD_MIN`].
#[must_use]
pub fn split(w: usize, left: bool, right: bool) -> Split {
    let n = usize::from(left) + usize::from(right);
    if n == 0 {
        return Split {
            thread: w,
            ..Split::default()
        };
    }
    let p = (w + 2) / 4;
    let thread = w.saturating_sub(n * (p + 1));
    if p < PANE_MIN || thread < THREAD_MIN {
        return Split {
            thread: w,
            folded: true,
            ..Split::default()
        };
    }
    Split {
        left: if left { p } else { 0 },
        right: if right { p } else { 0 },
        thread,
        folded: false,
    }
}

/// `ext:ci-watch` as `ci-watch`; `agent` and `config` as they are.
#[must_use]
pub fn owner_label(owner: &str) -> &str {
    owner.strip_prefix("ext:").unwrap_or(owner)
}

fn title_of(p: &Placed) -> &str {
    p.title.as_deref().unwrap_or(&p.id)
}

/// A placed node's rows at `w` (decision 0086): native where this client draws
/// it, else the fallback its sender stored, else its text form.
#[must_use]
pub fn placed_lines(doc: &UiDoc, id: &NodeId, w: usize, m: bool) -> Vec<Line> {
    let Some(n) = doc.nodes.get(id) else {
        return vec![];
    };
    let stored = doc.placed.get(id).and_then(|p| p.fallback.as_ref());
    let fallback = |s: Option<&Surface>, text: String| match s {
        Some(f) => surface_lines(f, &Local::default(), w, m),
        None => text_lines(&text, w),
    };
    match &n.kind {
        // A custom kind this client has no renderer for: the stored fallback
        // first; without one, the custom element draws its own fallback or
        // its props (the text form), boxed under its namespace.
        NodeKind::Surface {
            surface:
                s @ Surface {
                    kind: SurfaceKind::Custom { kind, payload, .. },
                    ..
                },
        } if kind != AGENT_RESULT_KIND
            && kind != STEER_KIND
            && stored.is_some()
            && crate::catalog::custom_draw(kind, payload, w).is_none() =>
        {
            fallback(stored, text_form(s))
        }
        NodeKind::Element { el, props } => {
            match crate::el::render(el, crate::from::with_cursor(el, props, None), w, m) {
                Ok(_) => node(doc, id, None, w, m),
                Err(_) => {
                    let as_custom = Surface::new(SurfaceKind::Custom {
                        kind: el.clone(),
                        payload: props.clone(),
                        fallback: None,
                    });
                    fallback(stored, text_form(&as_custom))
                }
            }
        }
        NodeKind::Surface { .. }
        | NodeKind::List { .. }
        | NodeKind::Button { .. }
        | NodeKind::Command { .. }
        | NodeKind::Collapsible { .. }
        | NodeKind::Component { .. } => node(doc, id, None, w, m),
        // Structure never sits in a placement (the document refuses it);
        // anything newer than this build: its fallback, else nothing to say.
        _ => fallback(stored, String::new()),
    }
}

fn text_lines(text: &str, w: usize) -> Vec<Line> {
    text.lines()
        .flat_map(|l| flow(vec![t(l, "i")], w))
        .collect()
}

/// The ids in the layout's panes and the dock's band, as the document holds
/// them, with nothing `skip` names (what this client dismissed).
#[must_use]
pub fn regions(
    doc: &UiDoc,
    skip: &dyn Fn(&NodeId) -> bool,
) -> (Vec<NodeId>, Vec<NodeId>, Vec<NodeId>) {
    let keep = |v: &[NodeId]| -> Vec<NodeId> {
        v.iter()
            .filter(|id| doc.placed.contains_key(*id) && doc.nodes.contains_key(*id) && !skip(id))
            .cloned()
            .collect()
    };
    let (mut left, mut right, mut band) = (vec![], vec![], vec![]);
    for n in doc.nodes.values() {
        match &n.kind {
            NodeKind::Layout {
                left: l, right: r, ..
            } => {
                left = keep(l);
                right = keep(r);
            }
            NodeKind::Dock { band: b } => band = keep(b),
            _ => {}
        }
    }
    (left, right, band)
}

/// A pane's rows at inner width `iw`: its title and `✕`, its owner, a note
/// (or a blank), then its body. Several surfaces in one pane are tabs
/// (decision 0124 §4): a strip of their titles, the shown one marked, then
/// only that one; the shown one is `focus` when it is in this pane, else
/// `last` (the tab it showed before), else the first. `focus` is the surface
/// with the keys: its head is selected.
#[must_use]
pub fn pane_rows(
    doc: &UiDoc,
    ids: &[NodeId],
    iw: usize,
    focus: Option<&NodeId>,
    last: Option<&NodeId>,
    m: bool,
) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut ids = ids;
    let one;
    if ids.len() > 1 {
        let shown = [focus, last]
            .into_iter()
            .flatten()
            .find(|f| ids.contains(f))
            .unwrap_or(&ids[0]);
        let mut strip: Line = Vec::new();
        for id in ids {
            let Some(p) = doc.placed.get(id) else {
                continue;
            };
            let name = title_of(p);
            if !strip.is_empty() {
                strip.push(t(" ", "dd"));
            }
            strip.push(if id == shown {
                t(format!("[{name}]"), if m { "b" } else { "b ac" })
            } else {
                t(format!(" {name} "), "d")
            });
        }
        out.push(hfit(strip, iw));
        one = [shown.clone()];
        ids = &one;
    }
    for (k, id) in ids.iter().enumerate() {
        let Some(p) = doc.placed.get(id) else {
            continue;
        };
        if k > 0 {
            out.push(vec![]);
        }
        let stopped = p.state == PlacedState::Stopped;
        let who = owner_label(&p.owner);
        let head = lr(
            vec![t(
                tr(title_of(p), iw.saturating_sub(2)),
                if stopped { "d" } else { "b" },
            )],
            vec![t("✕", "dd")],
            iw,
            true,
        );
        out.push(if focus == Some(id) { sel(head) } else { head });
        out.push(vec![t(who, "d")]);
        match p.state {
            PlacedState::Stopped => {
                out.extend(err_lines(&format!("{who} stopped"), iw, m));
                out.extend(para(
                    vec![sp(2)],
                    &format!("/ext restart {who}"),
                    iw,
                    "d",
                    None,
                ));
                out.extend(placed_lines(doc, id, iw, m).into_iter().map(dim));
            }
            PlacedState::Loading => {
                out.push(vec![]);
                out.push(vec![spin("lv"), t(format!(" {who} starting"), "d")]);
            }
            _ => {
                out.push(vec![]);
                out.extend(placed_lines(doc, id, iw, m));
            }
        }
    }
    out.into_iter().map(|l| hfit(l, iw)).collect()
}

/// One row of a pane column, `iw + 2` wide: the rule (heavy and accent while
/// the pane has the keys), a space, the row. A left pane's rule is on its
/// right.
#[must_use]
pub fn pane_side(row: Option<&Line>, iw: usize, focus: bool, left: bool, m: bool) -> Line {
    let bar = if focus {
        t("┃", if m { "i" } else { "ac" })
    } else {
        t("│", "dd")
    };
    let body = crate::pad(hfit(row.cloned().unwrap_or_default(), iw), iw);
    if left {
        [body, vec![sp(1), bar]].concat()
    } else {
        [vec![bar, sp(1)], body].concat()
    }
}

/// A row's body: loading, stopped with its fix, a component's first
/// [`BAND_COMPONENT_ROWS`] rows, or the first row anything else draws.
fn band_body(doc: &UiDoc, id: &NodeId, p: &Placed, w: usize, m: bool) -> Vec<Line> {
    let who = owner_label(&p.owner);
    let first = || -> Line {
        let mut l = p
            .title
            .as_ref()
            .map(|ti| vec![t(ti, "i"), sp(2)])
            .unwrap_or_default();
        let room = w.saturating_sub(len(&l));
        l.extend(
            placed_lines(doc, id, room, m)
                .into_iter()
                .find(|r| !plain(r).trim().is_empty())
                .unwrap_or_default(),
        );
        l
    };
    match p.state {
        PlacedState::Loading => vec![vec![spin("lv"), t(format!(" {who} starting"), "d")]],
        PlacedState::Stopped => {
            let mark = vec![
                g(m, "✗", "error", "er"),
                t(format!(" stopped · /ext restart {who}"), "er"),
            ];
            // Narrow: the state and its fix, never the dimmed content alone (no colour reads dim).
            vec![if w < len(&mark) + STOPPED_MIN_CONTENT {
                mark
            } else {
                lr(dim(first()), mark, w, true)
            }]
        }
        _ if matches!(
            doc.nodes.get(id).map(|n| &n.kind),
            Some(NodeKind::Component { .. })
        ) =>
        {
            component_band(doc, id, p, w, m)
        }
        _ => vec![first()],
    }
}

/// A component's rows in the band (plan 42 W0.2): its title, then its first
/// [`BAND_COMPONENT_ROWS`] rows with blank edges dropped, then `+N more`.
fn component_band(doc: &UiDoc, id: &NodeId, p: &Placed, w: usize, m: bool) -> Vec<Line> {
    let title = p
        .title
        .as_ref()
        .map(|ti| vec![t(ti, "i"), sp(2)])
        .unwrap_or_default();
    let tw = len(&title);
    let blank = |r: &Line| plain(r).trim().is_empty();
    let mut rows = placed_lines(doc, id, w.saturating_sub(tw), m);
    let lead = rows.iter().take_while(|r| blank(r)).count();
    rows.drain(..lead);
    while rows.last().is_some_and(blank) {
        rows.pop();
    }
    let more = rows.len().saturating_sub(BAND_COMPONENT_ROWS);
    rows.truncate(BAND_COMPONENT_ROWS);
    if more > 0 {
        rows.push(vec![t(format!("+{more} more"), "d")]);
    }
    if rows.is_empty() {
        return vec![title];
    }
    rows.into_iter()
        .enumerate()
        .map(|(i, r)| {
            [
                if i == 0 {
                    title.clone()
                } else {
                    vec![t(" ".repeat(tw), "d")]
                },
                r,
            ]
            .concat()
        })
        .collect()
}

/// Below this many columns of content beside it, a stopped row shows only its
/// mark and fix.
const STOPPED_MIN_CONTENT: usize = 12;

/// A pane folded into one band row (`@getorrery/cells` `foldedRow`): its first
/// surface's owner, `▸`, its title, how many more it holds, and `✗ stopped`.
fn fold_body(p: &Placed, more: usize, m: bool) -> Line {
    let mut l = vec![t("▸ ", "d"), t(title_of(p), "i")];
    if more > 0 {
        l.push(t(format!(" · +{more}"), "d"));
    }
    if p.state == PlacedState::Stopped {
        l.extend([sp(1), g(m, "✗", "error", "er"), t(" stopped", "er")]);
    }
    l
}

/// The band's rows at `w`: folded panes first (one row a pane), then the
/// band's own; owner in
/// a fixed left column and a one-row body; at most [`BAND_MAX`], then
/// `+N more`. `focus` is the row with the keys.
#[must_use]
pub fn band_rows(
    doc: &UiDoc,
    folded: &[Vec<NodeId>],
    band: &[NodeId],
    w: usize,
    focus: Option<&NodeId>,
    m: bool,
) -> Vec<Line> {
    // (id, placed, how many more a folded pane holds; None for a band row)
    let all: Vec<(&NodeId, &Placed, Option<usize>)> = folded
        .iter()
        .filter_map(|pane| pane.first().map(|id| (id, Some(pane.len() - 1))))
        .chain(band.iter().map(|id| (id, None)))
        .filter_map(|(id, f)| doc.placed.get(id).map(|p| (id, p, f)))
        .collect();
    if all.is_empty() {
        return vec![];
    }
    let ow = all
        .iter()
        .map(|(_, p, _)| owner_label(&p.owner).chars().count())
        .max()
        .unwrap_or(0);
    let iw = w.saturating_sub(ow + 2);
    let mut out: Vec<Line> = Vec::new();
    for (id, p, f) in all.iter().take(BAND_MAX) {
        let body = match f {
            Some(more) => vec![fold_body(p, *more, m)],
            None => band_body(doc, id, p, iw, m),
        };
        for (i, b) in body.into_iter().enumerate() {
            // The owner on the first row only; a component's further rows sit under its body.
            let who = if i == 0 {
                ps(owner_label(&p.owner), ow)
            } else {
                " ".repeat(ow)
            };
            let l = [vec![t(who, "d"), sp(2)], hfit(b, iw)].concat();
            out.push(if focus == Some(*id) { sel(l) } else { l });
        }
    }
    if all.len() > BAND_MAX {
        out.push(hfit(
            vec![
                t(format!("+{} more · ", all.len() - BAND_MAX), "d"),
                t("/ui", "b"),
                t(" lists every placement", "d"),
            ],
            w,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pane_is_a_quarter_and_folds_when_narrow() {
        assert_eq!(
            split(120, false, true),
            Split {
                left: 0,
                right: 30,
                thread: 89,
                folded: false
            }
        );
        assert_eq!(
            split(80, false, true),
            Split {
                left: 0,
                right: 20,
                thread: 59,
                folded: false
            }
        );
        assert!(split(60, false, true).folded, "15 cols is under 18");
        assert!(split(40, true, false).folded);
        assert!(
            split(80, true, true).folded,
            "two panes leave the thread 38 cols"
        );
        assert_eq!(
            split(80, false, false),
            Split {
                thread: 80,
                ..Split::default()
            }
        );
    }

    #[test]
    fn an_owner_is_named_without_its_prefix() {
        assert_eq!(owner_label("ext:ci-watch"), "ci-watch");
        assert_eq!(owner_label("agent"), "agent");
    }
}

/// One row of the `ctrl+p` panes list: a side, whether it shows, its mods' titles.
#[derive(Clone, Debug)]
pub struct PaneToggle {
    /// `left` or `right`.
    pub side: String,
    /// Shown (◉) or hidden for this session (○).
    pub shown: bool,
    /// Its mods' titles, joined by ` · `.
    pub names: String,
}

/// `ctrl+p` (plan 50, "show and hide each pane"): each pane that holds a mod, the
/// cursor on `at`, in a box. A hidden pane's mods keep running.
#[must_use]
pub fn panes_list(rows: &[PaneToggle], at: usize, w: usize, m: bool) -> Vec<Line> {
    let inner: Vec<Line> = if rows.is_empty() {
        vec![vec![t("no pane holds a mod", "d")]]
    } else {
        rows.iter()
            .enumerate()
            .map(|(i, r)| {
                let l = vec![
                    t(
                        if r.shown { "◉ " } else { "○ " },
                        if r.shown { "ac" } else { "d" },
                    ),
                    t(format!("pane.{:<6}", r.side), "b"),
                    sp(1),
                    t(r.names.clone(), if r.shown { "i" } else { "d" }),
                ];
                if i == at { sel(l) } else { l }
            })
            .collect()
    };
    crate::boxed(
        inner,
        w,
        &crate::BoxOpts {
            t: Some(vec![t("panes", "b")]),
            r: Some(vec![t("ctrl+p", "d")]),
            c: if m { "i".into() } else { "ac".into() },
            k: if m {
                crate::BoxKind::Heavy
            } else {
                crate::BoxKind::Round
            },
            ..Default::default()
        },
    )
}

#[cfg(test)]
mod panes_list_tests {
    use super::*;

    #[test]
    fn the_panes_list_marks_each_pane_and_the_cursor() {
        let rows = [
            PaneToggle {
                side: "left".into(),
                shown: true,
                names: "Tickets · Scratchpad".into(),
            },
            PaneToggle {
                side: "right".into(),
                shown: false,
                names: "PR board · Standup".into(),
            },
        ];
        let text: Vec<String> = panes_list(&rows, 1, 48, false)
            .iter()
            .map(|l| crate::plain(l))
            .collect();
        assert_eq!(text.len(), 4);
        assert!(
            text[0].contains("panes") && text[0].contains("ctrl+p"),
            "{text:?}"
        );
        assert!(
            text[1].contains("◉ pane.left   Tickets · Scratchpad"),
            "{text:?}"
        );
        assert!(
            text[2].contains("○ pane.right  PR board · Standup"),
            "{text:?}"
        );
    }
}
