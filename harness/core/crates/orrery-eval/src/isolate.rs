//! One workspace per case, and nothing shared between them.
//!
//! Cases that share state are not cases, they are one long case with an
//! ordering bug, so isolation is not optional and there is no "reuse the
//! checkout" mode. A [`CaseWorkspace`] cleans itself up in `Drop`, which is
//! what makes the cleanup survive a panic in the middle of a case.
//!
//! Phase 9 ships worktree isolation only. [`Isolation::Container`] exists in
//! the enum and returns [`EvalError::Unsupported`] by name, because a case that
//! installs its own dependencies needs a container and pretending a worktree is
//! one would be worse than saying no (plan 16, open question 1).
//!
//! # git is one backend, not the definition
//!
//! A [`WorkspaceSpec::Repo`] case used to *mean* `git worktree add`: the argv
//! was written into [`Isolator::prepare`] and the matching `worktree remove`
//! into `Drop`. A repository that is not a git repository, or a machine with
//! no git on it at all, had nowhere to plug in.
//!
//! [`CaseIsolator`] is that seam. Core knows a case must get a private
//! directory and must give it back; [`GitWorktree`] is the implementation this
//! build defaults to, and is the old body, moved. See
//! `harness/docs/plans/19-extension-seams.md` task G.
//!
//! **On the name.** The trait would read better as `Isolator`, but that name
//! belongs to the per-case factory below, which `orrery-cli` and six test
//! files spell. Renaming it is a separate, mechanical change; this one leaves
//! every existing call site untouched.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::case::{EvalCase, WorkspaceSpec};
use crate::error::EvalError;
use crate::matrix::MatrixPoint;
use crate::run::Isolation;

/// A workspace an isolator handed out, and whatever it needs back to release it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prepared {
    /// Where the case runs.
    pub path: PathBuf,
    /// What it was made from, when releasing has to know — the repository a
    /// worktree was forked from, say. `None` when the directory is the whole
    /// story and removing it is the whole release.
    pub source: Option<PathBuf>,
}

impl Prepared {
    /// A workspace that is nothing but its directory.
    #[must_use]
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            source: None,
        }
    }

    /// A workspace that was forked from somewhere.
    #[must_use]
    pub fn from_source(path: impl Into<PathBuf>, source: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            source: Some(source.into()),
        }
    }
}

/// How a [`WorkspaceSpec::Repo`] case gets a private checkout, and gives it back.
///
/// Core knows the capability — a directory of its own, released when the case
/// is done — and nothing about version control. [`GitWorktree`] is one
/// implementation and has no standing beyond being the default.
pub trait CaseIsolator: std::fmt::Debug + Send + Sync {
    /// What this backend is called, for a message that has to name it.
    fn id(&self) -> &str;

    /// Make the workspace at `dir`. Its parent already exists.
    ///
    /// # Errors
    ///
    /// [`EvalError`] when the checkout cannot be made: the case has no
    /// workspace to run in, which is a runner failure rather than a result.
    fn prepare(
        &self,
        case: &EvalCase,
        point: &MatrixPoint,
        dir: &Path,
    ) -> Result<Prepared, EvalError>;

    /// Give it back. Called from `Drop`, so it cannot fail loudly: a best
    /// effort that leaves a stale registration behind beats a panic while
    /// unwinding.
    fn release(&self, prepared: &Prepared);
}

/// The default backend: `worktree add --detach`, and `worktree remove --force`
/// on the way out.
///
/// The removal is not optional bookkeeping. Without it the *source* repository
/// keeps a registration pointing at a directory that no longer exists, and the
/// next run trips over it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitWorktree {
    /// The program to run. A bare name is resolved on `PATH`; a path is taken
    /// as given, which is how a test points this somewhere else.
    pub program: String,
}

impl Default for GitWorktree {
    fn default() -> Self {
        Self {
            program: "git".to_owned(),
        }
    }
}

impl CaseIsolator for GitWorktree {
    fn id(&self) -> &str {
        "git-worktree"
    }

    fn prepare(
        &self,
        case: &EvalCase,
        _point: &MatrixPoint,
        dir: &Path,
    ) -> Result<Prepared, EvalError> {
        let WorkspaceSpec::Repo { repo, commit } = &case.workspace else {
            return Err(EvalError::Adapter {
                adapter: self.id().to_owned(),
                detail: format!("case `{}` is not a repository case", case.id),
            });
        };
        let mut args = vec![
            "worktree".to_owned(),
            "add".to_owned(),
            "--detach".to_owned(),
            dir.display().to_string(),
        ];
        if let Some(commit) = commit {
            args.push(commit.clone());
        }
        let out = orrery_ext_api::proc::command(&self.program)
            .current_dir(repo)
            .args(&args)
            .output()
            .map_err(|e| EvalError::Adapter {
                adapter: self.id().to_owned(),
                detail: format!("could not run {}: {e}", self.program),
            })?;
        if !out.status.success() {
            return Err(EvalError::Adapter {
                adapter: self.id().to_owned(),
                detail: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            });
        }
        Ok(Prepared::from_source(dir, repo))
    }

    fn release(&self, prepared: &Prepared) {
        let Some(repo) = &prepared.source else {
            return;
        };
        let _ = orrery_ext_api::proc::command(&self.program)
            .current_dir(repo)
            .args([
                "worktree",
                "remove",
                "--force",
                &prepared.path.display().to_string(),
            ])
            .output();
    }
}

/// Makes a fresh workspace per case.
#[derive(Debug, Clone)]
pub struct Isolator {
    base: PathBuf,
    isolation: Isolation,
    keep: bool,
    backend: Arc<dyn CaseIsolator>,
}

impl Isolator {
    /// Put case workspaces under `base`, isolating repository cases with git.
    #[must_use]
    pub fn new(base: impl Into<PathBuf>) -> Self {
        Self {
            base: base.into(),
            isolation: Isolation::Worktree,
            keep: false,
            backend: Arc::new(GitWorktree::default()),
        }
    }

    /// Isolate repository cases with something other than [`GitWorktree`].
    #[must_use]
    pub fn with_backend(mut self, backend: Arc<dyn CaseIsolator>) -> Self {
        self.backend = backend;
        self
    }

    /// Which backend repository cases go through.
    #[must_use]
    pub fn backend(&self) -> &Arc<dyn CaseIsolator> {
        &self.backend
    }

    /// Choose the isolation mode.
    #[must_use]
    pub const fn with_isolation(mut self, isolation: Isolation) -> Self {
        self.isolation = isolation;
        self
    }

    /// Leave the workspaces on disk after the run, for looking at a failure.
    #[must_use]
    pub const fn keeping(mut self, keep: bool) -> Self {
        self.keep = keep;
        self
    }

    /// Build the workspace one case will run in.
    ///
    /// # Errors
    ///
    /// [`EvalError::Unsupported`] for container isolation, [`EvalError::Io`]
    /// when the directory cannot be made, [`EvalError::Adapter`] when git
    /// refuses a worktree.
    pub fn prepare(
        &self,
        case: &EvalCase,
        point: &MatrixPoint,
    ) -> Result<CaseWorkspace, EvalError> {
        if self.isolation == Isolation::Container {
            return Err(EvalError::Unsupported {
                what: "container isolation",
            });
        }

        let dir = self.base.join(slug(case, point));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| EvalError::io("clearing", &dir, e))?;
        }

        match &case.workspace {
            WorkspaceSpec::Empty => {
                std::fs::create_dir_all(&dir).map_err(|e| EvalError::io("creating", &dir, e))?;
                Ok(CaseWorkspace {
                    prepared: Prepared::at(dir),
                    isolator: None,
                    keep: self.keep,
                })
            }
            WorkspaceSpec::Fixture { archive } => {
                std::fs::create_dir_all(&dir).map_err(|e| EvalError::io("creating", &dir, e))?;
                copy_tree(archive, &dir)?;
                Ok(CaseWorkspace {
                    prepared: Prepared::at(dir),
                    isolator: None,
                    keep: self.keep,
                })
            }
            // The one mode that needs a backend, and the one place that used
            // to spell a version control system by name.
            WorkspaceSpec::Repo { .. } => {
                if let Some(parent) = dir.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| EvalError::io("creating", parent, e))?;
                }
                let backend = Arc::clone(&self.backend);
                let prepared = backend.prepare(case, point, &dir)?;
                Ok(CaseWorkspace {
                    prepared,
                    isolator: Some(backend),
                    keep: self.keep,
                })
            }
        }
    }
}

/// One case's private directory, released when it is dropped.
#[derive(Debug)]
pub struct CaseWorkspace {
    prepared: Prepared,
    /// Who made it, and therefore who has to be told it is finished with.
    /// `None` for a workspace that is only a directory.
    isolator: Option<Arc<dyn CaseIsolator>>,
    keep: bool,
}

impl CaseWorkspace {
    /// Where the case runs.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.prepared.path
    }

    /// What the isolator handed out.
    #[must_use]
    pub const fn prepared(&self) -> &Prepared {
        &self.prepared
    }

    /// Keep this one after all.
    pub fn keep(&mut self) {
        self.keep = true;
    }
}

impl Drop for CaseWorkspace {
    /// Cleanup in `Drop` rather than at the end of the run, so that a case
    /// which panics still takes its workspace with it.
    ///
    /// The isolator is released *first*: whatever bookkeeping it holds — a
    /// worktree registration, a mount, a lease — refers to a directory that is
    /// about to stop existing.
    fn drop(&mut self) {
        if self.keep {
            return;
        }
        if let Some(isolator) = &self.isolator {
            isolator.release(&self.prepared);
        }
        let _ = std::fs::remove_dir_all(&self.prepared.path);
    }
}

/// How many characters of each name survive into the directory name.
///
/// The whole name is not needed to recognise a case at a glance, and on Windows
/// every character here is spent against `MAX_PATH`: the case directory sits
/// *inside* whatever workspace the run was given, so a long name here is what
/// decides whether a perfectly ordinary workspace can be graded. See
/// [`slug`].
const NAME_CHARS: usize = 20;

/// A directory name that is unique per case and per matrix point, and readable.
///
/// **Short on purpose.** This used to spend about 110 characters — the case,
/// profile and model names in full, plus a 32-hex uuid — and a 143-character
/// workspace was then enough to put the case's own `Cargo.toml` past
/// `MAX_PATH`. Names are clipped to [`NAME_CHARS`] and the uuid to its first 8
/// hex digits, which is still 4 billion to one against a collision between the
/// handful of directories one run makes, and the case id is still the first
/// thing the name says.
fn slug(case: &EvalCase, point: &MatrixPoint) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .take(NAME_CHARS)
            .collect()
    };
    let seed = point.seed.map_or_else(|| "n".to_owned(), |s| s.to_string());
    let unique = uuid::Uuid::new_v4().simple().to_string();
    format!(
        "{}-{}-{}-{}-{}",
        clean(&case.id),
        clean(&point.profile),
        clean(&point.model),
        seed,
        &unique[..8]
    )
}

/// Copy a fixture directory in, recursively.
fn copy_tree(from: &Path, to: &Path) -> Result<(), EvalError> {
    let entries = std::fs::read_dir(from).map_err(|e| EvalError::io("reading", from, e))?;
    for entry in entries {
        let entry = entry.map_err(|e| EvalError::io("reading", from, e))?;
        let target = to.join(entry.file_name());
        let kind = entry
            .file_type()
            .map_err(|e| EvalError::io("reading", entry.path(), e))?;
        if kind.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| EvalError::io("creating", &target, e))?;
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)
                .map_err(|e| EvalError::io("copying", entry.path(), e))?;
        }
    }
    Ok(())
}
