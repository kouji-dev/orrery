//! Plan 36 tasks 7 and 8: what a client must draw (every Tier 1 element is
//! required; scope change of 2026-09-30) and how elements are registered
//! (decision 0039).

use std::collections::BTreeSet;
use std::path::PathBuf;

use orrery_ext_api::elements::{
    self, Assessment, ElementRegistry, REQUIRED_TO_RUN, assess, check_package, consent_verdict,
};
use orrery_ext_api::manifest::{ClientGrant, ExtensionManifest};

fn strings(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|s| (*s).to_owned()).collect()
}

fn full() -> Vec<String> {
    strings(REQUIRED_TO_RUN)
}

fn quoted(ids: &[String]) -> String {
    ids.iter()
        .map(|d| format!("\"{d}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

#[test]
fn the_full_set_is_drawn_and_reports_nothing() {
    let a = assess(&full(), &BTreeSet::new());
    assert!(a.missing_required.is_empty(), "{a:?}");
    assert!(a.refusal("ratatui").is_none());
    assert!(a.warning("ratatui").is_none());
}

#[test]
fn a_missing_required_element_is_refused_naming_it_and_the_fix() {
    let draws: Vec<String> = full()
        .into_iter()
        .filter(|d| d != "thread" && d != "input")
        .collect();
    let a = assess(&draws, &BTreeSet::new());
    assert_eq!(a.missing_required, vec!["thread", "input"]);
    let why = a.refusal("acme").expect("refused");
    assert!(why.contains("client \"acme\""), "{why}");
    assert!(why.contains("thread") && why.contains("input"), "{why}");
    assert!(
        why.contains("Writing a client"),
        "the fix points at the docs: {why}"
    );
    assert!(
        why.contains("implement"),
        "and tells the author to implement it: {why}"
    );
}

#[test]
fn every_tier_one_element_is_required_including_consent() {
    for id in [
        "layout", "banner", "thread", "message", "input", "footer", "status", "overlay", "dock",
        "consent", "trust", "toast", "retry", "update", "exit", "notify", "mode",
    ] {
        assert!(REQUIRED_TO_RUN.contains(&id), "{id}");
        assert!(elements::is_tier1(id), "{id}");
    }
    let no_consent: Vec<String> = full().into_iter().filter(|d| d != "consent").collect();
    let why = assess(&no_consent, &BTreeSet::new())
        .refusal("acme")
        .expect("consent is required");
    assert!(
        why.contains("consent") && why.contains("implement"),
        "{why}"
    );
}

#[test]
fn a_claim_nobody_defines_counts_as_not_drawn() {
    let mut draws = full();
    draws.push("acme.mystery".into());
    let a = assess(&draws, &BTreeSet::new());
    assert_eq!(a.unknown, vec!["acme.mystery"]);
    let known: BTreeSet<String> = ["acme.mystery".to_owned()].into();
    assert!(assess(&draws, &known).unknown.is_empty());
}

#[test]
fn consent_needs_the_element_and_the_grant() {
    let grants = [ClientGrant::Draw, ClientGrant::Consent];
    assert!(consent_verdict("x", &full(), &grants).is_ok());

    let no_screen: Vec<String> = full().into_iter().filter(|d| d != "consent").collect();
    assert_eq!(
        consent_verdict("x", &no_screen, &grants).unwrap_err(),
        "client \"x\" has no consent screen"
    );
    let why = consent_verdict("x", &full(), &[ClientGrant::Draw]).unwrap_err();
    assert!(
        why.contains("client \"x\"") && why.contains("consent") && why.contains("grant"),
        "{why}"
    );
}

// ---- elements: registry, Tier 1 refusal, fixtures ----

fn package(name: &str, extra: &str) -> ExtensionManifest {
    let src = format!(
        "[extension]\napi = \"orrery-ext/1\"\nname = \"{name}\"\nversion = \"0.1.0\"\nruntime = \"node\"\n{extra}"
    );
    ExtensionManifest::from_toml_str(&src, format!("{name}/orrery.toml")).expect("parses")
}

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("orrery-elements-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const CLIENT: &str = "\n[[provides.clients]]\nid = \"acme\"\nrole = \"named\"\nentry = \"x.js\"\n";
const GRANT: &str = "\n[grants]\nclient = [\"draw\"]\n";
const CARD: &str =
    "[[provides.elements]]\nid = \"acme.card\"\nfallback = \"text\"\nfixture = \"f.json\"\n";

#[test]
fn a_tier_one_element_id_is_refused_at_parse() {
    for id in ["consent", "thread", "layout", "toast", "footer"] {
        let src = format!(
            "[extension]\napi = \"orrery-ext/1\"\nname = \"acme\"\nversion = \"0.1.0\"\nruntime = \"node\"\n\
             [[provides.elements]]\nid = \"{id}\"\nfallback = \"text\"\nfixture = \"f.json\"\n"
        );
        let err = ExtensionManifest::from_toml_str(&src, "acme/orrery.toml")
            .expect_err(id)
            .to_string();
        assert!(err.contains(id) && err.contains("host"), "{err}");
    }
}

#[test]
fn an_element_fallback_must_be_a_core_element() {
    let d = dir("fallback");
    std::fs::write(d.join("f.json"), r#"{"props":{}}"#).unwrap();
    let m = package(
        "acme",
        "[[provides.elements]]\nid = \"acme.card\"\nfallback = \"nope\"\nfixture = \"f.json\"\n",
    );
    let err = check_package(&m, &d).expect_err("refused");
    assert!(
        err.contains("acme.card") && err.contains("nope") && err.contains("core"),
        "{err}"
    );
}

#[test]
fn an_element_fixture_must_exist_and_parse() {
    let d = dir("fixture");
    let m = package("acme", CARD);
    let err = check_package(&m, &d).expect_err("missing");
    assert!(err.contains("acme.card") && err.contains("f.json"), "{err}");
    std::fs::write(d.join("f.json"), "not json").unwrap();
    assert!(check_package(&m, &d).is_err());
    std::fs::write(d.join("f.json"), r#"{"props":{"title":"x"}}"#).unwrap();
    assert!(check_package(&m, &d).is_ok());
}

#[test]
fn a_fixture_is_checked_against_the_props_schema() {
    let d = dir("schema");
    std::fs::write(
        d.join("s.json"),
        r#"{"type":"object","required":["title"],"properties":{"title":{"type":"string"}}}"#,
    )
    .unwrap();
    let m = package(
        "acme",
        "[[provides.elements]]\nid = \"acme.card\"\nprops = \"s.json\"\nfallback = \"text\"\nfixture = \"f.json\"\n",
    );
    std::fs::write(d.join("f.json"), r#"{"props":{}}"#).unwrap();
    let err = check_package(&m, &d).expect_err("title is required");
    assert!(err.contains("title"), "{err}");
    std::fs::write(d.join("f.json"), r#"{"props":{"title":3}}"#).unwrap();
    assert!(check_package(&m, &d).is_err(), "wrong type");
    std::fs::write(d.join("f.json"), r#"{"props":{"title":"ok"}}"#).unwrap();
    assert!(check_package(&m, &d).is_ok());
}

#[test]
fn install_refuses_a_client_missing_a_required_element() {
    let d = dir("client");
    let m = package(
        "acme",
        &format!("{CLIENT}draws = [\"layout\", \"thread\"]\n{GRANT}"),
    );
    let err = check_package(&m, &d).expect_err("refused");
    assert!(
        err.contains("message") && err.contains("implement"),
        "{err}"
    );

    let m = package(
        "acme",
        &format!("{CLIENT}draws = [{}]\n{GRANT}", quoted(&full())),
    );
    assert!(
        check_package(&m, &d).expect("installs").is_empty(),
        "the full set warns of nothing"
    );

    let some: Vec<String> = full().into_iter().filter(|d| d != "consent").collect();
    let m = package(
        "acme",
        &format!(
            "{CLIENT}draws = [{}]
{GRANT}",
            quoted(&some)
        ),
    );
    let err = check_package(&m, &d).expect_err("consent is required too");
    assert!(err.contains("consent"), "{err}");
}

#[test]
fn a_registry_offers_each_element_once() {
    let mut r = ElementRegistry::default();
    r.add(&package("acme", CARD)).expect("first");
    let err = r
        .add(&package("other", CARD))
        .expect_err("shadowing is refused");
    assert!(err.contains("acme.card") && err.contains("acme"), "{err}");
    assert!(r.get("acme.card").is_some());
    assert_eq!(r.fallback_for("acme.card"), Some("text"));
    assert!(r.known().contains("acme.card") && r.known().contains("thread"));
}

#[test]
fn assessment_is_plain_data() {
    let a: Assessment = assess(&[], &BTreeSet::new());
    assert_eq!(a.missing_required.len(), REQUIRED_TO_RUN.len());
}

// ---- install-time conformance: a client's own fixtures (plan 36 gap 2) ----

use orrery_ext_api::elements::{Proof, judge, probe_cases, proven_draws};

fn fixtures_client(tag: &str) -> (ExtensionManifest, PathBuf) {
    let d = dir(tag);
    std::fs::create_dir_all(d.join("fx")).unwrap();
    let m = package(
        "acme",
        &format!(
            "{CLIENT}fixtures = \"fx\"\ndraws = [{}]\n{GRANT}",
            quoted(&full())
        ),
    );
    (m, d)
}

#[test]
fn the_cases_are_the_claims_that_ship_a_fixture() {
    let (m, d) = fixtures_client("cases");
    std::fs::write(
        d.join("fx/consent.json"),
        r#"{"base":{"a":1},"states":{"loading":{"b":2}}}"#,
    )
    .unwrap();
    std::fs::write(d.join("fx/thread.json"), r#"{"props":{"rows":[]}}"#).unwrap();
    // Not claimed, so not run.
    std::fs::write(d.join("fx/ghost.json"), r#"{"props":{}}"#).unwrap();
    let cases = probe_cases(&m.provides.clients[0], &d).expect("reads");
    let ids: Vec<(&str, &str)> = cases
        .iter()
        .map(|c| (c.element.as_str(), c.case.as_str()))
        .collect();
    assert_eq!(
        ids,
        vec![
            ("thread", "props"),
            ("consent", "base"),
            ("consent", "loading")
        ],
        "{ids:?}"
    );
    let loading = cases.iter().find(|c| c.case == "loading").unwrap();
    assert_eq!(
        loading.props,
        serde_json::json!({"a": 1, "b": 2}),
        "a state is the base with its changes"
    );
}

#[test]
fn a_fixture_that_does_not_parse_names_the_file() {
    let (m, d) = fixtures_client("badfx");
    std::fs::write(d.join("fx/consent.json"), "nope").unwrap();
    let err = probe_cases(&m.provides.clients[0], &d).expect_err("refused");
    assert!(
        err.contains("consent.json") && err.contains("acme"),
        "{err}"
    );
}

#[test]
fn a_failed_required_claim_refuses_naming_it() {
    let (m, _d) = fixtures_client("req");
    let mut proof = Proof::default();
    proof
        .failed
        .insert("thread".into(), "threw: no rows".into());
    let err = judge(&m.provides.clients[0], &proof).expect_err("refused");
    assert!(
        err.contains("thread") && err.contains("no rows") && err.contains("required"),
        "{err}"
    );
}

#[test]
fn a_failed_consent_claim_refuses_too() {
    let (m, _d) = fixtures_client("consent");
    let mut proof = Proof::default();
    proof
        .failed
        .insert("consent".into(), "threw: no choices".into());
    let err = judge(&m.provides.clients[0], &proof).expect_err("consent is required");
    assert!(
        err.contains("consent") && err.contains("no choices"),
        "{err}"
    );
}

#[test]
fn a_failed_claim_on_a_tier_two_element_counts_as_not_drawn_and_warns() {
    let (m, _d) = fixtures_client("tier2");
    let mut proof = Proof::default();
    proof
        .failed
        .insert("markdown".into(), "threw: no blocks".into());
    let warnings = judge(&m.provides.clients[0], &proof).expect("installs");
    let all = warnings.join(
        "
",
    );
    assert!(
        all.contains("markdown") && all.contains("not drawn") && all.contains("no blocks"),
        "{all}"
    );
    let effective = proven_draws(&["thread".to_owned(), "markdown".to_owned()], &proof.failed);
    assert_eq!(effective, vec!["thread".to_owned()]);
}

#[test]
fn a_proof_with_nothing_failed_is_silent() {
    let (m, _d) = fixtures_client("ok");
    assert!(
        judge(&m.provides.clients[0], &Proof::default())
            .unwrap()
            .is_empty()
    );
}
