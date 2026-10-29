//! The token record: what a sign-in leaves in the credential store.

use orrery_provider::ProviderError;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What the token endpoint answered with, as stored: one JSON value under one
/// grant, so reading "am I signed in" is one store read.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenRecord {
    /// What signs a request.
    pub access: String,
    /// What gets the next `access` without a browser.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh: Option<String>,
    /// Unix milliseconds at which `access` stops working.
    pub expires_ms: u64,
    /// Who issued it, and so where a renewal goes, whoever renews it: the
    /// host renews from this, never from what an extension names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issuer: Option<Issuer>,
}

/// The token endpoint and client a record was issued by.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issuer {
    /// Where the refresh token is spent.
    pub token_url: String,
    /// The client the refresh token is bound to.
    pub client_id: String,
    /// Its secret, for vendors whose installed-app clients have one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    /// The endpoint takes a form body; otherwise JSON.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub form: bool,
}

impl std::fmt::Debug for Issuer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Issuer")
            .field("token_url", &self.token_url)
            .field("client_id", &self.client_id)
            .field("client_secret", &self.client_secret.is_some())
            .field("form", &self.form)
            .finish()
    }
}

impl std::fmt::Debug for TokenRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never a token.
        f.debug_struct("TokenRecord")
            .field("refresh", &self.refresh.is_some())
            .field("expires_ms", &self.expires_ms)
            .finish_non_exhaustive()
    }
}

/// What `expires_in` defaults to when a server leaves it out: an hour, the
/// common lifetime, and short enough that a wrong guess costs one refresh.
const DEFAULT_EXPIRES_SECS: u64 = 3_600;

impl TokenRecord {
    /// The stored form.
    ///
    /// # Errors
    ///
    /// Never in practice; serde cannot fail on this shape.
    pub fn to_json(&self) -> Result<String, ProviderError> {
        serde_json::to_string(self)
            .map_err(|e| ProviderError::Auth(format!("the token could not be stored: {e}")))
    }

    /// Read the stored form.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] when the stored value is not a record — the
    /// fix is to sign in again, and the message says where.
    pub fn from_json(stored: &str, provider: &str) -> Result<Self, ProviderError> {
        serde_json::from_str(stored).map_err(|_| {
            ProviderError::Auth(format!(
                "the stored OAuth token for `{provider}` is unreadable: sign in again with \
                 `/providers {provider}`"
            ))
        })
    }

    /// A token endpoint's JSON answer, read at `now_ms`.
    ///
    /// `previous_refresh` is kept when a refresh answer carries no new refresh
    /// token, which RFC 6749 §6 allows.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Auth`] when there is no `access_token`.
    pub fn from_response(
        body: &Value,
        now_ms: u64,
        previous_refresh: Option<String>,
    ) -> Result<Self, ProviderError> {
        let access = body
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                ProviderError::Auth(
                    "the token endpoint answered without an access_token".to_owned(),
                )
            })?
            .to_owned();
        let refresh = body
            .get("refresh_token")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or(previous_refresh);
        let expires_in = match body.get("expires_in") {
            Some(Value::Number(n)) => n.as_u64(),
            Some(Value::String(s)) => s.trim().parse().ok(),
            _ => None,
        }
        .unwrap_or(DEFAULT_EXPIRES_SECS);
        Ok(Self {
            access,
            refresh,
            expires_ms: now_ms.saturating_add(expires_in.saturating_mul(1_000)),
            issuer: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_response_becomes_a_record_and_round_trips() {
        let r = TokenRecord::from_response(
            &json!({"access_token": "a", "refresh_token": "r", "expires_in": 60}),
            1_000,
            None,
        )
        .unwrap();
        assert_eq!(r.expires_ms, 61_000);
        let stored = r.to_json().unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&stored).unwrap(),
            json!({"access": "a", "refresh": "r", "expires_ms": 61_000})
        );
        assert_eq!(TokenRecord::from_json(&stored, "p").unwrap(), r);
        let secret = TokenRecord {
            access: "secret-access".into(),
            refresh: Some("secret-refresh".into()),
            expires_ms: 0,
            issuer: None,
        };
        assert!(
            !format!("{secret:?}").contains("secret-"),
            "Debug never prints a token"
        );
    }

    #[test]
    fn a_refresh_without_a_new_refresh_token_keeps_the_old_one() {
        let r = TokenRecord::from_response(
            &json!({"access_token": "a2", "expires_in": "30"}),
            0,
            Some("r1".into()),
        )
        .unwrap();
        assert_eq!(r.refresh.as_deref(), Some("r1"));
        assert_eq!(r.expires_ms, 30_000);
        assert!(TokenRecord::from_response(&json!({}), 0, None).is_err());
    }
}
