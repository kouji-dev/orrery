//! Orchestrator health for the status bar ("orchestrator: healthy").
//!
//! The ADE's orchestrator is the agent runtime ([`super::RuntimeService`]) plus
//! the Windows job object that guarantees the process tree dies with the app.
//! There is no separate supervisor process, so the signal is what can actually
//! go wrong in-process:
//!
//! - the runtime's agent table answers (its lock is only ever held for map
//!   ops; a poisoned or wedged lock means every agent command would hang) →
//!   otherwise `down`;
//! - the kill-on-close job object is alive → otherwise `degraded` (agents can
//!   orphan on a crash, but the runtime itself works).

use std::time::Duration;

use serde::Serialize;
use tauri::State;

use super::jobobj::JobGuard;
use super::RuntimeService;

/// How long the agent table may take to answer before it counts as wedged.
const PROBE_WAIT: Duration = Duration::from_millis(250);

/// Outcome of asking the runtime's agent table for its lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe {
    Responsive { agents: usize },
    /// A thread panicked while holding the lock.
    Poisoned,
    /// The lock stayed taken past [`PROBE_WAIT`].
    Stuck,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrchestratorHealth {
    /// `healthy | degraded | down`.
    pub status: &'static str,
    /// Live agent PTYs (0 when the table did not answer).
    pub agents: usize,
    /// Why it is not healthy; `None` when it is.
    pub reason: Option<String>,
}

/// Pure verdict from the two signals. `job` = [`JobGuard::alive`].
pub fn assess(probe: Probe, job: Option<bool>) -> OrchestratorHealth {
    match probe {
        Probe::Poisoned => OrchestratorHealth {
            status: "down",
            agents: 0,
            reason: Some("the agent runtime crashed (its table is poisoned) — restart Orrery".into()),
        },
        Probe::Stuck => OrchestratorHealth {
            status: "down",
            agents: 0,
            reason: Some("the agent runtime is not answering — restart Orrery".into()),
        },
        Probe::Responsive { agents } => match job {
            Some(false) => OrchestratorHealth {
                status: "degraded",
                agents,
                reason: Some(
                    "process-tree job object is missing — agents may outlive Orrery after a crash".into(),
                ),
            },
            _ => OrchestratorHealth { status: "healthy", agents, reason: None },
        },
    }
}

/// Cheap (one lock probe + one handle query); polled by the status bar.
#[tauri::command(async)]
pub fn orchestrator_health(
    runtime: State<'_, RuntimeService>,
    job: State<'_, JobGuard>,
) -> OrchestratorHealth {
    assess(runtime.probe(PROBE_WAIT), job.alive())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn healthy_when_the_table_answers_and_the_job_holds_or_does_not_apply() {
        for job in [Some(true), None] {
            let h = assess(Probe::Responsive { agents: 3 }, job);
            assert_eq!((h.status, h.agents, h.reason), ("healthy", 3, None));
        }
    }

    #[test]
    fn degraded_without_the_job_object_down_without_the_table() {
        let h = assess(Probe::Responsive { agents: 2 }, Some(false));
        assert_eq!((h.status, h.agents), ("degraded", 2));
        assert!(h.reason.unwrap().contains("job object"));
        for p in [Probe::Poisoned, Probe::Stuck] {
            let h = assess(p, Some(true));
            assert_eq!(h.status, "down");
            assert!(h.reason.unwrap().contains("restart Orrery"));
        }
    }

    #[test]
    fn serializes_camel_case() {
        let v = serde_json::to_value(assess(Probe::Responsive { agents: 1 }, None)).unwrap();
        assert_eq!(v, serde_json::json!({ "status": "healthy", "agents": 1, "reason": null }));
    }

    #[test]
    fn a_fresh_runtime_is_responsive_a_held_lock_is_stuck_a_poisoned_one_is_down() {
        let rt = Arc::new(RuntimeService::new());
        assert_eq!(rt.probe(Duration::from_millis(50)), Probe::Responsive { agents: 0 });
        let guard = rt.procs.lock().unwrap();
        assert_eq!(rt.probe(Duration::from_millis(30)), Probe::Stuck);
        drop(guard);
        let rt2 = rt.clone();
        let _ = std::thread::spawn(move || {
            let _g = rt2.procs.lock().unwrap();
            panic!("poison the table");
        })
        .join();
        assert_eq!(rt.probe(Duration::from_millis(30)), Probe::Poisoned);
    }
}
