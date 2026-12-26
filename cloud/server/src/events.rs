//! Cloud pushes state (platform decision 0024, plan 14 "Wire"): `GET
//! /api/v1/events`, one Server-Sent Events stream per signed-in client,
//! scoped to its account.
//!
//! Every write path for a machine, a host, a session, a lease or a config
//! key calls [`emit`] inside its own transaction: the account's next
//! `event_seq` is the event's id, the event is kept in `account_events`
//! (the newest [`KEEP`], for `Last-Event-ID`), and the streams are woken.
//! The wake goes through the store, so every replica's streams see every
//! write: `NOTIFY orrery_events` on Postgres (delivered on commit, dropped on
//! rollback, forwarded by one `LISTEN` connection per replica), an in-process
//! bus on SQLite. A woken stream reads what is new from the table, so a
//! wake is only a hint, and a stream also looks at every ping.
//!
//! An event carries ids and a version (its own id), never content or values:
//! a client re-reads what it names through the routes it uses already.

use std::sync::OnceLock;
use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use tokio::sync::broadcast;

use crate::AppState;
use crate::auth::User;
use crate::error::ApiResult;
use crate::sql::Connection;

/// The Postgres channel the writes notify (payload: the account id).
pub const CHANNEL: &str = "orrery_events";
/// Events kept per account for `Last-Event-ID`; an older id gets `reset`.
pub const KEEP: i64 = 1000;
/// The heartbeat comment (`: ping`) is sent this often.
pub const PING: Duration = Duration::from_secs(20);
/// The most events one read of the table sends.
const BATCH: i64 = 200;

/// Account ids whose events changed, for the streams of this process. One
/// for the process: a wake for another account (another test's server) only
/// makes a stream look and find nothing.
fn bus() -> &'static broadcast::Sender<String> {
    static BUS: OnceLock<broadcast::Sender<String>> = OnceLock::new();
    BUS.get_or_init(|| broadcast::channel(4096).0)
}

/// Record one event for `account` and wake its streams. `data` is an object
/// of ids; `version` (the event's id) is added. Run it inside the write's
/// transaction. An account that is gone records nothing.
///
/// # Errors
///
/// A database error.
pub fn emit(
    c: &Connection,
    account: &str,
    kind: &str,
    mut data: Value,
    now: i64,
) -> rusqlite::Result<i64> {
    c.execute(
        "UPDATE accounts SET event_seq = event_seq + 1 WHERE id = ?1",
        [account],
    )?;
    let Some(seq) = c
        .query_row(
            "SELECT event_seq FROM accounts WHERE id = ?1",
            [account],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    else {
        return Ok(0);
    };
    data["version"] = json!(seq);
    c.execute(
        "INSERT INTO account_events (account_id, seq, kind, data, at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![account, seq, kind, data.to_string(), now],
    )?;
    c.execute(
        "DELETE FROM account_events WHERE account_id = ?1 AND seq <= ?2",
        params![account, seq - KEEP],
    )?;
    if c.is_postgres() {
        c.execute("SELECT pg_notify(?1, ?2)", params![CHANNEL, account])?;
    } else {
        // SQLite: one connection behind a mutex, so a stream woken now reads
        // after this call (and its commit) is done.
        let _ = bus().send(account.to_owned());
    }
    Ok(seq)
}

/// `machine { machine_id, host_id }`.
pub fn machine(c: &Connection, account: &str, machine_id: &str, now: i64) -> rusqlite::Result<()> {
    let host: Option<String> = c
        .query_row(
            "SELECT host_id FROM machines WHERE id = ?1",
            [machine_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    emit(
        c,
        account,
        "machine",
        json!({ "machine_id": machine_id, "host_id": host }),
        now,
    )?;
    Ok(())
}

/// `host { host_id }`.
pub fn host(c: &Connection, account: &str, host_id: &str, now: i64) -> rusqlite::Result<()> {
    emit(c, account, "host", json!({ "host_id": host_id }), now)?;
    Ok(())
}

/// `session { session_id, machine_id, change }`.
pub fn session(
    c: &Connection,
    account: &str,
    session_id: &str,
    machine_id: Option<&str>,
    change: &str,
    now: i64,
) -> rusqlite::Result<()> {
    emit(
        c,
        account,
        "session",
        json!({ "session_id": session_id, "machine_id": machine_id, "change": change }),
        now,
    )?;
    if let Some(m) = machine_id {
        crate::routes::audit::run(c, account, session_id, m, change, now)?;
    }
    Ok(())
}

/// `lease { session_id, machine_id, epoch, handoff_id? }`.
pub fn lease(
    c: &Connection,
    account: &str,
    session_id: &str,
    machine_id: &str,
    epoch: i64,
    handoff_id: Option<&str>,
    now: i64,
) -> rusqlite::Result<()> {
    let mut data = json!({ "session_id": session_id, "machine_id": machine_id, "epoch": epoch });
    if let Some(h) = handoff_id {
        data["handoff_id"] = json!(h);
    }
    emit(c, account, "lease", data, now)?;
    Ok(())
}

/// `config { keys, machine_id? }`: names only.
pub fn config(
    c: &Connection,
    account: &str,
    keys: &[&str],
    machine_id: Option<&str>,
    now: i64,
) -> rusqlite::Result<()> {
    if keys.is_empty() {
        return Ok(());
    }
    let mut data = json!({ "keys": keys });
    if let Some(m) = machine_id {
        data["machine_id"] = json!(m);
    }
    emit(c, account, "config", data, now)?;
    Ok(())
}

/// Postgres: forward `NOTIFY orrery_events` into this process's bus, until
/// the connection ends ([`crate::db::Db::listen`] dials it again).
///
/// # Errors
///
/// The connection failed or ended with an error.
pub async fn listen_pg(cfg: &tokio_postgres::Config) -> Result<(), String> {
    let (client, mut conn) = cfg
        .connect(tokio_postgres::NoTls)
        .await
        .map_err(|e| format!("connect to postgres: {e}"))?;
    let driver = tokio::spawn(async move {
        loop {
            match std::future::poll_fn(|cx| conn.poll_message(cx)).await {
                Some(Ok(tokio_postgres::AsyncMessage::Notification(n))) => {
                    let _ = bus().send(n.payload().to_owned());
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e.to_string()),
                None => return Ok(()),
            }
        }
    });
    client
        .batch_execute(&format!("LISTEN {CHANNEL}"))
        .await
        .map_err(|e| format!("LISTEN: {e}"))?;
    let r = driver.await.map_err(|e| e.to_string())?;
    drop(client);
    r
}

/// One SSE frame per event.
fn frames(rows: &[(i64, String, String)]) -> String {
    rows.iter()
        .map(|(seq, kind, data)| format!("id: {seq}\nevent: {kind}\ndata: {data}\n\n"))
        .collect()
}

struct Stream {
    state: AppState,
    account: String,
    /// The last id sent.
    from: i64,
    first: Option<String>,
    rx: broadcast::Receiver<String>,
    ping: tokio::time::Interval,
}

impl Stream {
    async fn read(&self) -> Option<Vec<(i64, String, String)>> {
        let (acct, from) = (self.account.clone(), self.from);
        self.state
            .db
            .call(move |c| {
                let mut st = c.prepare(
                    "SELECT seq, kind, data FROM account_events WHERE account_id = ?1 AND seq > ?2
                     ORDER BY seq LIMIT ?3",
                )?;
                Ok(st
                    .query_map(params![acct, from, BATCH], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?)
            })
            .await
            .ok()
    }

    /// The next chunk of the body; `None` ends the stream.
    async fn next(&mut self) -> Option<String> {
        if let Some(f) = self.first.take() {
            return Some(f);
        }
        let mut pinged = false;
        loop {
            let rows = self.read().await?;
            if let Some(last) = rows.last() {
                self.from = last.0;
                return Some(frames(&rows));
            }
            if pinged {
                return Some(": ping\n\n".into());
            }
            loop {
                tokio::select! {
                    r = self.rx.recv() => match r {
                        Ok(a) if a == self.account => break,
                        Ok(_) => {}
                        Err(broadcast::error::RecvError::Lagged(_)) => break,
                        Err(broadcast::error::RecvError::Closed) => return None,
                    },
                    _ = self.ping.tick() => { pinged = true; break }
                    () = self.state.drain.requested() => return None,
                }
            }
        }
    }
}

/// `GET /events`: the account's events as `text/event-stream`. A person's
/// web session (its cookie) or a client token (`Authorization: Bearer`,
/// never in the query). `Last-Event-ID` replays what came after it; an id
/// this server no longer keeps (too old, or from before a database reset)
/// gets `reset`, and the client refreshes everything.
pub async fn stream(
    State(state): State<AppState>,
    User(p): User,
    headers: HeaderMap,
) -> ApiResult<Response> {
    state.db.listen();
    // Subscribed before the current id is read: nothing falls between.
    let rx = bus().subscribe();
    let acct = p.account_id.clone();
    let (cur, oldest): (i64, Option<i64>) = state
        .db
        .call(move |c| {
            let cur: i64 = c
                .query_row(
                    "SELECT event_seq FROM accounts WHERE id = ?1",
                    [&acct],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(0);
            let oldest: Option<i64> = c.query_row(
                "SELECT MIN(seq) FROM account_events WHERE account_id = ?1",
                [&acct],
                |r| r.get(0),
            )?;
            Ok((cur, oldest))
        })
        .await?;
    let last = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().parse::<i64>());
    let oldest = oldest.unwrap_or(cur + 1);
    let (from, first) = match last {
        None => (cur, None),
        Some(Ok(n)) if n <= cur && n >= oldest - 1 => (n, None),
        Some(_) => (
            cur,
            Some(format!(
                "id: {cur}\nevent: reset\ndata: {{\"version\":{cur}}}\n\n"
            )),
        ),
    };
    let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + PING, PING);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let s = Stream {
        state,
        account: p.account_id,
        from,
        // A first chunk at once, so the client knows the stream is up.
        first: Some(first.unwrap_or_else(|| ": connected\n\n".into())),
        rx,
        ping,
    };
    let body = futures_util::stream::unfold(s, |mut s| async move {
        let chunk = s.next().await?;
        Some((Ok::<_, std::convert::Infallible>(chunk), s))
    });
    Ok((
        [
            (header::CONTENT_TYPE, "text/event-stream"),
            (header::CACHE_CONTROL, "no-store"),
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        Body::from_stream(body),
    )
        .into_response())
}
