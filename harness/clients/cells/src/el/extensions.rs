//! `/extensions` (plan 39 T3.5, decision 0100 §1): one list of every
//! extension, installed or not, its filters, its search and the required
//! roles; the processes behind `p`; one row's details behind Enter. The host
//! formats every row (`orrery_registry::browse`); this draws them. The marks
//! are glyphs (● ○ ↑) and every state is also in words, so mono reads the
//! same as colour. Decision 0107: two-line rows, the search box on top, the
//! focus (search, filters, list) and the marks are the client's, merged into
//! the props before drawing; a batch in flight is drawn under the list.

use serde::Deserialize;

use crate::{BoxOpts, Item, Line, boxed, fit, g, keys, lr, para, ps, sel, sp, spin, t, tr};

use super::chrome::input_box;
use super::{arrow, out, panel_head};

/// Under this many columns the narrow layout draws (decision 0066 §9).
const WIDE: usize = 60;

/// One row of the list, as the host formats it (`orrery_registry::browse::Row`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ExtRowV {
    #[serde(default)]
    /// Its id.
    pub id: String,
    #[serde(default)]
    /// The installed version, else the listed one.
    pub version: String,
    #[serde(default)]
    /// What it is, kebab-case.
    pub kinds: Vec<String>,
    #[serde(default)]
    /// Installed here.
    pub installed: bool,
    #[serde(default)]
    /// Installed and not turned off; an installed row that is not is dimmed.
    pub loaded: bool,
    #[serde(default)]
    /// Comes with Orrery.
    pub builtin: bool,
    #[serde(default)]
    /// The newer version the list has.
    pub update: Option<String>,
    #[serde(default)]
    /// Its name; the id when absent.
    pub name: String,
    #[serde(default)]
    /// Who publishes it.
    pub author: String,
    #[serde(default)]
    /// What it does, one line.
    pub description: String,
    #[serde(default)]
    /// The old line under the name: drawn when a host sends no author and no
    /// description, and on a failed row (it names the fix).
    pub subtitle: String,
    /// It crashed or broke: the subtitle names `orrery ext show`.
    #[serde(default)]
    pub failed: bool,
}

/// One OS process, and the extensions it hosts.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ProcRowV {
    #[serde(default)]
    /// Its pid, or `—`.
    pub pid: String,
    #[serde(default)]
    /// Its runtime.
    pub runtime: String,
    #[serde(default)]
    /// Its private memory.
    pub mem: String,
    #[serde(default)]
    /// Its CPU.
    pub cpu: String,
    #[serde(default)]
    /// How long it has run.
    pub up: String,
    #[serde(default)]
    /// The extensions it hosts.
    pub hosts: String,
}

/// One row's details, as `orrery ext show` lists them.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct DetailV {
    #[serde(default)]
    /// What the details are of.
    pub title: String,
    #[serde(default)]
    /// Each fact: a label, a value, and an optional style class (`d` dims the value).
    pub lines: Vec<Vec<String>>,
    #[serde(default)]
    /// It crashed, broke or was skipped.
    pub failed: bool,
}

/// One extension of a batch in flight (decision 0107 §4).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct BatchItemV {
    /// Its id.
    #[serde(default)]
    pub id: String,
    /// The step it is on: `download`, `verify`, `consent`, `install`.
    #[serde(default)]
    pub step: String,
    /// `running`, `done` or `failed`.
    #[serde(default)]
    pub state: String,
    /// What to do when it failed.
    #[serde(default)]
    pub fix: Option<String>,
}

/// A batch in flight: a line per extension and a summary.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct BatchV {
    /// One per extension.
    #[serde(default)]
    pub items: Vec<BatchItemV>,
    /// `2 installed · 1 failed`; empty while it runs.
    #[serde(default)]
    pub summary: String,
}

/// How the list was read.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ListV {
    /// How old the copy on screen is (`2h`); none when there is no list.
    #[serde(default)]
    pub age: Option<String>,
    /// A fetch is running.
    #[serde(default)]
    pub refreshing: bool,
    /// No network.
    #[serde(default)]
    pub offline: bool,
    /// How the fetch failed (`HTTP 503`).
    #[serde(default)]
    pub failed: Option<String>,
}

/// How many rows each filter has.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct CountsV {
    /// Every row.
    #[serde(default)]
    pub all: usize,
    /// Installed rows.
    #[serde(default)]
    pub installed: usize,
    /// Rows with an update.
    #[serde(default)]
    pub updates: usize,
}

/// The required roles (decision 0099 §2) and what fills each; `None` is missing.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct RolesV {
    /// Where sessions are kept.
    #[serde(default, rename = "session-store")]
    pub session_store: Option<String>,
    /// The model provider.
    #[serde(default)]
    pub provider: Option<String>,
    /// What draws Orrery.
    #[serde(default)]
    pub client: Option<String>,
}

/// The overlay's props. `detail` set means the details view; otherwise
/// `view` names the list (`extensions`) or the processes (`processes`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ExtensionsView {
    #[serde(default)]
    /// `extensions` or `processes`.
    pub view: String,
    #[serde(default)]
    /// `all`, `installed` or `updates`.
    pub filter: String,
    #[serde(default)]
    /// The search, while `/` is on.
    pub query: Option<String>,
    #[serde(default)]
    /// The rows the filter and the search keep.
    pub rows: Vec<ExtRowV>,
    #[serde(default)]
    /// How many rows each filter has.
    pub counts: Option<CountsV>,
    #[serde(default)]
    /// How the list was read.
    pub list: ListV,
    #[serde(default)]
    /// The required roles; absent when nothing installed is known.
    pub roles: Option<RolesV>,
    #[serde(default)]
    /// The processes, one row each.
    pub procs: Vec<ProcRowV>,
    #[serde(default)]
    /// The line under the list or the table.
    pub totals: String,
    #[serde(default)]
    /// The row open in the details view.
    pub detail: Option<DetailV>,
    /// The row under the cursor (the client's).
    #[serde(default, alias = "selected")]
    pub cursor: Option<usize>,
    /// The screen rows the client has for the overlay: past it the rows are
    /// windowed around the cursor, the head, totals and keys always drawn.
    #[serde(default)]
    pub height: Option<usize>,
    /// Where the keys are (the client's): `search`, `filters` or `list` (the default).
    #[serde(default)]
    pub focus: Option<String>,
    /// The ids marked with Space (the client's).
    #[serde(default)]
    pub marked: Vec<String>,
    /// A batch in flight (the host's).
    #[serde(default)]
    pub batch: Option<BatchV>,
}

/// The totals in `room` cells: whole ` · ` parts from the left, as many as fit.
fn fit_totals(totals: &str, room: usize) -> String {
    let mut kept = String::new();
    for part in totals.split(" · ") {
        let next = if kept.is_empty() {
            part.to_owned()
        } else {
            format!("{kept} · {part}")
        };
        if next.chars().count() > room {
            break;
        }
        kept = next;
    }
    kept
}

/// Draw the overlay at `w` cells: the list, the processes, or the details of
/// one row.
#[must_use]
pub fn extensions(p: &ExtensionsView, w: usize, m: bool) -> Vec<Item> {
    if let Some(d) = &p.detail {
        return out(detail(d, w, m));
    }
    if p.view == "processes" {
        return out(processes(p, w, m));
    }
    out(list(p, w, m))
}

/// The processes table, the kernel's first.
fn processes(p: &ExtensionsView, w: usize, m: bool) -> Vec<Line> {
    let wide = w >= WIDE;
    let mut lines = vec![panel_head(
        w,
        "Processes",
        vec![t(p.procs.len().to_string(), "d")],
        Some("esc close"),
        true,
        m,
    )];
    let cells: Vec<Vec<String>> = p
        .procs
        .iter()
        .map(|r| {
            vec![
                r.pid.clone(),
                r.runtime.clone(),
                r.mem.clone(),
                r.cpu.clone(),
                r.up.clone(),
                r.hosts.clone(),
            ]
        })
        .collect();
    let keep: &[usize] = if wide { &[0, 1, 2, 3, 4, 5] } else { &[0, 2] };
    let head = ["PID", "RUNTIME", "MEM", "CPU", "UP", "EXTENSIONS"];
    lines.extend(grid(&head, &cells, keep, p.cursor, w));
    if p.procs.is_empty() {
        lines.push(vec![sp(2), t("no processes", "d")]);
    }
    if !p.totals.is_empty() {
        lines.push(vec![
            sp(2),
            t(fit_totals(&p.totals, w.saturating_sub(2)), "d"),
        ]);
    }
    let keys = if wide {
        "p extensions · enter details · esc close"
    } else {
        "p extensions · enter · esc"
    };
    lines.push(vec![sp(2), t(keys, "d")]);
    lines
}

/// The list: its head, the filters, the search, the roles, what the list's
/// state says, the rows, the totals and the keys (board H2·40).
fn list(p: &ExtensionsView, w: usize, m: bool) -> Vec<Line> {
    let narrow = w < WIDE;
    let l = &p.list;
    let no_list = l.age.is_none();
    let loading = no_list && l.refreshing;
    let lost = no_list && !l.refreshing && (l.offline || l.failed.is_some());
    let query = p.query.as_deref().filter(|q| !q.is_empty());
    let focus = p.focus.as_deref().unwrap_or("list");
    // The focused place leads with `❯`, as the cursor's row does: the same in mono.
    let lead = |on: &str| {
        if focus == on { t("❯ ", "ac") } else { sp(2) }
    };
    let c = p.counts.unwrap_or_default();
    let head = match (&l.age, l.offline, &l.failed) {
        _ if lost => {
            if l.offline {
                "offline".to_owned()
            } else {
                "no list".to_owned()
            }
        }
        (Some(age), true, _) => format!("offline · list from {age} ago"),
        (Some(age), _, Some(_)) => format!("list from {age} ago"),
        _ => "esc close".to_owned(),
    };
    let mut lines = vec![panel_head(w, "Extensions", vec![], Some(&head), true, m)];
    let on = if p.filter.is_empty() {
        "all"
    } else {
        p.filter.as_str()
    };
    // The filters: what the list does not know yet reads `—`.
    let unknown = |n: usize| {
        if no_list {
            "—".to_owned()
        } else {
            n.to_string()
        }
    };
    let tabs = [
        ("All", unknown(c.all), "all"),
        ("Installed", c.installed.to_string(), "installed"),
        ("Updates", unknown(c.updates), "updates"),
    ];
    let mut f: Line = vec![lead("filters")];
    for (i, (name, n, key)) in tabs.iter().enumerate() {
        if i > 0 {
            f.push(sp(if narrow { 1 } else { 2 }));
        }
        f.push(if *key == on {
            if m {
                t(format!("[{name} {n}]"), "b")
            } else {
                t(format!(" {name} {n} "), "btn b")
            }
        } else {
            t(format!(" {name} {n} "), "d")
        });
    }
    lines.push(lr(
        f,
        if narrow {
            vec![]
        } else {
            vec![t("←→ filter", "dd")]
        },
        w,
        true,
    ));
    // The search box: the input's box, under the filters (decision 0107 §2).
    // Focused it is drawn as the input is, else dim.
    let typing = focus == "search";
    let mut sbox: Line = match query {
        Some(q) => vec![t(q, "i")],
        None => vec![],
    };
    if typing {
        sbox.push(t(" ", "cur"));
    }
    if query.is_none() {
        sbox.push(t("Search extensions…", "dd"));
    }
    let sbox = match query {
        Some(_) => {
            let total = match on {
                "installed" => c.installed,
                "updates" => c.updates,
                _ => c.all,
            };
            lr(
                sbox,
                vec![t(format!("{} of {total}", p.rows.len()), "d")],
                w.saturating_sub(4),
                true,
            )
        }
        None => sbox,
    };
    lines.extend(if typing {
        input_box(sbox, w, m)
    } else {
        boxed(vec![sbox], w, &BoxOpts::default())
    });
    let missing: Vec<&str> = match &p.roles {
        Some(r) => {
            let mut line: Line = vec![sp(2)];
            let mut gone = Vec::new();
            for (i, (name, by)) in [
                ("session store", &r.session_store),
                ("provider", &r.provider),
                ("client", &r.client),
            ]
            .into_iter()
            .enumerate()
            {
                if i > 0 {
                    line.push(sp(2));
                }
                match by {
                    Some(id) => {
                        line.push(g(m, "✓", "ok", "ok"));
                        line.push(t(format!(" {name}"), "d"));
                        if !narrow {
                            line.push(t(format!(" {id}"), "i"));
                        }
                    }
                    None => {
                        gone.push(name);
                        line.push(g(m, "✗", "missing", "er"));
                        line.push(t(format!(" {name}"), "er"));
                        if !narrow {
                            line.push(t(" none", "er"));
                        }
                    }
                }
            }
            lines.push(fit(line, w));
            gone
        }
        None => Vec::new(),
    };
    lines.push(vec![]);
    // What the list's state says, then a missing role, each with its fix.
    let warn = || g(m, "!", "warn", "at");
    let age = l.age.clone().unwrap_or_default();
    let fail = l.failed.clone().unwrap_or_default();
    let note: Option<(crate::Seg, String, &str)> = if loading {
        Some((
            spin("lv"),
            "fetching the list from orrery-releases · the installed rows work meanwhile".to_owned(),
            "d",
        ))
    } else if lost {
        let text = match (narrow, l.offline) {
            (true, true) => "No list: offline, nothing cached. r retries.".to_owned(),
            (true, false) => format!("No list: {fail}, nothing cached. r retries."),
            (false, true) => "No list: offline, and no copy cached yet. r tries again. orrery install <source> needs no list: a git URL, a folder or npm:<package>.".to_owned(),
            (false, false) => format!("No list: {fail}, and no copy cached yet. r tries again. orrery install <source> needs no list: a git URL, a folder or npm:<package>."),
        };
        Some((warn(), text, "at"))
    } else if l.offline {
        let text = if narrow {
            format!("offline · the list from {age} ago · installing needs the network")
        } else {
            format!(
                "offline · showing the list from {age} ago · installing and updating need the network"
            )
        };
        Some((g(m, "○", "offline", "d"), text, "d"))
    } else if l.failed.is_some() {
        let text = if narrow {
            format!("list failed ({fail}) · the copy from {age} ago · r retries")
        } else {
            format!("the list failed: {fail} · showing the copy from {age} ago · r retries")
        };
        Some((warn(), text, "at"))
    } else {
        None
    };
    if let Some((glyph, text, cls)) = note {
        lines.extend(para(vec![sp(2), glyph, sp(1)], &text, w, cls, None));
        lines.push(vec![]);
    }
    for role in &missing {
        let (fix, why) = match *role {
            "provider" => ("Orrery cannot answer", "Orrery cannot answer until one is"),
            "client" => ("nothing draws Orrery", "nothing draws Orrery until one is"),
            _ => (
                "sessions are not kept",
                "sessions are not kept until one is",
            ),
        };
        let text = if narrow {
            format!("No {role}: {fix}.")
        } else {
            format!(
                "No {role} is installed: {why}. Search \"{role}\" to find one; orrery install <id> adds it."
            )
        };
        lines.extend(para(
            vec![sp(2), g(m, "✗", "missing", "er"), sp(1)],
            &text,
            w,
            "er",
            None,
        ));
        lines.push(vec![]);
    }
    // The rows, or what an empty list means.
    if p.rows.is_empty() {
        let (first, then) = match (query, on) {
            (Some(q), _) => (
                format!("Nothing matches \"{q}\" in names, descriptions, authors, tags or kinds."),
                "Esc clears the search. Not in the list? orrery install takes a git URL, a folder or npm:<package>.".to_owned(),
            ),
            (None, "updates") => ("No updates: every installed extension is on its listed version.".to_owned(), "Built-ins update with Orrery (/update).".to_owned()),
            _ => {
                let sep = std::path::MAIN_SEPARATOR;
                (
                    format!("No extensions in ~{sep}.orrery{sep}extensions or .orrery{sep}extensions"),
                    "orrery install <source>".to_owned(),
                )
            }
        };
        lines.extend(para(vec![sp(2)], &first, w, "i", None));
        lines.extend(para(vec![sp(2)], &then, w, "d", None));
    }
    let mut tail: Vec<Line> = vec![vec![]];
    // A batch in flight: a line per extension, then the summary (0107 §4).
    if let Some(b) = &p.batch {
        for it in &b.items {
            let mark = match it.state.as_str() {
                "done" => g(m, "✓", "done", "ok"),
                "failed" => g(m, "✗", "failed", "er"),
                _ if m => t("[running]", "i"),
                _ => spin("lv"),
            };
            tail.push(fit(
                vec![
                    sp(2),
                    mark,
                    sp(1),
                    t(it.id.clone(), "b"),
                    t(format!(" · {}", it.step), "d"),
                ],
                w,
            ));
            if let Some(fix) = it
                .fix
                .as_deref()
                .filter(|f| it.state == "failed" && !f.is_empty())
            {
                tail.extend(para(vec![sp(4)], fix, w, "er", None));
            }
        }
        if !b.summary.is_empty() {
            tail.push(fit(vec![sp(2), t(b.summary.clone(), "d")], w));
        }
    }
    if !p.totals.is_empty() {
        tail.push(vec![
            sp(2),
            t(fit_totals(&p.totals, w.saturating_sub(2)), "d"),
        ]);
    }
    // The keys of the focused place (decision 0107 §3).
    let retry = lost || (l.failed.is_some() && !l.offline);
    let esc = if p.marked.is_empty() {
        "esc close"
    } else {
        "esc unselect"
    };
    let (first, then) = match (focus, narrow) {
        ("search", false) => (
            "type to search|↑ filters|↓ the list|enter the list|esc clear".to_owned(),
            None,
        ),
        ("search", true) => ("enter the list|esc clear".to_owned(), None),
        ("filters", false) => (
            "←→ filter|↓ search|enter the list|esc the list".to_owned(),
            None,
        ),
        ("filters", true) => ("←→ filter|enter the list".to_owned(), None),
        (_, false) => (
            format!(
                "{}↑↓ move|space select|enter details|←→ filter|{esc}",
                if retry { "r retry the list|" } else { "" }
            ),
            Some("i install|u update|x remove|l load or unload|p processes"),
        ),
        (_, true) => (
            format!(
                "{}space select|enter details|{esc}",
                if retry { "r retry|" } else { "" }
            ),
            Some("i install|x remove|p processes"),
        ),
    };
    tail.push(keys(&first, w, 2));
    if let Some(then) = then {
        tail.push(keys(then, w, 2));
    }
    // Taller than the client's rows: a window of rows around the cursor,
    // `N more above` / `N more below` for the rest (never ↑, the update mark) (two lines a row, one per marker).
    let n = p.rows.len();
    let room = p
        .height
        .map_or(usize::MAX, |h| h.saturating_sub(lines.len() + tail.len()));
    let (from, to) = if 2 * n > room {
        let k = (room.saturating_sub(2) / 2).clamp(1, n);
        let cur = p.cursor.unwrap_or(0).min(n - 1);
        let from = cur.saturating_sub(k / 2).min(n - k);
        (from, from + k)
    } else {
        (0, n)
    };
    if from > 0 {
        lines.push(vec![sp(4), t(format!("{from} more above"), "d")]);
    }
    for (i, r) in p.rows.iter().enumerate().take(to).skip(from) {
        let cur = focus == "list" && p.cursor == Some(i);
        lines.extend(row(r, cur, p.marked.contains(&r.id), w));
    }
    if to < n {
        lines.push(vec![sp(4), t(format!("{} more below", n - to), "d")]);
    }
    lines.extend(tail);
    lines
}

/// One row, two lines (decision 0107 §1): the cursor, ✓ when marked, the
/// mark (● installed, ○ available, ↑ update), the name and its version, the
/// new version on the right; under it the kinds, the author and the
/// description, the description dropped under 60 columns. An installed row
/// that is turned off is dimmed and says so in its parentheses; a failed
/// one's line is the host's subtitle, in red, since it names the fix.
fn row(r: &ExtRowV, cur: bool, marked: bool, w: usize) -> Vec<Line> {
    let dim = r.installed && !r.loaded;
    let mark = if r.update.is_some() {
        t("↑", "ac")
    } else if !r.installed {
        t("○", "d")
    } else {
        t("●", if dim { "dd" } else { "ok" })
    };
    let name = if r.name.is_empty() { &r.id } else { &r.name };
    let mut left = vec![
        t(if cur { "❯ " } else { "  " }, if cur { "ac" } else { "" }),
        if marked { t("✓ ", "ok") } else { sp(2) },
        mark,
        sp(1),
        t(name.clone(), if dim { "dd" } else { "b" }),
    ];
    if !r.version.is_empty() {
        let v = if dim {
            format!(" ({} · unloaded)", r.version)
        } else {
            format!(" ({})", r.version)
        };
        left.push(t(v, if dim { "dd" } else { "d" }));
    }
    let right = r
        .update
        .as_ref()
        .map_or_else(Vec::new, |v| vec![t(format!("↑ {v}"), "ac")]);
    let mut first = lr(left, right, w, true);
    if cur {
        first = sel(first);
    }
    let cls = if r.failed {
        "er"
    } else if dim {
        "dd"
    } else {
        "d"
    };
    let old = r.failed || (r.author.is_empty() && r.description.is_empty());
    let text = if old && !r.subtitle.is_empty() {
        r.subtitle.clone()
    } else {
        let mut parts = Vec::new();
        if !r.kinds.is_empty() {
            parts.push(r.kinds.join(", "));
        }
        if !r.author.is_empty() {
            parts.push(format!("by {}", r.author));
        } else if r.builtin {
            parts.push("comes with Orrery".to_owned());
        }
        if w >= WIDE && !r.description.is_empty() {
            parts.push(r.description.clone());
        }
        parts.join(" · ")
    };
    let second = fit(vec![sp(6), t(tr(&text, w.saturating_sub(6)), cls)], w);
    vec![first, second]
}

/// Header and rows as plain columns, two spaces apart, the cursor's row
/// marked. Each column is as wide as its widest cell; `keep` picks columns.
fn grid(
    head: &[&str],
    rows: &[Vec<String>],
    keep: &[usize],
    cursor: Option<usize>,
    w: usize,
) -> Vec<Line> {
    let widths: Vec<usize> = keep
        .iter()
        .map(|&c| {
            rows.iter()
                .map(|r| r[c].chars().count())
                .chain([head[c].len()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    let line = |cells: Vec<&str>, cls: &str, on: Option<bool>| -> Line {
        let mut l: Line = vec![match on {
            Some(on) => arrow(on),
            None => sp(2),
        }];
        for (k, cell) in cells.iter().enumerate() {
            if k > 0 {
                l.push(sp(2));
            }
            l.push(t(ps(cell, widths[k]), cls));
        }
        fit(l, w)
    };
    let mut out = vec![line(keep.iter().map(|&c| head[c]).collect(), "d", None)];
    for (i, r) in rows.iter().enumerate() {
        out.push(line(
            keep.iter().map(|&c| r[c].as_str()).collect(),
            "",
            Some(cursor == Some(i)),
        ));
    }
    out
}

/// The details of one row: each fact on its own line, and the fix when the
/// row failed. Esc goes back to the list.
fn detail(d: &DetailV, w: usize, m: bool) -> Vec<Line> {
    let mut lines = vec![panel_head(w, &d.title, vec![], Some("esc back"), true, m)];
    for line in &d.lines {
        let k = line.first().map_or("", |k| k.as_str());
        let v = line.get(1).map_or("", |v| v.as_str());
        let cls = line.get(2).map_or("", |c| c.as_str());
        lines.extend(para(vec![sp(2), t(ps(k, 11), "d")], v, w, cls, None));
    }
    if d.failed {
        lines.push(vec![sp(2), t(format!("orrery ext show {}", d.title), "er")]);
    }
    lines.push(vec![]);
    lines.push(keys("esc back", w, 2));
    lines.into_iter().map(|l| fit(l, w)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Seg;

    fn view(v: serde_json::Value) -> ExtensionsView {
        serde_json::from_value(v).unwrap()
    }

    fn text(p: &ExtensionsView, w: usize, m: bool) -> Vec<String> {
        extensions(p, w, m)
            .into_iter()
            .filter_map(|i| match i {
                crate::Item::Line(l) => Some(crate::plain(&l)),
                _ => None,
            })
            .collect()
    }

    fn segs(p: &ExtensionsView, w: usize) -> Vec<Seg> {
        extensions(p, w, false)
            .into_iter()
            .filter_map(|i| match i {
                Item::Line(l) => Some(l),
                _ => None,
            })
            .flatten()
            .collect()
    }

    /// An update, an unloaded one, a built-in and one not installed, the list 2h old.
    fn four() -> ExtensionsView {
        view(serde_json::json!({
            "view": "extensions",
            "filter": "all",
            "rows": [
                { "id": "ci-watch", "version": "1.2.0", "kinds": ["ui", "tools"], "installed": true, "loaded": true, "update": "1.3.0", "mark": "update", "subtitle": "1.2.0 · ui, tools · loaded" },
                { "id": "mail", "version": "0.4.0", "kinds": ["tools"], "installed": true, "loaded": false, "mark": "installed", "subtitle": "0.4.0 · tools · unloaded" },
                { "id": "git", "version": "0.3.0", "kinds": ["tools"], "installed": true, "loaded": true, "builtin": true, "mark": "installed", "subtitle": "comes with Orrery · tools · loaded" },
                { "id": "jira", "version": "0.4.2", "kinds": ["tools"], "author": "example", "mark": "available", "subtitle": "tools · example · Jira issues as tools." }
            ],
            "counts": { "all": 4, "installed": 3, "updates": 1, "unloaded": 1 },
            "list": { "age": "2h", "refreshing": false, "offline": false, "failed": null },
            "roles": { "session-store": "session-sqlite", "provider": "anthropic", "client": "ratatui" },
            "totals": "4 listed · 3 installed · 1 update · 1 unloaded",
            "cursor": 0
        }))
    }

    /// 80 columns: the filters, the roles, the marks, the new version on the
    /// right, the subtitles, the totals and the read-only keys.
    #[test]
    fn eighty_columns_draw_the_one_list() {
        let l = text(&four(), 80, false);
        assert!(
            l[0].contains("Extensions") && l[0].contains("esc close"),
            "{l:?}"
        );
        assert!(
            l[1].contains("All 4") && l[1].contains("Installed 3") && l[1].contains("Updates 1"),
            "{}",
            l[1]
        );
        assert!(
            l[5].contains("session store session-sqlite") && l[5].contains("provider anthropic"),
            "{}",
            l[5]
        );
        let ci = l.iter().find(|s| s.contains("ci-watch")).expect("ci-watch");
        assert!(
            ci.contains("↑ ci-watch") && ci.trim_end().ends_with("↑ 1.3.0"),
            "{ci}"
        );
        assert!(l.iter().any(|s| s.contains("○ jira")), "{l:?}");
        assert!(l.iter().any(|s| s.contains("comes with Orrery")), "{l:?}");
        assert!(
            l.iter().any(|s| s.contains("4 listed · 3 installed")),
            "{l:?}"
        );
        assert!(
            l.iter().any(|s| s.contains("space select"))
                && l.last().unwrap().contains("p processes"),
            "{l:?}"
        );
        assert!(l.iter().all(|s| s.chars().count() <= 80), "{l:?}");
    }

    /// An unloaded row is dimmed, and its subtitle says so in words.
    #[test]
    fn an_unloaded_row_is_dim() {
        let s = segs(&four(), 80);
        assert!(
            s.iter()
                .any(|x| matches!(x, Seg::T(t, c) if t == "mail" && c == "dd")),
            "{s:?}"
        );
        assert!(
            s.iter()
                .any(|x| matches!(x, Seg::T(t, c) if t.contains("unloaded") && c == "dd")),
            "{s:?}"
        );
    }

    /// 40 columns: every line within 40, role ids dropped, keys on two lines.
    #[test]
    fn forty_columns_fit() {
        let l = text(&four(), 40, false);
        assert!(l.iter().all(|s| s.chars().count() <= 40), "{l:?}");
        assert!(!l[5].contains("anthropic"), "{}", l[5]);
        assert!(l[3].contains("Search extensions…"), "{l:?}");
    }

    /// Mono: the active filter in brackets, the roles' marks in words.
    #[test]
    fn mono_says_it_in_words() {
        let l = text(&four(), 80, true);
        assert!(l[1].contains("[All 4]"), "{}", l[1]);
        assert!(l[5].contains("[ok]"), "{}", l[5]);
    }

    /// First open, nothing cached: `—` for what the list does not know yet, and the fetch named.
    #[test]
    fn loading_names_the_fetch() {
        let mut p = four();
        p.list = ListV {
            refreshing: true,
            ..ListV::default()
        };
        let l = text(&p, 80, false);
        assert!(
            l[1].contains("All —") && l[1].contains("Updates —"),
            "{}",
            l[1]
        );
        assert!(
            l.iter()
                .any(|s| s.contains("fetching the list from orrery-releases")),
            "{l:?}"
        );
    }

    /// Offline with nothing cached: the reason and the way that needs no list.
    #[test]
    fn offline_with_nothing_cached_says_how_to_install() {
        let mut p = four();
        p.list = ListV {
            offline: true,
            failed: Some("connection refused".into()),
            ..ListV::default()
        };
        let l = text(&p, 80, false);
        assert!(l[0].contains("offline"), "{}", l[0]);
        assert!(l.iter().any(|s| s.contains("No list: offline")), "{l:?}");
        assert!(l.iter().any(|s| s.contains("r retry")), "{l:?}");
    }

    /// The list failed with a copy cached: the reason, its age, and `r`.
    #[test]
    fn a_failed_list_keeps_the_copy() {
        let mut p = four();
        p.list = ListV {
            age: Some("2h".into()),
            failed: Some("HTTP 503".into()),
            ..ListV::default()
        };
        let l = text(&p, 80, false);
        assert!(l[0].contains("list from 2h ago"), "{}", l[0]);
        assert!(
            l.iter().any(|s| s.contains("the list failed: HTTP 503")),
            "{l:?}"
        );
    }

    /// A search with no match says what was searched and how to clear it.
    #[test]
    fn an_empty_search_says_what_was_searched() {
        let mut p = four();
        p.query = Some("kubernetes".into());
        p.rows.clear();
        let l = text(&p, 80, false);
        assert!(
            l.iter()
                .any(|s| s.contains("kubernetes") && s.contains("0 of 4")),
            "{l:?}"
        );
        assert!(
            l.iter()
                .any(|s| s.contains("Nothing matches \"kubernetes\"")),
            "{l:?}"
        );
        assert!(
            l[3].contains("kubernetes"),
            "the box is under the filters: {l:?}"
        );
    }

    /// A missing provider: ✗ in the roles line and the fix above the rows.
    #[test]
    fn a_missing_provider_is_said_with_its_fix() {
        let mut p = four();
        p.roles = Some(RolesV {
            session_store: Some("session-sqlite".into()),
            provider: None,
            client: Some("ratatui".into()),
        });
        let l = text(&p, 80, false);
        assert!(l[5].contains("✗ provider none"), "{}", l[5]);
        assert!(
            l.iter().any(|s| s.contains("No provider is installed")),
            "{l:?}"
        );
    }

    /// Empty, the list names `orrery install`.
    #[test]
    fn empty_names_the_install_command() {
        let p = view(serde_json::json!({ "view": "extensions", "rows": [], "totals": "" }));
        let l = text(&p, 80, true);
        let sep = std::path::MAIN_SEPARATOR;
        assert!(
            l.iter().any(|s| s.contains(&format!(
                "No extensions in ~{sep}.orrery{sep}extensions or .orrery{sep}extensions"
            ))),
            "{l:?}"
        );
        assert!(
            l.iter().any(|s| s.trim() == "orrery install <source>"),
            "{l:?}"
        );
    }

    /// `p`: the processes table, its keys naming the way back.
    #[test]
    fn the_processes_stay_behind_p() {
        let p = view(serde_json::json!({ "view": "processes", "procs": [
            { "pid": "100", "runtime": "kernel", "mem": "3.0 MB", "cpu": "—", "up": "1m30s", "hosts": "—" }
        ], "totals": "1 extension · 1 running · 3.0 MB" }));
        let l = text(&p, 80, false);
        assert!(l[0].contains("Processes 1"), "{l:?}");
        assert!(l[1].contains("PID") && l[1].contains("EXTENSIONS"), "{l:?}");
        assert!(l.last().unwrap().contains("p extensions"), "{l:?}");
    }

    /// Taller than `height`: the head, totals and keys stay; the rows are a
    /// window around the cursor with `N more above` / `N more below`.
    #[test]
    fn overflow_windows_the_rows_around_the_cursor() {
        let mut p = four();
        let rows = p.rows.clone();
        for _ in 0..4 {
            p.rows.extend(rows.iter().cloned());
        }
        p.height = Some(16);
        p.cursor = Some(10);
        let l = text(&p, 80, false);
        assert!(l.len() <= 16, "{l:?}");
        assert!(l[0].contains("Extensions"), "{l:?}");
        assert!(l.iter().any(|s| s.contains(" more above")), "{l:?}");
        assert!(l.iter().any(|s| s.contains(" more below")), "{l:?}");
        assert!(
            l.iter().any(|s| s.starts_with("❯")),
            "the cursor's row is in the window: {l:?}"
        );
        assert!(l.iter().any(|s| s.contains("4 listed")), "{l:?}");
        assert!(l.last().unwrap().contains("p processes"), "{l:?}");
        p.height = None;
        assert!(text(&p, 80, false).len() > 40, "no height draws every row");
    }

    /// Totals too long for the width keep whole parts from the left.
    #[test]
    fn the_totals_keep_the_parts_that_fit() {
        assert_eq!(
            fit_totals("3 extensions · 1 shadowed · 1 running · 1.4 MB", 38),
            "3 extensions · 1 shadowed · 1 running"
        );
        assert_eq!(
            fit_totals("3 extensions · 1 running", 78),
            "3 extensions · 1 running"
        );
    }

    /// A detail's third item dims its value: the copy a closer layer hides.
    #[test]
    fn the_shadows_line_is_drawn_dim() {
        let p = view(
            serde_json::json!({ "view": "extensions", "detail": { "title": "git", "lines": [
            ["from", "workspace · /w/git"],
            ["shadows", "user · /u/git", "d"]
        ] } }),
        );
        let s = segs(&p, 80);
        assert!(
            s.iter()
                .any(|x| matches!(x, Seg::T(t, c) if t == "user · /u/git" && c == "d")),
            "dim value"
        );
        assert!(
            s.iter()
                .any(|x| matches!(x, Seg::T(t, c) if t == "workspace · /w/git" && c.is_empty())),
            "plain value"
        );
    }

    /// The details head is `── git ──…`: one space after a title with no count; Esc goes back.
    #[test]
    fn detail_head_has_one_space_after_the_title() {
        let p = view(
            serde_json::json!({ "view": "extensions", "detail": { "title": "git", "lines": [["runtime", "rust"]] } }),
        );
        let l = text(&p, 80, false);
        assert!(
            l[0].starts_with("── git ─") && l[0].contains("esc back"),
            "{}",
            l[0]
        );
        assert_eq!(l[0].chars().count(), 80, "{}", l[0]);
    }

    /// Rows as decision 0107 §1 composes them: name, version, author, description.
    fn modern() -> ExtensionsView {
        view(serde_json::json!({
            "view": "extensions",
            "filter": "all",
            "rows": [
                { "id": "git", "name": "git", "version": "0.2.2", "update": "0.2.3", "kinds": ["tools"], "author": "kouji-dev", "description": "Git status, diffs, commits and branches as agent tools.", "installed": true, "loaded": true },
                { "id": "mail", "name": "mail", "version": "0.4.0", "kinds": ["tools"], "author": "acme", "description": "Reads and drafts mail.", "installed": true, "loaded": false },
                { "id": "jira", "name": "jira", "version": "0.4.2", "kinds": ["tools"], "author": "example", "description": "Jira issues as tools.", "installed": false }
            ],
            "counts": { "all": 3, "installed": 2, "updates": 1 },
            "list": { "age": "2h" },
            "totals": "3 listed · 2 installed · 1 update",
            "cursor": 0
        }))
    }

    /// 80 columns: `↑ git (0.2.2)` with `↑ 0.2.3` at the right; line 2 the
    /// kinds, the author and the description; an unloaded row says so.
    #[test]
    fn a_row_is_two_lines() {
        let l = text(&modern(), 80, false);
        let i = l
            .iter()
            .position(|s| s.contains("↑ git (0.2.2)"))
            .expect("git");
        assert!(l[i].starts_with("❯"), "{}", l[i]);
        assert!(l[i].trim_end().ends_with("↑ 0.2.3"), "{}", l[i]);
        // 6 cells of indent + 78 of text: cut with … at 80 (decision 0107 §1).
        assert_eq!(
            l[i + 1].trim(),
            "tools · by kouji-dev · Git status, diffs, commits and branches as agent t…"
        );
        assert!(
            l.iter().any(|s| s.contains("● mail (0.4.0 · unloaded)")),
            "{l:?}"
        );
        assert!(l.iter().any(|s| s.contains("○ jira (0.4.2)")), "{l:?}");
    }

    /// 40 columns, colour or not: the description is dropped, everything fits.
    #[test]
    fn forty_columns_drop_the_description() {
        for m in [false, true] {
            let l = text(&modern(), 40, m);
            assert!(l.iter().all(|s| s.chars().count() <= 40), "{l:?}");
            assert!(
                l.iter().any(|s| s.trim() == "tools · by kouji-dev"),
                "{l:?}"
            );
            assert!(!l.iter().any(|s| s.contains("Git status")), "{l:?}");
        }
    }

    /// The search box is the input's box under the filters: a dim
    /// placeholder when empty, the query and `n of N` while it filters.
    #[test]
    fn the_search_box_is_under_the_filters() {
        let mut p = modern();
        let l = text(&p, 80, false);
        assert!(l[2].starts_with("╭") && l[4].starts_with("╰"), "{l:?}");
        assert_eq!(
            l[3].trim_matches(|c| c == '│' || c == ' '),
            "Search extensions…"
        );
        p.query = Some("git".into());
        p.rows.truncate(1);
        let l = text(&p, 80, false);
        assert!(
            l[3].contains("│ git") && l[3].ends_with("1 of 3 │"),
            "{}",
            l[3]
        );
        // An empty query is the placeholder, never `0 of N`.
        p.query = Some(String::new());
        assert!(text(&p, 80, false)[3].contains("Search extensions…"));
    }

    /// Focused, the box is drawn as the input is (heavy in mono) and no row
    /// shows the cursor; the filters lead with `❯`; the keys follow the focus.
    #[test]
    fn the_focus_is_drawn_where_the_keys_are() {
        let mut p = modern();
        p.focus = Some("search".into());
        let l = text(&p, 80, true);
        assert!(l[2].starts_with("┏"), "heavy in mono: {}", l[2]);
        assert!(!l.iter().any(|s| s.starts_with("❯")), "one focus: {l:?}");
        assert!(l.last().unwrap().contains("esc clear"), "{l:?}");
        let s = segs(&p, 80);
        assert!(
            s.iter()
                .any(|x| matches!(x, Seg::T(t, c) if t.starts_with("╭") && c == "ac")),
            "accent in colour: {s:?}"
        );
        p.focus = Some("filters".into());
        let l = text(&p, 80, true);
        assert!(l[1].starts_with("❯"), "{}", l[1]);
        assert!(l[2].starts_with("╭"), "unfocused, the light box: {}", l[2]);
        assert!(l.last().unwrap().contains("←→ filter"), "{l:?}");
        p.focus = None;
        let l = text(&p, 80, false);
        assert!(
            !l.iter().any(|s| s.contains("/ search")),
            "no `/` key: {l:?}"
        );
    }

    /// A marked row shows ✓ before its mark; Esc then reads `unselect`.
    #[test]
    fn marked_rows_show_a_check() {
        let mut p = modern();
        p.marked = vec!["jira".into(), "mail".into()];
        let l = text(&p, 80, true);
        assert!(l.iter().any(|s| s.contains("✓ ○ jira")), "{l:?}");
        assert!(l.iter().any(|s| s.contains("✓ ● mail")), "{l:?}");
        assert!(!l.iter().any(|s| s.contains("✓ ↑ git")), "{l:?}");
        assert!(l.iter().any(|s| s.contains("esc unselect")), "{l:?}");
    }

    /// A batch: a line per extension (running, done, failed with its fix) and the summary.
    #[test]
    fn a_batch_draws_its_progress() {
        let mut p = modern();
        p.batch = Some(
            serde_json::from_value(serde_json::json!({
                "items": [
                    { "id": "jira", "step": "installed", "state": "done" },
                    { "id": "mail", "step": "verify", "state": "failed", "fix": "The checksum differs: orrery install mail retries." },
                    { "id": "git", "step": "download", "state": "running" }
                ],
                "summary": "1 installed · 1 failed · 1 running"
            }))
            .unwrap(),
        );
        let l = text(&p, 80, false);
        assert!(l.iter().any(|s| s.contains("✓ jira · installed")), "{l:?}");
        assert!(l.iter().any(|s| s.contains("✗ mail · verify")), "{l:?}");
        assert!(
            l.iter().any(|s| s.contains("The checksum differs")),
            "{l:?}"
        );
        assert!(l.iter().any(|s| s.contains("git · download")), "{l:?}");
        assert!(
            l.iter()
                .any(|s| s.contains("1 installed · 1 failed · 1 running")),
            "{l:?}"
        );
        let mono = text(&p, 40, true);
        assert!(mono.iter().any(|s| s.contains("[done] jira")), "{mono:?}");
        assert!(mono.iter().any(|s| s.contains("[running] git")), "{mono:?}");
        assert!(mono.iter().all(|s| s.chars().count() <= 40), "{mono:?}");
    }
}
