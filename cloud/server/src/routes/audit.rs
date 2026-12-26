//! The audit log (platform decision 0030 §5): who signed in, which runs
//! started and stopped and where, which secrets a machine was given, what was
//! done to an unpaid machine. Names and ids only, never a value or content.
//!
//! Rows are written inside the write they describe, so one is never missing
//! or ahead of it; the table refuses updates (migration `0023_audit_log`).

use axum::Json;
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::User;
use crate::error::{ApiError, ApiResult};
use crate::sql::Connection;
use crate::{AppState, new_id};

/// Rows of one page of the export.
const EXPORT_PAGE: i64 = 1000;

#[derive(Default)]
pub struct Entry<'a> {
    pub action: &'a str,
    /// The token that did it; none: Orrery Cloud, or a node's report.
    pub by: Option<&'a str>,
    pub machine: Option<&'a str>,
    pub session: Option<&'a str>,
    pub detail: Value,
}

/// Append one row. Run it inside the write it describes.
///
/// # Errors
///
/// A database error.
pub fn record(c: &Connection, account: &str, now: i64, e: Entry<'_>) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO audit_log (id, account_id, at, action, by_token, machine_id, session_id, detail)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![new_id(), account, now, e.action, e.by, e.machine, e.session, e.detail.to_string()],
    )?;
    Ok(())
}

/// A repository without the `user:token@` its URL may carry.
fn bare_repo(repo: &str) -> String {
    match repo.split_once("://") {
        Some((scheme, rest)) => {
            let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
            format!("{scheme}://{host}{path}")
        }
        None => repo.to_string(),
    }
}

/// `run.start` or `run.stop` for a session event ([`crate::events::session`],
/// which every start and stop goes through). An event repeats (a session ends,
/// then its row goes): only a change is written.
///
/// # Errors
///
/// A database error.
pub fn run(
    c: &Connection,
    account: &str,
    session: &str,
    machine: &str,
    change: &str,
    now: i64,
) -> rusqlite::Result<()> {
    if !matches!(change, "started" | "state" | "ended") {
        return Ok(());
    }
    type Session = (String, [Option<String>; 4]);
    let row: Option<Session> = c
        .query_row(
            "SELECT state, repo, agent, branch, model FROM machine_sessions WHERE machine_id = ?1 AND session_id = ?2",
            params![machine, session],
            |r| Ok((r.get(0)?, [r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?])),
        )
        .optional()?;
    // A node that comes back may report a session that ended while it was away.
    let over = change == "ended"
        || row
            .as_ref()
            .is_none_or(|(st, _)| matches!(st.as_str(), "done" | "failed"));
    let action = if over { "run.stop" } else { "run.start" };
    let last: Option<String> = c
        .query_row(
            "SELECT action FROM audit_log WHERE session_id = ?1 AND machine_id = ?2 AND account_id = ?3
               AND action IN ('run.start', 'run.stop') ORDER BY id DESC LIMIT 1",
            params![session, machine, account],
            |r| r.get(0),
        )
        .optional()?;
    if last.as_deref() == Some(action) || (last.is_none() && over) {
        return Ok(());
    }
    let detail = match (&row, over) {
        (row, true) => json!({ "state": row.as_ref().map(|(st, _)| st) }),
        (Some((_, [repo, agent, branch, model])), false) => {
            let secrets: Option<String> = c
                .query_row(
                    "SELECT secret_keys FROM config_deliveries WHERE machine_id = ?1 ORDER BY delivered_at DESC LIMIT 1",
                    [machine],
                    |r| r.get(0),
                )
                .optional()?;
            json!({
                "repo": repo.as_deref().map(bare_repo), "agent": agent, "branch": branch, "model": model,
                "secrets": secrets.and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or(json!([])),
            })
        }
        (None, false) => Value::Null,
    };
    record(
        c,
        account,
        now,
        Entry {
            action,
            machine: Some(machine),
            session: Some(session),
            detail,
            ..Entry::default()
        },
    )
}

/// Delete the rows older than `days` (0 keeps them). Returns how many.
///
/// # Errors
///
/// A database error.
pub fn sweep(c: &Connection, now: i64, days: u32) -> rusqlite::Result<usize> {
    if days == 0 {
        return Ok(0);
    }
    c.execute(
        "DELETE FROM audit_log WHERE at < ?1",
        [now - i64::from(days) * 86400],
    )
}

/// The newest `limit` rows before the row `before`. Ids are time-ordered.
async fn page(
    state: &AppState,
    account: String,
    before: Option<String>,
    limit: i64,
) -> ApiResult<Vec<Value>> {
    state
        .db
        .call(move |c| {
            Ok(c.prepare(
                "SELECT a.id, a.at, a.action, a.by_token, t.label, a.machine_id, a.session_id, a.detail
                 FROM audit_log a LEFT JOIN tokens t ON t.id = a.by_token
                 WHERE a.account_id = ?1 AND (CAST(?2 AS TEXT) IS NULL OR a.id < ?2) ORDER BY a.id DESC LIMIT ?3",
            )?
            .query_map(params![account, before, limit], |r| {
                let detail: String = r.get(7)?;
                Ok(json!({
                    "id": r.get::<_, String>(0)?,
                    "at": r.get::<_, i64>(1)?,
                    "action": r.get::<_, String>(2)?,
                    "by": r.get::<_, Option<String>>(3)?,
                    "by_label": r.get::<_, Option<String>>(4)?,
                    "machine_id": r.get::<_, Option<String>>(5)?,
                    "session_id": r.get::<_, Option<String>>(6)?,
                    "detail": serde_json::from_str::<Value>(&detail).unwrap_or(Value::Null),
                }))
            })?
            .collect::<rusqlite::Result<_>>()?)
        })
        .await
}

fn last_id(rows: &[Value]) -> Option<String> {
    rows.last()
        .and_then(|r| r["id"].as_str())
        .map(str::to_string)
}

#[derive(Deserialize)]
pub struct AuditQuery {
    limit: Option<i64>,
    /// The `next` of the page before.
    before: Option<String>,
    /// `jsonl`: everything, one row per line.
    format: Option<String>,
}

/// `GET /audit?limit=&before=` → `{entries, next}`, newest first;
/// `?format=jsonl`: the whole log as JSON Lines.
pub async fn list(
    State(state): State<AppState>,
    User(p): User,
    Query(q): Query<AuditQuery>,
) -> ApiResult<Response> {
    match q.format.as_deref() {
        None | Some("json") => {}
        Some("jsonl") => return Ok(export(state, p.account_id, q.before)),
        Some(f) => {
            return Err(ApiError::bad_request(
                "bad_format",
                format!("format `{f}` is unknown: use json (the default) or jsonl"),
            ));
        }
    }
    let limit = q.limit.unwrap_or(100).clamp(1, EXPORT_PAGE);
    let entries = page(&state, p.account_id, q.before, limit).await?;
    let next = (entries.len() as i64 == limit)
        .then(|| last_id(&entries))
        .flatten();
    Ok(Json(json!({ "entries": entries, "next": next })).into_response())
}

/// Read page by page as the client takes it: a long log is never held in memory.
fn export(state: AppState, account: String, before: Option<String>) -> Response {
    let body = futures_util::stream::try_unfold(
        (state, account, before, false),
        |(state, account, before, done)| async move {
            if done {
                return Ok::<_, std::io::Error>(None);
            }
            // An error cuts the download, so a partial file never looks complete.
            let rows = page(&state, account.clone(), before, EXPORT_PAGE)
                .await
                .map_err(|e| std::io::Error::other(e.message))?;
            let done = (rows.len() as i64) < EXPORT_PAGE;
            let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
            let next = last_id(&rows);
            Ok(Some((text, (state, account, next, done))))
        },
    );
    (
        [
            (header::CONTENT_TYPE, "application/x-ndjson"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"orrery-audit.jsonl\"",
            ),
        ],
        Body::from_stream(body),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_repo_loses_the_credentials_in_its_url() {
        for (given, kept) in [
            ("https://u:tok@git.test/a/b", "https://git.test/a/b"),
            ("https://git.test/a@b", "https://git.test/a@b"),
            ("git@git.test:a/b", "git@git.test:a/b"),
            ("/srv/repo", "/srv/repo"),
        ] {
            assert_eq!(super::bare_repo(given), kept);
        }
    }
}
