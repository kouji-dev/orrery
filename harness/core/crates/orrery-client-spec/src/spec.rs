//! What a `[ui.<id>]` table says, and what it turns into.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

/// The environment variable carrying the endpoint a client attaches to.
pub const ENDPOINT_VAR: &str = "ORRERY_ENDPOINT";

/// The environment variable carrying the session a client attaches to.
pub const SESSION_VAR: &str = "ORRERY_SESSION";

/// A client, as configuration describes it.
///
/// Every field but `command` is optional, because the smallest honest client is
/// a program that reads [`ENDPOINT_VAR`] and needs no arguments at all.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientSpec {
    /// The id it is selected by: the `<id>` in `[ui.<id>]`.
    ///
    /// Not read from the table — it *is* the table's name — so a table that
    /// writes `id = "something-else"` is a malformed table rather than a
    /// client that can rename itself out from under `--ui`.
    #[serde(skip)]
    pub id: String,
    /// What to call it in help and errors. The id, when unset.
    pub label: Option<String>,
    /// The program. Looked up on `PATH` unless it is a path.
    pub command: String,
    /// Its arguments, one array entry per argv element.
    #[serde(default)]
    pub args: Vec<String>,
    /// Extra environment. [`ENDPOINT_VAR`] and [`SESSION_VAR`] are exported
    /// whatever this says.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// What to start it in. The inherited directory, when unset.
    pub cwd: Option<PathBuf>,
    /// A cheap argv that proves the program is installed, run before the real
    /// one so a missing interpreter is a sentence rather than an `ErrorKind`
    /// from somewhere inside `std::process`.
    #[serde(default)]
    pub probe: Vec<String>,
}

/// A `[ui.<id>]` table that does not describe a client.
#[derive(Debug, thiserror::Error)]
#[error("`[ui.{id}]` is not a client: {source}")]
pub struct SpecError {
    /// Which table.
    pub id: String,
    /// What was wrong with it.
    #[source]
    pub source: toml::de::Error,
}

impl ClientSpec {
    /// Read one `[ui.<id>]` table.
    ///
    /// # Errors
    ///
    /// [`SpecError`] when the table has no `command`, or has a key this
    /// version does not know — an unknown key is a typo far more often than it
    /// is a feature, and a silently ignored `commnad` is a client that never
    /// starts for no stated reason.
    pub fn from_table(id: &str, table: toml::Table) -> Result<Self, SpecError> {
        let mut spec: Self =
            toml::Value::Table(table)
                .try_into()
                .map_err(|source| SpecError {
                    id: id.to_owned(),
                    source,
                })?;
        spec.id = id.to_owned();
        Ok(spec)
    }

    /// What to call it.
    #[must_use]
    pub fn label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.id)
    }

    /// The argv and environment this spec makes for one session.
    ///
    /// The placeholders are expanded here and nowhere else, so what
    /// [`spawn`](crate::spawn) runs is exactly what a test can assert on
    /// without starting a process.
    #[must_use]
    pub fn resolve(&self, endpoint: &str, session: &str) -> Invocation {
        let mut env: BTreeMap<String, String> = self
            .env
            .iter()
            .map(|(k, v)| (k.clone(), crate::expand(v, endpoint, session)))
            .collect();
        // Last, and unconditionally: the endpoint is the whole contract, and a
        // table may not take it away.
        env.insert(ENDPOINT_VAR.to_owned(), endpoint.to_owned());
        env.insert(SESSION_VAR.to_owned(), session.to_owned());
        Invocation {
            program: self.command.clone(),
            args: self
                .args
                .iter()
                .map(|a| crate::expand(a, endpoint, session))
                .collect(),
            env,
            cwd: self.cwd.clone(),
        }
    }
}

/// One expanded launch: an argv, an environment and a directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    /// The program to run.
    pub program: String,
    /// Its arguments, already expanded.
    pub args: Vec<String>,
    /// The environment to add, already expanded, including the two variables
    /// every client gets.
    pub env: BTreeMap<String, String>,
    /// Where to run it.
    pub cwd: Option<PathBuf>,
}
