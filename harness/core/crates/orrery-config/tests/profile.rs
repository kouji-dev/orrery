//! Task 6 · profiles. The phase-5 criterion: two profiles produce measurably
//! different agents from one binary.

mod common;

use common::Fixture;
use orrery_config::{StartupCtx, resolve};
use orrery_policy::{ConsentMode, PendingCall, Verdict};
use orrery_proto::{AgentScope, BranchId, Grant, Subject};

const CONFIG: &str = r#"
[permissions]
allow = ["tool(*)", "read(./**)", "write(./**)"]
ask = ["spawn(*)"]

[profile.review]
model = "claude-sonnet-5"
extensions = ["git", "lsp", "buildgraph"]
interceptors = ["no-write-outside-diff"]
subagents = ["critic"]
skills = ["review-checklist"]
permissions = { write = false }

[profile.ci]
model = "local/qwen-coder"
extensions = ["git", "test-runner"]
consent = "never"
audit = { sink = "otlp://collector.internal" }

[agents.reviewer]
prompt = "Review the diff for correctness and test coverage. Do not edit."
model = "local/qwen-coder"
tools = ["git.*", "lsp.*"]
budget = { maxTurns = 4, maxTokens = 60000, wallClockMs = 120000 }
"#;

fn scope() -> AgentScope {
    AgentScope {
        agent: "test".to_owned(),
        branch: BranchId::new(),
        tools: vec!["*".to_owned()],
        grant: Grant::nothing(),
    }
}

fn fixture() -> Fixture {
    let fx = Fixture::new();
    fx.write("home/.orrery/config.toml", CONFIG);
    fx
}

fn assembled(fx: &Fixture, profile: &str) -> orrery_config::Assembled {
    let cfg = resolve(&StartupCtx::new(fx.paths()).with_profile(profile)).expect("resolve");
    cfg.assemble().expect("the profile assembles")
}

#[test]
fn two_profiles_differ_measurably() {
    let fx = fixture();
    let review = assembled(&fx, "review");
    let ci = assembled(&fx, "ci");

    // Different models.
    assert_eq!(review.model.as_deref(), Some("claude-sonnet-5"));
    assert_eq!(ci.model.as_deref(), Some("local/qwen-coder"));
    assert_ne!(review.model, ci.model);

    // Different visible tool sets. Not a suggestion: a tool that is not named
    // here is not offered to the model at all.
    assert_eq!(review.tools, vec!["git.*", "lsp.*", "buildgraph.*"]);
    assert_eq!(ci.tools, vec!["git.*", "test-runner.*"]);
    assert_ne!(review.tools, ci.tools);

    // `review` cannot write.
    let write = PendingCall::write("./src/main.rs");
    assert_eq!(
        review
            .engine
            .check(&write, &Subject::Agent, &scope())
            .verdict(),
        Verdict::Deny,
        "review denies writing"
    );
    assert_eq!(
        ci.engine.check(&write, &Subject::Agent, &scope()).verdict(),
        Verdict::Allow,
        "ci still writes"
    );

    // `ci` never prompts: an ask resolves to its fallback with nobody present.
    let spawn = PendingCall::spawn("cargo test");
    assert_eq!(
        review
            .engine
            .check(&spawn, &Subject::Agent, &scope())
            .verdict(),
        Verdict::Ask,
        "review asks a human"
    );
    assert_eq!(
        ci.engine.check(&spawn, &Subject::Agent, &scope()).verdict(),
        Verdict::Deny,
        "ci has no human, so it refuses instead of hanging"
    );

    // And the rest of the composition came across.
    assert_eq!(review.profile.interceptors, vec!["no-write-outside-diff"]);
    assert_eq!(review.profile.subagents, vec!["critic"]);
    assert_eq!(review.profile.skills, vec!["review-checklist"]);
    assert_eq!(
        ci.profile.audit_sink.as_deref(),
        Some("otlp://collector.internal")
    );
}

/// The floor asks before a process starts; a profile's `spawn = true` must
/// replace that ask, which is walked before any allow.
#[test]
fn a_profile_spawn_true_is_not_shadowed_by_the_floor_ask() {
    let fx = Fixture::new();
    fx.write(
        "home/.orrery/config.toml",
        "[profile.dev]\npermissions = { spawn = true }\n",
    );
    let spawn = PendingCall::spawn("cargo test");
    let check = |profile: &str| {
        assembled(&fx, profile)
            .engine
            .check(&spawn, &Subject::Agent, &scope())
            .verdict()
    };
    assert_eq!(check("dev"), Verdict::Allow, "the profile allows it");
    assert_eq!(check("default"), Verdict::Ask, "the floor asks");
}

#[test]
fn consent_never_denies_instead_of_prompting() {
    let fx = fixture();
    assert_eq!(assembled(&fx, "review").consent, ConsentMode::Ask);
    assert_eq!(assembled(&fx, "ci").consent, ConsentMode::Never);
}

#[test]
fn agent_bindings_and_budgets_parse() {
    let fx = fixture();
    let cfg = resolve(&StartupCtx::new(fx.paths())).expect("resolve");
    let reviewer = cfg
        .profile
        .agents
        .get("reviewer")
        .expect("the agent is bound");
    assert_eq!(reviewer.model.as_deref(), Some("local/qwen-coder"));
    assert_eq!(reviewer.tools, vec!["git.*", "lsp.*"]);
    let budget = reviewer.budget.expect("a budget");
    assert_eq!(budget.max_turns, 4);
    assert_eq!(budget.max_tokens, 60_000);
    assert_eq!(budget.wall_clock_ms, 120_000);
}

#[test]
fn an_unknown_profile_is_an_error_not_a_silent_default() {
    let fx = fixture();
    let err = resolve(&StartupCtx::new(fx.paths()).with_profile("nope"))
        .expect_err("it does not quietly run something else");
    assert!(err.to_string().contains("nope"), "{err}");
}

#[test]
fn an_unknown_permission_shorthand_names_the_file_and_line() {
    let fx = Fixture::new();
    fx.write(
        "home/.orrery/config.toml",
        "[profile.odd]\npermissions = { teleport = false }\n",
    );
    let err = resolve(&StartupCtx::new(fx.paths()).with_profile("odd")).expect_err("refused");
    assert!(err.to_string().contains("teleport"), "{err}");
    assert_eq!(err.line(), Some(2), "{err}");
}

// ---------------------------------------------------------------- plan 37 · 1

fn values(fx: &Fixture, profile: &str) -> orrery_config::Provenanced {
    let managed = fx.base().join("managed.toml");
    let paths = if managed.exists() {
        fx.paths().with_managed(managed)
    } else {
        fx.paths()
    };
    resolve(&StartupCtx::new(paths).with_profile(profile))
        .expect("resolve")
        .values
}

#[test]
fn consent_reads_always_once_never_from_the_profile_and_the_top_level() {
    let fx = Fixture::new();
    fx.write(
        "home/.orrery/config.toml",
        "consent = \"always\"\n[profile.a]\nconsent = \"once\"\n[profile.b]\nmodel = \"m\"\n[profile.c]\nconsent = \"never\"\n",
    );
    use orrery_config::profile::consent_of;
    assert_eq!(
        consent_of(&values(&fx, "a"), Some("a")),
        Some(ConsentMode::Ask)
    );
    assert_eq!(
        consent_of(&values(&fx, "b"), Some("b")),
        Some(ConsentMode::Always)
    );
    assert_eq!(
        consent_of(&values(&fx, "c"), Some("c")),
        Some(ConsentMode::Never)
    );

    let none = Fixture::new();
    none.write("home/.orrery/config.toml", "[profile.a]\nmodel = \"m\"\n");
    assert_eq!(consent_of(&values(&none, "a"), Some("a")), None);
}

#[test]
fn a_flag_beats_the_profile_but_not_the_managed_layer() {
    use orrery_config::profile::clamp_consent;
    let fx = Fixture::new();
    fx.write(
        "home/.orrery/config.toml",
        "[profile.a]\nconsent = \"never\"\n",
    );
    // No managed layer: the flag is the operator's word.
    assert_eq!(
        clamp_consent(&values(&fx, "a"), Some("a"), ConsentMode::Always),
        ConsentMode::Always
    );

    let managed = Fixture::new();
    managed.write("managed.toml", "consent = \"never\"\n");
    managed.write("home/.orrery/config.toml", "[profile.a]\nmodel = \"m\"\n");
    assert_eq!(
        clamp_consent(&values(&managed, "a"), Some("a"), ConsentMode::Always),
        ConsentMode::Never,
        "a managed never is a ceiling a flag cannot lift"
    );
}

// ------------------------------------------------ decision 0060: env, default

#[test]
fn a_profile_env_reads_references_and_user_literals_and_the_process_wins() {
    let fx = Fixture::new();
    fx.write(
        "home/.orrery/config.toml",
        "[profile.work]\nenv = { GITHUB_TOKEN = \"$GH\", REGION = \"eu\", HOME_SET = \"x\" }\n",
    );
    let cfg = resolve(&StartupCtx::new(fx.paths()).with_profile("work")).expect("resolve");
    assert_eq!(
        cfg.profile.env.get("GITHUB_TOKEN").map(String::as_str),
        Some("$GH")
    );
    let vars = cfg.profile.env_vars(|name| match name {
        "GH" => Some("gh-secret".to_owned()),
        "HOME_SET" => Some("from-process".to_owned()),
        _ => None,
    });
    assert!(vars.contains(&("GITHUB_TOKEN".to_owned(), "gh-secret".to_owned())));
    assert!(
        vars.contains(&("REGION".to_owned(), "eu".to_owned())),
        "a user literal"
    );
    assert!(
        !vars.iter().any(|(k, _)| k == "HOME_SET"),
        "the process wins: {vars:?}"
    );
}

#[test]
fn a_literal_env_value_outside_the_user_layer_names_its_file_and_line() {
    let fx = Fixture::new();
    let managed = fx.write(
        "managed.toml",
        "[profile.work.env]\nTOKEN = \"sk-literal\"\n",
    );
    let paths = fx.paths().with_managed(&managed);
    let err = resolve(&StartupCtx::new(paths.clone())).expect_err("refused");
    let text = err.to_string();
    assert!(text.contains("profile.work.env.TOKEN"), "{text}");
    assert!(text.contains("managed.toml"), "names the file: {text}");
    assert!(text.contains("$VAR"), "says what to write: {text}");
    // A reference there is fine.
    std::fs::write(&managed, "[profile.work.env]\nTOKEN = \"$TOKEN\"\n").unwrap();
    resolve(&StartupCtx::new(paths)).expect("a reference loads");
}

#[test]
fn no_profile_is_default_and_profile_default_gives_it_content() {
    let fx = Fixture::new();
    fx.write("home/.orrery/config.toml", "[profile.ci]\nmodel = \"m\"\n");
    let cfg = resolve(&StartupCtx::new(fx.paths())).expect("resolve");
    assert_eq!(cfg.profile.name, "default");
    assert_eq!(cfg.profile.model, None, "default is empty");
    assert_eq!(
        orrery_config::profile::names(&cfg.values),
        vec!["default", "ci"]
    );
    // `--profile default` is the same run, defined or not.
    resolve(&StartupCtx::new(fx.paths()).with_profile("default")).expect("default always exists");

    fx.write(
        "home/.orrery/config.toml",
        "[profile.default]\nmodel = \"mine\"\nextensions = [\"mcp.jira\"]\n",
    );
    let cfg = resolve(&StartupCtx::new(fx.paths())).expect("resolve");
    assert_eq!(cfg.profile.model.as_deref(), Some("mine"));
    assert!(cfg.profile.admits_mcp("jira"));
    assert!(
        !cfg.profile.admits_mcp("other"),
        "naming one mcp.* runs only those"
    );
}

#[test]
fn profiles_default_picks_the_profile_and_profile_still_wins() {
    let fx = Fixture::new();
    fx.write(
        "home/.orrery/config.toml",
        "[profiles]\ndefault = \"ci\"\n\n[profile.ci]\nmodel = \"m\"\n",
    );
    let cfg = resolve(&StartupCtx::new(fx.paths())).expect("resolve");
    assert_eq!(cfg.profile.name, "ci", "decision 0061: the key picks it");
    assert_eq!(cfg.profile.model.as_deref(), Some("m"));
    assert_eq!(
        orrery_config::profile::names(&cfg.values),
        vec!["default", "ci"],
        "`[profiles]` is not a profile"
    );
    let cfg = resolve(&StartupCtx::new(fx.paths()).with_profile("default")).expect("resolve");
    assert_eq!(cfg.profile.name, "default", "--profile wins over the key");

    fx.write(
        "home/.orrery/config.toml",
        "[profiles]\ndefault = \"gone\"\n",
    );
    let err = resolve(&StartupCtx::new(fx.paths())).expect_err("a missing name fails");
    assert!(err.to_string().contains("gone"), "{err}");
}
