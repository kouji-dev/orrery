//! Plan 40 W3.3: the context parts the config chooses (decision 0080) and the
//! per-turn tool offer (decision 0082).

use std::sync::Arc;
use std::time::Duration;

use orrery_ext_api::context::ContextSectionDecl;
use orrery_ext_api::hooks::{CompactorHandler, ContextSectionHandler};
use orrery_ext_api::offer::{ExtCtx, ExtRegistry};
use orrery_ext_api::wire::CallAt;
use orrery_harness::context_parts::{
    ExtCompactor, Sections, SectionsBuilder, Summariser, summariser,
};
use orrery_harness::core_tools::{KernelCompact, OfferGate};
use orrery_kernel::{
    CompactPlan, Compactor, ContextBuilder, ContextParts, KernelContext, SUMMARISER_PROMPT,
};
use orrery_proto::{
    AgentScope, BranchId, Grant, Layer, Message, MessageRole, SessionId, TokenBudget,
};
use orrery_tools::{CompactTool, CoreTools, DeclareAll, Registry, ToolSpec};
use serde_json::{Value, json};

fn conversation() -> Arc<parking_lot::RwLock<(SessionId, BranchId)>> {
    Arc::new(parking_lot::RwLock::new((
        SessionId::new(),
        BranchId::new(),
    )))
}

fn parts() -> ContextParts {
    ContextParts {
        top: vec![orrery_kernel::Section::new("base", "base")],
        tools: Vec::new(),
        listed: Vec::new(),
        recalled: Vec::new(),
        history: vec![Message::text(MessageRole::User, "one")],
        input: Message::text(MessageRole::User, "now"),
    }
}

struct Clock(Option<Duration>);

#[async_trait::async_trait]
impl ContextSectionHandler for Clock {
    async fn render(&self, _at: &CallAt) -> Option<String> {
        if let Some(d) = self.0 {
            tokio::time::sleep(d).await;
        }
        Some("12:00".into())
    }
}

#[tokio::test]
async fn sections_go_in_the_tail_and_a_slow_one_is_left_out() {
    let reg = ExtRegistry::new();
    let todo = ExtCtx::new(reg.clone(), "todo", json!({}));
    todo.state_private("items", json!("buy milk"))
        .unwrap()
        .keep();
    todo.context_section(ContextSectionDecl::from_state("list", "items"), None)
        .unwrap()
        .keep();
    let clock = ExtCtx::new(reg.clone(), "clock", json!({}));
    clock
        .context_section(ContextSectionDecl::new("now"), Some(Arc::new(Clock(None))))
        .unwrap()
        .keep();
    let slow = ExtCtx::new(reg.clone(), "slow", json!({}));
    slow.context_section(
        ContextSectionDecl::new("late"),
        Some(Arc::new(Clock(Some(Duration::from_secs(5))))),
    )
    .unwrap()
    .keep();
    assert!(Sections::any(&reg));

    let sections = Arc::new(Sections::new(
        reg.clone(),
        conversation(),
        Duration::from_millis(50),
    ));
    sections.refresh("main").await;
    let draft = SectionsBuilder::new(sections).build(parts());
    let plain = KernelContext.build(parts());
    assert_eq!(
        draft.system, plain.system,
        "nothing above the breakpoint moves"
    );
    assert_eq!(draft.cache_breakpoint, plain.cache_breakpoint);
    assert_eq!(draft.history, plain.history);
    assert!(draft.recalled.is_empty(), "the tail, not before the log");
    let text = format!("{:?}", draft.tail);
    assert!(
        text.contains("buy milk") && text.contains("12:00"),
        "{text}"
    );
    assert!(
        !text.contains("late"),
        "a section that missed its deadline is left out: {text}"
    );
}

fn plan() -> CompactPlan {
    CompactPlan {
        branch: BranchId::new(),
        upto: Default::default(),
        messages: vec![Message::text(MessageRole::User, "long")],
        target: TokenBudget {
            max: 1000,
            reserve: 0,
        },
        attempt: 1,
        focus: None,
        instructions: Some("keep paths".into()),
    }
}

#[test]
fn the_summariser_prompt_replaces_the_base_and_falls_back_to_the_kernels() {
    let stream = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams/text-turn.jsonl");
    let provider = orrery_harness::build::provider_for(
        &orrery_harness::ProviderChoice::Fixture {
            passes: vec![stream],
        },
        std::path::Path::new("."),
    )
    .unwrap();
    let bound = Summariser {
        agent: "summariser".into(),
        prompt: Some("Be brief.".into()),
        model: Some("small".into()),
        effort: Some("low".into()),
    };
    let request = summariser(provider.clone(), "big", Some(&bound)).request(&plan());
    assert_eq!(request.model, "small");
    assert_eq!(
        request.effort.as_deref(),
        Some("low"),
        "the summariser's effort rides the request"
    );
    assert!(request.system.as_deref().unwrap().starts_with("Be brief."));
    assert!(request.system.as_deref().unwrap().contains("keep paths"));

    let request = summariser(provider, "big", None).request(&plan());
    assert_eq!(request.model, "big");
    assert!(
        request
            .system
            .as_deref()
            .unwrap()
            .starts_with(SUMMARISER_PROMPT)
    );
}

struct Summary;

#[async_trait::async_trait]
impl CompactorHandler for Summary {
    async fn compact(
        &self,
        _at: &CallAt,
        plan: Value,
        _upto: Option<String>,
        _focus: Option<String>,
        instructions: Option<String>,
    ) -> Result<Value, String> {
        assert_eq!(plan["attempt"], 1);
        Ok(json!({ "summary": format!("short; {}", instructions.unwrap_or_default()) }))
    }
}

#[tokio::test]
async fn an_extension_compactor_answers_the_kernel() {
    let c = ExtCompactor::new(Arc::new(Summary), conversation());
    let done = c
        .compact(&plan(), &tokio_util::sync::CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(done.summary, "short; keep paths");
}

#[tokio::test]
async fn context_compact_outside_a_turn_says_so() {
    let ctx = orrery_tools::CallCtx::new(
        orrery_proto::CallId::new(),
        orrery_proto::Subject::Agent,
        scope(),
        orrery_tools::ToolBudget::new(1000, 1 << 10),
    );
    assert!(
        KernelCompact::default()
            .compact(&ctx, Default::default())
            .await
            .is_err()
    );
}

fn scope() -> AgentScope {
    AgentScope {
        agent: "main".into(),
        branch: BranchId::new(),
        tools: vec!["*".into()],
        grant: Grant::nothing(),
    }
}

#[tokio::test]
async fn a_deferred_servers_tools_are_searchable_and_callable_once_found() {
    let core = Arc::new(CoreTools::new());
    let gate = Arc::new(OfferGate::new(core.clone(), ["mcp.notes".to_owned()]));
    let mut registry = Registry::new().with_offer(gate.clone());
    CoreTools::register(&mut registry);
    registry.register(
        &"builtin".parse().unwrap(),
        Layer::Project,
        ToolSpec::new("read").described("read a file"),
    );
    registry.register(
        &"mcp.notes".parse().unwrap(),
        Layer::Project,
        ToolSpec::new("find").described("find a note"),
    );
    let names = |r: &Registry| {
        r.visible(&scope())
            .into_iter()
            .map(|d| d.name)
            .collect::<Vec<_>>()
    };

    let before = names(&registry);
    assert!(before.iter().any(|n| n.contains("read")));
    assert!(
        !before.iter().any(|n| n.contains("find")),
        "deferred: not declared {before:?}"
    );

    gate.begin_turn(&registry, &scope(), &DeclareAll).await;
    let offered = names(&registry);
    assert!(offered.iter().any(|n| n == "search"), "{offered:?}");
    assert!(!offered.iter().any(|n| n.contains("find")), "{offered:?}");
    let find = "mcp.notes.find".parse().unwrap();
    assert!(core.check("main", &find).is_err(), "not found yet");
    assert!(!core.search("main", "note", 5).is_empty());
    assert!(core.check("main", &find).is_ok(), "found this turn");
}

/// Decision 0118 §1: core's tools stay declared, a big group goes behind the
/// search, and `deferred = false` keeps it declared whatever it costs.
#[tokio::test]
async fn the_default_offer_defers_a_big_group_and_keeps_core_tools() {
    use orrery_harness::core_tools::DefaultOffer;
    let build = |declared: Vec<String>| async move {
        let core = Arc::new(CoreTools::new());
        let gate = Arc::new(OfferGate::new(core.clone(), Vec::<String>::new()));
        let mut registry = Registry::new().with_offer(gate.clone());
        CoreTools::register(&mut registry);
        registry.register(
            &"builtin".parse().unwrap(),
            Layer::Project,
            ToolSpec::new("read").described("a very long description ".repeat(200)),
        );
        for n in 0..20 {
            registry.register(
                &"mcp.big".parse().unwrap(),
                Layer::Project,
                ToolSpec::new(format!("tool{n}")).described("long ".repeat(200)),
            );
        }
        registry.register(
            &"mcp.small".parse().unwrap(),
            Layer::Project,
            ToolSpec::new("one").described("small"),
        );
        let selector = DefaultOffer {
            defer_at: 0.10,
            declared: declared.into_iter().collect(),
            window: Arc::new(|| 10_000),
        };
        gate.begin_turn(&registry, &scope(), &selector).await;
        let visible: Vec<String> = registry
            .visible(&scope())
            .into_iter()
            .map(|d| d.name)
            .collect();
        (core, visible)
    };

    let (core, visible) = build(Vec::new()).await;
    assert!(
        visible.iter().any(|n| n == "read"),
        "core stays, however long: {visible:?}"
    );
    assert!(
        visible.iter().any(|n| n == "one"),
        "a small group stays: {visible:?}"
    );
    assert!(
        !visible.iter().any(|n| n.starts_with("tool")),
        "{visible:?}"
    );
    assert_eq!(core.searchable("main").len(), 20);

    let (_, visible) = build(vec!["mcp.big".to_owned()]).await;
    assert!(
        visible.iter().any(|n| n == "tool0"),
        "deferred = false: {visible:?}"
    );
}

/// What was found is declared from the next pass, and after a checkpoint what
/// was used stays and the rest goes behind the search again.
#[tokio::test]
async fn a_found_tool_is_offered_and_a_used_one_outlives_a_checkpoint() {
    let core = Arc::new(CoreTools::new());
    let gate = Arc::new(OfferGate::new(core.clone(), ["mcp.notes".to_owned()]));
    let mut registry = Registry::new().with_offer(gate.clone());
    CoreTools::register(&mut registry);
    for name in ["find", "write"] {
        registry.register(
            &"mcp.notes".parse().unwrap(),
            Layer::Project,
            ToolSpec::new(name).described(format!("{name} a note")),
        );
    }
    let names = |r: &Registry| {
        r.visible(&scope())
            .into_iter()
            .map(|d| d.name)
            .collect::<Vec<_>>()
    };
    gate.begin_turn(&registry, &scope(), &DeclareAll).await;
    assert!(!names(&registry).contains(&"find".to_owned()));
    assert_eq!(core.search("main", "find write", 5).len(), 2);
    assert!(
        names(&registry).contains(&"find".to_owned()),
        "found: offered now"
    );
    assert!(names(&registry).contains(&"write".to_owned()));

    core.checkpoint("main", &["mcp.notes.find".to_owned()].into());
    gate.begin_turn(&registry, &scope(), &DeclareAll).await;
    let after = names(&registry);
    assert!(after.contains(&"find".to_owned()), "used: stays {after:?}");
    assert!(
        !after.contains(&"write".to_owned()),
        "unused: goes back {after:?}"
    );
}

struct NoScreen;

impl orrery_tools::UiTools for NoScreen {
    fn show(&self, _: &orrery_tools::CallCtx, _: orrery_tools::ShowRequest) -> Result<(), String> {
        Ok(())
    }
    fn hide(&self, _: &orrery_tools::CallCtx, _: String) -> Result<(), String> {
        Ok(())
    }
}

/// Decision 0088 §8 (0082): `ui.show` and `ui.hide` are never declared; they
/// are found through `tools.search`, and callable once found in the turn.
#[tokio::test]
async fn the_ui_tools_are_searchable_not_declared() {
    let core = Arc::new(CoreTools::new());
    core.bind_ui(Some(Arc::new(NoScreen)));
    let gate = Arc::new(OfferGate::new(
        core.clone(),
        [orrery_tools::core_tools::UI_EXT.to_owned()],
    ));
    let mut registry = Registry::new().with_offer(gate.clone());
    CoreTools::register(&mut registry);
    let names = |r: &Registry| {
        r.visible(&scope())
            .into_iter()
            .map(|d| d.name)
            .collect::<Vec<_>>()
    };

    gate.begin_turn(&registry, &scope(), &DeclareAll).await;
    let offered = names(&registry);
    assert!(offered.iter().any(|n| n == "search"), "{offered:?}");
    assert!(
        !offered
            .iter()
            .any(|n| n.contains("show") || n.contains("hide")),
        "not declared: {offered:?}"
    );
    let show = "ui.show".parse().unwrap();
    let refused = core.check("main", &show).unwrap_err();
    assert!(refused.contains("tools.search"), "{refused}");
    let found = core.search("main", "show surface pane", 5);
    assert!(found.iter().any(|d| d.name.contains("show")), "{found:?}");
    assert!(core.check("main", &show).is_ok(), "found this turn");
}

/// Decision 0118 §4: a kept tool stays while it is used, is callable, and goes
/// at the first checkpoint it was not used in.
#[tokio::test]
async fn a_kept_tool_lives_checkpoint_to_checkpoint_while_it_is_used() {
    let core = Arc::new(CoreTools::new());
    let gate = Arc::new(OfferGate::new(core.clone(), ["mcp.notes".to_owned()]));
    let mut registry = Registry::new().with_offer(gate.clone());
    CoreTools::register(&mut registry);
    registry.register(
        &"mcp.notes".parse().unwrap(),
        Layer::Project,
        ToolSpec::new("find").described("find a note"),
    );
    let find: orrery_proto::ToolRef = "mcp.notes.find".parse().unwrap();
    gate.begin_turn(&registry, &scope(), &DeclareAll).await;
    assert_eq!(core.search("main", "find", 5).len(), 1);

    core.checkpoint("main", &["mcp.notes.find".to_owned()].into());
    assert!(
        core.is_found("main", &find),
        "mid-turn, it is still callable"
    );
    core.checkpoint("main", &["mcp.notes.find".to_owned()].into());
    assert!(core.kept("main").contains(&find), "used again: stays");
    core.checkpoint("main", &std::collections::HashSet::new());
    assert!(!core.kept("main").contains(&find), "not used: goes");
    assert!(!core.is_found("main", &find));

    core.seed_kept("main", &["mcp.notes.find".to_owned()]);
    assert!(core.kept("main").contains(&find), "read back on resume");
}
