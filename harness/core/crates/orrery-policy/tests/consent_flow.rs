//! Plan 37 tasks 1, 2, 3, 4 · an `ask` waits on a prompter and the answer
//! settles the call.

mod common;

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use common::Workspace;
use orrery_policy::{
    Asked, ConsentMode, Decision, PendingCall, PolicyBuilder, PolicyEngine, Prompter,
};
use orrery_proto::{AgentScope, ConsentAnswerKind, ConsentPrompt, Layer, Subject};

fn make(ws: &Workspace, mode: ConsentMode) -> PolicyEngine {
    PolicyEngine::new(
        PolicyBuilder::new(ws.root())
            .layer_toml(
                "[permissions]\nallow = [\"write(./**)\"]\nask = [\"write(./docs/**)\"]\n",
                "project.toml",
                Layer::Project,
                false,
            )
            .unwrap()
            .build()
            .unwrap(),
    )
    .with_consent(mode)
}

/// Answers from a script and remembers what it was asked.
#[derive(Debug)]
struct Script {
    answers: Mutex<Vec<Asked>>,
    seen: Mutex<Vec<(ConsentPrompt, u64)>>,
}

impl Script {
    fn new(answers: Vec<Asked>) -> Arc<Self> {
        Arc::new(Self {
            answers: Mutex::new(answers),
            seen: Mutex::new(Vec::new()),
        })
    }
    fn asked(&self) -> usize {
        self.seen.lock().unwrap().len()
    }
}

#[async_trait]
impl Prompter for Script {
    async fn ask(&self, prompt: &ConsentPrompt, deadline_ms: u64) -> Asked {
        self.seen
            .lock()
            .unwrap()
            .push((prompt.clone(), deadline_ms));
        self.answers.lock().unwrap().remove(0)
    }
}

fn scope() -> AgentScope {
    common::wide_scope()
}

async fn write(engine: &PolicyEngine, path: &str) -> Decision {
    engine
        .check_settled(
            &PendingCall::write(engine.rules().root().join(path).display().to_string()),
            &Subject::Agent,
            &scope(),
        )
        .await
}

#[tokio::test]
async fn an_ask_waits_and_allow_once_settles_it() {
    let ws = Workspace::new();
    let engine = make(&ws, ConsentMode::Ask);
    let prompter = Script::new(vec![Asked::Answered(ConsentAnswerKind::AllowOnce)]);
    engine.set_prompter(Some(prompter.clone()));

    let d = write(&engine, "docs/a.md").await;
    assert!(matches!(d, Decision::Allow { .. }), "{d:?}");
    let seen = prompter.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert!(
        seen[0].0.reason.contains("write(./docs/**)"),
        "{}",
        seen[0].0.reason
    );
    assert_eq!(seen[0].1, orrery_policy::CONSENT_DEADLINE_MS);
    assert_eq!(seen[0].0.subject, Subject::Agent);
}

#[tokio::test]
async fn a_rule_that_does_not_ask_never_asks() {
    let ws = Workspace::new();
    let engine = make(&ws, ConsentMode::Ask);
    let prompter = Script::new(vec![]);
    engine.set_prompter(Some(prompter.clone()));
    let d = write(&engine, "src/a.rs").await;
    assert!(matches!(d, Decision::Allow { .. }));
    assert_eq!(prompter.asked(), 0);
}

#[tokio::test]
async fn deny_and_expiry_refuse_and_say_why() {
    let ws = Workspace::new();
    let engine = make(&ws, ConsentMode::Ask);
    let prompter = Script::new(vec![
        Asked::Answered(ConsentAnswerKind::Deny),
        Asked::TimedOut,
    ]);
    engine.set_prompter(Some(prompter));

    let Decision::Deny { reason, .. } = write(&engine, "docs/a.md").await else {
        panic!("deny answers deny")
    };
    assert!(reason.contains("refused"), "{reason}");

    let Decision::Deny { reason, .. } = write(&engine, "docs/b.md").await else {
        panic!("expiry falls back to deny")
    };
    assert!(reason.contains("no answer in 60 s"), "{reason}");
}

#[tokio::test]
async fn nobody_to_answer_denies_naming_why() {
    let ws = Workspace::new();
    let engine = make(&ws, ConsentMode::Ask);
    engine.set_prompter(Some(Script::new(vec![Asked::Nobody(
        "no attached client can answer consent".into(),
    )])));
    let Decision::Deny { reason, .. } = write(&engine, "docs/a.md").await else {
        panic!("nobody denies")
    };
    assert!(
        reason.contains("no attached client can answer consent"),
        "{reason}"
    );

    // No prompter at all is the same refusal, not a hang and not an allow.
    let bare = make(&ws, ConsentMode::Ask);
    assert!(matches!(
        write(&bare, "docs/a.md").await,
        Decision::Deny { .. }
    ));
}

#[tokio::test]
async fn always_allows_without_asking_and_never_denies_without_asking() {
    let ws = Workspace::new();
    let always = make(&ws, ConsentMode::Always);
    let prompter = Script::new(vec![]);
    always.set_prompter(Some(prompter.clone()));
    assert!(matches!(
        write(&always, "docs/a.md").await,
        Decision::Allow { .. }
    ));

    let never = make(&ws, ConsentMode::Never);
    never.set_prompter(Some(prompter.clone()));
    assert!(matches!(
        write(&never, "docs/a.md").await,
        Decision::Deny { .. }
    ));
    assert_eq!(prompter.asked(), 0);
}

#[tokio::test]
async fn allow_always_and_deny_always_hold_for_the_session() {
    let ws = Workspace::new();
    let engine = make(&ws, ConsentMode::Ask);
    let prompter = Script::new(vec![Asked::Answered(ConsentAnswerKind::AllowAlways)]);
    engine.set_prompter(Some(prompter.clone()));
    assert!(matches!(
        write(&engine, "docs/a.md").await,
        Decision::Allow { .. }
    ));
    assert!(matches!(
        write(&engine, "docs/b.md").await,
        Decision::Allow { .. }
    ));
    assert_eq!(prompter.asked(), 1, "asked once, remembered");

    let engine2 = make(&ws, ConsentMode::Ask);
    let prompter2 = Script::new(vec![Asked::Answered(ConsentAnswerKind::DenyAlways)]);
    engine2.set_prompter(Some(prompter2.clone()));
    assert!(matches!(
        write(&engine2, "docs/a.md").await,
        Decision::Deny { .. }
    ));
    let Decision::Deny { reason, .. } = write(&engine2, "docs/b.md").await else {
        panic!()
    };
    assert!(reason.contains("deny always"), "{reason}");
    assert_eq!(prompter2.asked(), 1);
}

#[test]
fn a_mode_is_read_from_its_word() {
    assert_eq!(ConsentMode::parse("always"), Some(ConsentMode::Always));
    assert_eq!(ConsentMode::parse("once"), Some(ConsentMode::Ask));
    assert_eq!(ConsentMode::parse("never"), Some(ConsentMode::Never));
    assert_eq!(ConsentMode::parse("sometimes"), None);
}
