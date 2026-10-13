//! Hooks the relay calls, authenticated by `RELAY_TOKEN`. The relay reports
//! presence and checks tokens here; it never receives configuration or keys
//! (decision 0007 §3).

use axum::Json;
use axum::extract::State;
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::{RelayAuth, lookup_token};
use crate::error::{ApiError, ApiResult};

#[derive(Deserialize)]
pub struct Presence {
    machine_id: String,
    online: bool,
}

pub async fn presence(
    State(state): State<AppState>,
    _r: RelayAuth,
    Json(b): Json<Presence>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    state
        .db
        .call(move |c| {
            let n = if b.online {
                c.execute(
                    "UPDATE machines SET relay_online = 1, relay_at = ?1, last_seen_at = ?1 WHERE id = ?2",
                    params![now, b.machine_id],
                )?
            } else {
                c.execute(
                    "UPDATE machines SET relay_online = 0, relay_at = ?1 WHERE id = ?2",
                    params![now, b.machine_id],
                )?
            };
            if n == 0 {
                return Err(ApiError::not_found("machine"));
            }
            let (last, ro, at, needs): (Option<i64>, Option<bool>, Option<i64>, i64) = c.query_row(
                "SELECT last_seen_at, relay_online, relay_at,
                   (SELECT COUNT(*) FROM machine_sessions s WHERE s.machine_id = m.id AND s.needs_you = 1)
                 FROM machines m WHERE id = ?1",
                [&b.machine_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?;
            Ok(Json(json!({ "presence": super::machines::presence(now, last, ro, at, needs > 0) })))
        })
        .await
}

#[derive(Deserialize)]
pub struct Verify {
    token: String,
}

/// Who holds this token: the relay admits a node to its own machine id, and a
/// client to the machines of its own account.
pub async fn verify(
    State(state): State<AppState>,
    _r: RelayAuth,
    Json(b): Json<Verify>,
) -> ApiResult<Json<Value>> {
    let now = state.now();
    let (p, public_key) = state
        .db
        .call(move |c| {
            let Some(p) = lookup_token(c, now, &b.token)? else {
                return Ok(None);
            };
            // A node's paired key, so the relay can check the node's
            // signature over its challenge (harness decision 0045).
            let public_key: Option<String> = match &p.machine_id {
                Some(m) => c
                    .query_row("SELECT public_key FROM machines WHERE id = ?1", [m], |r| {
                        r.get(0)
                    })
                    .optional()?
                    .flatten(),
                None => None,
            };
            Ok(Some((p, public_key)))
        })
        .await?
        .ok_or_else(|| ApiError::unauthorized("unknown, revoked or expired token"))?;
    Ok(Json(json!({
        "account_id": p.account_id,
        "scope": p.scope.as_str(),
        "machine_id": p.machine_id,
        "public_key": public_key,
    })))
}
