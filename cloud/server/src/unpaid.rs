//! Unpaid instances (docs/pricing.md §4): the provider bills us for a server
//! whether or not its owner pays, so one that is not paid for is powered off,
//! then, only with `CLOUD_PAST_DUE_DESTROY=1`, destroyed.
//!
//! ```text
//! unpaid ──mail──▶ OFF_DAYS ──▶ powered off ──DESTROY_DAYS, a mail at least a week before──▶ destroyed
//!    └── paid again at any point before the end: forgotten, and powered on if we powered it off
//! ```
//!
//! An instance is unpaid while its account is `past_due`, or once its
//! subscription ended with the instance still there. The mail starts the
//! clock: with no mail sent (no address, SMTP down) nothing is powered off or
//! destroyed. The `sweep.unpaid` job runs it, on one replica at a time.

use std::collections::BTreeMap;

use chrono::DateTime;
use rusqlite::params;
use serde_json::json;

use crate::AppState;
use crate::error::ApiResult;
use crate::routes::{audit, instances};
use crate::sql::Connection;

const DAY: i64 = 86400;
/// The least time between the mail that announces a deletion and the deletion.
pub const DESTROY_NOTICE: i64 = 7 * DAY;

const PAST_DUE: &str = "past_due";

#[derive(Clone)]
struct Inst {
    id: String,
    account: String,
    name: String,
    state: String,
    email: Option<String>,
    /// Why it is unpaid now; none: it is paid.
    why: Option<String>,
    /// Why it was at the last sweep.
    had: Option<String>,
    mail_at: Option<i64>,
    /// We powered it off, or began to; powering on clears it.
    off_at: Option<i64>,
    destroy_mail_at: Option<i64>,
}

/// The live instances that are unpaid, were at the last sweep, or that we powered off.
fn unpaid(c: &Connection, only: Option<&str>) -> rusqlite::Result<Vec<Inst>> {
    let rows: Vec<Inst> = c
        .prepare(
            "SELECT i.id, i.account_id, i.name, i.state, a.email,
               CASE WHEN b.status = 'past_due' THEN 'past_due'
                    WHEN EXISTS (SELECT 1 FROM billing_items x WHERE x.instance_id = i.id)
                     AND NOT EXISTS (SELECT 1 FROM billing_items x WHERE x.instance_id = i.id AND x.ended_at IS NULL)
                    THEN 'ended' END,
               i.unpaid_why, i.unpaid_mail_at, i.unpaid_off_at, i.unpaid_destroy_mail_at
             FROM instances i JOIN accounts a ON a.id = i.account_id
             LEFT JOIN billing_customers b ON b.account_id = i.account_id
             WHERE i.state IN ('ready', 'off') AND (CAST(?1 AS TEXT) IS NULL OR i.id = ?1)
             ORDER BY i.account_id, i.name",
        )?
        .query_map([only], |r| {
            Ok(Inst {
                id: r.get(0)?,
                account: r.get(1)?,
                name: r.get(2)?,
                state: r.get(3)?,
                email: r.get(4)?,
                why: r.get(5)?,
                had: r.get(6)?,
                mail_at: r.get(7)?,
                off_at: r.get(8)?,
                destroy_mail_at: r.get(9)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows
        .into_iter()
        .filter(|i| i.why.is_some() || i.had.is_some() || i.off_at.is_some())
        .collect())
}

/// It is still unpaid, read again right before something is done to it.
async fn still_unpaid(state: &AppState, i: &Inst) -> ApiResult<bool> {
    let (id, why) = (i.id.clone(), i.why.clone());
    state
        .db
        .call(move |c| Ok(unpaid(c, Some(&id))?.iter().any(|n| n.why == why)))
        .await
}

/// Set one `unpaid_*` column of an instance.
async fn stamp(state: &AppState, id: &str, column: &'static str, at: i64) -> ApiResult<()> {
    let id = id.to_string();
    state
        .db
        .call(move |c| {
            c.execute(
                &format!("UPDATE instances SET {column} = ?1 WHERE id = ?2"),
                params![at, id],
            )?;
            Ok(())
        })
        .await
}

async fn audited(state: &AppState, i: &Inst, action: &'static str) -> ApiResult<()> {
    let (i, now) = (i.clone(), state.now());
    state
        .db
        .call(move |c| {
            let entry = audit::Entry {
                action,
                detail: json!({ "instance_id": i.id, "name": i.name, "why": i.why }),
                ..Default::default()
            };
            Ok(audit::record(c, &i.account, now, entry)?)
        })
        .await
}

fn date(at: i64) -> String {
    DateTime::from_timestamp(at, 0)
        .map(|t| t.format("%-d %B %Y").to_string())
        .unwrap_or_default()
}

/// Mail each account once about its instances in `due`, each with its date,
/// then stamp `column`. A mail that did not go stamps nothing: tried again at
/// the next sweep, and nothing happens to the instance until it went.
async fn mail(
    state: &AppState,
    due: &[(Inst, i64)],
    subject: &str,
    what: &str,
    column: &'static str,
) -> ApiResult<()> {
    let mut mails: BTreeMap<(&str, Option<&str>), Vec<&(Inst, i64)>> = BTreeMap::new();
    for d in due {
        mails
            .entry((&d.0.account, d.0.why.as_deref()))
            .or_default()
            .push(d);
    }
    for ((account, why), list) in mails {
        let Some(email) = list[0].0.email.as_deref() else {
            tracing::warn!(%account, "unpaid: the account has no address to write to; its machines are left as they are, look at it by hand");
            continue;
        };
        let lines: String = list
            .iter()
            .map(|(i, at)| format!("  {}: {what} on or after {} (UTC)\n", i.name, date(*at)))
            .collect();
        let (reason, fix) = if why == Some(PAST_DUE) {
            (
                "the last invoice for your Orrery Cloud machines was not paid",
                "Change the card in Settings → Billing, or pay the invoice Stripe sent you. Once it is paid, a machine we powered off comes back on by itself.",
            )
        } else {
            (
                "the subscription for these Orrery Cloud machines ended",
                "Copy what you need off them before then.",
            )
        };
        let body = format!(
            "Hello,\n\n{reason}, so:\n\n{lines}\n{fix}\n\n{}/settings\n",
            state.cfg.base_url
        );
        if let Err(e) = state.svc.mailer.send(email, subject, &body).await {
            tracing::warn!(%account, error = %e, "unpaid: the mail did not go; nothing is done until it does");
            continue;
        }
        for (i, _) in list {
            stamp(state, &i.id, column, state.now()).await?;
        }
    }
    Ok(())
}

/// Paid again, and we powered it off: on, which forgets that we did.
async fn restore(state: &AppState, i: &Inst) -> ApiResult<()> {
    if i.state == "ready" {
        // `power_off` was cut off before it wrote the state: the server may be off all the same.
        let id = i.id.clone();
        state
            .db
            .call(move |c| {
                c.execute(
                    "UPDATE instances SET state = 'off'
                     WHERE id = ?1 AND state = 'ready' AND unpaid_off_at IS NOT NULL",
                    [&id],
                )?;
                Ok(())
            })
            .await?;
    }
    let _ = instances::power(
        state.clone(),
        i.account.clone(),
        i.id.clone(),
        true,
        "paid: powered on again; the node reconnects on its own",
    )
    .await?;
    audited(state, i, "machine.paid_on").await
}

async fn power_off(state: &AppState, i: &Inst) -> ApiResult<()> {
    if !still_unpaid(state, i).await? {
        return Ok(());
    }
    // Stamped first: cut off after the power-off, paying still brings it back on.
    stamp(state, &i.id, "unpaid_off_at", state.now()).await?;
    let _ = instances::power(
        state.clone(),
        i.account.clone(),
        i.id.clone(),
        false,
        "powered off: it is not paid for; pay in Settings → Billing and it comes back on",
    )
    .await?;
    audited(state, i, "machine.unpaid_off").await
}

async fn destroy(state: &AppState, i: &Inst) -> ApiResult<()> {
    if !still_unpaid(state, i).await? {
        return Ok(());
    }
    instances::destroy_inner(state, &i.account, &i.id).await?;
    audited(state, i, "machine.unpaid_destroyed").await
}

/// One round. A step that fails for one instance is logged and tried again
/// at the next round; the others go on.
///
/// # Errors
///
/// A database error.
pub async fn sweep(state: &AppState) -> ApiResult<()> {
    let now = state.now();
    let off_after = i64::from(state.cfg.past_due_off_days) * DAY;
    let destroy_after = off_after + i64::from(state.cfg.past_due_destroy_days) * DAY;
    let destroying = state.cfg.past_due_destroy;
    let rows = state
        .db
        .call(move |c| {
            // Another reason, or paid: the mails and dates so far no longer count, even if
            // powering it on fails below and it is unpaid again before that works.
            let rows = unpaid(c, None)?;
            for i in rows.iter().filter(|i| i.why != i.had) {
                c.execute(
                    "UPDATE instances SET unpaid_why = ?1, unpaid_mail_at = NULL, unpaid_destroy_mail_at = NULL WHERE id = ?2",
                    params![i.why, i.id],
                )?;
            }
            // Turned off, then on again months later: the old notice does not count.
            if !destroying {
                c.execute(
                    "UPDATE instances SET unpaid_destroy_mail_at = NULL WHERE unpaid_destroy_mail_at IS NOT NULL",
                    [],
                )?;
            }
            Ok(unpaid(c, None)?)
        })
        .await?;
    let (mut warn, mut last_call) = (Vec::new(), Vec::new());
    for i in rows {
        let done = match (&i.why, i.mail_at) {
            (None, _) => restore(state, &i).await,
            (_, None) => {
                warn.push((i, now + off_after));
                continue;
            }
            (_, Some(at)) if i.state == "ready" => {
                if now < at + off_after {
                    continue;
                }
                power_off(state, &i).await
            }
            (_, Some(at)) if destroying => match i.destroy_mail_at {
                None if now >= at + destroy_after - DESTROY_NOTICE => {
                    let on = (at + destroy_after).max(now + DESTROY_NOTICE);
                    last_call.push((i, on));
                    continue;
                }
                Some(told) if now >= told + DESTROY_NOTICE && now >= at + destroy_after => {
                    destroy(state, &i).await
                }
                _ => continue,
            },
            _ => continue,
        };
        if let Err(e) = done {
            tracing::warn!(instance = %i.id, error = %e.message, "unpaid: a step failed; tried again at the next sweep");
        }
    }
    mail(
        state,
        &warn,
        "Your Orrery Cloud machines will be powered off",
        "powered off",
        "unpaid_mail_at",
    )
    .await?;
    mail(
        state,
        &last_call,
        "Your Orrery Cloud machines will be deleted",
        "deleted with everything on it",
        "unpaid_destroy_mail_at",
    )
    .await
}
