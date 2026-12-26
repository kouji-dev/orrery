//! `[session]`: the defaults every container session runs with (platform
//! decision 0009, `docs/limits.md` §3).
//!
//! ```toml
//! [session]
//! memory = "2g"          # unset: (RAM − node.reserve_memory) / node.max_sessions
//! cpus = 2
//! pids = 4096
//! disk = "10g"           # writable layer + workspace, measured
//! stall_minutes = 10     # a run with no frame this long is cancelled
//! network = "open"       # "open" | "trusted" | "none" | ["trusted", "host", "*.host", ...]
//! worktree = true        # false: a host session works in the repo in place
//! ```
//!
//! `worktree` (harness decision 0051) is for host sessions started on a
//! repository (`sessions.new {repo}`): `true` gives each its own worktree on
//! `agent/<session>` (decision 0046 §2), `false` works in the repository named
//! as it is, on its current branch. A container session always gets a clone
//! of its own.
//!
//! Unset means "derived from the machine" (`orrery-runner`
//! `Limits::from_config`). A repo's `[resources]` in
//! `.orrery/environment.toml` overrides these for that repo, capped by the
//! machine. Every key is a key (decision 0003): cloud-init and a hand-written
//! file do the same thing.

use serde::{Deserialize, Serialize};

/// How long a running turn may go without a frame before it is cancelled.
pub const DEFAULT_STALL_MINUTES: u64 = 10;

/// `session.network`: what a container session may reach (decision 0009 §6
/// step 3). Docker enforces `trusted` and a list (`orrery-runner` `egress`); a
/// cluster does not yet: there they are `open` less the metadata address.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NetworkPolicy {
    /// Outbound open (decision 0008 §2): the default.
    #[default]
    Open,
    /// Registries, git hosts and the model providers only.
    Trusted,
    /// No network at all.
    None,
    /// Only these hosts: a name, `*.name` for every name under it, and
    /// `trusted` for that whole list.
    Hosts(Vec<String>),
}

impl NetworkPolicy {
    /// The value as written in `config.toml`, for labels and messages.
    #[must_use]
    pub fn as_key(&self) -> String {
        match self {
            Self::Open => "open".to_owned(),
            Self::Trusted => "trusted".to_owned(),
            Self::None => "none".to_owned(),
            Self::Hosts(h) => h.join(","),
        }
    }
}

/// The `[session]` table. `None` fields are derived from the machine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionSettings {
    /// `session.memory`, bytes.
    pub memory: Option<u64>,
    /// `session.cpus`, fractional allowed.
    pub cpus: Option<f64>,
    /// `session.pids`.
    pub pids: Option<u64>,
    /// `session.disk`, bytes: writable layer + workspace.
    pub disk: Option<u64>,
    /// `session.stall_minutes`.
    pub stall_minutes: u64,
    /// `session.network`.
    pub network: NetworkPolicy,
    /// `session.worktree`: a host session on a repository gets a worktree
    /// of its own (`true`, the default) or works in it in place (`false`).
    pub worktree: bool,
}

impl Default for SessionSettings {
    fn default() -> Self {
        Self {
            memory: None,
            cpus: None,
            pids: None,
            disk: None,
            stall_minutes: DEFAULT_STALL_MINUTES,
            network: NetworkPolicy::Open,
            worktree: true,
        }
    }
}

impl SessionSettings {
    /// Read `[session]` from the merged configuration.
    ///
    /// # Errors
    ///
    /// A key with a value of the wrong kind, naming the key and an example.
    pub fn from_config(config: &toml::Table) -> Result<Self, String> {
        let mut out = Self::default();
        let Some(t) = config.get("session") else {
            return Ok(out);
        };
        let Some(t) = t.as_table() else {
            return Err("`session` must be a table: `[session]`".to_owned());
        };
        if let Some(v) = t.get("memory") {
            out.memory = Some(size_key("session.memory", v, "2g")?);
        }
        if let Some(v) = t.get("cpus") {
            #[allow(clippy::cast_precision_loss)]
            let n = v.as_float().or_else(|| v.as_integer().map(|i| i as f64));
            out.cpus = Some(n.filter(|n| *n > 0.0 && n.is_finite()).ok_or_else(|| {
                format!("`session.cpus = {v}`: write a number of CPUs above 0, e.g. 2 or 1.5")
            })?);
        }
        if let Some(v) = t.get("pids") {
            out.pids = Some(
                v.as_integer()
                    .and_then(|n| u64::try_from(n).ok())
                    .filter(|n| *n >= 64)
                    .ok_or_else(|| {
                        format!(
                            "`session.pids = {v}`: write a whole number of processes, at least 64, e.g. 4096"
                        )
                    })?,
            );
        }
        if let Some(v) = t.get("disk") {
            out.disk = Some(size_key("session.disk", v, "10g")?);
        }
        if let Some(v) = t.get("stall_minutes") {
            out.stall_minutes = v
                .as_integer()
                .and_then(|n| u64::try_from(n).ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| {
                    format!(
                        "`session.stall_minutes = {v}`: write a whole number of minutes above 0, e.g. 10"
                    )
                })?;
        }
        if let Some(v) = t.get("network") {
            out.network = network(v)?;
        }
        if let Some(v) = t.get("worktree") {
            out.worktree = v.as_bool().ok_or_else(|| {
                format!(
                    "`session.worktree = {v}`: write true (each session on a repository gets a worktree of its own, the default) or false (it works in the repository in place)"
                )
            })?;
        }
        Ok(out)
    }
}

fn network(v: &toml::Value) -> Result<NetworkPolicy, String> {
    const FIX: &str = "write \"open\", \"trusted\", \"none\" or a list of hosts, e.g. [\"trusted\", \"github.com\", \"*.example.com\"]";
    match v {
        toml::Value::String(s) => match s.as_str() {
            "open" => Ok(NetworkPolicy::Open),
            "trusted" => Ok(NetworkPolicy::Trusted),
            "none" => Ok(NetworkPolicy::None),
            _ => Err(format!("`session.network = {v}` is not a choice: {FIX}")),
        },
        toml::Value::Array(items) => {
            let hosts: Option<Vec<String>> = items
                .iter()
                .map(|h| {
                    h.as_str()
                        .map(str::trim)
                        .filter(|h| is_host(h))
                        .map(str::to_owned)
                })
                .collect();
            match hosts {
                Some(h) if !h.is_empty() => Ok(NetworkPolicy::Hosts(h)),
                Some(_) => Err(format!(
                    "`session.network = []` allows nothing: write \"none\" for no network, or {FIX}"
                )),
                None => Err(format!(
                    "`session.network = {v}`: every entry is a host name, with no scheme, port or path; {FIX}"
                )),
            }
        }
        _ => Err(format!("`session.network = {v}`: {FIX}")),
    }
}

/// A host name as `session.network` takes one: letters, digits, `-`, `_` and
/// `.`, with `*.` in front for every name under it.
fn is_host(h: &str) -> bool {
    let name = h.strip_prefix("*.").unwrap_or(h);
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// A size key: `"1.5g"`, `"512m"`, `"2GiB"`, or a whole number of bytes.
///
/// # Errors
///
/// Not a size, or zero: the message names `key` and an example.
pub fn size_key(key: &str, v: &toml::Value, example: &str) -> Result<u64, String> {
    let parsed = match v {
        toml::Value::String(s) => parse_size(s),
        toml::Value::Integer(n) => u64::try_from(*n).ok().filter(|n| *n > 0),
        _ => None,
    };
    parsed.ok_or_else(|| {
        format!("`{key} = {v}`: write a size like \"{example}\" (k, m, g, t; \"1.5g\" is allowed)")
    })
}

/// `4g`, `512m`, `1.5G`, `2GiB`, `1024k`, `2048` (bytes) → bytes; `None` for
/// anything else or zero.
#[must_use]
pub fn parse_size(s: &str) -> Option<u64> {
    let s = s.trim().to_ascii_lowercase();
    let s = s.trim_end_matches('b').trim_end_matches('i');
    let (num, mult) = match s.chars().last()? {
        'k' => (&s[..s.len() - 1], 1u64 << 10),
        'm' => (&s[..s.len() - 1], 1 << 20),
        'g' => (&s[..s.len() - 1], 1 << 30),
        't' => (&s[..s.len() - 1], 1 << 40),
        _ => (s, 1),
    };
    let n: f64 = num.trim().parse().ok()?;
    if !n.is_finite() || n <= 0.0 {
        return None;
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let v = (n * mult as f64) as u64;
    (v > 0).then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<SessionSettings, String> {
        SessionSettings::from_config(&toml::from_str(text).unwrap())
    }

    #[test]
    fn session_nothing_written_is_derived() {
        let s = read("").unwrap();
        assert_eq!(s, SessionSettings::default());
        assert_eq!(s.memory, None);
        assert_eq!(s.stall_minutes, 10);
        assert_eq!(s.network, NetworkPolicy::Open);
        assert!(s.worktree, "a worktree per session by default");
    }

    #[test]
    fn session_worktree_reads_and_a_wrong_value_names_the_key() {
        assert!(
            !read(
                "[session]
worktree = false
"
            )
            .unwrap()
            .worktree
        );
        assert!(
            read(
                "[session]
worktree = true
"
            )
            .unwrap()
            .worktree
        );
        let why = read(
            "[session]
worktree = \"no\"
",
        )
        .unwrap_err();
        assert!(why.contains("session.worktree"), "{why}");
        assert!(why.contains("true") && why.contains("false"), "{why}");
    }

    #[test]
    fn session_every_key_reads() {
        let s = read(
            "[session]\nmemory = \"1.5g\"\ncpus = 1.5\npids = 4096\ndisk = \"10g\"\nstall_minutes = 5\nnetwork = \"none\"\n",
        )
        .unwrap();
        assert_eq!(s.memory, Some(3 << 29));
        assert_eq!(s.cpus, Some(1.5));
        assert_eq!(s.pids, Some(4096));
        assert_eq!(s.disk, Some(10 << 30));
        assert_eq!(s.stall_minutes, 5);
        assert_eq!(s.network, NetworkPolicy::None);
        assert_eq!(read("[session]\ncpus = 2\n").unwrap().cpus, Some(2.0));
        assert_eq!(
            read("[session]\nnetwork = [\"github.com\", \"pypi.org\"]\n")
                .unwrap()
                .network,
            NetworkPolicy::Hosts(vec!["github.com".into(), "pypi.org".into()])
        );
        assert_eq!(
            read("[session]\nnetwork = [\"trusted\", \"*.example.com\"]\n")
                .unwrap()
                .network,
            NetworkPolicy::Hosts(vec!["trusted".into(), "*.example.com".into()])
        );
        assert_eq!(
            read("[session]\nnetwork = \"trusted\"\n").unwrap().network,
            NetworkPolicy::Trusted
        );
    }

    #[test]
    fn session_a_wrong_value_names_the_key_and_an_example() {
        for (text, key, example) in [
            ("memory = \"lots\"", "session.memory", "\"2g\""),
            ("memory = \"0g\"", "session.memory", "\"2g\""),
            ("disk = true", "session.disk", "\"10g\""),
            ("cpus = 0", "session.cpus", "1.5"),
            ("pids = 10", "session.pids", "4096"),
            ("stall_minutes = 0", "session.stall_minutes", "10"),
            ("network = \"closed\"", "session.network", "\"none\""),
            ("network = []", "session.network", "\"none\""),
            ("network = [1]", "session.network", "github.com"),
            (
                "network = [\"https://github.com\"]",
                "session.network",
                "no scheme",
            ),
            ("network = [\"x.org:443\"]", "session.network", "port"),
            ("network = [\"*\"]", "session.network", "*.example.com"),
        ] {
            let why = read(&format!("[session]\n{text}\n")).unwrap_err();
            assert!(why.contains(key) && why.contains(example), "{text}: {why}");
        }
    }

    #[test]
    fn session_sizes_parse() {
        assert_eq!(parse_size("4g"), Some(4 << 30));
        assert_eq!(parse_size("512M"), Some(512 << 20));
        assert_eq!(parse_size("1.5GiB"), Some(3 << 29));
        assert_eq!(parse_size("2048"), Some(2048));
        assert_eq!(parse_size("lots"), None);
        assert_eq!(parse_size("-1g"), None);
    }
}
