//! What the provider declares about its own setup (decision 0003).

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::def::{Endpoint, ProviderCtx, ProviderSettings};
use orrery_ext_provider_anthropic::auth::{CredStore, MemoryCredStore};
use orrery_ext_provider_anthropic::bundle::def;
use orrery_proto::{Surface, SurfaceKind};
use orrery_provider::{AuthCtx, AuthState, ProviderError};

/// Picks `method` when asked which way in, and nothing else.
struct Picks(&'static str);

#[async_trait]
impl AuthCtx for Picks {
    async fn ask(&self, surface: Surface) -> Result<serde_json::Value, ProviderError> {
        match surface.kind {
            SurfaceKind::Question { .. } => Ok(serde_json::json!(self.0)),
            other => panic!("only the method question is expected, got {other:?}"),
        }
    }
}

fn ctx() -> ProviderCtx {
    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    ProviderCtx::new(store)
}

#[test]
fn the_setup_is_declared() {
    let def = def();
    assert_eq!(
        def.endpoint,
        Endpoint::Fixed("https://api.anthropic.com".to_owned())
    );
    assert_eq!(
        def.key_help.as_deref(),
        Some("https://console.anthropic.com/settings/keys")
    );
    let keys: Vec<&str> = def.settings.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "reasoning",
            "effort",
            "cacheTtl",
            "options.output_config.effort",
            "options.thinking.display",
            "options.cache_control.ttl",
            "options.service_tier",
            "options.speed",
            "options.inference_geo",
            "compat.cache_control",
            "compat.\"cache_control.ttl\"",
            "compat.\"thinking.type\"",
            "compat.\"output_config.effort\"",
            "compat.anthropic-beta",
            "oauthClientId",
        ]
    );
    let names: Vec<&str> = def.vars.iter().map(|v| v.name).collect();
    assert_eq!(names, ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN"]);
    assert_eq!(def.vars[1].grant_name("anthropic"), "anthropic.token");
}

#[tokio::test]
async fn three_ways_in_and_oauth_without_a_client_says_what_to_set() {
    let def = def();
    let build = def.auth.as_ref().expect("a login");
    let auth = build(&ProviderSettings::new(), &ctx());
    let ids: Vec<&str> = auth.methods().iter().map(|m| m.id).collect();
    assert_eq!(ids, ["api-key", "token", "oauth"]);
    assert!(matches!(
        auth.state().await.unwrap(),
        AuthState::NeedsLogin { .. }
    ));

    let err = auth
        .login(&Picks("oauth"))
        .await
        .expect_err("no client id")
        .to_string();
    assert!(
        err.contains("oauthClientId") && err.contains("[providers.anthropic]"),
        "{err}"
    );
}

#[test]
fn a_bad_setting_fails_the_build_with_the_fix() {
    let def = def();
    let err = (def.build)(&ProviderSettings::new().with("thinking", "lots"), &ctx())
        .err()
        .expect("refused")
        .to_string();
    assert!(
        err.contains("thinking") && err.contains("low, medium or high"),
        "{err}"
    );
    assert!((def.build)(&ProviderSettings::new().with("effort", "high"), &ctx()).is_ok());
}

#[test]
fn reasoning_is_the_thinking_budget_and_wins_over_its_older_name() {
    use orrery_ext_provider_anthropic::request::{Options, Thinking};
    let of = |s: ProviderSettings| Options::from_settings(&s).unwrap().thinking;
    assert_eq!(of(ProviderSettings::new()), Thinking::Off);
    assert_eq!(
        of(ProviderSettings::new().with("reasoning", "medium")),
        Thinking::Budget(8_192)
    );
    assert_eq!(
        of(ProviderSettings::new().with("thinking", "high")),
        Thinking::Budget(32_768)
    );
    assert_eq!(
        of(ProviderSettings::new()
            .with("thinking", "high")
            .with("reasoning", "off")),
        Thinking::Off
    );
    assert_eq!(
        of(ProviderSettings::new()
            .with("reasoning", "low")
            .with("effort", "max")),
        Thinking::Adaptive("max")
    );
    let err = (def().build)(&ProviderSettings::new().with("reasoning", "lots"), &ctx())
        .err()
        .expect("refused")
        .to_string();
    assert!(
        err.contains("reasoning") && err.contains("off, low, medium, high"),
        "{err}"
    );
}
