//! Plan 28, step 2: an agent spawned as a persona carries its instructions as
//! a section after the harness's own system prompt — its own run only, never
//! its parent's — and still only narrows (decision 0013).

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
async fn a_personas_instructions_reach_its_own_run_only() {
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
                prompt: Some("You are a code reviewer. Be terse.".into()),
                ..SpawnSpec::default()
            },
        )
        .await
        .expect("spawned");
    assert_eq!(id, "code-reviewer-1", "the persona's name prefixes its id");
    idle(&r.agents, &id).await;
    drop(hold);
    tokio::time::timeout(Duration::from_secs(10), main).await.unwrap().unwrap().unwrap();

    let systems = r.model.systems.lock().clone();
    let persona = "## code-reviewer\nYou are a code reviewer. Be terse.";
    let with: Vec<_> = systems.iter().filter(|s| s.contains(persona)).collect();
    assert!(!with.is_empty(), "the child was told who it is: {systems:#?}");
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
async fn a_persona_still_only_narrows() {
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
                prompt: Some("You write.".into()),
                tools: Some(vec!["builtin.write".into()]),
                ..SpawnSpec::default()
            },
        )
        .await
    {
        Err(SpawnError::Widens(what)) => assert!(what.contains("builtin.write"), "{what}"),
        other => panic!("a persona cannot see more than its spawner: {other:?}"),
    }
}
