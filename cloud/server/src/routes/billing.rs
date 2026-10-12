//! Billing (decision 0005): one monthly line item per live instance, the
//! provider's price plus our fee. Invoices fall on the 1st of each month (UTC).

use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Datelike, NaiveDate};
use rusqlite::params;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::User;
use crate::error::ApiResult;

/// The 1st of the month after `now` (UTC), as `YYYY-MM-DD`.
pub fn next_invoice_date(now: i64) -> String {
    let d = DateTime::from_timestamp(now, 0)
        .map(|t| t.date_naive())
        .unwrap_or_default();
    let (y, m) = if d.month() == 12 {
        (d.year() + 1, 1)
    } else {
        (d.year(), d.month() + 1)
    };
    NaiveDate::from_ymd_opt(y, m, 1)
        .map(|d| d.to_string())
        .unwrap_or_default()
}

pub async fn summary(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    let now = state.now();
    let provider = state.svc.billing.name();
    let items = state
        .db
        .call(move |c| {
            let mut st = c.prepare(
                "SELECT b.instance_id, i.name, i.size, b.description, b.amount_cents, b.currency, b.started_at
                 FROM billing_items b LEFT JOIN instances i ON i.id = b.instance_id
                 WHERE b.account_id = ?1 AND b.ended_at IS NULL ORDER BY b.started_at",
            )?;
            let rows = st
                .query_map(params![p.account_id], |r| {
                    Ok(json!({
                        "instance_id": r.get::<_, String>(0)?,
                        "instance_name": r.get::<_, Option<String>>(1)?,
                        "size": r.get::<_, Option<String>>(2)?,
                        "description": r.get::<_, String>(3)?,
                        "amount_cents": r.get::<_, i64>(4)?,
                        "currency": r.get::<_, String>(5)?,
                        "started_at": r.get::<_, i64>(6)?,
                    }))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await?;
    let total: i64 = items
        .iter()
        .filter_map(|i| i["amount_cents"].as_i64())
        .sum();
    Ok(Json(json!({
        "currency": "EUR",
        "items": items,
        "total_cents": total,
        "next_invoice_date": next_invoice_date(now),
        "provider": provider,
    })))
}

#[cfg(test)]
mod tests {
    #[test]
    fn invoice_date_rolls_over_the_year() {
        // 2026-12-15 → 2027-01-01
        assert_eq!(super::next_invoice_date(1_797_292_800), "2027-01-01");
        // 2026-10-12 → 2026-11-01
        assert_eq!(super::next_invoice_date(1_791_763_200), "2026-11-01");
    }
}
