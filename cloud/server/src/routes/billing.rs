//! Billing (decision 0005): one monthly line item per live instance, the
//! provider's price plus our fee. Invoices fall on the 1st of each month (UTC).
//!
//! With Stripe ([`crate::stripe`]) each line is a subscription; the card on
//! file is added on Stripe's hosted page (`POST /billing/card`) and reported
//! back by the webhook (`POST /billing/stripe/webhook`), which is also how a
//! failed payment or a subscription cancelled in Stripe's dashboard lands here.

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use chrono::{DateTime, Datelike, NaiveDate};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::User;
use crate::currency;
use crate::error::{ApiError, ApiResult};

fn first_of_next_month(now: i64) -> Option<NaiveDate> {
    let d = DateTime::from_timestamp(now, 0)
        .map(|t| t.date_naive())
        .unwrap_or_default();
    let (y, m) = if d.month() == 12 {
        (d.year() + 1, 1)
    } else {
        (d.year(), d.month() + 1)
    };
    NaiveDate::from_ymd_opt(y, m, 1)
}

/// The 1st of the month after `now` (UTC), as `YYYY-MM-DD`.
pub fn next_invoice_date(now: i64) -> String {
    first_of_next_month(now)
        .map(|d| d.to_string())
        .unwrap_or_default()
}

/// The same day as unix seconds (midnight UTC): Stripe's billing anchor.
pub fn next_invoice_ts(now: i64) -> i64 {
    first_of_next_month(now)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|t| t.and_utc().timestamp())
        .unwrap_or(now)
}

/// The account's display currency.
pub fn display_currency(
    conn: &crate::sql::Connection,
    account_id: &str,
) -> rusqlite::Result<String> {
    Ok(conn
        .query_row(
            "SELECT display_currency FROM accounts WHERE id = ?1",
            [account_id],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .unwrap_or_else(|| currency::BILLING.into()))
}

/// The billing customer for an account, created on first use.
pub async fn customer_for(state: &AppState, account_id: &str) -> ApiResult<String> {
    let acct = account_id.to_string();
    let existing: Option<(String, Option<String>)> = state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT b.customer_id, a.email FROM accounts a
                 LEFT JOIN billing_customers b ON b.account_id = a.id WHERE a.id = ?1",
                [&acct],
                |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?,
                        r.get::<_, Option<String>>(1)?,
                    ))
                },
            )
            .optional()?
            .map(|(c, e)| (c.unwrap_or_default(), e)))
        })
        .await?;
    let (existing, email) = existing.ok_or_else(|| ApiError::not_found("account"))?;
    if !existing.is_empty() {
        return Ok(existing);
    }
    let cid = state
        .svc
        .billing
        .ensure_customer(account_id, email.as_deref())
        .await
        .map_err(ApiError::upstream)?;
    let (acct, c2) = (account_id.to_string(), cid.clone());
    state
        .db
        .call(move |c| {
            Ok(c.execute(
                "INSERT INTO billing_customers (account_id, customer_id) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                params![acct, c2],
            )?)
        })
        .await?;
    Ok(cid)
}

/// Whether the account has a card on file.
pub async fn has_card(state: &AppState, account_id: &str) -> ApiResult<bool> {
    let acct = account_id.to_string();
    state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM billing_cards WHERE account_id = ?1)",
                [&acct],
                |r| r.get(0),
            )?)
        })
        .await
}

/// Whether the account's last invoice failed and has not been paid since.
pub async fn past_due(state: &AppState, account_id: &str) -> ApiResult<bool> {
    let acct = account_id.to_string();
    state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM billing_customers WHERE account_id = ?1 AND status = 'past_due')",
                [&acct],
                |r| r.get(0),
            )?)
        })
        .await
}

pub async fn summary(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    let now = state.now();
    let provider = state.svc.billing.name();
    let needs_card = state.svc.billing.needs_card();
    let (items, card, status, display_cur) = state
        .db
        .call(move |c| {
            let mut st = c.prepare(
                "SELECT b.instance_id, i.name, i.size, b.description, b.amount_cents, b.currency, b.started_at
                 FROM billing_items b LEFT JOIN instances i ON i.id = b.instance_id
                 WHERE b.account_id = ?1 AND b.ended_at IS NULL ORDER BY b.started_at",
            )?;
            let display_cur = display_currency(c, &p.account_id)?;
            let rows = st
                .query_map(params![p.account_id], |r| {
                    let amount: i64 = r.get(4)?;
                    Ok(json!({
                        "instance_id": r.get::<_, String>(0)?,
                        "instance_name": r.get::<_, Option<String>>(1)?,
                        "size": r.get::<_, Option<String>>(2)?,
                        "description": r.get::<_, String>(3)?,
                        "amount_cents": amount,
                        "currency": r.get::<_, String>(5)?,
                        "started_at": r.get::<_, i64>(6)?,
                        "display": currency::display(amount, &display_cur),
                    }))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let card = c
                .query_row(
                    "SELECT brand, last4, exp_month, exp_year, updated_at FROM billing_cards WHERE account_id = ?1",
                    [&p.account_id],
                    |r| {
                        Ok(json!({
                            "brand": r.get::<_, String>(0)?,
                            "last4": r.get::<_, String>(1)?,
                            "exp_month": r.get::<_, i64>(2)?,
                            "exp_year": r.get::<_, i64>(3)?,
                            "updated_at": r.get::<_, i64>(4)?,
                        }))
                    },
                )
                .optional()?;
            let status: Option<String> = c
                .query_row(
                    "SELECT status FROM billing_customers WHERE account_id = ?1",
                    [&p.account_id],
                    |r| r.get(0),
                )
                .optional()?;
            Ok((rows, card, status.unwrap_or_else(|| "ok".into()), display_cur))
        })
        .await?;
    let total: i64 = items
        .iter()
        .filter_map(|i| i["amount_cents"].as_i64())
        .sum();
    Ok(Json(json!({
        "currency": currency::BILLING,
        "items": items,
        "total_cents": total,
        "display": currency::display(total, &display_cur),
        "next_invoice_date": next_invoice_date(now),
        "provider": provider,
        "card": card,
        "card_required": needs_card,
        "status": status,
    })))
}

/// A hosted page to put a card on file; the person comes back to Settings.
pub async fn card_setup(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    let customer = customer_for(&state, &p.account_id).await?;
    let back = format!("{}/settings", state.cfg.base_url);
    let url = state
        .svc
        .billing
        .card_setup_url(&customer, &back)
        .await
        .map_err(|e| ApiError::upstream(format!("could not open the card page: {e}")))?;
    Ok(Json(json!({ "url": url })))
}

/// Stripe's webhook. Signature first (`STRIPE_WEBHOOK_SECRET`), then each
/// event once (`billing_events`). Unknown event types are acknowledged.
pub async fn stripe_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    let secret = state.cfg.stripe_webhook_secret.clone().ok_or_else(|| {
        ApiError::unavailable(
            "webhook_not_configured",
            "the Stripe webhook is off: set STRIPE_WEBHOOK_SECRET",
        )
    })?;
    let sig = headers
        .get("stripe-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    crate::stripe::verify_signature(&secret, sig, &body, state.now())
        .map_err(|e| ApiError::bad_request("bad_signature", e))?;
    let event: Value = serde_json::from_slice(&body)
        .map_err(|_| ApiError::bad_request("bad_event", "the event is not JSON"))?;
    let id = event["id"].as_str().unwrap_or_default().to_string();
    let kind = event["type"].as_str().unwrap_or_default().to_string();
    if id.is_empty() || kind.is_empty() {
        return Err(ApiError::bad_request(
            "bad_event",
            "the event has no id or type",
        ));
    }
    let obj = event["data"]["object"].clone();
    let now = state.now();
    let eid = id.clone();
    let seen = state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM billing_events WHERE id = ?1)",
                [&eid],
                |r| r.get(0),
            )?)
        })
        .await?;
    if seen {
        return Ok(Json(json!({ "received": true, "duplicate": true })));
    }
    let customer = obj["customer"].as_str().map(str::to_string);
    let handled = match kind.as_str() {
        "payment_method.attached" => {
            let (Some(customer), Some(pm)) =
                (customer.clone(), obj["id"].as_str().map(str::to_string))
            else {
                return Ok(Json(json!({ "received": true, "ignored": "no customer" })));
            };
            let card = &obj["card"];
            let (brand, last4) = (
                card["brand"].as_str().unwrap_or("card").to_string(),
                card["last4"].as_str().unwrap_or("????").to_string(),
            );
            let (m, y) = (
                card["exp_month"].as_i64().unwrap_or(0),
                card["exp_year"].as_i64().unwrap_or(0),
            );
            let pm2 = pm.clone();
            let cust = customer.clone();
            let found = state
                .db
                .call(move |c| {
                    let acct: Option<String> = c
                        .query_row(
                            "SELECT account_id FROM billing_customers WHERE customer_id = ?1",
                            [&cust],
                            |r| r.get(0),
                        )
                        .optional()?;
                    let Some(acct) = acct else { return Ok(false) };
                    c.execute(
                        "INSERT INTO billing_cards (account_id, brand, last4, exp_month, exp_year, external_id, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                         ON CONFLICT (account_id) DO UPDATE SET brand = excluded.brand, last4 = excluded.last4,
                           exp_month = excluded.exp_month, exp_year = excluded.exp_year,
                           external_id = excluded.external_id, updated_at = excluded.updated_at",
                        params![acct, brand, last4, m, y, pm2, now],
                    )?;
                    Ok(true)
                })
                .await?;
            if found {
                if let Err(e) = state.svc.billing.set_default_card(&customer, &pm).await {
                    tracing::warn!(error = %e, "billing: could not make the new card the default");
                }
            }
            found
        }
        "customer.subscription.deleted" => {
            let sub = obj["id"].as_str().unwrap_or_default().to_string();
            state
                .db
                .call(move |c| {
                    Ok(c.execute(
                        "UPDATE billing_items SET ended_at = ?1 WHERE external_id = ?2 AND ended_at IS NULL",
                        params![now, sub],
                    )? > 0)
                })
                .await?
        }
        "invoice.payment_failed" | "invoice.paid" => {
            let status = if kind == "invoice.paid" {
                "ok"
            } else {
                "past_due"
            };
            // Stripe may send events late or out of order: an old failure must not undo a
            // payment, nor one of the same second (`created` is in seconds).
            let made = event["created"].as_i64().unwrap_or(now);
            match customer {
                Some(cust) => {
                    state
                        .db
                        .call(move |c| {
                            // Paid: what was powered off for it comes back on now.
                            if status == "ok" {
                                crate::jobs::soon(c, crate::jobs::SWEEP_UNPAID, now)?;
                            }
                            let newer = if status == "ok" { "<=" } else { "<" };
                            Ok(c.execute(
                                &format!(
                                    "UPDATE billing_customers SET status = ?1, status_at = ?3
                                     WHERE customer_id = ?2 AND status_at {newer} ?3"
                                ),
                                params![status, cust, made],
                            )? > 0)
                        })
                        .await?
                }
                None => false,
            }
        }
        _ => false,
    };
    // Marked done only once the work is: a failure above answers an error,
    // Stripe sends the event again, and it is handled then. Every change here
    // is safe to make twice.
    let (eid, k2) = (id.clone(), kind.clone());
    state
        .db
        .call(move |c| {
            Ok(c.execute(
                "INSERT INTO billing_events (id, kind, received_at) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
                params![eid, k2, now],
            )?)
        })
        .await?;
    tracing::info!(event = %kind, handled, "stripe webhook");
    Ok(Json(json!({ "received": true, "handled": handled })))
}

#[cfg(test)]
mod tests {
    #[test]
    fn invoice_date_rolls_over_the_year() {
        // 2026-12-15 → 2027-01-01
        assert_eq!(super::next_invoice_date(1_797_292_800), "2027-01-01");
        // 2026-10-12 → 2026-11-01
        assert_eq!(super::next_invoice_date(1_791_763_200), "2026-11-01");
        // 2026-11-01T00:00:00Z
        assert_eq!(super::next_invoice_ts(1_791_763_200), 1_793_491_200);
    }
}
