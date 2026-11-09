//! Plan 33 part B (decision 0029): the main agent is free by default, a
//! sub-agent is always capped. Its cap resolves spawn call → brief →
//! extension config → core's 16, never above a capped parent's, and every
//! sub-agent's system prompt ends with core's exit section.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Passes, Rig, TestHost, fixture, registry, write_stream};
use futures_util::stream::BoxStream;
use orrery_agents::budget::{EXIT_SECTION, Level};
use orrery_agents::{AgentLimits, Agents, MAIN, SpawnError, SpawnSpec};
use orrery_ext_api::offer::SpawnCap;
use orrery_kernel::{Inbox, Kernel, KernelConfig};
use orrery_proto::{AgentStatus, Budget, UserInput};
use orrery_provider::{
    Capabilities, ModelEvent, ModelRequest, Provider, ProviderAuth, ProviderError, TokenCounter,
};
use orrery_session::{NewTurn, TurnKind};
use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

/// The brief prompt these tests spawn with.
const BRIEF: &str = "Write the brief.";

/// A model that answers the brief call with `brief` and every other call
/// with `rest`, keeping each system prompt it was sent.
struct Model {
    brief: Arc<Passes>,
    rest: Arc<Passes>,
    systems: Mutex<Vec<String>>,
}

impl Provider for Model {
    fn id(&self) -> &str {
        self.rest.id()
    }

    fn capabilities(&self) -> &Capabilities {
        self.rest.capabilities()
    }

    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        let system = req.system.as_deref().unwrap_or_default().to_owned();
        let briefing = system == BRIEF;
        self.systems.lock().push(system);
        if briefing {
            self.brief.stream(req, cancel)
        } else {
            self.rest.stream(req, cancel)
        }
    }

    fn counter(&self) -> Arc<dyn TokenCounter> {
        self.rest.counter()
    }

    fn auth(&self) -> Arc<dyn ProviderAuth> {
        self.rest.auth()
    }
}

struct Run {
    _rig: Rig,
    _dir: tempfile::TempDir,
    agents: Arc<Agents>,
    model: Arc<Model>,
    inbox: Arc<Inbox>,
}

/// A run whose main agent has `budget`, whose brief call says `brief`, and
/// whose every other pass replays `rest`.
async fn run(budget: Budget, brief: &[&str], rest: &str) -> Run {
    let rig = Rig::open().await;
    {
        let lease = rig.lease().await;
        rig.store
            .append(
                &lease,
                NewTurn::new(TurnKind::User {
                    by: orrery_proto::Origin::Person,
                    input: UserInput::text("find the big folders"),
                }),
            )
            .await
            .unwrap();
    }
    let dir = tempfile::tempdir().unwrap();
    let model = Arc::new(Model {
        brief: Passes::repeating(write_stream(dir.path(), "brief.jsonl", brief)),
        rest: Passes::repeating(fixture(rest)),
        systems: Mutex::new(Vec::new()),
    });
    let kernel = Arc::new(Kernel::new(
        rig.store.clone(),
        model.clone(),
        Arc::new(registry(TestHost::echoing())),
        KernelConfig {
            budget,
            ..KernelConfig::default()
        },
    ));
    let agents = Agents::new(kernel, rig.store.clone(), AgentLimits::default());
    let inbox = Arc::new(Inbox::new());
    agents.begin_run(
        rig.session,
        rig.scope(),
        inbox.clone(),
        CancellationToken::new(),
    );
    Run {
        _rig: rig,
        _dir: dir,
        agents,
        model,
        inbox,
    }
}

/// A brief whose last line states a budget.
fn brief_saying(last: &'static str) -> Vec<&'static str> {
    vec![
        r#"{"t":"started","id":"msg_brief"}"#,
        r#"{"t":"text-delta","text":"Find the three largest folders. Report their sizes.\n\n"}"#,
        last,
        r#"{"t":"usage","usage":{"input_tokens":50,"output_tokens":20,"cache_hits":0}}"#,
        r#"{"t":"done","stop":"end-turn"}"#,
    ]
}

const NO_BUDGET_LINE: &str = r#"{"t":"text-delta","text":"Stop when you have three."}"#;

async fn ended(agents: &Agents, id: &str) -> AgentStatus {
    let started = std::time::Instant::now();
    loop {
        let status = agents.get(id).map(|a| a.status);
        if let Some(s @ (AgentStatus::Idle | AgentStatus::Stopped { .. })) = status {
            return s;
        }
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{id} never ended"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Once its brief is written and it started (decision 0034 §1): every
/// level of its cap is known then.
async fn briefed_and_started(agents: &orrery_agents::Agents, id: &str) {
    let started = std::time::Instant::now();
    while !agents
        .log()
        .iter()
        .any(|e| matches!(e, orrery_agents::AgentEvent::Briefed { id: of, .. } if of == id))
    {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{id} never started"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn spec(task: &str) -> SpawnSpec {
    SpawnSpec {
        task: task.into(),
        fresh: true,
        ..SpawnSpec::default()
    }
}

/// Decision 0029 §2: no level says, so a sub-agent stops at core's 16 turns
/// — however long a model that never stops would go — under a main agent
/// that has no cap at all.
#[tokio::test]
async fn a_sub_agent_stops_at_16_turns_by_default() {
    let r = run(
        Budget::default(),
        &brief_saying(NO_BUDGET_LINE),
        "tool-call.jsonl",
    )
    .await;
    let _hold = r.inbox.hold("keep the run");
    let id = r.agents.spawn(MAIN, spec("loop for ever")).await.unwrap();
    let cap = orrery_agents::cap_of(&r.agents, &id).expect("a sub-agent has a cap");
    assert_eq!((cap.max_turns, cap.turns_from), (16, Level::Default));
    assert_eq!(cap.describe(), "16 turns (sub-agent default)");
    assert!(matches!(
        ended(&r.agents, &id).await,
        AgentStatus::Stopped { .. }
    ));
    assert_eq!(r.model.systems.lock().len(), 16, "exactly 16 passes");
}

/// Each field resolves on its own, the most specific level first: the call,
/// then the brief's `budget:` line (stripped from what the child reads), then
/// the extension's config.
#[tokio::test]
async fn the_call_then_the_brief_then_the_config() {
    let config = SpawnCap {
        max_turns: Some(9),
        max_micro_usd: Some(1_000_000),
    };

    let r = run(
        Budget::default(),
        &brief_saying(r#"{"t":"text-delta","text":"budget: max_turns=5"}"#),
        "text-turn.jsonl",
    )
    .await;
    let _hold = r.inbox.hold("keep the run");
    let briefed = SpawnSpec {
        brief_prompt: Some(BRIEF.into()),
        config_cap: config,
        ..spec("find them")
    };
    let id = r.agents.spawn(MAIN, briefed.clone()).await.unwrap();
    briefed_and_started(&r.agents, &id).await;
    let cap = orrery_agents::cap_of(&r.agents, &id).unwrap();
    assert_eq!(
        (cap.max_turns, cap.turns_from),
        (5, Level::Brief),
        "the brief beats the config"
    );
    assert_eq!(
        (cap.max_micro_usd, cap.usd_from),
        (Some(1_000_000), Some(Level::Config))
    );
    let brief = orrery_agents::brief_of(&r.agents, &id).unwrap();
    assert!(
        !brief.contains("budget:"),
        "the line is a cap, not something it reads: {brief}"
    );
    assert!(brief.contains("three largest folders"), "{brief}");

    let called = SpawnSpec {
        call_cap: SpawnCap {
            max_turns: Some(3),
            max_micro_usd: None,
        },
        ..briefed.clone()
    };
    let id = r.agents.spawn(MAIN, called).await.unwrap();
    briefed_and_started(&r.agents, &id).await;
    let cap = orrery_agents::cap_of(&r.agents, &id).unwrap();
    assert_eq!(
        (cap.max_turns, cap.turns_from),
        (3, Level::Call),
        "the call beats the brief"
    );

    let r = run(
        Budget::default(),
        &brief_saying(NO_BUDGET_LINE),
        "text-turn.jsonl",
    )
    .await;
    let _hold = r.inbox.hold("keep the run");
    let id = r.agents.spawn(MAIN, briefed).await.unwrap();
    briefed_and_started(&r.agents, &id).await;
    let cap = orrery_agents::cap_of(&r.agents, &id).unwrap();
    assert_eq!(
        (cap.max_turns, cap.turns_from),
        (9, Level::Config),
        "no line: the config"
    );
}

/// Decision 0011 §1, kept by 0029: a capped parent narrows its children —
/// turns to its own, money to what it has left — and one with nothing left
/// spawns nothing.
#[tokio::test]
async fn a_capped_parent_narrows_its_children() {
    let main = Budget {
        max_turns: 4,
        max_micro_usd: Some(1_000_000),
        ..Budget::default()
    };
    let r = run(main, &brief_saying(NO_BUDGET_LINE), "text-turn.jsonl").await;
    let _hold = r.inbox.hold("keep the run");

    let asked = SpawnSpec {
        call_cap: SpawnCap {
            max_turns: Some(10),
            max_micro_usd: Some(600_000),
        },
        ..spec("a")
    };
    let a = r.agents.spawn(MAIN, asked).await.unwrap();
    let cap = orrery_agents::cap_of(&r.agents, &a).unwrap();
    assert_eq!((cap.max_turns, cap.turns_from), (4, Level::Parent));
    assert_eq!(
        (cap.max_micro_usd, cap.usd_from),
        (Some(600_000), Some(Level::Call))
    );

    // Nothing is held back for `a`: what `b` may spend is what the tree has
    // left, and both spend from main's one ledger.
    let b = r.agents.spawn(MAIN, spec("b")).await.unwrap();
    let cap = orrery_agents::cap_of(&r.agents, &b).unwrap();
    assert_eq!(
        (cap.max_micro_usd, cap.usd_from),
        (Some(1_000_000), Some(Level::Parent)),
        "what is left"
    );
}

/// Item 53: a tree is one budget. What a child spends
/// comes off its capped parent's, so a later child gets only what is left.
#[tokio::test]
async fn a_childs_spending_comes_off_its_parents_budget() {
    let main = Budget {
        max_tokens: 10_000,
        ..Budget::default()
    };
    let r = run(main, &brief_saying(NO_BUDGET_LINE), "text-turn.jsonl").await;
    let _hold = r.inbox.hold("keep the run");
    let a = r.agents.spawn(MAIN, spec("a")).await.unwrap();
    ended(&r.agents, &a).await;
    let left = r.agents.main_ledgers()[0].tokens_left();
    // The run's 823 tokens (`spec` writes no brief).
    assert_eq!(left, Some(10_000 - 823));
    let asked = SpawnSpec {
        budget: Some(Budget {
            max_tokens: 9_500,
            ..Budget::default()
        }),
        ..spec("b")
    };
    match r.agents.spawn(MAIN, asked).await {
        Err(SpawnError::LimitExceeded { key, limit, .. }) => {
            assert_eq!((key.as_str(), limit), ("budget.maxTokens", 10_000 - 823));
        }
        other => panic!("more than main has left: {other:?}"),
    }
}

/// Decision 0029 §3: core's exit section closes every sub-agent's system
/// prompt, after the extension's, and never the main agent's.
#[tokio::test]
async fn every_sub_agent_is_told_when_to_stop() {
    let r = run(
        Budget::default(),
        &brief_saying(NO_BUDGET_LINE),
        "text-turn.jsonl",
    )
    .await;
    let _hold = r.inbox.hold("keep the run");
    let own = SpawnSpec {
        system_prompt: Some("You find folders.".into()),
        ..spec("find")
    };
    let a = r.agents.spawn(MAIN, own).await.unwrap();
    let b = r.agents.spawn(MAIN, spec("plain")).await.unwrap();
    ended(&r.agents, &a).await;
    ended(&r.agents, &b).await;

    let systems = r.model.systems.lock().clone();
    assert_eq!(systems.len(), 2, "{systems:#?}");
    assert!(
        systems
            .iter()
            .any(|s| s.contains(&format!("You find folders.\n\n{EXIT_SECTION}"))),
        "after the extension's prompt: {systems:#?}"
    );
    assert!(
        systems.iter().all(|s| s.contains(EXIT_SECTION)),
        "{systems:#?}"
    );
    assert!(EXIT_SECTION.contains("agent_done") && EXIT_SECTION.contains("agent_fail"));
}
