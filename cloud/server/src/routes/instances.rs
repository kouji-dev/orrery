//! Cloud instances (decisions 0005, 0006, 0008): a VPS per request, priced
//! monthly, running `orrery node`.
//!
//! State machine:
//!
//! ```text
//! creating ──server running──▶ installing ──join token used──▶ joining ──first heartbeat──▶ ready
//!    │                             │                                                       │  ▲
//!    └──provider error / timeout───┴──────────────▶ failed            power-off ──▶ off ───┘  │ power-on
//! any state ──DELETE──▶ destroyed (server deleted, machine removed, billing ended)
//! ```
//!
//! Every transition appends a step, which is what the provisioning screen shows.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::{Scope, User, issue_token};
use crate::crypto::{new_token, sha256_hex};
use crate::error::{ApiError, ApiResult};
use crate::new_id;
use crate::provider::{
    CloudInitParams, CloudProvider, CreateServer, REGIONS, SIZES, ServerStatus, cloud_init,
    find_size,
};
use std::sync::Arc;

pub fn add_step(
    conn: &Connection,
    instance_id: &str,
    state: &str,
    detail: &str,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO instance_steps (instance_id, seq, state, detail, at)
         VALUES (?1, (SELECT COALESCE(MAX(seq), 0) + 1 FROM instance_steps WHERE instance_id = ?1), ?2, ?3, ?4)",
        params![instance_id, state, detail, now],
    )?;
    Ok(())
}

fn provider(state: &AppState) -> ApiResult<Arc<dyn CloudProvider>> {
    state.svc.provider.clone().ok_or_else(|| {
        ApiError::unavailable(
            "instances_not_configured",
            "cloud instances are off on this server: set HETZNER_TOKEN",
        )
    })
}

pub async fn sizes() -> Json<Value> {
    Json(json!({ "sizes": SIZES, "regions": REGIONS, "currency": "EUR" }))
}

const INSTANCE_COLS: &str =
    "id, name, size, region, provider, provider_server_id, ipv4, state, failure, machine_id,
    provider_cents, fee_cents, currency, created_at, destroyed_at";

fn instance_json(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let size: String = r.get(2)?;
    let provider_cents: i64 = r.get(10)?;
    let fee_cents: i64 = r.get(11)?;
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "name": r.get::<_, String>(1)?,
        "size": size,
        "size_label": find_size(&size).map(|s| s.label),
        "region": r.get::<_, String>(3)?,
        "provider": r.get::<_, String>(4)?,
        "provider_server_id": r.get::<_, Option<String>>(5)?,
        "ipv4": r.get::<_, Option<String>>(6)?,
        "state": r.get::<_, String>(7)?,
        "failure": r.get::<_, Option<String>>(8)?,
        "machine_id": r.get::<_, Option<String>>(9)?,
        "price": { "provider_cents": provider_cents, "fee_cents": fee_cents,
                   "monthly_cents": provider_cents + fee_cents, "currency": r.get::<_, String>(12)? },
        "created_at": r.get::<_, i64>(13)?,
        "destroyed_at": r.get::<_, Option<i64>>(14)?,
    }))
}

fn load(conn: &Connection, account_id: &str, id: &str) -> ApiResult<Value> {
    let mut v = conn
        .query_row(
            &format!("SELECT {INSTANCE_COLS} FROM instances WHERE id = ?1 AND account_id = ?2"),
            params![id, account_id],
            instance_json,
        )
        .optional()?
        .ok_or_else(|| ApiError::not_found("instance"))?;
    let mut st = conn.prepare(
        "SELECT seq, state, detail, at FROM instance_steps WHERE instance_id = ?1 ORDER BY seq",
    )?;
    let steps = st
        .query_map([id], |r| {
            Ok(
                json!({ "seq": r.get::<_, i64>(0)?, "state": r.get::<_, String>(1)?,
                       "detail": r.get::<_, String>(2)?, "at": r.get::<_, i64>(3)? }),
            )
        })?
        .collect::<Result<Vec<_>, _>>()?;
    v["steps"] = Value::Array(steps);
    Ok(v)
}

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    all: bool,
}

pub async fn list(
    State(state): State<AppState>,
    User(p): User,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let rows = state
        .db
        .call(move |c| {
            let mut st = c.prepare(&format!(
                "SELECT {INSTANCE_COLS} FROM instances WHERE account_id = ?1 AND (?2 OR state != 'destroyed')
                 ORDER BY created_at DESC"
            ))?;
            Ok(st.query_map(params![p.account_id, q.all], instance_json)?.collect::<Result<Vec<_>, _>>()?)
        })
        .await?;
    Ok(Json(json!({ "instances": rows })))
}

pub async fn get_one(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    state
        .db
        .call(move |c| load(c, &p.account_id, &id).map(Json))
        .await
}

#[derive(Deserialize)]
pub struct Create {
    name: String,
    size: String,
    region: Option<String>,
}

fn valid_instance_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 48
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !n.starts_with('-')
        && !n.ends_with('-')
}

pub async fn create(
    State(state): State<AppState>,
    User(p): User,
    Json(b): Json<Create>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let prov = provider(&state)?;
    if !valid_instance_name(&b.name) {
        return Err(ApiError::bad_request(
            "bad_name",
            "instance names use a-z, 0-9 and '-', up to 48 characters, like `cloud-orrery-2`",
        ));
    }
    let size = find_size(&b.size).ok_or_else(|| {
        let ids: Vec<&str> = SIZES.iter().map(|s| s.id).collect();
        ApiError::bad_request(
            "bad_size",
            format!(
                "size `{}` is unknown: use one of {}",
                b.size,
                ids.join(", ")
            ),
        )
    })?;
    let region = b.region.unwrap_or_else(|| REGIONS[0].to_string());
    if !REGIONS.contains(&region.as_str()) {
        return Err(ApiError::bad_request(
            "bad_region",
            format!(
                "region `{region}` is unknown: use one of {}",
                REGIONS.join(", ")
            ),
        ));
    }
    let id = new_id();
    let join_token = new_token("ocj");
    let now = state.now();
    let account_id = p.account_id.clone();
    let (iid, name, prov_name, jh) = (
        id.clone(),
        b.name.clone(),
        prov.name(),
        sha256_hex(&join_token),
    );
    let email: Option<String> = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let taken: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM instances WHERE account_id = ?1 AND name = ?2 AND state != 'destroyed')",
                params![account_id, name],
                |r| r.get(0),
            )?;
            if taken {
                return Err(ApiError::conflict("name_taken", format!("you already have an instance named `{name}`")));
            }
            tx.execute(
                "INSERT INTO instances (id, account_id, name, size, region, provider, state, join_token_hash,
                   provider_cents, fee_cents, currency, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'creating', ?7, ?8, ?9, ?10, ?11)",
                params![iid, account_id, name, size.id, region, prov_name, jh, size.provider_cents, size.fee_cents, size.currency, now],
            )?;
            add_step(&tx, &iid, "creating", &format!("requesting a {} server in {region}", size.label), now)?;
            let email = tx.query_row("SELECT email FROM accounts WHERE id = ?1", [&account_id], |r| r.get(0))?;
            tx.commit()?;
            Ok(email)
        })
        .await?;

    // Billing first: no server is created without its line item.
    if let Err(e) = start_billing(&state, &p.account_id, &id, &b.name, size, email.as_deref()).await
    {
        fail(
            &state,
            &id,
            &format!("billing could not start: {}", e.message),
        )
        .await;
        return Err(ApiError::upstream(format!(
            "billing could not start, nothing was created: {}",
            e.message
        )));
    }

    tokio::spawn(provision(state.clone(), id.clone(), join_token));
    let acct = p.account_id.clone();
    let v = state.db.call(move |c| load(c, &acct, &id)).await?;
    Ok((StatusCode::ACCEPTED, Json(v)))
}

async fn start_billing(
    state: &AppState,
    account_id: &str,
    instance_id: &str,
    name: &str,
    size: &crate::provider::Size,
    email: Option<&str>,
) -> ApiResult<()> {
    let billing = state.svc.billing.clone();
    let acct = account_id.to_string();
    let existing: Option<String> = state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT customer_id FROM billing_customers WHERE account_id = ?1",
                [acct],
                |r| r.get(0),
            )
            .optional()?)
        })
        .await?;
    let customer = match existing {
        Some(c) => c,
        None => {
            let cid = billing
                .ensure_customer(account_id, email)
                .await
                .map_err(ApiError::upstream)?;
            let (acct, c2) = (account_id.to_string(), cid.clone());
            state
                .db
                .call(move |c| {
                    Ok(c.execute(
                        "INSERT OR IGNORE INTO billing_customers (account_id, customer_id) VALUES (?1, ?2)",
                        params![acct, c2],
                    )?)
                })
                .await?;
            cid
        }
    };
    let description = format!(
        "Orrery Cloud instance {name} ({}, {} vCPU, {} GB)",
        size.label, size.vcpu, size.memory_gb
    );
    let external = billing
        .add_item(&customer, &description, size.total_cents, size.currency)
        .await
        .map_err(ApiError::upstream)?;
    let now = state.now();
    let (acct, iid, amount, cur) = (
        account_id.to_string(),
        instance_id.to_string(),
        size.total_cents,
        size.currency,
    );
    state
        .db
        .call(move |c| {
            Ok(c.execute(
                "INSERT INTO billing_items (id, account_id, instance_id, description, amount_cents, currency, external_id, started_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![new_id(), acct, iid, description, amount, cur, external, now],
            )?)
        })
        .await?;
    Ok(())
}

async fn end_billing(state: &AppState, instance_id: &str) {
    let iid = instance_id.to_string();
    let now = state.now();
    let items: Vec<(String, Option<String>)> = match state
        .db
        .call(move |c| {
            let mut st = c.prepare("SELECT id, external_id FROM billing_items WHERE instance_id = ?1 AND ended_at IS NULL")?;
            let rows = st.query_map([&iid], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await
    {
        Ok(v) => v,
        Err(_) => return,
    };
    for (id, external) in items {
        if let Some(ext) = external {
            if let Err(e) = state.svc.billing.end_item(&ext).await {
                tracing::error!(%ext, error = %e, "billing: could not end the item; ending it locally, reconcile by hand");
            }
        }
        let _ = state
            .db
            .call(move |c| {
                Ok(c.execute(
                    "UPDATE billing_items SET ended_at = ?1 WHERE id = ?2",
                    params![now, id],
                )?)
            })
            .await;
    }
}

/// Mark failed (unless already destroyed), delete any server, stop billing.
async fn fail(state: &AppState, instance_id: &str, why: &str) {
    let now = state.now();
    let (iid, why2) = (instance_id.to_string(), why.to_string());
    let server: Option<String> = state
        .db
        .call(move |c| {
            let n = c.execute(
                "UPDATE instances SET state = 'failed', failure = ?1, join_token_hash = NULL
                 WHERE id = ?2 AND state NOT IN ('destroyed', 'failed')",
                params![why2, iid],
            )?;
            if n == 1 {
                add_step(c, &iid, "failed", &why2, now)?;
            }
            Ok(c.query_row(
                "SELECT provider_server_id FROM instances WHERE id = ?1",
                [&iid],
                |r| r.get(0),
            )?)
        })
        .await
        .unwrap_or(None);
    if let (Some(sid), Some(prov)) = (server, state.svc.provider.clone()) {
        if let Err(e) = prov.destroy(&sid).await {
            tracing::error!(server = %sid, error = %e, "could not delete the server of a failed instance");
        }
    }
    end_billing(state, instance_id).await;
}

/// creating → installing, in the background.
pub async fn provision(state: AppState, instance_id: String, join_token: String) {
    let Ok(prov) = provider(&state) else { return };
    let iid = instance_id.clone();
    let row = state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT account_id, size, region FROM instances WHERE id = ?1",
                [iid],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )?)
        })
        .await;
    let Ok((account_id, size, region)) = row else {
        return;
    };
    let user_data = cloud_init(&CloudInitParams {
        instance_id: instance_id.clone(),
        cloud_url: state.cfg.base_url.clone(),
        relay_url: state.cfg.relay_url.clone(),
        join_token,
        install_url: state.cfg.install_url.clone(),
        image: state.cfg.image.clone(),
    });
    // Provider names are global to our project, so the user's name is a label.
    let req = CreateServer {
        name: format!("orrery-{}", instance_id.replace('-', "")),
        server_type: size,
        location: region,
        image: "ubuntu-24.04".into(),
        user_data,
        labels: BTreeMap::from([
            ("orrery-instance".into(), instance_id.clone()),
            ("orrery-account".into(), account_id),
        ]),
        firewall_id: state.cfg.hetzner_firewall_id.clone(),
    };
    let info = match prov.create_server(req).await {
        Ok(i) => i,
        Err(e) => {
            return fail(
                &state,
                &instance_id,
                &format!("the provider could not create the server: {e}"),
            )
            .await;
        }
    };
    let now = state.now();
    let (iid, sid, ip) = (instance_id.clone(), info.id.clone(), info.ipv4.clone());
    let current: Option<String> = state
        .db
        .call(move |c| {
            c.execute(
                "UPDATE instances SET provider_server_id = ?1, ipv4 = ?2 WHERE id = ?3",
                params![sid, ip, iid],
            )?;
            let st: String =
                c.query_row("SELECT state FROM instances WHERE id = ?1", [&iid], |r| {
                    r.get(0)
                })?;
            if st == "creating" {
                add_step(c, &iid, "creating", &format!("server {sid} created"), now)?;
            }
            Ok(Some(st))
        })
        .await
        .unwrap_or(None);
    if current.as_deref() == Some("destroyed") {
        // Destroyed while we waited for the provider.
        let _ = prov.destroy(&info.id).await;
        return;
    }
    for _ in 0..state.cfg.provision_max_polls {
        match prov.server_status(&info.id).await {
            Ok(ServerStatus::Running) => {
                let now = state.now();
                let iid = instance_id.clone();
                let image = state.cfg.image.clone();
                let _ = state
                    .db
                    .call(move |c| {
                        let n = c.execute("UPDATE instances SET state = 'installing' WHERE id = ?1 AND state = 'creating'", [&iid])?;
                        if n == 1 {
                            add_step(c, &iid, "installing", &format!("server running; installing orrery and pulling {image}"), now)?;
                        }
                        Ok(())
                    })
                    .await;
                return;
            }
            Ok(_) => {}
            Err(e) => tracing::warn!(instance = %instance_id, error = %e, "provider status"),
        }
        tokio::time::sleep(state.cfg.provision_poll).await;
    }
    fail(
        &state,
        &instance_id,
        "the server did not start in time; it was deleted and billing stopped",
    )
    .await;
}

#[derive(Deserialize)]
pub struct Join {
    join_token: String,
    public_key: String,
    os: Option<String>,
    node_version: Option<String>,
}

/// The instance's node trades its one-time join token for a node token.
pub async fn join(State(state): State<AppState>, Json(b): Json<Join>) -> ApiResult<Json<Value>> {
    if !super::pair::valid_public_key(&b.public_key) {
        return Err(ApiError::bad_request(
            "bad_public_key",
            "`public_key` must be base64 of a 32-byte ed25519 key",
        ));
    }
    let now = state.now();
    let hash = sha256_hex(&b.join_token);
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let row: Option<(String, String, String, String)> = tx
                .query_row(
                    "SELECT id, account_id, name, size FROM instances
                     WHERE join_token_hash = ?1 AND state IN ('creating', 'installing')",
                    [&hash],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            let Some((iid, account_id, name, size)) = row else {
                return Err(ApiError::unauthorized("this join token is unknown or was already used"));
            };
            let size_desc = find_size(&size).map(|s| format!("{} · {} vCPU · {} GB", s.label, s.vcpu, s.memory_gb));
            let machine_id = new_id();
            tx.execute(
                "INSERT INTO machines (id, account_id, name, kind, os, size, node_version, public_key, created_at)
                 VALUES (?1, ?2, ?3, 'instance', ?4, ?5, ?6, ?7, ?8)",
                params![machine_id, account_id, name, b.os, size_desc, b.node_version, b.public_key, now],
            )?;
            tx.execute(
                "UPDATE instances SET state = 'joining', machine_id = ?1, join_token_hash = NULL WHERE id = ?2",
                params![machine_id, iid],
            )?;
            add_step(&tx, &iid, "joining", "orrery installed; the node joined with its one-time token", now)?;
            let (_, token) = issue_token(&tx, now, &account_id, Scope::Node, Some(&machine_id), Some(&name), None)?;
            tx.commit()?;
            Ok(Json(json!({ "token_type": "bearer", "access_token": token, "scope": "node",
                            "account_id": account_id, "machine_id": machine_id, "instance_id": iid })))
        })
        .await
}

async fn instance_server(
    state: &AppState,
    account_id: &str,
    id: &str,
) -> ApiResult<(String, Option<String>)> {
    let (acct, iid) = (account_id.to_string(), id.to_string());
    state
        .db
        .call(move |c| {
            c.query_row(
                "SELECT state, provider_server_id FROM instances WHERE id = ?1 AND account_id = ?2",
                params![iid, acct],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| ApiError::not_found("instance"))
        })
        .await
}

async fn power(
    state: AppState,
    account_id: String,
    id: String,
    on: bool,
) -> ApiResult<Json<Value>> {
    let prov = provider(&state)?;
    let (st, server) = instance_server(&state, &account_id, &id).await?;
    let (from, to) = if on {
        ("off", "ready")
    } else {
        ("ready", "off")
    };
    if st != from {
        return Err(ApiError::conflict(
            "bad_state",
            format!("the instance is `{st}`; it must be `{from}` for this"),
        ));
    }
    let server = server.ok_or_else(|| ApiError::internal("instance without a server"))?;
    let r = if on {
        prov.power_on(&server).await
    } else {
        prov.power_off(&server).await
    };
    r.map_err(|e| ApiError::upstream(format!("the provider refused: {e}")))?;
    let now = state.now();
    let detail = if on {
        "powered on; the node reconnects on its own"
    } else {
        "powered off; the provider still bills a stopped server, so billing continues"
    };
    state
        .db
        .call(move |c| {
            c.execute(
                "UPDATE instances SET state = ?1 WHERE id = ?2",
                params![to, id],
            )?;
            add_step(c, &id, to, detail, now)?;
            load(c, &account_id, &id).map(Json)
        })
        .await
}

pub async fn power_off(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    power(state, p.account_id, id, false).await
}

pub async fn power_on(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    power(state, p.account_id, id, true).await
}

/// Delete the server, remove the machine, end billing.
pub async fn destroy(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let (st, server) = instance_server(&state, &p.account_id, &id).await?;
    if st == "destroyed" {
        return Err(ApiError::not_found("instance"));
    }
    if let Some(sid) = &server {
        let prov = provider(&state)?;
        prov.destroy(sid).await.map_err(|e| {
            ApiError::upstream(format!(
                "the provider could not delete the server, nothing changed; try again: {e}"
            ))
        })?;
    }
    let now = state.now();
    let (acct, iid) = (p.account_id.clone(), id.clone());
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let machine: Option<String> =
                tx.query_row("SELECT machine_id FROM instances WHERE id = ?1", [&iid], |r| r.get(0))?;
            tx.execute(
                "UPDATE instances SET state = 'destroyed', destroyed_at = ?1, join_token_hash = NULL, machine_id = NULL
                 WHERE id = ?2",
                params![now, iid],
            )?;
            add_step(&tx, &iid, "destroyed", "server deleted; billing stopped", now)?;
            if let Some(m) = machine {
                super::machines::forget_machine(&tx, now, &m)?;
            }
            tx.commit()?;
            Ok(())
        })
        .await?;
    end_billing(&state, &id).await;
    let v = state.db.call(move |c| load(c, &acct, &id)).await?;
    Ok(Json(v))
}
