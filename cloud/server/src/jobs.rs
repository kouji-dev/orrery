//! Labelled, leased background jobs (plan 13, decision 0015 §6): the work
//! that used to be a detached `tokio::spawn` (provisioning) or a per-process
//! loop (the handoff, retention and reconcile sweeps) is a row in `jobs`
//! (migration 0017), named by `kind` + `label`.
//!
//! ```text
//! pending ──claim (owner, lease_until = now + LEASE)──▶ running on one replica
//!    ▲            │ renewed every LEASE/3 while it runs
//!    │            ├──▶ done | failed                 (one-shot: provision)
//!    └────────────┴──▶ pending, run_at = now + every (periodic: sweeps, reconcile)
//! a lease that ran out (the replica died) ──▶ claimed again: the work resumes
//! ```
//!
//! On Postgres a claim takes the row `FOR UPDATE SKIP LOCKED`, so replicas
//! never wait on each other's job; on SQLite one process runs everything and
//! the same claim is a plain compare-and-set. Every job is idempotent: a
//! claimed-again provision picks up where the last one stopped
//! ([`crate::routes::instances::provision`]).

use std::time::Duration;

use rusqlite::{OptionalExtension, params};

use crate::AppState;
use crate::sql::Connection;

pub const PROVISION: &str = "provision";
pub const SWEEP_HANDOFFS: &str = "sweep.handoffs";
pub const SWEEP_RETENTION: &str = "sweep.retention";
pub const RECONCILE: &str = "reconcile";
pub const SWEEP_UNPAID: &str = "sweep.unpaid";

/// Periodic jobs and how often each runs (seconds).
const PERIODIC: &[(&str, i64)] = &[
    (SWEEP_HANDOFFS, 15),
    (SWEEP_RETENTION, 3600),
    (RECONCILE, 300),
    (SWEEP_UNPAID, 600),
];

/// Seconds a claim holds a job without a renewal.
pub const LEASE: i64 = 60;
/// A provision claimed this many times (each a crash or a lost replica)
/// fails the instance rather than loop.
const MAX_ATTEMPTS: i64 = 5;
/// How often a runner looks for due jobs.
const TICK: Duration = Duration::from_secs(5);

/// A job this replica holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claimed {
    pub kind: String,
    pub label: String,
    /// Claims so far, this one included.
    pub attempts: i64,
}

/// How a run ended.
pub enum Outcome {
    Done,
    Failed(String),
    /// Back to pending, due at this time.
    Again(i64),
}

/// Add a job unless one with this kind and label exists.
///
/// # Errors
///
/// A database error.
pub fn enqueue(
    c: &Connection,
    kind: &str,
    label: &str,
    run_at: i64,
    now: i64,
) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO jobs (kind, label, state, run_at, created_at, updated_at)
         VALUES (?1, ?2, 'pending', ?3, ?4, ?4) ON CONFLICT DO NOTHING",
        params![kind, label, run_at, now],
    )?;
    Ok(())
}

/// Make a job pending again (a new one when there is none), unless it is.
///
/// # Errors
///
/// A database error.
pub fn rearm(c: &Connection, kind: &str, label: &str, now: i64) -> rusqlite::Result<bool> {
    Ok(c.execute(
        "INSERT INTO jobs (kind, label, state, run_at, created_at, updated_at)
         VALUES (?1, ?2, 'pending', ?3, ?3, ?3)
         ON CONFLICT (kind, label) DO UPDATE SET state = 'pending', run_at = excluded.run_at,
           owner = NULL, lease_until = NULL, updated_at = excluded.updated_at
         WHERE jobs.state != 'pending'",
        params![kind, label, now],
    )? == 1)
}

/// Run a periodic job at the next tick rather than at its next turn.
///
/// # Errors
///
/// A database error.
pub fn soon(c: &Connection, kind: &str, now: i64) -> rusqlite::Result<()> {
    c.execute(
        "UPDATE jobs SET run_at = ?1 WHERE kind = ?2 AND label = '' AND state = 'pending' AND run_at > ?1",
        params![now, kind],
    )?;
    Ok(())
}

/// Claim the next due job (or the one named by `which`) for `owner`: a
/// pending one whose lease is free or ran out.
///
/// # Errors
///
/// A database error.
pub fn claim(
    c: &Connection,
    owner: &str,
    now: i64,
    which: Option<(&str, &str)>,
) -> rusqlite::Result<Option<Claimed>> {
    let lock = if c.is_postgres() {
        " FOR UPDATE SKIP LOCKED"
    } else {
        ""
    };
    let (kind, label) = which.unzip();
    c.query_row(
        &format!(
            "UPDATE jobs SET owner = ?1, lease_until = ?2 + {LEASE}, attempts = attempts + 1, updated_at = ?2
             WHERE (kind, label) IN (
               SELECT kind, label FROM jobs
               WHERE state = 'pending' AND run_at <= ?2 AND (lease_until IS NULL OR lease_until < ?2)
                 AND (CAST(?3 AS TEXT) IS NULL OR (kind = ?3 AND label = ?4))
               ORDER BY run_at LIMIT 1{lock})
             RETURNING kind, label, attempts"
        ),
        params![owner, now, kind, label],
        |r| {
            Ok(Claimed {
                kind: r.get(0)?,
                label: r.get(1)?,
                attempts: r.get(2)?,
            })
        },
    )
    .optional()
}

/// Keep holding a job. False when it is no longer ours (the lease ran out
/// and another replica took it).
///
/// # Errors
///
/// A database error.
pub fn renew(c: &Connection, job: &Claimed, owner: &str, now: i64) -> rusqlite::Result<bool> {
    Ok(c.execute(
        "UPDATE jobs SET lease_until = ?1 + ?2, updated_at = ?1
         WHERE kind = ?3 AND label = ?4 AND owner = ?5 AND state = 'pending'",
        params![now, LEASE, job.kind, job.label, owner],
    )? == 1)
}

/// Record how a run ended, if the job is still ours.
///
/// # Errors
///
/// A database error.
pub fn finish(
    c: &Connection,
    job: &Claimed,
    owner: &str,
    now: i64,
    outcome: &Outcome,
) -> rusqlite::Result<bool> {
    let (state, run_at, error, attempts) = match outcome {
        Outcome::Done => ("done", None, None, job.attempts),
        Outcome::Failed(e) => ("failed", None, Some(e.as_str()), job.attempts),
        Outcome::Again(at) => ("pending", Some(*at), None, 0),
    };
    Ok(c.execute(
        "UPDATE jobs SET state = ?1, run_at = COALESCE(?2, run_at), error = ?3, attempts = ?4,
           owner = NULL, lease_until = NULL, updated_at = ?5
         WHERE kind = ?6 AND label = ?7 AND owner = ?8",
        params![
            state, run_at, error, attempts, now, job.kind, job.label, owner
        ],
    )? == 1)
}

/// Let go of every lease: on SQLite one process runs the jobs, so a lease
/// still held at its start belongs to the process that died.
///
/// # Errors
///
/// A database error.
pub fn release_all(c: &Connection) -> rusqlite::Result<usize> {
    c.execute(
        "UPDATE jobs SET owner = NULL, lease_until = NULL WHERE state = 'pending' AND owner IS NOT NULL",
        [],
    )
}

async fn claim_one(state: &AppState, which: Option<(String, String)>) -> Option<Claimed> {
    let (owner, now) = (state.replica.clone(), state.now());
    state
        .db
        .call(move |c| {
            let which = which.as_ref().map(|(k, l)| (k.as_str(), l.as_str()));
            Ok(claim(c, &owner, now, which)?)
        })
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e.message, "jobs: claim failed");
            None
        })
}

/// Run `kind`/`label` on this replica now, if no one else holds it (a new
/// instance's provision starts at once, not at the next tick).
pub fn spawn_now(state: &AppState, kind: &str, label: &str) {
    let (state, which) = (state.clone(), (kind.to_string(), label.to_string()));
    tokio::spawn(async move {
        if let Some(job) = claim_one(&state, Some(which)).await {
            run(state, job).await;
        }
    });
}

/// Claim every due job and start each; the handles finish with the jobs.
pub async fn tick(state: &AppState) -> Vec<tokio::task::JoinHandle<()>> {
    let mut started = Vec::new();
    while let Some(job) = claim_one(state, None).await {
        started.push(tokio::spawn(run(state.clone(), job)));
    }
    started
}

/// The runner: seeds the periodic jobs, then claims due work every few
/// seconds. On SQLite it first takes back the leases of the process before.
pub fn start(state: AppState) {
    tokio::spawn(async move {
        let now = state.now();
        let seeded = state
            .db
            .call(move |c| {
                for (kind, _) in PERIODIC {
                    enqueue(c, kind, "", now, now)?;
                }
                Ok(if c.is_postgres() { 0 } else { release_all(c)? })
            })
            .await;
        match seeded {
            Ok(0) => {}
            Ok(n) => tracing::info!(jobs = n, "jobs: took back the leases of the last run"),
            Err(e) => tracing::warn!(error = %e.message, "jobs: could not seed the periodic jobs"),
        }
        loop {
            if !state.drain.is_draining() {
                tick(&state).await;
            }
            tokio::time::sleep(TICK).await;
        }
    });
}

/// Run a claimed job to its end, renewing the lease meanwhile.
pub async fn run(state: AppState, job: Claimed) {
    let renewing = {
        let (state, job) = (state.clone(), job.clone());
        async move {
            loop {
                tokio::time::sleep(Duration::from_secs((LEASE / 3) as u64)).await;
                let (owner, now, j) = (state.replica.clone(), state.now(), job.clone());
                match state.db.call(move |c| Ok(renew(c, &j, &owner, now)?)).await {
                    Ok(true) => {}
                    Ok(false) => tracing::warn!(kind = %job.kind, label = %job.label,
                        "jobs: the lease was lost; another replica may run this job too"),
                    Err(e) => tracing::warn!(error = %e.message, "jobs: lease renewal failed"),
                }
            }
        }
    };
    let outcome = tokio::select! {
        o = execute(&state, &job) => o,
        () = renewing => Outcome::Done,
    };
    if let Outcome::Failed(e) = &outcome {
        tracing::warn!(kind = %job.kind, label = %job.label, error = %e, "jobs: failed");
    }
    let (owner, now) = (state.replica.clone(), state.now());
    let r = state
        .db
        .call(move |c| Ok(finish(c, &job, &owner, now, &outcome)?))
        .await;
    if let Err(e) = r {
        tracing::warn!(error = %e.message, "jobs: could not record the outcome");
    }
}

async fn execute(state: &AppState, job: &Claimed) -> Outcome {
    let now = state.now();
    let every = |kind: &str| {
        PERIODIC
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(60, |(_, s)| *s)
    };
    match job.kind.as_str() {
        PROVISION if job.attempts > MAX_ATTEMPTS => {
            crate::routes::instances::fail(
                state,
                &job.label,
                &format!(
                    "provisioning was interrupted {} times; the server was deleted and billing stopped",
                    job.attempts - 1
                ),
            )
            .await;
            Outcome::Done
        }
        PROVISION => {
            crate::routes::instances::provision(state.clone(), job.label.clone()).await;
            Outcome::Done
        }
        SWEEP_HANDOFFS => {
            let r = state
                .db
                .call(move |c| Ok(crate::routes::handoffs::expire(c, now)?))
                .await;
            if let Err(e) = r {
                tracing::warn!(error = %e.message, "handoff sweep failed");
            }
            Outcome::Again(now + every(SWEEP_HANDOFFS))
        }
        SWEEP_RETENTION => {
            match state
                .db
                .call(move |c| Ok(crate::routes::sessions::sweep(c, now)?))
                .await
            {
                Ok(0) => {}
                Ok(n) => tracing::info!(sessions = n, "retention: kept sessions deleted"),
                Err(e) => tracing::warn!(error = %e.message, "retention sweep failed"),
            }
            let days = state.cfg.audit_days;
            match state
                .db
                .call(move |c| Ok(crate::routes::audit::sweep(c, now, days)?))
                .await
            {
                Ok(0) => {}
                Ok(n) => tracing::info!(rows = n, "retention: audit rows deleted"),
                Err(e) => tracing::warn!(error = %e.message, "audit retention sweep failed"),
            }
            Outcome::Again(now + every(SWEEP_RETENTION))
        }
        RECONCILE => {
            if let Err(e) = crate::routes::instances::reconcile(state).await {
                tracing::warn!(error = %e, "reconcile failed");
            }
            Outcome::Again(now + every(RECONCILE))
        }
        SWEEP_UNPAID => {
            if let Err(e) = crate::unpaid::sweep(state).await {
                tracing::warn!(error = %e.message, "unpaid sweep failed");
            }
            Outcome::Again(now + every(SWEEP_UNPAID))
        }
        // A kind from a newer release (a rolling deploy): left for a replica that knows it.
        _ => Outcome::Again(now + 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(include_str!("../migrations/0017_jobs.sql"))
            .unwrap();
        Connection::Sqlite(c)
    }

    #[test]
    fn a_job_is_held_by_one_owner_until_its_lease_runs_out() {
        let c = conn();
        enqueue(&c, PROVISION, "i-1", 100, 100).unwrap();
        enqueue(&c, PROVISION, "i-1", 100, 100).unwrap();
        assert_eq!(claim(&c, "a", 99, None).unwrap(), None, "not due yet");
        let job = claim(&c, "a", 100, None).unwrap().expect("due");
        assert_eq!((job.label.as_str(), job.attempts), ("i-1", 1));
        assert_eq!(claim(&c, "b", 120, None).unwrap(), None, "a holds it");
        assert!(renew(&c, &job, "a", 150).unwrap());
        assert_eq!(
            claim(&c, "b", 200, None).unwrap(),
            None,
            "renewed until 210"
        );
        // a dies: b takes it once the lease runs out, and a cannot finish it.
        let again = claim(&c, "b", 211, Some((PROVISION, "i-1")))
            .unwrap()
            .expect("expired");
        assert_eq!(again.attempts, 2);
        assert!(!finish(&c, &job, "a", 212, &Outcome::Done).unwrap());
        assert!(finish(&c, &again, "b", 212, &Outcome::Done).unwrap());
        assert_eq!(claim(&c, "c", 999, None).unwrap(), None, "done stays done");
        assert!(rearm(&c, PROVISION, "i-1", 300).unwrap());
        assert!(
            !rearm(&c, PROVISION, "i-1", 300).unwrap(),
            "already pending"
        );
    }

    #[test]
    fn a_periodic_job_comes_back_and_leases_are_released() {
        let c = conn();
        enqueue(&c, RECONCILE, "", 0, 0).unwrap();
        let job = claim(&c, "a", 10, None).unwrap().unwrap();
        assert!(finish(&c, &job, "a", 10, &Outcome::Again(310)).unwrap());
        assert_eq!(claim(&c, "a", 300, None).unwrap(), None);
        let job = claim(&c, "a", 310, None).unwrap().unwrap();
        assert_eq!(
            job.attempts, 1,
            "a periodic job counts from zero each round"
        );
        assert_eq!(release_all(&c).unwrap(), 1);
        assert!(claim(&c, "b", 311, None).unwrap().is_some());
    }
}
