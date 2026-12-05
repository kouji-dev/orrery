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

use model::{Row, Totals, totals};
use orrery_view::{Event, Node, Outcome, Processes, View, button, el, json, scroll, text, view};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// How often the views read again, at most.
pub const EVERY: Duration = Duration::from_secs(2);

/// The desktop's monospace stack (design/ds/orrery `--font-mono`): numbers line up in proportional type.
pub const MONO: &str = "\"JetBrains Mono\", \"Cascadia Mono\", Consolas, monospace";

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

/// A number in the desktop's strip: monospace, 12 pt.
fn num(s: impl Into<String>) -> Node {
    text(s).style(json!({ "fontFamily": MONO, "fontSize": 12 }))
}

fn small(s: impl Into<String>) -> Node {
    muted(s).style(json!({ "fontSize": 12 }))
}

/// The desktop's footer strip (24 pt): CPU, memory, processes and a frame, numbers monospace, `Details` at the end.
fn line_desktop(load: Option<&Outcome<Processes>>) -> Node {
    let strip = view().style(json!({ "flexDirection": "row", "alignItems": "center", "height": 24, "gap": 6, "paddingHorizontal": 10 }));
    // The figures and the button each open: not nested, so one press opens once.
    let stats = view()
        .style(json!({ "flexDirection": "row", "alignItems": "center", "gap": 6, "flexGrow": 1, "flexBasis": 0, "minWidth": 0, "cursor": "pointer" }))
        .on("press", "open");
    let say = |s: String| strip.clone().child(small(s).prop("numberOfLines", 1).style(json!({ "fontSize": 12, "flexShrink": 1 })));
    // The kit's failure line, cut to one line to fit the strip: the mark, why, and Retry (it also retries by itself).
    let failed = |s: String| {
        strip
            .clone()
            .child(el("Icon").prop("name", "x-circle").prop("size", 13).prop("tone", "er"))
            .child(
                small(s)
                    .prop("numberOfLines", 1)
                    .style(json!({ "fontSize": 12, "flexGrow": 1, "flexShrink": 1, "flexBasis": 0, "minWidth": 0 })),
            )
            .child(button("Retry").prop("kind", "ghost").prop("size", "sm").on("press", "retry"))
    };
    let p = match load {
        Some(Outcome::Ok(p)) => p,
        Some(Outcome::Refused { why, fix }) => return failed(model::refused_line(why, fix)),
        Some(Outcome::Error(e)) => return failed(model::refused_line(e, "")),
        None => return say("Performance · reading…".into()),
    };
    let Totals { cpu, memory, count } = totals(p);
    let dot = || el("Dim").text("·").style(json!({ "fontSize": 12 }));
    let stats = stats
        .child(el("Icon").prop("name", "cpu").prop("size", 13))
        .child(small("CPU"))
        .child(num(model::cpu_whole(cpu)))
        .child(dot())
        .child(small("Memory"))
        .child(num(model::memory(memory)))
        .child(dot())
        .child(num(count.to_string()))
        .child(small(if count == 1 { "process" } else { "processes" }))
        .child(dot())
        .child(small("Frame"))
        .child(num(model::frame_whole(p.app.frame)));
    strip
        .child(stats)
        .child(button("Details").prop("kind", "ghost").prop("size", "sm").on("press", "open"))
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
#[derive(Default)]
pub struct Popup {
    reading: Reading,
    folded: HashSet<String>,
    selected: usize,
    /// The desktop client draws it: a `TableView`.
    desktop: bool,
}

impl Popup {
    fn rows(&self) -> Vec<Row> {
        match &self.reading.load {
            Some(Outcome::Ok(p)) => model::rows(p, &self.folded),
            _ => Vec::new(),
        }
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

    /// The desktop's popup: the summary, then the processes as the board's table (`.o-table`), numbers monospace
    /// and right-aligned.
    fn desktop_body(&self) -> Node {
        let say = |lines: Vec<String>| {
            view()
                .style(json!({ "padding": 12, "gap": 4 }))
                .children(lines.into_iter().map(|l| text(l).style(json!({ "fontSize": 13 }))))
        };
        let p = match &self.reading.load {
            None => return say(vec!["Reading Orrery's processes…".into()]),
            Some(Outcome::Refused { why, fix }) => return say(vec![why.clone(), fix.clone()]),
            Some(Outcome::Error(e)) => return say(vec![e.clone()]),
            Some(Outcome::Ok(p)) => p,
        };
        let col = |key: &str, title: &str, width: Option<u32>, num: bool| {
            let mut c = json!({ "key": key, "title": title });
            if let Some(w) = width {
                c["width"] = json!(w);
            }
            if num {
                c["align"] = json!("right");
                c["mono"] = json!(true);
            }
            c
        };
        let columns = json!([
            col("name", "Name", None, false),
            col("kind", "Kind", Some(16), false),
            col("pid", "PID", Some(8), true),
            col("cpu", "CPU", Some(8), true),
            col("memory", "Memory", Some(10), true),
            col("frame", "A frame", Some(10), true),
        ]);
        let rows: Vec<_> = self
            .rows()
            .iter()
            .map(|r| {
                let [name, kind, pid, cpu, memory, frame] = &r.cols;
                let lead = format!("{}{}", " ".repeat(r.indent), r.glyph.map(|g| format!("{g} ")).unwrap_or_default());
                json!({ "key": r.key, "name": format!("{lead}{name}"), "kind": kind, "pid": pid, "cpu": cpu, "memory": memory, "frame": frame })
            })
            .collect();
        view()
            .style(json!({ "flex": 1, "flexDirection": "column" }))
            .child(text(model::summary(&totals(p))).style(json!({ "fontSize": 13, "paddingVertical": 8, "paddingHorizontal": 12 })))
            .child(
                scroll().style(json!({ "flexGrow": 1 })).child(
                    el("TableView")
                        .prop("columns", columns)
                        .prop("rows", rows)
                        .on("press", "row"),
                ),
            )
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

impl View for Popup {
    fn init(&mut self, _props: orrery_view::Value) {
        self.desktop = orrery_view::desktop();
        for k in ["up", "down", "enter", "r"] {
            orrery_view::bind_key(k);
        }
        self.reading.read(true);
    }

    fn render(&self) -> Node {
        if self.desktop {
            return view()
                .style(json!({ "flex": 1, "flexDirection": "column" }))
                .child(self.desktop_body())
                .child(muted(HINT.trim_start()).style(json!({ "fontSize": 12, "paddingVertical": 6, "paddingHorizontal": 12 })));
        }
        view()
            .style(json!({ "flex": 1, "flexDirection": "column" }))
            .child(self.body())
            .child(muted(HINT))
    }

    fn handle(&mut self, e: Event) {
        match e.handler.as_str() {
            "key:r" => {
                self.reading.read(true);
            }
            "key:up" => self.selected = self.selected.saturating_sub(1),
            "key:down" => self.selected += 1,
            "key:enter" => self.fold(self.selected),
            h if h.starts_with("pick:") => self.pick(&h["pick:".len()..]),
            // The desktop's table reports the row pressed.
            "row" => {
                if let Some(key) = e.data["key"].as_str() {
                    self.pick(key);
                }
            }
            _ => {}
        }
        self.reading.read(false);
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

    #[test]
    fn on_the_desktop_the_line_is_a_strip_and_the_popup_a_table() {
        let a = flatten(&line_desktop(Some(&Outcome::Ok(model::tests::board()))));
        let t: Vec<&str> = a.iter().filter_map(|e| e.text.as_deref()).collect();
        assert_eq!(
            t,
            ["CPU", "4%", "·", "Memory", "1.3 GB", "·", "6", "processes", "·", "Frame", "6 ms", "Details"]
        );
        assert!(a[0].props.contains(r#""height":24"#));
        // strip, figures, the cpu icon, `CPU`, then the first number.
        assert!(a[4].props.contains("JetBrains Mono"), "numbers are monospace");
        let opens = a.iter().filter(|e| e.on == [("press".to_owned(), "open".to_owned())]).count();
        assert_eq!(opens, 2, "the figures and the button");

        let mut p = Popup { desktop: true, ..popup() };
        let a = flatten(&p.render());
        let table = a.iter().find(|e| e.kind == "TableView").expect("a table");
        let props = orrery_view::__json(&table.props);
        assert_eq!(props["columns"][4]["title"], "Memory");
        assert_eq!(props["columns"][4]["mono"], true);
        assert_eq!(props["rows"][0]["name"], " ▾ orrery --ade");
        assert_eq!(props["rows"][0]["memory"], "210 MB");
        assert_eq!(props["rows"][9]["kind"], "agent on devbox");
        assert!(!a.iter().any(|e| e.kind == "Row"), "no cell-padded rows");
        // A press on a head folds it.
        p.handle(Event::new("row", r#"{"key":"app","name":"x"}"#));
        assert!(p.folded.contains(model::APP));
        // The terminal's popup is unchanged by the flag's default.
        assert!(!Popup::default().desktop);
    }

    #[test]
    fn on_the_desktop_a_failed_read_is_the_kits_failure_line_with_retry() {
        let e = Outcome::Error("no answer in 30 s".into());
        let a = flatten(&line_desktop(Some(&e)));
        let kinds: Vec<&str> = a.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["View", "Icon", "Muted", "Button"]);
        assert_eq!(a[1].props, r#"{"name":"x-circle","size":13,"tone":"er"}"#);
        assert_eq!(a[2].text.as_deref(), Some("Performance: no answer in 30 s."));
        assert!(a[2].props.contains(r#""numberOfLines":1"#), "one line, cut");
        assert_eq!(a[3].text.as_deref(), Some("Retry"));
        assert_eq!(a[3].on, [("press".to_owned(), "retry".to_owned())]);
        // A refusal says its fix on the same line.
        let r = Outcome::Refused { why: "Not declared.".into(), fix: "Add it.".into() };
        let a = flatten(&line_desktop(Some(&r)));
        assert_eq!(a[2].text.as_deref(), Some("Performance: Not declared. Add it."));
        // Retry reads at once, not two seconds later.
        let mut l = Line { reading: loaded(e), desktop: true };
        let before = l.reading.at;
        l.handle(Event::new("retry", "null"));
        assert_ne!(l.reading.at, before);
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
