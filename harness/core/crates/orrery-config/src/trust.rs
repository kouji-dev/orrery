//! Trust gating: project-local config, extensions and interceptors do not load
//! until the project is trusted.
//!
//! # Nothing a project supplies gets a vote
//!
//! The decision is made at step 2 of the startup order, from the **managed,
//! organisation and user** layers plus the stored answer for this path, and
//! from nothing else. A workspace or project file that says `trust = true` is
//! not consulted, not merged and not believed — it is reported as an ignored
//! claim and dropped on the floor. That ordering is the whole point: an
//! extension cannot influence the decision that governs whether it loads.
//!
//! # Where the answers live
//!
//! Open question 3, decided: **the trust store is a file of its own in the user
//! directory**, `~/.orrery/trust.toml`, and [`TrustStore::open`] refuses to
//! operate if that directory is inside the workspace it is answering about. It
//! is not in `config.toml`, so a `config explain` dump, a shared dotfile repo or
//! a config-writing command cannot flip it by accident, and it is never
//! somewhere a hostile project can write.
//!
//! The one place that refusal used to fire was the one place it was wrong:
//! `orrery` run from the home directory made the "workspace" `~`, which of
//! course holds `~/.orrery`, and the session died before it started. A root
//! that encloses the user directory is not a project —
//! [`crate::ConfigPaths::is_project`] is what says so — and there being no
//! project means there are no local layers to gate, so there is nothing to
//! refuse. [`TrustStore::open_outside_project`] opens the store for that case.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::error::ConfigError;
use crate::provenance::Provenanced;

/// The file the answers live in, inside the user directory.
pub const TRUST_FILE: &str = "trust.toml";

/// Whether this workspace's own configuration and code may load.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TrustState {
    /// The workspace and project layers are in force.
    Trusted,
    /// They are not. The session runs with user-level config.
    Untrusted,
}

impl TrustState {
    /// Whether the local layers load.
    #[must_use]
    pub const fn is_trusted(self) -> bool {
        matches!(self, TrustState::Trusted)
    }
}

/// What decided it.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TrustSource {
    /// A managed `trust.mode` that no closer layer may relax.
    Managed,
    /// The stored answer for this path.
    Stored,
    /// A managed, organisation or user `trust.auto`.
    Auto,
    /// There is no project here to trust — see [`crate::ConfigPaths::is_project`].
    NoProject,
    /// Nobody has answered, and the default is not to trust.
    Unanswered,
}

/// The decision, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustDecision {
    /// What was decided.
    pub state: TrustState,
    /// What decided it.
    pub source: TrustSource,
    /// In words a person can act on.
    pub why: String,
}

/// The stored answers, one per path.
///
/// Held outside every project-writable path — see the module docs.
#[derive(Clone, Debug)]
pub struct TrustStore {
    path: PathBuf,
    answers: BTreeMap<String, bool>,
    /// Where a key may go beyond its provider's own hosts, by origin (decision
    /// 0112): `[endpoints]` beside `[paths]`.
    endpoints: BTreeMap<String, bool>,
}

impl TrustStore {
    /// Open, or start, the store in a user directory.
    ///
    /// # Errors
    ///
    /// When `user_dir` is inside `workspace_root` — a store a project could
    /// write is not a store — or when the file exists and cannot be read or
    /// parsed.
    pub fn open(
        user_dir: impl AsRef<Path>,
        workspace_root: impl AsRef<Path>,
    ) -> Result<Self, ConfigError> {
        let user_dir = user_dir.as_ref();
        if crate::layer::encloses(workspace_root.as_ref(), user_dir) {
            return Err(ConfigError::TrustStoreInsideProject {
                path: dunce::canonicalize(user_dir).unwrap_or_else(|_| user_dir.to_path_buf()),
            });
        }
        Self::at(user_dir)
    }

    /// Open, or start, the store in a user directory, with no workspace to
    /// answer about.
    ///
    /// For the case [`crate::ConfigPaths::is_project`] describes: the session
    /// was started from the home directory or above it, so there is no project
    /// whose trust could be rewritten and nothing for [`open`](Self::open) to
    /// compare against. The stored answers for *other* paths still have to be
    /// readable — `orrery trust list` run from home must still list them.
    ///
    /// # Errors
    ///
    /// When the file exists and cannot be read or parsed.
    pub fn open_outside_project(user_dir: impl AsRef<Path>) -> Result<Self, ConfigError> {
        Self::at(user_dir.as_ref())
    }

    fn at(user_dir: &Path) -> Result<Self, ConfigError> {
        let resolved = dunce::canonicalize(user_dir).unwrap_or_else(|_| user_dir.to_path_buf());
        let path = resolved.join(TRUST_FILE);
        let (answers, endpoints) = match std::fs::read_to_string(&path) {
            Ok(text) => parse(&text, &path)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                (BTreeMap::new(), BTreeMap::new())
            }
            Err(source) => {
                return Err(ConfigError::Io {
                    file: path.clone(),
                    source,
                });
            }
        };
        Ok(Self {
            path,
            answers,
            endpoints,
        })
    }

    /// Where the answers are kept.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The stored answer for a path, if there is one.
    #[must_use]
    pub fn answer(&self, workspace: impl AsRef<Path>) -> Option<bool> {
        self.answers.get(&key(workspace.as_ref())).copied()
    }

    /// Every stored answer, path first, in path order.
    ///
    /// What `orrery trust list` prints. Without it the store was write-only
    /// from outside the crate: there was no way to ask it what had been
    /// answered, and therefore no way for a person to find out why a workspace
    /// they thought they had trusted was not loading its own configuration.
    pub fn answers(&self) -> impl Iterator<Item = (&str, bool)> {
        self.answers
            .iter()
            .map(|(path, trusted)| (path.as_str(), *trusted))
    }

    /// The key a workspace path is stored under: canonical, as a string.
    ///
    /// The same normalisation [`answer`](Self::answer) and
    /// [`record`](Self::record) use, exposed so a caller that prints an entry
    /// can tell which one is *this* workspace.
    #[must_use]
    pub fn key_for(workspace: impl AsRef<Path>) -> String {
        key(workspace.as_ref())
    }

    /// Record an answer for a path, and persist it.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    pub fn record(
        &mut self,
        workspace: impl AsRef<Path>,
        trusted: bool,
    ) -> Result<(), ConfigError> {
        let k = key(workspace.as_ref());
        self.update(|answers, _| {
            answers.insert(k, trusted);
        })
    }

    /// Forget an answer, and persist that.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    pub fn forget(&mut self, workspace: impl AsRef<Path>) -> Result<(), ConfigError> {
        let k = key(workspace.as_ref());
        self.update(|answers, _| {
            answers.remove(&k);
        })
    }

    /// The stored answer for an endpoint's origin, if there is one.
    #[must_use]
    pub fn endpoint(&self, origin: &str) -> Option<bool> {
        self.endpoints.get(origin).copied()
    }

    /// Every stored endpoint answer, in origin order.
    pub fn endpoints(&self) -> impl Iterator<Item = (&str, bool)> {
        self.endpoints
            .iter()
            .map(|(origin, allowed)| (origin.as_str(), *allowed))
    }

    /// Record whether a key may go to `origin`, and persist it.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    pub fn record_endpoint(&mut self, origin: &str, allowed: bool) -> Result<(), ConfigError> {
        self.update(|_, endpoints| {
            endpoints.insert(origin.to_owned(), allowed);
        })
    }

    /// Forget the answer for `origin`, so it is asked again, and persist that.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    pub fn forget_endpoint(&mut self, origin: &str) -> Result<(), ConfigError> {
        self.update(|_, endpoints| {
            endpoints.remove(origin);
        })
    }

    /// Change the store as it is on disk now, under a lock: an answer another
    /// `orrery` recorded since this one opened the file is kept, not
    /// overwritten with this one's older copy.
    fn update(
        &mut self,
        change: impl FnOnce(&mut Answers, &mut Answers),
    ) -> Result<(), ConfigError> {
        let path = self.path.clone();
        let io = |source| ConfigError::Io {
            file: path.clone(),
            source,
        };
        crate::atomic::locked(&path, || {
            match std::fs::read_to_string(&path) {
                Ok(text) => (self.answers, self.endpoints) = parse(&text, &path)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(source) => return Err(io(source)),
            }
            change(&mut self.answers, &mut self.endpoints);
            self.flush()
        })
        .map_err(io)?
    }

    fn flush(&self) -> Result<(), ConfigError> {
        let mut doc = toml_edit::DocumentMut::new();
        let mut table = toml_edit::Table::new();
        for (path, trusted) in &self.answers {
            table.insert(path, toml_edit::value(*trusted));
        }
        doc.insert("paths", toml_edit::Item::Table(table));
        if !self.endpoints.is_empty() {
            let mut table = toml_edit::Table::new();
            for (origin, allowed) in &self.endpoints {
                table.insert(origin, toml_edit::value(*allowed));
            }
            doc.insert("endpoints", toml_edit::Item::Table(table));
        }
        crate::atomic::write(&self.path, doc.to_string()).map_err(|source| ConfigError::Io {
            file: self.path.clone(),
            source,
        })
    }
}

type Answers = BTreeMap<String, bool>;

fn parse(text: &str, path: &Path) -> Result<(Answers, Answers), ConfigError> {
    let doc: toml::Value = text
        .parse()
        .map_err(|e: toml::de::Error| ConfigError::Syntax {
            file: path.to_path_buf(),
            // Not 0: the store is a file a person can open, and a parse error that
            // will not say which line is a parse error nobody can act on.
            line: crate::layer::line_of_toml(text, &e),
            message: e.to_string(),
        })?;
    let table = |name: &str| -> Answers {
        doc.get(name)
            .and_then(toml::Value::as_table)
            .map(|t| {
                t.iter()
                    .filter_map(|(k, v)| v.as_bool().map(|b| (k.clone(), b)))
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok((table("paths"), table("endpoints")))
}

fn key(path: &Path) -> String {
    dunce::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .display()
        .to_string()
}

/// Decide trust for a workspace.
///
/// `base` is the merge of the **managed, organisation and user** layers and
/// nothing else. Passing it anything a project wrote would defeat the point, so
/// [`crate::resolve`] is the only caller and it merges the base layers first.
///
/// Precedence, furthest-reaching first:
///
/// 1. A managed `trust.mode = "never"` — final; no closer layer may relax it.
/// 2. The stored answer for this path.
/// 3. A managed, organisation or user `trust.auto = true`, or
///    `trust.mode = "always"`.
/// 4. Otherwise untrusted, because the default for code nobody has vouched for
///    is not to run it.
#[must_use]
pub fn decide(base: &Provenanced, store: Option<&TrustStore>, workspace: &Path) -> TrustDecision {
    if let Some(slot) = base.winner("trust.mode") {
        if slot.value.as_str() == Some("never") && slot.origin.layer == orrery_proto::Layer::Managed
        {
            return TrustDecision {
                state: TrustState::Untrusted,
                source: TrustSource::Managed,
                why: format!("`trust.mode = \"never\"` at {}", slot.origin),
            };
        }
    }

    if let Some(stored) = store.and_then(|s| s.answer(workspace)) {
        return TrustDecision {
            state: if stored {
                TrustState::Trusted
            } else {
                TrustState::Untrusted
            },
            source: TrustSource::Stored,
            why: format!(
                "the stored answer for `{}` is {stored}",
                workspace.display()
            ),
        };
    }

    let auto = base.bool("trust.auto") == Some(true) || base.str("trust.mode") == Some("always");
    if auto {
        let origin = base
            .winner("trust.auto")
            .or_else(|| base.winner("trust.mode"))
            .map(|s| s.origin.to_string())
            .unwrap_or_default();
        return TrustDecision {
            state: TrustState::Trusted,
            source: TrustSource::Auto,
            why: format!("trust is automatic here, set at {origin}"),
        };
    }

    TrustDecision {
        state: TrustState::Untrusted,
        source: TrustSource::Unanswered,
        why: format!(
            "nobody has answered for `{}`, and an unanswered workspace is not trusted",
            workspace.display()
        ),
    }
}

/// Whether a dotted key is a trust claim, which a local layer may never make.
#[must_use]
pub fn is_trust_claim(key: &str) -> bool {
    key == "trust" || key.starts_with("trust.")
}

#[cfg(test)]
mod endpoint_tests {
    use super::*;

    /// Decision 0112: an endpoint's answer lives beside the workspaces', and
    /// neither disturbs the other, across a reopen.
    #[test]
    fn an_endpoint_answer_is_kept_beside_the_paths() {
        let dir = tempfile::tempdir().expect("a user directory");
        let work = tempfile::tempdir().expect("a workspace");
        let mut store = TrustStore::open_outside_project(dir.path()).expect("opens");
        assert_eq!(store.endpoint("https://g.example"), None);
        store.record(work.path(), true).expect("written");
        store
            .record_endpoint("https://g.example:8443", true)
            .expect("written");
        store
            .record_endpoint("https://no.example", false)
            .expect("written");

        let mut again = TrustStore::open_outside_project(dir.path()).expect("reopens");
        assert_eq!(again.answer(work.path()), Some(true));
        assert_eq!(again.endpoint("https://g.example:8443"), Some(true));
        assert_eq!(again.endpoint("https://no.example"), Some(false));
        assert_eq!(again.endpoints().count(), 2);

        again
            .forget_endpoint("https://no.example")
            .expect("written");
        let last = TrustStore::open_outside_project(dir.path()).expect("reopens");
        assert_eq!(last.endpoint("https://no.example"), None);
        assert_eq!(last.answer(work.path()), Some(true));
    }

    /// A store from before endpoints reads as it always did.
    #[test]
    fn a_store_without_endpoints_still_reads() {
        let dir = tempfile::tempdir().expect("a user directory");
        std::fs::write(
            dir.path().join(TRUST_FILE),
            "[paths]\n\"/some/where\" = true\n",
        )
        .expect("written");
        let store = TrustStore::open_outside_project(dir.path()).expect("opens");
        assert_eq!(store.answers().count(), 1);
        assert_eq!(store.endpoints().count(), 0);
    }
}
