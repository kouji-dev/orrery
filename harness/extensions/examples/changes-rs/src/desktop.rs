//! The Changes dialog on the desktop (the board's `changes-dialog`; the shell draws its frame and title row), in Rust.
//! It is read-only: it shows what changed and nothing of git's machinery. Left "N changes +a −b", the Tree / Flat
//! switch, then every changed file once (a file both staged and unstaged is one row, its change against the last
//! commit); right the picked file's change against HEAD (Unified or Side by side). No staging, discard, commit, branch
//! or conflict actions: a conflicted file is a row with its `U` and its diff, markers and all.
//!
//! A view's calls block, so a read draws its Loading first: the work is queued for
//! [`orrery_view::after`]`(0, "work")`, which runs after that render. `lib.rs` forwards every event to [`Desk::on`].

use crate::changes::{
    FileChange, ListForm, Phase, Problem, Row, Sides, desk_rows, grouped, list_of, load_head_sides, merged_changes, open_file,
    phase, sums, too_large, under,
};
use crate::controller::{Controller, Host, Live, handed_change};
use orrery_view::{Node, Outcome, Value, el, json, text, token, view};
use std::collections::HashSet;

type Work<H> = Box<dyn FnOnce(&mut Desk<H>)>;

/// The dialog. `H` is the seam to everything outside the view: [`Live`] in the app, a double in the tests.
pub struct Desk<H: Host + 'static = Live> {
    h: H,
    g: Controller,
    /// Work to run once the render that shows its Loading state has drawn (`after(0, "work")`).
    queued: Vec<Work<H>>,
    /// The focused session's folder; the controller follows it on the next `work`, so Loading draws first.
    want: Option<String>,
    /// What the shell opened the dialog with: `{ path, at }` from Files.
    props: Value,
    settings: Value,
    /// The last hand-over picked (`at`): each once.
    handed: f64,
    /// The last opening read (`at`): each opening of the dialog reads git again.
    opened: f64,
    /// The file shown on the right: git's path.
    pick: Option<String>,
    /// `None`: not read yet (Loading), or folded.
    sides: Option<Result<Sides, Problem>>,
    /// Large diffs the person asked to see anyway (by path).
    shown: HashSet<String>,
    /// Tree or Flat as picked on the switch; `None`: the setting's.
    list: Option<ListForm>,
    folded: HashSet<String>,
    split: bool,
}

impl Default for Desk<Live> {
    fn default() -> Self {
        Desk::new()
    }
}

impl Desk<Live> {
    /// Binds `r`, `t`, the 1 s tick the watch settles on, and reads the app's state (the focused session, the
    /// props, the settings).
    pub fn new() -> Self {
        for k in ["r", "t"] {
            orrery_view::bind_key(k);
        }
        orrery_view::every(1);
        let mut d = Desk::with(Live);
        d.sync(&orrery_view::state());
        d
    }
}

const HAIR: &str = "hair";

fn txt(s: impl Into<String>, style: Value) -> Node {
    text(s).style(style)
}
fn spacer() -> Node {
    view().style(json!({ "flexGrow": 1 }))
}
fn small(label: impl Into<String>) -> Node {
    el("Button").prop("size", "sm").prop("text", label.into())
}
fn empty(icon: &str, words: impl Into<String>) -> Node {
    el("Empty").prop("icon", icon).prop("text", words.into())
}
fn center(n: Node) -> Node {
    view().style(json!({ "flexGrow": 1, "flexBasis": 0, "justifyContent": "center" })).child(n)
}
fn notice(kind: &str, words: impl Into<String>) -> Node {
    el("Notice").prop("kind", kind).prop("text", words.into())
}
fn icon(name: &str, size: u32) -> Node {
    el("Icon").prop("name", name).prop("size", size)
}
fn loading(words: &str, rows: u32) -> Node {
    el("Loading").prop("text", words).prop("rows", rows)
}
/// `+a −b` in the add and delete colours, mono. shortcut: two Texts in a row, not spans of one Text (nested Text
/// through the tree's `Each` is not drawn inline); the same words, sizes and colours.
fn add_del(add: u64, del: u64, size: u32) -> Node {
    view()
        .style(json!({ "flexDirection": "row" }))
        .child(txt(format!("+{add} "), json!({ "fontFamily": token("mono"), "fontSize": size, "color": token("ok") })))
        .child(txt(format!("−{del}"), json!({ "fontFamily": token("mono"), "fontSize": size, "color": token("er") })))
}

/// The kit's `strongest`: a folder's state from what it holds, in `VCS`'s order.
fn strongest<'a>(states: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    const ORDER: [&str; 7] = ["conflicted", "modified", "renamed", "added", "deleted", "untracked", "ignored"];
    states.filter_map(|s| ORDER.iter().position(|o| *o == s)).min().map(|i| ORDER[i])
}

/// The kit's `VCS_LETTER`; a new (untracked) file reads `A`, as it will once committed.
fn letter(state: &str) -> &'static str {
    match state {
        "conflicted" => "U",
        "modified" => "M",
        "renamed" => "R",
        "added" | "untracked" => "A",
        "deleted" => "D",
        _ => "!",
    }
}

fn counts(c: &FileChange) -> (u64, u64) {
    sums(std::slice::from_ref(c))
}

impl<H: Host + 'static> Desk<H> {
    fn with(h: H) -> Self {
        Desk {
            h,
            g: Controller::new(true),
            queued: Vec::new(),
            want: None,
            props: json!({}),
            settings: json!({}),
            handed: 0.0,
            opened: 0.0,
            pick: None,
            sides: None,
            shown: HashSet::new(),
            list: None,
            folded: HashSet::new(),
            split: false,
        }
    }

    // ── Events ──────────────────────────────────────────────────────────────────────────────────────────────────

    /// One event: a handler of the tree, `key:<chord>`, `command:<name>`, `watch:<id>`, `state`, `tick`, `work`.
    pub fn on(&mut self, event: &str, data: &Value) {
        let s = data.as_str().unwrap_or_default().to_owned();
        let (verb, rest) = event.split_once(':').unwrap_or((event, ""));
        match verb {
            "state" => self.sync(&orrery_view::state()),
            "work" => self.work(),
            "tick" => {
                if self.g.tick(&self.h) {
                    self.after_read();
                }
            }
            "watch" => self.g.on_watch(rest, &s),
            "key" => match rest {
                "r" => self.refresh(),
                "t" => self.pick_list(if self.form() == ListForm::Tree { ListForm::Flat } else { ListForm::Tree }),
                _ => {}
            },
            "retry" => self.refresh(),
            "problem-close" => self.g.problem = None,
            "list" => self.pick_list(if s == "flat" { ListForm::Flat } else { ListForm::Tree }),
            "row" => self.press(rest),
            "fold" => {
                if !self.folded.remove(rest) {
                    self.folded.insert(rest.to_owned());
                }
            }
            "open-tab" => self.open_tab(),
            "split" => self.split = s == "split",
            "show-anyway" => {
                if let Some(p) = self.pick.clone() {
                    self.shown.insert(p.clone());
                    self.choose(p);
                }
            }
            "sides-retry" => {
                if let Some(p) = self.pick.clone() {
                    self.choose(p);
                }
            }
            _ => {}
        }
    }

    /// The app's state: the focused session's folder (followed on the next `work`, so Loading draws first), the
    /// props and the settings.
    fn sync(&mut self, s: &orrery_view::State) {
        self.settings = s.settings.clone();
        self.props = s.props.clone();
        let cwd = s.focused.as_ref().map(|a| a.cwd.clone()).filter(|c| !c.is_empty());
        let reopened = self.reopened();
        if cwd != self.want {
            self.want = cwd;
            self.later(Self::follow);
        } else if reopened {
            // A change the watch missed shows on the next opening.
            self.later(Self::refresh);
        } else if self.pick_default() {
            // A file handed over again: picked above.
        }
    }

    /// Whether the props carry an opening (`at`) not seen yet; it is then seen.
    fn reopened(&mut self) -> bool {
        let at = self.props.get("at").and_then(Value::as_f64).unwrap_or(0.0);
        let new = at != 0.0 && at != self.opened;
        if new {
            self.opened = at;
        }
        new
    }

    fn follow(&mut self) {
        let want = self.want.clone();
        if self.g.follow(&self.h, want.as_deref()) {
            self.pick = None;
            self.sides = None;
            self.after_read();
        }
    }

    fn later(&mut self, f: impl FnOnce(&mut Self) + 'static) {
        self.queued.push(Box::new(f));
        orrery_view::after(0, "work");
    }

    /// What was queued before this render; what it queues runs after the next one.
    fn work(&mut self) {
        for f in std::mem::take(&mut self.queued) {
            f(self);
        }
    }

    fn refresh(&mut self) {
        self.g.refresh(&self.h);
        self.after_read();
    }

    /// After every read: a new pick reads its sides after the next render, else the picked file's are read again.
    fn after_read(&mut self) {
        if !self.pick_default() {
            self.read_sides();
        }
    }

    // ── What is picked ──────────────────────────────────────────────────────────────────────────────────────────

    /// Every changed file once (staged and unstaged together).
    fn files(&self) -> Vec<FileChange> {
        let c = self.g.changes();
        merged_changes(&c.staged, &c.unstaged)
    }

    fn picked(&self) -> Option<FileChange> {
        let p = self.pick.as_ref()?;
        self.files().into_iter().find(|c| &c.entry.path == p)
    }

    /// A large change not asked for yet: drawn folded, its sides never read.
    fn is_folded(&self, c: &FileChange) -> bool {
        too_large(c) && !self.shown.contains(&c.entry.path)
    }

    fn read_sides(&mut self) {
        let Some(dir) = self.g.cwd().map(str::to_owned) else { return };
        let Some(c) = self.picked() else {
            self.sides = None;
            return;
        };
        if self.is_folded(&c) {
            self.sides = None;
            return;
        }
        let s = load_head_sides(&self.h, &dir, &c);
        // The same texts again (a read after a change elsewhere) keep the drawn diff.
        if self.sides.as_ref() != Some(&s) {
            self.sides = Some(s);
        }
    }

    /// Pick `path`; its sides are read after the render that shows Loading.
    fn choose(&mut self, path: String) {
        self.pick = Some(path);
        self.sides = None;
        self.later(Self::read_sides);
    }

    /// A file handed over (`{ path, at }`) is picked once its change is listed, each hand-over once; with none, the
    /// first file is, so the right side is never empty. Answers whether it picked.
    fn pick_default(&mut self) -> bool {
        let at = self.props.get("at").and_then(Value::as_f64).unwrap_or(0.0);
        let path = self.props.get("path").and_then(Value::as_str).unwrap_or_default().to_owned();
        let mut next = None;
        let mut took = false;
        if !path.is_empty() && at != self.handed {
            next = handed_change(self.g.changes(), &path).map(|h| h.path);
            took = next.is_some();
        }
        if next.is_none() && self.picked().is_none() {
            next = self.files().first().map(|c| c.entry.path.clone());
        }
        if took {
            self.handed = at;
        }
        match next {
            Some(p) => {
                self.choose(p);
                true
            }
            None => false,
        }
    }

    // ── Actions ─────────────────────────────────────────────────────────────────────────────────────────────────

    fn form(&self) -> ListForm {
        self.list.unwrap_or_else(|| list_of(&self.settings))
    }

    /// Tree or Flat: shows at once and saves `[extensions.changes-rs] list`; a refusal is said, the pick still holds.
    fn pick_list(&mut self, v: ListForm) {
        if v == self.form() {
            return;
        }
        self.list = Some(v);
        let (value, name) = if v == ListForm::Flat { ("flat", "Flat") } else { ("tree", "Tree") };
        let why = match orrery_view::set_setting("list", value) {
            Outcome::Ok(()) => return,
            Outcome::Refused { why, .. } => why,
            Outcome::Error(e) => e,
        };
        self.h.notify(&format!("{name} holds until Changes closes, but was not saved: {why}"));
    }

    /// A press only picks, however many times: the file opens from the button over its change (`open_tab`).
    fn press(&mut self, path: &str) {
        if self.pick.as_deref() != Some(path) {
            self.choose(path.to_owned());
        }
    }

    fn open_tab(&mut self) {
        let (Some(dir), Some(c)) = (self.g.cwd().map(str::to_owned), self.picked()) else { return };
        if let Some(why) = open_file(&self.h, &dir, &c) {
            self.h.notify(&why);
        }
    }

    // ── Drawing ─────────────────────────────────────────────────────────────────────────────────────────────────

    /// What fills the dialog, as one word: the body is keyed by it, so a new status keeps the list and its scroll.
    fn fill(&self) -> &'static str {
        if self.want.as_deref() != self.g.cwd() {
            return if self.want.is_some() { "loading" } else { "none" };
        }
        match phase(self.g.cwd(), self.g.state.as_ref()) {
            Phase::None => "none",
            Phase::Loading => "loading",
            Phase::Ready => match &self.g.state {
                Some(Ok(c)) if c.staged.len() + c.unstaged.len() > 0 => "list",
                Some(Ok(_)) => "clean",
                _ => "failed",
            },
        }
    }

    /// The dialog's tree.
    pub fn view(&self) -> Node {
        let fill = self.fill();
        let body = match fill {
            "loading" => view()
                .style(json!({ "flexGrow": 1, "flexBasis": 0, "paddingHorizontal": 12, "paddingVertical": 8 }))
                .child(loading("Reading git…", 6)),
            "none" => center(empty("branch", "Open a session to see the changes in its folder.")),
            "failed" => self.failed(),
            "clean" => center(
                empty("check-circle", "No changes")
                    .prop("body", format!("The working tree in {} is clean.", self.g.cwd().unwrap_or_default()))
                    .child(small("Refresh").on("press", "retry").slot("action")),
            ),
            _ => view()
                .style(json!({ "flexGrow": 1, "flexBasis": 0, "minHeight": 0, "flexDirection": "row" }))
                .child(
                    // `.ss-clist`: 360 wide.
                    view()
                        .style(json!({ "width": 360, "flexShrink": 0, "flexDirection": "column", "borderRightWidth": 1, "borderColor": token(HAIR) }))
                        .child(self.head())
                        // One windowed `List` of flat rows (as the TypeScript dialog): only the rows near the viewport
                        // are drawn, so 300 files cost what 10 do.
                        .child(
                            el("List")
                                .key("list")
                                .style(json!({ "flexGrow": 1, "flexBasis": 0 }))
                                .prop("contentStyle", json!({ "paddingBottom": 6 }))
                                .prop("estimatedItemSize", 22)
                                .children(self.rows()),
                        ),
                )
                .child(self.diff()),
        };
        view()
            .style(json!({ "flexGrow": 1, "flexDirection": "column", "backgroundColor": token("panel") }))
            .children(self.notices())
            .child(body.key(fill))
    }

    fn failed(&self) -> Node {
        let Some(Err(p)) = &self.g.state else { return view() };
        center(
            empty("alert", &p.why)
                .prop("body", p.fix.as_str())
                .child(small("Try again").on("press", "retry").slot("action")),
        )
    }

    /// The last failure: git's words and the fix.
    fn notices(&self) -> Option<Node> {
        let p = self.g.problem.as_ref()?;
        Some(
            view()
                .key("notices")
                .style(json!({ "flexDirection": "column", "gap": 6, "padding": 8, "flexShrink": 0, "borderBottomWidth": 1, "borderColor": token(HAIR) }))
                .child(
                    view()
                        .style(json!({ "flexDirection": "row", "alignItems": "flex-start", "gap": 4 }))
                        .child(
                            view()
                                .style(json!({ "flexGrow": 1, "flexShrink": 1, "flexBasis": 0, "gap": 4 }))
                                .child(notice("er", &p.why))
                                .child(txt(&p.fix, json!({ "fontSize": 12, "color": token("d2") }))),
                        )
                        .child(el("Close").on("press", "problem-close")),
                ),
        )
    }

    /// `.ss-clhead`: 34 high, "N changes +a −b", the Tree / Flat switch.
    fn head(&self) -> Node {
        let all = self.files();
        let n = all.len();
        let (a, d) = sums(&all);
        let form = if self.form() == ListForm::Flat { "flat" } else { "tree" };
        view()
            .style(json!({ "flexDirection": "row", "alignItems": "center", "height": 34, "gap": 8, "paddingLeft": 12, "paddingRight": 8, "flexShrink": 0, "borderBottomWidth": 1, "borderColor": token(HAIR) }))
            .child(txt(format!("{n} {}", if n == 1 { "change" } else { "changes" }), json!({ "fontSize": 12, "color": token("d2") })))
            .child(add_del(a, d, 12))
            .child(spacer())
            .child(
                el("Seg")
                    .prop("label", "List layout")
                    .prop("options", json!([{ "value": "tree", "icon": "branch", "label": "Tree" }, { "value": "flat", "icon": "menu", "label": "Flat" }]))
                    .prop("value", form)
                    .on("change", "list"),
            )
    }

    /// The list's rows, each a direct child with its key: `d:<folder>` and `f:<path>`.
    fn rows(&self) -> Vec<Node> {
        let files = self.files();
        desk_rows(&files, self.form(), &self.folded)
            .into_iter()
            .map(|(r, hint)| match r {
                Row::Dir { key, name, depth, open } => {
                    let inside = under(&files, &key);
                    let state = strongest(inside.iter().map(|c| c.entry.kind.git_state()));
                    el("TreeRow")
                        .key(format!("d:{key}"))
                        .prop("label", name.trim_end_matches('/'))
                        .prop("depth", depth)
                        .prop("folder", true)
                        .prop("plainName", true)
                        .prop("open", open)
                        .prop("git", json!({ "state": state, "count": inside.len() }))
                        .on("press", &format!("fold:{key}"))
                }
                Row::File { change: c, name, depth } => {
                    let path = &c.entry.path;
                    let (add, del) = counts(c);
                    let row = el("TreeRow").key(format!("f:{path}")).prop("label", name);
                    let row = match hint {
                        Some(h) => row.prop("hint", h),
                        None => row,
                    };
                    row.prop("depth", depth)
                        .prop("git", json!({ "state": c.entry.kind.git_state(), "add": add, "del": del }))
                        .prop("plainName", true)
                        .prop("selected", self.pick.as_ref() == Some(path))
                        .on("press", &format!("row:{path}"))
                }
            })
            .collect()
    }

    /// The right side (`.ss-cdiff`): the file's path, letter and counts, Unified / Side by side, its change.
    fn diff(&self) -> Node {
        let Some(c) = self.picked() else {
            return view()
                .style(json!({ "flexGrow": 1, "flexBasis": 0, "justifyContent": "center", "backgroundColor": token("well") }))
                .child(empty("diff", "Pick a file to see its change."));
        };
        let name = c.entry.path.trim_end_matches('/');
        let st = c.entry.kind.git_state();
        let ink = match st {
            "added" => "ok",
            "conflicted" => "at",
            "deleted" | "untracked" => "d",
            _ => "ch",
        };
        let (add, del) = counts(&c);
        let shown_name = match &c.entry.from {
            Some(from) => format!("{from} → {name}"),
            None => name.to_owned(),
        };
        let header = view()
            .style(json!({ "flexDirection": "row", "alignItems": "center", "height": 36, "gap": 8, "paddingLeft": 12, "paddingRight": 10, "flexShrink": 0, "borderBottomWidth": 1, "borderColor": token(HAIR), "backgroundColor": token("panel") }))
            .child(icon("file", 14))
            .child(txt(
                shown_name,
                json!({ "numberOfLines": 1, "minWidth": 0, "flexShrink": 1, "fontFamily": token("mono"), "fontSize": 13, "color": token(ink), "textDecorationLine": if st == "deleted" { "line-through" } else { "none" } }),
            ))
            .child(txt(letter(st), json!({ "fontFamily": token("mono"), "fontSize": 11, "fontWeight": "600", "color": token(ink) })))
            .child(add_del(add, del, 11))
            .child(spacer())
            .children((st != "deleted").then(|| {
                el("IconButton")
                    .prop("icon", "external")
                    .prop("size", 24)
                    .prop("title", "Open in a tab")
                    .prop("label", format!("Open {name} in a tab"))
                    .on("press", "open-tab")
            }))
            .child(
                el("Seg")
                    .prop("label", "Diff layout")
                    .prop("options", json!([{ "value": "unified", "icon": "file", "label": "Unified" }, { "value": "split", "icon": "split", "label": "Side by side" }]))
                    .prop("value", if self.split { "split" } else { "unified" })
                    .on("change", "split"),
            );
        let body = if self.is_folded(&c) {
            center(
                empty("alert", format!("Large diff: {} lines changed", grouped(add + del)))
                    .prop("body", "It is folded so the dialog stays quick.")
                    .child(small("Show anyway").prop("kind", "primary").on("press", "show-anyway").slot("action")),
            )
        } else {
            match &self.sides {
                None => view().style(json!({ "padding": 12 })).child(loading("Reading the change…", 4)),
                Some(Err(s)) if s.why.contains("binary") => center(empty("file", "Binary file: no preview").prop("body", name)),
                Some(Err(s)) if s.why.contains("over 1 MB") => center(empty("alert", &s.why).prop("body", s.fix.as_str())),
                Some(Err(s)) => center(
                    empty("alert", &s.why)
                        .prop("body", s.fix.as_str())
                        .child(small("Try again").on("press", "sides-retry").slot("action")),
                ),
                Some(Ok(s)) => view()
                    .style(json!({ "flexGrow": 1, "flexBasis": 0, "minHeight": 0, "flexDirection": "column" }))
                    .child(
                        view().style(json!({ "flexGrow": 1, "flexBasis": 0, "minHeight": 0 })).child(
                            // shortcut: no `fontFamily`: a `$mono` token resolves only inside a style prop, and DiffView
                            // takes it as a prop; it draws in its own monospace default.
                            el("DiffView")
                                .key("diff")
                                .style(json!({ "position": "absolute", "left": 0, "top": 0, "right": 0, "bottom": 0 }))
                                .prop("oldValue", s.old.as_str())
                                .prop("newValue", s.new.as_str())
                                .prop("language", name.rsplit('/').next().unwrap_or(name))
                                .prop("layout", if self.split { "split" } else { "unified" })
                                .prop("fontSize", 13)
                                .prop("lineHeight", 18),
                        ),
                    ),
            }
        };
        view()
            .style(json!({ "flexGrow": 1, "flexBasis": 0, "minWidth": 0, "flexDirection": "column", "backgroundColor": token("well") }))
            .child(header)
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::double::{Answer, Double, ok, text as file};
    use orrery_view::{Element, flatten};

    const Q: &str = "exec git --no-optional-locks";

    /// A repository at `/r` on `main` with this status and numstats; every file reads as `one\n` at HEAD.
    fn repo(status: &str, numstat: &str, cached: &str) -> Vec<(String, Answer)> {
        vec![
            (format!("{Q} status --porcelain=v1 -z"), ok(status)),
            (format!("{Q} diff --numstat -z"), ok(numstat)),
            (format!("{Q} diff --cached --numstat -z"), ok(cached)),
            (format!("{Q} symbolic-ref --short -q HEAD"), ok("main\n")),
            (format!("{Q} rev-parse --revs-only --symbolic MERGE_HEAD REBASE_HEAD CHERRY_PICK_HEAD"), ok("")),
            (format!("{Q} show HEAD:a.ts"), ok("x\n")),
            (format!("{Q} show HEAD:b.ts"), ok("one\n")),
            (format!("{Q} show HEAD:src/i.ts"), ok("a\nb\n")),
            ("read /r/a.ts".to_owned(), file("x\ny\n")),
            ("read /r/b.ts".to_owned(), file("one\ntwo\n")),
            (format!("{Q} rev-parse --absolute-git-dir"), ok("/r/.git\n")),
        ]
    }

    /// `a.ts` staged, `b.ts` changed.
    fn two() -> Vec<(String, Answer)> {
        repo("M  a.ts\0 M b.ts\0", "1\t0\tb.ts\0", "1\t0\ta.ts\0")
    }

    /// Every queued work run, as the host's `after(0, "work")` would, render by render.
    fn settle(d: &mut Desk<Double>) {
        for _ in 0..20 {
            if d.queued.is_empty() {
                return;
            }
            d.on("work", &Value::Null);
        }
        panic!("the work never settles");
    }

    /// A dialog on `/r`, followed and settled.
    fn open(answers: Vec<(String, Answer)>) -> Desk<Double> {
        let mut d = Desk::with(Double::new(answers));
        d.want = Some("/r".into());
        d.later(Desk::follow);
        settle(&mut d);
        d
    }

    fn tree(d: &Desk<Double>) -> Vec<Element> {
        flatten(&d.view())
    }
    fn props(e: &Element) -> Value {
        e.props.parse().unwrap()
    }
    /// Every text the tree shows: a node's text, else its `text` or `title` prop.
    fn words(d: &Desk<Double>) -> Vec<String> {
        tree(d)
            .iter()
            .filter_map(|e| {
                let p = props(e);
                e.text.clone().or_else(|| p["text"].as_str().map(str::to_owned)).or_else(|| p["title"].as_str().map(str::to_owned))
            })
            .collect()
    }
    fn shows(d: &Desk<Double>, w: &str) -> bool {
        words(d).iter().any(|x| x == w)
    }
    /// The first element of `kind` whose prop `key` is `value`.
    fn find(d: &Desk<Double>, kind: &str, key: &str, value: &str) -> Element {
        tree(d)
            .into_iter()
            .find(|e| e.kind == kind && props(e)[key] == value)
            .unwrap_or_else(|| panic!("no {kind} with {key} = {value}: {:?}", words(d)))
    }
    fn handler(e: &Element, event: &str) -> String {
        e.on.iter().find(|(k, _)| k == event).map(|(_, h)| h.clone()).unwrap_or_else(|| panic!("{e:?} reports no {event}"))
    }
    /// Press the element: its handler with `data`, then the work it queued.
    fn fire(d: &mut Desk<Double>, e: &Element, event: &str, data: Value) {
        d.on(&handler(e, event), &data);
        settle(d);
    }
    /// The git actions run (reads left out): none, in a read-only dialog.
    fn actions(d: &Desk<Double>) -> Vec<String> {
        d.h.ran().into_iter().filter(|a| !a.starts_with("--no-optional-locks")).collect()
    }

    // ── States ──

    #[test]
    fn with_no_session_it_asks_for_one_and_loading_draws_before_the_first_read() {
        let mut d = Desk::with(Double::new(two()));
        assert_eq!(d.fill(), "none");
        assert!(shows(&d, "Open a session to see the changes in its folder."));
        d.want = Some("/r".into());
        d.later(Desk::follow);
        assert_eq!(d.fill(), "loading");
        let l = find(&d, "Loading", "text", "Reading git…");
        assert_eq!(props(&l)["rows"], 6);
        assert_eq!(d.h.count("exec"), 0, "nothing ran before Loading drew");
        settle(&mut d);
        assert_eq!(d.fill(), "list");
    }

    #[test]
    fn a_failed_read_says_why_and_try_again_reads_again() {
        let mut d = open(vec![]);
        assert_eq!(d.fill(), "failed");
        let e = tree(&d).into_iter().find(|e| e.kind == "Empty").unwrap();
        assert_eq!(props(&e)["icon"], "alert");
        let again = find(&d, "Button", "text", "Try again");
        assert_eq!(props(&again)["slot"], "action");
        let before = d.h.count("exec");
        fire(&mut d, &again, "press", Value::Null);
        assert!(d.h.count("exec") > before);
    }

    #[test]
    fn each_opening_is_read_once() {
        let mut d = open(repo("", "", ""));
        assert!(!d.reopened(), "no opening stamped: nothing to read again");
        d.props = json!({ "at": 5 });
        assert!(d.reopened());
        assert!(!d.reopened(), "the same opening is not read twice");
        d.props = json!({ "at": 6, "path": "/r/a.ts" });
        assert!(d.reopened());
    }

    #[test]
    fn a_clean_folder_says_no_changes() {
        let d = open(repo("", "", ""));
        assert_eq!(d.fill(), "clean");
        let e = find(&d, "Empty", "text", "No changes");
        assert_eq!(props(&e)["body"], "The working tree in /r is clean.");
        assert_eq!(props(&e)["icon"], "check-circle");
        assert_eq!(handler(&find(&d, "Button", "text", "Refresh"), "press"), "retry", "the clean state offers a read by hand");
    }

    // ── The list ──

    #[test]
    fn the_head_and_rows_say_what_changed_in_one_tree() {
        let d = open(two());
        assert!(shows(&d, "2 changes"));
        assert!(shows(&d, "+2 ") && shows(&d, "−0"), "the sums in the head");
        let seg = find(&d, "Seg", "label", "List layout");
        assert_eq!(props(&seg)["value"], "tree");
        assert_eq!(handler(&seg, "change"), "list");
        let a = find(&d, "TreeRow", "label", "a.ts");
        assert_eq!(props(&a)["git"], json!({ "state": "modified", "add": 1, "del": 0 }));
        assert_eq!(props(&a)["plainName"], true);
        assert_eq!(props(&a)["selected"], true, "the first file is picked");
        assert_eq!(handler(&a, "press"), "row:a.ts");
    }

    #[test]
    fn a_file_staged_and_unstaged_is_one_row_with_both_counts() {
        let d = open(repo("MM a.ts\0", "3\t1\ta.ts\0", "1\t0\ta.ts\0"));
        assert!(shows(&d, "1 change"));
        let rows: Vec<_> = tree(&d).into_iter().filter(|e| e.kind == "TreeRow").collect();
        assert_eq!(rows.len(), 1, "one row");
        assert_eq!(props(&rows[0])["git"], json!({ "state": "modified", "add": 4, "del": 1 }));
    }

    #[test]
    fn the_dialog_only_shows_the_changes() {
        let mut d = open(two());
        let t = tree(&d);
        assert!(!t.iter().any(|e| e.kind == "Check"), "no checkbox");
        assert!(!t.iter().any(|e| props(e)["check"].is_string()), "no row carries a box");
        assert!(!t.iter().any(|e| props(e)["accessibilityLabel"] == "Commit message"), "no commit box");
        assert!(!t.iter().any(|e| props(e)["label"] == "More git"), "no ⋯ menu");
        assert!(!t.iter().any(|e| e.kind == "IconButton" && props(e)["icon"] == "trash"), "no discard button");
        for w in [
            "Stage all", "Unstage all", "Commit 1 staged", "Stage", "Unstage", "Staged", "Unstaged", "STAGED", "UNSTAGED",
            "Conflicts", "CONFLICTS", "Continue", "Abort",
        ] {
            assert!(!shows(&d, w), "{w}");
        }
        // The shell's commit and push keys open the dialog and do no more.
        d.on("command:commit", &Value::Null);
        d.on("command:push", &Value::Null);
        settle(&mut d);
        assert!(actions(&d).is_empty());
    }

    #[test]
    fn a_press_only_picks_and_the_button_opens_the_file() {
        let mut d = open(two());
        let b = find(&d, "TreeRow", "label", "b.ts");
        fire(&mut d, &b, "press", Value::Null);
        fire(&mut d, &b, "press", Value::Null);
        assert!(!d.h.calls().iter().any(|c| c.f == "run" && c.args[0] == "open-file"), "a second press opens nothing");
        let open = find(&d, "IconButton", "icon", "external");
        assert_eq!(props(&open)["title"], "Open in a tab");
        assert_eq!(handler(&open, "press"), "open-tab");
    }

    #[test]
    fn a_folder_row_holds_its_files_and_flat_names_each_with_its_folder() {
        let mut d = open(repo(" M src/x.ts\0 M src/y.ts\0", "", ""));
        let dir = find(&d, "TreeRow", "label", "src");
        assert_eq!(props(&dir)["git"], json!({ "state": "modified", "count": 2 }));
        fire(&mut d, &dir, "press", Value::Null);
        assert!(!tree(&d).iter().any(|e| props(e)["label"] == "x.ts"), "folded");
        let seg = find(&d, "Seg", "label", "List layout");
        fire(&mut d, &seg, "change", json!("flat"));
        assert_eq!(d.form(), ListForm::Flat);
        assert_eq!(props(&find(&d, "TreeRow", "label", "x.ts"))["hint"], "src");
        // Natively set_setting is refused: the pick holds and the refusal is said.
        assert!(d.h.calls().iter().any(|c| c.f == "notify" && c.args[0].starts_with("Flat holds until Changes closes")));
    }

    // ── The diff ──

    #[test]
    fn the_diff_pane_draws_the_file_against_head() {
        let mut d = open(two());
        let b = find(&d, "TreeRow", "label", "b.ts");
        d.on(&handler(&b, "press"), &Value::Null);
        assert!(tree(&d).iter().any(|e| e.kind == "Loading" && props(e)["text"] == "Reading the change…"));
        settle(&mut d);
        let v = tree(&d).into_iter().find(|e| e.kind == "DiffView").unwrap();
        let p = props(&v);
        assert_eq!((p["oldValue"].as_str(), p["newValue"].as_str()), (Some("one\n"), Some("one\ntwo\n")));
        assert_eq!((p["layout"].as_str(), p["language"].as_str(), p["fontSize"].as_u64()), (Some("unified"), Some("b.ts"), Some(13)));
        let split = find(&d, "Seg", "label", "Diff layout");
        fire(&mut d, &split, "change", json!("split"));
        assert_eq!(props(&tree(&d).into_iter().find(|e| e.kind == "DiffView").unwrap())["layout"], "split");
    }

    #[test]
    fn a_new_file_shows_all_lines_added() {
        let mut a = repo("?? n.ts\0", "", "");
        a.push(("read /r/n.ts".to_owned(), file("l1\nl2\n")));
        let d = open(a);
        let v = tree(&d).into_iter().find(|e| e.kind == "DiffView").unwrap();
        assert_eq!((props(&v)["oldValue"].as_str(), props(&v)["newValue"].as_str()), (Some(""), Some("l1\nl2\n")));
    }

    #[test]
    fn a_conflicted_file_is_a_row_with_a_u_and_its_markers() {
        let mut a = repo("UU src/i.ts\0", "", "");
        a.push(("read /r/src/i.ts".into(), file("a\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> main\nb\n")));
        let d = open(a);
        let row = find(&d, "TreeRow", "label", "i.ts");
        assert_eq!(props(&row)["git"]["state"], "conflicted");
        assert!(shows(&d, "U"));
        let v = tree(&d).into_iter().find(|e| e.kind == "DiffView").unwrap();
        assert!(props(&v)["newValue"].as_str().unwrap().contains("<<<<<<< HEAD"));
        assert!(!shows(&d, "Take ours") && !shows(&d, "Mark resolved"));
    }

    #[test]
    fn a_large_diff_is_folded_and_a_binary_one_has_no_preview() {
        let mut d = open(repo(" M big.json\0 M logo.png\0", "4210\t3987\tbig.json\0-\t-\tlogo.png\0", ""));
        find(&d, "Empty", "text", "Large diff: 8,197 lines changed");
        assert!(!d.h.calls().iter().any(|c| c.f == "read"), "a folded diff is never read");
        let logo = find(&d, "TreeRow", "label", "logo.png");
        d.h.set(&format!("{Q} show HEAD:logo.png"), ok("\0PNG"));
        d.h.set("read /r/logo.png", file("\0PNG2"));
        fire(&mut d, &logo, "press", Value::Null);
        let e = find(&d, "Empty", "text", "Binary file: no preview");
        assert_eq!(props(&e)["body"], "logo.png");
    }
}
