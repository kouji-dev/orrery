//! `/extensions` (plan 39 T3.5, decision 0066 §9): the extensions and their
//! processes, live in the overlay. The host formats every cell; this draws
//! them. Rows are states in words, so mono reads the same as colour.

use serde::Deserialize;

use crate::{Item, Line, fit, ps, sp, t};

use super::{arrow, out, panel_head};

/// Under this many columns only the narrow columns show (decision 0066 §9).
const WIDE: usize = 60;
/// From this many columns every column shows; 60 to 89 drop CPU and UP (decision 0069 §2).
const ALL: usize = 90;

/// One extension: its cells, already formatted by the host.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ExtRowV {
    #[serde(default)]
    /// Its id.
    pub id: String,
    #[serde(default)]
    /// Its runtime.
    pub runtime: String,
    #[serde(default)]
    /// The layer it is from: `built-in`, `shipped`, `user` or `workspace`.
    pub from: String,
    #[serde(default)]
    /// Its state, in words.
    pub state: String,
    #[serde(default)]
    /// Its pid, or `—`.
    pub pid: String,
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
    /// How many times it was started again.
    pub restarts: String,
    /// It crashed, broke or was skipped: the row names `orrery ext show`.
    #[serde(default)]
    pub failed: bool,
    /// A closer layer hides this copy: drawn quiet, its state reads `shadowed`.
    #[serde(default)]
    pub shadowed: bool,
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

/// The overlay's props. `detail` set means the details view; otherwise
/// `view` names the table: `extensions` or `processes`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ExtensionsView {
    #[serde(default)]
    /// `extensions` or `processes`.
    pub view: String,
    #[serde(default)]
    /// The extensions, one row each.
    pub rows: Vec<ExtRowV>,
    #[serde(default)]
    /// The processes, one row each.
    pub procs: Vec<ProcRowV>,
    #[serde(default)]
    /// The line under the table.
    pub totals: String,
    #[serde(default)]
    /// The row open in the details view.
    pub detail: Option<DetailV>,
    /// The row under the cursor (the client's).
    #[serde(default, alias = "selected")]
    pub cursor: Option<usize>,
}

/// The totals in `room` cells: whole ` · ` parts from the left, as many as fit.
fn fit_totals(totals: &str, room: usize) -> String {
    let mut kept = String::new();
    for part in totals.split(" · ") {
        let next = if kept.is_empty() { part.to_owned() } else { format!("{kept} · {part}") };
        if next.chars().count() > room {
            break;
        }
        kept = next;
    }
    kept
}

/// Draw the overlay at `w` cells: the table, its totals, the failed rows'
/// fix, or the details of one row. Empty, it names `orrery install`.
#[must_use]
pub fn extensions(p: &ExtensionsView, w: usize, m: bool) -> Vec<Item> {
    if let Some(d) = &p.detail {
        return out(detail(d, w, m));
    }
    let procs = p.view == "processes";
    let title = if procs { "Processes" } else { "Extensions" };
    // Copies in use: a hidden copy is a row, not another extension.
    let n = if procs { p.procs.len() } else { p.rows.iter().filter(|r| !r.shadowed).count() };
    let mut lines = vec![panel_head(w, title, vec![t(n.to_string(), "d")], Some("esc close"), true, m)];
    let wide = w >= WIDE;
    if procs {
        let cells: Vec<Vec<String>> = p
            .procs
            .iter()
            .map(|r| vec![r.pid.clone(), r.runtime.clone(), r.mem.clone(), r.cpu.clone(), r.up.clone(), r.hosts.clone()])
            .collect();
        let keep: &[usize] = if wide { &[0, 1, 2, 3, 4, 5] } else { &[0, 2] };
        let head = ["PID", "RUNTIME", "MEM", "CPU", "UP", "EXTENSIONS"];
        lines.extend(grid(&head, &cells, keep, p.cursor, &[], &[], w));
        if p.procs.is_empty() {
            lines.push(vec![sp(2), t("no processes", "d")]);
        }
    } else {
        if p.rows.is_empty() {
            let sep = std::path::MAIN_SEPARATOR;
            lines.push(vec![sp(2), t(format!("No extensions in ~{sep}.orrery{sep}extensions or .orrery{sep}extensions"), "d")]);
            lines.push(vec![sp(2), t("orrery install <source>", "d")]);
            return out(lines);
        }
        let cells: Vec<Vec<String>> = p
            .rows
            .iter()
            .map(|r| {
                // A hidden copy reads `shadowed` whatever its state says.
                let state = if r.shadowed { "shadowed" } else { r.state.as_str() };
                vec![r.id.clone(), r.from.clone(), r.runtime.clone(), state.to_owned(), r.pid.clone(), r.mem.clone(), r.cpu.clone(), r.up.clone(), r.restarts.clone()]
            })
            .collect();
        let keep: &[usize] = if w >= ALL {
            &[0, 1, 2, 3, 4, 5, 6, 7, 8]
        } else if wide {
            &[0, 1, 2, 3, 4, 5, 8]
        } else {
            &[0, 3, 5]
        };
        let head = ["ID", "FROM", "RUNTIME", "STATE", "PID", "MEM", "CPU", "UP", "RESTARTS"];
        let failed: Vec<bool> = p.rows.iter().map(|r| r.failed).collect();
        let quiet: Vec<bool> = p.rows.iter().map(|r| r.shadowed).collect();
        lines.extend(grid(&head, &cells, keep, p.cursor, &failed, &quiet, w));
        lines.push(vec![sp(2), t(fit_totals(&p.totals, w.saturating_sub(2)), "d")]);
    }
    let keys = if wide { "p processes · enter details · esc close" } else { "p processes · enter · esc" };
    lines.push(vec![sp(2), t(keys, "d")]);
    out(lines)
}

/// Header and rows as plain columns, two spaces apart, the cursor's row
/// marked. Each column is as wide as its widest cell; `keep` picks columns.
/// A failed row (`failed[i]`) is followed by the fix, named by its id; a
/// quiet row (`quiet[i]`) is drawn dim.
fn grid(head: &[&str], rows: &[Vec<String>], keep: &[usize], cursor: Option<usize>, failed: &[bool], quiet: &[bool], w: usize) -> Vec<Line> {
    let widths: Vec<usize> = keep
        .iter()
        .map(|&c| rows.iter().map(|r| r[c].chars().count()).chain([head[c].len()]).max().unwrap_or(0))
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
        let cls = if quiet.get(i) == Some(&true) { "d" } else { "" };
        out.push(line(keep.iter().map(|&c| r[c].as_str()).collect(), cls, Some(cursor == Some(i))));
        if failed.get(i) == Some(&true) {
            out.push(fit(vec![sp(4), t(format!("orrery ext show {}", r[0]), "er")], w));
        }
    }
    out
}

/// The details of one row: each fact on its own line, and the fix when the
/// row failed.
fn detail(d: &DetailV, w: usize, m: bool) -> Vec<Line> {
    let mut lines = vec![panel_head(w, &d.title, vec![], Some("esc close"), true, m)];
    for line in &d.lines {
        let k = line.first().map_or("", |k| k.as_str());
        let v = line.get(1).map_or("", |v| v.as_str());
        let cls = line.get(2).map_or("", |c| c.as_str());
        lines.push(vec![sp(2), t(ps(k, 10), "d"), t(v, cls)]);
    }
    if d.failed {
        lines.push(vec![sp(2), t(format!("orrery ext show {}", d.title), "er")]);
    }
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

    fn three() -> ExtensionsView {
        view(serde_json::json!({
            "view": "extensions",
            "rows": [
                { "id": "git", "runtime": "rust", "state": "running", "pid": "4321", "mem": "1.4 MB", "cpu": "0.2%", "up": "12m05s", "restarts": "0" },
                { "id": "mail", "runtime": "node", "state": "crashed", "pid": "—", "mem": "—", "cpu": "—", "up": "—", "restarts": "3", "failed": true },
                { "id": "docs", "runtime": "rust", "state": "stopped", "pid": "—", "mem": "—", "cpu": "—", "up": "—", "restarts": "0" }
            ],
            "totals": "3 extensions · 1 running · 1.4 MB"
        }))
    }

    /// `git` in use from the workspace, its user copy hidden under it (still
    /// saying `running`, which the drawer must not show), and a crashed `mail`.
    fn with_copy() -> ExtensionsView {
        view(serde_json::json!({
            "view": "extensions",
            "rows": [
                { "id": "git", "from": "workspace", "runtime": "rust", "state": "stopped", "pid": "—", "mem": "—", "cpu": "—", "up": "—", "restarts": "0" },
                { "id": "git", "from": "user", "runtime": "rust", "state": "running", "pid": "—", "mem": "—", "cpu": "—", "up": "—", "restarts": "—", "shadowed": true },
                { "id": "mail", "from": "user", "runtime": "node", "state": "crashed", "pid": "—", "mem": "—", "cpu": "—", "up": "—", "restarts": "3", "failed": true }
            ],
            "totals": "2 extensions · 1 shadowed · 0 running · —"
        }))
    }

    /// 80 columns: FROM and the columns but CPU and UP, the failed row's fix, the totals, the keys.
    #[test]
    fn eighty_columns_show_the_columns_but_cpu_and_up_and_the_fix() {
        let l = text(&three(), 80, false);
        assert!(l[0].contains("Extensions 3") && l[0].contains("esc close"), "{l:?}");
        for word in ["ID", "FROM", "RUNTIME", "STATE", "PID", "MEM", "RESTARTS"] {
            assert!(l[1].contains(word), "{word} in {}", l[1]);
        }
        assert!(!l[1].contains("CPU") && !l[1].contains("UP"), "{}", l[1]);
        assert!(l[2].contains("running") && l[2].contains("4321"), "{}", l[2]);
        assert!(l.iter().any(|s| s.contains("crashed")), "{l:?}");
        assert!(l.iter().any(|s| s.trim() == "orrery ext show mail"), "{l:?}");
        assert!(l.iter().any(|s| s.contains("3 extensions · 1 running")), "{l:?}");
        assert!(l.last().unwrap().contains("p processes"), "{l:?}");
    }

    /// 100 columns: every column, and a hidden copy under its row in use, its
    /// state reading `shadowed` (not the `running` it carries), drawn quiet.
    #[test]
    fn a_hidden_copy_sits_under_its_row_and_is_drawn_quiet() {
        let l = text(&with_copy(), 100, false);
        assert!(l[0].contains("Extensions 2"), "a hidden copy is not counted: {}", l[0]);
        for word in ["ID", "FROM", "RUNTIME", "STATE", "PID", "MEM", "CPU", "UP", "RESTARTS"] {
            assert!(l[1].contains(word), "{word} in {}", l[1]);
        }
        assert!(l[2].contains("workspace") && l[2].contains("stopped"), "{}", l[2]);
        assert!(l[3].contains("user") && l[3].contains("shadowed") && !l[3].contains("running"), "{}", l[3]);
        assert!(l[4].contains("mail") && l[4].contains("crashed"), "{}", l[4]);
        let segs: Vec<Seg> = extensions(&with_copy(), 100, false)
            .into_iter()
            .filter_map(|i| match i {
                Item::Line(l) => Some(l),
                _ => None,
            })
            .flatten()
            .collect();
        assert!(segs.iter().any(|s| matches!(s, Seg::T(x, c) if x == "shadowed" && c == "d")), "the copy is dim");
        assert!(
            segs.iter().any(|s| matches!(s, Seg::T(x, c) if x.trim() == "workspace" && c != "d")),
            "the row in use is not dim"
        );
        assert!(l.last().unwrap().contains("p processes"), "{l:?}");
    }

    /// Totals too long for the width keep whole parts from the left.
    #[test]
    fn the_totals_keep_the_parts_that_fit() {
        assert_eq!(
            fit_totals("3 extensions · 1 shadowed · 1 running · 1.4 MB", 38),
            "3 extensions · 1 shadowed · 1 running"
        );
        assert_eq!(fit_totals("3 extensions · 1 running", 78), "3 extensions · 1 running");
    }

    /// 60 to 89 columns: FROM stays, CPU and UP go.
    #[test]
    fn seventy_columns_drop_cpu_and_up_only() {
        let l = text(&with_copy(), 70, false);
        assert!(l[1].contains("FROM") && l[1].contains("RESTARTS"), "{}", l[1]);
        assert!(!l[1].contains("CPU") && !l[1].contains("UP"), "{}", l[1]);
    }

    /// 40 columns: ID, STATE and MEM only, every line within 40 cells.
    #[test]
    fn forty_columns_show_id_state_and_mem_only() {
        let l = text(&three(), 40, false);
        assert!(l[1].contains("ID") && l[1].contains("STATE") && l[1].contains("MEM"), "{}", l[1]);
        assert!(!l[1].contains("RUNTIME") && !l[1].contains("RESTARTS"), "{}", l[1]);
        assert!(l.iter().all(|s| s.chars().count() <= 40), "{l:?}");
    }

    /// Empty, the overlay names `orrery install`.
    #[test]
    fn empty_names_the_install_command() {
        let p = view(serde_json::json!({ "view": "extensions", "rows": [], "totals": "" }));
        let l = text(&p, 80, true);
        let sep = std::path::MAIN_SEPARATOR;
        assert!(l.iter().any(|s| s.contains(&format!("No extensions in ~{sep}.orrery{sep}extensions or .orrery{sep}extensions"))), "{l:?}");
        assert!(l.iter().any(|s| s.trim() == "orrery install <source>"), "{l:?}");
    }

    /// A detail's third item dims its value: the copy a closer layer hides.
    #[test]
    fn the_shadows_line_is_drawn_dim() {
        let p = view(serde_json::json!({ "view": "extensions", "detail": { "title": "git", "lines": [
            ["from", "workspace · /w/git"],
            ["shadows", "user · /u/git", "d"]
        ] } }));
        let segs: Vec<Seg> = extensions(&p, 80, false)
            .into_iter()
            .filter_map(|i| match i {
                Item::Line(l) => Some(l),
                _ => None,
            })
            .flatten()
            .collect();
        assert!(segs.iter().any(|s| matches!(s, Seg::T(x, c) if x == "user · /u/git" && c == "d")), "dim value");
        assert!(segs.iter().any(|s| matches!(s, Seg::T(x, c) if x == "workspace · /w/git" && c.is_empty())), "plain value");
    }

    /// The details head is `── git ──…`: one space after a title with no count.
    #[test]
    fn detail_head_has_one_space_after_the_title() {
        let p = view(serde_json::json!({ "view": "extensions", "detail": { "title": "git", "lines": [["runtime", "rust"]] } }));
        let l = text(&p, 80, false);
        assert!(l[0].starts_with("── git ─"), "{}", l[0]);
        assert_eq!(l[0].chars().count(), 80, "{}", l[0]);
    }

    /// Mono: the same words, no colour needed.
    #[test]
    fn mono_says_the_state_in_words() {
        let l = text(&three(), 80, true);
        assert!(l.iter().any(|s| s.contains("stopped")), "{l:?}");
    }
}
