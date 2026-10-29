//! Display currency. Prices are stored and billed in EUR cents (Hetzner bills
//! in EUR); a person may *see* them in another currency at a fixed rate. The
//! rate table is ours, reviewed by hand, and every converted figure says it is
//! an estimate (`approximate: true`).

use serde_json::{Value, json};

/// The currency every price is stored and billed in.
pub const BILLING: &str = "EUR";

/// `(code, units of it per 1 EUR, symbol)`. Fixed on purpose: the bill is in
/// EUR, so a live rate would only make the estimate move under the person.
pub const RATES: &[(&str, f64, &str)] = &[
    ("EUR", 1.0, "€"),
    ("USD", 1.08, "$"),
    ("GBP", 0.85, "£"),
    ("CHF", 0.95, "CHF "),
    ("CAD", 1.48, "CA$"),
    ("JPY", 162.0, "¥"),
];

pub fn supported() -> Vec<&'static str> {
    RATES.iter().map(|(c, _, _)| *c).collect()
}

pub fn normalize(code: &str) -> Option<&'static str> {
    let up = code.trim().to_ascii_uppercase();
    RATES.iter().find(|(c, _, _)| *c == up).map(|(c, _, _)| *c)
}

/// EUR cents → minor units of `to` (rounded to the nearest unit).
pub fn convert_cents(eur_cents: i64, to: &str) -> i64 {
    let rate = RATES
        .iter()
        .find(|(c, _, _)| *c == to)
        .map(|(_, r, _)| *r)
        .unwrap_or(1.0);
    // JPY has no minor unit: 1 "cent" of JPY is one yen.
    let factor = if to == "JPY" { 0.01 } else { 1.0 };
    (eur_cents as f64 * rate * factor).round() as i64
}

/// `{currency, cents, rate, approximate}` for a stored EUR amount.
pub fn display(eur_cents: i64, to: &str) -> Value {
    let to = normalize(to).unwrap_or(BILLING);
    let rate = RATES
        .iter()
        .find(|(c, _, _)| *c == to)
        .map(|(_, r, _)| *r)
        .unwrap_or(1.0);
    json!({
        "currency": to,
        "cents": convert_cents(eur_cents, to),
        "rate": rate,
        "approximate": to != BILLING,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eur_is_identity_and_usd_converts() {
        assert_eq!(convert_cents(835, "EUR"), 835);
        assert_eq!(convert_cents(1000, "USD"), 1080);
        assert_eq!(display(835, "eur")["approximate"], false);
        assert_eq!(display(1000, "usd")["cents"], 1080);
        assert_eq!(display(1000, "XXX")["currency"], "EUR");
        assert_eq!(normalize("gbp"), Some("GBP"));
        assert_eq!(convert_cents(1000, "JPY"), 1620);
    }
}
