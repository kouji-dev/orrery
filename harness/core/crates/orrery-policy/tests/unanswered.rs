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

/// The suggested rule, pasted as it is, allows the refused command: a `\` in it, or no argument, included.
#[test]
fn the_suggested_rule_pasted_allows_the_command() {
    for line in [
        r".\build x",
        r".\build",
        "make",
        r#""C:\tools\b.exe" x"#,
        r"C:\tools\b.exe x",
        r"C:\tools\b.exe",
    ] {
        let why = refusal(&PendingCall::spawn(line));
        let rule = why.split('`').nth(1).expect("a rule");
        let toml = rule.replace("[permissions] ", "[permissions]\n");
        let ws = Workspace::new();
        let engine = PolicyEngine::new(
            PolicyBuilder::new(ws.root())
                .layer_toml(&toml, "config.toml", Layer::Project, false)
                .unwrap()
                .build()
                .unwrap(),
        );
        assert!(
            matches!(
                engine.check(&PendingCall::spawn(line), &Subject::Agent, &wide_scope()),
                Decision::Allow { .. }
            ),
            "`{line}`: {why}"
        );
    }
}

/// The suggested rule names the whole program, so it never allows another one.
#[test]
fn the_suggested_rule_covers_only_the_program() {
    for (line, rule) in [
        (
            r#""C:\Program Files\Git\git.exe" status"#,
            r#""spawn(cmd: \"C:\\Program Files\\Git\\git.exe\" *)""#,
        ),
        ("'/opt/my tool/x' a", r#""spawn('/opt/my tool/x' *)""#),
        ("make", r#""spawn(make)""#),
    ] {
        let why = refusal(&PendingCall::spawn(line));
        assert!(why.contains(rule), "`{line}`: {why}");
    }
}

/// The value of a variable set in the line may be a secret: it is in no suggested rule.
#[test]
fn a_line_that_sets_a_variable_says_so_without_its_value() {
    let why = refusal(&PendingCall::spawn("TOKEN=sk-1 curl x"));
    let hint = why.split("refuses: ").nth(1).expect("a hint");
    assert!(
        hint.contains("without setting a variable") && !hint.contains("sk-1"),
        "{why}"
    );
    assert!(!refusal(&PendingCall::spawn(" ")).contains("spawn()"));
    for line in ["TOKEN+=sk-1 curl x", "it's --token sk-1", "./b* x sk-1"] {
        let why = refusal(&PendingCall::spawn(line));
        let hint = why.split("refuses: ").nth(1).expect("a hint");
        assert!(
            !hint.contains("spawn(") && !hint.contains("sk-1"),
            "`{line}`: {why}"
        );
    }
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
