//! Four endpoints, four manifests, four grants — and each one asks only for
//! what its own endpoint needs.
//!
//! # What used to be here, and why it was wrong
//!
//! An assertion that **one crate contributes four ids and its manifest declares
//! all four**. It was written to catch a real bug: `gemini` was a provider id
//! the code registered and the manifest never declared, and nothing could
//! notice while `providers` was declarable and unreadable. Both halves exist
//! now, and `ContributionKind::Provider` is in `orrery_host::host::CHECKED`.
//!
//! But it froze the wrong shape. **A manifest is granted whole.** One extension
//! for four endpoints meant one `[requires]`, and that one had to be the union
//! of what all four needed:
//!
//! ```toml
//! [requires]
//! net   = ["http://localhost/**", "https://**"]
//! creds = ["openai-compat", "gemini"]
//! ```
//!
//! So somebody running nothing but ollama on `localhost:11434` had granted
//! blanket outbound HTTPS and a Gemini credential they will never use. That
//! defeats the broker, which is the entire reason `[requires]` exists — the ask
//! is only worth something if it is the *narrow* ask.
//!
//! What replaces it is the assertion that matters after the split: each
//! extension declares **exactly the one id it contributes**, and asks for
//! exactly what that one id needs. The narrowed grants below are the proof the
//! split was worth doing — `https://**` appears in exactly one of the four now,
//! and only in the one whose endpoint is genuinely unknown until a person types
//! it.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task B6.

#![cfg(feature = "openai-compat")]

use orrery_ext_api::def::ProviderDef;
use orrery_ext_api::manifest::Requirement;
use orrery_ext_api::{ExtensionManifest, NativeExtension};
use orrery_proto::{Aspect, ContributionKind};

/// One extension, as the tables below name it.
struct Ext {
    /// The id the extension declares and contributes.
    id: &'static str,
    manifest: &'static str,
    path: &'static str,
    defs: Vec<ProviderDef>,
}

fn all() -> Vec<Ext> {
    fn of<E: NativeExtension + 'static>(id: &'static str, ext: &'static E) -> Ext {
        Ext {
            id,
            manifest: ext.manifest(),
            path: ext.manifest_path(),
            defs: ext.providers(),
        }
    }
    vec![
        of(
            "openai-compat",
            &orrery_ext_provider_openai_compat::OpenAiCompat,
        ),
        of("ollama", &orrery_ext_provider_ollama::Ollama),
        of("vllm", &orrery_ext_provider_vllm::Vllm),
        of("gemini", &orrery_ext_provider_gemini::Gemini),
    ]
}

fn parsed(ext: &Ext) -> ExtensionManifest {
    ExtensionManifest::from_toml_str(ext.manifest, ext.path).expect("the shipped manifest parses")
}

/// What one aspect of a manifest asks for, in the words it wrote.
fn asks(manifest: &ExtensionManifest, aspect: Aspect) -> Vec<String> {
    match manifest.requires.get(&aspect) {
        None | Some(Requirement::Unqualified(false)) => Vec::new(),
        Some(Requirement::Unqualified(true)) => vec!["*".to_owned()],
        Some(Requirement::Scoped(scope)) => scope.clone(),
    }
}

/// **The proof, first half.** Each extension declares exactly the one id it
/// contributes.
///
/// Not "declares at least" and not "declares a set": one word in
/// `[provides] providers`, one `ProviderDef` out of `providers()`, and they are
/// the same word. `ContributionKind::Provider` is in
/// `orrery_host::host::CHECKED`, so an id added to the code and not to the
/// manifest is still a degraded load — and an extension that may only ever
/// declare one leaves a fifth nowhere to hide.
#[test]
fn each_extension_declares_exactly_the_one_id_it_contributes() {
    for ext in all() {
        let contributed: Vec<String> = ext.defs.iter().map(|d| d.id.clone()).collect();
        assert_eq!(
            contributed,
            [ext.id],
            "`{}` contributes exactly one provider",
            ext.id
        );

        let manifest = parsed(&ext);
        let declared: Vec<String> = manifest
            .contributions()
            .into_iter()
            .filter(|c| c.kind == ContributionKind::Provider)
            .map(|c| c.name)
            .collect();
        assert_eq!(
            declared,
            [ext.id],
            "the manifest of `{}` declares exactly what its code hands over",
            ext.id
        );
        assert_eq!(
            manifest.name.as_str(),
            ext.id,
            "and the extension is named for it"
        );
    }
}

/// **The proof, second half.** Each manifest asks only for what its own
/// endpoint needs.
///
/// This is the whole point of the split, side by side. Before, there was one
/// row and all four held it: `net = ["http://localhost/**", "https://**"]`,
/// `creds = ["openai-compat", "gemini"]`.
#[test]
fn each_manifest_asks_only_for_what_its_own_endpoint_needs() {
    let expected: &[(&str, &[&str], &[&str])] = &[
        // A model on your own machine: one port, and no credential at all.
        ("ollama", &["http://localhost:11434/**"], &[]),
        ("vllm", &["http://localhost:8000/**"], &[]),
        // The one host Google serves the Gemini API at, and the one URL its
        // OAuth sign-in exchanges a code at. This used to be `https://**`.
        (
            "gemini",
            &[
                "https://generativelanguage.googleapis.com/**",
                "https://oauth2.googleapis.com/token",
            ],
            &["gemini", "gemini.oauth"],
        ),
        // The generic id is the only one left that cannot name its endpoint,
        // because it exists for "whatever you are running". It is also the one
        // with no default `base_url`, so this grant covers nothing at all until
        // somebody types a URL.
        (
            "openai-compat",
            &["http://localhost/**", "https://**"],
            &["openai-compat"],
        ),
    ];

    for ext in all() {
        let manifest = parsed(&ext);
        let (_, net, creds) = expected
            .iter()
            .find(|(id, _, _)| *id == ext.id)
            .unwrap_or_else(|| panic!("`{}` is in the table", ext.id));
        assert_eq!(asks(&manifest, Aspect::Net), *net, "`{}` net", ext.id);
        assert_eq!(asks(&manifest, Aspect::Creds), *creds, "`{}` creds", ext.id);
    }
}

/// Nobody but `gemini` asks for a credential, and nobody but `openai-compat`
/// asks for the open internet.
///
/// Stated as a negative on purpose: the failure being prevented is a *fifth*
/// need quietly widening a grant three other endpoints share, which is exactly
/// how the old single manifest came to hold `https://**` and two `creds`.
#[test]
fn a_local_model_grants_neither_the_internet_nor_a_credential() {
    for ext in all() {
        let manifest = parsed(&ext);
        let net = asks(&manifest, Aspect::Net);
        let creds = asks(&manifest, Aspect::Creds);
        match ext.id {
            "ollama" | "vllm" => {
                assert!(creds.is_empty(), "`{}` asks for no key: {creds:?}", ext.id);
                assert!(
                    net.iter().all(|n| n.starts_with("http://localhost:")),
                    "`{}` reaches one local port and nothing else: {net:?}",
                    ext.id
                );
            }
            "gemini" => assert_eq!(
                creds,
                ["gemini", "gemini.oauth"],
                "its own grants, and only its own"
            ),
            _ => {}
        }
        assert!(
            ext.id == "openai-compat" || !net.iter().any(|n| n == "https://**"),
            "only the id whose endpoint is unknown may ask for every host: \
             `{}` asked for {net:?}",
            ext.id
        );
        assert!(
            ext.id == "gemini" || !creds.iter().any(|c| c == "gemini"),
            "`{}` must not hold Gemini's key: {creds:?}",
            ext.id
        );
    }
}

/// The grant name is not cosmetic: `EnvCredStore` derives the variable from it
/// when a provider declares none, so `gemini` is what would make
/// `GEMINI_API_KEY` the fallback — and renaming the grant would silently
/// retarget the variable.
#[test]
fn the_grant_name_is_what_makes_the_variable_gemini_api_key() {
    assert_eq!(
        orrery_ext_api::creds::EnvCredStore::var(orrery_ext_provider_gemini::GRANT),
        "GEMINI_API_KEY"
    );
}

/// Each of the four brings its own endpoint, grant and answer to a missing key.
///
/// That is the whole difference between them, and every one of those three
/// facts used to live in a core crate: two hardcoded `localhost` ports in
/// `orrery-harness::config`, a second copy in `orrery-cli`, and a grant chosen
/// by a `match` in both. They now live in the crate that dials the endpoint —
/// and, since the split, in the crate whose manifest asks for it.
#[test]
fn each_id_brings_its_own_endpoint_and_grant() {
    // A local server wants no credential, so it offers no login: `Anonymous` is
    // the honest state, not a sign-in prompt nobody can satisfy. Each holds a
    // grant of its own name, which is the code-level reading of `creds` being
    // absent from its manifest: nothing writes it and no login fills it.
    for (def, grant) in [
        (orrery_ext_provider_ollama::def(), "ollama"),
        (orrery_ext_provider_vllm::def(), "vllm"),
    ] {
        assert_eq!(def.grant, grant, "a grant of its own");
        assert!(def.auth.is_none(), "`{grant}` needs no login");
    }
    // The generic endpoint may sit behind a gateway that wants a bearer
    // token, so it offers an optional key (decision 0003) — still its own
    // grant, and still `Anonymous` without one.
    let generic = orrery_ext_provider_openai_compat::def();
    assert_eq!(generic.grant, "openai-compat");
    assert!(generic.auth.is_some(), "an optional key");

    // The two local ones default to the port their manifest grants. Ollama's
    // is the server root: it speaks Ollama's own `/api/chat`.
    assert_eq!(
        orrery_ext_provider_ollama::BASE_URL,
        "http://localhost:11434"
    );
    assert_eq!(
        orrery_ext_provider_vllm::BASE_URL,
        "http://localhost:8000/v1"
    );

    // A hosted endpoint cannot work without a key, so it has one.
    let gemini = orrery_ext_provider_gemini::def();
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

/// The generic id has no default endpoint, and says so rather than guessing.
///
/// Guessing which local server somebody runs is worse than asking — and it is
/// also what keeps this extension's wide `net` grant covering nothing until a
/// person names a URL.
#[test]
fn the_generic_id_refuses_to_guess_an_endpoint() {
    use std::sync::Arc;

    use orrery_ext_api::def::{ProviderCtx, ProviderSettings};

    let def = orrery_ext_provider_openai_compat::def();
    let ctx = ProviderCtx::new(Arc::new(orrery_ext_api::creds::MemoryCredStore::default()));
    let err = (def.build)(&ProviderSettings::default(), &ctx)
        .err()
        .expect("no base url, no provider");
    let said = err.to_string();
    assert!(said.contains("openai-compat:<model>@"), "{said}");
}

/// A hosted endpoint's missing key is `NeedsLogin`, where a local server's is
/// `Anonymous`.
///
/// This is the difference the whole `required` flag exists for: the kernel
/// refuses a turn that starts at `NeedsLogin`, so reporting `Anonymous` for a
/// hosted endpoint would let a turn start that can only end in a 401 the person
/// cannot act on.
#[tokio::test]
async fn a_missing_gemini_key_needs_a_login_rather_than_passing_as_anonymous() {
    use std::sync::Arc;

    use orrery_ext_provider_gemini::GEMINI_METHODS;
    use orrery_openai_wire::auth::{MemoryCredStore, OptionalKeyAuth};
    use orrery_provider::{AuthState, ProviderAuth};

    let empty = Arc::new(MemoryCredStore::default());

    let hosted = OptionalKeyAuth::required("gemini", Arc::clone(&empty) as _, GEMINI_METHODS);
    let AuthState::NeedsLogin { reason } = hosted.state().await.expect("state") else {
        panic!("a hosted endpoint without a key needs a login");
    };
    // The message names both ways to supply one, because a person who has the
    // variable exported is not helped by being told to run a login.
    assert!(reason.contains("/providers gemini"), "{reason}");
    assert!(reason.contains("GEMINI_API_KEY"), "{reason}");

    let local = OptionalKeyAuth::new("ollama", empty as _);
    assert!(
        matches!(local.state().await.expect("state"), AuthState::Anonymous),
        "a local server without a key is anonymous, not locked out"
    );
}

/// What a person is shown, and which variable it reads, are the provider's own
/// words — not one vendor's variable for everybody.
#[test]
fn gemini_describes_its_own_way_in() {
    use orrery_ext_provider_gemini::GEMINI_METHODS;

    let [only] = GEMINI_METHODS else {
        panic!("one way in: {GEMINI_METHODS:?}")
    };
    assert_eq!(only.kind, "api-key");
    assert_eq!(only.label, "Gemini API key");
    let names: Vec<&str> = only.vars.iter().map(|v| v.name).collect();
    assert!(names.contains(&"GEMINI_API_KEY"), "{names:?}");
}
