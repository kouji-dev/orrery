//! A session's limits from the node's configuration (platform decision 0009,
//! `docs/limits.md` §2–§3).
//!
//! - [`Limits::from_config`]: `[node]` + `[session]` + the machine's memory
//!   → the limits every session on this node starts with. Unset
//!   `session.memory` is `(RAM − node.reserve_memory) / node.max_sessions`,
//!   rounded down to 0.25 GiB; unset `node.*` keys come from the machine's
//!   size row ([`SizeDefaults`]).
//! - [`Limits::ceiling`]: how far a repo's `[resources]` may go: memory up to
//!   `RAM − reserve`, CPUs up to the machine's, PIDs up to 32768, disk
//!   uncapped (it is measured, not enforced, until the hard quota of §5).
//! - [`Limits::for_repo`]: the two together.
//! - [`Runner::machine_memory`]: the daemon's view of the machine's memory.

use std::collections::HashMap;

use orrery_config::node::{NodeSettings, SizeDefaults};
use orrery_config::session::SessionSettings;

use crate::manifest::Resources;
use crate::runner::{Container, Limits, Result, Runner, ctx};

const GIB: u64 = 1 << 30;
/// Memory is handed out in quarters of a GiB.
const STEP: u64 = GIB / 4;
/// Below this a session cannot run `orrery serve` and a toolchain.
const MIN_MEMORY: u64 = 256 << 20;
/// The PID ceiling a repo may ask for (Linux's default `pid_max`).
const MAX_PIDS: i64 = 32_768;

fn gib(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let g = bytes as f64 / GIB as f64;
    format!("{g:.2} GiB")
}

fn to_i64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

#[allow(clippy::cast_possible_truncation)]
fn nano(cpus: f64) -> i64 {
    (cpus * 1e9) as i64
}

impl Limits {
    /// The limits a session on this node starts with.
    ///
    /// `machine_ram` is the memory the kernel reports, in bytes
    /// ([`Runner::machine_memory`]); `None` takes the Medium row.
    ///
    /// # Errors
    ///
    /// When the keys leave a session too little memory, or `session.memory`
    /// asks for more than the machine has beside its reserve. The message
    /// names the key and the fix.
    pub fn from_config(
        node: &NodeSettings,
        session: &SessionSettings,
        machine_ram: Option<u64>,
    ) -> Result<Limits, String> {
        let size = SizeDefaults::for_machine(machine_ram);
        let reserve = node.reserve_memory_on(machine_ram);
        let max_sessions = u64::from(node.max_sessions_on(machine_ram));
        let room = machine_ram.map(|ram| ram.saturating_sub(reserve));
        let memory = match (session.memory, room) {
            (Some(m), Some(room)) if m > room => {
                return Err(format!(
                    "`session.memory` ({}) is more than this machine has beside its reserve ({} of {})\n  fix: lower `session.memory`, or lower `node.reserve_memory`",
                    gib(m),
                    gib(room),
                    gib(machine_ram.unwrap_or_default()),
                ));
            }
            (Some(m), _) => m,
            (None, Some(room)) => {
                let share = room / max_sessions / STEP * STEP;
                if share < MIN_MEMORY {
                    return Err(format!(
                        "{} sessions in {} (RAM {} − `node.reserve_memory` {}) leaves each {} — below {}\n  fix: lower `node.max_sessions` (e.g. 1), lower `node.reserve_memory`, or set `session.memory`",
                        max_sessions,
                        gib(room),
                        gib(machine_ram.unwrap_or_default()),
                        gib(reserve),
                        gib(share),
                        gib(MIN_MEMORY),
                    ));
                }
                share
            }
            (None, None) => u64::try_from(Limits::default().memory_bytes).unwrap_or(2 * GIB),
        };
        Ok(Limits {
            memory_bytes: to_i64(memory),
            nano_cpus: nano(session.cpus.unwrap_or(size.cpus)),
            pids: to_i64(session.pids.unwrap_or(size.pids)),
            disk_bytes: Some(to_i64(session.disk.unwrap_or(size.disk))),
            network: session.network.clone(),
        })
    }

    /// The most a repo's `[resources]` may ask for on this machine
    /// (`docs/limits.md` §2). A session asking more memory than its share
    /// waits for room at admission (the node's job), it is not refused here.
    #[must_use]
    pub fn ceiling(node: &NodeSettings, machine_ram: Option<u64>) -> Limits {
        let ram = machine_ram.unwrap_or(8 * GIB);
        let memory = ram.saturating_sub(node.reserve_memory_on(machine_ram));
        let cpus = std::thread::available_parallelism().map_or(64, std::num::NonZero::get);
        Limits {
            memory_bytes: to_i64(memory.max(MIN_MEMORY)),
            nano_cpus: to_i64(cpus as u64).saturating_mul(1_000_000_000),
            pids: MAX_PIDS,
            disk_bytes: None,
            network: Limits::default().network,
        }
    }

    /// These limits with a repo's `[resources]` applied, capped by
    /// [`Limits::ceiling`]. The network policy is the node's: a repo cannot
    /// widen it.
    #[must_use]
    pub fn for_repo(&self, r: &Resources, node: &NodeSettings, machine_ram: Option<u64>) -> Limits {
        self.with(r, &Self::ceiling(node, machine_ram))
    }
}

impl Runner {
    /// The machine's memory as the Docker daemon sees it (`docker info`
    /// `MemTotal`): on Linux the host's, under Docker Desktop its VM's.
    ///
    /// # Errors
    ///
    /// When the daemon cannot be reached.
    pub async fn machine_memory(&self) -> Result<Option<u64>> {
        let info = self.docker().info().await.map_err(ctx("info"))?;
        Ok(info
            .mem_total
            .and_then(|m| u64::try_from(m).ok())
            .filter(|m| *m > 0))
    }
}

/// A session container's cgroup counters (`memory.events`, `pids.events`),
/// as the node's diagnosis reads them (decision 0009 §5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CgroupEvents {
    /// `memory.events` `oom_kill`: processes the kernel killed for memory.
    pub oom_kill: u64,
    /// `pids.events` `max`: forks refused at `pids.max`.
    pub pids_max: u64,
}

/// The shell line that prints a container's own cgroup counters (cgroup v2,
/// namespaced: `/sys/fs/cgroup` is the container's).
pub const CGROUP_EVENTS: &str = "echo @memory; cat /sys/fs/cgroup/memory.events 2>/dev/null; echo @pids; cat /sys/fs/cgroup/pids.events 2>/dev/null";

/// Read [`CGROUP_EVENTS`]' output. Absent counters are 0.
#[must_use]
pub fn parse_cgroup_events(text: &str) -> CgroupEvents {
    let mut out = CgroupEvents::default();
    let mut section = "";
    for line in text.lines() {
        if let Some(name) = line.trim().strip_prefix('@') {
            section = if name == "pids" { "pids" } else { "memory" };
            continue;
        }
        let mut it = line.split_whitespace();
        let (Some(key), Some(value)) = (it.next(), it.next().and_then(|v| v.parse::<u64>().ok()))
        else {
            continue;
        };
        match (section, key) {
            ("memory", "oom_kill") => out.oom_kill = value,
            ("pids", "max") => out.pids_max = value,
            _ => {}
        }
    }
    out
}

/// `df -Pk <dir>`'s data row → the percent of the filesystem still free.
#[must_use]
pub fn free_percent(df: &str) -> Option<u8> {
    let row = df.lines().rfind(|l| !l.trim().is_empty())?;
    let cols: Vec<&str> = row.split_whitespace().collect();
    // Filesystem 1024-blocks Used Available Capacity Mounted-on
    let size: u64 = cols.get(1)?.parse().ok()?;
    let avail: u64 = cols.get(3)?.parse().ok()?;
    if size == 0 {
        return None;
    }
    u8::try_from(avail.saturating_mul(100) / size).ok()
}

impl Runner {
    /// The session container's writable layer, in bytes (`SizeRw`).
    ///
    /// # Errors
    ///
    /// When Docker fails.
    pub async fn layer_size(&self, c: &Container) -> Result<Option<u64>> {
        let inspect = self
            .docker()
            .inspect_container(
                &c.id,
                Some(bollard::query_parameters::InspectContainerOptions { size: true }),
            )
            .await
            .map_err(ctx("inspect size"))?;
        Ok(inspect.size_rw.and_then(|s| u64::try_from(s).ok()))
    }

    /// Remove the per-repo cache images (`orrery-cache:*`) no container
    /// uses, oldest first, until `enough` were removed (`None`: all of
    /// them). One in use is skipped: Docker refuses it. Returns the tags
    /// removed.
    ///
    /// # Errors
    ///
    /// When Docker cannot list the images.
    pub async fn prune_cache_images(&self, enough: Option<usize>) -> Result<Vec<String>> {
        let mut images = self
            .docker()
            .list_images(Some(bollard::query_parameters::ListImagesOptions {
                filters: Some(HashMap::from([(
                    "reference".to_owned(),
                    vec!["orrery-cache".to_owned()],
                )])),
                ..Default::default()
            }))
            .await
            .map_err(ctx("list images"))?;
        images.sort_by_key(|i| i.created);
        let mut removed = Vec::new();
        for image in images {
            if enough.is_some_and(|n| removed.len() >= n) {
                break;
            }
            let name = image.repo_tags.first().cloned().unwrap_or(image.id.clone());
            if self
                .docker()
                .remove_image(
                    &name,
                    None::<bollard::query_parameters::RemoveImageOptions>,
                    None,
                )
                .await
                .is_ok()
            {
                removed.push(name);
            }
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_config::session::NetworkPolicy;

    fn node(text: &str) -> NodeSettings {
        NodeSettings::from_config(&toml::from_str(text).unwrap()).unwrap()
    }
    fn session(text: &str) -> SessionSettings {
        SessionSettings::from_config(&toml::from_str(text).unwrap()).unwrap()
    }

    // What the kernel reports on Hetzner's 4 / 8 / 16 GB types.
    const SMALL: u64 = 3_900_000_000;
    const MEDIUM: u64 = 8_200_000_000;
    const LARGE: u64 = 16_600_000_000;

    #[test]
    fn limits_follow_the_size_table() {
        let d = SessionSettings::default();
        let n = NodeSettings::default();
        let small = Limits::from_config(&n, &d, Some(SMALL)).unwrap();
        assert_eq!(small.memory_bytes, 5 << 28, "1.25 GiB");
        assert_eq!(small.nano_cpus, 2_000_000_000);
        assert_eq!(small.pids, 4096);
        assert_eq!(small.disk_bytes, Some(6 << 30));
        let medium = Limits::from_config(&n, &d, Some(MEDIUM)).unwrap();
        assert_eq!(medium.memory_bytes, 2 << 30);
        assert_eq!(medium.disk_bytes, Some(10 << 30));
        let large = Limits::from_config(&n, &d, Some(LARGE)).unwrap();
        assert_eq!(large.memory_bytes, 5 << 29, "2.5 GiB");
        assert_eq!(large.nano_cpus, 3_000_000_000);
        assert_eq!(large.disk_bytes, Some(15 << 30));
        assert_eq!(
            Limits::from_config(&n, &d, None).unwrap(),
            Limits::default()
        );
    }

    #[test]
    fn limits_one_key_trades_sessions_for_memory() {
        let one = Limits::from_config(
            &node("[node]\nmax_sessions = 1\n"),
            &SessionSettings::default(),
            Some(SMALL),
        )
        .unwrap();
        assert_eq!(one.memory_bytes, 5 << 29, "one 2.5 GiB session on a Small");
    }

    #[test]
    fn limits_written_keys_win() {
        let s = session(
            "[session]\nmemory = \"1g\"\ncpus = 1.5\npids = 512\ndisk = \"4g\"\nnetwork = \"trusted\"\n",
        );
        let l = Limits::from_config(&NodeSettings::default(), &s, Some(LARGE)).unwrap();
        assert_eq!(l.memory_bytes, 1 << 30);
        assert_eq!(l.nano_cpus, 1_500_000_000);
        assert_eq!(l.pids, 512);
        assert_eq!(l.disk_bytes, Some(4 << 30));
        assert_eq!(l.network, NetworkPolicy::Trusted);
    }

    #[test]
    fn limits_impossible_keys_name_the_fix() {
        let why = Limits::from_config(
            &node("[node]\nmax_sessions = 40\n"),
            &SessionSettings::default(),
            Some(SMALL),
        )
        .unwrap_err();
        assert!(
            why.contains("node.max_sessions") && why.contains("fix:"),
            "{why}"
        );
        let why = Limits::from_config(
            &NodeSettings::default(),
            &session("[session]\nmemory = \"8g\"\n"),
            Some(SMALL),
        )
        .unwrap_err();
        assert!(
            why.contains("session.memory") && why.contains("fix:"),
            "{why}"
        );
    }

    #[test]
    fn limits_a_repo_may_ask_up_to_ram_minus_reserve() {
        let n = NodeSettings::default();
        let base = Limits::from_config(&n, &SessionSettings::default(), Some(SMALL)).unwrap();
        let r = Resources {
            memory: Some("16g".into()),
            cpus: None,
            pids: Some(100_000),
            disk: Some("30g".into()),
        };
        let l = base.for_repo(&r, &n, Some(SMALL));
        assert_eq!(
            u64::try_from(l.memory_bytes).unwrap(),
            SMALL - GIB,
            "RAM − reserve"
        );
        assert_eq!(l.pids, MAX_PIDS);
        assert_eq!(l.disk_bytes, Some(30 << 30), "disk is measured, not capped");
        assert_eq!(l.nano_cpus, base.nano_cpus, "unset keeps the node's");
        assert_eq!(l.network, base.network);
    }

    #[test]
    fn limits_cgroup_counters_and_free_space_are_read() {
        let ev = parse_cgroup_events("@memory\nlow 0\nmax 3\noom 1\noom_kill 2\n@pids\nmax 7\n");
        assert_eq!(
            ev,
            CgroupEvents {
                oom_kill: 2,
                pids_max: 7
            },
            "memory's `max` is not the PIDs'"
        );
        assert_eq!(parse_cgroup_events("@memory\nmax 3\n@pids\n").pids_max, 0);
        assert_eq!(parse_cgroup_events(""), CgroupEvents::default());
        let df = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/sda1 40000000 36000000 4000000 90% /work\n";
        assert_eq!(free_percent(df), Some(10));
        assert_eq!(free_percent("nonsense"), None);
    }
}
