//! Google OAuth as a second way in: listed, signing with Bearer, and saying
//! what to set when there is no client. No socket is opened.

mod common;

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::def::{ProviderCtx, ProviderSettings};
use orrery_ext_api::{CredStore, MemoryCredStore};
use orrery_ext_provider_gemini::{BASE_URL, GeminiProvider, def, oauth};
use orrery_oauth::TokenRecord;
use orrery_openai_wire::transport::RecordedTransport;
use orrery_proto::{Surface, SurfaceKind};
use orrery_provider::{AuthCtx, AuthState, ProviderError};

use common::{KEY, Seen, fixture, request};

struct PicksOAuth;

#[async_trait]
impl AuthCtx for PicksOAuth {
    async fn ask(&self, surface: Surface) -> Result<serde_json::Value, ProviderError> {
        match surface.kind {
            SurfaceKind::Question { .. } => Ok(serde_json::json!("oauth")),
            other => panic!("only the method question is expected, got {other:?}"),
        }
    }
}

fn record() -> String {
    let now = u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after 1970")
            .as_millis(),
    )
    .expect("fits");
    TokenRecord {
        access: "ya29-test-not-real".to_owned(),
        refresh: Some("rt".to_owned()),
        expires_ms: now + 3_600_000,
        issuer: None,
    }
    .to_json()
    .expect("json")
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

async fn signed_with(
    store: Arc<dyn CredStore>,
    settings: &ProviderSettings,
) -> Vec<(String, String)> {
    signed_cred(store, settings).await.0
}

async fn signed_cred(
    store: Arc<dyn CredStore>,
    settings: &ProviderSettings,
) -> (Vec<(String, String)>, Option<orrery_ext_api::CredUse>) {
    let seen = Seen::new(RecordedTransport::ok(fixture("text-turn.sse")));
    let provider = GeminiProvider::new(BASE_URL, seen.clone(), Arc::clone(&store)).with_oauth(
        oauth::auth(store, settings).expect("an oauth half"),
        oauth::pinned(settings).expect("valid"),
    );
    common::events(&provider, request("gemini-2.5-flash")).await;
    let asked = &seen.asked()[0].1;
    (asked.headers.clone(), asked.cred.clone())
}

#[tokio::test]
async fn an_oauth_token_signs_with_bearer_and_no_key_header() {
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    store.put("gemini.oauth", &record()).await.expect("put");
    let headers = signed_with(store, &ProviderSettings::new()).await;
    assert_eq!(
        header(&headers, "authorization"),
        Some("Bearer ya29-test-not-real")
    );
    assert_eq!(header(&headers, "x-goog-api-key"), None);
}

#[tokio::test]
async fn a_key_wins_unless_oauth_is_pinned() {
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    store.put("gemini", KEY).await.expect("put");
    store.put("gemini.oauth", &record()).await.expect("put");

    let (headers, cred) = signed_cred(Arc::clone(&store), &ProviderSettings::new()).await;
    assert_eq!(
        cred,
        Some(orrery_ext_api::CredUse::header(
            "gemini",
            "x-goog-api-key",
            None
        ))
    );
    assert_eq!(header(&headers, "authorization"), None);

    let pinned = ProviderSettings::new().with("auth", "oauth");
    let headers = signed_with(store, &pinned).await;
    assert_eq!(
        header(&headers, "authorization"),
        Some("Bearer ya29-test-not-real")
    );
    assert_eq!(header(&headers, "x-goog-api-key"), None);
}

#[test]
fn the_shape_is_google_with_a_refresh_token_asked_for() {
    let shape = oauth::shape();
    assert_eq!(
        shape.authorize_url,
        "https://accounts.google.com/o/oauth2/v2/auth"
    );
    assert_eq!(shape.token_url, "https://oauth2.googleapis.com/token");
    assert_eq!(
        shape.scopes,
        [
            "https://www.googleapis.com/auth/generative-language",
            "https://www.googleapis.com/auth/cloud-platform",
        ]
    );
    assert!(
        shape
            .authorize_params
            .contains(&("access_type".into(), "offline".into()))
    );
}

#[tokio::test]
async fn oauth_is_listed_and_without_a_client_says_what_to_set() {
    let ctx = ProviderCtx::new(Arc::new(MemoryCredStore::default()));
    let auth = (def().auth.expect("a login"))(&ProviderSettings::new(), &ctx);
    let ids: Vec<&str> = auth.methods().iter().map(|m| m.id).collect();
    assert_eq!(ids, ["api-key", "oauth"]);
    assert!(matches!(
        auth.state().await.unwrap(),
        AuthState::NeedsLogin { .. }
    ));
    let err = auth
        .login(&PicksOAuth)
        .await
        .expect_err("no client")
        .to_string();
    assert!(
        err.contains("oauthClientId") && err.contains("[providers.gemini]"),
        "{err}"
    );
}
