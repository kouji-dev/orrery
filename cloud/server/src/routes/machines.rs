//! The machine registry and presence.
//!
//! Presence is `online`, `offline` or `needs` (online and a session waits for
//! the person). A machine is online when its node heartbeated in the last
//! [`HEARTBEAT_STALE`] seconds, unless the relay reported it offline since.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::{NodeAuth, Scope, User, issue_token};
use crate::crypto::b64_decode;
use crate::error::{ApiError, ApiResult};

pub const HEARTBEAT_STALE: i64 = 90;
const SESSION_STATES: &[&str] = &["running", "waiting", "done", "failed", "idle"];

pub fn presence(
    now: i64,
    last_seen: Option<i64>,
    relay_online: Option<bool>,
    relay_at: Option<i64>,
    needs: bool,
) -> &'static str {
    let fresh = last_seen.is_some_and(|t| now - t <= HEARTBEAT_STALE);
    let relay_says_off =
        relay_online == Some(false) && relay_at.unwrap_or(0) >= last_seen.unwrap_or(0);
    match (fresh && !relay_says_off, needs) {
        (false, _) => "offline",
        (true, true) => "needs",
        (true, false) => "online",
    }
}

const MACHINE_COLS: &str = "m.id, m.name, m.kind, m.os, m.size, m.node_version, m.repos, m.last_seen_at, m.relay_online,
    m.relay_at, m.created_at,
    (SELECT COUNT(*) FROM machine_sessions s WHERE s.machine_id = m.id AND s.state IN ('running','waiting')),
    (SELECT COUNT(*) FROM machine_sessions s WHERE s.machine_id = m.id AND s.needs_you = 1),
    i.id, i.state, i.provider_cents + i.fee_cents, i.currency, i.region";

fn machine_json(r: &rusqlite::Row<'_>, now: i64) -> rusqlite::Result<Value> {
    let repos: String = r.get(6)?;
    let last_seen: Option<i64> = r.get(7)?;
    let relay_online: Option<bool> = r.get(8)?;
    let relay_at: Option<i64> = r.get(9)?;
    let active: i64 = r.get(11)?;
    let needs: i64 = r.get(12)?;
    let instance_id: Option<String> = r.get(13)?;
    let instance = match instance_id {
        Some(id) => json!({
            "id": id,
            "state": r.get::<_, String>(14)?,
            "monthly_cents": r.get::<_, i64>(15)?,
            "currency": r.get::<_, String>(16)?,
            "region": r.get::<_, String>(17)?,
        }),
        None => Value::Null,
    };
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "name": r.get::<_, String>(1)?,
        "kind": r.get::<_, String>(2)?,
        "os": r.get::<_, Option<String>>(3)?,
        "size": r.get::<_, Option<String>>(4)?,
        "node_version": r.get::<_, Option<String>>(5)?,
        "repos": serde_json::from_str::<Value>(&repos).unwrap_or(json!([])),
        "presence": presence(now, last_seen, relay_online, relay_at, needs > 0),
        "last_seen_at": last_seen,
        "active_sessions": active,
        "created_at": r.get::<_, i64>(10)?,
        "instance": instance,
    }))
}

fn machine_query(
    conn: &Connection,
    now: i64,
    account_id: &str,
    machine_id: Option<&str>,
) -> rusqlite::Result<Vec<Value>> {
    let sql = format!(
        "SELECT {MACHINE_COLS} FROM machines m
         LEFT JOIN instances i ON i.machine_id = m.id AND i.state != 'destroyed'
         WHERE m.account_id = ?1 AND (?2 IS NULL OR m.id = ?2)
         ORDER BY m.kind, m.name"
    );
    let mut st = conn.prepare(&sql)?;
    st.query_map(params![account_id, machine_id], |r| machine_json(r, now))?
        .collect()
}

fn sessions_of(
    conn: &Connection,
    account_id: &str,
    machine_id: Option<&str>,
) -> rusqlite::Result<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT s.machine_id, s.session_id, s.title, s.repo, s.agent, s.state, s.needs_you, s.updated_at
         FROM machine_sessions s JOIN machines m ON m.id = s.machine_id
         WHERE m.account_id = ?1 AND (?2 IS NULL OR s.machine_id = ?2)
         ORDER BY s.updated_at DESC",
    )?;
    st.query_map(params![account_id, machine_id], |r| {
        Ok(json!({
            "machine_id": r.get::<_, String>(0)?,
            "id": r.get::<_, String>(1)?,
            "title": r.get::<_, Option<String>>(2)?,
            "repo": r.get::<_, Option<String>>(3)?,
            "agent": r.get::<_, Option<String>>(4)?,
            "state": r.get::<_, String>(5)?,
            "needs_you": r.get::<_, bool>(6)?,
            "updated_at": r.get::<_, i64>(7)?,
        }))
    })?
    .collect()
}

pub async fn list(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    let now = state.now();
    let machines = state
        .db
        .call(move |c| Ok(machine_query(c, now, &p.account_id, None)?))
        .await?;
    Ok(Json(json!({ "machines": machines })))
}

pub async fn get_one(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            let mut m = machine_query(c, now, &p.account_id, Some(&id))?
                .pop()
                .ok_or_else(|| ApiError::not_found("machine"))?;
            m["sessions"] = Value::Array(sessions_of(c, &p.account_id, Some(&id))?);
            Ok(Json(m))
        })
        .await
}

pub async fn sessions(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    let rows = state
        .db
        .call(move |c| Ok(sessions_of(c, &p.account_id, None)?))
        .await?;
    Ok(Json(json!({ "sessions": rows })))
}

/// Remove a machine and revoke its node tokens. An instance is removed by
/// destroying it, so billing stops with it.
pub async fn remove(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let kind: Option<String> = tx
                .query_row("SELECT kind FROM machines WHERE id = ?1 AND account_id = ?2", params![id, p.account_id], |r| {
                    r.get(0)
                })
                .optional()?;
            let Some(kind) = kind else { return Err(ApiError::not_found("machine")) };
            if kind == "instance" {
                let inst: Option<String> = tx
                    .query_row(
                        "SELECT id FROM instances WHERE machine_id = ?1 AND state != 'destroyed'",
                        [&id],
                        |r| r.get(0),
                    )
                    .optional()?;
                if let Some(inst) = inst {
                    return Err(ApiError::conflict(
                        "is_instance",
                        format!("this machine is a cloud instance: destroy it with DELETE /api/v1/instances/{inst}, which also stops billing"),
                    ));
                }
            }
            forget_machine(&tx, now, &id)?;
            tx.commit()?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
}

/// Delete a machine row, its sessions and machine-layer config; revoke its tokens.
pub fn forget_machine(conn: &Connection, now: i64, machine_id: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE tokens SET revoked_at = ?1 WHERE machine_id = ?2 AND revoked_at IS NULL",
        params![now, machine_id],
    )?;
    conn.execute("DELETE FROM config_keys WHERE layer = ?1", [machine_id])?;
    conn.execute("DELETE FROM machines WHERE id = ?1", [machine_id])?;
    Ok(())
}

#[derive(Deserialize)]
pub struct Register {
    kind: Option<String>,
    name: Option<String>,
    os: Option<String>,
    size: Option<String>,
    node_version: Option<String>,
    repos: Option<Vec<String>>,
}

/// The node describes itself. `kind` is fixed by how the machine joined
/// (pairing → `computer`, instance join → `instance`) and cannot be changed here.
pub async fn register(
    State(state): State<AppState>,
    node: NodeAuth,
    Json(b): Json<Register>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    let name = b.name.as_deref().map(super::pair::clean_name).transpose()?;
    let repos = b.repos.map(|r| serde_json::to_string(&r)).transpose()?;
    let acct = node.account_id.clone();
    let mid = node.machine_id.clone();
    state
        .db
        .call(move |c| {
            let kind: String = c.query_row("SELECT kind FROM machines WHERE id = ?1", [&node.machine_id], |r| r.get(0))?;
            if let Some(k) = b.kind.as_deref() {
                if k != kind {
                    return Err(ApiError::bad_request(
                        "kind_fixed",
                        format!("this machine joined as `{kind}`; the kind is set by how a machine joins"),
                    ));
                }
            }
            c.execute(
                "UPDATE machines SET name = COALESCE(?1, name), os = COALESCE(?2, os), size = COALESCE(?3, size),
                 node_version = COALESCE(?4, node_version), repos = COALESCE(?5, repos), last_seen_at = ?6
                 WHERE id = ?7",
                params![name, b.os, b.size, b.node_version, repos, now, node.machine_id],
            )?;
            Ok(())
        })
        .await?;
    let m = state
        .db
        .call(move |c| Ok(machine_query(c, now, &acct, Some(&mid))?.pop()))
        .await?;
    m.map(Json).ok_or_else(|| ApiError::not_found("machine"))
}

#[derive(Deserialize)]
pub struct SessionReport {
    id: String,
    title: Option<String>,
    repo: Option<String>,
    agent: Option<String>,
    state: String,
    #[serde(default)]
    needs_you: bool,
}

#[derive(Deserialize)]
pub struct Heartbeat {
    #[serde(default)]
    sessions: Vec<SessionReport>,
}

/// The node is alive; `sessions` replaces its session summary. The first
/// heartbeat of a joining instance makes it `ready`.
pub async fn heartbeat(
    State(state): State<AppState>,
    node: NodeAuth,
    Json(b): Json<Heartbeat>,
) -> ApiResult<Json<Value>> {
    for s in &b.sessions {
        if !SESSION_STATES.contains(&s.state.as_str()) {
            return Err(ApiError::bad_request(
                "bad_session_state",
                format!(
                    "session state `{}` is unknown: use one of {}",
                    s.state,
                    SESSION_STATES.join(", ")
                ),
            ));
        }
    }
    let now = state.now();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            tx.execute("UPDATE machines SET last_seen_at = ?1 WHERE id = ?2", params![now, node.machine_id])?;
            tx.execute("DELETE FROM machine_sessions WHERE machine_id = ?1", [&node.machine_id])?;
            for s in &b.sessions {
                tx.execute(
                    "INSERT OR REPLACE INTO machine_sessions (machine_id, session_id, title, repo, agent, state, needs_you, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![node.machine_id, s.id, s.title, s.repo, s.agent, s.state, s.needs_you, now],
                )?;
            }
            let joining: Option<String> = tx
                .query_row(
                    "SELECT id FROM instances WHERE machine_id = ?1 AND state = 'joining'",
                    [&node.machine_id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(inst) = joining {
                tx.execute("UPDATE instances SET state = 'ready' WHERE id = ?1", [&inst])?;
                super::instances::add_step(&tx, &inst, "ready", "the node is online", now)?;
            }
            let row = machine_query(&tx, now, &node.account_id, Some(&node.machine_id))?.pop();
            tx.commit()?;
            let presence = row.as_ref().map(|m| m["presence"].clone()).unwrap_or(Value::Null);
            Ok(Json(json!({ "presence": presence, "next_heartbeat_in": HEARTBEAT_STALE / 3 })))
        })
        .await
}

#[derive(Deserialize)]
pub struct NodeSignIn {
    machine_id: String,
    timestamp: i64,
    /// base64 ed25519 signature of `orrery-node-auth:<machine_id>:<timestamp>`.
    signature: String,
}

/// A node proves its identity with the key it paired with and gets a fresh
/// node token (after losing its token, or to rotate it).
pub async fn node_auth(
    State(state): State<AppState>,
    Json(b): Json<NodeSignIn>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    if (now - b.timestamp).abs() > 300 {
        return Err(ApiError::bad_request(
            "clock_skew",
            "timestamp is more than 5 minutes off; check the machine's clock",
        ));
    }
    let mid = b.machine_id.clone();
    let row: Option<(String, Option<String>)> = state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT account_id, public_key FROM machines WHERE id = ?1",
                [mid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
        })
        .await?;
    let deny = || ApiError::unauthorized("signature does not match this machine's key");
    let (account_id, Some(pk)) = row.ok_or_else(deny)? else {
        return Err(deny());
    };
    let pk: [u8; 32] = b64_decode(&pk)
        .and_then(|v| v.try_into().ok())
        .ok_or_else(deny)?;
    let sig: [u8; 64] = b64_decode(&b.signature)
        .and_then(|v| v.try_into().ok())
        .ok_or_else(deny)?;
    let vk = ed25519_dalek::VerifyingKey::from_bytes(&pk).map_err(|_| deny())?;
    let msg = format!("orrery-node-auth:{}:{}", b.machine_id, b.timestamp);
    vk.verify_strict(msg.as_bytes(), &ed25519_dalek::Signature::from_bytes(&sig))
        .map_err(|_| deny())?;
    let mid = b.machine_id.clone();
    let token = state
        .db
        .call(move |c| {
            Ok(issue_token(
                c,
                now,
                &account_id,
                Scope::Node,
                Some(&mid),
                Some("node-auth"),
                None,
            )?
            .1)
        })
        .await?;
    Ok(Json(
        json!({ "token_type": "bearer", "access_token": token, "scope": "node", "machine_id": b.machine_id }),
    ))
}
