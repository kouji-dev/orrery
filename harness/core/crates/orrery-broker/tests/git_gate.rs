//! The gate words git writes (platform decision 0008 §4): the ask carries the
//! exact command and the key, the refusal names the key and the fix.

use std::sync::{Arc, Mutex};

use orrery_broker::EngineGate;
use orrery_policy::{Asked, PolicyBuilder, PolicyEngine, Prompter};
use orrery_proto::{
    AgentScope, BranchId, CallId, ConsentAnswerKind, ConsentPrompt, Grant, Layer, Subject, ToolRef,
};
use orrery_tools::{CallCtx, PolicyCheck, PolicyDecision, ToolBudget};
use serde_json::json;

/// What the config floor writes for an unnamed git write.
const FLOOR_ASK: &str = "[permissions]\nask = [\"tool(git.commit)\", \"tool(git.push)\", \"tool(git.pr)\"]\nallow = [\"tool(*)\"]\n";

#[derive(Debug, Default)]
struct Recorder {
    seen: Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl Prompter for Recorder {
    async fn ask(&self, prompt: &ConsentPrompt, _deadline_ms: u64) -> Asked {
        self.seen.lock().unwrap().push(prompt.reason.clone());
        Asked::Answered(ConsentAnswerKind::AllowOnce)
    }
}

fn gate(config: &str) -> EngineGate {
    let rules = PolicyBuilder::new(std::env::temp_dir())
        .layer_toml(config, "config.toml", Layer::User, false)
        .unwrap()
        .build()
        .unwrap();
    EngineGate::new(Arc::new(PolicyEngine::new(rules)))
}

fn ctx() -> CallCtx {
    CallCtx::new(
        CallId::new(),
        Subject::Agent,
        AgentScope {
            agent: "test".to_owned(),
            branch: BranchId::new(),
            tools: vec!["*".to_owned()],
            grant: Grant::nothing(),
        },
        ToolBudget::new(1000, 1000),
    )
}

fn tool(s: &str) -> ToolRef {
    s.parse().unwrap()
}

#[tokio::test]
async fn allow_when_named() {
    let g = gate("[permissions]\nallow = [\"tool(git.commit)\"]\n");
    let d = g
        .check_settled(&tool("git.commit"), &json!({"message": "m"}), &ctx())
        .await;
    assert!(matches!(d, PolicyDecision::Allow), "{d:?}");
}

#[tokio::test]
async fn ask_shows_the_command_and_the_key() {
    let g = gate(FLOOR_ASK);
    let rec = Arc::new(Recorder::default());
    g.engine().set_prompter(Some(rec.clone()));
    let d = g
        .check_settled(
            &tool("git.push"),
            &json!({"remote": "origin", "branch": "feat"}),
            &ctx(),
        )
        .await;
    assert!(matches!(d, PolicyDecision::Allow), "answered yes: {d:?}");
    let seen = rec.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].contains("git push origin feat"), "{}", seen[0]);
    assert!(
        seen[0].contains("allow = [\"tool(git.push)\"]"),
        "{}",
        seen[0]
    );
}

#[tokio::test]
async fn ask_with_nobody_to_answer_refuses() {
    let g = gate(FLOOR_ASK);
    let d = g
        .check_settled(&tool("git.commit"), &json!({"message": "wip"}), &ctx())
        .await;
    assert!(matches!(d, PolicyDecision::Deny { .. }), "{d:?}");
}

#[tokio::test]
async fn deny_names_the_key_and_the_fix() {
    let g = gate("[permissions]\nallow = [\"tool(*)\"]\ndeny = [\"tool(git.pr)\"]\n");
    match g
        .check_settled(&tool("git.pr"), &json!({"title": "T"}), &ctx())
        .await
    {
        PolicyDecision::Deny { reason, .. } => {
            assert!(reason.contains("tool(git.pr)"), "{reason}");
            assert!(reason.contains("fix:"), "{reason}");
            assert!(reason.contains("[permissions] deny"), "{reason}");
        }
        other => panic!("expected deny, got {other:?}"),
    }
}
