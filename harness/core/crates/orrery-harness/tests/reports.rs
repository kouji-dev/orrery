//! Plan 33 part C (decision 0030): an agent always reports, and its producer
//! can look at it. `wait_for` returns one outcome per child — a report, a
//! failure, a budget stop or a cancellation with what it found so far, or,
//! at a check-in, where a working one is — and a report handed over there is
//! not delivered again from the producer's queue.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Passes, Rig, TestHost, fixture, registry, write_stream};
use orrery_agents::{
    AgentLimits, AgentOutcome, AgentTools, Agents, MAIN, OutcomeKind, SpawnSpec, WithAgentTools,
    Woke,
};
use orrery_ext_api::offer::SpawnCap;
use orrery_kernel::{Inbox, Kernel, KernelConfig};
use orrery_proto::{AgentStatus, ExtId, Layer, UserInput};
use orrery_session::{NewTurn, TurnKind};
use tokio_util::sync::CancellationToken;

struct Tree {
    _rig: Rig,
    agents: Arc<Agents>,
    inbox: Arc<Inbox>,
    _cancel: CancellationToken,
}

/// A main agent that is not running a model (the test acts for it) and the
/// tree around it, over `passes`.
async fn tree(passes: Arc<Passes>) -> Tree {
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
    let tools = AgentTools::new();
    let host = WithAgentTools::new(tools.clone(), TestHost::echoing());
    let mut reg = registry(host).with_offer(tools.clone());
    let ext = ExtId::new("agent").unwrap();
    for spec in AgentTools::specs() {
        reg.register(&ext, Layer::Project, spec);
    }
    let kernel = Arc::new(Kernel::new(
        rig.store.clone(),
        passes,
        Arc::new(reg),
        KernelConfig::default(),
    ));
    let agents = Agents::new(kernel, rig.store.clone(), AgentLimits::default());
    tools.attach(&agents);
    let inbox = Arc::new(Inbox::new());
    let cancel = CancellationToken::new();
    agents.begin_run(rig.session, rig.scope(), inbox.clone(), cancel.clone());
    Tree {
        _rig: rig,
        agents,
        inbox,
        _cancel: cancel,
    }
}

fn spec(task: &str) -> SpawnSpec {
    SpawnSpec {
        task: task.to_owned(),
        ..SpawnSpec::default()
    }
}

/// A pass that calls one internal tool with `input`, then waits for more.
fn calling(
    dir: &std::path::Path,
    name: &str,
    tool: &str,
    input: &serde_json::Value,
) -> orrery_ext_provider_fixture::FixtureProvider {
    let fragment = serde_json::to_string(&input.to_string()).unwrap();
    write_stream(
        dir,
        name,
        &[
            r#"{"t":"started","id":"msg_call"}"#,
            &format!(
                r#"{{"t":"tool-use-start","call":"0192f3a0-0000-7000-8000-0000000000c1","name":"{tool}"}}"#
            ),
            &format!(
                r#"{{"t":"tool-use-delta","call":"0192f3a0-0000-7000-8000-0000000000c1","json_fragment":{fragment}}}"#
            ),
            r#"{"t":"tool-use-end","call":"0192f3a0-0000-7000-8000-0000000000c1"}"#,
            r#"{"t":"done","stop":"tool-use"}"#,
        ],
    )
}

async fn until_done(agents: &Agents, id: &str) {
    let started = std::time::Instant::now();
    while !matches!(
        agents.get(id).map(|a| a.status),
        Some(AgentStatus::Idle | AgentStatus::Stopped { .. })
    ) {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{id} never finished"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn wait_one(t: &Tree, id: &str, check_in: Option<Duration>) -> (Woke, AgentOutcome) {
    let report = tokio::time::timeout(
        Duration::from_secs(20),
        t.agents.wait_for(
            MAIN,
            &[id.to_owned()],
            true,
            Some(Duration::from_secs(20)),
            check_in,
        ),
    )
    .await
    .expect("the wait ends")
    .expect("an outcome, not an error");
    assert_eq!(report.agents.len(), 1, "one outcome per child");
    (report.woke, report.agents[0].clone())
}

/// `agent_done`: the waiter receives the summary, and the report queued for
/// it is withdrawn — main's queue is empty, nothing is delivered twice.
#[tokio::test]
async fn a_report_reaches_the_wait_once_and_leaves_the_queue() {
    let dir = tempfile::tempdir().unwrap();
    let done = calling(
        dir.path(),
        "done.jsonl",
        "agent_done",
        &serde_json::json!({ "summary": "AppData, .cargo, scoop" }),
    );
    let t = tree(Passes::of(vec![done, fixture("text-turn.jsonl")])).await;
    let _hold = t.inbox.hold("the test is main");
    let id = t
        .agents
        .spawn(MAIN, spec("find the top 3 dirs"))
        .await
        .unwrap();
    until_done(&t.agents, &id).await;
    // Main is busy (the test holds its run): the report joins it, at its
    // next step (decision 0032 §1).
    assert_eq!(
        t.inbox.pending(),
        (1, 0),
        "the report was sent to main's run first"
    );

    let (woke, o) = wait_one(&t, &id, None).await;
    assert_eq!(woke, Woke::Done);
    assert_eq!(o.outcome, OutcomeKind::Report, "{o:?}");
    assert_eq!(o.report.as_deref(), Some("AppData, .cargo, scoop"));
    assert_eq!(
        t.inbox.pending(),
        (0, 0),
        "handed over by the wait: not delivered again"
    );

    // A second wait gets the same outcome, and still nothing is queued.
    let (_, again) = wait_one(&t, &id, None).await;
    assert_eq!(again.report, o.report);
    assert_eq!(t.inbox.pending(), (0, 0));
}

/// A wait that is already going when the child reports gets it too, and the
/// queue stays empty.
#[tokio::test]
async fn a_report_during_the_wait_is_not_queued_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let done = calling(
        dir.path(),
        "done.jsonl",
        "agent_done",
        &serde_json::json!({ "summary": "done" }),
    );
    let t = tree(Passes::of(vec![done, fixture("text-turn.jsonl")])).await;
    let _hold = t.inbox.hold("the test is main");
    let id = t.agents.spawn(MAIN, spec("go")).await.unwrap();
    let (_, o) = wait_one(&t, &id, None).await;
    assert_eq!(o.outcome, OutcomeKind::Report, "{o:?}");
    assert_eq!(t.inbox.pending(), (0, 0));
}

/// `agent_fail`: why, and what it found.
#[tokio::test]
async fn a_failure_says_why_and_what_it_found() {
    let dir = tempfile::tempdir().unwrap();
    let fail = calling(
        dir.path(),
        "fail.jsonl",
        "agent_fail",
        &serde_json::json!({ "reason": "du is not on Windows" }),
    );
    let t = tree(Passes::of(vec![fail, fixture("text-turn.jsonl")])).await;
    let _hold = t.inbox.hold("the test is main");
    let id = t.agents.spawn(MAIN, spec("go")).await.unwrap();
    let (_, o) = wait_one(&t, &id, None).await;
    assert_eq!(o.outcome, OutcomeKind::Failed, "{o:?}");
    assert_eq!(o.why.as_deref(), Some("du is not on Windows"));
    assert!(
        o.steps.as_deref().is_some_and(|s| s.contains("agent_fail")),
        "{o:?}"
    );
}

/// A budget stop: which budget, and what it found so far — its last
/// message and a line over its steps — not only `out of budget`.
#[tokio::test]
async fn a_budget_stop_carries_what_it_found_so_far() {
    let t = tree(Passes::repeating(fixture("tool-call.jsonl"))).await;
    let _hold = t.inbox.hold("the test is main");
    let id = t
        .agents
        .spawn(
            MAIN,
            SpawnSpec {
                call_cap: SpawnCap {
                    max_turns: Some(2),
                    ..SpawnCap::default()
                },
                ..spec("look at the manifest, forever")
            },
        )
        .await
        .unwrap();
    let (woke, o) = wait_one(&t, &id, None).await;
    assert_eq!(woke, Woke::Done);
    assert_eq!(o.outcome, OutcomeKind::BudgetStop, "{o:?}");
    assert_eq!(
        o.why.as_deref(),
        Some("2 turns (set by the spawn call)"),
        "names the level (decision 0029)"
    );
    assert_eq!(
        o.found_so_far.as_deref(),
        Some("Let me look at the manifest.")
    );
    let steps = o.steps.clone().unwrap();
    assert!(steps.starts_with("2 turns · builtin.read ×"), "{steps}");
    assert!(
        o.body()
            .contains("found so far: Let me look at the manifest."),
        "{}",
        o.body()
    );
    assert_eq!(t.inbox.pending(), (0, 0), "not queued after the wait");
}

/// Cancelled: who stopped it, and what it found so far.
#[tokio::test]
async fn a_cancel_says_who_and_what_it_found() {
    let t = tree(Passes::repeating(fixture("never-ends.jsonl"))).await;
    let _hold = t.inbox.hold("the test is main");
    let id = t.agents.spawn(MAIN, spec("never finish")).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(t.agents.cancel_by(&id, Some("the person")));
    let (_, o) = wait_one(&t, &id, None).await;
    assert_eq!(o.outcome, OutcomeKind::Cancelled, "{o:?}");
    assert_eq!(o.why.as_deref(), Some("the person"));
    assert!(o.found_so_far.is_some(), "{o:?}");
}

/// The check-in: a wait on a child still working returns at the interval
/// with where it is, and the producer decides what next.
#[tokio::test]
async fn a_check_in_wakes_the_producer_with_a_digest() {
    let t = tree(Passes::repeating(fixture("never-ends.jsonl"))).await;
    let _hold = t.inbox.hold("the test is main");
    let id = t
        .agents
        .spawn(
            MAIN,
            SpawnSpec {
                check_in: Some(Duration::from_millis(300)),
                ..spec("never finish")
            },
        )
        .await
        .unwrap();
    let started = std::time::Instant::now();
    let (woke, o) = wait_one(&t, &id, None).await;
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the spawn's check-in, not the default 300 s"
    );
    assert_eq!(woke, Woke::CheckIn);
    assert_eq!(o.outcome, OutcomeKind::Running, "{o:?}");
    assert!(o.steps.is_some() && o.since_secs.is_some(), "{o:?}");

    // The call's own check-in wins over the spawn's.
    let started = std::time::Instant::now();
    let (woke, _) = wait_one(&t, &id, Some(Duration::from_millis(50))).await;
    assert_eq!(woke, Woke::CheckIn);
    assert!(started.elapsed() < Duration::from_millis(290));
    t.agents.cancel(&id);
}

/// Blocked: on what, since when.
#[tokio::test]
async fn a_blocked_child_says_on_what() {
    let t = tree(Passes::repeating(fixture("never-ends.jsonl"))).await;
    let _hold = t.inbox.hold("the test is main");
    let id = t.agents.spawn(MAIN, spec("never finish")).await.unwrap();
    // Someone holds main's lock; the child waits for it.
    let _held = t.agents.try_lock("person", MAIN).expect("free");
    let waiter = {
        let (agents, id) = (Arc::clone(&t.agents), id.clone());
        tokio::spawn(async move {
            agents
                .lock(&id, MAIN, Some(Duration::from_secs(20)))
                .await
                .map(drop)
        })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    let (woke, o) = wait_one(&t, &id, Some(Duration::from_millis(200))).await;
    assert_eq!(woke, Woke::CheckIn);
    assert_eq!(o.outcome, OutcomeKind::Blocked, "{o:?}");
    assert_eq!(o.why.as_deref(), Some("waiting on person (lock)"));
    assert!(o.since_secs.is_some());
    waiter.abort();
    t.agents.cancel(&id);
}

/// `agent_inspect`: state, steps, turns; `thread` adds its thread.
#[tokio::test]
async fn inspect_shows_where_an_agent_is_and_its_thread() {
    let t = tree(Passes::repeating(fixture("tool-call.jsonl"))).await;
    let _hold = t.inbox.hold("the test is main");
    let id = t
        .agents
        .spawn(
            MAIN,
            SpawnSpec {
                call_cap: SpawnCap {
                    max_turns: Some(2),
                    ..SpawnCap::default()
                },
                ..spec("look at the manifest")
            },
        )
        .await
        .unwrap();
    until_done(&t.agents, &id).await;
    let i = t.agents.inspect(&id, false).await.unwrap();
    assert_eq!(i.state, "stopped");
    assert_eq!(i.turns, 2);
    assert_eq!(i.outcome.outcome, OutcomeKind::BudgetStop);
    assert!(!i.last_steps.is_empty() && i.thread.is_none(), "{i:?}");
    let i = t.agents.inspect(&id, true).await.unwrap();
    let thread = i.thread.unwrap();
    assert!(thread.contains("user: look at the manifest"), "{thread}");
    assert!(
        thread.contains("assistant: Let me look at the manifest."),
        "{thread}"
    );
    assert!(
        t.agents
            .inspect("nobody", false)
            .await
            .unwrap_err()
            .contains("there are: main")
    );
}
