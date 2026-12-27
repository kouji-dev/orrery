//! A session moves between machines (platform decision 0014, plan 12 step 3;
//! the `cloud` feature, harness decision 0059).
//!
//! Cloud runs the move (`cloud/server/src/routes/handoffs.rs`); this is the
//! node's half, on both ends:
//!
//! - **The source** ([`Node::give`]) agrees at a turn boundary, refuses what a
//!   bundle must not carry (secrets, a file over 100 MB, a dirty submodule,
//!   LFS — each named, with its fix), pushes its outbox until Cloud holds the
//!   whole log, snapshots the workspace as one WIP commit on a temporary
//!   index (tracked changes, and the untracked, non-ignored files unless they
//!   are skipped) and sends `git bundle base..snapshot` (or pushes
//!   `refs/orrery/handoff/<session>`, `[handoff] via = "ref"`). The person's
//!   branch and index are never touched. Once the target holds the session,
//!   the source tells its clients `orrery.moved` and lets the session go,
//!   keeping its worktree, so the move back can tell whether it changed.
//! - **The target** ([`Node::take`]) claims (Cloud moves the lease to it at
//!   `epoch + 1`), fetches the bundle into the repository, checks it out on
//!   `agent/<session>` with the WIP uncommitted as it was, rebuilds the
//!   session's store from Cloud's log, writes the audited `handoff` entry
//!   and holds the session hibernated: the next attach resumes it.
//! - **Coming back** is the same move. A worktree this machine left is
//!   compared with the snapshot it left as: changed, the claim fails naming
//!   the files, and nothing is overwritten.
//!
//! What the person sees is the session's `/handoff` flow
//! (`flows/handoff.rs`), which asks for the move and follows its steps; the
//! web and `orrery handoff` ask Cloud and follow the same steps there.
//!
//! The git work runs the system `git`, as the node's session worktrees do
//! (`node_sessions.rs`): gitoxide has no bundle writer, and the read-only git
//! extension is no place for a write.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use orrery_transport::node::Sessions;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cmd::node_sessions::{HOST_SESSIONS, HostLedger, HostRecord, Prepared, branch_for};

/// A file larger than this is refused (decision 0014 §4).
pub const MAX_FILE: u64 = 100 * 1024 * 1024;
/// How often the node asks Cloud what it has to do.
pub const TICK: Duration = Duration::from_secs(2);
/// The event the old node closes its clients with: `{ machine, machine_name,
/// epoch, by, at, session }`. A client re-attaches to the session id there.
pub const MOVED_EVENT: &str = "orrery.moved";
/// Where a node remembers the worktrees it left, beside `host-sessions.json`.
const LEFT: &str = "handoff-left.json";
pub use orrery_cli_core::cmd::cluster::{MOVING, banner};
/// The code everything but an attach is refused with once the session left.
pub const MOVED: &str = "moved";
/// The ref a snapshot travels under.
fn handoff_ref(session: &str) -> String {
    format!("refs/orrery/handoff/{session}")
}

// ------------------------------------------------------------- settings

/// `[handoff] untracked`: what happens to untracked, non-ignored files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Untracked {
    /// Show the list and ask (the default).
    Ask,
    /// Move them.
    Include,
    /// Leave them here.
    Skip,
}

impl Untracked {
    /// `ask`, `include` or `skip`.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "ask" => Some(Self::Ask),
            "include" => Some(Self::Include),
            "skip" => Some(Self::Skip),
            _ => None,
        }
    }

    /// The spelling the key and the wire use.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Include => "include",
            Self::Skip => "skip",
        }
    }
}

/// `[handoff] via`: how the workspace travels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// A `git bundle`, sealed in Cloud (the default).
    Bundle,
    /// `refs/orrery/handoff/<session>` pushed to the repository's remote,
    /// deleted once claimed.
    Ref,
}

/// `[handoff] untracked` and `[handoff] via` as the layers for `workspace`
/// say them.
///
/// # Errors
///
/// A value that is not one of the spellings, naming the key.
pub fn settings(workspace: &Path) -> Result<(Untracked, Via), String> {
    let resolved = orrery_config::resolve(&orrery_config::StartupCtx::new(
        orrery_config::ConfigPaths::for_workspace(workspace),
    ))
    .map_err(|e| e.to_string())?;
    let effective = resolved.values.effective();
    let key = |k: &str| {
        effective
            .get("handoff")
            .and_then(|h| h.get(k))
            .and_then(|v| v.as_str())
            .map(str::to_owned)
    };
    let untracked = match key("untracked") {
        None => Untracked::Ask,
        Some(v) => Untracked::parse(&v).ok_or_else(|| {
            format!("`handoff.untracked = \"{v}\"`: it is `ask`, `include` or `skip`")
        })?,
    };
    let via = match key("via").as_deref() {
        None | Some("bundle") => Via::Bundle,
        Some("ref") => Via::Ref,
        Some(v) => return Err(format!("`handoff.via = \"{v}\"`: it is `bundle` or `ref`")),
    };
    Ok((untracked, via))
}

// ------------------------------------------------------------- the workspace

fn git_env(
    dir: &Path,
    args: &[&str],
    env: &[(&str, &std::ffi::OsStr)],
    stdin: Option<&[u8]>,
) -> Result<String, String> {
    use std::io::Write as _;
    let mut cmd = orrery_ext_api::proc::command("git");
    cmd.arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    // Never the node's own stdin: a git that waited on it would hang the move.
    cmd.stdin(if stdin.is_some() {
        std::process::Stdio::piped()
    } else {
        std::process::Stdio::null()
    });
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("could not run git ({e}); install git on this machine"))?;
    if let (Some(input), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let _ = pipe.write_all(input);
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!(
            "`git {}` failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    git_env(dir, args, &[], None).map(|s| s.trim().to_owned())
}

fn nul_list(text: &str) -> Vec<String> {
    text.split('\0')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// A file a bundle will not carry, and how to fix it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The path, from the workspace's top.
    pub file: String,
    /// Why.
    pub why: &'static str,
    /// What to do.
    pub fix: String,
}

impl Refusal {
    /// One line: the file, why, the fix.
    #[must_use]
    pub fn line(&self) -> String {
        format!("{}: {}. {}", self.file, self.why, self.fix)
    }
}

/// What a move would carry, and what it refuses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// The untracked, non-ignored files.
    pub untracked: Vec<String>,
    /// What stops the move.
    pub refused: Vec<Refusal>,
}

/// Whether an untracked file looks like a secret (decision 0014 §4).
#[must_use]
pub fn secret(path: &str) -> bool {
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase();
    name.starts_with(".env")
        || name.starts_with("id_")
        || name.starts_with("credentials")
        || name == ".netrc"
        || [".pem", ".key", ".p12", ".pfx"]
            .iter()
            .any(|e| name.ends_with(e))
}

fn has_head(ws: &Path) -> bool {
    git(ws, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok()
}

/// What moving `ws` would carry and refuse, with the untracked files
/// `untracked` says (`Skip` checks none of them).
///
/// # Errors
///
/// `ws` is not a git repository, or git failed.
pub fn plan(ws: &Path, untracked: Untracked) -> Result<Plan, String> {
    git(ws, &["rev-parse", "--show-toplevel"]).map_err(|_| {
        format!(
            "{} is not a git repository: there is no work to bundle. `git init` it, or start the session on a repository",
            ws.display()
        )
    })?;
    let loose = nul_list(&git_env(
        ws,
        &["ls-files", "--others", "--exclude-standard", "-z"],
        &[],
        None,
    )?);
    let changed = if has_head(ws) {
        nul_list(&git_env(
            ws,
            &["diff", "--name-only", "-z", "HEAD"],
            &[],
            None,
        )?)
    } else {
        nul_list(&git_env(ws, &["ls-files", "-z"], &[], None)?)
    };
    let mut refused = Vec::new();
    let moving: Vec<&String> = if untracked == Untracked::Skip {
        changed.iter().collect()
    } else {
        for f in loose.iter().filter(|f| secret(f)) {
            refused.push(Refusal {
                file: f.clone(),
                why: "looks like a secret, and a handoff never moves one",
                fix: "Add it to .gitignore, or leave the untracked files here (`--skip-untracked`, `handoff.untracked = \"skip\"`)".to_owned(),
            });
        }
        changed.iter().chain(&loose).collect()
    };
    for f in &moving {
        if std::fs::metadata(ws.join(f)).is_ok_and(|m| m.len() > MAX_FILE) {
            refused.push(Refusal {
                file: (*f).clone(),
                why: "is over 100 MB",
                fix: "Add it to .gitignore and rebuild it on the other machine (`.orrery/environment.toml`), or keep it out of the move (`--skip-untracked` when it is untracked)".to_owned(),
            });
        }
    }
    // A submodule whose checkout or contents changed: its work is not in this repository.
    for line in git(ws, &["status", "--porcelain=v2", "--untracked-files=no"])?.lines() {
        let mut parts = line.splitn(9, ' ');
        let (kind, sub) = (parts.next(), parts.nth(1));
        if matches!(kind, Some("1")) && sub.is_some_and(|s| s.starts_with('S') && s != "S...") {
            refused.push(Refusal {
                file: parts.last().unwrap_or_default().to_owned(),
                why: "is a submodule with changes",
                fix: "Commit (and push) or stash inside the submodule first".to_owned(),
            });
        }
    }
    if !moving.is_empty() {
        let input: Vec<u8> = moving.iter().flat_map(|f| f.bytes().chain([0])).collect();
        let attrs = git_env(
            ws,
            &["check-attr", "--stdin", "-z", "filter"],
            &[],
            Some(&input),
        )?;
        let fields = nul_list(&attrs);
        for chunk in fields.chunks(3) {
            if let [file, _, value] = chunk
                && value == "lfs"
            {
                refused.push(Refusal {
                    file: file.clone(),
                    why: "is stored in Git LFS, which a handoff bundle does not carry",
                    fix: "Commit it and `git lfs push` it first, or keep it out of the move"
                        .to_owned(),
                });
            }
        }
    }
    Ok(Plan {
        untracked: loose,
        refused,
    })
}

/// The workspace as one WIP commit (decision 0014 §3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// The WIP commit.
    pub commit: String,
    /// Its tree.
    pub tree: String,
    /// The commit it sits on (the session branch's head), if there is one.
    pub parent: Option<String>,
    /// What the target can already have (the remote's default branch): the
    /// bundle is `base..commit`; none, the whole history travels.
    pub base: Option<String>,
    /// How many files differ from `parent`.
    pub files: usize,
    /// Their size on disk.
    pub bytes: u64,
}

/// The tree `ws` would be with `untracked` files, on a temporary index (the
/// person's index is never touched), and the files it changes.
fn tree_of(ws: &Path, tag: &str, untracked: Untracked) -> Result<(String, Vec<String>), String> {
    let index = std::env::temp_dir().join(format!(
        "orrery-handoff-{tag}-{}-{}.index",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let env = [("GIT_INDEX_FILE", index.as_os_str())];
    let result = (|| {
        let head = has_head(ws);
        if head {
            git_env(ws, &["read-tree", "HEAD"], &env, None)?;
        }
        let add = if untracked == Untracked::Skip {
            "-u"
        } else {
            "-A"
        };
        git_env(ws, &["add", add], &env, None)?;
        if untracked != Untracked::Skip {
            // An untracked secret never leaves the machine (decision 0014 §4),
            // a hibernation snapshot's included: `plan` refuses it for a move.
            let loose = nul_list(&git_env(
                ws,
                &["ls-files", "--others", "--exclude-standard", "-z"],
                &[],
                None,
            )?);
            for f in loose.iter().filter(|f| secret(f)) {
                tracing::warn!(file = %f, "looks like a secret: left out of the snapshot");
                git_env(
                    ws,
                    &["rm", "--cached", "-q", "--ignore-unmatch", "--", f],
                    &env,
                    None,
                )?;
            }
        }
        let tree = git_env(ws, &["write-tree"], &env, None)?.trim().to_owned();
        let files = if head {
            nul_list(&git_env(
                ws,
                &["diff", "--cached", "--name-only", "-z", "HEAD"],
                &env,
                None,
            )?)
        } else {
            nul_list(&git_env(ws, &["ls-files", "-z"], &env, None)?)
        };
        Ok((tree, files))
    })();
    let _ = std::fs::remove_file(&index);
    result
}

/// Snapshot `ws` for `session`: one commit holding its tracked changes, and
/// its untracked files unless `untracked` is `Skip`.
///
/// # Errors
///
/// What git said.
pub fn snapshot(ws: &Path, session: &str, untracked: Untracked) -> Result<Snapshot, String> {
    let (tree, files) = tree_of(ws, session, untracked)?;
    let parent = git(ws, &["rev-parse", "--verify", "-q", "HEAD"]).ok();
    let message = format!("orrery handoff {session}");
    let mut args = vec!["commit-tree", tree.as_str(), "-m", message.as_str()];
    if let Some(p) = &parent {
        args.extend(["-p", p.as_str()]);
    }
    let who = [
        ("GIT_AUTHOR_NAME", std::ffi::OsStr::new("orrery")),
        (
            "GIT_AUTHOR_EMAIL",
            std::ffi::OsStr::new("handoff@orrery.invalid"),
        ),
        ("GIT_COMMITTER_NAME", std::ffi::OsStr::new("orrery")),
        (
            "GIT_COMMITTER_EMAIL",
            std::ffi::OsStr::new("handoff@orrery.invalid"),
        ),
    ];
    let commit = git_env(ws, &args, &who, None)?.trim().to_owned();
    let base = git(
        ws,
        &["rev-parse", "--verify", "-q", "refs/remotes/origin/HEAD"],
    )
    .ok()
    .and_then(|origin| git(ws, &["merge-base", &commit, &origin]).ok());
    let bytes = files
        .iter()
        .filter_map(|f| std::fs::metadata(ws.join(f)).ok())
        .map(|m| m.len())
        .sum();
    Ok(Snapshot {
        commit,
        tree,
        parent,
        base,
        files: files.len(),
        bytes,
    })
}

/// Write `snap` as `git bundle create <out> refs/orrery/handoff/<session> [^base]`.
///
/// # Errors
///
/// What git said.
pub fn bundle(ws: &Path, session: &str, snap: &Snapshot, out: &Path) -> Result<(), String> {
    let r = handoff_ref(session);
    git(ws, &["update-ref", &r, &snap.commit])?;
    let out_s = out.display().to_string();
    let not = snap.base.as_ref().map(|b| format!("^{b}"));
    let mut args = vec!["bundle", "create", out_s.as_str(), r.as_str()];
    if let Some(n) = &not {
        args.push(n.as_str());
    }
    let made = git(ws, &args);
    let _ = git(ws, &["update-ref", "-d", &r]);
    made.map(|_| ())
}

/// What a target needs to check `snap` of `ws` out ([`place`]): the job's
/// `meta`, and a kept snapshot's.
#[must_use]
pub fn meta(
    ws: &Path,
    snap: &Snapshot,
    prepared: &Prepared,
    agent: &str,
    model: Option<&str>,
) -> Value {
    json!({
        "repo": prepared.repo.as_ref().map(|r| r.repo.clone()),
        "remote": git(ws, &["remote", "get-url", "origin"]).ok(),
        "agent": agent,
        // The profile somebody named; `null`, as from an older node: not known.
        "profile": prepared.profile,
        "model": model,
        "snapshot": snap.commit,
        "parent": snap.parent,
        "base": snap.base,
        "files": snap.files,
        "bytes": snap.bytes,
    })
}

/// Sizes as a person reads them.
#[must_use]
pub fn size(bytes: u64) -> String {
    match bytes {
        b if b < 1024 => format!("{b} B"),
        b if b < 1024 * 1024 => format!("{:.1} KB", b as f64 / 1024.0),
        b => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
    }
}

/// Why a move stopped, as the job carries it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fail {
    /// A stable code: `secret_file`, `tree_changed`, `untracked_ask`, …
    pub code: String,
    /// What to do.
    pub message: String,
    /// The files it is about.
    pub files: Vec<String>,
}

impl Fail {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
            files: Vec::new(),
        }
    }
}

/// A worktree this node left, as it left it (for the move back).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Left {
    /// The session.
    pub session: String,
    /// Its worktree here.
    pub workspace: PathBuf,
    /// The snapshot it left as.
    pub commit: String,
    /// The tree of the worktree then, untracked files and all.
    pub tree: String,
    /// When it left (Unix seconds); 0 in a row written before this was kept.
    #[serde(default)]
    pub left_at: i64,
    /// How the worktree was made, so it can be removed once the session
    /// cannot come back to it (`node.retain_days`, or its stub ended).
    #[serde(default)]
    pub prepared: Option<Prepared>,
}

fn read_left(dir: &Path) -> Vec<Left> {
    std::fs::read_to_string(dir.join(LEFT))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn write_left(dir: &Path, rows: &[Left]) {
    if let Ok(text) = serde_json::to_string_pretty(rows) {
        let tmp = dir.join(format!("{LEFT}.tmp"));
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join(LEFT));
        }
    }
}

/// Remove the worktree `session` left here, and its row: the move back
/// cannot use it any more. A worktree the node did not make is kept, and so
/// is one changed since it left: that work is the person's, not the move's.
pub fn forget_left(dir: &Path, session: &str) {
    let mut rows = read_left(dir);
    let Some(at) = rows.iter().position(|l| l.session == session) else {
        return;
    };
    let l = &rows[at];
    if l.workspace.exists()
        && tree_of(&l.workspace, session, Untracked::Include).is_ok_and(|(now, _)| now != l.tree)
    {
        tracing::warn!(session, workspace = %l.workspace.display(), "kept the worktree a moved session left: it changed since");
        return;
    }
    let gone = rows.remove(at);
    write_left(dir, &rows);
    if let Some(p) = &gone.prepared {
        p.remove();
    }
    tracing::info!(session, workspace = %gone.workspace.display(), "removed the worktree a moved session left");
}

/// The worktrees left more than `limit` seconds before `now`, removed: they
/// are kept only for the move back. A row with no time starts its clock now.
pub fn sweep_left(dir: &Path, limit: i64, now: i64) {
    let mut rows = read_left(dir);
    if rows.iter().any(|l| l.left_at == 0) {
        for l in rows.iter_mut().filter(|l| l.left_at == 0) {
            l.left_at = now;
        }
        write_left(dir, &rows);
    }
    for l in rows.iter().filter(|l| now - l.left_at > limit) {
        forget_left(dir, &l.session);
    }
}

/// What a target fetches the snapshot from.
pub enum Source<'a> {
    /// A bundle file.
    Bundle(&'a Path),
    /// The repository's remote (`[handoff] via = "ref"`).
    Ref,
}

/// The repository a moved session works in here: the URL's clone under
/// `root/repos`, the same path when this machine has it (the move back),
/// the remote's clone, or a new one the whole history comes into.
fn repo_dir(root: &Path, session: &str, meta: &Value) -> Result<PathBuf, Fail> {
    let fail = |e: String| Fail::new("repository", e);
    let clone = |url: &str| -> Result<PathBuf, Fail> {
        let dir = root
            .join("repos")
            .join(crate::cmd::node_sessions::clone_dir_name(url));
        if dir.join(".git").exists() {
            git(&dir, &["fetch", "--prune", "-q", "origin"]).map_err(fail)?;
        } else {
            std::fs::create_dir_all(root.join("repos")).map_err(|e| fail(e.to_string()))?;
            git(root, &["clone", "-q", "--", url, &dir.display().to_string()]).map_err(|e| {
                fail(format!("{e}\n  can this machine reach {url}? A private repository needs its git credentials here"))
            })?;
        }
        Ok(dir)
    };
    let repo = meta["repo"].as_str().filter(|r| !r.is_empty());
    if let Some(url) = repo.filter(|r| crate::cmd::node_sessions::is_url(r)) {
        return clone(url);
    }
    if let Some(path) = repo.map(Path::new).filter(|p| p.join(".git").exists()) {
        return Ok(path.to_path_buf());
    }
    if let Some(remote) = meta["remote"].as_str().filter(|r| !r.is_empty()) {
        return clone(remote);
    }
    let dir = root.join("repos").join(format!("handoff-{session}"));
    if !dir.join(".git").exists() {
        std::fs::create_dir_all(&dir).map_err(|e| fail(e.to_string()))?;
        git(&dir, &["init", "-q"]).map_err(fail)?;
    }
    Ok(dir)
}

/// Check the snapshot out for `session` under `root`: on `agent/<session>`,
/// at the commit the WIP sits on, the WIP uncommitted as it was. A worktree
/// this node left (`left`) is reused, but only when it is as it was left.
///
/// # Errors
///
/// The [`Fail`] the job is failed with: `tree_changed` (the files), a
/// worktree in the way, a bundle whose base this repository lacks.
pub fn place(
    root: &Path,
    session: &str,
    meta: &Value,
    from: &Source<'_>,
    left: Option<&Left>,
) -> Result<Prepared, Fail> {
    let commit = meta["snapshot"].as_str().unwrap_or_default().to_owned();
    if commit.is_empty() {
        return Err(Fail::new("bad_meta", "the source sent no snapshot commit"));
    }
    let parent = meta["parent"].as_str().map(str::to_owned);
    let repo = repo_dir(root, session, meta)?;
    let r = handoff_ref(session);
    let fetched = match from {
        Source::Bundle(file) => git(
            &repo,
            &[
                "fetch",
                "-q",
                &file.display().to_string(),
                &format!("+{r}:{r}"),
            ],
        ),
        Source::Ref => git(&repo, &["fetch", "-q", "origin", &format!("+{r}:{r}")]),
    };
    fetched.map_err(|e| {
        Fail::new(
            "fetch",
            format!("{e}\n  the snapshot builds on commits this machine's copy of the repository lacks: fetch it here, or push the base from the other machine"),
        )
    })?;
    let ws = root.join("worktrees").join(session);
    let branch = branch_for(session);
    let checked = if ws.exists() {
        let Some(left) = left.filter(|l| l.workspace == ws) else {
            let _ = git(&repo, &["update-ref", "-d", &r]);
            return Err(Fail::new(
                "workspace_exists",
                format!(
                    "{} is there already and is not this session's: move it away, then move the session again",
                    ws.display()
                ),
            ));
        };
        let (now, _) =
            tree_of(&ws, session, Untracked::Include).map_err(|e| Fail::new("tree", e))?;
        if now != left.tree {
            let _ = git(&repo, &["update-ref", "-d", &r]);
            let changed = git_env(
                &ws,
                &["diff", "--name-only", "-z", &left.tree, &now],
                &[],
                None,
            )
            .map(|t| nul_list(&t))
            .unwrap_or_default();
            return Err(Fail {
                code: "tree_changed".to_owned(),
                message: format!(
                    "the workspace here changed since the session left ({} file{}): nothing was overwritten. Commit or stash the changes in {}, or move the session to another machine",
                    changed.len(),
                    if changed.len() == 1 { "" } else { "s" },
                    ws.display()
                ),
                files: changed,
            });
        }
        // As it was left: its work travelled, so taking the snapshot over
        // it loses nothing; untracked files it kept stay.
        git(&ws, &["checkout", "-q", "-f", "-B", &branch, &commit])
    } else {
        std::fs::create_dir_all(root.join("worktrees"))
            .map_err(|e| Fail::new("io", e.to_string()))?;
        git(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "-B",
                &branch,
                "--",
                &ws.display().to_string(),
                &commit,
            ],
        )
    };
    let _ = git(&repo, &["update-ref", "-d", &r]);
    checked.map_err(|e| Fail::new("checkout", e))?;
    if let Some(p) = &parent {
        git(&ws, &["reset", "-q", p]).map_err(|e| Fail::new("checkout", e))?;
    }
    Ok(Prepared {
        workspace: ws.clone(),
        source: Some(repo.clone()),
        repo: Some(orrery_transport::node::RepoInfo {
            repo: meta["repo"]
                .as_str()
                .filter(|r| !r.is_empty())
                .map_or_else(|| repo.display().to_string(), str::to_owned),
            branch,
            workspace: ws.display().to_string(),
        }),
        made: true,
        profile: None,
        cwd: None,
    })
}

// ------------------------------------------------------------- Cloud

/// What Cloud answered when it was not a success.
#[derive(Debug)]
pub struct Refused {
    /// The HTTP status (`0`: not reached).
    pub status: u16,
    /// Its code.
    pub code: String,
    /// Its message.
    pub message: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.message, self.code)
    }
}

/// The control plane, with a token that can change under it (a node's sign-in renews it).
#[derive(Clone)]
pub struct Api {
    http: reqwest::Client,
    api: String,
    token: Arc<Mutex<String>>,
}

impl Api {
    /// Cloud at `cloud_url`, as the holder of `token`.
    #[must_use]
    pub fn new(cloud_url: &str, token: Arc<Mutex<String>>) -> Self {
        Self {
            http: orrery_relay::cloud::http_client(),
            api: orrery_relay::cloud::api_base(cloud_url),
            token,
        }
    }

    async fn send(&self, builder: reqwest::RequestBuilder) -> Result<reqwest::Response, Refused> {
        let token = self.token.lock().expect("token").clone();
        let response = builder
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| Refused {
                status: 0,
                code: "network".into(),
                message: format!("could not reach Orrery Cloud: {e}"),
            })?;
        if response.status().is_success() {
            return Ok(response);
        }
        let status = response.status().as_u16();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        Err(Refused {
            status,
            code: body["error"].as_str().unwrap_or("http_error").to_owned(),
            message: body["message"].as_str().unwrap_or("HTTP error").to_owned(),
        })
    }

    /// `GET` JSON.
    ///
    /// # Errors
    ///
    /// What Cloud said.
    pub async fn get(&self, path: &str) -> Result<Value, Refused> {
        let r = self
            .send(self.http.get(format!("{}{path}", self.api)))
            .await?;
        Ok(r.json().await.unwrap_or(Value::Null))
    }

    /// `POST` JSON.
    ///
    /// # Errors
    ///
    /// What Cloud said.
    pub async fn post(&self, path: &str, body: &Value) -> Result<Value, Refused> {
        let r = self
            .send(self.http.post(format!("{}{path}", self.api)).json(body))
            .await?;
        Ok(r.json().await.unwrap_or(Value::Null))
    }

    async fn put(&self, path: &str, bytes: Vec<u8>) -> Result<(), Refused> {
        self.send(self.http.put(format!("{}{path}", self.api)).body(bytes))
            .await
            .map(|_| ())
    }

    async fn put_meta(&self, path: &str, meta: &Value, bytes: Vec<u8>) -> Result<(), Refused> {
        let mut url = reqwest::Url::parse(&format!("{}{path}", self.api)).map_err(|e| Refused {
            status: 0,
            code: "network".into(),
            message: e.to_string(),
        })?;
        url.query_pairs_mut().append_pair("meta", &meta.to_string());
        self.send(self.http.put(url).body(bytes)).await.map(|_| ())
    }

    async fn bytes(&self, path: &str) -> Result<Vec<u8>, Refused> {
        let r = self
            .send(self.http.get(format!("{}{path}", self.api)))
            .await?;
        r.bytes().await.map(|b| b.to_vec()).map_err(|e| Refused {
            status: 0,
            code: "network".into(),
            message: e.to_string(),
        })
    }
}

/// What the node's host does with a session that moves: the node's own
/// (`cmd/node.rs`), set when the node holds host sessions.
pub trait Host: Send + Sync {
    /// Where repositories and worktrees go (`node.workspaces`).
    fn root(&self) -> PathBuf;
    /// Hold `record` hibernated (the ledger and the table), `line` on its screen.
    fn adopt(&self, record: HostRecord, line: String);
    /// Let `id` go, its move done: off the ledger, what it runs stopped (a
    /// client still attached starts nothing here), its worktree kept; in its
    /// place a stub that answers an attach with `moved` (this [`MOVED_EVENT`]
    /// value) and refuses the rest. Blocking.
    fn release(&self, id: &str, moved: Value);
    /// `node.retain_days`: how long a worktree this node left is kept.
    fn retain_days(&self) -> u64 {
        orrery_config::node::DEFAULT_RETAIN_DAYS
    }
    /// A session held other than as a host session (a container's, a
    /// pod's), as a move takes it: stopped at its turn boundary, its
    /// workspace and store on this machine (`node_sessions::ContainerMoves`).
    /// Blocking. `None`: no such session, or it could not be stopped.
    fn record(&self, _id: &str) -> Option<HostRecord> {
        None
    }
}

static NODE: OnceLock<Arc<Node>> = OnceLock::new();
static HOST: OnceLock<Arc<dyn Host>> = OnceLock::new();

/// The node's host hooks (`cmd/node.rs`, a host node only).
pub fn set_host(host: Arc<dyn Host>) {
    let _ = HOST.set(host);
}

/// This process's joined node, when it is one.
#[must_use]
pub fn node() -> Option<Arc<Node>> {
    NODE.get().cloned()
}

/// Why a prompt or a command on the session on `hub` is refused now: it is
/// moving (`control.rs`). `None` while it is not.
#[must_use]
pub fn moving(hub: &orrery_transport::Hub) -> Option<String> {
    let to = node()?.moving_to(hub)?;
    Some(format!(
        "this session is moving to {to}; it continues there"
    ))
}

/// One machine of the account, for a picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// `online`, `offline`, `needs`.
    pub presence: String,
}

/// A joined node's handoffs.
pub struct Node {
    api: Api,
    dir: PathBuf,
    sessions: Arc<Sessions>,
    host: Option<Arc<dyn Host>>,
    busy: Mutex<HashSet<String>>,
    /// The sessions moving away now, and the machine each goes to: their
    /// prompts and commands are refused ([`MOVING`]), never forked.
    moving: Mutex<HashMap<String, String>>,
    /// The sessions that asked for their own move (`/handoff`): the flow
    /// asking is the session's run, so it is already at a turn boundary.
    asked_here: Mutex<HashSet<String>>,
    /// How long the source waits for its outbox to reach Cloud.
    flush_for: Duration,
}

fn unix_now() -> i64 {
    crate::cmd::node_sessions::now_secs()
}

use orrery_cli_core::cmd::cluster::clock;

fn setup_line(text: &str, level: &str) -> orrery_agui::AguiEvent {
    orrery_agui::AguiEvent::Custom {
        name: crate::cmd::node_sessions::SETUP_EVENT.to_owned(),
        value: json!({ "phase": "diagnosis", "cause": "handoff", "level": level, "text": text }),
    }
}

impl Node {
    fn new(api: Api, dir: PathBuf, sessions: Arc<Sessions>, host: Option<Arc<dyn Host>>) -> Self {
        Self {
            api,
            dir,
            sessions,
            host,
            busy: Mutex::new(HashSet::new()),
            moving: Mutex::new(HashMap::new()),
            asked_here: Mutex::new(HashSet::new()),
            flush_for: Duration::from_secs(90),
        }
    }

    fn rows(&self) -> Vec<HostRecord> {
        HostLedger::read(&self.dir.join(HOST_SESSIONS))
    }

    /// The session whose hub is `hub`, and its row: what `/handoff` moves.
    #[must_use]
    pub fn session_of(&self, hub: &orrery_transport::Hub) -> Option<HostRecord> {
        let id = self
            .sessions
            .ids()
            .into_iter()
            .find(|id| self.sessions.get(id).is_some_and(|s| s.hub.same(hub)))?;
        self.rows().into_iter().find(|r| r.id == id)
    }

    /// Where the session on `hub` is moving, while it moves.
    #[must_use]
    pub fn moving_to(&self, hub: &orrery_transport::Hub) -> Option<String> {
        let moving = self.moving.lock().expect("moving").clone();
        if moving.is_empty() {
            return None;
        }
        let id = self
            .sessions
            .ids()
            .into_iter()
            .find(|id| self.sessions.get(id).is_some_and(|s| s.hub.same(hub)))?;
        moving.get(&id).cloned()
    }

    /// The worktree `session` left here, removed (its stub ended).
    pub fn forget_left(&self, session: &str) {
        forget_left(&self.dir, session);
    }

    /// The account's other machines.
    ///
    /// # Errors
    ///
    /// What Cloud said.
    pub async fn machines(&self) -> Result<Vec<Machine>, String> {
        let v = self
            .api
            .get("/node/machines")
            .await
            .map_err(|e| e.to_string())?;
        Ok(v["machines"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| m["this"] != true)
            .map(|m| Machine {
                id: m["id"].as_str().unwrap_or_default().to_owned(),
                name: m["name"].as_str().unwrap_or_default().to_owned(),
                presence: m["presence"].as_str().unwrap_or("offline").to_owned(),
            })
            .collect())
    }

    /// Ask Cloud to move `session` to `to`, as the source agreeing.
    ///
    /// # Errors
    ///
    /// What Cloud said.
    pub async fn ask(
        &self,
        session: &str,
        to: &str,
        untracked: Option<Untracked>,
        by: &str,
    ) -> Result<Value, String> {
        // Before the request: the job can reach `give` before its answer does.
        self.asked_here
            .lock()
            .expect("asked here")
            .insert(session.to_owned());
        let asked = self
            .api
            .post(
                &format!("/node/sessions/{session}/handoff"),
                &json!({ "to": to, "untracked": untracked.map(Untracked::as_str), "by": by }),
            )
            .await
            .map_err(|e| e.to_string());
        if asked.is_err() {
            self.asked_here.lock().expect("asked here").remove(session);
        }
        asked
    }

    /// One job, as Cloud has it now.
    ///
    /// # Errors
    ///
    /// What Cloud said.
    pub async fn job(&self, id: &str) -> Result<Value, String> {
        self.api
            .get(&format!("/node/handoffs/{id}"))
            .await
            .map_err(|e| e.to_string())
    }

    async fn step(&self, hid: &str, text: &str) {
        let _ = self
            .api
            .post(
                &format!("/node/handoffs/{hid}/progress"),
                &json!({ "step": text }),
            )
            .await;
    }

    async fn fail(&self, hid: &str, verb: &str, f: &Fail) {
        let body = json!({ "code": f.code, "message": f.message, "detail": { "files": f.files } });
        if let Err(e) = self
            .api
            .post(&format!("/node/handoffs/{hid}/{verb}"), &body)
            .await
        {
            tracing::warn!(handoff = %hid, error = %e, "could not tell Cloud the handoff failed; its deadline will");
        }
    }

    /// One pass: what Cloud has for this machine, each started once.
    async fn tick(self: &Arc<Self>) {
        let Ok(v) = self.api.get("/node/handoffs").await else {
            return;
        };
        for job in v["handoffs"].as_array().cloned().unwrap_or_default() {
            let Some(id) = job["id"].as_str().map(str::to_owned) else {
                continue;
            };
            if !self.busy.lock().expect("busy").insert(id.clone()) {
                continue;
            }
            let me = Arc::clone(self);
            tokio::spawn(async move {
                if job["state"] == "asked" {
                    me.give(&job).await;
                } else {
                    me.take(&job).await;
                }
                me.busy.lock().expect("busy").remove(&id);
            });
        }
    }

    /// The source's side of one job.
    pub async fn give(&self, job: &Value) {
        let hid = job["id"].as_str().unwrap_or_default().to_owned();
        let id = job["session_id"].as_str().unwrap_or_default().to_owned();
        let to = job["target"]["name"]
            .as_str()
            .unwrap_or("the other machine")
            .to_owned();
        self.moving.lock().expect("moving").insert(id.clone(), to);
        let outcome = self.hand_over(job).await;
        self.moving.lock().expect("moving").remove(&id);
        match outcome {
            Ok(()) => {}
            Err(f) if f.code == "cloud_failed" => {}
            Err(f) => {
                tracing::info!(handoff = %hid, code = %f.code, why = %f.message, "handoff refused here");
                self.fail(&hid, "refuse", &f).await;
            }
        }
    }

    async fn hand_over(&self, job: &Value) -> Result<(), Fail> {
        let hid = job["id"].as_str().unwrap_or_default().to_owned();
        let id = job["session_id"].as_str().unwrap_or_default().to_owned();
        let target = job["target"]["name"]
            .as_str()
            .unwrap_or("the other machine")
            .to_owned();
        let by = job["requested_by"].as_str().unwrap_or("orrery").to_owned();
        let row = self.rows().into_iter().find(|r| r.id == id);
        if row.is_none() && self.sessions.get(&id).is_none() {
            return Err(Fail::new(
                "not_here",
                format!("this machine holds no session `{id}`"),
            ));
        }
        // A turn boundary (decision 0014 §5): a running turn finishes first,
        // unless the run is the session's own `/handoff` flow, which waits
        // for this move and would wait for itself.
        let own = self.asked_here.lock().expect("asked here").remove(&id);
        let deadline = Instant::now() + Duration::from_secs(540);
        if !own
            && self
                .sessions
                .get(&id)
                .is_some_and(|s| matches!(s.state().as_str(), "running" | "waiting"))
        {
            self.step(&hid, "finishing the turn").await;
            while self
                .sessions
                .get(&id)
                .is_some_and(|s| matches!(s.state().as_str(), "running" | "waiting"))
            {
                if Instant::now() > deadline {
                    return Err(Fail::new(
                        "turn_running",
                        "the turn did not finish in time: cancel it, then move the session again",
                    ));
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
        let record = match row {
            Some(r) => r,
            // A container's or a pod's: stopped now, its workspace here.
            None => {
                let (host, at) = (self.host.clone(), id.clone());
                tokio::task::spawn_blocking(move || host.and_then(|h| h.record(&at)))
                    .await
                    .ok()
                    .flatten()
                    .ok_or_else(|| Fail::new("not_here", format!("session `{id}` could not be stopped for the move; the node's log says why")))?
            }
        };
        let ws = record.prepared.workspace.clone();
        let (configured, via) = settings(&ws).map_err(|e| Fail::new("config", e))?;
        let untracked = job["untracked"]
            .as_str()
            .and_then(Untracked::parse)
            .unwrap_or(configured);
        let planned = {
            let ws = ws.clone();
            tokio::task::spawn_blocking(move || plan(&ws, untracked))
                .await
                .map_err(|e| Fail::new("io", e.to_string()))?
                .map_err(|e| Fail::new("not_a_repository", e))?
        };
        if !planned.refused.is_empty() {
            let code = if planned.refused.iter().any(|r| secret(&r.file)) {
                "secret_file"
            } else {
                "refused"
            };
            return Err(Fail {
                code: code.to_owned(),
                message: planned
                    .refused
                    .iter()
                    .map(Refusal::line)
                    .collect::<Vec<_>>()
                    .join("\n"),
                files: planned.refused.iter().map(|r| r.file.clone()).collect(),
            });
        }
        if untracked == Untracked::Ask && !planned.untracked.is_empty() {
            let n = planned.untracked.len();
            return Err(Fail {
                code: "untracked_ask".to_owned(),
                message: format!(
                    "{n} untracked file{} here: move them too, or leave them (`--include-untracked` / `--skip-untracked`, or `handoff.untracked` in config.toml)",
                    if n == 1 { "" } else { "s" }
                ),
                files: planned.untracked,
            });
        }
        let untracked = if untracked == Untracked::Ask {
            Untracked::Include
        } else {
            untracked
        };
        self.step(&hid, "syncing the log").await;
        let last_seq = self.flush(&record).await?;
        let snap = {
            let (ws, id) = (ws.clone(), id.clone());
            tokio::task::spawn_blocking(move || snapshot(&ws, &id, untracked))
                .await
                .map_err(|e| Fail::new("io", e.to_string()))?
                .map_err(|e| Fail::new("snapshot", e))?
        };
        self.step(
            &hid,
            &format!(
                "snapshot: {} file{} · {}",
                snap.files,
                if snap.files == 1 { "" } else { "s" },
                size(snap.bytes)
            ),
        )
        .await;
        let via_name = match via {
            Via::Bundle => {
                let file = std::env::temp_dir().join(format!("orrery-handoff-{hid}.bundle"));
                let made = {
                    let (ws, id, snap, file) = (ws.clone(), id.clone(), snap.clone(), file.clone());
                    tokio::task::spawn_blocking(move || bundle(&ws, &id, &snap, &file))
                        .await
                        .map_err(|e| Fail::new("io", e.to_string()))?
                };
                let bytes = made.and_then(|()| std::fs::read(&file).map_err(|e| e.to_string()));
                let _ = std::fs::remove_file(&file);
                let bytes = bytes.map_err(|e| Fail::new("bundle", e))?;
                self.step(&hid, &format!("uploading {}", size(bytes.len() as u64)))
                    .await;
                self.api
                    .put(&format!("/node/handoffs/{hid}/bundle"), bytes)
                    .await
                    .map_err(|e| Fail::new("upload", e.to_string()))?;
                "bundle"
            }
            Via::Ref => {
                self.step(&hid, "pushing refs/orrery/handoff").await;
                let (ws, r, c) = (ws.clone(), handoff_ref(&id), snap.commit.clone());
                tokio::task::spawn_blocking(move || {
                    git(&ws, &["push", "-q", "origin", &format!("{c}:{r}")])
                })
                .await
                .map_err(|e| Fail::new("io", e.to_string()))?
                .map_err(|e| Fail::new("push", e))?;
                "ref"
            }
        };
        let meta = meta(
            &ws,
            &snap,
            &record.prepared,
            &record.agent,
            record.model.as_deref(),
        );
        // The branch name is the target's from now on; the worktree here
        // stays as it is, detached, until the move is done or rolled back.
        let branch = branch_for(&id);
        let _ = git(&ws, &["checkout", "-q", "--detach"]);
        let (tree_now, _) = tree_of(&ws, &id, Untracked::Include).unwrap_or_default();
        let ready = self
            .api
            .post(
                &format!("/node/handoffs/{hid}/ready"),
                &json!({ "via": via_name, "last_seq": last_seq, "meta": meta }),
            )
            .await;
        if let Err(e) = ready {
            let _ = git(&ws, &["checkout", "-q", &branch]);
            return Err(Fail::new("ready", e.to_string()));
        }
        // Wait for the target; Cloud's deadlines bound this, and so does this.
        let mut said = String::new();
        let give_up = Instant::now() + Duration::from_secs(20 * 60);
        let outcome = loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if Instant::now() > give_up {
                break Err(
                    json!({ "error": "Cloud never said how the move ended; the session stays here" }),
                );
            }
            let Ok(j) = self.job(&hid).await else {
                continue;
            };
            if let Some(step) = j["step"].as_str()
                && step != said
            {
                said = step.to_owned();
                if let Some(s) = self.sessions.get(&id) {
                    s.hub.publish_agui(vec![setup_line(step, "warn")]);
                }
            }
            match j["state"].as_str() {
                Some("done") => break Ok(j),
                Some("failed") => break Err(j),
                _ => {}
            }
        };
        match outcome {
            Ok(j) => {
                let mut rows = read_left(&self.dir);
                rows.retain(|l| l.session != id);
                let at = unix_now();
                rows.push(Left {
                    session: id.clone(),
                    workspace: ws.clone(),
                    commit: snap.commit.clone(),
                    tree: tree_now,
                    left_at: at,
                    prepared: Some(record.prepared.clone()),
                });
                write_left(&self.dir, &rows);
                let line = banner(&target, &by, at);
                let moved = json!({
                    "session": id,
                    "machine": j["target"]["machine_id"],
                    "machine_name": target,
                    "epoch": j["from_epoch"].as_i64().map(|e| e + 1),
                    "by": by,
                    "at": at,
                });
                if let Some(s) = self.sessions.get(&id) {
                    s.hub.publish_agui(vec![
                        setup_line(&line, "warn"),
                        orrery_agui::AguiEvent::Custom {
                            name: MOVED_EVENT.to_owned(),
                            value: moved.clone(),
                        },
                    ]);
                }
                let (db, kernel) = (record.store.join("sessions.db"), record.kernel.clone());
                let _ = tokio::task::spawn_blocking(move || {
                    orrery_harness::session_store::outbox::Outbox::open(&db)
                        .and_then(|o| o.gone(&kernel))
                })
                .await;
                // The clients read `moved` before the session leaves the table.
                tokio::time::sleep(Duration::from_millis(300)).await;
                if let Some(host) = self.host.clone() {
                    let id = id.clone();
                    let _ = tokio::task::spawn_blocking(move || host.release(&id, moved)).await;
                }
                tracing::info!(session = %id, to = %target, "handed off");
                Ok(())
            }
            Err(j) => {
                let _ = git(&ws, &["checkout", "-q", &branch]);
                let why = j["error"].as_str().unwrap_or("the move failed").to_owned();
                if let Some(s) = self.sessions.get(&id) {
                    s.hub
                        .publish_agui(vec![setup_line(&format!("not moved: {why}"), "error")]);
                }
                Err(Fail::new("cloud_failed", why))
            }
        }
    }

    /// Keep a hibernated session's snapshot in Cloud (plan 13, decision 0015
    /// §4): the bundle at `file` and `meta` (what [`place`] needs). The latest
    /// replaces the one before; an offline take-over starts from it.
    ///
    /// # Errors
    ///
    /// The file, or what Cloud said.
    pub async fn keep_snapshot(
        &self,
        session: &str,
        file: &Path,
        meta: &Value,
    ) -> Result<(), String> {
        let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
        self.api
            .put_meta(&format!("/node/sessions/{session}/snapshot"), meta, bytes)
            .await
            .map_err(|e| e.to_string())
    }

    /// Push the outbox until Cloud holds every row: the last `seq`.
    async fn flush(&self, record: &HostRecord) -> Result<i64, Fail> {
        let deadline = Instant::now() + self.flush_for;
        loop {
            let (db, kernel, remote) = (
                record.store.join("sessions.db"),
                record.kernel.clone(),
                record.id.clone(),
            );
            let state = tokio::task::spawn_blocking(move || {
                let mut o = orrery_harness::session_store::outbox::Outbox::open(&db)?;
                o.enqueue(&kernel, &remote)?;
                o.state(&kernel)
            })
            .await
            .map_err(|e| Fail::new("io", e.to_string()))?
            .map_err(|e| Fail::new("outbox", e.to_string()))?
            .unwrap_or_default();
            if state.fork_from.is_some() {
                return Err(Fail::new(
                    "forked",
                    "this machine lost the session's lease while it was away: its work is a fork in Cloud, and a fork does not move",
                ));
            }
            if state.acked >= state.assigned {
                return Ok(state.assigned);
            }
            if Instant::now() > deadline {
                return Err(Fail::new(
                    "not_synced",
                    format!(
                        "Cloud holds {} of {} entries of the log: is this machine online? Try again",
                        state.acked, state.assigned
                    ),
                ));
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// The target's side of one job.
    pub async fn take(&self, job: &Value) {
        let hid = job["id"].as_str().unwrap_or_default().to_owned();
        let claimed = match self
            .api
            .post(&format!("/node/handoffs/{hid}/claim"), &json!({}))
            .await
        {
            Ok(c) => c,
            Err(e) => {
                tracing::info!(handoff = %hid, error = %e, "not claimed");
                return;
            }
        };
        match self.take_over(&claimed).await {
            Ok((record, line)) => {
                if let Err(e) = self
                    .api
                    .post(&format!("/node/handoffs/{hid}/done"), &json!({}))
                    .await
                {
                    // Cloud rolls back past its deadline; this copy is not held.
                    tracing::warn!(handoff = %hid, error = %e, "the move did not finish");
                    return;
                }
                if claimed["via"] == "ref" {
                    let (repo, r) = (record.prepared.source.clone(), handoff_ref(&record.id));
                    if let Some(repo) = repo {
                        let _ = git(&repo, &["push", "-q", "origin", &format!(":{r}")]);
                    }
                }
                let mut rows = read_left(&self.dir);
                rows.retain(|l| l.session != record.id);
                write_left(&self.dir, &rows);
                tracing::info!(session = %record.id, "took over a session");
                crate::cmd::cloud_sync::claimed_here(&record.id);
                if let Some(host) = &self.host {
                    host.adopt(record, line);
                }
            }
            Err(f) => {
                tracing::info!(handoff = %hid, code = %f.code, why = %f.message, "could not take the session");
                self.fail(&hid, "fail", &f).await;
            }
        }
    }

    async fn take_over(&self, job: &Value) -> Result<(HostRecord, String), Fail> {
        let hid = job["id"].as_str().unwrap_or_default().to_owned();
        let id = job["session_id"].as_str().unwrap_or_default().to_owned();
        let epoch = job["epoch"].as_i64().unwrap_or_default();
        let via = job["via"].as_str().unwrap_or("bundle").to_owned();
        let meta = job["meta"].clone();
        let root = self.host.as_ref().map(|h| h.root()).ok_or_else(|| {
            Fail::new(
                "no_host",
                "this node runs its sessions in containers: a moved session cannot land here yet",
            )
        })?;
        self.step(&hid, "checking out the workspace").await;
        let source = job["source"]["machine_id"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let source_name = job["source"]["name"].as_str().unwrap_or(&source).to_owned();
        let mut not_moved = None;
        let mut prepared = if via == "none" {
            let (root, id2, meta2, from) =
                (root.clone(), id.clone(), meta.clone(), source_name.clone());
            let (prepared, said) =
                tokio::task::spawn_blocking(move || place_offline(&root, &id2, &meta2, &from))
                    .await
                    .map_err(|e| Fail::new("io", e.to_string()))?;
            self.step(&hid, &said).await;
            not_moved = Some(said);
            prepared
        } else {
            let bundle_file = std::env::temp_dir().join(format!("orrery-handoff-in-{hid}.bundle"));
            if via == "bundle" || via == "snapshot" {
                // An offline source's workspace: the snapshot Cloud keeps of it.
                let at = if via == "snapshot" {
                    format!("/node/sessions/{id}/snapshot")
                } else {
                    format!("/node/handoffs/{hid}/bundle")
                };
                let bytes = self
                    .api
                    .bytes(&at)
                    .await
                    .map_err(|e| Fail::new("download", e.to_string()))?;
                std::fs::write(&bundle_file, bytes).map_err(|e| Fail::new("io", e.to_string()))?;
            }
            let left = read_left(&self.dir).into_iter().find(|l| l.session == id);
            let (dir, id2, meta2, file, ref_) = (
                root.clone(),
                id.clone(),
                meta.clone(),
                bundle_file.clone(),
                via == "ref",
            );
            let placed = tokio::task::spawn_blocking(move || {
                let from = if ref_ {
                    Source::Ref
                } else {
                    Source::Bundle(&file)
                };
                place(&dir, &id2, &meta2, &from, left.as_ref())
            })
            .await
            .map_err(|e| Fail::new("io", e.to_string()))?;
            let _ = std::fs::remove_file(&bundle_file);
            match placed {
                Ok(p) if via == "snapshot" => {
                    let said = from_snapshot(&source_name, &meta, unix_now());
                    self.step(&hid, &said).await;
                    not_moved = Some(said);
                    p
                }
                // A snapshot this machine cannot check out (its base is not
                // here): the offline start, saying why.
                Err(f) if via == "snapshot" => {
                    let (root, id2, meta2, from) =
                        (root.clone(), id.clone(), meta.clone(), source_name.clone());
                    let (p, said) = tokio::task::spawn_blocking(move || {
                        place_offline(&root, &id2, &meta2, &from)
                    })
                    .await
                    .map_err(|e| Fail::new("io", e.to_string()))?;
                    let said = format!(
                        "the snapshot Cloud keeps did not apply here ({}); {said}",
                        f.message
                    );
                    self.step(&hid, &said).await;
                    not_moved = Some(said);
                    p
                }
                placed => placed?,
            }
        };
        self.step(&hid, "reading the log").await;
        let mut log = Vec::new();
        let mut after: Option<String> = None;
        loop {
            let q = after
                .as_ref()
                .map_or_else(String::new, |a| format!("&after={a}"));
            let page = self
                .api
                .get(&format!("/node/sessions/{id}/log?limit=1000{q}"))
                .await
                .map_err(|e| Fail::new("log", e.to_string()))?;
            for e in page["entries"].as_array().into_iter().flatten() {
                log.push(orrery_harness::session_store::outbox::Kept {
                    seq: e["seq"].as_i64().unwrap_or_default(),
                    kind: e["kind"].as_str().unwrap_or_default().to_owned(),
                    body: e["body"].clone(),
                });
            }
            match page["next"].as_object() {
                Some(n) => after = Some(format!("{},{}", n["epoch"], n["seq"])),
                None => break,
            }
        }
        let me = job["target"]["machine_id"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let by = job["requested_by"].as_str().unwrap_or("orrery").to_owned();
        let agent = meta["agent"].as_str().unwrap_or("default").to_owned();
        prepared.profile = meta["profile"].as_str().map(str::to_owned);
        let kernel = orrery_proto::SessionId::new().to_string();
        let store = self
            .dir
            .join("handoff-sessions")
            .join(format!("{id}-{epoch}"));
        std::fs::create_dir_all(&store).map_err(|e| Fail::new("io", e.to_string()))?;
        let entry = serde_json::to_vec(&orrery_session::entry::EntryKind::Handoff {
            from: source.clone(),
            to: me,
            by: by.clone(),
            epoch,
            via: via.clone(),
        })
        .map_err(|e| Fail::new("io", e.to_string()))?;
        {
            let (db, kernel, id, ws, agent) = (
                store.join("sessions.db"),
                kernel.clone(),
                id.clone(),
                prepared.workspace.display().to_string(),
                agent.clone(),
            );
            tokio::task::spawn_blocking(move || {
                orrery_harness::session_store::outbox::Outbox::import(
                    &db,
                    &kernel,
                    &id,
                    epoch,
                    &ws,
                    &agent,
                    &log,
                    Some(("handoff", &entry)),
                )
            })
            .await
            .map_err(|e| Fail::new("io", e.to_string()))?
            .map_err(|e| Fail::new("store", e.to_string()))?;
        }
        let now = unix_now();
        let record = HostRecord {
            id: id.clone(),
            kernel,
            prepared,
            agent,
            cwd: None,
            model: meta["model"].as_str().map(str::to_owned),
            store,
            started_ms: u64::try_from(now).unwrap_or_default() * 1000,
            last_activity: Some(now),
            ran: true,
            hibernated_at: Some(now),
        };
        let mut line = format!("Moved here from {source_name} by {by} at {}", clock(now));
        if let Some(said) = not_moved {
            line.push('\n');
            line.push_str(&said);
        }
        Ok((record, line))
    }
}

/// The line an offline source's session taken over from Cloud's snapshot
/// (`via = "snapshot"`, plan 13) shows: whose, and how old.
fn from_snapshot(source: &str, meta: &Value, now: i64) -> String {
    let age = now - meta["snapshot_at"].as_i64().unwrap_or(now);
    let ago = match age {
        a if a < 3600 => format!("{} min", a / 60),
        a if a < 2 * 86_400 => format!("{} h", a / 3600),
        a => format!("{} days", a / 86_400),
    };
    format!(
        "{source} was offline: starting from its workspace as snapshotted {ago} ago, kept in Cloud"
    )
}

/// An offline source's session, taken over (`via = "none"`, decision 0014
/// §6): its workspace did not move. The session's branch as it was last
/// pushed when the repository's remote has it, else the repository's base,
/// else an empty directory; and the line that says which. When Cloud keeps
/// a snapshot of it (a hibernated session's, plan 13) the job is `via =
/// "snapshot"` instead, and this is only the fallback.
fn place_offline(root: &Path, session: &str, meta: &Value, source: &str) -> (Prepared, String) {
    let not_moved = format!("workspace not moved: {source} was offline");
    let branch = branch_for(session);
    let named = meta["repo"].as_str().filter(|r| {
        !r.is_empty()
            && (crate::cmd::node_sessions::is_url(r) || Path::new(r).join(".git").exists())
    });
    if let Some(name) = named
        && let Ok(repo) = repo_dir(root, session, meta)
    {
        let ws = root.join("worktrees").join(session);
        let pushed = format!("refs/remotes/origin/{branch}");
        let (start, said) = if git(&repo, &["rev-parse", "--verify", "-q", &pushed]).is_ok() {
            (
                pushed,
                format!("{not_moved}; its last pushed state is on branch {branch}"),
            )
        } else if git(
            &repo,
            &["rev-parse", "--verify", "-q", "refs/remotes/origin/HEAD"],
        )
        .is_ok()
        {
            (
                "refs/remotes/origin/HEAD".to_owned(),
                format!(
                    "{not_moved} and nothing of it was pushed: starting from the default branch of {name}"
                ),
            )
        } else {
            (
                "HEAD".to_owned(),
                format!(
                    "{not_moved} and nothing of it was pushed: starting from the head of {name}"
                ),
            )
        };
        let made = !ws.exists()
            && std::fs::create_dir_all(root.join("worktrees")).is_ok()
            && git(
                &repo,
                &[
                    "worktree",
                    "add",
                    "-q",
                    "-f",
                    "-B",
                    &branch,
                    "--",
                    &ws.display().to_string(),
                    &start,
                ],
            )
            .is_ok();
        if made {
            let prepared = Prepared {
                workspace: ws.clone(),
                source: Some(repo),
                repo: Some(orrery_transport::node::RepoInfo {
                    repo: name.to_owned(),
                    branch,
                    workspace: ws.display().to_string(),
                }),
                made: true,
                profile: None,
                cwd: None,
            };
            return (prepared, said);
        }
    }
    let dir = root.join("scratch").join(session);
    let _ = std::fs::create_dir_all(&dir);
    let _ = git(&dir, &["init", "-q"]);
    let said = format!(
        "{not_moved}, and its repository is not known here: starting in an empty workspace ({})",
        dir.display()
    );
    (
        Prepared {
            workspace: dir,
            made: true,
            ..Prepared::default()
        },
        said,
    )
}

/// Start the handoffs of a joined node: [`node`] answers from now on, and
/// Cloud's jobs for this machine run until the task is aborted.
pub fn spawn(
    cloud_url: &str,
    token: Arc<Mutex<String>>,
    dir: PathBuf,
    sessions: Arc<Sessions>,
) -> tokio::task::JoinHandle<()> {
    let host = HOST.get().cloned();
    // The worktrees this node left: kept for the move back, removed after
    // `node.retain_days` (`ORRERY_NODE_RETAIN_SECS`, `ORRERY_NODE_SWEEP_SECS`
    // in tests, as the host sweep reads them).
    let secs = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<i64>().ok());
    let limit = secs("ORRERY_NODE_RETAIN_SECS").unwrap_or_else(|| {
        let days = host
            .as_ref()
            .map_or(orrery_config::node::DEFAULT_RETAIN_DAYS, |h| {
                h.retain_days()
            });
        i64::try_from(days)
            .unwrap_or(i64::MAX / 86_400)
            .saturating_mul(86_400)
    });
    let every =
        Duration::from_secs(secs("ORRERY_NODE_SWEEP_SECS").map_or(3600, |s| s.unsigned_abs()));
    let node = Arc::new(Node::new(Api::new(cloud_url, token), dir, sessions, host));
    let _ = NODE.set(Arc::clone(&node));
    tokio::spawn(async move {
        let mut swept: Option<Instant> = None;
        loop {
            if swept.is_none_or(|t| t.elapsed() >= every) {
                swept = Some(Instant::now());
                let dir = node.dir.clone();
                let _ =
                    tokio::task::spawn_blocking(move || sweep_left(&dir, limit, unix_now())).await;
            }
            node.tick().await;
            tokio::time::sleep(TICK).await;
        }
    })
}

// ------------------------------------------------------------- `orrery handoff`

/// `orrery handoff <session> --to <machine> [--include-untracked |
/// --skip-untracked] [--json]`: ask Cloud with this terminal's sign-in, then
/// follow the move until it is done or failed. `--json` prints each step as
/// a line `{"step": …}` and the job last.
pub fn command(
    cli: &orrery_cli_core::args::Cli,
    session: &str,
    to: &str,
    untracked: Option<Untracked>,
) -> ! {
    use orrery_cli_core::exit::{Exit, fail_with};
    use orrery_cli_core::style::Report;
    let Some(login) = crate::cmd::cloud::client_login() else {
        fail_with(
            Exit::Usage,
            &Report::failure("not signed in to Orrery Cloud")
                .step("sign in", "orrery login https://<relay>"),
        )
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| {
            orrery_cli_core::exit::fail(Exit::Kernel, format!("could not start a runtime: {e}"))
        });
    let api = Api::new(&login.cloud_url, Arc::new(Mutex::new(login.token.clone())));
    let json_out = cli.json;
    let outcome: Result<Value, (Exit, Value)> = runtime.block_on(async move {
        let path = format!("/sessions/{session}/handoff");
        let body =
            json!({ "to": to, "untracked": untracked.map(Untracked::as_str), "client": "orrery" });
        let job = api.post(&path, &body).await.map_err(|e| {
            let exit = if e.status == 401 || e.status == 0 {
                Exit::Kernel
            } else {
                Exit::Usage
            };
            (exit, json!({ "error": e.code, "message": e.message }))
        })?;
        let mut said = String::new();
        let mut last = job;
        loop {
            if let Some(step) = last["step"].as_str()
                && step != said
            {
                said = step.to_owned();
                if json_out {
                    println!("{}", json!({ "step": step }));
                } else {
                    eprintln!("  {step}");
                }
            }
            match last["state"].as_str() {
                Some("done") => return Ok(last),
                Some("failed") => return Err((Exit::Kernel, last)),
                _ => {}
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
            if let Ok(j) = api.get(&path).await {
                last = j;
            }
        }
    });
    match outcome {
        Ok(job) => {
            if json_out {
                println!("{job}");
            } else {
                Report::success(format!(
                    "moved to {}: `orrery attach {}/{}`",
                    job["target"]["name"].as_str().unwrap_or("?"),
                    job["target"]["name"].as_str().unwrap_or("?"),
                    session
                ))
                .eprint();
            }
            Exit::Ok.exit()
        }
        Err((exit, job)) => {
            if json_out {
                println!("{job}");
                exit.exit()
            }
            let why = job["error"]
                .as_str()
                .or(job["message"].as_str())
                .unwrap_or("the move failed");
            let mut report = Report::failure(format!("not moved: {why}"));
            for f in job["detail"]["files"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                report = report.note(f.to_owned());
            }
            if job["code"] == "untracked_ask" {
                report = report
                    .step(
                        "move them too",
                        format!("orrery handoff {session} --to {to} --include-untracked"),
                    )
                    .step(
                        "leave them here",
                        format!("orrery handoff {session} --to {to} --skip-untracked"),
                    );
            }
            fail_with(exit, &report)
        }
    }
}

#[cfg(test)]
mod tests;
