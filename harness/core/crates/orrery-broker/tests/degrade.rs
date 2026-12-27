//! Task 11 · the load-time gate. **This is the phase-3 criterion's first
//! half.**
//!
//! The second half — the tool actually disappearing from what a turn offers,
//! with the session still alive — is `orrery-cli/tests/degrade.rs`, driven
//! through the binary. That split is deliberate and was learned the hard way:
//! this file used to test an `install` function whose only caller was this
//! file, while the run path handed every extension `Capability::all` and could
//! never be missing anything. A green test here proves nothing about the
//! product, so the criterion is claimed from the binary and only the *rule* is
//! claimed here.

mod common;

use common::Fixture;
use orrery_broker::grant_for;
use orrery_proto::{Aspect, Capability, Consent, ExtId};

/// `buildgraph` wants `spawn` for one tool and `read` for the others. The
/// operator denies `spawn` to that extension and to nobody else.
const RULES: &str = r#"
[permissions]
allow = ["tool(*)", "read(./**)", "write(./**)", "spawn(*)"]

[permissions."ext:buildgraph"]
allow = ["tool(*)", "read(./**)", "write(./**)"]
deny  = ["spawn(*)"]
"#;

fn wants() -> Vec<Capability> {
    vec![
        Capability::scoped(Aspect::Spawn, vec!["*".to_owned()]),
        Capability::scoped(Aspect::Read, vec!["./**".to_owned()]),
    ]
}

fn ext() -> ExtId {
    ExtId::new("buildgraph").expect("a valid id")
}

fn carries(grant: &orrery_proto::Grant, aspect: Aspect) -> bool {
    grant.capabilities.iter().any(|c| c.aspect == aspect)
}

/// The refused aspect is the one that goes, and only it.
#[test]
fn a_denied_aspect_is_absent_from_the_grant() {
    let fx = Fixture::with_rules(RULES);
    let grant = grant_for(
        &fx.engine,
        &ext(),
        &wants(),
        Consent::Always,
        &Fixture::scope(),
    );

    assert!(
        !carries(&grant, Aspect::Spawn),
        "a refused capability must not be granted: {:?}",
        grant.capabilities
    );
    for kept in [Aspect::Tool, Aspect::Read, Aspect::Write] {
        assert!(
            carries(&grant, kept),
            "`{kept:?}` was not refused, so it stays: {:?}",
            grant.capabilities
        );
    }
}

/// Nothing denied: the same manifest gets everything it asked for.
#[test]
fn an_extension_nobody_refused_keeps_its_capabilities() {
    let fx = Fixture::new();
    let grant = grant_for(
        &fx.engine,
        &ext(),
        &wants(),
        Consent::Always,
        &Fixture::scope(),
    );
    for aspect in [Aspect::Tool, Aspect::Read, Aspect::Write, Aspect::Spawn] {
        assert!(
            carries(&grant, aspect),
            "`{aspect:?}` should be granted: {:?}",
            grant.capabilities
        );
    }
}

/// The rule is read for **this** extension, not for the agent: a deny written
/// under one `ext:` heading does not cut another one down.
#[test]
fn the_refusal_is_read_for_the_named_extension() {
    let fx = Fixture::with_rules(RULES);
    let other = ExtId::new("cartographer").expect("a valid id");
    let grant = grant_for(
        &fx.engine,
        &other,
        &wants(),
        Consent::Always,
        &Fixture::scope(),
    );
    assert!(
        carries(&grant, Aspect::Spawn),
        "the deny named `buildgraph`: {:?}",
        grant.capabilities
    );
}

/// An aspect the manifest never mentioned is still asked about, because the
/// baseline is what a tool's `requires` may name whatever the manifest said.
#[test]
fn an_undeclared_aspect_is_still_refusable() {
    let fx = Fixture::with_rules(RULES);
    let grant = grant_for(
        &fx.engine,
        &ext(),
        // Declares nothing at all.
        &[],
        Consent::Always,
        &Fixture::scope(),
    );
    assert!(
        !carries(&grant, Aspect::Spawn),
        "the deny applies whether or not the manifest asked: {:?}",
        grant.capabilities
    );
}

/// The built-in floor asks before a process starts (audit 2026-11-12, item
/// 69). That ask must not take `spawn` away at load: `builtin.bash` stays
/// offered, and the call itself is what asks.
#[test]
fn an_asked_spawn_is_granted_at_load_and_asked_per_call() {
    const FLOOR: &str = "[permissions]\nallow = [\"tool(*)\", \"read(./**)\", \"write(./**)\"]\nask = [\"spawn(*)\"]\n";
    let fx = Fixture::with_rules(FLOOR);
    let builtin = ExtId::new("builtin").expect("a valid id");
    let grant = grant_for(
        &fx.engine,
        &builtin,
        &[Capability::scoped(Aspect::Spawn, vec!["*".to_owned()])],
        Consent::Always,
        &Fixture::scope(),
    );
    assert!(carries(&grant, Aspect::Spawn), "{:?}", grant.capabilities);
    let agent = orrery_proto::Subject::Agent;
    let offered = fx.engine.check(
        &orrery_policy::PendingCall::tool("builtin.bash"),
        &agent,
        &Fixture::scope(),
    );
    assert_eq!(offered.verdict(), orrery_policy::Verdict::Allow);
    let call = fx.engine.check(
        &orrery_policy::PendingCall::spawn("curl https://example.com"),
        &agent,
        &Fixture::scope(),
    );
    assert_eq!(call.verdict(), orrery_policy::Verdict::Ask);
}

/// The grant for `builtin`, and one spawn's verdict for the agent.
fn shell_under(rules: &str) -> (bool, impl Fn(&str) -> orrery_policy::Verdict) {
    let fx = Fixture::with_rules(rules);
    let builtin = ExtId::new("builtin").expect("a valid id");
    let grant = grant_for(
        &fx.engine,
        &builtin,
        &[Capability::scoped(Aspect::Spawn, vec!["*".to_owned()])],
        Consent::Always,
        &Fixture::scope(),
    );
    let offered = carries(&grant, Aspect::Spawn);
    let verdict = move |line: &str| {
        fx.engine
            .check(
                &orrery_policy::PendingCall::spawn(line),
                &orrery_proto::Subject::Agent,
                &Fixture::scope(),
            )
            .verdict()
    };
    (offered, verdict)
}

/// Following the denial's own advice must not remove the shell.
#[test]
fn a_narrowed_spawn_allow_keeps_the_shell_and_checks_each_call() {
    use orrery_policy::Verdict;
    let (offered, verdict) =
        shell_under("[permissions]\nallow = [\"tool(*)\", \"spawn(curl *)\"]\n");
    assert!(offered, "bash stays offered");
    assert_eq!(verdict("curl x"), Verdict::Allow);
    assert_eq!(verdict("rm x"), Verdict::Deny);
}

#[test]
fn a_whole_spawn_deny_still_removes_the_shell() {
    let (offered, _) = shell_under("[permissions]\nallow = [\"tool(*)\"]\ndeny = [\"spawn(*)\"]\n");
    assert!(!offered);
}

#[test]
fn a_narrowed_spawn_ask_keeps_the_shell_and_asks_per_call() {
    use orrery_policy::Verdict;
    let (offered, verdict) =
        shell_under("[permissions]\nallow = [\"tool(*)\"]\nask = [\"spawn(git *)\"]\n");
    assert!(offered, "bash stays offered");
    assert_eq!(verdict("git status"), Verdict::Ask);
    assert_eq!(verdict("ls"), Verdict::Deny);
}

#[test]
fn no_spawn_rule_at_all_removes_the_shell() {
    let (offered, _) = shell_under("[permissions]\nallow = [\"tool(*)\"]\n");
    assert!(!offered, "nothing could ever start");
}

/// A deny on `spawn` still refuses it at load, under an ask.
#[test]
fn a_denied_spawn_is_refused_at_load_under_an_ask() {
    let fx = Fixture::with_rules(
        "[permissions]\nallow = [\"tool(*)\"]\nask = [\"spawn(*)\"]\n\n[permissions.\"ext:buildgraph\"]\nallow = [\"tool(*)\"]\ndeny = [\"spawn(*)\"]\n",
    );
    let grant = grant_for(
        &fx.engine,
        &ext(),
        &wants(),
        Consent::Always,
        &Fixture::scope(),
    );
    assert!(!carries(&grant, Aspect::Spawn), "{:?}", grant.capabilities);
}

/// Whether an extension declaring `net = ["https://**"]` is granted `net`.
fn net_granted_under(rules: &str) -> bool {
    let fx = Fixture::with_rules(rules);
    let grant = grant_for(
        &fx.engine,
        &ext(),
        &[Capability::scoped(
            Aspect::Net,
            vec!["https://**".to_owned()],
        )],
        Consent::Always,
        &Fixture::scope(),
    );
    carries(&grant, Aspect::Net)
}

/// Audit item 81: a tool that requires `net` is offered unless a deny covers
/// `net` whole; each request is still checked per host when made.
#[test]
fn net_is_granted_at_load_unless_denied_whole() {
    assert!(
        net_granted_under("[permissions]\nallow = [\"tool(*)\"]\n"),
        "no net rule"
    );
    assert!(
        net_granted_under("[permissions]\nallow = [\"tool(*)\", \"net(domain: example.com)\"]\n"),
        "a narrowed allow"
    );
    assert!(
        net_granted_under("[permissions]\nallow = [\"tool(*)\"]\nask = [\"net(domain: *)\"]\n"),
        "an ask"
    );
    assert!(
        !net_granted_under("[permissions]\nallow = [\"tool(*)\"]\ndeny = [\"net(domain: *)\"]\n"),
        "a whole deny"
    );
}

/// The decision is in the audit, with the rule that produced it.
#[test]
fn the_decision_is_evidence() {
    let fx = Fixture::with_rules(RULES);
    let _ = grant_for(
        &fx.engine,
        &ext(),
        &wants(),
        Consent::Always,
        &Fixture::scope(),
    );
    let records = fx.audit.records();
    let decision = records
        .iter()
        .find_map(|r| match &r.event {
            orrery_audit::AuditEvent::CapabilityDecision {
                subject,
                request,
                verdict,
                rule_text,
                ..
            } if request.starts_with("spawn(") => {
                Some((subject.clone(), *verdict, rule_text.clone()))
            }
            _ => None,
        })
        .expect("the spawn decision is in the audit");
    assert_eq!(decision.0, orrery_proto::Subject::Ext(ext()));
    assert_eq!(decision.1, orrery_audit::Verdict::Deny);
    assert_eq!(
        decision.2.as_deref(),
        Some("spawn(*)"),
        "the audit must name the rule that produced the decision"
    );
}

/// A session started in Orrery's own folder, as the desktop app's node is: no rule opens its files,
/// but the tools stay, so each call says why it is refused.
#[test]
fn orrerys_own_folder_takes_no_tool_away() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let rules = orrery_policy::PolicyBuilder::new(dir.path())
        .homes([dir.path().to_path_buf()])
        .layer_toml(RULES, "config.toml", orrery_proto::Layer::User, false)
        .expect("the rules parse")
        .build()
        .expect("the rules compile");
    let engine = orrery_policy::PolicyEngine::new(rules);
    let scope = Fixture::scope();
    let grant = grant_for(&engine, &ext(), &wants(), Consent::Always, &scope);
    assert!(carries(&grant, Aspect::Read) && carries(&grant, Aspect::Write));
    let refused = engine.check(
        &orrery_policy::PendingCall::read("credentials"),
        &orrery_proto::Subject::Agent,
        &scope,
    );
    assert_eq!(refused.verdict(), orrery_policy::Verdict::Deny);
}

/// A deny takes the tools away there too, as anywhere.
#[test]
fn a_deny_still_wins_in_orrerys_own_folder() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let toml = "[permissions]\nallow = [\"read(*)\"]\n[permissions.\"ext:buildgraph\"]\ndeny = [\"read(*)\"]\n";
    let rules = orrery_policy::PolicyBuilder::new(dir.path())
        .homes([dir.path().to_path_buf()])
        .layer_toml(toml, "config.toml", orrery_proto::Layer::User, false)
        .expect("the rules parse")
        .build()
        .expect("the rules compile");
    let engine = orrery_policy::PolicyEngine::new(rules);
    let grant = grant_for(
        &engine,
        &ext(),
        &wants(),
        Consent::Always,
        &Fixture::scope(),
    );
    assert!(!carries(&grant, Aspect::Read));
}
