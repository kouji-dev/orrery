//! What each extension's process costs right now: memory and CPU, sampled
//! from the OS (decision 0066 §9). The supervisor says which pid runs; this
//! module says what that pid uses.
//!
//! Memory is **private** memory, what a process alone holds: private bytes on
//! Windows, the proportional set on Linux, the resident set elsewhere.
//!
//! CPU is measured between two samples. One process-wide [`System`] keeps the
//! previous one, so a sample never sleeps: the first sample of a pid has no
//! CPU figure, and every later one covers the time since the one before.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::supervisor::SupervisorStatus;

/// One process at one sample.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ProcStats {
    /// Private memory, in bytes.
    pub memory_bytes: u64,
    /// CPU since the previous sample, percent of one core. `None` at a pid's
    /// first sample.
    pub cpu_percent: Option<f32>,
    /// How long the process has run, in seconds.
    pub uptime_secs: u64,
}

/// Sample `pids`, without blocking. A pid that has gone is absent from the
/// result.
#[must_use]
pub fn sample(pids: &[u32]) -> HashMap<u32, ProcStats> {
    static SYSTEM: OnceLock<Mutex<System>> = OnceLock::new();
    let pids: Vec<Pid> = pids.iter().map(|p| Pid::from_u32(*p)).collect();
    let kind = ProcessRefreshKind::nothing().with_cpu().with_memory();
    let mut sys = SYSTEM
        .get_or_init(|| Mutex::new(System::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let seen: Vec<bool> = pids.iter().map(|p| sys.process(*p).is_some()).collect();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, kind);
    pids.iter()
        .zip(seen)
        .filter_map(|(pid, seen)| {
            let process = sys.process(*pid)?;
            let stats = ProcStats {
                memory_bytes: private_bytes(pid.as_u32()).unwrap_or_else(|| process.memory()),
                cpu_percent: seen.then(|| process.cpu_usage()),
                uptime_secs: process.run_time(),
            };
            Some((pid.as_u32(), stats))
        })
        .collect()
}

/// Copy each sampled process onto the status that runs it. A status with no
/// pid, or whose process is not in `sampled`, keeps `None` for both.
pub fn fill(statuses: &mut [SupervisorStatus], sampled: &HashMap<u32, ProcStats>) {
    for status in statuses {
        if let Some(stats) = status.pid.and_then(|pid| sampled.get(&pid)) {
            status.memory_bytes = Some(stats.memory_bytes);
            status.cpu_percent = stats.cpu_percent;
        }
    }
}

/// Private bytes: what the process committed that no other process shares.
#[cfg(windows)]
#[allow(unsafe_code, reason = "there is no safe K32GetProcessMemoryInfo")]
fn private_bytes(pid: u32) -> Option<u64> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: a null handle is checked before use and closed exactly once;
    // `counters` is a live, correctly sized out-parameter whose `cb` says so.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut counters: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        let size = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>()).ok()?;
        counters.cb = size;
        let ok = K32GetProcessMemoryInfo(
            handle,
            std::ptr::from_mut(&mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            size,
        );
        CloseHandle(handle);
        (ok != 0).then_some(counters.PrivateUsage as u64)
    }
}

/// The proportional set: each shared page split between the processes that
/// map it. `None` (and the resident set instead) where the kernel has no
/// `smaps_rollup`.
#[cfg(target_os = "linux")]
fn private_bytes(pid: u32) -> Option<u64> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?;
    let line = text.lines().find(|l| l.starts_with("Pss:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

/// The resident set stands in.
#[cfg(not(any(windows, target_os = "linux")))]
fn private_bytes(_pid: u32) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::supervisor::SupervisorState;

    fn status(ext: &str, pid: Option<u32>) -> SupervisorStatus {
        SupervisorStatus {
            ext: ext.parse().expect("a valid id"),
            state: SupervisorState::Ready,
            pid,
            started_at: None,
            uptime: Some(Duration::from_secs(1)),
            restarts: 0,
            last_exit: None,
            in_flight: 0,
            last_activity: None,
            memory_bytes: None,
            cpu_percent: None,
        }
    }

    #[test]
    fn fill_sets_only_the_processes_it_sampled() {
        let mut statuses = [
            status("alpha", Some(10)),
            status("beta", Some(11)),
            status("gamma", None),
        ];
        let sampled = HashMap::from([(
            10,
            ProcStats {
                memory_bytes: 4096,
                cpu_percent: Some(1.5),
                uptime_secs: 1,
            },
        )]);
        fill(&mut statuses, &sampled);
        assert_eq!(statuses[0].memory_bytes, Some(4096));
        assert_eq!(statuses[0].cpu_percent, Some(1.5));
        assert_eq!(statuses[1].memory_bytes, None, "pid 11 was not sampled");
        assert_eq!(statuses[2].cpu_percent, None, "no pid, no sample");
    }

    #[test]
    fn sample_reads_this_process() {
        let me = std::process::id();
        let got = sample(&[me]);
        assert!(got.get(&me).is_some_and(|s| s.memory_bytes > 0), "{got:?}");
    }
}
