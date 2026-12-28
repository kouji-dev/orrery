//! Decision 0202: allowing one command leaves the others as they were. The
//! built-in ask is read last, "always" on a command is that command, and a
//! star at the end covers the command alone.

mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use common::Workspace;
use orrery_policy::engine::FLOOR_SOURCE;
use orrery_policy::{
    Asked, ConsentMode, Decision, PendingCall, PolicyBuilder, PolicyEngine, Prompter, Verdict,
};
use orrery_proto::{AgentScope, ConsentAnswerKind, ConsentPrompt, ExtId, Layer, Subject};

const FLOOR: &str = "[permissions]\nask = [\"spawn(*)\", \"tool(git.push)\"]\n";

/// `rules` in the person's file, over the built-in ask.
fn engine(ws: &Workspace, rules: &str, mode: ConsentMode) -> PolicyEngine {
    let own = format!("[permissions]\n{rules}\n");
    PolicyEngine::new(
        PolicyBuilder::new(ws.root())
            .layer_toml(&own, "config.toml", Layer::User, false)
            .unwrap()
            .layer_toml(FLOOR, FLOOR_SOURCE, Layer::Project, false)
            .unwrap()
            .build()
            .unwrap(),
    )
    .with_consent(mode)
}

fn check(e: &PolicyEngine, line: &str) -> Decision {
    e.check(
        &PendingCall::spawn(line),
        &Subject::Agent,
        &common::wide_scope(),
    )
}

fn why(d: &Decision) -> &str {
    match d {
        Decision::Deny { reason, .. } => reason,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn a_command_no_rule_names_is_asked_beside_one_that_is_allowed() {
    let ws = Workspace::new();
    let is = |rules: &str, line: &str| check(&engine(&ws, rules, ConsentMode::Ask), line).verdict();
    let git = "allow = [\"spawn(git *)\"]";
    assert_eq!(is(git, "git status"), Verdict::Allow);
    assert_eq!(is(git, "npm test"), Verdict::Ask);
    assert_eq!(is(git, "git add . && rm -rf x"), Verdict::Ask);
    assert_eq!(is("allow = [\"spawn(*)\"]", "npm test"), Verdict::Allow);
    // What a person wrote still wins over their own allow.
    let mix = "deny = [\"spawn(rm *)\"]\nask = [\"spawn(git push *)\"]\nallow = [\"spawn(git *)\"]";
    assert_eq!(is(mix, "rm -rf x"), Verdict::Deny);
    assert_eq!(is(mix, "git push origin"), Verdict::Ask);
    assert_eq!(is(mix, "git log"), Verdict::Allow);
}

/// Only the ask before commands moves: `tool(*)` must not allow a push.
#[test]
fn the_other_built_in_asks_stay_before_the_allows() {
    let ws = Workspace::new();
    let e = engine(&ws, "allow = [\"tool(*)\"]", ConsentMode::Ask);
    let push = e.check(
        &PendingCall::tool("git.push"),
        &Subject::Agent,
        &common::wide_scope(),
    );
    assert_eq!(push.verdict(), Verdict::Ask);
}

/// Nobody is there: refused as before, and the words do not send the person
/// to a flag that would not help.
#[test]
fn with_nobody_to_ask_a_list_stays_a_list() {
    let ws = Workspace::new();
    let git = "allow = [\"spawn(git *)\"]";
    for mode in [ConsentMode::Never, ConsentMode::Always] {
        let e = engine(&ws, git, mode);
        assert_eq!(
            check(&e, "git status").verdict(),
            Verdict::Allow,
            "{mode:?}"
        );
        let refused = check(&e, "npm test");
        let why = why(&refused);
        assert!(why.contains("allow = [\"spawn(npm *)\"]"), "{why}");
        assert!(!why.contains("--consent always`"), "{mode:?}: {why}");
    }
    // With no list, `always` allows every command, and `never` says so.
    let none = "allow = [\"read(./**)\"]";
    let e = engine(&ws, none, ConsentMode::Always);
    assert_eq!(check(&e, "npm test").verdict(), Verdict::Allow);
    let e = engine(&ws, none, ConsentMode::Never);
    assert!(why(&check(&e, "npm test")).contains("--consent always"));
}

/// A sub-agent's own ask, an extension's, or an ask about one part of a chained
/// line, does not carry a command past the list under `always`.
#[test]
fn an_ask_elsewhere_does_not_widen_the_list_under_always() {
    let ws = Workspace::new();
    let critic = Subject::SubAgent("critic".into());
    let ext = ExtId::new("tool").unwrap();
    let rules = "allow = [\"spawn(git *)\"]\n[permissions.\"agent:critic\"]\nask = [\"spawn(npm *)\"]\n\
                 [permissions.\"ext:tool\"]\nask = [\"spawn(npm *)\"]";
    let npm = PendingCall::spawn("npm test");
    let e = engine(&ws, rules, ConsentMode::Ask);
    assert_eq!(
        e.check(&npm, &critic, &common::wide_scope()).verdict(),
        Verdict::Ask
    );
    let e = engine(&ws, rules, ConsentMode::Always);
    e.set_starts_own(&ext, true);
    for refused in [
        e.check(&npm, &critic, &common::wide_scope()),
        e.check_own_spawn(&npm, &ext, &Subject::Agent, &common::wide_scope()),
    ] {
        assert!(why(&refused).contains("do not cover"), "{refused:?}");
    }

    let npm = "allow = [\"spawn(git *)\"]\nask = [\"spawn(npm *)\"]";
    let e = engine(&ws, npm, ConsentMode::Always);
    assert_eq!(check(&e, "npm test").verdict(), Verdict::Allow);
    assert_eq!(check(&e, "npm test && rm -rf x").verdict(), Verdict::Deny);
    // The person's own line, and a list that covers every line, are not held to it.
    let typed = PendingCall::spawn("npm test && make");
    assert_eq!(
        e.check_typed(&typed, &Subject::Agent).verdict(),
        Verdict::Allow
    );
    let all = "allow = [\"spawn(*)\"]\nask = [\"spawn(git push *)\"]";
    let e = engine(&ws, all, ConsentMode::Always);
    assert_eq!(check(&e, "npm test && git push").verdict(), Verdict::Allow);
    // An ask about every command is an ask about every line.
    let e = engine(&ws, "ask = [\"spawn(*)\"]", ConsentMode::Always);
    assert_eq!(check(&e, "npm test && make").verdict(), Verdict::Allow);
}

/// A written ask is read before any allow, so the refusal says to change it too.
#[test]
fn a_refusal_by_a_written_ask_says_to_change_that_ask() {
    let ws = Workspace::new();
    let says = |rules: &str| {
        let e = engine(&ws, rules, ConsentMode::Never);
        why(&check(&e, "npm test")).contains("read before it")
    };
    assert!(says("ask = [\"spawn(npm *)\"]"));
    assert!(!says("allow = [\"spawn(git *)\"]"));
}

/// The mode can change while a session runs, and the answer follows it.
#[test]
fn the_answer_follows_the_mode_of_the_moment() {
    let ws = Workspace::new();
    let e = engine(&ws, "allow = [\"spawn(git *)\"]", ConsentMode::Ask);
    assert_eq!(check(&e, "npm test").verdict(), Verdict::Ask);
    e.set_consent(ConsentMode::Always);
    assert_eq!(check(&e, "npm test").verdict(), Verdict::Deny);
    e.set_consent(ConsentMode::Ask);
    assert_eq!(check(&e, "npm test").verdict(), Verdict::Ask);
}

/// An extension's program is let past the built-in ask alone, not past it
/// beside a list: it is asked then, never started in silence.
#[test]
fn an_extension_s_own_start_beside_a_list_is_asked() {
    let ws = Workspace::new();
    let ext = ExtId::new("tool").unwrap();
    let own = |rules: &str| {
        let e = engine(&ws, rules, ConsentMode::Ask);
        e.set_starts_own(&ext, true);
        e.check_own_spawn(
            &PendingCall::spawn("curl https://x.test"),
            &ext,
            &Subject::Agent,
            &common::wide_scope(),
        )
        .verdict()
    };
    assert_eq!(own("allow = [\"read(./**)\"]"), Verdict::Allow);
    assert_eq!(own("allow = [\"spawn(git *)\"]"), Verdict::Ask);
}

/// `git *` is `git` and `git x`, never `gitk`, in every list.
#[test]
fn a_star_at_the_end_covers_the_command_alone() {
    let ws = Workspace::new();
    for (list, verdict) in [("allow", Verdict::Allow), ("deny", Verdict::Deny)] {
        let e = engine(
            &ws,
            &format!("{list} = [\"spawn(cargo test *)\"]"),
            ConsentMode::Ask,
        );
        for line in ["cargo test", "cargo test -p x"] {
            assert_eq!(check(&e, line).verdict(), verdict, "{list}: {line}");
        }
        for line in ["cargo tester", "cargo", "cargo testx y"] {
            assert_eq!(check(&e, line).verdict(), Verdict::Ask, "{list}: {line}");
        }
    }
}

/// Answers from a script, and keeps what it was asked.
#[derive(Debug, Default)]
struct Script {
    answers: Mutex<Vec<ConsentAnswerKind>>,
    asked: Mutex<Vec<String>>,
}

#[async_trait]
impl Prompter for Script {
    async fn ask(&self, prompt: &ConsentPrompt, _: u64) -> Asked {
        self.asked.lock().unwrap().push(prompt.reason.clone());
        Asked::Answered(self.answers.lock().unwrap().remove(0))
    }
}

/// Runs `lines` (a command and its folder) and says which were asked.
async fn asked(
    ws: &Workspace,
    rules: &str,
    answers: &[ConsentAnswerKind],
    lines: &[(&str, &Path)],
) -> (Vec<Verdict>, Vec<String>) {
    let e = engine(ws, rules, ConsentMode::Ask);
    let script = Arc::new(Script {
        answers: Mutex::new(answers.to_vec()),
        ..Script::default()
    });
    e.set_prompter(Some(script.clone()));
    let scope: AgentScope = common::wide_scope();
    let mut verdicts = Vec::new();
    for (line, folder) in lines {
        let call = PendingCall::spawn(*line).in_folder(folder, &[ws.root()]);
        verdicts.push(
            e.check_settled(&call, &Subject::Agent, &scope)
                .await
                .verdict(),
        );
    }
    let asked = script.asked.lock().unwrap().clone();
    (verdicts, asked)
}

#[tokio::test]
async fn allow_always_on_a_command_is_that_command_in_that_folder() {
    use ConsentAnswerKind::{AllowAlways, Deny};
    let ws = Workspace::new();
    let root = orrery_policy::r#match::real_path(".", ws.root());
    std::fs::create_dir_all(root.join("vendor")).unwrap();
    let vendor = root.join("vendor");
    for rules in ["allow = [\"spawn(git *)\"]", "ask = [\"spawn(*)\"]"] {
        let (verdicts, asked) = asked(
            &ws,
            rules,
            &[AllowAlways, Deny, Deny],
            &[
                ("npm test", &root),
                ("npm test", &root),
                ("npm test -- --all", &root),
                ("npm test", &vendor),
            ],
        )
        .await;
        let (yes, no) = (Verdict::Allow, Verdict::Deny);
        assert_eq!(verdicts, [yes, yes, no, no], "{rules}");
        assert_eq!(asked.len(), 3, "the same line is not asked twice");
        assert!(!asked[0].contains("in `"), "{}", asked[0]);
        assert!(asked[2].starts_with("in `vendor`"), "{}", asked[2]);
    }
}

/// On the built-in ask it is that line in every folder; on a rule somebody
/// wrote, what the rule names.
#[tokio::test]
async fn deny_always_is_the_command_or_the_rule_somebody_wrote() {
    use ConsentAnswerKind::{AllowOnce, DenyAlways};
    let ws = Workspace::new();
    let root = orrery_policy::r#match::real_path(".", ws.root());
    std::fs::create_dir_all(root.join("vendor")).unwrap();
    let vendor = root.join("vendor");
    let lines = [
        ("git push origin", root.as_path()),
        ("git push origin", &vendor),
        ("git push fork", &root),
    ];
    let (verdicts, asked_) = asked(&ws, "", &[DenyAlways, AllowOnce], &lines).await;
    assert_eq!(verdicts, [Verdict::Deny, Verdict::Deny, Verdict::Allow]);
    assert_eq!(asked_.len(), 2);
    let own = "ask = [\"spawn(git push *)\"]";
    let (verdicts, asked_) = asked(&ws, own, &[DenyAlways], &lines).await;
    assert_eq!(verdicts, [Verdict::Deny; 3]);
    assert_eq!(asked_.len(), 1);
}
