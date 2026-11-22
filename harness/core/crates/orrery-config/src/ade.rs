//! `config-ade.toml`: the ADE's own setup (decision 0146 §2), beside
//! `config.toml` and under the same rules (decision 0003).
//!
//! `~/.orrery/config-ade.toml` is the person's, `<workspace>/.orrery/config-ade.toml`
//! a workspace's; the workspace file wins key by key, as `config.toml` layers do.
//! The harness's loader never reads this file, and the ADE never writes
//! `config.toml`.
//!
//! ```toml
//! [layout]
//! right = ["changes:panel"]   # <extension>:<surface>, in order
//! left  = []
//! below = []
//!
//! [layout.size]
//! right = 39                  # columns
//!
//! [keys]
//! leader = "ctrl+space"
//!
//! [machines.box]
//! ssh = "me@box"
//! ```
//!
//! # Limits
//!
//! - Only the user and workspace layers: no managed layer, no profiles.
//! - An unknown key is refused, never ignored: the file is small and a typo
//!   would otherwise leave a block empty with no word why.
//! - [`set`] keeps the file's comments and order, and refuses a value that
//!   would make the file invalid; two writers at once are serialised by
//!   [`crate::atomic::locked`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The file's name, in `~/.orrery/` and `<workspace>/.orrery/`.
pub const FILE: &str = "config-ade.toml";

/// The leader key when `[keys] leader` is unset (decision 0146 §3).
pub const DEFAULT_LEADER: &str = "ctrl+space";

/// What the file holds. Every field is optional so two layers can be merged
/// key by key ([`AdeConfig::over`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdeConfig {
    /// `[layout]`: which views fill the blocks beside a tab.
    #[serde(default)]
    pub layout: Layout,
    /// `[keys]`.
    #[serde(default)]
    pub keys: Keys,
    /// `[machines.<name>]`: other computers, reached over SSH.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub machines: BTreeMap<String, Machine>,
}

/// `[layout]`: each block's views, as `"<extension>:<surface>"`, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    /// Left of the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<Vec<String>>,
    /// Right of the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<Vec<String>>,
    /// Under the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<Vec<String>>,
    /// Views the person hid in layout mode: drawn nowhere until shown again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<Vec<String>>,
    /// `[layout.size]`: each block's size in columns (rows for `below`).
    #[serde(default)]
    pub size: Size,
}

/// `[layout.size]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    /// The left block's columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<u16>,
    /// The right block's columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<u16>,
    /// The bottom block's rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<u16>,
}

/// `[keys]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keys {
    /// The one leader key; [`DEFAULT_LEADER`] when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader: Option<String>,
}

/// `[machines.<name>]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Machine {
    /// What `ssh` is given: `user@host`, or a `Host` from the person's SSH config.
    pub ssh: String,
}

/// A `config-ade.toml` that cannot be read or does not hold.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{file}: {message}")]
pub struct AdeError {
    /// Which file.
    pub file: String,
    /// What is wrong, and what to write instead.
    pub message: String,
}

/// What the file takes, for an unknown key's refusal.
const TAKES: &str = "config-ade.toml takes [layout] left, right, below and hidden, [layout.size] left, right and below, [keys] leader, and [machines.<name>] ssh";

impl AdeConfig {
    /// The leader key in force.
    #[must_use]
    pub fn leader(&self) -> &str {
        self.keys.leader.as_deref().unwrap_or(DEFAULT_LEADER)
    }

    /// `self` with `closer` over it: each key `closer` sets wins, the rest
    /// stays; machines merge by name.
    #[must_use]
    pub fn over(mut self, closer: AdeConfig) -> AdeConfig {
        let (l, c) = (&mut self.layout, closer.layout);
        l.left = c.left.or(l.left.take());
        l.right = c.right.or(l.right.take());
        l.below = c.below.or(l.below.take());
        l.hidden = c.hidden.or(l.hidden.take());
        l.size.left = c.size.left.or(l.size.left);
        l.size.right = c.size.right.or(l.size.right);
        l.size.below = c.size.below.or(l.size.below);
        self.keys.leader = closer.keys.leader.or(self.keys.leader);
        self.machines.extend(closer.machines);
        self
    }

    /// Parse one file's text. `file` names it in errors.
    ///
    /// # Errors
    ///
    /// [`AdeError`] for bad TOML, an unknown key, a wrong type, or a value
    /// that does not hold; the message says what to write.
    pub fn parse(text: &str, file: impl Into<String>) -> Result<Self, AdeError> {
        let file = file.into();
        let bad = |message: String| AdeError {
            file: file.clone(),
            message,
        };
        let config: AdeConfig = toml::from_str(text).map_err(|e| {
            let message = e.message().to_owned();
            if message.starts_with("unknown field") {
                bad(format!("{message}: remove it ({TAKES})"))
            } else {
                bad(message)
            }
        })?;
        let regions = [
            ("left", &config.layout.left),
            ("right", &config.layout.right),
            ("below", &config.layout.below),
            ("hidden", &config.layout.hidden),
        ];
        for (region, views) in regions {
            for v in views.iter().flatten() {
                let ok = v
                    .split_once(':')
                    .is_some_and(|(e, s)| !e.is_empty() && !s.is_empty() && !s.contains(':'));
                if !ok {
                    return Err(bad(format!(
                        "[layout] {region} has \"{v}\": write each view as \"<extension>:<surface>\", like \"changes:panel\""
                    )));
                }
            }
        }
        let s = config.layout.size;
        for (region, size) in [("left", s.left), ("right", s.right), ("below", s.below)] {
            if size == Some(0) {
                return Err(bad(format!(
                    "[layout.size] {region} = 0: give it a size of 1 or more, or remove the key"
                )));
            }
        }
        if config
            .keys
            .leader
            .as_deref()
            .is_some_and(|k| k.trim().is_empty())
        {
            return Err(bad(format!(
                "[keys] leader is empty: write a key like \"{DEFAULT_LEADER}\", or remove it for the default"
            )));
        }
        for (name, m) in &config.machines {
            if m.ssh.trim().is_empty() {
                return Err(bad(format!(
                    "[machines.{name}] ssh is empty: write what `ssh` takes, like ssh = \"me@{name}\""
                )));
            }
        }
        Ok(config)
    }

    /// Read one file; a missing file is the empty config.
    ///
    /// # Errors
    ///
    /// [`AdeError`] when it exists and cannot be read or does not parse.
    pub fn read(path: &Path) -> Result<Self, AdeError> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text, path.display().to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(AdeError {
                file: path.display().to_string(),
                message: format!("could not be read: {e}"),
            }),
        }
    }

    /// The files in `paths`, farthest first, each over the one before.
    ///
    /// # Errors
    ///
    /// The first file's [`AdeError`].
    pub fn layered(paths: &[PathBuf]) -> Result<Self, AdeError> {
        paths
            .iter()
            .try_fold(Self::default(), |acc, p| Ok(acc.over(Self::read(p)?)))
    }

    /// The person's file, then the workspace's over it.
    ///
    /// # Errors
    ///
    /// Either file's [`AdeError`].
    pub fn load(workspace: Option<&Path>) -> Result<Self, AdeError> {
        let paths: Vec<PathBuf> = user_path()
            .into_iter()
            .chain(workspace.map(workspace_path))
            .collect();
        Self::layered(&paths)
    }
}

/// `~/.orrery/config-ade.toml` (the home in use: `ORRERY_HOME` when set).
#[must_use]
pub fn user_path() -> Option<PathBuf> {
    crate::layer::user_dir().map(|d| d.join(FILE))
}

/// `<workspace>/.orrery/config-ade.toml`.
#[must_use]
pub fn workspace_path(workspace: &Path) -> PathBuf {
    workspace.join(crate::layer::CONFIG_DIR).join(FILE)
}

/// Set one key (`["layout", "right"]`, `["machines", "box", "ssh"]`) in the
/// file at `path`, keeping its comments; created when missing. Refused, with
/// nothing written, when the file would no longer parse.
///
/// # Errors
///
/// [`AdeError`] for a file that does not parse before or after, or one that
/// cannot be written.
pub fn set(path: &Path, key: &[&str], value: impl Into<toml_edit::Item>) -> Result<(), AdeError> {
    let file = path.display().to_string();
    let bad = |message: String| AdeError {
        file: file.clone(),
        message,
    };
    let Some((last, tables)) = key.split_last() else {
        return Err(bad("no key given to set".to_owned()));
    };
    let value = value.into();
    crate::atomic::locked(path, || {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(bad(format!("could not be read: {e}"))),
        };
        let mut doc: toml_edit::DocumentMut = text
            .parse()
            .map_err(|e: toml_edit::TomlError| bad(format!("{e}: fix the file, then try again")))?;
        let mut at: &mut toml_edit::Table = doc.as_table_mut();
        for t in tables {
            at = at
                .entry(t)
                .or_insert(toml_edit::table())
                .as_table_mut()
                .ok_or_else(|| {
                    bad(format!(
                        "`{t}` is not a table: fix the file, then try again"
                    ))
                })?;
        }
        at.insert(last, value);
        let out = doc.to_string();
        AdeConfig::parse(&out, file.clone())?;
        crate::atomic::write(path, out).map_err(|e| bad(format!("could not be written: {e}")))
    })
    .map_err(|e| bad(format!("could not be locked: {e}")))?
}

/// `[machines.<name>] ssh = "<ssh>"` in the file at `path` (what `orrery
/// machine add` writes), keeping the rest of the file.
///
/// # Errors
///
/// [`AdeError`] as [`set`] gives it.
pub fn set_machine(path: &Path, name: &str, ssh: &str) -> Result<(), AdeError> {
    set(path, &["machines", name, "ssh"], toml_edit::value(ssh))
}

/// Remove `[machines.<name>]` from the file at `path` (`orrery machine
/// remove`), keeping the rest. `Ok(false)` when the file has no such machine.
///
/// # Errors
///
/// [`AdeError`] for a file that cannot be read, parsed or written.
pub fn remove_machine(path: &Path, name: &str) -> Result<bool, AdeError> {
    let file = path.display().to_string();
    let bad = |message: String| AdeError {
        file: file.clone(),
        message,
    };
    crate::atomic::locked(path, || {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(bad(format!("could not be read: {e}"))),
        };
        let mut doc: toml_edit::DocumentMut = text
            .parse()
            .map_err(|e: toml_edit::TomlError| bad(format!("{e}: fix the file, then try again")))?;
        let Some(machines) = doc
            .get_mut("machines")
            .and_then(toml_edit::Item::as_table_like_mut)
        else {
            return Ok(false);
        };
        if machines.remove(name).is_none() {
            return Ok(false);
        }
        if machines.is_empty() {
            doc.remove("machines");
        }
        let out = doc.to_string();
        AdeConfig::parse(&out, file.clone())?;
        crate::atomic::write(path, out)
            .map(|()| true)
            .map_err(|e| bad(format!("could not be written: {e}")))
    })
    .map_err(|e| bad(format!("could not be locked: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_is_the_defaults() {
        let c = AdeConfig::parse("", "config-ade.toml").unwrap();
        assert_eq!(c, AdeConfig::default());
        assert_eq!(c.leader(), "ctrl+space");
        assert!(c.layout.right.is_none() && c.machines.is_empty());
    }

    #[test]
    fn the_whole_file_parses() {
        let c = AdeConfig::parse(
            "[layout]\nright = [\"changes:panel\"]\nleft = []\n\n[layout.size]\nright = 39\n\n[keys]\nleader = \"ctrl+b\"\n\n[machines.box]\nssh = \"me@box\"\n",
            "config-ade.toml",
        )
        .unwrap();
        assert_eq!(
            c.layout.right.as_deref(),
            Some(&["changes:panel".to_owned()][..])
        );
        assert_eq!(c.layout.left.as_deref(), Some(&[][..]));
        assert_eq!(c.layout.size.right, Some(39));
        assert_eq!(c.leader(), "ctrl+b");
        assert_eq!(c.machines["box"].ssh, "me@box");
    }

    #[test]
    fn an_unknown_key_is_refused_with_what_the_file_takes() {
        for text in [
            "[layout]\ntop = []\n",
            "[keyz]\nleader = \"x\"\n",
            "[machines.b]\nssh = \"a\"\nport = 2\n",
        ] {
            let err = AdeConfig::parse(text, "config-ade.toml")
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("unknown field") && err.contains("remove it"),
                "{text}: {err}"
            );
        }
    }

    #[test]
    fn bad_values_say_what_to_write() {
        let err = |t: &str| AdeConfig::parse(t, "f").unwrap_err().message;
        assert!(err("[layout]\nright = [\"changes\"]\n").contains("\"<extension>:<surface>\""));
        assert!(err("[layout.size]\nright = 0\n").contains("1 or more"));
        assert!(err("[keys]\nleader = \"\"\n").contains("ctrl+space"));
        assert!(err("[machines.box]\nssh = \"\"\n").contains("ssh = \"me@box\""));
    }

    #[test]
    fn the_workspace_wins_key_by_key() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user.toml");
        let ws = dir.path().join("ws.toml");
        std::fs::write(
            &user,
            "[layout]\nright = [\"a:b\"]\nleft = [\"c:d\"]\n[layout.size]\nright = 30\n[keys]\nleader = \"ctrl+b\"\n[machines.one]\nssh = \"u@one\"\n",
        )
        .unwrap();
        std::fs::write(
            &ws,
            "[layout]\nright = []\n[machines.two]\nssh = \"u@two\"\n",
        )
        .unwrap();
        let c = AdeConfig::layered(&[user, ws, dir.path().join("missing.toml")]).unwrap();
        assert_eq!(
            c.layout.right.as_deref(),
            Some(&[][..]),
            "the workspace's empty list wins"
        );
        assert_eq!(c.layout.left.as_deref(), Some(&["c:d".to_owned()][..]));
        assert_eq!(c.layout.size.right, Some(30));
        assert_eq!(c.leader(), "ctrl+b");
        assert_eq!(c.machines.len(), 2);
    }

    #[test]
    fn hidden_views_are_kept_layered_and_checked() {
        let c = AdeConfig::parse("[layout]\nhidden = [\"changes:panel\"]\n", "f").unwrap();
        assert_eq!(
            c.layout.hidden.as_deref(),
            Some(&["changes:panel".to_owned()][..])
        );
        let err = AdeConfig::parse("[layout]\nhidden = [\"changes\"]\n", "f").unwrap_err();
        assert!(
            err.message.contains("[layout] hidden")
                && err.message.contains("<extension>:<surface>"),
            "{err}"
        );
        let shown = AdeConfig::parse("[layout]\nhidden = []\n", "f").unwrap();
        assert_eq!(
            c.clone().over(shown).layout.hidden.as_deref(),
            Some(&[][..]),
            "the closer file wins"
        );
        assert_eq!(
            c.clone().over(AdeConfig::default()).layout.hidden,
            c.layout.hidden
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let mut hidden = toml_edit::Array::new();
        hidden.push("ci-board:runs");
        set(&path, &["layout", "hidden"], toml_edit::value(hidden)).unwrap();
        assert_eq!(
            AdeConfig::read(&path).unwrap().layout.hidden.as_deref(),
            Some(&["ci-board:runs".to_owned()][..])
        );
        let mut bad = toml_edit::Array::new();
        bad.push("nope");
        assert!(
            set(&path, &["layout", "hidden"], toml_edit::value(bad)).is_err(),
            "refused, nothing written"
        );
    }

    #[test]
    fn machines_are_added_and_removed_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        std::fs::write(
            &path,
            "# mine
[keys]
leader = \"ctrl+b\"
",
        )
        .unwrap();
        set_machine(&path, "box", "me@box").unwrap();
        set_machine(&path, "lab", "ssh://me@lab:2222").unwrap();
        let c = AdeConfig::read(&path).unwrap();
        assert_eq!(c.machines["box"].ssh, "me@box");
        assert_eq!(c.machines.len(), 2);
        assert!(remove_machine(&path, "box").unwrap());
        assert!(!remove_machine(&path, "box").unwrap(), "gone already");
        assert!(remove_machine(&path, "lab").unwrap());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.starts_with(
                "# mine
"
            ) && !text.contains("machines"),
            "{text}"
        );
        assert!(!remove_machine(&dir.path().join("none.toml"), "box").unwrap());
    }

    #[test]
    fn set_keeps_comments_and_refuses_what_breaks_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        std::fs::write(&path, "# mine\n[keys]\nleader = \"ctrl+b\"\n").unwrap();
        let mut right = toml_edit::Array::new();
        right.push("changes:panel");
        set(&path, &["layout", "right"], toml_edit::value(right)).unwrap();
        set(&path, &["layout", "size", "right"], toml_edit::value(39)).unwrap();
        set(
            &path,
            &["machines", "box", "ssh"],
            toml_edit::value("me@box"),
        )
        .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine\n"), "{text}");
        let c = AdeConfig::read(&path).unwrap();
        assert_eq!(
            c.layout.right.as_deref(),
            Some(&["changes:panel".to_owned()][..])
        );
        assert_eq!(c.layout.size.right, Some(39));
        assert_eq!(c.machines["box"].ssh, "me@box");
        let err = set(&path, &["layout", "top"], toml_edit::value(1)).unwrap_err();
        assert!(err.message.contains("unknown field"), "{err}");
        assert_eq!(AdeConfig::read(&path).unwrap(), c, "nothing written");
    }
}
