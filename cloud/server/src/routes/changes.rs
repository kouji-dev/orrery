//! A joined machine's local changes (platform decision 0012, plan 11 "Wire").
//!
//! A **local change** is a user-layer key on a joined machine whose value is
//! not what Cloud delivered: added, changed or removed there. The node reports
//! them on its heartbeat (`local_changes`, names and shown values, a secret
//! only as `••••` + its last 4); the person answers each with **Sync to
//! Cloud** (`upload`) or **Use Cloud's** (`use_cloud`); the node reads the
//! answers on `GET /node/config` and, for `upload`, sends the values on
//! `POST /node/config/upload` over its own authenticated channel, never the
//! relay. A change a setup flow made (`origin: "flow"`) is answered `upload`
//! on its own (decision 0012 §3).

use std::collections::BTreeMap;

use crate::sql::Connection;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, header};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use super::config::{
    self, By, CLOUD_ONLY, PutKey, Row, USER_LAYER, ensure_machine, first_provider_is_default,
    hint_config, is_secret_name, json_to_toml, load_key, load_layer, put_one, remove_one,
    validate_key,
};
use crate::AppState;
use crate::auth::{NodeAuth, User};
use crate::error::{ApiError, ApiResult};
use crate::new_id;

/// How many local changes one heartbeat may report.
pub const MAX_CHANGES: usize = 256;
/// The longest `shown` value.
const MAX_SHOWN: usize = 1024;
const KINDS: &[&str] = &["added", "changed", "removed"];
const MASK: &str = "••••";

/// One entry of the heartbeat's `local_changes`.
#[derive(Deserialize, Clone, Debug)]
pub struct LocalChange {
    key: String,
    kind: String,
    /// The value as text for a plain key; `••••` + last 4 for a secret; absent
    /// or null when removed.
    shown: Option<String>,
    #[serde(default)]
    secret: bool,
    /// `hand` (the default) or `flow`. `join` is the server's word.
    #[serde(default = "hand")]
    origin: String,
}

fn hand() -> String {
    "hand".into()
}

fn bad(msg: String) -> ApiError {
    ApiError::bad_request("bad_field", msg)
}

/// The entries of a report that are changes Cloud can hold. A bad entry (a
/// name that does not sync, an unknown kind, above all a secret that looks sent
/// in clear) is dropped and logged by name, never stored: one bad line must not
/// refuse the heartbeat, which also keeps the machine online.
pub fn sanitize(list: &[LocalChange]) -> Vec<LocalChange> {
    let mut kept = Vec::new();
    for c in list.iter() {
        match validate(std::slice::from_ref(c)) {
            Ok(()) if kept.len() < MAX_CHANGES => kept.push(c.clone()),
            Ok(()) => {
                tracing::warn!(key = %c.key, "local change dropped: over {MAX_CHANGES} entries");
            }
            Err(e) => tracing::warn!(key = %c.key, reason = %e.message, "local change dropped"),
        }
    }
    kept
}

/// Refuse a report that is not one: bad names, unknown kinds, and above all a
/// secret that looks sent in clear.
pub fn validate(list: &[LocalChange]) -> ApiResult<()> {
    if list.len() > MAX_CHANGES {
        return Err(bad(format!(
            "`local_changes` is up to {MAX_CHANGES} entries"
        )));
    }
    for c in list {
        validate_key(&c.key).map_err(|e| {
            bad(format!(
                "`local_changes`: {} (only providers, extensions, agents, permissions, profile, mcp_servers, skills, profiles.default and cloud.retention.days keys sync)",
                e.message
            ))
        })?;
        if CLOUD_ONLY
            .iter()
            .any(|s| c.key.split('.').next() == Some(*s))
        {
            return Err(bad(format!(
                "`local_changes`: `{}` is a Cloud setting, not a machine's",
                c.key
            )));
        }
        if !KINDS.contains(&c.kind.as_str()) {
            return Err(bad(format!(
                "`local_changes`: kind `{}` of `{}` is unknown: use added, changed or removed",
                c.kind, c.key
            )));
        }
        if !matches!(c.origin.as_str(), "hand" | "flow") {
            return Err(bad(format!(
                "`local_changes`: origin `{}` of `{}` is unknown: use hand or flow",
                c.origin, c.key
            )));
        }
        if let Some(s) = &c.shown
            && (s.chars().count() > MAX_SHOWN || s.chars().any(|ch| ch.is_control() && ch != '\t'))
        {
            return Err(bad(format!(
                "`local_changes`: `shown` of `{}` is up to {MAX_SHOWN} characters on one line",
                c.key
            )));
        }
        if !c.secret && is_secret_name(&c.key) {
            return Err(bad(format!(
                "`local_changes`: `{}` is a secret: report it with `secret: true` and `shown` as `{MASK}` + its last 4",
                c.key
            )));
        }
        if c.secret
            && let Some(s) = &c.shown
            && (!s.starts_with(MASK) || s.chars().count() > MASK.chars().count() + 4)
        {
            return Err(bad(format!(
                "`local_changes`: `{}` is a secret: `shown` is `{MASK}` + its last 4, never the value",
                c.key
            )));
        }
    }
    Ok(())
}

/// Store a heartbeat's report: it replaces the machine's set. An unchanged
/// change keeps its answer and origin; a new or different one waits for the
/// person (or is answered `upload` when a flow made it). Returns whether a
/// flow's change was answered now, so the caller hints the node.
pub fn store(
    tx: &Connection,
    account_id: &str,
    machine_id: &str,
    list: &[LocalChange],
    now: i64,
) -> ApiResult<bool> {
    let first: bool = tx.query_row(
        "SELECT local_changes_seen = 0 FROM machines WHERE id = ?1",
        [machine_id],
        |r| r.get(0),
    )?;
    let keys = serde_json::to_string(&list.iter().map(|c| c.key.as_str()).collect::<Vec<_>>())?;
    tx.execute(
        "DELETE FROM machine_local_changes WHERE machine_id = ?1
           AND key NOT IN (SELECT value FROM json_each(?2))",
        params![machine_id, keys],
    )?;
    let mut answered_now = false;
    for c in list {
        let had: Option<(String, Option<String>, bool, Option<String>)> = tx
            .query_row(
                "SELECT kind, shown, secret, answer FROM machine_local_changes WHERE machine_id = ?1 AND key = ?2",
                params![machine_id, c.key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let flow = c.origin == "flow";
        if let Some((kind, shown, secret, answer)) = &had
            && *kind == c.kind
            && *shown == c.shown
            && *secret == c.secret
        {
            if flow && answer.is_none() {
                tx.execute(
                    "UPDATE machine_local_changes SET answer = 'upload', scope = 'account', answered_at = ?3
                     WHERE machine_id = ?1 AND key = ?2",
                    params![machine_id, c.key, now],
                )?;
                answered_now = true;
            }
            continue;
        }
        let origin = if flow {
            "flow"
        } else if first {
            "join"
        } else {
            "hand"
        };
        let (answer, scope, at) = if flow {
            answered_now = true;
            (Some("upload"), Some("account"), Some(now))
        } else {
            (None, None, None)
        };
        tx.execute(
            "INSERT INTO machine_local_changes
               (machine_id, account_id, key, kind, shown, secret, origin, reported_at, answer, scope, answered_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT (machine_id, key) DO UPDATE SET kind = excluded.kind, shown = excluded.shown,
               secret = excluded.secret, origin = excluded.origin, reported_at = excluded.reported_at,
               answer = excluded.answer, scope = excluded.scope, answered_at = excluded.answered_at",
            params![machine_id, account_id, c.key, c.kind, c.shown, c.secret, origin, now, answer, scope, at],
        )?;
    }
    tx.execute(
        "UPDATE machines SET local_changes_seen = 1 WHERE id = ?1",
        [machine_id],
    )?;
    Ok(answered_now)
}

/// The answers a node acts on, as `GET /node/config` hands them.
pub fn answers(conn: &Connection, machine_id: &str) -> rusqlite::Result<Value> {
    let mut st = conn.prepare(
        "SELECT key, answer FROM machine_local_changes WHERE machine_id = ?1 AND answer IS NOT NULL ORDER BY key",
    )?;
    let mut upload = Vec::new();
    let mut use_cloud = Vec::new();
    for row in st.query_map([machine_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })? {
        let (k, a) = row?;
        if a == "upload" {
            upload.push(k);
        } else {
            use_cloud.push(k);
        }
    }
    Ok(json!({ "upload": upload, "use_cloud": use_cloud }))
}

/// Whether the request accepts JSON at least as much as TOML.
pub fn accepts_json(headers: &HeaderMap) -> bool {
    let Some(accept) = headers.get(header::ACCEPT).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let q = |want: &str| -> Option<f32> {
        accept.split(',').find_map(|part| {
            let mut it = part.split(';');
            let ty = it.next()?.trim();
            if !ty.eq_ignore_ascii_case(want) {
                return None;
            }
            let q = it
                .find_map(|p| {
                    p.trim()
                        .strip_prefix("q=")
                        .and_then(|v| v.trim().parse().ok())
                })
                .unwrap_or(1.0);
            Some(q)
        })
    };
    match (q("application/json"), q("application/toml")) {
        (Some(j), Some(t)) => j > 0.0 && j >= t,
        (Some(j), None) => j > 0.0,
        _ => false,
    }
}

/// A Cloud value as the conflict view shows it: a string as itself, any
/// other value as TOML, a secret masked.
fn shown(r: &Row) -> Option<String> {
    if r.secret {
        return Some(r.hint.clone().unwrap_or_else(|| MASK.into()));
    }
    let v: Value = serde_json::from_str(r.value.as_deref()?).ok()?;
    match v {
        Value::String(s) => Some(s),
        other => json_to_toml(&other).ok().map(|t| t.to_string()),
    }
}

/// The machine's waiting changes, each against Cloud's value for it (the
/// machine layer's, else the account's).
fn pending(conn: &Connection, account_id: &str, machine_id: &str) -> ApiResult<Value> {
    let user = load_layer(conn, account_id, USER_LAYER)?;
    let machine = load_layer(conn, account_id, machine_id)?;
    let cloud = |key: &str| {
        machine
            .iter()
            .find(|r| r.key == key)
            .or_else(|| user.iter().find(|r| r.key == key))
            .and_then(shown)
    };
    let mut st = conn.prepare(
        "SELECT key, kind, shown, secret, origin, reported_at FROM machine_local_changes
         WHERE machine_id = ?1 AND answer IS NULL ORDER BY key",
    )?;
    let changes = st
        .query_map([machine_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, bool>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|(key, kind, shown, secret, origin, seen_at)| {
            json!({
                "key": key,
                "kind": kind,
                "shown": if kind == "removed" { None } else { shown },
                "secret": secret,
                "origin": origin,
                "cloud": cloud(&key),
                "seen_at": seen_at,
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({ "machine_id": machine_id, "changes": changes }))
}

/// `GET /machines/:id/changes`: what the machine changed locally and waits
/// for an answer.
pub async fn list(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    state
        .db
        .call(move |c| {
            ensure_machine(c, &p.account_id, &id)?;
            Ok(Json(pending(c, &p.account_id, &id)?))
        })
        .await
}

#[derive(Deserialize)]
pub struct Resolve {
    #[serde(default)]
    upload: Vec<String>,
    #[serde(default)]
    use_cloud: Vec<String>,
    /// Where an upload lands: `account` (default) or `machine`.
    scope: Option<String>,
}

/// `POST /machines/:id/changes/resolve`: **Sync to Cloud** (`upload`) or
/// **Use Cloud's** (`use_cloud`) per key; keys left out stay waiting. The
/// node is hinted (`config`, no values) and acts on its next fetch.
pub async fn resolve(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
    Json(b): Json<Resolve>,
) -> ApiResult<Json<Value>> {
    let scope = b.scope.clone().unwrap_or_else(|| "account".into());
    if !matches!(scope.as_str(), "account" | "machine") {
        return Err(ApiError::bad_request(
            "bad_scope",
            format!(
                "scope `{scope}` is unknown: use account (every machine) or machine (this one only)"
            ),
        ));
    }
    if b.upload.is_empty() && b.use_cloud.is_empty() {
        return Err(ApiError::bad_request(
            "empty_answer",
            "send `upload: [key]` (Sync to Cloud) and/or `use_cloud: [key]` (Use Cloud's)",
        ));
    }
    if let Some(k) = b.upload.iter().find(|k| b.use_cloud.contains(k)) {
        return Err(ApiError::bad_request(
            "two_answers",
            format!("`{k}` is in both `upload` and `use_cloud`: pick one"),
        ));
    }
    if b.upload.len() + b.use_cloud.len() > MAX_CHANGES {
        return Err(ApiError::bad_request(
            "batch_too_large",
            format!("answer at most {MAX_CHANGES} keys at once"),
        ));
    }
    let now = state.now();
    let (acct, mid) = (p.account_id.clone(), id.clone());
    let body = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            ensure_machine(&tx, &acct, &mid)?;
            let answers = b
                .upload
                .iter()
                .map(|k| (k, "upload", Some(scope.as_str())))
                .chain(b.use_cloud.iter().map(|k| (k, "use_cloud", None)));
            for (key, answer, scope) in answers {
                let n = tx.execute(
                    "UPDATE machine_local_changes SET answer = ?3, scope = ?4, answered_at = ?5
                     WHERE machine_id = ?1 AND key = ?2",
                    params![mid, key, answer, scope, now],
                )?;
                if n == 0 {
                    return Err(ApiError::new(
                        axum::http::StatusCode::NOT_FOUND,
                        "no_such_change",
                        format!("`{key}` is not a local change on this machine: GET /machines/{mid}/changes lists them"),
                    ));
                }
            }
            let out = pending(&tx, &acct, &mid)?;
            tx.commit()?;
            Ok(out)
        })
        .await?;
    hint_config(&state, p.account_id, Some(id)).await;
    Ok(Json(body))
}

#[derive(Deserialize)]
pub struct Upload {
    /// Dotted key → its value (JSON for the TOML value); `null` removes the
    /// key from Cloud (a change of kind `removed`).
    keys: BTreeMap<String, Value>,
}

/// `POST /node/config/upload` (node token): the values of the keys the person
/// answered **Sync to Cloud**, and only those. Secrets are sealed in the
/// vault; the account layer (or the machine's, when the person picked "this
/// machine only") is written; the answered changes are cleared; every node
/// it reaches is hinted. One audit row, key names only.
pub async fn upload(
    State(state): State<AppState>,
    node: NodeAuth,
    Json(b): Json<Upload>,
) -> ApiResult<Json<Value>> {
    if b.keys.is_empty() {
        return Err(ApiError::bad_request(
            "empty_upload",
            "send `keys: {\"<dotted key>\": <value>}` for the keys answered Sync to Cloud",
        ));
    }
    if b.keys.len() > MAX_CHANGES {
        return Err(ApiError::bad_request(
            "batch_too_large",
            format!("upload at most {MAX_CHANGES} keys at once"),
        ));
    }
    let now = state.now();
    let vault = state.vault.clone();
    let (acct, mid) = (node.account_id.clone(), node.machine_id.clone());
    let keys: Vec<String> = b.keys.keys().cloned().collect();
    let account_wide = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let mut account_wide = false;
            let mut secret_keys = Vec::new();
            let mut layers = Vec::new();
            let mut written: BTreeMap<String, (Vec<String>, Vec<String>)> = BTreeMap::new();
            let by = By::machine("hand", &mid);
            for (key, value) in &b.keys {
                let row: Option<(Option<String>, Option<String>, bool)> = tx
                    .query_row(
                        "SELECT answer, scope, secret FROM machine_local_changes WHERE machine_id = ?1 AND key = ?2",
                        params![mid, key],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()?;
                let Some((_, scope, secret)) = row.filter(|r| r.0.as_deref() == Some("upload")) else {
                    return Err(ApiError::conflict(
                        "not_answered",
                        format!("`{key}` was not answered Sync to Cloud: the person answers it in Cloud first (keys leave a machine only on their confirm)"),
                    ));
                };
                let machine_only = scope.as_deref() == Some("machine");
                let layer = if machine_only { mid.clone() } else { USER_LAYER.to_string() };
                account_wide |= !machine_only;
                let entry = written.entry(layer.clone()).or_default();
                if value.is_null() {
                    remove_one(&tx, &acct, &layer, key, &by, now)?;
                    entry.1.push(key.clone());
                } else {
                    let secret = secret || is_secret_name(key);
                    let put = PutKey { key: key.clone(), value: value.clone(), secret: Some(secret) };
                    put_one(&tx, &vault, &acct, &layer, &put, &by, now).map_err(|e| config::about(key, e))?;
                    if secret {
                        secret_keys.push(key.clone());
                    }
                    entry.0.push(key.clone());
                }
                // The account's value now is this machine's: its own machine
                // layer no longer holds a different one over it.
                if !machine_only {
                    remove_one(&tx, &acct, &mid, key, &by, now)?;
                }
                if !layers.contains(&layer) {
                    layers.push(layer);
                }
                tx.execute(
                    "DELETE FROM machine_local_changes WHERE machine_id = ?1 AND key = ?2",
                    params![mid, key],
                )?;
            }
            for (layer, (put, deleted)) in &written {
                let put: Vec<&str> = put.iter().map(String::as_str).collect();
                first_provider_is_default(&tx, &vault, &acct, layer, &put, deleted, &by, now)?;
            }
            let names: Vec<&str> = b.keys.keys().map(String::as_str).collect();
            crate::events::config(&tx, &acct, &names, (!account_wide).then_some(mid.as_str()), now)?;
            let layers: Vec<&str> = layers
                .iter()
                .map(|l| if l == USER_LAYER { "account" } else { "machine" })
                .collect();
            tx.execute(
                "INSERT INTO config_uploads (id, account_id, machine_id, uploaded_at, key_count, secret_keys, layers)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![new_id(), acct, mid, now, b.keys.len() as i64,
                        serde_json::to_string(&secret_keys)?, serde_json::to_string(&layers)?],
            )?;
            tx.commit()?;
            Ok(account_wide)
        })
        .await?;
    let reach = (!account_wide).then(|| node.machine_id.clone());
    // Account-wide reaches every machine, this one included.
    hint_config(&state, node.account_id.clone(), reach).await;
    Ok(Json(json!({ "uploaded": keys })))
}

/// The upload audit, for `GET /config/deliveries`.
pub fn uploads(conn: &Connection, account_id: &str) -> rusqlite::Result<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT u.id, u.machine_id, m.name, u.uploaded_at, u.key_count, u.secret_keys, u.layers
         FROM config_uploads u LEFT JOIN machines m ON m.id = u.machine_id
         WHERE u.account_id = ?1 ORDER BY u.uploaded_at DESC LIMIT 200",
    )?;
    st.query_map([account_id], |r| {
        let secret_keys: String = r.get(5)?;
        let layers: String = r.get(6)?;
        Ok(json!({
            "id": r.get::<_, String>(0)?,
            "machine_id": r.get::<_, String>(1)?,
            "machine_name": r.get::<_, Option<String>>(2)?,
            "uploaded_at": r.get::<_, i64>(3)?,
            "key_count": r.get::<_, i64>(4)?,
            "secret_keys": serde_json::from_str::<Value>(&secret_keys).unwrap_or(json!([])),
            "layers": serde_json::from_str::<Value>(&layers).unwrap_or(json!([])),
        }))
    })?
    .collect()
}

#[derive(Deserialize)]
pub struct PushChange {
    key: String,
    /// The key's value (JSON for its TOML value); `null` deletes it.
    value: Value,
    /// `hand`, `flow` or `join`.
    #[serde(default = "hand")]
    origin: String,
    /// When the node saw the change (unix seconds); kept for the log only:
    /// Cloud's order is the order it receives writes (decision 0022 §2).
    #[serde(default)]
    #[allow(dead_code)]
    seen_at: Option<i64>,
}

#[derive(Deserialize)]
pub struct Push {
    changes: Vec<PushChange>,
}

/// `POST /node/config/push {changes: [{key, value, origin, seen_at}]}` →
/// `{applied: [key], skipped: [{key, error, message}], version}` (decision
/// 0022): last write wins, in the order Cloud receives them. Each key is
/// written to the layer it lives in for this machine (its machine layer if
/// set there, else the account's); `null` deletes it there; a secret is
/// sealed. Joining was the person's consent for these keys to leave the
/// machine. A key that cannot sync is skipped (named, with why), never the
/// whole push. Every machine the writes reach is hinted.
pub async fn push(
    State(state): State<AppState>,
    node: NodeAuth,
    Json(b): Json<Push>,
) -> ApiResult<Json<Value>> {
    if b.changes.len() > MAX_CHANGES {
        return Err(ApiError::bad_request(
            "batch_too_large",
            format!("push at most {MAX_CHANGES} changes at once"),
        ));
    }
    let now = state.now();
    let vault = state.vault.clone();
    let (acct, mid) = (node.account_id.clone(), node.machine_id.clone());
    let (applied, skipped, version, account_wide) = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let mut applied: Vec<String> = Vec::new();
            let mut skipped: Vec<Value> = Vec::new();
            let mut account_wide = false;
            let mut written: BTreeMap<String, (Vec<String>, Vec<String>)> = BTreeMap::new();
            for ch in &b.changes {
                let check = validate_key(&ch.key).and_then(|()| {
                    if CLOUD_ONLY
                        .iter()
                        .any(|s| ch.key.split('.').next() == Some(*s))
                    {
                        return Err(ApiError::bad_request(
                            "cloud_only",
                            format!("`{}` is a Cloud setting, not a machine's", ch.key),
                        ));
                    }
                    if !matches!(ch.origin.as_str(), "hand" | "flow" | "join") {
                        return Err(ApiError::bad_request(
                            "bad_origin",
                            format!(
                                "origin `{}` of `{}` is unknown: use hand, flow or join",
                                ch.origin, ch.key
                            ),
                        ));
                    }
                    Ok(())
                });
                if let Err(e) = check {
                    skipped.push(json!({ "key": ch.key, "error": e.code, "message": e.message }));
                    continue;
                }
                let own = load_key(&tx, &acct, &mid, &ch.key)?;
                let layer = if own.is_some() {
                    mid.clone()
                } else {
                    USER_LAYER.to_string()
                };
                let by = By::machine(&ch.origin, &mid);
                let entry = written.entry(layer.clone()).or_default();
                if ch.value.is_null() {
                    remove_one(&tx, &acct, &layer, &ch.key, &by, now)?;
                    entry.1.push(ch.key.clone());
                } else {
                    let was_secret = own
                        .as_ref()
                        .map(|r| r.secret)
                        .or(load_key(&tx, &acct, USER_LAYER, &ch.key)?.map(|r| r.secret))
                        .unwrap_or(false);
                    let put = PutKey {
                        key: ch.key.clone(),
                        value: ch.value.clone(),
                        secret: Some(was_secret || is_secret_name(&ch.key)),
                    };
                    if let Err(e) = put_one(&tx, &vault, &acct, &layer, &put, &by, now) {
                        skipped
                            .push(json!({ "key": ch.key, "error": e.code, "message": e.message }));
                        continue;
                    }
                    entry.0.push(ch.key.clone());
                }
                account_wide |= layer == USER_LAYER;
                // The change is the machine's write now: the old answers go.
                tx.execute(
                    "DELETE FROM machine_local_changes WHERE machine_id = ?1 AND key = ?2",
                    params![mid, ch.key],
                )?;
                applied.push(ch.key.clone());
            }
            let by = By::machine("flow", &mid);
            for (layer, (put, deleted)) in &written {
                let put: Vec<&str> = put.iter().map(String::as_str).collect();
                first_provider_is_default(&tx, &vault, &acct, layer, &put, deleted, &by, now)?;
            }
            let names: Vec<&str> = applied.iter().map(String::as_str).collect();
            crate::events::config(
                &tx,
                &acct,
                &names,
                (!account_wide).then_some(mid.as_str()),
                now,
            )?;
            let version: i64 = tx
                .query_row(
                    "SELECT config_version FROM accounts WHERE id = ?1",
                    [&acct],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(0);
            tx.commit()?;
            Ok((applied, skipped, version, account_wide))
        })
        .await?;
    if !applied.is_empty() {
        let reach = (!account_wide).then(|| node.machine_id.clone());
        hint_config(&state, node.account_id.clone(), reach).await;
    }
    Ok(Json(
        json!({ "applied": applied, "skipped": skipped, "version": version }),
    ))
}
