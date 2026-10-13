//! `[node]`: how `orrery node` runs the sessions it holds (platform plan 07,
//! harness decision 0046).
//!
//! ```toml
//! [node]
//! sessions = "container"   # "host" (default): sessions run on this machine;
//!                          # "container": one Docker container per session
//! idle_minutes = 15        # a container session idle this long hibernates
//! keep_workspace = false   # `sessions.end` keeps the session's worktree
//! image = "ghcr.io/kouji-dev/orrery-universal:2026.10"
//! orrery_binary = "/usr/local/bin/orrery"   # the Linux binary mounted at /opt/orrery
//! workspaces = "~/.orrery/node/workspaces"  # where repositories and worktrees go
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
}

/// How long an idle container session waits before it hibernates.
pub const DEFAULT_IDLE_MINUTES: u64 = 15;

impl Default for NodeSettings {
    fn default() -> Self {
        Self {
            sessions: SessionsWhere::Host,
            idle_minutes: DEFAULT_IDLE_MINUTES,
            keep_workspace: false,
            image: None,
            orrery_binary: None,
            workspaces: None,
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
        out.image = path("image")?;
        out.orrery_binary = path("orrery_binary")?.map(|p| expand_home(&p));
        out.workspaces = path("workspaces")?.map(|p| expand_home(&p));
        Ok(out)
    }
}

/// `~/x` → the home directory's `x`.
fn expand_home(p: &str) -> PathBuf {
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
        assert!(why.contains("node.sessions") && why.contains("container"), "{why}");
        let why = read("[node]\nidle_minutes = 0\n").unwrap_err();
        assert!(why.contains("node.idle_minutes"), "{why}");
    }
}
