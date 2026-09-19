//! Gemini, served over Google's OpenAI-compatible endpoint.
//!
//! The grant and the base URL are spelled in two crates — here, so the
//! `--provider` parser understands `gemini:` in a build with the
//! `openai-compat` feature off, and in the provider crate, which is what
//! actually dials it. These hold the two spellings to each other, because a
//! drift between them is a login that stores a key under one name and a turn
//! that looks for it under another.

#[cfg(feature = "openai-compat")]
#[test]
fn the_grant_is_spelled_the_same_in_both_crates() {
    assert_eq!(
        orrery_harness::features::GEMINI_GRANT,
        orrery_ext_provider_openai_compat::GEMINI_GRANT
    );
    assert_eq!(
        orrery_harness::features::GEMINI_BASE_URL,
        orrery_ext_provider_openai_compat::GEMINI_BASE_URL
    );
}

/// The grant name is not cosmetic: `EnvCredStore` derives the variable from
/// it, so `gemini` is what makes `GEMINI_API_KEY` the fallback — and renaming
/// the grant would silently retarget the variable.
#[test]
fn the_grant_name_is_what_makes_the_variable_gemini_api_key() {
    assert_eq!(
        orrery_ext_api::creds::EnvCredStore::var(orrery_harness::features::GEMINI_GRANT),
        "GEMINI_API_KEY"
    );
}

/// A hosted endpoint's missing key is `NeedsLogin`, where a local server's is
/// `Anonymous`.
///
/// This is the difference the whole `required` flag exists for: the kernel
/// refuses a turn that starts at `NeedsLogin`, so reporting `Anonymous` for
/// Gemini would let a turn start that can only end in a 401 the person cannot
/// act on.
#[cfg(feature = "openai-compat")]
#[tokio::test]
async fn a_missing_gemini_key_needs_a_login_rather_than_passing_as_anonymous() {
    use std::sync::Arc;

    use orrery_ext_provider_openai_compat::auth::{
        GEMINI_METHODS, MemoryCredStore, OptionalKeyAuth,
    };
    use orrery_provider::{AuthState, ProviderAuth};

    let empty = Arc::new(MemoryCredStore::default());

    let hosted = OptionalKeyAuth::required("gemini", Arc::clone(&empty) as _, GEMINI_METHODS);
    let AuthState::NeedsLogin { reason } = hosted.state().await.expect("state") else {
        panic!("a hosted endpoint without a key needs a login");
    };
    // The message names both ways to supply one, because a person who has the
    // variable exported is not helped by being told to run a login.
    assert!(reason.contains("orrery auth login gemini"), "{reason}");
    assert!(reason.contains("GEMINI_API_KEY"), "{reason}");

    let local = OptionalKeyAuth::new("openai-compat", empty as _);
    assert!(
        matches!(local.state().await.expect("state"), AuthState::Anonymous),
        "a local server without a key is anonymous, not locked out"
    );
}

/// What a person is shown, and which variable it reads, are the provider's own
/// words — not `OPENAI_API_KEY` for everybody.
#[cfg(feature = "openai-compat")]
#[test]
fn gemini_describes_its_own_way_in() {
    use orrery_ext_provider_openai_compat::auth::GEMINI_METHODS;
    use orrery_provider::AuthKind;

    let [only] = GEMINI_METHODS else {
        panic!("one way in: {GEMINI_METHODS:?}")
    };
    assert_eq!(only.kind, AuthKind::ApiKey);
    assert_eq!(only.label, "Gemini API key");
    // Only what is actually read. `GOOGLE_API_KEY` is deliberately absent:
    // `EnvCredStore` derives the variable from the grant and would not read it.
    assert_eq!(only.env, ["GEMINI_API_KEY"]);
}
