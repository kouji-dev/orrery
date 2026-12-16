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
//! retain_days = 14         # a hibernated session is removed after this long, and so is
//!                          # the worktree a session that moved away left (decision 0014)
//! keep_workspace = false   # `sessions.end` keeps the session's worktree
//! image = "ghcr.io/kouji-dev/orrery-universal:2026.10"
//! orrery_binary = "/usr/local/bin/orrery"   # the Linux binary mounted at /opt/orrery
//! workspaces = "~/.orrery/node/workspaces"  # where repositories and worktrees go
//! allowed_origins = []     # browser origins let past the listener's Origin
//!                          # check; they still need a token (default: none)
//! default = "Zm9vYmFyYmF6"  # the node commands reach (decision 0187): its id, as
//!                          # `orrery node list` shows it; the first node started
//!                          # writes it, `orrery node default <id>` changes it
//!
//! [node.k8s]              # with sessions = "k8s" (platform decision 0015)
//! namespace = "orrery-sessions"  # where session pods, volumes and Secrets go
//! runtime_class = "gvisor" # the pods' RuntimeClass; unset: the cluster's default
//! pool_size = 2            # warm pods waiting for a session; 0: none
//! hibernate_hours = 72     # a hibernated session's volume is kept this long
//! storage_class = "hcloud-volumes"  # its StorageClass; unset: the default
//! orrery_image = "ghcr.io/kouji-dev/orrery:latest"  # `orrery` copied into each pod
//! package_cache = "orrery-caches"   # a volume of package caches, read-only
//! extension_cache = "orrery-ext"    # a volume of extensions by profile hash
//! extension_cache_dir = "/var/lib/orrery/ext"  # where the node fills it
//! ```
//!
//! Cloud-init sets `sessions = "container"` on an instance; a computer keeps
//! the default. Every key is a key (decision 0003): writing it by hand does
//! what the instance's setup does.

use std::path::{Path, PathBuf};

use orrery_platform::{Os, Paths};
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
    /// One pod per session on a Kubernetes cluster (platform decision 0015).
    K8s,
}

/// `[node.k8s]`: the cluster a `sessions = "k8s"` node runs its sessions on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct K8sSettings {
    /// `node.k8s.namespace`: where session pods, volumes and Secrets go.
    pub namespace: String,
    /// `node.k8s.runtime_class`: the pods' RuntimeClass (gVisor's `gvisor`).
    /// `None`: the cluster's default runtime.
    pub runtime_class: Option<String>,
    /// `node.k8s.pool_size`: warm pods waiting, unclaimed. 0: no pool.
    pub pool_size: u32,
    /// `node.k8s.hibernate_hours`: a hibernated session's volume is kept
    /// this long, then saved as a handoff bundle and removed.
    pub hibernate_hours: u64,
    /// `node.k8s.storage_class`: the workspace volumes' StorageClass.
    /// `None`: the cluster's default.
    pub storage_class: Option<String>,
    /// `node.k8s.orrery_image`: an image with `/usr/local/bin/orrery` and
    /// `cp`, copied into each pod (the node's own). `None`: the published one.
    pub orrery_image: Option<String>,
    /// `node.k8s.package_cache`: a volume (claim name) holding `pnpm`,
    /// `cargo-registry`, `m2` and `pip`, mounted read-only at `/caches/*`.
    pub package_cache: Option<String>,
    /// `node.k8s.extension_cache`: a volume (claim name) of extensions by
    /// profile hash, mounted read-only at `/opt/orrery-ext`.
    pub extension_cache: Option<String>,
    /// `node.k8s.extension_cache_dir`: where that volume is mounted in the
    /// node, which fills `<dir>/<hash>/extensions` before a session starts.
    /// `None`: the node fills nothing.
    pub extension_cache_dir: Option<PathBuf>,
}

/// `node.k8s.namespace` when unset.
pub const DEFAULT_K8S_NAMESPACE: &str = "orrery-sessions";
/// `node.k8s.pool_size` when unset.
pub const DEFAULT_POOL_SIZE: u32 = 2;
/// `node.k8s.hibernate_hours` when unset (three days).
pub const DEFAULT_HIBERNATE_HOURS: u64 = 72;

impl Default for K8sSettings {
    fn default() -> Self {
        Self {
            namespace: DEFAULT_K8S_NAMESPACE.to_owned(),
            runtime_class: None,
            pool_size: DEFAULT_POOL_SIZE,
            hibernate_hours: DEFAULT_HIBERNATE_HOURS,
            storage_class: None,
            orrery_image: None,
            package_cache: None,
            extension_cache: None,
            extension_cache_dir: None,
        }
    }
}

impl K8sSettings {
    fn from_table(t: &toml::Value) -> Result<Self, String> {
        let mut out = Self::default();
        let Some(t) = t.as_table() else {
            return Err("`node.k8s` must be a table: `[node.k8s]`".to_owned());
        };
        let name = |key: &str, example: &str| -> Result<Option<String>, String> {
            t.get(key)
                .map(|v| {
                    v.as_str()
                        .filter(|s| !s.trim().is_empty())
                        .map(str::to_owned)
                        .ok_or_else(|| {
                            format!("`node.k8s.{key} = {v}`: write a name, e.g. \"{example}\"")
                        })
                })
                .transpose()
        };
        if let Some(ns) = name("namespace", DEFAULT_K8S_NAMESPACE)? {
            out.namespace = ns;
        }
        out.runtime_class = name("runtime_class", "gvisor")?;
        out.storage_class = name("storage_class", "hcloud-volumes")?;
        out.orrery_image = name("orrery_image", "ghcr.io/kouji-dev/orrery:latest")?;
        out.package_cache = name("package_cache", "orrery-caches")?;
        out.extension_cache = name("extension_cache", "orrery-ext")?;
        out.extension_cache_dir =
            name("extension_cache_dir", "/var/lib/orrery/ext")?.map(PathBuf::from);
        if let Some(v) = t.get("pool_size") {
            out.pool_size = v
                .as_integer()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| {
                    format!("`node.k8s.pool_size = {v}`: write a whole number of warm pods, 0 for none, e.g. 2")
                })?;
        }
        if let Some(v) = t.get("hibernate_hours") {
            out.hibernate_hours = v
                .as_integer()
                .and_then(|n| u64::try_from(n).ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| {
                    format!("`node.k8s.hibernate_hours = {v}`: write a whole number of hours above 0, e.g. 72")
                })?;
        }
        Ok(out)
    }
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
    /// (never one with unpushed commits), and so is the worktree a session
    /// that moved to another machine left for the move back (never one
    /// changed since it left).
    pub retain_days: u64,
    /// `node.allowed_origins`: browser origins (`https://app.example`) the
    /// node's HTTP/WebSocket listener lets past its `Origin` check. They are
    /// held to a token all the same. Default: none (security review H1).
    pub allowed_origins: Vec<String>,
    /// `node.default`: the id of the node a command reaches when neither
    /// `--node` nor `ORRERY_NODE_ID` names one (decision 0187 §3).
    pub default: Option<String>,
    /// `[node.k8s]`: the cluster, used when `node.sessions = "k8s"`.
    pub k8s: K8sSettings,
}

/// The key [`NodeSettings::default`] is read from.
pub const DEFAULT_NODE_KEY: &str = "node.default";

/// `node.default` in the config file at `path` (the user's `config.toml`):
/// `None` when the file or the key is absent.
///
/// # Errors
///
/// The file does not parse, or the key is not a string: naming the fix.
pub fn default_node(path: &Path) -> Result<Option<String>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("could not read {}: {e}", path.display())),
    };
    let table: toml::Table = toml::from_str(&text).map_err(|e| {
        format!(
            "{} does not parse: {e}; fix the file, then try again",
            path.display()
        )
    })?;
    match table.get("node").and_then(|n| n.get("default")) {
        None => Ok(None),
        Some(toml::Value::String(id)) if !id.trim().is_empty() => Ok(Some(id.trim().to_owned())),
        Some(v) => Err(format!(
            "`{DEFAULT_NODE_KEY} = {v}` in {}: write a node's id in quotes, as `orrery node list` shows it, or run `orrery node default <id>`",
            path.display()
        )),
    }
}

/// Write `node.default = "<id>"` into the config file at `path`, keeping the rest of it.
///
/// # Errors
///
/// The file does not parse or cannot be written: naming the file.
pub fn set_default_node(path: &Path, id: &str) -> Result<(), String> {
    let mut file = crate::UserConfig::open(path).map_err(|e| e.to_string())?;
    // Quoted: an id of digits alone must stay a string.
    file.set_key(DEFAULT_NODE_KEY, &format!("\"{id}\""))
        .map_err(|e| e.to_string())?;
    file.save().map_err(|e| e.to_string())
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
            default: None,
            k8s: K8sSettings::default(),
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
                Some("k8s") => SessionsWhere::K8s,
                _ => {
                    return Err(format!(
                        "`node.sessions = {v}` is not a choice: write \"host\" (sessions on this machine), \"container\" (one Docker container per session) or \"k8s\" (one pod per session, `[node.k8s]`)"
                    ));
                }
            };
        }
        if let Some(v) = node.get("k8s") {
            out.k8s = K8sSettings::from_table(v)?;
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
        out.default = path("default")?.filter(|id| !id.trim().is_empty());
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
        Some(rest) => Os::home().map_or_else(|| PathBuf::from(p), |h| h.join(rest)),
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
    fn a_cluster_node_reads_node_k8s() {
        let s = read("[node]\nsessions = \"k8s\"\n").unwrap();
        assert_eq!(s.sessions, SessionsWhere::K8s);
        assert_eq!(s.k8s, K8sSettings::default());
        assert_eq!(
            (
                s.k8s.namespace.as_str(),
                s.k8s.pool_size,
                s.k8s.hibernate_hours
            ),
            ("orrery-sessions", 2, 72)
        );
        let s = read("[node]\nsessions = \"k8s\"\n[node.k8s]\nnamespace = \"tenants\"\nruntime_class = \"gvisor\"\npool_size = 0\nhibernate_hours = 24\nstorage_class = \"hcloud-volumes\"\n").unwrap();
        assert_eq!(
            s.k8s,
            K8sSettings {
                namespace: "tenants".into(),
                runtime_class: Some("gvisor".into()),
                pool_size: 0,
                hibernate_hours: 24,
                storage_class: Some("hcloud-volumes".into()),
                ..K8sSettings::default()
            }
        );
        let s = read("[node.k8s]\norrery_image = \"o:1\"\npackage_cache = \"c\"\nextension_cache = \"e\"\nextension_cache_dir = \"/x\"\n").unwrap();
        assert_eq!(
            (
                s.k8s.orrery_image.as_deref(),
                s.k8s.package_cache.as_deref(),
                s.k8s.extension_cache.as_deref(),
                s.k8s.extension_cache_dir
            ),
            (Some("o:1"), Some("c"), Some("e"), Some(PathBuf::from("/x")))
        );
        for (text, key) in [
            ("namespace = 3", "node.k8s.namespace"),
            ("runtime_class = \"\"", "node.k8s.runtime_class"),
            ("pool_size = -1", "node.k8s.pool_size"),
            ("hibernate_hours = 0", "node.k8s.hibernate_hours"),
            ("package_cache = 1", "node.k8s.package_cache"),
        ] {
            let why = read(&format!("[node.k8s]\n{text}\n")).unwrap_err();
            assert!(why.contains(key) && why.contains("e.g."), "{text}: {why}");
        }
        assert!(
            read("[node]\nk8s = 1\n")
                .unwrap_err()
                .contains("[node.k8s]")
        );
        let why = read("[node]\nsessions = \"vm\"\n").unwrap_err();
        assert!(why.contains("\"k8s\""), "{why}");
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
    #[test]
    fn the_default_node_is_read_written_and_kept_a_string() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        assert_eq!(default_node(&path).unwrap(), None, "no file: no default");
        std::fs::write(&path, "# mine\n[node]\nidle_minutes = 5\n").unwrap();
        assert_eq!(default_node(&path).unwrap(), None, "no key: no default");
        set_default_node(&path, "123456789012").unwrap();
        assert_eq!(
            default_node(&path).unwrap().as_deref(),
            Some("123456789012")
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("# mine") && text.contains("idle_minutes = 5"),
            "{text}"
        );
        set_default_node(&path, "Ab-c_9").unwrap();
        assert_eq!(default_node(&path).unwrap().as_deref(), Some("Ab-c_9"));
        assert_eq!(
            read(&text).unwrap().default.as_deref(),
            Some("123456789012")
        );
        std::fs::write(&path, "[node]\ndefault = 3\n").unwrap();
        let why = default_node(&path).unwrap_err();
        assert!(why.contains("orrery node default <id>"), "{why}");
    }
}
