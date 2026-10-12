//! Platform plan 01 gap 7: the writer lease names where its holder can be
//! reached, so a second process refused the session can say where to attach.

use std::path::{Path, PathBuf};

use orrery_harness::{Harness, ResolvedConfig};

fn stream(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams")
        .join(name)
}

fn lease(state_dir: &Path, session: &str) -> (String, Option<String>) {
    let db = rusqlite::Connection::open(state_dir.join("sessions.db")).expect("the store");
    db.query_row(
        "SELECT kind, endpoint FROM writers WHERE session = ?1",
        [session],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .expect("a writer row")
}

#[test]
fn lease_carries_the_holders_endpoint() {
    let dir = tempfile::tempdir().expect("a workspace");
    let mut config = ResolvedConfig::fixture(dir.path(), vec![stream("text-turn.jsonl")]);
    config.holder = "node".to_owned();
    config.endpoint = Some("pipe:orrery-node-test".to_owned());
    let state_dir = config.state_dir.clone();
    let harness = Harness::build(config).expect("a harness");
    let session = harness.session().to_string();

    assert_eq!(
        lease(&state_dir, &session),
        ("node".to_owned(), Some("pipe:orrery-node-test".to_owned())),
        "the claim at build carries the endpoint"
    );

    harness
        .block_on(harness.advertise(Some("pipe:elsewhere".to_owned())))
        .expect("re-claimed");
    assert_eq!(
        lease(&state_dir, &session).1.as_deref(),
        Some("pipe:elsewhere")
    );
    assert_eq!(harness.holder().endpoint.as_deref(), Some("pipe:elsewhere"));
}
