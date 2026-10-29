//! A session moves between machines (platform decision 0014, plan 12 step 3).
//!
//! Cloud runs each move as a durable job in `handoffs` (migration 0014):
//!
//! ```text
//! held(src, e) ──asked──▶ ready (bundle stored, opens) ──claim──▶ claimed ──done──▶ held(tgt, e+1)
//!                  │                │                                  │
//!                  └─ refused / timed out: failed, lease untouched     └─ failed / timed out:
//!                                                                         lease back to src (e+2)
//! ```
//!
//! - **The source never releases the lease.** Cloud moves it, by
//!   compare-and-swap, when the target claims and the stored bundle opens.
//! - **Durable.** Every step is a row; [`expire`] (run by every route here and
//!   by `orrery-cloud`'s loop) fails a job past its deadline and, once
//!   claimed, rolls the lease back to the source at a fresh epoch.
//! - **Who.** Only the account's own person (a web session or a client token)
//!   asks; an online source agrees (it builds the bundle, or refuses); an
//!   offline source is taken over only after its lease expired, and then the
//!   log moves without the workspace (`via = "none"`).
//! - **Audited.** Every move is a `target: "audit"` line here and a `handoff`
//!   entry in the session's own log, written by the target.
//!
//! The bundle is sealed with the account's session key (decision 0013 §8).
//! The wire is in `docs/plans/12-sessions-in-cloud-and-handoff.md` ("Wire",
//! step 3) and `cloud/server/README.md`.

use crate::sql::Connection;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::AppState;
use crate::auth::{NodeAuth, User};
use crate::crypto::Vault;
use crate::error::{ApiError, ApiResult};

use super::sessions::{LogQuery, lease_of, next_seq, read_log, session_key};

/// How long the source has to agree and store the bundle (a turn may be finishing).
pub const ASK_TTL: i64 = 600;
/// How long the target has to claim a stored bundle.
pub const READY_TTL: i64 = 300;
/// How long the target has, once it claimed, to say it took the session over.
pub const CLAIM_TTL: i64 = 300;
/// The lease Cloud hands the target (and gives back to the source on a rollback).
pub const LEASE_TTL: i64 = 90;

const OPEN: &str = "('asked', 'ready', 'claimed')";

/// One handoff, as stored.
#[derive(Clone, Debug)]
struct Job {
    id: String,
    account: String,
    session: String,
    source: String,
    target: String,
    from_epoch: i64,
    state: String,
    step: Option<String>,
    requested_by: String,
    untracked: Option<String>,
    via: Option<String>,
    meta: Option<String>,
    code: Option<String>,
    error: Option<String>,
    detail: Option<String>,
    created_at: i64,
    updated_at: i64,
    deadline_at: i64,
}

const COLS: &str =
    "id, account_id, session_id, source_machine, target_machine, from_epoch, state, step,
    requested_by, untracked, via, meta, code, error, detail, created_at, updated_at, deadline_at";

fn row(r: &crate::sql::Row<'_>) -> rusqlite::Result<Job> {
    Ok(Job {
        id: r.get(0)?,
        account: r.get(1)?,
        session: r.get(2)?,
        source: r.get(3)?,
        target: r.get(4)?,
        from_epoch: r.get(5)?,
        state: r.get(6)?,
        step: r.get(7)?,
        requested_by: r.get(8)?,
        untracked: r.get(9)?,
        via: r.get(10)?,
        meta: r.get(11)?,
        code: r.get(12)?,
        error: r.get(13)?,
        detail: r.get(14)?,
        created_at: r.get(15)?,
        updated_at: r.get(16)?,
        deadline_at: r.get(17)?,
    })
}

fn job(c: &Connection, account: &str, id: &str) -> rusqlite::Result<Option<Job>> {
    c.query_row(
        &format!("SELECT {COLS} FROM handoffs WHERE account_id = ?1 AND id = ?2"),
        params![account, id],
        row,
    )
    .optional()
}

fn machine_name(c: &Connection, account: &str, machine: &str) -> String {
    c.query_row(
        "SELECT name FROM machines WHERE account_id = ?1 AND id = ?2",
        params![account, machine],
        |r| r.get::<_, String>(0),
    )
    .unwrap_or_else(|_| machine.to_owned())
}

fn parse(v: Option<&String>) -> Value {
    v.and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or(Value::Null)
}

fn to_json(c: &Connection, j: &Job) -> Value {
    json!({
        "id": j.id,
        "session_id": j.session,
        "source": { "machine_id": j.source, "name": machine_name(c, &j.account, &j.source) },
        "target": { "machine_id": j.target, "name": machine_name(c, &j.account, &j.target) },
        "from_epoch": j.from_epoch,
        "state": j.state,
        "step": j.step,
        "requested_by": j.requested_by,
        "untracked": j.untracked,
        "via": j.via,
        "meta": parse(j.meta.as_ref()),
        "code": j.code,
        "error": j.error,
        "detail": parse(j.detail.as_ref()),
        "created_at": j.created_at,
        "updated_at": j.updated_at,
        "deadline_at": j.deadline_at,
    })
}

fn conflict(code: &str, message: String, extra: Value) -> Response {
    let mut body = json!({ "error": code, "message": message });
    if let (Some(b), Some(e)) = (body.as_object_mut(), extra.as_object()) {
        b.extend(e.clone());
    }
    (StatusCode::CONFLICT, Json(body)).into_response()
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn bundle_aad(account: &str, handoff: &str) -> String {
    format!("{account}\u{0}handoff\u{0}{handoff}")
}

/// Fail `j` with `code`/`message`. A claimed job gives the lease back to its
/// source, at `from_epoch + 2`: a fresh fencing token, so nothing the target
/// may have sent at `from_epoch + 1` is ever taken for the source's.
fn fail(
    c: &Connection,
    j: &Job,
    code: &str,
    message: &str,
    detail: Option<&Value>,
    now: i64,
) -> rusqlite::Result<()> {
    if j.state == "claimed" {
        c.execute(
            "UPDATE synced_sessions SET machine_id = ?3, epoch = ?4, expires_at = ?5, updated_at = ?6
             WHERE account_id = ?1 AND id = ?2 AND machine_id = ?7 AND epoch = ?8",
            params![
                j.account, j.session, j.source, j.from_epoch + 2, now + LEASE_TTL, now,
                j.target, j.from_epoch + 1
            ],
        )?;
    }
    c.execute(
        "UPDATE handoffs SET state = 'failed', code = ?2, error = ?3, detail = ?4, updated_at = ?5 WHERE id = ?1",
        params![j.id, code, message, detail.map(Value::to_string), now],
    )?;
    let (holder, epoch) = if j.state == "claimed" {
        (&j.source, j.from_epoch + 2)
    } else {
        (&j.source, j.from_epoch)
    };
    crate::events::lease(c, &j.account, &j.session, holder, epoch, Some(&j.id), now)?;
    tracing::info!(
        target: "audit",
        account = %j.account, session = %j.session, handoff = %j.id,
        source = %j.source, target = %j.target, code, rolled_back = j.state == "claimed",
        "handoff failed"
    );
    Ok(())
}

/// Fail every open job past its deadline (rolling a claimed one's lease back
/// to its source). Run by every handoff route and by `orrery-cloud`'s loop,
/// so a Cloud restart resumes where the jobs stood. Returns how many.
///
/// # Errors
///
/// A database error.
pub fn expire(c: &Connection, now: i64) -> rusqlite::Result<usize> {
    let due: Vec<Job> = {
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM handoffs WHERE state IN {OPEN} AND deadline_at <= ?1"
        ))?;
        st.query_map([now], row)?.collect::<rusqlite::Result<_>>()?
    };
    for j in &due {
        let (src, tgt) = (
            machine_name(c, &j.account, &j.source),
            machine_name(c, &j.account, &j.target),
        );
        let why = match j.state.as_str() {
            "asked" => format!(
                "timed out: {src} did not hand the session over; it stays on {src}. Try again once its turn is done"
            ),
            "ready" => format!(
                "timed out: {tgt} did not claim the session; it stays on {src}. Is {tgt} online (`orrery node up`)?"
            ),
            _ => format!(
                "timed out while {tgt} was taking the session over ({}); it went back to {src} and nothing was lost",
                j.step.as_deref().unwrap_or("claiming")
            ),
        };
        fail(c, j, "timed_out", &why, None, now)?;
    }
    Ok(due.len())
}

/// What the lease route answers a source that presents `epoch` after a move
/// took the session from it: `409 handing_off` while the target claims (try
/// again: a rollback gives it back), `409 handed_off` once it is done (stop
/// replicating it). `None` when no move explains the conflict.
///
/// # Errors
///
/// A database error.
pub fn moved_from(
    c: &Connection,
    account: &str,
    session: &str,
    machine: &str,
    epoch: Option<i64>,
) -> rusqlite::Result<Option<Response>> {
    let Some(epoch) = epoch else {
        return Ok(None);
    };
    let found: Option<(String, String, i64)> = c
        .query_row(
            "SELECT state, target_machine, from_epoch FROM handoffs
             WHERE account_id = ?1 AND session_id = ?2 AND source_machine = ?3 AND from_epoch = ?4
               AND state IN ('claimed', 'done') ORDER BY created_at DESC LIMIT 1",
            params![account, session, machine, epoch],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    Ok(found.map(|(state, target, from)| {
        let name = machine_name(c, account, &target);
        if state == "done" {
            conflict(
                "handed_off",
                format!("this session moved to {name}: stop replicating it here"),
                json!({ "machine_id": target, "epoch": from + 1 }),
            )
        } else {
            conflict(
                "handing_off",
                format!(
                    "{name} is taking this session over: wait, the lease comes back if it fails"
                ),
                json!({ "machine_id": target, "epoch": from + 1 }),
            )
        }
    }))
}

/// A machine on the account by id or name (`to`), never a removed one.
fn find_machine(c: &Connection, account: &str, to: &str) -> ApiResult<(String, String)> {
    let rows: Vec<(String, String)> = {
        let mut st = c.prepare(
            "SELECT id, name FROM machines WHERE account_id = ?1 AND (id = ?2 OR lower(name) = lower(?2))",
        )?;
        st.query_map(params![account, to.trim()], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    if let Some(by_id) = rows.iter().find(|(id, _)| id == to.trim()) {
        return Ok(by_id.clone());
    }
    match rows.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "no_machine",
            format!("no machine `{to}` on this account: `orrery machines` lists them"),
        )),
        _ => Err(ApiError::conflict(
            "ambiguous_machine",
            format!("more than one machine is named `{to}`: name it by id (`orrery machines`)"),
        )),
    }
}

fn presence(
    c: &Connection,
    account: &str,
    machine: &str,
    now: i64,
) -> rusqlite::Result<&'static str> {
    Ok(c.query_row(
        "SELECT last_seen_at, relay_online, relay_at FROM machines WHERE account_id = ?1 AND id = ?2",
        params![account, machine],
        |r| {
            Ok(super::machines::presence(
                now,
                r.get(0)?,
                r.get::<_, Option<i64>>(1)?.map(|v| v != 0),
                r.get(2)?,
                false,
            ))
        },
    )
    .optional()?
    .unwrap_or("removed"))
}

fn check_untracked(v: Option<&str>) -> ApiResult<()> {
    match v {
        None | Some("include" | "skip") => Ok(()),
        Some(other) => Err(ApiError::bad_request(
            "bad_untracked",
            format!("`untracked` is `include` or `skip`, not `{other}`"),
        )),
    }
}

#[derive(Deserialize)]
pub struct AskBody {
    /// The machine to move to: its id or its name.
    pub to: String,
    /// `include` or `skip`: the answer to `[handoff] untracked = "ask"`.
    #[serde(default)]
    pub untracked: Option<String>,
    /// What the person's client calls itself, for "Moved … by <client>".
    #[serde(default)]
    pub client: Option<String>,
}

/// Open a job for `session`, moving it from its lease holder to `to`.
/// `by_source`: the source itself asked (a client on it), so it agrees.
#[allow(clippy::too_many_arguments)]
fn open_job(
    c: &mut Connection,
    account: &str,
    session: &str,
    to: &str,
    untracked: Option<&str>,
    by: &str,
    by_source: Option<&str>,
    now: i64,
) -> ApiResult<Response> {
    check_untracked(untracked)?;
    let tx = c.transaction()?;
    expire(&tx, now)?;
    let Some(lease) = lease_of(&tx, account, session)? else {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_kept",
            "this session is not kept in Cloud: only a joined machine's sessions move (`orrery node join`)",
        ));
    };
    if let Some(me) = by_source
        && lease.machine != me
    {
        return Ok(conflict(
            "not_holder",
            "this machine does not hold the session's lease; the machine that does moves it".into(),
            json!({ "machine_id": lease.machine }),
        ));
    }
    let (target, target_name) = find_machine(&tx, account, to)?;
    let source_name = machine_name(&tx, account, &lease.machine);
    if target == lease.machine {
        return Ok(conflict(
            "same_machine",
            format!("the session is on {target_name} already"),
            json!({}),
        ));
    }
    let open: Option<String> = tx
        .query_row(
            &format!("SELECT id FROM handoffs WHERE account_id = ?1 AND session_id = ?2 AND state IN {OPEN}"),
            params![account, session],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = open {
        return Ok(conflict(
            "handoff_open",
            "this session is moving already: wait for that move to finish or fail".into(),
            json!({ "handoff": id }),
        ));
    }
    // An online source agrees (it builds the bundle); an offline one is
    // taken over only once its lease ran out, and keeps its workspace.
    let online = by_source.is_some() || presence(&tx, account, &lease.machine, now)? != "offline";
    let (state, via, deadline) = if online {
        ("asked", None, now + ASK_TTL)
    } else if lease.expires_at > now {
        return Ok(conflict(
            "source_offline",
            format!(
                "{source_name} is offline and holds this session for {} more seconds: wait for it, or bring {source_name} online so it hands its work over",
                lease.expires_at - now
            ),
            json!({ "machine_id": lease.machine, "expires_at": lease.expires_at }),
        ));
    } else {
        ("ready", Some("none"), now + READY_TTL)
    };
    let (mut via, mut meta) = (via, None::<Value>);
    let mut step = format!("asking {source_name}");
    if !online {
        // What the target starts from instead (the source cannot hand its
        // workspace over): the snapshot Cloud keeps of it (a hibernated
        // session's, plan 13), else the repository and branch it last reported.
        let last: Option<(Option<String>, Option<String>)> = tx
            .query_row(
                "SELECT repo, branch FROM machine_sessions WHERE machine_id = ?1 AND session_id = ?2",
                params![lease.machine, session],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        meta = last.map(|(repo, branch)| json!({ "repo": repo, "branch": branch }));
        step = format!("{source_name} is offline: its log moves, its workspace stays");
        let snap: Option<(String, i64)> = tx
            .query_row(
                "SELECT meta, created_at FROM session_snapshots WHERE account_id = ?1 AND session_id = ?2",
                params![account, session],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((m, at)) = snap {
            let mut all = meta.take().unwrap_or_else(|| json!({}));
            if let Ok(Value::Object(m)) = serde_json::from_str::<Value>(&m) {
                for (k, v) in m.into_iter().filter(|(_, v)| !v.is_null()) {
                    all[k] = v;
                }
            }
            all["snapshot_at"] = json!(at);
            meta = Some(all);
            via = Some("snapshot");
            step = format!(
                "{source_name} is offline: its log moves, its workspace from the snapshot Cloud keeps"
            );
        }
    }
    let id = crate::new_id();
    tx.execute(
        "INSERT INTO handoffs (id, account_id, session_id, source_machine, target_machine, from_epoch, state, step,
           requested_by, untracked, via, meta, created_at, updated_at, deadline_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13, ?14)",
        params![
            id, account, session, lease.machine, target, lease.epoch, state, step,
            by, untracked, via, meta.map(|m| m.to_string()), now, deadline
        ],
    )?;
    let j = job(&tx, account, &id)?.ok_or_else(|| ApiError::internal("the job just written"))?;
    let out = to_json(&tx, &j);
    crate::events::lease(
        &tx,
        account,
        session,
        &lease.machine,
        lease.epoch,
        Some(&id),
        now,
    )?;
    tx.commit()?;
    tracing::info!(
        target: "audit",
        account, session, handoff = %id, source = %lease.machine, target = %target, by, state,
        "handoff asked"
    );
    Ok((StatusCode::CREATED, Json(out)).into_response())
}

// ---------------------------------------------------------------- people

/// `POST /sessions/:id/handoff` `{to, untracked?, client?}`: move a kept
/// session to another machine of the account. A web session or a client
/// token (a relay ticket and a node token are refused by [`User`]).
pub async fn ask(
    State(state): State<AppState>,
    User(p): User,
    Path(session): Path<String>,
    Json(b): Json<AskBody>,
) -> ApiResult<Response> {
    let now = state.now();
    let by = b
        .client
        .clone()
        .filter(|c| !c.trim().is_empty())
        .map_or_else(
            || {
                if p.scope == crate::auth::Scope::Web {
                    "web".to_owned()
                } else {
                    "client".to_owned()
                }
            },
            |c| c.chars().take(64).collect(),
        );
    state
        .db
        .call(move |c| {
            open_job(
                c,
                &p.account_id,
                &session,
                &b.to,
                b.untracked.as_deref(),
                &by,
                None,
                now,
            )
        })
        .await
}

/// `GET /sessions/:id/handoff`: the session's latest move.
pub async fn latest(
    State(state): State<AppState>,
    User(p): User,
    Path(session): Path<String>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            expire(c, now)?;
            let j = c
                .query_row(
                    &format!("SELECT {COLS} FROM handoffs WHERE account_id = ?1 AND session_id = ?2 ORDER BY created_at DESC, id DESC LIMIT 1"),
                    params![p.account_id, session],
                    row,
                )
                .optional()?
                .ok_or_else(|| ApiError::not_found("handoff"))?;
            Ok(Json(to_json(c, &j)))
        })
        .await
}

// ---------------------------------------------------------------- nodes

/// `GET /node/machines`: the account's machines, for a node's `/handoff` picker.
pub async fn machines(State(state): State<AppState>, node: NodeAuth) -> ApiResult<Json<Value>> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            let mut st = c.prepare(
                "SELECT id, name, last_seen_at, relay_online, relay_at, kind, host_id FROM machines
                 WHERE account_id = ?1 AND revoked_at IS NULL ORDER BY name",
            )?;
            let rows = st
                .query_map([&node.account_id], |r| {
                    let id: String = r.get(0)?;
                    let p = super::machines::presence(
                        now,
                        r.get(2)?,
                        r.get::<_, Option<i64>>(3)?.map(|v| v != 0),
                        r.get(4)?,
                        false,
                    );
                    // Move to… lists every online one, computers and instances alike (0023 §4).
                    Ok(json!({
                        "id": id, "name": r.get::<_, String>(1)?, "presence": p,
                        "this": id == node.machine_id,
                        "kind": r.get::<_, String>(5)?, "host_id": r.get::<_, Option<String>>(6)?,
                    }))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(Json(json!({ "machines": rows })))
        })
        .await
}

#[derive(Deserialize)]
pub struct NodeAskBody {
    pub to: String,
    #[serde(default)]
    pub untracked: Option<String>,
    /// The client on the source that asked (its `Hello`'s name).
    #[serde(default)]
    pub by: Option<String>,
}

/// `POST /node/sessions/:id/handoff` `{to, untracked?, by?}`: the source
/// moves a session a client on it asked to move (`session.handoff`, `/handoff`).
pub async fn node_ask(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(session): Path<String>,
    Json(b): Json<NodeAskBody>,
) -> ApiResult<Response> {
    let now = state.now();
    let by: String =
        b.by.clone()
            .filter(|c| !c.trim().is_empty())
            .unwrap_or_else(|| "orrery".to_owned())
            .chars()
            .take(64)
            .collect();
    state
        .db
        .call(move |c| {
            open_job(
                c,
                &node.account_id,
                &session,
                &b.to,
                b.untracked.as_deref(),
                &by,
                Some(&node.machine_id),
                now,
            )
        })
        .await
}

/// `GET /node/handoffs`: what this machine has to do: as a source, the jobs
/// it is asked to agree to; as a target, the stored bundles it is to claim.
pub async fn pending(State(state): State<AppState>, node: NodeAuth) -> ApiResult<Json<Value>> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            expire(c, now)?;
            let jobs: Vec<Job> = {
                let mut st = c.prepare(&format!(
                    "SELECT {COLS} FROM handoffs WHERE account_id = ?1
                       AND ((source_machine = ?2 AND state = 'asked') OR (target_machine = ?2 AND state = 'ready'))
                     ORDER BY created_at"
                ))?;
                st.query_map(params![node.account_id, node.machine_id], row)?
                    .collect::<rusqlite::Result<_>>()?
            };
            let out: Vec<Value> = jobs.iter().map(|j| to_json(c, j)).collect();
            Ok(Json(json!({ "handoffs": out })))
        })
        .await
}

/// A job this machine is the source or the target of.
fn mine(c: &Connection, node: &NodeAuth, id: &str) -> ApiResult<Job> {
    let j = job(c, &node.account_id, id)?.ok_or_else(|| ApiError::not_found("handoff"))?;
    if j.source != node.machine_id && j.target != node.machine_id {
        return Err(ApiError::not_found("handoff"));
    }
    Ok(j)
}

fn wrong_state(j: &Job, wanted: &str) -> Response {
    let message = match j.state.as_str() {
        "failed" => format!(
            "this move failed: {}",
            j.error.as_deref().unwrap_or("no reason was given")
        ),
        "done" => "this move is done".to_owned(),
        s => format!("this move is `{s}`, not `{wanted}`"),
    };
    conflict(
        "handoff_state",
        message,
        json!({ "state": j.state, "code": j.code }),
    )
}

/// `GET /node/handoffs/:id`: one job (the source waits on it).
pub async fn get_one(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            expire(c, now)?;
            let j = mine(c, &node, &id)?;
            Ok(Json(to_json(c, &j)))
        })
        .await
}

#[derive(Deserialize)]
pub struct StepBody {
    pub step: String,
}

/// `POST /node/handoffs/:id/progress` `{step}`: the line a person sees.
pub async fn progress(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(id): Path<String>,
    Json(b): Json<StepBody>,
) -> ApiResult<StatusCode> {
    let now = state.now();
    let step: String = b.step.chars().take(200).collect();
    state
        .db
        .call(move |c| {
            let j = mine(c, &node, &id)?;
            c.execute(
                &format!("UPDATE handoffs SET step = ?2, updated_at = ?3 WHERE id = ?1 AND state IN {OPEN}"),
                params![j.id, step, now],
            )?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
}

fn check_bundle(body: &[u8]) -> ApiResult<()> {
    if body.starts_with(b"# v2 git bundle\n") || body.starts_with(b"# v3 git bundle\n") {
        Ok(())
    } else {
        Err(ApiError::bad_request(
            "not_a_bundle",
            "the body is not a `git bundle` (it starts `# v2 git bundle`)",
        ))
    }
}

/// `PUT /node/handoffs/:id/bundle`: the source's `git bundle`, sealed here.
pub async fn put_bundle(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<Response> {
    check_bundle(&body)?;
    let now = state.now();
    let vault = state.vault.clone();
    state
        .db
        .call(move |c| {
            let j = mine(c, &node, &id)?;
            if j.source != node.machine_id || j.state != "asked" {
                return Ok(wrong_state(&j, "asked"));
            }
            let dek = session_key(c, &vault, &j.account, now)?;
            let sealed = Vault::seal(&dek, &bundle_aad(&j.account, &j.id), &body);
            c.execute(
                "INSERT INTO handoff_bundles (handoff_id, account_id, hash, size, ciphertext, nonce)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(handoff_id) DO UPDATE SET hash = excluded.hash, size = excluded.size,
                   ciphertext = excluded.ciphertext, nonce = excluded.nonce",
                params![j.id, j.account, hex(&body), body.len() as i64, sealed.ciphertext, sealed.nonce.to_vec()],
            )?;
            Ok(StatusCode::NO_CONTENT.into_response())
        })
        .await
}

/// The stored bundle, opened and checked against its hash: what "fetchable"
/// means before a target may claim. `None` when there is none.
fn open_bundle(c: &Connection, vault: &Vault, j: &Job, now: i64) -> ApiResult<Option<Vec<u8>>> {
    let row: Option<(String, Vec<u8>, Vec<u8>)> = c
        .query_row(
            "SELECT hash, ciphertext, nonce FROM handoff_bundles WHERE handoff_id = ?1",
            [&j.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((hash, ct, nonce)) = row else {
        return Ok(None);
    };
    let dek = session_key(c, vault, &j.account, now)?;
    let plain = Vault::open(&dek, &bundle_aad(&j.account, &j.id), &ct, &nonce)
        .map_err(|e| ApiError::internal(format!("handoff {} bundle: {e}", j.id)))?;
    if hex(&plain) != hash {
        return Err(ApiError::internal(format!(
            "handoff {} bundle: it does not match its hash",
            j.id
        )));
    }
    Ok(Some(plain))
}

#[derive(Deserialize)]
pub struct ReadyBody {
    /// `bundle` (uploaded first) or `ref` (pushed to the repository's remote).
    pub via: String,
    /// The last entry the source wrote: Cloud must hold it already.
    pub last_seq: i64,
    /// What the target needs: `repo`, `agent`, `base`, `snapshot`, `files`, `bytes`, `ref`.
    #[serde(default)]
    pub meta: Value,
}

/// `POST /node/handoffs/:id/ready`: the source agreed, flushed its outbox
/// and stored the workspace; the target may claim.
pub async fn ready(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(id): Path<String>,
    Json(b): Json<ReadyBody>,
) -> ApiResult<Response> {
    if !matches!(b.via.as_str(), "bundle" | "ref") {
        return Err(ApiError::bad_request(
            "bad_via",
            "`via` is `bundle` or `ref` (`[handoff] via`)",
        ));
    }
    let now = state.now();
    let vault = state.vault.clone();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            expire(&tx, now)?;
            let j = mine(&tx, &node, &id)?;
            if j.source != node.machine_id || j.state != "asked" {
                return Ok(wrong_state(&j, "asked"));
            }
            let held = lease_of(&tx, &j.account, &j.session)?;
            if held.as_ref().is_none_or(|l| l.machine != j.source || l.epoch != j.from_epoch) {
                fail(&tx, &j, "lease_moved", "the session's lease moved while it was being handed over; nothing moved", None, now)?;
                tx.commit()?;
                return Ok(conflict("lease_moved", "the session's lease moved; this move failed".into(), json!({})));
            }
            let next = next_seq(&tx, &j.account, &j.session)?;
            if next - 1 < b.last_seq {
                return Ok(conflict(
                    "not_synced",
                    format!("expected={next}: Cloud holds the log up to {}, the source wrote up to {}: push the outbox first", next - 1, b.last_seq),
                    json!({ "expected": next }),
                ));
            }
            if b.via == "bundle" && open_bundle(&tx, &vault, &j, now)?.is_none() {
                return Ok(conflict(
                    "no_bundle",
                    "PUT the bundle first: /node/handoffs/:id/bundle".into(),
                    json!({}),
                ));
            }
            tx.execute(
                "UPDATE handoffs SET state = 'ready', via = ?2, meta = ?3, updated_at = ?4, deadline_at = ?5,
                   step = ?6 WHERE id = ?1",
                params![
                    j.id, b.via, b.meta.to_string(), now, now + READY_TTL,
                    format!("waiting for {} to claim it", machine_name(&tx, &j.account, &j.target))
                ],
            )?;
            let j = job(&tx, &j.account, &j.id)?.ok_or_else(|| ApiError::internal("the job"))?;
            let out = to_json(&tx, &j);
            crate::events::lease(&tx, &j.account, &j.session, &j.source, j.from_epoch, Some(&j.id), now)?;
            tx.commit()?;
            Ok(Json(out).into_response())
        })
        .await
}

#[derive(Deserialize)]
pub struct FailBody {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub detail: Option<Value>,
}

/// `POST /node/handoffs/:id/refuse` (the source) and `…/fail` (the target):
/// the move stops, saying why; a claimed one gives the lease back.
pub async fn refuse(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(id): Path<String>,
    Json(b): Json<FailBody>,
) -> ApiResult<Response> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let j = mine(&tx, &node, &id)?;
            if !matches!(j.state.as_str(), "asked" | "ready" | "claimed") {
                return Ok(wrong_state(&j, "open"));
            }
            let code: String = b.code.chars().take(64).collect();
            let message: String = b.message.chars().take(2000).collect();
            fail(&tx, &j, &code, &message, b.detail.as_ref(), now)?;
            tx.commit()?;
            Ok(StatusCode::NO_CONTENT.into_response())
        })
        .await
}

/// `POST /node/handoffs/:id/claim`: the target takes the session. Cloud
/// checks the bundle opens, then moves the lease `(src, e)` → `(tgt, e+1)`.
pub async fn claim(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let now = state.now();
    let vault = state.vault.clone();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            expire(&tx, now)?;
            let j = mine(&tx, &node, &id)?;
            if j.target != node.machine_id || j.state != "ready" {
                return Ok(wrong_state(&j, "ready"));
            }
            if j.via.as_deref() == Some("bundle") && open_bundle(&tx, &vault, &j, now)?.is_none() {
                fail(&tx, &j, "no_bundle", "the stored bundle is gone; nothing moved", None, now)?;
                tx.commit()?;
                return Ok(conflict("no_bundle", "the stored bundle is gone; this move failed".into(), json!({})));
            }
            if j.via.as_deref() == Some("snapshot")
                && open_snapshot(&tx, &vault, &j.account, &j.session, now)?.is_none()
            {
                fail(&tx, &j, "no_snapshot", "the snapshot Cloud kept is gone; nothing moved", None, now)?;
                tx.commit()?;
                return Ok(conflict("no_snapshot", "the snapshot Cloud kept is gone; this move failed".into(), json!({})));
            }
            let moved = tx.execute(
                "UPDATE synced_sessions SET machine_id = ?3, epoch = ?4, expires_at = ?5, updated_at = ?6
                 WHERE account_id = ?1 AND id = ?2 AND machine_id = ?7 AND epoch = ?8",
                params![j.account, j.session, j.target, j.from_epoch + 1, now + LEASE_TTL, now, j.source, j.from_epoch],
            )?;
            if moved == 0 {
                fail(&tx, &j, "lease_moved", "the session's lease moved before the claim; nothing moved", None, now)?;
                tx.commit()?;
                return Ok(conflict("lease_moved", "the session's lease moved; this move failed".into(), json!({})));
            }
            tx.execute(
                "UPDATE handoffs SET state = 'claimed', updated_at = ?2, deadline_at = ?3, step = ?4 WHERE id = ?1",
                params![j.id, now, now + CLAIM_TTL, format!("{} is claiming it", machine_name(&tx, &j.account, &j.target))],
            )?;
            let next = next_seq(&tx, &j.account, &j.session)?;
            let j = job(&tx, &j.account, &j.id)?.ok_or_else(|| ApiError::internal("the job"))?;
            let mut out = to_json(&tx, &j);
            out["epoch"] = json!(j.from_epoch + 1);
            out["next_seq"] = json!(next);
            out["expires_at"] = json!(now + LEASE_TTL);
            crate::events::lease(&tx, &j.account, &j.session, &j.target, j.from_epoch + 1, Some(&j.id), now)?;
            tx.commit()?;
            Ok(Json(out).into_response())
        })
        .await
}

/// `GET /node/handoffs/:id/bundle`: the bytes, for the target that claimed.
pub async fn get_bundle(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let now = state.now();
    let vault = state.vault.clone();
    state
        .db
        .call(move |c| {
            let j = mine(c, &node, &id)?;
            if j.target != node.machine_id || j.state != "claimed" {
                return Ok(wrong_state(&j, "claimed"));
            }
            let bytes =
                open_bundle(c, &vault, &j, now)?.ok_or_else(|| ApiError::not_found("bundle"))?;
            Ok(([(header::CONTENT_TYPE, "application/x-git-bundle")], bytes).into_response())
        })
        .await
}

/// `POST /node/handoffs/:id/done`: the target holds the session now.
pub async fn done(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            expire(&tx, now)?;
            let j = mine(&tx, &node, &id)?;
            if j.target != node.machine_id || j.state != "claimed" {
                return Ok(wrong_state(&j, "claimed"));
            }
            tx.execute(
                "UPDATE handoffs SET state = 'done', updated_at = ?2, step = ?3 WHERE id = ?1",
                params![
                    j.id,
                    now,
                    format!("attached on {}", machine_name(&tx, &j.account, &j.target))
                ],
            )?;
            // The bundle has done its job: it is not kept past the move.
            tx.execute("DELETE FROM handoff_bundles WHERE handoff_id = ?1", [&j.id])?;
            crate::events::lease(
                &tx,
                &j.account,
                &j.session,
                &j.target,
                j.from_epoch + 1,
                Some(&j.id),
                now,
            )?;
            let j = job(&tx, &j.account, &j.id)?.ok_or_else(|| ApiError::internal("the job"))?;
            let out = to_json(&tx, &j);
            tx.commit()?;
            tracing::info!(
                target: "audit",
                account = %j.account, session = %j.session, handoff = %j.id,
                source = %j.source, target = %j.target, by = %j.requested_by,
                epoch = j.from_epoch + 1, "handoff done"
            );
            Ok(Json(out).into_response())
        })
        .await
}

/// `GET /node/sessions/:id/log`: the kept log, for the machine holding the
/// session's lease (a handoff's target, after its claim).
pub async fn node_log(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(session): Path<String>,
    Query(q): Query<LogQuery>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    let vault = state.vault.clone();
    state
        .db
        .call(move |c| {
            let held = lease_of(c, &node.account_id, &session)?;
            if held.is_none_or(|l| l.machine != node.machine_id) {
                return Err(ApiError::forbidden(
                    "this machine does not hold the session: claim it first (`POST /node/handoffs/:id/claim`)",
                ));
            }
            let mut log = read_log(c, &vault, &node.account_id, &session, &q, now)?;
            crate::routes::sessions::whole_rows(c, &vault, &node.account_id, &session, &mut log, now)?;
            Ok(Json(log))
        })
        .await
}

// ---------------------------------------------------------------- snapshots

fn snapshot_aad(account: &str, session: &str) -> String {
    format!("{account}\u{0}{session}\u{0}snapshot")
}

/// The session's kept snapshot, opened and checked against its hash.
fn open_snapshot(
    c: &Connection,
    vault: &Vault,
    account: &str,
    session: &str,
    now: i64,
) -> ApiResult<Option<Vec<u8>>> {
    let row: Option<(String, Vec<u8>, Vec<u8>)> = c
        .query_row(
            "SELECT hash, ciphertext, nonce FROM session_snapshots WHERE account_id = ?1 AND session_id = ?2",
            params![account, session],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((hash, ct, nonce)) = row else {
        return Ok(None);
    };
    let dek = session_key(c, vault, account, now)?;
    let plain = Vault::open(&dek, &snapshot_aad(account, session), &ct, &nonce)
        .map_err(|e| ApiError::internal(format!("session {session} snapshot: {e}")))?;
    if hex(&plain) != hash {
        return Err(ApiError::internal(format!(
            "session {session} snapshot: it does not match its hash"
        )));
    }
    Ok(Some(plain))
}

#[derive(Deserialize)]
pub struct SnapshotQuery {
    /// JSON: `snapshot` (the WIP commit, required), `parent`, `base`, `repo`,
    /// `remote`, `agent`, `model`, `files`, `bytes`.
    #[serde(default)]
    pub meta: Option<String>,
}

/// `PUT /node/sessions/:id/snapshot?meta=<json>`: the lease holder keeps a
/// hibernated session's workspace here (a `git bundle` of `base..snapshot`,
/// plan 13), sealed with the session key. The latest only: it replaces the
/// one before. An offline source taken over starts from it.
pub async fn put_snapshot(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(session): Path<String>,
    Query(q): Query<SnapshotQuery>,
    body: Bytes,
) -> ApiResult<Response> {
    check_bundle(&body)?;
    let meta: Value = q
        .meta
        .as_deref()
        .and_then(|m| serde_json::from_str(m).ok())
        .filter(|m: &Value| m["snapshot"].as_str().is_some_and(|s| !s.is_empty()))
        .ok_or_else(|| {
            ApiError::bad_request(
                "bad_meta",
                "`meta` is a JSON object naming the `snapshot` commit (and its `parent`, `base`, `repo`)",
            )
        })?;
    let now = state.now();
    let vault = state.vault.clone();
    state
        .db
        .call(move |c| {
            let acct = &node.account_id;
            let Some(lease) = lease_of(c, acct, &session)? else {
                return Err(ApiError::new(
                    StatusCode::NOT_FOUND,
                    "not_kept",
                    "this session is not kept in Cloud: take its lease first",
                ));
            };
            if lease.machine != node.machine_id {
                return Ok(conflict(
                    "not_holder",
                    "this machine does not hold the session's lease; only its holder keeps a snapshot".into(),
                    json!({ "machine_id": lease.machine }),
                ));
            }
            let dek = session_key(c, &vault, acct, now)?;
            let sealed = Vault::seal(&dek, &snapshot_aad(acct, &session), &body);
            c.execute(
                "INSERT INTO session_snapshots (account_id, session_id, machine_id, hash, size, ciphertext, nonce, meta, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(account_id, session_id) DO UPDATE SET machine_id = excluded.machine_id,
                   hash = excluded.hash, size = excluded.size, ciphertext = excluded.ciphertext,
                   nonce = excluded.nonce, meta = excluded.meta, created_at = excluded.created_at",
                params![
                    acct, session, node.machine_id, hex(&body), body.len() as i64,
                    sealed.ciphertext, sealed.nonce.to_vec(), meta.to_string(), now
                ],
            )?;
            Ok(StatusCode::NO_CONTENT.into_response())
        })
        .await
}

/// `GET /node/sessions/:id/snapshot`: the kept snapshot's bundle, for any
/// machine of the account (the target of a take-over resumes from it).
pub async fn get_snapshot(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(session): Path<String>,
) -> ApiResult<Response> {
    let now = state.now();
    let vault = state.vault.clone();
    state
        .db
        .call(move |c| {
            let bytes = open_snapshot(c, &vault, &node.account_id, &session, now)?
                .ok_or_else(|| ApiError::not_found("snapshot"))?;
            Ok(([(header::CONTENT_TYPE, "application/x-git-bundle")], bytes).into_response())
        })
        .await
}
