//! The Changes dialog on the desktop (the board's `changes-dialog`; the shell draws its frame and title row), in Rust:
//! the port of `../changes/views/desktop.tsx`, the same parts of `@getorrery/app/ui` by name, the same props, words,
//! sizes and order. Left: "N changes +a −b", the Tree / Flat switch, ⋯, then CONFLICTS, STAGED and UNSTAGED with
//! their checkboxes and the commit box. Right: the picked file's change (Unified or Side by side) with its hunks, or a
//! conflicted file's sides. Modals: More git, the upstream ask, Branches, Stashes, the pull request, the confirm.
//!
//! A view's calls block, so an action draws its busy notice first: the press sets it and queues the work for
//! [`orrery_view::after`]`(0, "work")`, which runs after that render. `lib.rs` forwards every event to [`Desk::on`].

use crate::changes::{
    Branch, CheckState, Done, FileChange, Kind, ListForm, Patch, Pending, Phase, Problem, Row, Sides, Stash,
    apply_hunk, box_of, branch_problem, commit, commit_problem, create_branch, delete_branch, desk_rows, discard,
    discard_all, fetch, file_box, grouped, hunk_place, list_of, load_branches, load_patch, load_sides, load_stashes,
    moved, open_file, pending_text, phase, pull, push, rename_branch, stage, stage_all, stash_apply, stash_drop, stash_save,
    sums, switch_to, toggle_upstream, too_large, under, unstage, unstage_all, upstream_text, HunkAction,
};
use crate::conflicts::{
    At, Base, ConflictText, Landed, OpKind, Operation, Side, Take, abort_op, ask_agent, continue_op, continue_problem,
    default_base, has_hunks, load_operation, mark_resolved, operation_text, parse_conflicts, read_conflict,
    resolve_prompt, take_hunk, take_side, update_from, update_problem, write_conflict, UpdateHow,
};
use crate::controller::{Controller, Host, Live, handed_change};
use crate::pr::{PrForm, open_on_github};
use orrery_view::{Node, Outcome, Value, el, json, scroll, text, token, view};
use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

type Work<H> = Box<dyn FnOnce(&mut Desk<H>)>;

/// The file shown on the right: which group, and git's path.
#[derive(Clone, Debug, PartialEq)]
struct Pick {
    staged: bool,
    path: String,
}

/// A destructive action, asked first.
struct Confirm<H: Host + 'static> {
    title: String,
    text: String,
    yes: String,
    run: Work<H>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Sheet {
    #[default]
    None,
    More,
    Upstream,
    Branches,
    Stashes,
}

/// The dialog. `H` is the seam to everything outside the view: [`Live`] in the app, a double in the tests.
pub struct Desk<H: Host + 'static = Live> {
    h: H,
    g: Controller,
    /// What runs now (`Pushing…`); empty when idle. One action at a time: a press meanwhile does nothing.
    busy: String,
    /// Work to run once the render that shows its busy state has drawn (`after(0, "work")`).
    queued: Vec<Work<H>>,
    /// The focused session's folder; the controller follows it on the next `work`, so Loading draws first.
    want: Option<String>,
    agent: Option<orrery_view::Agent>,
    /// What the shell opened the dialog with: `{ path, at }` from Files.
    props: Value,
    settings: Value,
    /// The last hand-over picked (`at`): each once.
    handed: f64,
    pick: Option<Pick>,
    /// `None`: not read yet (Loading), or folded.
    sides: Option<Result<Sides, Problem>>,
    patch: Option<Patch>,
    /// Large diffs the person asked to see anyway (`staged:path`).
    shown: HashSet<String>,
    op: Option<Operation>,
    conf: Option<Result<ConflictText, Problem>>,
    merge_msg: String,
    base: Option<Base>,
    renaming: String,
    rename_to: String,
    /// Tree or Flat as picked on the switch; `None`: the setting's.
    list: Option<ListForm>,
    folded_s: HashSet<String>,
    folded_u: HashSet<String>,
    split: bool,
    message: String,
    amend: bool,
    confirm: Option<Confirm<H>>,
    sheet: Sheet,
    branches: Option<Vec<Branch>>,
    stashes: Option<Vec<Stash>>,
    new_branch: String,
    stash_note: String,
    sheet_problem: String,
    pr: PrForm,
    /// The pull request's `Reading…`, `Pushing…`, `Creating…`.
    pr_busy: Option<&'static str>,
}

impl Default for Desk<Live> {
    fn default() -> Self {
        Desk::new()
    }
}

impl Desk<Live> {
    /// Binds `r`, `t`, `esc`, the shell's `commit` and `push`, the 1 s tick the watch settles on, and reads the app's
    /// state (the focused session, the props, the settings).
    pub fn new() -> Self {
        for k in ["r", "t", "escape"] {
            orrery_view::bind_key(k);
        }
        orrery_view::command("commit");
        orrery_view::command("push");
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
fn button(label: impl Into<String>) -> Node {
    el("Button").prop("text", label.into())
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
fn modal(title: impl Into<String>, width: u32, close: &str) -> Node {
    el("Modal").prop("title", title.into()).prop("width", width).on("close", close)
}
/// `+a −b` in the add and delete colours, mono. shortcut: two Texts in a row, not spans of one Text (nested Text
/// through the tree's `Each` is not drawn inline); the same words, sizes and colours.
fn add_del(add: u64, del: u64, size: u32) -> Node {
    view()
        .style(json!({ "flexDirection": "row" }))
        .child(txt(format!("+{add} "), json!({ "fontFamily": token("mono"), "fontSize": size, "color": token("ok") })))
        .child(txt(format!("−{del}"), json!({ "fontFamily": token("mono"), "fontSize": size, "color": token("er") })))
}
/// A group's count in its chip.
fn chip(n: usize) -> Node {
    view()
        .style(json!({ "height": 16, "minWidth": 16, "paddingHorizontal": 5, "borderRadius": 8, "alignItems": "center", "justifyContent": "center", "backgroundColor": token("chip") }))
        .child(txt(n.to_string(), json!({ "fontFamily": token("mono"), "fontSize": 11, "color": token("d2") })))
}

/// The kit's `strongest`: a folder's state from what it holds, in `VCS`'s order.
fn strongest<'a>(states: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    const ORDER: [&str; 7] = ["conflicted", "modified", "renamed", "added", "deleted", "untracked", "ignored"];
    states.filter_map(|s| ORDER.iter().position(|o| *o == s)).min().map(|i| ORDER[i])
}

/// The kit's `VCS_LETTER`.
fn letter(state: &str) -> &'static str {
    match state {
        "conflicted" => "U",
        "modified" => "M",
        "renamed" => "R",
        "added" => "A",
        "deleted" => "D",
        "untracked" => "?",
        _ => "!",
    }
}

fn is_conflict(c: &FileChange) -> bool {
    matches!(c.entry.kind, Kind::Conflict(_))
}

fn counts(c: &FileChange) -> (u64, u64) {
    sums(std::slice::from_ref(c))
}

impl<H: Host + 'static> Desk<H> {
    fn with(h: H) -> Self {
        Desk {
            h,
            g: Controller::new(true),
            busy: String::new(),
            queued: Vec::new(),
            want: None,
            agent: None,
            props: json!({}),
            settings: json!({}),
            handed: 0.0,
            pick: None,
            sides: None,
            patch: None,
            shown: HashSet::new(),
            op: None,
            conf: None,
            merge_msg: String::new(),
            base: None,
            renaming: String::new(),
            rename_to: String::new(),
            list: None,
            folded_s: HashSet::new(),
            folded_u: HashSet::new(),
            split: false,
            message: String::new(),
            amend: false,
            confirm: None,
            sheet: Sheet::None,
            branches: None,
            stashes: None,
            new_branch: String::new(),
            stash_note: String::new(),
            sheet_problem: String::new(),
            pr: PrForm::default(),
            pr_busy: None,
        }
    }

    // ── Events ──────────────────────────────────────────────────────────────────────────────────────────────────

    /// One event: a handler of the tree, `key:<chord>`, `command:<name>`, `watch:<id>`, `state`, `tick`, `work`.
    pub fn on(&mut self, event: &str, data: &Value) {
        let s = data.as_str().unwrap_or_default().to_owned();
        let on = data.as_bool().unwrap_or(false);
        let (verb, rest) = event.split_once(':').unwrap_or((event, ""));
        // `s:<path>` / `u:<path>`: the group and the rest.
        let group = || rest.split_once(':').map(|(g, p)| (g == "s", p.to_owned()));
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
                "escape" => self.escape(),
                _ => {}
            },
            "command" => match rest {
                "commit" => self.do_commit(),
                "push" => self.do_push(),
                _ => {}
            },
            "retry" => self.refresh(),
            "problem-close" => self.g.problem = None,
            "list" => self.pick_list(if s == "flat" { ListForm::Flat } else { ListForm::Tree }),
            "more" => self.open_more(),
            "all" => self.do_all(rest == "s"),
            "row" => {
                if let Some((staged, path)) = group() {
                    self.press(staged, &path);
                }
            }
            "box" => {
                if let Some((staged, path)) = group() {
                    self.check(staged, vec![path]);
                }
            }
            "fold" => {
                if let Some((staged, key)) = group() {
                    let f = if staged { &mut self.folded_s } else { &mut self.folded_u };
                    if !f.remove(&key) {
                        f.insert(key);
                    }
                }
            }
            "dirbox" => {
                if let Some((staged, key)) = group() {
                    let paths = under(&self.files(staged), &key).iter().map(|c| c.entry.path.clone()).collect();
                    self.check(staged, paths);
                }
            }
            "conflict" => self.press(false, rest),
            "agent" => self.ask_the_agent(),
            "merge-msg" => self.merge_msg = s,
            "continue" => self.go_on(),
            "abort" => self.abort(),
            "take" => self.take_whole(if rest == "ours" { Side::Ours } else { Side::Theirs }),
            "resolved" => self.resolved(),
            "open-tab" => self.open_tab(),
            "hunk-take" => {
                if let Some((i, how)) = rest.split_once(':') {
                    let how = match how {
                        "ours" => Take::Ours,
                        "theirs" => Take::Theirs,
                        _ => Take::Both,
                    };
                    self.take_one(i.parse().unwrap_or(usize::MAX), how);
                }
            }
            "discard-file" => self.discard_one(),
            "split" => self.split = s == "split",
            "show-anyway" => {
                if let Some(p) = self.pick.clone() {
                    self.shown.insert(format!("{}:{}", p.staged, p.path));
                    self.choose(p);
                }
            }
            "sides-retry" => {
                if let Some(p) = self.pick.clone() {
                    self.choose(p);
                }
            }
            "hunk" => {
                if let Some((i, how)) = rest.split_once(':') {
                    let how = match how {
                        "stage" => HunkAction::Stage,
                        "unstage" => HunkAction::Unstage,
                        _ => HunkAction::Discard,
                    };
                    self.hunk(i.parse().unwrap_or(usize::MAX), how);
                }
            }
            "message" => self.message = s,
            "branches" => self.open_sheet(Sheet::Branches),
            "pull" => {
                if !self.blocked() {
                    self.act("Pulling…", |h, d| pull(h, d), Some("Pulled.".into()), |_, _| {});
                }
            }
            "push" => self.do_push(),
            "commit" => self.do_commit(),
            "sheet-close" => self.sheet = Sheet::None,
            "amend" => self.amend = on,
            "fetch" => {
                self.sheet = Sheet::None;
                self.act("Fetching…", |h, d| fetch(h, d), Some("Fetched.".into()), |_, _| {});
            }
            "stashes" => self.open_sheet(Sheet::Stashes),
            "pr" => {
                self.sheet = Sheet::None;
                self.pr_start();
            }
            "merge-base" => {
                self.sheet = Sheet::None;
                self.update(UpdateHow::Merge);
            }
            "rebase-base" => {
                self.sheet = Sheet::None;
                self.update(UpdateHow::Rebase);
            }
            "discard-all" => {
                self.sheet = Sheet::None;
                self.ask(Confirm {
                    title: "Discard every change?".into(),
                    text: "Every change goes back to the last commit, staged ones and new files too. This cannot be undone.".into(),
                    yes: "Discard all".into(),
                    run: Box::new(|d| {
                        d.act("Discarding everything…", |h, dir| discard_all(h, dir), Some("Discarded every change.".into()), |_, _| {})
                    }),
                });
            }
            "push-track" => {
                self.sheet = Sheet::None;
                self.push_now(true);
            }
            "new-branch" => self.new_branch = s,
            "create" => self.create(),
            "branch" => self.switch(rest),
            "upstream" => self.upstream(rest),
            "rename" => {
                self.sheet_problem.clear();
                self.rename_to = rest.to_owned();
                self.renaming = rest.to_owned();
            }
            "rename-to" => self.rename_to = s,
            "rename-go" => self.rename(rest),
            "rename-cancel" => self.renaming.clear(),
            "delete" => self.remove(rest),
            "stash-note" => self.stash_note = s,
            "stash" => self.stash(),
            "apply" => {
                let r = rest.to_owned();
                if !self.blocked() {
                    let done = format!("Applied {r}.");
                    self.act("Applying the stash…", move |h, d| stash_apply(h, d, &r), Some(done), |d, _| d.sheet = Sheet::None);
                }
            }
            "drop" => self.drop_stash(rest),
            "pr-close" => self.pr.close(),
            "pr-web" => {
                let n = self.pr.created.as_ref().or(self.pr.info.as_ref().and_then(|i| i.existing.as_ref())).map(|o| o.number);
                if let (Some(n), Some(c)) = (n, self.g.cwd().map(str::to_owned))
                    && let Err(p) = open_on_github(&self.h, &c, n)
                {
                    self.pr.problem = Some(p);
                }
            }
            "pr-not-now" => self.pr.asking = false,
            "pr-push" => {
                if self.pr_busy.is_none() {
                    self.pr_busy = Some("Pushing…");
                    self.later(|d| {
                        let c = d.g.cwd().map(str::to_owned);
                        d.pr.push(&d.h, c.as_deref());
                        d.pr_busy = None;
                    });
                }
            }
            "pr-create" => {
                if self.pr.ready() && self.pr_busy.is_none() {
                    self.pr_busy = Some("Creating…");
                    self.later(|d| {
                        let c = d.g.cwd().map(str::to_owned);
                        d.pr.create(&d.h, c.as_deref());
                        d.pr_busy = None;
                    });
                }
            }
            "pr-base" => {
                self.later(move |d| {
                    let c = d.g.cwd().map(str::to_owned);
                    d.pr.pick(&d.h, c.as_deref(), &s);
                });
            }
            "pr-title" => self.pr.title = s,
            "pr-body" => self.pr.body = s,
            "pr-draft" => self.pr.draft = on,
            "confirm-cancel" => self.confirm = None,
            "confirm-yes" => {
                if let Some(c) = self.confirm.take() {
                    (c.run)(self);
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
        self.agent = s.focused.clone();
        let cwd = s.focused.as_ref().map(|a| a.cwd.clone()).filter(|c| !c.is_empty());
        if cwd != self.want {
            self.want = cwd;
            self.later(Self::follow);
        } else if self.pick_default() {
            // A file handed over again: picked above.
        }
    }

    fn follow(&mut self) {
        let want = self.want.clone();
        if self.g.follow(&self.h, want.as_deref()) {
            self.pick = None;
            self.sides = None;
            self.patch = None;
            self.conf = None;
            self.op = None;
            self.base = None;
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

    /// After every read: the operation, then the pick (a new one reads its sides after the next render) or its sides.
    fn after_read(&mut self) {
        self.read_op();
        if !self.pick_default() {
            self.read_sides();
        }
    }

    /// Run one action: `label` shows while it runs (drawn before it starts), `done` is said when it worked, then the
    /// folder is read again and `then` hears whether it worked.
    fn act(
        &mut self,
        label: impl Into<String>,
        f: impl FnOnce(&H, &str) -> Done + 'static,
        done: Option<String>,
        then: impl FnOnce(&mut Self, bool) + 'static,
    ) {
        if !self.busy.is_empty() || self.g.cwd().is_none() {
            return;
        }
        self.busy = label.into();
        self.g.problem = None;
        self.later(move |d| {
            let ok = d.g.run(&d.h, f, done.as_deref());
            d.busy.clear();
            // The list is drawn first; the operation and the picked file's sides are read after that render (each
            // read is a git run: reading them here held the list back ~5 runs, as the TS view never did).
            let pick = d.pick.clone();
            then(d, ok);
            if d.pick == pick {
                d.later(Self::after_read);
            } else {
                // `choose` already reads the new pick's sides.
                d.later(Self::read_op);
            }
        });
    }

    /// An action that may stop on conflicts: said so, and they show under Conflicts.
    fn landing(&mut self, label: impl Into<String>, f: impl FnOnce(&H, &str) -> Landed + 'static, done: String) {
        let hit = Rc::new(Cell::new(false));
        let seen = Rc::clone(&hit);
        self.act(
            label,
            move |h, d| f(h, d).map(|c| seen.set(c)),
            None,
            move |d, ok| {
                if ok {
                    let words = if hit.get() { "It stopped on conflicts: resolve them under Conflicts, then Continue." } else { &done };
                    d.h.notify(words);
                }
            },
        );
    }

    // ── What is picked ──────────────────────────────────────────────────────────────────────────────────────────

    fn files(&self, staged: bool) -> Vec<FileChange> {
        let c = self.g.changes();
        if staged { c.staged.clone() } else { c.unstaged.iter().filter(|c| !is_conflict(c)).cloned().collect() }
    }

    fn picked(&self) -> Option<&FileChange> {
        let p = self.pick.as_ref()?;
        let c = self.g.changes();
        let list = if p.staged { &c.staged } else { &c.unstaged };
        list.iter().find(|c| c.entry.path == p.path)
    }

    /// A large change not asked for yet: drawn folded, its sides never read.
    fn is_folded(&self, p: &Pick) -> bool {
        self.picked().is_some_and(|c| too_large(c) && !self.shown.contains(&format!("{}:{}", p.staged, p.path)))
    }

    fn conflicts(&self) -> Vec<&FileChange> {
        self.g.changes().unstaged.iter().filter(|c| is_conflict(c)).collect()
    }

    /// Read only while something is half done or in conflict: a quiet folder costs no extra git.
    fn read_op(&mut self) {
        let Some(dir) = self.g.cwd().map(str::to_owned) else { return };
        let p = self.g.pending();
        if !p.is_some() && self.conflicts().is_empty() {
            self.op = None;
            return;
        }
        let branch = self.g.changes().branch.clone();
        let kind = match p {
            Pending::Merge => Some(OpKind::Merge),
            Pending::Rebase => Some(OpKind::Rebase),
            Pending::CherryPick => Some(OpKind::CherryPick),
            Pending::None => None,
        };
        self.op = load_operation(&self.h, &dir, &branch).or_else(|| {
            kind.map(|kind| Operation { kind, into: branch, from: String::new(), step: None, total: None })
        });
    }

    fn read_sides(&mut self) {
        let Some(dir) = self.g.cwd().map(str::to_owned) else { return };
        let (Some(c), Some(p)) = (self.picked().cloned(), self.pick.clone()) else {
            self.sides = None;
            return;
        };
        if is_conflict(&c) {
            self.conf = Some(read_conflict(&self.h, &dir, &c.entry.path));
            return;
        }
        if self.is_folded(&p) {
            self.sides = None;
            return;
        }
        let s = load_sides(&self.h, &dir, &c, p.staged);
        let hp = if s.is_ok() { load_patch(&self.h, &dir, &c, p.staged).ok() } else { None };
        // The same texts again (a read after a change elsewhere) keep the drawn diff.
        if self.sides.as_ref() != Some(&s) {
            self.sides = Some(s);
        }
        if self.patch != hp {
            self.patch = hp;
        }
    }

    /// Pick `p`; its sides are read after the render that shows Loading.
    fn choose(&mut self, p: Pick) {
        self.pick = Some(p);
        self.sides = None;
        self.patch = None;
        self.conf = None;
        self.later(Self::read_sides);
    }

    /// A file handed over (`{ path, at }`) is picked once its change is listed, each hand-over once; with none, the
    /// first file is, so the right side is never empty. Answers whether it picked.
    fn pick_default(&mut self) -> bool {
        let at = self.props.get("at").and_then(Value::as_f64).unwrap_or(0.0);
        let path = self.props.get("path").and_then(Value::as_str).unwrap_or_default().to_owned();
        let all = self.g.changes();
        let mut next = None;
        let mut took = false;
        if !path.is_empty() && at != self.handed {
            next = handed_change(all, &path).map(|h| Pick { staged: h.staged, path: h.path });
            took = next.is_some();
        }
        if next.is_none() && self.picked().is_none() {
            let clash = all.unstaged.iter().find(|c| is_conflict(c));
            next = match (clash, all.staged.first(), all.unstaged.first()) {
                (Some(c), _, _) => Some(Pick { staged: false, path: c.entry.path.clone() }),
                (None, Some(c), _) => Some(Pick { staged: true, path: c.entry.path.clone() }),
                (None, None, Some(c)) => Some(Pick { staged: false, path: c.entry.path.clone() }),
                _ => None,
            };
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

    fn press(&mut self, staged: bool, path: &str) {
        let Some(dir) = self.g.cwd().map(str::to_owned) else { return };
        let p = Pick { staged, path: path.to_owned() };
        if self.pick.as_ref() != Some(&p) {
            return self.choose(p);
        }
        if let Some(c) = self.picked().cloned()
            && let Some(why) = open_file(&self.h, &dir, &c)
        {
            self.h.notify(&why);
        }
    }

    /// A box pressed: the files it holds staged (from Unstaged) or unstaged (from Staged); the pick follows its file.
    fn check(&mut self, staged: bool, paths: Vec<String>) {
        if paths.is_empty() {
            return;
        }
        // The files move at once; git's answer, read after the action, puts right anything it did otherwise.
        if self.busy.is_empty() && self.g.cwd().is_some() {
            let m = moved(self.g.changes(), &paths, !staged);
            self.g.show(m);
        }
        let ps = paths.clone();
        let f = move |h: &H, d: &str| {
            let refs: Vec<&str> = ps.iter().map(String::as_str).collect();
            if staged { unstage(h, d, &refs) } else { stage(h, d, &refs) }
        };
        self.act(if staged { "Unstaging…" } else { "Staging…" }, f, None, move |d, ok| {
            if let Some(p) = d.pick.clone()
                && ok
                && p.staged == staged
                && paths.contains(&p.path)
            {
                d.choose(Pick { staged: !staged, path: p.path });
            }
        });
    }

    fn do_all(&mut self, staged: bool) {
        let label = if staged { "Unstaging everything…" } else { "Staging everything…" };
        self.act(label, move |h, d| if staged { unstage_all(h, d) } else { stage_all(h, d) }, None, |_, _| {});
    }

    /// A destructive action is off while a merge or rebase is half done: the reason shows instead.
    fn blocked(&mut self) -> bool {
        match pending_text(self.g.pending()) {
            Some(p) => {
                self.g.problem = Some(p);
                true
            }
            None => false,
        }
    }

    fn ask(&mut self, c: Confirm<H>) {
        if !self.blocked() {
            self.confirm = Some(c);
        }
    }

    fn discard_one(&mut self) {
        let Some(c) = self.picked().cloned() else { return };
        let path = c.entry.path.clone();
        let new = c.entry.kind == Kind::Untracked;
        self.ask(Confirm {
            title: if new { "Delete this file?" } else { "Discard these changes?" }.into(),
            text: if new {
                format!("{path} is not in git: deleting it cannot be undone.")
            } else {
                format!("The changes to {path} that are not staged go back to the last staged state. This cannot be undone.")
            },
            yes: if new { "Delete" } else { "Discard" }.into(),
            run: Box::new(move |d| d.act("Discarding…", move |h, dir| discard(h, dir, &c), Some(format!("Discarded {path}")), |_, _| {})),
        });
    }

    fn hunk(&mut self, i: usize, how: HunkAction) {
        let Some(p) = self.patch.clone().filter(|p| i < p.hunks.len()) else { return };
        let place = hunk_place(&p.hunks[i][0]);
        let label = match how {
            HunkAction::Discard => "Discarding the hunk…",
            HunkAction::Stage => "Staging the hunk…",
            HunkAction::Unstage => "Unstaging the hunk…",
        };
        let go: Work<H> = Box::new(move |d| d.act(label, move |h, dir| apply_hunk(h, dir, &p, i, how), None, |_, _| {}));
        if how != HunkAction::Discard {
            return go(self);
        }
        self.ask(Confirm {
            title: "Discard this hunk?".into(),
            text: format!("The change at {place} goes back to the staged state. This cannot be undone."),
            yes: "Discard".into(),
            run: go,
        });
    }

    fn ask_the_agent(&mut self) {
        let Some(a) = self.agent.clone() else { return };
        let files: Vec<String> = self.conflicts().iter().map(|c| c.entry.path.clone()).collect();
        let refs: Vec<&str> = files.iter().map(String::as_str).collect();
        let prompt = resolve_prompt(self.op.as_ref(), &refs);
        self.act("Asking the agent…", move |h, _| ask_agent(h, &a.id, &prompt), Some(format!("Sent to {}.", a.name)), |_, _| {});
    }

    fn take_whole(&mut self, side: Side) {
        let Some(c) = self.picked().cloned() else { return };
        let label = if side == Side::Ours { "Taking ours…" } else { "Taking theirs…" };
        self.act(label, move |h, d| take_side(h, d, &c, side), None, |_, _| {});
    }

    fn resolved(&mut self) {
        let Some(c) = self.picked().cloned() else { return };
        let done = format!("{} is resolved.", c.entry.path);
        self.act("Marking resolved…", move |h, d| mark_resolved(h, d, &c), Some(done), |_, _| {});
    }

    fn open_tab(&mut self) {
        let (Some(dir), Some(c)) = (self.g.cwd().map(str::to_owned), self.picked().cloned()) else { return };
        if let Some(why) = open_file(&self.h, &dir, &c) {
            self.h.notify(&why);
        }
    }

    fn take_one(&mut self, i: usize, how: Take) {
        let (Some(Ok(r)), Some(c)) = (&self.conf, self.picked()) else { return };
        let parsed = match parse_conflicts(&r.text) {
            Ok(p) => p,
            Err(p) => {
                self.g.problem = Some(p);
                return;
            }
        };
        if i >= parsed.hunks.len() {
            return;
        }
        let text = take_hunk(&parsed, i, how);
        let path = c.entry.path.clone();
        let word = match how {
            Take::Ours => "ours",
            Take::Theirs => "theirs",
            Take::Both => "both",
        };
        let written = text.clone();
        self.act(format!("Taking {word}…"), move |h, d| write_conflict(h, d, &path, &written), None, move |d, ok| {
            if ok {
                d.conf = Some(Ok(ConflictText { text, binary: false }));
            }
        });
    }

    fn go_on(&mut self) {
        let Some(o) = self.op.clone() else { return };
        if let Some(why) = continue_problem(self.conflicts().len()) {
            self.g.problem = Some(why);
            return;
        }
        let msg = std::mem::take(&mut self.merge_msg);
        let done = match o.kind {
            OpKind::Merge => "Merged.",
            OpKind::Rebase => "Rebased.",
            OpKind::CherryPick => "Cherry-picked.",
        };
        self.landing("Continuing…", move |h, d| continue_op(h, d, o.kind, &msg), done.into());
    }

    fn abort(&mut self) {
        let Some(o) = self.op.clone() else { return };
        let kind = o.kind.as_str();
        self.confirm = Some(Confirm {
            title: format!("Abort the {kind}?"),
            text: format!(
                "{} stops, and the branch goes back to where it was before it began: what you resolved is lost.",
                operation_text(&o)
            ),
            yes: format!("Abort {kind}"),
            run: Box::new(move |d| {
                d.act("Aborting…", move |h, dir| abort_op(h, dir, o.kind), Some(format!("Aborted the {kind}.")), |_, _| {})
            }),
        });
    }

    fn update(&mut self, how: UpdateHow) {
        let Some(b) = self.base.clone() else {
            self.g.problem = Some(Problem::new(
                "No default branch was found.",
                "Fetch, or add a remote with a main or master branch, then try again.",
            ));
            return;
        };
        let c = self.g.changes();
        let at = At {
            branch: c.branch.clone(),
            detached: c.detached,
            dirty: !c.staged.is_empty() || c.unstaged.iter().any(|x| x.entry.kind != Kind::Untracked),
            pending: self.g.pending(),
        };
        if let Some(why) = update_problem(how, &b, &at) {
            self.g.problem = Some(why);
            return;
        }
        let branch = at.branch;
        let (label, done) = match how {
            UpdateHow::Merge => (format!("Merging {}…", b.reference), format!("Merged {} into {branch}.", b.reference)),
            UpdateHow::Rebase => (format!("Rebasing onto {}…", b.reference), format!("Rebased {branch} onto {}.", b.reference)),
        };
        self.landing(label, move |h, d| update_from(h, d, how, &b), done);
    }

    fn open_more(&mut self) {
        self.sheet = Sheet::More;
        self.later(|d| {
            if let Some(dir) = d.g.cwd().map(str::to_owned) {
                d.base = default_base(&d.h, &dir);
            }
        });
    }

    fn do_commit(&mut self) {
        let c = self.g.changes();
        let (n, branch) = (c.staged.len(), c.branch.clone());
        if let Some(why) = commit_problem(&self.message, n, self.amend, self.g.pending()) {
            self.g.problem = Some(why);
            return;
        }
        let (a, msg) = (self.amend, self.message.clone());
        let done = if a { "Amended the last commit.".to_owned() } else { format!("Committed on {branch}.") };
        self.act(if a { "Amending…" } else { "Committing…" }, move |h, d| commit(h, d, &msg, a), Some(done), |d, ok| {
            if ok {
                d.message.clear();
                d.amend = false;
            }
        });
    }

    fn do_push(&mut self) {
        if self.g.needs_upstream() {
            self.sheet = Sheet::Upstream;
            return;
        }
        self.push_now(false);
    }

    fn push_now(&mut self, set_upstream: bool) {
        let c = self.g.changes();
        let (branch, detached) = (c.branch.clone(), c.detached);
        let done = format!("Pushed {branch}.");
        self.act("Pushing…", move |h, d| push(h, d, &branch, set_upstream, detached), Some(done), |_, _| {});
    }

    fn open_sheet(&mut self, which: Sheet) {
        if self.g.cwd().is_none() {
            return;
        }
        self.sheet_problem.clear();
        self.sheet = which;
        if which == Sheet::Branches {
            self.branches = None;
        } else {
            self.stashes = None;
        }
        self.later(move |d| {
            let Some(dir) = d.g.cwd().map(str::to_owned) else { return };
            if which == Sheet::Branches {
                match load_branches(&d.h, &dir) {
                    Ok(b) => d.branches = Some(b),
                    Err(p) => d.sheet_problem = format!("{} {}", p.why, p.fix),
                }
            } else {
                match load_stashes(&d.h, &dir) {
                    Ok(s) => d.stashes = Some(s),
                    Err(p) => d.sheet_problem = format!("{} {}", p.why, p.fix),
                }
            }
        });
    }

    fn branch(&self, name: &str) -> Option<Branch> {
        self.branches.as_ref()?.iter().find(|b| b.name == name).cloned()
    }

    fn create(&mut self) {
        if let Some(why) = branch_problem(&self.new_branch, self.branches.as_deref().unwrap_or_default()) {
            self.sheet_problem = format!("{} {}", why.why, why.fix);
            return;
        }
        let name = self.new_branch.trim().to_owned();
        self.sheet = Sheet::None;
        self.new_branch.clear();
        let done = format!("On {name}.");
        self.act(format!("Creating {name}…"), move |h, d| create_branch(h, d, &name), Some(done), |_, _| {});
    }

    fn switch(&mut self, name: &str) {
        let Some(b) = self.branch(name) else { return };
        if b.current || self.blocked() {
            return;
        }
        self.sheet = Sheet::None;
        let n = b.name.clone();
        self.act(format!("Switching to {n}…"), move |h, d| switch_to(h, d, &b.name), Some(format!("On {n}.")), |_, _| {});
    }

    fn upstream(&mut self, name: &str) {
        let Some(b) = self.branch(name) else { return };
        let done = if b.upstream.is_some() { format!("{} tracks nothing now.", b.name) } else { format!("{} is tracked.", b.name) };
        self.act("Setting the upstream…", move |h, d| toggle_upstream(h, d, &b), Some(done), |d, _| d.open_sheet(Sheet::Branches));
    }

    fn rename(&mut self, name: &str) {
        let Some(b) = self.branch(name) else { return };
        let to = self.rename_to.trim().to_owned();
        if to == b.name {
            self.renaming.clear();
            return;
        }
        if let Some(why) = branch_problem(&to, self.branches.as_deref().unwrap_or_default()) {
            self.sheet_problem = format!("{} {}", why.why, why.fix);
            return;
        }
        self.renaming.clear();
        let done = format!("{} is now {to}.", b.name);
        self.act(format!("Renaming {}…", b.name), move |h, d| rename_branch(h, d, &b.name, &to), Some(done), |d, _| {
            d.open_sheet(Sheet::Branches)
        });
    }

    /// Delete asks once; a branch with commits no other branch has asks again before `-D`.
    fn remove(&mut self, name: &str) {
        let Some(b) = self.branch(name) else { return };
        if b.current {
            self.sheet_problem = format!("{} is checked out here: switch to another branch first, then delete it.", b.name);
            return;
        }
        let n = b.name.clone();
        self.confirm = Some(Confirm {
            title: format!("Delete {n}?"),
            text: format!("The branch {n} is deleted here; the remote keeps its copy."),
            yes: "Delete".into(),
            run: Box::new(move |d| d.gone(b, false)),
        });
    }

    fn gone(&mut self, b: Branch, force: bool) {
        let unmerged = Rc::new(Cell::new(false));
        let seen = Rc::clone(&unmerged);
        let target = b.clone();
        let f = move |h: &H, d: &str| match delete_branch(h, d, &target, force) {
            Ok(()) => Ok(()),
            Err(u) if u.unmerged => {
                seen.set(true);
                Ok(())
            }
            Err(u) => Err(u.problem),
        };
        self.act(format!("Deleting {}…", b.name), f, None, move |d, ok| {
            let n = b.name.clone();
            if ok && unmerged.get() {
                d.confirm = Some(Confirm {
                    title: format!("{n} is not merged"),
                    text: format!("{n} has commits no other branch has. Deleting it anyway loses them. This cannot be undone."),
                    yes: "Delete anyway".into(),
                    run: Box::new(move |d| d.gone(b, true)),
                });
            } else if ok {
                d.h.notify(&format!("Deleted {n}."));
                d.open_sheet(Sheet::Branches);
            }
        });
    }

    fn stash(&mut self) {
        if self.blocked() {
            return;
        }
        let note = self.stash_note.clone();
        self.act("Stashing…", move |h, d| stash_save(h, d, &note), Some("Stashed the changes.".into()), |d, ok| {
            if ok {
                d.stash_note.clear();
            }
            d.open_sheet(Sheet::Stashes);
        });
    }

    fn drop_stash(&mut self, reference: &str) {
        let Some(s) = self.stashes.as_ref().and_then(|l| l.iter().find(|s| s.reference == reference)).cloned() else {
            return;
        };
        let r = s.reference.clone();
        self.confirm = Some(Confirm {
            title: "Drop this stash?".into(),
            text: format!("{} ({}) is deleted for good. This cannot be undone.", s.reference, s.text),
            yes: "Drop".into(),
            run: Box::new(move |d| {
                let done = format!("Dropped {r}.");
                d.act("Dropping…", move |h, dir| stash_drop(h, dir, &r), Some(done), |d, _| d.open_sheet(Sheet::Stashes))
            }),
        });
    }

    fn pr_start(&mut self) {
        if self.g.changes().detached || !self.busy.is_empty() {
            return;
        }
        self.pr = PrForm::default();
        self.pr.open = true;
        self.pr_busy = Some("Reading…");
        self.later(|d| {
            let c = d.g.cwd().map(str::to_owned);
            d.pr.start(&d.h, c.as_deref());
            d.pr_busy = None;
        });
    }

    fn escape(&mut self) {
        if self.confirm.is_some() {
            self.confirm = None;
        } else if self.pr.open {
            self.pr.close();
        } else if !self.renaming.is_empty() {
            self.renaming.clear();
        } else if self.sheet != Sheet::None {
            self.sheet = Sheet::None;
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
                    .prop("body", format!("The working tree in {} is clean.", self.g.cwd().unwrap_or_default())),
            ),
            _ => view()
                .style(json!({ "flexGrow": 1, "flexBasis": 0, "minHeight": 0, "flexDirection": "row" }))
                .child(
                    // `.ss-clist`: 360 wide, the list over the commit box.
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
                        )
                        .child(self.commit_box()),
                )
                .child(self.diff()),
        };
        view()
            .style(json!({ "flexGrow": 1, "flexDirection": "column", "backgroundColor": token("panel") }))
            .children(self.notices())
            .child(body.key(fill))
            .children(self.sheets())
            .children(self.pr_sheet())
            .children(self.confirm_sheet())
    }

    fn failed(&self) -> Node {
        let Some(Err(p)) = &self.g.state else { return view() };
        center(
            empty("alert", &p.why)
                .prop("body", p.fix.as_str())
                .child(small("Try again").on("press", "retry").slot("action")),
        )
    }

    /// What runs now, the last failure (git's words and the fix) and a half-done merge or rebase.
    fn notices(&self) -> Option<Node> {
        let p = self.g.problem.as_ref();
        let pend = pending_text(self.g.pending());
        if self.busy.is_empty() && p.is_none() && pend.is_none() {
            return None;
        }
        let mut n = view()
            .key("notices")
            .style(json!({ "flexDirection": "column", "gap": 6, "padding": 8, "flexShrink": 0, "borderBottomWidth": 1, "borderColor": token(HAIR) }));
        if !self.busy.is_empty() {
            n = n.child(notice("info", &self.busy));
        }
        if let Some(p) = p {
            n = n.child(
                view()
                    .style(json!({ "flexDirection": "row", "alignItems": "flex-start", "gap": 4 }))
                    .child(
                        view()
                            .style(json!({ "flexGrow": 1, "flexShrink": 1, "flexBasis": 0, "gap": 4 }))
                            .child(notice("er", &p.why))
                            .child(txt(&p.fix, json!({ "fontSize": 12, "color": token("d2") }))),
                    )
                    .child(el("Close").on("press", "problem-close")),
            );
        }
        if let (Some(pend), None) = (pend, p) {
            n = n.child(notice("at", pend.why));
        }
        Some(n)
    }

    /// `.ss-clhead`: 34 high, "N changes +a −b", the Tree / Flat switch, then the rest of git.
    fn head(&self) -> Node {
        let c = self.g.changes();
        let all: Vec<FileChange> = c.staged.iter().chain(&c.unstaged).cloned().collect();
        let n = all.iter().map(|c| &c.entry.path).collect::<HashSet<_>>().len();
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
            .child(
                el("IconButton")
                    .prop("icon", "more")
                    .prop("size", 24)
                    .prop("label", "More git")
                    .prop("title", "More git: fetch, stashes, amend, discard all, pull request")
                    .on("press", "more"),
            )
    }

    /// The list's rows, each a direct child with its key: CONFLICTS (`h:c`, `c:<path>`, `op`), then STAGED and
    /// UNSTAGED (`h:s`, `s:d:<folder>`, `s:f:<path>`; `u` for Unstaged).
    fn rows(&self) -> Vec<Node> {
        let c = self.g.changes();
        let unstaged = self.files(false);
        let staged_paths: HashSet<String> = c.staged.iter().map(|c| c.entry.path.clone()).collect();
        let mut out = Vec::new();
        if !self.conflicts().is_empty() || self.op.is_some() {
            out.extend(self.conflict_group());
        }
        if !c.staged.is_empty() {
            out.extend(self.group(true, &c.staged, &staged_paths));
        }
        if !unstaged.is_empty() {
            out.extend(self.group(false, &unstaged, &staged_paths));
        }
        out
    }

    /// CONFLICTS above Staged: the operation, each file and its kind, Continue, Abort, and the agent's help.
    fn conflict_group(&self) -> Vec<Node> {
        let files = self.conflicts();
        let busy = !self.busy.is_empty();
        let agent = self.agent.as_ref().filter(|a| a.run.is_some() && !files.is_empty());
        let head = view()
            .style(json!({ "flexDirection": "row", "alignItems": "center", "height": 28, "gap": 6, "marginTop": 4, "paddingLeft": 12, "paddingRight": 6 }))
            .child(icon("alert", 14).prop("tone", "at"))
            .child(txt("CONFLICTS", json!({ "fontSize": 11, "fontWeight": "500", "letterSpacing": 1, "color": token("at") })))
            .child(chip(files.len()))
            .child(spacer())
            .children(agent.map(|_| {
                small("Resolve with the agent").prop("kind", "ghost").prop("icon", "send").prop("disabled", busy).on("press", "agent")
            }));
        let rows = files.iter().map(|c| {
            let path = &c.entry.path;
            let kind = c.entry.kind.conflict().map_or("conflict", |k| k.text());
            let (dir, leaf) = path.rsplit_once('/').map_or(("", path.as_str()), |(d, l)| (d, l));
            let hint = if dir.is_empty() { kind.to_owned() } else { format!("{dir} · {kind}") };
            el("TreeRow")
                .key(format!("c:{path}"))
                .prop("label", leaf)
                .prop("hint", hint)
                .prop("depth", 0)
                .prop("git", json!({ "state": "conflicted" }))
                .prop("selected", self.pick.as_ref() == Some(&Pick { staged: false, path: path.clone() }))
                .on("press", &format!("conflict:{path}"))
        });
        let actions = self.op.as_ref().map(|o| {
            view()
                .key("op")
                .style(json!({ "flexDirection": "column", "gap": 6, "paddingHorizontal": 12, "paddingVertical": 6 }))
                .children((o.kind == OpKind::Merge).then(|| {
                    el("Field")
                        .key("merge-msg")
                        .prop("value", self.merge_msg.as_str())
                        .on("change", "merge-msg")
                        .prop("accessibilityLabel", "Merge commit message")
                        .prop("placeholder", "Merge message (empty keeps git's)")
                }))
                .child(
                    view()
                        .style(json!({ "flexDirection": "row", "gap": 6 }))
                        .child(small("Continue").prop("kind", "primary").prop("disabled", busy || !files.is_empty()).on("press", "continue"))
                        .child(small("Abort").prop("kind", "danger").prop("disabled", busy).on("press", "abort")),
                )
        });
        // The head row and the operation's line under it: one list row.
        let head = view()
            .key("h:c")
            .style(json!({ "flexDirection": "column" }))
            .child(head)
            .children(self.op.as_ref().map(|o| {
                txt(operation_text(o), json!({ "numberOfLines": 1, "paddingLeft": 12, "paddingRight": 8, "paddingBottom": 4, "fontSize": 12, "color": token("d2") }))
            }));
        std::iter::once(head).chain(rows).chain(actions).collect()
    }

    /// A conflicted file on the right: whole-file actions, then each hunk with Ours / Theirs / Both.
    fn conflict_pane(&self, c: &FileChange) -> Node {
        let busy = !self.busy.is_empty();
        let name = c.entry.path.as_str();
        let kind = c.entry.kind.conflict();
        let ktext = kind.map_or("", |k| k.text());
        let header = view()
            .style(json!({ "flexDirection": "row", "alignItems": "center", "height": 36, "gap": 8, "paddingLeft": 12, "paddingRight": 10, "flexShrink": 0, "borderBottomWidth": 1, "borderColor": token(HAIR), "backgroundColor": token("panel") }))
            .child(icon("file", 14))
            .child(txt(name, json!({ "numberOfLines": 1, "minWidth": 0, "flexShrink": 1, "fontFamily": token("mono"), "fontSize": 13, "color": token("at") })))
            .child(txt("U", json!({ "fontFamily": token("mono"), "fontSize": 11, "fontWeight": "600", "color": token("at") })))
            .child(txt(ktext, json!({ "fontSize": 12, "color": token("d") })))
            .child(spacer());
        let actions = view()
            .style(json!({ "flexDirection": "row", "flexWrap": "wrap", "gap": 6, "paddingHorizontal": 12, "paddingVertical": 6, "flexShrink": 0, "borderBottomWidth": 1, "borderColor": token(HAIR), "backgroundColor": token("panel") }))
            .child(small("Take ours").prop("disabled", busy).on("press", "take:ours"))
            .child(small("Take theirs").prop("disabled", busy).on("press", "take:theirs"))
            .child(small("Mark resolved").prop("kind", "primary").prop("icon", "check").prop("disabled", busy).on("press", "resolved"))
            .child(small("Open in a tab").prop("kind", "ghost").prop("icon", "external").on("press", "open-tab"));
        let body = match &self.conf {
            None => view().style(json!({ "padding": 12 })).child(loading("Reading the conflict…", 4)),
            Some(Err(p)) => center(empty("alert", &p.why).prop("body", p.fix.as_str())),
            Some(Ok(r)) if r.binary => center(
                empty("file", "Binary conflict").prop("body", "Take ours or theirs for the whole file, then mark it resolved."),
            ),
            Some(Ok(_)) if !has_hunks(kind) => center(
                empty("alert", format!("This file was {ktext}."))
                    .prop("body", "Take ours or theirs: a side that deleted it removes it. Then mark it resolved."),
            ),
            Some(Ok(r)) => match parse_conflicts(&r.text) {
                Err(p) => center(
                    empty("alert", &p.why)
                        .prop("body", p.fix.as_str())
                        .child(small("Open in a tab").on("press", "open-tab").slot("action")),
                ),
                Ok(parsed) if parsed.hunks.is_empty() => {
                    center(empty("check-circle", "No conflict markers left").prop("body", "Mark it resolved to stage it."))
                }
                Ok(parsed) => scroll().style(json!({ "flexGrow": 1, "flexBasis": 0 })).child(
                    view().style(json!({ "flexDirection": "column", "gap": 10, "padding": 12 })).children(
                        parsed.hunks.iter().enumerate().map(|(i, h)| {
                            let take = |label: &str, how: &str| small(label).prop("disabled", busy).on("press", &format!("hunk-take:{i}:{how}"));
                            let ours = if h.ours_label.is_empty() { "HEAD" } else { &h.ours_label };
                            let theirs = if h.theirs_label.is_empty() { "incoming" } else { &h.theirs_label };
                            view()
                                .key(format!("h{i}"))
                                .style(json!({ "flexDirection": "column", "borderWidth": 1, "borderColor": token(HAIR), "borderRadius": 6, "overflow": "hidden", "backgroundColor": token("panel") }))
                                .child(
                                    view()
                                        .style(json!({ "flexDirection": "row", "alignItems": "center", "height": 30, "gap": 4, "paddingLeft": 10, "paddingRight": 6, "borderBottomWidth": 1, "borderColor": token(HAIR) }))
                                        .child(txt(
                                            format!("Conflict {} · line {}", i + 1, h.line),
                                            json!({ "numberOfLines": 1, "minWidth": 0, "flexGrow": 1, "flexShrink": 1, "fontFamily": token("mono"), "fontSize": 12, "color": token("ch") }),
                                        ))
                                        .child(take("Ours", "ours"))
                                        .child(take("Theirs", "theirs"))
                                        .child(take("Both", "both")),
                                )
                                .child(side(&format!("{ours} (ours)"), &h.ours, "ok"))
                                .children(h.base.as_ref().map(|b| side("base", b, "d")))
                                .child(side(&format!("{theirs} (theirs)"), &h.theirs, "ch"))
                        }),
                    ),
                ),
            },
        };
        view()
            .style(json!({ "flexGrow": 1, "flexBasis": 0, "minWidth": 0, "flexDirection": "column", "backgroundColor": token("well") }))
            .child(header)
            .child(actions)
            .child(body)
    }

    /// `.ss-cgroup` (28 high: the box, STAGED, its count, +/−, Unstage all), then its rows.
    fn group(&self, staged: bool, files: &[FileChange], staged_paths: &HashSet<String>) -> Vec<Node> {
        let boxes = |fs: &[&FileChange]| box_of(&fs.iter().map(|c| file_box(staged, c, staged_paths)).collect::<Vec<_>>());
        let all = boxes(&files.iter().collect::<Vec<_>>());
        let g = if staged { "s" } else { "u" };
        let (a, d) = sums(files);
        let head = view()
            .key(format!("h:{g}"))
            .style(json!({ "flexDirection": "row", "alignItems": "center", "height": 28, "gap": 6, "marginTop": 4, "paddingLeft": 8, "paddingRight": 6 }))
            .child(
                el("Check")
                    .prop("state", all.as_str())
                    .prop("name", if staged { "Unstage every file" } else { "Stage every file" })
                    .on("change", &format!("all:{g}")),
            )
            .child(txt(if staged { "STAGED" } else { "UNSTAGED" }, json!({ "fontSize": 11, "fontWeight": "500", "letterSpacing": 1, "color": token("d") })))
            .child(chip(files.len()))
            .child(add_del(a, d, 12))
            .child(spacer())
            .child(small(if staged { "Unstage all" } else { "Stage all" }).prop("kind", "ghost").on("press", &format!("all:{g}")));
        let folded = if staged { &self.folded_s } else { &self.folded_u };
        let rows = desk_rows(files, self.form(), folded).into_iter().map(|(r, hint)| match r {
            Row::Dir { key, name, depth, open } => {
                let inside = under(files, &key);
                let state = strongest(inside.iter().map(|c| c.entry.kind.git_state()));
                let bx = boxes(&inside);
                el("TreeRow")
                    .key(format!("{g}:d:{key}"))
                    .prop("label", name.trim_end_matches('/'))
                    .prop("depth", depth)
                    .prop("folder", true)
                    .prop("open", open)
                    .prop("git", json!({ "state": state, "count": inside.len() }))
                    .prop("check", bx.as_str())
                    .prop("checkName", format!("{} {key}", if bx == CheckState::On { "Unstage" } else { "Stage" }))
                    .on("check", &format!("dirbox:{g}:{key}"))
                    .on("press", &format!("fold:{g}:{key}"))
            }
            Row::File { change: c, name, depth } => {
                let path = &c.entry.path;
                let (add, del) = counts(c);
                let row = el("TreeRow").key(format!("{g}:f:{path}")).prop("label", name);
                let row = match hint {
                    Some(h) => row.prop("hint", h),
                    None => row,
                };
                row.prop("depth", depth)
                    .prop("git", json!({ "state": c.entry.kind.git_state(), "add": add, "del": del }))
                    .prop("selected", self.pick.as_ref() == Some(&Pick { staged, path: path.clone() }))
                    .prop("check", file_box(staged, c, staged_paths).as_str())
                    .prop("checkName", format!("{} {path}", if staged { "Unstage" } else { "Stage" }))
                    .on("check", &format!("box:{g}:{path}"))
                    .on("press", &format!("row:{g}:{path}"))
            }
        });
        std::iter::once(head).chain(rows).collect()
    }

    /// The right side (`.ss-cdiff`): the file's path, letter and counts, Unified / Side by side, its hunks, its change.
    fn diff(&self) -> Node {
        let (Some(c), Some(p)) = (self.picked(), self.pick.as_ref()) else {
            return view()
                .style(json!({ "flexGrow": 1, "flexBasis": 0, "justifyContent": "center", "backgroundColor": token("well") }))
                .child(empty("diff", "Pick a file to see its change."));
        };
        if is_conflict(c) {
            return self.conflict_pane(c);
        }
        let name = c.entry.path.trim_end_matches('/');
        let st = c.entry.kind.git_state();
        let ink = match st {
            "added" => "ok",
            "conflicted" => "at",
            "deleted" | "untracked" => "d",
            _ => "ch",
        };
        let (add, del) = counts(c);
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
            .children((!p.staged && !self.g.pending().is_some()).then(|| {
                el("IconButton")
                    .prop("icon", "discard")
                    .prop("size", 24)
                    .prop("title", if c.entry.kind == Kind::Untracked { "Delete this file" } else { "Discard this file's changes" })
                    .on("press", "discard-file")
            }))
            .child(
                el("Seg")
                    .prop("label", "Diff layout")
                    .prop("options", json!([{ "value": "unified", "icon": "file", "label": "Unified" }, { "value": "split", "icon": "split", "label": "Side by side" }]))
                    .prop("value", if self.split { "split" } else { "unified" })
                    .on("change", "split"),
            );
        let body = if self.is_folded(p) {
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
                    .children(self.hunks(p.staged))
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

    /// One line per hunk: where it is, then stage or unstage it, and discard it when it is not staged.
    fn hunks(&self, staged: bool) -> Option<Node> {
        let p = self.patch.as_ref().filter(|p| !p.hunks.is_empty())?;
        let pending = self.g.pending().is_some();
        Some(
            scroll()
                .style(json!({ "maxHeight": 96, "flexShrink": 0, "borderBottomWidth": 1, "borderColor": token(HAIR), "backgroundColor": token("panel") }))
                .children(p.hunks.iter().enumerate().map(|(i, h)| {
                    view()
                        .key(format!("h{i}"))
                        .style(json!({ "flexDirection": "row", "alignItems": "center", "height": 24, "gap": 4, "paddingLeft": 12, "paddingRight": 6 }))
                        .child(txt(
                            format!("{} · {}", i + 1, hunk_place(&h[0])),
                            json!({ "numberOfLines": 1, "minWidth": 0, "flexGrow": 1, "flexShrink": 1, "fontFamily": token("mono"), "fontSize": 12, "color": token("ch") }),
                        ))
                        .children((!staged && !pending).then(|| small("Discard").prop("kind", "ghost").on("press", &format!("hunk:{i}:discard"))))
                        .child(
                            small(if staged { "Unstage" } else { "Stage" })
                                .on("press", &format!("hunk:{i}:{}", if staged { "unstage" } else { "stage" })),
                        )
                })),
        )
    }

    /// `.ss-commit`: the message, then the branch chip, pull and push with their counts, and Commit N staged.
    fn commit_box(&self) -> Node {
        let c = self.g.changes();
        let n = c.staged.len();
        let busy = !self.busy.is_empty();
        let label = if self.amend { "Amend last commit".to_owned() } else { format!("Commit {n} staged") };
        let branch = if c.detached {
            format!("detached {}", c.branch)
        } else if c.branch.is_empty() {
            "…".to_owned()
        } else {
            c.branch.clone()
        };
        let (behind, ahead) = self.g.sync.as_ref().map_or((0, 0), |s| (s.behind, s.ahead));
        view()
            .key("commit")
            .style(json!({ "flexDirection": "column", "gap": 8, "padding": 10, "flexShrink": 0, "borderTopWidth": 1, "borderColor": token(HAIR) }))
            .child(
                el("Field")
                    .key("message")
                    .prop("value", self.message.as_str())
                    .prop("multiline", true)
                    .on("change", "message")
                    .prop("accessibilityLabel", "Commit message")
                    .prop("placeholder", if self.amend { "New message (empty keeps the last one)" } else { "Commit message" })
                    .style(json!({ "height": 56 })),
            )
            .child(
                view()
                    .style(json!({ "flexDirection": "row", "alignItems": "center", "gap": 4 }))
                    .child(
                        // `.ss-bchip`: the branch commits go to; a press lists the branches.
                        view()
                            .on("press", "branches")
                            .prop("hoverStyle", json!({ "borderColor": token("hair2") }))
                            .style(json!({ "flexDirection": "row", "alignItems": "center", "gap": 4, "height": 24, "maxWidth": 160, "minWidth": 0, "flexShrink": 1, "paddingHorizontal": 8, "borderRadius": 12, "borderWidth": 1, "borderColor": token(HAIR), "cursor": "pointer" }))
                            .child(icon("branch", 12))
                            .child(txt(branch, json!({ "numberOfLines": 1, "flexShrink": 1, "minWidth": 0, "fontFamily": token("mono"), "fontSize": 11.5, "color": token("d2") }))),
                    )
                    .child(small(behind.to_string()).prop("kind", "ghost").prop("icon", "arrow-down").on("press", "pull"))
                    .child(
                        small(ahead.to_string())
                            .prop("kind", "ghost")
                            .prop("icon", "arrow-up")
                            .prop("disabled", busy || c.detached)
                            .on("press", "push"),
                    )
                    .child(spacer())
                    .child(small(label).prop("kind", "primary").prop("disabled", busy || (!self.amend && n == 0)).on("press", "commit")),
            )
    }

    fn sheets(&self) -> Option<Node> {
        let busy = !self.busy.is_empty();
        let pending = self.g.pending().is_some();
        let c = self.g.changes();
        let m = match self.sheet {
            Sheet::None => return None,
            Sheet::More => {
                let base = self.base.as_ref().map_or("the default branch", |b| b.name.as_str());
                modal("More git", 420, "sheet-close")
                    .child(el("Check").prop("checked", self.amend).prop("label", "Amend the last commit").on("change", "amend").prop("disabled", pending))
                    .child(
                        view()
                            .style(json!({ "flexDirection": "row", "flexWrap": "wrap", "gap": 6 }))
                            .child(button("Fetch").prop("icon", "download").on("press", "fetch"))
                            .child(button("Stashes").prop("icon", "archive").on("press", "stashes"))
                            .child(button("Create pull request…").prop("icon", "pr").prop("disabled", c.detached || busy).on("press", "pr")),
                    )
                    .child(
                        view()
                            .style(json!({ "flexDirection": "row", "flexWrap": "wrap", "gap": 6 }))
                            .child(
                                button(format!("Merge {base} into this branch"))
                                    .prop("icon", "merge")
                                    .prop("disabled", self.base.is_none() || busy)
                                    .on("press", "merge-base"),
                            )
                            .child(
                                button(format!("Rebase onto {base}"))
                                    .prop("icon", "branch")
                                    .prop("disabled", self.base.is_none() || busy)
                                    .on("press", "rebase-base"),
                            ),
                    )
                    .children((!pending).then(|| {
                        button("Discard every change…").prop("kind", "danger").prop("icon", "discard").on("press", "discard-all")
                    }))
            }
            Sheet::Upstream => {
                let b = &c.branch;
                modal(format!("Push {b}"), 420, "sheet-close")
                    .child(button("Cancel").prop("kind", "ghost").on("press", "sheet-close").slot("footer"))
                    .child(button("Push and track").prop("kind", "primary").prop("icon", "push").on("press", "push-track").slot("footer"))
                    .child(txt(
                        format!("{b} tracks no remote branch yet. It will be pushed under the same name and tracked from now on (--set-upstream)."),
                        json!({ "color": token("d2") }),
                    ))
            }
            Sheet::Branches => modal("Branches", 440, "sheet-close")
                .children(pending_text(self.g.pending()).map(|p| notice("at", p.why)))
                .child(
                    view()
                        .style(json!({ "flexDirection": "row", "gap": 6, "alignItems": "flex-end" }))
                        .child(
                            view().style(json!({ "flexGrow": 1, "flexBasis": 0, "minWidth": 0 })).child(
                                el("Field")
                                    .key("new-branch")
                                    .prop("label", "New branch from here")
                                    .prop("value", self.new_branch.as_str())
                                    .on("change", "new-branch")
                                    .on("submit", "create")
                                    .prop("placeholder", "feat/retry-webhooks"),
                            ),
                        )
                        .child(button("Create").prop("kind", "primary").prop("icon", "plus").on("press", "create")),
                )
                .children((!self.sheet_problem.is_empty()).then(|| notice("er", &self.sheet_problem)))
                .child(match &self.branches {
                    None => txt("Reading the branches…", json!({ "color": token("d") })),
                    Some(l) if l.is_empty() => txt("No branches yet: make the first commit.", json!({ "color": token("d") })),
                    Some(l) => view().style(json!({ "flexDirection": "column" })).children(l.iter().map(|b| self.branch_row(b))),
                }),
            Sheet::Stashes => modal("Stashes", 460, "sheet-close")
                .child(
                    view()
                        .style(json!({ "flexDirection": "row", "gap": 6, "alignItems": "flex-end" }))
                        .child(
                            view().style(json!({ "flexGrow": 1, "flexBasis": 0, "minWidth": 0 })).child(
                                el("Field")
                                    .key("stash-note")
                                    .prop("label", "Put every change away")
                                    .prop("value", self.stash_note.as_str())
                                    .on("change", "stash-note")
                                    .on("submit", "stash")
                                    .prop("placeholder", "A note (optional)"),
                            ),
                        )
                        .child(button("Stash").prop("kind", "primary").prop("icon", "archive").prop("disabled", pending).on("press", "stash")),
                )
                .children((!self.sheet_problem.is_empty()).then(|| notice("er", &self.sheet_problem)))
                .child(match &self.stashes {
                    None => txt("Reading the stashes…", json!({ "color": token("d") })),
                    Some(l) if l.is_empty() => {
                        txt("No stashes. A stash keeps changes aside without a commit.", json!({ "color": token("d") }))
                    }
                    Some(l) => view().style(json!({ "flexDirection": "column" })).children(l.iter().map(|s| {
                        el("Row")
                            .key(s.reference.clone())
                            .prop("glyph", "archive")
                            .prop("text", s.reference.as_str())
                            .prop("note", s.text.as_str())
                            .prop("quiet", true)
                            .child(
                                view()
                                    .style(json!({ "flexDirection": "row", "gap": 4 }))
                                    .child(small("Apply").prop("disabled", pending).on("press", &format!("apply:{}", s.reference)))
                                    .child(el("IconButton").prop("icon", "trash").prop("size", 24).prop("title", "Drop").on("press", &format!("drop:{}", s.reference)))
                                    .slot("trailing"),
                            )
                    })),
                }),
        };
        Some(m.key("sheet"))
    }

    fn branch_row(&self, b: &Branch) -> Node {
        let n = b.name.as_str();
        if self.renaming == n {
            return view()
                .key(format!("rename:{n}"))
                .style(json!({ "flexDirection": "row", "gap": 6, "alignItems": "center", "paddingVertical": 2 }))
                .child(
                    view().style(json!({ "flexGrow": 1, "flexBasis": 0, "minWidth": 0 })).child(
                        el("Field")
                            .prop("value", self.rename_to.as_str())
                            .on("change", "rename-to")
                            .on("submit", &format!("rename-go:{n}"))
                            .prop("accessibilityLabel", format!("New name for {n}")),
                    ),
                )
                .child(small("Rename").prop("kind", "primary").on("press", &format!("rename-go:{n}")))
                .child(small("Cancel").prop("kind", "ghost").on("press", "rename-cancel"));
        }
        let note = if b.current {
            Some("current".to_owned())
        } else if let Some(r) = &b.remote {
            Some(format!("on {r}"))
        } else {
            b.upstream.as_ref().map(|u| format!("→ {u}"))
        };
        let row = el("Row")
            .key(format!("b:{n}"))
            .prop("glyph", if b.current { "check" } else { "branch" })
            .prop("glyphTone", if b.current { "ok" } else { "d" })
            .prop("text", n);
        let row = match note {
            Some(x) => row.prop("note", x),
            None => row,
        };
        let up = upstream_text(b);
        row.prop("selected", b.current)
            .prop("quiet", true)
            .children(b.remote.is_none().then(|| {
                view()
                    .style(json!({ "flexDirection": "row", "gap": 2 }))
                    .child(el("IconButton").prop("icon", "push").prop("size", 24).prop("title", up.as_str()).prop("label", format!("{up}: {n}")).on("press", &format!("upstream:{n}")))
                    .child(el("IconButton").prop("icon", "rename").prop("size", 24).prop("title", "Rename").prop("label", format!("Rename {n}")).on("press", &format!("rename:{n}")))
                    .child(el("IconButton").prop("icon", "trash").prop("size", 24).prop("title", "Delete").prop("label", format!("Delete {n}")).on("press", &format!("delete:{n}")))
                    .slot("trailing")
            }))
            .on("press", &format!("branch:{n}"))
    }

    /// Create pull request: read, then the pull request the branch has, the push asked first, the form, or the one
    /// created.
    fn pr_sheet(&self) -> Option<Node> {
        if !self.pr.open {
            return None;
        }
        let pr = &self.pr;
        let i = pr.info.as_ref();
        let made = pr.created.as_ref().or(i.and_then(|i| i.existing.as_ref()));
        let why = pr.problem.as_ref().map(|p| notice("er", format!("{} {}", p.why, p.fix)));
        let branch = i.map_or("", |i| i.branch.as_str());
        let m = if let Some(made) = made {
            modal(
                if pr.created.is_some() { format!("Pull request #{} created", made.number) } else { format!("{branch} has a pull request") },
                460,
                "pr-close",
            )
            .child(button("Close").prop("kind", "ghost").on("press", "pr-close").slot("footer"))
            .child(button(format!("Open #{} on GitHub", made.number)).prop("kind", "primary").prop("icon", "external").on("press", "pr-web").slot("footer"))
            .children(why)
            .child(txt(
                if pr.created.is_some() {
                    "It shows in the Pull requests tab on its next read (r).".to_owned()
                } else {
                    format!("#{} is open for {branch}: new commits pushed to the branch go to it.", made.number)
                },
                json!({ "color": token("d2") }),
            ))
            .child(txt(made.url.as_str(), json!({ "fontFamily": token("mono"), "fontSize": 12, "color": token("d") })))
        } else if let (true, Some(i)) = (pr.asking, i) {
            modal(format!("Push {branch}"), 420, "pr-not-now")
                .child(button("Not now").prop("kind", "ghost").on("press", "pr-not-now").slot("footer"))
                .child(
                    button(self.pr_busy.unwrap_or("Push and create"))
                        .prop("kind", "primary")
                        .prop("icon", "push")
                        .prop("disabled", self.pr_busy.is_some())
                        .on("press", "pr-push")
                        .slot("footer"),
                )
                .child(txt(
                    if i.upstream {
                        format!(
                            "{branch} has {} commit{} GitHub does not have. Push them, then create the pull request?",
                            i.unpushed,
                            if i.unpushed == 1 { "" } else { "s" }
                        )
                    } else {
                        format!("{branch} is not on GitHub yet. Push it to origin and track it, then create the pull request?")
                    },
                    json!({ "color": token("d2") }),
                ))
        } else {
            let create = self.pr_busy.unwrap_or(if i.is_some_and(|i| !i.upstream || i.unpushed > 0) {
                "Push and create…"
            } else {
                "Create pull request"
            });
            let form = match i {
                None => self.pr_busy.map(|_| loading("Reading the branch…", 3)),
                Some(i) => {
                    let n = pr.ahead.as_ref().map(Vec::len);
                    Some(
                        view()
                            .style(json!({ "flexDirection": "column", "gap": 12 }))
                            .child(
                                view()
                                    .style(json!({ "flexDirection": "row", "alignItems": "flex-end", "flexWrap": "wrap", "gap": 10 }))
                                    .child(el("Pick").prop("label", "Into").prop("options", json!(i.bases)).prop("value", pr.base.as_str()).on("change", "pr-base").prop("width", 22))
                                    .child(txt(
                                        match n {
                                            None => "reading commits…".to_owned(),
                                            Some(n) => format!("← {branch} · {n} commit{}", if n == 1 { "" } else { "s" }),
                                        },
                                        json!({ "fontFamily": token("mono"), "fontSize": 12, "color": token("d"), "paddingBottom": 6 }),
                                    )),
                            )
                            .children((!i.upstream).then(|| notice("at", format!("{branch} is not on GitHub yet: Create pushes it first, after you say yes."))))
                            .child(el("Field").key("pr-title").prop("label", "Title").prop("value", pr.title.as_str()).on("change", "pr-title").prop("placeholder", "What it changes"))
                            .child(
                                el("Field")
                                    .key("pr-body")
                                    .prop("label", "Description")
                                    .prop("value", pr.body.as_str())
                                    .on("change", "pr-body")
                                    .prop("multiline", true)
                                    .style(json!({ "height": 120 }))
                                    .prop("placeholder", "Why, and how to check it"),
                            )
                            .child(el("Check").prop("checked", pr.draft).prop("label", "Create as a draft").on("change", "pr-draft")),
                    )
                }
            };
            modal(if i.is_some() { format!("Pull request for {branch}") } else { "Create pull request".to_owned() }, 560, "pr-close")
                .child(button("Cancel").prop("kind", "ghost").on("press", "pr-close").slot("footer"))
                .child(
                    button(create)
                        .prop("kind", "primary")
                        .prop("icon", "pr")
                        .prop("disabled", !(pr.ready() && self.pr_busy.is_none()))
                        .on("press", "pr-create")
                        .slot("footer"),
                )
                .children(why)
                .children(form)
        };
        Some(m.key("pr"))
    }

    fn confirm_sheet(&self) -> Option<Node> {
        let c = self.confirm.as_ref()?;
        Some(
            modal(&c.title, 400, "confirm-cancel")
                .key("confirm")
                .child(button("Cancel").prop("kind", "ghost").on("press", "confirm-cancel").slot("footer"))
                .child(button(&c.yes).prop("kind", "danger").on("press", "confirm-yes").slot("footer"))
                .child(txt(&c.text, json!({ "color": token("d2") }))),
        )
    }
}

/// One side of a hunk: its name, then its lines in mono. shortcut: a side past 20,000 characters is cut; Open in a tab
/// shows it all.
fn side(title: &str, body: &str, ink: &str) -> Node {
    let body = body.replace('\r', "");
    let body = body.strip_suffix('\n').unwrap_or(&body);
    let shown = if body.chars().count() > 20_000 {
        format!("{}\n…", body.chars().take(20_000).collect::<String>())
    } else if body.is_empty() {
        "(nothing)".to_owned()
    } else {
        body.to_owned()
    };
    view()
        .style(json!({ "flexDirection": "column", "paddingHorizontal": 10, "paddingVertical": 6, "gap": 2 }))
        .child(txt(title, json!({ "fontSize": 11, "color": token("d") })))
        .child(txt(shown, json!({ "fontFamily": token("mono"), "fontSize": 12, "lineHeight": 18, "color": token(ink) })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::double::{Answer, Double, ok, text as file};
    use orrery_view::{Element, flatten};

    const Q: &str = "exec git --no-optional-locks";

    /// A repository at `/r` on `main`, tracking `origin/main` 2 ahead 1 behind, with this status and numstats.
    fn repo(status: &str, numstat: &str, cached: &str) -> Vec<(String, Answer)> {
        vec![
            (format!("{Q} status --porcelain=v1 -z"), ok(status)),
            (format!("{Q} diff --numstat -z"), ok(numstat)),
            (format!("{Q} diff --cached --numstat -z"), ok(cached)),
            (format!("{Q} symbolic-ref --short -q HEAD"), ok("main\n")),
            (
                format!("{Q} for-each-ref --format=%(upstream:short)%00%(upstream:track,nobracket) refs/heads/main"),
                ok("origin/main\0ahead 2, behind 1\n"),
            ),
            (format!("{Q} rev-parse --revs-only --symbolic MERGE_HEAD REBASE_HEAD CHERRY_PICK_HEAD"), ok("")),
            (format!("{Q} show :b.ts"), ok("one\n")),
            (format!("{Q} show HEAD:a.ts"), ok("x\n")),
            (format!("{Q} show :a.ts"), ok("x\ny\n")),
            ("read /r/b.ts".to_owned(), file("one\ntwo\n")),
            (
                format!("{Q} diff --no-color --no-ext-diff -M -- b.ts"),
                ok("diff --git a/b.ts b/b.ts\n--- a/b.ts\n+++ b/b.ts\n@@ -1 +1,2 @@\n one\n+two\n"),
            ),
            (format!("{Q} rev-parse --absolute-git-dir"), ok("/r/.git\n")),
        ]
        .into_iter()
        // The actions the tests press: the double fails an exec it has no answer for (a problem notice stays).
        .chain(
            [
                "add -- b.ts",
                "add -- src/x.ts src/y.ts",
                "reset -q -- a.ts",
                "add --all",
                "reset -q -- .",
                "commit -q -m Fix the totals",
                "push",
                "pull --ff-only",
                "push --set-upstream origin main",
                "apply --cached --whitespace=nowarn /r/.git/orrery-hunk.patch",
                "apply -R --whitespace=nowarn /r/.git/orrery-hunk.patch",
                "restore --worktree -- b.ts",
                "checkout --theirs -- src/i.ts",
                "merge --abort",
                "fetch",
                "switch fix",
                "branch -d fix",
                "stash apply stash@{0}",
            ]
            .map(|a| (format!("exec git {a}"), ok(""))),
        )
        .collect()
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
    /// The git actions run (reads left out): `add -- b.ts`.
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
    fn a_clean_folder_says_no_changes() {
        let d = open(repo("", "", ""));
        assert_eq!(d.fill(), "clean");
        let e = find(&d, "Empty", "text", "No changes");
        assert_eq!(props(&e)["body"], "The working tree in /r is clean.");
        assert_eq!(props(&e)["icon"], "check-circle");
    }

    // ── The list ──

    #[test]
    fn the_head_groups_and_rows_say_what_changed_with_their_boxes() {
        let d = open(two());
        assert!(shows(&d, "2 changes"));
        assert!(shows(&d, "+2 ") && shows(&d, "−0"), "the sums in the head");
        let seg = find(&d, "Seg", "label", "List layout");
        assert_eq!(props(&seg)["value"], "tree");
        assert_eq!(handler(&seg, "change"), "list");
        let more = find(&d, "IconButton", "label", "More git");
        assert_eq!(props(&more)["size"], 24);
        let w = words(&d);
        let at = |x: &str| w.iter().position(|y| y == x).unwrap_or_else(|| panic!("{x}: {w:?}"));
        assert!(at("STAGED") < at("UNSTAGED"));
        assert_eq!(props(&find(&d, "Check", "name", "Unstage every file"))["state"], "on");
        assert_eq!(props(&find(&d, "Check", "name", "Stage every file"))["state"], "off");
        let a = find(&d, "TreeRow", "label", "a.ts");
        assert_eq!(props(&a)["git"], json!({ "state": "modified", "add": 1, "del": 0 }));
        assert_eq!(props(&a)["check"], "on");
        assert_eq!(props(&a)["checkName"], "Unstage a.ts");
        assert_eq!(props(&a)["selected"], true, "the first staged file is picked");
        assert_eq!(handler(&a, "check"), "box:s:a.ts");
        let b = find(&d, "TreeRow", "label", "b.ts");
        assert_eq!(props(&b)["checkName"], "Stage b.ts");
        assert!(shows(&d, "Commit 1 staged"));
        let chip = tree(&d).into_iter().find(|e| e.on.iter().any(|(_, h)| h == "branches")).unwrap();
        assert_eq!(props(&chip)["style"]["borderColor"], "$hair", "colours are tokens");
        assert!(shows(&d, "main") && shows(&d, "1") && shows(&d, "2"), "the branch, ↓1 and ↑2");
    }

    #[test]
    fn a_folder_row_holds_its_files_and_flat_names_each_with_its_folder() {
        let mut d = open(repo(" M src/x.ts\0 M src/y.ts\0", "", ""));
        let dir = find(&d, "TreeRow", "label", "src");
        assert_eq!(props(&dir)["git"], json!({ "state": "modified", "count": 2 }));
        assert_eq!(props(&dir)["checkName"], "Stage src/");
        fire(&mut d, &dir, "check", json!(true));
        assert_eq!(actions(&d), ["add -- src/x.ts src/y.ts"]);
        fire(&mut d, &dir, "press", Value::Null);
        assert!(!tree(&d).iter().any(|e| props(e)["label"] == "x.ts"), "folded");
        let seg = find(&d, "Seg", "label", "List layout");
        fire(&mut d, &seg, "change", json!("flat"));
        assert_eq!(d.form(), ListForm::Flat);
        assert_eq!(props(&find(&d, "TreeRow", "label", "x.ts"))["hint"], "src");
        // Natively set_setting is refused: the pick holds and the refusal is said.
        assert!(d.h.calls().iter().any(|c| c.f == "notify" && c.args[0].starts_with("Flat holds until Changes closes")));
    }

    #[test]
    fn a_box_stages_or_unstages_its_file_with_the_busy_notice_drawn_first() {
        let mut d = open(two());
        let b = find(&d, "TreeRow", "label", "b.ts");
        d.on(&handler(&b, "check"), &json!(true));
        assert_eq!(props(&find(&d, "Notice", "kind", "info"))["text"], "Staging…");
        assert!(actions(&d).is_empty(), "git runs after the busy render");
        settle(&mut d);
        assert_eq!(actions(&d), ["add -- b.ts"]);
        assert!(!tree(&d).iter().any(|e| e.kind == "Notice"), "idle again");
        let a = find(&d, "TreeRow", "label", "a.ts");
        fire(&mut d, &a, "check", json!(false));
        assert_eq!(actions(&d)[1], "reset -q -- a.ts");
        let all = find(&d, "Button", "text", "Stage all");
        fire(&mut d, &all, "press", Value::Null);
        assert_eq!(actions(&d)[2], "add --all");
        let all = find(&d, "Check", "name", "Unstage every file");
        fire(&mut d, &all, "change", json!(false));
        assert_eq!(actions(&d)[3], "reset -q -- .");
    }

    // ── The commit box ──

    #[test]
    fn commit_push_and_pull_run_their_git() {
        let mut d = open(two());
        let commit = find(&d, "Button", "text", "Commit 1 staged");
        fire(&mut d, &commit, "press", Value::Null);
        assert_eq!(d.g.problem.as_ref().unwrap().why, "The commit has no message.");
        assert!(actions(&d).is_empty());
        let field = find(&d, "Field", "accessibilityLabel", "Commit message");
        fire(&mut d, &field, "change", json!("Fix the totals"));
        fire(&mut d, &commit, "press", Value::Null);
        assert_eq!(actions(&d), ["commit -q -m Fix the totals"]);
        assert!(d.message.is_empty(), "the box empties once it worked");
        d.on("command:push", &Value::Null);
        settle(&mut d);
        d.on("pull", &Value::Null);
        settle(&mut d);
        assert_eq!(actions(&d)[1..], ["push", "pull --ff-only"]);
        let notes: Vec<String> = d.h.calls().iter().filter(|c| c.f == "notify").map(|c| c.args[0].clone()).collect();
        assert!(notes.contains(&"Committed on main.".to_owned()) && notes.contains(&"Pushed main.".to_owned()), "{notes:?}");
        assert!(d.h.calls().iter().any(|c| c.f == "set_shared" && c.args == ["count", "2"]), "the Changes button's count");
    }

    #[test]
    fn a_branch_with_no_upstream_asks_before_it_pushes_and_tracks() {
        let mut answers = two();
        answers.push((
            format!("{Q} for-each-ref --format=%(upstream:short)%00%(upstream:track,nobracket) refs/heads/main"),
            ok("\0\n"),
        ));
        answers.push((format!("{Q} remote"), ok("origin\n")));
        let mut d = open(answers);
        d.on("push", &Value::Null);
        let m = find(&d, "Modal", "title", "Push main");
        assert_eq!(props(&m)["width"], 420);
        let track = find(&d, "Button", "text", "Push and track");
        assert_eq!(props(&track)["slot"], "footer");
        fire(&mut d, &track, "press", Value::Null);
        assert_eq!(actions(&d), ["push --set-upstream origin main"]);
    }

    // ── The diff ──

    #[test]
    fn the_diff_pane_draws_both_sides_its_hunks_and_hunk_actions() {
        let mut d = open(two());
        let b = find(&d, "TreeRow", "label", "b.ts");
        d.on(&handler(&b, "press"), &Value::Null);
        assert!(tree(&d).iter().any(|e| e.kind == "Loading" && props(e)["text"] == "Reading the change…"));
        settle(&mut d);
        let v = tree(&d).into_iter().find(|e| e.kind == "DiffView").unwrap();
        let p = props(&v);
        assert_eq!((p["oldValue"].as_str(), p["newValue"].as_str()), (Some("one\n"), Some("one\ntwo\n")));
        assert_eq!((p["layout"].as_str(), p["language"].as_str(), p["fontSize"].as_u64()), (Some("unified"), Some("b.ts"), Some(13)));
        assert!(shows(&d, "1 · lines 1–2"));
        let split = find(&d, "Seg", "label", "Diff layout");
        fire(&mut d, &split, "change", json!("split"));
        assert_eq!(props(&tree(&d).into_iter().find(|e| e.kind == "DiffView").unwrap())["layout"], "split");
        let stage = find(&d, "Button", "text", "Stage");
        fire(&mut d, &stage, "press", Value::Null);
        assert!(actions(&d).iter().any(|a| a.starts_with("apply --cached --whitespace=nowarn")), "{:?}", actions(&d));
        // Discarding a hunk asks first.
        let discard = tree(&d).into_iter().find(|e| e.kind == "Button" && props(e)["text"] == "Discard").unwrap();
        fire(&mut d, &discard, "press", Value::Null);
        let m = find(&d, "Modal", "title", "Discard this hunk?");
        assert_eq!(props(&m)["width"], 400);
        let yes = find(&d, "Button", "text", "Discard");
        let yes = if props(&yes)["slot"] == "footer" { yes } else { tree(&d).into_iter().filter(|e| props(e)["text"] == "Discard").last().unwrap() };
        fire(&mut d, &yes, "press", Value::Null);
        assert!(actions(&d).iter().any(|a| a.starts_with("apply -R --whitespace=nowarn")), "{:?}", actions(&d));
    }

    #[test]
    fn discarding_a_file_asks_then_restores_it() {
        let mut d = open(two());
        let b = find(&d, "TreeRow", "label", "b.ts");
        fire(&mut d, &b, "press", Value::Null);
        let x = find(&d, "IconButton", "icon", "discard");
        fire(&mut d, &x, "press", Value::Null);
        find(&d, "Modal", "title", "Discard these changes?");
        d.on("confirm-yes", &Value::Null);
        settle(&mut d);
        assert_eq!(actions(&d), ["restore --worktree -- b.ts"]);
    }

    #[test]
    fn a_large_diff_is_folded_and_a_binary_one_has_no_preview() {
        let mut d = open(repo(" M big.json\0 M logo.png\0", "4210\t3987\tbig.json\0-\t-\tlogo.png\0", ""));
        find(&d, "Empty", "text", "Large diff: 8,197 lines changed");
        assert!(!d.h.calls().iter().any(|c| c.f == "read"), "a folded diff is never read");
        let logo = find(&d, "TreeRow", "label", "logo.png");
        d.h.set(&format!("{Q} show :logo.png"), ok("\0PNG"));
        d.h.set("read /r/logo.png", file("\0PNG2"));
        fire(&mut d, &logo, "press", Value::Null);
        let e = find(&d, "Empty", "text", "Binary file: no preview");
        assert_eq!(props(&e)["body"], "logo.png");
    }

    // ── Conflicts ──

    fn merging() -> Vec<(String, Answer)> {
        let mut a = repo("UU src/i.ts\0M  q.ts\0", "", "1\t0\tq.ts\0");
        a.push((format!("{Q} rev-parse --revs-only --symbolic MERGE_HEAD REBASE_HEAD CHERRY_PICK_HEAD"), ok("MERGE_HEAD\n")));
        a.push((format!("{Q} rev-parse --absolute-git-dir"), ok("/r/.git\n")));
        a.push(("read /r/.git/MERGE_HEAD".into(), file("0123456789\n")));
        a.push(("read /r/.git/MERGE_MSG".into(), file("Merge branch 'main' into fix\n")));
        a.push(("read /r/src/i.ts".into(), file("a\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> main\nb\n")));
        a
    }

    #[test]
    fn a_conflict_shows_above_staged_with_its_pane_and_the_agents_help() {
        let mut d = open(merging());
        d.agent = Some(orrery_view::Agent { id: "t1".into(), name: "claude · pay".into(), run: Some("claude".into()), ..Default::default() });
        let w = words(&d);
        let at = |x: &str| w.iter().position(|y| y == x).unwrap_or_else(|| panic!("{x}: {w:?}"));
        assert!(at("CONFLICTS") < at("STAGED"));
        assert!(shows(&d, "Merging main into main"));
        let row = find(&d, "TreeRow", "label", "i.ts");
        assert_eq!(props(&row)["hint"], "src · both modified");
        assert_eq!(props(&row)["selected"], true, "a conflict is picked first");
        assert!(shows(&d, "Conflict 1 · line 2") && shows(&d, "HEAD (ours)") && shows(&d, "main (theirs)"));
        let cont = find(&d, "Button", "text", "Continue");
        assert_eq!(props(&cont)["disabled"], true, "off while a file is unmerged");
        // One hunk taken: the file written without its markers.
        let ours = find(&d, "Button", "text", "Ours");
        fire(&mut d, &ours, "press", Value::Null);
        assert_eq!(d.h.writes(), [("/r/src/i.ts".to_owned(), "a\nours\nb\n".to_owned())]);
        let whole = find(&d, "Button", "text", "Take theirs");
        fire(&mut d, &whole, "press", Value::Null);
        assert_eq!(actions(&d), ["checkout --theirs -- src/i.ts"]);
        let agent = find(&d, "Button", "text", "Resolve with the agent");
        fire(&mut d, &agent, "press", Value::Null);
        let sent = d.h.calls().into_iter().find(|c| c.f == "run").unwrap();
        assert_eq!(sent.args[..2], ["agent.send", "t1"]);
        assert!(sent.args[2].starts_with("Merging main into main stopped on conflicts in 1 file: src/i.ts."));
        let abort = find(&d, "Button", "text", "Abort");
        fire(&mut d, &abort, "press", Value::Null);
        d.on("confirm-yes", &Value::Null);
        settle(&mut d);
        assert_eq!(actions(&d).last().unwrap(), "merge --abort");
    }

    // ── Modals ──

    #[test]
    fn more_git_branches_stashes_and_the_pull_request_open_as_modals() {
        let mut answers = two();
        answers.push((format!("{Q} symbolic-ref --short refs/remotes/origin/HEAD"), ok("origin/main\n")));
        answers.push((
            format!("{Q} for-each-ref --format=%(refname)%00%(HEAD)%00%(upstream:short) refs/heads refs/remotes"),
            ok("refs/heads/main\0*\0origin/main\nrefs/heads/fix\0 \0\n"),
        ));
        answers.push((format!("{Q} stash list --format=%gd%x00%s"), ok("stash@{0}\0On main: wip\n")));
        let mut d = open(answers);
        let more = find(&d, "IconButton", "label", "More git");
        fire(&mut d, &more, "press", Value::Null);
        find(&d, "Modal", "title", "More git");
        assert!(shows(&d, "Merge main into this branch") && shows(&d, "Rebase onto main"), "the default branch read");
        let fetch = find(&d, "Button", "text", "Fetch");
        fire(&mut d, &fetch, "press", Value::Null);
        assert_eq!(actions(&d), ["fetch"]);

        d.on("branches", &Value::Null);
        assert!(shows(&d, "Reading the branches…"));
        settle(&mut d);
        let main = find(&d, "Row", "text", "main");
        assert_eq!((props(&main)["note"].as_str(), props(&main)["glyph"].as_str()), (Some("current"), Some("check")));
        let fix = find(&d, "Row", "text", "fix");
        fire(&mut d, &fix, "press", Value::Null);
        assert_eq!(actions(&d)[1], "switch fix");
        d.on("branches", &Value::Null);
        settle(&mut d);
        let delete = find(&d, "IconButton", "label", "Delete fix");
        assert_eq!(props(&delete)["slot"], Value::Null, "inside the row's trailing view");
        fire(&mut d, &delete, "press", Value::Null);
        find(&d, "Modal", "title", "Delete fix?");
        d.on("confirm-yes", &Value::Null);
        settle(&mut d);
        assert_eq!(actions(&d)[2], "branch -d fix");

        d.on("stashes", &Value::Null);
        settle(&mut d);
        find(&d, "Modal", "title", "Stashes");
        let apply = find(&d, "Button", "text", "Apply");
        fire(&mut d, &apply, "press", Value::Null);
        assert_eq!(actions(&d)[3], "stash apply stash@{0}");

        d.on("pr", &Value::Null);
        let m = find(&d, "Modal", "title", "Create pull request");
        assert_eq!(props(&m)["width"], 560);
        assert!(tree(&d).iter().any(|e| e.kind == "Loading" && props(e)["text"] == "Reading the branch…"));
        settle(&mut d);
        assert!(d.pr.problem.is_some(), "gh has no answer here: the problem shows in the dialog");
        d.on("key:escape", &Value::Null);
        assert!(!d.pr.open);
    }
}
