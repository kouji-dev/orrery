//! The control plane calls a relay that serves a dev CA's certificate
//! (`orrery-relay gen-dev-cert`, the stack's `--tls`) only when it trusts
//! that CA: `CLOUD_TLS_CA`, symmetric with the CLI's `[cloud] tls_ca`.

use orrery_cloud::integrations::{HttpRelayHint, RelayHint, relay_http_client};

#[tokio::test]
async fn the_hint_reaches_a_dev_ca_relay_only_with_cloud_tls_ca() {
    let dir = tempfile::tempdir().unwrap();
    let dev =
        orrery_relay::devcert::generate(&["127.0.0.1".to_owned(), "localhost".to_owned()]).unwrap();
    let (ca, cert, key) = (
        dir.path().join("ca.pem"),
        dir.path().join("cert.pem"),
        dir.path().join("key.pem"),
    );
    std::fs::write(&ca, &dev.ca_pem).unwrap();
    std::fs::write(&cert, &dev.cert_pem).unwrap();
    std::fs::write(&key, &dev.key_pem).unwrap();
    let cfg = orrery_relay::server::RelayConfig::new("http://127.0.0.1:9", "relay-secret");
    let relay = orrery_relay::server::serve_tls("127.0.0.1:0".parse().unwrap(), cfg, &cert, &key)
        .await
        .unwrap();
    let base = relay.url();
    assert!(base.starts_with("https://"), "{base}");

    // Without the CA: the TLS handshake fails, as it did on the stack.
    let plain = HttpRelayHint::new(
        base.clone(),
        "relay-secret".into(),
        relay_http_client(None).unwrap(),
    );
    let why = plain.hint("m-1", "config").await.unwrap_err();
    assert!(
        !why.contains("HTTP "),
        "the request must not get through: {why}"
    );

    // With it: the relay answers (the machine is offline, which is its answer, not TLS's).
    let trusted = HttpRelayHint::new(
        base,
        "relay-secret".into(),
        relay_http_client(Some(&ca)).unwrap(),
    );
    match trusted.hint("m-1", "config").await {
        Ok(()) => {}
        Err(why) => assert!(
            why.contains("HTTP "),
            "TLS must pass with CLOUD_TLS_CA: {why}"
        ),
    }
    relay.shutdown();
}

#[test]
fn a_cloud_tls_ca_that_is_not_a_ca_names_the_key_and_the_fix() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nope.pem");
    let why = relay_http_client(Some(&missing)).unwrap_err();
    assert!(
        why.contains("CLOUD_TLS_CA") && why.contains("fix:"),
        "{why}"
    );
    let junk = dir.path().join("junk.pem");
    std::fs::write(&junk, "not a certificate").unwrap();
    let why = relay_http_client(Some(&junk)).unwrap_err();
    assert!(
        why.contains("CLOUD_TLS_CA") && why.contains("BEGIN CERTIFICATE"),
        "{why}"
    );
}
