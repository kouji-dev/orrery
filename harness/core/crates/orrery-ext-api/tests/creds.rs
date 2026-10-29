//! Plan 07, task 9: a credential lives behind the `creds` grant, not in an
//! environment variable, and a store that cannot hold one says so.

use std::sync::Arc;

use orrery_ext_api::creds::{BrokerCredStore, CredStore, EnvCredStore, MemoryCredStore};
use orrery_provider::{AuthMethod, AuthVar};

/// The process environment is one shared thing and the test harness runs these
/// in parallel, so every test that writes to it holds this first. Without it
/// one test's `remove_var` lands in the middle of another's read.
/// A `tokio` mutex rather than a `std` one: it is held across the `await` on
/// every read it is protecting, which is exactly what a blocking guard must
/// not do.
static ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
use orrery_ext_api::testing::{BrokerCall, load_for_test};
use orrery_ext_api::{BrokerError, DeniesEverything};

const MANIFEST: &str = r#"
api = "orrery-ext/1"
runtime = "native"

[extension]
id = "signer"
version = "0.1.0"

[provides]
providers = ["signer"]

[requires]
creds = ["signer"]
"#;

#[tokio::test]
async fn a_granted_credential_comes_through_the_broker_and_is_recorded() {
    let harness = load_for_test(MANIFEST, &["creds:signer"]).expect("the manifest loads");
    harness
        .broker
        .add_credential("signer", "sk-from-the-broker");
    let store = BrokerCredStore::new("ext", harness.ctx("sign").broker);

    assert_eq!(
        store.get("signer").await.expect("read"),
        Some("sk-from-the-broker".to_owned())
    );
    // The point of the grant: the read is a broker call, so it is in the
    // ledger and a person can see that the extension asked.
    assert_eq!(
        harness.recorded(),
        vec![BrokerCall::Credential {
            name: "signer".to_owned(),
            allowed: true,
        }]
    );
}

#[tokio::test]
async fn an_ungranted_credential_is_denied_rather_than_empty() {
    // No `creds` grant at all.
    let harness = load_for_test(MANIFEST, &[]).expect("the manifest loads");
    harness.broker.add_credential("signer", "sk-never-seen");
    let store = BrokerCredStore::new("ext", harness.ctx("sign").broker);

    let e = store.get("signer").await.expect_err("denied");
    assert!(matches!(e, BrokerError::Denied { .. }), "{e:?}");
    // Denied, not `Ok(None)`: "you may not have this" and "there is none" are
    // different answers, and collapsing them sends a person to a login flow
    // that will not help.
}

#[tokio::test]
async fn a_missing_credential_is_none_not_an_error() {
    let harness = load_for_test(MANIFEST, &["creds:signer"]).expect("the manifest loads");
    let store = BrokerCredStore::new("ext", harness.ctx("sign").broker);
    assert_eq!(store.get("signer").await.expect("read"), None);
}

#[tokio::test]
async fn storing_writes_through_the_broker() {
    let harness = load_for_test(MANIFEST, &["creds:signer"]).expect("the manifest loads");
    let store = BrokerCredStore::new("ext", harness.ctx("sign").broker);

    store.put("signer", "sk-typed-at-login").await.expect("put");
    assert_eq!(
        store.get("signer").await.expect("read"),
        Some("sk-typed-at-login".to_owned())
    );
    store.clear("signer").await.expect("clear");
    assert_eq!(store.get("signer").await.expect("read"), None);
}

#[tokio::test]
async fn a_broker_that_denies_everything_denies_this_too() {
    let store = BrokerCredStore::new("ext", Arc::new(DeniesEverything));
    assert!(store.get("signer").await.is_err());
    assert!(store.put("signer", "x").await.is_err());
}

#[tokio::test]
async fn the_env_fallback_reads_but_refuses_to_write() {
    // Named so no real key can collide with it.
    let var = EnvCredStore::var("orrery-test-grant");
    assert_eq!(var, "ORRERY_TEST_GRANT_API_KEY");

    let store = EnvCredStore::derived();
    assert_eq!(store.get("orrery-test-grant").await.expect("read"), None);

    let e = store
        .put("orrery-test-grant", "x")
        .await
        .expect_err("the environment cannot hold a secret");
    assert!(e.to_string().contains(&var), "{e}");
}

/// Plan 19, task E — **this is what the whole group is for.**
///
/// A provider whose key is not `<GRANT>_API_KEY` used to be unreachable from
/// the environment: the store derived one name from the grant and read only
/// that. Here the grant is `vertex`, the variable is Google's own
/// `GOOGLE_APPLICATION_CREDENTIALS`, and the derived `VERTEX_API_KEY` is set
/// to a value the store must never return — because it must never look.
#[tokio::test]
async fn a_key_that_is_not_grant_api_key_is_reachable() {
    let _env = ENV.lock().await;
    const DECLARED: &str = "ORRERY_TEST_GOOGLE_APPLICATION_CREDENTIALS";
    const VARS: &[AuthVar] = &[AuthVar::secret(DECLARED)];

    // SAFETY: single-threaded assignment before any read below; the names are
    // prefixed so nothing real collides with them.
    unsafe {
        std::env::set_var(DECLARED, "/etc/orrery/adc.json");
        std::env::set_var("ORRERY_TEST_VERTEX_API_KEY", "never-read");
    }

    let store = EnvCredStore::derived().with("orrery-test-vertex", VARS.iter().copied());
    assert_eq!(
        store.get("orrery-test-vertex").await.expect("read"),
        Some("/etc/orrery/adc.json".to_owned()),
    );

    // And the derived name is not merely lower-priority, it is not consulted:
    // a declaration is authoritative, so nothing is read behind the provider's
    // back.
    unsafe { std::env::remove_var(DECLARED) };
    assert_eq!(store.get("orrery-test-vertex").await.expect("read"), None);

    unsafe { std::env::remove_var("ORRERY_TEST_VERTEX_API_KEY") };
}

/// The fallback is what makes task E non-breaking: a grant nobody declared
/// reads exactly the variable it read before.
#[tokio::test]
async fn an_undeclared_grant_still_reads_the_derived_var() {
    let _env = ENV.lock().await;
    const OTHER: &[AuthVar] = &[AuthVar::secret("ORRERY_TEST_SOMETHING_ELSE")];
    // SAFETY: as above.
    unsafe { std::env::set_var("ORRERY_TEST_LEGACY_API_KEY", "sk-legacy") };

    // A store that declares *another* grant, so the table is non-empty and the
    // fallback is genuinely per-grant rather than "no declarations at all".
    let store = EnvCredStore::derived().with("orrery-test-declared", OTHER.iter().copied());
    assert_eq!(
        store.get("orrery-test-legacy").await.expect("read"),
        Some("sk-legacy".to_owned()),
    );

    unsafe { std::env::remove_var("ORRERY_TEST_LEGACY_API_KEY") };
}

/// The variables come from the provider's own `methods()`, so a rename cannot
/// leave the store reading a name the provider stopped using. Order is
/// preference order, and the first non-empty variable wins.
#[tokio::test]
async fn from_methods_takes_the_provider_at_its_word() {
    let _env = ENV.lock().await;
    const VARS: &[AuthVar] = &[
        AuthVar::secret("ORRERY_TEST_PREFERRED_KEY"),
        AuthVar::secret("ORRERY_TEST_ALSO_KEY").optional(),
    ];
    const METHODS: &[AuthMethod] = &[
        AuthMethod::api_key("api-key", "A key", VARS),
        // An OAuth method reads no variable and must add none.
        AuthMethod::oauth("device-code", "Sign in"),
    ];

    let store = EnvCredStore::from_methods("orrery-test-two", METHODS);

    // SAFETY: as above.
    unsafe { std::env::set_var("ORRERY_TEST_ALSO_KEY", "second") };
    assert_eq!(
        store.get("orrery-test-two").await.expect("read"),
        Some("second".to_owned()),
    );

    unsafe { std::env::set_var("ORRERY_TEST_PREFERRED_KEY", "first") };
    assert_eq!(
        store.get("orrery-test-two").await.expect("read"),
        Some("first".to_owned()),
    );

    // Blank is absent, not the empty credential: `FOO=` in a CI matrix means
    // "not set here", and signing with "" would reach the server as a 401 the
    // person cannot explain.
    unsafe { std::env::set_var("ORRERY_TEST_PREFERRED_KEY", "  ") };
    assert_eq!(
        store.get("orrery-test-two").await.expect("read"),
        Some("second".to_owned()),
    );

    unsafe {
        std::env::remove_var("ORRERY_TEST_PREFERRED_KEY");
        std::env::remove_var("ORRERY_TEST_ALSO_KEY");
    }
}

/// A refusal that names a variable nothing reads sends a person to export it
/// and wonder why the turn still fails. It names the declared one.
#[tokio::test]
async fn a_refusal_names_the_declared_variable() {
    const VARS: &[AuthVar] = &[AuthVar::secret("ORRERY_TEST_AZURE_OPENAI_KEY")];
    let store = EnvCredStore::derived().with("orrery-test-azure", VARS.iter().copied());

    let put = store
        .put("orrery-test-azure", "x")
        .await
        .expect_err("the environment cannot hold a secret")
        .to_string();
    assert!(put.contains("ORRERY_TEST_AZURE_OPENAI_KEY"), "{put}");
    assert!(!put.contains("ORRERY_TEST_AZURE_API_KEY"), "{put}");

    let clear = store
        .clear("orrery-test-azure")
        .await
        .expect_err("nor clear one")
        .to_string();
    assert!(clear.contains("ORRERY_TEST_AZURE_OPENAI_KEY"), "{clear}");
}

/// A provider needing several values holds them under one grant, so the store
/// has to resolve `<grant>.<key>` as well as the grant itself.
#[tokio::test]
async fn a_keyed_part_reads_its_own_variable() {
    let _env = ENV.lock().await;
    const VARS: &[AuthVar] = &[
        AuthVar::secret("ORRERY_TEST_KEYED_SECRET"),
        AuthVar::public("ORRERY_TEST_KEYED_PROJECT", "project"),
    ];
    let store = EnvCredStore::derived().with("orrery-test-keyed", VARS.iter().copied());

    // SAFETY: as above.
    unsafe {
        std::env::set_var("ORRERY_TEST_KEYED_SECRET", "sk-1");
        std::env::set_var("ORRERY_TEST_KEYED_PROJECT", "my-project");
    }

    assert_eq!(
        store.get("orrery-test-keyed").await.expect("read"),
        Some("sk-1".to_owned()),
    );
    assert_eq!(
        store
            .get(&VARS[1].grant_name("orrery-test-keyed"))
            .await
            .expect("read"),
        Some("my-project".to_owned()),
    );

    unsafe {
        std::env::remove_var("ORRERY_TEST_KEYED_SECRET");
        std::env::remove_var("ORRERY_TEST_KEYED_PROJECT");
    }
}

#[tokio::test]
async fn the_memory_store_round_trips() {
    let store = MemoryCredStore::default();
    assert_eq!(store.get("signer").await.expect("read"), None);
    store.put("signer", "sk-1").await.expect("put");
    assert_eq!(
        store.get("signer").await.expect("read"),
        Some("sk-1".to_owned())
    );
    store.clear("signer").await.expect("clear");
    assert_eq!(store.get("signer").await.expect("read"), None);
}
