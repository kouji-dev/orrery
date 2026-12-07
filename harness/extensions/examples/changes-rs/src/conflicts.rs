//! Conflicts in the Changes dialog: which operation stopped (merge, rebase, cherry-pick), read from the git folder;
//! a conflicted file's markers as hunks and Ours / Theirs / Both written into it; the git that ends the operation;
//! merging or rebasing onto the default branch; and the prompt that asks the session's agent to resolve them. The
//! port of `../changes/views/conflicts.ts`.

use crate::changes::{
    ConflictKind, Done, FileChange, Pending, Problem, QUIET, absolute, act, binary, failure, repo_root, stdout_of,
};
use crate::controller::Host;
use orrery_view::Outcome;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpKind {
    Merge,
    Rebase,
    CherryPick,
}

impl OpKind {
    /// `merge`, `rebase`, `cherry-pick`: git's own command.
    pub fn as_str(self) -> &'static str {
        match self {
            OpKind::Merge => "merge",
            OpKind::Rebase => "rebase",
            OpKind::CherryPick => "cherry-pick",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Operation {
    pub kind: OpKind,
    /// The branch being changed (a rebase's from `head-name`, not the detached HEAD it runs on).
    pub into: String,
    /// What comes in: the merged branch, the picked commit; empty for a rebase.
    pub from: String,
    /// A rebase's step and its count, when the git folder could be read (both or neither).
    pub step: Option<u64>,
    pub total: Option<u64>,
}

/// What the person reads above the conflicted files: `Merging main into feat/x`, `Rebasing feat/x · 2 of 5`.
pub fn operation_text(op: &Operation) -> String {
    match op.kind {
        OpKind::Merge => format!("Merging {} into {}", op.from, op.into),
        OpKind::Rebase => match (op.step, op.total) {
            (Some(s), Some(t)) => format!("Rebasing {} · {s} of {t}", op.into),
            _ => format!("Rebasing {}", op.into),
        },
        OpKind::CherryPick => format!("Cherry-picking {} onto {}", op.from, op.into),
    }
}

/// The text up to the next `'`, when it is not empty.
fn quoted(s: &str) -> Option<&str> {
    let s = s.strip_prefix('\'')?;
    let end = s.find('\'')?;
    Some(&s[..end]).filter(|x| !x.is_empty())
}

/// The merged branch from `MERGE_MSG`'s first line (`Merge branch 'main' into x`), else MERGE_HEAD's short sha.
pub fn merge_from(msg: &str, head: &str) -> String {
    let branch = msg.strip_prefix("Merge ").and_then(|m| {
        let m = m.strip_prefix("remote-tracking ").unwrap_or(m);
        let m = m.strip_prefix("branches ").or_else(|| m.strip_prefix("branch "))?;
        quoted(m)
    });
    let commit = || msg.strip_prefix("Merge commit ").and_then(quoted);
    match branch.or_else(commit) {
        Some(b) => b.to_owned(),
        None => head.trim().chars().take(7).collect(),
    }
}

/// The operation stopped half way, from the git folder's own files: `rebase-merge/` or `rebase-apply/` (head-name,
/// msgnum/end or next/last), `MERGE_HEAD` (+ `MERGE_MSG`), `CHERRY_PICK_HEAD`. `None` when none. A git folder
/// outside the workspace (a worktree's) may be refused: the caller falls back to what `rev-parse` told it.
pub fn load_operation(h: &impl Host, cwd: &str, branch: &str) -> Option<Operation> {
    let root = repo_root(h, cwd);
    let dir = stdout_of(h.exec("git", &[QUIET, "rev-parse", "--absolute-git-dir"], &root))
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{root}/.git"));
    let read = |name: &str| {
        h.read_text_file(&format!("{dir}/{name}"))
            .ok()
            .map(|t| t.trim().to_owned())
            .unwrap_or_default()
    };
    let number = |s: String| s.parse::<u64>().ok().filter(|n| *n > 0);
    for (folder, at, of) in [("rebase-merge", "msgnum", "end"), ("rebase-apply", "next", "last")] {
        let head = read(&format!("{folder}/head-name"));
        if head.is_empty() {
            continue;
        }
        let step = number(read(&format!("{folder}/{at}")));
        let total = number(read(&format!("{folder}/{of}")));
        let both = step.is_some() && total.is_some();
        return Some(Operation {
            kind: OpKind::Rebase,
            into: head.strip_prefix("refs/heads/").unwrap_or(&head).to_owned(),
            from: String::new(),
            step: step.filter(|_| both),
            total: total.filter(|_| both),
        });
    }
    let merge = read("MERGE_HEAD");
    if !merge.is_empty() {
        return Some(Operation {
            kind: OpKind::Merge,
            into: branch.into(),
            from: merge_from(&read("MERGE_MSG"), &merge),
            step: None,
            total: None,
        });
    }
    let pick = read("CHERRY_PICK_HEAD");
    if !pick.is_empty() {
        return Some(Operation {
            kind: OpKind::CherryPick,
            into: branch.into(),
            from: pick.chars().take(7).collect(),
            step: None,
            total: None,
        });
    }
    None
}

// ── The markers ──────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hunk {
    /// The lines between the markers, each with its own line end (`\r\n` kept).
    pub ours: String,
    /// diff3's common base (`|||||||`), when the file has it.
    pub base: Option<String>,
    pub theirs: String,
    pub ours_label: String,
    pub theirs_label: String,
    /// The `<<<<<<<` line, counted from 1.
    pub line: usize,
    /// The hunk as it stands in the file, markers and all.
    pub raw: String,
}

/// Plain text, or the hunk at this index of [`Parsed::hunks`].
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Text(String),
    Hunk(usize),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed {
    pub pieces: Vec<Piece>,
    pub hunks: Vec<Hunk>,
}

/// The line without its line end (`\r\n` or `\n`).
fn strip(l: &str) -> &str {
    l.strip_suffix("\r\n")
        .or_else(|| l.strip_suffix('\n'))
        .unwrap_or(l)
}

/// The label after a 7-character marker (`<<<<<<< HEAD` → `HEAD`), or `None` when the line is not one.
fn marker(l: &str, c: char) -> Option<&str> {
    let s = strip(l);
    let run: String = std::iter::repeat_n(c, 7).collect();
    let rest = s.strip_prefix(run.as_str())?;
    if rest.is_empty() {
        return Some("");
    }
    rest.strip_prefix(' ')
}

const BY_HAND: &str = "Open it in a tab and resolve it by hand, or take ours or theirs for the whole file.";

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Ours,
    Base,
    Theirs,
}

/// A file's text as plain pieces and conflict hunks; markers nested or out of order are refused, never guessed.
pub fn parse_conflicts(text: &str) -> Result<Parsed, Problem> {
    let mut p = Parsed::default();
    let mut h: Option<Hunk> = None;
    let mut part = Part::Ours;
    let odd = |n: usize| {
        Problem::new(
            format!("The conflict markers at line {n} are nested or out of order: this view cannot split them."),
            BY_HAND,
        )
    };
    for (i, l) in text.split_inclusive('\n').enumerate() {
        let start = marker(l, '<');
        let Some(hunk) = h.as_mut() else {
            if let Some(label) = start {
                h = Some(Hunk {
                    ours_label: label.into(),
                    line: i + 1,
                    raw: l.into(),
                    ..Hunk::default()
                });
                part = Part::Ours;
            } else if let Some(Piece::Text(t)) = p.pieces.last_mut() {
                t.push_str(l);
            } else {
                p.pieces.push(Piece::Text(l.into()));
            }
            continue;
        };
        hunk.raw.push_str(l);
        if start.is_some() {
            return Err(odd(i + 1));
        }
        let end = marker(l, '>');
        if part == Part::Theirs {
            if let Some(label) = end {
                hunk.theirs_label = label.into();
                p.pieces.push(Piece::Hunk(p.hunks.len()));
                p.hunks.push(h.take().expect("in a hunk"));
            } else if marker(l, '|').is_some() {
                return Err(odd(i + 1));
            } else {
                hunk.theirs.push_str(l);
            }
            continue;
        }
        if end.is_some() {
            return Err(odd(i + 1));
        }
        if strip(l) == "=======" {
            part = Part::Theirs;
        } else if part == Part::Ours && marker(l, '|').is_some() {
            part = Part::Base;
            hunk.base = Some(String::new());
        } else if part == Part::Base {
            hunk.base.get_or_insert_with(String::new).push_str(l);
        } else {
            hunk.ours.push_str(l);
        }
    }
    if let Some(h) = h {
        return Err(Problem::new(
            format!("The conflict at line {} has no end marker (>>>>>>>).", h.line),
            BY_HAND,
        ));
    }
    Ok(p)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Take {
    Ours,
    Theirs,
    Both,
}

/// The file's text with hunk `i` replaced by the side taken (both: ours, then theirs); the other hunks as they are.
pub fn take_hunk(p: &Parsed, i: usize, how: Take) -> String {
    p.pieces
        .iter()
        .map(|x| match x {
            Piece::Text(t) => t.clone(),
            Piece::Hunk(k) if *k != i => p.hunks[*k].raw.clone(),
            Piece::Hunk(k) => {
                let h = &p.hunks[*k];
                match how {
                    Take::Ours => h.ours.clone(),
                    Take::Theirs => h.theirs.clone(),
                    Take::Both => format!("{}{}", h.ours, h.theirs),
                }
            }
        })
        .collect()
}

/// How many conflicts a text still holds: its `<<<<<<<` lines.
pub fn markers_left(text: &str) -> usize {
    text.split('\n')
        .filter(|l| marker(l.strip_suffix('\r').unwrap_or(l), '<').is_some())
        .count()
}

/// The side has no file: taking it deletes the file.
fn ours_gone(k: ConflictKind) -> bool {
    matches!(k, ConflictKind::DeletedByUs | ConflictKind::AddedByThem | ConflictKind::BothDeleted)
}
fn theirs_gone(k: ConflictKind) -> bool {
    matches!(k, ConflictKind::DeletedByThem | ConflictKind::AddedByUs | ConflictKind::BothDeleted)
}

/// A kind with markers to pick between: the others are a whole file against none.
pub fn has_hunks(k: Option<ConflictKind>) -> bool {
    matches!(k, None | Some(ConflictKind::BothModified | ConflictKind::AddedByBoth))
}

/// A conflicted file's text, and whether it is binary.
#[derive(Clone, Debug, PartialEq)]
pub struct ConflictText {
    pub text: String,
    pub binary: bool,
}

/// Read a conflicted file at the repository's root.
pub fn read_conflict(h: &impl Host, cwd: &str, path: &str) -> Result<ConflictText, Problem> {
    match h.read_text_file(&absolute(&repo_root(h, cwd), path)) {
        Outcome::Ok(text) => Ok(ConflictText {
            binary: binary(&text),
            text,
        }),
        Outcome::Refused { why, fix } => Err(Problem { why, fix }),
        Outcome::Error(e) => Err(Problem::new(e, "Check that the machine is connected, then press r.")),
    }
}

/// Write the file's new text (a hunk taken); it stays unmerged until Mark resolved.
pub fn write_conflict(h: &impl Host, cwd: &str, path: &str, text: &str) -> Done {
    match h.write_text_file(&absolute(&repo_root(h, cwd), path), text) {
        Outcome::Ok(()) => Ok(()),
        Outcome::Refused { why, fix } => Err(Problem { why, fix }),
        Outcome::Error(e) => Err(Problem::new(e, "Check that the machine is connected, then try again.")),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Ours,
    Theirs,
}

/// The whole file from one side (`git checkout --ours/--theirs`); a side that deleted it removes it (`git rm`).
pub fn take_side(h: &impl Host, cwd: &str, c: &FileChange, side: Side) -> Done {
    let path = c.entry.path.as_str();
    let gone = c.entry.kind.conflict().is_some_and(|k| match side {
        Side::Ours => ours_gone(k),
        Side::Theirs => theirs_gone(k),
    });
    if gone {
        return act(h, cwd, &["rm", "-q", "--", path]);
    }
    let flag = if side == Side::Ours { "--ours" } else { "--theirs" };
    act(h, cwd, &["checkout", flag, "--", path])
}

/// `git add` once no marker is left (a binary or a deleted file is not read); `-A` so a deletion is staged too.
pub fn mark_resolved(h: &impl Host, cwd: &str, c: &FileChange) -> Done {
    let path = c.entry.path.as_str();
    if has_hunks(c.entry.kind.conflict())
        && let Ok(r) = read_conflict(h, cwd, path)
        && !r.binary
    {
        let n = markers_left(&r.text);
        if n > 0 {
            return Err(Problem::new(
                format!("{path} still has {n} conflict{}.", if n == 1 { "" } else { "s" }),
                "Pick Ours, Theirs or Both on each, or edit the file in a tab, then mark it resolved.",
            ));
        }
    }
    act(h, cwd, &["add", "-A", "--", path])
}

/// Why Continue cannot run yet; `None` when it can.
pub fn continue_problem(unmerged: usize) -> Option<Problem> {
    (unmerged > 0).then(|| {
        Problem::new(
            format!("{unmerged} file{} still in conflict.", if unmerged == 1 { " is" } else { "s are" }),
            "Resolve each and mark it resolved, then continue.",
        )
    })
}

/// A run that stopped on new conflicts is not a failure (`Ok(true)`, conflicted): they show in Conflicts.
pub type Landed = Result<bool, Problem>;

fn landing(h: &impl Host, cwd: &str, args: &[&str]) -> Landed {
    let r = h.exec("git", args, &repo_root(h, cwd));
    if let Outcome::Ok(x) = &r {
        if x.code == 0 {
            return Ok(false);
        }
        let out = format!("{}{}", x.stdout, x.stderr).to_lowercase();
        if ["conflict", "could not apply", "resolve all conflicts"].iter().any(|w| out.contains(w)) {
            return Ok(true);
        }
    }
    Err(failure(&r).expect("not exit 0"))
}

/// End the operation: a merge commits (with the message typed, or git's own `MERGE_MSG` when empty); a rebase or a
/// cherry-pick goes on, and may stop again on the next commit's conflicts. git's editor is never opened.
pub fn continue_op(h: &impl Host, cwd: &str, kind: OpKind, message: &str) -> Landed {
    let message = message.trim();
    if kind == OpKind::Merge && !message.is_empty() {
        return landing(h, cwd, &["commit", "-q", "-m", message]);
    }
    landing(h, cwd, &["-c", "core.editor=true", kind.as_str(), "--continue"])
}

/// Put everything back as it was before the operation. Asked first.
pub fn abort_op(h: &impl Host, cwd: &str, kind: OpKind) -> Done {
    act(h, cwd, &[kind.as_str(), "--abort"])
}

// ── Update from the default branch ───────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Base {
    /// `main`
    pub name: String,
    /// What is merged or rebased onto: `origin/main`, or `main` with no remote (the TS `ref`).
    pub reference: String,
    /// `origin`, or empty for a local branch.
    pub remote: String,
}

/// The default branch: origin's HEAD, else the first of origin/main, origin/master, main, master that exists.
pub fn default_base(h: &impl Host, cwd: &str) -> Option<Base> {
    let root = repo_root(h, cwd);
    let mut r = stdout_of(h.exec("git", &[QUIET, "symbolic-ref", "--short", "refs/remotes/origin/HEAD"], &root))
        .map(|s| s.trim().to_owned())
        .unwrap_or_default();
    if r.is_empty() {
        let args = [
            QUIET,
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/remotes/origin/main",
            "refs/remotes/origin/master",
            "refs/heads/main",
            "refs/heads/master",
        ];
        r = stdout_of(h.exec("git", &args, &root))
            .and_then(|o| o.split('\n').map(str::trim).find(|s| !s.is_empty()).map(str::to_owned))
            .unwrap_or_default();
    }
    if r.is_empty() {
        return None;
    }
    let (name, remote) = match r.strip_prefix("origin/") {
        Some(n) => (n.to_owned(), "origin".to_owned()),
        None => (r.clone(), String::new()),
    };
    Some(Base {
        name,
        reference: r,
        remote,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateHow {
    Merge,
    Rebase,
}

/// Where the branch is, for [`update_problem`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct At {
    pub branch: String,
    pub detached: bool,
    pub dirty: bool,
    pub pending: Pending,
}

/// Why the branch cannot be updated from `base` now; `None` when it can.
pub fn update_problem(how: UpdateHow, base: &Base, at: &At) -> Option<Problem> {
    if at.pending.is_some() {
        return Some(Problem::new(
            format!("A {} is in progress.", at.pending.as_str()),
            "Continue or abort it under Conflicts first.",
        ));
    }
    if at.detached {
        return Some(Problem::new(
            "HEAD is not on a branch.",
            "Create or switch to a branch from the branch chip, then try again.",
        ));
    }
    if at.branch == base.name {
        return Some(Problem::new(
            format!("This is {} itself.", base.name),
            format!("Switch to the branch to update, or pull to bring {} up to date.", base.name),
        ));
    }
    // As the old ADE: a merge runs on a dirty tree (git refuses only what it would overwrite); a rebase needs it clean.
    if how == UpdateHow::Rebase && at.dirty {
        return Some(Problem::new(
            "A rebase needs a clean working tree.",
            "Commit or stash your changes (⋯ · Stashes), then rebase.",
        ));
    }
    None
}

/// Fetch the default branch, then merge it in or rebase onto it, with diff3 markers so a conflict shows its base;
/// never autostashed. Stopping on conflicts answers `Ok(true)`: they show under Conflicts.
pub fn update_from(h: &impl Host, cwd: &str, how: UpdateHow, base: &Base) -> Landed {
    if !base.remote.is_empty() {
        act(h, cwd, &["fetch", "-q", &base.remote, &base.name])?;
    }
    let mut args = vec!["-c", "merge.conflictStyle=diff3"];
    match how {
        UpdateHow::Merge => args.extend(["merge", "--no-edit", "--no-autostash", base.reference.as_str()]),
        UpdateHow::Rebase => args.extend(["rebase", "--no-autostash", base.reference.as_str()]),
    }
    landing(h, cwd, &args)
}

// ── Ask the agent ────────────────────────────────────────────────────────────────────────────────────────────────

/// What the session's agent is asked: the operation, the files, and how to end it; never to abort or push.
pub fn resolve_prompt(op: Option<&Operation>, files: &[&str]) -> String {
    let what = match op {
        None => "A merge".to_owned(),
        Some(o) => match o.kind {
            OpKind::Merge => format!("Merging {} into {}", o.from, o.into),
            OpKind::Rebase => format!("Rebasing {}", o.into),
            OpKind::CherryPick => format!("Cherry-picking {} onto {}", o.from, o.into),
        },
    };
    let next = match op.map(|o| o.kind) {
        Some(OpKind::Rebase) => "git rebase --continue (again each time it stops, until the rebase ends)".to_owned(),
        k => format!("git {} --continue", k.unwrap_or(OpKind::Merge).as_str()),
    };
    let n = files.len();
    format!(
        "{what} stopped on conflicts in {n} file{}: {}. Resolve each conflict so both sides' changes are kept where they can be, remove every conflict marker, stage each file with git add, then run {next}. Do not abort and do not push.",
        if n == 1 { "" } else { "s" },
        files.join(", ")
    )
}

/// Type the prompt into the agent's terminal (`agent.send`: the app asks the person first).
pub fn ask_agent(h: &impl Host, agent: &str, text: &str) -> Done {
    match h.run("agent.send", &[agent, text]) {
        Outcome::Ok(_) => Ok(()),
        Outcome::Refused { why, fix } => Err(Problem { why, fix }),
        Outcome::Error(e) => Err(Problem::new(
            format!("The prompt was not sent: {e}"),
            "Try again, or resolve the files here.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes::{
        Branch, Entry, Kind, delete_branch, parse_branches, parse_status, rename_branch, toggle_upstream,
        upstream_text,
    };
    use crate::controller::double::{Double, ok};
    use orrery_view::{DirEntry, ExecResult, Value};
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const TWO: &str = "a\n<<<<<<< HEAD\nours 1\n=======\ntheirs 1\n>>>>>>> main\nb\n<<<<<<< HEAD\nours 2\n=======\ntheirs 2\n>>>>>>> main\nc\n";

    fn conflict(path: &str, k: ConflictKind) -> FileChange {
        FileChange {
            entry: Entry {
                path: path.into(),
                from: None,
                kind: Kind::Conflict(k),
            },
            counts: None,
        }
    }

    // ── parseConflicts ──

    #[test]
    fn parse_conflicts_splits_text_and_hunks_with_each_side_and_its_label() {
        let p = parse_conflicts(TWO).unwrap();
        assert_eq!(p.hunks.len(), 2);
        let h = &p.hunks[0];
        assert_eq!(
            (h.ours.as_str(), h.theirs.as_str(), h.ours_label.as_str(), h.theirs_label.as_str(), h.line),
            ("ours 1\n", "theirs 1\n", "HEAD", "main", 2)
        );
        assert_eq!(h.base, None);
        let texts: Vec<&str> = p
            .pieces
            .iter()
            .filter_map(|x| match x {
                Piece::Text(t) => Some(t.as_str()),
                Piece::Hunk(_) => None,
            })
            .collect();
        assert_eq!(texts, ["a\n", "b\n", "c\n"]);
    }

    #[test]
    fn parse_conflicts_reads_diff3s_base() {
        let p = parse_conflicts("<<<<<<< HEAD\nx = 2\n||||||| merged common ancestors\nx = 1\n=======\nx = 3\n>>>>>>> feat\n")
            .unwrap();
        let h = &p.hunks[0];
        assert_eq!((h.ours.as_str(), h.base.as_deref(), h.theirs.as_str()), ("x = 2\n", Some("x = 1\n"), "x = 3\n"));
    }

    #[test]
    fn parse_conflicts_refuses_nested_or_unended_markers_never_guesses() {
        let nested = parse_conflicts("<<<<<<< HEAD\na\n<<<<<<< inner\nb\n=======\nc\n>>>>>>> x\n=======\nd\n>>>>>>> main\n");
        assert!(nested.unwrap_err().why.contains("line 3 are nested"));
        assert!(parse_conflicts("<<<<<<< HEAD\na\n=======\nb\n").unwrap_err().why.contains("no end marker"));
        assert!(parse_conflicts("<<<<<<< HEAD\na\n>>>>>>> main\n").is_err());
    }

    #[test]
    fn parse_conflicts_leaves_a_lone_separator_or_a_longer_run_of_lt_as_text() {
        let p = parse_conflicts("Title\n=======\n<<<<<<<< not a marker\n").unwrap();
        assert_eq!(p.hunks.len(), 0);
        assert_eq!(markers_left("Title\n=======\n"), 0);
    }

    // ── takeHunk ──

    #[test]
    fn take_hunk_rewrites_only_the_hunk_asked_for_the_others_markers_kept() {
        let p = parse_conflicts(TWO).unwrap();
        assert_eq!(
            take_hunk(&p, 0, Take::Ours),
            "a\nours 1\nb\n<<<<<<< HEAD\nours 2\n=======\ntheirs 2\n>>>>>>> main\nc\n"
        );
        assert_eq!(
            take_hunk(&p, 1, Take::Theirs),
            "a\n<<<<<<< HEAD\nours 1\n=======\ntheirs 1\n>>>>>>> main\nb\ntheirs 2\nc\n"
        );
        assert!(take_hunk(&p, 0, Take::Both).starts_with("a\nours 1\ntheirs 1\nb\n"));
        assert_eq!(markers_left(&take_hunk(&p, 0, Take::Ours)), 1);
    }

    #[test]
    fn take_hunk_keeps_crlf_line_ends() {
        let crlf = TWO.replace('\n', "\r\n");
        let q = parse_conflicts(&crlf).unwrap();
        let out = take_hunk(&q, 0, Take::Both);
        assert!(out.starts_with("a\r\nours 1\r\ntheirs 1\r\nb\r\n"));
        assert!(!out.replace("\r\n", "").contains('\n'));
        assert_eq!(markers_left(&crlf), 2);
    }

    // ── words ──

    #[test]
    fn names_the_operation_the_merged_branch_and_the_conflict_kinds() {
        let op = |kind, into: &str, from: &str, step, total| Operation {
            kind,
            into: into.into(),
            from: from.into(),
            step,
            total,
        };
        assert_eq!(operation_text(&op(OpKind::Merge, "feat/x", "main", None, None)), "Merging main into feat/x");
        assert_eq!(
            operation_text(&op(OpKind::Rebase, "feat/x", "", Some(2), Some(5))),
            "Rebasing feat/x · 2 of 5"
        );
        assert_eq!(merge_from("Merge remote-tracking branch 'origin/main' into feat/x", "abc"), "origin/main");
        assert_eq!(merge_from("", "0123456789"), "0123456");
        let kinds: Vec<_> = parse_status("DU gone.ts\0AA both.ts\0").1.iter().map(|c| c.kind.conflict()).collect();
        assert_eq!(kinds, [Some(ConflictKind::DeletedByUs), Some(ConflictKind::AddedByBoth)]);
        assert_eq!(continue_problem(2).unwrap().why, "2 files are still in conflict.");
        assert_eq!(continue_problem(0), None);
    }

    #[test]
    fn asks_the_agent_with_the_files_and_the_way_out_never_to_abort_or_push() {
        let op = Operation {
            kind: OpKind::Rebase,
            into: "feat/x".into(),
            from: String::new(),
            step: None,
            total: None,
        };
        let t = resolve_prompt(Some(&op), &["a.ts", "b.ts"]);
        assert!(t.starts_with("Rebasing feat/x stopped on conflicts in 2 files: a.ts, b.ts."));
        assert!(t.contains("git rebase --continue"));
        assert!(t.contains("Do not abort and do not push."));
    }

    #[test]
    fn refuses_an_update_from_the_default_branch_with_what_to_do() {
        let base = Base {
            name: "main".into(),
            reference: "origin/main".into(),
            remote: "origin".into(),
        };
        let at = At {
            branch: "feat".into(),
            ..At::default()
        };
        assert_eq!(update_problem(UpdateHow::Merge, &base, &at), None);
        let dirty = At { dirty: true, ..at.clone() };
        assert_eq!(update_problem(UpdateHow::Merge, &base, &dirty), None);
        assert!(update_problem(UpdateHow::Rebase, &base, &dirty).unwrap().fix.contains("Commit or stash"));
        let on_main = At { branch: "main".into(), ..at.clone() };
        assert_eq!(update_problem(UpdateHow::Merge, &base, &on_main).unwrap().why, "This is main itself.");
        let detached = At { detached: true, ..at.clone() };
        assert!(update_problem(UpdateHow::Rebase, &base, &detached).unwrap().why.contains("not on a branch"));
        let pending = At { pending: Pending::Merge, ..at };
        assert!(update_problem(UpdateHow::Merge, &base, &pending).unwrap().why.contains("in progress"));
    }

    // ── branch actions ──

    fn at_root(answers: Vec<(&'static str, crate::controller::double::Answer)>) -> Double {
        let app = Double::new(answers);
        app.set("exec git --no-optional-locks rev-parse --show-toplevel", ok("/r\n"));
        app
    }

    fn branch(name: &str) -> Branch {
        Branch { name: name.into(), ..Branch::default() }
    }

    #[test]
    fn reads_each_local_branchs_upstream_and_its_namesake_on_the_remote() {
        let out = "refs/heads/main\0*\0origin/main\nrefs/heads/feat\0 \0\nrefs/remotes/origin/main\0 \0\nrefs/remotes/origin/feat\0 \0\n";
        assert_eq!(
            parse_branches(out),
            [
                Branch {
                    current: true,
                    upstream: Some("origin/main".into()),
                    on_remote: Some("origin".into()),
                    ..branch("main")
                },
                Branch { on_remote: Some("origin".into()), ..branch("feat") },
            ]
        );
    }

    #[test]
    fn toggles_the_upstream_unset_track_the_namesake_or_publish() {
        let app = at_root(vec![
            ("exec git --no-optional-locks remote", ok("origin\n")),
            ("exec git branch --unset-upstream main", ok("")),
            ("exec git branch --set-upstream-to=origin/feat feat", ok("")),
            ("exec git push --set-upstream origin new", ok("")),
        ]);
        assert_eq!(
            toggle_upstream(&app, "/r", &Branch { upstream: Some("origin/main".into()), ..branch("main") }),
            Ok(())
        );
        assert_eq!(
            toggle_upstream(&app, "/r", &Branch { on_remote: Some("origin".into()), ..branch("feat") }),
            Ok(())
        );
        assert_eq!(toggle_upstream(&app, "/r", &branch("new")), Ok(()));
        assert_eq!(
            [
                upstream_text(&Branch { upstream: Some("origin/x".into()), ..branch("x") }),
                upstream_text(&Branch { on_remote: Some("origin".into()), ..branch("x") }),
                upstream_text(&branch("x")),
            ],
            ["Stop tracking origin/x", "Track origin/x", "Publish"]
        );
    }

    #[test]
    fn renames_and_refuses_to_delete_the_branch_checked_out() {
        let app = at_root(vec![("exec git branch -m old new", ok(""))]);
        assert_eq!(rename_branch(&app, "/r", "old", " new "), Ok(()));
        let r = delete_branch(&app, "/r", &Branch { current: true, ..branch("main") }, false);
        assert_eq!(r.unwrap_err().problem.why, "main is checked out here.");
        assert!(!app.calls().iter().any(|c| c.f == "exec" && c.args.iter().any(|a| a == "-d")));
    }

    #[test]
    fn takes_a_whole_side_a_side_that_deleted_the_file_removes_it() {
        let app = at_root(vec![
            ("exec git checkout --theirs -- a.ts", ok("")),
            ("exec git rm -q -- gone.ts", ok("")),
        ]);
        assert_eq!(take_side(&app, "/r", &conflict("a.ts", ConflictKind::BothModified), Side::Theirs), Ok(()));
        assert_eq!(take_side(&app, "/r", &conflict("gone.ts", ConflictKind::DeletedByUs), Side::Ours), Ok(()));
    }

    // ── Against real git, in temp repositories: no remote, no network ──

    /// git and the disk for real, with an empty global config and a fixed name: never the machine's own config.
    struct Real {
        home: PathBuf,
    }

    impl Real {
        fn new(tag: &str) -> Real {
            let home = std::env::temp_dir().join(format!("orrery-conflicts-rs-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&home);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(home.join("gitconfig"), "").unwrap();
            Real { home }
        }

        fn git(&self, cwd: &Path, args: &[&str]) -> ExecResult {
            let o = Command::new("git")
                .args(args)
                .current_dir(cwd)
                .env("GIT_CONFIG_GLOBAL", self.home.join("gitconfig"))
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@t")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@t")
                .output()
                .expect("git on PATH");
            ExecResult {
                code: o.status.code().unwrap_or(1),
                stdout: String::from_utf8_lossy(&o.stdout).into(),
                stderr: String::from_utf8_lossy(&o.stderr).into(),
                truncated: false,
            }
        }

        /// main: a.txt "1"; feat: "2" (and, with `steps`, more commits); main again: "3". On feat, nothing run yet.
        fn repo(&self, steps: usize) -> String {
            let dir = self.home.join("r");
            self.git(&self.home, &["init", "-q", "-b", "main", dir.to_str().unwrap()]);
            std::fs::write(dir.join("a.txt"), "top\nx = 1\nend\n").unwrap();
            self.git(&dir, &["add", "a.txt"]);
            self.git(&dir, &["commit", "-q", "-m", "one"]);
            self.git(&dir, &["switch", "-q", "-c", "feat"]);
            for i in 0..steps {
                std::fs::write(dir.join("a.txt"), format!("top\nx = {}\nend\n", 2 + i * 10)).unwrap();
                self.git(&dir, &["commit", "-q", "-am", &format!("feat {i}")]);
            }
            self.git(&dir, &["switch", "-q", "main"]);
            std::fs::write(dir.join("a.txt"), "top\nx = 3\nend\n").unwrap();
            self.git(&dir, &["commit", "-q", "-am", "three"]);
            self.git(&dir, &["switch", "-q", "feat"]);
            dir.to_str().unwrap().replace('\\', "/")
        }
    }

    impl Drop for Real {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.home);
        }
    }

    impl Host for Real {
        fn exec(&self, cmd: &str, args: &[&str], cwd: &str) -> Outcome<ExecResult> {
            assert_eq!(cmd, "git");
            Outcome::Ok(self.git(Path::new(cwd), args))
        }
        fn read_text_file(&self, path: &str) -> Outcome<String> {
            std::fs::read_to_string(path).map_or_else(|e| Outcome::Error(e.to_string()), Outcome::Ok)
        }
        fn write_text_file(&self, path: &str, text: &str) -> Outcome<()> {
            std::fs::write(path, text).map_or_else(|e| Outcome::Error(e.to_string()), Outcome::Ok)
        }
        fn list_dir(&self, _: &str) -> Outcome<Vec<DirEntry>> {
            Outcome::Error("not here".into())
        }
        fn run(&self, _: &str, _: &[&str]) -> Outcome<Value> {
            Outcome::Ok(Value::Null)
        }
        fn watch(&self, _: &str) -> Outcome<String> {
            Outcome::Error("not here".into())
        }
        fn unwatch(&self, _: &str) {}
        fn set_shared(&self, _: &str, _: &Value) {}
        fn notify(&self, _: &str) {}
    }

    #[test]
    fn merges_the_default_branch_stops_on_the_conflict_and_is_read_from_merge_head() {
        let g = Real::new("merge");
        let dir = g.repo(1);
        let base = default_base(&g, &dir).unwrap();
        assert_eq!(base, Base { name: "main".into(), reference: "main".into(), remote: String::new() });
        assert_eq!(update_from(&g, &dir, UpdateHow::Merge, &base), Ok(true));
        assert_eq!(
            load_operation(&g, &dir, "feat"),
            Some(Operation { kind: OpKind::Merge, into: "feat".into(), from: "main".into(), step: None, total: None })
        );
        let file = format!("{dir}/a.txt");
        let p = parse_conflicts(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let h = &p.hunks[0];
        assert_eq!((h.ours.as_str(), h.base.as_deref(), h.theirs.as_str()), ("x = 2\n", Some("x = 1\n"), "x = 3\n"));

        let c = conflict("a.txt", ConflictKind::BothModified);
        assert_eq!(mark_resolved(&g, &dir, &c).unwrap_err().why, "a.txt still has 1 conflict.");
        assert_eq!(write_conflict(&g, &dir, "a.txt", &take_hunk(&p, 0, Take::Both)), Ok(()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "top\nx = 2\nx = 3\nend\n");
        assert_eq!(mark_resolved(&g, &dir, &c), Ok(()));
        assert_eq!(continue_op(&g, &dir, OpKind::Merge, ""), Ok(false));
        assert_eq!(load_operation(&g, &dir, "feat"), None);
        assert_eq!(g.git(Path::new(&dir), &["log", "-1", "--format=%s"]).stdout.trim(), "Merge branch 'main' into feat");
    }

    #[test]
    fn rebases_onto_the_default_branch_and_says_which_step_it_stopped_on() {
        let g = Real::new("rebase");
        let dir = g.repo(3);
        let base = Base { name: "main".into(), reference: "main".into(), remote: String::new() };
        assert_eq!(update_from(&g, &dir, UpdateHow::Rebase, &base), Ok(true));
        assert_eq!(
            load_operation(&g, &dir, "abc1234"),
            Some(Operation { kind: OpKind::Rebase, into: "feat".into(), from: String::new(), step: Some(1), total: Some(3) })
        );
    }

    #[test]
    fn finds_a_cherry_pick_from_cherry_pick_head() {
        let g = Real::new("pick");
        let dir = g.repo(1);
        let sha = g.git(Path::new(&dir), &["rev-parse", "main"]).stdout.trim().to_owned();
        g.git(Path::new(&dir), &["cherry-pick", "main"]);
        assert_eq!(
            load_operation(&g, &dir, "feat"),
            Some(Operation { kind: OpKind::CherryPick, into: "feat".into(), from: sha[..7].into(), step: None, total: None })
        );
    }

    #[test]
    fn says_when_a_branch_to_delete_is_not_merged_then_deletes_it_on_the_second_yes() {
        let g = Real::new("delete");
        let dir = g.repo(1);
        g.git(Path::new(&dir), &["switch", "-q", "main"]);
        let feat = branch("feat");
        let r = delete_branch(&g, &dir, &feat, false).unwrap_err();
        assert!(r.unmerged);
        assert_eq!(r.problem.why, "feat has commits no other branch has.");
        assert_eq!(delete_branch(&g, &dir, &feat, true), Ok(()));
        assert_eq!(g.git(Path::new(&dir), &["branch", "--list", "feat"]).stdout.trim(), "");
    }
}
