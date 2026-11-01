//! `orrery-client/1` (decision 0038): what each method needs, and what a
//! refusal says.

use orrery_ext_api::ClientGrant;
use orrery_ext_api::client::{self, method};

#[test]
fn every_method_needs_draw_and_only_consent_needs_more() {
    for m in [
        method::ATTACH,
        method::DETACH,
        method::SUBMIT,
        method::CANCEL,
        method::INTENT,
        method::UI_INTENT,
        method::COMMAND,
        method::REATTACH,
        method::WATCH,
        method::UNWATCH,
    ] {
        assert_eq!(client::required_grant(m), Some(ClientGrant::Draw), "{m}");
    }
    assert_eq!(
        client::required_grant(method::CONSENT),
        Some(ClientGrant::Consent)
    );
    assert_eq!(client::required_grant("control/nope"), None);
}

#[test]
fn a_method_outside_the_grant_is_refused_naming_it() {
    let held = [ClientGrant::Draw];
    assert!(client::check("acme", method::SUBMIT, &held).is_ok());
    let why = client::check("acme", method::CONSENT, &held).unwrap_err();
    assert!(why.contains("control/consent"), "{why}");
    assert!(why.contains("consent"), "{why}");
    assert!(why.contains("acme"), "{why}");
    assert!(why.contains("[grants]"), "the fix is named: {why}");
}

#[test]
fn no_grant_at_all_refuses_even_attach() {
    let why = client::check("acme", method::ATTACH, &[]).unwrap_err();
    assert!(why.contains("draw"), "{why}");
}

#[test]
fn attach_round_trips_and_defaults_are_forgiving() {
    let p: client::AttachParams =
        serde_json::from_str(r#"{"protocol":"orrery-client/1","session":"s1"}"#).unwrap();
    assert_eq!(p.protocol, client::PROTOCOL);
    assert!(p.capabilities.is_empty());
    assert_eq!(p.since, None);
}
