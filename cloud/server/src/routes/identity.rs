//! A machine has one identity (platform decisions 0023 §2, 0025, 0026; plan
//! 14 "Wire"): a Cloud id, proven by its node key, checked by its host's
//! fingerprint. Hosts group the machines of one computer or one instance.
//!
//! Every join (`POST /pair/start` for a node, `POST /instances/join`, `POST
//! /machines/join`) resolves the same way ([`resolve`]) and answers
//! `resolution`:
//!
//! - `same`: the key is enrolled already: that machine, a new node token;
//! - `took_over`: a new key from the home of a machine that is offline (a
//!   reinstall, a wiped home, a rebuilt instance): that machine, its key
//!   swapped and its old tokens revoked, when the join may take over (the
//!   person's tick on a pairing, a token issued with `take_over`, an
//!   instance's own home, or `CLOUD_DEV=1`);
//! - `new`: a new machine, on the host its fingerprint names (made on the
//!   first join), named `"<host name> (<suffix>)"` when the host has one already.
//!
//! The fingerprint is two hex SHA-256 the node computes (`host`: of its OS
//! machine id, `home`: of its node home's path); Cloud salts each with the
//! account before storing it ([`salt`]), so it never holds them as sent.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::{Scope, User, issue_token};
use crate::crypto::{new_token, sha256_hex};
use crate::error::{ApiError, ApiResult};
use crate::new_id;
use crate::sql::Connection;

/// What a second computer presenting an enrolled key is told.
pub const KEY_IN_USE: &str = "this key is in use on another computer; run `orrery node join --force` here to make it a new machine";
/// A join token lives this long (seconds).
pub const JOIN_TOKEN_TTL: i64 = 600;

/// `fingerprint: { host, home }`, as the node sends it.
#[derive(Deserialize, Clone, Debug)]
pub struct Fingerprint {
    pub host: String,
    pub home: String,
}

impl Fingerprint {
    /// Both parts are 64 hex characters (a SHA-256).
    pub fn check(&self) -> ApiResult<()> {
        let hex = |s: &str| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit());
        if hex(&self.host) && hex(&self.home) {
            Ok(())
        } else {
            Err(ApiError::bad_request(
                "bad_fingerprint",
                "`fingerprint` is `{host, home}`: each the hex SHA-256 the node computes (of the OS machine id, of the node home's path)",
            ))
        }
    }

    /// `(host, home)` as stored for `account`.
    pub fn salted(&self, account: &str) -> (String, String) {
        (
            salt(account, &self.host.to_ascii_lowercase()),
            salt(account, &self.home.to_ascii_lowercase()),
        )
    }
}

/// `sha256(account ‖ value)`. shortcut: the account id is the salt (unique
/// per account, never secret); a random per-account salt if one is ever needed.
pub fn salt(account: &str, value: &str) -> String {
    sha256_hex(&format!("{account}\u{0}{value}"))
}

/// 409 `key_in_use`.
pub fn key_in_use() -> ApiError {
    ApiError::conflict("key_in_use", KEY_IN_USE)
}

/// Whether the machine is online now (heartbeat fresh, relay not saying otherwise).
pub fn online(c: &Connection, now: i64, machine_id: &str) -> rusqlite::Result<bool> {
    let row: Option<(Option<i64>, Option<bool>, Option<i64>)> = c
        .query_row(
            "SELECT last_seen_at, relay_online, relay_at FROM machines WHERE id = ?1",
            [machine_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    Ok(
        row.is_some_and(|(l, ro, at)| {
            super::machines::presence(now, l, ro, at, false) != "offline"
        }),
    )
}

/// What a join asks for.
pub struct JoinReq<'a> {
    pub account: &'a str,
    /// `computer` or `instance`.
    pub kind: &'a str,
    pub public_key: &'a str,
    pub name: Option<&'a str>,
    pub os: Option<&'a str>,
    pub node_version: Option<&'a str>,
    /// An instance's size, in words.
    pub size: Option<&'a str>,
    /// Salted `(host, home)`.
    pub fp: Option<(String, String)>,
    pub take_over: bool,
    pub instance_id: Option<&'a str>,
    /// An instance machine's home (`default`, or Add a machine's name).
    pub home: Option<&'a str>,
}

/// What a join resolved to.
pub struct Joined {
    pub machine_id: String,
    pub machine_name: String,
    pub resolution: &'static str,
}

/// The host a join lands on: the instance's, else the one with its
/// fingerprint, else a new one. A host without a fingerprint takes the
/// join's, unless another host of the account has it already.
fn host_for(c: &Connection, now: i64, j: &JoinReq<'_>, name: &str) -> rusqlite::Result<String> {
    let host_fp = j.fp.as_ref().map(|f| f.0.as_str());
    let found: Option<(String, Option<String>)> = match (j.instance_id, host_fp) {
        (Some(i), _) => c
            .query_row(
                "SELECT id, host_fp FROM hosts WHERE account_id = ?1 AND instance_id = ?2",
                params![j.account, i],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?,
        (None, Some(f)) => c
            .query_row(
                "SELECT id, host_fp FROM hosts WHERE account_id = ?1 AND host_fp = ?2",
                params![j.account, f],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?,
        (None, None) => None,
    };
    if let Some((id, had)) = found {
        if had.is_none()
            && let Some(f) = host_fp
        {
            set_host_fp(c, j.account, &id, f)?;
        }
        return Ok(id);
    }
    let id = new_id();
    let fp = match host_fp {
        Some(f) if !fp_taken(c, j.account, f)? => Some(f),
        _ => None,
    };
    c.execute(
        "INSERT INTO hosts (id, account_id, kind, host_fp, name, instance_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, j.account, j.kind, fp, name, j.instance_id, now],
    )?;
    crate::events::host(c, j.account, &id, now)?;
    Ok(id)
}

fn fp_taken(c: &Connection, account: &str, fp: &str) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT EXISTS(SELECT 1 FROM hosts WHERE account_id = ?1 AND host_fp = ?2)",
        params![account, fp],
        |r| r.get(0),
    )
}

fn set_host_fp(c: &Connection, account: &str, host: &str, fp: &str) -> rusqlite::Result<()> {
    if !fp_taken(c, account, fp)? {
        c.execute(
            "UPDATE hosts SET host_fp = ?1 WHERE id = ?2",
            params![fp, host],
        )?;
    }
    Ok(())
}

/// A new machine's name on its host: the join's (or the host's) for the
/// first; `"<host name> (<suffix>)"` after it, the suffix the join's name
/// when it is not the host's own (the full form is taken as it is), else
/// `2`, `3`…
fn name_on_host(c: &Connection, host: &str, wanted: Option<&str>) -> rusqlite::Result<String> {
    let (host_name, taken): (String, Vec<String>) = {
        let n: String =
            c.query_row("SELECT name FROM hosts WHERE id = ?1", [host], |r| r.get(0))?;
        let mut st = c.prepare("SELECT name FROM machines WHERE host_id = ?1")?;
        let t = st
            .query_map([host], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        (n, t)
    };
    if taken.is_empty() {
        return Ok(wanted.unwrap_or(&host_name).to_string());
    }
    match wanted {
        Some(w) if w.starts_with(&format!("{host_name} (")) => return Ok(w.to_string()),
        Some(w) if w != host_name && !taken.iter().any(|t| t == w) => {
            return Ok(format!("{host_name} ({w})"));
        }
        _ => {}
    }
    let mut n = 2;
    loop {
        let name = format!("{host_name} ({n})");
        if !taken.contains(&name) {
            return Ok(name);
        }
        n += 1;
    }
}

/// Revoke every node token of the machine and issue a new one.
pub fn fresh_node_token(
    c: &Connection,
    now: i64,
    account: &str,
    machine_id: &str,
    name: &str,
) -> rusqlite::Result<String> {
    c.execute(
        "UPDATE tokens SET revoked_at = ?1 WHERE scope = 'node' AND machine_id = ?2 AND revoked_at IS NULL",
        params![now, machine_id],
    )?;
    Ok(issue_token(
        c,
        now,
        account,
        Scope::Node,
        Some(machine_id),
        Some(name),
        None,
    )?
    .1)
}

/// Move a machine to the host its fingerprint names (made if none), and
/// drop the host it leaves when that one is empty now.
fn rehost(
    c: &Connection,
    now: i64,
    account: &str,
    machine_id: &str,
    kind: &str,
    host_fp: &str,
) -> rusqlite::Result<()> {
    let (old, name): (Option<String>, String) = c.query_row(
        "SELECT host_id, name FROM machines WHERE id = ?1",
        [machine_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let target: Option<String> = c
        .query_row(
            "SELECT id FROM hosts WHERE account_id = ?1 AND host_fp = ?2",
            params![account, host_fp],
            |r| r.get(0),
        )
        .optional()?;
    let target = match target {
        Some(t) => t,
        None => {
            // Alone on a host without a fingerprint yet: it is that host's.
            if let Some(o) = &old {
                let (fp, others): (Option<String>, i64) = c.query_row(
                    "SELECT host_fp, (SELECT COUNT(*) FROM machines WHERE host_id = ?1 AND id != ?2) FROM hosts WHERE id = ?1",
                    params![o, machine_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                if fp.is_none() && others == 0 {
                    set_host_fp(c, account, o, host_fp)?;
                    return Ok(());
                }
            }
            let id = new_id();
            c.execute(
                "INSERT INTO hosts (id, account_id, kind, host_fp, name, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, account, kind, host_fp, name, now],
            )?;
            id
        }
    };
    if old.as_deref() == Some(target.as_str()) {
        return Ok(());
    }
    c.execute(
        "UPDATE machines SET host_id = ?1 WHERE id = ?2",
        params![target, machine_id],
    )?;
    crate::events::host(c, account, &target, now)?;
    if let Some(o) = old {
        drop_if_empty(c, now, account, &o)?;
    }
    Ok(())
}

/// Delete a host no machine is on any more (an instance's stays while the instance does).
pub fn drop_if_empty(c: &Connection, now: i64, account: &str, host: &str) -> rusqlite::Result<()> {
    let n = c.execute(
        "DELETE FROM hosts WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM machines WHERE host_id = ?1)
           AND (instance_id IS NULL OR NOT EXISTS
             (SELECT 1 FROM instances i WHERE i.id = hosts.instance_id AND i.state != 'destroyed'))",
        [host],
    )?;
    if n > 0 {
        crate::events::host(c, account, host, now)?;
    }
    Ok(())
}

/// A heartbeat's fingerprint: the same key from another host while the
/// machine is online is refused (`key_in_use`); otherwise the machine's home
/// and host are what it says now (a machine whose host had no fingerprint
/// yet, a backfilled one, joins the host that has it).
pub fn check_heartbeat(
    c: &Connection,
    now: i64,
    account: &str,
    machine_id: &str,
    fp: &Fingerprint,
) -> ApiResult<()> {
    fp.check()?;
    let (host_fp, home_fp) = fp.salted(account);
    let (kind, known): (String, Option<String>) = c.query_row(
        "SELECT m.kind, h.host_fp FROM machines m LEFT JOIN hosts h ON h.id = m.host_id WHERE m.id = ?1",
        [machine_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if known.as_deref().is_some_and(|k| k != host_fp) && online(c, now, machine_id)? {
        return Err(key_in_use());
    }
    c.execute(
        "UPDATE machines SET home_fp = ?1 WHERE id = ?2",
        params![home_fp, machine_id],
    )?;
    if known.as_deref() != Some(host_fp.as_str()) {
        rehost(c, now, account, machine_id, &kind, &host_fp)?;
    }
    Ok(())
}

/// A machine of this home that a join may take over: the instance's own home
/// first, else the one with the same fingerprint. Only while it is offline.
pub fn take_over_candidate(
    c: &Connection,
    now: i64,
    j: &JoinReq<'_>,
) -> rusqlite::Result<Option<(String, String)>> {
    let by_instance: Option<(String, String)> = match (j.instance_id, j.home) {
        (Some(i), Some(h)) => c
            .query_row(
                "SELECT m.id, m.name FROM machines m JOIN hosts ho ON ho.id = m.host_id
                 WHERE m.account_id = ?1 AND ho.instance_id = ?2 AND m.home = ?3 AND m.revoked_at IS NULL",
                params![j.account, i, h],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?,
        _ => None,
    };
    let found = match (by_instance, &j.fp) {
        (Some(m), _) => Some(m),
        (None, Some((host, home))) => c
            .query_row(
                "SELECT m.id, m.name FROM machines m JOIN hosts ho ON ho.id = m.host_id
                 WHERE m.account_id = ?1 AND ho.host_fp = ?2 AND m.home_fp = ?3 AND m.revoked_at IS NULL
                 ORDER BY m.created_at DESC LIMIT 1",
                params![j.account, host, home],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?,
        (None, None) => None,
    };
    match found {
        Some((id, name)) if !online(c, now, &id)? => Ok(Some((id, name))),
        _ => Ok(None),
    }
}

/// Resolve a join (module docs). Run inside the join's transaction; the
/// caller issues the node token ([`fresh_node_token`]).
pub fn resolve(c: &Connection, now: i64, dev: bool, j: &JoinReq<'_>) -> ApiResult<Joined> {
    // Same key: the same machine.
    let same: Option<(String, String)> = c
        .query_row(
            "SELECT id, name FROM machines WHERE account_id = ?1 AND public_key = ?2 AND revoked_at IS NULL",
            params![j.account, j.public_key],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((id, current)) = same {
        if let Some((host_fp, home_fp)) = &j.fp {
            let known: Option<String> = c
                .query_row(
                    "SELECT h.host_fp FROM machines m JOIN hosts h ON h.id = m.host_id WHERE m.id = ?1",
                    [&id],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            if known.as_deref().is_some_and(|k| k != host_fp) && online(c, now, &id)? {
                return Err(key_in_use());
            }
            c.execute(
                "UPDATE machines SET home_fp = ?1 WHERE id = ?2",
                params![home_fp, id],
            )?;
            if known.as_deref() != Some(host_fp.as_str()) {
                let kind: String =
                    c.query_row("SELECT kind FROM machines WHERE id = ?1", [&id], |r| {
                        r.get(0)
                    })?;
                rehost(c, now, j.account, &id, &kind, host_fp)?;
            }
        }
        // A suffixed name is kept when the join only names the computer.
        let name = match j.name {
            Some(n) if n != current && !current.starts_with(&format!("{n} (")) => n.to_string(),
            _ => current,
        };
        c.execute(
            "UPDATE machines SET name = ?1, os = COALESCE(?2, os), node_version = COALESCE(?3, node_version) WHERE id = ?4",
            params![name, j.os, j.node_version, id],
        )?;
        crate::events::machine(c, j.account, &id, now)?;
        return Ok(Joined {
            machine_id: id,
            machine_name: name,
            resolution: "same",
        });
    }
    // New key from a known home that is offline: take it over.
    if let Some((id, name)) = take_over_candidate(c, now, j)? {
        let own_instance_home = j.instance_id.is_some() && j.home.is_some();
        if j.take_over || dev || own_instance_home {
            c.execute(
                "UPDATE machines SET public_key = ?1, os = COALESCE(?2, os), node_version = COALESCE(?3, node_version),
                   size = COALESCE(?4, size), home_fp = COALESCE(?5, home_fp) WHERE id = ?6",
                params![j.public_key, j.os, j.node_version, j.size, j.fp.as_ref().map(|f| f.1.clone()), id],
            )?;
            c.execute(
                "UPDATE tokens SET revoked_at = ?1 WHERE scope = 'node' AND machine_id = ?2 AND revoked_at IS NULL",
                params![now, id],
            )?;
            tracing::info!(target: "audit", account = j.account, machine = %id, "a join took a machine over");
            crate::events::machine(c, j.account, &id, now)?;
            return Ok(Joined {
                machine_id: id,
                machine_name: name,
                resolution: "took_over",
            });
        }
    }
    // A new machine.
    let first_name = j.name.unwrap_or("machine");
    let host = host_for(c, now, j, first_name)?;
    let name = name_on_host(c, &host, j.name)?;
    let id = new_id();
    c.execute(
        "INSERT INTO machines (id, account_id, name, kind, os, size, node_version, public_key, created_at, host_id, home_fp, home)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![id, j.account, name, j.kind, j.os, j.size, j.node_version, j.public_key, now, host,
                j.fp.as_ref().map(|f| f.1.clone()), j.home],
    )
    .map_err(|e| match e {
        // Two joins of one new key at once: the unique (account, key) index.
        rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
            ApiError::conflict("key_in_use", "this key just joined: run the join again")
        }
        e => e.into(),
    })?;
    crate::events::machine(c, j.account, &id, now)?;
    crate::events::host(c, j.account, &host, now)?;
    Ok(Joined {
        machine_id: id,
        machine_name: name,
        resolution: "new",
    })
}

// ---------------------------------------------------------------- join tokens

#[derive(Deserialize)]
pub struct JoinTokenBody {
    name: Option<String>,
    #[serde(default)]
    take_over: bool,
}

/// Store a one-time join token (hashed) and return it in clear.
pub fn new_join_token(
    c: &Connection,
    now: i64,
    account: &str,
    name: Option<&str>,
    take_over: bool,
    instance: Option<(&str, &str)>,
    by: &str,
) -> rusqlite::Result<String> {
    let token = new_token("ocm");
    c.execute(
        "DELETE FROM machine_join_tokens WHERE expires_at <= ?1",
        [now - JOIN_TOKEN_TTL],
    )?;
    c.execute(
        "INSERT INTO machine_join_tokens (hash, account_id, name, take_over, instance_id, home, created_by, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![sha256_hex(&token), account, name, take_over, instance.map(|i| i.0), instance.map(|i| i.1),
                by, now, now + JOIN_TOKEN_TTL],
    )?;
    Ok(token)
}

/// `POST /machines/join-token` (a person or a signed-in client) `{name?,
/// take_over?}` → `{join_token, cloud_url, relay_url, expires_at}`: one use,
/// ten minutes, audited.
pub async fn join_token(
    State(state): State<AppState>,
    User(p): User,
    Json(b): Json<JoinTokenBody>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let name = b.name.as_deref().map(super::pair::clean_name).transpose()?;
    let now = state.now();
    let (acct, by) = (p.account_id.clone(), p.token_id.clone());
    let token = state
        .db
        .call(move |c| {
            Ok(new_join_token(
                c,
                now,
                &acct,
                name.as_deref(),
                b.take_over,
                None,
                &by,
            )?)
        })
        .await?;
    tracing::info!(target: "audit", account = %p.account_id, by = %p.token_id, take_over = b.take_over, "join token issued");
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "join_token": token,
            "cloud_url": state.cfg.base_url,
            "relay_url": state.cfg.relay_url,
            "expires_at": now + JOIN_TOKEN_TTL,
        })),
    ))
}

#[derive(Deserialize)]
pub struct MachineJoin {
    join_token: String,
    public_key: String,
    os: Option<String>,
    node_version: Option<String>,
    name: Option<String>,
    fingerprint: Option<Fingerprint>,
}

/// `POST /machines/join` (no auth: the token is the credential) → `{access_token,
/// scope: "node", account_id, machine_id, machine_name, resolution}`.
pub async fn join(
    State(state): State<AppState>,
    Json(b): Json<MachineJoin>,
) -> ApiResult<Json<Value>> {
    if !super::pair::valid_public_key(&b.public_key) {
        return Err(ApiError::bad_request(
            "bad_public_key",
            "`public_key` must be base64 of a 32-byte ed25519 key",
        ));
    }
    super::machines::short("os", &b.os, 64)?;
    super::machines::short("node_version", &b.node_version, 64)?;
    let name = b.name.as_deref().map(super::pair::clean_name).transpose()?;
    if let Some(f) = &b.fingerprint {
        f.check()?;
    }
    let now = state.now();
    let dev = state.cfg.dev;
    let hash = sha256_hex(&b.join_token);
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            type Tok = (String, Option<String>, bool, Option<String>, Option<String>);
            let row: Option<Tok> = tx
                .query_row(
                    "SELECT account_id, name, take_over, instance_id, home FROM machine_join_tokens
                     WHERE hash = ?1 AND used_at IS NULL AND expires_at > ?2",
                    params![hash, now],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?;
            let Some((account, token_name, take_over, instance, home)) = row else {
                return Err(ApiError::unauthorized(
                    "this join token is unknown, used or older than 10 minutes: ask for a new one (POST /api/v1/machines/join-token)",
                ));
            };
            tx.execute("UPDATE machine_join_tokens SET used_at = ?1 WHERE hash = ?2", params![now, hash])?;
            let fp = b.fingerprint.as_ref().map(|f| f.salted(&account));
            let wanted = match &home {
                Some(h) => Some(h.clone()),
                None => name.clone().or(token_name),
            };
            let joined = resolve(
                &tx,
                now,
                dev,
                &JoinReq {
                    account: &account,
                    kind: if instance.is_some() { "instance" } else { "computer" },
                    public_key: &b.public_key,
                    name: wanted.as_deref(),
                    os: b.os.as_deref(),
                    node_version: b.node_version.as_deref(),
                    size: None,
                    fp,
                    take_over,
                    instance_id: instance.as_deref(),
                    home: home.as_deref(),
                },
            )?;
            tx.execute(
                "UPDATE machine_join_tokens SET machine_id = ?1 WHERE hash = ?2",
                params![joined.machine_id, hash],
            )?;
            let token = fresh_node_token(&tx, now, &account, &joined.machine_id, &joined.machine_name)?;
            tx.commit()?;
            tracing::info!(target: "audit", account = %account, machine = %joined.machine_id, resolution = joined.resolution, "machine joined with a token");
            Ok(Json(json!({
                "token_type": "bearer", "access_token": token, "scope": "node", "account_id": account,
                "machine_id": joined.machine_id, "machine_name": joined.machine_name,
                "resolution": joined.resolution,
            })))
        })
        .await
}

// ---------------------------------------------------------------- hosts

/// `GET /hosts` → `{hosts: [{id, kind, name, instance_id?, power?, machines}]}`.
pub async fn hosts(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            let machines = super::machines::machine_query(c, now, &p.account_id, None)?;
            let mut st = c.prepare(
                "SELECT h.id, h.kind, h.name, h.instance_id, i.state FROM hosts h
                 LEFT JOIN instances i ON i.id = h.instance_id
                 WHERE h.account_id = ?1 AND (i.id IS NULL OR i.state != 'destroyed') ORDER BY h.kind, h.name",
            )?;
            let hosts = st
                .query_map([&p.account_id], |r| {
                    let id: String = r.get(0)?;
                    let inst: Option<String> = r.get(3)?;
                    let st: Option<String> = r.get(4)?;
                    Ok(json!({
                        "id": id,
                        "kind": r.get::<_, String>(1)?,
                        "name": r.get::<_, String>(2)?,
                        "instance_id": inst,
                        "power": st.map(|s| if s == "off" { "off" } else { "on" }),
                        "machines": machines.iter().filter(|m| m["host_id"] == json!(id)).cloned().collect::<Vec<_>>(),
                    }))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(Json(json!({ "hosts": hosts })))
        })
        .await
}

/// The names of the machines on an instance's host (what a power control stops).
pub fn instance_machine_names(c: &Connection, instance_id: &str) -> rusqlite::Result<Vec<String>> {
    let mut st = c.prepare(
        "SELECT m.name FROM machines m JOIN hosts h ON h.id = m.host_id WHERE h.instance_id = ?1 ORDER BY m.name",
    )?;
    st.query_map([instance_id], |r| r.get(0))?.collect()
}

#[derive(Deserialize)]
pub struct AddMachine {
    name: String,
}

/// A home name on an instance: a-z, 0-9 and `-`, up to 32, never `default`.
fn home_name(n: &str) -> ApiResult<String> {
    let ok = !n.is_empty()
        && n.len() <= 32
        && n != "default"
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !n.starts_with('-');
    if ok {
        Ok(n.to_string())
    } else {
        Err(ApiError::bad_request(
            "bad_name",
            "a machine on an instance is named with a-z, 0-9 and '-', up to 32 characters (not `default`), like `work`",
        ))
    }
}

/// `POST /instances/:id/machines {name}` → `{machine_id: null, pending_command_id}`:
/// queues `add_home {name, join_token}` to the instance's `default` machine,
/// which makes `/var/lib/orrery/homes/<name>` and starts `orrery-node@<name>`;
/// that node joins with the token (`POST /machines/join`).
pub async fn add_machine(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
    Json(b): Json<AddMachine>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let home = home_name(b.name.trim())?;
    let now = state.now();
    let (acct, iid, by) = (p.account_id.clone(), id.clone(), p.token_id.clone());
    let (cid, default) = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let row: Option<(String, Option<String>)> = tx
                .query_row(
                    "SELECT state, machine_id FROM instances WHERE id = ?1 AND account_id = ?2",
                    params![iid, acct],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((st, machine)) = row.filter(|r| r.0 != "destroyed") else {
                return Err(ApiError::not_found("instance"));
            };
            let Some(default) = machine.filter(|_| st == "ready") else {
                return Err(ApiError::conflict(
                    "bad_state",
                    format!("the instance is `{st}`: a machine is added once it is ready (power it on first)"),
                ));
            };
            let taken: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM machines m JOIN hosts h ON h.id = m.host_id WHERE h.instance_id = ?1 AND m.home = ?2)",
                params![iid, home],
                |r| r.get(0),
            )?;
            if taken {
                return Err(ApiError::conflict("name_taken", format!("this instance has a machine `{home}` already")));
            }
            let token = new_join_token(&tx, now, &acct, Some(&home), false, Some((&iid, &home)), &by)?;
            let cid = new_id();
            // shortcut: the one-time token sits in the command's args (10 minutes,
            // node token only); seal it like a start's prompt if args ever leave the store.
            tx.execute(
                "INSERT INTO node_commands (id, account_id, machine_id, kind, args, state, created_at)
                 VALUES (?1, ?2, ?3, 'add_home', ?4, 'pending', ?5)",
                params![cid, acct, default, json!({ "name": home, "join_token": token }).to_string(), now],
            )?;
            if let Some(h) = tx
                .query_row("SELECT id FROM hosts WHERE instance_id = ?1", [&iid], |r| r.get::<_, String>(0))
                .optional()?
            {
                crate::events::host(&tx, &acct, &h, now)?;
            }
            tx.commit()?;
            Ok((cid, default))
        })
        .await?;
    let _ = state.svc.relay.hint(&default, "commands").await;
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({ "machine_id": null, "pending_command_id": cid })),
    ))
}

/// For `DELETE /machines/:id` on an instance machine that is not `default`:
/// queue `remove_home {name}` to the instance's default machine, and name
/// that machine. `None`: not such a machine.
pub fn queue_remove_home(
    c: &Connection,
    now: i64,
    account: &str,
    machine_id: &str,
) -> ApiResult<Option<String>> {
    let row: Option<(Option<String>, Option<String>)> = c
        .query_row(
            "SELECT m.home, i.machine_id FROM machines m JOIN hosts h ON h.id = m.host_id
             JOIN instances i ON i.id = h.instance_id AND i.state != 'destroyed'
             WHERE m.id = ?1 AND m.account_id = ?2",
            params![machine_id, account],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((Some(home), Some(default))) = row else {
        return Ok(None);
    };
    if home == "default" || default == machine_id {
        return Ok(None);
    }
    c.execute(
        "INSERT INTO node_commands (id, account_id, machine_id, kind, args, state, created_at)
         VALUES (?1, ?2, ?3, 'remove_home', ?4, 'pending', ?5)",
        params![
            new_id(),
            account,
            default,
            json!({ "name": home }).to_string(),
            now
        ],
    )?;
    Ok(Some(default))
}

#[derive(Deserialize)]
pub struct Limits {
    cpu: Option<f64>,
    memory_mb: Option<i64>,
}

/// `PUT /machines/:id/limits {cpu?, memory_mb?}`: the machine's cap within
/// its host's shared limits (decision 0026 §5). Both absent: no cap.
pub async fn put_limits(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
    Json(b): Json<Limits>,
) -> ApiResult<Json<Value>> {
    if b.cpu.is_some_and(|c| !(c > 0.0 && c <= 1024.0))
        || b.memory_mb.is_some_and(|m| m <= 0 || m > 16 * 1024 * 1024)
    {
        return Err(ApiError::bad_request(
            "bad_limits",
            "`cpu` is a number of cores above 0, `memory_mb` megabytes above 0; leave both out for no cap",
        ));
    }
    let now = state.now();
    state
        .db
        .call(move |c| {
            let n = c.execute(
                "UPDATE machines SET cap_cpu = ?1, cap_memory_mb = ?2 WHERE id = ?3 AND account_id = ?4",
                params![b.cpu, b.memory_mb, id, p.account_id],
            )?;
            if n == 0 {
                return Err(ApiError::not_found("machine"));
            }
            crate::events::machine(c, &p.account_id, &id, now)?;
            super::machines::machine_query(c, now, &p.account_id, Some(&id))?
                .pop()
                .map(Json)
                .ok_or_else(|| ApiError::not_found("machine"))
        })
        .await
}

// ---------------------------------------------------------------- continue

/// `POST /sessions/:id/continue` → `{action: "attach"|"powering_on"|"start_node",
/// machine_id, instance_id?, command?}` (decision 0023 §4): the machine that
/// holds the session is online (attach), an instance that is off (powered on
/// now), or a computer that is off (the command to run on it).
pub async fn continue_session(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    let acct = p.account_id.clone();
    let (machine, online_now, inst): (String, bool, Option<(String, String)>) = state
        .db
        .call(move |c| {
            let held: Option<String> = c
                .query_row(
                    "SELECT machine_id FROM synced_sessions WHERE account_id = ?1 AND id = ?2",
                    params![acct, id],
                    |r| r.get(0),
                )
                .optional()?;
            let machine = match held {
                Some(m) => Some(m),
                None => c
                    .query_row(
                        "SELECT s.machine_id FROM machine_sessions s JOIN machines m ON m.id = s.machine_id
                         WHERE m.account_id = ?1 AND s.session_id = ?2 ORDER BY s.updated_at DESC LIMIT 1",
                        params![acct, id],
                        |r| r.get(0),
                    )
                    .optional()?,
            };
            let machine = machine.ok_or_else(|| ApiError::not_found("session"))?;
            let inst: Option<(String, String)> = c
                .query_row(
                    "SELECT i.id, i.state FROM machines m JOIN hosts h ON h.id = m.host_id
                     JOIN instances i ON i.id = h.instance_id AND i.state != 'destroyed' WHERE m.id = ?1",
                    [&machine],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            Ok((machine.clone(), online(c, now, &machine)?, inst))
        })
        .await?;
    if online_now {
        return Ok(Json(json!({ "action": "attach", "machine_id": machine })));
    }
    match inst {
        Some((iid, st)) => {
            if st == "off" {
                let _ = super::instances::power_on_inner(&state, p.account_id, iid.clone()).await?;
            }
            Ok(Json(
                json!({ "action": "powering_on", "machine_id": machine, "instance_id": iid }),
            ))
        }
        None => Ok(Json(json!({
            "action": "start_node", "machine_id": machine, "command": "orrery node up",
        }))),
    }
}
