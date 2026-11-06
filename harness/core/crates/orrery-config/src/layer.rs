//! The five layers: where they live, and reading them into spanned documents.

use std::path::{Path, PathBuf};

use orrery_platform::{Os, Paths};
use orrery_proto::Layer;

use crate::error::ConfigError;

/// The file name every layer uses under its directory.
pub const CONFIG_FILE: &str = "config.toml";
/// The directory a workspace or a project keeps its configuration in.
pub const CONFIG_DIR: &str = ".orrery";

/// One config file, read.
#[derive(Clone, Debug)]
pub struct LayerFile {
    /// Which layer it is.
    pub layer: Layer,
    /// Where it was read from.
    pub path: PathBuf,
    /// Its text, kept so every span can still be turned into a line.
    pub text: String,
    /// How deep a project file is: 0 for everything else, larger the closer to
    /// the working directory. Nested projects resolve closest-first on this.
    pub depth: u32,
}

impl LayerFile {
    /// A layer file from text, for tests and for defaults built in code.
    #[must_use]
    pub fn new(layer: Layer, path: impl AsRef<Path>, text: impl Into<String>) -> Self {
        Self {
            layer,
            path: path.as_ref().to_path_buf(),
            text: text.into(),
            depth: 0,
        }
    }

    /// Read a file, or `Ok(None)` when it is simply not there.
    ///
    /// # Errors
    ///
    /// When the file exists and cannot be read.
    pub fn read(layer: Layer, path: impl AsRef<Path>) -> Result<Option<Self>, ConfigError> {
        let path = path.as_ref();
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(Some(Self::new(layer, path, text))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(ConfigError::Io {
                file: path.to_path_buf(),
                source,
            }),
        }
    }

    /// Parse it, keeping every span.
    ///
    /// # Errors
    ///
    /// When it is not valid TOML. The error names the file and the line.
    pub fn document(&self) -> Result<toml_edit::ImDocument<&str>, ConfigError> {
        toml_edit::ImDocument::parse(self.text.as_str()).map_err(|e| ConfigError::Syntax {
            file: self.path.clone(),
            line: e.span().map_or(0, |s| line_at(&self.text, s.start)),
            message: e.message().to_owned(),
        })
    }
}

/// The 1-based line a byte offset falls on.
#[must_use]
pub fn line_at(text: &str, offset: usize) -> u32 {
    let end = offset.min(text.len());
    u32::try_from(text[..end].bytes().filter(|b| *b == b'\n').count() + 1).unwrap_or(0)
}

/// The 1-based line a `toml` deserialise error points at, or 0 when it points
/// at nothing.
///
/// A `:0` in a message is the shape this crate keeps trying to be rid of: it
/// tells a person to look at a line that does not exist. Every `toml::de::Error`
/// that has a span can name a real line, and this is how.
#[must_use]
pub fn line_of_toml(text: &str, error: &toml::de::Error) -> u32 {
    error.span().map_or(0, |span| line_at(text, span.start))
}

/// Where each layer's file lives.
///
/// Built either from the OS defaults or, in tests and in sandboxes,
/// [`ConfigPaths::sandboxed`], which looks at nothing outside the directories
/// it is handed.
#[derive(Clone, Debug)]
pub struct ConfigPaths {
    /// The OS-managed file. IT writes it; nothing else may.
    pub managed: Option<PathBuf>,
    /// The organisation layer, as a **local file**.
    ///
    /// Open question 1, decided: phase 5 ships the layer loadable from a local
    /// path only. Signed fetch from the registry is plan 15's, and this field
    /// is where it will land.
    pub org: Option<PathBuf>,
    /// The user's own directory, `~/.orrery`. Holds `config.toml` and the trust
    /// store, and is never inside a workspace.
    pub user_dir: Option<PathBuf>,
    /// A test-only extra extensions folder (`ORRERY_SHIPPED_DIR`); `None`
    /// otherwise (decision 0069). See [`shipped_dir`].
    pub shipped: Option<PathBuf>,
    /// The workspace root.
    pub workspace_root: PathBuf,
    /// Where the session was started, which decides which nested projects apply.
    pub cwd: PathBuf,
}

impl ConfigPaths {
    /// The OS defaults for a workspace.
    #[must_use]
    pub fn for_workspace(root: impl AsRef<Path>) -> Self {
        let root = canonical(root.as_ref());
        Self {
            managed: Some(managed_path()),
            org: user_dir().map(|d| d.join("org.toml")),
            user_dir: user_dir(),
            shipped: shipped_dir(),
            cwd: root.clone(),
            workspace_root: root,
        }
    }

    /// Paths that touch nothing outside what they are handed: no
    /// `%ProgramData%`, no real home. What every test uses.
    #[must_use]
    pub fn sandboxed(root: impl AsRef<Path>, user_dir: impl AsRef<Path>) -> Self {
        let root = canonical(root.as_ref());
        Self {
            managed: None,
            org: None,
            user_dir: Some(user_dir.as_ref().to_path_buf()),
            shipped: None,
            cwd: root.clone(),
            workspace_root: root,
        }
    }

    /// Start the session somewhere below the root.
    #[must_use]
    pub fn with_cwd(mut self, cwd: impl AsRef<Path>) -> Self {
        self.cwd = canonical(cwd.as_ref());
        self
    }

    /// Point the managed layer at a file.
    #[must_use]
    pub fn with_managed(mut self, path: impl AsRef<Path>) -> Self {
        self.managed = Some(path.as_ref().to_path_buf());
        self
    }

    /// Point the organisation layer at a local file.
    #[must_use]
    pub fn with_org(mut self, path: impl AsRef<Path>) -> Self {
        self.org = Some(path.as_ref().to_path_buf());
        self
    }

    /// The user's config file.
    #[must_use]
    pub fn user_file(&self) -> Option<PathBuf> {
        self.user_dir.as_ref().map(|d| d.join(CONFIG_FILE))
    }

    /// The workspace's config file.
    #[must_use]
    pub fn workspace_file(&self) -> PathBuf {
        self.workspace_root.join(CONFIG_DIR).join(CONFIG_FILE)
    }

    /// Whether the workspace root is a project at all.
    ///
    /// It is not, when it encloses the user directory. Run `orrery` from the
    /// home directory — or anywhere above it — and the "workspace" root is
    /// `~`, whose `.orrery` *is* `~/.orrery`: the workspace layer would be the
    /// user layer under another name, and the trust store would be a file the
    /// workspace could rewrite. Neither is a project asking to be trusted, so
    /// there is nothing there to gate: the local layers are absent, and
    /// [`crate::resolve`] says so rather than refusing to start.
    #[must_use]
    pub fn is_project(&self) -> bool {
        self.user_dir
            .as_deref()
            .is_none_or(|dir| !encloses(&self.workspace_root, dir))
    }

    /// Every nested project config between the workspace root — exclusive — and
    /// the working directory, **farthest first**, so the closest is merged last.
    #[must_use]
    pub fn project_files(&self) -> Vec<PathBuf> {
        let mut chain = Vec::new();
        let mut cursor = Some(self.cwd.as_path());
        while let Some(dir) = cursor {
            if dir == self.workspace_root {
                break;
            }
            chain.push(dir.to_path_buf());
            cursor = dir.parent();
        }
        chain.reverse();
        chain
            .into_iter()
            .map(|d| d.join(CONFIG_DIR).join(CONFIG_FILE))
            .collect()
    }

    /// The layers that need no trust decision: managed, organisation and user.
    ///
    /// Step 1 of the startup order, and the only thing the trust decision is
    /// ever allowed to see.
    ///
    /// # Errors
    ///
    /// When a file exists and cannot be read.
    pub fn collect_base(&self) -> Result<Vec<LayerFile>, ConfigError> {
        let mut out = Vec::new();
        for (layer, path) in [
            (Layer::Managed, self.managed.clone()),
            (Layer::Org, self.org.clone()),
            (Layer::User, self.user_file()),
        ] {
            if let Some(path) = path {
                if let Some(file) = LayerFile::read(layer, &path)? {
                    out.push(file);
                }
            }
        }
        Ok(out)
    }

    /// The workspace and project layers, farthest first.
    ///
    /// # Errors
    ///
    /// When a file exists and cannot be read.
    pub fn collect_local(&self) -> Result<Vec<LayerFile>, ConfigError> {
        let mut out = Vec::new();
        if !self.is_project() {
            return Ok(out);
        }
        if let Some(file) = LayerFile::read(Layer::Workspace, self.workspace_file())? {
            out.push(file);
        }
        for (i, path) in self.project_files().into_iter().enumerate() {
            if let Some(mut file) = LayerFile::read(Layer::Project, &path)? {
                file.depth = u32::try_from(i + 1).unwrap_or(u32::MAX);
                out.push(file);
            }
        }
        Ok(out)
    }

    /// Every layer, in merge order. Only for callers that have already decided
    /// the project is trusted — [`crate::resolve`] is the one that decides.
    ///
    /// # Errors
    ///
    /// When a file exists and cannot be read.
    pub fn collect(&self) -> Result<Vec<LayerFile>, ConfigError> {
        let mut out = self.collect_base()?;
        out.extend(self.collect_local()?);
        Ok(out)
    }
}

/// The OS-managed path for this platform.
#[must_use]
pub fn managed_path() -> PathBuf {
    Os::managed_config()
}

/// The user layer: `ORRERY_HOME` when set (a separate home, e.g. for a dev build
/// beside an installed Orrery), else `~/.orrery` when a home directory is known.
#[must_use]
pub fn user_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("ORRERY_HOME").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    Some(Os::home()?.join(CONFIG_DIR))
}

/// The test-only extra extensions folder, `ORRERY_SHIPPED_DIR`, one `<id>/`
/// folder each. Never set by default: ours live in `~/.orrery/extensions`
/// and nothing is read from beside the binary (decision 0069).
#[must_use]
pub fn shipped_dir() -> Option<PathBuf> {
    std::env::var_os("ORRERY_SHIPPED_DIR").map(PathBuf::from)
}

/// The ids of our own extensions, compiled in (decision 0069 §5): one of
/// these in the user layer is trusted and granted what it declares.
pub const OURS: &[&str] = &[
    "agents",
    "agents-default",
    "anthropic",
    "builtin",
    "fixture",
    "gemini",
    "git",
    "graders",
    "lsp",
    "ollama",
    "openai",
    "openai-compat",
    "ratatui",
    "subagents",
    "theme",
    "views-default",
    "vllm",
    "workflows",
];

/// Whether `id` is one of ours ([`OURS`]).
#[must_use]
pub fn is_ours(id: &str) -> bool {
    OURS.contains(&id)
}

/// Whether an extension with `id` found at `layer` is trusted as ours: the
/// test-only shipped folder, or one of our ids in the user layer. The same id
/// in a workspace is a project's code and is not (decision 0069 §5).
#[must_use]
pub fn trusted_as_ours(layer: Layer, id: &str) -> bool {
    layer == Layer::Shipped || (layer == Layer::User && is_ours(id))
}

/// [`trusted_as_ours`] by where the package is: under [`shipped_dir`], or one
/// of our ids under `~/.orrery/extensions`.
#[must_use]
pub fn trusted_at(root: &Path, id: &str) -> bool {
    shipped_dir().is_some_and(|dir| encloses(&dir, root))
        || (is_ours(id) && user_dir().is_some_and(|dir| encloses(&dir.join("extensions"), root)))
}

/// Whether `root` is `path`, or holds it at any depth.
///
/// Both sides are canonicalised first, so a symlinked home directory or a
/// Windows short path does not read as somewhere else.
#[must_use]
pub fn encloses(root: &Path, path: &Path) -> bool {
    let root = canonical(root);
    let path = canonical(path);
    path == root || path.starts_with(&root)
}

fn canonical(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The project root for a session started in `cwd` (decision 0116 §1): the
/// first folder walking up that holds `.git`, a folder or a file, so a git
/// worktree is its own root. The walk stops before `home`, since a home folder
/// that is itself a repository is not a project. With no repository the root
/// is `cwd`.
#[must_use]
pub fn find_root(cwd: &Path, home: Option<&Path>) -> PathBuf {
    let cwd = canonical(cwd);
    let home = home.map(canonical);
    let mut at = Some(cwd.as_path());
    while let Some(dir) = at {
        if home.as_deref() == Some(dir) {
            break;
        }
        if dir.join(".git").exists() {
            return dir.to_path_buf();
        }
        at = dir.parent();
    }
    cwd
}

/// Where a session is: the project root, and the working folder relative paths
/// and `bash` start from. `--workspace` wins for the root, and the working
/// folder stays where the process started as long as that is inside it.
#[must_use]
pub fn locate(workspace: Option<&Path>, here: &Path) -> (PathBuf, PathBuf) {
    let here = canonical(here);
    let root = match workspace {
        Some(path) => canonical(path),
        None => find_root(&here, Os::home().as_deref()),
    };
    let cwd = if here.starts_with(&root) {
        here
    } else {
        root.clone()
    };
    (root, cwd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_root_is_the_first_folder_with_git_walking_up() {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical(dir.path()).join("repo");
        let deep = root.join("a/b");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        assert_eq!(find_root(&deep, None), root);
        assert_eq!(find_root(&root, None), root);
    }

    #[test]
    fn a_git_file_is_a_root_too_so_a_worktree_is_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let outer = canonical(dir.path());
        std::fs::create_dir_all(outer.join(".git")).unwrap();
        let tree = outer.join("worktrees/one");
        std::fs::create_dir_all(tree.join("src")).unwrap();
        std::fs::write(tree.join(".git"), "gitdir: elsewhere").unwrap();
        assert_eq!(find_root(&tree.join("src"), None), tree);
    }

    #[test]
    fn the_walk_stops_before_home_and_no_repository_is_the_working_folder() {
        let dir = tempfile::tempdir().unwrap();
        let home = canonical(dir.path()).join("home");
        let deep = home.join("work/deep");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::create_dir_all(home.join(".git")).unwrap();
        assert_eq!(find_root(&deep, Some(&home)), deep, "home is not a project");
    }

    #[test]
    fn the_flag_wins_and_the_working_folder_stays_inside_it() {
        let dir = tempfile::tempdir().unwrap();
        let base = canonical(dir.path());
        let root = base.join("repo");
        let deep = root.join("a");
        let other = base.join("other");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        assert_eq!(locate(Some(&root), &deep), (root.clone(), deep));
        assert_eq!(locate(Some(&root), &other), (root.clone(), root));
    }

    #[test]
    fn no_shipped_dir_without_the_env() {
        // Nothing beside the binary is read any more (decision 0069).
        if std::env::var_os("ORRERY_SHIPPED_DIR").is_none() {
            assert_eq!(shipped_dir(), None);
        }
    }

    #[test]
    fn ours_are_trusted_only_in_the_user_layer() {
        assert!(trusted_as_ours(Layer::User, "anthropic"));
        assert!(!trusted_as_ours(Layer::Workspace, "anthropic"));
        assert!(!trusted_as_ours(Layer::User, "someone-else"));
        assert!(trusted_as_ours(Layer::Shipped, "someone-else"));
    }
}
