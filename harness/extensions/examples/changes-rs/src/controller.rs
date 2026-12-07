//! What both drawings of the Changes panel share: the folder's changes and its branch against the remote, read
//! again when the folder changes, and one git action at a time with its failure. The port of
//! `../changes/views/controller.ts`, without signals: the view owns a [`Controller`], forwards its events to it
//! (`state` → [`Controller::follow`], `watch:<id>` → [`Controller::on_watch`], `tick` → [`Controller::tick`]) and
//! draws from its fields.
//!
//! [`Host`] is the seam: every call outside the view (git, the disk, the shell, the watch) goes through it.
//! [`Live`] answers with `orrery_view`'s calls; the tests answer with a double.

use crate::changes::{Changes, Done, FileChange, Load, Pending, Problem, QUIET, Sync, load_changes, load_sync, push};
use orrery_view::{DirEntry, ExecResult, Outcome, Value};
use std::collections::HashMap;

/// Every call the Changes logic makes outside the view: `@getorrery/app`'s, as `orrery_view` has them.
pub trait Host {
    /// Run a program to its end in `cwd` (`[requires] spawn`).
    fn exec(&self, cmd: &str, args: &[&str], cwd: &str) -> Outcome<ExecResult>;
    fn read_text_file(&self, path: &str) -> Outcome<String>;
    fn write_text_file(&self, path: &str, text: &str) -> Outcome<()>;
    fn list_dir(&self, path: &str) -> Outcome<Vec<DirEntry>>;
    /// An app command by name (`open-file`, `agent.send`).
    fn run(&self, name: &str, args: &[&str]) -> Outcome<Value>;
    /// The watch's id: a change is the event `watch:<id>` with the path.
    fn watch(&self, path: &str) -> Outcome<String>;
    fn unwatch(&self, id: &str);
    fn set_shared(&self, key: &str, value: &Value);
    fn notify(&self, text: &str);
}

/// The host the view runs on: `orrery_view`'s calls.
pub struct Live;

impl Host for Live {
    fn exec(&self, cmd: &str, args: &[&str], cwd: &str) -> Outcome<ExecResult> {
        orrery_view::exec(cmd, args, Some(cwd))
    }
    fn read_text_file(&self, path: &str) -> Outcome<String> {
        orrery_view::read_text_file(path)
    }
    fn write_text_file(&self, path: &str, text: &str) -> Outcome<()> {
        orrery_view::write_text_file(path, text)
    }
    fn list_dir(&self, path: &str) -> Outcome<Vec<DirEntry>> {
        orrery_view::list_dir(path)
    }
    fn run(&self, name: &str, args: &[&str]) -> Outcome<Value> {
        orrery_view::run(name, args)
    }
    fn watch(&self, path: &str) -> Outcome<String> {
        orrery_view::watch(path)
    }
    fn unwatch(&self, id: &str) {
        orrery_view::unwatch(id)
    }
    fn set_shared(&self, key: &str, value: &Value) {
        orrery_view::set_shared(key, value)
    }
    fn notify(&self, text: &str) {
        orrery_view::notify(text)
    }
}

/// A change a file handed over names: which group, and git's path.
#[derive(Clone, Debug, PartialEq)]
pub struct Handed {
    pub staged: bool,
    pub path: String,
}

/// The change a file handed over names (the Files tree passes its absolute path; git's are from the repository's
/// top): the longest path it ends with, unstaged before staged. Slashes and case are not told apart.
pub fn handed_change(c: &Changes, path: &str) -> Option<Handed> {
    let norm = |x: &str| x.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let want = norm(path);
    let hits = |list: &[FileChange], staged: bool| -> Vec<Handed> {
        list.iter()
            .filter(|x| {
                let p = norm(&x.entry.path);
                want == p || want.ends_with(&format!("/{p}"))
            })
            .map(|x| Handed {
                staged,
                path: x.entry.path.clone(),
            })
            .collect()
    };
    let mut all = hits(&c.unstaged, false);
    all.extend(hits(&c.staged, true));
    // Stable: on a tie, unstaged first.
    all.sort_by(|a, b| b.path.len().cmp(&a.path.len()));
    all.into_iter().next()
}

/// How long the watch gathers changes before one read. The view ticks ([`orrery_view::every`] at 1 s) and calls
/// [`Controller::tick`]: a save shows within one to two ticks, a build is one read a tick.
pub const SETTLE_MS: u32 = 1000;

/// git's own files that change what the panel shows; the rest of `.git` (objects, logs, locks, FETCH_HEAD) does not.
fn git_shown(p: &str) -> bool {
    p.match_indices("/.git/").any(|(i, _)| {
        let rest = &p[i + "/.git/".len()..];
        matches!(
            rest,
            "index" | "HEAD" | "packed-refs" | "MERGE_HEAD" | "REBASE_HEAD" | "CHERRY_PICK_HEAD"
        ) || rest.starts_with("refs/")
    })
}

fn parent(p: &str) -> &str {
    p.rfind('/').map_or("", |i| &p[..i])
}

/// The watch's changes, gathered until [`Settle::fire`], then one read if any could show: a file in a folder git
/// ignores (a build's output, `node_modules`) and git's own data are dropped. Which folders are ignored is asked of
/// git (`check-ignore`, one run per window for the folders not seen yet) and kept until a `.gitignore` changes.
pub struct Settle {
    dir: String,
    top: String,
    ignored: HashMap<String, bool>,
    /// In arrival order, each once.
    paths: Vec<String>,
}

impl Settle {
    pub fn new(dir: &str) -> Settle {
        // The folder itself is never ignored (and git refuses to be asked about a repository's top).
        let top = dir.replace('\\', "/").trim_end_matches('/').to_owned();
        Settle {
            dir: dir.to_owned(),
            ignored: HashMap::from([(top.clone(), false)]),
            top,
            paths: Vec::new(),
        }
    }

    pub fn add(&mut self, path: &str) {
        let p = path.replace('\\', "/");
        if !self.paths.contains(&p) {
            self.paths.push(p);
        }
    }

    /// Changes wait for the next [`Settle::fire`].
    pub fn waiting(&self) -> bool {
        !self.paths.is_empty()
    }

    /// End the window: whether the gathered changes call for a read.
    pub fn fire(&mut self, h: &impl Host) -> bool {
        let seen = std::mem::take(&mut self.paths);
        let mut show = false;
        let mut ask: Vec<String> = Vec::new();
        for p in &seen {
            if p.contains("/.git/") {
                show = show || git_shown(p);
            } else if p == ".gitignore" || p.ends_with("/.gitignore") {
                self.ignored.clear();
                self.ignored.insert(self.top.clone(), false);
                show = true;
            } else {
                match self.ignored.get(parent(p)) {
                    Some(false) => show = true,
                    Some(true) => {}
                    None => {
                        let d = parent(p).to_owned();
                        if !ask.contains(&d) {
                            ask.push(d);
                        }
                    }
                }
            }
        }
        if !show && !ask.is_empty() {
            // shortcut: past 64 new folders in one window the panel just reads; a cache this big is a fresh checkout.
            if ask.len() > 64 {
                show = true;
            } else {
                let mut args = vec![QUIET, "check-ignore", "-z", "--"];
                args.extend(ask.iter().map(String::as_str));
                // Exit 0: some named back; 1: none; anything else (not a repository): read and let the read say why.
                let named: Option<Vec<String>> = match h.exec("git", &args, &self.dir) {
                    Outcome::Ok(r) if r.code == 0 || r.code == 1 => {
                        Some(r.stdout.split('\0').map(str::to_owned).collect())
                    }
                    _ => None,
                };
                for d in ask {
                    let is = named.as_ref().is_some_and(|n| n.contains(&d));
                    if named.is_some() {
                        self.ignored.insert(d, is);
                    }
                    if !is {
                        show = true;
                    }
                }
            }
        }
        show
    }
}

/// The panel's shared state: what was read, the last action's failure, the folder and its watch.
pub struct Controller {
    /// `None` until the folder's first read.
    pub state: Option<Load>,
    pub sync: Option<Sync>,
    /// The last action's failure: git's words and the fix, until the next action or a new folder.
    pub problem: Option<Problem>,
    cwd: Option<String>,
    watch: Option<String>,
    settle: Option<Settle>,
    /// The desktop client draws it: the file count goes to the shell (`count`) for the Changes button.
    desktop: bool,
    last_count: Option<usize>,
}

static NO_CHANGES: Changes = Changes {
    staged: Vec::new(),
    unstaged: Vec::new(),
    branch: String::new(),
    detached: false,
};

impl Controller {
    pub fn new(desktop: bool) -> Controller {
        Controller {
            state: None,
            sync: None,
            problem: None,
            cwd: None,
            watch: None,
            settle: None,
            desktop,
            last_count: None,
        }
    }

    /// The focused agent's folder.
    pub fn cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    /// What was read; empty before the first read and after a failed one.
    /// What to draw until the next read: an action's expected result (`moved`), shown before git answers.
    pub fn show(&mut self, c: Changes) {
        self.state = Some(Ok(c));
    }

    pub fn changes(&self) -> &Changes {
        match &self.state {
            Some(Ok(c)) => c,
            _ => &NO_CHANGES,
        }
    }

    /// Follow the focused agent: the same folder changes nothing (the app's state is pushed for any tab's status);
    /// a new one drops the old watch, reads, and is watched only once git read it: a shell in the home folder is no
    /// repository, and watching all of it woke the panel every second for reads that could only fail. Answers
    /// whether anything changed.
    pub fn follow(&mut self, h: &impl Host, cwd: Option<&str>) -> bool {
        let cwd = cwd.filter(|c| !c.is_empty());
        if cwd == self.cwd.as_deref() {
            return false;
        }
        self.stop(h);
        self.cwd = cwd.map(str::to_owned);
        self.state = None;
        self.sync = None;
        self.problem = None;
        let Some(dir) = self.cwd.clone() else {
            return true;
        };
        self.settle = Some(Settle::new(&dir));
        self.refresh(h);
        if matches!(self.state, Some(Ok(_))) {
            // A refused watch leaves `r`; git's own refusal shows on the next read.
            self.watch = h.watch(&dir).ok();
        }
        true
    }

    /// Drop the watch (a new folder, or the view closing).
    pub fn stop(&mut self, h: &impl Host) {
        if let Some(id) = self.watch.take() {
            h.unwatch(&id);
        }
        self.settle = None;
    }

    /// Read the folder again; a read that finds what the last one found writes nothing. Answers whether anything
    /// changed (draw again). Reads never overlap: a call waits for its answer.
    pub fn refresh(&mut self, h: &impl Host) -> bool {
        let Some(dir) = self.cwd.clone() else {
            return false;
        };
        let s = load_changes(h, &dir);
        let y = s.as_ref().ok().map(|c| load_sync(h, &dir, &c.branch, c.detached));
        let mut changed = false;
        if self.state.as_ref() != Some(&s) {
            self.state = Some(s);
            changed = true;
        }
        if self.sync != y {
            self.sync = y;
            changed = true;
        }
        // The desktop's header shows how many files changed on the Changes button (`count`, the shell hears it).
        if let Some(Ok(c)) = &self.state {
            let n = c.staged.len() + c.unstaged.len();
            if self.desktop && self.last_count != Some(n) {
                self.last_count = Some(n);
                h.set_shared("count", &Value::from(n));
            }
        }
        changed
    }

    /// The event `watch:<id>` with its path: gathered for the next [`Controller::tick`]. Another watch's is dropped.
    pub fn on_watch(&mut self, id: &str, path: &str) {
        if self.watch.as_deref() == Some(id)
            && let Some(s) = &mut self.settle
        {
            s.add(path);
        }
    }

    /// The event `tick`: the gathered changes, read once if any could show. Answers whether anything changed.
    pub fn tick(&mut self, h: &impl Host) -> bool {
        let fire = match &mut self.settle {
            Some(s) if s.waiting() => s.fire(h),
            _ => false,
        };
        fire && self.refresh(h)
    }

    /// Run one action, then read the folder again: `done` is said when it worked, the failure kept in `problem`.
    /// Answers whether it worked.
    pub fn run<H: Host>(&mut self, h: &H, f: impl FnOnce(&H, &str) -> Done, done: Option<&str>) -> bool {
        let Some(dir) = self.cwd.clone() else {
            return false;
        };
        self.problem = None;
        let r = f(h, &dir);
        match &r {
            Err(p) => self.problem = Some(p.clone()),
            Ok(()) => {
                if let Some(d) = done {
                    h.notify(d);
                }
            }
        }
        self.refresh(h);
        r.is_ok()
    }

    pub fn pending(&self) -> Pending {
        self.sync.as_ref().map_or(Pending::None, |s| s.pending)
    }

    /// Push would need `--set-upstream`: the branch tracks nothing yet.
    pub fn needs_upstream(&self) -> bool {
        !self.changes().detached && self.sync.as_ref().is_some_and(|s| s.upstream.is_empty())
    }

    pub fn push_now(&mut self, h: &impl Host, set_upstream: bool) -> bool {
        let Changes { branch, detached, .. } = self.changes().clone();
        self.run(
            h,
            |h, dir| push(h, dir, &branch, set_upstream, detached),
            Some(&format!("Pushed {branch}.")),
        )
    }
}

/// The test double, as `@getorrery/app/testing`'s `createDouble`: answers by key (`exec git status …`, `read <path>`,
/// `run <name>`), every call recorded. An exec, read or list with no answer fails; a run, write or watch succeeds.
#[cfg(test)]
pub(crate) mod double {
    use super::Host;
    use orrery_view::{DirEntry, ExecResult, Outcome, Value};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::fmt;

    #[derive(Clone, Debug)]
    pub enum Answer {
        Exec(ExecResult),
        Text(String),
        Dir(Vec<DirEntry>),
        Refuse(String, String),
        Fail(String),
    }

    pub fn ok(stdout: &str) -> Answer {
        exit(stdout, 0, "")
    }
    pub fn exit(stdout: &str, code: i32, stderr: &str) -> Answer {
        Answer::Exec(ExecResult {
            code,
            stdout: stdout.into(),
            stderr: stderr.into(),
            truncated: false,
        })
    }
    pub fn text(t: &str) -> Answer {
        Answer::Text(t.into())
    }
    pub fn refuse(why: &str, fix: &str) -> Answer {
        Answer::Refuse(why.into(), fix.into())
    }
    pub fn fail(e: &str) -> Answer {
        Answer::Fail(e.into())
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct Call {
        /// `exec`, `run`, `read`, `write`, `list`, `watch`, `unwatch`, `set_shared`, `notify`.
        pub f: &'static str,
        /// exec: the command then its args; run: the name then its args; else the path, key or text (and value).
        pub args: Vec<String>,
        pub cwd: Option<String>,
    }

    impl fmt::Display for Call {
        fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
            write!(f, "{} {}", self.f, self.args.join(" "))?;
            match &self.cwd {
                Some(c) => write!(f, " @{c}"),
                None => Ok(()),
            }
        }
    }

    #[derive(Default)]
    pub struct Double {
        answers: RefCell<HashMap<String, Answer>>,
        calls: RefCell<Vec<Call>>,
        writes: RefCell<Vec<(String, String)>>,
    }

    impl Double {
        pub fn new<K: Into<String>>(answers: Vec<(K, Answer)>) -> Double {
            let d = Double::default();
            for (k, a) in answers {
                d.set(&k.into(), a);
            }
            d
        }
        pub fn set(&self, key: &str, a: Answer) {
            self.answers.borrow_mut().insert(key.to_owned(), a);
        }
        pub fn calls(&self) -> Vec<Call> {
            self.calls.borrow().clone()
        }
        /// Each exec's args (the command left out), joined: `add --all`.
        pub fn ran(&self) -> Vec<String> {
            self.calls
                .borrow()
                .iter()
                .filter(|c| c.f == "exec")
                .map(|c| c.args[1..].join(" "))
                .collect()
        }
        pub fn count(&self, f: &str) -> usize {
            self.calls.borrow().iter().filter(|c| c.f == f).count()
        }
        pub fn writes(&self) -> Vec<(String, String)> {
            self.writes.borrow().clone()
        }
        fn record(&self, f: &'static str, args: Vec<String>, cwd: Option<&str>) {
            self.calls.borrow_mut().push(Call {
                f,
                args,
                cwd: cwd.map(str::to_owned),
            });
        }
        fn answer(&self, key: &str) -> Option<Answer> {
            self.answers.borrow().get(key).cloned()
        }
    }

    fn missing<T>(key: &str) -> Outcome<T> {
        Outcome::Error(format!("the test double has no answer for `{key}`: add it to `answers`"))
    }

    fn owned(first: &str, rest: &[&str]) -> Vec<String> {
        std::iter::once(first).chain(rest.iter().copied()).map(str::to_owned).collect()
    }

    impl Host for Double {
        fn exec(&self, cmd: &str, args: &[&str], cwd: &str) -> Outcome<ExecResult> {
            self.record("exec", owned(cmd, args), Some(cwd));
            let key = format!("exec {}", owned(cmd, args).join(" "));
            match self.answer(&key) {
                Some(Answer::Exec(r)) => Outcome::Ok(r),
                Some(Answer::Refuse(why, fix)) => Outcome::Refused { why, fix },
                Some(Answer::Fail(e)) => Outcome::Error(e),
                _ => missing(&key),
            }
        }
        fn read_text_file(&self, path: &str) -> Outcome<String> {
            self.record("read", vec![path.into()], None);
            let key = format!("read {path}");
            match self.answer(&key) {
                Some(Answer::Text(t)) => Outcome::Ok(t),
                Some(Answer::Refuse(why, fix)) => Outcome::Refused { why, fix },
                Some(Answer::Fail(e)) => Outcome::Error(e),
                _ => missing(&key),
            }
        }
        fn write_text_file(&self, path: &str, text: &str) -> Outcome<()> {
            self.record("write", vec![path.into(), text.into()], None);
            match self.answer(&format!("write {path}")) {
                Some(Answer::Refuse(why, fix)) => Outcome::Refused { why, fix },
                Some(Answer::Fail(e)) => Outcome::Error(e),
                _ => {
                    self.writes.borrow_mut().push((path.into(), text.into()));
                    Outcome::Ok(())
                }
            }
        }
        fn list_dir(&self, path: &str) -> Outcome<Vec<DirEntry>> {
            self.record("list", vec![path.into()], None);
            let key = format!("list {path}");
            match self.answer(&key) {
                Some(Answer::Dir(d)) => Outcome::Ok(d),
                Some(Answer::Refuse(why, fix)) => Outcome::Refused { why, fix },
                Some(Answer::Fail(e)) => Outcome::Error(e),
                _ => missing(&key),
            }
        }
        fn run(&self, name: &str, args: &[&str]) -> Outcome<Value> {
            self.record("run", owned(name, args), None);
            match self.answer(&format!("run {name}")) {
                Some(Answer::Refuse(why, fix)) => Outcome::Refused { why, fix },
                Some(Answer::Fail(e)) => Outcome::Error(e),
                _ => Outcome::Ok(Value::Null),
            }
        }
        fn watch(&self, path: &str) -> Outcome<String> {
            self.record("watch", vec![path.into()], None);
            match self.answer(&format!("watch {path}")) {
                Some(Answer::Refuse(why, fix)) => Outcome::Refused { why, fix },
                Some(Answer::Fail(e)) => Outcome::Error(e),
                _ => Outcome::Ok(format!("w{}", self.count("watch"))),
            }
        }
        fn unwatch(&self, id: &str) {
            self.record("unwatch", vec![id.into()], None);
        }
        fn set_shared(&self, key: &str, value: &Value) {
            self.record("set_shared", vec![key.into(), value.to_string()], None);
        }
        fn notify(&self, text: &str) {
            self.record("notify", vec![text.into()], None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::double::{Answer, Double, exit, ok};
    use super::*;
    use crate::changes::{Entry, Kind};

    // ── handedChange ──

    fn c() -> Changes {
        let f = |path: &str, kind| FileChange {
            entry: Entry {
                path: path.into(),
                from: None,
                kind,
            },
            counts: None,
        };
        Changes {
            branch: "main".into(),
            staged: vec![f("src/a.ts", Kind::Modified)],
            unstaged: vec![
                f("src/a.ts", Kind::Modified),
                f("a.ts", Kind::Modified),
                f("docs/new.md", Kind::Untracked),
            ],
            detached: false,
        }
    }

    fn handed(staged: bool, path: &str) -> Option<Handed> {
        Some(Handed {
            staged,
            path: path.into(),
        })
    }

    #[test]
    fn handed_change_matches_the_absolute_path_to_gits_unstaged_first_whatever_the_slashes_and_case() {
        assert_eq!(handed_change(&c(), r"C:\Code\Shop\SRC\a.ts"), handed(false, "src/a.ts"));
        assert_eq!(handed_change(&c(), "/home/me/shop/docs/new.md"), handed(false, "docs/new.md"));
    }

    #[test]
    fn handed_change_takes_the_longest_path_it_ends_with() {
        assert_eq!(handed_change(&c(), "/r/a.ts"), handed(false, "a.ts"));
    }

    #[test]
    fn handed_change_a_staged_only_change_and_none_at_all() {
        let only = Changes {
            unstaged: vec![],
            ..c()
        };
        assert_eq!(handed_change(&only, "/r/src/a.ts"), handed(true, "src/a.ts"));
        assert_eq!(handed_change(&c(), "/r/src/b.ts"), None);
    }

    // ── an idle minute (idle.test.ts): the view ticks every second, so a "second" here is one tick ──

    fn clean() -> Vec<(&'static str, Answer)> {
        vec![
            ("exec git --no-optional-locks status --porcelain=v1 -z", ok("")),
            ("exec git --no-optional-locks diff --numstat -z", ok("")),
            ("exec git --no-optional-locks diff --cached --numstat -z", ok("")),
            ("exec git --no-optional-locks symbolic-ref --short -q HEAD", ok("main\n")),
            (
                "exec git --no-optional-locks for-each-ref --format=%(upstream:short)%00%(upstream:track,nobracket) refs/heads/main",
                ok("origin/main\0\n"),
            ),
            (
                "exec git --no-optional-locks rev-parse --revs-only --symbolic MERGE_HEAD REBASE_HEAD CHERRY_PICK_HEAD",
                ok(""),
            ),
            // The build output is ignored: git names it back.
            ("exec git --no-optional-locks check-ignore -z -- /r/target/debug", ok("/r/target/debug\0")),
            ("exec git --no-optional-locks check-ignore -z -- /r/src", exit("", 1, "")),
        ]
    }

    fn started(app: &Double) -> Controller {
        let mut g = Controller::new(true);
        g.follow(app, Some("/r"));
        g
    }

    #[test]
    fn costs_a_bounded_number_of_git_runs_and_writes_nothing_when_nothing_changed() {
        let app = Double::new(clean());
        let mut g = started(&app);
        assert!(matches!(g.state, Some(Ok(_))));
        let (s0, sh0, wa0) = (app.count("exec"), app.count("set_shared"), app.count("watch"));
        let mut writes = 0;
        // 60 s: the app's state pushed every 500 ms, the build writing every 50 ms, git's objects every 2 s.
        for t in (50..=60_000).step_by(50) {
            g.on_watch("w1", "/r/target/debug/x.o");
            if t % 500 == 0 && g.follow(&app, Some("/r")) {
                writes += 1;
            }
            if t % 2000 == 0 {
                g.on_watch("w1", "/r/.git/objects/ab/cdef");
            }
            if t % 1000 == 0 && g.tick(&app) {
                writes += 1;
            }
        }
        // One `check-ignore` for the build's folder, then known; no status read, no write, no new watch.
        assert!(app.count("exec") - s0 <= 2);
        assert_eq!(writes, 0);
        assert_eq!(app.count("set_shared") - sh0, 0);
        assert_eq!(app.count("watch") - wa0, 0);
    }

    #[test]
    fn a_folder_that_is_no_repository_is_read_once_and_never_watched() {
        let app = Double::new(Vec::<(&str, Answer)>::new()); // git answers nothing here: every read fails
        let mut g = started(&app);
        assert!(matches!(g.state, Some(Err(_))));
        let s0 = app.count("exec");
        for t in (0..10_000).step_by(50) {
            g.on_watch("w1", "/r/AppData/Local/Temp/x.tmp");
            if t % 1000 == 0 {
                g.tick(&app);
            }
        }
        assert_eq!(app.count("watch"), 0);
        assert_eq!(app.count("exec") - s0, 0);
    }

    #[test]
    fn a_change_on_disk_shows_within_a_second_an_action_reads_at_once() {
        let app = Double::new(clean());
        let mut g = started(&app);
        app.set("exec git --no-optional-locks status --porcelain=v1 -z", ok(" M src/a.ts\0"));
        g.on_watch("w1", "/r/src/a.ts");
        assert!(g.tick(&app));
        let e = |kind| Entry {
            path: "src/a.ts".into(),
            from: None,
            kind,
        };
        let entries = |v: &[FileChange]| v.iter().map(|c| c.entry.clone()).collect::<Vec<_>>();
        assert_eq!(entries(&g.changes().unstaged), [e(Kind::Modified)]);
        let last = app.calls().into_iter().filter(|c| c.f == "set_shared").last().unwrap();
        assert_eq!(last.args, ["count", "1"]);

        app.set("exec git --no-optional-locks status --porcelain=v1 -z", ok("M  src/a.ts\0"));
        assert!(g.run(&app, |_, _| Ok(()), None));
        assert_eq!(entries(&g.changes().staged), [e(Kind::Modified)]);
    }

    #[test]
    fn gits_index_and_a_file_at_the_top_wake_a_read_without_asking_git_its_objects_do_not() {
        let app = Double::new(clean());
        let mut g = started(&app);
        let status = || app.calls().iter().filter(|c| c.f == "exec" && c.args.iter().any(|a| a == "status")).count();
        let s0 = status();
        g.on_watch("w1", "/r/.git/objects/ab/cdef");
        g.on_watch("w1", "/r/.git/index.lock");
        g.tick(&app);
        assert_eq!(status(), s0);
        g.on_watch("w1", "/r/.git/index");
        g.tick(&app);
        assert_eq!(status(), s0 + 1);
        g.on_watch("w1", "/r/README.md");
        g.tick(&app);
        assert_eq!(status(), s0 + 2);
        assert!(!app.calls().iter().any(|c| c.f == "exec" && c.args.iter().any(|a| a == "check-ignore")));
    }

    // "never runs two reads at once": not ported, a view's calls block, so two reads cannot overlap by construction.
}
