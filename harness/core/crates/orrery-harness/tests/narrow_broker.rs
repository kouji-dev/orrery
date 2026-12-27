//! `[permissions."agent:<name>"]` and `[permissions."ext:<id>"]` narrow what the
//! broker lets that caller touch, not only what `explain` says.

use std::sync::Arc;

use orrery_ext_api::{BrokerError, BrokerFacade, SpawnRequest, WriteRequest};
use orrery_harness::{Origin, PolicyBroker, ResolvedConfig};
use orrery_policy::ResolvedRules;
use orrery_proto::{CallId, ExtId, Layer, Subject};
use tokio_util::sync::CancellationToken;

const RULES: &str = r#"
[permissions]
allow = ["tool(*)", "read(./**)", "write(./**)", "spawn(echo *)"]

[permissions."agent:critic"]
deny = ["write(**)"]

[permissions."ext:notes"]
deny = ["write(./private/**)"]
"#;

fn broker(dir: &std::path::Path, origin: Origin) -> Arc<PolicyBroker> {
    let facade = host(dir);
    let call = CallId::new();
    facade.origins().note_origin(call, origin);
    facade.for_call(call, CancellationToken::new())
}

/// The session's broker, outside any call.
fn host(dir: &std::path::Path) -> Arc<PolicyBroker> {
    let stream = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams/text-turn.jsonl");
    let mut config = ResolvedConfig::fixture(dir, vec![stream]);
    let rules = orrery_policy::PolicyBuilder::new(&config.workspace)
        .layer_toml(
            RULES,
            config.workspace.join("orrery.toml"),
            Layer::Project,
            true,
        )
        .unwrap()
        .build()
        .unwrap();
    config.policy = Some(Arc::<ResolvedRules>::new(rules));
    let harness = orrery_harness::Harness::build(config).expect("harness builds");
    let engine = harness.engine().clone();
    PolicyBroker::new(
        engine.clone(),
        Arc::new(orrery_broker::LocalBroker::new(engine.ledger().clone())),
        dir,
        Subject::Agent,
        harness.scope().clone(),
        orrery_harness::default_tool_budget(),
    )
}

fn write(broker: &PolicyBroker, path: &str) -> Result<(), BrokerError> {
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(broker.write(WriteRequest::new(path, "hi")))
        .map(|_| ())
}

#[test]
fn a_read_only_sub_agent_cannot_write() {
    let dir = tempfile::tempdir().unwrap();
    let b = broker(
        dir.path(),
        Origin {
            subject: Subject::SubAgent("critic".into()),
            scope: None,
            ext: None,
        },
    );
    assert!(matches!(write(&b, "a.md"), Err(BrokerError::Denied { .. })));
    assert!(!dir.path().join("a.md").exists());
}

#[test]
fn the_main_agent_still_writes() {
    let dir = tempfile::tempdir().unwrap();
    let b = broker(
        dir.path(),
        Origin {
            subject: Subject::Agent,
            scope: None,
            ext: None,
        },
    );
    write(&b, "a.md").expect("the main agent may write");
}

#[test]
fn an_extension_deny_narrows_its_tools() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("private")).unwrap();
    let b = broker(
        dir.path(),
        Origin {
            subject: Subject::Agent,
            scope: None,
            ext: Some(ExtId::new("notes").unwrap()),
        },
    );
    assert!(matches!(
        write(&b, "private/x.md"),
        Err(BrokerError::Denied { .. })
    ));
    write(&b, "public.md").expect("outside the deny, the extension writes");
}

/// What an extension asks outside any tool call (an ACP agent's writes and
/// permission checks, from its provider stream) meets its `ext:<id>` denies too.
#[test]
fn an_extension_deny_holds_outside_its_calls() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("private")).unwrap();
    let facade = host(dir.path());
    let notes = facade.for_ext(&ExtId::new("notes").unwrap()).unwrap();
    let other = facade.for_ext(&ExtId::new("other").unwrap()).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let write = |b: &Arc<dyn BrokerFacade>, path: &str| {
        rt.block_on(b.write(WriteRequest::new(path, "hi")))
            .map(|_| ())
    };
    assert!(matches!(
        write(&notes, "private/x.md"),
        Err(BrokerError::Denied { .. })
    ));
    write(&notes, "public.md").expect("outside the deny, it writes");
    write(&other, "private/y.md").expect("another extension's deny is not its");
}

/// A command a tool waits for and one left in the background: an allowed one runs in the workspace, and in no other folder.
#[test]
fn an_allowed_command_starts_in_no_other_folder() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    let b = host(dir.path());
    let scope = orrery_proto::AgentScope {
        agent: "main".to_owned(),
        branch: orrery_proto::BranchId::new(),
        tools: vec!["*".to_owned()],
        grant: orrery_proto::Grant::nothing(),
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    for (folder, runs) in [
        ("sub".into(), true),
        ("..".into(), false),
        (other.path().to_path_buf(), false),
        #[cfg(windows)]
        (r"\\127.0.0.1\none".into(), false),
    ] {
        let req = SpawnRequest::shell("echo hi").in_dir(&folder);
        let waited = rt.block_on(b.spawn(req.clone()));
        let left = rt.block_on(b.spawn_background(&req, &Subject::Agent, &scope));
        assert_eq!(waited.is_ok(), runs, "{folder:?}: {waited:?}");
        assert_eq!(left.is_ok(), runs, "{folder:?} in the background");
    }
}
