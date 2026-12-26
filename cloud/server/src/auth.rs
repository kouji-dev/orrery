//! Credentials and the extractors that check them.
//!
//! One `tokens` table holds three scopes:
//! - `web`: the browser session, sent as the `orrery_session` cookie (or as a bearer);
//! - `client`: a paired TUI, desktop app or phone, sent as `Authorization: Bearer`;
//! - `node`: a paired machine, bound to one machine id. Only node tokens reach
//!   `/api/v1/node/*`, and only node tokens ever receive decrypted secrets.
//!
//! Tokens are 256-bit random strings; only their SHA-256 is stored.
//!
//! Lifetimes (docs/release-readiness.md, decisions taken without asking, 106):
//! - `web`: [`WEB_SESSION_TTL`] from sign-in, fixed (the cookie's `Max-Age`);
//! - `client`: [`CLIENT_TOKEN_TTL`] **since last use**: every accepted call
//!   (and every relay verification) moves `expires_at` forward, so a device in
//!   use never signs out and a forgotten one stops working a month later.
//!   Relay tickets (client tokens bound to a machine) keep their own short TTL
//!   and never slide;
//! - `node`: no expiry; revoked when the machine is removed. One live node
//!   token per machine: a signed sign-in (`/node/auth`) hands back the token
//!   the node presented while it is valid, and otherwise replaces every node
//!   token of the machine with a new one ([`node_sign_in_token`]).
//!
//! An expired token is refused with `401 token_expired` and a message that
//! says how to sign in again; an unknown or revoked one with `401 unauthorized`.

use crate::sql::Connection;
use axum::async_trait;
use axum::extract::FromRequestParts;
use axum::http::header;
use axum::http::request::Parts;
use rusqlite::{OptionalExtension, params};

use crate::crypto::{new_token, sha256_hex};
use crate::error::{ApiError, ApiResult};
use crate::{AppState, new_id};

pub const SESSION_COOKIE: &str = "orrery_session";
pub const WEB_SESSION_TTL: i64 = 30 * 24 * 3600;
/// A client token lives this long after its last use (sliding).
pub const CLIENT_TOKEN_TTL: i64 = 30 * 24 * 3600;
/// What an expired token is told, whatever presented it.
pub const TOKEN_EXPIRED: &str = "token expired (unused for 30 days): sign in again: `orrery login <relay>` in a terminal, Settings → Orrery Cloud in the desktop app, the sign-in page in a browser";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Web,
    Client,
    Node,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Web => "web",
            Scope::Client => "client",
            Scope::Node => "node",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        match s {
            "web" => Some(Scope::Web),
            "client" => Some(Scope::Client),
            "node" => Some(Scope::Node),
            _ => None,
        }
    }
    fn prefix(self) -> &'static str {
        match self {
            Scope::Web => "ocw",
            Scope::Client => "occ",
            Scope::Node => "ocn",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Principal {
    pub account_id: String,
    pub scope: Scope,
    pub token_id: String,
    pub machine_id: Option<String>,
}

/// Issue a token; returns `(token id, plaintext)`. The plaintext is shown once.
/// A client token with no `ttl` gets [`CLIENT_TOKEN_TTL`] (sliding, see
/// [`find_token`]); a node token with none never expires.
pub fn issue_token(
    conn: &Connection,
    now: i64,
    account_id: &str,
    scope: Scope,
    machine_id: Option<&str>,
    label: Option<&str>,
    ttl: Option<i64>,
) -> rusqlite::Result<(String, String)> {
    let id = new_id();
    let plain = new_token(scope.prefix());
    let ttl = ttl.or((scope == Scope::Client).then_some(CLIENT_TOKEN_TTL));
    conn.execute(
        "INSERT INTO tokens (id, hash, account_id, scope, machine_id, label, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![id, sha256_hex(&plain), account_id, scope.as_str(), machine_id, label, now, ttl.map(|t| now + t)],
    )?;
    // Every way in ends here. A relay ticket is not a sign-in: it opens one socket for a minute.
    if !(scope == Scope::Client && machine_id.is_some()) {
        crate::routes::audit::record(
            conn,
            account_id,
            now,
            crate::routes::audit::Entry {
                action: "sign_in",
                by: Some(&id),
                machine: machine_id,
                detail: serde_json::json!({ "scope": scope.as_str(), "label": label }),
                ..Default::default()
            },
        )?;
    }
    Ok((id, plain))
}

/// The node token a signed sign-in (`/node/auth`) answers with: `presented`,
/// when it is a live node token of this machine and account (`kept` = true);
/// else a new untimed one, after revoking every other node token of the
/// machine, so tokens never pile up. Run it inside the sign-in's transaction.
pub fn node_sign_in_token(
    conn: &Connection,
    now: i64,
    account_id: &str,
    machine_id: &str,
    presented: Option<&str>,
) -> rusqlite::Result<(String, bool)> {
    if let Some(plain) = presented
        && let Lookup::Found(p) = find_token(conn, now, plain)?
        && p.scope == Scope::Node
        && p.account_id == account_id
        && p.machine_id.as_deref() == Some(machine_id)
    {
        return Ok((plain.to_owned(), true));
    }
    conn.execute(
        "UPDATE tokens SET revoked_at = ?1
         WHERE scope = 'node' AND machine_id = ?2 AND revoked_at IS NULL",
        params![now, machine_id],
    )?;
    let (_, plain) = issue_token(
        conn,
        now,
        account_id,
        Scope::Node,
        Some(machine_id),
        Some("node-auth"),
        None,
    )?;
    Ok((plain, false))
}

/// What a presented token turned out to be.
#[derive(Debug)]
pub enum Lookup {
    /// Valid; its last use (and a sliding client token's expiry) moved to now.
    Found(Principal),
    /// It was valid once and ran out.
    Expired,
    /// Unknown or revoked.
    Unknown,
}

/// Look a plaintext token up. A found client token that is not a relay
/// ticket slides: it now expires [`CLIENT_TOKEN_TTL`] from `now`.
pub fn find_token(conn: &Connection, now: i64, plain: &str) -> rusqlite::Result<Lookup> {
    let row = conn
        .query_row(
            "SELECT id, account_id, scope, machine_id, expires_at FROM tokens
             WHERE hash = ?1 AND revoked_at IS NULL",
            params![sha256_hex(plain)],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                ))
            },
        )
        .optional()?;
    let Some((token_id, account_id, scope, machine_id, expires_at)) = row else {
        return Ok(Lookup::Unknown);
    };
    if expires_at.is_some_and(|at| at <= now) {
        return Ok(Lookup::Expired);
    }
    let Some(scope) = Scope::parse(&scope) else {
        return Ok(Lookup::Unknown);
    };
    if scope == Scope::Client && machine_id.is_none() {
        conn.execute(
            "UPDATE tokens SET last_used_at = ?1, expires_at = ?2 WHERE id = ?3",
            params![now, now + CLIENT_TOKEN_TTL, token_id],
        )?;
    } else {
        conn.execute(
            "UPDATE tokens SET last_used_at = ?1 WHERE id = ?2",
            params![now, token_id],
        )?;
    }
    Ok(Lookup::Found(Principal {
        account_id,
        scope,
        token_id,
        machine_id,
    }))
}

/// [`find_token`], for callers that do not tell expired from unknown.
pub fn lookup_token(
    conn: &Connection,
    now: i64,
    plain: &str,
) -> rusqlite::Result<Option<Principal>> {
    Ok(match find_token(conn, now, plain)? {
        Lookup::Found(p) => Some(p),
        Lookup::Expired | Lookup::Unknown => None,
    })
}

/// `401 token_expired`, saying how to sign in again.
pub fn token_expired() -> ApiError {
    ApiError::new(
        axum::http::StatusCode::UNAUTHORIZED,
        "token_expired",
        TOKEN_EXPIRED,
    )
}

fn bearer(parts: &Parts) -> Option<String> {
    let v = parts.headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let t = v
        .strip_prefix("Bearer ")
        .or_else(|| v.strip_prefix("bearer "))?;
    Some(t.trim().to_string())
}

pub fn cookie(parts: &Parts, name: &str) -> Option<String> {
    for v in parts.headers.get_all(header::COOKIE) {
        let Ok(s) = v.to_str() else { continue };
        for pair in s.split(';') {
            if let Some((k, val)) = pair.trim().split_once('=') {
                if k == name {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

async fn resolve(parts: &Parts, state: &AppState) -> ApiResult<Principal> {
    let (token, from_cookie) = match bearer(parts) {
        Some(t) => (t, false),
        // Another scheme never falls back to the cookie (security review L1).
        None if parts.headers.contains_key(header::AUTHORIZATION) => {
            return Err(ApiError::unauthorized(
                "unsupported Authorization: send `Authorization: Bearer <token>`, or no Authorization header with the orrery_session cookie",
            ));
        }
        None => match cookie(parts, SESSION_COOKIE) {
            Some(t) => (t, true),
            None => {
                return Err(ApiError::unauthorized(
                    "sign in first: send `Authorization: Bearer <token>` or the orrery_session cookie",
                ));
            }
        },
    };
    let now = state.now();
    let p = match state
        .db
        .call(move |c| Ok(find_token(c, now, &token)?))
        .await?
    {
        Lookup::Found(p) => p,
        Lookup::Expired => return Err(token_expired()),
        Lookup::Unknown => {
            return Err(ApiError::unauthorized(
                "this token is unknown or revoked; sign in or pair again",
            ));
        }
    };
    if from_cookie && p.scope != Scope::Web {
        return Err(ApiError::unauthorized(
            "the session cookie must hold a web session",
        ));
    }
    Ok(p)
}

/// A person: a web session or a paired client (TUI, desktop app, phone).
pub struct User(pub Principal);

/// A person in the browser. Approving a pairing needs this, not a client token.
pub struct WebUser(pub Principal);

/// A paired machine. `machine_id` is always set.
pub struct NodeAuth {
    pub account_id: String,
    pub machine_id: String,
    pub token_id: String,
}

#[async_trait]
impl FromRequestParts<AppState> for User {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        let p = resolve(parts, state).await?;
        match p.scope {
            // A relay ticket (a client token bound to one machine) opens one
            // socket at the relay and reaches nothing here.
            Scope::Client if p.machine_id.is_some() => Err(ApiError::forbidden(
                "this is a relay ticket: it only opens a session at the relay",
            )),
            Scope::Web | Scope::Client => Ok(User(p)),
            Scope::Node => Err(ApiError::forbidden(
                "this is a node token: it only reaches /api/v1/node/*. Use a web session or a client token",
            )),
        }
    }
}

#[async_trait]
impl FromRequestParts<AppState> for WebUser {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        let p = resolve(parts, state).await?;
        match p.scope {
            Scope::Web => Ok(WebUser(p)),
            _ => Err(ApiError::forbidden(
                "this needs a signed-in web session; open the web app and sign in",
            )),
        }
    }
}

#[async_trait]
impl FromRequestParts<AppState> for NodeAuth {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        let p = resolve(parts, state).await?;
        match (p.scope, p.machine_id) {
            (Scope::Node, Some(machine_id)) => Ok(NodeAuth {
                account_id: p.account_id,
                machine_id,
                token_id: p.token_id,
            }),
            _ => Err(ApiError::forbidden(
                "node endpoints need a node token: pair the machine with `kind: \"node\"` first",
            )),
        }
    }
}

/// The relay's shared secret (`RELAY_TOKEN`), as a bearer.
pub struct RelayAuth;

#[async_trait]
impl FromRequestParts<AppState> for RelayAuth {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        let Some(expected) = state.cfg.relay_token.as_deref() else {
            return Err(ApiError::unavailable(
                "relay_hook_disabled",
                "the relay hook is off: set RELAY_TOKEN",
            ));
        };
        match bearer(parts) {
            Some(t) if crate::crypto::ct_eq(t.as_bytes(), expected.as_bytes()) => Ok(RelayAuth),
            _ => Err(ApiError::unauthorized(
                "relay endpoints need `Authorization: Bearer <RELAY_TOKEN>`",
            )),
        }
    }
}

pub fn session_cookie(state: &AppState, token: &str) -> String {
    let secure = if state.cfg.secure_cookies() {
        "; Secure"
    } else {
        ""
    };
    format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={WEB_SESSION_TTL}{secure}"
    )
}

pub fn clear_cookie(state: &AppState) -> String {
    let secure = if state.cfg.secure_cookies() {
        "; Secure"
    } else {
        ""
    };
    format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{secure}")
}

/// Find or create the account for a verified email.
pub fn account_for_email(conn: &Connection, now: i64, email: &str) -> rusqlite::Result<String> {
    if let Some(id) = conn
        .query_row("SELECT id FROM accounts WHERE email = ?1", [email], |r| {
            r.get(0)
        })
        .optional()?
    {
        return Ok(id);
    }
    let id = new_id();
    conn.execute(
        "INSERT INTO accounts (id, email, created_at) VALUES (?1, ?2, ?3)",
        params![id, email, now],
    )?;
    Ok(id)
}
