//! Device-code pairing (decision 0008), shaped like RFC 8628.
//!
//! 1. The device calls `POST /pair/start` with `kind` = `node` (a machine, which
//!    sends its ed25519 public key) or `client` (TUI, desktop app, phone).
//! 2. It shows `user_code`; the person approves it in the web app (`/pair/approve`).
//! 3. The device polls `/pair/poll` with its secret `device_code` and gets, once,
//!    a node token (plus its machine id) or a client token.

use axum::Json;
use std::net::SocketAddr;

use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::{Scope, WebUser, issue_token};
use crate::crypto::{b64_decode, new_token, sha256_hex, user_code};
use crate::error::{ApiError, ApiResult};
use crate::new_id;

pub const PAIR_TTL: i64 = 600;
pub const POLL_INTERVAL: i64 = 5;

#[derive(Deserialize)]
pub struct Start {
    kind: String,
    name: String,
    os: Option<String>,
    /// Node only: the machine's ed25519 public key, base64 (32 bytes).
    public_key: Option<String>,
    /// Node only: `{host, home}` (plan 14), for the take-over offer.
    fingerprint: Option<super::identity::Fingerprint>,
}

pub fn valid_public_key(k: &str) -> bool {
    b64_decode(k)
        .and_then(|b| <[u8; 32]>::try_from(b).ok())
        .is_some_and(|b| ed25519_dalek::VerifyingKey::from_bytes(&b).is_ok())
}

pub fn clean_name(name: &str) -> ApiResult<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 64 || n.chars().any(char::is_control) {
        return Err(ApiError::bad_request(
            "bad_name",
            "name must be 1 to 64 printable characters",
        ));
    }
    Ok(n.to_string())
}

pub async fn start(
    State(state): State<AppState>,
    peer: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
    Json(b): Json<Start>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let kind = match b.kind.as_str() {
        "node" | "client" => b.kind.clone(),
        other => {
            return Err(ApiError::bad_request(
                "bad_kind",
                format!("kind `{other}` is unknown: use `node` or `client`"),
            ));
        }
    };
    let name = clean_name(&b.name)?;
    // Bounded like the heartbeat's fields (security review I8).
    super::machines::short("os", &b.os, 64)?;
    let public_key = match (kind.as_str(), b.public_key) {
        ("node", Some(k)) if valid_public_key(&k) => Some(k),
        ("node", _) => {
            return Err(ApiError::bad_request(
                "bad_public_key",
                "a node pairs with its ed25519 public key: `public_key` = base64 of the 32-byte key",
            ));
        }
        _ => None,
    };
    let fp = match (kind.as_str(), b.fingerprint) {
        ("node", Some(f)) => {
            f.check()?;
            Some((f.host.to_ascii_lowercase(), f.home.to_ascii_lowercase()))
        }
        _ => None,
    };
    let (host_fp, home_fp) = (fp.as_ref().map(|f| f.0.clone()), fp.map(|f| f.1));
    let device_code = new_token("ocd");
    let now = state.now();
    let hash = sha256_hex(&device_code);
    let os = b.os;
    // Shown on the approval page (security review I1).
    let source = crate::web::source_ip(&state, &headers, peer.map(|c| c.0));
    let code = state
        .db
        .call(move |c| {
            c.execute("DELETE FROM pairings WHERE expires_at <= ?1 AND status != 'approved'", [now - PAIR_TTL])?;
            for _ in 0..8 {
                let code = user_code();
                // A taken code inserts nothing (and leaves a Postgres transaction usable).
                let n = c.execute(
                    "INSERT INTO pairings (id, device_hash, user_code, kind, name, os, public_key, status, created_at, expires_at, source_ip,
                       host_fp, home_fp)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', ?8, ?9, ?10, ?11, ?12) ON CONFLICT DO NOTHING",
                    params![new_id(), hash, code, kind, name, os, public_key, now, now + PAIR_TTL, source, host_fp, home_fp],
                )?;
                if n == 1 {
                    return Ok(code);
                }
            }
            Err(ApiError::internal("could not allocate a unique user code"))
        })
        .await?;
    let base = &state.cfg.base_url;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "device_code": device_code,
            "user_code": code,
            "verification_uri": format!("{base}/pair"),
            "verification_uri_complete": format!("{base}/pair?code={code}"),
            "expires_in": PAIR_TTL,
            "interval": POLL_INTERVAL,
        })),
    ))
}

fn normalize_code(code: &str) -> String {
    let c: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if c.len() == 8 {
        format!("{}-{}", &c[..4], &c[4..])
    } else {
        c
    }
}

/// What the person is about to approve: the device's name, kind and OS, when
/// the request started and the address it came from (`source_ip`, `null` when
/// unknown; security review I1), so a stale or unexpected request stands out.
/// `take_over: {machine_id, machine_name}` when a machine of this account
/// on the same host and home is offline (a reinstall): approving with
/// `take_over: true` makes the device that machine again (plan 14).
pub async fn show(
    State(state): State<AppState>,
    WebUser(p): WebUser,
    Path(code): Path<String>,
) -> ApiResult<Json<Value>> {
    let code = normalize_code(&code);
    let now = state.now();
    let row = state
        .db
        .call(move |c| {
            let row = c
                .query_row(
                    "SELECT kind, name, os, status, expires_at, created_at, source_ip, host_fp, home_fp, public_key
                     FROM pairings WHERE user_code = ?1 AND expires_at > ?2",
                    params![code, now],
                    |r| {
                        Ok((
                            json!({
                                "kind": r.get::<_, String>(0)?,
                                "name": r.get::<_, String>(1)?,
                                "os": r.get::<_, Option<String>>(2)?,
                                "status": r.get::<_, String>(3)?,
                                "expires_at": r.get::<_, i64>(4)?,
                                "started_at": r.get::<_, i64>(5)?,
                                "source_ip": r.get::<_, Option<String>>(6)?,
                            }),
                            r.get::<_, Option<String>>(7)?,
                            r.get::<_, Option<String>>(8)?,
                            r.get::<_, Option<String>>(9)?,
                        ))
                    },
                )
                .optional()?;
            let Some((mut v, Some(host), Some(home), Some(key))) = row else {
                return Ok(row.map(|r| r.0));
            };
            let enrolled: bool = c.query_row(
                "SELECT EXISTS(SELECT 1 FROM machines WHERE account_id = ?1 AND public_key = ?2 AND revoked_at IS NULL)",
                params![p.account_id, key],
                |r| r.get(0),
            )?;
            if !enrolled {
                let fp = super::identity::Fingerprint { host, home }.salted(&p.account_id);
                let probe = super::identity::JoinReq {
                    account: &p.account_id,
                    kind: "computer",
                    public_key: &key,
                    name: None,
                    os: None,
                    node_version: None,
                    size: None,
                    fp: Some(fp),
                    take_over: false,
                    instance_id: None,
                    home: None,
                };
                if let Some((id, name)) = super::identity::take_over_candidate(c, now, &probe)? {
                    v["take_over"] = json!({ "machine_id": id, "machine_name": name });
                }
            }
            Ok(Some(v))
        })
        .await?;
    row.map(Json).ok_or_else(code_gone)
}

fn code_gone() -> ApiError {
    ApiError::not_found("pairing code (it may have expired: start pairing again on the device)")
}

#[derive(Deserialize)]
pub struct Decide {
    user_code: String,
    /// Approve only: the person ticked "this is <machine>: take it over".
    #[serde(default)]
    take_over: bool,
}

async fn decide(
    state: AppState,
    account_id: String,
    code: String,
    approve: bool,
    take_over: bool,
) -> ApiResult<Json<Value>> {
    let code = normalize_code(&code);
    let now = state.now();
    let status = if approve { "approved" } else { "denied" };
    let n = state
        .db
        .call(move |c| {
            Ok(c.execute(
                "UPDATE pairings SET status = ?1, account_id = ?2, take_over = ?5
                 WHERE user_code = ?3 AND status = 'pending' AND expires_at > ?4",
                params![status, account_id, code, now, approve && take_over],
            )?)
        })
        .await?;
    if n == 0 {
        return Err(code_gone());
    }
    Ok(Json(json!({ "status": status })))
}

pub async fn approve(
    State(state): State<AppState>,
    WebUser(p): WebUser,
    Json(b): Json<Decide>,
) -> ApiResult<Json<Value>> {
    decide(state, p.account_id, b.user_code, true, b.take_over).await
}

pub async fn deny(
    State(state): State<AppState>,
    WebUser(p): WebUser,
    Json(b): Json<Decide>,
) -> ApiResult<Json<Value>> {
    decide(state, p.account_id, b.user_code, false, false).await
}

#[derive(Deserialize)]
pub struct Poll {
    device_code: String,
}

fn oauth_err(code: &'static str, message: &str) -> ApiError {
    ApiError::bad_request(code, message)
}

pub async fn poll(State(state): State<AppState>, Json(b): Json<Poll>) -> ApiResult<Json<Value>> {
    let now = state.now();
    let dev = state.cfg.dev;
    let hash = sha256_hex(&b.device_code);
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            type Row = (String, String, String, Option<String>, Option<String>, String, Option<String>, i64, Option<i64>);
            let row: Option<Row> = tx
                .query_row(
                    "SELECT id, kind, name, os, public_key, status, account_id, expires_at, last_poll_at
                     FROM pairings WHERE device_hash = ?1",
                    [&hash],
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
                            r.get(8)?,
                        ))
                    },
                )
                .optional()?;
            let Some((id, kind, name, os, public_key, status, account_id, expires_at, last_poll)) = row else {
                return Err(oauth_err("invalid_grant", "unknown device code; start pairing again"));
            };
            if status == "consumed" {
                return Err(oauth_err("invalid_grant", "this device code was already used"));
            }
            if status == "denied" {
                return Err(oauth_err("access_denied", "the pairing was denied in the web app"));
            }
            if expires_at <= now {
                return Err(oauth_err("expired_token", "the code expired; start pairing again"));
            }
            if last_poll.is_some_and(|t| now - t < POLL_INTERVAL) {
                return Err(oauth_err("slow_down", "poll no faster than `interval` seconds"));
            }
            tx.execute("UPDATE pairings SET last_poll_at = ?1 WHERE id = ?2", params![now, id])?;
            if status == "pending" {
                tx.commit()?;
                return Err(oauth_err("authorization_pending", "waiting for approval in the web app"));
            }
            let account_id = account_id.ok_or_else(|| ApiError::internal("approved pairing without an account"))?;
            tx.execute("UPDATE pairings SET status = 'consumed' WHERE id = ?1", [&id])?;
            let out = if kind == "node" {
                let (host_fp, home_fp, take_over): (Option<String>, Option<String>, bool) = tx.query_row(
                    "SELECT host_fp, home_fp, take_over FROM pairings WHERE id = ?1",
                    [&id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )?;
                let fp = match (host_fp, home_fp) {
                    (Some(host), Some(home)) => Some(super::identity::Fingerprint { host, home }.salted(&account_id)),
                    _ => None,
                };
                let key = public_key.ok_or_else(|| ApiError::internal("a node pairing without a key"))?;
                let joined = super::identity::resolve(
                    &tx,
                    now,
                    dev,
                    &super::identity::JoinReq {
                        account: &account_id,
                        kind: "computer",
                        public_key: &key,
                        name: Some(&name),
                        os: os.as_deref(),
                        node_version: None,
                        size: None,
                        fp,
                        take_over,
                        instance_id: None,
                        home: None,
                    },
                )?;
                let token = super::identity::fresh_node_token(&tx, now, &account_id, &joined.machine_id, &joined.machine_name)?;
                json!({ "token_type": "bearer", "access_token": token, "scope": "node",
                        "account_id": account_id, "machine_id": joined.machine_id,
                        "machine_name": joined.machine_name, "resolution": joined.resolution })
            } else {
                let (_, token) = issue_token(&tx, now, &account_id, Scope::Client, None, Some(&name), None)?;
                json!({ "token_type": "bearer", "access_token": token, "scope": "client", "account_id": account_id })
            };
            tx.commit()?;
            Ok(Json(out))
        })
        .await
}
