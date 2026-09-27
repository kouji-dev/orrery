//! Plan 31, step 1 (decision 0021): core runs an agent. Its own system prompt
//! comes after the harness's — in its own run only, never its creator's —
//! it still only narrows, a fresh one starts with none of its creator's
//! conversation while a forked one sees it, and a context this build does
//! not run is refused by name.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Passes, Rig, TestHost, fixture, registry};
use futures_util::stream::BoxStream;
use orrery_agents::{AgentLimits, Agents, MAIN, SpawnError, SpawnSpec};
use orrery_kernel::{Inbox, Kernel, KernelConfig, TurnInput};
use orrery_proto::{AgentStatus, UserInput};
use orrery_provider::{
    Capabilities, ModelEvent, ModelRequest, Provider, ProviderAuth, ProviderError, TokenCounter,
};
use orrery_session::{NewTurn, TurnKind};
use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

/// The fixture model, keeping every system prompt it was sent.
struct Recording {
    inner: Arc<Passes>,
    systems: Mutex<Vec<String>>,
}

impl Provider for Recording {
    fn id(&self) -> &str {
        self.inner.id()
    }

    fn capabilities(&self) -> &Capabilities {
        self.inner.capabilities()
    }

    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        self.systems
            .lock()
            .push(req.system.as_deref().unwrap_or_default().to_owned());
        self.inner.stream(req, cancel)
    }

    fn counter(&self) -> Arc<dyn TokenCounter> {
        self.inner.counter()
    }

    fn auth(&self) -> Arc<dyn ProviderAuth> {
        self.inner.auth()
    }
}

struct Run {
    rig: Rig,
    kernel: Arc<Kernel>,
    agents: Arc<Agents>,
    model: Arc<Recording>,
    inbox: Arc<Inbox>,
    cancel: CancellationToken,
}

async fn run() -> Run {
    let rig = Rig::open().await;
    {
        let lease = rig.lease().await;
        rig.store
            .append(&lease, NewTurn::new(TurnKind::User { input: UserInput::text("start") }))
            .await
            .unwrap();
    }
    let model = Arc::new(Recording {
        inner: Passes::repeating(fixture("text-turn.jsonl")),
        systems: Mutex::new(Vec::new()),
    });
    let kernel = Arc::new(Kernel::new(
        rig.store.clone(),
        model.clone(),
        Arc::new(registry(TestHost::echoing())),
        KernelConfig::default(),
    ));
    let agents = Agents::new(kernel.clone(), rig.store.clone(), AgentLimits::default());
    let inbox = Arc::new(Inbox::new());
    let cancel = CancellationToken::new();
    agents.begin_run(rig.session, rig.scope(), inbox.clone(), cancel.clone());
    Run { rig, kernel, agents, model, inbox, cancel }
}

async fn idle(agents: &Agents, id: &str) {
    let started = std::time::Instant::now();
    while !matches!(
        agents.get(id).map(|a| a.status),
        Some(AgentStatus::Idle | AgentStatus::Stopped { .. })
    ) {
        assert!(started.elapsed() < Duration::from_secs(10), "{id} never went idle");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn an_agents_system_prompt_reaches_its_own_run_only() {
    let r = run().await;
    let hold = r.inbox.hold("the test spawns first");
    let kernel = r.kernel.clone();
    let lease = r.rig.lease().await;
    let first = TurnInput::new(r.rig.session, UserInput::text("review it"), r.rig.scope());
    let (inbox, cancel) = (r.inbox.clone(), r.cancel.clone());
    let main = tokio::spawn(async move { kernel.run(lease, first, inbox, cancel).await });

    let id = r
        .agents
        .spawn(
            MAIN,
            SpawnSpec {
                task: "look at the diff".into(),
                name: Some("code-reviewer".into()),
                system_prompt: Some("You are a code reviewer. Be terse.".into()),
                ..SpawnSpec::default()
            },
        )
        .await
        .expect("spawned");
    assert_eq!(id, "code-reviewer-1", "its name prefixes its id");
    idle(&r.agents, &id).await;
    drop(hold);
    tokio::time::timeout(Duration::from_secs(10), main).await.unwrap().unwrap().unwrap();

    let systems = r.model.systems.lock().clone();
    let own = "You are a code reviewer. Be terse.";
    let with: Vec<_> = systems.iter().filter(|s| s.contains(own)).collect();
    assert!(!with.is_empty(), "the child was given its system prompt: {systems:#?}");
    for s in &with {
        assert!(!s.contains("## code-reviewer"), "composed like any system prompt, not marked: {s}");
    }
    for s in &with {
        assert!(
            s.starts_with(KernelConfig::default().system_prompt.as_str()),
            "after the harness's own prompt, never in place of it: {s}"
        );
    }
    assert!(
        systems.iter().any(|s| !s.contains("code reviewer")),
        "the parent's run never carries it: {systems:#?}"
    );
}

#[tokio::test]
async fn an_agent_still_only_narrows() {
    let r = run().await;
    let _hold = r.inbox.hold("keep the run");
    let narrow = r
        .agents
        .spawn(
            MAIN,
            SpawnSpec {
                task: "read only".into(),
                tools: Some(vec!["builtin.read".into()]),
                ..SpawnSpec::default()
            },
        )
        .await
        .unwrap();
    match r
        .agents
        .spawn(
            &narrow,
            SpawnSpec {
                task: "write it".into(),
                name: Some("writer".into()),
                system_prompt: Some("You write.".into()),
                tools: Some(vec!["builtin.write".into()]),
                ..SpawnSpec::default()
            },
        )
        .await
    {
        Err(SpawnError::Widens(what)) => assert!(what.contains("builtin.write"), "{what}"),
        other => panic!("an agent cannot see more than its creator: {other:?}"),
    }
}

/// Only a fresh start is built: `fork` and `summary` are refused, naming the
/// one that is, rather than quietly run as something else.
#[test]
fn a_context_that_is_not_built_is_refused_naming_the_built_ones() {
    use orrery_ext_api::offer::{SpawnContext, SpawnRequest};
    let dir = tempfile::tempdir().unwrap();
    let stream = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams/text-turn.jsonl");
    let harness = orrery_harness::Harness::build(orrery_harness::ResolvedConfig::fixture(dir.path(), vec![stream]))
        .expect("builds");
    let facade = harness.offers().agents().expect("core's tree is reachable");
    let err = harness
        .block_on(facade.spawn(MAIN, SpawnRequest { task: "t".into(), context: SpawnContext::Summary, ..SpawnRequest::default() }))
        .expect_err("not built");
    assert!(err.contains("summary") && err.contains("`fresh` and `fork`"), "{err}");
    assert_eq!(SpawnContext::parse("fork"), Ok(SpawnContext::Fork));
    assert!(SpawnContext::parse("forked").unwrap_err().contains("fresh, fork or summary"));
}

/// Decision 0021: a fresh agent's branch has none of its creator's turns; a
/// forked one sees what was said before it.
#[tokio::test]
async fn a_fresh_agent_starts_empty_and_a_forked_one_sees_the_conversation() {
    let r = run().await;
    let _hold = r.inbox.hold("keep the run");
    let fresh = r
        .agents
        .spawn(MAIN, SpawnSpec { task: "fresh task".into(), fresh: true, ..SpawnSpec::default() })
        .await
        .unwrap();
    let forked = r
        .agents
        .spawn(MAIN, SpawnSpec { task: "forked task".into(), ..SpawnSpec::default() })
        .await
        .unwrap();
    idle(&r.agents, &fresh).await;
    idle(&r.agents, &forked).await;
    let texts = |id: &str| {
        let branch = orrery_agents::branch_of(&r.agents, id).expect("a branch");
        let store = r.rig.store.clone();
        async move {
            // What the agent's model is given: its branch and every ancestor.
            let seen = store
                .materialise(branch, orrery_proto::TokenBudget { max: 1_000_000, reserve: 0 }, &orrery_session::CharsOverFour)
                .await
                .unwrap();
            seen.messages
                .iter()
                .flat_map(|m| m.content.iter())
                .filter_map(|b| match b {
                    orrery_proto::ContentBlock::Text { text } => Some(text.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        }
    };
    let f = texts(&fresh).await;
    assert!(!f.iter().any(|t| t == "start"), "the creator's turns stay behind: {f:?}");
    assert!(f.iter().any(|t| t == "fresh task"), "{f:?}");
    let k = texts(&forked).await;
    assert!(k.iter().any(|t| t == "start"), "a fork sees what was said: {k:?}");
}
