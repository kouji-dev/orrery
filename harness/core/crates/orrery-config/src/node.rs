//! `[node]`: how `orrery node` runs the sessions it holds (platform plan 07,
//! harness decision 0046).
//!
//! ```toml
//! [node]
//! sessions = "container"   # "host" (default): sessions run on this machine;
//!                          # "container": one Docker container per session
//! idle_minutes = 15        # a container session idle this long hibernates
//! max_sessions = 3         # running at once; unset: from the machine's memory
//! reserve_memory = "1.5g"  # kept for the host; unset: from the machine's memory
//! retain_days = 14         # a hibernated session is removed after this long
//! keep_workspace = false   # `sessions.end` keeps the session's worktree
//! image = "ghcr.io/kouji-dev/orrery-universal:2026.10"
//! orrery_binary = "/usr/local/bin/orrery"   # the Linux binary mounted at /opt/orrery
//! workspaces = "~/.orrery/node/workspaces"  # where repositories and worktrees go
//! allowed_origins = []     # browser origins let past the listener's Origin
//!                          # check; they still need a token (default: none)
//! ```
//!
//! Cloud-init sets `sessions = "container"` on an instance; a computer keeps
//! the default. Every key is a key (decision 0003): writing it by hand does
//! what the instance's setup does.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Where a node runs its sessions.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionsWhere {
    /// In the node's own process, on this machine.
    #[default]
    Host,
    /// One Docker container per session (platform decision 0006).
    Container,
}

/// The `[node]` table, with its defaults.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeSettings {
    /// `node.sessions`.
    pub sessions: SessionsWhere,
    /// `node.idle_minutes`: idle this long, a container session hibernates.
    pub idle_minutes: u64,
    /// `node.keep_workspace`: keep a session's worktree when it ends.
    pub keep_workspace: bool,
    /// `node.image`: the base image, when not the universal image's latest.
    pub image: Option<String>,
    /// `node.orrery_binary`: the Linux `orrery` mounted into each container.
    /// Absent: this binary, when this machine is Linux.
    pub orrery_binary: Option<PathBuf>,
    /// `node.workspaces`: where repositories and worktrees go.
    pub workspaces: Option<PathBuf>,
    /// `node.max_sessions`: sessions running at once. `None`: from the
    /// machine's memory ([`SizeDefaults::for_machine`]).
    pub max_sessions: Option<u32>,
    /// `node.reserve_memory`, bytes kept for the host. `None`: from the
    /// machine's memory.
    pub reserve_memory: Option<u64>,
    /// `node.retain_days`: a hibernated session is removed after this long
    /// (never one with unpushed commits).
    pub retain_days: u64,
    /// `node.allowed_origins`: browser origins (`https://app.example`) the
    /// node's HTTP/WebSocket listener lets past its `Origin` check. They are
    /// held to a token all the same. Default: none (security review H1).
    pub allowed_origins: Vec<String>,
}

/// How long an idle container session waits before it hibernates.
pub const DEFAULT_IDLE_MINUTES: u64 = 15;
/// How long a hibernated session is kept (decision 0009 §3).
pub const DEFAULT_RETAIN_DAYS: u64 = 14;

const GIB: u64 = 1 << 30;

/// The per-size defaults of decision 0009 §2, picked by the machine's
/// memory: under 6 GiB is Small (`cx22`), under 12 GiB Medium (`cx32`), the
/// rest Large (`cx42`). Unknown memory is Medium.
#[derive(Clone, Debug, PartialEq)]
pub struct SizeDefaults {
    /// Memory kept for the host, bytes.
    pub reserve_memory: u64,
    /// Sessions running at once.
    pub max_sessions: u32,
    /// CPUs per session.
    pub cpus: f64,
    /// Processes per session.
    pub pids: u64,
    /// Disk per session (layer + workspace), bytes.
    pub disk: u64,
}

impl SizeDefaults {
    /// The row of decision 0009 §2 for a machine with `machine_ram` bytes.
    #[must_use]
    pub fn for_machine(machine_ram: Option<u64>) -> Self {
        let ram = machine_ram.unwrap_or(8 * GIB);
        if ram < 6 * GIB {
            Self {
                reserve_memory: GIB,
                max_sessions: 2,
                cpus: 2.0,
                pids: 4096,
                disk: 6 * GIB,
            }
        } else if ram < 12 * GIB {
            Self {
                reserve_memory: 3 * GIB / 2,
                max_sessions: 3,
                cpus: 2.0,
                pids: 4096,
                disk: 10 * GIB,
            }
        } else {
            Self {
                reserve_memory: 2 * GIB,
                max_sessions: 5,
                cpus: 3.0,
                pids: 4096,
                disk: 15 * GIB,
            }
        }
    }
}

impl Default for NodeSettings {
    fn default() -> Self {
        Self {
            sessions: SessionsWhere::Host,
            idle_minutes: DEFAULT_IDLE_MINUTES,
            keep_workspace: false,
            image: None,
            orrery_binary: None,
            workspaces: None,
            max_sessions: None,
            reserve_memory: None,
            retain_days: DEFAULT_RETAIN_DAYS,
            allowed_origins: Vec::new(),
        }
    }
}

impl NodeSettings {
    /// Read `[node]` from the merged configuration.
    ///
    /// # Errors
    ///
    /// A key with a value of the wrong kind, naming the key and the fix.
    pub fn from_config(config: &toml::Table) -> Result<Self, String> {
        let mut out = Self::default();
        let Some(node) = config.get("node") else {
            return Ok(out);
        };
        let Some(node) = node.as_table() else {
            return Err("`node` must be a table: `[node]`".to_owned());
        };
        if let Some(v) = node.get("sessions") {
            out.sessions = match v.as_str() {
                Some("host") => SessionsWhere::Host,
                Some("container") => SessionsWhere::Container,
                _ => {
                    return Err(format!(
                        "`node.sessions = {v}` is not a choice: write \"host\" (sessions on this machine) or \"container\" (one Docker container per session)"
                    ));
                }
            };
        }
        if let Some(v) = node.get("idle_minutes") {
            out.idle_minutes = v
                .as_integer()
                .and_then(|n| u64::try_from(n).ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| format!("`node.idle_minutes = {v}`: write a whole number of minutes above 0, e.g. 15"))?;
        }
        if let Some(v) = node.get("max_sessions") {
            out.max_sessions = Some(
                v.as_integer()
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n > 0)
                    .ok_or_else(|| {
                        format!("`node.max_sessions = {v}`: write a whole number of sessions above 0, e.g. 3")
                    })?,
            );
        }
        if let Some(v) = node.get("reserve_memory") {
            out.reserve_memory = Some(crate::session::size_key("node.reserve_memory", v, "1.5g")?);
        }
        if let Some(v) = node.get("retain_days") {
            out.retain_days = v
                .as_integer()
                .and_then(|n| u64::try_from(n).ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| {
                    format!(
                        "`node.retain_days = {v}`: write a whole number of days above 0, e.g. 14"
                    )
                })?;
        }
        if let Some(v) = node.get("keep_workspace") {
            out.keep_workspace = v
                .as_bool()
                .ok_or_else(|| format!("`node.keep_workspace = {v}`: write true or false"))?;
        }
        let path = |key: &str| -> Result<Option<String>, String> {
            node.get(key)
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| format!("`node.{key} = {v}`: write a string"))
                })
                .transpose()
        };
        if let Some(v) = node.get("allowed_origins") {
            out.allowed_origins = v
                .as_array()
                .and_then(|a| {
                    a.iter()
                        .map(|o| {
                            o.as_str()
                                .map(|o| o.trim().trim_end_matches('/').to_owned())
                                .filter(|o| o.contains("://"))
                        })
                        .collect::<Option<Vec<_>>>()
                })
                .ok_or_else(|| {
                    format!(
                        "`node.allowed_origins = {v}`: write a list of origins, e.g. [\"https://app.example\"]"
                    )
                })?;
        }
        out.image = path("image")?;
        out.orrery_binary = path("orrery_binary")?.map(|p| expand_home(&p));
        out.workspaces = path("workspaces")?.map(|p| expand_home(&p));
        Ok(out)
    }

    /// `node.max_sessions`, or the machine's size default when unset.
    #[must_use]
    pub fn max_sessions_on(&self, machine_ram: Option<u64>) -> u32 {
        self.max_sessions
            .unwrap_or_else(|| SizeDefaults::for_machine(machine_ram).max_sessions)
    }

    /// `node.reserve_memory`, or the machine's size default when unset.
    #[must_use]
    pub fn reserve_memory_on(&self, machine_ram: Option<u64>) -> u64 {
        self.reserve_memory
            .unwrap_or_else(|| SizeDefaults::for_machine(machine_ram).reserve_memory)
    }
}

/// `~/x` → the home directory's `x`.
pub(crate) fn expand_home(p: &str) -> PathBuf {
    match p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
        Some(rest) => std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map_or_else(|| PathBuf::from(p), |h| PathBuf::from(h).join(rest)),
        None => PathBuf::from(p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<NodeSettings, String> {
        NodeSettings::from_config(&toml::from_str(text).unwrap())
    }

    #[test]
    fn allowed_origins_default_to_none() {
        assert!(read("").unwrap().allowed_origins.is_empty());
        let s = read("[node]\nallowed_origins = [\"https://app.example/\"]\n").unwrap();
        assert_eq!(s.allowed_origins, vec!["https://app.example".to_owned()]);
        let why = read("[node]\nallowed_origins = \"*\"\n").unwrap_err();
        assert!(why.contains("node.allowed_origins"), "{why}");
        assert!(read("[node]\nallowed_origins = [\"evil\"]\n").is_err());
    }

    #[test]
    fn nothing_written_is_a_host_node() {
        assert_eq!(read("").unwrap(), NodeSettings::default());
        assert_eq!(read("").unwrap().idle_minutes, 15);
    }

    #[test]
    fn an_instance_runs_containers() {
        let s = read("[node]\nsessions = \"container\"\nidle_minutes = 5\nkeep_workspace = true\nimage = \"img:1\"\n").unwrap();
        assert_eq!(s.sessions, SessionsWhere::Container);
        assert_eq!(s.idle_minutes, 5);
        assert!(s.keep_workspace);
        assert_eq!(s.image.as_deref(), Some("img:1"));
    }

    #[test]
    fn a_wrong_value_names_the_key_and_the_fix() {
        let why = read("[node]\nsessions = \"vm\"\n").unwrap_err();
        assert!(
            why.contains("node.sessions") && why.contains("container"),
            "{why}"
        );
        let why = read("[node]\nidle_minutes = 0\n").unwrap_err();
        assert!(why.contains("node.idle_minutes"), "{why}");
    }

    #[test]
    fn node_limits_keys_read() {
        let s =
            read("[node]\nmax_sessions = 1\nreserve_memory = \"1.5g\"\nretain_days = 7\n").unwrap();
        assert_eq!(s.max_sessions, Some(1));
        assert_eq!(s.reserve_memory, Some(3 << 29));
        assert_eq!(s.retain_days, 7);
        assert_eq!(read("").unwrap().retain_days, 14);
        assert_eq!(
            read("[node]\nreserve_memory = 1073741824\n")
                .unwrap()
                .reserve_memory,
            Some(1 << 30)
        );
    }

    #[test]
    fn node_limits_keys_name_the_fix() {
        for (text, key, example) in [
            ("max_sessions = 0", "node.max_sessions", "e.g. 3"),
            ("max_sessions = \"two\"", "node.max_sessions", "e.g. 3"),
            (
                "reserve_memory = \"lots\"",
                "node.reserve_memory",
                "\"1.5g\"",
            ),
            ("retain_days = -1", "node.retain_days", "e.g. 14"),
        ] {
            let why = read(&format!("[node]\n{text}\n")).unwrap_err();
            assert!(why.contains(key) && why.contains(example), "{text}: {why}");
        }
    }

    #[test]
    fn node_limits_sizes_follow_decision_0009() {
        let gib = 1u64 << 30;
        let small = SizeDefaults::for_machine(Some(3_900_000_000));
        assert_eq!(
            (small.reserve_memory, small.max_sessions, small.disk),
            (gib, 2, 6 * gib)
        );
        let medium = SizeDefaults::for_machine(Some(8_000_000_000));
        assert_eq!(
            (medium.reserve_memory, medium.max_sessions),
            (3 * gib / 2, 3)
        );
        let large = SizeDefaults::for_machine(Some(16_000_000_000));
        assert_eq!(
            (large.reserve_memory, large.max_sessions, large.cpus),
            (2 * gib, 5, 3.0)
        );
        assert_eq!(SizeDefaults::for_machine(None), medium);
        let set = read("[node]\nmax_sessions = 1\n").unwrap();
        assert_eq!(set.max_sessions_on(Some(3_900_000_000)), 1);
        assert_eq!(set.reserve_memory_on(Some(3_900_000_000)), gib);
    }
}
