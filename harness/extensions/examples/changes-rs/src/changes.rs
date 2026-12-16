//! What the Changes view knows, apart from drawing: parse git's output, load a folder's changes, branch, sync,
//! branches and stashes, stage, unstage, discard, commit, push, pull, hunks, the two sides of a change, open a file
//! (the shell's `open-file`, which the Files extension answers), and each row's props for Row. The port of
//! `../changes/views/changes.ts`: the same names in snake_case, the same git argument lists and the same words.
//! Every call outside the view goes through [`Host`], so the tests answer them.

use crate::controller::Host;
use orrery_view::{ExecResult, Outcome, Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// A conflict's two sides, from git's `XY`: `both-modified` (UU), `deleted-by-us` (DU)…
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConflictKind {
    BothModified,
    AddedByBoth,
    DeletedByUs,
    DeletedByThem,
    AddedByUs,
    AddedByThem,
    BothDeleted,
}

impl ConflictKind {
    fn from_xy(xy: &str) -> Option<ConflictKind> {
        Some(match xy {
            "UU" => ConflictKind::BothModified,
            "AA" => ConflictKind::AddedByBoth,
            "DU" => ConflictKind::DeletedByUs,
            "UD" => ConflictKind::DeletedByThem,
            "AU" => ConflictKind::AddedByUs,
            "UA" => ConflictKind::AddedByThem,
            "DD" => ConflictKind::BothDeleted,
            _ => return None,
        })
    }

    /// The TS name: `both-modified`.
    pub fn name(self) -> &'static str {
        match self {
            ConflictKind::BothModified => "both-modified",
            ConflictKind::AddedByBoth => "added-by-both",
            ConflictKind::DeletedByUs => "deleted-by-us",
            ConflictKind::DeletedByThem => "deleted-by-them",
            ConflictKind::AddedByUs => "added-by-us",
            ConflictKind::AddedByThem => "added-by-them",
            ConflictKind::BothDeleted => "both-deleted",
        }
    }

    /// As the person reads it beside the file (`KIND_TEXT`).
    pub fn text(self) -> &'static str {
        match self {
            ConflictKind::BothModified => "both modified",
            ConflictKind::AddedByBoth => "added by both",
            ConflictKind::DeletedByUs => "deleted by us",
            ConflictKind::DeletedByThem => "deleted by them",
            ConflictKind::AddedByUs => "added by us",
            ConflictKind::AddedByThem => "added by them",
            ConflictKind::BothDeleted => "deleted by both",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Modified,
    Added,
    Deleted,
    Renamed,
    Copied,
    Type,
    Untracked,
    /// The TS `kind: "conflict"` with its `conflict` field.
    Conflict(ConflictKind),
}

impl Kind {
    fn from_code(c: u8) -> Option<Kind> {
        Some(match c {
            b'M' => Kind::Modified,
            b'A' => Kind::Added,
            b'D' => Kind::Deleted,
            b'R' => Kind::Renamed,
            b'C' => Kind::Copied,
            b'T' => Kind::Type,
            _ => return None,
        })
    }

    /// Its tone (`@getorrery/app/ui`'s tokens, `TONE`): a copy reads as added, a type change as modified.
    pub fn tone(self) -> &'static str {
        match self {
            Kind::Modified | Kind::Type => "at",
            Kind::Added | Kind::Untracked | Kind::Copied => "ok",
            Kind::Deleted | Kind::Conflict(_) => "er",
            Kind::Renamed => "ch",
        }
    }

    /// The status letter git uses for it (`MARK`).
    pub fn mark(self) -> &'static str {
        match self {
            Kind::Modified => "M",
            Kind::Added => "A",
            Kind::Deleted => "D",
            Kind::Renamed => "R",
            Kind::Copied => "C",
            Kind::Type => "T",
            Kind::Untracked => "?",
            Kind::Conflict(_) => "U",
        }
    }

    /// As the kit's tree row colours it (`GIT`, a `GitState`).
    pub fn git_state(self) -> &'static str {
        match self {
            Kind::Modified | Kind::Type => "modified",
            Kind::Added | Kind::Copied => "added",
            Kind::Untracked => "untracked",
            Kind::Deleted => "deleted",
            Kind::Renamed => "renamed",
            Kind::Conflict(_) => "conflicted",
        }
    }

    /// The conflict's kind, for a conflict.
    pub fn conflict(self) -> Option<ConflictKind> {
        match self {
            Kind::Conflict(k) => Some(k),
            _ => None,
        }
    }
}

/// The TS `StatusEntry`.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: String,
    /// The path before a rename or copy.
    pub from: Option<String>,
    pub kind: Kind,
}

/// Line counts; `None` for a binary file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Counts {
    pub added: Option<u64>,
    pub deleted: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileChange {
    pub entry: Entry,
    /// `None` when git did not count it (an untracked file).
    pub counts: Option<Counts>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    pub staged: Vec<FileChange>,
    pub unstaged: Vec<FileChange>,
    /// The branch checked out, or the short sha of a detached HEAD; empty until read.
    pub branch: String,
    /// HEAD is a commit, not a branch: `branch` is its short sha.
    pub detached: bool,
}

/// Why something could not be done, and what to do.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub why: String,
    pub fix: String,
}

impl Problem {
    pub fn new(why: impl Into<String>, fix: impl Into<String>) -> Problem {
        Problem {
            why: why.into(),
            fix: fix.into(),
        }
    }
}

/// The TS `Load`.
pub type Load = Result<Changes, Problem>;
/// The TS `Done`.
pub type Done = Result<(), Problem>;

/// What the desktop panel draws as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    None,
    Loading,
    Ready,
}

/// `none` (no agent), `loading` until the folder's first answer, then `ready`.
pub fn phase(cwd: Option<&str>, state: Option<&Load>) -> Phase {
    match (cwd, state) {
        (None | Some(""), _) => Phase::None,
        (_, None) => Phase::Loading,
        _ => Phase::Ready,
    }
}

/// `git status --porcelain=v1 -z`: `XY path\0`, and for a rename or copy `XY to\0from\0`.
pub fn parse_status(z: &str) -> (Vec<Entry>, Vec<Entry>) {
    let (mut staged, mut unstaged) = (Vec::new(), Vec::new());
    let mut fields = z.split('\0');
    while let Some(f) = fields.next() {
        // The empty tail after the last \0; `get` also skips a field that is not `XY path`.
        let (Some(xy), Some(path)) = (f.get(..2), f.get(3..)) else {
            continue;
        };
        if path.is_empty() {
            continue;
        }
        let path = path.to_owned();
        if xy == "??" {
            unstaged.push(Entry {
                path,
                from: None,
                kind: Kind::Untracked,
            });
            continue;
        }
        if xy == "!!" {
            continue;
        }
        if let Some(k) = ConflictKind::from_xy(xy) {
            unstaged.push(Entry {
                path,
                from: None,
                kind: Kind::Conflict(k),
            });
            continue;
        }
        let [x, y] = [xy.as_bytes()[0], xy.as_bytes()[1]];
        let from = if x == b'R' || x == b'C' {
            fields.next().map(str::to_owned)
        } else {
            None
        };
        if let Some(kind) = Kind::from_code(x) {
            staged.push(Entry {
                path: path.clone(),
                from,
                kind,
            });
        }
        if let Some(kind) = Kind::from_code(y) {
            unstaged.push(Entry {
                path,
                from: None,
                kind,
            });
        }
    }
    (staged, unstaged)
}

/// `git diff [--cached] --numstat -z`: `A\tD\tpath\0`, a rename `A\tD\t\0from\0to\0`, a binary `-\t-\t…`. Keyed by
/// the new path.
pub fn parse_numstat(z: &str) -> HashMap<String, Counts> {
    let mut out = HashMap::new();
    let mut fields = z.split('\0');
    while let Some(f) = fields.next() {
        let mut parts = f.splitn(3, '\t');
        let (Some(a), Some(d), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let n = |s: &str| {
            if s == "-" {
                Some(None)
            } else if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
                s.parse::<u64>().ok().map(Some)
            } else {
                None
            }
        };
        let (Some(added), Some(deleted)) = (n(a), n(d)) else {
            continue;
        };
        let path = if path.is_empty() {
            fields.next(); // from, then to
            fields.next().unwrap_or_default()
        } else {
            path
        };
        out.insert(path.to_owned(), Counts { added, deleted });
    }
    out
}

pub fn combine(
    (staged, unstaged): (Vec<Entry>, Vec<Entry>),
    unstaged_counts: &HashMap<String, Counts>,
    staged_counts: &HashMap<String, Counts>,
) -> Changes {
    let with = |e: Entry, counts: &HashMap<String, Counts>| FileChange {
        counts: counts.get(&e.path).copied(),
        entry: e,
    };
    Changes {
        staged: staged.into_iter().map(|e| with(e, staged_counts)).collect(),
        unstaged: unstaged
            .into_iter()
            .map(|e| with(e, unstaged_counts))
            .collect(),
        ..Changes::default()
    }
}

/// A row's end, as Row's `trailing` spans: `+8` added, ` -3` deleted, `new` untracked, `bin` binary; none (empty)
/// for 0/0.
pub fn trailing(c: &FileChange) -> Vec<(String, &'static str)> {
    match c.counts {
        None if c.entry.kind == Kind::Untracked => vec![("new".into(), "d")],
        None => vec![],
        Some(Counts {
            added: Some(a),
            deleted,
        }) => {
            let mut out = vec![];
            if a > 0 {
                out.push((format!("+{a}"), "ok"));
            }
            if let Some(d @ 1..) = deleted {
                out.push((format!(" -{d}"), "er"));
            }
            out
        }
        Some(_) => vec![("bin".into(), "d")],
    }
}

/// The header's right end: `main · 5 files `.
pub fn head_text(branch: &str, files: usize) -> String {
    format!(
        "{branch} · {files} file{} ",
        if files == 1 { "" } else { "s" }
    )
}

/// git's words that have a known way out (lower case, any one matches): the first that matches gives the fix.
const FIXES: &[(&[&str], &str)] = &[
    (
        &["has no upstream branch"],
        "Push it with Set upstream: it goes to the remote under the same name and is tracked from then on.",
    ),
    (
        &[
            "could not resolve host",
            "unable to access",
            "failed to connect",
            "could not read from remote",
            "connection timed out",
            "connection refused",
            "network is unreachable",
        ],
        "You look offline, or the remote is down: check the connection, then try again.",
    ),
    (
        &[
            "authentication failed",
            "permission denied (publickey)",
            "could not read username",
        ],
        "Sign in to the remote (your credential manager or SSH key), then try again.",
    ),
    (
        &["[rejected]", "non-fast-forward", "fetch first"],
        "The remote has commits you do not have: pull first, then push.",
    ),
    (
        &["not possible to fast-forward", "divergent branches"],
        "Your branch and the remote both have new commits: merge or rebase them in a terminal, then push.",
    ),
    (
        &[
            "would be overwritten by checkout",
            "would be overwritten by merge",
            "would be overwritten by switch",
        ],
        "Commit or stash your changes to those files first, then try again.",
    ),
    (
        &[
            "no configured push destination",
            "does not appear to be a git repository",
            "no such remote",
        ],
        "Add a remote first: git remote add origin <url>.",
    ),
    (
        &["please tell me who you are", "empty ident"],
        "Tell git who you are: git config --global user.name \"Your Name\" and user.email you@example.com.",
    ),
    (
        &["is not a valid branch name"],
        "Use letters, digits, -, _, / and . for a branch name, without spaces.",
    ),
    (
        &["already exists"],
        "Pick another name, or switch to the one that exists.",
    ),
    (
        &["conflict", "unmerged"],
        "Fix the files marked U, stage them, then commit.",
    ),
    (
        &["patch does not apply", "corrupt patch"],
        "The file changed since it was read: press r, then try again.",
    ),
];

/// What to show for a git run that failed, or a call the node did not run; `None` when it exited 0.
pub fn failure(r: &Outcome<ExecResult>) -> Option<Problem> {
    match r {
        Outcome::Refused { why, fix } => Some(Problem::new(why, fix)),
        Outcome::Error(e) => Some(Problem::new(
            e,
            "Check that the machine is connected, then press r to try again.",
        )),
        Outcome::Ok(r) if r.code == 0 => None,
        Outcome::Ok(r) => {
            let out = if r.stderr.trim().is_empty() {
                r.stdout.trim()
            } else {
                r.stderr.trim()
            };
            let stderr = out.split('\n').take(4).collect::<Vec<_>>().join("\n");
            let lower = stderr.to_lowercase();
            if lower.contains("not a git repository") {
                return Some(Problem::new(
                    "This folder is not a git repository.",
                    "Open an agent in a git repository, or run `git init` here.",
                ));
            }
            let fix = FIXES
                .iter()
                .find(|(words, _)| words.iter().any(|w| lower.contains(w)))
                .map_or("Fix what git says, then press r.", |(_, fix)| fix);
            let why = if stderr.is_empty() {
                format!("git exited with code {}.", r.code)
            } else {
                stderr
            };
            Some(Problem::new(why, fix))
        }
    }
}

/// The run's result when it exited 0, else why not.
pub(crate) fn ran(r: Outcome<ExecResult>) -> Result<ExecResult, Problem> {
    match failure(&r) {
        Some(p) => Err(p),
        None => Ok(r.ok().unwrap_or_default()),
    }
}

/// The stdout of a run that exited 0.
pub(crate) fn stdout_of(r: Outcome<ExecResult>) -> Option<String> {
    match r {
        Outcome::Ok(r) if r.code == 0 => Some(r.stdout),
        _ => None,
    }
}

/// git reads that leave `.git/index` as it is: a rewrite would wake the panel's own watch of the folder, without end.
pub const QUIET: &str = "--no-optional-locks";

/// Run the git reads in the folder and put them together.
pub fn load_changes(h: &impl Host, cwd: &str) -> Load {
    let git = |args: &[&str]| h.exec("git", args, cwd);
    let status = ran(git(&[QUIET, "status", "--porcelain=v1", "-z"]))?;
    let unstaged = ran(git(&[QUIET, "diff", "--numstat", "-z"]))?;
    let staged = ran(git(&[QUIET, "diff", "--cached", "--numstat", "-z"]))?;
    // `symbolic-ref` names an unborn branch too; it exits 1 on a detached HEAD, which shows its short sha.
    let mut head = git(&[QUIET, "symbolic-ref", "--short", "-q", "HEAD"]);
    let detached = matches!(&head, Outcome::Ok(r) if r.code == 1);
    if detached {
        head = git(&[QUIET, "rev-parse", "--short", "HEAD"]);
    }
    let head = ran(head)?;
    Ok(Changes {
        branch: head.stdout.trim().to_owned(),
        detached,
        ..combine(
            parse_status(&status.stdout),
            &parse_numstat(&unstaged.stdout),
            &parse_numstat(&staged.stdout),
        )
    })
}

// ── The branch against its remote, and what is half done ──────────────────────────────────────────────────────

/// A merge, rebase or cherry-pick stopped half way; `None` for none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pending {
    #[default]
    None,
    Merge,
    Rebase,
    CherryPick,
}

impl Pending {
    /// `""`, `merge`, `rebase`, `cherry-pick`.
    pub fn as_str(self) -> &'static str {
        match self {
            Pending::None => "",
            Pending::Merge => "merge",
            Pending::Rebase => "rebase",
            Pending::CherryPick => "cherry-pick",
        }
    }

    pub fn is_some(self) -> bool {
        self != Pending::None
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sync {
    /// `origin/main`, or empty when the branch tracks nothing.
    pub upstream: String,
    pub ahead: u64,
    pub behind: u64,
    /// The upstream was deleted on the remote.
    pub gone: bool,
    /// A merge, rebase or cherry-pick stopped half way: nothing destructive is offered until it ends.
    pub pending: Pending,
}

/// The first number after `word ` in `s`.
pub(crate) fn number_after(s: &str, word: &str) -> Option<u64> {
    s.match_indices(word).find_map(|(i, _)| {
        let rest = &s[i + word.len()..];
        let end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        rest[..end].parse().ok()
    })
}

/// `%(upstream:short)\0%(upstream:track,nobracket)`: `origin/main\0ahead 1, behind 2`, `…\0gone`, `\0`. `pending`
/// is left none.
pub fn parse_track(line: &str) -> Sync {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let mut parts = line.split('\0');
    let upstream = parts.next().unwrap_or_default();
    let track = parts.next().unwrap_or_default();
    Sync {
        upstream: upstream.to_owned(),
        ahead: number_after(track, "ahead ").unwrap_or(0),
        behind: number_after(track, "behind ").unwrap_or(0),
        gone: track == "gone",
        pending: Pending::None,
    }
}

/// `git rev-parse --revs-only --symbolic` names only the refs that exist: which operation stopped half way.
pub fn parse_pending(out: &str) -> Pending {
    if out.contains("REBASE_HEAD") {
        Pending::Rebase
    } else if out.contains("MERGE_HEAD") {
        Pending::Merge
    } else if out.contains("CHERRY_PICK_HEAD") {
        Pending::CherryPick
    } else {
        Pending::None
    }
}

/// The upstream and ahead/behind of `branch` (none for a detached HEAD), and any operation half done.
pub fn load_sync(h: &impl Host, cwd: &str, branch: &str, detached: bool) -> Sync {
    let mut track = Sync::default();
    if !detached && !branch.is_empty() {
        let r = h.exec(
            "git",
            &[
                QUIET,
                "for-each-ref",
                "--format=%(upstream:short)%00%(upstream:track,nobracket)",
                &format!("refs/heads/{branch}"),
            ],
            cwd,
        );
        if let Some(out) = stdout_of(r) {
            track = parse_track(&out);
        }
    }
    let p = h.exec(
        "git",
        &[
            QUIET,
            "rev-parse",
            "--revs-only",
            "--symbolic",
            "MERGE_HEAD",
            "REBASE_HEAD",
            "CHERRY_PICK_HEAD",
        ],
        cwd,
    );
    Sync {
        pending: stdout_of(p).map_or(Pending::None, |o| parse_pending(&o)),
        ..track
    }
}

/// What a half-done operation means for the person: why nothing destructive is offered, and how to end it.
pub fn pending_text(p: Pending) -> Option<Problem> {
    if !p.is_some() {
        return None;
    }
    let verb = p.as_str();
    Some(Problem::new(
        format!("A {verb} is in progress: discard, stash and switching are off until it ends."),
        if p == Pending::Merge {
            "Fix the files marked U, stage them and commit, or run git merge --abort in a terminal.".to_owned()
        } else {
            format!(
                "Fix the files marked U, stage them and run git {verb} --continue, or git {verb} --abort, in a terminal."
            )
        },
    ))
}

/// The badge after the branch: `↑2 ↓1`, `no upstream`, `upstream gone`, or empty when in step.
pub fn sync_text(s: Option<&Sync>, detached: bool) -> String {
    let Some(s) = s.filter(|_| !detached) else {
        return String::new();
    };
    if s.upstream.is_empty() {
        return "no upstream".into();
    }
    if s.gone {
        return "upstream gone".into();
    }
    let mut out = Vec::new();
    if s.ahead > 0 {
        out.push(format!("↑{}", s.ahead));
    }
    if s.behind > 0 {
        out.push(format!("↓{}", s.behind));
    }
    out.join(" ")
}

// ── Actions: each is the person's own press; none runs on its own ────────────────────────────────────────────

/// Run git at the repository's root; ok on exit 0, else git's words and the fix.
pub fn act(h: &impl Host, cwd: &str, args: &[&str]) -> Done {
    ran(h.exec("git", args, &repo_root(h, cwd))).map(|_| ())
}

/// Stage every change git lists (untracked files too): only on the person's Stage all.
pub fn stage_all(h: &impl Host, cwd: &str) -> Done {
    act(h, cwd, &["add", "--all"])
}

/// Unstage everything, the edits kept; `-- .` so it works before the first commit too.
pub fn unstage_all(h: &impl Host, cwd: &str) -> Done {
    act(h, cwd, &["reset", "-q", "--", "."])
}

/// Put a file back as the index has it (the staged part stays). An untracked file is deleted; a conflict is
/// refused: it is resolved, not thrown away.
pub fn discard(h: &impl Host, cwd: &str, c: &FileChange) -> Done {
    let path = c.entry.path.as_str();
    match c.entry.kind {
        Kind::Conflict(_) => Err(Problem::new(
            format!("{path} has a conflict."),
            "Fix the conflict and stage the file, or abort the merge in a terminal.",
        )),
        Kind::Untracked if path.ends_with('/') => {
            act(h, cwd, &["clean", "-f", "-q", "-d", "--", path])
        }
        Kind::Untracked => act(h, cwd, &["clean", "-f", "-q", "--", path]),
        _ => act(h, cwd, &["restore", "--worktree", "--", path]),
    }
}

/// Every change thrown away, staged and untracked included: `reset --hard`, then `clean -fd`. Asked first.
pub fn discard_all(h: &impl Host, cwd: &str) -> Done {
    act(h, cwd, &["reset", "--hard", "-q"])?;
    act(h, cwd, &["clean", "-f", "-d", "-q"])
}

/// Why a commit cannot run yet, with what to do; `None` when it can. An amend may keep the last message.
pub fn commit_problem(message: &str, staged: usize, amend: bool, pending: Pending) -> Option<Problem> {
    if amend && pending.is_some() {
        return Some(Problem::new(
            format!(
                "A {} is in progress: amending now would mix it into the last commit.",
                pending.as_str()
            ),
            "Finish or abort it first.",
        ));
    }
    if !amend && message.trim().is_empty() {
        return Some(Problem::new(
            "The commit has no message.",
            "Say what the change does in the message box, then commit.",
        ));
    }
    if !amend && staged == 0 && pending != Pending::Merge {
        return Some(Problem::new(
            "Nothing is staged.",
            "Stage the files to commit with + (or Stage all), then commit.",
        ));
    }
    None
}

/// `git commit -m <message>`; amend: `--amend`, keeping the last message when the box is empty.
pub fn commit(h: &impl Host, cwd: &str, message: &str, amend: bool) -> Done {
    let mut args = vec!["commit", "-q"];
    if amend {
        args.push("--amend");
    }
    let message = message.trim();
    if message.is_empty() {
        args.push("--no-edit");
    } else {
        args.extend(["-m", message]);
    }
    act(h, cwd, &args)
}

/// The remote a new branch goes to: `origin` when there is one, else the first; empty for none.
pub fn remote_of(h: &impl Host, cwd: &str) -> String {
    let out = stdout_of(h.exec("git", &[QUIET, "remote"], &repo_root(h, cwd))).unwrap_or_default();
    let names: Vec<&str> = out.split('\n').map(str::trim).filter(|s| !s.is_empty()).collect();
    if names.contains(&"origin") {
        "origin".into()
    } else {
        names.first().copied().unwrap_or_default().to_owned()
    }
}

/// Push; never forced. `set_upstream`: a branch that tracks nothing goes to the remote under its name and is
/// tracked (`--set-upstream`). A detached HEAD is refused: there is no branch to push.
pub fn push(h: &impl Host, cwd: &str, branch: &str, set_upstream: bool, detached: bool) -> Done {
    if detached {
        return Err(Problem::new(
            "HEAD is not on a branch.",
            "Create a branch from the branch menu, then push it.",
        ));
    }
    if !set_upstream {
        return act(h, cwd, &["push"]);
    }
    let remote = remote_of(h, cwd);
    if remote.is_empty() {
        return Err(Problem::new(
            "This repository has no remote.",
            "Add a remote first: git remote add origin <url>.",
        ));
    }
    act(h, cwd, &["push", "--set-upstream", &remote, branch])
}

/// Pull, fast-forward only: a branch that went its own way is never merged behind the person's back.
pub fn pull(h: &impl Host, cwd: &str) -> Done {
    act(h, cwd, &["pull", "--ff-only"])
}

pub fn fetch(h: &impl Host, cwd: &str) -> Done {
    act(h, cwd, &["fetch"])
}

// ── Branches ─────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Branch {
    pub name: String,
    pub current: bool,
    /// Only on this remote: switching creates the local branch, tracking it.
    pub remote: Option<String>,
    /// A local branch's upstream (`origin/main`), when it tracks one.
    pub upstream: Option<String>,
    /// A local branch that has a namesake on this remote.
    pub on_remote: Option<String>,
}

/// `%(refname)\0%(HEAD)\0%(upstream:short)` per line: local branches first, then remote ones no local branch has.
pub fn parse_branches(out: &str) -> Vec<Branch> {
    let mut local: Vec<Branch> = Vec::new();
    let mut remote: Vec<Branch> = Vec::new();
    for line in out.split('\n') {
        let mut f = line.split('\0');
        let (r, head, up) = (
            f.next().unwrap_or_default(),
            f.next().unwrap_or_default(),
            f.next().unwrap_or_default(),
        );
        if let Some(name) = r.strip_prefix("refs/heads/") {
            local.push(Branch {
                name: name.into(),
                current: head == "*",
                upstream: Some(up.to_owned()).filter(|u| !u.is_empty()),
                ..Branch::default()
            });
        } else if let Some(rest) = r.strip_prefix("refs/remotes/")
            && !r.ends_with("/HEAD")
        {
            let (on, name) = rest.split_once('/').unwrap_or((rest, ""));
            remote.push(Branch {
                name: name.into(),
                remote: Some(on.into()),
                ..Branch::default()
            });
        }
    }
    for b in &mut local {
        if let Some(twin) = remote.iter().find(|r| r.name == b.name) {
            b.on_remote = twin.remote.clone();
        }
    }
    let have: HashSet<String> = local.iter().map(|b| b.name.clone()).collect();
    let mut seen = HashSet::new();
    local.extend(
        remote
            .into_iter()
            .filter(|b| !have.contains(&b.name) && seen.insert(b.name.clone())),
    );
    local
}

pub fn load_branches(h: &impl Host, cwd: &str) -> Result<Vec<Branch>, Problem> {
    let r = h.exec(
        "git",
        &[
            QUIET,
            "for-each-ref",
            "--format=%(refname)%00%(HEAD)%00%(upstream:short)",
            "refs/heads",
            "refs/remotes",
        ],
        &repo_root(h, cwd),
    );
    Ok(parse_branches(&ran(r)?.stdout))
}

/// Why a new branch's name will not do, before git is asked.
pub fn branch_problem(name: &str, branches: &[Branch]) -> Option<Problem> {
    let n = name.trim();
    if n.is_empty() {
        return Some(Problem::new(
            "The branch has no name.",
            "Type a name, such as feat/retry-webhooks.",
        ));
    }
    let invalid = n.chars().any(|c| c.is_whitespace() || "~^:?*[\\".contains(c))
        || n.contains("..")
        || n.starts_with(['-', '/', '.'])
        || n.ends_with(['/', '.'])
        || n.ends_with(".lock")
        || n.contains("@{");
    if invalid {
        return Some(Problem::new(
            format!("\"{n}\" is not a valid branch name."),
            "Use letters, digits, -, _, / and . for a branch name, without spaces.",
        ));
    }
    if branches.iter().any(|b| b.remote.is_none() && b.name == n) {
        return Some(Problem::new(
            format!("A branch named {n} exists already."),
            "Pick another name, or switch to it from the list.",
        ));
    }
    None
}

/// Switch; git refuses when a change would be lost, and its words say which files.
pub fn switch_to(h: &impl Host, cwd: &str, name: &str) -> Done {
    act(h, cwd, &["switch", name])
}

/// A new branch from HEAD, switched to; the changes come along.
pub fn create_branch(h: &impl Host, cwd: &str, name: &str) -> Done {
    act(h, cwd, &["switch", "-c", name.trim()])
}

/// `git branch -m`: the name checked by `branch_problem` first.
pub fn rename_branch(h: &impl Host, cwd: &str, from: &str, to: &str) -> Done {
    act(h, cwd, &["branch", "-m", from, to.trim()])
}

/// A delete refused: `unmerged` when the branch has commits no other branch has (the second ask can follow).
#[derive(Clone, Debug, PartialEq)]
pub struct Undeleted {
    pub problem: Problem,
    pub unmerged: bool,
}

/// `git branch -d`; `force`: `-D`, after the person said yes a second time. The checked-out branch is refused, and
/// a branch with commits no other branch has answers `unmerged` (git's -d refuses it) so the second ask can follow.
pub fn delete_branch(h: &impl Host, cwd: &str, b: &Branch, force: bool) -> Result<(), Undeleted> {
    let refused = |problem, unmerged| Undeleted { problem, unmerged };
    if b.current {
        return Err(refused(
            Problem::new(
                format!("{} is checked out here.", b.name),
                "Switch to another branch first, then delete it.",
            ),
            false,
        ));
    }
    match act(h, cwd, &["branch", if force { "-D" } else { "-d" }, &b.name]) {
        Err(p) if p.why.to_lowercase().contains("not fully merged") => Err(refused(
            Problem::new(
                format!("{} has commits no other branch has.", b.name),
                "Delete anyway to lose them, or merge it first.",
            ),
            true,
        )),
        Err(p) => Err(refused(p, false)),
        Ok(()) => Ok(()),
    }
}

/// Upstream, as the old ADE's toggle: one tracked stops being (`--unset-upstream`); one not tracked tracks its
/// namesake on the remote (`--set-upstream-to`), or, with none there, is published (`push --set-upstream`).
pub fn toggle_upstream(h: &impl Host, cwd: &str, b: &Branch) -> Done {
    if b.upstream.is_some() {
        return act(h, cwd, &["branch", "--unset-upstream", &b.name]);
    }
    if let Some(on) = &b.on_remote {
        return act(
            h,
            cwd,
            &["branch", &format!("--set-upstream-to={on}/{}", b.name), &b.name],
        );
    }
    push(h, cwd, &b.name, true, false)
}

/// The upstream button's words for a branch.
pub fn upstream_text(b: &Branch) -> String {
    match (&b.upstream, &b.on_remote) {
        (Some(up), _) => format!("Stop tracking {up}"),
        (None, Some(on)) => format!("Track {on}/{}", b.name),
        _ => "Publish".into(),
    }
}

// ── Stash ────────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Stash {
    /// `stash@{0}` (the TS `ref`).
    pub reference: String,
    /// `On main: wip`
    pub text: String,
}

pub fn parse_stashes(out: &str) -> Vec<Stash> {
    out.split('\n')
        .filter(|l| l.contains('\0'))
        .map(|l| {
            let mut f = l.split('\0');
            Stash {
                reference: f.next().unwrap_or_default().into(),
                text: f.next().unwrap_or_default().into(),
            }
        })
        .collect()
}

pub fn load_stashes(h: &impl Host, cwd: &str) -> Result<Vec<Stash>, Problem> {
    let r = h.exec(
        "git",
        &[QUIET, "stash", "list", "--format=%gd%x00%s"],
        &repo_root(h, cwd),
    );
    Ok(parse_stashes(&ran(r)?.stdout))
}

/// Put every change away, untracked files too; git exits 0 with nothing to save, so that is read from its words.
pub fn stash_save(h: &impl Host, cwd: &str, message: &str) -> Done {
    let mut args = vec!["stash", "push", "--include-untracked"];
    let message = message.trim();
    if !message.is_empty() {
        args.extend(["-m", message]);
    }
    let r = ran(h.exec("git", &args, &repo_root(h, cwd)))?;
    if format!("{}{}", r.stdout, r.stderr)
        .to_lowercase()
        .contains("no local changes to save")
    {
        return Err(Problem::new(
            "There are no changes to stash.",
            "A stash holds changes not yet committed: change a file first.",
        ));
    }
    Ok(())
}

/// Bring a stash's changes back; the stash stays until dropped.
pub fn stash_apply(h: &impl Host, cwd: &str, reference: &str) -> Done {
    act(h, cwd, &["stash", "apply", reference])
}

/// Delete a stash for good. Asked first.
pub fn stash_drop(h: &impl Host, cwd: &str, reference: &str) -> Done {
    act(h, cwd, &["stash", "drop", reference])
}

// ── Hunks ────────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Patch {
    /// The lines before the first hunk: `diff --git`, `index`, `---`, `+++`.
    pub head: Vec<String>,
    /// Each hunk's lines, its `@@` line first; a line keeps its `\r`.
    pub hunks: Vec<Vec<String>>,
    pub binary: bool,
}

/// One file's `git diff` as its head and hunks.
pub fn parse_diff(text: &str) -> Patch {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    let mut p = Patch::default();
    for l in lines {
        if l.starts_with("@@") {
            p.hunks.push(vec![l.to_owned()]);
        } else if let Some(h) = p.hunks.last_mut() {
            h.push(l.to_owned());
        } else {
            p.head.push(l.to_owned());
        }
    }
    p.binary = p.head.iter().any(|l| {
        l == "GIT binary patch"
            || l
                .strip_prefix("Binary files ")
                .is_some_and(|r| r.contains(" differ"))
    });
    p
}

/// A patch of one hunk alone, as `git apply` reads it.
pub fn hunk_patch(p: &Patch, i: usize) -> String {
    let mut out = p.head.clone();
    out.extend(p.hunks[i].iter().cloned());
    format!("{}\n", out.join("\n"))
}

/// `@@ -12,6 +12,8 @@ fn` → `lines 12–19`: the hunk's place in the new file, for its header.
pub fn hunk_place(header: &str) -> String {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let place = || -> Option<String> {
        let rest = header.strip_prefix("@@ -")?;
        let n = digits(rest);
        let mut rest = rest.get(n..).filter(|_| n > 0)?;
        if let Some(r) = rest.strip_prefix(',') {
            let n = digits(r);
            rest = r.get(n..).filter(|_| n > 0)?;
        }
        let rest = rest.strip_prefix(" +")?;
        let n = digits(rest);
        let start: u64 = rest.get(..n).filter(|_| n > 0)?.parse().ok()?;
        let mut rest = &rest[n..];
        let mut count = 1;
        if let Some(r) = rest.strip_prefix(',') {
            let n = digits(r);
            count = r.get(..n).filter(|_| n > 0)?.parse().ok()?;
            rest = &r[n..];
        }
        rest.strip_prefix(" @@")?;
        Some(if count <= 1 {
            format!("line {start}")
        } else {
            format!("lines {start}–{}", start + count - 1)
        })
    };
    place().unwrap_or_else(|| header.to_owned())
}

/// The file's change as hunks: staged is the index against HEAD, unstaged the file against the index.
pub fn load_patch(h: &impl Host, cwd: &str, c: &FileChange, staged: bool) -> Result<Patch, Problem> {
    if c.entry.kind == Kind::Untracked {
        return Ok(Patch::default());
    }
    let mut args = vec![QUIET, "diff"];
    if staged {
        args.push("--cached");
    }
    args.extend(["--no-color", "--no-ext-diff", "-M", "--"]);
    match (&c.entry.from, staged) {
        (Some(from), true) => args.extend([from.as_str(), c.entry.path.as_str()]),
        _ => args.push(&c.entry.path),
    }
    let r = ran(h.exec("git", &args, &repo_root(h, cwd)))?;
    Ok(parse_diff(&r.stdout))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HunkAction {
    Stage,
    Unstage,
    Discard,
}

/// Stage, unstage or throw away one hunk: the hunk is written to the repository's git folder (`git apply` reads
/// a patch from a file; a view's `exec` has no stdin) and applied there. Discard is asked first.
pub fn apply_hunk(h: &impl Host, cwd: &str, p: &Patch, i: usize, how: HunkAction) -> Done {
    let root = repo_root(h, cwd);
    let dir = ran(h.exec("git", &[QUIET, "rev-parse", "--absolute-git-dir"], &root))?;
    let file = format!("{}/orrery-hunk.patch", dir.stdout.trim());
    match h.write_text_file(&file, &hunk_patch(p, i)) {
        Outcome::Ok(()) => {}
        Outcome::Refused { why, fix } => return Err(Problem { why, fix }),
        Outcome::Error(e) => {
            return Err(Problem::new(
                e,
                "Check that the machine is connected, then try again.",
            ));
        }
    }
    let flags: &[&str] = match how {
        HunkAction::Stage => &["--cached"],
        HunkAction::Unstage => &["--cached", "-R"],
        HunkAction::Discard => &["-R"],
    };
    let mut args = vec!["apply"];
    args.extend(flags);
    args.extend(["--whitespace=nowarn", &file]);
    act(h, cwd, &args)
}

/// Over this, a file's change is not drawn (a diff of it would stall the view).
pub const HUGE: u64 = 1024 * 1024;

fn fresh(c: &FileChange) -> bool {
    matches!(c.entry.kind, Kind::Added | Kind::Untracked | Kind::Copied)
}

/// The larger side's size in bytes, from git and the folder; 0 for a side that cannot be read (the read says why).
pub fn change_size(h: &impl Host, cwd: &str, c: &FileChange, staged: bool) -> u64 {
    let root = repo_root(h, cwd);
    let blob = |spec: String| {
        stdout_of(h.exec("git", &[QUIET, "cat-file", "-s", &spec], &root))
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    };
    let path = &c.entry.path;
    let disk = || {
        let (dir, name) = match path.rfind('/') {
            Some(at) => (absolute(&root, &path[..at]), &path[at + 1..]),
            None => (root.clone(), path.as_str()),
        };
        h.list_dir(&dir)
            .ok()
            .and_then(|v| v.into_iter().find(|e| e.name == name))
            .and_then(|e| e.size)
            .unwrap_or(0)
    };
    let deleted = c.entry.kind == Kind::Deleted;
    let sizes = if staged {
        [
            if fresh(c) { 0 } else { blob(format!("HEAD:{}", c.entry.from.as_ref().unwrap_or(path))) },
            if deleted { 0 } else { blob(format!(":{path}")) },
        ]
    } else {
        [
            if c.entry.kind == Kind::Untracked { 0 } else { blob(format!(":{path}")) },
            if deleted { 0 } else { disk() },
        ]
    };
    sizes[0].max(sizes[1])
}

thread_local! {
    static ROOTS: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

/// The repository's root (`git rev-parse --show-toplevel`): git's paths are relative to it, not to an agent's folder
/// in a subfolder. Read once per folder; when the read fails, the folder itself, and it is read again next time.
pub fn repo_root(h: &impl Host, cwd: &str) -> String {
    if let Some(known) = ROOTS.with(|r| r.borrow().get(cwd).cloned()) {
        return known;
    }
    let root = stdout_of(h.exec("git", &[QUIET, "rev-parse", "--show-toplevel"], cwd))
        .map(|s| s.trim().to_owned())
        .unwrap_or_default();
    if root.is_empty() {
        return cwd.to_owned();
    }
    ROOTS.with(|r| r.borrow_mut().insert(cwd.to_owned(), root.clone()));
    root
}

/// `c` with `paths` moved to the staged list (`to_staged`) or back, drawn at once while git runs: the next read puts
/// right what git did otherwise. An untracked file staged reads as added.
pub fn moved(c: &Changes, paths: &[String], to_staged: bool) -> Changes {
    let mut c = c.clone();
    let (from, to) = if to_staged { (&mut c.unstaged, &mut c.staged) } else { (&mut c.staged, &mut c.unstaged) };
    let (going, kept): (Vec<_>, Vec<_>) = from.drain(..).partition(|f| paths.contains(&f.entry.path));
    *from = kept;
    for mut f in going {
        if to_staged && f.entry.kind == Kind::Untracked {
            f.entry.kind = Kind::Added;
        }
        to.retain(|t| t.entry.path != f.entry.path);
        to.push(f);
    }
    to.sort_by(|a, b| a.entry.path.cmp(&b.entry.path));
    c
}

/// `git add -- <paths>` at the repository's root: `--` so a path that starts with `-` is never read as a flag.
pub fn stage(h: &impl Host, cwd: &str, paths: &[&str]) -> Done {
    let mut args = vec!["add", "--"];
    args.extend(paths);
    act(h, cwd, &args)
}

/// `git reset -q -- <paths>`: out of the index, the edits kept; it works before the first commit too.
pub fn unstage(h: &impl Host, cwd: &str, paths: &[&str]) -> Done {
    let mut args = vec!["reset", "-q", "--"];
    args.extend(paths);
    act(h, cwd, &args)
}

/// The two sides of a file's change, `\n` line ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Sides {
    pub old: String,
    pub new: String,
}

fn lf(t: &str) -> String {
    t.replace("\r\n", "\n").replace('\r', "\n")
}

pub(crate) fn binary(t: &str) -> bool {
    t.chars().take(8000).any(|c| c == '\0')
}

/// A file's change as two texts: staged is the last commit against the index, unstaged the index against the file
/// on disk. A side the file is not on (added, deleted, untracked) is empty.
pub fn load_sides(h: &impl Host, cwd: &str, c: &FileChange, staged: bool) -> Result<Sides, Problem> {
    let root = repo_root(h, cwd);
    if change_size(h, cwd, c, staged) > HUGE {
        return Err(Problem::new(
            "This file is over 1 MB: its change is not drawn.",
            "Open it in Files, or run git diff on it in a terminal.",
        ));
    }
    let show = |spec: String| ran(h.exec("git", &[QUIET, "show", &spec], &root)).map(|r| r.stdout);
    let path = &c.entry.path;
    let from = c.entry.from.as_ref().unwrap_or(path);
    let deleted = c.entry.kind == Kind::Deleted;
    let (mut old, mut now) = (String::new(), String::new());
    if staged {
        if !fresh(c) {
            old = show(format!("HEAD:{from}"))?;
        }
        if !deleted {
            now = show(format!(":{path}"))?;
        }
    } else {
        if c.entry.kind != Kind::Untracked {
            old = show(format!(":{path}"))?;
        }
        if !deleted {
            now = match h.read_text_file(&absolute(&root, path)) {
                Outcome::Ok(t) => t,
                Outcome::Refused { why, fix } => return Err(Problem { why, fix }),
                Outcome::Error(e) => {
                    return Err(Problem::new(
                        e,
                        "Check that the machine is connected, then press r.",
                    ));
                }
            };
        }
    }
    if binary(&old) || binary(&now) {
        return Err(Problem::new(
            "This is a binary file.",
            "Open it with another program to see what changed.",
        ));
    }
    Ok(Sides {
        old: lf(&old),
        new: lf(&now),
    })
}

/// How strongly a kind shows when one file is in both lists: conflict > deleted > added/untracked > modified > renamed.
fn strength(k: Kind) -> u8 {
    match k {
        Kind::Conflict(_) => 5,
        Kind::Deleted => 4,
        Kind::Added | Kind::Untracked | Kind::Copied => 3,
        Kind::Modified | Kind::Type => 2,
        Kind::Renamed => 1,
    }
}

/// Every changed file once, sorted by path: a file in both lists is one entry, its counts summed (a binary side makes
/// both `None`), its kind the strongest, its rename source kept. shortcut: the sum is staged + unstaged, not git's
/// count against HEAD (a line staged and then reverted counts twice).
pub fn merged_changes(staged: &[FileChange], unstaged: &[FileChange]) -> Vec<FileChange> {
    let mut out: Vec<FileChange> = Vec::new();
    for c in staged.iter().chain(unstaged) {
        let Some(at) = out.iter().position(|o| o.entry.path == c.entry.path) else {
            out.push(c.clone());
            continue;
        };
        let o = &mut out[at];
        o.counts = match (o.counts, c.counts) {
            (Some(a), Some(b)) => Some(Counts {
                added: a.added.zip(b.added).map(|(x, y)| x + y),
                deleted: a.deleted.zip(b.deleted).map(|(x, y)| x + y),
            }),
            (a, b) => a.or(b),
        };
        let from = o.entry.from.clone().or_else(|| c.entry.from.clone());
        if strength(c.entry.kind) > strength(o.entry.kind) {
            o.entry.kind = c.entry.kind;
        }
        o.entry.from = from;
    }
    out.sort_by(|a, b| a.entry.path.cmp(&b.entry.path));
    out
}

/// A file's change against the last commit (`git diff HEAD` semantics), as two texts: HEAD's version against the file
/// on disk. A new or untracked file has an empty old side, a deleted one an empty new side. A conflicted file reads as
/// it is on disk, markers and all; a side it lacks is empty.
pub fn load_head_sides(h: &impl Host, cwd: &str, c: &FileChange) -> Result<Sides, Problem> {
    let root = repo_root(h, cwd);
    if change_size(h, cwd, c, false) > HUGE {
        return Err(Problem::new(
            "This file is over 1 MB: its change is not drawn.",
            "Open it in Files, or run git diff on it in a terminal.",
        ));
    }
    let conflict = matches!(c.entry.kind, Kind::Conflict(_));
    let from = c.entry.from.as_ref().unwrap_or(&c.entry.path);
    let old = if fresh(c) {
        String::new()
    } else {
        match ran(h.exec("git", &[QUIET, "show", &format!("HEAD:{from}")], &root)) {
            Ok(r) => r.stdout,
            Err(_) if conflict => String::new(),
            Err(p) => return Err(p),
        }
    };
    let now = if c.entry.kind == Kind::Deleted {
        String::new()
    } else {
        match h.read_text_file(&absolute(&root, &c.entry.path)) {
            Outcome::Ok(t) => t,
            _ if conflict => String::new(),
            Outcome::Refused { why, fix } => return Err(Problem { why, fix }),
            Outcome::Error(e) => {
                return Err(Problem::new(e, "Check that the machine is connected, then press r."));
            }
        }
    };
    if binary(&old) || binary(&now) {
        return Err(Problem::new(
            "This is a binary file.",
            "Open it with another program to see what changed.",
        ));
    }
    Ok(Sides { old: lf(&old), new: lf(&now) })
}

/// A git path under the repository's root as an absolute path.
pub fn absolute(cwd: &str, path: &str) -> String {
    format!("{}/{path}", cwd.trim_end_matches(['/', '\\']))
}

/// Open a file in the Files extension (the shell's `open-file <path> <cwd>`: the path from the repository's root,
/// the agent's folder as `cwd`); the words to notify when it cannot. A deleted file opens too: Files shows what was
/// removed.
pub fn open_file(h: &impl Host, cwd: &str, c: &FileChange) -> Option<String> {
    let path = absolute(&repo_root(h, cwd), &c.entry.path);
    match h.run("open-file", &[&path, cwd]) {
        Outcome::Ok(_) => None,
        Outcome::Refused { why, fix } => Some(format!("{why} {fix}")),
        Outcome::Error(e) => Some(e),
    }
}

/// One line of a section: a folder (`▾ src/`) or a file. `name` is what the line shows after its indent.
#[derive(Clone, Debug, PartialEq)]
pub enum Row<'a> {
    Dir {
        /// `src/`, `src/ui/`: what folds it.
        key: String,
        name: String,
        depth: usize,
        open: bool,
    },
    File {
        change: &'a FileChange,
        name: String,
        depth: usize,
    },
}

/// A rename or copy reads `old → new`: file names in the tree (`tree`), whole paths flat.
fn named(c: &FileChange, name: &str, tree: bool) -> String {
    match &c.entry.from {
        Some(from) if tree => format!("{} → {name}", from.rsplit('/').next().unwrap_or(from)),
        Some(from) => format!("{from} → {name}"),
        None => name.to_owned(),
    }
}

/// Flat: one row per file, its whole path. Tree: a row per folder, its files under it by name, one depth per
/// folder; a folder whose key (`src/`, `src/ui/`) is in `folded` hides everything under it.
pub fn rows<'a>(files: &'a [FileChange], tree: bool, folded: &HashSet<String>) -> Vec<Row<'a>> {
    if !tree {
        return files
            .iter()
            .map(|c| Row::File {
                change: c,
                name: named(c, &c.entry.path, false),
                depth: 0,
            })
            .collect();
    }
    let mut sorted: Vec<(&FileChange, Vec<&str>)> = files
        .iter()
        // An untracked folder is one entry whose path ends in `/`: a leaf named `folder/`.
        .map(|c| (c, c.entry.path.trim_end_matches('/').split('/').collect()))
        .collect();
    sorted.sort_by(|a, b| a.1.cmp(&b.1));
    let mut out = Vec::new();
    let mut shown: &[&str] = &[]; // the folders the previous file sat in
    for (c, parts) in &sorted {
        let (file, dirs) = parts.split_last().expect("split yields one part at least");
        let same = dirs.iter().zip(shown).take_while(|(a, b)| a == b).count();
        let mut hidden = false;
        for d in 0..dirs.len() {
            let key = format!("{}/", dirs[..=d].join("/"));
            let open = !folded.contains(&key);
            if d >= same {
                out.push(Row::Dir {
                    name: format!("{}/", dirs[d]),
                    key,
                    depth: d,
                    open,
                });
            }
            if !open {
                hidden = true;
                break;
            }
        }
        shown = dirs;
        if !hidden {
            let slash = if c.entry.path.ends_with('/') { "/" } else { "" };
            out.push(Row::File {
                change: c,
                name: named(c, &format!("{file}{slash}"), true),
                depth: dirs.len(),
            });
        }
    }
    out
}

/// Row's `indent`: one cell, then two per folder above.
pub fn indent(r: &Row) -> usize {
    let (Row::Dir { depth, .. } | Row::File { depth, .. }) = r;
    1 + 2 * depth
}

/// Row's `glyph`: ▾/▸ for a folder, the status letter for a file.
pub fn glyph(r: &Row) -> &'static str {
    match r {
        Row::Dir { open: true, .. } => "▾",
        Row::Dir { .. } => "▸",
        Row::File { change, .. } => change.entry.kind.mark(),
    }
}

/// Row's `text`.
pub fn name<'r>(r: &'r Row) -> &'r str {
    let (Row::Dir { name, .. } | Row::File { name, .. }) = r;
    name
}

/// A row's props for `@getorrery/app/ui`'s Row, in the JSX view's order: a folder is a muted ▾/▸ and its name
/// bold; a file its letter in its tone, its name, and its counts at the end.
pub fn row_props(r: &Row, selected: bool) -> Value {
    match r {
        Row::Dir { .. } => json!({
            "indent": indent(r), "glyph": glyph(r), "text": name(r), "bold": true, "quiet": true, "selected": selected
        }),
        Row::File { change, .. } => {
            let mut v = json!({
                "indent": indent(r), "glyph": glyph(r), "glyphTone": change.entry.kind.tone(), "text": name(r),
                "quiet": true, "selected": selected
            });
            let t = trailing(change);
            if !t.is_empty() {
                v["trailing"] = json!(t);
            }
            v
        }
    }
}

// ── The desktop dialog's list: git colours, checkboxes, Tree or Flat ─────────────────────────────────────────────

/// `[extensions.changes] list`: how the list draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListForm {
    #[default]
    Tree,
    Flat,
}

/// Tree unless the setting says flat.
pub fn list_of(settings: &Value) -> ListForm {
    if settings.get("list").and_then(Value::as_str) == Some("flat") {
        ListForm::Flat
    } else {
        ListForm::Tree
    }
}

/// The rows a group shows, each with its hint: the tree (`rows`, no hint), or flat, each file its name with its
/// folder (or where it came from) after.
pub fn desk_rows<'a>(
    files: &'a [FileChange],
    form: ListForm,
    folded: &HashSet<String>,
) -> Vec<(Row<'a>, Option<String>)> {
    if form == ListForm::Tree {
        return rows(files, true, folded).into_iter().map(|r| (r, None)).collect();
    }
    files
        .iter()
        .map(|change| {
            let path = change.entry.path.trim_end_matches('/');
            let (dir, leaf) = path.rsplit_once('/').unwrap_or(("", path));
            let slash = if change.entry.path.ends_with('/') { "/" } else { "" };
            let hint = match &change.entry.from {
                Some(from) => Some(format!("from {from}")),
                None => Some(dir.to_owned()).filter(|d| !d.is_empty()),
            };
            (
                Row::File {
                    change,
                    name: format!("{leaf}{slash}"),
                    depth: 0,
                },
                hint,
            )
        })
        .collect()
}

/// The files a folder row holds (`src/`): every file whose path starts with it.
pub fn under<'a>(files: &'a [FileChange], key: &str) -> Vec<&'a FileChange> {
    files.iter().filter(|c| c.entry.path.starts_with(key)).collect()
}

/// Lines added and removed over `files` (a binary file counts none): `(add, del)`.
pub fn sums(files: &[FileChange]) -> (u64, u64) {
    files.iter().fold((0, 0), |(a, d), c| {
        let c = c.counts.unwrap_or(Counts {
            added: None,
            deleted: None,
        });
        (a + c.added.unwrap_or(0), d + c.deleted.unwrap_or(0))
    })
}

/// A box's state, the kit's `CheckState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    On,
    Off,
    Some,
}

impl CheckState {
    pub fn as_str(self) -> &'static str {
        match self {
            CheckState::On => "on",
            CheckState::Off => "off",
            CheckState::Some => "some",
        }
    }
}

/// A file's box: a staged one is on; an unstaged one is `some` when part of it is staged too (in both groups), else
/// off.
pub fn file_box(staged: bool, c: &FileChange, staged_paths: &HashSet<String>) -> CheckState {
    if staged {
        CheckState::On
    } else if staged_paths.contains(&c.entry.path) {
        CheckState::Some
    } else {
        CheckState::Off
    }
}

/// A folder's or a group's box from its files' boxes: on when all are, off when none is, else some.
pub fn box_of(boxes: &[CheckState]) -> CheckState {
    if !boxes.is_empty() && boxes.iter().all(|b| *b == CheckState::On) {
        CheckState::On
    } else if boxes.iter().all(|b| *b == CheckState::Off) {
        CheckState::Off
    } else {
        CheckState::Some
    }
}

/// Over this many lines changed, a file's diff is folded until the person asks for it (it stays readable).
pub const LARGE: u64 = 2000;

pub fn too_large(c: &FileChange) -> bool {
    let (a, d) = sums(std::slice::from_ref(c));
    a + d > LARGE
}

/// `8197` as `8,197`.
pub fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// The key lines under the list, the diff and the branch and stash lists.
pub const HINTS: [&str; 3] = [
    "s stage/unstage · S all · U unstage all · x discard · X all",
    "c commit · a amend · C commit+push · p push · P pull · f fetch",
    "b branches · z stashes · d diff · t tree · enter open · r refresh",
];
pub const DIFF_HINTS: [&str; 2] = [
    "[ ] hunk · h stage/unstage hunk · x discard hunk",
    "esc back · r refresh",
];
pub const BRANCH_HINTS: [&str; 1] = ["enter switch · n new branch · esc back"];
pub const STASH_HINTS: [&str; 1] = ["z stash all · enter apply · D drop · esc back"];

#[cfg(test)]
mod moved_tests {
    use super::*;

    fn f(path: &str, kind: Kind) -> FileChange {
        FileChange { entry: Entry { path: path.into(), from: None, kind }, counts: None }
    }

    #[test]
    fn a_file_moves_between_the_lists_at_once() {
        let c = Changes { staged: vec![f("a.ts", Kind::Modified)], unstaged: vec![f("c.ts", Kind::Untracked), f("b.ts", Kind::Modified)], ..Changes::default() };
        let m = moved(&c, &["c.ts".into()], true);
        assert_eq!(m.staged.iter().map(|x| x.entry.path.as_str()).collect::<Vec<_>>(), ["a.ts", "c.ts"]);
        assert_eq!(m.staged[1].entry.kind, Kind::Added);
        assert_eq!(m.unstaged.len(), 1);
        let back = moved(&m, &["a.ts".into()], false);
        assert_eq!(back.unstaged.iter().map(|x| x.entry.path.as_str()).collect::<Vec<_>>(), ["a.ts", "b.ts"]);
        // A path in neither list changes nothing.
        assert_eq!(moved(&c, &["z.ts".into()], true), c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::double::{Double, exit, fail, ok, refuse, text};
    use orrery_view::DirEntry;

    // Captured from git 2.x on a repo with a staged rename, a staged binary, a path with a space and a
    // non-ASCII untracked file.
    const STATUS: &str = "A  bin.dat\0RM new.txt\0old.txt\0 M sp ace.txt\0?? unt é.txt\0";
    const UNSTAGED: &str = "1\t0\tnew.txt\x001\t0\tsp ace.txt\0";
    const STAGED: &str = "-\t-\tbin.dat\x001\t0\t\0old.txt\0new.txt\0";
    const ROOT: &str = "exec git --no-optional-locks rev-parse --show-toplevel";

    fn e(path: &str, from: Option<&str>, kind: Kind) -> Entry {
        Entry {
            path: path.into(),
            from: from.map(Into::into),
            kind,
        }
    }

    fn fc(path: &str, kind: Kind) -> FileChange {
        FileChange {
            entry: e(path, None, kind),
            counts: None,
        }
    }

    fn counted(path: &str, kind: Kind, added: Option<u64>, deleted: Option<u64>) -> FileChange {
        FileChange {
            entry: e(path, None, kind),
            counts: Some(Counts { added, deleted }),
        }
    }

    const BOTH: Kind = Kind::Conflict(ConflictKind::BothModified);

    // ── phase ──

    #[test]
    fn phase_is_loading_never_a_small_list_until_the_folders_first_answer() {
        assert_eq!(phase(None, None), Phase::None);
        assert_eq!(phase(Some("/r"), None), Phase::Loading);
        assert_eq!(phase(Some("/r"), Some(&Ok(Changes::default()))), Phase::Ready);
        assert_eq!(
            phase(Some("/r"), Some(&Err(Problem::new("Not a git folder.", "Run git init.")))),
            Phase::Ready
        );
    }

    // ── parseStatus ──

    #[test]
    fn parse_status_splits_staged_and_unstaged_keeps_a_renames_source_and_the_untracked_file() {
        let (staged, unstaged) = parse_status(STATUS);
        assert_eq!(
            staged,
            vec![
                e("bin.dat", None, Kind::Added),
                e("new.txt", Some("old.txt"), Kind::Renamed)
            ]
        );
        assert_eq!(
            unstaged,
            vec![
                e("new.txt", None, Kind::Modified),
                e("sp ace.txt", None, Kind::Modified),
                e("unt é.txt", None, Kind::Untracked)
            ]
        );
    }

    #[test]
    fn parse_status_lists_a_conflict_once_unstaged_and_skips_ignored_files() {
        assert_eq!(
            parse_status("UU a.ts\0!! dist/x\0"),
            (vec![], vec![e("a.ts", None, BOTH)])
        );
        // Not git's shape: skipped, never a panic on a non-ASCII byte boundary.
        assert_eq!(parse_status("é\0éé\0"), (vec![], vec![]));
    }

    #[test]
    fn parse_status_reads_nothing_from_an_empty_status() {
        assert_eq!(parse_status(""), (vec![], vec![]));
    }

    // ── parseNumstat ──

    #[test]
    fn parse_numstat_counts_lines_keys_a_rename_by_its_new_path_and_marks_a_binary() {
        let s = parse_numstat(STAGED);
        assert_eq!(s.len(), 2);
        assert_eq!(s["bin.dat"], Counts { added: None, deleted: None });
        assert_eq!(s["new.txt"], Counts { added: Some(1), deleted: Some(0) });
        assert_eq!(
            parse_numstat(UNSTAGED)["sp ace.txt"],
            Counts { added: Some(1), deleted: Some(0) }
        );
    }

    // ── combine and trailing ──

    #[test]
    fn combine_puts_each_sides_counts_on_its_side_as_rows_spans() {
        let c = combine(parse_status(STATUS), &parse_numstat(UNSTAGED), &parse_numstat(STAGED));
        let s = |v: &[FileChange]| v.iter().map(trailing).collect::<Vec<_>>();
        let one = |t: &str, tone: &'static str| vec![(t.to_owned(), tone)];
        assert_eq!(s(&c.staged), [one("bin", "d"), one("+1", "ok")]);
        assert_eq!(s(&c.unstaged), [one("+1", "ok"), one("+1", "ok"), one("new", "d")]);
    }

    #[test]
    fn spans_added_in_ok_deleted_in_er_with_its_leading_space_nothing_for_0_0_or_no_counts() {
        let f = |a, d| counted("a", Kind::Modified, a, d);
        assert_eq!(
            trailing(&f(Some(8), Some(3))),
            [("+8".to_owned(), "ok"), (" -3".to_owned(), "er")]
        );
        assert_eq!(trailing(&f(Some(0), Some(40))), [(" -40".to_owned(), "er")]);
        assert!(trailing(&f(Some(0), Some(0))).is_empty());
        assert!(trailing(&fc("a", Kind::Modified)).is_empty());
    }

    // ── headText ──

    #[test]
    fn head_text_names_the_branch_and_counts_the_files() {
        assert_eq!(head_text("main", 5), "main · 5 files ");
        assert_eq!(head_text("a1b2c3d", 1), "a1b2c3d · 1 file ");
    }

    // ── rows ──

    fn tree_files() -> Vec<FileChange> {
        let f = |path: &str, from: Option<&str>| FileChange {
            entry: e(path, from, Kind::Modified),
            counts: None,
        };
        vec![
            f("src/ui/b.ts", None),
            f("README.md", None),
            f("src/a.ts", None),
            f("src/ui/c.ts", Some("src/ui/old.ts")),
        ]
    }

    /// What Row draws from the props: `indent` spaces, the glyph, a space, the text.
    fn lines(r: &[Row]) -> Vec<String> {
        r.iter()
            .map(|x| {
                let p = row_props(x, false);
                format!(
                    "{}{} {}",
                    " ".repeat(p["indent"].as_u64().unwrap() as usize),
                    p["glyph"].as_str().unwrap(),
                    p["text"].as_str().unwrap()
                )
            })
            .collect()
    }

    fn set(keys: &[&str]) -> HashSet<String> {
        keys.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn rows_flat_one_row_per_file_its_whole_path_in_gits_order_a_rename_reads_old_to_new() {
        let files = tree_files();
        assert_eq!(
            lines(&rows(&files, false, &set(&[]))),
            [" M src/ui/b.ts", " M README.md", " M src/a.ts", " M src/ui/old.ts → src/ui/c.ts"]
        );
    }

    #[test]
    fn rows_tree_a_row_per_folder_its_files_indented_two_cells_per_depth_a_rename_by_file_names() {
        let files = tree_files();
        assert_eq!(
            lines(&rows(&files, true, &set(&[]))),
            [" M README.md", " ▾ src/", "   M a.ts", "   ▾ ui/", "     M b.ts", "     M old.ts → c.ts"]
        );
    }

    #[test]
    fn rows_tree_a_folded_folder_shows_closed_and_hides_what_is_under_it() {
        let files = tree_files();
        assert_eq!(
            lines(&rows(&files, true, &set(&["src/ui/"]))),
            [" M README.md", " ▾ src/", "   M a.ts", "   ▸ ui/"]
        );
        assert_eq!(lines(&rows(&files, true, &set(&["src/"]))), [" M README.md", " ▸ src/"]);
    }

    #[test]
    fn rows_tree_an_untracked_folder_is_one_row_named_as_git_names_it() {
        let files = [fc("src/a.ts", Kind::Modified), fc(".orrery/", Kind::Modified), fc("src/new/", Kind::Modified)];
        assert_eq!(
            lines(&rows(&files, true, &set(&[]))),
            [" M .orrery/", " ▾ src/", "   M a.ts", "   M new/"]
        );
    }

    #[test]
    fn rows_props_a_folder_and_a_file_as_the_rust_view_sends_them() {
        let c = [counted("src/a.ts", Kind::Modified, Some(8), Some(3))];
        let r = rows(&c, true, &set(&[]));
        assert_eq!(
            row_props(&r[0], false).to_string(),
            r#"{"indent":1,"glyph":"▾","text":"src/","bold":true,"quiet":true,"selected":false}"#
        );
        assert_eq!(
            row_props(&r[1], true).to_string(),
            r#"{"indent":3,"glyph":"M","glyphTone":"at","text":"a.ts","quiet":true,"selected":true,"trailing":[["+8","ok"],[" -3","er"]]}"#
        );
        let x = counted("x", Kind::Deleted, Some(0), Some(0));
        let row = Row::File { change: &x, name: "x".into(), depth: 0 };
        assert!(row_props(&row, false).get("trailing").is_none());
    }

    #[test]
    fn rows_reads_nothing_from_no_files() {
        assert!(rows(&[], true, &set(&[])).is_empty());
    }

    // ── with the double ──

    fn answers() -> Vec<(&'static str, crate::controller::double::Answer)> {
        vec![
            ("exec git --no-optional-locks status --porcelain=v1 -z", ok(STATUS)),
            ("exec git --no-optional-locks diff --numstat -z", ok(UNSTAGED)),
            ("exec git --no-optional-locks diff --cached --numstat -z", ok(STAGED)),
            ("exec git --no-optional-locks symbolic-ref --short -q HEAD", ok("main\n")),
        ]
    }

    #[test]
    fn loads_a_folders_changes_and_its_branch_with_four_git_reads_in_that_folder() {
        let app = Double::new(answers());
        let c = load_changes(&app, "/p/shop").unwrap();
        assert_eq!(c.unstaged.len(), 3);
        assert_eq!(c.branch, "main");
        let cwds: Vec<_> = app.calls().into_iter().map(|c| c.cwd).collect();
        assert_eq!(cwds, vec![Some("/p/shop".to_owned()); 4]);
    }

    #[test]
    fn names_a_detached_head_by_its_short_sha() {
        let app = Double::new(answers());
        app.set("exec git --no-optional-locks symbolic-ref --short -q HEAD", exit("", 1, ""));
        app.set("exec git --no-optional-locks rev-parse --short HEAD", ok("a1b2c3d\n"));
        assert_eq!(load_changes(&app, "/p").unwrap().branch, "a1b2c3d");
    }

    #[test]
    fn opens_a_file_with_the_shells_open_file_its_absolute_path_and_the_folder() {
        let app = Double::default();
        assert_eq!(open_file(&app, "/p/shop/", &fc("src/a.ts", Kind::Modified)), None);
        assert_eq!(app.calls()[1].args, ["open-file", "/p/shop/src/a.ts", "/p/shop/"]);
    }

    #[test]
    fn opens_a_deleted_file_too_and_says_why_a_file_cannot_open_refused_failed() {
        let app = Double::new(vec![(
            "run open-file",
            refuse("Nothing opens files.", "Install the Files extension."),
        )]);
        assert_eq!(
            open_file(&app, "/p", &fc("gone.ts", Kind::Deleted)).as_deref(),
            Some("Nothing opens files. Install the Files extension.")
        );
        assert_eq!(app.calls().last().unwrap().args, ["open-file", "/p/gone.ts", "/p"]);
        assert_eq!(
            open_file(&app, "/p", &fc("a.ts", Kind::Modified)).as_deref(),
            Some("Nothing opens files. Install the Files extension.")
        );
        app.set("run open-file", fail("no such file"));
        assert_eq!(open_file(&app, "/p", &fc("a.ts", Kind::Modified)).as_deref(), Some("no such file"));
    }

    #[test]
    fn says_a_folder_is_not_a_repository_with_the_fix() {
        let app = Double::new(vec![(
            "exec git --no-optional-locks status --porcelain=v1 -z",
            exit("", 128, "fatal: not a git repository (or any of the parent directories): .git"),
        )]);
        assert_eq!(
            load_changes(&app, "/tmp"),
            Err(Problem::new(
                "This folder is not a git repository.",
                "Open an agent in a git repository, or run `git init` here."
            ))
        );
    }

    #[test]
    fn shows_the_nodes_refusal_as_it_is() {
        let app = Double::new(vec![(
            "exec git --no-optional-locks status --porcelain=v1 -z",
            refuse("`changes` may not run `git`", "add \"git\" to [requires] spawn"),
        )]);
        assert_eq!(
            load_changes(&app, "/p"),
            Err(Problem::new("`changes` may not run `git`", "add \"git\" to [requires] spawn"))
        );
    }

    #[test]
    fn stages_with_git_add_double_dash_so_a_path_like_dash_x_is_not_a_flag_no_root_read_the_folder() {
        let app = Double::new(vec![("exec git add -- -x.ts", ok(""))]);
        assert_eq!(stage(&app, "/p", &["-x.ts"]), Ok(()));
        let call = &app.calls()[1];
        assert_eq!(call.args, ["git", "add", "--", "-x.ts"]);
        assert_eq!(call.cwd.as_deref(), Some("/p"));
    }

    #[test]
    fn an_agent_in_repo_sub_opens_repo_path_and_stages_from_the_root_reading_the_root_once() {
        let app = Double::new(vec![(ROOT, ok("/repo\n")), ("exec git add -- src/a.ts", ok(""))]);
        assert_eq!(open_file(&app, "/repo/sub", &fc("src/a.ts", Kind::Modified)), None);
        assert_eq!(stage(&app, "/repo/sub", &["src/a.ts"]), Ok(()));
        let calls: Vec<String> = app.calls().iter().map(|c| c.to_string()).collect();
        assert_eq!(
            calls,
            [
                "exec git --no-optional-locks rev-parse --show-toplevel @/repo/sub",
                "run open-file /repo/src/a.ts /repo/sub",
                "exec git add -- src/a.ts @/repo",
            ]
        );
    }

    // ── unstage and the two sides of a change ──

    #[test]
    fn unstages_with_git_reset_q_path_at_the_root() {
        let app = Double::new(vec![(ROOT, ok("/u\n")), ("exec git reset -q -- a.ts", ok(""))]);
        assert_eq!(unstage(&app, "/u", &["a.ts"]), Ok(()));
        app.set("exec git reset -q -- a.ts", exit("", 128, "fatal: not a git repository"));
        assert_eq!(
            unstage(&app, "/u", &["a.ts"]).unwrap_err().why,
            "This folder is not a git repository."
        );
    }

    #[test]
    fn reads_a_staged_change_as_the_last_commit_against_the_index() {
        let app = Double::new(vec![
            (ROOT, ok("/s\n")),
            ("exec git --no-optional-locks show HEAD:a.ts", ok("one\r\n")),
            ("exec git --no-optional-locks show :a.ts", ok("two\n")),
        ]);
        assert_eq!(
            load_sides(&app, "/s", &fc("a.ts", Kind::Modified), true),
            Ok(Sides { old: "one\n".into(), new: "two\n".into() })
        );
    }

    #[test]
    fn reads_an_unstaged_change_as_the_index_against_the_file_and_an_untracked_file_against_nothing() {
        let app = Double::new(vec![
            (ROOT, ok("/w\n")),
            ("exec git --no-optional-locks show :a.ts", ok("old\n")),
            ("read /w/a.ts", text("new\n")),
            ("read /w/n.ts", text("fresh\n")),
        ]);
        let sides = |o: &str, n: &str| Ok(Sides { old: o.into(), new: n.into() });
        assert_eq!(load_sides(&app, "/w", &fc("a.ts", Kind::Modified), false), sides("old\n", "new\n"));
        assert_eq!(load_sides(&app, "/w", &fc("n.ts", Kind::Untracked), false), sides("", "fresh\n"));
        assert_eq!(load_sides(&app, "/w", &fc("a.ts", Kind::Deleted), false), sides("old\n", ""));
    }

    #[test]
    fn says_why_for_a_binary_file_or_a_refused_read() {
        let app = Double::new(vec![
            (ROOT, ok("/b\n")),
            ("exec git --no-optional-locks show :x.bin", ok("a\0b")),
            ("read /b/x.bin", text("a\0c")),
            ("read /b/y.ts", refuse("may not read", "add it to [requires] read")),
        ]);
        assert_eq!(
            load_sides(&app, "/b", &fc("x.bin", Kind::Modified), false).unwrap_err().why,
            "This is a binary file."
        );
        assert_eq!(
            load_sides(&app, "/b", &fc("y.ts", Kind::Untracked), false),
            Err(Problem::new("may not read", "add it to [requires] read"))
        );
    }

    // ── the branch against its remote ──

    const TRACK: &str = "exec git --no-optional-locks for-each-ref --format=%(upstream:short)%00%(upstream:track,nobracket) refs/heads/main";
    const PENDING: &str = "exec git --no-optional-locks rev-parse --revs-only --symbolic MERGE_HEAD REBASE_HEAD CHERRY_PICK_HEAD";

    #[test]
    fn reads_ahead_behind_gone_and_no_upstream() {
        let s = parse_track("origin/main\0ahead 2, behind 1\n");
        assert_eq!((s.upstream.as_str(), s.ahead, s.behind, s.gone), ("origin/main", 2, 1, false));
        let s = parse_track("origin/x\0gone\n");
        assert_eq!((s.gone, s.ahead), (true, 0));
        assert_eq!(parse_track("\0\n"), Sync::default());
    }

    #[test]
    fn badges_up_down_no_upstream_gone_nothing_in_step_or_detached() {
        let s = |f: fn(&mut Sync)| {
            let mut s = Sync { upstream: "origin/main".into(), ..Sync::default() };
            f(&mut s);
            s
        };
        assert_eq!(sync_text(Some(&s(|s| { s.ahead = 2; s.behind = 1 })), false), "↑2 ↓1");
        assert_eq!(sync_text(Some(&s(|_| {})), false), "");
        assert_eq!(sync_text(Some(&s(|s| s.upstream.clear())), false), "no upstream");
        assert_eq!(sync_text(Some(&s(|s| s.gone = true)), false), "upstream gone");
        assert_eq!(sync_text(Some(&s(|s| s.ahead = 3)), true), "");
    }

    #[test]
    fn names_a_merge_or_rebase_half_done_and_says_how_to_end_it() {
        let app = Double::new(vec![(TRACK, ok("origin/main\0behind 4\n")), (PENDING, ok("MERGE_HEAD\n"))]);
        assert_eq!(
            load_sync(&app, "/p", "main", false),
            Sync { upstream: "origin/main".into(), ahead: 0, behind: 4, gone: false, pending: Pending::Merge }
        );
        assert_eq!(parse_pending("REBASE_HEAD\n"), Pending::Rebase);
        assert!(pending_text(Pending::Merge).unwrap().fix.contains("git merge --abort"));
        assert_eq!(pending_text(Pending::None), None);
    }

    #[test]
    fn asks_nothing_about_the_upstream_of_a_detached_head() {
        let app = Double::new(vec![(PENDING, ok(""))]);
        let s = load_sync(&app, "/p", "a1b2c3d", true);
        assert_eq!((s.upstream.as_str(), s.pending), ("", Pending::None));
        assert_eq!(app.calls().len(), 1);
    }

    #[test]
    fn marks_a_detached_head_on_the_changes() {
        let app = Double::new(vec![
            ("exec git --no-optional-locks status --porcelain=v1 -z", ok("")),
            ("exec git --no-optional-locks diff --numstat -z", ok("")),
            ("exec git --no-optional-locks diff --cached --numstat -z", ok("")),
            ("exec git --no-optional-locks symbolic-ref --short -q HEAD", exit("", 1, "")),
            ("exec git --no-optional-locks rev-parse --short HEAD", ok("a1b2c3d\n")),
        ]);
        let c = load_changes(&app, "/p").unwrap();
        assert_eq!((c.branch.as_str(), c.detached), ("a1b2c3d", true));
    }

    // ── actions ──

    fn at(answers: Vec<(&'static str, crate::controller::double::Answer)>) -> Double {
        let app = Double::new(answers);
        app.set(ROOT, ok("/r\n"));
        app
    }

    #[test]
    fn stages_and_unstages_everything() {
        let app = at(vec![("exec git add --all", ok("")), ("exec git reset -q -- .", ok(""))]);
        assert_eq!(stage_all(&app, "/r"), Ok(()));
        assert_eq!(unstage_all(&app, "/r"), Ok(()));
        assert!(app.ran().contains(&"add --all".to_owned()));
        assert!(app.ran().contains(&"reset -q -- .".to_owned()));
    }

    #[test]
    fn discards_a_file_from_the_index_deletes_an_untracked_one_refuses_a_conflict() {
        let app = at(vec![
            ("exec git restore --worktree -- a.ts", ok("")),
            ("exec git clean -f -q -- n.ts", ok("")),
            ("exec git clean -f -q -d -- d/", ok("")),
        ]);
        assert_eq!(discard(&app, "/r", &fc("a.ts", Kind::Modified)), Ok(()));
        assert_eq!(discard(&app, "/r", &fc("n.ts", Kind::Untracked)), Ok(()));
        assert_eq!(discard(&app, "/r", &fc("d/", Kind::Untracked)), Ok(()));
        assert_eq!(discard(&app, "/r", &fc("u.ts", BOTH)).unwrap_err().why, "u.ts has a conflict.");
        assert!(!app.ran().iter().any(|a| a.starts_with("reset --hard")));
    }

    #[test]
    fn discards_everything_with_reset_hard_then_clean() {
        let app = at(vec![("exec git reset --hard -q", ok("")), ("exec git clean -f -d -q", ok(""))]);
        assert_eq!(discard_all(&app, "/r"), Ok(()));
        let ran = app.ran();
        assert_eq!(ran[ran.len() - 2..], ["reset --hard -q", "clean -f -d -q"]);
    }

    #[test]
    fn refuses_an_empty_message_or_nothing_staged_with_what_to_do_an_amend_may_keep_the_message() {
        assert_eq!(commit_problem("  ", 2, false, Pending::None).unwrap().why, "The commit has no message.");
        assert!(commit_problem("fix", 0, false, Pending::None).unwrap().fix.contains("Stage the files"));
        assert_eq!(commit_problem("", 0, true, Pending::None), None);
        assert!(commit_problem("", 0, true, Pending::Rebase).unwrap().why.contains("rebase is in progress"));
        assert_eq!(commit_problem("merge it", 0, false, Pending::Merge), None);
    }

    #[test]
    fn commits_with_m_amends_with_amend_keeps_the_last_message_with_no_edit() {
        let app = at(vec![
            ("exec git commit -q -m fix: retry", ok("")),
            ("exec git commit -q --amend --no-edit", ok("")),
        ]);
        assert_eq!(commit(&app, "/r", " fix: retry ", false), Ok(()));
        assert_eq!(commit(&app, "/r", "", true), Ok(()));
    }

    #[test]
    fn says_who_git_wants_to_be_with_the_fix() {
        let app = at(vec![(
            "exec git commit -q -m x",
            exit("", 128, "Author identity unknown\n\n*** Please tell me who you are."),
        )]);
        assert!(commit(&app, "/r", "x", false).unwrap_err().fix.contains("git config --global user.name"));
    }

    #[test]
    fn pushes_plainly_never_forced_sets_the_upstream_on_origin_when_asked() {
        let app = at(vec![
            ("exec git push", ok("")),
            ("exec git --no-optional-locks remote", ok("upstream\norigin\n")),
            ("exec git push --set-upstream origin feat/x", ok("")),
        ]);
        assert_eq!(push(&app, "/r", "feat/x", false, false), Ok(()));
        assert_eq!(push(&app, "/r", "feat/x", true, false), Ok(()));
        assert!(!app.ran().iter().any(|a| a.contains("force") || a.split(' ').any(|w| w == "-f")));
    }

    #[test]
    fn push_refuses_a_detached_head_and_a_repo_with_no_remote_says_what_to_do_with_no_upstream_or_offline() {
        let app = at(vec![
            ("exec git --no-optional-locks remote", ok("")),
            ("exec git push", exit("", 128, "fatal: The current branch x has no upstream branch.")),
        ]);
        assert_eq!(push(&app, "/r", "a1b2c3d", false, true).unwrap_err().why, "HEAD is not on a branch.");
        assert_eq!(push(&app, "/r", "x", true, false).unwrap_err().why, "This repository has no remote.");
        let p = push(&app, "/r", "x", false, false).unwrap_err();
        assert_eq!(p.why, "fatal: The current branch x has no upstream branch.");
        assert!(p.fix.contains("Set upstream"));
        app.set(
            "exec git push",
            exit("", 128, "fatal: unable to access 'https://h/x.git/': Could not resolve host: h"),
        );
        assert!(push(&app, "/r", "x", false, false).unwrap_err().fix.contains("offline"));
        app.set("exec git push", exit("", 1, " ! [rejected]        x -> x (fetch first)"));
        assert!(push(&app, "/r", "x", false, false).unwrap_err().fix.contains("pull first"));
    }

    #[test]
    fn pulls_fast_forward_only_and_fetches() {
        let app = at(vec![
            ("exec git pull --ff-only", exit("", 128, "fatal: Not possible to fast-forward, aborting.")),
            ("exec git fetch", ok("")),
        ]);
        assert!(pull(&app, "/r").unwrap_err().fix.contains("merge or rebase"));
        assert_eq!(fetch(&app, "/r"), Ok(()));
    }

    // ── branches ──

    fn branch(name: &str, current: bool) -> Branch {
        Branch { name: name.into(), current, ..Branch::default() }
    }

    #[test]
    fn lists_local_branches_the_current_one_marked_then_remote_ones_no_local_has() {
        let out = "refs/heads/main\0*\nrefs/heads/feat/x\0 \nrefs/remotes/origin/HEAD\0 \nrefs/remotes/origin/main\0 \nrefs/remotes/origin/fix/y\0 \n";
        assert_eq!(
            parse_branches(out),
            [
                Branch { on_remote: Some("origin".into()), ..branch("main", true) },
                branch("feat/x", false),
                Branch { remote: Some("origin".into()), ..branch("fix/y", false) },
            ]
        );
    }

    #[test]
    fn refuses_an_empty_invalid_or_taken_name_before_git_runs() {
        let have = [branch("main", true)];
        assert_eq!(branch_problem(" ", &have).unwrap().why, "The branch has no name.");
        assert!(branch_problem("a b", &have).unwrap().why.contains("not a valid branch name"));
        assert!(branch_problem("-x", &have).unwrap().why.contains("not a valid"));
        assert!(branch_problem("main", &have).unwrap().why.contains("exists already"));
        assert_eq!(branch_problem("feat/ok", &have), None);
    }

    #[test]
    fn switches_and_creates_a_switch_that_would_lose_changes_says_what_to_do() {
        let app = at(vec![
            ("exec git switch -c feat/new", ok("")),
            (
                "exec git switch main",
                exit("", 1, "error: Your local changes to the following files would be overwritten by checkout:\n\ta.ts"),
            ),
        ]);
        assert_eq!(create_branch(&app, "/r", " feat/new "), Ok(()));
        assert!(switch_to(&app, "/r", "main").unwrap_err().fix.contains("Commit or stash"));
    }

    // ── stash ──

    #[test]
    fn lists_saves_with_untracked_files_applies_and_drops() {
        let app = at(vec![
            (
                "exec git --no-optional-locks stash list --format=%gd%x00%s",
                ok("stash@{0}\0On main: wip\nstash@{1}\0WIP on main: abc x\n"),
            ),
            ("exec git stash push --include-untracked -m wip", ok("Saved working directory")),
            ("exec git stash apply stash@{1}", ok("")),
            ("exec git stash drop stash@{0}", ok("")),
        ]);
        let st = |r: &str, t: &str| Stash { reference: r.into(), text: t.into() };
        assert_eq!(
            load_stashes(&app, "/r"),
            Ok(vec![st("stash@{0}", "On main: wip"), st("stash@{1}", "WIP on main: abc x")])
        );
        assert_eq!(stash_save(&app, "/r", " wip "), Ok(()));
        assert_eq!(stash_apply(&app, "/r", "stash@{1}"), Ok(()));
        assert_eq!(stash_drop(&app, "/r", "stash@{0}"), Ok(()));
    }

    #[test]
    fn says_when_there_is_nothing_to_stash_git_exits_0() {
        let app = at(vec![("exec git stash push --include-untracked", ok("No local changes to save\n"))]);
        assert_eq!(stash_save(&app, "/r", "").unwrap_err().why, "There are no changes to stash.");
    }

    #[test]
    fn reads_no_stashes_from_an_empty_list() {
        assert_eq!(parse_stashes(""), []);
    }

    // ── hunks ──

    const DIFF: &str = "diff --git a/a.ts b/a.ts\nindex 1..2 100644\n--- a/a.ts\n+++ b/a.ts\n@@ -1,2 +1,2 @@\n-one\r\n+uno\r\n two\r\n@@ -10 +10,3 @@ fn\n ten\n+eleven\n+twelve\n";

    #[test]
    fn splits_a_diff_into_its_head_and_hunks_keeping_cr() {
        let p = parse_diff(DIFF);
        assert_eq!(p.head.len(), 4);
        assert_eq!(
            p.hunks.iter().map(|h| h[0].as_str()).collect::<Vec<_>>(),
            ["@@ -1,2 +1,2 @@", "@@ -10 +10,3 @@ fn"]
        );
        assert_eq!(p.hunks[0][1], "-one\r");
        assert!(!p.binary);
        assert_eq!(
            hunk_patch(&p, 1),
            "diff --git a/a.ts b/a.ts\nindex 1..2 100644\n--- a/a.ts\n+++ b/a.ts\n@@ -10 +10,3 @@ fn\n ten\n+eleven\n+twelve\n"
        );
    }

    #[test]
    fn places_a_hunk_by_its_lines_in_the_new_file_marks_a_binary_diff() {
        assert_eq!(hunk_place("@@ -10 +10,3 @@ fn"), "lines 10–12");
        assert_eq!(hunk_place("@@ -1 +1 @@"), "line 1");
        assert!(parse_diff("diff --git a/x b/x\nBinary files a/x and b/x differ\n").binary);
        assert_eq!(parse_diff(""), Patch::default());
    }

    #[test]
    fn stages_a_hunk_the_patch_in_the_git_folder_then_git_apply_cached_unstage_r_discard_on_the_file() {
        let app = at(vec![
            ("exec git --no-optional-locks rev-parse --absolute-git-dir", ok("/r/.git\n")),
            ("exec git apply --cached --whitespace=nowarn /r/.git/orrery-hunk.patch", ok("")),
            ("exec git apply --cached -R --whitespace=nowarn /r/.git/orrery-hunk.patch", ok("")),
            (
                "exec git apply -R --whitespace=nowarn /r/.git/orrery-hunk.patch",
                exit("", 1, "error: patch failed: a.ts:10\nerror: a.ts: patch does not apply"),
            ),
        ]);
        let p = parse_diff(DIFF);
        assert_eq!(apply_hunk(&app, "/r", &p, 0, HunkAction::Stage), Ok(()));
        assert_eq!(app.writes()[0], ("/r/.git/orrery-hunk.patch".to_owned(), hunk_patch(&p, 0)));
        assert_eq!(apply_hunk(&app, "/r", &p, 0, HunkAction::Unstage), Ok(()));
        assert!(apply_hunk(&app, "/r", &p, 1, HunkAction::Discard).unwrap_err().fix.contains("press r"));
    }

    #[test]
    fn a_hunk_whose_patch_cannot_be_written_says_why() {
        let app = Double::new(vec![
            (ROOT, ok("/w\n")),
            ("exec git --no-optional-locks rev-parse --absolute-git-dir", ok("/elsewhere/.git/worktrees/w\n")),
            ("write /elsewhere/.git/worktrees/w/orrery-hunk.patch", refuse("`changes` may not write there", "allow it")),
        ]);
        assert_eq!(
            apply_hunk(&app, "/w", &parse_diff(DIFF), 0, HunkAction::Stage),
            Err(Problem::new("`changes` may not write there", "allow it"))
        );
    }

    #[test]
    fn loads_a_files_hunks_an_untracked_file_has_none_it_is_staged_whole() {
        let app = at(vec![(
            "exec git --no-optional-locks diff --cached --no-color --no-ext-diff -M -- old.ts a.ts",
            ok(DIFF),
        )]);
        let renamed = FileChange { entry: e("a.ts", Some("old.ts"), Kind::Renamed), counts: None };
        assert_eq!(load_patch(&app, "/r", &renamed, true).unwrap().hunks.len(), 2);
        assert_eq!(load_patch(&app, "/r", &fc("n.ts", Kind::Untracked), false), Ok(Patch::default()));
    }

    #[test]
    fn does_not_draw_a_change_over_1_mb_and_says_so() {
        let app = Double::new(vec![
            (ROOT, ok("/h\n")),
            ("exec git --no-optional-locks cat-file -s :big.json", ok("10\n")),
            (
                "list /h/data",
                crate::controller::double::Answer::Dir(vec![DirEntry {
                    name: "big.json".into(),
                    kind: "file".into(),
                    size: Some(2 * 1024 * 1024),
                }]),
            ),
        ]);
        assert!(change_size(&app, "/h", &fc("data/big.json", Kind::Modified), false) > HUGE);
        app.set("exec git --no-optional-locks cat-file -s :data/big.json", ok("10\n"));
        assert_eq!(
            load_sides(&app, "/h", &fc("data/big.json", Kind::Modified), false).unwrap_err().why,
            "This file is over 1 MB: its change is not drawn."
        );
    }

    // ── the desktop dialog's list (no TS test: the small helpers it draws with) ──

    #[test]
    fn the_dialogs_list_helpers() {
        assert_eq!(list_of(&json!({ "list": "flat" })), ListForm::Flat);
        assert_eq!(list_of(&json!({})), ListForm::Tree);
        let files = [
            counted("src/a.ts", Kind::Modified, Some(3), Some(1)),
            FileChange { entry: e("b.ts", Some("old/b.ts"), Kind::Renamed), counts: None },
            fc("new/", Kind::Untracked),
        ];
        let flat: Vec<(String, Option<String>)> = desk_rows(&files, ListForm::Flat, &set(&[]))
            .iter()
            .map(|(r, h)| (name(r).to_owned(), h.clone()))
            .collect();
        assert_eq!(
            flat,
            [
                ("a.ts".to_owned(), Some("src".to_owned())),
                ("b.ts".to_owned(), Some("from old/b.ts".to_owned())),
                ("new/".to_owned(), None)
            ]
        );
        assert_eq!(under(&files, "src/").len(), 1);
        assert_eq!(sums(&files), (3, 1));
        let staged = set(&["src/a.ts"]);
        assert_eq!(file_box(false, &files[0], &staged), CheckState::Some);
        assert_eq!(box_of(&[CheckState::On, CheckState::On]), CheckState::On);
        assert_eq!(box_of(&[CheckState::On, CheckState::Off]), CheckState::Some);
        assert_eq!(box_of(&[]), CheckState::Off);
        assert!(too_large(&counted("x", Kind::Modified, Some(2000), Some(1))));
        assert_eq!(grouped(8197), "8,197");
        assert_eq!(grouped(1234567), "1,234,567");
        assert_eq!(grouped(12), "12");
        assert_eq!(Kind::Conflict(ConflictKind::BothDeleted).git_state(), "conflicted");
    }

    #[test]
    fn merged_changes_is_one_entry_per_file_with_the_strongest_kind_and_summed_counts() {
        let staged = [
            counted("a.ts", Kind::Renamed, Some(1), Some(0)),
            counted("both.ts", Kind::Modified, Some(2), Some(1)),
            counted("z.ts", Kind::Added, Some(3), Some(0)),
            counted("bin.dat", Kind::Modified, None, None),
        ];
        let unstaged = [
            counted("a.ts", Kind::Modified, Some(4), Some(2)),
            counted("both.ts", Kind::Modified, Some(1), Some(1)),
            fc("z.ts", Kind::Deleted),
            counted("bin.dat", Kind::Modified, Some(1), Some(1)),
            fc("c.ts", BOTH),
        ];
        let m = merged_changes(&staged, &unstaged);
        let paths: Vec<_> = m.iter().map(|c| c.entry.path.as_str()).collect();
        assert_eq!(paths, ["a.ts", "bin.dat", "both.ts", "c.ts", "z.ts"]);
        assert_eq!(m[0].entry.kind, Kind::Modified, "modified beats renamed");
        assert_eq!(m[0].counts, Some(Counts { added: Some(5), deleted: Some(2) }));
        assert_eq!(m[1].counts, Some(Counts { added: None, deleted: None }), "a binary side stays binary");
        assert_eq!(m[2].counts, Some(Counts { added: Some(3), deleted: Some(2) }));
        assert_eq!(m[3].entry.kind, BOTH);
        assert_eq!(m[4].entry.kind, Kind::Deleted, "deleted beats added");
        assert_eq!(m[4].counts, Some(Counts { added: Some(3), deleted: Some(0) }), "one side uncounted keeps the other");
        let c = merged_changes(&[fc("x", Kind::Added)], &[fc("x", BOTH)]);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].entry.kind, BOTH, "conflict beats all");
    }
}
