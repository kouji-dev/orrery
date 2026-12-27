//! A session on a repository: its clone, its worktree and branch, and their
//! undoing. Split out of [`super::node_sessions`], whose module doc tells the
//! whole story.

use std::path::{Path, PathBuf};

use orrery_proto::SessionId;
use orrery_transport::node::{NewSession, RepoInfo};
use serde::{Deserialize, Serialize};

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
    /// The profile `sessions.new { agent }` or the node's `--profile` named
    /// (decision 0061 §4), kept so a resumed session runs it again, on the
    /// rules a named profile gets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The folder a session started with `sessions.new { folder }` works in,
    /// `workspace` being its project root. `None`: any other session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<PathBuf>,
}

pub(super) fn git(cwd: Option<&Path>, args: &[&str]) -> Result<String, String> {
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
        profile: None,
        cwd: None,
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
        profile: None,
        cwd: None,
    })
}

/// `sessions.new { folder }`: the session works in `folder` as it is, its
/// root found as the CLI finds it there (decision 0116 §1). Nothing is made,
/// so ending it removes nothing.
///
/// # Errors
///
/// A folder that cannot be used, with what to name instead.
pub fn prepare_folder(folder: &str, spec: &NewSession) -> Result<Prepared, String> {
    for (field, value) in [("repo", &spec.repo), ("branch", &spec.branch)] {
        if value.as_deref().is_some_and(|v| !v.trim().is_empty()) {
            return Err(format!(
                "`folder` is worked in as it is and does not go with `{field}`: leave one of the two out"
            ));
        }
    }
    let path = Path::new(folder);
    if !path.is_absolute() {
        return Err(format!(
            "`folder` must be an absolute path on the node's machine (got `{folder}`)"
        ));
    }
    // Before the disk is asked: looking at a network path connects to it.
    check_links(folder, path, &mut MAX_LINKS.clone())?;
    match std::fs::metadata(path) {
        Ok(found) if found.is_dir() => {}
        Ok(_) => {
            return Err(format!(
                "`folder` names `{folder}`, which is not a folder: name the one that holds it"
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "`folder` names `{folder}`, which does not exist on the node's machine: make it, or name another"
            ));
        }
        Err(e) => {
            return Err(format!(
                "`folder` names `{folder}`, which cannot be read ({e}): check its permissions, or name another"
            ));
        }
    }
    let (workspace, cwd) = orrery_config::layer::locate(None, path);
    // A mapped drive is a network path once resolved.
    check_local(folder, &cwd.to_string_lossy())?;
    Ok(Prepared {
        workspace,
        cwd: Some(cwd),
        ..Prepared::default()
    })
}

/// The file tools refuse every network and device path, so a session there
/// could read and write nothing.
fn check_local(folder: &str, real: &str) -> Result<(), String> {
    if orrery_policy::r#match::is_network_or_device(real) {
        return Err(format!(
            "`folder` names `{folder}`, a network or device path, or a drive mapped to one: Orrery works on this machine's own disks only; copy or clone it to one, and name that"
        ));
    }
    Ok(())
}

const MAX_LINKS: u8 = 200;

/// [`check_local`] for `path` and every link on the way to it, each read and
/// not followed. A mapped drive is no link: only resolving it says so.
fn check_links(folder: &str, path: &Path, left: &mut u8) -> Result<(), String> {
    // The name Windows gives a volume mounted in a folder, which has no drive.
    if !path
        .as_os_str()
        .to_string_lossy()
        .starts_with(r"\\?\Volume{")
    {
        check_local(folder, &path.to_string_lossy())?;
    }
    let parts: Vec<&Path> = path.ancestors().collect();
    for part in parts.into_iter().rev() {
        if let Ok(to) = std::fs::read_link(part) {
            *left = left.checked_sub(1).ok_or_else(|| {
                format!("`folder` names `{folder}`, which goes through too many links: name the folder they lead to")
            })?;
            check_links(folder, &part.parent().unwrap_or(part).join(to), left)?;
        }
    }
    Ok(())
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
            // Copies, never links: a hard-linked object the agent rewrote
            // would be the source repo's object too.
            "--no-hardlinks",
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
        profile: None,
        cwd: None,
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

#[cfg(test)]
mod gap_tests {
    use super::*;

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

    /// Found in the desktop app run (item 6): a failed `git worktree add -b` left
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
        // The desktop app run's wording (item 6).
        let why = why_not_made("fatal: '$GIT_DIR' too big", "HEAD", ws);
        assert!(why.contains("path is too long"), "{why}");
        let why = why_not_made("fatal: invalid reference: nope", "nope", ws);
        assert!(why.contains("does the branch `nope` exist?"), "{why}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn a_network_or_device_folder_is_refused_without_looking_at_it() {
        let started = std::time::Instant::now();
        for folder in [
            r"\\server.invalid\s\a",
            "//server.invalid/s/a",
            r"\\?\UNC\server.invalid\s\a",
            r"\\.\pipe\x",
        ] {
            let said = prepare_folder(folder, &NewSession::default()).unwrap_err();
            assert!(said.contains("network or device"), "{folder}: {said}");
        }
        // And a local link to one, itself or on the way.
        let dir = tempfile::tempdir().unwrap();
        let (link, second) = (dir.path().join("link"), dir.path().join("second"));
        if std::os::windows::fs::symlink_dir(r"\\server.invalid\s", &link).is_ok() {
            std::os::windows::fs::symlink_dir("link", &second).unwrap();
            for folder in [link.join("a"), second.join("a"), second] {
                let folder = folder.to_str().unwrap();
                let said = prepare_folder(folder, &NewSession::default()).unwrap_err();
                assert!(said.contains("network or device"), "{folder}: {said}");
            }
        } else {
            eprintln!("skipped the links: this account may not make one");
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "it was looked for"
        );
        // A link that stays on this machine is a folder like any other.
        let (real, local) = (dir.path().join("real"), dir.path().join("local"));
        std::fs::create_dir(&real).unwrap();
        if std::os::windows::fs::symlink_dir(&real, &local).is_ok() {
            prepare_folder(local.to_str().unwrap(), &NewSession::default()).unwrap();
        }
        // What a mapped drive resolves to.
        let said = check_local(r"Z:\work", r"\\?\UNC\server\share\work").unwrap_err();
        assert!(said.contains(r"Z:\work"), "{said}");
        check_local(r"C:\work", r"C:\work").unwrap();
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

    /// The path as `prepare_folder` answers it.
    fn canonical(dir: &Path) -> PathBuf {
        orrery_config::layer::locate(Some(dir), dir).0
    }

    #[test]
    fn a_plain_folder_is_its_own_root_worked_in_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "a").unwrap();
        let folder = dir.path().display().to_string();
        let made = prepare_folder(&folder, &NewSession::default()).unwrap();
        let here = canonical(dir.path());
        assert_eq!(
            made,
            Prepared {
                workspace: here.clone(),
                cwd: Some(here),
                ..Prepared::default()
            },
            "in place: nothing made, no repository, no branch"
        );
        made.remove();
        assert!(dir.path().join("a.txt").is_file(), "ending removes nothing");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_folder_in_a_repository_keeps_the_repository_as_root() {
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("a/b");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        let made = prepare_folder(&inner.display().to_string(), &NewSession::default()).unwrap();
        assert_eq!(made.workspace, canonical(dir.path()));
        assert_eq!(made.cwd, Some(canonical(&inner)));
    }

    #[test]
    fn a_folder_that_cannot_be_used_is_refused_with_the_fix() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "a").unwrap();
        let here = dir.path().display().to_string();
        let bare = NewSession::default();
        let on_repo = NewSession {
            repo: Some(here.clone()),
            ..NewSession::default()
        };
        let on_branch = NewSession {
            branch: Some("main".into()),
            ..NewSession::default()
        };
        for (folder, spec, why) in [
            ("", &bare, "absolute"),
            ("some/folder", &bare, "absolute"),
            ("--upload-pack=x", &bare, "absolute"),
            (
                &*dir.path().join("gone").display().to_string(),
                &bare,
                "does not exist",
            ),
            (&*file.display().to_string(), &bare, "not a folder"),
            (&*here, &on_repo, "`repo`"),
            (&*here, &on_branch, "`branch`"),
        ] {
            let said = prepare_folder(folder, spec).unwrap_err();
            assert!(
                said.contains("`folder`") && said.contains(why),
                "{folder}: {said}"
            );
        }
    }

    /// The host ledger's rows: one written before `cwd` reads as none, and a
    /// session on no folder writes no key an older node would not know.
    #[test]
    fn an_old_row_has_no_cwd_and_a_new_one_says_it_only_for_a_folder() {
        let old = r#"{"workspace":"/w","source":null,"repo":null,"made":false}"#;
        let mut row: Prepared = serde_json::from_str(old).unwrap();
        assert_eq!(row.cwd, None);
        assert!(serde_json::to_value(&row).unwrap().get("cwd").is_none());
        row.cwd = Some(PathBuf::from("/w/inner"));
        let text = serde_json::to_string(&row).unwrap();
        assert_eq!(serde_json::from_str::<Prepared>(&text).unwrap(), row);
    }
}
