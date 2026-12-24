//! Performance (decision 0160 §10): what Orrery costs on this computer.
//!
//! - [`Line`], the `footer` view: ` ◔ Performance  cpu 4%  memory 1.2 GB  6 processes  a frame 6 ms` and
//!   `details ›` at the right end. A press on it, or `enter`, opens the popup.
//! - [`Popup`], the `popup` view: a summary, then every process grouped by parent. `↑` `↓` move, `enter` folds the
//!   selected group, `r` reads again.
//!
//! Both read `orrery_view::processes()` at start, then again on an event once 2 seconds have passed since the last
//! read. The line asks for a `tick` every 2 seconds (`orrery_view::every`), so it reads by itself; the popup is a
//! snapshot taken when it opens, read again on `r` or a key (see the README's Limits).
//! The crates in `views/line` and `views/processes` export them; this crate holds the logic and its tests.

pub mod model;

use model::{Col, Row, Totals, totals};
use orrery_view::{Event, Node, Outcome, Processes, Value, View, button, el, json, scroll, text, view};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// How often the views read again, at most.
pub const EVERY: Duration = Duration::from_secs(2);

/// The desktop's monospace stack, the kit's `ds.mono` (design/ds/orrery `--font-mono`): the table's numbers line up.
pub const MONO: &str = "\"JetBrains Mono\", \"Cascadia Mono\", Consolas, ui-monospace, monospace";

/// The popup's last line.
pub const HINT: &str = " ↑↓ move · enter folds a group · r refresh · esc close";

/// The last answer and when it was read.
#[derive(Default)]
struct Reading {
    load: Option<Outcome<Processes>>,
    at: Option<Instant>,
}

impl Reading {
    /// Read now when `force`, or when [`EVERY`] has passed since the last read. True when it read.
    fn read(&mut self, force: bool) -> bool {
        if !force && self.at.is_some_and(|t| t.elapsed() < EVERY) {
            return false;
        }
        self.load = Some(orrery_view::processes());
        self.at = Some(Instant::now());
        true
    }
}

fn muted(s: impl Into<String>) -> Node {
    el("Muted").text(s)
}

// ── The line ────────────────────────────────────────────────────────────────

/// The footer view.
#[derive(Default)]
pub struct Line {
    reading: Reading,
    /// The desktop client draws it: `line_desktop`.
    desktop: bool,
}

impl Line {
    fn open(&self) {
        match orrery_view::open_tab("processes", &json!({})) {
            Outcome::Ok(_) => {}
            Outcome::Refused { why, fix } => orrery_view::notify(&model::refused_line(&why, &fix)),
            Outcome::Error(e) => orrery_view::notify(&model::refused_line(&e, "")),
        }
    }
}

/// The line: labels muted, values in the ink, `details ›` in the accent at the right end; every part opens.
fn line_tree(load: Option<&Outcome<Processes>>) -> Node {
    let row = view().style(json!({ "flexDirection": "row" }));
    let p = match load {
        Some(Outcome::Ok(p)) => p,
        Some(Outcome::Refused { why, fix }) => {
            return row.child(
                text(format!(" {}", model::refused_line(why, fix))).prop("numberOfLines", 1),
            );
        }
        Some(Outcome::Error(e)) => {
            return row
                .child(text(format!(" {}", model::refused_line(e, ""))).prop("numberOfLines", 1));
        }
        None => return row.child(muted(" ◔ Performance   reading…")),
    };
    let Totals { cpu, memory, count } = totals(p);
    let open = |n: Node| n.on("press", "open");
    // One paragraph of one line: a narrow screen cuts it once, at its end (the frame time, then the count, then
    // the memory), where separate parts were each cut (` ◔  …1%  mem…`). It takes the gap: the whole row opens.
    let line = open(
        el("Text")
            .prop("numberOfLines", 1)
            .style(json!({ "flexShrink": 1, "flexGrow": 1 })),
    )
    .child(muted(" ◔ Performance  cpu "))
    .child(text(model::cpu_whole(cpu)))
    .child(muted("  memory "))
    .child(text(model::memory(memory)))
    .child(muted(format!("  {}  a frame ", model::count_text(count))))
    .child(text(model::frame_whole(p.app.frame)));
    row.child(line)
        .child(open(button("details ›").prop("kind", "ghost")))
}

/// The bottom strip's words, as its status items draw theirs (`statusbar.tsx`): the window's UI font, 12 pt, muted
/// (`--ink-3`), one line.
fn item(s: impl Into<String>, shrink: u32) -> Node {
    muted(s).style(json!({ "fontSize": 12, "numberOfLines": 1, "flexShrink": shrink, "minWidth": 0 }))
}

/// A control in the strip, as the status bar's `keys`: its word and a chevron, 21 high so the 21-point block never
/// clips it.
fn link(label: &str, handler: &str, tip: &str) -> Node {
    view()
        .prop("tooltip", tip)
        .style(json!({ "flexDirection": "row", "alignItems": "center", "gap": 3, "height": 21, "flexShrink": 0, "cursor": "pointer" }))
        .on("press", handler)
        .child(item(label, 0))
        .child(el("Icon").prop("name", "chevron-right").prop("size", 11).prop("tone", "d"))
}

/// The desktop's part of the bottom strip: `cpu 4%  memory 1.3 GB  6 processes  frame 6 ms  details ›` at the
/// block's right end, in the status items' type and gaps. Narrow, the frame goes first, then the count.
fn line_desktop(load: Option<&Outcome<Processes>>) -> Node {
    let strip = view().style(json!({
        "flexDirection": "row", "alignItems": "center", "justifyContent": "flex-end",
        "height": 21, "gap": 14, "paddingRight": 14, "overflow": "hidden",
    }));
    let failed = |s: String| {
        strip
            .clone()
            .child(el("Icon").prop("name", "x-circle").prop("size", 13).prop("tone", "er"))
            .child(item(s, 1))
            .child(link("Try again", "retry", "Read the processes again"))
    };
    let p = match load {
        Some(Outcome::Ok(p)) => p,
        Some(Outcome::Refused { why, fix }) => return failed(model::refused_line(why, fix)),
        Some(Outcome::Error(e)) => return failed(model::refused_line(e, "")),
        None => return strip.child(item("Performance · reading…", 1)),
    };
    let Totals { cpu, memory, count } = totals(p);
    let stats = view()
        .prop("tooltip", "What Orrery uses on this computer. Press for every process.")
        .style(json!({ "flexDirection": "row", "alignItems": "center", "gap": 14, "flexShrink": 1, "minWidth": 0, "overflow": "hidden", "cursor": "pointer" }))
        .on("press", "open")
        .child(
            view()
                .style(json!({ "flexDirection": "row", "alignItems": "center", "gap": 6, "flexShrink": 0 }))
                .child(el("Icon").prop("name", "cpu").prop("size", 13).prop("tone", "d"))
                .child(item(format!("cpu {}", model::cpu_whole(cpu)), 0)),
        )
        .child(item(format!("memory {}", model::memory(memory)), 1))
        .child(item(model::count_text(count), 50))
        .child(item(format!("frame {}", model::frame_whole(p.app.frame)), 100));
    strip
        .child(stats)
        .child(link("details", "open", "Every process Orrery runs"))
}

impl View for Line {
    fn init(&mut self, _props: orrery_view::Value) {
        self.desktop = orrery_view::desktop();
        orrery_view::bind_key("enter");
        // The line is a meter: it reads again by itself, on the `tick` it asks for.
        orrery_view::every(2);
        self.reading.read(true);
    }

    fn render(&self) -> Node {
        if self.desktop {
            return line_desktop(self.reading.load.as_ref());
        }
        line_tree(self.reading.load.as_ref())
    }

    fn handle(&mut self, e: Event) {
        match e.handler.as_str() {
            "open" | "key:enter" => self.open(),
            "retry" => {
                self.reading.read(true);
            }
            _ => {}
        }
        self.reading.read(false);
    }
}

// ── The popup ───────────────────────────────────────────────────────────────

/// The popup view.
pub struct Popup {
    reading: Reading,
    folded: HashSet<String>,
    selected: usize,
    /// The desktop client draws it: the dialog's tiles and table.
    desktop: bool,
    /// The desktop's sort: CPU, largest first, until a header is pressed.
    sort: (Col, bool),
    /// Each session's folder, by its terminal: from the app's state, read with the processes.
    folders: HashMap<String, String>,
}

impl Default for Popup {
    fn default() -> Self {
        Self {
            reading: Reading::default(),
            folded: HashSet::new(),
            selected: 0,
            desktop: false,
            sort: (Col::Cpu, true),
            folders: HashMap::new(),
        }
    }
}

impl Popup {
    fn rows(&self) -> Vec<Row> {
        match &self.reading.load {
            Some(Outcome::Ok(p)) if self.desktop => model::sorted(model::rows(p, &self.folded), self.sort.0, self.sort.1),
            Some(Outcome::Ok(p)) => model::rows(p, &self.folded),
            _ => Vec::new(),
        }
    }

    /// Reads now when `force` (or 2 seconds after the last read), with the sessions' folders.
    fn read(&mut self, force: bool) {
        if self.reading.read(force) && self.desktop {
            self.folders = orrery_view::state().agents.into_iter().map(|a| (a.id, a.cwd)).collect();
        }
    }

    /// A header pressed: sorts by it; again, the other way.
    fn sort_by(&mut self, col: Col) {
        self.sort = if self.sort.0 == col { (col, !self.sort.1) } else { (col, col.desc_first()) };
    }

    fn clamp(&mut self) {
        self.selected = self.selected.min(self.rows().len().saturating_sub(1));
    }

    /// Fold or unfold the group of row `at` (its own when it heads one, else its parent's); the selection moves
    /// to the group's head.
    fn fold(&mut self, at: usize) {
        let Some(group) = self.rows().get(at).and_then(|r| r.group.clone()) else {
            return;
        };
        if !self.rows().iter().any(|r| r.folds && r.key == group) {
            return; // a group with nothing under it
        }
        if !self.folded.remove(&group) {
            self.folded.insert(group.clone());
        }
        self.selected = self.rows().iter().position(|r| r.key == group).unwrap_or(0);
    }

    /// A press on row `key`: a group's head folds; any other row is selected.
    fn pick(&mut self, key: &str) {
        if let Some(at) = self.rows().iter().position(|r| r.key == key) {
            if self.rows()[at].folds {
                self.fold(at);
            } else {
                self.selected = at;
            }
        }
    }

    /// The desktop's dialog (under the shell's title row and close): the totals as tiles with Refresh, then the
    /// processes as a table with a fixed header, then the keys.
    fn dialog(&self) -> Node {
        let col = view().style(json!({ "flex": 1, "flexDirection": "column", "minHeight": 0 }));
        let body = match &self.reading.load {
            None => pad(el("Loading").prop("text", "Reading Orrery's processes…").prop("rows", 4)),
            Some(Outcome::Refused { why, fix }) => failure(&model::refused_line(why, fix)),
            Some(Outcome::Error(e)) => failure(&model::refused_line(e, "")),
            Some(Outcome::Ok(p)) => {
                return col
                    .child(tiles(&totals(p), p, &self.age()))
                    .child(rule())
                    .child(self.table(p))
                    .child(rule())
                    .child(hint());
            }
        };
        col.child(body).child(view().style(json!({ "flexGrow": 1 }))).child(rule()).child(hint())
    }

    /// How long ago the snapshot was read.
    fn age(&self) -> String {
        match self.reading.at.map(|t| t.elapsed().as_secs()) {
            Some(s) if s >= 60 => format!("Read {} min ago", s / 60),
            Some(s) if s >= 2 => format!("Read {s} s ago"),
            _ => "Read just now".into(),
        }
    }

    fn table(&self, p: &Processes) -> Node {
        let rows = self.rows();
        let most = |f: fn(&Row) -> Option<f64>| rows.iter().filter_map(f).fold(0.0, f64::max);
        let (cpu_max, mem_max) = (most(|r| r.cpu), most(|r| r.memory.map(|m| m as f64)));
        // The heaviest: the row with the most CPU, once there is any (the first read measures none) and something
        // to compare it with.
        let heaviest = rows
            .iter()
            .filter(|r| r.cpu.is_some_and(|c| c > 0.0 && c >= cpu_max))
            .map(|r| r.key.clone())
            .next()
            .filter(|_| rows.iter().filter(|r| r.cpu.is_some()).count() > 1);
        let selected = rows.get(self.selected).map(|r| r.key.clone());
        let head = view()
            .style(json!({ "flexDirection": "row", "alignItems": "center", "height": 30, "paddingHorizontal": 14, "gap": 12, "flexShrink": 0 }))
            .children(Col::ALL.into_iter().map(|c| {
                let on = self.sort.0 == c;
                let title = format!("{}{}", c.title(), if !on { "" } else if self.sort.1 { " ▾" } else { " ▴" });
                let words = if on { text(title) } else { muted(title) };
                cell(c, json!({ "cursor": "pointer" }))
                    .key(c.id())
                    .on("press", &format!("sort:{}", c.id()))
                    .child(words.style(json!({ "fontSize": 12, "fontWeight": "500", "numberOfLines": 1 })))
            }));
        let mut list: Vec<Node> = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            if i > 0 {
                list.push(rule());
            }
            let folder = r.key.strip_prefix("agent:").and_then(|t| self.folders.get(t)).map(|d| short_dir(d));
            list.push(table_row(r, folder, heaviest.as_ref() == Some(&r.key), selected.as_ref() == Some(&r.key), cpu_max, mem_max));
        }
        let only_app = p.views.is_empty() && p.extensions.is_empty() && p.agents.is_empty() && p.remote.is_empty();
        if only_app {
            list.push(rule());
            list.push(
                el("Empty")
                    .prop("text", "Only Orrery runs")
                    .prop("icon", "cpu")
                    .prop("body", "The sessions you start, their programs and the extensions' processes show here."),
            );
        }
        view()
            .style(json!({ "flex": 1, "flexDirection": "column", "minHeight": 0 }))
            .child(head)
            .child(rule())
            .child(scroll().style(json!({ "flexGrow": 1, "flexBasis": 0, "minHeight": 0 })).children(list))
    }

    fn body(&self) -> Node {
        let p = match &self.reading.load {
            None => return text(" Reading Orrery's processes…"),
            Some(Outcome::Refused { why, fix }) => {
                return view()
                    .child(text(format!(" {why}")))
                    .child(text(format!(" {fix}")));
            }
            Some(Outcome::Error(e)) => return text(format!(" {e}")),
            Some(Outcome::Ok(p)) => p,
        };
        view()
            .style(json!({ "flex": 1, "flexDirection": "column" }))
            .child(text(format!(" {}", model::summary(&totals(p)))))
            .child(text(""))
            .child(muted(model::header()).prop("numberOfLines", 1))
            .child(
                scroll().style(json!({ "flexGrow": 1 })).children(
                    self.rows()
                        .iter()
                        .enumerate()
                        .map(|(i, r)| row(r, i == self.selected)),
                ),
            )
    }
}

/// One process, as a `Row`: a press reports `pick:<key>`.
fn row(r: &Row, selected: bool) -> Node {
    let n = el("Row").key(r.key.clone()).prop("indent", r.indent);
    let n = match r.glyph {
        Some(g) => n.prop("glyph", g),
        None => n,
    };
    n.prop("text", r.text.clone())
        .prop("selected", selected)
        .on("press", &format!("pick:{}", r.key))
}

/// Each column's box: the process takes what is left; numbers end on the right. `extra` goes into its style.
fn cell(c: Col, extra: Value) -> Node {
    let (w, end) = match c {
        Col::Name => (None, false),
        Col::Kind => (Some(110), false),
        Col::Cpu => (Some(116), true),
        Col::Memory => (Some(128), true),
        Col::Pid => (Some(56), true),
    };
    let mut st = json!({ "flexDirection": "row", "alignItems": "center", "gap": 8, "justifyContent": if end { "flex-end" } else { "flex-start" } });
    match w {
        Some(w) => {
            st["width"] = json!(w);
            st["flexShrink"] = json!(0);
        }
        None => {
            st["flexGrow"] = json!(1);
            st["flexBasis"] = json!(0);
            st["minWidth"] = json!(0);
        }
    }
    for (k, v) in extra.as_object().into_iter().flatten() {
        st[k] = v.clone();
    }
    view().style(st)
}

/// A hairline (`--hair`), the table's rows apart.
fn rule() -> Node {
    el("Divider")
}

fn pad(n: Node) -> Node {
    view().style(json!({ "paddingHorizontal": 14, "paddingVertical": 12 })).child(n)
}

/// A failed read: the kit's banner with why and the fix, and Try again.
fn failure(line: &str) -> Node {
    view()
        .style(json!({ "padding": 14, "gap": 12, "alignItems": "flex-start" }))
        .child(el("Notice").prop("kind", "er").text(line))
        .child(button("Try again").prop("icon", "refresh").prop("size", "sm").on("press", "retry"))
}

fn hint() -> Node {
    muted(HINT.trim_start()).style(json!({ "fontSize": 12, "numberOfLines": 1, "paddingVertical": 7, "paddingHorizontal": 14, "flexShrink": 0 }))
}

/// The last part of a folder: `shop` for `C:/p/shop`.
fn short_dir(d: &str) -> String {
    d.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(d).to_owned()
}

/// A meter `frac` full, 48 by 3 points: the kit's rules in `tone` over `--panel-3`, so it follows the theme.
fn meter(frac: f64, tone: &str) -> Node {
    const W: f64 = 48.0;
    let on = (frac.clamp(0.0, 1.0) * W).round();
    // A rule's width is in cells of 8 points.
    let line = || {
        let mut l = view().style(json!({ "flexDirection": "row", "height": 1 }));
        if on > 0.0 {
            l = l.child(el("Divider").prop("width", on / 8.0).prop("tone", tone));
        }
        if on < W {
            l = l.child(el("Divider").prop("width", (W - on) / 8.0).prop("tone", "chip"));
        }
        l
    };
    view()
        .style(json!({ "flexDirection": "column", "width": W, "flexShrink": 0 }))
        .children([line(), line(), line()])
}

/// A number in the table: monospace, right-aligned.
fn figure(s: impl Into<String>) -> Node {
    text(s).style(json!({ "fontFamily": MONO, "fontSize": 12, "numberOfLines": 1, "textAlign": "right", "minWidth": 52 }))
}

/// The totals as four tiles, then the snapshot's age and Refresh at the right.
fn tiles(t: &Totals, p: &Processes, age: &str) -> Node {
    let tile = |label: &str, value: String, sub: String| {
        view()
            .style(json!({ "flexDirection": "column", "gap": 2, "minWidth": 0, "flexShrink": 1 }))
            .child(muted(label).style(json!({ "fontSize": 11, "fontWeight": "500", "letterSpacing": 0.6 })))
            .child(text(value).style(json!({ "fontSize": 20, "fontWeight": "600", "numberOfLines": 1 })))
            .child(el("Dim").text(sub).style(json!({ "fontSize": 12, "numberOfLines": 1 })))
    };
    let elsewhere = if p.remote.is_empty() { "on this computer".to_owned() } else { format!("+ {} on other machines", p.remote.len()) };
    view()
        .style(json!({ "flexDirection": "row", "alignItems": "center", "gap": 32, "paddingHorizontal": 14, "paddingVertical": 12, "flexShrink": 0 }))
        .child(tile("CPU", model::cpu_whole(t.cpu), "of one core".into()))
        .child(tile("MEMORY", model::memory(t.memory), "all of it".into()))
        .child(tile("PROCESSES", t.count.to_string(), elsewhere))
        .child(tile("FRAME", model::frame_whole(p.app.frame), "the last draw".into()))
        .child(view().style(json!({ "flexGrow": 1 })))
        .child(
            view()
                .style(json!({ "flexDirection": "column", "alignItems": "flex-end", "gap": 6, "flexShrink": 0 }))
                .child(button("Refresh").prop("icon", "refresh").prop("size", "sm").on("press", "refresh"))
                .child(el("Dim").text(age).style(json!({ "fontSize": 12 }))),
        )
}

/// One process in the desktop's table: a press on a group's head folds it, on another row selects it.
fn table_row(r: &Row, folder: Option<String>, heaviest: bool, selected: bool, cpu_max: f64, mem_max: f64) -> Node {
    let child = r.group.is_some() && r.group.as_deref() != Some(r.key.as_str());
    let mut name = view().style(json!({ "flexDirection": "row", "alignItems": "center", "gap": 6, "minWidth": 0, "paddingLeft": if child { 20 } else { 0 } }));
    name = name.child(if r.folds {
        el("Icon").prop("name", if r.glyph == Some("▸") { "chevron-right" } else { "chevron-down" }).prop("size", 12).prop("tone", "d")
    } else {
        view().style(json!({ "width": 12, "flexShrink": 0 }))
    });
    name = name.child(text(r.cols[0].clone()).style(json!({ "fontSize": 13, "numberOfLines": 1, "flexShrink": 1, "minWidth": 0, "fontWeight": if selected { "600" } else { "400" } })));
    if let Some(f) = folder {
        name = name.child(el("Dim").text(f).style(json!({ "fontSize": 12, "numberOfLines": 1, "flexShrink": 1000, "minWidth": 0 })));
    }
    if heaviest {
        name = name.child(el("Badge").prop("text", "most CPU").prop("tint", "at"));
    }
    let frac = |v: Option<f64>, max: f64| v.map(|v| if max > 0.0 { v / max } else { 0.0 });
    let cpu = match (r.cpu, r.cols[5].as_str()) {
        (Some(_), _) => cell(Col::Cpu, json!({}))
            .child(meter(frac(r.cpu, cpu_max).unwrap_or(0.0), "ac"))
            .child(figure(r.cols[3].clone())),
        // A view has no CPU of its own: its frame's time.
        (None, f) if !f.is_empty() => cell(Col::Cpu, json!({})).child(el("Dim").text(format!("frame {f}")).style(json!({ "fontSize": 12, "numberOfLines": 1 }))),
        _ => cell(Col::Cpu, json!({})),
    };
    let mem = match r.memory {
        Some(_) => cell(Col::Memory, json!({}))
            .child(meter(frac(r.memory.map(|m| m as f64), mem_max).unwrap_or(0.0), "ch"))
            .child(figure(r.cols[4].clone())),
        None => cell(Col::Memory, json!({})),
    };
    view()
        .key(r.key.clone())
        .style(json!({ "flexDirection": "row", "alignItems": "center", "height": 30, "paddingHorizontal": 14, "gap": 12, "flexShrink": 0, "cursor": "pointer" }))
        .on("press", &format!("pick:{}", r.key))
        .child(cell(Col::Name, json!({})).child(name))
        .child(cell(Col::Kind, json!({})).child(muted(model::kind(r)).style(json!({ "fontSize": 12, "numberOfLines": 1 }))))
        .child(cpu)
        .child(mem)
        .child(cell(Col::Pid, json!({})).child(el("Dim").text(r.cols[2].clone()).style(json!({ "fontFamily": MONO, "fontSize": 12 }))))
}

impl View for Popup {
    fn init(&mut self, _props: orrery_view::Value) {
        self.desktop = orrery_view::desktop();
        for k in ["up", "down", "enter", "r"] {
            orrery_view::bind_key(k);
        }
        // No tick: the view runs while it is not shown, and a tick a second drew the whole table again each time
        // (most of a core in a debug build, measured). "Read 5 s ago" is as old as the last press, key or Refresh.
        self.read(true);
    }

    fn render(&self) -> Node {
        if self.desktop {
            return self.dialog();
        }
        view()
            .style(json!({ "flex": 1, "flexDirection": "column" }))
            .child(self.body())
            .child(muted(HINT))
    }

    fn handle(&mut self, e: Event) {
        match e.handler.as_str() {
            "key:r" | "refresh" | "retry" => self.read(true),
            "key:up" => self.selected = self.selected.saturating_sub(1),
            "key:down" => self.selected += 1,
            "key:enter" => self.fold(self.selected),
            h if h.starts_with("pick:") => self.pick(&h["pick:".len()..]),
            h if h.starts_with("sort:") => {
                if let Some(c) = Col::parse(&h["sort:".len()..]) {
                    self.sort_by(c);
                }
            }
            _ => {}
        }
        self.read(false);
        self.clamp();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_view::flatten;

    fn loaded(o: Outcome<Processes>) -> Reading {
        Reading {
            load: Some(o),
            // Just read: an event in the tests does not read again (natively a read answers an error).
            at: Some(Instant::now()),
        }
    }

    fn texts(n: &Node) -> Vec<(String, String)> {
        flatten(n)
            .into_iter()
            .map(|e| (e.kind, e.text.unwrap_or_default()))
            .collect()
    }

    #[test]
    fn the_line_shows_labels_values_and_details() {
        let t = texts(&line_tree(Some(&Outcome::Ok(model::tests::board()))));
        let s: Vec<(&str, &str)> = t.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(
            s,
            [
                ("View", ""),
                ("Text", ""),
                ("Muted", " ◔ Performance  cpu "),
                ("Text", "4%"),
                ("Muted", "  memory "),
                ("Text", "1.3 GB"),
                ("Muted", "  6 processes  a frame "),
                ("Text", "6 ms"),
                ("Button", "details ›"),
            ]
        );
        let a = flatten(&line_tree(Some(&Outcome::Ok(model::tests::board()))));
        // The paragraph and the button open; the paragraph is one line, cut at its end on a narrow screen.
        for at in [1, 8] {
            assert_eq!(a[at].on, [("press".to_owned(), "open".to_owned())]);
        }
        assert_eq!(
            a[1].props,
            r#"{"numberOfLines":1,"style":{"flexShrink":1,"flexGrow":1}}"#
        );
        assert_eq!(a[8].props, r#"{"kind":"ghost"}"#);
    }

    #[test]
    fn the_line_says_why_when_refused_or_failed() {
        let refused = Outcome::Refused {
            why: "This extension does not declare reading processes.".into(),
            fix: "Add read = [\"processes\"] under [requires].".into(),
        };
        let a = flatten(&line_tree(Some(&refused)));
        assert_eq!(a.len(), 2);
        assert_eq!(
            a[1].text.as_deref(),
            Some(
                " Performance: This extension does not declare reading processes. Add read = [\"processes\"] under [requires]."
            )
        );
        let a = flatten(&line_tree(Some(&Outcome::Error(
            "The node is not connected".into(),
        ))));
        assert_eq!(
            a[1].text.as_deref(),
            Some(" Performance: The node is not connected.")
        );
    }

    fn popup() -> Popup {
        Popup {
            reading: loaded(Outcome::Ok(model::tests::board())),
            ..Popup::default()
        }
    }

    #[test]
    fn the_popup_draws_the_summary_header_rows_and_hint() {
        let p = popup();
        let a = flatten(&p.render());
        let kinds: Vec<&str> = a.iter().map(|e| e.kind.as_str()).collect();
        let mut want = vec!["View", "View", "Text", "Text", "Muted", "Scroll"];
        want.extend(["Row"; 10]);
        want.push("Muted");
        assert_eq!(kinds, want);
        assert_eq!(
            a[2].text.as_deref(),
            Some(" Orrery uses 4% of the CPU and 1.3 GB of memory · 6 processes")
        );
        assert_eq!(a[4].text.as_deref(), Some(model::header().as_str()));
        assert_eq!(
            a[6].props,
            format!(
                r#"{{"indent":1,"glyph":"▾","text":"{}","selected":true}}"#,
                model::rows(&model::tests::board(), &HashSet::new())[0].text
            )
        );
        assert_eq!(a[6].on, [("press".to_owned(), "pick:app".to_owned())]);
        assert_eq!(a[16].text.as_deref(), Some(HINT));
    }

    #[test]
    fn keys_move_and_enter_folds_the_selected_group() {
        let mut p = popup();
        p.handle(Event::new("key:up", "null"));
        assert_eq!(p.selected, 0);
        for _ in 0..20 {
            p.handle(Event::new("key:down", "null"));
        }
        assert_eq!(p.selected, 9, "stops on the last row");
        // On a child, enter folds its parent and selects the parent.
        p.selected = 6; // github (mcp), under claude · shop
        p.handle(Event::new("key:enter", "null"));
        assert!(p.folded.contains("agent:t-01"));
        assert_eq!(p.rows()[p.selected].key, "agent:t-01");
        p.handle(Event::new("key:enter", "null"));
        assert!(p.folded.is_empty(), "enter again unfolds");
        // The app's group.
        p.selected = 0;
        p.handle(Event::new("key:enter", "null"));
        assert_eq!(p.rows().len(), 6);
        // A row with nothing under it, and a remote agent: nothing to fold.
        p.selected = 3; // claude · api
        p.handle(Event::new("key:enter", "null"));
        p.selected = 5; // codex · api
        p.handle(Event::new("key:enter", "null"));
        assert_eq!(p.folded.len(), 1);
    }

    #[test]
    fn a_press_selects_a_row_and_folds_a_head() {
        let mut p = popup();
        p.handle(Event::new("pick:agent:t-02", "null"));
        assert_eq!(p.selected, 7);
        p.handle(Event::new("pick:app", "null"));
        assert!(p.folded.contains(model::APP));
        assert_eq!(p.selected, 0);
    }

    #[test]
    fn the_popup_says_why_when_refused() {
        let p = Popup {
            reading: loaded(Outcome::Refused {
                why: "Not declared.".into(),
                fix: "Add it.".into(),
            }),
            ..Popup::default()
        };
        let t = texts(&p.render());
        assert_eq!(t[2].1, " Not declared.");
        assert_eq!(t[3].1, " Add it.");
        assert_eq!(t.last().unwrap().1, HINT);
    }

    fn texts_of(n: &Node) -> Vec<String> {
        flatten(n).into_iter().filter_map(|e| e.text).collect()
    }

    #[test]
    fn on_the_desktop_the_line_is_the_status_items_type_at_the_right_end() {
        let a = flatten(&line_desktop(Some(&Outcome::Ok(model::tests::board()))));
        assert_eq!(texts_of(&line_desktop(Some(&Outcome::Ok(model::tests::board())))), ["cpu 4%", "memory 1.3 GB", "6 processes", "frame 6 ms", "details"]);
        let root = orrery_view::__json(&a[0].props);
        assert_eq!(root["style"]["justifyContent"], "flex-end", "at the block's right end");
        assert_eq!((root["style"]["height"].as_u64(), root["style"]["gap"].as_u64()), (Some(21), Some(14)), "the strip's line and the status items' gap");
        // The status items' type: muted, 12 points, one line; nothing monospace, nothing taller than the block.
        for e in a.iter().filter(|e| e.text.is_some()) {
            assert_eq!(e.kind, "Muted", "{e:?}");
            let p = orrery_view::__json(&e.props);
            assert_eq!((p["style"]["fontSize"].as_u64(), p["style"]["numberOfLines"].as_u64()), (Some(12), Some(1)), "{e:?}");
            assert!(p["style"].get("fontFamily").is_none(), "the window's UI font: {e:?}");
        }
        assert!(a.iter().all(|e| orrery_view::__json(&e.props)["style"]["height"].as_u64().unwrap_or(0) <= 21));
        assert!(!a.iter().any(|e| e.kind == "Button"), "no 22-point button in a 21-point block");
        // The figures and details each open; details is the last thing, after the figures.
        let opens: Vec<usize> = (0..a.len()).filter(|&i| a[i].on == [("press".to_owned(), "open".to_owned())]).collect();
        assert_eq!(opens.len(), 2);
        assert_eq!(a[*opens.last().unwrap() + 1].text.as_deref(), Some("details"));
        // Narrow, the frame is cut first, then the count; the cpu never.
        let shrink = |t: &str| orrery_view::__json(&a.iter().find(|e| e.text.as_deref() == Some(t)).unwrap().props)["style"]["flexShrink"].as_u64();
        assert!(shrink("frame 6 ms") > shrink("6 processes") && shrink("6 processes") > shrink("memory 1.3 GB"));
        assert_eq!(shrink("cpu 4%"), Some(0));
        let one = Outcome::Ok(Processes { agents: vec![], extensions: vec![], ..model::tests::board() });
        assert!(texts_of(&line_desktop(Some(&one))).contains(&"1 process".to_owned()));
        assert_eq!(texts_of(&line_desktop(None)), ["Performance · reading…"]);
    }

    #[test]
    fn on_the_desktop_a_failed_read_is_the_kits_failure_line_with_retry() {
        let e = Outcome::Error("no answer in 30 s".into());
        let a = flatten(&line_desktop(Some(&e)));
        let kinds: Vec<&str> = a.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["View", "Icon", "Muted", "View", "Muted", "Icon"]);
        assert_eq!(a[1].props, r#"{"name":"x-circle","size":13,"tone":"er"}"#);
        assert_eq!(a[2].text.as_deref(), Some("Performance: no answer in 30 s."));
        assert_eq!(a[4].text.as_deref(), Some("Try again"));
        assert_eq!(a[3].on, [("press".to_owned(), "retry".to_owned())]);
        let r = Outcome::Refused { why: "Not declared.".into(), fix: "Add it.".into() };
        assert_eq!(flatten(&line_desktop(Some(&r)))[2].text.as_deref(), Some("Performance: Not declared. Add it."));
        // Try again reads at once, not two seconds later.
        let mut l = Line { reading: loaded(e), desktop: true };
        let before = l.reading.at;
        l.handle(Event::new("retry", "null"));
        assert_ne!(l.reading.at, before);
    }

    fn dialog() -> Popup {
        Popup { desktop: true, ..popup() }
    }

    /// The table's rows, by key, in the order drawn.
    fn row_keys(p: &Popup) -> Vec<String> {
        flatten(&p.render())
            .into_iter()
            .filter(|e| e.on.first().is_some_and(|(_, h)| h.starts_with("pick:")))
            .filter_map(|e| e.key)
            .collect()
    }

    #[test]
    fn the_dialog_has_tiles_a_sorted_table_and_the_keys() {
        let mut p = dialog();
        p.folders.insert("t-01".into(), "C:/p/shop".into());
        let a = flatten(&p.render());
        let t = texts_of(&p.render());
        // The tiles, then Refresh and the snapshot's age.
        let at = |s: &str| t.iter().position(|x| x == s).unwrap_or_else(|| panic!("no {s:?} in {t:?}"));
        assert!(at("CPU") < at("4%") && at("MEMORY") < at("1.3 GB") && at("PROCESSES") < at("6") && at("FRAME") < at("6 ms"));
        assert!(at("FRAME") < at("Refresh") && at("Refresh") < at("Read just now"));
        // The header, sorted by CPU, largest first; then the rows.
        assert_eq!(t[at("Process")..at("Process") + 5], ["Process", "Kind", "CPU ▾", "Memory", "PID"]);
        let heads: Vec<&str> = a.iter().filter(|e| e.on.first().is_some_and(|(_, h)| h.starts_with("sort:"))).map(|e| e.on[0].1.as_str()).collect();
        assert_eq!(heads, ["sort:name", "sort:kind", "sort:cpu", "sort:memory", "sort:pid"]);
        assert_eq!(row_keys(&p)[..3], ["agent:t-01", "agent:t-01:18002", "app"]);
        // The heaviest row is marked, once; a session says its folder; numbers are monospace with a bar.
        let badges: Vec<_> = a.iter().filter(|e| e.kind == "Badge").collect();
        assert_eq!(badges.len(), 1);
        assert!(badges[0].props.contains("most CPU") && badges[0].props.contains(r#""tint":"at""#));
        assert!(t.contains(&"shop".to_owned()), "claude · shop's folder");
        let fig = a.iter().find(|e| e.text.as_deref() == Some("2.0%")).expect("claude · shop's CPU");
        assert!(fig.props.contains("JetBrains Mono") && fig.props.contains(r#""textAlign":"right""#));
        assert!(a.iter().any(|e| e.kind == "Divider" && e.props.contains(r#""tone":"ac""#)), "a CPU bar");
        assert!(a.iter().any(|e| e.kind == "Divider" && e.props.contains(r#""tone":"ch""#)), "a memory bar");
        assert!(t.contains(&"session".to_owned()) && t.contains(&"view".to_owned()) && t.contains(&"session on devbox".to_owned()));
        assert!(t.contains(&"frame 0.5 ms".to_owned()), "a view's frame in the CPU column");
        assert_eq!(t.last().map(String::as_str), Some(HINT.trim_start()));
        // The header is outside the scroll: it stays.
        let scroll = a.iter().position(|e| e.kind == "Scroll").unwrap();
        assert!(at("Process") < t.iter().position(|x| x == "Orrery Desktop").unwrap());
        assert!(a.iter().position(|e| e.on.first().is_some_and(|(_, h)| h == "sort:pid")).unwrap() < scroll);
    }

    #[test]
    fn a_header_sorts_and_again_reverses() {
        let mut p = dialog();
        p.handle(Event::new("sort:memory", "null"));
        assert_eq!(p.sort, (Col::Memory, true));
        assert_eq!(row_keys(&p)[..2], ["agent:t-02", "agent:t-01"]);
        assert!(texts_of(&p.render()).contains(&"Memory ▾".to_owned()));
        p.handle(Event::new("sort:memory", "null"));
        assert_eq!(p.sort, (Col::Memory, false));
        assert!(texts_of(&p.render()).contains(&"Memory ▴".to_owned()));
        p.handle(Event::new("sort:name", "null"));
        assert_eq!(p.sort, (Col::Name, false), "words start at A");
        assert_eq!(row_keys(&p)[0], "agent:t-02");
        // A press on a head still folds it; the keys still move.
        p.handle(Event::new("pick:app", "null"));
        assert!(p.folded.contains(model::APP));
        assert!(!row_keys(&p).iter().any(|k| k.starts_with("view:")));
    }

    #[test]
    fn the_dialog_draws_loading_failure_and_empty() {
        let loading = Popup { desktop: true, ..Popup::default() };
        let a = flatten(&loading.render());
        assert!(a.iter().any(|e| e.kind == "Loading" && e.props.contains("Reading Orrery's processes")));
        let failed = Popup { desktop: true, reading: loaded(Outcome::Refused { why: "Not declared.".into(), fix: "Add it.".into() }), ..Popup::default() };
        let a = flatten(&failed.render());
        let notice = a.iter().find(|e| e.kind == "Notice").expect("the kit's failure banner");
        assert_eq!(notice.text.as_deref(), Some("Performance: Not declared. Add it."));
        let retry = a.iter().find(|e| e.text.as_deref() == Some("Try again")).unwrap();
        assert_eq!(retry.on, [("press".to_owned(), "retry".to_owned())]);
        let mut lone = model::tests::board();
        lone.views.clear();
        lone.extensions.clear();
        lone.agents.clear();
        lone.remote.clear();
        let only = Popup { desktop: true, reading: loaded(Outcome::Ok(lone)), ..Popup::default() };
        let a = flatten(&only.render());
        assert!(a.iter().any(|e| e.kind == "Empty" && e.props.contains("Only Orrery runs")));
        assert!(!a.iter().any(|e| e.kind == "Badge"), "one process: nothing to mark it against");
    }

    #[test]
    fn the_age_shows_and_refresh_reads() {
        let mut p = dialog();
        p.reading.at = Instant::now().checked_sub(Duration::from_secs(5));
        assert!(texts_of(&p.render()).contains(&"Read 5 s ago".to_owned()));
        let old = p.reading.at;
        p.handle(Event::new("refresh", "null"));
        assert_ne!(p.reading.at, old);
        // The terminal's popup keeps its own order and has no sort.
        assert!(!Popup::default().desktop);
        assert_eq!(Popup::default().sort, (Col::Cpu, true));
    }

    #[test]
    fn a_read_waits_two_seconds_unless_forced() {
        let mut r = loaded(Outcome::Error("old".into()));
        assert!(!r.read(false), "read just now: no second read");
        assert!(r.read(true), "r reads at once");
        r.at = Instant::now().checked_sub(EVERY);
        assert!(r.read(false), "2 seconds later an event reads again");
    }
}
