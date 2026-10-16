//! The sessions a node starts on request (platform plan 07, harness decision
//! 0046): on a repository (`sessions.new { repo }`), in a container when the
//! node says so (`[node] sessions = "container"`), with the workspace's live
//! changes on the wire (`orrery.session.changes`).
//!
//! # A session on a repository
//!
//! `repo` is a git URL or a path on the machine. A URL is cloned once under
//! `<workspaces>/repos/` and fetched on the next session; a path is used where
//! it is. Either way the session gets a worktree of its own,
//! `<workspaces>/worktrees/<session>`, on the branch `agent/<session>`, from
//! `branch` (or the repository's default) — as the ADE does. Ending the
//! session (`sessions.end`) removes the worktree and its branch unless
//! `[node] keep_workspace = true`.
//!
//! # A session in a container
//!
//! [`Containers`] starts one Docker container per session from the universal
//! image (`orrery-runner`), runs the repository's setup, then `orrery serve`
//! **inside** it from the node's own binary mounted read-only at
//! `/opt/orrery`, and bridges that serve's frames into a hub on the node: a
//! client attached to the node sees one session as usual, consent and
//! late-join included. A setup that fails seeds the first turn with a brief
//! to fix the environment and propose `.orrery/environment.toml`. Idle for
//! `[node] idle_minutes`, the container hibernates; the next message resumes
//! it.
//!
//! # What a container session is told (security review H2)
//!
//! Never the node's whole `config.toml`. Each time its `serve` starts, the
//! node renders a configuration for that session alone
//! ([`render_session_config`]): the provider in use (`[provider]`, or
//! `[providers] default` and the ones `--provider` names), and every other
//! table but `[cloud]` and `[node]`. No other provider's table reaches the
//! container. Each key the rendered file keeps is taken out of it and handed
//! to the `serve` process as an environment variable, the file saying only
//! `apiKey = "$ORRERY_KEY_…"` (decision 0003's secret rule). The file is
//! written owner-only to the container user's `~/.orrery/config.toml` when
//! `serve` starts, after the setup's cache commit, and holds no secret.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use orrery_config::node::NodeSettings;
use orrery_config::session::SessionSettings;
use orrery_proto::{ReqId, Request, SessionId, UserInput};
use orrery_runner::{Container, Runner, RunnerConfig};
use orrery_transport::listener::ControlHandler;
use orrery_transport::node::{NewSession, NodeSession, RepoInfo, Sessions};
use orrery_transport::{Hub, TransportError};
use serde::{Deserialize, Serialize};

use super::node_limits::{self, Action, Diagnosis};

/// The port `orrery serve` listens on inside a session container.
pub const SERVE_PORT: u16 = 7700;

/// Where the node's binary is mounted in a session container.
pub const BINARY_DIR: &str = "/opt/orrery";

/// The variable a session's rendered configuration rides into its container
/// on; `serve`'s shell line writes it to `~/.orrery/config.toml` (0600) and
/// unsets it. It holds no secret ([`render_session_config`]).
pub const SESSION_CONFIG_ENV: &str = "ORRERY_SESSION_CONFIG";

/// The prefix of the variables a session's provider keys ride on.
pub const KEY_ENV_PREFIX: &str = "ORRERY_KEY_";

/// Where a fixture stream the node was started with is mounted.
pub const FIXTURE_DIR: &str = "/opt/orrery-fixture";

/// The `CUSTOM` event a container session's setup is reported under.
pub const SETUP_EVENT: &str = "orrery.session.setup";

/// How long the node waits for the `serve` in a container to answer.
const SERVE_WAIT: Duration = Duration::from_secs(60);

/// PIDs kept free before the node execs into a container: a `sh -lc` and
/// what it runs, with room for the session's own next fork.
const PIDS_MARGIN: u64 = 4;

// ------------------------------------------------------------- workspaces

/// The directory a session works in, and how it was made.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prepared {
    /// The session's workspace.
    pub workspace: PathBuf,
    /// The repository it is a worktree of, when it is one.
    pub source: Option<PathBuf>,
    /// What `sessions.new` is answered with.
    pub repo: Option<RepoInfo>,
    /// Whether the node made the directory (and may remove it).
    pub made: bool,
}

fn git(cwd: Option<&Path>, args: &[&str]) -> Result<String, String> {
    let mut cmd = orrery_ext_api::proc::command("git");
    if let Some(dir) = cwd {
        cmd.arg("-C").arg(dir);
    }
    let out = cmd
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| format!("could not run git ({e}); install git on this machine"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        Err(format!(
            "`git {}` failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// A git URL rather than a path.
#[must_use]
pub fn is_url(repo: &str) -> bool {
    repo.contains("://") || (repo.starts_with("git@") && repo.contains(':'))
}

/// `repo` from `sessions.new`, checked before git sees it (security review
/// L3): an `https://` or `ssh://` URL, `git@host:path`, or an absolute path
/// on this machine. Never an option (a leading `-`), a control character, or
/// another transport (`file://`, `ext::`, `http://`, `git://`).
///
/// # Errors
///
/// What is wrong with it, naming the field.
pub fn check_repo(repo: &str) -> Result<(), String> {
    let refuse = |why: &str| {
        Err(format!(
            "`repo` refused: {why} (got `{}`); name an https:// or ssh:// URL, git@host:path, or an absolute path on the machine",
            repo.escape_default()
        ))
    };
    if repo.starts_with('-') {
        return refuse("it starts with `-`, which git would read as an option");
    }
    if repo.chars().any(char::is_control) {
        return refuse("it holds a control character");
    }
    if repo.contains("::") {
        return refuse("a git remote helper (`<transport>::`) is not allowed");
    }
    if let Some((scheme, rest)) = repo.split_once("://") {
        if !matches!(scheme.to_ascii_lowercase().as_str(), "https" | "ssh") {
            return refuse(&format!("the scheme `{scheme}://` is not allowed"));
        }
        if rest.is_empty() || rest.starts_with('-') || rest.starts_with('/') {
            return refuse("the URL names no host");
        }
        return Ok(());
    }
    if let Some(rest) = repo.strip_prefix("git@") {
        let host = rest.split(':').next().unwrap_or("");
        if host.is_empty() || host.starts_with('-') || host.contains('/') || !rest.contains(':') {
            return refuse("`git@host:path` needs a host and a path");
        }
        return Ok(());
    }
    if !Path::new(repo).is_absolute() {
        return refuse("a path must be absolute");
    }
    Ok(())
}

/// `branch` from `sessions.new`, checked as `git check-ref-format --branch`
/// would (security review L3), so it can never be read as an option.
///
/// # Errors
///
/// What is wrong with it, naming the field.
pub fn check_branch(branch: &str) -> Result<(), String> {
    let refuse = |why: &str| {
        Err(format!(
            "`branch` refused: {why} (got `{}`); name a branch such as `main` or `feature/x`",
            branch.escape_default()
        ))
    };
    if branch.is_empty() {
        return refuse("it is empty");
    }
    if branch.len() > 255 {
        return refuse("it is longer than 255 bytes");
    }
    if branch.starts_with('-') {
        return refuse("it starts with `-`, which git would read as an option");
    }
    if branch == "@" {
        return refuse("it names no branch");
    }
    if branch
        .chars()
        .any(|c| c.is_control() || matches!(c, ' ' | '~' | '^' | ':' | '?' | '*' | '[' | '\\'))
    {
        return refuse("it holds a space, a control character or one of `~ ^ : ? * [ \\`");
    }
    if branch.contains("..") || branch.contains("@{") || branch.contains("//") {
        return refuse("it holds `..`, `@{` or `//`");
    }
    if branch.starts_with('/') || branch.ends_with('/') || branch.ends_with('.') {
        return refuse("it starts or ends with `/`, or ends with `.`");
    }
    if branch
        .split('/')
        .any(|part| part.starts_with('.') || part.ends_with(".lock"))
    {
        return refuse("a part starts with `.` or ends with `.lock`");
    }
    Ok(())
}

/// `https://github.com/o/r.git` → `r-<hash>`: one clone per URL.
#[must_use]
pub fn clone_dir_name(url: &str) -> String {
    let name = url
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .unwrap_or("repo")
        .trim_end_matches(".git");
    let name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in url.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!(
        "{}-{:08x}",
        if name.is_empty() { "repo" } else { &name },
        hash as u32
    )
}

/// The id `sessions.new` asked for, checked: it must be a session id, and
/// a fresh one.
///
/// # Errors
///
/// It is not a session id.
pub fn chosen_id(spec: &NewSession) -> Result<Option<String>, String> {
    spec.session
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.parse::<SessionId>()
                .map(|id| id.to_string())
                .map_err(|_| format!("`{s}` is not a session id (a UUID)"))
        })
        .transpose()
}

/// The branch a session works on.
#[must_use]
pub fn branch_for(session: &str) -> String {
    format!("agent/{session}")
}

/// Make the session's workspace (module docs): `tag` names the worktree and
/// its branch; `fallback` is the workspace when no repository is named, or
/// `None` to make an empty one of its own (a container node's sessions do not
/// share the node's directory).
///
/// # Errors
///
/// What git said, and what to do.
pub fn prepare(
    spec: &NewSession,
    root: &Path,
    tag: &str,
    fallback: Option<&Path>,
) -> Result<Prepared, String> {
    prepare_as(spec, root, tag, fallback, false)
}

/// [`prepare`], choosing a worktree or a clone of its own. A container
/// session gets a **clone** (`git clone --local`, objects hard-linked): a
/// worktree's `.git` names the host's path to its repository, which does not
/// exist inside the container, and git there would not work.
///
/// # Errors
///
/// As [`prepare`].
pub fn prepare_as(
    spec: &NewSession,
    root: &Path,
    tag: &str,
    fallback: Option<&Path>,
    clone: bool,
) -> Result<Prepared, String> {
    let Some(repo) = spec
        .repo
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    else {
        if let Some(dir) = fallback {
            return Ok(Prepared {
                workspace: dir.to_path_buf(),
                ..Prepared::default()
            });
        }
        let dir = root.join("scratch").join(tag);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        git(Some(&dir), &["init", "-q"])?;
        return Ok(Prepared {
            workspace: dir,
            made: true,
            ..Prepared::default()
        });
    };
    check_repo(repo)?;
    if let Some(branch) = spec.branch.as_deref() {
        check_branch(branch)?;
    }
    let (source, base) = source_for(spec, repo, root)?;
    if clone {
        return clone_for(repo, &source, spec.branch.as_deref(), root, tag);
    }
    let workspace = root.join("worktrees").join(tag);
    std::fs::create_dir_all(root.join("worktrees"))
        .map_err(|e| format!("{}: {e}", root.display()))?;
    let branch = branch_for(tag);
    let had_branch = has_branch(&source, &branch);
    let had_dir = workspace.exists();
    if let Err(e) = git(
        Some(&source),
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            &branch,
            "--",
            &workspace.display().to_string(),
            &base,
        ],
    ) {
        // git makes the branch before the checkout: a failed checkout (a path
        // too long, a hook) left `agent/<tag>` and a half-made worktree behind.
        undo_worktree(&source, &workspace, &branch, had_branch, had_dir);
        return Err(why_not_made(&e, &base, &workspace));
    }
    Ok(Prepared {
        repo: Some(RepoInfo {
            repo: repo.to_owned(),
            branch,
            workspace: workspace.display().to_string(),
        }),
        workspace,
        source: Some(source),
        made: true,
    })
}

/// The repository a session on `repo` comes from, and where its branch
/// starts: a URL cloned (or fetched) under `<root>/repos/`, a path checked to
/// be the top of a repository.
fn source_for(spec: &NewSession, repo: &str, root: &Path) -> Result<(PathBuf, String), String> {
    Ok(if is_url(repo) {
        let dir = root.join("repos").join(clone_dir_name(repo));
        if dir.join(".git").exists() {
            git(Some(&dir), &["fetch", "--prune", "-q", "origin"])?;
        } else {
            std::fs::create_dir_all(root.join("repos"))
                .map_err(|e| format!("{}: {e}", root.display()))?;
            git(None, &["clone", "-q", "--", repo, &dir.display().to_string()]).map_err(|e| {
                format!("{e}\n  is the URL right, and can this machine reach it? A private repository needs the machine's git credentials")
            })?;
        }
        let base = match spec.branch.as_deref() {
            Some(b) => format!("origin/{b}"),
            None => "origin/HEAD".to_owned(),
        };
        (dir, base)
    } else {
        let dir = PathBuf::from(repo);
        if !dir.is_dir() {
            return Err(format!(
                "`{repo}` is neither a git URL nor a directory on this machine"
            ));
        }
        let top = git(Some(&dir), &["rev-parse", "--show-toplevel"]).map_err(|_| {
            format!("`{repo}` is not a git repository: `git init` it, or name a URL")
        })?;
        // git looks upward: a directory inside another repository (or one
        // whose own `.git` is broken) would give a worktree of the one above.
        let same = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        if !same(&dir, Path::new(&top)) {
            return Err(format!(
                "`{repo}` is not the top of a git repository: git finds `{top}` above it. Name that, or `git init` `{repo}`"
            ));
        }
        (
            dir,
            spec.branch.clone().unwrap_or_else(|| "HEAD".to_owned()),
        )
    })
}

/// `session.worktree = false` (harness decision 0051): the session works in
/// the repository named, **in place** — a path where it is, a URL in the
/// node's clone of it — on whatever is checked out. No worktree, no branch
/// made or switched, and ending the session removes nothing. With no
/// repository named, as [`prepare`] (the node's own workspace).
///
/// # Errors
///
/// As [`prepare`], and a `branch` that is not the one checked out there.
pub fn prepare_in_place(
    spec: &NewSession,
    root: &Path,
    tag: &str,
    fallback: Option<&Path>,
) -> Result<Prepared, String> {
    let Some(repo) = spec
        .repo
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    else {
        return prepare(spec, root, tag, fallback);
    };
    check_repo(repo)?;
    if let Some(branch) = spec.branch.as_deref() {
        check_branch(branch)?;
    }
    let (source, _) = source_for(spec, repo, root)?;
    let current = git(Some(&source), &["rev-parse", "--abbrev-ref", "HEAD"])?;
    if let Some(branch) = spec
        .branch
        .as_deref()
        .map(str::trim)
        .filter(|b| !b.is_empty())
        && branch != current
    {
        return Err(format!(
            "`session.worktree = false` works in `{repo}` as it is, on `{current}`; it does not switch branches: check out `{branch}` there, leave `branch` out, or set `session.worktree = true` for a worktree of its own"
        ));
    }
    Ok(Prepared {
        repo: Some(RepoInfo {
            repo: repo.to_owned(),
            branch: current,
            workspace: source.display().to_string(),
        }),
        workspace: source,
        source: None,
        made: false,
    })
}

fn has_branch(source: &Path, branch: &str) -> bool {
    git(
        Some(source),
        &[
            "rev-parse",
            "-q",
            "--verify",
            &format!("refs/heads/{branch}"),
        ],
    )
    .is_ok()
}

/// Take back what a failed `git worktree add -b` left: the worktree (its
/// directory and git's record of it) and the branch, each only when it was
/// not there before.
fn undo_worktree(source: &Path, workspace: &Path, branch: &str, had_branch: bool, had_dir: bool) {
    if !had_dir {
        let ws = workspace.display().to_string();
        let _ = git(Some(source), &["worktree", "remove", "--force", "--", &ws]);
        let _ = std::fs::remove_dir_all(workspace);
        let _ = git(Some(source), &["worktree", "prune"]);
    }
    if !had_branch && has_branch(source, branch) {
        let _ = git(Some(source), &["branch", "-D", "--", branch]);
    }
}

/// Why git could not make a session's worktree or checkout, with the fix.
/// A path past Windows' 260-character limit fails as "Filename too long"
/// (found deploying: it was reported as a missing branch).
fn why_not_made(git_said: &str, base: &str, workspace: &Path) -> String {
    let lower = git_said.to_ascii_lowercase();
    if lower.contains("filename too long")
        || lower.contains("file name too long")
        || lower.contains("path too long")
        || lower.contains("' too big")
    {
        return format!(
            "{git_said}\n  the path is too long for this system: {} ({} characters, and the repository's own paths go below it)\n  fix: a shorter workspace root (`node.workspaces = \"C:/o\"`), or allow long paths (`git config --global core.longpaths true`, and on Windows the `LongPathsEnabled` setting)",
            workspace.display(),
            workspace.display().to_string().chars().count()
        );
    }
    format!("{git_said}\n  does the branch `{base}` exist?")
}

/// A clone of its own for a container session, on `agent/<tag>` from
/// `branch` (or the default). Its `origin` is the URL the person named, so a
/// push goes where they expect; for a path, the path.
fn clone_for(
    repo: &str,
    source: &Path,
    branch: Option<&str>,
    root: &Path,
    tag: &str,
) -> Result<Prepared, String> {
    let workspace = root.join("clones").join(tag);
    std::fs::create_dir_all(root.join("clones")).map_err(|e| format!("{}: {e}", root.display()))?;
    let ws = workspace.display().to_string();
    git(
        None,
        &[
            "clone",
            "-q",
            "--local",
            "--",
            &source.display().to_string(),
            &ws,
        ],
    )
    .map_err(|e| why_not_made(&e, "HEAD", &workspace))?;
    if is_url(repo) {
        // The mirror's own remote branches, so any upstream branch can be
        // the base; then the URL, so a push goes upstream.
        git(
            Some(&workspace),
            &[
                "fetch",
                "-q",
                "--",
                &source.display().to_string(),
                "+refs/remotes/origin/*:refs/remotes/origin/*",
            ],
        )?;
        git(
            Some(&workspace),
            &["remote", "set-url", "--", "origin", repo],
        )?;
    }
    let base = branch.map_or_else(|| "origin/HEAD".to_owned(), |b| format!("origin/{b}"));
    let name = branch_for(tag);
    if let Err(e) = git(
        Some(&workspace),
        &["checkout", "-q", "-b", &name, &base, "--"],
    ) {
        let _ = std::fs::remove_dir_all(&workspace);
        return Err(why_not_made(&e, &base, &workspace));
    }
    Ok(Prepared {
        repo: Some(RepoInfo {
            repo: repo.to_owned(),
            branch: name,
            workspace: ws,
        }),
        workspace,
        source: None,
        made: true,
    })
}

impl Prepared {
    /// The session's id is known now: its branch is `agent/<id>`.
    pub fn rename(&mut self, tag: &str, id: &str) {
        let (Some(repo), Some(_)) = (self.repo.as_mut(), self.source.as_ref()) else {
            return;
        };
        if tag == id {
            return;
        }
        let to = branch_for(id);
        if git(
            Some(&self.workspace),
            &["branch", "-m", "--", &branch_for(tag), &to],
        )
        .is_ok()
        {
            repo.branch = to;
        }
    }

    /// Remove what the node made for the session: the worktree and its
    /// branch, or the scratch directory.
    pub fn remove(&self) {
        if !self.made {
            return;
        }
        match (&self.source, &self.repo) {
            (Some(source), Some(repo)) => {
                let _ = git(
                    Some(source),
                    &[
                        "worktree",
                        "remove",
                        "--force",
                        "--",
                        &self.workspace.display().to_string(),
                    ],
                );
                let _ = git(Some(source), &["branch", "-D", "--", &repo.branch]);
            }
            _ => {
                let _ = std::fs::remove_dir_all(&self.workspace);
            }
        }
    }
}

// --------------------------------------------------------------- changes

/// Watch `workspace` and publish its change set on `hub` as
/// `orrery.session.changes` (decision 0046 §2). `None` when it is not a git
/// repository (counts are against the index) or cannot be watched.
///
/// The set starts from the workspace as it is: a session resumed (or
/// re-attached after a node restart) on a worktree that holds work publishes
/// it at once.
///
/// Once the session's own `git.push` (or `git.pr`) succeeds, the event says
/// so (`pushed: {branch, pr_url?}`): published at once with the last change
/// set, and carried by every later one. The person's own commit and push
/// (decision 0051) reach it through [`after_person_action`].
#[must_use]
pub fn watch_changes(workspace: &Path, hub: &Hub) -> Option<orrery_runner::Watch> {
    if !workspace.join(".git").exists() {
        return None;
    }
    let pushed: Arc<Mutex<Option<orrery_proto::Pushed>>> = Arc::default();
    let last: Arc<Mutex<orrery_proto::SessionChanges>> = Arc::default();
    hub.tap(push_tap(
        workspace.to_path_buf(),
        hub.clone(),
        Arc::clone(&pushed),
        Arc::clone(&last),
    ));
    let live = Live {
        workspace: workspace.to_path_buf(),
        hub: hub.clone(),
        pushed: Arc::clone(&pushed),
        last: Arc::clone(&last),
        rescan: None,
    };
    let hub = hub.clone();
    match orrery_runner::watch::watch(workspace, orrery_runner::watch::DEBOUNCE, move |batch| {
        let mut changes = batch.to_changes();
        changes.pushed.clone_from(&pushed.lock().expect("pushed"));
        last.lock().expect("last").clone_from(&changes);
        hub.publish_agui(vec![orrery_agui::changes_event(&changes)]);
    }) {
        Ok(watch) => {
            let live = Live {
                rescan: Some(watch.rescanner()),
                ..live
            };
            let mut all = live_changes().lock().expect("live changes");
            all.retain(Live::alive);
            all.push(live);
            Some(watch)
        }
        Err(e) => {
            tracing::warn!(error = %e, workspace = %workspace.display(), "live changes are off for this session");
            None
        }
    }
}

/// One watched workspace, for what the person does in it.
struct Live {
    workspace: PathBuf,
    hub: Hub,
    pushed: Arc<Mutex<Option<orrery_proto::Pushed>>>,
    last: Arc<Mutex<orrery_proto::SessionChanges>>,
    rescan: Option<orrery_runner::watch::Rescan>,
}

impl Live {
    /// Whether its watch still runs (a dead one is dropped from the list).
    fn alive(&self) -> bool {
        self.rescan.as_ref().is_some_and(|r| r.alive())
    }
}

/// Every watched workspace in this process.
fn live_changes() -> &'static Mutex<Vec<Live>> {
    static LIVE: OnceLock<Mutex<Vec<Live>>> = OnceLock::new();
    LIVE.get_or_init(Mutex::default)
}

/// The person's own `workspace.commit` or `workspace.push` succeeded in
/// `workspace` (decision 0051): what no file event shows reaches the live
/// changes. A commit reads the workspace whole again (it moved only `.git`,
/// and a worktree's `.git` is a file pointing elsewhere); a push says
/// `pushed` with the branch, published at once with the set. `answer` is
/// what the request answered: a push the remote refused (`ok: false`) is not
/// a push.
pub fn after_person_action(
    workspace: &Path,
    request: &orrery_proto::WorkspaceRequest,
    answer: &serde_json::Value,
) {
    let all = live_changes().lock().expect("live changes");
    for live in all.iter().filter(|l| l.workspace == workspace) {
        match request {
            orrery_proto::WorkspaceRequest::Commit { .. } => {
                if let Some(r) = &live.rescan {
                    let _ = r.request();
                }
            }
            orrery_proto::WorkspaceRequest::Push { .. }
                if answer.get("ok").and_then(serde_json::Value::as_bool) == Some(true) =>
            {
                mark_pushed(&live.workspace, &live.hub, &live.pushed, &live.last, None);
            }
            _ => {}
        }
    }
}

/// Record a push of the workspace's current branch (`pr_url` when `git.pr`
/// opened one, else the last one known) and publish the last set with it.
fn mark_pushed(
    workspace: &Path,
    hub: &Hub,
    pushed: &Mutex<Option<orrery_proto::Pushed>>,
    last: &Mutex<orrery_proto::SessionChanges>,
    pr_url: Option<String>,
) {
    let branch = orrery_ext_api::proc::command("git")
        .arg("-C")
        .arg(workspace)
        .args(["symbolic-ref", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let now = {
        let mut held = pushed.lock().expect("pushed");
        let pr_url = pr_url.or_else(|| held.as_ref().and_then(|p| p.pr_url.clone()));
        let next = orrery_proto::Pushed { branch, pr_url };
        held.replace(next.clone());
        next
    };
    let mut changes = last.lock().expect("last").clone();
    changes.pushed = Some(now);
    hub.publish_agui(vec![orrery_agui::changes_event(&changes)]);
}

/// A `git.push` or `git.pr` tool call, by its name on the wire.
fn push_verb(tool: &str) -> Option<&'static str> {
    let verb = tool.rsplit(['.', '_', ':', '/']).next()?;
    let git = tool.to_ascii_lowercase().contains("git");
    match verb {
        "push" if git => Some("push"),
        "pr" if git => Some("pr"),
        _ => None,
    }
}

/// The first `https://` URL in a tool's result: the pull request `git.pr` opened.
fn first_url(text: &str) -> Option<String> {
    let at = text.find("https://")?;
    let url: String = text[at..]
        .chars()
        .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | ')' | '>' | ']' | ','))
        .collect();
    // A sentence's full stop or colon is not part of the link.
    let url = url.trim_end_matches(['.', ':', ';', '!', '?']).to_owned();
    (url.len() > "https://".len()).then_some(url)
}

/// Sees the session's `git.push` / `git.pr` succeed and publishes the change
/// set again with `pushed`.
fn push_tap(
    workspace: PathBuf,
    hub: Hub,
    pushed: Arc<Mutex<Option<orrery_proto::Pushed>>>,
    last: Arc<Mutex<orrery_proto::SessionChanges>>,
) -> orrery_transport::Tap {
    let calls: Mutex<std::collections::HashMap<String, &'static str>> = Mutex::default();
    Arc::new(move |event: &orrery_agui::AguiEvent| match event {
        orrery_agui::AguiEvent::ToolCallStart {
            tool_call_id,
            tool_call_name,
            ..
        } => {
            if let Some(verb) = push_verb(tool_call_name) {
                calls
                    .lock()
                    .expect("calls")
                    .insert(tool_call_id.clone(), verb);
            }
        }
        orrery_agui::AguiEvent::ToolCallResult {
            tool_call_id,
            content,
            outcome,
            ..
        } => {
            let Some(verb) = calls.lock().expect("calls").remove(tool_call_id) else {
                return;
            };
            let ok = outcome
                .as_ref()
                .is_none_or(|o| o.get("t").and_then(serde_json::Value::as_str) == Some("ok"));
            if !ok {
                return;
            }
            let pr_url = if verb == "pr" {
                first_url(content)
            } else {
                None
            };
            mark_pushed(&workspace, &hub, &pushed, &last, pr_url);
        }
        _ => {}
    })
}

// ------------------------------------------------------------ containers

/// What a node remembers about a container session, so a restart finds it
/// again (`~/.orrery/node/sessions.json`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Remembered {
    /// Its id, on the node and in the container's labels.
    pub id: String,
    /// The id the `serve` inside gave it.
    pub inner: Option<String>,
    /// Its workspace.
    pub prepared: Prepared,
    /// When it hibernated (Unix seconds), for `node.retain_days`.
    #[serde(default)]
    pub hibernated_at: Option<i64>,
}

/// Every container session a node holds, and how to start one.
pub struct Containers {
    settings: NodeSettings,
    runner: Runner,
    rt: Arc<tokio::runtime::Runtime>,
    registry: PathBuf,
    /// `~/.orrery/node/setup/<session>.jsonl`: every `orrery.session.setup`
    /// event, so a client joining after setup (past the ring, or after the
    /// node restarted) still sees how its environment was made.
    setup_dir: PathBuf,
    workspaces: PathBuf,
    /// The node's own `--provider` flags, rewritten for inside the container.
    serve_args: Vec<String>,
    held: Mutex<Vec<Arc<Boxed>>>,
    /// `[session]`: the defaults every container session starts with.
    session: SessionSettings,
    /// The machine's memory as Docker sees it, when it said.
    machine_ram: Option<u64>,
    /// [`orrery_runner::Limits::from_config`] of `[node]`, `[session]` and the machine.
    base: orrery_runner::Limits,
    /// The node's session table, so the sweep can end a session.
    table: OnceLock<Weak<Sessions>>,
    /// The instance's free disk, in percent, at its last reading.
    disk_free: Mutex<Option<u8>>,
    /// The instance-disk step last acted on ([`node_limits::instance_disk`]).
    disk_level: AtomicU8,
}

/// Why a container node cannot run: said once, at start.
///
/// # Errors
///
/// Docker is not reachable, or there is no Linux `orrery` to mount.
#[allow(clippy::too_many_lines)]
pub fn containers(
    settings: &NodeSettings,
    session: &SessionSettings,
    node_dir: &Path,
    providers: &[String],
    labels: std::collections::BTreeMap<String, String>,
) -> Result<Arc<Containers>, String> {
    let binary = match &settings.orrery_binary {
        Some(path) => path.clone(),
        None if cfg!(target_os = "linux") => {
            std::env::current_exe().map_err(|e| format!("where is this binary? {e}"))?
        }
        None => {
            return Err(
                "a container node mounts a Linux `orrery` into each session, and this machine is not Linux: set `node.orrery_binary` to one".to_owned(),
            );
        }
    };
    if !binary.is_file() {
        return Err(format!(
            "`node.orrery_binary` = {} is not a file",
            binary.display()
        ));
    }
    let bin_dir = node_dir.join("bin");
    std::fs::create_dir_all(&bin_dir).map_err(|e| format!("{}: {e}", bin_dir.display()))?;
    // A directory holding only the binary, named `orrery`: what is mounted.
    let mounted = bin_dir.join("orrery");
    if binary != mounted {
        std::fs::copy(&binary, &mounted)
            .map_err(|e| format!("could not stage {}: {e}", binary.display()))?;
    }
    let mut mounts = vec![orrery_runner::ExtraMount {
        source: bin_dir,
        target: BINARY_DIR.to_owned(),
        read_only: true,
    }];
    // No configuration is mounted: each session's is rendered when its
    // `serve` starts ([`render_session_config`], security review H2), so the
    // cloud's keys reach it as they change and no other provider's do.
    // What an older node left on disk (the whole decrypted file) goes.
    let _ = std::fs::remove_dir_all(node_dir.join("session-config"));
    let mut serve_args = Vec::new();
    let mut fixture_dirs: Vec<PathBuf> = Vec::new();
    for p in providers {
        if let Some(path) = p.strip_prefix("fixture:").map(PathBuf::from)
            && let (Some(dir), Some(name)) = (path.parent(), path.file_name())
        {
            // Each directory of streams mounted once, as `<FIXTURE_DIR>/<n>`:
            // a node given fixtures from two directories (found running the
            // stack) must not lose the second.
            let n = match fixture_dirs.iter().position(|d| d == dir) {
                Some(n) => n,
                None => {
                    fixture_dirs.push(dir.to_path_buf());
                    mounts.push(orrery_runner::ExtraMount {
                        source: dir.to_path_buf(),
                        target: fixture_mount(fixture_dirs.len() - 1),
                        read_only: true,
                    });
                    fixture_dirs.len() - 1
                }
            };
            serve_args.push("--provider".to_owned());
            serve_args.push(format!(
                "fixture:{}/{}",
                fixture_mount(n),
                name.to_string_lossy()
            ));
        } else {
            serve_args.push("--provider".to_owned());
            serve_args.push(p.clone());
        }
    }
    let mut cfg = RunnerConfig {
        cache_root: node_dir.join("caches"),
        mounts,
        publish: vec![SERVE_PORT],
        labels,
        ..RunnerConfig::default()
    };
    if let Some(image) = &settings.image {
        cfg.image.clone_from(image);
    }
    let runner = Runner::connect(cfg).map_err(|e| {
        format!("{e}\n  a container node needs Docker: is it installed and running?")
    })?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("orrery-containers")
        .enable_all()
        .build()
        .map_err(|e| format!("could not start a runtime: {e}"))?;
    rt.block_on(runner.ping()).map_err(|e| {
        format!("Docker does not answer ({e}); start it, or set `node.sessions = \"host\"`")
    })?;
    let workspaces = settings
        .workspaces
        .clone()
        .unwrap_or_else(|| node_dir.join("workspaces"));
    // Decision 0009: every session's limits from `[node]`, `[session]` and
    // the machine's memory. Keys that cannot work stop the node here.
    let machine_ram = rt.block_on(runner.machine_memory()).ok().flatten();
    let base = orrery_runner::Limits::from_config(settings, session, machine_ram)?;
    tracing::info!(
        memory = base.memory_bytes,
        cpus = base.nano_cpus,
        pids = base.pids,
        max_sessions = settings.max_sessions_on(machine_ram),
        "session limits"
    );
    let containers = Arc::new(Containers {
        session: session.clone(),
        machine_ram,
        base,
        table: OnceLock::new(),
        disk_free: Mutex::new(None),
        disk_level: AtomicU8::new(0),
        settings: settings.clone(),
        runner,
        rt: Arc::new(rt),
        registry: node_dir.join("sessions.json"),
        setup_dir: node_dir.join("setup"),
        workspaces,
        serve_args,
        held: Mutex::new(Vec::new()),
    });
    // A `logs` command reads the session's `serve` stderr first.
    let weak = Arc::downgrade(&containers);
    activity().set_refresh(Arc::new(move |id: &str| {
        let host = weak.upgrade()?;
        let boxed = host
            .held
            .lock()
            .expect("held")
            .iter()
            .find(|b| b.id == id)
            .cloned()?;
        Some(host.rt.spawn(async move {
            boxed.sample(false).await;
        }))
    }));
    Ok(containers)
}

/// What a container session is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    SettingUp,
    Ready,
    Hibernated,
    Failed(String),
    Ended,
}

/// One container session.
struct Boxed {
    id: String,
    hub: Hub,
    host: Arc<Containers>,
    prepared: Prepared,
    phase: Mutex<Phase>,
    container: Mutex<Option<Container>>,
    link: Mutex<Option<orrery_transport::listener::ws::WsRequests>>,
    inner: Mutex<Option<String>>,
    pending: Mutex<Vec<Request>>,
    first_prompt: Mutex<Option<String>>,
    waking: AtomicBool,
    watch: Mutex<Option<orrery_runner::Watch>>,
    setup_log: PathBuf,
    /// The limits its container runs with, once it started.
    limits: Mutex<Option<orrery_runner::Limits>>,
    /// When it hibernated (Unix seconds).
    hibernated_at: Mutex<Option<i64>>,
    /// The diagnosis counters and timers (decision 0009 §5).
    diag: Mutex<node_limits::Watch>,
    /// The run in flight, by its id (`RUN_STARTED`'s `runId`).
    run: Mutex<Option<String>>,
    /// The bridge is replaying the `serve`'s history: not new, not counted.
    replaying: AtomicBool,
    /// The retention line was said (removal soon, or unpushed work).
    swept: AtomicBool,
    /// When the disk share was last measured.
    disk_at: Mutex<Option<Instant>>,
}

impl Containers {
    /// Start a session (`sessions.new`): returns at once with the session
    /// on the table; the container comes up behind it, and what is sent
    /// before it is up waits.
    ///
    /// # Errors
    ///
    /// The workspace could not be made.
    pub fn create(self: &Arc<Self>, spec: &NewSession) -> Result<NodeSession, String> {
        let id = chosen_id(spec)?.unwrap_or_else(|| SessionId::new().to_string());
        // Decision 0009 §2: a new session beyond `node.max_sessions` (or on a
        // full disk) is refused, naming the key and the count.
        if let Err(why) = node_limits::admit(
            self.running(None),
            self.settings.max_sessions_on(self.machine_ram),
            *self.disk_free.lock().expect("disk"),
        ) {
            tracing::info!(session = %id, %why, "a new session was refused");
            node_limits::starting().fail(&id, &why);
            return Err(why);
        }
        node_limits::starting().begin(
            &id,
            if spec.repo.as_deref().is_some_and(is_url) {
                "cloning its repository"
            } else {
                "preparing its workspace"
            },
        );
        let prepared = match prepare_as(spec, &self.workspaces, &id, None, true) {
            Ok(p) => p,
            Err(why) => {
                node_limits::starting().fail(&id, &why);
                return Err(why);
            }
        };
        // The container's user is uid 1000 (the universal image's `orrery`);
        // a node running as root hands it the workspace.
        #[cfg(unix)]
        if crate::cmd::node::is_root() {
            let _ = orrery_ext_api::proc::command("chown")
                .args(["-R", "1000:1000"])
                .arg(&prepared.workspace)
                .status();
        }
        let boxed = self.boxed(id, prepared, None, Phase::SettingUp, None);
        *boxed.first_prompt.lock().expect("prompt") = spec.prompt.clone();
        self.remember();
        let up = Arc::clone(&boxed);
        self.rt.spawn(async move { up.bring_up(true).await });
        node_limits::starting().done(&boxed.id);
        Ok(boxed.node_session())
    }

    /// The node's session table, so the retention sweep can end sessions.
    /// Starts the retention sweep: only now, after the restored sessions
    /// are in the table (found on the stack: a sweep during the restore ended
    /// a session the table then took in).
    pub fn set_table(self: &Arc<Self>, table: &Arc<Sessions>) {
        if self.table.set(Arc::downgrade(table)).is_ok() {
            let sweeping = Arc::clone(self);
            self.rt.spawn(async move { sweeping.sweep_loop().await });
        }
    }

    /// How many sessions are setting up or running now, `but` one.
    fn running(&self, but: Option<&str>) -> usize {
        self.held
            .lock()
            .expect("held")
            .iter()
            .filter(|b| but != Some(b.id.as_str()))
            .filter(|b| matches!(b.phase(), Phase::SettingUp | Phase::Ready))
            .count()
    }

    /// The memory the running sessions' limits add up to, `but` one.
    fn running_memory(&self, but: &str) -> u64 {
        self.held
            .lock()
            .expect("held")
            .iter()
            .filter(|b| b.id != but && matches!(b.phase(), Phase::SettingUp | Phase::Ready))
            .filter_map(|b| {
                b.limits
                    .lock()
                    .expect("limits")
                    .as_ref()
                    .map(|l| l.memory_bytes)
            })
            .map(|m| u64::try_from(m).unwrap_or(0))
            .sum()
    }

    /// Every `ORRERY_NODE_SWEEP_SECS` (an hour): hibernated sessions past
    /// `node.retain_days` with nothing unpushed are removed; ones holding
    /// work are flagged; ones two days short are announced.
    async fn sweep_loop(self: Arc<Self>) {
        let every = secs_env("ORRERY_NODE_SWEEP_SECS").unwrap_or(Duration::from_secs(3600));
        loop {
            tokio::time::sleep(every).await;
            let me = Arc::clone(&self);
            // `sweep_now` waits on Docker and git: never on a runtime worker
            // (two of them; a blocked pair stalled the node's start).
            let _ = tokio::task::spawn_blocking(move || me.sweep_now(false)).await;
        }
    }

    /// One pass of the retention sweep. `disk_full`: the instance's disk is
    /// below 10 %, so every hibernated session with nothing unpushed goes,
    /// oldest first, whatever its age.
    pub fn sweep_now(&self, disk_full: bool) {
        let retain = self.settings.retain_days;
        let limit = secs_env("ORRERY_NODE_RETAIN_SECS").map_or_else(
            || {
                i64::try_from(retain)
                    .unwrap_or(i64::MAX / node_limits::DAY)
                    .saturating_mul(node_limits::DAY)
            },
            |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
        );
        let now = unix_secs();
        let mut hibernated: Vec<(i64, Arc<Boxed>)> = self
            .held
            .lock()
            .expect("held")
            .iter()
            .filter(|b| b.phase() == Phase::Hibernated)
            .filter_map(|b| {
                b.hibernated_at
                    .lock()
                    .expect("at")
                    .map(|at| (at, Arc::clone(b)))
            })
            .collect();
        hibernated.sort_by_key(|(at, _)| *at);
        for (at, b) in hibernated {
            let age = now - at;
            // The rule in days, scaled to the knob a test sets.
            let scaled = if limit == 0 {
                0
            } else {
                age.saturating_mul(node_limits::DAY)
                    .saturating_mul(i64::try_from(retain).unwrap_or(1))
                    / limit
            };
            let unpushed = node_limits::unpushed(&b.prepared.workspace);
            let rule = if disk_full {
                match &unpushed {
                    None => node_limits::Sweep::Remove,
                    Some(_) => node_limits::Sweep::Keep,
                }
            } else {
                node_limits::sweep(scaled, retain, unpushed.as_deref())
            };
            match rule {
                node_limits::Sweep::Keep => {}
                node_limits::Sweep::Warn => {
                    if !b.swept.swap(true, Ordering::SeqCst) {
                        b.act(&node_limits::removal_soon(retain));
                    }
                }
                node_limits::Sweep::Flag(what) => {
                    if !b.swept.swap(true, Ordering::SeqCst) {
                        b.act(&node_limits::flagged(&what, age / node_limits::DAY, retain));
                    }
                }
                node_limits::Sweep::Remove => {
                    let why = if disk_full {
                        "removed: the instance's disk is full and it held nothing unpushed"
                            .to_owned()
                    } else {
                        format!(
                            "removed: hibernated {} days with nothing unpushed (`node.retain_days = {retain}`)",
                            age / node_limits::DAY
                        )
                    };
                    tracing::info!(session = %b.id, %why, "retention");
                    activity().log(&b.id, "info", "node", &why);
                    let ended = self
                        .table
                        .get()
                        .and_then(Weak::upgrade)
                        .is_some_and(|t| t.end(&b.id).is_ok());
                    if !ended {
                        b.end();
                    }
                }
            }
        }
    }

    /// The instance's free disk, read off a session's container.
    fn instance_disk(self: &Arc<Self>, free: u8) {
        *self.disk_free.lock().expect("disk") = Some(free);
        let before = self.disk_level.load(Ordering::SeqCst);
        let (level, said) = node_limits::instance_disk(free, before);
        self.disk_level.store(level, Ordering::SeqCst);
        let Some(d) = said else { return };
        let held: Vec<Arc<Boxed>> = self.held.lock().expect("held").clone();
        for b in held.iter().filter(|b| b.phase() == Phase::Ready) {
            b.act(&d);
        }
        if level >= 1 {
            let runner = self.runner.clone();
            self.rt.spawn(async move {
                if let Ok(gone) = runner.prune_cache_images(None).await
                    && !gone.is_empty()
                {
                    tracing::info!(images = ?gone, "instance disk low: unused cache images removed");
                }
            });
        }
        if level >= 2 {
            let me = Arc::clone(self);
            self.rt.spawn_blocking(move || me.sweep_now(true));
        }
    }

    /// The sessions a node held before it restarted, hibernated: each comes
    /// back on its next message.
    #[must_use]
    pub fn restore(self: &Arc<Self>) -> Vec<NodeSession> {
        let saved: Vec<Remembered> = std::fs::read_to_string(&self.registry)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let mut out = Vec::new();
        for r in saved {
            let runner = self.runner.clone();
            let id = r.id.clone();
            let found = on(&self.rt, async move { runner.find(&id).await });
            let Some(Ok(Some(container))) = found else {
                tracing::info!(session = %r.id, "its container is gone; forgetting it");
                continue;
            };
            let runner = self.runner.clone();
            let c = container.clone();
            let _ = on(&self.rt, async move { runner.hibernate(&c).await });
            let boxed = self.boxed(
                r.id,
                r.prepared,
                r.inner,
                Phase::Hibernated,
                Some(container),
            );
            *boxed.hibernated_at.lock().expect("at") =
                Some(r.hibernated_at.unwrap_or_else(unix_secs));
            out.push(boxed.node_session());
        }
        self.remember();
        out
    }

    fn boxed(
        self: &Arc<Self>,
        id: String,
        prepared: Prepared,
        inner: Option<String>,
        phase: Phase,
        container: Option<Container>,
    ) -> Arc<Boxed> {
        let hub = Hub::new(&id);
        let setup_log = self.setup_dir.join(format!("{id}.jsonl"));
        // A session the node restored: what its setup said, in the ring again.
        let kept = read_setup(&setup_log);
        if !kept.is_empty() {
            hub.publish_agui(kept.into_iter().map(setup_event).collect());
        }
        let watch = watch_changes(&prepared.workspace, &hub);
        let boxed = Arc::new(Boxed {
            id,
            hub,
            host: Arc::clone(self),
            prepared,
            phase: Mutex::new(phase),
            container: Mutex::new(container),
            link: Mutex::new(None),
            inner: Mutex::new(inner),
            pending: Mutex::new(Vec::new()),
            first_prompt: Mutex::new(None),
            waking: AtomicBool::new(false),
            watch: Mutex::new(watch),
            setup_log,
            limits: Mutex::new(None),
            hibernated_at: Mutex::new(None),
            diag: Mutex::new(node_limits::Watch::new()),
            run: Mutex::new(None),
            replaying: AtomicBool::new(false),
            swept: AtomicBool::new(false),
            disk_at: Mutex::new(None),
        });
        boxed.hub.tap(diagnosis_tap(Arc::downgrade(&boxed)));
        self.held.lock().expect("held").push(Arc::clone(&boxed));
        let note = if boxed.container.lock().expect("container").is_some() {
            "restored after a node restart; hibernated until the next message"
        } else {
            "started in a container"
        };
        activity().track(&boxed.id, &boxed.hub, note);
        let idle = Arc::clone(&boxed);
        self.rt.spawn(async move { idle.idle_loop().await });
        let stats = Arc::clone(&boxed);
        self.rt.spawn(async move { stats.stats_loop().await });
        boxed
    }

    fn remember(&self) {
        let rows: Vec<Remembered> = self
            .held
            .lock()
            .expect("held")
            .iter()
            .filter(|b| *b.phase.lock().expect("phase") != Phase::Ended)
            .map(|b| Remembered {
                id: b.id.clone(),
                inner: b.inner.lock().expect("inner").clone(),
                prepared: b.prepared.clone(),
                hibernated_at: *b.hibernated_at.lock().expect("at"),
            })
            .collect();
        if let Ok(text) = serde_json::to_string_pretty(&rows) {
            let _ = std::fs::write(&self.registry, text);
        }
    }

    /// Leaving: every container stops (its writable layer and workspace
    /// stay); the next node finds them hibernated.
    pub fn leave(&self) {
        let held: Vec<Arc<Boxed>> = self.held.lock().expect("held").clone();
        for b in held {
            b.hibernate_now();
        }
        self.remember();
    }
}

impl Boxed {
    fn node_session(self: &Arc<Self>) -> NodeSession {
        let mut node = NodeSession::new(
            self.id.clone(),
            self.hub.clone(),
            Arc::new(Control(Arc::clone(self))) as Arc<dyn ControlHandler>,
        );
        node.label = Some(self.prepared.workspace.display().to_string());
        node.workspace = Some(self.prepared.workspace.clone());
        node.repo.clone_from(&self.prepared.repo);
        node.cold = Some(Arc::new(SetupHistory(self.setup_log.clone())));
        let ending = Arc::clone(self);
        node.on_end = Some(Arc::new(move || ending.end()));
        // `hibernated` in `sessions.list` and the heartbeat, not the last
        // run's state: the cloud shows it held, not lost.
        let me = Arc::downgrade(self);
        node.status = Some(Arc::new(move || {
            me.upgrade()
                .filter(|b| b.phase() == Phase::Hibernated)
                .map(|_| "hibernated")
        }));
        node
    }

    fn set(&self, phase: Phase) {
        *self.phase.lock().expect("phase") = phase;
    }

    fn phase(&self) -> Phase {
        self.phase.lock().expect("phase").clone()
    }

    fn report(&self, value: serde_json::Value) {
        keep_setup(&self.setup_log, &value);
        self.hub.publish_agui(vec![setup_event(value)]);
    }

    /// Start (or resume) the container, set it up, start `serve` inside and
    /// bridge it. Runs on the containers' runtime.
    async fn bring_up(self: Arc<Self>, fresh: bool) {
        let runner = self.host.runner.clone();
        let mut heal: Option<String> = None;
        if fresh {
            self.report(serde_json::json!({ "phase": "resolving" }));
            let resolved = match orrery_runner::manifest::resolve(&self.prepared.workspace) {
                Ok(r) => r,
                Err(e) => return self.fail(format!("{e}")),
            };
            let manifest = resolved.manifest;
            // Decision 0009: the node's limits, with the repo's `[resources]`
            // capped at what this machine has beside its reserve.
            let limits = self.host.base.for_repo(
                &manifest.resources,
                &self.host.settings,
                self.host.machine_ram,
            );
            *self.limits.lock().expect("limits") = Some(limits.clone());
            if !self.wait_for_room().await {
                return;
            }
            self.report(serde_json::json!({ "phase": "starting", "image": runner.config().image }));
            let container = match runner
                .start(&self.id, &self.prepared.workspace, &manifest, &limits)
                .await
            {
                Ok(c) => c,
                Err(e) => return self.fail(format!("the session's container did not start: {e}")),
            };
            self.report(serde_json::json!({
                "phase": "started",
                "image": container.image,
                "from_cache": container.from_cache,
            }));
            let hub = self.hub.clone();
            let log = self.setup_log.clone();
            let mut tail: Vec<String> = Vec::new();
            let report = {
                let tail = &mut tail;
                runner
                    .setup(&container, &manifest, &mut |line| {
                        tail.push(line.text.clone());
                        if tail.len() > 60 {
                            tail.remove(0);
                        }
                        let value = serde_json::json!({ "phase": "install", "line": line.text });
                        keep_setup(&log, &value);
                        hub.publish_agui(vec![setup_event(value)]);
                    })
                    .await
            };
            *self.container.lock().expect("container") = Some(container);
            match report {
                Ok(r) => {
                    self.report(serde_json::json!({ "phase": "setup", "report": r }));
                    if !r.ok {
                        heal = Some(self_heal_brief(&r, &tail, &manifest));
                        let failed = r.steps.iter().find(|s| s.exit_code != 0).map_or_else(
                            || "the setup".to_owned(),
                            |s| format!("`{}` exit {}", s.cmd, s.exit_code),
                        );
                        self.diag.lock().expect("diag").healing(&failed);
                    }
                }
                Err(e) => {
                    heal = Some(self_heal_brief_text(&format!("{e}"), &tail, &manifest));
                    self.diag.lock().expect("diag").healing(&e.to_string());
                }
            }
        } else {
            let Some(c) = self.container.lock().expect("container").clone() else {
                return self.fail("the session's container is gone".to_owned());
            };
            if !self.wait_for_room().await {
                return;
            }
            if let Err(e) = runner.resume(&c).await {
                return self.fail(format!("the session's container did not resume: {e}"));
            }
            self.report(serde_json::json!({ "phase": "resumed" }));
        }
        if let Err(e) = self.serve_and_bridge().await {
            return self.fail(e);
        }
        self.set(Phase::Ready);
        self.waking.store(false, Ordering::SeqCst);
        *self.hibernated_at.lock().expect("at") = None;
        self.swept.store(false, Ordering::SeqCst);
        // The cgroup counters' baseline is read now, before any turn runs:
        // taken at the stats loop's next tick (found live), an OOM in a
        // turn that started at once was the baseline, and never said.
        self.diag.lock().expect("diag").reset_counters();
        self.baseline_counters().await;
        self.host.remember();
        self.report(serde_json::json!({ "phase": "ready" }));
        // The brief first, then the person's own first words, then whatever
        // arrived while the container came up.
        if let Some(brief) = heal {
            self.report(serde_json::json!({ "phase": "self-heal", "brief": brief }));
            self.forward_quiet(self.submit(brief)).await;
        }
        let first = self.first_prompt.lock().expect("prompt").take();
        if let Some(prompt) = first {
            self.forward_quiet(self.submit(prompt)).await;
        }
        let queued: Vec<Request> = std::mem::take(&mut *self.pending.lock().expect("pending"));
        for r in queued {
            self.forward_quiet(r).await;
        }
    }

    fn submit(&self, text: String) -> Request {
        Request::TurnSubmit {
            id: ReqId::new(),
            session: self.id.parse().unwrap_or_else(|_| SessionId::new()),
            input: UserInput::text(text),
        }
    }

    /// Send a request the node itself queued, from the containers' runtime.
    async fn forward_quiet(&self, request: Request) {
        let link = self.link.lock().expect("link").clone();
        let sent = match link {
            Some(link) => link.request(&request).await.map(|_| ()),
            None => Err(TransportError::Closed),
        };
        if let Err(e) = sent {
            tracing::warn!(session = %self.id, error = %e, "a queued request did not reach the session");
        }
    }

    fn fail(&self, why: String) {
        tracing::warn!(session = %self.id, %why, "container session failed");
        self.report(serde_json::json!({ "phase": "failed", "error": why }));
        // Its state reads `failed` (the listing, the heartbeat, the web
        // app), not the last run's `done` (found live).
        self.hub.mark_failed();
        self.set(Phase::Failed(why));
        self.waking.store(false, Ordering::SeqCst);
    }

    async fn serve_and_bridge(self: &Arc<Self>) -> Result<(), String> {
        let runner = self.host.runner.clone();
        let Some(c) = self.container.lock().expect("container").clone() else {
            return Err("the session's container is gone".to_owned());
        };
        let inner = self.inner.lock().expect("inner").clone();
        let line = serve_line(&self.host.serve_args, inner.as_deref());
        // Rendered now, not at node start: what the cloud set since reaches
        // the session, and a resumed one gets it too.
        let env = session_config_now(&self.host.serve_args).env();
        runner
            .spawn(&c, &["sh".to_owned(), "-lc".to_owned(), line], &env)
            .await
            .map_err(|e| format!("`orrery serve` did not start in the container: {e}"))?;
        let deadline = tokio::time::Instant::now() + SERVE_WAIT;
        let mut last_error = "its port was not published".to_owned();
        let client = loop {
            let port = runner.host_port(&c, SERVE_PORT).await.ok().flatten();
            if let Some(port) = port {
                let hello = orrery_transport::frame::Hello {
                    session: inner.clone(),
                    client: Some("orrery-node".to_owned()),
                    // The node draws for every client it fans out to: it is
                    // on the inner consent board, and its clients answer.
                    draws: Some(everything_drawn()),
                    ..orrery_transport::frame::Hello::default()
                };
                let url = format!(
                    "ws://127.0.0.1:{port}{}",
                    orrery_transport::listener::ws::PATH
                );
                match orrery_transport::listener::ws::connect(&url, hello, None).await {
                    Ok(client) => break client,
                    Err(e) => last_error = e.to_string(),
                }
            }
            if tokio::time::Instant::now() >= deadline {
                let mut log = String::new();
                let _ = runner
                    .exec(&c, "tail -n 20 /tmp/orrery-serve.log", None, &mut |l| {
                        log.push_str(&l.text);
                        log.push('\n');
                    })
                    .await;
                return Err(format!(
                    "`orrery serve` in the container did not answer within {}s ({last_error}); it said:\n{log}",
                    SERVE_WAIT.as_secs()
                ));
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        let inner_id = client.ack().session.clone();
        if let Some(id) = &inner_id {
            *self.inner.lock().expect("inner") = Some(id.clone());
        }
        // What the `serve` replays first is history: published again for the
        // node's clients, but not counted again by the diagnosis.
        let replay_upto = client.ack().last_seq.unwrap_or(0);
        let (mut frames, requests) = client.into_split();
        *self.link.lock().expect("link") = Some(requests);
        let me = Arc::clone(self);
        let rename = inner_id.unwrap_or_default();
        tokio::spawn(async move {
            while let Some(frame) = frames.next_frame().await {
                let replayed = frame.seq != 0 && frame.seq <= replay_upto;
                me.replaying.store(replayed, Ordering::SeqCst);
                let event = retag(frame.event, &rename, &me.id);
                me.hub.publish_agui(vec![event]);
                me.replaying.store(false, Ordering::SeqCst);
            }
            // The serve went away. On purpose (hibernate, end) the phase says
            // so already; otherwise it stopped under the session.
            let unplanned = {
                let mut phase = me.phase.lock().expect("phase");
                let was = *phase == Phase::Ready;
                if was {
                    *phase = Phase::Hibernated;
                }
                was
            };
            if unplanned {
                me.link.lock().expect("link").take();
                tracing::warn!(session = %me.id, "the session's serve stopped");
                let oom = me.oom_since_last().await;
                let limit = me.memory_limit();
                let d = me
                    .diag
                    .lock()
                    .expect("diag")
                    .serve_exited(Instant::now(), oom, limit);
                me.act(&d);
            }
        });
        Ok(())
    }

    /// The memory limit its container runs with.
    fn memory_limit(&self) -> u64 {
        self.limits
            .lock()
            .expect("limits")
            .as_ref()
            .map_or(0, |l| u64::try_from(l.memory_bytes).unwrap_or(0))
    }

    /// Whether the cgroup counted an OOM kill since the last reading.
    async fn oom_since_last(&self) -> bool {
        let Some(events) = self.cgroup().await else {
            return false;
        };
        let limit = self.memory_limit();
        let pids = self
            .limits
            .lock()
            .expect("limits")
            .as_ref()
            .map_or(0, |l| l.pids);
        self.diag
            .lock()
            .expect("diag")
            .cgroup(events.oom_kill, events.pids_max, limit, pids)
            .iter()
            .any(|d| d.cause == "oom")
    }

    /// Read the cgroup counters as the baseline (after
    /// [`node_limits::Watch::reset_counters`] the first reading is one).
    async fn baseline_counters(&self) {
        if let Some(ev) = self.cgroup().await {
            let (memory, pids) = self
                .limits
                .lock()
                .expect("limits")
                .as_ref()
                .map_or((0, 0), |l| {
                    (u64::try_from(l.memory_bytes).unwrap_or(0), l.pids)
                });
            let said =
                self.diag
                    .lock()
                    .expect("diag")
                    .cgroup(ev.oom_kill, ev.pids_max, memory, pids);
            debug_assert!(said.is_empty(), "a baseline says nothing");
        }
    }

    /// [`Self::cgroup`], unless the container has no PID to spare.
    async fn cgroup_unless(&self, full: bool) -> Option<orrery_runner::limits::CgroupEvents> {
        if full { None } else { self.cgroup().await }
    }

    /// The container's cgroup counters, read inside it.
    async fn cgroup(&self) -> Option<orrery_runner::limits::CgroupEvents> {
        let c = self.container.lock().expect("container").clone()?;
        let mut text = String::new();
        self.host
            .runner
            .exec(&c, orrery_runner::limits::CGROUP_EVENTS, None, &mut |l| {
                text.push_str(&l.text);
                text.push('\n');
            })
            .await
            .ok()?;
        Some(orrery_runner::limits::parse_cgroup_events(&text))
    }

    /// Wait until this session's memory fits beside the running ones
    /// (decision 0009 §2: nothing is killed to make room). False when the
    /// session ended while it waited.
    async fn wait_for_room(self: &Arc<Self>) -> bool {
        let Some(ram) = self.host.machine_ram else {
            return true;
        };
        let room = ram.saturating_sub(self.host.settings.reserve_memory_on(Some(ram)));
        let asked = self.memory_limit();
        let mut said = false;
        loop {
            let used = self.host.running_memory(&self.id);
            if node_limits::fits(used, asked, room) {
                return true;
            }
            if !said {
                said = true;
                let d = node_limits::waiting_for_room(
                    self.host.running(Some(&self.id)),
                    asked,
                    room.saturating_sub(used),
                );
                self.act(&d);
            }
            if self.phase() == Phase::Ended {
                return false;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    /// The run in flight, if any (its guard dropped before this returns).
    fn current_run(&self) -> Option<String> {
        self.run.lock().expect("run").clone()
    }

    /// Say a diagnosis in the session and do what it calls for.
    fn act(self: &Arc<Self>, d: &Diagnosis) {
        tracing::info!(session = %self.id, cause = d.cause, text = %d.text, "diagnosis");
        self.report(d.body());
        if d.notify {
            activity().notify(
                &self.id,
                if d.action == Action::Fail {
                    "failed"
                } else {
                    "needs"
                },
            );
        }
        match d.action {
            Action::None => {}
            Action::CancelRun => {
                let run = self.current_run();
                let (Some(run), Ok(session)) = (run, self.id.parse::<SessionId>()) else {
                    tracing::warn!(session = %self.id, "no run to cancel");
                    return;
                };
                let Ok(turn) = run.parse() else {
                    tracing::warn!(session = %self.id, %run, "the run's id is not a turn id: not cancelled");
                    return;
                };
                tracing::info!(session = %self.id, %run, "cancelling the run");
                let me = Arc::clone(self);
                self.host.rt.spawn(async move {
                    me.forward_quiet(Request::TurnCancel {
                        id: ReqId::new(),
                        session,
                        turn,
                    })
                    .await;
                });
            }
            Action::Hibernate => {
                let me = Arc::clone(self);
                self.host.rt.spawn_blocking(move || {
                    me.hibernate_now();
                    *me.hibernated_at.lock().expect("at") = Some(unix_secs());
                    me.host.remember();
                    me.report(serde_json::json!({ "phase": "hibernated" }));
                });
            }
            Action::Restart => {
                self.waking.store(false, Ordering::SeqCst);
                let _ = self.wake(false);
            }
            Action::Fail => {
                // Kept stopped, for a look: never removed by a diagnosis.
                // Stopped whatever the phase: after an unplanned exit it
                // already reads `hibernated` (found live: a crash loop left
                // the container running).
                let (me, why) = (Arc::clone(self), d.text.clone());
                self.host.rt.spawn_blocking(move || {
                    me.stop_container();
                    me.fail(why);
                });
            }
        }
    }

    /// Hand a request to the `serve` inside, and wait for its reply.
    fn forward(&self, request: Request) -> Result<serde_json::Value, TransportError> {
        let link = self.link.lock().expect("link").clone();
        let Some(link) = link else {
            return Err(TransportError::Refused(
                "the session is not connected to its container yet".to_owned(),
            ));
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.host.rt.spawn(async move {
            let _ = tx.send(link.request(&request).await);
        });
        rx.recv_timeout(Duration::from_secs(40)).map_err(|_| {
            TransportError::Refused("the session's container did not answer".to_owned())
        })?
    }

    /// Resume a hibernated session. `admit`: count it against
    /// `node.max_sessions` (a restart of a running one is not a new one).
    ///
    /// # Errors
    ///
    /// The admission's refusal.
    fn wake(self: &Arc<Self>, admit: bool) -> Result<(), String> {
        if admit {
            node_limits::admit(
                self.host.running(Some(&self.id)),
                self.host.settings.max_sessions_on(self.host.machine_ram),
                *self.host.disk_free.lock().expect("disk"),
            )?;
        }
        if self.waking.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        self.set(Phase::SettingUp);
        let up = Arc::clone(self);
        self.host.rt.spawn(async move { up.bring_up(false).await });
        Ok(())
    }

    fn hibernate_now(&self) {
        let phase = self.phase();
        if matches!(phase, Phase::Ended | Phase::Hibernated) {
            return;
        }
        self.set(Phase::Hibernated);
        self.stop_container();
    }

    /// Stop the container, keeping it (its layer, for a look or a resume).
    fn stop_container(&self) {
        self.link.lock().expect("link").take();
        let held = self.container.lock().expect("container").clone();
        if let Some(c) = held {
            let runner = self.host.runner.clone();
            let _ = on(&self.host.rt, async move { runner.hibernate(&c).await });
        }
    }

    async fn idle_loop(self: Arc<Self>) {
        // `ORRERY_NODE_IDLE_SECS`: a test's knob, so hibernation is seen in
        // seconds rather than the minutes `node.idle_minutes` counts.
        let idle = std::env::var("ORRERY_NODE_IDLE_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .map_or_else(
                || Duration::from_secs(self.host.settings.idle_minutes.saturating_mul(60)),
                Duration::from_secs,
            );
        let tick = (idle / 4).clamp(Duration::from_millis(200), Duration::from_secs(30));
        loop {
            tokio::time::sleep(tick).await;
            match self.phase() {
                Phase::Ended => return,
                Phase::Ready => {}
                _ => continue,
            }
            let busy = matches!(
                self.hub.state(),
                orrery_transport::RunState::Running | orrery_transport::RunState::Waiting
            );
            let quiet = self
                .hub
                .idle_ms()
                .is_none_or(|ms| u128::from(ms) >= idle.as_millis());
            if !busy && quiet && self.hub.client_count() == 0 {
                tracing::info!(session = %self.id, "idle: hibernating its container");
                self.set(Phase::Hibernated);
                *self.hibernated_at.lock().expect("at") = Some(unix_secs());
                self.host.remember();
                self.link.lock().expect("link").take();
                let held = self.container.lock().expect("container").clone();
                if let Some(c) = held
                    && let Err(e) = self.host.runner.hibernate(&c).await
                {
                    tracing::warn!(error = %e, "hibernate failed");
                }
                self.report(serde_json::json!({ "phase": "hibernated" }));
            }
        }
    }

    /// Every `ORRERY_NODE_STATS_SECS` (10 s): the container's CPU and
    /// memory, and what its `serve` wrote to stderr since the last look.
    async fn stats_loop(self: Arc<Self>) {
        let every = std::env::var("ORRERY_NODE_STATS_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .map_or(Duration::from_secs(10), Duration::from_secs);
        loop {
            tokio::time::sleep(every).await;
            match self.phase() {
                Phase::Ended => return,
                Phase::Ready => {
                    let full = self.sample(true).await;
                    self.diagnose(full).await;
                }
                _ => activity().set_usage(&self.id, None),
            }
        }
    }

    /// One look by the diagnosis loop (decision 0009 §5, `docs/limits.md`
    /// §4): the cgroup's OOM and PID counters, a stalled run, and every
    /// `ORRERY_NODE_DISK_SECS` (5 min) the disk share and the instance's
    /// free disk. `full`: the container has no PID to spare, so nothing is
    /// exec'd into it (each failed exec would hold one more).
    async fn diagnose(self: &Arc<Self>, full: bool) {
        let (memory, pids, disk) = match self.limits.lock().expect("limits").as_ref() {
            Some(l) => (
                u64::try_from(l.memory_bytes).unwrap_or(0),
                l.pids,
                l.disk_bytes,
            ),
            None => (0, 0, None),
        };
        if let Some(ev) = self.cgroup_unless(full).await {
            let said =
                self.diag
                    .lock()
                    .expect("diag")
                    .cgroup(ev.oom_kill, ev.pids_max, memory, pids);
            for d in said {
                self.act(&d);
            }
        }
        let stall = secs_env("ORRERY_NODE_STALL_SECS")
            .map_or(self.host.session.stall_minutes, |d| {
                d.as_secs().div_ceil(60).max(1)
            });
        let quiet_for = secs_env("ORRERY_NODE_STALL_SECS")
            .unwrap_or(Duration::from_secs(stall.saturating_mul(60)));
        // The run is read into a value first: a guard taken in the `if let`
        // lives through the block, and `act` (cancelling the run) locks
        // `run` again — found live, the stall line was said, the stats loop
        // deadlocked on itself and the run was never cancelled.
        let run = self.current_run();
        if self.hub.state() == orrery_transport::RunState::Running
            && let Some(idle) = self.hub.idle_ms()
            && Duration::from_millis(idle) >= quiet_for
            && let Some(run) = run
        {
            let said = self.diag.lock().expect("diag").stall(
                &run,
                Duration::from_secs(stall.saturating_mul(60)),
                stall,
            );
            if let Some(d) = said {
                self.act(&d);
            }
        }
        if full {
            return;
        }
        let every = secs_env("ORRERY_NODE_DISK_SECS").unwrap_or(node_limits::DISK_EVERY);
        let due = self
            .disk_at
            .lock()
            .expect("disk")
            .is_none_or(|t| t.elapsed() >= every);
        if !due {
            return;
        }
        *self.disk_at.lock().expect("disk") = Some(Instant::now());
        let Some(c) = self.container.lock().expect("container").clone() else {
            return;
        };
        let runner = self.host.runner.clone();
        let layer = runner.layer_size(&c).await.ok().flatten().unwrap_or(0);
        let mut lines: Vec<String> = Vec::new();
        let _ = runner
            .exec(&c, DISK_READ, None, &mut |l| lines.push(l.text))
            .await;
        let (work, biggest, df) = parse_disk_read(&lines);
        if let Some(free) = node_limits_free(&df) {
            self.host.instance_disk(free);
        }
        if let Some(share) = disk.and_then(|d| u64::try_from(d).ok()) {
            let said =
                self.diag
                    .lock()
                    .expect("diag")
                    .disk(layer.saturating_add(work), share, &biggest);
            if let Some(d) = said {
                self.act(&d);
            }
        }
    }

    /// Read the `serve`'s new stderr lines into the log, and with `stats`
    /// the container's CPU, memory and processes. Nothing while it is not
    /// running. True when the container is at its process limit: then
    /// nothing is exec'd into it, and the line says so.
    async fn sample(self: &Arc<Self>, stats: bool) -> bool {
        if self.phase() != Phase::Ready {
            return false;
        }
        let Some(c) = self.container.lock().expect("container").clone() else {
            return false;
        };
        let runner = self.host.runner.clone();
        if stats {
            match runner.stats(&c).await {
                Ok(u) => {
                    activity().set_usage(&self.id, Some(u));
                    if let (Some(n), Some(max)) = (u.pids, u.pids_limit) {
                        let said = self.diag.lock().expect("diag").pids_reading(n, max);
                        if let Some(d) = said {
                            self.act(&d);
                        }
                    }
                    if u.pids_full(PIDS_MARGIN) {
                        tracing::debug!(session = %self.id, pids = ?u.pids, "at the process limit: no exec");
                        return true;
                    }
                }
                Err(e) => tracing::debug!(session = %self.id, error = %e, "container stats"),
            }
        }
        let offset = activity().serve_offset(&self.id);
        let mut header: Option<(u64, u64)> = None;
        let mut lines: Vec<String> = Vec::new();
        let read = runner
            .exec(&c, &serve_log_read(offset), None, &mut |l| {
                if header.is_none() && l.text.starts_with("@@ ") {
                    let mut it = l.text[3..]
                        .split_whitespace()
                        .map(|n| n.parse::<u64>().ok());
                    if let (Some(Some(from)), Some(Some(size))) = (it.next(), it.next()) {
                        header = Some((from, size));
                    }
                } else {
                    lines.push(l.text);
                }
            })
            .await;
        if let Err(e) = read {
            tracing::debug!(session = %self.id, error = %e, "reading the serve's stderr");
            return false;
        }
        let Some((from, size)) = header else {
            return false;
        };
        activity().set_serve_offset(&self.id, size.min(from + SERVE_LOG_CHUNK));
        for line in lines {
            let text = plain(&line);
            if !text.is_empty() {
                activity().log(&self.id, level_of(&text), "serve", &text);
            }
        }
        false
    }

    fn end(&self) {
        activity().log(&self.id, "info", "node", "stopped");
        self.set(Phase::Ended);
        self.link.lock().expect("link").take();
        self.watch.lock().expect("watch").take();
        if let Some(c) = self.container.lock().expect("container").take() {
            let runner = self.host.runner.clone();
            if let Some(Err(e)) = on(&self.host.rt, async move { runner.destroy(&c).await }) {
                tracing::warn!(error = %e, "the session's container was not removed");
            }
        }
        if !self.host.settings.keep_workspace {
            self.prepared.remove();
        }
        let _ = std::fs::remove_file(&self.setup_log);
        self.host
            .held
            .lock()
            .expect("held")
            .retain(|b| b.id != self.id);
        self.host.remember();
    }
}

/// The shell line that starts `orrery serve` in a session's container. Its
/// state (session store, audit) lives in the container's home, never in the
/// workspace at `/work`: found running the stack, `.orrery/sessions.db` and
/// the audit log showed up as the session's own changes. The writable layer
/// keeps it across hibernation, so `--resume` finds it.
fn serve_line(serve_args: &[String], inner: Option<&str>) -> String {
    let mut line = format!(
        "umask 077; mkdir -p \"$HOME/.orrery/state\"; printf '%s' \"${SESSION_CONFIG_ENV}\" > \"$HOME/.orrery/config.toml\"; unset {SESSION_CONFIG_ENV}; umask 022; git config --global --add safe.directory '*' 2>/dev/null; ORRERY_NO_WATCH=1 exec {BINARY_DIR}/orrery --state-dir \"$HOME/.orrery/state\""
    );
    for a in serve_args {
        line.push(' ');
        line.push_str(&shell_quote(a));
    }
    if let Some(inner) = inner {
        line.push_str(&format!(" --resume {}", shell_quote(inner)));
    }
    line.push_str(&format!(
        " serve --listen 0.0.0.0:{SERVE_PORT} >> /tmp/orrery-serve.log 2>&1"
    ));
    line
}

/// Where the `n`th directory of fixture streams is mounted in a container.
fn fixture_mount(n: usize) -> String {
    format!("{FIXTURE_DIR}/{n}")
}

/// A container session's configuration: the file, holding no secret, and
/// the variables its keys ride on (security review H2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionConfig {
    /// The rendered `config.toml`.
    pub toml: String,
    /// `NAME=value`, one per key the file references.
    pub secrets: Vec<String>,
}

impl SessionConfig {
    /// What `serve` is started with: the secrets, and the file in
    /// [`SESSION_CONFIG_ENV`].
    #[must_use]
    pub fn env(&self) -> Vec<String> {
        let mut env = self.secrets.clone();
        env.push(format!("{SESSION_CONFIG_ENV}={}", self.toml));
        env
    }
}

/// The node's user `config.toml`, rendered for one container session now.
/// Nothing (an empty file) when there is none or it does not read.
fn session_config_now(serve_args: &[String]) -> SessionConfig {
    let Some(path) = orrery_config::layer::user_dir().map(|u| u.join(orrery_config::CONFIG_FILE))
    else {
        return SessionConfig::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return SessionConfig::default();
    };
    match toml::from_str::<toml::Table>(&text) {
        Ok(user) => render_session_config(&user, &provider_flags(serve_args), |name| {
            std::env::var(name).ok()
        }),
        Err(e) => {
            tracing::warn!(file = %path.display(), %e, "the user config does not read; a container session gets none");
            SessionConfig::default()
        }
    }
}

/// The values of `--provider` in a `serve` line's arguments, fixtures aside.
fn provider_flags(serve_args: &[String]) -> Vec<String> {
    serve_args
        .windows(2)
        .filter(|w| w[0] == "--provider" && !w[1].starts_with("fixture:"))
        .map(|w| w[1].clone())
        .collect()
}

/// Render the configuration one container session gets from the node's user
/// layer (`user`), security review H2:
///
/// - `[cloud]` and `[node]` are the node's own: dropped.
/// - `[providers]` keeps `default` and only the tables in use: the default,
///   each profile's default, and each `--provider` the node runs with
///   (`flags`). A single `[provider]` table is in use by construction.
/// - Every `apiKey` left is moved out: a literal becomes
///   `apiKey = "$ORRERY_KEY_<PATH>"` with the key in [`SessionConfig::secrets`];
///   a `$VAR` stays as written, with `VAR`'s value from `lookup` (the node's
///   environment) when it has one.
/// - Everything else (`[permissions]`, `[budget]`, agents, extensions) is
///   kept as written.
#[must_use]
pub fn render_session_config(
    user: &toml::Table,
    flags: &[String],
    lookup: impl Fn(&str) -> Option<String>,
) -> SessionConfig {
    let mut out = user.clone();
    out.remove("cloud");
    out.remove("node");
    let mut chosen: Vec<String> = Vec::new();
    let mut choose = |id: &str| {
        let id = id.trim();
        if !id.is_empty() && !chosen.iter().any(|c| c == id) {
            chosen.push(id.to_owned());
        }
    };
    if let Some(d) = user
        .get("providers")
        .and_then(|p| p.get("default"))
        .and_then(toml::Value::as_str)
    {
        choose(d);
    }
    if let Some(profiles) = user.get("profile").and_then(toml::Value::as_table) {
        for profile in profiles.values() {
            if let Some(d) = profile
                .get("providers")
                .and_then(|p| p.get("default"))
                .and_then(toml::Value::as_str)
            {
                choose(d);
            }
        }
    }
    for flag in flags {
        // A flag is an instance's name, or `<provider>:<setting>`.
        let named = user
            .get("providers")
            .and_then(|p| p.get(flag.as_str()))
            .is_some();
        choose(if named {
            flag.as_str()
        } else {
            flag.split(':').next().unwrap_or_default()
        });
    }
    let keep_chosen = |table: &mut toml::Table| {
        table.retain(|k, v| k == "default" || !v.is_table() || chosen.iter().any(|c| c == k));
    };
    if let Some(providers) = out.get_mut("providers").and_then(toml::Value::as_table_mut) {
        keep_chosen(providers);
    }
    if let Some(profiles) = out.get_mut("profile").and_then(toml::Value::as_table_mut) {
        for (_, profile) in profiles.iter_mut() {
            if let Some(providers) = profile
                .get_mut("providers")
                .and_then(toml::Value::as_table_mut)
            {
                keep_chosen(providers);
            }
        }
    }
    let mut secrets = Vec::new();
    externalise_keys(&mut out, &mut Vec::new(), &mut secrets, &lookup);
    SessionConfig {
        toml: toml::to_string(&out).unwrap_or_default(),
        secrets,
    }
}

/// Move every `apiKey` under `table` out to a variable (see
/// [`render_session_config`]). `path` is where `table` is.
fn externalise_keys(
    table: &mut toml::Table,
    path: &mut Vec<String>,
    secrets: &mut Vec<String>,
    lookup: &dyn Fn(&str) -> Option<String>,
) {
    for (key, value) in table.iter_mut() {
        if let Some(inner) = value.as_table_mut() {
            path.push(key.clone());
            externalise_keys(inner, path, secrets, lookup);
            path.pop();
            continue;
        }
        if !orrery_config::explain::is_secret_key(key) {
            continue;
        }
        let Some(written) = value.as_str().map(str::trim).filter(|v| !v.is_empty()) else {
            continue;
        };
        if let Some(var) = written.strip_prefix('$') {
            let var = var.trim_matches(|c| c == '{' || c == '}');
            if let Some(v) = lookup(var) {
                secrets.push(format!("{var}={v}"));
            }
            continue;
        }
        let segs: Vec<String> = path
            .iter()
            .map(|seg| {
                seg.chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() {
                            c.to_ascii_uppercase()
                        } else {
                            '_'
                        }
                    })
                    .collect()
            })
            .collect();
        let name = format!("{KEY_ENV_PREFIX}{}", segs.join("_"));
        secrets.push(format!("{name}={written}"));
        *value = toml::Value::String(format!("${name}"));
    }
}

/// One `orrery.session.setup` event.
fn setup_event(value: serde_json::Value) -> orrery_agui::AguiEvent {
    orrery_agui::AguiEvent::Custom {
        name: SETUP_EVENT.to_owned(),
        value,
    }
}

/// Append one setup event to the session's log. Best effort: a log that
/// cannot be written costs a late joiner the history, not the session.
fn keep_setup(path: &Path, value: &serde_json::Value) {
    use std::io::Write as _;
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{value}");
    }
}

/// The setup events kept for a session, oldest first.
fn read_setup(path: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// A container session's history past the ring: its setup, as frames (the
/// turns themselves live in the `serve` inside, which replays them to the
/// node's bridge).
struct SetupHistory(PathBuf);

impl orrery_transport::node::ColdReplay for SetupHistory {
    fn history(&self) -> orrery_transport::node::HistoryFuture<'_> {
        let frames = read_setup(&self.0)
            .into_iter()
            .map(|v| orrery_agui::Frame {
                seq: 0,
                merged_from: None,
                event: setup_event(v),
            })
            .collect();
        Box::pin(async move { frames })
    }
}

/// Run `fut` on the containers' runtime and wait for it from any thread,
/// async or not (a nested `block_on` would panic on a runtime thread).
/// `None` when it took longer than a minute.
fn on<T: Send + 'static>(
    rt: &tokio::runtime::Runtime,
    fut: impl std::future::Future<Output = T> + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    rt.spawn(async move {
        let _ = tx.send(fut.await);
    });
    rx.recv_timeout(Duration::from_secs(60)).ok()
}

/// The control surface of a container session.
struct Control(Arc<Boxed>);

impl ControlHandler for Control {
    fn control(&self, request: Request) -> Result<serde_json::Value, TransportError> {
        let me = &self.0;
        let waits = matches!(
            request,
            Request::TurnSubmit { .. } | Request::RunSend { .. }
        );
        if waits {
            me.diag.lock().expect("diag").person_back();
            activity().hold_needs(&me.id, false);
        }
        match me.phase() {
            Phase::Ready => me.forward(request),
            Phase::SettingUp if waits => {
                me.pending.lock().expect("pending").push(request);
                Ok(serde_json::json!({ "queued": true, "why": "the session's container is being set up" }))
            }
            Phase::Hibernated if waits => {
                me.wake(true).map_err(TransportError::Refused)?;
                me.pending.lock().expect("pending").push(request);
                Ok(serde_json::json!({ "queued": true, "why": "the session's container is resuming" }))
            }
            Phase::SettingUp => Err(TransportError::Refused(
                "the session's container is being set up; send it a message, and it runs once the container is ready".to_owned(),
            )),
            Phase::Hibernated => {
                me.wake(true).map_err(TransportError::Refused)?;
                Err(TransportError::Refused(
                    "the session was hibernated; it is resuming now, try again in a moment".to_owned(),
                ))
            }
            Phase::Failed(why) => Err(TransportError::Refused(format!(
                "the session's container failed: {why}"
            ))),
            Phase::Ended => Err(TransportError::Refused("the session has ended".to_owned())),
        }
    }
}

/// What the diagnosis sees in a container session's own frames: a run's
/// start and end, its errors, and consent prompts that expired unanswered.
fn diagnosis_tap(me: Weak<Boxed>) -> orrery_transport::Tap {
    Arc::new(move |event: &orrery_agui::AguiEvent| {
        use orrery_agui::AguiEvent;
        let Some(me) = me.upgrade() else { return };
        if me.replaying.load(Ordering::SeqCst) {
            return;
        }
        let said = match event {
            AguiEvent::RunStarted { run_id, .. } => {
                *me.run.lock().expect("run") = Some(run_id.clone());
                None
            }
            AguiEvent::RunFinished { .. } => {
                me.run.lock().expect("run").take();
                me.diag.lock().expect("diag").run_finished();
                None
            }
            AguiEvent::RunError { message, code } => {
                me.run.lock().expect("run").take();
                me.diag
                    .lock()
                    .expect("diag")
                    .run_error(message, code.as_deref())
            }
            AguiEvent::Custom { name, value }
                if name == orrery_agui::CONSENT_RESOLVED
                    && value["by"].as_str() == Some("fallback") =>
            {
                activity().hold_needs(&me.id, true);
                me.diag.lock().expect("diag").consent_expired()
            }
            _ => None,
        };
        if let Some(d) = said {
            // Not on the publisher's thread: an action may publish or wait.
            let host = Arc::clone(&me.host);
            host.rt.spawn(async move { me.act(&d) });
        }
    })
}

/// The shell line the disk check runs in a session container: the
/// workspace's size in bytes, its three biggest entries, and the free space
/// of the filesystem it is on (the instance's disk).
const DISK_READ: &str = "echo @du; du -sb /work 2>/dev/null | cut -f1; echo @big; du -sh /work/* /work/.[!.]* 2>/dev/null | sort -rh | head -3; echo @df; df -Pk /work 2>/dev/null";

/// [`DISK_READ`]'s output: workspace bytes, the biggest entries in words,
/// and `df`'s lines.
fn parse_disk_read(lines: &[String]) -> (u64, String, String) {
    let (mut section, mut work, mut big, mut df) = ("", 0u64, Vec::new(), String::new());
    for line in lines {
        match line.trim() {
            "@du" => section = "du",
            "@big" => section = "big",
            "@df" => section = "df",
            text => match section {
                "du" => work = text.parse().unwrap_or(work),
                "big" if !text.is_empty() => {
                    big.push(text.split_once(char::is_whitespace).map_or_else(
                        || text.to_owned(),
                        |(size, path)| {
                            format!("{} {size}", path.trim().trim_start_matches("/work/"))
                        },
                    ))
                }
                "df" => {
                    df.push_str(text);
                    df.push('\n');
                }
                _ => {}
            },
        }
    }
    let biggest = if big.is_empty() {
        "unknown".to_owned()
    } else {
        big.join(", ")
    };
    (work, biggest, df)
}

fn node_limits_free(df: &str) -> Option<u8> {
    orrery_runner::limits::free_percent(df)
}

/// A test's knob, in seconds.
fn secs_env(name: &str) -> Option<Duration> {
    std::env::var(name)
        .ok()
        .and_then(|s| s.parse().ok())
        .map(Duration::from_secs)
}

/// Every element there is: the node draws for whichever client it fans out
/// to, so it declares them all (decision 0042: the inner `serve` refuses a
/// client missing a required one).
fn everything_drawn() -> Vec<String> {
    let mut all: Vec<String> = orrery_ext_api::elements::CORE
        .iter()
        .chain(orrery_proto::ELEMENTS)
        .chain(orrery_ext_api::elements::REQUIRED_TO_RUN)
        .map(|e| (*e).to_owned())
        .collect();
    all.sort();
    all.dedup();
    all
}

/// The inner session's id in a frame, made the node's: `RUN_STARTED` and
/// `RUN_FINISHED` carry a `threadId` a client may send back.
fn retag(event: orrery_agui::AguiEvent, from: &str, to: &str) -> orrery_agui::AguiEvent {
    if from.is_empty() || from == to {
        return event;
    }
    let Ok(mut value) = serde_json::to_value(&event) else {
        return event;
    };
    if let Some(obj) = value.as_object_mut()
        && obj.get("threadId").and_then(serde_json::Value::as_str) == Some(from)
    {
        obj.insert("threadId".to_owned(), to.into());
        return serde_json::from_value(value).unwrap_or(event);
    }
    event
}

fn shell_quote(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./:=@".contains(c))
    {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// The first turn of a session whose setup failed (decision 0046 §1, in the
/// manner of decision 0034's briefs).
#[must_use]
pub fn self_heal_brief(
    report: &orrery_runner::SetupReport,
    tail: &[String],
    manifest: &orrery_runner::EnvironmentManifest,
) -> String {
    let failed = report.steps.iter().find(|s| s.exit_code != 0).map_or_else(
        || "the setup".to_owned(),
        |s| format!("`{}` in `{}` (exit {})", s.cmd, s.dir, s.exit_code),
    );
    self_heal_brief_text(&failed, tail, manifest)
}

/// [`self_heal_brief`] from words.
#[must_use]
pub fn self_heal_brief_text(
    failed: &str,
    tail: &[String],
    manifest: &orrery_runner::EnvironmentManifest,
) -> String {
    let output = tail.join("\n");
    let proposed = orrery_runner::manifest::propose(manifest);
    format!(
        "Before anything else: this repository's environment did not set up. {failed} failed. Its last output:\n\n```\n{output}\n```\n\n\
         1. Install what is missing so the project builds and its tests run (use the shell; you are in the session's container, at /work).\n\
         2. Then write `.orrery/environment.toml` so the next session sets up with no help. Start from what was detected, below; keep only what you verified, and add the installs you needed:\n\n```toml\n{proposed}```\n\n\
         3. Say in one line what was wrong and what the file now does. The person sees the file as an edit and decides whether to commit it."
    )
}

// --------------------------------------------------------- host sessions

/// Where a node keeps its host sessions across a restart, in its directory.
pub const HOST_SESSIONS: &str = "host-sessions.json";

/// What a node remembers about a host session, so a restart, an upgrade or a
/// crash finds it again, hibernated: the next attach or message resumes it
/// from its session store (`orrery --resume`'s path).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostRecord {
    /// Its id, as clients name it.
    pub id: String,
    /// The id its session store knows it by (the kernel's).
    pub kernel: String,
    /// Its workspace, and the worktree the node made for it, if it did.
    pub prepared: Prepared,
    /// The agent (profile) it runs.
    pub agent: String,
    /// The model it talked to, as the node named it (`fixture`,
    /// `ollama:qwen3`), for a listing. A resumed session talks to the node's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The directory of its session store.
    pub store: PathBuf,
    /// When it started, in Unix milliseconds.
    pub started_ms: u64,
    /// When it last did anything (Unix seconds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_activity: Option<i64>,
    /// Whether a run ever started in it. A session where nothing ran and
    /// that is on no repository is not brought back (decision 0028 §3, as
    /// `--continue` reads it): the new node opens a fresh one anyway.
    #[serde(default)]
    pub ran: bool,
    /// When it hibernated (Unix seconds), for `node.retain_days`. `None`
    /// while its kernel runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hibernated_at: Option<i64>,
}

/// The host sessions a node holds, written to [`HOST_SESSIONS`] on every
/// start, end, finished run and wake, and at shutdown: a crash loses nothing
/// a clean `node down` would have kept.
#[derive(Debug)]
pub struct HostLedger {
    path: PathBuf,
    rows: Mutex<Vec<HostRecord>>,
    /// Sessions the retention sweep already warned about or flagged.
    told: Mutex<std::collections::HashSet<String>>,
}

impl HostLedger {
    /// The ledger in `node_dir`, with what the last node left there.
    #[must_use]
    pub fn open(node_dir: &Path) -> Self {
        let path = node_dir.join(HOST_SESSIONS);
        Self {
            rows: Mutex::new(Self::read(&path)),
            path,
            told: Mutex::new(std::collections::HashSet::new()),
        }
    }

    /// The rows in a ledger file; none when it is missing or unreadable (a
    /// torn write is never seen: the file is replaced whole).
    #[must_use]
    pub fn read(path: &Path) -> Vec<HostRecord> {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Every row, as held now.
    #[must_use]
    pub fn rows(&self) -> Vec<HostRecord> {
        self.rows.lock().expect("ledger").clone()
    }

    /// What a starting node brings back, hibernated ([`restorable`]). The
    /// ledger keeps exactly these.
    pub fn restore(&self, now: i64) -> Vec<HostRecord> {
        let kept = restorable(self.rows(), now);
        (*self.rows.lock().expect("ledger")).clone_from(&kept);
        self.write();
        kept
    }

    /// Add a session, or replace the row with its id.
    pub fn put(&self, row: HostRecord) {
        {
            let mut rows = self.rows.lock().expect("ledger");
            match rows.iter_mut().find(|r| r.id == row.id) {
                Some(r) => *r = row,
                None => rows.push(row),
            }
        }
        self.write();
    }

    /// Change one row and write the ledger; nothing when there is none.
    pub fn update(&self, id: &str, change: impl FnOnce(&mut HostRecord)) {
        let changed = {
            let mut rows = self.rows.lock().expect("ledger");
            rows.iter_mut().find(|r| r.id == id).map(change).is_some()
        };
        if changed {
            self.write();
        }
    }

    /// A session ended: it is not brought back.
    pub fn forget(&self, id: &str) {
        self.rows.lock().expect("ledger").retain(|r| r.id != id);
        self.told.lock().expect("told").remove(id);
        self.write();
    }

    /// The node is leaving: every session hibernates now (one already
    /// hibernated keeps its time).
    pub fn hibernate_all(&self, now: i64) {
        for r in self.rows.lock().expect("ledger").iter_mut() {
            r.hibernated_at.get_or_insert(now);
        }
        self.write();
    }

    /// Whether the sweep has said something about `id` already (and it is
    /// counted as said now).
    fn told_once(&self, id: &str) -> bool {
        !self.told.lock().expect("told").insert(id.to_owned())
    }

    fn write(&self) {
        let rows = self.rows();
        let Ok(text) = serde_json::to_string_pretty(&rows) else {
            return;
        };
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Whole or not at all: a crash mid-write leaves the last ledger.
        let tmp = self.path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, &self.path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }

    /// One pass of the retention sweep over the hibernated host sessions
    /// (decision 0009 §3, as for containers): past `node.retain_days` with
    /// nothing unpushed, ended through `end`; holding work, flagged once;
    /// two days short, announced once. `limit` is the retention in seconds
    /// (`ORRERY_NODE_RETAIN_SECS` shortens it for a test).
    pub fn sweep_now(&self, retain: u64, limit: i64, now: i64, end: &dyn Fn(&str) -> bool) {
        let mut hibernated: Vec<(i64, HostRecord)> = self
            .rows()
            .into_iter()
            .filter_map(|r| r.hibernated_at.map(|at| (at, r)))
            .collect();
        hibernated.sort_by_key(|(at, _)| *at);
        for (at, r) in hibernated {
            let age = now - at;
            let scaled = if limit == 0 {
                0
            } else {
                age.saturating_mul(node_limits::DAY)
                    .saturating_mul(i64::try_from(retain).unwrap_or(1))
                    / limit
            };
            // A session in the node's own workspace (no worktree of its own)
            // holds nothing the sweep could lose: ending it removes nothing.
            let unpushed = if r.prepared.made {
                node_limits::unpushed(&r.prepared.workspace)
            } else {
                None
            };
            let said = match node_limits::sweep(scaled, retain, unpushed.as_deref()) {
                node_limits::Sweep::Keep => None,
                node_limits::Sweep::Warn => Some(node_limits::removal_soon(retain)),
                node_limits::Sweep::Flag(what) => {
                    Some(node_limits::flagged(&what, age / node_limits::DAY, retain))
                }
                node_limits::Sweep::Remove => {
                    let why = format!(
                        "removed: hibernated {} days with nothing unpushed (`node.retain_days = {retain}`)",
                        age / node_limits::DAY
                    );
                    tracing::info!(session = %r.id, %why, "retention");
                    activity().log(&r.id, "info", "node", &why);
                    if !end(&r.id) {
                        self.forget(&r.id);
                    }
                    None
                }
            };
            if let Some(d) = said
                && !self.told_once(&r.id)
            {
                activity().log(&r.id, d.level, "node", &d.text);
                if d.notify {
                    activity().notify(&r.id, "needs");
                }
            }
        }
    }
}

/// What a starting node brings back from the rows the last one left: every
/// session but those where nothing ran on no repository, and those whose
/// workspace is gone. A row without `hibernated_at` (the last node crashed)
/// hibernated `now`.
#[must_use]
pub fn restorable(rows: Vec<HostRecord>, now: i64) -> Vec<HostRecord> {
    rows.into_iter()
        .filter(|r| r.ran || r.prepared.repo.is_some())
        .filter(|r| r.prepared.workspace.is_dir())
        .map(|mut r| {
            r.hibernated_at.get_or_insert(now);
            r
        })
        .collect()
}

/// The retention sweep over a host node's hibernated sessions, every
/// `ORRERY_NODE_SWEEP_SECS` (an hour), on a thread of its own for the life
/// of the node: [`HostLedger::sweep_now`], ending through the table.
pub fn host_sweep(ledger: &Arc<HostLedger>, table: &Arc<Sessions>, retain: u64) {
    let every = secs_env("ORRERY_NODE_SWEEP_SECS").unwrap_or(Duration::from_secs(3600));
    let limit = secs_env("ORRERY_NODE_RETAIN_SECS").map_or_else(
        || {
            i64::try_from(retain)
                .unwrap_or(i64::MAX / node_limits::DAY)
                .saturating_mul(node_limits::DAY)
        },
        |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
    );
    let (ledger, table) = (Arc::downgrade(ledger), Arc::downgrade(table));
    let _ = std::thread::Builder::new()
        .name("orrery-node-sweep".to_owned())
        .spawn(move || {
            loop {
                std::thread::sleep(every);
                let (Some(ledger), Some(table)) = (ledger.upgrade(), table.upgrade()) else {
                    return;
                };
                ledger.sweep_now(retain, limit, unix_secs(), &|id| table.end(id).is_ok());
            }
        });
}

/// One `orrery.session.setup` event (`hibernated`, `resumed`) for a host
/// session's hub: clients already draw them for container sessions.
#[must_use]
pub fn phase_event(phase: &str) -> orrery_agui::AguiEvent {
    setup_event(serde_json::json!({ "phase": phase }))
}

/// Seconds since the epoch, for a ledger row.
#[must_use]
pub fn now_secs() -> i64 {
    unix_secs()
}

// ------------------------------------------------------------- activity

/// Log lines a node keeps per session (the control plane keeps as many).
pub const LOG_RING: usize = 500;

/// How much of the `serve`'s stderr one read takes, in bytes.
const SERVE_LOG_CHUNK: u64 = 64 * 1024;

/// Where the `serve` inside a session container writes its stderr.
pub const SERVE_LOG: &str = "/tmp/orrery-serve.log";

/// One line of a session's log on the node (platform plan 07: per-session
/// logs). What it says is the node's own words, setup output and the
/// `serve`'s stderr: never the transcript.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LogLine {
    /// Increasing for the node's life and past a restart (it starts at the
    /// node's start in Unix milliseconds), so a `since` never goes backwards.
    pub seq: u64,
    /// Unix seconds.
    pub at: i64,
    /// `error`, `warn` or `info`.
    pub level: &'static str,
    /// `node` (its events), `setup` (a container's setup output) or `serve`
    /// (the stderr of the `orrery serve` inside a container).
    pub source: &'static str,
    /// The line.
    pub text: String,
}

#[derive(Default)]
struct Track {
    started_at: i64,
    turns: u64,
    input: u64,
    output: u64,
    micro_usd: Option<u64>,
    last_activity_at: Option<i64>,
    last_error: Option<String>,
    usage: Option<orrery_runner::runner::ContainerUsage>,
    needs_you: bool,
    serve_offset: u64,
    ring: std::collections::VecDeque<LogLine>,
}

/// Asks a container session to read its `serve`'s stderr now; the handle
/// finishes when it has.
pub type Refresh = Arc<dyn Fn(&str) -> Option<tokio::task::JoinHandle<()>> + Send + Sync>;

/// What every session on this node has done: turns, tokens, cost, when it
/// last did anything, its container's CPU and memory, its last error, and a
/// ring of [`LOG_RING`] log lines. The heartbeat reads the numbers; a `logs`
/// command reads the ring.
pub struct Activity {
    next: std::sync::atomic::AtomicU64,
    table: Mutex<std::collections::HashMap<String, Track>>,
    refresh: Mutex<Option<Refresh>>,
    /// Pushes a diagnosis asked for (`needs`, `failed`), until the
    /// heartbeat sends them.
    notices: Mutex<Vec<(String, &'static str)>>,
    /// What was pushed for each session, and when: [`Activity::may_push`].
    pushed: Mutex<std::collections::HashMap<String, std::time::Instant>>,
    /// Sessions whose consent prompts expire unanswered: the heartbeat's
    /// `needs` push is held for their next prompts, until the person is back.
    held: Mutex<std::collections::HashSet<String>>,
}

/// One push per session within this long, whichever path asks
/// ([`Activity::may_push`]).
pub const PUSH_WINDOW: Duration = Duration::from_secs(10);

impl Default for Activity {
    fn default() -> Self {
        Self::new()
    }
}

/// The node's [`Activity`].
#[must_use]
pub fn activity() -> &'static Activity {
    static ACTIVITY: std::sync::OnceLock<Activity> = std::sync::OnceLock::new();
    ACTIVITY.get_or_init(Activity::new)
}

fn unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

/// A log line without terminal colours or control characters.
#[must_use]
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\t' || !c.is_control() {
            out.push(c);
        }
    }
    out.trim_end().to_owned()
}

/// The level a `tracing` line was written at.
fn level_of(line: &str) -> &'static str {
    if line.contains(" ERROR ") || line.starts_with("ERROR") {
        "error"
    } else if line.contains(" WARN ") || line.starts_with("WARN") {
        "warn"
    } else {
        "info"
    }
}

impl Activity {
    /// An empty table. The node has one ([`activity`]).
    #[must_use]
    pub fn new() -> Self {
        let start = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
            .unwrap_or_default();
        Self {
            next: std::sync::atomic::AtomicU64::new(start.max(1)),
            table: Mutex::new(std::collections::HashMap::new()),
            refresh: Mutex::new(None),
            notices: Mutex::new(Vec::new()),
            pushed: Mutex::new(std::collections::HashMap::new()),
            held: Mutex::new(std::collections::HashSet::new()),
        }
    }

    /// Ask for one push to the person's devices about a session (`needs`,
    /// `failed`): the node's heartbeat sends it through `/node/notify`.
    pub fn notify(&self, id: &str, kind: &'static str) {
        let mut n = self.notices.lock().expect("notices");
        if !n.iter().any(|(i, k)| i == id && *k == kind) {
            n.push((id.to_owned(), kind));
        }
    }

    /// Whether a push of `kind` for session `id` may go now, and if so it is
    /// counted as sent. A diagnosis and the heartbeat's state change often
    /// see one event (a run that failed; a session marked failed): found
    /// live, the person got two pushes for one crash loop. And after a
    /// consent prompt expired unanswered, the next prompts do not push
    /// `needs` one by one; the consent diagnosis pushes once for all of them.
    pub fn may_push(&self, id: &str, kind: &str, from_heartbeat: bool) -> bool {
        if from_heartbeat && kind == "needs" && self.held.lock().expect("held").contains(id) {
            return false;
        }
        let mut pushed = self.pushed.lock().expect("pushed");
        let now = std::time::Instant::now();
        if pushed
            .get(id)
            .is_some_and(|at| now.duration_since(*at) < PUSH_WINDOW)
        {
            return false;
        }
        pushed.insert(id.to_owned(), now);
        true
    }

    /// A consent prompt in `id` expired unanswered (`true`), or the person
    /// is back (`false`): see [`Activity::may_push`].
    pub fn hold_needs(&self, id: &str, on: bool) {
        let mut held = self.held.lock().expect("held");
        if on {
            held.insert(id.to_owned());
        } else {
            held.remove(id);
        }
    }

    /// The pushes asked for since the last call.
    #[must_use]
    pub fn take_notices(&self) -> Vec<(String, &'static str)> {
        std::mem::take(&mut *self.notices.lock().expect("notices"))
    }

    /// Follow a session from now: its numbers and its log, read off every
    /// frame its hub publishes. `note` is the first line (`started`, …).
    pub fn track(&'static self, id: &str, hub: &Hub, note: &str) {
        self.table
            .lock()
            .expect("activity")
            .entry(id.to_owned())
            .or_insert_with(|| Track {
                started_at: unix_secs(),
                ..Track::default()
            });
        self.log(id, "info", "node", note);
        let id = id.to_owned();
        hub.tap(Arc::new(move |event| self.observe(&id, event)));
    }

    /// One frame of a tracked session.
    pub fn observe(&self, id: &str, event: &orrery_agui::AguiEvent) {
        use orrery_agui::AguiEvent;
        let mut table = self.table.lock().expect("activity");
        let Some(t) = table.get_mut(id) else { return };
        t.last_activity_at = Some(unix_secs());
        let line: Option<(&'static str, &'static str, String)> = match event {
            AguiEvent::RunStarted { .. } => {
                t.turns += 1;
                Some(("info", "node", format!("turn {} started", t.turns)))
            }
            AguiEvent::RunFinished { result, .. } => {
                let usage = result
                    .clone()
                    .and_then(|v| serde_json::from_value::<orrery_proto::Usage>(v).ok());
                if let Some(u) = &usage {
                    t.input = t.input.saturating_add(u.input_tokens);
                    t.output = t.output.saturating_add(u.output_tokens);
                    if let Some(m) = u.micro_usd {
                        t.micro_usd = Some(t.micro_usd.unwrap_or(0).saturating_add(m));
                    }
                }
                Some((
                    "info",
                    "node",
                    match usage {
                        Some(u) => format!(
                            "turn {} finished · {} in / {} out tokens",
                            t.turns, u.input_tokens, u.output_tokens
                        ),
                        None => format!("turn {} finished", t.turns),
                    },
                ))
            }
            AguiEvent::RunError { message, .. } => {
                t.last_error = Some(message.clone());
                Some(("error", "node", format!("turn failed: {message}")))
            }
            AguiEvent::Custom { name, value } if name == orrery_agui::CONSENT_REQUEST => Some((
                "info",
                "node",
                match value["prompt"]["rule"].as_str() {
                    Some(rule) => format!("consent asked ({rule})"),
                    None => "consent asked".to_owned(),
                },
            )),
            AguiEvent::Custom { name, value } if name == SETUP_EVENT => setup_line(t, value),
            _ => None,
        };
        if let Some((level, source, text)) = line {
            self.push(t, level, source, text);
        }
    }

    fn push(&self, t: &mut Track, level: &'static str, source: &'static str, text: String) {
        let seq = self.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        t.ring.push_back(LogLine {
            seq,
            at: unix_secs(),
            level,
            source,
            text,
        });
        while t.ring.len() > LOG_RING {
            t.ring.pop_front();
        }
    }

    /// Add a line to a tracked session's log.
    pub fn log(&self, id: &str, level: &'static str, source: &'static str, text: &str) {
        let mut table = self.table.lock().expect("activity");
        if let Some(t) = table.get_mut(id) {
            self.push(t, level, source, text.to_owned());
        }
    }

    /// What the heartbeat saw: a consent that closed is logged as answered.
    pub fn note_waiting(&self, id: &str, needs_you: bool) {
        let mut table = self.table.lock().expect("activity");
        let Some(t) = table.get_mut(id) else { return };
        let answered = t.needs_you && !needs_you;
        t.needs_you = needs_you;
        if answered {
            self.push(t, "info", "node", "consent answered".to_owned());
        }
    }

    /// The lines after `since` (the whole ring without one). `None`: the
    /// node does not know that session.
    #[must_use]
    pub fn lines_since(&self, id: &str, since: Option<u64>) -> Option<Vec<LogLine>> {
        let table = self.table.lock().expect("activity");
        let t = table.get(id)?;
        Some(
            t.ring
                .iter()
                .filter(|l| since.is_none_or(|s| l.seq > s))
                .cloned()
                .collect(),
        )
    }

    /// The container's CPU and memory now; `None` while it is not running.
    pub fn set_usage(&self, id: &str, usage: Option<orrery_runner::runner::ContainerUsage>) {
        if let Some(t) = self.table.lock().expect("activity").get_mut(id) {
            t.usage = usage;
        }
    }

    fn serve_offset(&self, id: &str) -> u64 {
        self.table
            .lock()
            .expect("activity")
            .get(id)
            .map_or(0, |t| t.serve_offset)
    }

    fn set_serve_offset(&self, id: &str, at: u64) {
        if let Some(t) = self.table.lock().expect("activity").get_mut(id) {
            t.serve_offset = at;
        }
    }

    /// The heartbeat's numbers for a session: tokens, cost, the rest.
    #[must_use]
    pub fn report(
        &self,
        id: &str,
    ) -> Option<(
        orrery_relay::cloud::TokenCounts,
        Option<f64>,
        orrery_relay::cloud::SessionMetrics,
    )> {
        let table = self.table.lock().expect("activity");
        let t = table.get(id)?;
        #[allow(clippy::cast_precision_loss)]
        let cost = t.micro_usd.map(|m| m as f64 / 1_000_000.0);
        Some((
            orrery_relay::cloud::TokenCounts {
                input: t.input,
                output: t.output,
            },
            cost,
            orrery_relay::cloud::SessionMetrics {
                turns: Some(t.turns),
                started_at: Some(t.started_at),
                last_activity_at: t.last_activity_at,
                cpu_pct: t.usage.and_then(|u| u.cpu_pct),
                mem_bytes: t.usage.and_then(|u| u.mem_bytes),
                mem_limit_bytes: t.usage.and_then(|u| u.mem_limit_bytes),
                last_error: t.last_error.clone(),
            },
        ))
    }

    /// Forget every session the node no longer holds.
    pub fn retain(&self, ids: &[&str]) {
        self.table
            .lock()
            .expect("activity")
            .retain(|k, _| ids.contains(&k.as_str()));
    }

    /// How a container node reads a session's `serve` stderr on demand.
    pub fn set_refresh(&self, refresh: Refresh) {
        *self.refresh.lock().expect("refresh") = Some(refresh);
    }

    /// Read a container session's `serve` stderr now, when the node has
    /// containers; the handle finishes when it has.
    #[must_use]
    pub fn refresh(&self, id: &str) -> Option<tokio::task::JoinHandle<()>> {
        let hook = self.refresh.lock().expect("refresh").clone();
        hook.and_then(|f| f(id))
    }
}

/// A setup event's line in the log, if it is worth one.
fn setup_line(
    t: &mut Track,
    value: &serde_json::Value,
) -> Option<(&'static str, &'static str, String)> {
    let phase = value["phase"].as_str().unwrap_or_default();
    Some(match phase {
        "install" => (
            "info",
            "setup",
            plain(value["line"].as_str().unwrap_or_default()),
        ),
        "failed" => {
            let why = value["error"].as_str().unwrap_or("unknown").to_owned();
            t.last_error = Some(why.clone());
            ("error", "node", format!("container session failed: {why}"))
        }
        "setup" => {
            if value["report"]["ok"].as_bool() == Some(false) {
                (
                    "warn",
                    "node",
                    "setup failed; the first turn asks the agent to fix it".to_owned(),
                )
            } else {
                ("info", "node", "setup done".to_owned())
            }
        }
        "started" => (
            "info",
            "node",
            if value["from_cache"].as_bool() == Some(true) {
                "container started from the repo's cache".to_owned()
            } else {
                "container started".to_owned()
            },
        ),
        "self-heal" => (
            "info",
            "node",
            "self-heal brief sent to the agent".to_owned(),
        ),
        "diagnosis" => {
            let text = value["text"].as_str().unwrap_or_default().to_owned();
            if value["level"].as_str() == Some("error") {
                t.last_error = Some(text.clone());
                ("error", "node", text)
            } else {
                ("warn", "node", text)
            }
        }
        "hibernated" | "resumed" | "ready" | "starting" | "resolving" => {
            ("info", "node", format!("container {phase}"))
        }
        _ => return None,
    })
}

/// The shell line that reads the `serve`'s stderr from byte `offset`: a
/// header `@@ <from> <size>` (from 0 again when the file is shorter, a new
/// container), then at most [`SERVE_LOG_CHUNK`] bytes.
#[must_use]
pub fn serve_log_read(offset: u64) -> String {
    format!(
        "f={SERVE_LOG}; n=$(wc -c < \"$f\" 2>/dev/null || echo 0); o={offset}; [ \"$n\" -lt \"$o\" ] && o=0; echo \"@@ $o $n\"; tail -c +$((o+1)) \"$f\" 2>/dev/null | head -c {SERVE_LOG_CHUNK}"
    )
}

#[cfg(test)]
mod gap_tests {
    use super::*;

    #[test]
    fn setup_events_are_kept_and_replayed_past_the_ring() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("setup").join("s1.jsonl");
        keep_setup(&log, &serde_json::json!({ "phase": "resolving" }));
        keep_setup(
            &log,
            &serde_json::json!({ "phase": "install", "line": "npm ci" }),
        );
        keep_setup(&log, &serde_json::json!({ "phase": "ready" }));
        let frames = futures_util::FutureExt::now_or_never(
            orrery_transport::node::ColdReplay::history(&SetupHistory(log.clone())),
        )
        .expect("ready at once");
        let phases: Vec<String> = frames
            .iter()
            .filter_map(|f| match &f.event {
                orrery_agui::AguiEvent::Custom { name, value } if name == SETUP_EVENT => {
                    value["phase"].as_str().map(str::to_owned)
                }
                _ => None,
            })
            .collect();
        assert_eq!(phases, ["resolving", "install", "ready"]);
    }

    #[test]
    fn a_successful_push_marks_the_changes_pushed() {
        let repo = tempfile::tempdir().unwrap();
        let ok = |args: &[&str]| {
            assert!(
                orrery_ext_api::proc::command("git")
                    .arg("-C")
                    .arg(repo.path())
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        ok(&["init", "-q", "-b", "agent/s1"]);
        let hub = Hub::new("s1");
        let _watch = watch_changes(repo.path(), &hub);
        let seen: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();
        let kept = Arc::clone(&seen);
        hub.tap(Arc::new(move |e| {
            if let orrery_agui::AguiEvent::Custom { name, value } = e
                && name == orrery_agui::SESSION_CHANGES
            {
                kept.lock().unwrap().push(value.clone());
            }
        }));
        let call = |id: &str, name: &str, content: &str, t: &str| {
            hub.publish_agui(vec![
                orrery_agui::AguiEvent::ToolCallStart {
                    tool_call_id: id.into(),
                    tool_call_name: name.into(),
                    parent_message_id: None,
                },
                orrery_agui::AguiEvent::ToolCallResult {
                    message_id: format!("m-{id}"),
                    tool_call_id: id.into(),
                    content: content.into(),
                    outcome: Some(serde_json::json!({ "t": t })),
                },
            ]);
        };
        call("c0", "git.push", "denied", "denied");
        assert!(
            seen.lock().unwrap().is_empty(),
            "a refused push is not a push"
        );
        call("c1", "git.push", "pushed", "ok");
        call(
            "c2",
            "git.pr",
            "opened https://github.com/o/r/pull/7.",
            "ok",
        );
        let seen = seen.lock().unwrap();
        assert_eq!(
            seen[0]["pushed"],
            serde_json::json!({ "branch": "agent/s1" })
        );
        assert_eq!(
            seen[1]["pushed"],
            serde_json::json!({ "branch": "agent/s1", "pr_url": "https://github.com/o/r/pull/7" })
        );
    }

    /// Security review L3: `repo` and `branch` come from the cloud; neither
    /// may reach git as an option or name another transport.
    #[test]
    fn repo_and_branch_from_the_cloud_are_checked_before_git_sees_them() {
        for ok in [
            "https://github.com/o/r.git",
            "ssh://git@github.com/o/r.git",
            "git@github.com:o/r.git",
        ] {
            assert_eq!(check_repo(ok), Ok(()), "{ok}");
        }
        let here = std::env::temp_dir().display().to_string();
        assert_eq!(check_repo(&here), Ok(()));
        for bad in [
            "--upload-pack=touch /tmp/x",
            "-c",
            "ext::sh -c touch% /tmp/x",
            "file:///etc",
            "http://example.com/r.git",
            "git://example.com/r.git",
            "https://-oProxyCommand=x/r",
            "git@-oProxyCommand=x:r",
            "relative/path",
            "https://example.com/r\n.git",
        ] {
            let why = check_repo(bad).unwrap_err();
            assert!(why.starts_with("`repo` refused"), "{bad}: {why}");
        }
        for ok in ["main", "feature/x", "release-1.2", "agent/0199e0c1"] {
            assert_eq!(check_branch(ok), Ok(()), "{ok}");
        }
        for bad in [
            "-b", "--orphan", "a..b", "a@{1}", "@", "a b", "a\tb", "a:b", "a~1", "a^", "a*", "a[x",
            "a\\b", "/a", "a/", "a.", "a//b", ".hidden", "x/.y", "x.lock", "",
        ] {
            let why = check_branch(bad).unwrap_err();
            assert!(why.starts_with("`branch` refused"), "{bad:?}: {why}");
        }
        // Refused before git runs: nothing is cloned or made.
        let root = tempfile::tempdir().unwrap();
        let spec = NewSession {
            repo: Some("--upload-pack=touch /tmp/x".into()),
            ..NewSession::default()
        };
        let why = prepare(&spec, root.path(), "t1", None).unwrap_err();
        assert!(why.contains("`repo` refused"), "{why}");
        let spec = NewSession {
            repo: Some(here),
            branch: Some("--orphan".into()),
            ..NewSession::default()
        };
        let why = prepare(&spec, root.path(), "t1", None).unwrap_err();
        assert!(why.contains("`branch` refused"), "{why}");
        assert!(!root.path().join("repos").exists());
        assert!(!root.path().join("worktrees").exists());
    }

    /// Found running the stack: a repository path whose own `.git` was half
    /// gone made git find the repository above it, and the session got a
    /// worktree of that one.
    #[test]
    fn a_path_inside_another_repository_is_refused() {
        let outer = tempfile::tempdir().unwrap();
        assert!(
            orrery_ext_api::proc::command("git")
                .arg("-C")
                .arg(outer.path())
                .args(["init", "-q"])
                .status()
                .unwrap()
                .success()
        );
        let inner = outer.path().join("ws");
        std::fs::create_dir_all(&inner).unwrap();
        let root = tempfile::tempdir().unwrap();
        let spec = NewSession {
            repo: Some(inner.display().to_string()),
            ..NewSession::default()
        };
        let why = prepare(&spec, root.path(), "t1", None).unwrap_err();
        assert!(why.contains("not the top of a git repository"), "{why}");
    }

    #[test]
    fn the_serve_inside_keeps_its_state_out_of_the_workspace() {
        let line = serve_line(
            &[
                "--provider".into(),
                "fixture:/opt/orrery-fixture/0/t.jsonl".into(),
            ],
            Some("abc"),
        );
        assert!(
            line.contains("--state-dir \"$HOME/.orrery/state\""),
            "{line}"
        );
        assert!(!line.contains("/work/.orrery"), "{line}");
        assert!(line.contains("--resume"), "{line}");
    }

    #[test]
    fn the_serve_line_writes_the_rendered_config_owner_only_and_forgets_it() {
        let line = serve_line(&[], None);
        assert!(line.starts_with("umask 077;"), "{line}");
        assert!(
            line.contains(&format!(
                "printf '%s' \"${SESSION_CONFIG_ENV}\" > \"$HOME/.orrery/config.toml\""
            )),
            "{line}"
        );
        assert!(
            line.contains(&format!("unset {SESSION_CONFIG_ENV}")),
            "{line}"
        );
        assert!(
            !line.contains("/opt/orrery-config"),
            "nothing is mounted: {line}"
        );
    }

    const USER: &str = r#"
[providers]
default = "anthropic"

[providers.anthropic]
model = "claude-x"
apiKey = "sk-ant-secret"

[providers.openai]
model = "gpt-x"
apiKey = "sk-openai-secret"

[providers.gateway]
kind = "generic"
apiKey = "$GATEWAY_KEY"

[permissions]
deny = ["Bash(rm -rf *)"]

[budget]
maxTurns = 40

[cloud]
token = "cloud-token"

[node]
sessions = "container"
"#;

    fn rendered(flags: &[&str]) -> (SessionConfig, toml::Table) {
        let user: toml::Table = toml::from_str(USER).unwrap();
        let flags: Vec<String> = flags.iter().map(|f| (*f).to_owned()).collect();
        let out = render_session_config(&user, &flags, |name| {
            (name == "GATEWAY_KEY").then(|| "gw-secret".to_owned())
        });
        let table = toml::from_str(&out.toml).expect("the rendered file reads");
        (out, table)
    }

    #[test]
    fn a_session_config_holds_the_provider_in_use_and_no_secret() {
        let (out, table) = rendered(&[]);
        assert!(
            !out.toml.contains("sk-"),
            "no key in the file: {}",
            out.toml
        );
        assert!(!out.toml.contains("cloud-token"), "{}", out.toml);
        let providers = table["providers"].as_table().unwrap();
        assert_eq!(providers["default"].as_str(), Some("anthropic"));
        assert_eq!(
            providers["anthropic"]["apiKey"].as_str(),
            Some("$ORRERY_KEY_PROVIDERS_ANTHROPIC")
        );
        assert_eq!(providers["anthropic"]["model"].as_str(), Some("claude-x"));
        assert!(
            providers.get("openai").is_none(),
            "another provider: {}",
            out.toml
        );
        assert!(providers.get("gateway").is_none(), "{}", out.toml);
        assert!(table.get("cloud").is_none() && table.get("node").is_none());
        assert_eq!(table["budget"]["maxTurns"].as_integer(), Some(40));
        assert!(table["permissions"]["deny"].is_array());
        assert_eq!(
            out.secrets,
            vec!["ORRERY_KEY_PROVIDERS_ANTHROPIC=sk-ant-secret".to_owned()],
            "only the key in use rides the environment"
        );
        let env = out.env();
        assert!(
            env.iter()
                .any(|e| e.starts_with(&format!("{SESSION_CONFIG_ENV}=")))
        );
        assert!(!env.iter().any(|e| e.contains("sk-openai-secret")));
    }

    #[test]
    fn a_provider_flag_and_a_variable_reference_are_carried() {
        let (out, table) = rendered(&["gateway"]);
        let providers = table["providers"].as_table().unwrap();
        assert_eq!(
            providers["gateway"]["apiKey"].as_str(),
            Some("$GATEWAY_KEY")
        );
        assert!(out.secrets.contains(&"GATEWAY_KEY=gw-secret".to_owned()));
        assert!(providers.get("openai").is_none());
        // Nothing configured at all: an empty file, no secrets.
        let empty = render_session_config(&toml::Table::new(), &[], |_| None);
        assert!(empty.secrets.is_empty());
        assert_eq!(
            provider_flags(&[
                "--provider".into(),
                "fixture:/x.jsonl".into(),
                "--provider".into(),
                "gateway".into(),
            ]),
            vec!["gateway".to_owned()]
        );
    }

    #[test]
    fn fixture_directories_each_get_their_own_mount() {
        assert_eq!(fixture_mount(0), format!("{FIXTURE_DIR}/0"));
        assert_ne!(fixture_mount(0), fixture_mount(1));
    }

    /// Found in the ADE run (item 6): a failed `git worktree add -b` left
    /// the branch `agent/<tag>` behind. The failure is forced with a
    /// `post-checkout` hook that exits 1: git has made the branch and the
    /// worktree by then.
    #[test]
    fn a_failed_worktree_leaves_no_branch_and_no_directory() {
        let repo = tempfile::tempdir().unwrap();
        let run = |args: &[&str]| {
            let ok = orrery_ext_api::proc::command("git")
                .arg("-C")
                .arg(repo.path())
                .args(args)
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        };
        run(&["init", "-q"]);
        run(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "one",
        ]);
        let hooks = repo.path().join(".git").join("hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        std::fs::write(
            hooks.join("post-checkout"),
            "#!/bin/sh
echo 'forced failure' >&2
exit 1
",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(
                hooks.join("post-checkout"),
                std::fs::Permissions::from_mode(0o755),
            )
            .unwrap();
        }
        let root = tempfile::tempdir().unwrap();
        let spec = NewSession {
            repo: Some(repo.path().display().to_string()),
            ..NewSession::default()
        };
        let why = prepare(&spec, root.path(), "t1", None).unwrap_err();
        assert!(why.contains("forced failure"), "the real cause: {why}");
        assert!(!has_branch(repo.path(), "agent/t1"), "branch left: {why}");
        assert!(!root.path().join("worktrees").join("t1").exists());
        let list = git(Some(repo.path()), &["worktree", "list", "--porcelain"]).unwrap();
        assert!(!list.contains("t1"), "{list}");
        // A second try with the cause gone works: nothing stands in its way.
        std::fs::remove_file(hooks.join("post-checkout")).unwrap();
        let made = prepare(&spec, root.path(), "t1", None).unwrap();
        assert!(has_branch(repo.path(), "agent/t1"));
        made.remove();
    }

    #[test]
    fn a_path_too_long_is_named_not_taken_for_a_missing_branch() {
        let ws = Path::new("C:/very/long/workspace/worktrees/0199e0c1-1111-7222-8333-944455556666");
        let why = why_not_made(
            "`git worktree add` failed: error: unable to create file src/a/b/c.rs: Filename too long",
            "HEAD",
            ws,
        );
        assert!(
            why.contains("path is too long") && why.contains("node.workspaces"),
            "{why}"
        );
        assert!(
            why.contains("core.longpaths") && why.contains(&ws.display().to_string()),
            "{why}"
        );
        assert!(!why.contains("does the branch"), "{why}");
        // The ADE run's wording (item 6).
        let why = why_not_made("fatal: '$GIT_DIR' too big", "HEAD", ws);
        assert!(why.contains("path is too long"), "{why}");
        let why = why_not_made("fatal: invalid reference: nope", "nope", ws);
        assert!(why.contains("does the branch `nope` exist?"), "{why}");
    }

    #[test]
    fn push_and_pr_are_known_by_name() {
        assert_eq!(push_verb("git.push"), Some("push"));
        assert_eq!(push_verb("git__pr"), Some("pr"));
        assert_eq!(push_verb("builtin.shell"), None);
        assert_eq!(push_verb("npm.push"), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host_row(id: &str, workspace: &Path, ran: bool) -> HostRecord {
        HostRecord {
            id: id.to_owned(),
            kernel: format!("k-{id}"),
            prepared: Prepared {
                workspace: workspace.to_path_buf(),
                ..Prepared::default()
            },
            agent: "default".to_owned(),
            model: Some("fixture".to_owned()),
            store: workspace.join("state"),
            started_ms: 1_700_000_000_000,
            last_activity: Some(1_700_000_100),
            ran,
            hibernated_at: None,
        }
    }

    #[test]
    fn the_host_ledger_round_trips_through_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = HostLedger::open(dir.path());
        assert!(ledger.rows().is_empty(), "no file yet: nothing held");
        let mut on_repo = host_row("r1", dir.path(), false);
        on_repo.prepared.repo = Some(RepoInfo {
            repo: "https://example.com/a.git".into(),
            branch: "agent/r1".into(),
            workspace: dir.path().display().to_string(),
        });
        on_repo.prepared.made = true;
        ledger.put(host_row("s1", dir.path(), true));
        ledger.put(on_repo.clone());
        ledger.update("s1", |r| r.last_activity = Some(42));
        // Replacing a row by its id, not appending a second.
        ledger.put(on_repo.clone());

        let read = HostLedger::read(&dir.path().join(HOST_SESSIONS));
        assert_eq!(read.len(), 2, "{read:?}");
        assert_eq!(read[0].last_activity, Some(42));
        assert_eq!(read[1], on_repo, "every field survives the file");
        // A second ledger on the same directory (the next node) reads it.
        assert_eq!(HostLedger::open(dir.path()).rows(), read);

        ledger.forget("s1");
        let read = HostLedger::read(&dir.path().join(HOST_SESSIONS));
        assert_eq!(
            read.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["r1"]
        );
        assert!(
            !dir.path().join("host-sessions.json.tmp").exists(),
            "written whole, through a temporary file"
        );
    }

    #[test]
    fn a_clean_down_hibernates_every_host_session_and_keeps_earlier_times() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = HostLedger::open(dir.path());
        let mut earlier = host_row("old", dir.path(), true);
        earlier.hibernated_at = Some(100);
        ledger.put(earlier);
        ledger.put(host_row("live", dir.path(), true));
        ledger.hibernate_all(500);
        let read = HostLedger::read(&dir.path().join(HOST_SESSIONS));
        assert_eq!(read[0].hibernated_at, Some(100));
        assert_eq!(read[1].hibernated_at, Some(500));
    }

    #[test]
    fn a_crash_recovers_host_sessions_from_the_last_write() {
        let dir = tempfile::tempdir().unwrap();
        {
            // The node that crashed: rows written on start and on each run,
            // never `hibernate_all`.
            let ledger = HostLedger::open(dir.path());
            ledger.put(host_row("ran", dir.path(), false));
            ledger.update("ran", |r| r.ran = true);
            ledger.put(host_row("empty", dir.path(), false));
            ledger.put(host_row("gone", &dir.path().join("deleted"), true));
            let mut repo = host_row("repo", dir.path(), false);
            repo.prepared.repo = Some(RepoInfo::default());
            ledger.put(repo);
        }
        let next = HostLedger::open(dir.path());
        let back = next.restore(900);
        let ids: Vec<&str> = back.iter().map(|r| r.id.as_str()).collect();
        // Nothing ran on no repository: not brought back (the new node opens
        // a fresh session anyway). Its workspace gone: nothing to resume in.
        assert_eq!(ids, ["ran", "repo"]);
        assert!(
            back.iter().all(|r| r.hibernated_at == Some(900)),
            "a crash leaves no hibernation time: it is the restart's"
        );
        // The ledger keeps exactly what came back.
        assert_eq!(HostLedger::read(&dir.path().join(HOST_SESSIONS)), back);
        // A row a clean `down` stamped keeps its time.
        next.update("ran", |r| r.hibernated_at = Some(10));
        assert_eq!(next.restore(2000)[0].hibernated_at, Some(10));
    }

    #[test]
    fn the_sweep_ends_host_sessions_hibernated_past_retention() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = HostLedger::open(dir.path());
        let mut old = host_row("old", dir.path(), true);
        old.hibernated_at = Some(0);
        let mut young = host_row("young", dir.path(), true);
        young.hibernated_at = Some(1_000_000 - 60);
        ledger.put(old);
        ledger.put(young);
        ledger.put(host_row("awake", dir.path(), true));
        let ended = Mutex::new(Vec::new());
        let end = |id: &str| {
            ended.lock().unwrap().push(id.to_owned());
            false
        };
        // 14 days of retention, one day per 1000 s.
        ledger.sweep_now(14, 14_000, 1_000_000, &end);
        assert_eq!(*ended.lock().unwrap(), ["old"]);
        let ids: Vec<String> = ledger.rows().into_iter().map(|r| r.id).collect();
        assert_eq!(
            ids,
            ["young", "awake"],
            "an end the table refused still forgets it"
        );
    }

    fn leaked() -> &'static Activity {
        Box::leak(Box::new(Activity::new()))
    }

    #[test]
    fn one_push_per_session_and_none_per_prompt_after_an_expiry() {
        let a = leaked();
        // A crash loop: the diagnosis and the heartbeat both see `failed`.
        assert!(a.may_push("s", "failed", false));
        assert!(!a.may_push("s", "failed", true), "one push for one event");
        assert!(a.may_push("t", "needs", true), "another session is its own");
        // Consent: a prompt expired unanswered; the next prompts are held,
        // the diagnosis is not, and the person's message lifts the hold.
        a.hold_needs("u", true);
        assert!(!a.may_push("u", "needs", true));
        assert!(a.may_push("u", "needs", false));
        a.hold_needs("u", false);
        a.pushed.lock().unwrap().clear();
        assert!(a.may_push("u", "needs", true));
    }

    #[test]
    fn activity_counts_turns_tokens_cost_and_errors_off_the_frames() {
        let a = leaked();
        let hub = Hub::new("s1");
        a.track("s1", &hub, "started");
        hub.publish_agui(vec![
            orrery_agui::AguiEvent::RunStarted {
                thread_id: "s1".into(),
                run_id: "1".into(),
            },
            orrery_agui::AguiEvent::RunFinished {
                thread_id: "s1".into(),
                run_id: "1".into(),
                result: Some(serde_json::json!({
                    "input_tokens": 120, "output_tokens": 30, "cache_hits": 0, "micro_usd": 2500
                })),
            },
            orrery_agui::AguiEvent::RunStarted {
                thread_id: "s1".into(),
                run_id: "2".into(),
            },
            orrery_agui::AguiEvent::RunError {
                message: "provider said 529".into(),
                code: None,
            },
        ]);
        let (tokens, cost, m) = a.report("s1").expect("tracked");
        assert_eq!((tokens.input, tokens.output), (120, 30));
        assert_eq!(cost, Some(0.0025));
        assert_eq!(m.turns, Some(2));
        assert_eq!(m.last_error.as_deref(), Some("provider said 529"));
        assert!(m.last_activity_at.is_some());
        let lines: Vec<String> = a
            .lines_since("s1", None)
            .unwrap()
            .into_iter()
            .map(|l| l.text)
            .collect();
        assert_eq!(
            lines,
            [
                "started",
                "turn 1 started",
                "turn 1 finished · 120 in / 30 out tokens",
                "turn 2 started",
                "turn failed: provider said 529",
            ]
        );
    }

    #[test]
    fn the_log_ring_is_bounded_and_read_after_a_seq() {
        let a = leaked();
        let hub = Hub::new("s2");
        a.track("s2", &hub, "started");
        for i in 0..(LOG_RING + 20) {
            a.log("s2", "info", "node", &format!("line {i}"));
        }
        let all = a.lines_since("s2", None).unwrap();
        assert_eq!(all.len(), LOG_RING);
        assert_eq!(all.last().unwrap().text, format!("line {}", LOG_RING + 19));
        assert!(all.windows(2).all(|w| w[0].seq < w[1].seq));
        let since = all[all.len() - 3].seq;
        let tail = a.lines_since("s2", Some(since)).unwrap();
        assert_eq!(tail.len(), 2);
        assert!(a.lines_since("nobody", None).is_none());
        // A node that restarts starts its numbers past the old ones.
        assert!(
            Activity::new()
                .next
                .load(std::sync::atomic::Ordering::SeqCst)
                > 1_600_000_000_000
        );
    }

    #[test]
    fn setup_consent_and_hibernation_reach_the_log() {
        let a = leaked();
        let hub = Hub::new("s3");
        a.track("s3", &hub, "started in a container");
        let setup = |v: serde_json::Value| orrery_agui::AguiEvent::Custom {
            name: SETUP_EVENT.into(),
            value: v,
        };
        hub.publish_agui(vec![
            setup(serde_json::json!({ "phase": "started", "from_cache": true })),
            setup(
                serde_json::json!({ "phase": "install", "line": "\u{1b}[32mok\u{1b}[0m pnpm i" }),
            ),
            orrery_agui::AguiEvent::Custom {
                name: orrery_agui::CONSENT_REQUEST.into(),
                value: serde_json::json!({ "prompt": { "rule": "tool(builtin.shell)" } }),
            },
            setup(serde_json::json!({ "phase": "hibernated" })),
        ]);
        a.note_waiting("s3", true);
        a.note_waiting("s3", false);
        let lines: Vec<(String, &str)> = a
            .lines_since("s3", None)
            .unwrap()
            .into_iter()
            .map(|l| (l.text, l.source))
            .collect();
        assert_eq!(
            lines,
            [
                ("started in a container".to_owned(), "node"),
                ("container started from the repo's cache".to_owned(), "node"),
                ("ok pnpm i".to_owned(), "setup"),
                ("consent asked (tool(builtin.shell))".to_owned(), "node"),
                ("container hibernated".to_owned(), "node"),
                ("consent answered".to_owned(), "node"),
            ]
        );
        a.retain(&[]);
        assert!(a.report("s3").is_none());
    }

    #[test]
    fn the_serve_log_read_restarts_on_a_shorter_file() {
        let line = serve_log_read(4096);
        assert!(line.contains("o=4096"), "{line}");
        assert!(line.contains("[ \"$n\" -lt \"$o\" ] && o=0"), "{line}");
        assert!(line.contains("head -c 65536"), "{line}");
        assert_eq!(level_of("2026-10-13T10:00:00Z  WARN orrery: slow"), "warn");
        assert_eq!(level_of("2026-10-13T10:00:00Z ERROR orrery: no"), "error");
        assert_eq!(
            plain("\u{1b}[2m10:00\u{1b}[0m  INFO hi\r"),
            "10:00  INFO hi"
        );
    }

    #[test]
    fn a_url_gets_one_clone_directory() {
        assert!(is_url("https://github.com/o/r.git"));
        assert!(is_url("git@github.com:o/r.git"));
        assert!(!is_url("C:\\work\\r"));
        let a = clone_dir_name("https://github.com/o/r.git");
        assert!(a.starts_with("r-"), "{a}");
        assert_eq!(a, clone_dir_name("https://github.com/o/r.git"));
        assert_ne!(a, clone_dir_name("https://gitlab.com/o/r.git"));
    }

    #[test]
    fn retag_names_the_nodes_session() {
        let ev = orrery_agui::AguiEvent::RunStarted {
            thread_id: "inner".into(),
            run_id: "r".into(),
        };
        let out = serde_json::to_value(retag(ev, "inner", "outer")).unwrap();
        assert_eq!(out["threadId"], "outer");
    }

    #[test]
    fn the_brief_quotes_the_failure_and_the_proposal() {
        let brief = self_heal_brief_text(
            "`npm ci` in `.` (exit 1)",
            &["npm ERR! missing lockfile".to_owned()],
            &orrery_runner::EnvironmentManifest::default(),
        );
        assert!(brief.contains("npm ERR! missing lockfile"));
        assert!(brief.contains(".orrery/environment.toml"));
        assert!(brief.contains("`npm ci`"));
    }
}
