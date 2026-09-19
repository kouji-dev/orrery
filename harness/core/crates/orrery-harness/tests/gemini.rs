//! Four provider ids, one crate, and a manifest that now has to say so.
//!
//! # What used to be here
//!
//! A test holding two spellings of `GEMINI_GRANT` and `GEMINI_BASE_URL` to each
//! other — one in the provider crate, one in `orrery-harness`. It existed only
//! because the constants were in the wrong crate: core needed them so its
//! `--provider` parser and its `[provider]` match could understand `gemini:` in
//! a build with the feature off. Task B3 moved both to the crate that dials the
//! endpoint, so there is no second copy left to drift from, and the test that
//! watched the drift goes with it.
//!
//! What replaces it is the assertion that actually mattered and could not be
//! written before: this crate registers **four** ids and its manifest declares
//! all four. `gemini` was registered by the code and declared by nothing, and
//! nothing could catch that while `providers` was declarable and unreadable.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task B6.

/// The grant name is not cosmetic: `EnvCredStore` derives the variable from it
/// when a provider declares none, so `gemini` is what would make
/// `GEMINI_API_KEY` the fallback — and renaming the grant would silently
/// retarget the variable.
#[cfg(feature = "openai-compat")]
#[test]
fn the_grant_name_is_what_makes_the_variable_gemini_api_key() {
    assert_eq!(
        orrery_ext_api::creds::EnvCredStore::var(orrery_ext_provider_openai_compat::GEMINI_GRANT),
        "GEMINI_API_KEY"
    );
}

/// **The proof.** One crate, four ids, and the manifest declares every one.
///
/// `openai-compat` shipped `providers = ["openai-compat"]` while registering a
/// `gemini` provider. Nothing checked, because `NativeExtension` had no
/// `providers()` for the load path to compare against. Both halves exist now,
/// and `ContributionKind::Provider` is in `orrery_host::host::CHECKED`, so a
/// fifth id added to the code and not to the manifest is a degraded load rather
/// than a surprise at the first turn.
#[cfg(feature = "openai-compat")]
#[test]
fn one_crate_contributes_four_ids_and_declares_all_four() {
    use orrery_ext_api::{ExtensionManifest, NativeExtension};
    use orrery_proto::ContributionKind;

    let bundle = orrery_ext_provider_openai_compat::bundle::OpenAiCompat;
    let registered: Vec<String> = bundle.providers().into_iter().map(|p| p.id).collect();
    assert_eq!(
        registered,
        ["openai-compat", "ollama", "vllm", "gemini"],
        "four ids, one implementation"
    );

    let manifest = ExtensionManifest::from_toml_str(bundle.manifest(), bundle.manifest_path())
        .expect("the shipped manifest parses");
    let mut declared: Vec<String> = manifest
        .contributions()
        .into_iter()
        .filter(|c| c.kind == ContributionKind::Provider)
        .map(|c| c.name)
        .collect();
    declared.sort();
    let mut expected = registered;
    expected.sort();
    assert_eq!(
        declared, expected,
        "the manifest must declare exactly what the code hands over"
    );
}

/// Each of the four brings its own endpoint, grant and answer to a missing key.
///
/// That is the whole difference between them, and every one of those three
/// facts used to live in a core crate: two hardcoded `localhost` ports in
/// `orrery-harness::config`, a second copy in `orrery-cli`, and a grant chosen
/// by a `match` in both.
#[cfg(feature = "openai-compat")]
#[test]
fn each_id_brings_its_own_endpoint_and_grant() {
    use orrery_ext_api::NativeExtension;

    let defs = orrery_ext_provider_openai_compat::bundle::OpenAiCompat.providers();
    let by_id = |id: &str| {
        defs.iter()
            .find(|d| d.id == id)
            .unwrap_or_else(|| panic!("`{id}` is registered"))
            .clone()
    };

    // A local server wants no credential, so it offers no login: `Anonymous` is
    // the honest state, not a sign-in prompt nobody can satisfy.
    for local in ["openai-compat", "ollama", "vllm"] {
        let def = by_id(local);
        assert_eq!(
            def.grant, "openai-compat",
            "one grant for one endpoint kind"
        );
        assert!(def.auth.is_none(), "`{local}` needs no login");
    }

    // A hosted endpoint cannot work without a key, so it has one.
    let gemini = by_id("gemini");
    assert_eq!(
        gemini.grant, "gemini",
        "its own grant, so a logout is its own"
    );
    assert!(gemini.auth.is_some());
    assert!(
        gemini.vars.iter().any(|v| v.name == "GEMINI_API_KEY"),
        "and it declares the variable it reads: {:?}",
        gemini.vars
    );
}

/// A hosted endpoint's missing key is `NeedsLogin`, where a local server's is
/// `Anonymous`.
///
/// This is the difference the whole `required` flag exists for: the kernel
/// refuses a turn that starts at `NeedsLogin`, so reporting `Anonymous` for a
/// hosted endpoint would let a turn start that can only end in a 401 the person
/// cannot act on.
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
/// words — not one vendor's variable for everybody.
#[cfg(feature = "openai-compat")]
#[test]
fn gemini_describes_its_own_way_in() {
    use orrery_ext_provider_openai_compat::auth::GEMINI_METHODS;

    let [only] = GEMINI_METHODS else {
        panic!("one way in: {GEMINI_METHODS:?}")
    };
    assert_eq!(only.kind, "api-key");
    assert_eq!(only.label, "Gemini API key");
    let names: Vec<&str> = only.vars.iter().map(|v| v.name).collect();
    assert!(names.contains(&"GEMINI_API_KEY"), "{names:?}");
}
