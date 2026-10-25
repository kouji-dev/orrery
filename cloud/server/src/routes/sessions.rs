//! Sessions kept in Cloud (platform decision 0013, plan 12 step 2).
//!
//! A joined node replicates each session's log here over its own HTTPS
//! channel; any screen of the account reads it back, the machine online or
//! not. The wire is written down in `docs/plans/12-sessions-in-cloud-and-handoff.md`
//! ("Wire") and `cloud/server/README.md`.
//!
//! - **Lease** (`POST /node/sessions/:id/lease`): one writer per session,
//!   changed only by compare-and-swap in one transaction, expiry on Cloud's
//!   clock, `epoch` the fencing token.
//! - **Entries** (`POST /node/sessions/:id/entries`): strict `seq` order,
//!   upsert on `(session, seq)` with a hash check; a stale epoch is 409
//!   `stale_epoch` (or kept under a fork with `fork: true`), a gap is 409
//!   `gap` with `expected`.
//! - **Blobs** (`PUT /node/sessions/:id/blobs/:hash`): before the entry that
//!   names them.
//! - **Reads** (person): `GET /sessions/kept`, `GET /sessions/:id/log`,
//!   `GET /sessions/:id/blobs/:hash`; `DELETE /sessions/:id`.
//!
//! Content is sealed with the account's session key ([`session_key`]), which
//! is separate from the vault's and wrapped by the master key: server-side
//! encryption, so the web and phone can draw a session.

use crate::sql::{Connection, Transaction};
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
use crate::crypto::{Vault, VaultError};
use crate::error::{ApiError, ApiResult};

/// The lease TTL a node may ask for, seconds.
pub const TTL_RANGE: std::ops::RangeInclusive<i64> = 10..=600;
/// Entries in one push.
pub const MAX_BATCH: usize = 500;
/// Entries in one page of `GET /sessions/:id/log`.
pub const PAGE_MAX: i64 = 1000;
const PAGE_DEFAULT: i64 = 200;
/// The config key (account's user layer) that bounds how long a session is kept.
pub const RETENTION_KEY: &str = "cloud.retention.days";

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A conflict that carries fields beside `error` and `message`.
fn conflict(code: &str, message: String, extra: Value) -> Response {
    let mut body = json!({ "error": code, "message": message });
    if let (Some(b), Some(e)) = (body.as_object_mut(), extra.as_object()) {
        b.extend(e.clone());
    }
    (StatusCode::CONFLICT, Json(body)).into_response()
}

fn deleted() -> Response {
    (
        StatusCode::GONE,
        Json(json!({
            "error": "session_deleted",
            "message": "this session was deleted in Cloud; stop replicating it",
        })),
    )
        .into_response()
}

fn check_id(id: &str, what: &'static str) -> ApiResult<()> {
    let ok = !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(())
    } else {
        Err(ApiError::bad_request(
            what,
            "an id is 1 to 128 of [A-Za-z0-9._-]",
        ))
    }
}

/// HKDF salt and AAD of the session key: never the vault's (`account_id` alone).
fn key_scope(account: &str) -> String {
    format!("sessions:{account}")
}

/// The account's session key, made on first use.
///
/// # Errors
///
/// A database error, or a key that does not open under the master key.
pub fn session_key(
    conn: &Connection,
    vault: &Vault,
    account: &str,
    now: i64,
) -> ApiResult<[u8; 32]> {
    let scope = key_scope(account);
    let row: Option<(Vec<u8>, Vec<u8>)> = conn
        .query_row(
            "SELECT wrapped_key, nonce FROM session_keys WHERE account_id = ?1",
            [account],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((wrapped, nonce)) = row {
        return vault
            .unwrap_dek(&scope, &wrapped, &nonce)
            .map_err(|e| ApiError::internal(e.to_string()));
    }
    let dek = crate::crypto::random_bytes::<32>();
    let sealed = vault.wrap_dek(&scope, &dek);
    conn.execute(
        "INSERT INTO session_keys (account_id, wrapped_key, nonce, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![account, sealed.ciphertext, sealed.nonce.to_vec(), now],
    )?;
    Ok(dek)
}

/// Re-wrap every session key from `old` to `new` (`orrery-cloud rotate-key`).
///
/// # Errors
///
/// A key that does not open under `old` (nothing is written by the caller's
/// transaction), or a database error.
pub fn rewrap_keys(tx: &Transaction<'_>, old: &Vault, new: &Vault) -> Result<usize, String> {
    let rows: Vec<(String, Vec<u8>, Vec<u8>)> = {
        let mut st = tx
            .prepare("SELECT account_id, wrapped_key, nonce FROM session_keys")
            .map_err(|e| e.to_string())?;
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(|e| e.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?
    };
    for (account, wrapped, nonce) in &rows {
        let scope = key_scope(account);
        let dek = old.unwrap_dek(&scope, wrapped, nonce).map_err(|_| {
            format!("account {account}: its session key does not open under CLOUD_MASTER_KEY; nothing was changed")
        })?;
        let sealed = new.wrap_dek(&scope, &dek);
        tx.execute(
            "UPDATE session_keys SET wrapped_key = ?1, nonce = ?2 WHERE account_id = ?3",
            params![sealed.ciphertext, sealed.nonce.to_vec(), account],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(rows.len())
}

/// Accounts whose session key does not open under `vault` (start-up check).
///
/// # Errors
///
/// A database error.
pub fn bad_keys(conn: &Connection, vault: &Vault) -> Result<Vec<String>, String> {
    let mut st = conn
        .prepare("SELECT account_id, wrapped_key, nonce FROM session_keys")
        .map_err(|e| e.to_string())?;
    let rows: Vec<(String, Vec<u8>, Vec<u8>)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .filter(|(a, w, n)| vault.unwrap_dek(&key_scope(a), w, n).is_err())
        .map(|(a, _, _)| a)
        .collect())
}

fn entry_aad(account: &str, session: &str, fork: Option<(&str, i64)>, seq: i64) -> String {
    match fork {
        None => format!("{account}\u{0}{session}\u{0}{seq}"),
        Some((machine, epoch)) => {
            format!("{account}\u{0}{session}\u{0}fork\u{0}{machine}\u{0}{epoch}\u{0}{seq}")
        }
    }
}

fn blob_aad(account: &str, session: &str, hash: &str) -> String {
    format!("{account}\u{0}{session}\u{0}blob\u{0}{hash}")
}

fn tombstoned(conn: &Connection, account: &str, id: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM session_tombstones WHERE account_id = ?1 AND session_id = ?2)",
        params![account, id],
        |r| r.get(0),
    )
}

pub(crate) struct Lease {
    pub(crate) machine: String,
    pub(crate) epoch: i64,
    pub(crate) expires_at: i64,
}

pub(crate) fn lease_of(
    conn: &Connection,
    account: &str,
    id: &str,
) -> rusqlite::Result<Option<Lease>> {
    conn.query_row(
        "SELECT machine_id, epoch, expires_at FROM synced_sessions WHERE account_id = ?1 AND id = ?2",
        params![account, id],
        |r| {
            Ok(Lease {
                machine: r.get(0)?,
                epoch: r.get(1)?,
                expires_at: r.get(2)?,
            })
        },
    )
    .optional()
}

pub(crate) fn next_seq(conn: &Connection, account: &str, id: &str) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COALESCE(MAX(seq), 0) + 1 FROM session_entries WHERE account_id = ?1 AND session_id = ?2",
        params![account, id],
        |r| r.get(0),
    )
}

// ---------------------------------------------------------------- node

#[derive(Deserialize)]
pub struct LeaseBody {
    /// The epoch this machine last held; `null` the first time.
    pub epoch: Option<i64>,
    /// The node restarted: a held lease moves to a new epoch (clients drop
    /// their partial frames, decision 0013 §6).
    #[serde(default)]
    pub restart: bool,
    pub ttl_secs: i64,
    #[serde(default)]
    pub title: Option<String>,
}

/// `POST /node/sessions/:id/lease`: acquire or renew, by compare-and-swap.
pub async fn lease(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(id): Path<String>,
    Json(b): Json<LeaseBody>,
) -> ApiResult<Response> {
    check_id(&id, "bad_session")?;
    if !TTL_RANGE.contains(&b.ttl_secs) {
        return Err(ApiError::bad_request(
            "bad_ttl",
            format!(
                "ttl_secs is {} to {} seconds",
                TTL_RANGE.start(),
                TTL_RANGE.end()
            ),
        ));
    }
    let title = b.title.map(|t| t.chars().take(200).collect::<String>());
    let now = state.now();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let (acct, me) = (&node.account_id, &node.machine_id);
            if tombstoned(&tx, acct, &id)? {
                return Ok(deleted());
            }
            let expires = now + b.ttl_secs;
            let held = lease_of(&tx, acct, &id)?;
            let before = held.as_ref().map(|l| (l.machine.clone(), l.epoch));
            let epoch = match held {
                None => {
                    tx.execute(
                        "INSERT INTO synced_sessions (account_id, id, machine_id, epoch, expires_at, title, created_at, updated_at)
                         VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6, ?6)",
                        params![acct, id, me, expires, title, now],
                    )?;
                    1
                }
                // Renewal, expired or not: nobody else took it, so nobody else wrote.
                Some(l) if l.machine == *me && b.epoch == Some(l.epoch) => {
                    l.epoch + i64::from(b.restart)
                }
                // This machine again, without its last epoch (its outbox was
                // lost): a new epoch, so a stale push of its own is fenced.
                Some(l) if l.machine == *me => l.epoch + 1,
                Some(l) if b.epoch.is_some() => {
                    // Moved away by a handoff (decision 0014): not a fork.
                    if let Some(moved) = super::handoffs::moved_from(&tx, acct, &id, me, b.epoch)? {
                        return Ok(moved);
                    }
                    return Ok(conflict(
                        "stale_epoch",
                        format!(
                            "machine {} holds this session at epoch {}: keep this machine's writes as a fork (`fork: true`)",
                            l.machine, l.epoch
                        ),
                        json!({ "epoch": l.epoch, "machine_id": l.machine }),
                    ));
                }
                Some(l) if l.expires_at > now => {
                    return Ok(conflict(
                        "lease_held",
                        format!(
                            "machine {} holds this session for {} more seconds",
                            l.machine,
                            l.expires_at - now
                        ),
                        json!({ "machine_id": l.machine, "expires_at": l.expires_at }),
                    ));
                }
                Some(l) => l.epoch + 1,
            };
            tx.execute(
                "UPDATE synced_sessions SET machine_id = ?3, epoch = ?4, expires_at = ?5,
                   title = COALESCE(?6, title), updated_at = ?7
                 WHERE account_id = ?1 AND id = ?2",
                params![acct, id, me, epoch, expires, title, now],
            )?;
            let next = next_seq(&tx, acct, &id)?;
            // A renewal is no news; a new holder or a new epoch is (decision 0024).
            if before.as_ref() != Some(&(me.clone(), epoch)) {
                crate::events::lease(&tx, acct, &id, me, epoch, None, now)?;
            }
            tx.commit()?;
            Ok(Json(json!({
                "session_id": id, "machine_id": me, "epoch": epoch,
                "expires_at": expires, "next_seq": next,
            }))
            .into_response())
        })
        .await
}

#[derive(Deserialize)]
pub struct EntryIn {
    pub seq: i64,
    pub kind: String,
    pub key: String,
    /// SHA-256 (hex) of `body`.
    pub hash: String,
    /// The entry as JSON text, exactly as the node stores it.
    pub body: String,
    /// Blobs this entry references; each must be uploaded first.
    #[serde(default)]
    pub blobs: Vec<String>,
}

#[derive(Deserialize)]
pub struct EntriesBody {
    pub epoch: i64,
    /// Keep these under this machine's fork (it lost the lease) instead of the log.
    #[serde(default)]
    pub fork: bool,
    pub entries: Vec<EntryIn>,
}

fn check_batch(b: &EntriesBody) -> ApiResult<()> {
    if b.entries.is_empty() || b.entries.len() > MAX_BATCH {
        return Err(ApiError::bad_request(
            "bad_batch",
            format!("send 1 to {MAX_BATCH} entries"),
        ));
    }
    for (i, e) in b.entries.iter().enumerate() {
        if e.seq < 1 || (i > 0 && e.seq != b.entries[i - 1].seq + 1) {
            return Err(ApiError::bad_request(
                "bad_batch",
                "entries are in strict seq order, one-based, with no gap inside a batch",
            ));
        }
        if e.kind.is_empty() || e.kind.len() > 64 || e.key.is_empty() || e.key.len() > 256 {
            return Err(ApiError::bad_request(
                "bad_entry",
                format!("entry {}: kind is 1-64 bytes, key 1-256", e.seq),
            ));
        }
        if hex(e.body.as_bytes()) != e.hash.to_ascii_lowercase() {
            return Err(ApiError::bad_request(
                "hash_mismatch",
                format!("entry {}: hash is not the SHA-256 of body", e.seq),
            ));
        }
    }
    Ok(())
}

/// `POST /node/sessions/:id/entries`: a batch in strict order.
pub async fn entries(
    State(state): State<AppState>,
    node: NodeAuth,
    Path(id): Path<String>,
    Json(b): Json<EntriesBody>,
) -> ApiResult<Response> {
    check_id(&id, "bad_session")?;
    check_batch(&b)?;
    let now = state.now();
    let vault = state.vault.clone();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let (acct, me) = (&node.account_id, &node.machine_id);
            if tombstoned(&tx, acct, &id)? {
                return Ok(deleted());
            }
            let Some(lease) = lease_of(&tx, acct, &id)? else {
                return Ok(conflict(
                    "no_lease",
                    "take the lease first: POST /api/v1/node/sessions/:id/lease".into(),
                    json!({}),
                ));
            };
            if !b.fork && (lease.machine != *me || lease.epoch != b.epoch) {
                return Ok(conflict(
                    "stale_epoch",
                    format!(
                        "machine {} holds this session at epoch {}: push these as a fork (`fork: true`)",
                        lease.machine, lease.epoch
                    ),
                    json!({ "epoch": lease.epoch, "machine_id": lease.machine }),
                ));
            }
            let dek = session_key(&tx, &vault, acct, now)?;
            let fork = b.fork.then_some((me.as_str(), b.epoch));
            // Both tables take the same four leading parameters; the log's
            // statements ignore ?3/?4 (`?3 = ?3`) so one `params!` fits both.
            let (existing_sql, insert_sql, expected_sql) = if b.fork {
                (
                    "SELECT hash FROM session_forks WHERE account_id = ?1 AND session_id = ?2 AND machine_id = ?3 AND epoch = ?4 AND seq = ?5",
                    "INSERT INTO session_forks (account_id, session_id, machine_id, epoch, seq, kind, key, hash, ciphertext, nonce, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    "SELECT MAX(seq) + 1 FROM session_forks WHERE account_id = ?1 AND session_id = ?2 AND machine_id = ?3 AND epoch = ?4",
                )
            } else {
                (
                    "SELECT hash FROM session_entries WHERE account_id = ?1 AND session_id = ?2 AND ?3 = ?3 AND ?4 = ?4 AND seq = ?5",
                    "INSERT INTO session_entries (account_id, session_id, epoch, seq, kind, key, hash, ciphertext, nonce, at)
                     VALUES (?1, ?2, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    "SELECT COALESCE(MAX(seq), 0) + 1 FROM session_entries WHERE account_id = ?1 AND session_id = ?2 AND ?3 = ?3 AND ?4 = ?4",
                )
            };
            // A fork's first push starts wherever this machine's unsynced work does.
            let mut expected: i64 = tx
                .query_row(expected_sql, params![acct, id, me, b.epoch], |r| r.get::<_, Option<i64>>(0))?
                .unwrap_or(b.entries[0].seq);
            let mut stored = 0;
            for e in &b.entries {
                if e.seq < expected {
                    let held: Option<String> = tx
                        .query_row(existing_sql, params![acct, id, me, b.epoch, e.seq], |r| r.get(0))
                        .optional()?;
                    if held.as_deref() != Some(e.hash.to_ascii_lowercase().as_str()) {
                        return Ok(conflict(
                            "hash_mismatch",
                            format!("entry {} is already stored with other content; nothing in this batch was stored", e.seq),
                            json!({ "seq": e.seq }),
                        ));
                    }
                    continue;
                }
                if e.seq > expected {
                    return Ok(conflict(
                        "gap",
                        format!("expected={expected}: resend from entry {expected}"),
                        json!({ "expected": expected }),
                    ));
                }
                for h in &e.blobs {
                    let have: bool = tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM session_blobs WHERE account_id = ?1 AND session_id = ?2 AND hash = ?3)",
                        params![acct, id, h],
                        |r| r.get(0),
                    )?;
                    if !have {
                        return Ok(conflict(
                            "missing_blob",
                            format!("entry {} names blob {h}: PUT it first; nothing in this batch was stored", e.seq),
                            json!({ "hash": h, "seq": e.seq }),
                        ));
                    }
                }
                let sealed = Vault::seal(&dek, &entry_aad(acct, &id, fork, e.seq), e.body.as_bytes());
                tx.execute(
                    insert_sql,
                    params![
                        acct, id, me, b.epoch, e.seq, e.kind, e.key, e.hash.to_ascii_lowercase(),
                        sealed.ciphertext, sealed.nonce.to_vec(), now
                    ],
                )?;
                expected += 1;
                stored += 1;
            }
            tx.execute(
                "UPDATE synced_sessions SET updated_at = ?3 WHERE account_id = ?1 AND id = ?2",
                params![acct, id, now],
            )?;
            tx.commit()?;
            Ok(Json(json!({ "stored": stored, "next_seq": expected, "fork": b.fork })).into_response())
        })
        .await
}

/// Give back, in a log `read_log` made, each shortened row's whole one: the
/// blob its body names (`whole_blob`, a row too big for a push). What a
/// node reads to take a session over; a person's read keeps the short rows.
///
/// # Errors
///
/// A database error, or a blob that does not open.
pub fn whole_rows(
    c: &Connection,
    vault: &Vault,
    acct: &str,
    id: &str,
    log: &mut Value,
    now: i64,
) -> ApiResult<()> {
    let Some(entries) = log["entries"].as_array_mut() else {
        return Ok(());
    };
    for e in entries {
        let Some(hash) = e["body"]["whole_blob"].as_str().map(str::to_owned) else {
            continue;
        };
        let row: Option<(Vec<u8>, Vec<u8>)> = c
            .query_row(
                "SELECT ciphertext, nonce FROM session_blobs WHERE account_id = ?1 AND session_id = ?2 AND hash = ?3",
                params![acct, id, hash],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        // Gone (deleted with nothing else): the short row stands, saying so.
        let Some((ct, nonce)) = row else { continue };
        let dek = session_key(c, vault, acct, now)?;
        let plain = Vault::open(&dek, &blob_aad(acct, id, &hash), &ct, &nonce)
            .map_err(|e| ApiError::internal(format!("session {id} blob {hash}: {e}")))?;
        if let Ok(whole) = serde_json::from_slice::<Value>(&plain) {
            e["body"] = whole;
        }
    }
    Ok(())
}

/// `PUT /node/sessions/:id/blobs/:hash`: the bytes, whose SHA-256 is `hash`.
pub async fn put_blob(
    State(state): State<AppState>,
    node: NodeAuth,
    Path((id, hash)): Path<(String, String)>,
    body: Bytes,
) -> ApiResult<Response> {
    check_id(&id, "bad_session")?;
    let hash = hash.to_ascii_lowercase();
    if hex(&body) != hash {
        return Err(ApiError::bad_request(
            "hash_mismatch",
            "the path's hash is not the SHA-256 of the body",
        ));
    }
    let now = state.now();
    let vault = state.vault.clone();
    state
        .db
        .call(move |c| {
            let acct = &node.account_id;
            if tombstoned(c, acct, &id)? {
                return Ok(deleted());
            }
            if lease_of(c, acct, &id)?.is_none() {
                return Ok(conflict(
                    "no_lease",
                    "take the lease first: POST /api/v1/node/sessions/:id/lease".into(),
                    json!({}),
                ));
            }
            let dek = session_key(c, &vault, acct, now)?;
            let sealed = Vault::seal(&dek, &blob_aad(acct, &id, &hash), &body);
            c.execute(
                "INSERT INTO session_blobs (account_id, session_id, hash, size, ciphertext, nonce, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT DO NOTHING",
                params![acct, id, hash, body.len() as i64, sealed.ciphertext, sealed.nonce.to_vec(), now],
            )?;
            Ok(StatusCode::NO_CONTENT.into_response())
        })
        .await
}

// ---------------------------------------------------------------- people

/// A machine's name, its presence, and when Cloud last heard from it.
type Named = (String, &'static str, Option<i64>);

fn machine_names(
    conn: &Connection,
    account: &str,
    now: i64,
) -> rusqlite::Result<std::collections::HashMap<String, Named>> {
    let mut st = conn.prepare(
        "SELECT id, name, last_seen_at, relay_online, relay_at FROM machines WHERE account_id = ?1",
    )?;
    let rows = st.query_map([account], |r| {
        let (id, name): (String, String) = (r.get(0)?, r.get(1)?);
        let (seen, at): (Option<i64>, Option<i64>) = (r.get(2)?, r.get(4)?);
        let p = super::machines::presence(
            now,
            seen,
            r.get::<_, Option<i64>>(3)?.map(|v| v != 0),
            at,
            false,
        );
        // The last time Cloud heard from it: "offline since …".
        Ok((id, (name, p, seen.max(at))))
    })?;
    rows.collect()
}

/// `GET /sessions/kept`: every session Cloud keeps for the account, with its
/// machine's presence (an offline one is listed too) and its forks.
pub async fn list(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            let acct = &p.account_id;
            let names = machine_names(c, acct, now)?;
            let name = |m: &str| names.get(m).map_or_else(|| m.to_owned(), |(n, _, _)| n.clone());
            let mut forks: std::collections::HashMap<String, Vec<Value>> = Default::default();
            {
                let mut st = c.prepare(
                    "SELECT session_id, machine_id, epoch, COUNT(*), MIN(seq), MAX(at) FROM session_forks
                     WHERE account_id = ?1 GROUP BY session_id, machine_id, epoch ORDER BY MIN(at)",
                )?;
                let rows = st.query_map([acct], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?, r.get::<_, i64>(5)?))
                })?;
                for row in rows {
                    let (s, m, epoch, n, from, at) = row?;
                    let label = format!("unsynced work from {}", name(&m));
                    forks.entry(s).or_default().push(json!({
                        "machine_id": m, "machine_name": name(&m), "epoch": epoch,
                        "entries": n, "from_seq": from, "updated_at": at, "label": label,
                        "fork": format!("{m},{epoch}"),
                    }));
                }
            }
            let mut st = c.prepare(
                "SELECT s.id, s.machine_id, s.epoch, s.expires_at, s.title, s.created_at, s.updated_at,
                        (SELECT COUNT(*) FROM session_entries e WHERE e.account_id = s.account_id AND e.session_id = s.id),
                        (SELECT e.epoch FROM session_entries e WHERE e.account_id = s.account_id AND e.session_id = s.id ORDER BY e.seq DESC LIMIT 1),
                        (SELECT MAX(e.seq) FROM session_entries e WHERE e.account_id = s.account_id AND e.session_id = s.id),
                        (SELECT m.unsynced FROM machine_sessions m WHERE m.machine_id = s.machine_id AND m.session_id = s.id)
                 FROM synced_sessions s WHERE s.account_id = ?1 ORDER BY s.updated_at DESC",
            )?;
            let rows = st.query_map([acct], |r| {
                Ok((
                    r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?,
                    r.get::<_, Option<String>>(4)?, r.get::<_, i64>(5)?, r.get::<_, i64>(6)?, r.get::<_, i64>(7)?,
                    r.get::<_, Option<i64>>(8)?, r.get::<_, Option<i64>>(9)?, r.get::<_, Option<i64>>(10)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (id, m, epoch, expires, title, created, updated, n, last_epoch, last_seq, unsynced) = row?;
                let presence = names.get(&m).map_or("removed", |(_, p, _)| p);
                let offline_since = names.get(&m).filter(|(_, p, _)| *p == "offline").and_then(|(_, _, at)| *at);
                out.push(json!({
                    "id": id, "machine_id": m, "machine_name": name(&m), "presence": presence,
                    "epoch": epoch, "lease": if expires > now { "held" } else { "expired" },
                    "expires_at": expires, "title": title, "entries": n,
                    "last": last_seq.map(|s| json!({ "epoch": last_epoch, "seq": s })),
                    "created_at": created, "updated_at": updated,
                    // While its machine is offline: since when, and what its
                    // last heartbeat said was still only on it.
                    "offline_since": offline_since, "unsynced": unsynced.filter(|n| *n > 0),
                    "forks": forks.remove(&id).unwrap_or_default(),
                }));
            }
            Ok(Json(json!({ "sessions": out })))
        })
        .await
}

#[derive(Deserialize)]
pub struct LogQuery {
    /// `<epoch>,<seq>`: entries after this cursor.
    pub after: Option<String>,
    pub limit: Option<i64>,
    /// `<machine_id>,<epoch>`: read that fork instead of the log.
    pub fork: Option<String>,
}

fn pair(v: &str, what: &'static str) -> ApiResult<(String, i64)> {
    v.split_once(',')
        .and_then(|(a, b)| Some((a.trim().to_owned(), b.trim().parse().ok()?)))
        .ok_or_else(|| {
            ApiError::bad_request(what, format!("`{what}` is two values joined by a comma"))
        })
}

/// `GET /sessions/:id/log`: the kept log, decrypted, a page at a time.
pub async fn log(
    State(state): State<AppState>,
    User(p): User,
    // Named `machine` for the router: `/sessions/:machine/:session/…` shares the segment.
    Path(id): Path<String>,
    Query(q): Query<LogQuery>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    let vault = state.vault.clone();
    state
        .db
        .call(move |c| read_log(c, &vault, &p.account_id, &id, &q, now).map(Json))
        .await
}

/// One page of a kept log, decrypted: what `GET /sessions/:id/log` answers,
/// and what a handoff's target reads (`GET /node/sessions/:id/log`).
///
/// # Errors
///
/// A malformed cursor, a session not on the account, a database error.
pub fn read_log(
    c: &Connection,
    vault: &Vault,
    acct: &str,
    id: &str,
    q: &LogQuery,
    now: i64,
) -> ApiResult<Value> {
    let (after_epoch, after_seq) = match &q.after {
        Some(a) => {
            let (e, s) = pair(a, "after")?;
            (
                e.parse::<i64>()
                    .map_err(|_| ApiError::bad_request("after", "`after` is `<epoch>,<seq>`"))?,
                s,
            )
        }
        None => (0, 0),
    };
    let fork = q.fork.as_deref().map(|f| pair(f, "fork")).transpose()?;
    let limit = q.limit.unwrap_or(PAGE_DEFAULT).clamp(1, PAGE_MAX);
    let Some(lease) = lease_of(c, acct, id)? else {
        return Err(ApiError::not_found("session"));
    };
    let dek = session_key(c, vault, acct, now)?;
    type Row = (i64, i64, String, String, String, Vec<u8>, Vec<u8>, i64);
    let map = |r: &crate::sql::Row<'_>| -> rusqlite::Result<Row> {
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
    };
    let rows: Vec<Row> = match &fork {
        None => c
            .prepare(
                "SELECT epoch, seq, kind, key, hash, ciphertext, nonce, at FROM session_entries
                 WHERE account_id = ?1 AND session_id = ?2 AND (epoch > ?3 OR (epoch = ?3 AND seq > ?4))
                 ORDER BY seq LIMIT ?5",
            )?
            .query_map(params![acct, id, after_epoch, after_seq, limit + 1], map)?
            .collect::<rusqlite::Result<_>>()?,
        Some((m, e)) => c
            .prepare(
                "SELECT epoch, seq, kind, key, hash, ciphertext, nonce, at FROM session_forks
                 WHERE account_id = ?1 AND session_id = ?2 AND machine_id = ?3 AND epoch = ?4 AND seq > ?5
                 ORDER BY seq LIMIT ?6",
            )?
            .query_map(params![acct, id, m, e, after_seq, limit + 1], map)?
            .collect::<rusqlite::Result<_>>()?,
    };
    let more = rows.len() as i64 > limit;
    let mut entries = Vec::new();
    for (epoch, seq, kind, key, hash, ct, nonce, at) in rows.into_iter().take(limit as usize) {
        let aad = entry_aad(acct, id, fork.as_ref().map(|(m, e)| (m.as_str(), *e)), seq);
        let plain = Vault::open(&dek, &aad, &ct, &nonce).map_err(|e: VaultError| {
            ApiError::internal(format!("session {id} entry {seq}: {e}"))
        })?;
        let text = String::from_utf8_lossy(&plain).into_owned();
        let body = serde_json::from_str::<Value>(&text).unwrap_or(Value::String(text));
        entries.push(json!({
            "epoch": epoch, "seq": seq, "kind": kind, "key": key, "hash": hash, "at": at, "body": body,
        }));
    }
    let next = if more {
        entries
            .last()
            .map(|e| json!({ "epoch": e["epoch"], "seq": e["seq"] }))
    } else {
        None
    };
    Ok(json!({
        "session_id": id, "machine_id": lease.machine, "epoch": lease.epoch,
        "lease": if lease.expires_at > now { "held" } else { "expired" },
        "fork": q.fork, "entries": entries, "next": next,
    }))
}

/// `GET /sessions/:id/blobs/:hash`: the bytes.
pub async fn get_blob(
    State(state): State<AppState>,
    User(p): User,
    Path((id, hash)): Path<(String, String)>,
) -> ApiResult<Response> {
    let now = state.now();
    let vault = state.vault.clone();
    state
        .db
        .call(move |c| {
            let acct = &p.account_id;
            let row: Option<(Vec<u8>, Vec<u8>)> = c
                .query_row(
                    "SELECT ciphertext, nonce FROM session_blobs WHERE account_id = ?1 AND session_id = ?2 AND hash = ?3",
                    params![acct, id, hash],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((ct, nonce)) = row else {
                return Err(ApiError::not_found("blob"));
            };
            let dek = session_key(c, &vault, acct, now)?;
            let plain = Vault::open(&dek, &blob_aad(acct, &id, &hash), &ct, &nonce)
                .map_err(|e| ApiError::internal(e.to_string()))?;
            Ok(([(header::CONTENT_TYPE, "application/octet-stream")], plain).into_response())
        })
        .await
}

/// Delete one kept session: its rows go, and a tombstone stops its node.
pub fn delete_session(
    conn: &mut Connection,
    account: &str,
    id: &str,
    now: i64,
) -> rusqlite::Result<bool> {
    let tx = conn.transaction()?;
    let n = tx.execute(
        "DELETE FROM synced_sessions WHERE account_id = ?1 AND id = ?2",
        params![account, id],
    )?;
    if n > 0 {
        crate::events::session(&tx, account, id, None, "deleted", now)?;
    }
    tx.execute(
        "INSERT INTO session_tombstones (account_id, session_id, deleted_at) VALUES (?1, ?2, ?3)
         ON CONFLICT DO NOTHING",
        params![account, id, now],
    )?;
    tx.commit()?;
    Ok(n > 0)
}

/// `DELETE /sessions/:id`.
pub async fn remove(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let now = state.now();
    let found = state
        .db
        .call(move |c| Ok(delete_session(c, &p.account_id, &id, now)?))
        .await?;
    if found {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("session"))
    }
}

/// The retention sweep: per account, sessions untouched for longer than its
/// `cloud.retention.days` (user layer; unset keeps them) are deleted.
/// Returns how many.
///
/// # Errors
///
/// A database error.
pub fn sweep(conn: &mut Connection, now: i64) -> rusqlite::Result<usize> {
    let due: Vec<(String, String)> = {
        let mut st = conn.prepare(
            "SELECT s.account_id, s.id FROM synced_sessions s JOIN config_keys k
               ON k.account_id = s.account_id AND k.layer = 'user' AND k.key = ?1
             WHERE CAST(json_extract(k.value, '$') AS INTEGER) > 0
               AND s.updated_at < ?2 - CAST(json_extract(k.value, '$') AS INTEGER) * 86400",
        )?;
        let rows = st.query_map(params![RETENTION_KEY, now], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for (account, id) in &due {
        delete_session(conn, account, id, now)?;
    }
    Ok(due.len())
}
