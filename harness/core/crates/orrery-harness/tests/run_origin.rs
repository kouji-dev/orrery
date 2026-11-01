//! Decision 0076 §1: a run an extension started is stored as the extension's,
//! never the person's (decision 0078 `run.send`, a run of its own).

use std::path::{Path, PathBuf};

use orrery_harness::{Harness, ResolvedConfig};
use orrery_proto::{Origin, UserInput, Via};
use orrery_session::TurnKind;
use tokio_util::sync::CancellationToken;

fn stream(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams")
        .join(name)
}

fn user_rows(h: &Harness) -> Vec<Origin> {
    h.block_on(async {
        let root = h.store().open(h.session()).await.unwrap().root;
        h.store().turns(root).await
    })
    .unwrap()
    .into_iter()
    .filter_map(|r| match r.kind {
        TurnKind::User { by, .. } => Some(by),
        _ => None,
    })
    .collect()
}

#[test]
fn a_run_an_extension_started_is_stored_as_its() {
    let dir = tempfile::tempdir().unwrap();
    let config = ResolvedConfig::fixture(
        dir.path(),
        vec![stream("text-turn.jsonl"), stream("text-turn.jsonl")],
    );
    let h = Harness::build(config).expect("builds");

    let by = Origin::Extension {
        id: "git".into(),
        via: Via::Input,
    };
    h.block_on(h.run_named_by(
        "r1",
        UserInput::text("fetch done"),
        by.clone(),
        CancellationToken::new(),
    ))
    .expect("a stop");
    h.block_on(h.run_named("r2", UserInput::text("hello"), CancellationToken::new()))
        .expect("a stop");

    assert_eq!(user_rows(&h), vec![by, Origin::Person]);
}
