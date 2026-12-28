//! Orrery's own folder, closed to an agent's file tools whatever the rules say.
//!
//! It holds the settings, the stored sign-ins and what is trusted. A session whose working folder
//! contains it would otherwise read the keys, or allow itself everything in `config.toml`, under
//! the floor's `./**`. The shell is not covered: a command is asked about instead.

use std::path::PathBuf;

use orrery_platform::{Os, Paths as _};
use orrery_proto::Aspect;

use crate::r#match::{fold, key, real_path};

/// Where a node's sessions work, so the rules decide there.
const WORK: &str = "node/workspaces";

/// Holds no setting and no sign-in, so the rules decide about reading it. `output` and `tasks` keep
/// what earlier commands printed, which a session is told to read back.
const READABLE: &[&str] = &[
    "AGENTS.md",
    "agents",
    "extensions",
    "mods",
    "output",
    "skills",
    "tasks",
    "tmp/paste",
];

/// Orrery's folders, as `normalise_path` gives a file in them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Homes(Vec<String>);

impl Homes {
    /// `ORRERY_HOME` when set, and always `~/.orrery`: a run with a home of its own must not reach
    /// the keys of the installed one either.
    pub(crate) fn current() -> Self {
        let set = std::env::var_os("ORRERY_HOME").map(PathBuf::from);
        // On Windows `HOME` may name another folder than the one the installed app uses.
        let usual = std::env::var_os("USERPROFILE").map(PathBuf::from);
        let usual = usual.into_iter().chain(Os::home());
        let usual = usual.filter(|h| !h.as_os_str().is_empty());
        Self::of(set.into_iter().chain(usual.map(|h| h.join(".orrery"))))
    }

    /// These folders. An empty path is none, never everything.
    pub(crate) fn of(folders: impl IntoIterator<Item = PathBuf>) -> Self {
        let here = std::env::current_dir().unwrap_or_default();
        Self(
            folders
                .into_iter()
                .filter(|f| !f.as_os_str().is_empty())
                .map(|f| key(&real_path(&f.to_string_lossy(), &here)))
                .map(|f| f.trim_end_matches('/').to_owned())
                .filter(|f| !f.is_empty())
                .collect(),
        )
    }

    /// Whether `path`, normalised, is in one of them and not in a part the rules decide about.
    pub(crate) fn closed(&self, aspect: Aspect, path: &str) -> bool {
        self.0.iter().any(|home| {
            let Some(rest) = below(path, home) else {
                return false;
            };
            let open = |part: &str| below(rest, &fold(part)).is_some();
            !(open(WORK) || (aspect == Aspect::Read && READABLE.iter().any(|p| open(p))))
        })
    }
}

/// What is left of `path` under `folder`: empty for the folder itself, `None` outside it.
pub(crate) fn below<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(folder)?;
    if rest.is_empty() {
        Some(rest)
    } else {
        rest.strip_prefix('/')
    }
}

/// The refusal, for the model and the person alike.
pub(crate) fn refusal(what: &str) -> String {
    format!(
        "`{what}` is inside Orrery's own folder, which holds the settings, the sign-ins and what is trusted: no rule opens it to an agent's file tools. Work in a project folder, and change settings with `orrery` itself"
    )
}
