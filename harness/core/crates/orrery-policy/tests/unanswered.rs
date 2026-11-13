//! An ask nobody can answer is refused with the fix: the rule to add, or
//! `--consent always` (audit 2026-11-12, item 69).

mod common;

use common::{Workspace, wide_scope};
use orrery_policy::{ConsentMode, Decision, PendingCall, PolicyBuilder, PolicyEngine};
use orrery_proto::{Layer, Subject};

fn refusal(call: &PendingCall) -> String {
    let ws = Workspace::new();
    let engine = PolicyEngine::new(
        PolicyBuilder::new(ws.root())
            .layer_toml(
                "[permissions]\nask = [\"spawn(*)\", \"write(./**)\"]\n",
                "project.toml",
                Layer::Project,
                false,
            )
            .unwrap()
            .build()
            .unwrap(),
    )
    .with_consent(ConsentMode::Never);
    match engine.check(call, &Subject::Agent, &wide_scope()) {
        Decision::Deny { reason, .. } => reason,
        other => panic!("refused, got {other:?}"),
    }
}

#[test]
fn a_refused_command_names_the_rule_and_the_flag() {
    let why = refusal(&PendingCall::spawn("git status --short"));
    assert!(
        why.contains("allow = [\"spawn(git *)\"]"),
        "the rule, program only: {why}"
    );
    assert!(why.contains("--consent always"), "{why}");
    assert!(!why.contains("--short"), "never the whole line: {why}");
}

#[test]
fn a_refused_chained_line_names_spawn_star() {
    let why = refusal(&PendingCall::spawn("cd x && make"));
    assert!(why.contains("allow = [\"spawn(*)\"]"), "{why}");
}

/// `builtin.bash` hands the engine the line itself, never `cmd /C` or `sh -c`.
#[test]
fn a_single_command_with_flags_names_its_program() {
    let why = refusal(&PendingCall::spawn("curl -s -o NUL https://example.com"));
    assert!(why.contains("allow = [\"spawn(curl *)\"]"), "{why}");
}

/// `{` and `}` are read as a group, so only `spawn(*)` would allow this line;
/// the sentence says so rather than suggest a rule that would not work.
#[test]
fn a_line_read_as_parts_says_why_it_needs_spawn_star() {
    for line in [
        "curl -w %{http_code} https://example.com",
        "ls | wc -l",
        "echo x > out.txt",
    ] {
        let why = refusal(&PendingCall::spawn(line));
        assert!(why.contains("allow = [\"spawn(*)\"]"), "{why}");
        assert!(why.contains("chains, groups or redirects"), "{why}");
    }
}

/// A command no rule allows is refused with the rule that would.
#[test]
fn a_command_no_rule_allows_names_the_rule() {
    let ws = Workspace::new();
    let engine = PolicyEngine::new(
        PolicyBuilder::new(ws.root())
            .layer_toml(
                "[permissions]\nallow = [\"spawn(curl *)\"]\n",
                "project.toml",
                Layer::Project,
                false,
            )
            .unwrap()
            .build()
            .unwrap(),
    );
    match engine.check(
        &PendingCall::spawn("rm -rf x"),
        &Subject::Agent,
        &wide_scope(),
    ) {
        Decision::Deny { reason, .. } => {
            assert!(
                reason.contains("no rule allows `spawn(rm -rf x)`"),
                "{reason}"
            );
            assert!(reason.contains("allow = [\"spawn(rm *)\"]"), "{reason}");
        }
        other => panic!("refused, got {other:?}"),
    }
}

#[test]
fn a_refused_write_names_its_own_rule() {
    let why = refusal(&PendingCall::write("./notes.md"));
    assert!(why.contains("allow = [\"write(./notes.md)\"]"), "{why}");
}
