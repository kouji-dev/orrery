//! Plan 31, step 1 (decision 0021): core runs an agent. Its own system prompt
//! comes after the harness's — in its own run only, never its creator's —
//! it still only narrows, a fresh one starts with none of its creator's
//! conversation while a forked one sees it. Plan 32 part B (decision 0026):
//! a summary agent starts fresh from a brief its creator's model wrote —
//! with the creator's brief prompt, or core's default — charged to its own
//! share (decision 0034), and a brief never widens what it may do.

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

/// The fixture model, keeping every system prompt it was sent, and the text
/// of every request's messages.
struct Recording {
    inner: Arc<Passes>,
    systems: Mutex<Vec<String>>,
    texts: Mutex<Vec<Vec<String>>>,
    efforts: Mutex<Vec<Option<String>>>,
}

impl Recording {
    fn over(inner: Arc<Passes>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            systems: Mutex::new(Vec::new()),
            texts: Mutex::new(Vec::new()),
            efforts: Mutex::new(Vec::new()),
        })
    }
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
        self.texts.lock().push(texts_of(&req.messages));
        self.efforts.lock().push(req.effort.clone());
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
            .append(
                &lease,
                NewTurn::new(TurnKind::User {
                    by: orrery_proto::Origin::Person,
                    input: UserInput::text("start"),
                }),
            )
            .await
            .unwrap();
    }
    let model = Recording::over(Passes::repeating(fixture("text-turn.jsonl")));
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
    Run {
        rig,
        kernel,
        agents,
        model,
        inbox,
        cancel,
    }
}

async fn idle(agents: &Agents, id: &str) {
    let started = std::time::Instant::now();
    while !matches!(
        agents.get(id).map(|a| a.status),
        Some(AgentStatus::Idle | AgentStatus::Stopped { .. })
    ) {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{id} never went idle"
        );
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
    tokio::time::timeout(Duration::from_secs(10), main)
        .await
        .unwrap()
        .unwrap()
        .unwrap();

    let systems = r.model.systems.lock().clone();
    let own = "You are a code reviewer. Be terse.";
    let with: Vec<_> = systems.iter().filter(|s| s.contains(own)).collect();
    assert!(
        !with.is_empty(),
        "the child was given its system prompt: {systems:#?}"
    );
    for s in &with {
        assert!(
            !s.contains("## code-reviewer"),
            "composed like any system prompt, not marked: {s}"
        );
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

/// Decision 0075: a spawned agent's effort is on its model requests, never
/// words in its task; its creator's requests keep the session's.
#[tokio::test]
async fn an_agents_effort_rides_its_own_requests() {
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
                effort: Some("high".into()),
                ..SpawnSpec::default()
            },
        )
        .await
        .expect("spawned");
    idle(&r.agents, &id).await;
    drop(hold);
    tokio::time::timeout(Duration::from_secs(10), main)
        .await
        .unwrap()
        .unwrap()
        .unwrap();

    let efforts = r.model.efforts.lock().clone();
    assert!(
        efforts.contains(&Some("high".into())),
        "the child asked with it: {efforts:?}"
    );
    assert!(
        efforts.contains(&None),
        "main kept the session's: {efforts:?}"
    );
    let texts = r.model.texts.lock().concat();
    assert!(
        !texts.iter().any(|t| t.contains("effort")),
        "not in its task: {texts:?}"
    );
}

/// Every `at` a context builder is asked with, in order.
#[derive(Default)]
struct SeenAt(Mutex<Vec<orrery_ext_api::wire::CallAt>>);

#[async_trait::async_trait]
impl orrery_ext_api::hooks::ContextBuilderHandler for SeenAt {
    async fn build(
        &self,
        at: &orrery_ext_api::wire::CallAt,
        _view: orrery_ext_api::context::ContextView,
    ) -> Vec<orrery_ext_api::context::ContextEdit> {
        self.0.lock().push(at.clone());
        Vec::new()
    }
}

/// Decision 0074: a call made from a sub-agent's run names that agent and its
/// own branch; main's names the conversation's.
#[tokio::test]
async fn a_sub_agents_call_at_names_its_own_branch() {
    let r = run().await;
    let seen = Arc::new(SeenAt::default());
    let conversation = Arc::new(parking_lot::RwLock::new((r.rig.session, r.rig.branch)));
    r.kernel.set_context_shaper(Some((
        Arc::new(orrery_harness::context_parts::RpcShaper::new(
            seen.clone(),
            conversation,
        )),
        Duration::from_secs(5),
    )));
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
                ..SpawnSpec::default()
            },
        )
        .await
        .expect("spawned");
    idle(&r.agents, &id).await;
    // A second turn: its first pass has no stored entry yet to show a builder.
    r.agents
        .send(MAIN, &id, "and the tests", orrery_proto::MessageMode::Queue)
        .expect("sent");
    idle(&r.agents, &id).await;
    drop(hold);
    tokio::time::timeout(Duration::from_secs(10), main)
        .await
        .unwrap()
        .unwrap()
        .unwrap();

    let seen = seen.0.lock().clone();
    let of = |agent: &str| {
        seen.iter()
            .filter(|a| a.agent == agent)
            .map(|a| a.branch)
            .collect::<Vec<_>>()
    };
    let (mains, subs) = (of(MAIN), of(&id));
    assert!(
        !mains.is_empty() && mains.iter().all(|b| *b == r.rig.branch),
        "main's is the conversation's: {seen:?}"
    );
    assert!(
        !subs.is_empty() && subs.iter().all(|b| *b != r.rig.branch),
        "the sub-agent's is its own: {seen:?}"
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

/// Decision 0026: `summary` is built. A spawn through core's facade that asks
/// for it with no brief prompt of its own gets core's default one — the whole
/// system prompt of one model call on the creator's conversation — and the
/// agent starts from the answer.
#[test]
fn a_summary_spawn_without_a_prompt_uses_cores_default() {
    use orrery_ext_api::offer::{SpawnContext, SpawnRequest};
    let dir = tempfile::tempdir().unwrap();
    let model = Recording::over(Passes::repeating(fixture("text-turn.jsonl")));
    let mut config = orrery_harness::ResolvedConfig::fixture(dir.path(), Vec::new());
    config.provider = orrery_harness::ProviderChoice::Custom(model.clone());
    let harness = orrery_harness::Harness::build(config).expect("builds");
    // The creator has said something: there is a conversation to brief from.
    harness.block_on(async {
        let lease = harness.store().lease(harness.branch()).await.unwrap();
        harness
            .store()
            .append(
                &lease,
                NewTurn::new(TurnKind::User {
                    by: orrery_proto::Origin::Person,
                    input: UserInput::text("the todo app needs a due date"),
                }),
            )
            .await
            .unwrap();
    });
    let facade = harness.offers().agents().expect("core's tree is reachable");
    let request = SpawnRequest {
        task: "add a due date to a todo item".into(),
        context: SpawnContext::Summary,
        attached: true,
        ..SpawnRequest::default()
    };
    let id = harness
        .block_on(facade.spawn(MAIN, request))
        .expect("summary is built");
    let report = harness.block_on(facade.join(&id)).expect("it reports");
    assert!(report.contains("three crates"), "{report}");

    let systems = model.systems.lock().clone();
    let texts = model.texts.lock().clone();
    let at = systems
        .iter()
        .position(|s| s == orrery_agents::DEFAULT_BRIEF_PROMPT)
        .unwrap_or_else(|| panic!("core's default prompt, alone, wrote the brief: {systems:#?}"));
    assert!(
        texts[at]
            .iter()
            .any(|t| t == "the todo app needs a due date"),
        "the brief call reads the creator's conversation: {:?}",
        texts[at]
    );
    assert!(
        texts[at]
            .last()
            .is_some_and(|t| t.contains("add a due date")),
        "and is told the task: {:?}",
        texts[at]
    );
    let child = &texts[at + 1];
    assert!(
        child
            .iter()
            .any(|t| t.starts_with("The workspace has three crates") && t.contains("## Your task")),
        "the agent starts from the brief, then its task: {child:?}"
    );
    assert!(
        !child.iter().any(|t| t == "the todo app needs a due date"),
        "and nothing else of the conversation: {child:?}"
    );
    assert_eq!(SpawnContext::parse("summary"), Ok(SpawnContext::Summary));
    assert!(
        SpawnContext::parse("forked")
            .unwrap_err()
            .contains("fresh, fork or summary")
    );
}

/// Decision 0026 through the tree: the brief is written with the creator's
/// prompt on its conversation, recorded with the spawn, and seeds a branch
/// that starts empty — the brief, then the task.
#[tokio::test]
async fn a_summary_agent_starts_from_the_brief_its_creator_wrote() {
    let r = run().await;
    let _hold = r.inbox.hold("keep the run");
    let prompt = "Brief a todo-list worker: task, files, what not to touch, how to report.";
    let id = r
        .agents
        .spawn(
            MAIN,
            SpawnSpec {
                task: "add a due date".into(),
                fresh: true,
                brief_prompt: Some(prompt.into()),
                ..SpawnSpec::default()
            },
        )
        .await
        .expect("spawned");
    idle(&r.agents, &id).await;

    let systems = r.model.systems.lock().clone();
    let texts = r.model.texts.lock().clone();
    assert_eq!(
        systems.iter().filter(|s| *s == prompt).count(),
        1,
        "one brief call: {systems:#?}"
    );
    let at = systems.iter().position(|s| s == prompt).unwrap();
    assert!(
        texts[at].iter().any(|t| t == "start"),
        "on the creator's conversation: {:?}",
        texts[at]
    );

    let brief = orrery_agents::brief_of(&r.agents, &id).expect("the brief is kept");
    assert_eq!(
        brief,
        "The workspace has three crates: proto, provider and kernel."
    );
    assert!(
        r.agents.log().iter().any(|e| matches!(
            e,
            orrery_agents::AgentEvent::Briefed { brief: Some(b), task, .. } if *b == brief && task == "add a due date"
        )),
        "the start records the brief beside the task"
    );

    let branch = orrery_agents::branch_of(&r.agents, &id).expect("a branch");
    let seen = r
        .rig
        .store
        .materialise(
            branch,
            orrery_proto::TokenBudget {
                max: 1_000_000,
                reserve: 0,
            },
            &orrery_session::CharsOverFour,
        )
        .await
        .unwrap();
    let seen = texts_of(&seen.messages);
    assert!(
        !seen.iter().any(|t| t == "start"),
        "fresh: the conversation stays behind: {seen:?}"
    );
    assert_eq!(
        seen.first().map(String::as_str),
        Some(format!("{brief}\n\n## Your task\n\nadd a due date").as_str()),
        "its first input is the brief, then its task"
    );
}

/// A creator that has said nothing yet has nothing to brief: no model call,
/// and the agent starts with its task alone (as a fork of nothing does).
#[tokio::test]
async fn nothing_said_yet_means_no_brief_call() {
    let rig = Rig::open().await;
    let model = Recording::over(Passes::repeating(fixture("text-turn.jsonl")));
    let kernel = Arc::new(Kernel::new(
        rig.store.clone(),
        model.clone(),
        Arc::new(registry(TestHost::echoing())),
        KernelConfig::default(),
    ));
    let agents = Agents::new(kernel, rig.store.clone(), AgentLimits::default());
    let inbox = Arc::new(Inbox::new());
    agents.begin_run(
        rig.session,
        rig.scope(),
        inbox.clone(),
        CancellationToken::new(),
    );
    let _hold = inbox.hold("keep the run");
    let id = agents
        .spawn(
            MAIN,
            SpawnSpec {
                task: "t".into(),
                fresh: true,
                brief_prompt: Some("P".into()),
                ..SpawnSpec::default()
            },
        )
        .await
        .unwrap();
    idle(&agents, &id).await;
    assert!(
        !model.systems.lock().iter().any(|s| s == "P"),
        "no brief call"
    );
    assert_eq!(orrery_agents::brief_of(&agents, &id), None);
}

/// Invariant 1 (decision 0026 §3): a brief never widens. A spawn that asks
/// for more than its creator has is refused before any brief is written — it
/// costs nothing — and a briefed agent holds exactly its creator's grant.
#[tokio::test]
async fn a_brief_never_widens_and_a_refused_spawn_writes_none() {
    let r = run().await;
    let _hold = r.inbox.hold("keep the run");
    let narrow = r
        .agents
        .spawn(
            MAIN,
            SpawnSpec {
                task: "read only".into(),
                tools: Some(vec!["builtin.read".into()]),
                fresh: true,
                ..SpawnSpec::default()
            },
        )
        .await
        .unwrap();
    idle(&r.agents, &narrow).await;
    let served = r.model.inner.served();
    match r
        .agents
        .spawn(
            &narrow,
            SpawnSpec {
                task: "write it".into(),
                tools: Some(vec!["builtin.write".into()]),
                brief_prompt: Some("brief".into()),
                ..SpawnSpec::default()
            },
        )
        .await
    {
        Err(SpawnError::Widens(what)) => assert!(what.contains("builtin.write"), "{what}"),
        other => panic!("a brief does not buy a wider tool set: {other:?}"),
    }
    assert_eq!(
        r.model.inner.served(),
        served,
        "refused before any brief was written"
    );

    let briefed = r
        .agents
        .spawn(
            MAIN,
            SpawnSpec {
                task: "t".into(),
                fresh: true,
                brief_prompt: Some("brief".into()),
                ..SpawnSpec::default()
            },
        )
        .await
        .unwrap();
    // Recorded as spawned once its brief is written (decision 0034 §1).
    idle(&r.agents, &briefed).await;
    let grant = r.agents.log().into_iter().find_map(|e| match e {
        orrery_agents::AgentEvent::Spawned { info, grant, .. } if info.id == briefed => Some(grant),
        _ => None,
    });
    assert_eq!(
        grant,
        Some(r.rig.scope().grant),
        "the creator's grant, no wider"
    );
}

/// Decision 0026, as amended by 0034 §1: the brief call counts against its
/// creator's share. It is written after the spawn returned — the call that
/// spawned has nothing left to charge — so it comes out of the agent's own
/// share, which is carved from its creator's: its budget starts one brief
/// lower.
#[tokio::test]
async fn a_brief_is_charged_to_the_agents_own_share() {
    let r = run().await;
    let _hold = r.inbox.hold("keep the run");
    let share = orrery_proto::Budget {
        max_turns: 0,
        max_tokens: 10_000,
        wall_clock_ms: 0,
        max_micro_usd: None,
    };
    let id = r
        .agents
        .spawn(
            MAIN,
            SpawnSpec {
                task: "count".into(),
                fresh: true,
                brief_prompt: Some("brief it".into()),
                budget: Some(share),
                ..SpawnSpec::default()
            },
        )
        .await
        .unwrap();
    idle(&r.agents, &id).await;
    let budget = r.agents.log().into_iter().find_map(|e| match e {
        orrery_agents::AgentEvent::Briefed { id: of, budget, .. } if of == id => Some(budget),
        _ => None,
    });
    // text-turn.jsonl reports 812 in, 11 out: one brief.
    assert_eq!(
        budget.map(|b| b.max_tokens),
        Some(10_000 - 812 - 11),
        "{budget:?}"
    );
}

/// The text blocks of some messages, in order.
fn texts_of(messages: &[orrery_proto::Message]) -> Vec<String> {
    messages
        .iter()
        .flat_map(|m| m.content.iter())
        .filter_map(|b| match b {
            orrery_proto::ContentBlock::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// Decision 0021: a fresh agent's branch has none of its creator's turns; a
/// forked one sees what was said before it.
#[tokio::test]
async fn a_fresh_agent_starts_empty_and_a_forked_one_sees_the_conversation() {
    let r = run().await;
    let _hold = r.inbox.hold("keep the run");
    let fresh = r
        .agents
        .spawn(
            MAIN,
            SpawnSpec {
                task: "fresh task".into(),
                fresh: true,
                ..SpawnSpec::default()
            },
        )
        .await
        .unwrap();
    let forked = r
        .agents
        .spawn(
            MAIN,
            SpawnSpec {
                task: "forked task".into(),
                ..SpawnSpec::default()
            },
        )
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
                .materialise(
                    branch,
                    orrery_proto::TokenBudget {
                        max: 1_000_000,
                        reserve: 0,
                    },
                    &orrery_session::CharsOverFour,
                )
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
    assert!(
        !f.iter().any(|t| t == "start"),
        "the creator's turns stay behind: {f:?}"
    );
    assert!(f.iter().any(|t| t == "fresh task"), "{f:?}");
    let k = texts(&forked).await;
    assert!(
        k.iter().any(|t| t == "start"),
        "a fork sees what was said: {k:?}"
    );
}
