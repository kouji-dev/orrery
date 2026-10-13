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

use orrery_config::node::{NodeSettings, SizeDefaults};
use orrery_config::session::SessionSettings;

use crate::manifest::Resources;
use crate::runner::{Limits, Result, Runner, ctx};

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
}
