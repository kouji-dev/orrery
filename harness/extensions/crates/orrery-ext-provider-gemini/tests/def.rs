//! What the setup is told about Gemini, and what its manifest asks for.

use std::sync::Arc;

use orrery_ext_api::def::{Endpoint, ProviderCtx, ProviderSettings};
use orrery_ext_api::manifest::Requirement;
use orrery_ext_api::{ExtensionManifest, MemoryCredStore, NativeExtension};
use orrery_ext_provider_gemini::{BASE_URL, Gemini, KEY_HELP, def};
use orrery_proto::Aspect;
use orrery_provider::AuthState;

#[test]
fn the_endpoint_is_never_asked_and_the_key_step_says_where_to_get_one() {
    let def = def();
    assert_eq!(def.endpoint, Endpoint::Fixed(BASE_URL.to_owned()));
    assert_eq!(def.key_help.as_deref(), Some(KEY_HELP));
    assert_eq!(KEY_HELP, "https://aistudio.google.com/apikey");
    assert!(!def.multi, "one API, one setup");
    let [thinking, client_id, client_secret] = def.settings.as_slice() else {
        panic!("{:?}", def.settings)
    };
    assert_eq!(client_id.key, "oauthClientId");
    assert_eq!(client_secret.key, "oauthClientSecret");
    assert_eq!(thinking.key, "reasoning");
    assert_eq!(thinking.choices, ["off", "low", "medium", "high"]);
    let vars: Vec<&str> = def.vars.iter().map(|v| v.name).collect();
    assert_eq!(vars, ["GEMINI_API_KEY", "GOOGLE_API_KEY"]);
}

#[test]
fn a_thinking_value_it_does_not_know_fails_the_build_loudly() {
    let ctx = ProviderCtx::new(Arc::new(MemoryCredStore::default()));
    let err = (def().build)(&ProviderSettings::new().with("thinking", "maximum"), &ctx)
        .err()
        .expect("refused");
    let said = err.to_string();
    assert!(
        said.contains("maximum") && said.contains("off, low, medium, high"),
        "{said}"
    );
    assert!((def().build)(&ProviderSettings::new().with("thinking", "low"), &ctx).is_ok());
}

#[tokio::test]
async fn no_key_needs_a_setup_and_says_where() {
    let ctx = ProviderCtx::new(Arc::new(MemoryCredStore::default()));
    let auth = (def().auth.expect("a key login"))(&ProviderSettings::new(), &ctx);
    let AuthState::NeedsLogin { reason } = auth.state().await.expect("state") else {
        panic!("a missing key needs a setup");
    };
    assert!(reason.contains("/providers gemini"), "{reason}");
    assert!(reason.contains("GEMINI_API_KEY"), "{reason}");
    assert!(!reason.contains("auth login"), "{reason}");
}

#[test]
fn the_manifest_asks_for_one_host_and_one_credential() {
    let ext = Gemini;
    let manifest = ExtensionManifest::from_toml_str(ext.manifest(), ext.manifest_path())
        .expect("the shipped manifest parses");
    let asks = |aspect| match manifest.requires.get(&aspect) {
        Some(Requirement::Scoped(scope)) => scope.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        asks(Aspect::Net),
        [
            "https://generativelanguage.googleapis.com/**",
            // The one token endpoint Google OAuth exchanges and refreshes at.
            "https://oauth2.googleapis.com/token",
        ]
    );
    // The API key and the OAuth record, each bound to the API host alone.
    assert_eq!(asks(Aspect::Creds), ["gemini", "gemini.oauth"]);
}

#[test]
fn reasoning_is_the_thinking_level_and_wins_over_its_older_name() {
    use orrery_ext_provider_gemini::request::Thinking;
    use orrery_ext_provider_gemini::thinking_of;
    assert_eq!(
        thinking_of(&ProviderSettings::new()).unwrap(),
        Thinking::Dynamic
    );
    assert_eq!(
        thinking_of(&ProviderSettings::new().with("reasoning", "high")).unwrap(),
        Thinking::High
    );
    assert_eq!(
        thinking_of(
            &ProviderSettings::new()
                .with("thinking", "high")
                .with("reasoning", "off")
        )
        .unwrap(),
        Thinking::Off
    );
    assert_eq!(
        thinking_of(&ProviderSettings::new().with("thinking", "low")).unwrap(),
        Thinking::Low
    );
}
