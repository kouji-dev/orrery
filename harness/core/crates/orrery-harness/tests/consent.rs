//! Plan 37 tasks 1-4 · an `ask` rule asks, waits, and obeys the answer, on the
//! real harness with the fixture provider (no paid API).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use orrery_audit::AuditEvent;
use orrery_ext_api::{BrokerFacade, WriteRequest};
use orrery_harness::PolicyBroker;
use orrery_harness::{Harness, ResolvedConfig};
use orrery_kernel::TurnOutcome;
use orrery_policy::{Asked, ConsentMode, Prompter, ResolvedRules};
use orrery_proto::{ConsentAnswerKind, ConsentPrompt, Layer, Subject};
use tokio_util::sync::CancellationToken;

fn stream(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams")
        .join(name)
}

#[derive(Debug)]
struct Script {
    answer: Mutex<Option<Asked>>,
    seen: Mutex<Vec<ConsentPrompt>>,
}

impl Script {
    fn new(answer: Asked) -> Arc<Self> {
        Arc::new(Self {
            answer: Mutex::new(Some(answer)),
            seen: Mutex::new(Vec::new()),
        })
    }
}

#[async_trait]
impl Prompter for Script {
    async fn ask(&self, prompt: &ConsentPrompt, _deadline_ms: u64) -> Asked {
        self.seen.lock().unwrap().push(prompt.clone());
        self.answer.lock().unwrap().take().expect("asked once")
    }
}

struct Rig {
    dir: tempfile::TempDir,
    harness: Harness,
    audit: Arc<orrery_audit::MemorySink>,
}

fn rig(mode: ConsentMode) -> Rig {
    let dir = tempfile::tempdir().expect("workspace");
    let mut config = ResolvedConfig::fixture(
        dir.path(),
        vec![
            stream("tool-call-write-docs.jsonl"),
            stream("text-turn.jsonl"),
        ],
    );
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    let audit = orrery_audit::memory();
    config.audit = audit.clone();
    config.consent = mode;
    let rules = orrery_policy::PolicyBuilder::new(&config.workspace)
        .layer_toml(
            "[permissions]\nallow = [\"tool(*)\", \"read(./**)\", \"write(./**)\"]\nask = [\"write(./docs/**)\"]\n",
            config.workspace.join("orrery.toml"),
            Layer::Project,
            true,
        )
        .unwrap()
        .build()
        .unwrap();
    config.policy = Some(Arc::<ResolvedRules>::new(rules));
    let harness = Harness::build(config).expect("harness builds");
    Rig {
        dir,
        harness,
        audit,
    }
}

fn turn(rig: &Rig) {
    let out = rig
        .harness
        .block_on(
            rig.harness
                .submit("write the notes", CancellationToken::new()),
        )
        .expect("the turn runs");
    assert!(matches!(out, TurnOutcome::Completed { .. }), "{out:?}");
}

fn written(rig: &Rig) -> bool {
    rig.dir.path().join("docs/notes.md").exists()
}

fn answers(rig: &Rig) -> Vec<String> {
    rig.audit
        .records()
        .into_iter()
        .filter_map(|e| match e.event {
            AuditEvent::ConsentAnswer { answer, .. } => Some(answer),
            _ => None,
        })
        .collect()
}

#[test]
fn mode_always_writes_without_asking() {
    let rig = rig(ConsentMode::Always);
    turn(&rig);
    assert!(written(&rig), "always allows the ask");
}

#[test]
fn mode_never_denies_without_asking() {
    let rig = rig(ConsentMode::Never);
    let prompter = Script::new(Asked::Answered(ConsentAnswerKind::AllowOnce));
    rig.harness.engine().set_prompter(Some(prompter.clone()));
    turn(&rig);
    assert!(!written(&rig));
    assert!(
        prompter.seen.lock().unwrap().is_empty(),
        "never does not ask"
    );
}

#[test]
fn the_ask_waits_for_the_person_and_allow_once_writes() {
    let rig = rig(ConsentMode::Ask);
    let prompter = Script::new(Asked::Answered(ConsentAnswerKind::AllowOnce));
    rig.harness.engine().set_prompter(Some(prompter.clone()));
    turn(&rig);
    assert!(written(&rig));
    let seen = prompter.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert!(
        seen[0].reason.contains("write(./docs/**)"),
        "{}",
        seen[0].reason
    );
    assert_eq!(answers(&rig), vec!["allow-once"], "the answer is audited");
}

#[test]
fn deny_leaves_the_file_unwritten_and_the_turn_alive() {
    let rig = rig(ConsentMode::Ask);
    rig.harness
        .engine()
        .set_prompter(Some(Script::new(Asked::Answered(ConsentAnswerKind::Deny))));
    turn(&rig);
    assert!(!written(&rig));
    assert_eq!(answers(&rig), vec!["deny"]);
}

#[test]
fn nobody_to_answer_denies_at_once() {
    let rig = rig(ConsentMode::Ask);
    rig.harness
        .engine()
        .set_prompter(Some(Script::new(Asked::Nobody(
            "no attached client can answer consent".into(),
        ))));
    turn(&rig);
    assert!(!written(&rig));
}

#[test]
fn an_ask_with_no_prompter_is_refused_not_hung() {
    let rig = rig(ConsentMode::Ask);
    turn(&rig);
    assert!(!written(&rig));
}

// ------------------------------------------------------------ task 6 · agents

fn broker_for(rig: &Rig, call: orrery_proto::CallId) -> Arc<PolicyBroker> {
    let engine = rig.harness.engine().clone();
    let facade = PolicyBroker::new(
        engine.clone(),
        Arc::new(orrery_broker::LocalBroker::new(engine.ledger().clone())),
        rig.dir.path(),
        Subject::Agent,
        rig.harness.scope().clone(),
        orrery_harness::default_tool_budget(),
    );
    facade
        .origins()
        .note(call, &Subject::SubAgent("sub-1".into()));
    facade.for_call(call, CancellationToken::new())
}

fn write_req() -> WriteRequest {
    WriteRequest::new("docs/child.md", "hi")
}

#[test]
fn a_childs_ask_names_the_agent_that_wants_it() {
    let rig = rig(ConsentMode::Ask);
    let prompter = Script::new(Asked::Answered(ConsentAnswerKind::AllowOnce));
    rig.harness.engine().set_prompter(Some(prompter.clone()));
    let broker = broker_for(&rig, orrery_proto::CallId::new());
    rig.harness
        .block_on(broker.write(write_req()))
        .expect("allowed once");
    let seen = prompter.seen.lock().unwrap();
    assert_eq!(
        seen[0].subject,
        Subject::SubAgent("sub-1".into()),
        "labelled with the agent"
    );
    assert!(
        seen[0].reason.starts_with("sub-1 wants — "),
        "and the words say so: {}",
        seen[0].reason
    );
}

#[test]
fn a_child_that_cannot_prompt_fails_the_call_with_a_typed_error() {
    let rig = rig(ConsentMode::Ask);
    rig.harness
        .engine()
        .set_prompter(Some(Script::new(Asked::Nobody(
            "no attached client can answer consent".into(),
        ))));
    let broker = broker_for(&rig, orrery_proto::CallId::new());
    let err = rig
        .harness
        .block_on(broker.write(write_req()))
        .expect_err("refused");
    assert!(
        matches!(&err, orrery_ext_api::BrokerError::Denied { reason, .. } if reason.contains("no attached client")),
        "{err:?}"
    );
}
