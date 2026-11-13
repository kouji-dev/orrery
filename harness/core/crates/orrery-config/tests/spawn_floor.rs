//! The permission floor asks before any process starts (audit 2026-11-12,
//! item 69): a rule decides whether it starts, not what it touches.

use orrery_config::{LayerFile, merge};
use orrery_policy::{PendingCall, PolicyEngine, Verdict};
use orrery_proto::{AgentScope, Aspect, BranchId, Grant, Layer, Subject};

fn scope() -> AgentScope {
    AgentScope {
        agent: "test".to_owned(),
        branch: BranchId::new(),
        tools: vec!["*".to_owned()],
        grant: Grant::nothing(),
    }
}

fn engine(config: &str) -> PolicyEngine {
    let files = [LayerFile::new(Layer::User, "config.toml", config)];
    PolicyEngine::new(merge::policy(std::env::temp_dir(), &files).expect("rules compile"))
}

fn spawn(e: &PolicyEngine, line: &str) -> Verdict {
    e.check(&PendingCall::spawn(line), &Subject::Agent, &scope())
        .verdict()
}

#[test]
fn no_layers_asks_before_a_process_starts() {
    let e = PolicyEngine::new(merge::policy(std::env::temp_dir(), &[]).expect("rules"));
    assert_eq!(spawn(&e, "curl https://example.com"), Verdict::Ask);
    assert_eq!(spawn(&e, "echo x > /tmp/out"), Verdict::Ask);
    let ex = e.explain(&PendingCall::spawn("bash"), &Subject::Agent);
    assert_eq!(ex.verdict, Verdict::Ask);
    let shown = format!("{ex:?}");
    assert!(shown.contains("<built-in default>"), "{shown}");
}

#[test]
fn the_rest_of_the_floor_still_allows() {
    let e = PolicyEngine::new(merge::policy(std::env::temp_dir(), &[]).expect("rules"));
    let check = |c: PendingCall| e.check(&c, &Subject::Agent, &scope()).verdict();
    assert_eq!(check(PendingCall::tool("builtin.bash")), Verdict::Allow);
    assert_eq!(check(PendingCall::read("./src/main.rs")), Verdict::Allow);
    assert_eq!(check(PendingCall::write("./src/main.rs")), Verdict::Allow);
}

#[test]
fn a_layer_naming_spawn_replaces_the_ask() {
    let e = engine("[permissions]\nallow = [\"spawn(*)\"]\n");
    assert_eq!(spawn(&e, "curl https://example.com"), Verdict::Allow);
    let e = engine("[permissions]\nallow = [\"spawn(git *)\"]\n");
    assert_eq!(spawn(&e, "git status"), Verdict::Allow);
    assert_eq!(spawn(&e, "curl https://example.com"), Verdict::Deny);
    // Naming another aspect leaves the spawn ask standing.
    let e = engine("[permissions]\nallow = [\"read(./**)\"]\n");
    assert_eq!(spawn(&e, "git status"), Verdict::Ask);
    // A deny narrows: the rest is still asked.
    let e = engine("[permissions]\ndeny = [\"spawn(rm *)\"]\n");
    assert_eq!(spawn(&e, "rm -rf x"), Verdict::Deny);
    assert_eq!(spawn(&e, "git status"), Verdict::Ask);
}

#[test]
fn shell_allow_allows_the_commands_and_shell_ask_leaves_the_floor() {
    let e = engine("[permissions]\nshell = \"allow\"\n");
    assert_eq!(spawn(&e, "curl https://example.com"), Verdict::Allow);
    let e = engine("[permissions]\nshell = \"ask\"\n");
    assert_eq!(spawn(&e, "git status"), Verdict::Ask);
}

#[test]
fn a_profile_allow_replaces_the_ask() {
    let rules = merge::builder_permitting(std::env::temp_dir(), &[], &[Aspect::Spawn])
        .expect("layers")
        .build()
        .expect("rules");
    let e = PolicyEngine::new(rules);
    // Nothing allows spawn now but the profile's own rule, which this test does not add.
    assert_eq!(spawn(&e, "git status"), Verdict::Deny);
}
