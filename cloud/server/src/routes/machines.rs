//! The machine registry and presence.
//!
//! Presence is `online`, `offline` or `needs` (online and a session waits for
//! the person). A machine is online when its node heartbeated in the last
//! [`HEARTBEAT_STALE`] seconds, unless the relay reported it offline since.

use crate::sql::Connection;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::{NodeAuth, User};
use crate::crypto::b64_decode;
use crate::error::{ApiError, ApiResult};

pub const HEARTBEAT_STALE: i64 = 90;
/// `hibernated`: held by the node with nothing running (a container gone
/// idle, a host session after a node restart); the next message resumes it.
const SESSION_STATES: &[&str] = &["running", "waiting", "done", "failed", "idle", "hibernated"];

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
    i.id, i.state, i.provider_cents + i.fee_cents, i.currency, i.region,
    m.extensions, m.uptime_s, m.latency_ms, m.location, m.restart_requested_at, m.overrides,
    CASE WHEN EXISTS (SELECT 1 FROM machine_local_changes lc WHERE lc.machine_id = m.id
                        AND lc.key = 'providers.default' AND (lc.answer IS NULL OR lc.answer = 'upload'))
      THEN (SELECT CASE WHEN lc.kind = 'removed' THEN NULL ELSE lc.shown END FROM machine_local_changes lc
            WHERE lc.machine_id = m.id AND lc.key = 'providers.default')
      ELSE COALESCE(
        (SELECT json_extract(k.value, '$') FROM config_keys k WHERE k.account_id = m.account_id
           AND k.layer = m.id AND k.key = 'providers.default'),
        (SELECT json_extract(k.value, '$') FROM config_keys k WHERE k.account_id = m.account_id
           AND k.layer = 'user' AND k.key = 'providers.default'))
    END,
    m.host_id, m.cap_cpu, m.cap_memory_mb";

fn machine_json(r: &crate::sql::Row<'_>, now: i64) -> rusqlite::Result<Value> {
    let repos: String = r.get(6)?;
    let last_seen: Option<i64> = r.get(7)?;
    let relay_online: Option<bool> = r.get(8)?;
    let relay_at: Option<i64> = r.get(9)?;
    let active: i64 = r.get(11)?;
    let needs: i64 = r.get(12)?;
    let instance_id: Option<String> = r.get(13)?;
    let region: Option<String> = r.get(17)?;
    let extensions: String = r.get(18)?;
    let uptime_s: Option<i64> = r.get(19)?;
    let presence = presence(now, last_seen, relay_online, relay_at, needs > 0);
    // Uptime as of now: what the node reported plus the time since it did.
    let uptime = match (presence, uptime_s, last_seen) {
        ("offline", _, _) => None,
        (_, Some(u), Some(t)) => Some(u + (now - t).max(0)),
        _ => None,
    };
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
        "presence": presence,
        "last_seen_at": last_seen,
        "active_sessions": active,
        "created_at": r.get::<_, i64>(10)?,
        "instance": instance,
        "extensions": serde_json::from_str::<Value>(&extensions).unwrap_or(json!([])),
        "uptime_s": uptime,
        "latency_ms": r.get::<_, Option<i64>>(20)?,
        "location": r.get::<_, Option<String>>(21)?.or(region),
        "restart_requested_at": r.get::<_, Option<i64>>(22)?,
        // Delivered keys its own `config.toml` keeps over the cloud's.
        "overrides": serde_json::from_str::<Value>(&r.get::<_, String>(23)?).unwrap_or(json!([])),
        // The provider sessions on it use (`providers.default`): its own
        // value while a local change to it waits, else Cloud's; null: none.
        "provider": r.get::<_, Option<String>>(24)?.filter(|p| !p.is_empty()),
        // The host it runs on (`GET /hosts`, decision 0026).
        "host_id": r.get::<_, Option<String>>(25)?,
        // Its cap within the host's shared limits; null: none (0026 §5).
        "cap": match (r.get::<_, Option<f64>>(26)?, r.get::<_, Option<i64>>(27)?) {
            (None, None) => Value::Null,
            (cpu, mem) => json!({ "cpu": cpu, "memory_mb": mem }),
        },
    }))
}

pub(crate) fn machine_query(
    conn: &Connection,
    now: i64,
    account_id: &str,
    machine_id: Option<&str>,
) -> rusqlite::Result<Vec<Value>> {
    let sql = format!(
        "SELECT {MACHINE_COLS} FROM machines m
         LEFT JOIN hosts h ON h.id = m.host_id
         LEFT JOIN instances i ON i.id = h.instance_id AND i.state != 'destroyed'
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
    attach_base: &str,
    now: i64,
) -> rusqlite::Result<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT s.machine_id, s.session_id, s.title, s.repo, s.agent, s.state, s.needs_you, s.updated_at,
           s.branch, s.model, s.tokens_in, s.tokens_out, s.cost_usd, s.open_in, s.metrics, s.ctx_pct,
           s.unsynced
         FROM machine_sessions s JOIN machines m ON m.id = s.machine_id
         WHERE m.account_id = ?1 AND (?2 IS NULL OR s.machine_id = ?2)
         ORDER BY s.updated_at DESC",
    )?;
    st.query_map(params![account_id, machine_id], |r| {
        let machine: String = r.get(0)?;
        let id: String = r.get(1)?;
        let open_in: String = r.get(13)?;
        let state: String = r.get(5)?;
        let metrics = super::observe::metrics_view(
            r.get::<_, Option<String>>(14)?.as_deref(),
            &state,
            r.get(10)?,
            r.get(11)?,
            r.get(12)?,
            r.get(7)?,
            now,
        );
        Ok(json!({
            "attach_url": attach_url(&machine, &id),
            "attach_ws_url": format!("{attach_base}/{machine}/{id}"),
            "machine_id": machine,
            "id": id,
            "title": r.get::<_, Option<String>>(2)?,
            "repo": r.get::<_, Option<String>>(3)?,
            "agent": r.get::<_, Option<String>>(4)?,
            "state": state,
            "needs_you": r.get::<_, bool>(6)?,
            "updated_at": r.get::<_, i64>(7)?,
            "branch": r.get::<_, Option<String>>(8)?,
            "model": r.get::<_, Option<String>>(9)?,
            "tokens": { "input": r.get::<_, Option<i64>>(10)?, "output": r.get::<_, Option<i64>>(11)? },
            "cost_usd": r.get::<_, Option<f64>>(12)?,
            "ctx_pct": r.get::<_, Option<i64>>(15)?,
            "unsynced": r.get::<_, Option<i64>>(16)?,
            "open_in": serde_json::from_str::<Value>(&open_in).unwrap_or(json!([])),
            "metrics": metrics,
        }))
    })?
    .collect()
}

/// How long a session whose start the node refused stays listed (seconds),
/// with the node's reason as its `metrics.last_error`.
pub const FAILED_START_KEPT: i64 = 60 * 60;

/// Where a client attaches to a session: the relay, through this server's
/// origin. `attach_ws_url` beside it is absolute (`Config::attach_base_url`).
pub fn attach_url(machine_id: &str, session_id: &str) -> String {
    format!("/relay/attach/{machine_id}/{session_id}")
}

/// One extension in a node's inventory. The node sends `{id, version,
/// source}` (harness decision 0046 §8: `source` is `builtin` or the layer
/// that installed it); `enabled` and `kind` are optional extras.
#[derive(Deserialize, serde::Serialize)]
pub struct ExtensionReport {
    id: String,
    version: Option<String>,
    #[serde(default = "yes")]
    enabled: bool,
    kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<String>,
}

fn yes() -> bool {
    true
}

const MAX_EXTENSIONS: usize = 200;

pub(crate) fn short(field: &str, v: &Option<String>, max: usize) -> ApiResult<()> {
    match v {
        Some(s) if s.chars().count() > max || s.chars().any(char::is_control) => {
            Err(ApiError::bad_request(
                "bad_field",
                format!("`{field}` must be at most {max} printable characters"),
            ))
        }
        _ => Ok(()),
    }
}

/// The node's extension inventory, as stored: `[{id, version, enabled, kind}]`.
pub(crate) fn extensions_json(ext: &Option<Vec<ExtensionReport>>) -> ApiResult<Option<String>> {
    let Some(ext) = ext else { return Ok(None) };
    if ext.len() > MAX_EXTENSIONS {
        return Err(ApiError::bad_request(
            "too_many_extensions",
            format!("report at most {MAX_EXTENSIONS} extensions"),
        ));
    }
    for e in ext {
        short("extensions[].id", &Some(e.id.clone()), 128)?;
        short("extensions[].version", &e.version, 64)?;
        short("extensions[].kind", &e.kind, 32)?;
        short("extensions[].source", &e.source, 32)?;
    }
    Ok(Some(serde_json::to_string(ext)?))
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
    let base = state.cfg.attach_base_url.clone();
    state
        .db
        .call(move |c| {
            let mut m = machine_query(c, now, &p.account_id, Some(&id))?
                .pop()
                .ok_or_else(|| ApiError::not_found("machine"))?;
            m["sessions"] = Value::Array(sessions_of(c, &p.account_id, Some(&id), &base, now)?);
            Ok(Json(m))
        })
        .await
}

pub async fn sessions(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    let base = state.cfg.attach_base_url.clone();
    let now = state.now();
    let rows = state
        .db
        .call(move |c| Ok(sessions_of(c, &p.account_id, None, &base, now)?))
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
    let mid = id.clone();
    let default = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let kind: Option<String> = tx
                .query_row("SELECT kind FROM machines WHERE id = ?1 AND account_id = ?2", params![id, p.account_id], |r| {
                    r.get(0)
                })
                .optional()?;
            let Some(kind) = kind else { return Err(ApiError::not_found("machine")) };
            // A machine on an instance other than its `default`: its home goes too.
            let default = if kind == "instance" {
                super::identity::queue_remove_home(&tx, now, &p.account_id, &id)?
            } else {
                None
            };
            if kind == "instance" && default.is_none() {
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
            Ok(default)
        })
        .await?;
    // The instance's default machine removes the home now.
    if let Some(d) = default {
        let _ = state.svc.relay.hint(&d, "commands").await;
    }
    // Its node socket and the clients attached to it close now (security
    // review M1).
    crate::integrations::revoke_on_relay(
        state.svc.relay.as_ref(),
        &[crate::integrations::RevokeTarget::MachineId(mid)],
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

/// Delete a machine row, its sessions and machine-layer config; revoke its
/// tokens; drop its host when it was the last machine there.
pub fn forget_machine(conn: &Connection, now: i64, machine_id: &str) -> rusqlite::Result<()> {
    let row: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT account_id, host_id FROM machines WHERE id = ?1",
            [machine_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((account, _)) = &row {
        crate::events::machine(conn, account, machine_id, now)?;
        // Its sessions go with it below: the audit log says their runs stopped.
        let sessions: Vec<String> = conn
            .prepare("SELECT session_id FROM machine_sessions WHERE machine_id = ?1")?
            .query_map([machine_id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for s in &sessions {
            super::audit::run(conn, account, s, machine_id, "ended", now)?;
        }
    }
    conn.execute(
        "UPDATE tokens SET revoked_at = ?1 WHERE machine_id = ?2 AND revoked_at IS NULL",
        params![now, machine_id],
    )?;
    conn.execute("DELETE FROM config_keys WHERE layer = ?1", [machine_id])?;
    conn.execute("DELETE FROM machines WHERE id = ?1", [machine_id])?;
    if let Some((account, Some(host))) = row {
        super::identity::drop_if_empty(conn, now, &account, &host)?;
    }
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
    location: Option<String>,
    extensions: Option<Vec<ExtensionReport>>,
}

/// The node describes itself. `kind` is fixed by how the machine joined
/// (pairing → `computer`, instance join → `instance`) and cannot be changed here.
///
/// Describing itself is not being online: `orrery node join` registers and
/// exits, and the node may not run until `orrery node up`. Only a heartbeat
/// (a running node) moves `last_seen_at`, so "Add a machine" waits for the
/// node instead of calling it online for the first 90 seconds (plan 10).
pub async fn register(
    State(state): State<AppState>,
    node: NodeAuth,
    Json(b): Json<Register>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    let name = b.name.as_deref().map(super::pair::clean_name).transpose()?;
    let repos = b.repos.map(|r| serde_json::to_string(&r)).transpose()?;
    short("location", &b.location, 64)?;
    let extensions = extensions_json(&b.extensions)?;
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
                 node_version = COALESCE(?4, node_version), repos = COALESCE(?5, repos),
                 location = COALESCE(?7, location), extensions = COALESCE(?8, extensions)
                 WHERE id = ?6",
                params![name, b.os, b.size, b.node_version, repos, node.machine_id, b.location, extensions],
            )?;
            crate::events::machine(c, &node.account_id, &node.machine_id, now)?;
            Ok(())
        })
        .await?;
    let m = state
        .db
        .call(move |c| Ok(machine_query(c, now, &acct, Some(&mid))?.pop()))
        .await?;
    m.map(Json).ok_or_else(|| ApiError::not_found("machine"))
}

#[derive(Deserialize, Default)]
pub struct Tokens {
    input: Option<i64>,
    output: Option<i64>,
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
    branch: Option<String>,
    model: Option<String>,
    #[serde(default)]
    tokens: Tokens,
    cost_usd: Option<f64>,
    /// How full its context window is, 0–100; absent keeps the last report's.
    ctx_pct: Option<u8>,
    /// Which clients have it open right now: `tui`, `ade`, `web`, `phone`, …
    #[serde(default)]
    open_in: Vec<String>,
    /// Turns, times, the container's CPU and memory, the last error
    /// ([`super::observe::SessionMetrics`]); absent keeps the last report's.
    metrics: Option<super::observe::SessionMetrics>,
    /// Entries the node's outbox has not pushed to Cloud yet (decision 0013).
    unsynced: Option<i64>,
}

#[derive(Deserialize)]
pub struct Heartbeat {
    #[serde(default)]
    sessions: Vec<SessionReport>,
    /// Seconds since the node started.
    uptime_s: Option<i64>,
    /// The node's round trip to the relay, milliseconds.
    latency_ms: Option<i64>,
    /// Where the machine is, in words (`Paris`, `fsn1`).
    location: Option<String>,
    /// Installed extensions and their versions; absent leaves the last report.
    extensions: Option<Vec<ExtensionReport>>,
    /// The delivered config keys this machine's own layer keeps over the
    /// cloud's (platform decision 0007 §4), by dotted name, never a value;
    /// absent (an older node) leaves the last report.
    overrides: Option<Vec<String>>,
    /// The machine's local changes to its user layer (platform decision
    /// 0012, plan 11): replaces the last report; absent (an older node)
    /// leaves it.
    local_changes: Option<Vec<super::changes::LocalChange>>,
    /// `{host, home}` (plan 14): the same key from another host while this
    /// machine is online is refused, `409 key_in_use`.
    fingerprint: Option<super::identity::Fingerprint>,
}

/// How many overridden keys a heartbeat may name.
const MAX_OVERRIDES: usize = 256;

/// The heartbeat's `overrides`, as stored (a JSON array), when it sent them.
fn overrides_json(keys: &Option<Vec<String>>) -> ApiResult<Option<String>> {
    let Some(keys) = keys else { return Ok(None) };
    if keys.len() > MAX_OVERRIDES
        || keys
            .iter()
            .any(|k| k.is_empty() || k.chars().count() > 255 || k.chars().any(char::is_control))
    {
        return Err(ApiError::bad_request(
            "bad_field",
            format!(
                "`overrides` is up to {MAX_OVERRIDES} dotted config key names like `providers.default`"
            ),
        ));
    }
    let mut keys = keys.clone();
    keys.sort();
    keys.dedup();
    Ok(Some(serde_json::to_string(&keys)?))
}

/// A start the node has not picked up in this long fails, so a dialog never waits forever.
pub const COMMAND_TTL: i64 = 600;

/// The node is alive; `sessions` replaces its session summary. The first
/// heartbeat of a joining instance makes it `ready`.
pub async fn heartbeat(
    State(state): State<AppState>,
    node: NodeAuth,
    Json(b): Json<Heartbeat>,
) -> ApiResult<Json<Value>> {
    short("location", &b.location, 64)?;
    let extensions = extensions_json(&b.extensions)?;
    let overrides = overrides_json(&b.overrides)?;
    let local_changes = b.local_changes.as_deref().map(super::changes::sanitize);
    for s in &b.sessions {
        short("sessions[].branch", &s.branch, 255)?;
        short("sessions[].model", &s.model, 128)?;
        if s.ctx_pct.is_some_and(|p| p > 100) {
            return Err(ApiError::bad_request(
                "bad_field",
                "`sessions[].ctx_pct` is a percentage: 0 to 100, or absent when the limit is unknown",
            ));
        }
        if s.open_in.len() > 16 || s.open_in.iter().any(|o| o.is_empty() || o.len() > 32) {
            return Err(ApiError::bad_request(
                "bad_field",
                "`sessions[].open_in` is up to 16 client names like `tui`, `ade`, `web`",
            ));
        }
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
    let (out, hinted) = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            if let Some(fp) = &b.fingerprint {
                super::identity::check_heartbeat(&tx, now, &node.account_id, &node.machine_id, fp)?;
            }
            let was_online = super::identity::online(&tx, now, &node.machine_id)?;
            let before: std::collections::HashMap<String, (String, Option<String>)> = {
                let mut st = tx.prepare("SELECT session_id, state, title FROM machine_sessions WHERE machine_id = ?1")?;
                st.query_map([&node.machine_id], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
                    .collect::<rusqlite::Result<_>>()?
            };
            tx.execute(
                "UPDATE machines SET last_seen_at = ?1, uptime_s = COALESCE(?3, uptime_s),
                   latency_ms = COALESCE(?4, latency_ms), location = COALESCE(?5, location),
                   extensions = COALESCE(?6, extensions), overrides = COALESCE(?7, overrides)
                 WHERE id = ?2",
                params![now, node.machine_id, b.uptime_s, b.latency_ms, b.location, extensions, overrides],
            )?;
            // Starts the node has not picked up in time fail, with their placeholder row.
            super::commands::expire(&tx, &node.machine_id, now)?;
            // `sessions` replaces the summary: a row the node no longer
            // reports goes, except a web start it has not picked up yet.
            let reported = serde_json::to_string(&b.sessions.iter().map(|s| s.id.as_str()).collect::<Vec<_>>())?;
            tx.execute(
                "DELETE FROM machine_sessions WHERE machine_id = ?1
                   AND session_id NOT IN (SELECT value FROM json_each(?2))
                   AND session_id NOT IN
                   (SELECT session_id FROM node_commands WHERE machine_id = ?1 AND kind = 'start_session'
                    AND state = 'pending' AND session_id IS NOT NULL)
                   AND session_id NOT IN
                   (SELECT session_id FROM node_commands WHERE machine_id = ?1 AND kind = 'start_session'
                    AND state = 'failed' AND acked_at >= ?3 AND session_id IS NOT NULL)",
                // A start the node refused stays an hour, so the person reads why.
                params![node.machine_id, reported, now - FAILED_START_KEPT],
            )?;
            // A session's log goes with its row.
            tx.execute(
                "DELETE FROM session_logs WHERE machine_id = ?1
                   AND session_id NOT IN (SELECT session_id FROM machine_sessions WHERE machine_id = ?1)",
                [&node.machine_id],
            )?;
            // What the node does not say (a web start's repo, agent, branch,
            // model) stays as the start wrote it.
            for s in &b.sessions {
                let open_in = serde_json::to_string(&s.open_in)?;
                let metrics = s.metrics.clone().map(super::observe::SessionMetrics::stored);
                tx.execute(
                    "INSERT INTO machine_sessions (machine_id, session_id, title, repo, agent, state, needs_you, updated_at,
                       branch, model, tokens_in, tokens_out, cost_usd, open_in, metrics, ctx_pct, unsynced)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
                     ON CONFLICT (machine_id, session_id) DO UPDATE SET
                       title = COALESCE(excluded.title, machine_sessions.title), repo = COALESCE(excluded.repo, machine_sessions.repo),
                       agent = COALESCE(excluded.agent, machine_sessions.agent), state = excluded.state,
                       needs_you = excluded.needs_you, updated_at = excluded.updated_at,
                       branch = COALESCE(excluded.branch, machine_sessions.branch), model = COALESCE(excluded.model, machine_sessions.model),
                       tokens_in = COALESCE(excluded.tokens_in, machine_sessions.tokens_in),
                       tokens_out = COALESCE(excluded.tokens_out, machine_sessions.tokens_out),
                       cost_usd = COALESCE(excluded.cost_usd, machine_sessions.cost_usd), open_in = excluded.open_in,
                       metrics = COALESCE(excluded.metrics, machine_sessions.metrics),
                       ctx_pct = COALESCE(excluded.ctx_pct, machine_sessions.ctx_pct),
                       unsynced = COALESCE(excluded.unsynced, machine_sessions.unsynced)",
                    params![node.machine_id, s.id, s.title, s.repo, s.agent, s.state, s.needs_you, now,
                            s.branch, s.model, s.tokens.input, s.tokens.output, s.cost_usd, open_in, metrics,
                            s.ctx_pct, s.unsynced],
                )?;
            }
            let pending: i64 = tx.query_row(
                "SELECT COUNT(*) FROM node_commands WHERE machine_id = ?1 AND state = 'pending'",
                [&node.machine_id],
                |r| r.get(0),
            )?;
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
            // Events for what changed (decision 0024): presence, and each session.
            if !was_online {
                crate::events::machine(&tx, &node.account_id, &node.machine_id, now)?;
            }
            let after: std::collections::HashSet<String> = {
                let mut st = tx.prepare("SELECT session_id FROM machine_sessions WHERE machine_id = ?1")?;
                st.query_map([&node.machine_id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
            };
            for s in &b.sessions {
                let change = match before.get(&s.id) {
                    None => Some("started"),
                    Some((st, _)) if *st != s.state => {
                        Some(if matches!(s.state.as_str(), "done" | "failed") { "ended" } else { "state" })
                    }
                    Some((_, t)) if s.title.is_some() && *t != s.title => Some("title"),
                    Some(_) => None,
                };
                if let Some(change) = change {
                    crate::events::session(&tx, &node.account_id, &s.id, Some(&node.machine_id), change, now)?;
                }
            }
            for gone in before.keys().filter(|k| !after.contains(*k)) {
                crate::events::session(&tx, &node.account_id, gone, Some(&node.machine_id), "ended", now)?;
            }
            let answered = match &local_changes {
                Some(list) => super::changes::store(&tx, &node.account_id, &node.machine_id, list, now)?,
                None => false,
            };
            let row = machine_query(&tx, now, &node.account_id, Some(&node.machine_id))?.pop();
            tx.commit()?;
            let presence = row.as_ref().map(|m| m["presence"].clone()).unwrap_or(Value::Null);
            Ok((
                Json(json!({ "presence": presence, "next_heartbeat_in": HEARTBEAT_STALE / 3,
                             "pending_commands": pending })),
                answered.then(|| (node.account_id.clone(), node.machine_id.clone())),
            ))
        })
        .await?;
    // A flow's change was answered Sync to Cloud on its own: the node is
    // told to fetch its answers now.
    if let Some((account, machine)) = hinted {
        super::config::hint_config(&state, account, Some(machine)).await;
    }
    Ok(out)
}

/// How long a sign-in challenge (`GET /node/auth/challenge`) stays usable.
pub const NODE_AUTH_NONCE_TTL: i64 = 60;
/// How far a signing node's clock may be from the server's.
const NODE_AUTH_SKEW: i64 = 300;
/// What a node that signs without a challenge is told (the pre-nonce wire,
/// accepted for one release: cloud/server/README.md).
const NODE_AUTH_DEPRECATED: &str = "signed without a challenge: this form goes away in the next release; update the node (`orrery update`), which asks GET /api/v1/node/auth/challenge first";

/// The message a node signs to sign in: `orrery-node-auth:v2:<nonce>:<machine_id>:<timestamp>`.
pub fn node_auth_message(nonce: &str, machine_id: &str, timestamp: i64) -> String {
    format!("orrery-node-auth:v2:{nonce}:{machine_id}:{timestamp}")
}

/// A single-use challenge for `/node/auth`, good for [`NODE_AUTH_NONCE_TTL`]
/// seconds. Unauthenticated (the node has lost its token), rate-limited with
/// `/node/auth`.
pub async fn node_auth_challenge(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let now = state.now();
    let nonce = crate::crypto::new_token("ona");
    let stored = nonce.clone();
    state
        .db
        .call(move |c| {
            c.execute("DELETE FROM node_auth_nonces WHERE expires_at <= ?1", [now])?;
            c.execute("DELETE FROM node_auth_seen WHERE expires_at <= ?1", [now])?;
            c.execute(
                "INSERT INTO node_auth_nonces (nonce, expires_at) VALUES (?1, ?2)",
                params![stored, now + NODE_AUTH_NONCE_TTL],
            )?;
            Ok(())
        })
        .await?;
    Ok(Json(
        json!({ "nonce": nonce, "expires_in": NODE_AUTH_NONCE_TTL }),
    ))
}

#[derive(Deserialize)]
pub struct NodeSignIn {
    machine_id: String,
    timestamp: i64,
    /// From `GET /node/auth/challenge`. Absent: the pre-nonce form, accepted
    /// for one release, each signature once.
    #[serde(default)]
    nonce: Option<String>,
    /// base64 ed25519 signature of [`node_auth_message`] (with a nonce), or
    /// of `orrery-node-auth:<machine_id>:<timestamp>` (without).
    signature: String,
}

/// A node proves its identity with the key it paired with, over a fresh
/// challenge. It gets back the node token it presented as a bearer when that
/// one is still valid for this machine; otherwise a new one that replaces
/// every other node token of the machine (one live node token per machine).
pub async fn node_auth(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(b): Json<NodeSignIn>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    let skew = now - b.timestamp;
    if skew.abs() > NODE_AUTH_SKEW {
        return Err(ApiError::bad_request(
            "clock_skew",
            format!(
                "the node's timestamp is {} s {} the server's clock (more than {NODE_AUTH_SKEW} s): check the machine clock (turn on time sync), then sign in again",
                skew.abs(),
                if skew > 0 { "behind" } else { "ahead of" },
            ),
        ));
    }
    let mid = b.machine_id.clone();
    let row: Option<(String, Option<String>)> = state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT account_id, public_key FROM machines WHERE id = ?1 AND revoked_at IS NULL",
                [&mid],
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
    let msg = match &b.nonce {
        Some(nonce) => node_auth_message(nonce, &b.machine_id, b.timestamp),
        None => format!("orrery-node-auth:{}:{}", b.machine_id, b.timestamp),
    };
    vk.verify_strict(msg.as_bytes(), &ed25519_dalek::Signature::from_bytes(&sig))
        .map_err(|_| deny())?;
    let presented = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_owned);
    // The replay record hashes the decoded bytes: the same signature in either
    // base64 alphabet is one signature (`verify_strict` refuses malleable ones).
    let (mid, nonce, sig_hash) = (
        b.machine_id.clone(),
        b.nonce.clone(),
        crate::crypto::sha256_hex(&crate::crypto::b64url(&sig)),
    );
    let (token, kept) = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            // A challenge is spent here, whether or not the rest succeeds.
            let fresh = match &nonce {
                Some(n) => {
                    tx.execute(
                        "DELETE FROM node_auth_nonces WHERE nonce = ?1 AND expires_at > ?2",
                        params![n, now],
                    )? == 1
                }
                None => {
                    tx.execute(
                        "INSERT INTO node_auth_seen (signature_hash, expires_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                        params![sig_hash, now + 2 * NODE_AUTH_SKEW],
                    )? == 1
                }
            };
            if !fresh {
                tx.commit()?;
                return Err(ApiError::unauthorized(if nonce.is_some() {
                    "the sign-in challenge is unknown, already used or older than 60 s: ask for a new one (GET /api/v1/node/auth/challenge) and sign it at once"
                } else {
                    "this signature was already used: sign a fresh challenge (GET /api/v1/node/auth/challenge); update the node (`orrery update`) if it signs without one"
                }));
            }
            let out = crate::auth::node_sign_in_token(&tx, now, &account_id, &mid, presented.as_deref())?;
            tx.commit()?;
            Ok(out)
        })
        .await?;
    let mut body = json!({ "token_type": "bearer", "access_token": token, "scope": "node",
                           "machine_id": b.machine_id, "rotated": !kept });
    if b.nonce.is_none() {
        tracing::warn!(machine_id = %b.machine_id, "a node signed in without a challenge (deprecated)");
        body["warning"] = json!(NODE_AUTH_DEPRECATED);
    }
    Ok(Json(body))
}
