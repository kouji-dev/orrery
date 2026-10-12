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
use crate::integrations::PushTarget;
use crate::new_id;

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
    if !b.endpoint.starts_with("https://") || b.endpoint.len() > 2048 {
        return Err(ApiError::bad_request(
            "bad_endpoint",
            "a push endpoint is the https URL from PushSubscription.endpoint",
        ));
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
    let (mut sent, mut failed) = (0, 0);
    for t in &targets {
        match state.svc.push.send(t, &payload).await {
            Ok(()) => sent += 1,
            Err(e) => {
                failed += 1;
                tracing::warn!(endpoint = %t.endpoint, error = %e, "push failed");
            }
        }
    }
    Ok(Json(json!({ "sent": sent, "failed": failed })))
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
                [mid],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| ApiError::not_found("machine"))
        })
        .await?;
    notify(&state, account_id, b.machine_id, b.session_id, b.kind).await
}
