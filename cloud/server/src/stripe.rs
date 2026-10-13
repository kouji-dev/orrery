//! Stripe behind [`BillingProvider`]: a customer per account, one
//! subscription per instance (a price per size), cancelled when the instance
//! is destroyed, and a hosted Checkout page (setup mode) to put a card on file.
//!
//! Calls are plain form-encoded HTTPS against `STRIPE_API_BASE` (tests point
//! it at a mock server), with an `Idempotency-Key` on every create so a retry
//! never makes a second customer or subscription. The webhook signature
//! (`Stripe-Signature: t=…,v1=…`, HMAC-SHA256 over `"{t}.{body}"`) is checked
//! by [`verify_signature`].

use std::collections::BTreeMap;

use async_trait::async_trait;
use hmac::{Hmac, Mac};
use serde_json::Value;
use sha2::Sha256;

use crate::integrations::{BillingLine, BillingProvider, url_encode};

/// The API version every call is pinned to, so response shapes do not move.
pub const API_VERSION: &str = "2024-06-20";
/// How old a webhook's timestamp may be (Stripe's own default).
pub const WEBHOOK_TOLERANCE: i64 = 300;

pub struct Stripe {
    key: String,
    base: String,
    http: reqwest::Client,
    prices: BTreeMap<String, String>,
    product: Option<String>,
}

impl Stripe {
    pub fn new(
        key: String,
        base: String,
        http: reqwest::Client,
        prices: BTreeMap<String, String>,
        product: Option<String>,
    ) -> Self {
        Self {
            key,
            base: base.trim_end_matches('/').to_string(),
            http,
            prices,
            product,
        }
    }

    fn form(params: &[(&str, String)]) -> String {
        params
            .iter()
            .map(|(k, v)| format!("{}={}", url_encode(k), url_encode(v)))
            .collect::<Vec<_>>()
            .join("&")
    }

    async fn send(&self, req: reqwest::RequestBuilder) -> Result<Value, String> {
        let resp = req
            .bearer_auth(&self.key)
            .header("stripe-version", API_VERSION)
            .send()
            .await
            .map_err(|e| format!("stripe: {e}"))?;
        let status = resp.status();
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        if status.is_success() {
            Ok(body)
        } else {
            let msg = body["error"]["message"].as_str().unwrap_or("no message");
            Err(format!("stripe {status}: {msg}"))
        }
    }

    async fn post(
        &self,
        path: &str,
        params: &[(&str, String)],
        idempotency: Option<&str>,
    ) -> Result<Value, String> {
        let mut req = self
            .http
            .post(format!("{}{path}", self.base))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Self::form(params));
        if let Some(k) = idempotency {
            req = req.header("idempotency-key", k);
        }
        self.send(req).await
    }

    fn id(v: &Value, what: &str) -> Result<String, String> {
        v["id"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| format!("stripe: the {what} response had no id"))
    }
}

#[async_trait]
impl BillingProvider for Stripe {
    fn name(&self) -> &'static str {
        "stripe"
    }

    fn needs_card(&self) -> bool {
        true
    }

    async fn ensure_customer(
        &self,
        account_id: &str,
        email: Option<&str>,
    ) -> Result<String, String> {
        let mut params = vec![("metadata[account_id]", account_id.to_string())];
        if let Some(e) = email {
            params.push(("email", e.to_string()));
        }
        let v = self
            .post(
                "/v1/customers",
                &params,
                Some(&format!("customer-{account_id}")),
            )
            .await?;
        Self::id(&v, "customer")
    }

    async fn add_item(&self, customer: &str, line: &BillingLine) -> Result<String, String> {
        let mut params = vec![
            ("customer", customer.to_string()),
            ("metadata[instance_id]", line.instance_id.clone()),
            ("metadata[size]", line.size.clone()),
            ("description", line.description.clone()),
            ("billing_cycle_anchor", line.anchor.to_string()),
            ("proration_behavior", "create_prorations".to_string()),
            ("payment_behavior", "error_if_incomplete".to_string()),
        ];
        match (self.prices.get(&line.size), &self.product) {
            (Some(price), _) => params.push(("items[0][price]", price.clone())),
            (None, Some(product)) => {
                params.push((
                    "items[0][price_data][currency]",
                    line.currency.to_lowercase(),
                ));
                params.push(("items[0][price_data][product]", product.clone()));
                params.push((
                    "items[0][price_data][unit_amount]",
                    line.amount_cents.to_string(),
                ));
                params.push(("items[0][price_data][recurring][interval]", "month".into()));
            }
            (None, None) => {
                return Err(format!(
                    "no Stripe price for size `{}`: set STRIPE_PRICES or STRIPE_PRODUCT",
                    line.size
                ));
            }
        }
        let v = self
            .post(
                "/v1/subscriptions",
                &params,
                Some(&format!("subscription-{}", line.instance_id)),
            )
            .await?;
        Self::id(&v, "subscription")
    }

    async fn end_item(&self, item_id: &str) -> Result<(), String> {
        let req = self.http.delete(format!(
            "{}/v1/subscriptions/{}?prorate=true&invoice_now=true",
            self.base,
            url_encode(item_id)
        ));
        match self.send(req).await {
            Ok(_) => Ok(()),
            // Already cancelled (or never made it): nothing left to bill.
            Err(e) if e.contains("404") => Ok(()),
            Err(e) => Err(e),
        }
    }

    async fn card_setup_url(&self, customer: &str, return_url: &str) -> Result<String, String> {
        let sep = if return_url.contains('?') { '&' } else { '?' };
        let v = self
            .post(
                "/v1/checkout/sessions",
                &[
                    ("mode", "setup".into()),
                    ("customer", customer.into()),
                    // No `payment_method_types`: the account's dynamic payment
                    // methods (cards on by default) decide, and setup mode then
                    // needs the currency. Stripe's current API rejects the
                    // list here (found against stripe-mock, 2026-10-13).
                    ("currency", "eur".into()),
                    ("success_url", format!("{return_url}{sep}card=added")),
                    ("cancel_url", format!("{return_url}{sep}card=cancelled")),
                ],
                None,
            )
            .await?;
        v["url"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| "stripe: the checkout session had no url".into())
    }

    async fn set_default_card(&self, customer: &str, payment_method: &str) -> Result<(), String> {
        self.post(
            &format!("/v1/customers/{}", url_encode(customer)),
            &[(
                "invoice_settings[default_payment_method]",
                payment_method.into(),
            )],
            None,
        )
        .await
        .map(|_| ())
    }
}

fn hmac_hex(secret: &str, t: &str, payload: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC takes any key");
    mac.update(t.as_bytes());
    mac.update(b".");
    mac.update(payload);
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Check a `Stripe-Signature` header against the raw body.
pub fn verify_signature(
    secret: &str,
    header: &str,
    payload: &[u8],
    now: i64,
) -> Result<(), &'static str> {
    let mut t = None;
    let mut sigs = Vec::new();
    for part in header.split(',') {
        match part.trim().split_once('=') {
            Some(("t", v)) => t = Some(v),
            Some(("v1", v)) => sigs.push(v),
            _ => {}
        }
    }
    let t = t.ok_or("no timestamp in Stripe-Signature")?;
    let ts: i64 = t.parse().map_err(|_| "bad timestamp in Stripe-Signature")?;
    if (now - ts).abs() > WEBHOOK_TOLERANCE {
        return Err("Stripe-Signature timestamp is outside the tolerance");
    }
    let want = hmac_hex(secret, t, payload);
    if sigs
        .iter()
        .any(|s| crate::crypto::ct_eq(s.as_bytes(), want.as_bytes()))
    {
        Ok(())
    } else {
        Err("Stripe-Signature does not match")
    }
}

/// The header Stripe would send for `payload` at `t` (tests and tooling).
pub fn sign(secret: &str, t: i64, payload: &[u8]) -> String {
    format!("t={t},v1={}", hmac_hex(secret, &t.to_string(), payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_roundtrip_and_rejections() {
        let body = br#"{"id":"evt_1"}"#;
        let h = sign("whsec_x", 1000, body);
        assert!(verify_signature("whsec_x", &h, body, 1100).is_ok());
        assert!(verify_signature("whsec_y", &h, body, 1100).is_err());
        assert!(verify_signature("whsec_x", &h, b"{}", 1100).is_err());
        assert!(
            verify_signature("whsec_x", &h, body, 2000).is_err(),
            "stale"
        );
        assert!(verify_signature("whsec_x", "v1=abc", body, 1000).is_err());
    }
}
