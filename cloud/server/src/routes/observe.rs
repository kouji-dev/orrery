//! A session's metrics and the tail of its log (platform plan 07: "Per-session
//! logs and metrics, visible in the web app").
//!
//! **Metrics** ride the heartbeat: each session report may carry `metrics`
//! (`turns`, `started_at`, `last_activity_at`, the container's `cpu_pct`,
//! `mem_bytes`, `mem_limit_bytes`, `last_error`) beside the `tokens` and
//! `cost_usd` it already had. Stored as the last report said them.
//!
//! **Logs** go the way of every other node command (decision 0008: the
//! control plane never reaches into a machine): `GET …/logs` queues a `logs`
//! command `{since}` for the session, at most every [`LOG_REFRESH`] seconds,
//! and wakes the node; the node answers in the command's ack with the lines
//! after `since` from its ring (node events and the stderr of the `orrery
//! serve` inside a container). The control plane keeps the last [`LOG_TAIL`]
//! lines per session, and drops them with the session's row.

use crate::sql::Connection;
use axum::Json;
use axum::extract::{Path, Query, State};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::User;
use crate::error::{ApiError, ApiResult};
use crate::new_id;

/// Lines kept per session.
pub const LOG_TAIL: i64 = 500;
/// A `GET …/logs` asks the node again at most this often, in seconds.
pub const LOG_REFRESH: i64 = 2;
/// After the node refused a `logs` command, how long before asking again.
const LOG_BACKOFF: i64 = 60;
const MAX_LINE: usize = 2000;
const LEVELS: &[&str] = &["error", "warn", "info", "debug"];

/// What a node says about a session, beside `tokens` and `cost_usd`.
/// Unknown keys are dropped; strings are cut to size.
#[derive(Deserialize, Serialize, Default, Clone)]
pub struct SessionMetrics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turns: Option<u64>,
    /// Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    /// Unix seconds of the session's last frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_activity_at: Option<i64>,
    /// The container's CPU now, percent of one core (container sessions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mem_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mem_limit_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

impl SessionMetrics {
    /// As stored: JSON, the error cut to 500 characters, a bad CPU figure dropped.
    pub fn stored(mut self) -> String {
        if let Some(e) = &self.last_error {
            self.last_error = Some(e.chars().take(500).collect());
        }
        if self.cpu_pct.is_some_and(|c| !c.is_finite() || c < 0.0) {
            self.cpu_pct = None;
        }
        serde_json::to_string(&self).unwrap_or_else(|_| "{}".into())
    }
}

/// The metrics a session row and `GET …/metrics` show: what the node said,
/// plus `duration_s` (since it started) and `idle_s` (since its last frame,
/// when it is not running) as of `now`.
pub fn metrics_view(
    stored: Option<&str>,
    state: &str,
    tokens_in: Option<i64>,
    tokens_out: Option<i64>,
    cost_usd: Option<f64>,
    updated_at: i64,
    now: i64,
) -> Value {
    let m: Value = stored
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(json!({}));
    let started = m["started_at"].as_i64();
    let last = m["last_activity_at"].as_i64();
    let quiet = state != "running";
    json!({
        "state": state,
        "turns": m["turns"],
        "tokens": { "input": tokens_in, "output": tokens_out },
        "cost_usd": cost_usd,
        "started_at": started,
        "duration_s": started.map(|s| (now - s).max(0)),
        "last_activity_at": last,
        "idle_s": last.filter(|_| quiet).map(|l| (now - l).max(0)),
        "cpu_pct": m["cpu_pct"],
        "mem_bytes": m["mem_bytes"],
        "mem_limit_bytes": m["mem_limit_bytes"],
        "last_error": m["last_error"],
        "reported_at": updated_at,
    })
}

struct Row {
    state: String,
    metrics: Option<String>,
    tokens_in: Option<i64>,
    tokens_out: Option<i64>,
    cost_usd: Option<f64>,
    updated_at: i64,
    logs_requested_at: Option<i64>,
}

/// The session, if it is the account's.
fn session_row(
    conn: &Connection,
    account_id: &str,
    machine: &str,
    session: &str,
) -> ApiResult<Row> {
    conn.query_row(
        "SELECT s.state, s.metrics, s.tokens_in, s.tokens_out, s.cost_usd, s.updated_at, s.logs_requested_at
         FROM machine_sessions s JOIN machines m ON m.id = s.machine_id
         WHERE m.account_id = ?1 AND s.machine_id = ?2 AND s.session_id = ?3",
        params![account_id, machine, session],
        |r| {
            Ok(Row {
                state: r.get(0)?,
                metrics: r.get(1)?,
                tokens_in: r.get(2)?,
                tokens_out: r.get(3)?,
                cost_usd: r.get(4)?,
                updated_at: r.get(5)?,
                logs_requested_at: r.get(6)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| ApiError::not_found("session"))
}

/// `GET /sessions/:machine/:session/metrics`.
pub async fn metrics(
    State(state): State<AppState>,
    User(p): User,
    Path((machine, session)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            let r = session_row(c, &p.account_id, &machine, &session)?;
            let mut v = metrics_view(
                r.metrics.as_deref(),
                &r.state,
                r.tokens_in,
                r.tokens_out,
                r.cost_usd,
                r.updated_at,
                now,
            );
            v["machine_id"] = json!(machine);
            v["id"] = json!(session);
            Ok(Json(v))
        })
        .await
}

#[derive(Deserialize)]
pub struct LogsQuery {
    /// Only lines after this `seq`.
    since: Option<i64>,
}

/// `GET /sessions/:machine/:session/logs?since=<seq>`: the stored tail (or
/// what came after `since`), and a fresh fetch from the node queued.
pub async fn logs(
    State(state): State<AppState>,
    User(p): User,
    Path((machine, session)): Path<(String, String)>,
    Query(q): Query<LogsQuery>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    let (mid, sid) = (machine.clone(), session.clone());
    let (body, wake) = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let row = session_row(&tx, &p.account_id, &mid, &sid)?;
            let lines: Vec<Value> = {
                let mut st = tx.prepare(
                    "SELECT seq, at, level, source, text FROM session_logs
                     WHERE machine_id = ?1 AND session_id = ?2 AND seq > ?3 ORDER BY seq",
                )?;
                st.query_map(params![mid, sid, q.since.unwrap_or(-1)], |r| {
                    Ok(json!({
                        "seq": r.get::<_, i64>(0)?,
                        "at": r.get::<_, i64>(1)?,
                        "level": r.get::<_, String>(2)?,
                        "source": r.get::<_, String>(3)?,
                        "text": r.get::<_, String>(4)?,
                    }))
                })?
                .collect::<Result<_, _>>()?
            };
            let newest: Option<i64> = tx.query_row(
                "SELECT MAX(seq) FROM session_logs WHERE machine_id = ?1 AND session_id = ?2",
                params![mid, sid],
                |r| r.get(0),
            )?;
            let presence = {
                let m: (Option<i64>, Option<bool>, Option<i64>) = tx.query_row(
                    "SELECT last_seen_at, relay_online, relay_at FROM machines WHERE id = ?1",
                    [&mid],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )?;
                super::machines::presence(now, m.0, m.1, m.2, false)
            };
            let pending: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM node_commands WHERE machine_id = ?1 AND session_id = ?2
                   AND kind = 'logs' AND state = 'pending')",
                params![mid, sid],
                |r| r.get(0),
            )?;
            let refused: Option<String> = tx
                .query_row(
                    "SELECT failure FROM node_commands WHERE machine_id = ?1 AND session_id = ?2
                       AND kind = 'logs' AND state = 'failed' AND acked_at >= ?3
                     ORDER BY acked_at DESC LIMIT 1",
                    params![mid, sid, now - LOG_BACKOFF],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            let due = row
                .logs_requested_at
                .is_none_or(|t| now - t >= LOG_REFRESH);
            let ask = presence != "offline" && !pending && refused.is_none() && due;
            if ask {
                tx.execute(
                    "INSERT INTO node_commands (id, account_id, machine_id, kind, session_id, args, state, created_at)
                     VALUES (?1, ?2, ?3, 'logs', ?4, ?5, 'pending', ?6)",
                    params![new_id(), p.account_id, mid, sid, json!({ "since": newest }).to_string(), now],
                )?;
                tx.execute(
                    "UPDATE machine_sessions SET logs_requested_at = ?1 WHERE machine_id = ?2 AND session_id = ?3",
                    params![now, mid, sid],
                )?;
            }
            tx.commit()?;
            let note = if presence == "offline" {
                Some("the machine is offline: these are the last lines it sent".to_string())
            } else {
                refused.map(|r| format!("the node did not send its log: {r}"))
            };
            Ok((
                json!({
                    "machine_id": mid,
                    "id": sid,
                    "lines": lines,
                    "next": newest,
                    "refreshing": ask || pending,
                    "note": note,
                }),
                ask,
            ))
        })
        .await?;
    if wake {
        let _ = state.svc.relay.hint(&machine, "commands").await;
    }
    Ok(Json(body))
}

/// One line a node sends.
#[derive(Deserialize)]
pub struct LogLine {
    seq: i64,
    /// Unix seconds.
    at: i64,
    level: String,
    source: String,
    text: String,
}

/// What a `logs` command's ack carries.
#[derive(Deserialize, Default)]
pub struct LogBatch {
    #[serde(default)]
    lines: Vec<LogLine>,
}

/// Keep what the node sent for a session, then only the last [`LOG_TAIL`].
pub fn store_logs(
    conn: &Connection,
    machine_id: &str,
    session_id: &str,
    batch: &LogBatch,
) -> ApiResult<usize> {
    if batch.lines.len() as i64 > LOG_TAIL {
        return Err(ApiError::bad_request(
            "too_many_lines",
            format!("send at most {LOG_TAIL} log lines at once"),
        ));
    }
    let mut n = 0;
    for l in &batch.lines {
        let level = if LEVELS.contains(&l.level.as_str()) {
            l.level.as_str()
        } else {
            "info"
        };
        let mut source: String = l
            .source
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .take(16)
            .collect();
        if source.is_empty() {
            source = "node".into();
        }
        let mut text: String = l
            .text
            .chars()
            .filter(|c| *c == '\t' || !c.is_control())
            .take(MAX_LINE)
            .collect();
        if l.text.chars().count() > MAX_LINE {
            text.push('…');
        }
        n += conn.execute(
            "INSERT INTO session_logs (machine_id, session_id, seq, at, level, source, text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (machine_id, session_id, seq) DO UPDATE SET
               at = excluded.at, level = excluded.level, source = excluded.source, text = excluded.text",
            params![machine_id, session_id, l.seq, l.at, level, source, text],
        )?;
    }
    conn.execute(
        "DELETE FROM session_logs WHERE machine_id = ?1 AND session_id = ?2 AND seq NOT IN
           (SELECT seq FROM session_logs WHERE machine_id = ?1 AND session_id = ?2 ORDER BY seq DESC LIMIT ?3)",
        params![machine_id, session_id, LOG_TAIL],
    )?;
    Ok(n)
}
