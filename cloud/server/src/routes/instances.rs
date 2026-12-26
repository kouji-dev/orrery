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

use crate::sql::Connection;
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::User;
use crate::crypto::{new_token, sha256_hex};
use crate::currency;
use crate::error::{ApiError, ApiResult};
use crate::integrations::BillingLine;
use crate::new_id;
use crate::provider::{
    CLOUD_LABEL, CloudInitParams, CloudProvider, CreateFirewall, CreateServer, INSTANCE_LABEL,
    Labelled, REGIONS, ServerInfo, ServerStatus, cloud_init, find_size, sizes as size_catalogue,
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

#[derive(Deserialize)]
pub struct SizesQuery {
    currency: Option<String>,
}

/// Sizes in EUR (what is billed), each with its `display` price in the
/// person's currency: `?currency=`, else the signed-in account's, else EUR.
pub async fn sizes(
    State(state): State<AppState>,
    user: Option<User>,
    Query(q): Query<SizesQuery>,
) -> ApiResult<Json<Value>> {
    let cur = match (q.currency, user) {
        (Some(c), _) => currency::normalize(&c)
            .ok_or_else(|| bad_currency(&c))?
            .to_string(),
        (None, Some(User(p))) => {
            state
                .db
                .call(move |c| Ok(super::billing::display_currency(c, &p.account_id)?))
                .await?
        }
        (None, None) => currency::BILLING.to_string(),
    };
    let sizes: Vec<Value> = size_catalogue()
        .iter()
        .map(|s| {
            let mut v = serde_json::to_value(s).unwrap_or(Value::Null);
            v["display"] = currency::display(s.total_cents, &cur);
            v
        })
        .collect();
    Ok(Json(json!({
        "sizes": sizes,
        "regions": REGIONS,
        "currency": currency::BILLING,
        "display_currency": cur,
        "display_currencies": currency::supported(),
        "card_required": state.svc.billing.needs_card(),
    })))
}

pub fn bad_currency(c: &str) -> ApiError {
    ApiError::bad_request(
        "bad_currency",
        format!(
            "currency `{c}` is not offered: use one of {}",
            currency::supported().join(", ")
        ),
    )
}

/// Add what the row alone cannot say: the display price and the SSH keys.
fn decorate(conn: &Connection, account_id: &str, v: &mut Value) -> ApiResult<()> {
    let cur = super::billing::display_currency(conn, account_id)?;
    let monthly = v["price"]["monthly_cents"].as_i64().unwrap_or(0);
    v["price"]["display"] = currency::display(monthly, &cur);
    let id = v["id"].as_str().unwrap_or_default().to_string();
    v["ssh_keys"] = Value::Array(super::ssh::key_refs(conn, &id)?);
    Ok(())
}

const INSTANCE_COLS: &str =
    "id, name, size, region, provider, provider_server_id, ipv4, state, failure, machine_id,
    provider_cents, fee_cents, currency, created_at, destroyed_at";

fn instance_json(r: &crate::sql::Row<'_>) -> rusqlite::Result<Value> {
    let size: String = r.get(2)?;
    let provider_cents: i64 = r.get(10)?;
    let fee_cents: i64 = r.get(11)?;
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "name": r.get::<_, String>(1)?,
        "size": size,
        "size_label": find_size(&size).map(|s| s.label.clone()),
        "server_type": find_size(&size).map(|s| s.server_type.clone()),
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
    decorate(conn, account_id, &mut v)?;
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
            let mut rows = st.query_map(params![p.account_id, q.all], instance_json)?.collect::<Result<Vec<_>, _>>()?;
            for r in &mut rows {
                decorate(c, &p.account_id, r)?;
            }
            Ok(rows)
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
    /// Ids from `/ssh-keys`. None: no SSH, port 22 stays shut.
    #[serde(default)]
    ssh_keys: Vec<String>,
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
        let ids: Vec<&str> = size_catalogue().iter().map(|s| s.id.as_str()).collect();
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
    if state.svc.billing.needs_card() && !super::billing::has_card(&state, &p.account_id).await? {
        return Err(ApiError::new(
            StatusCode::PAYMENT_REQUIRED,
            "card_required",
            "add a card first: Settings → Billing → Add a card (POST /api/v1/billing/card)",
        ));
    }
    if super::billing::past_due(&state, &p.account_id).await? {
        return Err(ApiError::new(
            StatusCode::PAYMENT_REQUIRED,
            "past_due",
            "the last invoice was not paid: update the card in Settings → Billing, then create the instance again",
        ));
    }
    let id = new_id();
    let now = state.now();
    let account_id = p.account_id.clone();
    let ssh_keys = b.ssh_keys.clone();
    let (iid, name, prov_name) = (id.clone(), b.name.clone(), prov.name());
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            // Security review M5: in the same transaction as the insert, so a
            // closure either sees this instance (and waits) or refuses it.
            if crate::db::is_closing(&tx, &account_id)? {
                return Err(account_closing());
            }
            super::ssh::check_key_ids(&tx, &account_id, &ssh_keys)?;
            let taken: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM instances WHERE account_id = ?1 AND name = ?2 AND state != 'destroyed')",
                params![account_id, name],
                |r| r.get(0),
            )?;
            if taken {
                return Err(ApiError::conflict("name_taken", format!("you already have an instance named `{name}`")));
            }
            tx.execute(
                "INSERT INTO instances (id, account_id, name, size, region, provider, state,
                   provider_cents, fee_cents, currency, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'creating', ?7, ?8, ?9, ?10)",
                params![iid, account_id, name, size.id, region, prov_name, size.provider_cents, size.fee_cents, size.currency, now],
            )?;
            for k in &ssh_keys {
                tx.execute(
                    "INSERT INTO instance_ssh_keys (instance_id, key_id) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                    params![iid, k],
                )?;
            }
            add_step(&tx, &iid, "creating", &format!("requesting a {} server in {region}", size.label), now)?;
            tx.commit()?;
            Ok(())
        })
        .await?;

    // Billing first: no server is created without its line item.
    if let Err(e) = start_billing(&state, &p.account_id, &id, &b.name, size).await {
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

    // A labelled job (plan 13): if this replica dies mid-way, another (or
    // this one restarted) claims it once the lease runs out and resumes.
    let label = id.clone();
    state
        .db
        .call(move |c| {
            Ok(crate::jobs::enqueue(
                c,
                crate::jobs::PROVISION,
                &label,
                now,
                now,
            )?)
        })
        .await?;
    crate::jobs::spawn_now(&state, crate::jobs::PROVISION, &id);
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
) -> ApiResult<()> {
    let billing = state.svc.billing.clone();
    let customer = super::billing::customer_for(state, account_id).await?;
    let description = format!(
        "Orrery Cloud instance {name} ({}, {} vCPU, {} GB)",
        size.label, size.vcpu, size.memory_gb
    );
    let now = state.now();
    let line = BillingLine {
        instance_id: instance_id.to_string(),
        size: size.id.clone(),
        description: description.clone(),
        amount_cents: size.total_cents,
        currency: size.currency.to_string(),
        anchor: super::billing::next_invoice_ts(now),
    };
    let external = billing
        .add_item(&customer, &line)
        .await
        .map_err(ApiError::upstream)?;
    let (acct, iid, amount, cur) = (
        account_id.to_string(),
        instance_id.to_string(),
        size.total_cents,
        size.currency.clone(),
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
                // Left open: marked ended, it would bill on with nobody looking.
                tracing::error!(%ext, error = %e, "billing: could not end the item; kept open, the reconcile loop tries again");
                continue;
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

/// Delete any server, stop billing, then mark failed (unless already
/// destroyed): once a person sees `failed`, nothing is running or billed.
pub async fn fail(state: &AppState, instance_id: &str, why: &str) {
    let iid = instance_id.to_string();
    let server: Option<String> = state
        .db
        .call(move |c| {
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
    let now = state.now();
    let (iid, why2) = (instance_id.to_string(), why.to_string());
    let _ = state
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
            Ok(())
        })
        .await;
    drop_firewall(state, instance_id).await;
}

/// Delete the instance's own firewall once its server is gone. Hetzner
/// refuses while the firewall is still attached, so retry a few times.
async fn drop_firewall(state: &AppState, instance_id: &str) {
    let iid = instance_id.to_string();
    let fw: Option<String> = state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT provider_firewall_id FROM instances WHERE id = ?1",
                [&iid],
                |r| r.get(0),
            )
            .optional()?
            .flatten())
        })
        .await
        .unwrap_or(None);
    let (Some(fw), Some(prov)) = (fw, state.svc.provider.clone()) else {
        return;
    };
    let delay = state.cfg.provision_poll;
    let iid = instance_id.to_string();
    tokio::spawn(async move {
        for attempt in 1..=6 {
            match prov.delete_firewall(&fw).await {
                Ok(()) => return,
                Err(e) if attempt == 6 => {
                    tracing::error!(firewall = %fw, instance = %iid, error = %e, "could not delete the instance's firewall; delete it by hand");
                }
                Err(_) => tokio::time::sleep(delay * attempt).await,
            }
        }
    });
}

/// Why a provision stopped for an account being closed.
const CLOSING_ABORT: &str =
    "the account is being closed: nothing was left running and billing stopped";

/// 409 `account_closing` (security review M5).
fn account_closing() -> ApiError {
    ApiError::conflict(
        "account_closing",
        "this account is being closed: no instance can be created; nothing changed",
    )
}

/// Whether the account is being closed (or gone). A database error counts as
/// closing: the provisioner then stops rather than make a server it may miss.
async fn closing(state: &AppState, account_id: &str) -> bool {
    let acct = account_id.to_string();
    state
        .db
        .call(move |c| Ok(crate::db::is_closing(c, &acct)?))
        .await
        .unwrap_or(true)
}

/// creating → installing: a [`crate::jobs`] job, safe to run again. A run
/// first adopts what an earlier one made at the provider before it could
/// record it (found by its `orrery-instance` label) instead of making it twice.
pub async fn provision(state: AppState, instance_id: String) {
    let Ok(prov) = provider(&state) else { return };
    let iid = instance_id.clone();
    let row = state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT account_id, size, region, state, provider_firewall_id, provider_server_id, ipv4,
                   EXISTS(SELECT 1 FROM billing_items b WHERE b.instance_id = i.id AND b.ended_at IS NULL)
                 FROM instances i WHERE id = ?1",
                [&iid],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, Option<String>>(6)?,
                        r.get::<_, bool>(7)?,
                    ))
                },
            )
            .optional()?)
        })
        .await;
    let Ok(Some((account_id, size, region, st, fw_id, server_id, ipv4, billed))) = row else {
        return;
    };
    // Past `creating` (or failed, destroyed): nothing is left to do here.
    if st != "creating" {
        return;
    }
    if closing(&state, &account_id).await {
        return fail(&state, &instance_id, CLOSING_ABORT).await;
    }
    // Billing first, always (`create` starts it before the job): a resumed
    // run never makes a server nobody bills.
    if !billed {
        return fail(
            &state,
            &instance_id,
            "billing never started for this instance; nothing was left running",
        )
        .await;
    }
    // The VPS is created as the size's provider server type, which the
    // catalogue may have moved since the instance was ordered (`CLOUD_SIZES`).
    let Some(server_type) = find_size(&size).map(|s| s.server_type.clone()) else {
        return fail(
            &state,
            &instance_id,
            &format!("size `{size}` is not in the size catalogue (CLOUD_SIZES) any more: create the instance again with a size it lists"),
        )
        .await;
    };
    let cloud = crate::provider::cloud_label(&state.cfg.base_url);
    let labels = BTreeMap::from([
        (INSTANCE_LABEL.to_string(), instance_id.clone()),
        (CLOUD_LABEL.to_string(), cloud.clone()),
    ]);
    // What a run that died made before it could say so.
    let found: Vec<Labelled> = if fw_id.is_none() || server_id.is_none() {
        match prov.list_labelled(&cloud).await {
            Ok(all) => all
                .into_iter()
                .filter(|r| r.instance == instance_id)
                .collect(),
            Err(e) => {
                tracing::warn!(instance = %instance_id, error = %e, "provision: could not list the provider's resources; a server an earlier run made may be made twice");
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };
    let adopt = |firewall: bool| found.iter().find(|r| r.firewall == firewall).cloned();
    let iid = instance_id.clone();
    let ssh_keys = state
        .db
        .call(move |c| Ok(super::ssh::keys_for_instance(c, &iid)?))
        .await
        .unwrap_or_default();
    let firewall = match fw_id.or_else(|| adopt(true).map(|r| r.id)) {
        Some(f) => f,
        // Decision 0008: nothing reaches the instance; owner SSH only if keys were given.
        None => match prov
            .create_firewall(CreateFirewall {
                name: format!("orrery-{}", instance_id.replace('-', "")),
                allow_ssh: !ssh_keys.is_empty(),
                labels: labels.clone(),
            })
            .await
        {
            Ok(f) => f,
            Err(e) => {
                return fail(
                    &state,
                    &instance_id,
                    &format!("the provider could not create the firewall: {e}"),
                )
                .await;
            }
        },
    };
    let (iid, fw) = (instance_id.clone(), firewall.clone());
    let _ = state
        .db
        .call(move |c| {
            Ok(c.execute(
                "UPDATE instances SET provider_firewall_id = ?1 WHERE id = ?2",
                params![fw, iid],
            )?)
        })
        .await;
    let existing = server_id.map(|id| ServerInfo { id, ipv4 }).or_else(|| {
        adopt(false).map(|r| ServerInfo {
            id: r.id,
            ipv4: r.ipv4,
        })
    });
    let info = match existing {
        Some(info) => info,
        None => {
            match create_server(
                &state,
                &prov,
                &instance_id,
                (&account_id, &size, &region, &server_type),
                firewall,
                ssh_keys,
                labels,
            )
            .await
            {
                Ok(info) => info,
                Err(why) => return fail(&state, &instance_id, &why).await,
            }
        }
    };
    after_create(&state, &prov, &instance_id, &account_id, info).await;
}

/// A fresh join token (its hash stored first), then the server.
async fn create_server(
    state: &AppState,
    prov: &Arc<dyn CloudProvider>,
    instance_id: &str,
    (account_id, size, region, server_type): (&str, &str, &str, &str),
    firewall: String,
    ssh_keys: Vec<String>,
    mut labels: BTreeMap<String, String>,
) -> Result<ServerInfo, String> {
    let join_token = new_token("ocj");
    let (iid, jh) = (instance_id.to_string(), sha256_hex(&join_token));
    state
        .db
        .call(move |c| {
            Ok(c.execute(
                "UPDATE instances SET join_token_hash = ?1 WHERE id = ?2 AND state = 'creating'",
                params![jh, iid],
            )?)
        })
        .await
        .map_err(|e| format!("could not store the join token: {}", e.message))?;
    let mut firewall_ids = vec![firewall];
    firewall_ids.extend(state.cfg.hetzner_firewall_id.clone());
    let user_data = cloud_init(&CloudInitParams {
        instance_id: instance_id.to_string(),
        cloud_url: state.cfg.base_url.clone(),
        relay_url: state.cfg.relay_url.clone(),
        join_token,
        install_url: state.cfg.install_url.clone(),
        image: state.cfg.image.clone(),
        ssh_keys,
        size: size.to_string(),
    });
    // Provider names are global to our project, so the user's name is a label.
    let req = CreateServer {
        name: format!("orrery-{}", instance_id.replace('-', "")),
        server_type: server_type.to_string(),
        location: region.to_string(),
        image: "ubuntu-24.04".into(),
        user_data,
        labels: {
            labels.insert("orrery-account".into(), account_id.to_string());
            labels
        },
        firewall_ids,
    };
    // The last moment before a server exists: an account being closed gets none.
    if closing(state, account_id).await {
        return Err(CLOSING_ABORT.into());
    }
    prov.create_server(req)
        .await
        .map_err(|e| format!("the provider could not create the server: {e}"))
}

/// The server exists: record it, then wait for it to run.
async fn after_create(
    state: &AppState,
    prov: &Arc<dyn CloudProvider>,
    instance_id: &str,
    account_id: &str,
    info: ServerInfo,
) {
    let (state, instance_id, account_id) = (
        state.clone(),
        instance_id.to_string(),
        account_id.to_string(),
    );
    let now = state.now();
    let (iid, sid, ip) = (instance_id.clone(), info.id.clone(), info.ipv4.clone());
    let acct = account_id.clone();
    let current: Option<(String, bool)> = state
        .db
        .call(move |c| {
            c.execute(
                "UPDATE instances SET provider_server_id = ?1, ipv4 = COALESCE(?2, ipv4) WHERE id = ?3",
                params![sid, ip, iid],
            )?;
            let st: Option<String> = c
                .query_row("SELECT state FROM instances WHERE id = ?1", [&iid], |r| {
                    r.get(0)
                })
                .optional()?;
            let Some(st) = st else { return Ok(None) };
            let closing = crate::db::is_closing(c, &acct)?;
            if st == "creating" && !closing {
                add_step(c, &iid, "creating", &format!("server {sid} created"), now)?;
            }
            Ok(Some((st, closing)))
        })
        .await
        .unwrap_or(None);
    match current {
        // Destroyed while we waited for the provider, or the account (and
        // the row with it) is gone: nothing may keep this server.
        Some((st, _)) if st == "destroyed" => {
            let _ = prov.destroy(&info.id).await;
            return;
        }
        None => {
            if let Err(e) = prov.destroy(&info.id).await {
                tracing::error!(server = %info.id, instance = %instance_id, error = %e,
                    "the instance's row is gone; could not delete its server, delete it by hand");
            }
            return;
        }
        // The account began closing while the server was made (M5).
        Some((_, true)) => return fail(&state, &instance_id, CLOSING_ABORT).await,
        Some(_) => {}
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
    /// `{host, home}` (plan 14).
    fingerprint: Option<super::identity::Fingerprint>,
}

/// The instance's node trades its one-time join token for a node token. Its
/// machine is the instance's `default` home: a rebuild of the same instance
/// keeps the machine and swaps the key (`resolution: "took_over"`).
pub async fn join(State(state): State<AppState>, Json(b): Json<Join>) -> ApiResult<Json<Value>> {
    if !super::pair::valid_public_key(&b.public_key) {
        return Err(ApiError::bad_request(
            "bad_public_key",
            "`public_key` must be base64 of a 32-byte ed25519 key",
        ));
    }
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
            let joined = super::identity::resolve(
                &tx,
                now,
                dev,
                &super::identity::JoinReq {
                    account: &account_id,
                    kind: "instance",
                    public_key: &b.public_key,
                    name: Some(&name),
                    os: b.os.as_deref(),
                    node_version: b.node_version.as_deref(),
                    size: size_desc.as_deref(),
                    fp: b.fingerprint.as_ref().map(|f| f.salted(&account_id)),
                    take_over: false,
                    instance_id: Some(&iid),
                    home: Some("default"),
                },
            )?;
            let machine_id = joined.machine_id.clone();
            tx.execute(
                "UPDATE instances SET state = 'joining', machine_id = ?1, join_token_hash = NULL WHERE id = ?2",
                params![machine_id, iid],
            )?;
            add_step(&tx, &iid, "joining", "orrery installed; the node joined with its one-time token", now)?;
            let token = super::identity::fresh_node_token(&tx, now, &account_id, &machine_id, &joined.machine_name)?;
            tx.commit()?;
            Ok(Json(json!({ "token_type": "bearer", "access_token": token, "scope": "node",
                            "account_id": account_id, "machine_id": machine_id, "instance_id": iid,
                            "machine_name": joined.machine_name, "resolution": joined.resolution })))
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

/// Power an instance on (`POST /sessions/:id/continue` uses it too).
pub async fn power_on_inner(
    state: &AppState,
    account_id: String,
    id: String,
) -> ApiResult<Json<Value>> {
    power(state.clone(), account_id, id, true, POWERED_ON).await
}

const POWERED_ON: &str = "powered on; the node reconnects on its own";
const POWERED_OFF: &str =
    "powered off; the provider still bills a stopped server, so billing continues";

/// An unpaid instance stays off (`crate::unpaid`): else a click undoes the power-off.
async fn check_paid(state: &AppState, account_id: &str, id: &str) -> ApiResult<()> {
    if super::billing::past_due(state, account_id).await? {
        return Err(ApiError::new(
            StatusCode::PAYMENT_REQUIRED,
            "past_due",
            "the last invoice was not paid: pay it or update the card in Settings → Billing, then power the instance on",
        ));
    }
    let id = id.to_string();
    let ended: bool = state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM billing_items WHERE instance_id = ?1)
                   AND NOT EXISTS(SELECT 1 FROM billing_items WHERE instance_id = ?1 AND ended_at IS NULL)",
                [&id],
                |r| r.get(0),
            )?)
        })
        .await?;
    if ended {
        return Err(ApiError::new(
            StatusCode::PAYMENT_REQUIRED,
            "subscription_ended",
            "the subscription of this instance ended, so it stays off: destroy it and create a new one",
        ));
    }
    Ok(())
}

/// Power on or off. The answer adds `machines`: the names of the machines
/// on the instance it starts or stops (decision 0026 §4).
pub async fn power(
    state: AppState,
    account_id: String,
    id: String,
    on: bool,
    detail: &'static str,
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
    if on {
        check_paid(&state, &account_id, &id).await?;
    }
    let server = server.ok_or_else(|| ApiError::internal("instance without a server"))?;
    let r = if on {
        prov.power_on(&server).await
    } else {
        prov.power_off(&server).await
    };
    r.map_err(|e| ApiError::upstream(format!("the provider refused: {e}")))?;
    let now = state.now();
    state
        .db
        .call(move |c| {
            c.execute(
                "UPDATE instances SET state = ?1 WHERE id = ?2",
                params![to, id],
            )?;
            if on {
                c.execute(
                    "UPDATE instances SET unpaid_off_at = NULL WHERE id = ?1",
                    [&id],
                )?;
            }
            add_step(c, &id, to, detail, now)?;
            let host: Option<String> = c
                .query_row("SELECT id FROM hosts WHERE instance_id = ?1", [&id], |r| {
                    r.get(0)
                })
                .optional()?;
            if let Some(h) = &host {
                crate::events::host(c, &account_id, h, now)?;
            }
            let mut v = load(c, &account_id, &id)?;
            v["machines"] = json!(super::identity::instance_machine_names(c, &id)?);
            Ok(Json(v))
        })
        .await
}

pub async fn power_off(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    power(state, p.account_id, id, false, POWERED_OFF).await
}

pub async fn power_on(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    power(state, p.account_id, id, true, POWERED_ON).await
}

/// Delete the server, remove the machine, end billing.
pub async fn destroy(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    destroy_inner(&state, &p.account_id, &id).await.map(Json)
}

/// [`destroy`], for a person's request and for an instance nobody pays (`crate::unpaid`).
///
/// # Errors
///
/// 404 when it is gone already, 502 when the provider refused (nothing changed).
pub async fn destroy_inner(state: &AppState, account_id: &str, id: &str) -> ApiResult<Value> {
    let id = id.to_string();
    let (st, server) = instance_server(state, account_id, &id).await?;
    if st == "destroyed" {
        return Err(ApiError::not_found("instance"));
    }
    if let Some(sid) = &server {
        let prov = provider(state)?;
        prov.destroy(sid).await.map_err(|e| {
            ApiError::upstream(format!(
                "the provider could not delete the server, nothing changed; try again: {e}"
            ))
        })?;
    }
    let now = state.now();
    let (acct, iid) = (account_id.to_string(), id.clone());
    let acct2 = acct.clone();
    let machine = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let machine: Option<String> =
                tx.query_row("SELECT machine_id FROM instances WHERE id = ?1", [&iid], |r| r.get(0))?;
            // Every machine on the instance goes with it (decision 0026 §4).
            let others: Vec<String> = tx
                .prepare("SELECT m.id FROM machines m JOIN hosts h ON h.id = m.host_id WHERE h.instance_id = ?1")?
                .query_map([&iid], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            tx.execute(
                "UPDATE instances SET state = 'destroyed', destroyed_at = ?1, join_token_hash = NULL, machine_id = NULL
                 WHERE id = ?2",
                params![now, iid],
            )?;
            add_step(&tx, &iid, "destroyed", "server deleted; billing stopped", now)?;
            let mut gone: Vec<String> = machine.into_iter().collect();
            for o in others {
                if !gone.contains(&o) {
                    gone.push(o);
                }
            }
            for m in &gone {
                super::machines::forget_machine(&tx, now, m)?;
            }
            let host: Option<String> = tx
                .query_row("SELECT id FROM hosts WHERE instance_id = ?1", [&iid], |r| r.get(0))
                .optional()?;
            if let Some(h) = host {
                tx.execute("DELETE FROM hosts WHERE id = ?1", [&h])?;
                crate::events::host(&tx, &acct2, &h, now)?;
            }
            tx.commit()?;
            Ok(gone)
        })
        .await?;
    if !machine.is_empty() {
        // The instance's node sockets and their clients close now (security
        // review M1).
        let targets: Vec<_> = machine
            .into_iter()
            .map(crate::integrations::RevokeTarget::MachineId)
            .collect();
        crate::integrations::revoke_on_relay(state.svc.relay.as_ref(), &targets).await;
    }
    drop_firewall(state, &id).await;
    end_billing(state, &id).await;
    state.db.call(move |c| load(c, &acct, &id)).await
}

/// An instance still `creating` this long after it was ordered, with no
/// provision job pending, has lost its provisioner: the reconcile loop
/// re-arms the job (seconds; past `create`'s billing step by far).
const RESUME_AFTER: i64 = 300;

/// How long an instance may stay `installing`, from its creation, before the
/// reconcile loop fails it.
pub const INSTALL_DEADLINE: i64 = 1800;

/// What one reconcile round did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reconciled {
    /// Provisions given back their job.
    pub resumed: usize,
    pub servers_deleted: usize,
    pub firewalls_deleted: usize,
    /// Labelled resources with no instance row: kept and logged, never
    /// deleted (after a restore they are live customers' servers).
    pub unknown: usize,
    /// Instances failed for staying in `installing` past [`INSTALL_DEADLINE`].
    pub failed_installs: usize,
}

/// The reconcile loop (plan 13; the `reconcile` job, every five minutes):
///
/// - an instance stuck in `creating` whose provision job is not pending gets
///   it back, so the provision resumes (or fails after five tries);
/// - a server or firewall labelled for an instance that no longer owns it
///   (the row is `destroyed` or `failed`, or records another id) is deleted
///   at the provider. A `creating` instance's resources are its provision's
///   to adopt, never touched here. One whose row is gone is only logged: a
///   database restored from a backup has lost rows of live, paid instances.
///
/// # Errors
///
/// A database error, or the provider's listing failed (nothing deleted).
pub async fn reconcile(state: &AppState) -> Result<Reconciled, String> {
    let now = state.now();
    let mut out = Reconciled {
        resumed: state
            .db
            .call(move |c| {
                let stuck: Vec<String> = c
                    .prepare(
                        "SELECT id FROM instances WHERE state = 'creating' AND created_at < ?1",
                    )?
                    .query_map([now - RESUME_AFTER], |r| r.get(0))?
                    .collect::<Result<_, _>>()?;
                let mut n = 0;
                for id in &stuck {
                    n += usize::from(crate::jobs::rearm(c, crate::jobs::PROVISION, id, now)?);
                }
                Ok(n)
            })
            .await
            .map_err(|e| e.message)?,
        ..Reconciled::default()
    };
    if out.resumed > 0 {
        tracing::info!(instances = out.resumed, "reconcile: provisions resumed");
    }
    // A server that never finished installing bills for nothing: it fails,
    // which deletes it and ends its billing.
    let stuck: Vec<String> = state
        .db
        .call(move |c| {
            Ok(c.prepare(
                "SELECT id FROM instances WHERE state = 'installing' AND created_at < ?1",
            )?
            .query_map([now - INSTALL_DEADLINE], |r| r.get(0))?
            .collect::<Result<_, _>>()?)
        })
        .await
        .map_err(|e| e.message)?;
    for id in &stuck {
        fail(
            state,
            id,
            "it did not finish installing within 30 minutes; create it again",
        )
        .await;
    }
    out.failed_installs = stuck.len();
    // Billing a cancel did not reach: tried again until Stripe confirms.
    let open: Vec<String> = state
        .db
        .call(move |c| {
            Ok(c.prepare(
                "SELECT DISTINCT b.instance_id FROM billing_items b JOIN instances i ON i.id = b.instance_id
                 WHERE b.ended_at IS NULL AND i.state IN ('destroyed', 'failed')",
            )?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?)
        })
        .await
        .map_err(|e| e.message)?;
    for id in &open {
        end_billing(state, id).await;
    }
    let Some(prov) = state.svc.provider.clone() else {
        return Ok(out);
    };
    let found = prov
        .list_labelled(&crate::provider::cloud_label(&state.cfg.base_url))
        .await?;
    let ids: Vec<String> = found.iter().map(|r| r.instance.clone()).collect();
    let owners: std::collections::HashMap<String, (String, Option<String>, Option<String>)> = state
        .db
        .call(move |c| {
            let mut m = std::collections::HashMap::new();
            for id in &ids {
                if let Some(row) = c
                    .query_row(
                        "SELECT state, provider_server_id, provider_firewall_id FROM instances WHERE id = ?1",
                        [id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()?
                {
                    m.insert(id.clone(), row);
                }
            }
            Ok(m)
        })
        .await
        .map_err(|e| e.message)?;
    for r in found {
        let orphan = match owners.get(&r.instance) {
            None => {
                tracing::error!(kind = if r.firewall { "firewall" } else { "server" }, id = %r.id,
                    instance = %r.instance,
                    "reconcile: a labelled resource has no instance row (a restored database?); kept, delete it by hand if it is not a customer's");
                out.unknown += 1;
                false
            }
            Some((st, _, _)) if st == "creating" => false,
            Some((st, _, _)) if st == "destroyed" || st == "failed" => true,
            Some((_, _, fw)) if r.firewall => fw.as_deref() != Some(r.id.as_str()),
            Some((_, server, _)) => server.as_deref() != Some(r.id.as_str()),
        };
        if !orphan {
            continue;
        }
        let kind = if r.firewall { "firewall" } else { "server" };
        let done = if r.firewall {
            prov.delete_firewall(&r.id).await
        } else {
            prov.destroy(&r.id).await
        };
        match done {
            Ok(()) => {
                tracing::warn!(kind, id = %r.id, instance = %r.instance, "reconcile: deleted an orphan");
                if r.firewall {
                    out.firewalls_deleted += 1;
                } else {
                    out.servers_deleted += 1;
                }
            }
            // A firewall stays attached a while after its server went: next round.
            Err(e) => {
                tracing::warn!(kind, id = %r.id, error = %e, "reconcile: could not delete an orphan")
            }
        }
    }
    Ok(out)
}
