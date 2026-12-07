//! The Changes panel in the terminal ADE: the port of `../changes/views/panel.tsx`, the same words, keys and order.
//! The focused agent's folder, staged and unstaged, with +/- per file, as a tree of folders or a flat list of paths
//! (t, or a click on ` Tree  Flat `, saved as `[extensions.changes-rs] list`). The header names the branch, how far
//! it is from its remote and the file count. Keys (listed under the list): stage, unstage, discard (asked first),
//! commit, amend, push, pull, fetch, the branch list, the stash list and a file's diff with its hunks.
//!
//! A host call blocks the view, so an action shows its busy line first: the key sets it and asks for the event
//! `work` with `after(0, …)`; the render in between draws it, then `work` runs the action.

use crate::changes::{
    self, BRANCH_HINTS, Branch, DIFF_HINTS, FileChange, HINTS, HUGE, HunkAction, Kind, ListForm, Patch, Problem, Row,
    STASH_HINTS, Stash, branch_problem, commit_problem, head_text, pending_text, row_props, rows, sync_text,
};
use crate::controller::{Controller, Host, Live, SETTLE_MS, handed_change};
use orrery_view::{Node, Outcome, State, Value, el, json, scroll, text, token, view};
use std::collections::HashSet;

/// The event that runs the action a key asked for, after its busy line drew.
const WORK: &str = "work";
/// The event that reads the diff `d` asked for, after "Reading the change…" drew.
const READ_DIFF: &str = "read-diff";
/// The event that ends the watch's settle window.
const SETTLE: &str = "settle";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    List,
    Diff,
    Branches,
    Stashes,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum AskKind {
    Commit,
    Amend,
    CommitPush,
    Branch,
    Stash,
}

impl AskKind {
    fn label(self) -> &'static str {
        match self {
            AskKind::Commit => "Commit message",
            AskKind::Amend => "Amend: new message (empty keeps the last)",
            AskKind::CommitPush => "Commit and push: message",
            AskKind::Branch => "New branch name",
            AskKind::Stash => "Stash message (optional)",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Ask {
    kind: AskKind,
    text: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Picked {
    staged: bool,
    change: FileChange,
}

/// The diff mode's file: its hunks, or why there are none to show.
struct Shown {
    file: Picked,
    patch: Option<Patch>,
    why: String,
}

#[derive(Clone, Debug, PartialEq)]
enum Job {
    Stage(String),
    Unstage(String),
    StageAll,
    UnstageAll,
    Discard(FileChange),
    DiscardAll,
    Commit { text: String, amend: bool, push: bool },
    Push(bool),
    Pull,
    Fetch,
    CreateBranch(String),
    Switch(String),
    StashSave(String),
    StashApply(String),
    StashDrop(String),
    Hunk(HunkAction, Picked, Patch, usize),
}

/// One action: what shows while it runs, the action, what is said when it worked.
#[derive(Clone, Debug, PartialEq)]
struct Act {
    label: String,
    job: Job,
    done: Option<String>,
}

fn act(label: impl Into<String>, job: Job, done: Option<String>) -> Act {
    Act {
        label: label.into(),
        job,
        done,
    }
}

struct Confirm {
    text: String,
    yes: Act,
}

pub struct Panel<H: Host = Live> {
    h: H,
    g: Controller,
    selected: usize,
    flat: bool,
    folded_staged: HashSet<String>,
    folded_unstaged: HashSet<String>,
    mode: Mode,
    ask: Option<Ask>,
    confirm: Option<Confirm>,
    branches: Vec<Branch>,
    stashes: Vec<Stash>,
    /// The row in the branch or stash list.
    pick: usize,
    patch: Option<Shown>,
    /// The file `d` asked for, read on `read-diff`.
    reading: Option<Picked>,
    hunk: usize,
    /// The row pressed last (`s:path`, `u:path`): a press on it again opens the file.
    last: Option<String>,
    /// What runs now (`Pushing…`); empty when idle. One action at a time: a press meanwhile does nothing.
    busy: String,
    job: Option<Act>,
    /// A settle window is open: the watch's changes wait for `settle`.
    settling: bool,
    /// The tab's props (`{ path, at }` from Files) and the last hand-over picked.
    props: Value,
    handed: f64,
}

impl Panel<Live> {
    pub fn new() -> Self {
        for k in [
            "up", "down", "[", "]", "t", "enter", "r", "s", "shift+s", "shift+u", "x", "shift+x", "c", "a", "shift+c",
            "p", "shift+p", "f", "b", "n", "z", "shift+d", "d", "h", "y",
        ] {
            orrery_view::bind_key(k);
        }
        // esc also closes the field while it is being edited.
        orrery_view::bind_key_always("escape");
        Panel::with(Live, &orrery_view::state())
    }
}

impl<H: Host> Panel<H> {
    fn with(h: H, s: &State) -> Self {
        let mut p = Panel {
            h,
            g: Controller::new(s.theme.desktop()),
            selected: 0,
            flat: changes::list_of(&s.settings) == ListForm::Flat,
            folded_staged: HashSet::new(),
            folded_unstaged: HashSet::new(),
            mode: Mode::List,
            ask: None,
            confirm: None,
            branches: Vec::new(),
            stashes: Vec::new(),
            pick: 0,
            patch: None,
            reading: None,
            hunk: 0,
            last: None,
            busy: String::new(),
            job: None,
            settling: false,
            props: Value::Null,
            handed: 0.0,
        };
        p.follow(s);
        p
    }

    /// The app's state: a new folder is read and watched; props handed over are kept for the pick.
    fn follow(&mut self, s: &State) {
        self.props = s.props.clone();
        let cwd = s.focused.as_ref().map(|a| a.cwd.as_str());
        if self.g.follow(&self.h, cwd) {
            self.mode = Mode::List;
            self.selected = 0;
            self.last = None;
            self.patch = None;
            self.settling = false;
        }
    }

    // ── Rows ───────────────────────────────────────────────────────────────────────────────────────────────────

    fn staged_rows(&self) -> Vec<Row<'_>> {
        rows(&self.g.changes().staged, !self.flat, &self.folded_staged)
    }
    fn unstaged_rows(&self) -> Vec<Row<'_>> {
        rows(&self.g.changes().unstaged, !self.flat, &self.folded_unstaged)
    }
    /// Every row, staged first: ↑/↓ move through both.
    fn all(&self) -> Vec<(bool, Row<'_>)> {
        let mut all: Vec<_> = self.staged_rows().into_iter().map(|r| (true, r)).collect();
        all.extend(self.unstaged_rows().into_iter().map(|r| (false, r)));
        all
    }
    fn current(&self) -> Option<(bool, Row<'_>)> {
        let mut all = self.all();
        if all.is_empty() {
            return None;
        }
        let i = self.selected.min(all.len() - 1);
        Some(all.swap_remove(i))
    }
    /// The selected file, or `None` on a folder or nothing.
    fn current_file(&self) -> Option<Picked> {
        match self.current()? {
            (staged, Row::File { change, .. }) => Some(Picked {
                staged,
                change: change.clone(),
            }),
            _ => None,
        }
    }
    fn clamp(&mut self) {
        let n = self.all().len();
        if self.selected >= n {
            self.selected = n.saturating_sub(1);
        }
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
        self.clamp();
    }
    /// Tree or Flat: shows at once and is saved; a refusal is said, the pick still holds for the run.
    fn set_flat(&mut self, flat: bool) {
        if flat == self.flat {
            return;
        }
        self.flat = flat;
        self.clamp();
        let why = match orrery_view::set_setting("list", if flat { "flat" } else { "tree" }) {
            Outcome::Ok(()) => return,
            Outcome::Refused { why, .. } | Outcome::Error(why) => why,
        };
        let v = if flat { "Flat" } else { "Tree" };
        self.h
            .notify(&format!("{v} holds until Changes closes, but was not saved: {why}"));
    }
    fn open(&self, change: &FileChange) {
        let Some(dir) = self.g.cwd() else { return };
        if let Some(why) = changes::open_file(&self.h, dir, change) {
            self.h.notify(&why);
        }
    }
    /// A row pressed (`staged`, its index in its section): it is selected; a folder folds, a file pressed twice opens.
    fn press(&mut self, staged: bool, i: usize) {
        let n = self.staged_rows().len();
        let row = if staged {
            self.staged_rows().get(i).cloned().map(own)
        } else {
            self.unstaged_rows().get(i).cloned().map(own)
        };
        let Some(row) = row else { return };
        self.selected = if staged { i } else { n + i };
        match row {
            Owned::Dir(key) => {
                self.last = None;
                self.fold(staged, &key);
            }
            Owned::File(change) => {
                let id = format!("{}:{}", if staged { "s" } else { "u" }, change.entry.path);
                if self.last.as_deref() == Some(id.as_str()) {
                    self.last = None;
                    self.open(&change);
                } else {
                    self.last = Some(id);
                }
            }
        }
    }
    /// A file handed over by the tab's props (`{ path, at }`) is selected once its change is listed, each once.
    fn place_hand(&mut self) {
        let Some(path) = self.props.get("path").and_then(Value::as_str) else {
            return;
        };
        let at = self.props.get("at").and_then(Value::as_f64).unwrap_or(0.0);
        if path.is_empty() || at == self.handed {
            return;
        }
        let Some(hd) = handed_change(self.g.changes(), path) else {
            return;
        };
        let i = self.all().iter().position(
            |(staged, r)| *staged == hd.staged && matches!(r, Row::File { change, .. } if change.entry.path == hd.path),
        );
        if let Some(i) = i {
            self.selected = i;
        }
        self.handed = at;
    }

    /// Destructive actions are off while a merge or rebase is half done; the reason shows instead.
    fn blocked(&mut self) -> bool {
        match pending_text(self.g.pending()) {
            Some(p) => {
                self.g.problem = Some(p);
                true
            }
            None => false,
        }
    }
    fn ok(&mut self, r: Option<Problem>) -> bool {
        match r {
            Some(p) => {
                self.g.problem = Some(p);
                false
            }
            None => true,
        }
    }

    // ── Lists ──────────────────────────────────────────────────────────────────────────────────────────────────

    fn read_branches(&mut self) {
        let Some(dir) = self.g.cwd() else { return };
        match changes::load_branches(&self.h, dir) {
            Err(p) => self.g.problem = Some(p),
            Ok(b) => {
                self.pick = b.iter().position(|b| b.current).unwrap_or(0);
                self.branches = b;
            }
        }
    }
    fn read_stashes(&mut self) {
        let Some(dir) = self.g.cwd() else { return };
        match changes::load_stashes(&self.h, dir) {
            Err(p) => self.g.problem = Some(p),
            Ok(s) => {
                self.pick = self.pick.min(s.len().saturating_sub(1));
                self.stashes = s;
            }
        }
    }
    fn read_patch(&mut self, file: Picked) {
        let Some(dir) = self.g.cwd() else { return };
        let shown = |patch, why: &str| Shown {
            file: file.clone(),
            patch,
            why: why.to_owned(),
        };
        let s = if changes::change_size(&self.h, dir, &file.change, file.staged) > HUGE {
            shown(None, "This file is over 1 MB: its change is not drawn. Open it with enter.")
        } else {
            match changes::load_patch(&self.h, dir, &file.change, file.staged) {
                Err(p) => shown(None, &format!("{} {}", p.why, p.fix)),
                Ok(p) if p.binary => shown(None, "This is a binary file: there are no lines to show."),
                Ok(p) if p.hunks.is_empty() => shown(
                    None,
                    if file.change.entry.kind == Kind::Untracked {
                        "A new file: stage it whole with s."
                    } else {
                        "No lines changed."
                    },
                ),
                Ok(p) => {
                    self.hunk = self.hunk.min(p.hunks.len() - 1);
                    shown(Some(p), "")
                }
            }
        };
        self.patch = Some(s);
    }

    // ── Actions ────────────────────────────────────────────────────────────────────────────────────────────────

    /// Show `a.label`, then run it on `work`.
    fn start(&mut self, a: Act) {
        if !self.busy.is_empty() || self.g.cwd().is_none() {
            return;
        }
        self.busy = a.label.clone();
        self.job = Some(a);
        orrery_view::after(0, WORK);
    }

    fn work(&mut self) {
        let Some(Act { job, done, .. }) = self.job.take() else {
            return;
        };
        let (h, done) = (&self.h, done.as_deref());
        let worked = match &job {
            Job::Stage(p) => self.g.run(h, |h, d| changes::stage(h, d, &[p.as_str()]), done),
            Job::Unstage(p) => self.g.run(h, |h, d| changes::unstage(h, d, &[p.as_str()]), done),
            Job::StageAll => self.g.run(h, changes::stage_all, done),
            Job::UnstageAll => self.g.run(h, changes::unstage_all, done),
            Job::Discard(f) => self.g.run(h, |h, d| changes::discard(h, d, f), done),
            Job::DiscardAll => self.g.run(h, changes::discard_all, done),
            Job::Commit { text, amend, .. } => self.g.run(h, |h, d| changes::commit(h, d, text, *amend), done),
            Job::Push(up) => self.g.push_now(h, *up),
            Job::Pull => self.g.run(h, changes::pull, done),
            Job::Fetch => self.g.run(h, changes::fetch, done),
            Job::CreateBranch(n) => self.g.run(h, |h, d| changes::create_branch(h, d, n), done),
            Job::Switch(n) => self.g.run(h, |h, d| changes::switch_to(h, d, n), done),
            Job::StashSave(m) => self.g.run(h, |h, d| changes::stash_save(h, d, m), done),
            Job::StashApply(r) => self.g.run(h, |h, d| changes::stash_apply(h, d, r), done),
            Job::StashDrop(r) => self.g.run(h, |h, d| changes::stash_drop(h, d, r), done),
            Job::Hunk(how, _, p, i) => self.g.run(h, |h, d| changes::apply_hunk(h, d, p, *i, *how), done),
        };
        self.busy.clear();
        match job {
            Job::CreateBranch(_) | Job::Switch(_) if worked => self.mode = Mode::List,
            Job::StashSave(_) | Job::StashDrop(_) => self.read_stashes(),
            Job::Commit { push: true, .. } if worked => self.push_or_ask(),
            Job::Hunk(_, file, ..) => self.read_patch(file),
            _ => {}
        }
        self.clamp();
    }

    fn submit(&mut self) {
        let Some(a) = self.ask.take() else { return };
        let c = self.g.changes();
        let (staged, branch) = (c.staged.len(), c.branch.clone());
        match a.kind {
            AskKind::Branch => {
                if !self.ok(branch_problem(&a.text, &self.branches)) {
                    return;
                }
                let done = format!("On {}.", a.text.trim());
                self.start(act("Creating the branch…", Job::CreateBranch(a.text), Some(done)));
            }
            AskKind::Stash => self.start(act("Stashing…", Job::StashSave(a.text), Some("Stashed the changes.".into()))),
            kind => {
                let amend = kind == AskKind::Amend;
                if !self.ok(commit_problem(&a.text, staged, amend, self.g.pending())) {
                    return;
                }
                let (label, done) = if amend {
                    ("Amending…", "Amended the last commit.".to_owned())
                } else {
                    ("Committing…", format!("Committed on {branch}."))
                };
                let job = Job::Commit {
                    text: a.text,
                    amend,
                    push: kind == AskKind::CommitPush,
                };
                self.start(act(label, job, Some(done)));
            }
        }
    }
    fn push_or_ask(&mut self) {
        let push = |up| act("Pushing…", Job::Push(up), None);
        if !self.g.needs_upstream() {
            return self.start(push(false));
        }
        let b = &self.g.changes().branch;
        self.confirm = Some(Confirm {
            text: format!("{b} tracks no remote branch. Push it and track it (--set-upstream)?"),
            yes: push(true),
        });
    }
    fn toggle_file(&mut self) {
        let Some(f) = self.current_file() else { return };
        let path = f.change.entry.path;
        self.start(if f.staged {
            act("Unstaging…", Job::Unstage(path.clone()), Some(format!("Unstaged {path}")))
        } else {
            act("Staging…", Job::Stage(path.clone()), Some(format!("Staged {path}")))
        });
    }
    fn discard_file(&mut self) {
        let Some(f) = self.current_file() else { return };
        if self.blocked() {
            return;
        }
        if f.staged {
            self.g.problem = Some(Problem::new(
                "This file's change is staged.",
                "Unstage it with s first; discard puts back only what is not staged.",
            ));
            return;
        }
        let c = f.change;
        let path = c.entry.path.clone();
        let text = if c.entry.kind == Kind::Untracked {
            format!("Delete {path}? It is not in git: it cannot be brought back.")
        } else {
            format!("Throw away the changes to {path}? They cannot be brought back.")
        };
        self.confirm = Some(Confirm {
            text,
            yes: act("Discarding…", Job::Discard(c), Some(format!("Discarded {path}"))),
        });
    }
    fn hunk_act(&mut self, discard: bool) {
        let Some(Shown {
            file, patch: Some(patch), ..
        }) = &self.patch
        else {
            return;
        };
        let (file, patch, i) = (file.clone(), patch.clone(), self.hunk);
        if !discard {
            let (how, label) = if file.staged {
                (HunkAction::Unstage, "Unstaging the hunk…")
            } else {
                (HunkAction::Stage, "Staging the hunk…")
            };
            return self.start(act(label, Job::Hunk(how, file, patch, i), None));
        }
        if file.staged {
            self.g.problem = Some(Problem::new(
                "This hunk is staged.",
                "Unstage it with h first; discard throws away only what is not staged.",
            ));
            return;
        }
        if self.blocked() {
            return;
        }
        self.confirm = Some(Confirm {
            text: "Throw away this hunk? It cannot be brought back.".into(),
            yes: act("Discarding the hunk…", Job::Hunk(HunkAction::Discard, file, patch, i), None),
        });
    }
    fn step(&mut self, d: isize) {
        let within = |i: usize, n: usize| (i as isize + d).clamp(0, n.saturating_sub(1) as isize) as usize;
        match self.mode {
            Mode::List => self.selected = within(self.selected, self.all().len()),
            Mode::Diff => {
                let n = self.patch.as_ref().and_then(|p| p.patch.as_ref()).map_or(1, |p| p.hunks.len());
                self.hunk = within(self.hunk, n);
            }
            Mode::Branches => self.pick = within(self.pick, self.branches.len()),
            Mode::Stashes => self.pick = within(self.pick, self.stashes.len()),
        }
    }
    fn enter(&mut self) {
        match self.mode {
            Mode::Branches => {
                let Some(b) = self.branches.get(self.pick).filter(|b| !b.current).map(|b| b.name.clone()) else {
                    return;
                };
                if self.blocked() {
                    return;
                }
                self.start(act(format!("Switching to {b}…"), Job::Switch(b.clone()), Some(format!("On {b}."))));
            }
            Mode::Stashes => {
                let Some(r) = self.stashes.get(self.pick).map(|s| s.reference.clone()) else {
                    return;
                };
                if self.blocked() {
                    return;
                }
                self.start(act("Applying the stash…", Job::StashApply(r.clone()), Some(format!("Applied {r}."))));
            }
            Mode::Diff => {}
            Mode::List => match self.current().map(|(s, r)| (s, own(r))) {
                Some((staged, Owned::Dir(key))) => self.fold(staged, &key),
                Some((_, Owned::File(c))) => self.open(&c),
                None => {}
            },
        }
    }

    /// A key while the view has the keys. While a confirm line is up only y, n and esc act; while a field is up its
    /// own keys do.
    fn key(&mut self, k: &str) {
        match k {
            "escape" => {
                if self.confirm.take().is_some() || self.ask.take().is_some() || self.g.problem.take().is_some() {
                    return;
                }
                self.mode = Mode::List;
                return;
            }
            "n" => {
                if self.confirm.take().is_some() {
                    return;
                }
                if self.ask.is_none() && self.mode == Mode::Branches {
                    self.ask = Some(Ask {
                        kind: AskKind::Branch,
                        text: String::new(),
                    });
                }
                return;
            }
            "y" => {
                if let Some(c) = self.confirm.take() {
                    self.start(c.yes);
                }
                return;
            }
            _ => {}
        }
        if self.confirm.is_some() || self.ask.is_some() {
            return;
        }
        let list = self.mode == Mode::List;
        let ask = |kind| {
            Some(Ask {
                kind,
                text: String::new(),
            })
        };
        match k {
            "up" | "[" => self.step(-1),
            "down" | "]" => self.step(1),
            "enter" => self.enter(),
            "r" => {
                self.g.refresh(&self.h);
                match self.mode {
                    Mode::Branches => self.read_branches(),
                    Mode::Stashes => self.read_stashes(),
                    Mode::Diff => {
                        if let Some(f) = self.patch.as_ref().map(|p| p.file.clone()) {
                            self.read_patch(f);
                        }
                    }
                    Mode::List => {}
                }
            }
            "x" if self.mode == Mode::Diff => self.hunk_act(true),
            "h" if self.mode == Mode::Diff => self.hunk_act(false),
            "z" if self.mode == Mode::Stashes => {
                if !self.blocked() {
                    self.ask = ask(AskKind::Stash);
                }
            }
            "shift+d" if self.mode == Mode::Stashes => {
                if let Some(s) = self.stashes.get(self.pick) {
                    let r = s.reference.clone();
                    self.confirm = Some(Confirm {
                        text: format!("Delete {r} ({})? It cannot be brought back.", s.text),
                        yes: act("Dropping…", Job::StashDrop(r.clone()), Some(format!("Dropped {r}."))),
                    });
                }
            }
            _ if !list => {}
            "t" => self.set_flat(!self.flat),
            "s" => self.toggle_file(),
            "shift+s" => self.start(act("Staging everything…", Job::StageAll, Some("Staged every change.".into()))),
            "shift+u" => {
                self.start(act("Unstaging everything…", Job::UnstageAll, Some("Unstaged every change.".into())))
            }
            "x" => self.discard_file(),
            "shift+x" => {
                if !self.blocked() {
                    self.confirm = Some(Confirm {
                        text: "Throw away every change, staged and untracked files too? It cannot be brought back."
                            .into(),
                        yes: act("Discarding everything…", Job::DiscardAll, Some("Discarded every change.".into())),
                    });
                }
            }
            "c" => self.ask = ask(AskKind::Commit),
            "a" => self.ask = ask(AskKind::Amend),
            "shift+c" => self.ask = ask(AskKind::CommitPush),
            "p" => self.push_or_ask(),
            "shift+p" => {
                if !self.blocked() {
                    self.start(act("Pulling…", Job::Pull, Some("Pulled.".into())));
                }
            }
            "f" => self.start(act("Fetching…", Job::Fetch, Some("Fetched.".into()))),
            "b" => {
                self.mode = Mode::Branches;
                self.read_branches();
            }
            "z" => {
                self.mode = Mode::Stashes;
                self.pick = 0;
                self.read_stashes();
            }
            "d" => {
                if let Some(f) = self.current_file() {
                    self.mode = Mode::Diff;
                    self.hunk = 0;
                    self.patch = None;
                    self.reading = Some(f);
                    orrery_view::after(0, READ_DIFF);
                }
            }
            _ => {}
        }
    }

    /// Every event the view hears.
    pub fn on(&mut self, event: &str, data: &Value) {
        let index = |prefix: &str| event.strip_prefix(prefix).and_then(|i| i.parse::<usize>().ok());
        match event {
            "state" => self.follow(&orrery_view::state()),
            WORK => self.work(),
            SETTLE => {
                self.settling = false;
                self.g.tick(&self.h);
            }
            READ_DIFF => {
                if let Some(f) = self.reading.take() {
                    self.read_patch(f);
                }
            }
            "mode" => self.set_flat(data.as_str() == Some("Flat")),
            "ask:text" => {
                if let Some(a) = &mut self.ask {
                    a.text = data.as_str().unwrap_or_default().to_owned();
                }
            }
            "ask:submit" => self.submit(),
            e if e.starts_with("key:") => self.key(&e["key:".len()..]),
            e if e.starts_with("watch:") => {
                self.g.on_watch(&e["watch:".len()..], data.as_str().unwrap_or_default());
                if !self.settling {
                    self.settling = true;
                    orrery_view::after(SETTLE_MS, SETTLE);
                }
            }
            _ => {
                if let Some(i) = index("row:s:") {
                    self.press(true, i);
                } else if let Some(i) = index("row:u:") {
                    self.press(false, i);
                } else if let Some(i) = index("pick:") {
                    self.pick = i;
                } else if let Some(i) = index("hunk:") {
                    self.hunk = i;
                }
            }
        }
        self.place_hand();
    }

    // ── Drawing ────────────────────────────────────────────────────────────────────────────────────────────────

    pub fn view(&self) -> Node {
        let cwd = self.g.cwd().is_some();
        view()
            .style(json!({ "flex": 1, "flexDirection": "column" }))
            .children(self.header().filter(|_| cwd))
            .child(scroll().style(json!({ "flexGrow": 1 })).child(if cwd {
                self.content()
            } else {
                text("Open an agent to see the changes in its folder.")
            }))
            .child(self.foot())
    }

    /// Pinned above the scroll: the toggle, `branch · n files` and `↑2 ↓1` once there is something to show.
    fn header(&self) -> Option<Node> {
        let Some(Ok(c)) = &self.g.state else { return None };
        let files = c.staged.len() + c.unstaged.len();
        let badge = sync_text(self.g.sync.as_ref(), c.detached);
        let upstream = self.g.sync.as_ref().is_some_and(|s| !s.upstream.is_empty());
        Some(
            view()
                .style(json!({ "flexDirection": "row" }))
                .child(text(" "))
                .children((files > 0).then(|| {
                    el("Toggle")
                        .prop("options", json!(["Tree", "Flat"]))
                        .prop("value", if self.flat { "Flat" } else { "Tree" })
                        .on("change", "mode")
                }))
                .child(view().style(json!({ "flexGrow": 1 })))
                .children((!badge.is_empty()).then(|| {
                    text(format!("{badge} ")).style(json!({ "color": token(if upstream { "lv" } else { "at" }) }))
                }))
                .child(muted(if c.detached {
                    format!("detached {} ", c.branch)
                } else {
                    head_text(&c.branch, files)
                })),
        )
    }

    /// Under the list: what runs, a failure, a confirm line or a field, then the keys.
    fn foot(&self) -> Node {
        let hints: &[&str] = match self.mode {
            Mode::Diff => &DIFF_HINTS,
            Mode::Branches => &BRANCH_HINTS,
            Mode::Stashes => &STASH_HINTS,
            Mode::List => &HINTS,
        };
        let p = &self.g.problem;
        let pending = pending_text(self.g.pending()).filter(|_| p.is_none());
        view()
            .style(json!({ "flexDirection": "column" }))
            .children((!self.busy.is_empty()).then(|| notice("info", &self.busy)))
            .children(p.as_ref().map(|p| notice("er", &p.why)))
            .children(
                p.as_ref()
                    .map(|p| text(format!(" {} · esc hide", p.fix)).style(json!({ "color": token("d2") }))),
            )
            .children(pending.map(|p| notice("at", &p.why)))
            .children(self.confirm.as_ref().map(|c| notice("at", &format!("{}  y yes · n no", c.text))))
            .children(self.ask.as_ref().map(|a| {
                el("Field")
                    .prop("label", format!("{} · enter ok · esc cancel", a.kind.label()))
                    .prop("value", a.text.as_str())
                    .prop("autoFocus", true)
                    .on("change", "ask:text")
                    .on("submit", "ask:submit")
            }))
            .children(hints.iter().map(|h| muted(format!(" {h}"))))
    }

    fn content(&self) -> Node {
        match self.mode {
            Mode::Branches => self.list(
                self.branches.iter().map(|b| {
                    let remote = b.remote.as_ref().map(|r| format!("  ({r})")).unwrap_or_default();
                    format!("{}{}{remote}", if b.current { "● " } else { "  " }, b.name)
                }),
                "No branches yet: make the first commit.",
            ),
            Mode::Stashes => self.list(
                self.stashes.iter().map(|s| format!("{}  {}", s.reference, s.text)),
                "No stashes. z puts every change away.",
            ),
            Mode::Diff => self.diff(),
            Mode::List => self.body(),
        }
    }

    fn list(&self, items: impl Iterator<Item = String>, empty: &str) -> Node {
        let items: Vec<Node> = items
            .enumerate()
            .map(|(i, t)| {
                el("Row")
                    .prop("text", t)
                    .prop("selected", i == self.pick)
                    .on("press", &format!("pick:{i}"))
            })
            .collect();
        if items.is_empty() {
            return text(empty);
        }
        view().children(items)
    }

    fn diff(&self) -> Node {
        let Some(p) = &self.patch else {
            return text("Reading the change…");
        };
        let side = if p.file.staged { "staged" } else { "unstaged" };
        let name = muted(format!(" {} · {side}", p.file.change.entry.path));
        let Some(patch) = &p.patch else {
            return view().child(name).child(text(&p.why));
        };
        view().child(name).children(patch.hunks.iter().enumerate().map(|(i, h)| {
            let on = i == self.hunk;
            view()
                .child(
                    text(format!("{}{}", if on { "▸" } else { " " }, h[0]))
                        .style(json!({ "color": token(if on { "ac" } else { "ch" }), "fontWeight": if on { "700" } else { "400" } }))
                        .on("press", &format!("hunk:{i}")),
                )
                .children(h[1..].iter().map(|l| {
                    let tone = match l.as_bytes().first() {
                        Some(b'+') => "ok",
                        Some(b'-') => "er",
                        _ => "d2",
                    };
                    text(format!(" {}", l.trim_end_matches('\r')))
                        .prop("numberOfLines", 1)
                        .style(json!({ "color": token(tone) }))
                }))
        }))
    }

    fn body(&self) -> Node {
        let c = match &self.g.state {
            None => return text("Reading git…"),
            Some(Err(p)) => return view().child(text(&p.why)).child(text(&p.fix)),
            Some(Ok(c)) => c,
        };
        if c.staged.is_empty() && c.unstaged.is_empty() {
            return text("No changes: the folder matches the last commit.");
        }
        let n = self.staged_rows().len();
        let line = |section: &str, r: &Row, i: usize, selected: bool| {
            let key = match r {
                Row::Dir { key, .. } => format!("{section}:d:{key}"),
                Row::File { change, .. } => format!("{section}:{}", change.entry.path),
            };
            let mut row = el("Row").key(key);
            if let Value::Object(props) = row_props(r, selected) {
                for (k, v) in props {
                    row = row.prop(&k, v);
                }
            }
            row.on("press", &format!("row:{section}:{i}"))
        };
        view()
            .children((!c.staged.is_empty()).then(|| muted(" Staged")))
            .children(self.staged_rows().iter().enumerate().map(|(i, r)| line("s", r, i, i == self.selected)))
            .children((!c.unstaged.is_empty()).then(|| muted(" Unstaged")))
            .children(
                self.unstaged_rows()
                    .iter()
                    .enumerate()
                    .map(|(i, r)| line("u", r, i, n + i == self.selected)),
            )
    }
}

/// A row without its borrow, to act on after `self` changes.
enum Owned {
    Dir(String),
    File(FileChange),
}

fn own(r: Row) -> Owned {
    match r {
        Row::Dir { key, .. } => Owned::Dir(key),
        Row::File { change, .. } => Owned::File(change.clone()),
    }
}

fn muted(s: impl Into<String>) -> Node {
    el("Muted").text(s)
}

fn notice(kind: &str, s: &str) -> Node {
    el("Notice").prop("kind", kind).prop("text", s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::double::{Answer, Double, exit, ok};
    use orrery_view::{Agent, Event, flatten, testing};

    const STATUS: &str = "exec git --no-optional-locks status --porcelain=v1 -z";
    const TRACK: &str = "exec git --no-optional-locks for-each-ref --format=%(upstream:short)%00%(upstream:track,nobracket) refs/heads/main";
    const PENDING: &str =
        "exec git --no-optional-locks rev-parse --revs-only --symbolic MERGE_HEAD REBASE_HEAD CHERRY_PICK_HEAD";
    const HEAD: &str = "exec git --no-optional-locks symbolic-ref --short -q HEAD";

    /// One staged file, two unstaged in `src/`, on `main` two ahead of `origin/main`.
    fn answers() -> Vec<(&'static str, Answer)> {
        vec![
            (STATUS, ok("M  s.ts\0 M src/a.ts\0 M src/b.ts\0")),
            ("exec git --no-optional-locks diff --numstat -z", ok("")),
            ("exec git --no-optional-locks diff --cached --numstat -z", ok("")),
            (HEAD, ok("main\n")),
            (TRACK, ok("origin/main\0ahead 2\n")),
            (PENDING, ok("")),
            ("exec git --no-optional-locks rev-parse --show-toplevel", ok("/r\n")),
        ]
    }

    fn state() -> State {
        State {
            focused: Some(Agent {
                cwd: "/r".into(),
                ..Agent::default()
            }),
            ..State::default()
        }
    }

    fn panel_with(extra: Vec<(&str, Answer)>, s: State) -> Panel<Double> {
        let d = Double::new(answers());
        for (k, a) in extra {
            d.set(k, a);
        }
        Panel::with(d, &s)
    }

    fn panel(extra: Vec<(&str, Answer)>) -> Panel<Double> {
        panel_with(extra, state())
    }

    /// Every element as `Kind: text`, a Notice's, a Row's or a Field's from its props.
    fn drawn(p: &Panel<Double>) -> Vec<String> {
        flatten(&p.view())
            .into_iter()
            .map(|e| {
                let props = Event::new("", &e.props).data;
                let t = e.text.clone().or_else(|| {
                    ["text", "label"]
                        .iter()
                        .find_map(|k| props.get(*k).and_then(Value::as_str))
                        .map(str::to_owned)
                });
                format!("{}: {}", e.kind, t.unwrap_or_default())
            })
            .collect()
    }

    fn has(p: &Panel<Double>, line: &str) -> bool {
        drawn(p).iter().any(|l| l == line)
    }

    fn key(p: &mut Panel<Double>, k: &str) {
        p.on(&format!("key:{k}"), &Value::Null);
    }

    fn work(p: &mut Panel<Double>) {
        p.on(WORK, &Value::Null);
    }

    fn ran(p: &Panel<Double>, args: &str) -> bool {
        p.h.ran().iter().any(|r| r == args)
    }

    fn notified(p: &Panel<Double>) -> Vec<String> {
        p.h.calls().into_iter().filter(|c| c.f == "notify").map(|c| c.args[0].clone()).collect()
    }

    #[test]
    fn the_header_has_the_toggle_the_badge_and_branch_n_files() {
        let p = panel(vec![]);
        let a = flatten(&p.view());
        let kinds: Vec<&str> = a.iter().take(7).map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["View", "View", "Text", "Toggle", "View", "Text", "Muted"]);
        assert_eq!(a[3].props, r#"{"options":["Tree","Flat"],"value":"Tree"}"#);
        assert_eq!(a[5].text.as_deref(), Some("↑2 "));
        assert_eq!(a[5].props, r#"{"style":{"color":"$lv"}}"#);
        assert_eq!(a[6].text.as_deref(), Some("main · 3 files "));
        assert_eq!(a[7].kind, "Scroll", "the header is pinned above the scroll");
    }

    #[test]
    fn a_detached_head_reads_detached_sha_and_has_no_badge() {
        let p = panel(vec![
            (HEAD, exit("", 1, "")),
            ("exec git --no-optional-locks rev-parse --short HEAD", ok("abc123\n")),
        ]);
        assert!(has(&p, "Muted: detached abc123 "));
        assert!(!drawn(&p).iter().any(|l| l.starts_with("Text: ↑")));
    }

    #[test]
    fn no_agent_and_no_changes_say_so() {
        let p = panel_with(vec![], State::default());
        assert!(has(&p, "Text: Open an agent to see the changes in its folder."));
        assert!(!drawn(&p).iter().any(|l| l.starts_with("Toggle")));
        let p = panel(vec![(STATUS, ok(""))]);
        assert!(has(&p, "Text: No changes: the folder matches the last commit."));
        assert!(!drawn(&p).iter().any(|l| l.starts_with("Toggle")), "nothing to switch");
    }

    #[test]
    fn t_switches_tree_and_flat_saves_it_and_says_when_it_was_not_saved() {
        let p = panel_with(
            vec![],
            State {
                settings: json!({ "list": "flat" }),
                ..state()
            },
        );
        assert!(p.flat, "read from the setting");
        assert!(has(&p, "Row: src/a.ts"));

        let mut p = panel(vec![]);
        assert!(has(&p, "Row: src/") && has(&p, "Row: a.ts"));
        testing::answer_run("orrery:set-setting", &json!({}));
        key(&mut p, "t");
        assert!(p.flat && has(&p, "Row: src/a.ts"));
        assert!(notified(&p).is_empty());
        testing::refuse_run("orrery:set-setting", "not declared", "declare it");
        p.on("mode", &json!("Tree"));
        assert!(!p.flat);
        assert_eq!(notified(&p), ["Tree holds until Changes closes, but was not saved: not declared"]);
        testing::reset();
    }

    #[test]
    fn arrows_and_brackets_move_through_both_sections() {
        let mut p = panel(vec![]);
        assert_eq!(p.selected, 0, "the staged file first");
        for _ in 0..5 {
            key(&mut p, "down");
        }
        assert_eq!(p.selected, 3, "the last unstaged row, no further");
        key(&mut p, "[");
        key(&mut p, "up");
        assert_eq!(p.selected, 1);
        key(&mut p, "]");
        assert_eq!(p.selected, 2);
    }

    #[test]
    fn enter_folds_a_folder_and_opens_a_file_a_second_press_opens_too() {
        let mut p = panel(vec![]);
        key(&mut p, "down"); // src/
        key(&mut p, "enter");
        assert!(has(&p, "Row: src/") && !has(&p, "Row: a.ts"), "folded");
        key(&mut p, "enter");
        assert!(has(&p, "Row: a.ts"), "open again");
        p.on("row:u:1", &Value::Null);
        assert_eq!(p.selected, 2, "a press selects");
        assert_eq!(p.h.count("run"), 0);
        p.on("row:u:1", &Value::Null);
        let open = p.h.calls().into_iter().find(|c| c.f == "run").unwrap();
        assert_eq!(open.args, ["open-file", "/r/src/a.ts", "/r"]);
        key(&mut p, "enter");
        assert_eq!(p.h.count("run"), 2, "enter on a file opens it");
    }

    #[test]
    fn s_stages_or_unstages_the_row_busy_first_one_action_at_a_time() {
        let mut p = panel(vec![
            ("exec git reset -q -- s.ts", ok("")),
            ("exec git add -- src/a.ts", ok("")),
            ("exec git add --all", ok("")),
            ("exec git reset -q -- .", ok("")),
        ]);
        key(&mut p, "s");
        assert!(has(&p, "Notice: Unstaging…"), "busy drawn before the call");
        key(&mut p, "shift+s");
        assert!(has(&p, "Notice: Unstaging…"), "a press meanwhile does nothing");
        work(&mut p);
        assert!(ran(&p, "reset -q -- s.ts") && !ran(&p, "add --all"));
        assert!(!has(&p, "Notice: Unstaging…"));
        assert_eq!(notified(&p), ["Unstaged s.ts"]);
        p.selected = 2;
        key(&mut p, "s");
        work(&mut p);
        assert!(ran(&p, "add -- src/a.ts"));
        key(&mut p, "shift+s");
        assert!(has(&p, "Notice: Staging everything…"));
        work(&mut p);
        key(&mut p, "shift+u");
        work(&mut p);
        assert!(ran(&p, "add --all") && ran(&p, "reset -q -- ."));
        assert_eq!(notified(&p)[2..], ["Staged every change.", "Unstaged every change."]);
    }

    #[test]
    fn x_asks_first_n_says_no_y_discards_shift_x_throws_everything_away() {
        let mut p = panel(vec![
            ("exec git restore --worktree -- src/a.ts", ok("")),
            ("exec git reset --hard -q", ok("")),
            ("exec git clean -f -d -q", ok("")),
        ]);
        key(&mut p, "x");
        assert!(has(&p, "Notice: This file's change is staged."), "a staged file is not discarded");
        assert!(has(&p, "Text:  Unstage it with s first; discard puts back only what is not staged. · esc hide"));
        key(&mut p, "escape");
        p.selected = 2;
        key(&mut p, "x");
        let line = "Notice: Throw away the changes to src/a.ts? They cannot be brought back.  y yes · n no";
        assert!(has(&p, line));
        key(&mut p, "s");
        assert!(p.busy.is_empty(), "only y, n and esc act while it asks");
        key(&mut p, "n");
        assert!(!has(&p, line));
        key(&mut p, "x");
        key(&mut p, "y");
        assert!(has(&p, "Notice: Discarding…"));
        work(&mut p);
        assert!(ran(&p, "restore --worktree -- src/a.ts"));
        key(&mut p, "shift+x");
        assert!(has(
            &p,
            "Notice: Throw away every change, staged and untracked files too? It cannot be brought back.  y yes · n no"
        ));
        key(&mut p, "y");
        work(&mut p);
        assert!(ran(&p, "reset --hard -q") && ran(&p, "clean -f -d -q"));
    }

    #[test]
    fn c_asks_for_a_message_and_commits_shift_c_pushes_after() {
        let mut p = panel(vec![
            ("exec git commit -q -m fix it", ok("")),
            ("exec git push", ok("")),
        ]);
        key(&mut p, "c");
        assert!(has(&p, "Field: Commit message · enter ok · esc cancel"));
        p.on("ask:submit", &Value::Null);
        assert!(has(&p, "Notice: The commit has no message."));
        key(&mut p, "escape");
        key(&mut p, "a");
        assert!(has(&p, "Field: Amend: new message (empty keeps the last) · enter ok · esc cancel"));
        key(&mut p, "escape");
        assert!(p.ask.is_none(), "esc cancels the field");
        key(&mut p, "shift+c");
        assert!(has(&p, "Field: Commit and push: message · enter ok · esc cancel"));
        p.on("ask:text", &json!("fix it"));
        p.on("ask:submit", &Value::Null);
        assert!(has(&p, "Notice: Committing…"));
        work(&mut p);
        assert!(ran(&p, "commit -q -m fix it"));
        assert!(has(&p, "Notice: Pushing…"), "the push follows");
        work(&mut p);
        assert!(ran(&p, "push"));
        assert_eq!(notified(&p), ["Committed on main.", "Pushed main."]);
    }

    #[test]
    fn p_asks_before_setting_the_upstream_shift_p_pulls_f_fetches() {
        let mut p = panel(vec![
            (TRACK, ok("\0\n")),
            ("exec git --no-optional-locks remote", ok("origin\n")),
            ("exec git push --set-upstream origin main", ok("")),
            ("exec git pull --ff-only", ok("")),
            ("exec git fetch", ok("")),
        ]);
        assert!(has(&p, "Text: no upstream "));
        key(&mut p, "p");
        assert!(has(
            &p,
            "Notice: main tracks no remote branch. Push it and track it (--set-upstream)?  y yes · n no"
        ));
        key(&mut p, "y");
        work(&mut p);
        assert!(ran(&p, "push --set-upstream origin main"));
        key(&mut p, "shift+p");
        assert!(has(&p, "Notice: Pulling…"));
        work(&mut p);
        key(&mut p, "f");
        assert!(has(&p, "Notice: Fetching…"));
        work(&mut p);
        assert!(ran(&p, "pull --ff-only") && ran(&p, "fetch"));
    }

    const BRANCHES: &str = "exec git --no-optional-locks for-each-ref --format=%(refname)%00%(HEAD)%00%(upstream:short) refs/heads refs/remotes";

    #[test]
    fn b_lists_branches_enter_switches_n_makes_one() {
        let mut p = panel(vec![
            (BRANCHES, ok("refs/heads/main\0*\0origin/main\nrefs/heads/dev\0 \0\nrefs/remotes/origin/feat\0 \0\n")),
            ("exec git switch dev", ok("")),
            ("exec git switch -c feat/x", ok("")),
        ]);
        key(&mut p, "b");
        assert!(has(&p, "Row: ● main") && has(&p, "Row:   dev") && has(&p, "Row:   feat  (origin)"));
        assert!(has(&p, &format!("Muted:  {}", BRANCH_HINTS[0])));
        key(&mut p, "enter");
        assert!(p.busy.is_empty(), "the branch checked out is not switched to");
        key(&mut p, "down");
        key(&mut p, "enter");
        assert!(has(&p, "Notice: Switching to dev…"));
        work(&mut p);
        assert!(ran(&p, "switch dev") && p.mode == Mode::List);
        key(&mut p, "n");
        assert!(p.ask.is_none(), "n makes a branch only in the list of branches");
        key(&mut p, "b");
        key(&mut p, "n");
        assert!(has(&p, "Field: New branch name · enter ok · esc cancel"));
        p.on("ask:text", &json!("dev"));
        p.on("ask:submit", &Value::Null);
        assert!(has(&p, "Notice: A branch named dev exists already."));
        key(&mut p, "n");
        p.on("ask:text", &json!("feat/x"));
        p.on("ask:submit", &Value::Null);
        work(&mut p);
        assert!(ran(&p, "switch -c feat/x"));
        assert_eq!(notified(&p), ["On dev.", "On feat/x."]);
    }

    const STASHES: &str = "exec git --no-optional-locks stash list --format=%gd%x00%s";

    #[test]
    fn z_lists_stashes_enter_applies_shift_d_drops_z_again_stashes() {
        let mut p = panel(vec![
            (STASHES, ok("stash@{0}\0On main: wip\n")),
            ("exec git stash apply stash@{0}", ok("")),
            ("exec git stash drop stash@{0}", ok("")),
            ("exec git stash push --include-untracked -m more", ok("")),
        ]);
        key(&mut p, "z");
        assert!(has(&p, "Row: stash@{0}  On main: wip"));
        assert!(has(&p, &format!("Muted:  {}", STASH_HINTS[0])));
        key(&mut p, "enter");
        assert!(has(&p, "Notice: Applying the stash…"));
        work(&mut p);
        key(&mut p, "shift+d");
        assert!(has(&p, "Notice: Delete stash@{0} (On main: wip)? It cannot be brought back.  y yes · n no"));
        key(&mut p, "y");
        work(&mut p);
        key(&mut p, "z");
        assert!(has(&p, "Field: Stash message (optional) · enter ok · esc cancel"));
        p.on("ask:text", &json!("more"));
        p.on("ask:submit", &Value::Null);
        work(&mut p);
        assert!(ran(&p, "stash apply stash@{0}") && ran(&p, "stash drop stash@{0}"));
        assert!(ran(&p, "stash push --include-untracked -m more"));
        p.h.set(STASHES, ok(""));
        key(&mut p, "r");
        assert!(has(&p, "Text: No stashes. z puts every change away."));
    }

    #[test]
    fn d_shows_the_hunks_h_stages_one_x_asks_to_discard_it() {
        let diff = "diff --git a/src/a.ts b/src/a.ts\n--- a/src/a.ts\n+++ b/src/a.ts\n@@ -1 +1 @@\n-a\n+b\n@@ -9 +9 @@\n-c\n+d\n";
        let mut p = panel(vec![
            ("exec git --no-optional-locks cat-file -s :src/a.ts", ok("10\n")),
            ("exec git --no-optional-locks diff --no-color --no-ext-diff -M -- src/a.ts", ok(diff)),
            ("exec git --no-optional-locks rev-parse --absolute-git-dir", ok("/r/.git\n")),
            ("exec git apply --cached --whitespace=nowarn /r/.git/orrery-hunk.patch", ok("")),
        ]);
        p.selected = 2;
        key(&mut p, "d");
        assert!(has(&p, "Text: Reading the change…"), "drawn before the read");
        p.on(READ_DIFF, &Value::Null);
        let a = drawn(&p);
        let at = a.iter().position(|l| l == "Muted:  src/a.ts · unstaged").unwrap();
        assert_eq!(a[at + 1..at + 9], [
            "View: ", "Text: ▸@@ -1 +1 @@", "Text:  -a", "Text:  +b", "View: ", "Text:  @@ -9 +9 @@", "Text:  -c", "Text:  +d"
        ]);
        assert!(has(&p, &format!("Muted:  {}", DIFF_HINTS[0])));
        key(&mut p, "]");
        assert!(has(&p, "Text: ▸@@ -9 +9 @@"));
        key(&mut p, "h");
        assert!(has(&p, "Notice: Staging the hunk…"));
        work(&mut p);
        assert!(ran(&p, "apply --cached --whitespace=nowarn /r/.git/orrery-hunk.patch"));
        assert_eq!(p.h.writes()[0].1, "diff --git a/src/a.ts b/src/a.ts\n--- a/src/a.ts\n+++ b/src/a.ts\n@@ -9 +9 @@\n-c\n+d\n");
        key(&mut p, "x");
        assert!(has(&p, "Notice: Throw away this hunk? It cannot be brought back.  y yes · n no"));
        key(&mut p, "escape");
        key(&mut p, "escape");
        assert_eq!(p.mode, Mode::List, "esc goes back to the list");
    }

    #[test]
    fn a_merge_half_done_shows_and_blocks_esc_hides_the_problem() {
        let mut p = panel(vec![(PENDING, ok("MERGE_HEAD\n"))]);
        let why = "Notice: A merge is in progress: discard, stash and switching are off until it ends.";
        assert!(has(&p, why));
        key(&mut p, "shift+x");
        assert!(p.confirm.is_none(), "blocked");
        let a = drawn(&p);
        assert_eq!(a.iter().filter(|l| *l == why).count(), 1, "the problem, the pending line hidden under it");
        assert!(a.iter().any(|l| l.ends_with(" · esc hide")));
        key(&mut p, "escape");
        assert!(p.g.problem.is_none() && has(&p, why));
    }

    #[test]
    fn a_failed_action_shows_gits_words_and_the_fix() {
        let mut p = panel(vec![]);
        p.selected = 2;
        key(&mut p, "s");
        work(&mut p); // the double has no answer for `git add`
        assert!(p.g.problem.is_some());
        assert!(drawn(&p).iter().any(|l| l.starts_with("Notice: the test double has no answer")));
    }

    #[test]
    fn the_key_lines_follow_the_mode() {
        let p = panel(vec![]);
        let muted: Vec<String> = drawn(&p).into_iter().filter(|l| l.starts_with("Muted: ")).collect();
        let hints: Vec<String> = HINTS.iter().map(|h| format!("Muted:  {h}")).collect();
        assert_eq!(muted[muted.len() - 3..], hints[..]);
    }

    #[test]
    fn a_file_handed_over_is_selected_once_listed() {
        let mut p = panel_with(
            vec![],
            State {
                props: json!({ "path": r"C:\r\SRC\b.ts", "at": 1 }),
                ..state()
            },
        );
        p.on("", &Value::Null);
        assert_eq!(p.selected, 3);
        key(&mut p, "up");
        p.on("", &Value::Null);
        assert_eq!(p.selected, 2, "each hand-over once");
    }

    #[test]
    fn a_change_on_disk_is_read_once_the_window_settles() {
        let mut p = panel(vec![("exec git --no-optional-locks check-ignore -z -- /r/src", exit("", 1, ""))]);
        p.h.set(STATUS, ok(" M src/a.ts\0"));
        p.on("watch:w1", &json!("/r/src/a.ts"));
        assert!(p.settling && has(&p, "Row: s.ts"), "gathered, not read yet");
        p.on(SETTLE, &Value::Null);
        assert!(!p.settling && !has(&p, "Row: s.ts"));
    }
}
