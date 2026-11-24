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

impl View for Line {
    fn init(&mut self, _props: orrery_view::Value) {
        orrery_view::bind_key("enter");
        // The line is a meter: it reads again by itself, on the `tick` it asks for.
        orrery_view::every(2);
        self.reading.read(true);
    }

    fn render(&self) -> Node {
        line_tree(self.reading.load.as_ref())
    }

    fn handle(&mut self, e: Event) {
        match e.handler.as_str() {
            "open" | "key:enter" => self.open(),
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
        for k in ["up", "down", "enter", "r"] {
            orrery_view::bind_key(k);
        }
        self.reading.read(true);
    }

    fn render(&self) -> Node {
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
            h if h.starts_with("pick:") => {
                let key = &h["pick:".len()..];
                if let Some(at) = self.rows().iter().position(|r| r.key == key) {
                    // A press on a group's head folds it; on any other row it selects.
                    if self.rows()[at].folds {
                        self.fold(at);
                    } else {
                        self.selected = at;
                    }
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
    fn a_read_waits_two_seconds_unless_forced() {
        let mut r = loaded(Outcome::Error("old".into()));
        assert!(!r.read(false), "read just now: no second read");
        assert!(r.read(true), "r reads at once");
        r.at = Instant::now().checked_sub(EVERY);
        assert!(r.read(false), "2 seconds later an event reads again");
    }
}
