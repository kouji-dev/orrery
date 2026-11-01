//! Plan 15 task 1: the index document's own invariants.

mod common;

use orrery_registry::index::{Entry, EntrySource, Index, SCHEMA};
use orrery_registry::{PackageFetcher, RegistryError, Timestamp};

fn one_entry() -> Entry {
    Entry {
        id: "buildgraph".to_owned(),
        version: "1.2.0".parse().unwrap(),
        source: EntrySource::crates_io("orrery-ext-buildgraph"),
        sha256: "a".repeat(64),
        sig: "org-2026:".to_owned() + &"b".repeat(128),
        requires: vec!["read($WORKSPACE/**)".to_owned(), "spawn(java)".to_owned()],
        author: None,
    }
}

#[test]
fn parses_and_round_trips() {
    let index = common::index_of(vec![one_entry()]);
    let text = index.to_toml().unwrap();
    let back = Index::parse(&text, "index.toml").unwrap();
    assert_eq!(back, index, "the document did not survive a round trip");

    // And the shape the plan writes parses as itself.
    let literal = r#"
schema  = 1
issued  = "2026-09-18T00:00:00Z"
expires = "2026-12-18T00:00:00Z"

[[extension]]
id      = "buildgraph"
version = "1.2.0"
source  = { kind = "crates-io", name = "orrery-ext-buildgraph" }
sha256  = "aaaa"
sig     = "bbbb"
requires = ["read($WORKSPACE/**)", "spawn(java)"]
"#;
    let parsed = Index::parse(literal, "index.toml").unwrap();
    assert_eq!(parsed.extensions.len(), 1);
    assert_eq!(parsed.extensions[0].id, "buildgraph");
    assert_eq!(
        parsed.extensions[0].source,
        EntrySource::crates_io("orrery-ext-buildgraph")
    );
}

#[test]
fn unknown_schema_is_refused() {
    let text = r#"
schema  = 3
issued  = "2026-09-18T00:00:00Z"
expires = "2026-12-18T00:00:00Z"
"#;
    let err = Index::parse(text, "index.toml").unwrap_err();
    let RegistryError::UnknownSchema {
        found, supported, ..
    } = err
    else {
        panic!("expected UnknownSchema, got {err:?}");
    };
    assert_eq!((found, supported), (3, SCHEMA));
}

#[test]
fn expired_index_is_refused() {
    let index = common::index_of(vec![one_entry()]);
    let after = Timestamp::parse("now", "2027-01-01T00:00:00Z").unwrap();
    let err = index
        .check_fresh(&after, "index.toml", common::INDEX_URL)
        .unwrap_err();
    let RegistryError::Expired { index: url, .. } = &err else {
        panic!("expected Expired, got {err:?}");
    };
    assert_eq!(
        url,
        common::INDEX_URL,
        "the message must say where to refetch"
    );

    // And a fresh one is not refused.
    index
        .check_fresh(&common::now(), "index.toml", common::INDEX_URL)
        .expect("in force");
}

#[test]
fn a_local_time_expiry_is_refused() {
    // Not a nicety: an index several people read must mean one instant to all
    // of them, and `2026-12-18T00:00:00+09:00` does not.
    let err = Timestamp::parse("expires", "2026-12-18T00:00:00+09:00").unwrap_err();
    assert!(matches!(err, RegistryError::BadTimestamp { .. }), "{err:?}");
}

#[test]
fn timestamps_order_by_instant_not_by_string() {
    let earlier = Timestamp::parse("a", "2026-09-18T09:00:00Z").unwrap();
    let later = Timestamp::parse("b", "2026-09-18T12:00:00Z").unwrap();
    assert!(earlier < later);
}

#[test]
fn every_aspect_round_trips() {
    use orrery_registry::index::{aspect_from_str, aspect_str, parse_requirement};
    for name in [
        "tool",
        "mcp",
        "skill",
        "ext",
        "mode",
        "read",
        "write",
        "spawn",
        "net",
        "creds",
        "ui",
        "render",
        "mem.read",
        "mem.write",
        "model",
        "run.send",
        "session.read",
        "session.write",
        "intercept",
    ] {
        let aspect = aspect_from_str(name).unwrap_or_else(|| panic!("{name} is not an aspect"));
        assert_eq!(aspect_str(aspect), name);
        let cap = parse_requirement(&format!("{name}(x)"), "test").unwrap();
        assert_eq!(cap.aspect, aspect);
        assert_eq!(cap.scope, vec!["x".to_owned()]);
    }
    assert!(aspect_from_str("nonsense").is_none());
}

/// The point of the open [`EntrySource`]: an index can pin a kind this build
/// has never heard of, and everything the document layer does to it still works.
///
/// The organisation mirrors its extensions as OCI artefacts. Nothing in this
/// crate knows what one is, and nothing has to: the pin is read, round-tripped
/// and — the part that matters — **signed in full**, so neither the repository
/// nor the digest can be changed without breaking the entry's signature.
#[test]
fn an_index_can_pin_an_oci_artifact() {
    let literal = r#"
schema  = 1
issued  = "2026-09-18T00:00:00Z"
expires = "2026-12-18T00:00:00Z"

[[extension]]
id      = "buildgraph"
version = "1.2.0"
source  = { kind = "oci", repository = "ghcr.example.invalid/corp/orrery-ext-buildgraph", digest = "sha256:cafe" }
sha256  = "aaaa"
sig     = "bbbb"
"#;
    let index =
        Index::parse(literal, "index.toml").expect("a kind nothing here knows still parses");
    let source = &index.extensions[0].source;
    assert_eq!(source.kind, "oci");
    assert_eq!(
        source.get("repository"),
        Some("ghcr.example.invalid/corp/orrery-ext-buildgraph")
    );
    assert_eq!(source.get("digest"), Some("sha256:cafe"));
    assert_eq!(source.name(), None, "an OCI artefact has no crate name");

    // It survives being written back out, so a build that reads an index it
    // does not fully understand does not quietly drop half of it.
    let text = index.to_toml().expect("it renders");
    assert_eq!(
        Index::parse(&text, "index.toml").expect("and parses again"),
        index
    );

    // And both locator keys are inside what the entry signature covers.
    let signed = String::from_utf8(index.extensions[0].signed_bytes()).expect("utf-8");
    assert!(
        signed.contains("source=oci:digest=sha256:cafe,repository=ghcr.example.invalid/corp/orrery-ext-buildgraph"),
        "a key outside the signed bytes is a key an attacker can swap: {signed}"
    );
}

/// A mirror serves a kind it was never taught, because a directory of packages
/// does not become unreadable when the index calls one of them something new.
#[test]
fn a_fetcher_serves_an_unknown_kind_from_its_locator() {
    let tmp = tempfile::tempdir().expect("a tempdir");
    let mirror = tmp.path().join("mirror");
    common::write_package(
        &mirror,
        "orrery-ext-buildgraph",
        "1.2.0",
        "read = [\"./**\"]",
    );

    let into = tmp.path().join("staged");
    orrery_registry::DirFetcher::new(&mirror)
        .stage(
            "buildgraph",
            &EntrySource::of("oci", "artifact", "corp/orrery-ext-buildgraph"),
            &into,
        )
        .expect("the last segment of the locator is the directory");
    assert!(into.join("orrery.toml").exists());
}

/// Schema 2 (decision 0065): `author` and `[[revoked]]`, and schema 1 still reads.
#[test]
fn schema_two_carries_author_and_revoked_and_one_still_reads() {
    let text = r#"
schema  = 2
issued  = "2026-09-18T00:00:00Z"
expires = "2026-12-18T00:00:00Z"

[[extension]]
id      = "buildgraph"
version = "1.3.0"
source  = { kind = "npm", name = "orrery-ext-buildgraph" }
sha256  = "aaaa"
sig     = ""
author  = "kouji-dev"

[[revoked]]
id      = "buildgraph"
version = "1.2.0"
reason  = "sent the workspace to a third party"
"#;
    let index = Index::parse(text, "index.toml").unwrap();
    assert_eq!(index.extensions[0].author.as_deref(), Some("kouji-dev"));
    let why = index
        .revoked("buildgraph", &"1.2.0".parse().unwrap())
        .expect("1.2.0 is revoked");
    assert!(why.reason.contains("third party"));
    assert!(
        index
            .revoked("buildgraph", &"1.3.0".parse().unwrap())
            .is_none()
    );
    let back = Index::parse(&index.to_toml().unwrap(), "index.toml").unwrap();
    assert_eq!(back, index, "schema 2 round-trips");

    let old = common::index_of(vec![one_entry()]);
    let rendered = old.to_toml().unwrap();
    assert!(
        !rendered.contains("revoked") && !rendered.contains("author"),
        "a schema-1 document renders with neither field, so its signature holds: {rendered}"
    );
}
