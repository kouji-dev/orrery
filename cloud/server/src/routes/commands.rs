//! Work the web app asks of a node: start a session, restart `orrery node`.
//!
//! The control plane never reaches into a machine (decision 0008: nothing
//! reaches an instance). It records a command, wakes the node through the
//! relay (`POST <relay>/hint {machine_id, what: "commands"}`), and the node
//! fetches its commands with its node token (`GET /node/commands`), then
//! acknowledges each (`POST /node/commands/:id/ack`). A node that missed the
//! hint sees `pending_commands` in its next heartbeat answer.
//!
//! `install_extension {source}` is "Install from a source" (plan 03): the node
//! runs its own `orrery install <source>`, marks the command `running` with
//! its first line of output (`POST /node/commands/:id/progress`), posts the
//! rest as it comes, and acknowledges with its fresh extension inventory. The
//! web app reads it back with `GET /machines/:id/commands/:cid`. The relay
//! still carries only the wake hint; the source and the output never go
//! through it (platform invariant 5).
//!
//! `upgrade {version}` moves a cloud instance to another official release: the
//! node checks and swaps the binary, and the node that runs after the swap
//! acknowledges it (`orrery-node` `cmd::upgrade`).
//!
//! A start's first message is the person's words: it is sealed by the vault
//! (the account's data key, bound to the command id), handed only to the
//! node, and erased when the node acknowledges or the command expires.

use crate::sql::Connection;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::{NodeAuth, User};
use crate::crypto::{Vault, value_aad};
use crate::error::{ApiError, ApiResult};
use crate::new_id;

use super::machines::{COMMAND_TTL, attach_url, presence};

const MAX_PROMPT: usize = 32 * 1024;
const COMMAND_LAYER: &str = "command";

/// Pending commands past their time fail; a failed start marks its session failed.
pub fn expire(conn: &Connection, machine_id: &str, now: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE machine_sessions SET state = 'failed', updated_at = ?2 WHERE machine_id = ?1 AND session_id IN
           (SELECT session_id FROM node_commands WHERE machine_id = ?1 AND state = 'pending'
            AND kind = 'start_session' AND created_at <= ?3)",
        params![machine_id, now, now - COMMAND_TTL],
    )?;
    conn.execute(
        "UPDATE node_commands SET state = 'failed', failure = 'the machine did not pick it up in time',
           sealed = NULL, nonce = NULL, acked_at = ?2
         WHERE machine_id = ?1 AND state = 'pending' AND created_at <= ?3",
        params![machine_id, now, now - COMMAND_TTL],
    )?;
    conn.execute(
        "UPDATE node_commands SET state = 'failed', failure = CASE kind
             WHEN 'upgrade' THEN 'the machine did not say how the upgrade ended: see its version, and ask again if it is the old one'
             ELSE 'the install did not finish in time: see `orrery ext list` on the machine' END, acked_at = ?2
         WHERE machine_id = ?1 AND state = 'running'
           AND started_at <= CASE kind WHEN 'upgrade' THEN ?4 ELSE ?3 END",
        params![machine_id, now, now - INSTALL_TTL, now - UPGRADE_TTL],
    )?;
    Ok(())
}

/// How long a started install may run before it is called failed.
pub const INSTALL_TTL: i64 = 900;
/// The same for an upgrade: the download, the restarts, and back again if the
/// new version does not stay up.
pub const UPGRADE_TTL: i64 = 1800;
/// Lines of an install's output kept for the web app, and their length.
const MAX_PROGRESS_LINES: usize = 200;
const MAX_PROGRESS_LINE: usize = 500;

/// The machine, if it is the account's: `(presence, kind)`.
fn machine_state(
    conn: &Connection,
    account_id: &str,
    machine_id: &str,
    now: i64,
) -> ApiResult<(&'static str, String)> {
    type MachineRow = (Option<i64>, Option<bool>, Option<i64>, i64, String);
    let row: Option<MachineRow> = conn
        .query_row(
            "SELECT last_seen_at, relay_online, relay_at,
               (SELECT COUNT(*) FROM machine_sessions s WHERE s.machine_id = m.id AND s.needs_you = 1), kind
             FROM machines m WHERE id = ?1 AND account_id = ?2",
            params![machine_id, account_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?;
    let (last, ro, at, needs, kind) = row.ok_or_else(|| ApiError::not_found("machine"))?;
    Ok((presence(now, last, ro, at, needs > 0), kind))
}

fn bounded(field: &str, v: &str, max: usize) -> ApiResult<String> {
    let t = v.trim();
    if t.is_empty() || t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(ApiError::bad_request(
            "bad_field",
            format!("`{field}` must be 1 to {max} printable characters"),
        ));
    }
    Ok(t.to_string())
}

/// A repository the node hands to `git clone`: never read as an option
/// (security review L3).
fn repo_arg(v: &str) -> ApiResult<String> {
    let t = bounded("repo", v, 512)?;
    if t.starts_with('-') {
        return Err(ApiError::bad_request(
            "bad_repo",
            "`repo` must be a URL or a path, not start with `-`",
        ));
    }
    Ok(t)
}

/// A branch name as `git check-ref-format --branch` accepts it, and never an
/// option (security review L3).
fn branch_name(v: &str) -> ApiResult<String> {
    let t = bounded("branch", v, 255)?;
    let bad = t.starts_with('-')
        || t == "@"
        || t.starts_with('/')
        || t.ends_with('/')
        || t.ends_with('.')
        || t.contains("..")
        || t.contains("//")
        || t.contains("@{")
        || t.chars().any(|ch| {
            ch.is_control()
                || ch.is_whitespace()
                || matches!(ch, '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        })
        || t.split('/')
            .any(|part| part.starts_with('.') || part.ends_with(".lock"));
    if bad {
        return Err(ApiError::bad_request(
            "bad_branch",
            format!(
                "`{t}` is not a valid git branch name: no leading `-` or `/`, no spaces, `..`, \
                 `~^:?*[\\`, `@{{`, no part starting with `.` or ending in `.lock` \
                 (see `git check-ref-format`)"
            ),
        ));
    }
    Ok(t)
}

#[derive(Deserialize)]
pub struct StartSession {
    machine_id: String,
    repo: String,
    agent: String,
    /// The first message.
    prompt: String,
    branch: Option<String>,
    model: Option<String>,
    /// The profile it runs (platform decision 0017 §3); absent is the node's
    /// `[profiles] default` (harness decision 0061).
    profile: Option<String>,
}

/// A profile name, as `/profile new` takes one: letters, digits, `-`, `_`.
fn profile_name(v: &str) -> ApiResult<String> {
    let t = bounded("profile", v, 64)?;
    if !t
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(ApiError::bad_request(
            "bad_profile",
            format!("`{t}` is not a profile name: letters, digits, `-` and `_`"),
        ));
    }
    Ok(t)
}

/// `POST /sessions`: start a session on a machine. 202 with its id and where
/// to attach; the session row shows up at once and turns real when the node
/// reports it.
pub async fn start_session(
    State(state): State<AppState>,
    User(p): User,
    Json(b): Json<StartSession>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let repo = repo_arg(&b.repo)?;
    let agent = bounded("agent", &b.agent, 64)?;
    if b.prompt.trim().is_empty() || b.prompt.len() > MAX_PROMPT {
        return Err(ApiError::bad_request(
            "bad_prompt",
            format!("write the first message (at most {} KB)", MAX_PROMPT / 1024),
        ));
    }
    let branch = b.branch.as_deref().map(branch_name).transpose()?;
    let model = b
        .model
        .as_deref()
        .map(|v| bounded("model", v, 128))
        .transpose()?;
    let profile = b.profile.as_deref().map(profile_name).transpose()?;
    let now = state.now();
    let vault = state.vault.clone();
    let session_id = new_id();
    let command_id = new_id();
    let (mid, sid, cid, acct) = (
        b.machine_id.clone(),
        session_id.clone(),
        command_id.clone(),
        p.account_id.clone(),
    );
    let prompt = b.prompt;
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let (presence, _) = machine_state(&tx, &acct, &mid, now)?;
            if presence == "offline" {
                return Err(ApiError::conflict(
                    "machine_offline",
                    "that machine is offline: start `orrery node` on it (or power the instance on), then try again",
                ));
            }
            let key = super::config::dek(&tx, &vault, &acct, now)?;
            let sealed = Vault::seal(&key, &value_aad(&acct, COMMAND_LAYER, &cid), prompt.as_bytes());
            let args = json!({ "repo": repo, "agent": agent, "branch": branch, "model": model, "profile": profile });
            tx.execute(
                "INSERT INTO node_commands (id, account_id, machine_id, kind, session_id, args, sealed, nonce, state, created_at)
                 VALUES (?1, ?2, ?3, 'start_session', ?4, ?5, ?6, ?7, 'pending', ?8)",
                params![cid, acct, mid, sid, args.to_string(), sealed.ciphertext, sealed.nonce.to_vec(), now],
            )?;
            tx.execute(
                "INSERT INTO machine_sessions (machine_id, session_id, repo, agent, state, needs_you, updated_at, branch, model)
                 VALUES (?1, ?2, ?3, ?4, 'running', 0, ?5, ?6, ?7)",
                params![mid, sid, repo, agent, now, branch, model],
            )?;
            crate::events::session(&tx, &acct, &sid, Some(&mid), "started", now)?;
            tx.commit()?;
            Ok(())
        })
        .await?;
    let woken = state
        .svc
        .relay
        .hint(&b.machine_id, "commands")
        .await
        .is_ok();
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "machine_id": b.machine_id,
            "id": session_id,
            "state": "starting",
            "attach_url": attach_url(&b.machine_id, &session_id),
            "attach_ws_url": format!("{}/{}/{}", state.cfg.attach_base_url, b.machine_id, session_id),
            // false: the relay could not reach the node now; it starts at the next heartbeat.
            "woken": woken,
        })),
    ))
}

/// `POST /sessions/:machine/:session/stop`: the node stops the session (its
/// row turns `done` when the node reports it). A start not yet picked up is
/// simply cancelled.
pub async fn stop_session(
    State(state): State<AppState>,
    User(p): User,
    Path((machine_id, session_id)): Path<(String, String)>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let now = state.now();
    let (acct, mid, sid) = (p.account_id.clone(), machine_id.clone(), session_id.clone());
    let cancelled = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let (presence, _) = machine_state(&tx, &acct, &mid, now)?;
            let known: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM machine_sessions WHERE machine_id = ?1 AND session_id = ?2)",
                params![mid, sid],
                |r| r.get(0),
            )?;
            if !known {
                return Err(ApiError::not_found("session"));
            }
            // Not picked up yet: cancel it here, nothing to tell the node.
            let n = tx.execute(
                "UPDATE node_commands SET state = 'failed', failure = 'cancelled', sealed = NULL, nonce = NULL,
                   acked_at = ?3
                 WHERE machine_id = ?1 AND session_id = ?2 AND kind = 'start_session' AND state = 'pending'",
                params![mid, sid, now],
            )?;
            // A start the node refused: nothing runs, the row is all there is.
            let refused: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM node_commands WHERE machine_id = ?1 AND session_id = ?2
                   AND kind = 'start_session' AND state = 'failed')",
                params![mid, sid],
                |r| r.get(0),
            )?;
            if n > 0 || refused {
                tx.execute(
                    "DELETE FROM machine_sessions WHERE machine_id = ?1 AND session_id = ?2",
                    params![mid, sid],
                )?;
                crate::events::session(&tx, &acct, &sid, Some(&mid), "ended", now)?;
                tx.commit()?;
                return Ok(true);
            }
            if presence == "offline" {
                return Err(ApiError::conflict(
                    "machine_offline",
                    "that machine is offline: the session stops when its node is back, or stop it there",
                ));
            }
            tx.execute(
                "INSERT INTO node_commands (id, account_id, machine_id, kind, session_id, state, created_at)
                 VALUES (?1, ?2, ?3, 'stop_session', ?4, 'pending', ?5)",
                params![new_id(), acct, mid, sid, now],
            )?;
            tx.commit()?;
            Ok(false)
        })
        .await?;
    let woken = !cancelled && state.svc.relay.hint(&machine_id, "commands").await.is_ok();
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "machine_id": machine_id,
            "id": session_id,
            "state": if cancelled { "cancelled" } else { "stopping" },
            "woken": woken,
        })),
    ))
}

#[derive(Deserialize, Default)]
pub struct Restart {
    /// Instances only: reboot the server instead of asking the node.
    #[serde(default)]
    hard: bool,
}

/// `POST /machines/:id/restart`: the node restarts itself; `{hard: true}`
/// reboots an instance's server, which also works when its node is stuck.
pub async fn restart(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
    body: Option<Json<Restart>>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let hard = body.map(|b| b.0.hard).unwrap_or(false);
    let now = state.now();
    let (acct, mid) = (p.account_id.clone(), id.clone());
    let (presence, kind, server): (&'static str, String, Option<String>) = state
        .db
        .call(move |c| {
            let (presence, kind) = machine_state(c, &acct, &mid, now)?;
            let server: Option<String> = c
                .query_row(
                    "SELECT provider_server_id FROM instances WHERE machine_id = ?1 AND state != 'destroyed'",
                    [&mid],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            Ok((presence, kind, server))
        })
        .await?;
    if hard {
        if kind != "instance" {
            return Err(ApiError::bad_request(
                "not_an_instance",
                "only a cloud instance can be rebooted from here; restart `orrery node` on that computer",
            ));
        }
        let prov = state.svc.provider.clone().ok_or_else(|| {
            ApiError::unavailable(
                "instances_not_configured",
                "cloud instances are off on this server",
            )
        })?;
        let server = server
            .ok_or_else(|| ApiError::conflict("no_server", "the instance has no server yet"))?;
        prov.reboot(&server)
            .await
            .map_err(|e| ApiError::upstream(format!("the provider refused the reboot: {e}")))?;
    } else {
        if presence == "offline" {
            return Err(ApiError::conflict(
                "machine_offline",
                if kind == "instance" {
                    "the node is offline, so it cannot restart itself: send `{\"hard\": true}` to reboot the server"
                } else {
                    "the node is offline: restart `orrery node` on that computer"
                },
            ));
        }
        let (acct, mid) = (p.account_id.clone(), id.clone());
        state
            .db
            .call(move |c| {
                c.execute(
                    "INSERT INTO node_commands (id, account_id, machine_id, kind, state, created_at)
                     VALUES (?1, ?2, ?3, 'restart', 'pending', ?4)",
                    params![new_id(), acct, mid, now],
                )?;
                Ok(())
            })
            .await?;
    }
    let mid = id.clone();
    state
        .db
        .call(move |c| {
            Ok(c.execute(
                "UPDATE machines SET restart_requested_at = ?1 WHERE id = ?2",
                params![now, mid],
            )?)
        })
        .await?;
    let woken = !hard && state.svc.relay.hint(&id, "commands").await.is_ok();
    Ok((
        StatusCode::ACCEPTED,
        Json(
            json!({ "machine_id": id, "restart": if hard { "reboot" } else { "node" }, "woken": woken }),
        ),
    ))
}

/// A source `orrery install` takes: a path, a git URL, a registry name. Never
/// an option, and never a URL carrying credentials (platform invariant 2: the
/// source is stored and shown back, so a token in it would leak).
fn source_arg(v: &str) -> ApiResult<String> {
    let t = bounded("source", v, 512)?;
    if t.starts_with('-') {
        return Err(ApiError::bad_request(
            "bad_source",
            "`source` must be a path, a git URL or a registry name, not start with `-`",
        ));
    }
    if let Some((_, rest)) = t.split_once("://") {
        let authority = rest.split('/').next().unwrap_or_default();
        if authority.contains('@') {
            return Err(ApiError::bad_request(
                "source_has_credentials",
                "the source carries credentials (`user:token@`): drop them and let the machine's git \
                 credential helper (or SSH key) sign in, so no secret is stored with the install",
            ));
        }
    }
    Ok(t)
}

#[derive(Deserialize)]
pub struct Install {
    source: String,
}

/// `POST /machines/:id/extensions/install {source}`: the node runs
/// `orrery install <source>`. 202 with the command's id; read it back with
/// `GET /machines/:id/commands/:cid`.
pub async fn install_extension(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
    Json(b): Json<Install>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let source = source_arg(&b.source)?;
    let now = state.now();
    let cid = new_id();
    let (acct, mid, c2, src) = (
        p.account_id.clone(),
        id.clone(),
        cid.clone(),
        source.clone(),
    );
    state
        .db
        .call(move |c| {
            let (presence, _) = machine_state(c, &acct, &mid, now)?;
            if presence == "offline" {
                return Err(ApiError::conflict(
                    "machine_offline",
                    "that machine is offline: start `orrery node` on it (or power the instance on), then install",
                ));
            }
            c.execute(
                "INSERT INTO node_commands (id, account_id, machine_id, kind, args, state, created_at)
                 VALUES (?1, ?2, ?3, 'install_extension', ?4, 'pending', ?5)",
                params![c2, acct, mid, json!({ "source": src }).to_string(), now],
            )?;
            Ok(())
        })
        .await?;
    let woken = state.svc.relay.hint(&id, "commands").await.is_ok();
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "id": cid,
            "machine_id": id,
            "kind": "install_extension",
            "source": source,
            "state": "pending",
            // false: the relay could not reach the node now; it installs at the next heartbeat.
            "woken": woken,
        })),
    ))
}

/// A release's version, `x.y.z`: the node builds the address from it, so it is
/// never anything else.
fn release_version(v: &str) -> ApiResult<String> {
    let t = v.trim();
    let part = |p: &str| !p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit());
    if t.split('.').count() != 3 || !t.split('.').all(part) {
        return Err(ApiError::bad_request(
            "bad_version",
            "`version` is a release of Orrery, like 0.6.0: see https://getorrery.dev/changelog",
        ));
    }
    Ok(t.to_string())
}

#[derive(Deserialize)]
pub struct Upgrade {
    version: String,
}

/// `POST /machines/:id/upgrade {version}`: the instance's node moves to that
/// official release, checks its sha256, and goes back to the old one if the new
/// one does not stay up. Every machine of the instance moves with it. 202 with
/// the command's id; read it back with `GET /machines/:id/commands/:cid`.
pub async fn upgrade(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
    Json(b): Json<Upgrade>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let version = release_version(&b.version)?;
    let now = state.now();
    let cid = new_id();
    let (acct, mid, c2, wanted) = (
        p.account_id.clone(),
        id.clone(),
        cid.clone(),
        version.clone(),
    );
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let (presence, kind) = machine_state(&tx, &acct, &mid, now)?;
            if kind != "instance" {
                return Err(ApiError::bad_request(
                    "not_an_instance",
                    "only a cloud instance is upgraded from here; run the install script of https://getorrery.dev again on that computer",
                ));
            }
            if presence == "offline" {
                return Err(ApiError::conflict(
                    "machine_offline",
                    "that machine is offline: power the instance on, then upgrade",
                ));
            }
            expire(&tx, &mid, now)?;
            let busy: i64 = tx.query_row(
                "SELECT COUNT(*) FROM node_commands WHERE machine_id = ?1 AND kind = 'upgrade'
                   AND state IN ('pending', 'running')",
                [&mid],
                |r| r.get(0),
            )?;
            if busy > 0 {
                return Err(ApiError::conflict(
                    "upgrade_running",
                    "an upgrade is already on its way to that machine; wait for it to end",
                ));
            }
            tx.execute(
                "INSERT INTO node_commands (id, account_id, machine_id, kind, args, state, created_at)
                 VALUES (?1, ?2, ?3, 'upgrade', ?4, 'pending', ?5)",
                params![c2, acct, mid, json!({ "version": wanted }).to_string(), now],
            )?;
            tx.commit()?;
            Ok(())
        })
        .await?;
    let woken = state.svc.relay.hint(&id, "commands").await.is_ok();
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "id": cid,
            "machine_id": id,
            "kind": "upgrade",
            "version": version,
            "state": "pending",
            // false: the relay could not reach the node now; it upgrades at the next heartbeat.
            "woken": woken,
        })),
    ))
}

/// `GET /machines/:id/commands/:cid`: where a command is, with the output the
/// node posted so far (an install's lines) and why it failed.
pub async fn command_status(
    State(state): State<AppState>,
    User(p): User,
    Path((machine_id, cid)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            machine_state(&tx, &p.account_id, &machine_id, now)?;
            expire(&tx, &machine_id, now)?;
            type Row = (
                String,
                String,
                String,
                Option<String>,
                String,
                i64,
                Option<i64>,
                Option<i64>,
            );
            let row: Option<Row> = tx
                .query_row(
                    "SELECT kind, args, state, failure, progress, created_at, started_at, acked_at
                     FROM node_commands WHERE id = ?1 AND machine_id = ?2 AND account_id = ?3",
                    params![cid, machine_id, p.account_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                        ))
                    },
                )
                .optional()?;
            tx.commit()?;
            let (kind, args, st, failure, progress, created, started, acked) =
                row.ok_or_else(|| ApiError::not_found("command"))?;
            Ok(Json(json!({
                "id": cid,
                "machine_id": machine_id,
                "kind": kind,
                "args": serde_json::from_str::<Value>(&args).unwrap_or(json!({})),
                "state": st,
                "failure": failure,
                "progress": serde_json::from_str::<Value>(&progress).unwrap_or(json!([])),
                "created_at": created,
                "started_at": started,
                "done_at": acked,
            })))
        })
        .await
}

#[derive(Deserialize)]
pub struct Progress {
    #[serde(default)]
    lines: Vec<String>,
}

/// `POST /node/commands/:id/progress {lines}`: the node started the command
/// (it turns `running`, so a later fetch does not hand it out again) and
/// these are the next lines of its output. The last 200 are kept.
pub async fn node_progress(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(id): Path<String>,
    Json(b): Json<Progress>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let held: Option<(String, String)> = tx
                .query_row(
                    "SELECT state, progress FROM node_commands
                     WHERE id = ?1 AND machine_id = ?2 AND state IN ('pending', 'running')",
                    params![id, node.machine_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((_, progress)) = held else {
                return Err(ApiError::not_found("pending or running command"));
            };
            let mut lines: Vec<String> = serde_json::from_str(&progress).unwrap_or_default();
            lines.extend(b.lines.iter().map(|l| {
                l.chars()
                    .filter(|ch| !ch.is_control() || *ch == '\t')
                    .take(MAX_PROGRESS_LINE)
                    .collect::<String>()
            }));
            if lines.len() > MAX_PROGRESS_LINES {
                lines.drain(..lines.len() - MAX_PROGRESS_LINES);
            }
            tx.execute(
                "UPDATE node_commands SET state = 'running', progress = ?1, started_at = COALESCE(started_at, ?2)
                 WHERE id = ?3",
                params![serde_json::to_string(&lines)?, now, id],
            )?;
            tx.commit()?;
            Ok(Json(json!({ "id": id, "state": "running", "lines": lines.len() })))
        })
        .await
}

/// The node's pending commands, a start's first message opened for it.
pub async fn node_commands(
    State(state): State<AppState>,
    node: NodeAuth,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    let vault = state.vault.clone();
    let rows = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            expire(&tx, &node.machine_id, now)?;
            type Row = (
                String,
                String,
                Option<String>,
                String,
                Option<Vec<u8>>,
                Option<Vec<u8>>,
                i64,
            );
            let rows: Vec<Row> = {
                let mut st = tx.prepare(
                    "SELECT id, kind, session_id, args, sealed, nonce, created_at FROM node_commands
                     WHERE machine_id = ?1 AND state = 'pending' ORDER BY created_at",
                )?;
                st.query_map([&node.machine_id], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                })?
                .collect::<Result<_, _>>()?
            };
            let mut out = Vec::new();
            for (id, kind, session_id, args, sealed, nonce, created_at) in rows {
                let prompt = match (sealed, nonce) {
                    (Some(ct), Some(n)) => {
                        let key = super::config::dek(&tx, &vault, &node.account_id, now)?;
                        let plain = Vault::open(
                            &key,
                            &value_aad(&node.account_id, COMMAND_LAYER, &id),
                            &ct,
                            &n,
                        )
                        .map_err(|e| ApiError::internal(e.to_string()))?;
                        Some(
                            String::from_utf8(plain)
                                .map_err(|_| ApiError::internal("prompt is not utf-8"))?,
                        )
                    }
                    _ => None,
                };
                let mut v = json!({
                    "id": id,
                    "kind": kind,
                    "session_id": session_id,
                    "args": serde_json::from_str::<Value>(&args).unwrap_or(json!({})),
                    "created_at": created_at,
                });
                if let Some(p) = prompt {
                    v["prompt"] = json!(p);
                }
                out.push(v);
            }
            tx.commit()?;
            Ok(out)
        })
        .await?;
    Ok(Json(json!({ "commands": rows })))
}

#[derive(Deserialize)]
pub struct Ack {
    #[serde(default = "ok")]
    ok: bool,
    error: Option<String>,
    /// A `logs` command's answer: the lines after its `since`.
    logs: Option<super::observe::LogBatch>,
    /// An install's answer: the node's inventory after it, so the machine's
    /// extension list shows what landed without waiting for a heartbeat.
    extensions: Option<Vec<super::machines::ExtensionReport>>,
}

fn ok() -> bool {
    true
}

/// The node did (or could not do) a command. The sealed message is erased either way.
pub async fn node_ack(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(id): Path<String>,
    Json(b): Json<Ack>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    let failure = (!b.ok).then(|| {
        b.error
            .unwrap_or_else(|| "the node could not do it".into())
            .chars()
            .take(500)
            .collect::<String>()
    });
    let extensions = super::machines::extensions_json(&b.extensions)?;
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let row: Option<(String, Option<String>)> = tx
                .query_row(
                    "SELECT kind, session_id FROM node_commands WHERE id = ?1 AND machine_id = ?2
                       AND state IN ('pending', 'running')",
                    params![id, node.machine_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((kind, session_id)) = row else {
                return Err(ApiError::not_found("pending command"));
            };
            let st = if failure.is_some() { "failed" } else { "done" };
            tx.execute(
                "UPDATE node_commands SET state = ?1, failure = ?2, sealed = NULL, nonce = NULL, acked_at = ?3 WHERE id = ?4",
                params![st, failure, now, id],
            )?;
            if let (Some(s), Some(why), true) = (&session_id, &failure, kind != "logs") {
                // The node's reason is the session's last error: the web app
                // shows why it did not start (`node.max_sessions`, a disk
                // that is full, a repository that is not one).
                let held: Option<String> = tx
                    .query_row(
                        "SELECT metrics FROM machine_sessions WHERE machine_id = ?1 AND session_id = ?2",
                        params![node.machine_id, s],
                        |r| r.get(0),
                    )
                    .optional()?
                    .flatten();
                let mut metrics: Value = held
                    .as_deref()
                    .and_then(|m| serde_json::from_str(m).ok())
                    .filter(Value::is_object)
                    .unwrap_or_else(|| json!({}));
                metrics["last_error"] = json!(why);
                tx.execute(
                    "UPDATE machine_sessions SET state = 'failed', metrics = ?4, updated_at = ?1 WHERE machine_id = ?2 AND session_id = ?3",
                    params![now, node.machine_id, s, metrics.to_string()],
                )?;
            }
            if let (true, Some(s), Some(batch), None) = (kind == "logs", &session_id, &b.logs, &failure) {
                super::observe::store_logs(&tx, &node.machine_id, s, batch)?;
            }
            if let (Some(ext), "install_extension") = (&extensions, kind.as_str()) {
                tx.execute(
                    "UPDATE machines SET extensions = ?1 WHERE id = ?2",
                    params![ext, node.machine_id],
                )?;
            }
            if kind == "restart" && failure.is_none() {
                tx.execute("UPDATE machines SET uptime_s = 0 WHERE id = ?1", [&node.machine_id])?;
            }
            tx.commit()?;
            Ok(Json(json!({ "id": id, "state": st })))
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::{branch_name, release_version, repo_arg, source_arg};

    #[test]
    fn an_upgrade_names_a_release_and_nothing_else() {
        assert_eq!(release_version(" 0.6.0 ").unwrap(), "0.6.0");
        for bad in [
            "",
            "latest",
            "v0.6.0",
            "0.6",
            "0.6.0-rc1",
            "../..",
            "1.2.3/x",
            "1..2",
        ] {
            assert!(release_version(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn an_install_source_is_never_an_option_nor_carries_credentials() {
        for ok in [
            "./ext/buildgraph",
            "C:\\work\\my ext",
            "buildgraph",
            "https://github.com/acme/ext.git",
            "git@github.com:acme/ext.git",
            "https://github.com/acme/ext@v1.2.0",
        ] {
            assert!(source_arg(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "--yes",
            "-x",
            "https://user:ghp_secret@github.com/acme/ext.git",
            "https://ghp_secret@github.com/acme/ext.git",
            "a\nb",
        ] {
            assert!(source_arg(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn repo_and_branch_are_never_git_options() {
        assert!(repo_arg("https://github.com/a/b").is_ok());
        assert!(repo_arg("C:\\work\\my repo").is_ok());
        assert!(repo_arg("--upload-pack=touch x").is_err());
        assert!(repo_arg(" -c x").is_err());
        for ok in ["main", "feat/x-1", "release/2.0", "a.b", "user@host"] {
            assert!(branch_name(ok).is_ok(), "{ok}");
        }
        for bad in [
            "-b",
            "--orphan",
            "a..b",
            "a b",
            "a~1",
            "a^",
            "a:b",
            "a?",
            "a*",
            "a[",
            "a\\b",
            "/a",
            "a/",
            "a//b",
            "a.",
            ".a",
            "a/.b",
            "a.lock",
            "a/b.lock/c",
            "@",
            "a@{1}",
            "a\u{7f}",
        ] {
            assert!(branch_name(bad).is_err(), "{bad}");
        }
    }
}
