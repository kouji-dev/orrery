//! Decision 0010's registries, wired into a built harness: a prompt section
//! reaches the system prompt, an extension policy narrows a real dispatch, an
//! extension's agent definition is bound into a workflow step, and a router
//! nothing registered is refused by name.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use orrery_ext_api::offer::{ExtCtx, PolicyHandler};
use orrery_harness::{Harness, ResolvedConfig};
use orrery_proto::{Outcome, RoleAgentDef};
use tokio_util::sync::CancellationToken;

fn stream() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../clients/conformance/streams/text-turn.jsonl")
}

fn built(dir: &Path, declare_theme: bool) -> Harness {
    let mut config = ResolvedConfig::fixture(dir, vec![stream()]);
    if declare_theme {
        config
            .extension_params
            .insert("theme".to_owned(), serde_json::json!({ "default": "dark" }));
    }
    Harness::build(config).expect("builds")
}

#[test]
fn a_declared_extension_s_prompt_section_is_in_the_system_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let prompt = built(dir.path(), true).kernel().config().system_prompt.clone();
    assert!(prompt.contains("## theme (theme)"), "{prompt}");
    assert!(prompt.contains("The person's theme is dark"), "{prompt}");
    let bare = built(dir.path(), false).kernel().config().system_prompt.clone();
    assert!(!bare.contains("## theme"), "undeclared, it adds nothing: {bare}");
}

struct NoReading;

impl PolicyHandler for NoReading {
    fn deny(&self, _subject: &str, tool: &str, _input: &serde_json::Value) -> Option<String> {
        tool.ends_with(".read").then(|| "reading is off in this harness".to_owned())
    }
}

#[test]
fn an_extension_policy_narrows_what_the_engine_allowed() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Cargo.toml"), "[package]\n").unwrap();
    let harness = built(dir.path(), false);
    let ctx = ExtCtx::new(harness.offers().clone(), "house", serde_json::json!({}));
    ctx.policy("no-reading", Arc::new(NoReading)).unwrap().keep();

    let registry = harness.registry();
    let r = "builtin.read".parse().expect("a tool ref");
    let call = orrery_tools::CallCtx::new(
        orrery_proto::CallId::new(),
        orrery_proto::Subject::Agent,
        harness.scope().clone(),
        orrery_tools::ToolBudget::new(30_000, 1 << 20),
    );
    let outcome = harness
        .block_on(registry.dispatch(&r, serde_json::json!({ "path": "Cargo.toml" }), call))
        .unwrap();
    match outcome {
        Outcome::Denied { reason, .. } => {
            assert!(reason.contains("reading is off"), "{reason}");
            assert!(reason.contains("`house`"), "names the extension: {reason}");
        }
        other => panic!("the extension narrowed it: {other:?}"),
    }
}

#[test]
fn an_extension_agent_definition_is_bound_into_a_step() {
    let dir = tempfile::tempdir().unwrap();
    let harness = built(dir.path(), false);
    let ctx = ExtCtx::new(harness.offers().clone(), "roles", serde_json::json!({}));
    ctx.agent(RoleAgentDef::named("reviewer").seeing(["builtin.read"]))
        .unwrap()
        .keep();
    let scope = harness.steps(CancellationToken::new()).scope_for("reviewer");
    assert_eq!(scope.tools, vec!["builtin.read".to_owned()]);
}

#[test]
fn a_router_nothing_registered_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = ResolvedConfig::fixture(dir.path(), vec![stream()]);
    config.router = Some("siblings-via-parent".to_owned());
    let err = Harness::build(config).expect_err("refused").to_string();
    assert!(err.contains("router = \"siblings-via-parent\""), "{err}");
}

/// Decision 0013: a persona file becomes an agent definition, and its
/// `builtin.bash(readonly)` allowlist refuses — through core's gate, after the
/// engine — what an agent spawned as it asks outside the list. Another agent
/// is not affected.
#[test]
fn a_personas_allowlist_narrows_a_real_dispatch_for_its_agents_only() {
    let dir = tempfile::tempdir().unwrap();
    let agents = dir.path().join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    let file = agents.join("code-reviewer.md");
    std::fs::write(
        &file,
        "---\ndescription: Reviews a change\ntools: [builtin.read, builtin.bash(readonly)]\n---\nYou review.\n",
    )
    .unwrap();
    let mut config = ResolvedConfig::fixture(dir.path(), vec![stream()]);
    config.extension_params.insert(
        "agent-personas".to_owned(),
        serde_json::json!({ "$found": [{ "path": file.display().to_string(), "layer": "user" }] }),
    );
    let harness = Harness::build(config).expect("builds");
    let def = harness.offers().agent_definition("code-reviewer").expect("registered");
    assert_eq!(def.prompt.as_deref(), Some("You review."));
    let prompt = harness.kernel().config().system_prompt.clone();
    assert!(prompt.contains("- code-reviewer: Reviews a change"), "{prompt}");

    let registry = harness.registry();
    let bash = |agent: &str| {
        let mut scope = harness.scope().clone();
        scope.agent = agent.to_owned();
        let call = orrery_tools::CallCtx::new(
            orrery_proto::CallId::new(),
            orrery_proto::Subject::SubAgent(agent.to_owned()),
            scope,
            orrery_tools::ToolBudget::new(30_000, 1 << 20),
        );
        harness
            .block_on(registry.dispatch(
                &"builtin.bash".parse().expect("a tool ref"),
                serde_json::json!({ "command": "rm -rf nothing-here" }),
                call,
            ))
            .unwrap()
    };
    match bash("code-reviewer-1") {
        Outcome::Denied { reason, .. } => {
            assert!(reason.contains("`code-reviewer` may run `builtin.bash` only for: readonly"), "{reason}");
        }
        other => panic!("the allowlist refused it: {other:?}"),
    }
    if let Outcome::Denied { reason, .. } = bash("sub-1") {
        assert!(!reason.contains("may run"), "not a persona's agent: {reason}");
    }
}
