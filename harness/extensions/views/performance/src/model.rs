//! What the views show, from a `Processes`: the units, the totals, and the popup's rows grouped by parent. No
//! calls here, so all of it tests natively.

use orrery_view::Processes;
use std::collections::HashSet;

/// The popup's columns, in cells: name (its indent and glyph included), kind, pid, cpu, memory, a frame.
pub const NAME: usize = 26;
const KIND: usize = 13;
const PID: usize = 7;
const CPU: usize = 8;
const MEMORY: usize = 10;
const FRAME: usize = 10;

/// The group of Orrery itself: the app, its views and its extensions' processes.
pub const APP: &str = "app";

/// A share of one core, one decimal: `1.3%`, `0%` for nothing.
pub fn cpu(percent: f64) -> String {
    let s = format!("{percent:.1}");
    if s == "0.0" {
        "0%".into()
    } else {
        format!("{s}%")
    }
}

/// The line's and the summary's CPU: whole percents, `4%`.
pub fn cpu_whole(percent: f64) -> String {
    format!("{percent:.0}%")
}

/// Bytes, 1024-based: `346 MB` under a gigabyte, `1.2 GB` from one.
pub fn memory(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    let mb = (bytes as f64 / MB).round();
    if mb < 1024.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{:.1} GB", bytes as f64 / (MB * 1024.0))
    }
}

/// The popup's frame time: `6.0 ms`.
pub fn frame(ms: f64) -> String {
    format!("{ms:.1} ms")
}

/// The line's: `6 ms`.
pub fn frame_whole(ms: f64) -> String {
    format!("{ms:.0} ms")
}

/// `6 processes`, `1 process`.
pub fn count_text(n: usize) -> String {
    format!("{n} process{}", if n == 1 { "" } else { "es" })
}

/// What Orrery uses, added up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Totals {
    /// Percent of one core.
    pub cpu: f64,
    /// Bytes.
    pub memory: u64,
    /// The app, every agent, their children and the extensions' processes; remote agents are not counted.
    pub count: usize,
}

/// Every local process added up.
pub fn totals(p: &Processes) -> Totals {
    let mut t = Totals {
        cpu: p.app.cpu,
        memory: p.app.memory,
        count: 1,
    };
    for a in &p.agents {
        t.cpu += a.cpu;
        t.memory += a.memory;
        t.count += 1;
        for c in &a.children {
            t.cpu += c.cpu;
            t.memory += c.memory;
            t.count += 1;
        }
    }
    for e in &p.extensions {
        t.cpu += e.cpu;
        t.memory += e.memory;
        t.count += 1;
    }
    t
}

/// The popup's summary line.
pub fn summary(t: &Totals) -> String {
    format!(
        "Orrery uses {} of the CPU and {} of memory · {}",
        cpu_whole(t.cpu),
        memory(t.memory),
        count_text(t.count)
    )
}

/// The popup's header, aligned with the names (which start 3 cells in).
pub fn header() -> String {
    format!(
        "   {:<w$}{:<KIND$}{:>PID$}{:>CPU$}{:>MEMORY$}{:>FRAME$}",
        "Name",
        "Kind",
        "PID",
        "CPU",
        "Memory",
        "A frame",
        w = NAME - 3
    )
}

/// One row of the popup.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Unique among the rows.
    pub key: String,
    /// The group it heads or sits in; `None` for a remote agent.
    pub group: Option<String>,
    /// It heads its group and has rows under it: `enter` folds it, it shows `▾` or `▸`.
    pub folds: bool,
    /// Cells before the glyph (or the name).
    pub indent: usize,
    /// `▾` open, `▸` folded.
    pub glyph: Option<&'static str>,
    /// The name, padded to its column, then the other columns.
    pub text: String,
    /// The same row cell by cell, for the desktop's table: name, kind, pid, cpu, memory, a frame (blank when none).
    pub cols: [String; 6],
    /// Its numbers, for the desktop's sort and bars: none where the column is blank.
    pub pid: Option<u32>,
    pub cpu: Option<f64>,
    pub memory: Option<u64>,
}

/// The name fitted to what is left of its column after `prefix` cells: padded, or cut with `…`.
// shortcut: counts chars, not display width; wide (CJK) names misalign, measure width if that shows up.
fn fit(name: &str, prefix: usize) -> String {
    let w = NAME.saturating_sub(prefix);
    if name.chars().count() < w {
        format!("{name:<w$}")
    } else {
        let cut: String = name.chars().take(w.saturating_sub(2)).collect();
        format!("{cut}… ")
    }
}

/// A row's cells after its name, and the numbers behind them.
struct Cells {
    text: [String; 5],
    pid: Option<u32>,
    cpu: Option<f64>,
    memory: Option<u64>,
}

fn cols(
    kind: &str,
    pid: Option<u32>,
    cpu_: Option<f64>,
    mem: Option<u64>,
    frame_: Option<f64>,
) -> Cells {
    Cells {
        text: [
            kind.to_owned(),
            pid.map(|p| p.to_string()).unwrap_or_default(),
            cpu_.map(cpu).unwrap_or_default(),
            mem.map(memory).unwrap_or_default(),
            frame_.map(frame).unwrap_or_default(),
        ],
        pid,
        cpu: cpu_,
        memory: mem,
    }
}

fn cells([kind, pid, cpu_, mem, frame_]: &[String; 5]) -> String {
    format!("{kind:<KIND$}{pid:>PID$}{cpu_:>CPU$}{mem:>MEMORY$}{frame_:>FRAME$}")
        .trim_end()
        .to_owned()
}

/// The desktop's cells: the name, then `rest`.
fn named(name: &str, [a, b, c, d, e]: [String; 5]) -> [String; 6] {
    [name.to_owned(), a, b, c, d, e]
}

/// A group's head: indent 1 and its glyph when it has rows under it, else indent 3, the names aligned.
fn head(
    key: String,
    group: Option<String>,
    has_kids: bool,
    open: bool,
    name: &str,
    rest: Cells,
) -> Row {
    let (indent, glyph) = if has_kids {
        (1, Some(if open { "▾" } else { "▸" }))
    } else {
        (3, None)
    };
    Row {
        key,
        group,
        folds: has_kids,
        indent,
        glyph,
        text: format!("{}{}", fit(name, 3), cells(&rest.text)),
        cols: named(name, rest.text),
        pid: rest.pid,
        cpu: rest.cpu,
        memory: rest.memory,
    }
}

fn child(key: String, group: &str, name: &str, rest: Cells) -> Row {
    Row {
        key,
        group: Some(group.to_owned()),
        folds: false,
        indent: 5,
        glyph: None,
        text: format!("{}{}", fit(name, 5), cells(&rest.text)),
        cols: named(name, rest.text),
        pid: rest.pid,
        cpu: rest.cpu,
        memory: rest.memory,
    }
}

/// The popup's rows: the app with its views then its extensions' processes, each agent with its children, then
/// the remote agents. A group in `folded` shows its head only.
pub fn rows(p: &Processes, folded: &HashSet<String>) -> Vec<Row> {
    let mut out = Vec::new();
    let app_kids = !p.views.is_empty() || !p.extensions.is_empty();
    let open = !folded.contains(APP);
    let a = &p.app;
    out.push(head(
        APP.into(),
        Some(APP.into()),
        app_kids,
        open,
        "Orrery Desktop",
        cols(
            "app",
            Some(a.pid),
            Some(a.cpu),
            Some(a.memory),
            Some(a.frame),
        ),
    ));
    if open {
        for v in &p.views {
            out.push(child(
                format!("view:{}", v.key),
                APP,
                &v.title,
                cols("extension", None, None, None, Some(v.frame)),
            ));
        }
        for e in &p.extensions {
            out.push(child(
                format!("ext:{}:{}", e.name, e.pid),
                APP,
                &e.name,
                cols("extension", Some(e.pid), Some(e.cpu), Some(e.memory), None),
            ));
        }
    }
    for g in &p.agents {
        let group = format!("agent:{}", g.terminal);
        let open = !folded.contains(&group);
        out.push(head(
            group.clone(),
            Some(group.clone()),
            !g.children.is_empty(),
            open,
            &g.name,
            cols("agent", Some(g.pid), Some(g.cpu), Some(g.memory), None),
        ));
        if open {
            for c in &g.children {
                out.push(child(
                    format!("{group}:{}", c.pid),
                    &group,
                    &c.name,
                    cols("its child", Some(c.pid), Some(c.cpu), Some(c.memory), None),
                ));
            }
        }
    }
    for r in &p.remote {
        let on = format!("on {}", r.machine);
        let mut row = head(
            format!("remote:{}:{}", r.machine, r.name),
            None,
            false,
            true,
            &r.name,
            cols("agent", None, None, None, None),
        );
        row.text = format!("{}{:<KIND$}{on}", fit(&r.name, 3), "agent");
        row.cols[1] = format!("agent {on}");
        out.push(row);
    }
    out
}

/// A column of the desktop's table, which its header sorts by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Col {
    Name,
    Kind,
    Cpu,
    Memory,
    Pid,
}

impl Col {
    /// Every column, left to right.
    pub const ALL: [Col; 5] = [Col::Name, Col::Kind, Col::Cpu, Col::Memory, Col::Pid];

    /// Its name in a `sort:<name>` event.
    pub fn id(self) -> &'static str {
        match self {
            Col::Name => "name",
            Col::Kind => "kind",
            Col::Cpu => "cpu",
            Col::Memory => "memory",
            Col::Pid => "pid",
        }
    }

    /// Its header.
    pub fn title(self) -> &'static str {
        match self {
            Col::Name => "Process",
            Col::Kind => "Kind",
            Col::Cpu => "CPU",
            Col::Memory => "Memory",
            Col::Pid => "PID",
        }
    }

    pub fn parse(s: &str) -> Option<Col> {
        Col::ALL.into_iter().find(|c| c.id() == s)
    }

    /// Numbers start with the largest, words with A.
    pub fn desc_first(self) -> bool {
        matches!(self, Col::Cpu | Col::Memory)
    }
}

/// What the desktop's Kind column says: app, view, extension, session, child, or `session on <machine>`.
pub fn kind(r: &Row) -> String {
    let k = r.key.as_str();
    if k == APP {
        "app".into()
    } else if k.starts_with("view:") {
        "view".into()
    } else if k.starts_with("ext:") {
        "extension".into()
    } else if k.starts_with("remote:") {
        r.cols[1].replacen("agent", "session", 1)
    } else if r.group.as_deref() == Some(k) {
        "session".into()
    } else {
        "child".into()
    }
}

fn compare(a: &Row, b: &Row, by: Col, desc: bool) -> std::cmp::Ordering {
    use std::cmp::Ordering::{Greater, Less};
    let num = |x: Option<f64>, y: Option<f64>| match (x, y) {
        // A blank cell goes last, either way.
        (None, None) => std::cmp::Ordering::Equal,
        (None, _) => return Greater,
        (_, None) => return Less,
        (Some(x), Some(y)) => {
            let o = x.total_cmp(&y);
            if desc { o.reverse() } else { o }
        }
    };
    match by {
        Col::Cpu => num(a.cpu, b.cpu),
        Col::Memory => num(a.memory.map(|m| m as f64), b.memory.map(|m| m as f64)),
        Col::Pid => num(a.pid.map(f64::from), b.pid.map(f64::from)),
        Col::Name | Col::Kind => {
            let (x, y) = if by == Col::Name {
                (a.cols[0].to_lowercase(), b.cols[0].to_lowercase())
            } else {
                (kind(a), kind(b))
            };
            if desc { y.cmp(&x) } else { x.cmp(&y) }
        }
    }
}

/// The desktop's order: each group (a head and the rows under it) by its head's value, the rows in a group by
/// theirs, so a process stays under its parent. Ties keep [`rows`]' order; blank cells go last.
pub fn sorted(rows: Vec<Row>, by: Col, desc: bool) -> Vec<Row> {
    let mut groups: Vec<(Row, Vec<Row>)> = Vec::new();
    for r in rows {
        match groups.last_mut() {
            Some(g) if r.group.is_some() && r.group.as_deref() != Some(r.key.as_str()) => g.1.push(r),
            _ => groups.push((r, Vec::new())),
        }
    }
    groups.sort_by(|a, b| compare(&a.0, &b.0, by, desc));
    for g in &mut groups {
        g.1.sort_by(|a, b| compare(a, b, by, desc));
    }
    groups
        .into_iter()
        .flat_map(|(h, k)| std::iter::once(h).chain(k))
        .collect()
}

/// The refused or failed line: `Performance: <why>. <fix>`.
pub fn refused_line(why: &str, fix: &str) -> String {
    let why = why.trim().trim_end_matches('.');
    let fix = fix.trim();
    if fix.is_empty() {
        format!("Performance: {why}.")
    } else {
        format!("Performance: {why}. {fix}")
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use orrery_view::{AgentProcess, AppProcess, ChildProcess, ExtProcess, RemoteAgent, ViewCost};

    const MB: u64 = 1024 * 1024;

    /// The board's popup (design/ade-terminal, section "places").
    pub(crate) fn board() -> Processes {
        let agent = |terminal: &str, name: &str, pid, cpu, mb, children| AgentProcess {
            terminal: terminal.into(),
            name: name.into(),
            pid,
            cpu,
            memory: mb * MB,
            children,
        };
        Processes {
            app: AppProcess {
                pid: 24608,
                cpu: 1.3,
                memory: 210 * MB,
                frame: 6.0,
            },
            views: ["Files", "Changes", "Changes (Rust)"]
                .iter()
                .zip([0.5, 1.0, 1.6])
                .map(|(t, f)| ViewCost {
                    key: format!("x:{t}"),
                    ext: "x".into(),
                    title: (*t).into(),
                    frame: f,
                })
                .collect(),
            agents: vec![
                agent(
                    "t-01",
                    "claude · shop",
                    17564,
                    2.0,
                    346,
                    vec![ChildProcess {
                        name: "github (mcp)".into(),
                        pid: 18002,
                        cpu: 0.2,
                        memory: 61 * MB,
                    }],
                ),
                agent("t-02", "claude · api", 22084, 0.4, 518, vec![]),
                agent("t-03", "orrery · shop", 23110, 0.1, 74, vec![]),
            ],
            extensions: vec![ExtProcess {
                name: "lsp".into(),
                pid: 18344,
                cpu: 0.3,
                memory: 88 * MB,
            }],
            remote: vec![RemoteAgent {
                name: "codex · api".into(),
                machine: "devbox".into(),
            }],
        }
    }

    #[test]
    fn units() {
        assert_eq!(cpu(0.0), "0%");
        assert_eq!(cpu(0.04), "0%");
        assert_eq!(cpu(1.3), "1.3%");
        assert_eq!(cpu(12.0), "12.0%");
        assert_eq!(cpu_whole(4.3), "4%");
        assert_eq!(memory(362_807_296), "346 MB");
        assert_eq!(memory(0), "0 MB");
        assert_eq!(memory(1_288_490_189), "1.2 GB");
        assert_eq!(
            memory(1024 * MB - 1),
            "1.0 GB",
            "1023.99 MB rounds up into gigabytes"
        );
        assert_eq!(frame(6.0), "6.0 ms");
        assert_eq!(frame_whole(6.0), "6 ms");
        assert_eq!(count_text(1), "1 process");
        assert_eq!(count_text(6), "6 processes");
    }

    #[test]
    fn the_count_is_the_app_its_agents_their_children_and_the_extensions_not_remote() {
        let t = totals(&board());
        assert_eq!(t.count, 6);
        assert_eq!(cpu_whole(t.cpu), "4%");
        assert_eq!(t.memory, (210 + 346 + 61 + 518 + 74 + 88) * MB);
        assert_eq!(
            summary(&t),
            "Orrery uses 4% of the CPU and 1.3 GB of memory · 6 processes"
        );
    }

    #[test]
    fn rows_are_grouped_by_parent_in_the_boards_order() {
        let r = rows(&board(), &HashSet::new());
        let names: Vec<&str> = r
            .iter()
            .map(|r| r.text.split("  ").next().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "Orrery Desktop",
                "Files",
                "Changes",
                "Changes (Rust)",
                "lsp",
                "claude · shop",
                "github (mcp)",
                "claude · api",
                "orrery · shop",
                "codex · api"
            ]
        );
        let indents: Vec<usize> = r.iter().map(|r| r.indent).collect();
        assert_eq!(indents, [1, 5, 5, 5, 5, 1, 5, 3, 3, 3]);
        assert_eq!(r[0].glyph, Some("▾"));
        assert_eq!(r[7].glyph, None, "an agent with no children has no glyph");
        // Every column in its cells: 26 for the name (indent and glyph included), then 13, 7, 8, 10, 10.
        assert_eq!(
            r[0].text,
            format!(
                "{:<23}{:<13}{:>7}{:>8}{:>10}{:>10}",
                "Orrery Desktop", "app", "24608", "1.3%", "210 MB", "6.0 ms"
            )
        );
        assert_eq!(
            r[1].text,
            format!("{:<21}{:<13}{:>35}", "Files", "extension", "0.5 ms")
        );
        assert_eq!(
            r[4].text,
            format!(
                "{:<21}{:<13}{:>7}{:>8}{:>10}",
                "lsp", "extension", "18344", "0.3%", "88 MB"
            )
        );
        assert_eq!(
            r[6].text,
            format!(
                "{:<21}{:<13}{:>7}{:>8}{:>10}",
                "github (mcp)", "its child", "18002", "0.2%", "61 MB"
            )
        );
        assert_eq!(
            r[9].text,
            format!("{:<23}{:<13}on devbox", "codex · api", "agent")
        );
        assert_eq!(r[9].group, None);
        // The desktop's cells: the same values, unpadded.
        assert_eq!(r[0].cols, ["Orrery Desktop", "app", "24608", "1.3%", "210 MB", "6.0 ms"]);
        assert_eq!(r[1].cols, ["Files", "extension", "", "", "", "0.5 ms"]);
        assert_eq!(r[9].cols, ["codex · api", "agent on devbox", "", "", "", ""]);
        assert_eq!(
            header(),
            format!(
                "   {:<23}{:<13}{:>7}{:>8}{:>10}{:>10}",
                "Name", "Kind", "PID", "CPU", "Memory", "A frame"
            )
        );
    }

    #[test]
    fn a_folded_group_shows_its_head_only() {
        let folded: HashSet<String> = [APP.to_owned(), "agent:t-01".to_owned()].into();
        let r = rows(&board(), &folded);
        assert_eq!(r.len(), 5);
        assert_eq!(r[0].glyph, Some("▸"));
        assert_eq!(r[1].key, "agent:t-01");
        assert_eq!(r[1].glyph, Some("▸"));
    }

    #[test]
    fn a_long_name_is_cut_in_its_column() {
        let mut p = board();
        p.agents[1].name = "a".repeat(40);
        let r = rows(&p, &HashSet::new());
        let long = r.iter().find(|r| r.key == "agent:t-02").unwrap();
        assert!(
            long.text.starts_with(&format!("{}… agent", "a".repeat(21))),
            "{}",
            long.text
        );
    }

    #[test]
    fn only_the_app_when_nothing_else_runs() {
        let mut p = board();
        p.views.clear();
        p.extensions.clear();
        p.agents.clear();
        p.remote.clear();
        let r = rows(&p, &HashSet::new());
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].indent, r[0].glyph, r[0].folds), (3, None, false));
        assert_eq!(totals(&p).count, 1);
    }

    #[test]
    fn the_desktop_sorts_groups_by_their_head_and_rows_within_them() {
        let keys = |by, desc| -> Vec<String> {
            sorted(rows(&board(), &HashSet::new()), by, desc)
                .into_iter()
                .map(|r| r.key)
                .collect()
        };
        // CPU, largest first: claude · shop (2.0) with its child, the app (1.3) with lsp then its views (no CPU),
        // claude · api, orrery · shop, then the remote agent (no CPU) last.
        assert_eq!(
            keys(Col::Cpu, true),
            [
                "agent:t-01",
                "agent:t-01:18002",
                "app",
                "ext:lsp:18344",
                "view:x:Files",
                "view:x:Changes",
                "view:x:Changes (Rust)",
                "agent:t-02",
                "agent:t-03",
                "remote:devbox:codex · api"
            ]
        );
        let mem = keys(Col::Memory, true);
        assert_eq!(&mem[..2], ["agent:t-02", "agent:t-01"]);
        assert_eq!(mem.last().unwrap(), "remote:devbox:codex · api", "blank last, either way");
        assert_eq!(keys(Col::Memory, false).last().unwrap(), "remote:devbox:codex · api");
        assert_eq!(keys(Col::Name, false)[0], "agent:t-02", "claude · api");
        let r = rows(&board(), &HashSet::new());
        let kinds: Vec<String> = r.iter().map(kind).collect();
        assert_eq!(
            kinds,
            ["app", "view", "view", "view", "extension", "session", "child", "session", "session", "session on devbox"]
        );
        assert_eq!((r[0].pid, r[0].cpu, r[0].memory), (Some(24608), Some(1.3), Some(210 * MB)));
        assert_eq!((r[1].pid, r[1].cpu, r[1].memory), (None, None, None));
        assert_eq!(Col::parse("memory"), Some(Col::Memory));
        assert_eq!(Col::parse("nope"), None);
    }

    #[test]
    fn the_refused_line_says_why_and_the_fix_once() {
        assert_eq!(
            refused_line(
                "Reading processes is not declared.",
                "Add read = [\"processes\"]."
            ),
            "Performance: Reading processes is not declared. Add read = [\"processes\"]."
        );
        assert_eq!(refused_line("gone", ""), "Performance: gone.");
    }
}
