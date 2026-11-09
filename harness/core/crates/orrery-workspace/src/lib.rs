//! The person's own git and file actions on a session's workspace (harness
//! decision 0051): read a file, commit, push.
//!
//! **Not tools.** The git extension's `GitTools` bundle is what the agent
//! calls, through the broker, under a policy token. These functions are what
//! the node calls when the **person** asks (`workspace.read`,
//! `workspace.commit`, `workspace.push`), reached through `orrery-harness`.
//! They are core's (decision 0051), so they live in core: the facade names
//! no extension crate to reach them (plan 39 P9), and `orrery-ext-git`
//! re-exports this crate as its `workspace` module. No token, no consent prompt: the
//! person is not asking anybody's permission to commit their own work. The
//! node records each call as the person's in its audit stream.
//!
//! Commit and push run the system `git` with an argv, never a shell, as the
//! write verbs do; push needs credential helpers and SSH agents that
//! gitoxide does not speak. `GIT_TERMINAL_PROMPT=0` and a time limit make
//! sure nothing waits on a prompt nobody can see.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use orrery_proto::workspace::READ_CAP_BYTES;
use orrery_proto::{
    WorkspaceCommitted, WorkspaceErrorCode, WorkspaceFailure, WorkspaceFile, WorkspacePushed,
};

/// How long a commit (hooks included) or a push may take.
pub const GIT_TIMEOUT: Duration = Duration::from_secs(120);

/// How much of a file is looked at to tell text from binary.
const SNIFF: usize = 8000;

/// Why a workspace action was refused. Each has a stable [`code`](Self::code)
/// and a message that says the fix.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WorkspaceError {
    /// A field is missing or empty.
    #[error("{0}")]
    BadRequest(String),
    /// The path leaves the workspace.
    #[error(
        "`{path}` is outside this session's workspace ({workspace}): name a path inside it, relative to its root"
    )]
    Outside {
        /// As asked.
        path: String,
        /// The workspace.
        workspace: String,
    },
    /// No file there.
    #[error("`{path}` does not exist in this session's workspace ({workspace})")]
    NotFound {
        /// As asked.
        path: String,
        /// The workspace.
        workspace: String,
    },
    /// A directory.
    #[error("`{0}` is a directory, not a file: name a file in it")]
    NotAFile(String),
    /// Over the cap.
    #[error(
        "`{path}` is {bytes} bytes; files over {cap} bytes are not opened here: open it on the machine, or in IDE mode"
    )]
    TooLarge {
        /// As asked.
        path: String,
        /// Its size.
        bytes: u64,
        /// The cap.
        cap: u64,
    },
    /// Not text.
    #[error("`{0}` is binary (not UTF-8 text), so it is not shown as text: open it on the machine")]
    Binary(String),
    /// Not a git repository.
    #[error(
        "{0} is not a git repository, so there is nothing to commit or push: `git init` it, or start the session on a repository"
    )]
    NotARepository(String),
    /// Nothing changed.
    #[error("nothing to commit in {0}: change a file first, or name `paths` that have changes")]
    NothingToCommit(String),
    /// git has no name or e-mail.
    #[error(
        "git does not know who is committing: set it on the machine with `git config --global user.name \"Your Name\"` and `git config --global user.email you@example.com`"
    )]
    NoIdentity,
    /// No remote.
    #[error("{0} has no remote to push to: add one there with `git remote add origin <url>`")]
    NoRemote(String),
    /// git is not installed.
    #[error("could not run git ({0}): install git on this machine and put it on PATH")]
    GitMissing(String),
    /// git refused.
    #[error("`git {args}` failed: {said}")]
    Git {
        /// What was run, after `git`.
        args: String,
        /// What it said.
        said: String,
    },
    /// The file system refused.
    #[error("{0}")]
    Io(String),
}

impl WorkspaceError {
    /// Its stable code.
    #[must_use]
    pub fn code(&self) -> WorkspaceErrorCode {
        match self {
            Self::BadRequest(_) => WorkspaceErrorCode::BadRequest,
            Self::Outside { .. } => WorkspaceErrorCode::OutsideWorkspace,
            Self::NotFound { .. } => WorkspaceErrorCode::NotFound,
            Self::NotAFile(_) => WorkspaceErrorCode::NotAFile,
            Self::TooLarge { .. } => WorkspaceErrorCode::TooLarge,
            Self::Binary(_) => WorkspaceErrorCode::Binary,
            Self::NotARepository(_) => WorkspaceErrorCode::NotARepository,
            Self::NothingToCommit(_) => WorkspaceErrorCode::NothingToCommit,
            Self::NoIdentity => WorkspaceErrorCode::NoIdentity,
            Self::NoRemote(_) => WorkspaceErrorCode::NoRemote,
            Self::GitMissing(_) => WorkspaceErrorCode::GitMissing,
            Self::Git { .. } => WorkspaceErrorCode::Git,
            Self::Io(_) => WorkspaceErrorCode::Io,
        }
    }
}

impl From<WorkspaceError> for WorkspaceFailure {
    fn from(e: WorkspaceError) -> Self {
        WorkspaceFailure::new(e.code(), e.to_string())
    }
}

/// `path` as a path under `root`, refused when its `..`s climb out. Lexical:
/// nothing outside is touched to find out.
fn inside(root: &Path, path: &str) -> Result<PathBuf, WorkspaceError> {
    let outside = || WorkspaceError::Outside {
        path: path.to_owned(),
        workspace: root.display().to_string(),
    };
    let asked = Path::new(path);
    let relative = if asked.is_absolute() {
        let canon_root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        asked
            .strip_prefix(root)
            .or_else(|_| asked.strip_prefix(&canon_root))
            .map_err(|_| outside())?
            .to_path_buf()
    } else {
        asked.to_path_buf()
    };
    let mut kept: Vec<Component<'_>> = Vec::new();
    for part in relative.components() {
        match part {
            Component::Normal(_) => kept.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                if kept.pop().is_none() {
                    return Err(outside());
                }
            }
            Component::RootDir | Component::Prefix(_) => return Err(outside()),
        }
    }
    let mut out = root.to_path_buf();
    out.extend(kept);
    Ok(out)
}

/// Read one file of the workspace as text: bounded to `root` (a symbolic link
/// that leads out is refused), at most [`READ_CAP_BYTES`], UTF-8 only.
///
/// # Errors
///
/// [`WorkspaceError`]: outside, not found, a directory, too large, binary, or
/// what the file system said.
pub fn read(root: &Path, path: &str) -> Result<WorkspaceFile, WorkspaceError> {
    if path.trim().is_empty() {
        return Err(WorkspaceError::BadRequest(
            "`workspace.read` names the `path` to read, relative to the workspace".to_owned(),
        ));
    }
    let target = inside(root, path)?;
    let not_found = || WorkspaceError::NotFound {
        path: path.to_owned(),
        workspace: root.display().to_string(),
    };
    if !target.exists() {
        return Err(not_found());
    }
    let canon_root = root
        .canonicalize()
        .map_err(|e| WorkspaceError::Io(format!("{}: {e}", root.display())))?;
    let canon = target.canonicalize().map_err(|_| not_found())?;
    if !canon.starts_with(&canon_root) {
        return Err(WorkspaceError::Outside {
            path: path.to_owned(),
            workspace: root.display().to_string(),
        });
    }
    let meta =
        std::fs::metadata(&canon).map_err(|e| WorkspaceError::Io(format!("`{path}`: {e}")))?;
    // Only a regular file: opening a FIFO or a device would wait forever.
    if !meta.is_file() {
        return Err(WorkspaceError::NotAFile(path.to_owned()));
    }
    if meta.len() > READ_CAP_BYTES {
        return Err(WorkspaceError::TooLarge {
            path: path.to_owned(),
            bytes: meta.len(),
            cap: READ_CAP_BYTES,
        });
    }
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0));
    std::fs::File::open(&canon)
        .and_then(|f| f.take(READ_CAP_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| WorkspaceError::Io(format!("`{path}`: {e}")))?;
    if bytes.len() as u64 > READ_CAP_BYTES {
        return Err(WorkspaceError::TooLarge {
            path: path.to_owned(),
            bytes: bytes.len() as u64,
            cap: READ_CAP_BYTES,
        });
    }
    if bytes[..bytes.len().min(SNIFF)].contains(&0) {
        return Err(WorkspaceError::Binary(path.to_owned()));
    }
    let size = bytes.len() as u64;
    let text = String::from_utf8(bytes).map_err(|_| WorkspaceError::Binary(path.to_owned()))?;
    Ok(WorkspaceFile {
        path: path.to_owned(),
        text,
        bytes: size,
        base: false,
    })
}

/// What one `git` run said.
/// `workspace.read` with `base`: the file as git's index holds it, the side
/// the live changes are measured against (harness decision 0056). A file the
/// index does not hold (new, untracked) is `not_found`: a client shows it as
/// added.
///
/// # Errors
///
/// What [`read`] refuses, plus `not_a_repository` and `git_missing`.
pub fn read_base(root: &Path, path: &str) -> Result<WorkspaceFile, WorkspaceError> {
    if path.trim().is_empty() {
        return Err(WorkspaceError::BadRequest(
            "`workspace.read` names the `path` to read, relative to the workspace".to_owned(),
        ));
    }
    let target = inside(root, path)?;
    repository(root)?;
    let rel = target
        .strip_prefix(root)
        .unwrap_or(&target)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/");
    // `:./x` is the index entry relative to `-C root`, so a workspace inside
    // a larger repository reads its own file.
    let spec = format!(":./{rel}");
    let ran = run(root, &["show", &spec], GIT_TIMEOUT)?;
    if ran.timed_out {
        return Err(WorkspaceError::Git {
            args: format!("show {spec}"),
            said: format!("timed out after {} s", GIT_TIMEOUT.as_secs()),
        });
    }
    if !ran.ok {
        return Err(WorkspaceError::NotFound {
            path: path.to_owned(),
            workspace: root.display().to_string(),
        });
    }
    // `run` reads stdout lossily: a replacement character means it was not UTF-8.
    let not_text = ran.stdout.contains('\u{FFFD}');
    let bytes = ran.stdout.into_bytes();
    if bytes.len() as u64 > READ_CAP_BYTES {
        return Err(WorkspaceError::TooLarge {
            path: path.to_owned(),
            bytes: bytes.len() as u64,
            cap: READ_CAP_BYTES,
        });
    }
    if not_text || bytes[..bytes.len().min(SNIFF)].contains(&0) {
        return Err(WorkspaceError::Binary(path.to_owned()));
    }
    let size = bytes.len() as u64;
    let text = String::from_utf8(bytes).map_err(|_| WorkspaceError::Binary(path.to_owned()))?;
    Ok(WorkspaceFile {
        path: path.to_owned(),
        text,
        bytes: size,
        base: true,
    })
}

struct Ran {
    ok: bool,
    timed_out: bool,
    stdout: String,
    stderr: String,
}

impl Ran {
    /// stderr, else stdout.
    fn said(&self) -> String {
        if self.stderr.trim().is_empty() {
            self.stdout.trim().to_owned()
        } else {
            self.stderr.trim().to_owned()
        }
    }
}

/// Run `git -C root <args>`, no prompt, within `limit`.
fn run(root: &Path, args: &[&str], limit: Duration) -> Result<Ran, WorkspaceError> {
    let mut child = orrery_ext_api::proc::command("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| WorkspaceError::GitMissing(e.to_string()))?;
    let pump = |mut r: Box<dyn std::io::Read + Send>| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = r.read_to_end(&mut buf);
            let _ = tx.send(String::from_utf8_lossy(&buf).into_owned());
        });
        rx
    };
    let out = child.stdout.take().map(|s| pump(Box::new(s)));
    let err = child.stderr.take().map(|s| pump(Box::new(s)));
    let deadline = Instant::now() + limit;
    let (status, timed_out) = loop {
        match child.try_wait() {
            Ok(Some(status)) => break (Some(status), false),
            Ok(None) if Instant::now() >= deadline => {
                // Our own child, by its handle: nothing else is touched.
                let _ = child.kill();
                let _ = child.wait();
                break (None, true);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(WorkspaceError::Io(format!("git: {e}"))),
        }
    };
    // Bounded: a hook or an `ssh` that git started can hold the pipes open
    // after git itself is gone, and a plain join would wait for it forever.
    let take = |h: Option<std::sync::mpsc::Receiver<String>>| {
        h.and_then(|h| h.recv_timeout(Duration::from_secs(2)).ok())
            .unwrap_or_default()
    };
    Ok(Ran {
        ok: status.is_some_and(|s| s.success()),
        timed_out,
        stdout: take(out),
        stderr: take(err),
    })
}

/// [`run`], and its stdout when it worked.
fn git_ok(root: &Path, args: &[&str], limit: Duration) -> Result<String, WorkspaceError> {
    let ran = run(root, args, limit)?;
    if ran.ok {
        return Ok(ran.stdout.trim().to_owned());
    }
    let said = if ran.timed_out {
        format!("timed out after {} s", limit.as_secs())
    } else {
        ran.said()
    };
    if said.contains("Please tell me who you are") || said.contains("unable to auto-detect email") {
        return Err(WorkspaceError::NoIdentity);
    }
    Err(WorkspaceError::Git {
        args: args.join(" "),
        said,
    })
}

/// The repository's top, or why `root` is not one.
fn repository(root: &Path) -> Result<(), WorkspaceError> {
    if !root.is_dir() {
        return Err(WorkspaceError::Io(format!(
            "the session's workspace {} is gone from the disk",
            root.display()
        )));
    }
    git_ok(root, &["rev-parse", "--show-toplevel"], GIT_TIMEOUT)
        .map(drop)
        .map_err(|e| match e {
            WorkspaceError::Git { .. } => {
                WorkspaceError::NotARepository(root.display().to_string())
            }
            other => other,
        })
}

/// Commit the workspace's changes: every change when `paths` is `None` (new,
/// modified and deleted files), else only those paths. Answers the new
/// commit's sha.
///
/// # Errors
///
/// [`WorkspaceError`]: an empty message, a path outside, not a repository,
/// nothing to commit, no identity, or what git said.
pub fn commit(
    root: &Path,
    message: &str,
    paths: Option<&[String]>,
) -> Result<WorkspaceCommitted, WorkspaceError> {
    if message.trim().is_empty() {
        return Err(WorkspaceError::BadRequest(
            "`workspace.commit` needs a `message`: say what the change does".to_owned(),
        ));
    }
    let paths: Option<Vec<String>> = match paths {
        Some([]) => {
            return Err(WorkspaceError::BadRequest(
                "`paths` is empty: name the files to commit, or leave `paths` out to commit every change".to_owned(),
            ));
        }
        Some(list) => Some(
            list.iter()
                .map(|p| {
                    inside(root, p)?;
                    Ok(p.clone())
                })
                .collect::<Result<_, WorkspaceError>>()?,
        ),
        None => None,
    };
    repository(root)?;
    let mut add = vec!["add", "-A", "--"];
    if let Some(list) = &paths {
        add.extend(list.iter().map(String::as_str));
    }
    git_ok(root, &add, GIT_TIMEOUT)?;
    let mut staged = vec!["diff", "--cached", "--quiet", "--"];
    if let Some(list) = &paths {
        staged.extend(list.iter().map(String::as_str));
    }
    let ran = run(root, &staged, GIT_TIMEOUT)?;
    if ran.ok {
        return Err(WorkspaceError::NothingToCommit(root.display().to_string()));
    }
    let mut args = vec!["commit", "-q", "-m", message];
    if let Some(list) = &paths {
        args.push("--");
        args.extend(list.iter().map(String::as_str));
    }
    git_ok(root, &args, GIT_TIMEOUT)?;
    let sha = git_ok(root, &["rev-parse", "HEAD"], GIT_TIMEOUT)?;
    Ok(WorkspaceCommitted { sha })
}

/// Push the workspace's branch: to its upstream when it has one, else to
/// `origin` (or the only remote) as the same name, setting the upstream.
/// `ok: false` with git's words when the remote refused it.
///
/// # Errors
///
/// [`WorkspaceError`]: not a repository, no remote, git missing.
pub fn push(root: &Path) -> Result<WorkspacePushed, WorkspaceError> {
    push_within(root, GIT_TIMEOUT)
}

/// [`push`], with a time limit of the caller's.
///
/// # Errors
///
/// As [`push`].
pub fn push_within(root: &Path, limit: Duration) -> Result<WorkspacePushed, WorkspaceError> {
    repository(root)?;
    let remotes = git_ok(root, &["remote"], GIT_TIMEOUT)?;
    let remotes: Vec<&str> = remotes
        .lines()
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .collect();
    let remote = if remotes.contains(&"origin") {
        "origin"
    } else if let Some(first) = remotes.first() {
        first
    } else {
        return Err(WorkspaceError::NoRemote(root.display().to_string()));
    };
    let upstream = run(
        root,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
        GIT_TIMEOUT,
    )?;
    let args: Vec<&str> = if upstream.ok {
        vec!["push"]
    } else {
        vec!["push", "--set-upstream", remote, "HEAD"]
    };
    let ran = run(root, &args, limit)?;
    let mut output = [ran.stderr.trim(), ran.stdout.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if ran.timed_out {
        output = format!(
            "{output}\n`git push` did not finish in {} s and was stopped: can this machine reach the remote without a prompt (credentials, SSH key)?",
            limit.as_secs()
        )
        .trim()
        .to_owned();
    }
    Ok(WorkspacePushed { ok: ran.ok, output })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_refuses_a_climb_out() {
        let root = Path::new("/w/s");
        assert!(inside(root, "a/../b.txt").is_ok());
        assert!(matches!(
            inside(root, "../x"),
            Err(WorkspaceError::Outside { .. })
        ));
        assert!(matches!(
            inside(root, "a/../../x"),
            Err(WorkspaceError::Outside { .. })
        ));
    }

    #[test]
    fn every_error_has_its_code() {
        assert_eq!(
            WorkspaceError::NoIdentity.code(),
            WorkspaceErrorCode::NoIdentity
        );
        let f: WorkspaceFailure = WorkspaceError::Binary("x".into()).into();
        assert_eq!(f.code, WorkspaceErrorCode::Binary);
        assert!(f.message.contains("binary"), "{}", f.message);
    }
}
