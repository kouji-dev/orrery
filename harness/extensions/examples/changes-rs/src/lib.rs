//! The Changes panel in Rust: the focused agent's folder, staged and unstaged, with +/- per file, as a tree of
//! folders or a flat list of paths (t, or a click on ` Tree  Flat `). The header names the branch and the file count.
//! ↑/↓ moves through the unstaged rows, s stages the selected file, enter opens the selected file (or folds the
//! selected folder), a click folds a folder or picks a file and a second click opens it, r reads again. Opening goes
//! through the shell's `open-file`, answered by the Files extension. It reads again by itself when something in the
//! folder changes (a watch on the node, so it works on another machine too).
//!
//! The same view as `../changes/views/panel.tsx`, with `orrery-view`: the same components, props and texts.

mod changes;

use changes::{Changes, FileChange, Problem, Row, rows};
use orrery_view::{Event, Node, Outcome, View, el, json, scroll, text, view};
use std::collections::HashSet;

/// The first key line under the list.
const HINT: &str = "s stage · ↑↓ move · r refresh";
/// The second.
const HINT2: &str = "t tree/flat · enter open";

#[derive(Default)]
struct Panel {
    /// The folder shown: the focused agent's.
    cwd: Option<String>,
    watch: Option<String>,
    load: Option<Result<Changes, Problem>>,
    selected: usize,
    /// Per view, never saved: a new panel opens as a tree, every folder open.
    flat: bool,
    folded_staged: HashSet<String>,
    folded_unstaged: HashSet<String>,
    /// The repository's root, read once per folder; the folder itself when the read failed.
    root: Option<String>,
    /// The file row pressed last (`s:path`, `u:path`): a press on it again opens the file.
    last: Option<String>,
    /// The desktop client draws it: proportional type, so padding in points instead of leading spaces (the kit's
    /// `Row` already draws its stats in monospace there).
    desktop: bool,
}

fn git(cwd: &str) -> impl Fn(&[&str]) -> Outcome<orrery_view::ExecResult> + '_ {
    move |args| orrery_view::exec("git", args, Some(cwd))
}

impl Panel {
    fn files(&self, staged: bool) -> &[FileChange] {
        match &self.load {
            Some(Ok(c)) if staged => &c.staged,
            Some(Ok(c)) => &c.unstaged,
            _ => &[],
        }
    }

    fn unstaged_rows(&self) -> Vec<Row<'_>> {
        rows(self.files(false), !self.flat, &self.folded_unstaged)
    }

    fn clamp(&mut self) {
        self.selected = self
            .selected
            .min(self.unstaged_rows().len().saturating_sub(1));
    }

    fn refresh(&mut self) {
        let Some(cwd) = &self.cwd else { return };
        self.load = Some(changes::load(git(cwd)));
        self.clamp();
    }

    fn fold(&mut self, staged: bool, key: &str) {
        let set = if staged {
            &mut self.folded_staged
        } else {
            &mut self.folded_unstaged
        };
        if !set.remove(key) {
            set.insert(key.to_owned());
        }
        self.last = None;
        self.clamp();
    }

    fn set_flat(&mut self, flat: bool) {
        self.flat = flat;
        self.clamp();
    }

    /// Follow the focused agent: a new folder gets a new watch and a fresh read.
    fn follow(&mut self) {
        let cwd = orrery_view::state()
            .focused
            .map(|a| a.cwd)
            .filter(|c| !c.is_empty());
        if cwd == self.cwd {
            return;
        }
        if let Some(id) = self.watch.take() {
            orrery_view::unwatch(&id);
        }
        // Paths from git are relative to the root, not to an agent's folder in a subfolder.
        self.root = cwd
            .as_deref()
            .map(|c| changes::root(git(c)).unwrap_or_else(|| c.to_owned()));
        self.cwd = cwd;
        self.load = None;
        self.selected = 0;
        self.last = None;
        if let Some(cwd) = &self.cwd {
            // A refused watch leaves `r`; git's own refusal shows on the read.
            self.watch = orrery_view::watch(cwd).ok();
        }
        self.refresh();
    }

    fn stage_selected(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let path = match self.unstaged_rows().get(self.selected) {
            Some(Row::File { change, .. }) => change.entry.path.clone(),
            _ => return, // a folder: s stages files only
        };
        match changes::stage(git(&root), &path) {
            Err(p) => self.load = Some(Err(p)), // keep the reason on screen until r
            Ok(()) => {
                orrery_view::notify(&format!("Staged {path}"));
                self.refresh();
            }
        }
    }

    /// A press on a file row (`section` `s` or `u`): the first picks it (an unstaged one is selected), the second
    /// on the same row is true: open it.
    fn press(&mut self, section: &str, path: &str) -> bool {
        let id = format!("{section}:{path}");
        if self.last.as_deref() == Some(id.as_str()) {
            return true;
        }
        if section == "u" {
            let at = self
                .unstaged_rows()
                .iter()
                .position(|r| matches!(r, Row::File { change, .. } if change.entry.path == path));
            if let Some(i) = at {
                self.selected = i;
            }
        }
        self.last = Some(id);
        false
    }

    fn open(&self, staged: bool, path: &str) {
        let (Some(cwd), Some(root)) = (&self.cwd, &self.root) else {
            return;
        };
        let Some(c) = self.files(staged).iter().find(|c| c.entry.path == path) else {
            return;
        };
        if let Some(why) = changes::open(cwd, root, c, orrery_view::run) {
            orrery_view::notify(&why);
        }
    }

    fn body(&self) -> Node {
        let Some(load) = &self.load else {
            return text("Reading git…");
        };
        let c = match load {
            Err(p) => return view().child(text(&p.why)).child(text(&p.fix)),
            Ok(c) => c,
        };
        if c.staged.is_empty() && c.unstaged.is_empty() {
            return text("No changes.");
        }
        let mut body = view();
        if !c.staged.is_empty() {
            body = body.child(self.label(" Staged")).children(
                rows(&c.staged, !self.flat, &self.folded_staged)
                    .iter()
                    .map(|r| line(r, false, "s")),
            );
        }
        if !c.unstaged.is_empty() {
            body = body.child(self.label(" Unstaged")).children(
                self.unstaged_rows()
                    .iter()
                    .enumerate()
                    .map(|(i, r)| line(r, i == self.selected, "u")),
            );
        }
        body
    }

    /// Pinned above the scroll: the toggle and `branch · n files`, once there is something to count.
    fn header(&self) -> Option<Node> {
        let Some(Ok(c)) = &self.load else { return None };
        let files = c.staged.len() + c.unstaged.len();
        (self.cwd.is_some() && files > 0).then(|| {
            if self.desktop {
                return view()
                    .style(json!({ "flexDirection": "row", "alignItems": "center", "gap": 8, "paddingVertical": 4, "paddingHorizontal": 12 }))
                    .child(self.toggle())
                    .child(view().style(json!({ "flexGrow": 1 })))
                    .child(self.label(&changes::head_text(&c.branch, files)));
            }
            view()
                .style(json!({ "flexDirection": "row" }))
                .child(text(" "))
                .child(self.toggle())
                .child(view().style(json!({ "flexGrow": 1 })))
                .child(muted(changes::head_text(&c.branch, files)))
        })
    }

    /// Muted text; on the desktop without its padding spaces, padded in points, 12 pt.
    fn label(&self, s: &str) -> Node {
        if self.desktop {
            muted(s.trim()).style(json!({ "fontSize": 12, "paddingVertical": 4, "paddingHorizontal": 12 }))
        } else {
            muted(s)
        }
    }

    /// ` Tree  Flat `: reports `mode` with the one chosen.
    fn toggle(&self) -> Node {
        el("Toggle")
            .prop("options", json!(["Tree", "Flat"]))
            .prop("value", if self.flat { "Flat" } else { "Tree" })
            .on("change", "mode")
    }
}

fn muted(s: impl Into<String>) -> Node {
    el("Muted").text(s)
}

/// One row, with the props the JSX view gives Row (`changes.ts`'s `rowProps`), in the same order. A folder's row
/// reports `fold:<section>:<key>` when pressed, a file's `pick:<section>:<path>`. `section` is `s` or `u`.
fn line(r: &Row, selected: bool, section: &str) -> Node {
    let row = el("Row")
        .prop("indent", changes::indent(r))
        .prop("glyph", changes::glyph(r));
    match r {
        Row::Dir { key, .. } => row
            .key(format!("{section}:d:{key}"))
            .prop("text", changes::name(r))
            .prop("bold", true)
            .prop("quiet", true)
            .prop("selected", selected)
            .on("press", &format!("fold:{section}:{key}")),
        Row::File { change, .. } => {
            let row = row
                .key(format!("{section}:{}", change.entry.path))
                .prop("glyphTone", change.entry.kind.tone())
                .prop("text", changes::name(r))
                .prop("quiet", true)
                .prop("selected", selected);
            let spans = changes::trailing(change);
            let row = if spans.is_empty() {
                row
            } else {
                row.prop("trailing", json!(spans))
            };
            row.on("press", &format!("pick:{section}:{}", change.entry.path))
        }
    }
}

impl View for Panel {
    fn init(&mut self, _props: orrery_view::Value) {
        self.desktop = orrery_view::desktop();
        for k in ["up", "down", "s", "r", "t", "enter"] {
            orrery_view::bind_key(k);
        }
        self.follow();
    }

    fn render(&self) -> Node {
        // The header stays above the scroll, the key lines under it.
        view()
            .style(json!({ "flex": 1, "flexDirection": "column" }))
            .children(self.header())
            .child(
                scroll()
                    .style(json!({ "flexGrow": 1 }))
                    .child(if self.cwd.is_some() {
                        self.body()
                    } else {
                        text("Open an agent to see the changes in its folder.")
                    }),
            )
            .child(self.label(&format!(" {HINT}")))
            .child(self.label(&format!(" {HINT2}")))
    }

    fn handle(&mut self, e: Event) {
        match e.handler.as_str() {
            "state" => self.follow(),
            "key:up" => self.selected = self.selected.saturating_sub(1),
            "key:down" => {
                self.selected =
                    (self.selected + 1).min(self.unstaged_rows().len().saturating_sub(1))
            }
            "key:s" => self.stage_selected(),
            "key:r" => self.refresh(),
            "key:t" => self.set_flat(!self.flat),
            "mode" => self.set_flat(e.data == "Flat"),
            "key:enter" => match self.unstaged_rows().get(self.selected) {
                Some(Row::Dir { key, .. }) => {
                    let key = key.clone();
                    self.fold(false, &key);
                }
                Some(Row::File { change, .. }) => {
                    let path = change.entry.path.clone();
                    self.open(false, &path);
                }
                None => {}
            },
            h if h.starts_with("fold:") => {
                // `fold:s:src/` or `fold:u:src/`.
                if let Some((section, key)) = h["fold:".len()..].split_once(':') {
                    self.fold(section == "s", key);
                }
            }
            h if h.starts_with("pick:") => {
                // `pick:s:src/a.ts` or `pick:u:src/a.ts`.
                if let Some((section, path)) = h["pick:".len()..].split_once(':')
                    && self.press(section, path)
                {
                    self.open(section == "s", path);
                }
            }
            // shortcut: one read per watch event (calls block, so none overlap); coalesce if a busy folder lags.
            h if h.starts_with("watch:") => self.refresh(),
            _ => {}
        }
    }
}

orrery_view::export_view!(Panel);

#[cfg(test)]
mod tests {
    use super::*;
    use changes::{Counts, Entry, Kind};
    use orrery_view::flatten;

    fn file(path: &str, kind: Kind, counts: Option<(u64, u64)>) -> FileChange {
        FileChange {
            entry: Entry {
                path: path.into(),
                from: None,
                kind,
            },
            counts: counts.map(|(a, d)| Counts {
                added: Some(a),
                deleted: Some(d),
            }),
        }
    }

    fn panel(staged: Vec<FileChange>, unstaged: Vec<FileChange>) -> Panel {
        Panel {
            cwd: Some("/w".into()),
            load: Some(Ok(Changes {
                staged,
                unstaged,
                branch: "main".into(),
            })),
            ..Panel::default()
        }
    }

    /// The mockup's panel: the header, both labels, folders and files with their counts, the key lines.
    #[test]
    fn draws_the_header_labels_rows_and_key_lines_by_name() {
        let p = panel(
            vec![file("src/cart/total.ts", Kind::Modified, Some((8, 3)))],
            vec![
                file("tests/checkout.test.ts", Kind::Modified, Some((2, 0))),
                file("tests/old.test.ts", Kind::Deleted, Some((0, 40))),
            ],
        );
        let a = flatten(&p.render());
        let kinds: Vec<&str> = a.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(
            kinds,
            [
                "View", "View", "Text", "Toggle", "View", "Muted", "Scroll", "View", "Muted",
                "Row", "Row", "Row", "Muted", "Row", "Row", "Row", "Muted", "Muted"
            ]
        );
        let text = |i: usize| a[i].text.as_deref().unwrap();
        assert_eq!(text(2), " ");
        assert_eq!(a[3].props, r#"{"options":["Tree","Flat"],"value":"Tree"}"#);
        assert_eq!(a[3].on, [("change".to_owned(), "mode".to_owned())]);
        assert_eq!(a[4].props, r#"{"style":{"flexGrow":1}}"#, "the spacer");
        assert_eq!(a[6].kind, "Scroll", "the header is pinned above the scroll");
        assert_eq!(text(5), "main · 3 files ");
        assert_eq!(text(8), " Staged");
        assert_eq!(text(12), " Unstaged");
        // The same JSON as the JSX view's `rowProps` (changes/test/changes.test.ts).
        assert_eq!(
            a[9].props,
            r#"{"indent":1,"glyph":"▾","text":"src/","bold":true,"quiet":true,"selected":false}"#
        );
        assert_eq!(
            a[11].props,
            r#"{"indent":5,"glyph":"M","glyphTone":"at","text":"total.ts","quiet":true,"selected":false,"trailing":[["+8","ok"],[" -3","er"]]}"#
        );
        assert_eq!(
            a[11].on,
            [("press".to_owned(), "pick:s:src/cart/total.ts".to_owned())]
        );
        // The first unstaged row (the folder) is selected; a deleted file ends in its deletions.
        assert_eq!(
            a[13].props,
            r#"{"indent":1,"glyph":"▾","text":"tests/","bold":true,"quiet":true,"selected":true}"#
        );
        assert_eq!(
            a[14].props,
            r#"{"indent":3,"glyph":"M","glyphTone":"at","text":"checkout.test.ts","quiet":true,"selected":false,"trailing":[["+2","ok"]]}"#
        );
        assert_eq!(
            a[15].props,
            r#"{"indent":3,"glyph":"D","glyphTone":"er","text":"old.test.ts","quiet":true,"selected":false,"trailing":[[" -40","er"]]}"#
        );
        assert_eq!(a[13].on, [("press".to_owned(), "fold:u:tests/".to_owned())]);
        assert_eq!(text(16), format!(" {HINT}"));
        assert_eq!(text(17), " t tree/flat · enter open");
    }

    #[test]
    fn a_section_with_no_rows_is_left_out_and_one_file_reads_1_file() {
        let p = panel(vec![], vec![file("a.ts", Kind::Untracked, None)]);
        let a = flatten(&p.render());
        let muted: Vec<&str> = a
            .iter()
            .filter(|e| e.kind == "Muted")
            .map(|e| e.text.as_deref().unwrap())
            .collect();
        assert_eq!(muted[..2], ["main · 1 file ", " Unstaged"]);
        let row = a.iter().find(|e| e.kind == "Row").unwrap();
        assert_eq!(
            row.props,
            r#"{"indent":1,"glyph":"?","glyphTone":"ok","text":"a.ts","quiet":true,"selected":true,"trailing":[["new","d"]]}"#
        );
    }

    #[test]
    fn the_first_press_picks_a_file_and_the_second_opens_it() {
        let mut p = panel(
            vec![file("s.ts", Kind::Modified, None)],
            vec![
                file("a.ts", Kind::Modified, None),
                file("b.ts", Kind::Modified, None),
            ],
        );
        assert!(!p.press("u", "b.ts"));
        assert_eq!(
            p.selected, 1,
            "an unstaged file is selected by its first press"
        );
        assert!(p.press("u", "b.ts"), "the second press opens it");
        assert!(!p.press("s", "s.ts"), "another row: picked, not opened");
        assert_eq!(p.selected, 1, "a staged row is never selected");
        assert!(p.press("s", "s.ts"));
        p.handle(Event::new("fold:u:x/", "null"));
        assert!(!p.press("s", "s.ts"), "a fold in between starts again");
    }

    #[test]
    fn on_the_desktop_labels_lose_their_padding_spaces() {
        let p = Panel {
            desktop: true,
            ..panel(vec![], vec![file("a.ts", Kind::Modified, None)])
        };
        let a = flatten(&p.render());
        let muted: Vec<&str> = a
            .iter()
            .filter(|e| e.kind == "Muted")
            .map(|e| e.text.as_deref().unwrap())
            .collect();
        assert_eq!(muted, ["main · 1 file", "Unstaged", HINT, HINT2]);
        assert!(!a.iter().any(|e| e.text.as_deref() == Some(" ")), "no spacer text");
        assert!(a.iter().any(|e| e.kind == "Row"), "the kit's rows, as in the terminal");
    }

    #[test]
    fn the_toggle_reports_the_mode_chosen() {
        let mut p = Panel::default();
        p.handle(Event::new("mode", r#""Flat""#));
        assert!(p.flat);
        p.handle(Event::new("mode", r#""Tree""#));
        assert!(!p.flat);
    }
}
