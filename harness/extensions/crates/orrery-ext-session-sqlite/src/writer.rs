//! The writer actor: one task per session, owning the write connection.
//!
//! SQLite takes one writer at a time. Rather than discover that as
//! `SQLITE_BUSY` under load, the write path is serialised on purpose: every
//! mutation becomes a [`WriteOp`] on an `mpsc` channel, the actor applies it in
//! **one transaction**, and answers on a `oneshot`.
//!
//! The actor runs on a dedicated OS thread, not a Tokio task. `rusqlite` blocks,
//! and a blocking commit on a runtime worker starves everything sharing that
//! worker — including the very `spawn_blocking` reads this design relies on.
//!
//! **The actor never dies on a failed op.** An error is a value sent back down
//! the `oneshot`; the loop goes round again. A single bad append must not take
//! the session's history offline, because a session store that stops answering
//! ends the session (§4.7).

use std::path::PathBuf;

use orrery_proto::{BranchId, Event, Seq, SessionId, TurnId, Usage};
use orrery_session::SessionError;
use orrery_session::turn::TurnKind;
use rusqlite::{Connection, OptionalExtension, params};
use tokio::sync::{mpsc, oneshot};

use crate::convert::{self, map_err};

/// One mutation.
///
/// Every variant carries its own `reply`, so a caller learns what happened to
/// *its* op and not merely that the actor is alive.
#[non_exhaustive]
pub enum WriteOp {
    /// Create a session and its root branch.
    CreateSession {
        /// The new session.
        session: SessionId,
        /// Its root branch.
        root: BranchId,
        /// The workspace root.
        workspace: String,
        /// The profile it was built from.
        profile: String,
        /// Where to answer.
        reply: oneshot::Sender<Result<SessionId, SessionError>>,
    },
    /// Write one turn, and the event that announces it.
    Append {
        /// Which session's event log to extend.
        session: SessionId,
        /// Which branch.
        branch: BranchId,
        /// Which sequence number — allocated by the lease, not by the actor.
        seq: Seq,
        /// The turn's id.
        id: TurnId,
        /// What the turn is.
        kind: TurnKind,
        /// Where to answer.
        reply: oneshot::Sender<Result<TurnId, SessionError>>,
    },
    /// Fork a branch.
    Branch {
        /// The new branch.
        child: BranchId,
        /// Its session.
        session: SessionId,
        /// Its parent: none for a branch that starts empty.
        parent: Option<BranchId>,
        /// The turn it forks at: none for a branch that starts empty.
        forked_at: Option<TurnId>,
        /// What to call it.
        label: String,
        /// Where to answer.
        reply: oneshot::Sender<Result<BranchId, SessionError>>,
    },
    /// Close a branch. Touches the **child's** row and nothing else — see the
    /// invariant at the top of `orrery_session::lease`.
    CloseBranch {
        /// The branch to close.
        branch: BranchId,
        /// How it went, as the `branches.state` discriminant.
        state: String,
        /// Where to answer.
        reply: oneshot::Sender<Result<(), SessionError>>,
    },
    /// Append one entry to a session's log, allocating the next `seq`.
    Record {
        /// Which session.
        session: SessionId,
        /// What happened.
        kind: orrery_session::EntryKind,
        /// Where to answer: the `seq`.
        reply: oneshot::Sender<Result<u64, SessionError>>,
    },
    /// Take the right to write a session, or refuse naming the holder.
    Claim {
        /// Which session.
        session: SessionId,
        /// Who asks.
        holder: orrery_session::Holder,
        /// Where to answer.
        reply: oneshot::Sender<Result<(), SessionError>>,
    },
    /// Keep a claim alive.
    Heartbeat {
        /// Which session.
        session: SessionId,
        /// Whose claim.
        pid: u32,
    },
    /// Give a claim back.
    Release {
        /// Which session.
        session: SessionId,
        /// Whose claim.
        pid: u32,
        /// Where to answer.
        reply: oneshot::Sender<Result<(), SessionError>>,
    },
    /// Drop a whole session: its events, its turns, its compactions and its
    /// branches, in one transaction. Whole sessions only — see
    /// [`SessionStore::delete`](orrery_session::SessionStore::delete).
    DeleteSession {
        /// Which session.
        session: SessionId,
        /// Where to answer.
        reply: oneshot::Sender<Result<(), SessionError>>,
    },
    /// Write a summary turn and the watermark that points at it, together.
    Compact {
        /// Which session's event log to extend.
        session: SessionId,
        /// Which branch.
        branch: BranchId,
        /// The summary turn's sequence number.
        seq: Seq,
        /// The summary turn's id.
        id: TurnId,
        /// The summary turn.
        kind: TurnKind,
        /// The watermark.
        upto: Seq,
        /// Where to answer.
        reply: oneshot::Sender<Result<u64, SessionError>>,
    },
}

/// A handle onto one session's writer.
#[derive(Clone, Debug)]
pub struct Writer {
    tx: mpsc::UnboundedSender<WriteOp>,
}

impl Writer {
    /// Start the actor on its own thread.
    ///
    /// # Errors
    ///
    /// [`SessionError::Backend`] when the database will not open.
    pub fn spawn(path: PathBuf) -> Result<Self, SessionError> {
        let conn = crate::schema::open_write(&path).map_err(map_err)?;
        let (tx, rx) = mpsc::unbounded_channel();
        std::thread::Builder::new()
            .name("orrery-session-writer".into())
            .spawn(move || run(conn, rx))
            .map_err(SessionError::backend)?;
        Ok(Self { tx })
    }

    /// Hand the actor an op and wait for its answer.
    ///
    /// # Errors
    ///
    /// [`SessionError::Backend`] when the actor is gone, which only happens at
    /// shutdown.
    pub fn send(&self, op: WriteOp) -> Result<(), SessionError> {
        self.tx.send(op).map_err(|_| SessionError::Backend {
            detail: "the session writer has stopped".into(),
        })
    }
}

/// Await a reply, turning a dropped sender into a backend error rather than a
/// panic.
///
/// # Errors
///
/// Whatever the op failed with, or [`SessionError::Backend`] when the actor
/// dropped the reply.
pub async fn wait<T>(rx: oneshot::Receiver<Result<T, SessionError>>) -> Result<T, SessionError> {
    rx.await.map_err(|_| SessionError::Backend {
        detail: "the session writer dropped a reply".into(),
    })?
}

/// Writes after which an idle writer cuts the log file back to empty.
const CHECKPOINT_EVERY: u32 = 2048;

/// Fold the log into the database and truncate it, without waiting: a reader or
/// another session's writer holding it only means the next burst tries again.
fn truncate_log(conn: &Connection) {
    let _ = conn.busy_timeout(std::time::Duration::ZERO);
    let _ = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    let _ = conn.busy_timeout(std::time::Duration::from_secs(10));
}

fn run(mut conn: Connection, mut rx: mpsc::UnboundedReceiver<WriteOp>) {
    let mut writes = 0u32;
    while let Some(op) = rx.blocking_recv() {
        writes += 1;
        // Every arm answers. A failure is a value, never the end of the loop.
        match op {
            WriteOp::CreateSession {
                session,
                root,
                workspace,
                profile,
                reply,
            } => {
                let out = create_session(&mut conn, session, root, &workspace, &profile)
                    .map(|()| session);
                let _ = reply.send(out);
            }
            WriteOp::Append {
                session,
                branch,
                seq,
                id,
                kind,
                reply,
            } => {
                let out = append(&mut conn, session, branch, seq, id, &kind).map(|()| id);
                let _ = reply.send(out);
            }
            WriteOp::Branch {
                child,
                session,
                parent,
                forked_at,
                label,
                reply,
            } => {
                let out =
                    branch(&mut conn, child, session, parent, forked_at, &label).map(|()| child);
                let _ = reply.send(out);
            }
            WriteOp::CloseBranch {
                branch,
                state,
                reply,
            } => {
                let _ = reply.send(close_branch(&mut conn, branch, &state));
            }
            WriteOp::DeleteSession { session, reply } => {
                let _ = reply.send(delete_session(&mut conn, session));
            }
            WriteOp::Record {
                session,
                kind,
                reply,
            } => {
                let _ = reply.send(record(&mut conn, session, &kind));
            }
            WriteOp::Claim {
                session,
                holder,
                reply,
            } => {
                let _ = reply.send(claim(&mut conn, session, &holder));
            }
            WriteOp::Heartbeat { session, pid } => {
                let _ = conn
                    .prepare_cached(
                        "UPDATE writers SET heartbeat_at = ?1 WHERE session = ?2 AND pid = ?3",
                    )
                    .and_then(|mut s| {
                        s.execute(params![now_ms(), session.to_string(), i64::from(pid)])
                    });
            }
            WriteOp::Release {
                session,
                pid,
                reply,
            } => {
                let _ = reply.send(
                    conn.execute(
                        "DELETE FROM writers WHERE session = ?1 AND pid = ?2",
                        params![session.to_string(), i64::from(pid)],
                    )
                    .map(|_| ())
                    .map_err(map_err),
                );
            }
            WriteOp::Compact {
                session,
                branch,
                seq,
                id,
                kind,
                upto,
                reply,
            } => {
                let _ = reply.send(compact(&mut conn, session, branch, seq, id, &kind, upto));
            }
        }
        if writes >= CHECKPOINT_EVERY && rx.is_empty() {
            writes = 0;
            truncate_log(&conn);
        }
    }
    tracing::debug!("session writer stopped: every handle was dropped");
}

fn create_session(
    conn: &mut Connection,
    session: SessionId,
    root: BranchId,
    workspace: &str,
    profile: &str,
) -> Result<(), SessionError> {
    let tx = conn.transaction().map_err(map_err)?;
    tx.execute(
        "INSERT INTO sessions (id, workspace, profile, root_branch, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            convert::id_str(&session),
            workspace,
            profile,
            convert::id_str(&root),
            convert::now_ms()
        ],
    )
    .map_err(map_err)?;
    tx.execute(
        "INSERT INTO branches (id, session, parent_branch, forked_at_turn, label, state) \
         VALUES (?1, ?2, NULL, NULL, 'main', 'open')",
        params![convert::id_str(&root), convert::id_str(&session)],
    )
    .map_err(map_err)?;
    tx.commit().map_err(map_err)
}

/// Drop a session and everything hanging off it, in one transaction.
///
/// The order is children first, so a transaction that is rolled back half way
/// never leaves a branch pointing at a session that is gone. `turns` and
/// `compactions` are keyed by branch rather than by session, hence the
/// subselects; there is no foreign key in the schema to cascade for us, and
/// adding one would rewrite every existing database.
fn delete_session(conn: &mut Connection, session: SessionId) -> Result<(), SessionError> {
    let id = convert::id_str(&session);
    let tx = conn.transaction().map_err(map_err)?;
    let exists: i64 = tx
        .query_row(
            "SELECT count(*) FROM sessions WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .map_err(map_err)?;
    if exists == 0 {
        return Err(SessionError::NoSuchSession { session });
    }
    tx.execute(
        "DELETE FROM compactions WHERE branch IN (SELECT id FROM branches WHERE session = ?1)",
        params![id],
    )
    .map_err(map_err)?;
    tx.execute(
        "DELETE FROM turns WHERE branch IN (SELECT id FROM branches WHERE session = ?1)",
        params![id],
    )
    .map_err(map_err)?;
    tx.execute("DELETE FROM events WHERE session = ?1", params![id])
        .map_err(map_err)?;
    tx.execute("DELETE FROM entries WHERE session = ?1", params![id])
        .map_err(map_err)?;
    tx.execute("DELETE FROM writers WHERE session = ?1", params![id])
        .map_err(map_err)?;
    tx.execute("DELETE FROM branches WHERE session = ?1", params![id])
        .map_err(map_err)?;
    tx.execute("DELETE FROM sessions WHERE id = ?1", params![id])
        .map_err(map_err)?;
    tx.commit().map_err(map_err)
}

/// One turn, one transaction. The turn row and the event that announces it land
/// together or not at all, so a replay can never see an event for a turn that
/// is not there.
fn append(
    conn: &mut Connection,
    session: SessionId,
    branch: BranchId,
    seq: Seq,
    id: TurnId,
    kind: &TurnKind,
) -> Result<(), SessionError> {
    let payload = convert::encode_kind(kind)?;
    let usage = kind.usage();
    let tx = conn.transaction().map_err(map_err)?;
    insert_turn(&tx, branch, seq, id, kind.tag(), &payload)?;
    insert_event(&tx, session, id, usage)?;
    tx.commit().map_err(map_err)
}

fn insert_turn(
    tx: &rusqlite::Transaction<'_>,
    branch: BranchId,
    seq: Seq,
    id: TurnId,
    tag: &str,
    payload: &[u8],
) -> Result<(), SessionError> {
    tx.prepare_cached(
        "INSERT INTO turns (id, branch, seq, kind, payload, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )
    .and_then(|mut s| {
        s.execute(params![
            convert::id_str(&id),
            convert::id_str(&branch),
            seq.0 as i64,
            tag,
            payload,
            convert::now_ms()
        ])
    })
    .map_err(map_err)?;
    Ok(())
}

/// The session-wide event sequence is allocated **inside** the transaction, so
/// two branches appending at once cannot take the same number and leave a gap
/// a client would read as a lost frame.
fn insert_event(
    tx: &rusqlite::Transaction<'_>,
    session: SessionId,
    turn: TurnId,
    usage: Usage,
) -> Result<(), SessionError> {
    let id = convert::id_str(&session);
    let next: i64 = tx
        .prepare_cached("SELECT COALESCE(MAX(seq), 0) + 1 FROM events WHERE session = ?1")
        .and_then(|mut s| s.query_row(params![id], |r| r.get(0)))
        .map_err(map_err)?;
    let event = Event::TurnSettled {
        seq: Seq(next as u64),
        turn,
        usage,
    };
    let payload = convert::encode_event(&event)?;
    tx.prepare_cached("INSERT INTO events (session, seq, payload) VALUES (?1, ?2, ?3)")
        .and_then(|mut s| s.execute(params![id, next, payload]))
        .map_err(map_err)?;
    Ok(())
}

fn branch(
    conn: &mut Connection,
    child: BranchId,
    session: SessionId,
    parent: Option<BranchId>,
    forked_at: Option<TurnId>,
    label: &str,
) -> Result<(), SessionError> {
    conn.execute(
        "INSERT INTO branches (id, session, parent_branch, forked_at_turn, label, state) \
         VALUES (?1, ?2, ?3, ?4, ?5, 'open')",
        params![
            convert::id_str(&child),
            convert::id_str(&session),
            parent.as_ref().map(convert::id_str),
            forked_at.as_ref().map(convert::id_str),
            label
        ],
    )
    .map_err(map_err)?;
    Ok(())
}

/// Only the child's row. Nothing here touches the parent — that is the whole
/// point.
fn close_branch(conn: &mut Connection, branch: BranchId, state: &str) -> Result<(), SessionError> {
    let n = conn
        .execute(
            "UPDATE branches SET state = ?2 WHERE id = ?1",
            params![convert::id_str(&branch), state],
        )
        .map_err(map_err)?;
    if n == 0 {
        return Err(SessionError::NoSuchBranch { branch });
    }
    Ok(())
}

/// The summary turn and the watermark, in one transaction. Nothing is deleted
/// and nothing is updated: `compact` writes.
fn compact(
    conn: &mut Connection,
    session: SessionId,
    branch: BranchId,
    seq: Seq,
    id: TurnId,
    kind: &TurnKind,
    upto: Seq,
) -> Result<u64, SessionError> {
    let payload = convert::encode_kind(kind)?;
    let usage = kind.usage();
    let tx = conn.transaction().map_err(map_err)?;
    insert_turn(&tx, branch, seq, id, kind.tag(), &payload)?;
    insert_event(&tx, session, id, usage)?;
    tx.execute(
        "INSERT INTO compactions (branch, upto_seq, summary_turn) VALUES (?1, ?2, ?3) \
         ON CONFLICT(branch, upto_seq) DO UPDATE SET summary_turn = excluded.summary_turn",
        params![
            convert::id_str(&branch),
            upto.0 as i64,
            convert::id_str(&id)
        ],
    )
    .map_err(map_err)?;
    let covered: i64 = tx
        .query_row(
            "SELECT count(*) FROM turns WHERE branch = ?1 AND seq <= ?2",
            params![convert::id_str(&branch), upto.0 as i64],
            |r| r.get(0),
        )
        .map_err(map_err)?;
    tx.commit().map_err(map_err)?;
    Ok(covered as u64)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// One entry, the next `seq`, one transaction.
fn record(
    conn: &mut Connection,
    session: SessionId,
    kind: &orrery_session::EntryKind,
) -> Result<u64, SessionError> {
    let payload = serde_json::to_vec(kind).map_err(SessionError::backend)?;
    let tx = conn.transaction().map_err(map_err)?;
    let next: i64 = tx
        .prepare_cached("SELECT COALESCE(MAX(seq), 0) + 1 FROM entries WHERE session = ?1")
        .and_then(|mut s| s.query_row([session.to_string()], |r| r.get(0)))
        .map_err(map_err)?;
    tx.prepare_cached(
        "INSERT INTO entries (session, seq, kind, payload, at) VALUES (?1, ?2, ?3, ?4, ?5)",
    )
    .and_then(|mut s| {
        s.execute(params![
            session.to_string(),
            next,
            kind.tag(),
            payload,
            now_ms()
        ])
    })
    .map_err(map_err)?;
    tx.commit().map_err(map_err)?;
    Ok(u64::try_from(next).unwrap_or(0))
}

/// Whether the process that claimed at `claimed_ms` still runs: a process with
/// that pid, started before the claim. A container's store outlives its pid
/// namespace (decision 0064), so a pid alone may name a newer process.
fn alive(pid: u32, claimed_ms: i64) -> bool {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let mut system = System::new();
    let pid = Pid::from_u32(pid);
    system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    // `start_time` is whole seconds: a second's slack for the rounding.
    system
        .process(pid)
        .is_some_and(|p| i64::try_from(p.start_time()).is_ok_and(|s| s * 1000 <= claimed_ms + 1000))
}

/// Take a session's writer row: free, ours, or held by a dead process.
/// Never taken from a live holder, even one whose heartbeat went quiet.
fn claim(
    conn: &mut Connection,
    session: SessionId,
    holder: &orrery_session::Holder,
) -> Result<(), SessionError> {
    let tx = conn.transaction().map_err(map_err)?;
    let held: Option<(i64, String, i64, i64)> = tx
        .query_row(
            "SELECT pid, kind, heartbeat_at, started_at FROM writers WHERE session = ?1",
            [session.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        // Only "no row" means free: any other error could hide a live holder.
        .optional()
        .map_err(map_err)?;
    if let Some((pid, kind, _beat, claimed)) = held {
        let pid = u32::try_from(pid).unwrap_or(0);
        // A live holder keeps it whatever its heartbeat says: a laptop that
        // slept stops beating, and two writers on one session corrupt it.
        if pid != holder.pid && alive(pid, claimed) {
            return Err(SessionError::WriterHeld { session, pid, kind });
        }
    }
    let now = now_ms();
    tx.execute(
        "INSERT INTO writers (session, pid, kind, endpoint, started_at, heartbeat_at)          VALUES (?1, ?2, ?3, ?4, ?5, ?5)          ON CONFLICT(session) DO UPDATE SET pid = excluded.pid, kind = excluded.kind,          endpoint = excluded.endpoint, started_at = excluded.started_at, heartbeat_at = excluded.heartbeat_at",
        params![
            session.to_string(),
            i64::from(holder.pid),
            holder.kind,
            holder.endpoint,
            now
        ],
    )
    .map_err(map_err)?;
    tx.commit().map_err(map_err)
}

#[cfg(test)]
mod tests {
    use super::alive;

    #[test]
    fn a_pid_started_after_the_claim_is_not_the_holder() {
        let me = std::process::id();
        // This process runs, and started before now: it can be the holder.
        assert!(alive(me, super::now_ms()));
        // A claim from before this process started was some other process's
        // with the same pid (a container's restarted pid namespace).
        assert!(!alive(me, 0));
    }

    #[test]
    fn a_holder_row_that_cannot_be_read_fails_the_claim() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE writers (session TEXT PRIMARY KEY, pid, kind, endpoint, started_at, heartbeat_at);",
        )
        .unwrap();
        let session = orrery_proto::SessionId::new();
        // A pid that is not a number: the row is there, but reading it fails.
        conn.execute(
            "INSERT INTO writers VALUES (?1, 'not a pid', 'run', NULL, 0, 0)",
            [session.to_string()],
        )
        .unwrap();
        let holder = orrery_session::Holder {
            pid: std::process::id(),
            kind: "run".to_owned(),
            endpoint: None,
        };
        assert!(super::claim(&mut conn, session, &holder).is_err());
    }
}
