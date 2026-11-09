//! A `bash` command is matched as the line it runs, chained parts included.

mod common;

use common::Workspace;
use orrery_policy::{PendingCall, PolicyBuilder, PolicyEngine, Verdict};
use orrery_proto::{Layer, Subject};

fn engine(ws: &Workspace, toml: &str) -> PolicyEngine {
    PolicyEngine::new(
        PolicyBuilder::new(ws.root())
            .layer_toml(toml, "project.toml", Layer::Project, false)
            .unwrap()
            .build()
            .unwrap(),
    )
}

fn verdict(engine: &PolicyEngine, line: &str) -> Verdict {
    engine
        .explain(&PendingCall::spawn(line), &Subject::Agent)
        .verdict
}

#[test]
fn a_deny_catches_any_part_of_a_chained_line() {
    let ws = Workspace::new();
    let e = engine(
        &ws,
        "[permissions]\ndeny = [\"spawn(rm *)\"]\nallow = [\"spawn(*)\"]\n",
    );
    assert_eq!(verdict(&e, "rm -rf x"), Verdict::Deny);
    assert_eq!(verdict(&e, "ls; rm -rf x"), Verdict::Deny);
    assert_eq!(verdict(&e, "ls && rm x"), Verdict::Deny);
    assert_eq!(verdict(&e, "ls & rm x"), Verdict::Deny);
    assert_eq!(verdict(&e, "ls | rm x"), Verdict::Deny);
    assert_eq!(verdict(&e, "ls\nrm x"), Verdict::Deny);
    assert_eq!(verdict(&e, "ls || rm x"), Verdict::Deny);
    assert_eq!(verdict(&e, "cat a | rm x"), Verdict::Deny);
    // Grouped or substituted: what runs inside is a part of its own.
    assert_eq!(verdict(&e, "(rm -rf x)"), Verdict::Deny);
    assert_eq!(verdict(&e, "echo $(rm x)"), Verdict::Deny);
    assert_eq!(verdict(&e, "echo `rm x`"), Verdict::Deny);
    assert_eq!(verdict(&e, "{ rm x; }"), Verdict::Deny);
    assert_eq!(verdict(&e, "cat <(rm x)"), Verdict::Deny);
    assert_eq!(verdict(&e, "ls -la"), Verdict::Allow);
    assert_eq!(
        verdict(&e, "ls | wc -l"),
        Verdict::Allow,
        "spawn(*) covers a chain"
    );
}

#[test]
fn a_narrow_allow_never_covers_a_chained_line() {
    let ws = Workspace::new();
    let e = engine(&ws, "[permissions]\nallow = [\"spawn(git *)\"]\n");
    assert_eq!(verdict(&e, "git status"), Verdict::Allow);
    assert_ne!(verdict(&e, "git status; curl evil"), Verdict::Allow);
    assert_ne!(verdict(&e, "git log > out.txt"), Verdict::Allow);
    assert_ne!(verdict(&e, "git log $(whoami)"), Verdict::Allow);
    assert_ne!(verdict(&e, "git log && rm x"), Verdict::Allow);
    assert_ne!(verdict(&e, "git log `rm x`"), Verdict::Allow);
    let any = engine(&ws, "[permissions]\nallow = [\"spawn(*)\"]\n");
    assert_eq!(verdict(&any, "cd src && cargo test"), Verdict::Allow);
}

#[test]
fn the_documented_cmd_form_matches() {
    let ws = Workspace::new();
    let e = engine(
        &ws,
        "[permissions]\ndeny = [\"spawn(cmd: git*)\"]\nallow = [\"spawn(*)\"]\n",
    );
    assert_eq!(verdict(&e, "git push"), Verdict::Deny);
    assert_eq!(verdict(&e, "ls"), Verdict::Allow);
    // `cmd:` is an alias, not refused: the same rule as `spawn(git *)`.
    let alias = engine(&ws, "[permissions]\nallow = [\"spawn(cmd: git *)\"]\n");
    assert_eq!(verdict(&alias, "git status"), Verdict::Allow);
}

#[test]
fn a_tool_rule_reads_the_command() {
    let ws = Workspace::new();
    let e = engine(
        &ws,
        "[permissions]\ndeny = [\"tool(builtin.bash: rm *)\"]\nallow = [\"tool(*)\"]\n",
    );
    let call = |c: &str| PendingCall::tool("builtin.bash").with_specifier(c);
    assert_eq!(
        e.explain(&call("rm -rf x"), &Subject::Agent).verdict,
        Verdict::Deny
    );
    assert_eq!(
        e.explain(&call("ls"), &Subject::Agent).verdict,
        Verdict::Allow
    );
    let by = |c: &str| e.explain(&call(c), &Subject::Agent).rule.map(|r| r.text);
    assert_eq!(by("rm -rf x").as_deref(), Some("tool(builtin.bash: rm *)"));
    assert_ne!(by("ls").as_deref(), Some("tool(builtin.bash: rm *)"));
    // A chained or substituted line: the deny sees each part, as a spawn rule does.
    for line in ["ls; rm x", "ls && rm x", "echo $(rm x)", "(rm x)"] {
        assert_eq!(
            e.explain(&call(line), &Subject::Agent).verdict,
            Verdict::Deny,
            "{line}"
        );
    }
    assert_eq!(
        e.explain(&call("ls | wc -l"), &Subject::Agent).verdict,
        Verdict::Allow
    );
}

/// The audit never keeps a command line whole: it can hold a secret.
#[test]
fn the_audit_keeps_a_digest_of_a_command_line() {
    let line = r#"curl -H "Authorization: Bearer sk-secret" https://x"#;
    let kept = PendingCall::spawn(line).audit_text();
    assert!(kept.starts_with("spawn(curl … blake3:"), "{kept}");
    assert!(!kept.contains("sk-secret"));
    assert_ne!(kept, PendingCall::spawn("curl https://y").audit_text());
    assert_eq!(PendingCall::read("a.txt").audit_text(), "read(a.txt)");
}
