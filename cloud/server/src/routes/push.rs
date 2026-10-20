//! Web Push subscriptions and "session X needs you" (architecture: consent).
//! The push carries ids and a kind, never session content.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use rusqlite::params;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::{NodeAuth, RelayAuth, User};
use crate::error::{ApiError, ApiResult};
use crate::integrations::{PushError, PushTarget};
use crate::new_id;

/// The VAPID public key for `PushManager.subscribe({ applicationServerKey })`.
pub async fn vapid(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let key = state.svc.push.public_key().ok_or_else(|| {
        ApiError::unavailable(
            "push_not_configured",
            "Web Push is off on this server: set VAPID_PRIVATE_KEY (`orrery-cloud vapid-keys` makes one)",
        )
    })?;
    Ok(Json(json!({ "public_key": key })))
}

/// The person's notification settings: user-layer keys under `notify.`
/// (`notify.needs`, `.done`, `.failed`, `.quiet`, `.quietStart`, `.quietEnd`,
/// `.utcOffset`). Missing keys take the defaults the web app shows.
#[derive(Clone, Debug, PartialEq)]
pub struct NotifyPrefs {
    pub needs: bool,
    pub done: bool,
    pub failed: bool,
    pub quiet: bool,
    /// Minutes after local midnight.
    pub quiet_start: u32,
    pub quiet_end: u32,
    /// Local time = UTC + this many minutes.
    pub utc_offset: i64,
}

impl Default for NotifyPrefs {
    fn default() -> Self {
        Self {
            needs: true,
            done: true,
            failed: true,
            quiet: false,
            quiet_start: 22 * 60,
            quiet_end: 8 * 60,
            utc_offset: 0,
        }
    }
}

/// `"22:00"` → 1320.
pub fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60 && s.len() == 5).then_some(h * 60 + m)
}

impl NotifyPrefs {
    pub fn load(conn: &crate::sql::Connection, account_id: &str) -> rusqlite::Result<Self> {
        let mut p = Self::default();
        let mut st = conn.prepare(
            "SELECT key, value FROM config_keys WHERE account_id = ?1 AND layer = 'user' AND key LIKE 'notify.%'",
        )?;
        let rows = st
            .query_map([account_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (k, v) in rows {
            let v: Value = v
                .as_deref()
                .and_then(|v| serde_json::from_str(v).ok())
                .unwrap_or(Value::Null);
            match (k.as_str(), &v) {
                ("notify.needs", Value::Bool(b)) => p.needs = *b,
                ("notify.done", Value::Bool(b)) => p.done = *b,
                ("notify.failed", Value::Bool(b)) => p.failed = *b,
                ("notify.quiet", Value::Bool(b)) => p.quiet = *b,
                ("notify.quietStart", Value::String(s)) => {
                    p.quiet_start = parse_hhmm(s).unwrap_or(p.quiet_start)
                }
                ("notify.quietEnd", Value::String(s)) => {
                    p.quiet_end = parse_hhmm(s).unwrap_or(p.quiet_end)
                }
                ("notify.utcOffset", Value::Number(n)) => p.utc_offset = n.as_i64().unwrap_or(0),
                _ => {}
            }
        }
        Ok(p)
    }

    pub fn in_quiet_hours(&self, now: i64) -> bool {
        let local = (now + self.utc_offset * 60).rem_euclid(86_400) / 60;
        let m = local as u32;
        if self.quiet_start <= self.quiet_end {
            m >= self.quiet_start && m < self.quiet_end
        } else {
            m >= self.quiet_start || m < self.quiet_end
        }
    }

    /// `None` when the push goes out, else why it does not. "Needs you" still
    /// comes through quiet hours (the web app says so); turning it off stops it.
    pub fn suppressed(&self, kind: &str, now: i64) -> Option<&'static str> {
        let on = match kind {
            "needs" => self.needs,
            "done" => self.done,
            "failed" => self.failed,
            _ => true,
        };
        if !on {
            return Some("turned off in settings");
        }
        if kind != "needs" && self.quiet && self.in_quiet_hours(now) {
            return Some("quiet hours");
        }
        None
    }
}

#[derive(Deserialize)]
pub struct Keys {
    p256dh: String,
    auth: String,
}

#[derive(Deserialize)]
pub struct Subscribe {
    endpoint: String,
    keys: Keys,
}

pub async fn subscribe(
    State(state): State<AppState>,
    User(p): User,
    Json(b): Json<Subscribe>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    if b.endpoint.len() > 2048 {
        return Err(ApiError::bad_request(
            "bad_endpoint",
            "a push endpoint is the https URL from PushSubscription.endpoint",
        ));
    }
    // A known push service only (`webpush.rs`, "Where pushes go").
    if let Err(why) = crate::webpush::PushEndpoints::global().check(&b.endpoint) {
        return Err(ApiError::bad_request("bad_endpoint", why));
    }
    if b.keys.p256dh.is_empty() || b.keys.auth.is_empty() {
        return Err(ApiError::bad_request(
            "bad_keys",
            "send `keys.p256dh` and `keys.auth` from the PushSubscription",
        ));
    }
    let now = state.now();
    let id = state
        .db
        .call(move |c| {
            // The browser's subscription belongs to whoever registered it last.
            c.execute(
                "INSERT INTO push_subscriptions (id, account_id, endpoint, p256dh, auth, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (endpoint) DO UPDATE SET account_id = excluded.account_id,
                   p256dh = excluded.p256dh, auth = excluded.auth",
                params![new_id(), p.account_id, b.endpoint, b.keys.p256dh, b.keys.auth, now],
            )?;
            Ok(c.query_row(
                "SELECT id FROM push_subscriptions WHERE endpoint = ?1",
                [&b.endpoint],
                |r| r.get::<_, String>(0),
            )?)
        })
        .await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

pub async fn list(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    let rows =
        state
            .db
            .call(move |c| {
                let mut st = c.prepare(
                    "SELECT id, endpoint, created_at FROM push_subscriptions WHERE account_id = ?1",
                )?;
                let rows = st
                .query_map([&p.account_id], |r| {
                    Ok(json!({ "id": r.get::<_, String>(0)?, "endpoint": r.get::<_, String>(1)?,
                               "created_at": r.get::<_, i64>(2)? }))
                })?
                .collect::<Result<Vec<_>, _>>()?;
                Ok(rows)
            })
            .await?;
    Ok(Json(json!({ "subscriptions": rows })))
}

pub async fn unsubscribe(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let n = state
        .db
        .call(move |c| {
            Ok(c.execute(
                "DELETE FROM push_subscriptions WHERE id = ?1 AND account_id = ?2",
                params![id, p.account_id],
            )?)
        })
        .await?;
    if n == 0 {
        Err(ApiError::not_found("subscription"))
    } else {
        Ok(StatusCode::NO_CONTENT)
    }
}

#[derive(Deserialize)]
pub struct Notify {
    session_id: String,
    #[serde(default = "needs")]
    kind: String,
}

fn needs() -> String {
    "needs".into()
}

const KINDS: &[&str] = &["needs", "done", "failed"];

async fn notify(
    state: &AppState,
    account_id: String,
    machine_id: String,
    session_id: String,
    kind: String,
) -> ApiResult<Json<Value>> {
    if !KINDS.contains(&kind.as_str()) {
        return Err(ApiError::bad_request(
            "bad_kind",
            format!("kind `{kind}` is unknown: use one of {}", KINDS.join(", ")),
        ));
    }
    let acct = account_id.clone();
    let now = state.now();
    let prefs_acct = account_id.clone();
    let prefs = state
        .db
        .call(move |c| Ok(NotifyPrefs::load(c, &prefs_acct)?))
        .await?;
    if let Some(why) = prefs.suppressed(&kind, now) {
        return Ok(Json(json!({ "sent": 0, "failed": 0, "suppressed": why })));
    }
    let targets: Vec<PushTarget> = state
        .db
        .call(move |c| {
            let mut st = c.prepare(
                "SELECT endpoint, p256dh, auth FROM push_subscriptions WHERE account_id = ?1",
            )?;
            let rows = st
                .query_map([&acct], |r| {
                    Ok(PushTarget {
                        endpoint: r.get(0)?,
                        p256dh: r.get(1)?,
                        auth: r.get(2)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await?;
    let payload =
        json!({ "kind": kind, "machine_id": machine_id, "session_id": session_id }).to_string();
    let (mut sent, mut failed, mut gone) = (0, 0, Vec::new());
    for t in &targets {
        match state.svc.push.send(t, &payload).await {
            Ok(()) => sent += 1,
            Err(PushError::Gone) => gone.push(t.endpoint.clone()),
            Err(PushError::Failed(e)) => {
                failed += 1;
                // The endpoint is a capability URL: log only its host.
                let host = crate::webpush::origin(&t.endpoint).unwrap_or_default();
                tracing::warn!(push_service = %host, error = %e, "push failed");
            }
        }
    }
    let removed = gone.len();
    if !gone.is_empty() {
        state
            .db
            .call(move |c| {
                for e in &gone {
                    c.execute("DELETE FROM push_subscriptions WHERE endpoint = ?1", [e])?;
                }
                Ok(())
            })
            .await?;
    }
    Ok(Json(
        json!({ "sent": sent, "failed": failed, "removed": removed }),
    ))
}

/// The node says a session wants the person (or finished, or failed).
pub async fn node_notify(
    State(state): State<AppState>,
    node: NodeAuth,
    Json(b): Json<Notify>,
) -> ApiResult<Json<Value>> {
    notify(
        &state,
        node.account_id,
        node.machine_id,
        b.session_id,
        b.kind,
    )
    .await
}

#[derive(Deserialize)]
pub struct RelayNotify {
    machine_id: String,
    session_id: String,
    #[serde(default = "needs")]
    kind: String,
}

/// The relay knows when nobody is watching a session, so it may notify too.
pub async fn relay_notify(
    State(state): State<AppState>,
    _r: RelayAuth,
    Json(b): Json<RelayNotify>,
) -> ApiResult<Json<Value>> {
    let mid = b.machine_id.clone();
    let account_id: String = state
        .db
        .call(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT account_id FROM machines WHERE id = ?1",
                [&mid],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| ApiError::not_found("machine"))
        })
        .await?;
    notify(&state, account_id, b.machine_id, b.session_id, b.kind).await
}
