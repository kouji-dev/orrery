//! The permission floor never allows a git write on its own (platform
//! decision 0008 §4): `tool(*)` alone asks; a rule naming the tool decides.

use orrery_config::{LayerFile, merge};
use orrery_policy::{PendingCall, PolicyEngine, Verdict};
use orrery_proto::{AgentScope, BranchId, Grant, Layer, Subject};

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
    let rules = merge::policy(std::env::temp_dir(), &files).expect("rules compile");
    PolicyEngine::new(rules)
}

fn verdict(e: &PolicyEngine, tool: &str) -> Verdict {
    e.check(&PendingCall::tool(tool), &Subject::Agent, &scope())
        .verdict()
}

#[test]
fn tool_star_alone_asks_for_each_git_write() {
    let e = engine("[permissions]\nallow = [\"tool(*)\"]\n");
    for t in ["git.commit", "git.push", "git.pr"] {
        assert_eq!(verdict(&e, t), Verdict::Ask, "{t}");
    }
    assert_eq!(verdict(&e, "git.status"), Verdict::Allow);
    assert_eq!(verdict(&e, "builtin.read"), Verdict::Allow);
}

#[test]
fn no_layers_at_all_still_asks() {
    let rules = merge::policy(std::env::temp_dir(), &[]).expect("rules");
    let e = PolicyEngine::new(rules);
    assert_eq!(verdict(&e, "git.push"), Verdict::Ask);
}

#[test]
fn naming_the_tool_decides() {
    let e = engine(
        "[permissions]\nallow = [\"tool(*)\", \"tool(git.commit)\"]\ndeny = [\"tool(git.push)\"]\n",
    );
    assert_eq!(verdict(&e, "git.commit"), Verdict::Allow);
    assert_eq!(verdict(&e, "git.push"), Verdict::Deny);
    assert_eq!(verdict(&e, "git.pr"), Verdict::Ask);
    let e = engine("[permissions]\nallow = [\"tool(git.*)\"]\n");
    assert_eq!(verdict(&e, "git.pr"), Verdict::Allow);
}

#[test]
fn explain_attributes_the_ask_to_the_built_in_floor() {
    let e = engine("[permissions]\nallow = [\"tool(*)\"]\n");
    let ex = e.explain(&PendingCall::tool("git.push"), &Subject::Agent);
    assert_eq!(ex.verdict, Verdict::Ask);
    let shown = format!("{ex:?}");
    assert!(shown.contains("<built-in default>"), "{shown}");
}
