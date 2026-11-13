//! Decision 0132 §8: a command an extension starts for itself, under the floor.
//!
//! The floor asks before any command starts. That ask is for the agent's
//! commands: an extension that declared `spawn` and was granted it at load
//! starts its own as before 0132, unless a rule a person wrote says otherwise.

use orrery_broker::grant_for;
use orrery_policy::{ConsentMode, FLOOR_SOURCE, PendingCall, PolicyBuilder, PolicyEngine, Verdict};
use orrery_proto::{
    AgentScope, Aspect, BranchId, Capability, Consent, ExtId, Grant, Layer, Subject,
};

const FLOOR: &str =
    "[permissions]\nallow = [\"tool(*)\", \"read(./**)\", \"write(./**)\"]\nask = [\"spawn(*)\"]\n";

/// The floor once a layer names `spawn` in its `ask`: the floor's ask is gone.
const FLOOR_WITHOUT_SPAWN: &str =
    "[permissions]\nallow = [\"tool(*)\", \"read(./**)\", \"write(./**)\"]\n";

/// An engine over a person's `user` rules and `floor`, as `orrery run -p` builds it.
fn engine(user: &str, floor: &str) -> (tempfile::TempDir, PolicyEngine) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let mut builder = PolicyBuilder::new(dir.path());
    if !user.is_empty() {
        builder = builder
            .layer_toml(user, "config.toml", Layer::User, false)
            .expect("the user layer parses");
    }
    let rules = builder
        .layer_toml(floor, FLOOR_SOURCE, Layer::Project, true)
        .expect("the floor parses")
        .build()
        .expect("it compiles");
    (
        dir,
        PolicyEngine::new(rules).with_consent(ConsentMode::Never),
    )
}

fn scope() -> AgentScope {
    AgentScope {
        agent: "main".to_owned(),
        branch: BranchId::new(),
        tools: vec!["*".to_owned()],
        grant: Grant::nothing(),
    }
}

fn ext() -> ExtId {
    ExtId::new("claude-code").expect("a valid id")
}

fn declares_spawn() -> Vec<Capability> {
    vec![Capability::scoped(Aspect::Spawn, vec!["claude".to_owned()])]
}

/// Load `ext` with `wants`, then start `claude --version` for itself.
fn own_start(engine: &PolicyEngine, wants: &[Capability]) -> Verdict {
    let _ = grant_for(engine, &ext(), wants, Consent::Always, &scope());
    engine
        .check_own_spawn(
            &PendingCall::spawn("claude --version"),
            &ext(),
            &Subject::Agent,
            &scope(),
        )
        .verdict()
}

#[test]
fn a_declared_granted_spawn_starts_its_own_command_under_the_floor() {
    let (_dir, engine) = engine("", FLOOR);
    assert_eq!(own_start(&engine, &declares_spawn()), Verdict::Allow);
    let explained = engine.explain(
        &PendingCall::spawn("claude --version"),
        &Subject::Ext(ext()),
    );
    assert_eq!(explained.verdict, Verdict::Allow, "{}", explained.reason);
}

#[test]
fn a_person_s_spawn_ask_still_asks_and_refuses_unanswered() {
    let (_dir, engine) = engine("[permissions]\nask = [\"spawn(*)\"]\n", FLOOR_WITHOUT_SPAWN);
    assert_eq!(own_start(&engine, &declares_spawn()), Verdict::Deny);
}

#[test]
fn a_person_s_spawn_deny_refuses() {
    let (_dir, engine) = engine("[permissions]\ndeny = [\"spawn(*)\"]\n", FLOOR);
    assert_eq!(own_start(&engine, &declares_spawn()), Verdict::Deny);
}

#[test]
fn the_agent_s_command_is_still_asked_under_the_floor() {
    let (_dir, engine) = engine("", FLOOR);
    let _ = grant_for(
        &engine,
        &ext(),
        &declares_spawn(),
        Consent::Always,
        &scope(),
    );
    let bash = PendingCall::spawn("bash");
    let explained = engine.explain(&bash, &Subject::Agent);
    assert_eq!(explained.verdict, Verdict::Ask);
    assert!(
        explained
            .rule
            .is_some_and(|r| r.file.as_path() == std::path::Path::new(FLOOR_SOURCE)),
        "the ask names the built-in default"
    );
    // Unanswered under `run -p`.
    assert_eq!(
        engine.check(&bash, &Subject::Agent, &scope()).verdict(),
        Verdict::Deny
    );
}

#[test]
fn an_extension_that_did_not_declare_spawn_is_refused() {
    let (_dir, engine) = engine("", FLOOR);
    assert_eq!(own_start(&engine, &[]), Verdict::Deny);
}
