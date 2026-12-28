//! The permission floor asks before any process starts (audit 2026-11-12,
//! item 69): a rule decides whether it starts, not what it touches.

use orrery_config::{LayerFile, merge};
use orrery_policy::{PendingCall, PolicyEngine, Verdict};
use orrery_proto::{AgentScope, Aspect, BranchId, ExtId, Grant, Layer, Subject};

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
fn a_layer_naming_a_command_leaves_the_ask_for_the_others() {
    let e = engine("[permissions]\nallow = [\"spawn(*)\"]\n");
    assert_eq!(spawn(&e, "curl https://example.com"), Verdict::Allow);
    let e = engine("[permissions]\nallow = [\"spawn(git *)\"]\n");
    assert_eq!(spawn(&e, "git status"), Verdict::Allow);
    assert_eq!(spawn(&e, "curl https://example.com"), Verdict::Ask);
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

/// Decision 0202 §2 and §3: a managed list, and `shell = "listed"` in any
/// layer, stay closed.
#[test]
fn a_managed_list_and_a_listed_shell_refuse_the_others() {
    let git = "[permissions]\nallow = [\"spawn(git *)\"]\n";
    let layers = |all: &[(Layer, &str)]| {
        let files: Vec<_> = all
            .iter()
            .map(|(l, t)| LayerFile::new(*l, "config.toml", *t))
            .collect();
        PolicyEngine::new(merge::policy(std::env::temp_dir(), &files).expect("rules compile"))
    };
    let listed = "[permissions]\nshell = \"listed\"\n";
    for e in [
        layers(&[(Layer::Managed, git)]),
        layers(&[(Layer::Org, git)]),
        layers(&[(Layer::User, git), (Layer::Project, listed)]),
        layers(&[(Layer::User, listed), (Layer::Project, git)]),
    ] {
        assert_eq!(spawn(&e, "git status"), Verdict::Allow);
        assert_eq!(spawn(&e, "npm test"), Verdict::Deny);
        // It says nothing about the tool itself.
        let bash = PendingCall::tool("builtin.bash");
        assert_eq!(
            e.check(&bash, &Subject::Agent, &scope()).verdict(),
            Verdict::Allow
        );
    }
    // An extension's own program is held to a closed list too, until it is named.
    let ext = ExtId::new("tool").unwrap();
    let named = "[permissions]\nallow = [\"spawn(/bin/claude *)\"]\n";
    for (user, verdict) in [(git, Verdict::Deny), (named, Verdict::Allow)] {
        let e = layers(&[(Layer::User, user), (Layer::Project, listed)]);
        e.set_starts_own(&ext, true);
        let own = PendingCall::spawn("/bin/claude -p");
        let is = e.check_own_spawn(&own, &ext, &Subject::Agent, &scope());
        assert_eq!(is.verdict(), verdict);
    }
    // A managed rule about something else closes nothing.
    let e = layers(&[(Layer::Managed, "[permissions]\ndeny = [\"spawn(rm *)\"]\n")]);
    assert_eq!(spawn(&e, "npm test"), Verdict::Ask);
    // Only the shell has it, and a wrong word names all four.
    for (text, says) in [
        ("push = \"listed\"", "push"),
        ("shell = \"list\"", "listed"),
    ] {
        let files = [LayerFile::new(
            Layer::User,
            "config.toml",
            format!("[permissions]\n{text}\n"),
        )];
        let why = merge::policy(std::env::temp_dir(), &files)
            .unwrap_err()
            .to_string();
        assert!(why.contains(says), "{why}");
    }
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
