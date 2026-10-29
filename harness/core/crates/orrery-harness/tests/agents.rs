//! Plan 27, step 3: the agent tree in core — narrowing on spawn, a parent kept
//! open while a child works, messages through availability, locks and a
//! router, waits that end, cascading cancel (decisions 0008, 0009, 0011;
//! invariant 13).

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Passes, Rig, TestHost, fixture, registry};
use orrery_agents::{
    AgentLimits, AgentTools, Agents, MAIN, MessageError, SiblingsViaParent, SpawnError, SpawnSpec,
    WaitError, WithAgentTools,
};
use orrery_kernel::{Inbox, Kernel, KernelConfig, TurnInput};
use orrery_proto::{
    AgentStatus, Availability, ExtId, Layer, MessageMode, RunStop, ToolRef, UserInput,
};
use orrery_session::{NewTurn, TurnKind};
use tokio_util::sync::CancellationToken;

struct Tree {
    rig: Rig,
    kernel: Arc<Kernel>,
    agents: Arc<Agents>,
    tools: Arc<AgentTools>,
    registry: Arc<orrery_tools::Registry>,
    inbox: Arc<Inbox>,
    cancel: CancellationToken,
}

/// A run with a main agent and the tree around it, over the fixture model.
async fn tree(limits: AgentLimits, stream: &str) -> Tree {
    let rig = Rig::open().await;
    // The main branch needs a row to fork children from.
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
    let registry = Arc::new(reg);
    let kernel = Arc::new(Kernel::new(
        rig.store.clone(),
        Passes::repeating(fixture(stream)),
        registry.clone(),
        KernelConfig::default(),
    ));
    let agents = Agents::new(kernel.clone(), rig.store.clone(), limits);
    tools.attach(&agents);
    let inbox = Arc::new(Inbox::new());
    let cancel = CancellationToken::new();
    agents.begin_run(rig.session, rig.scope(), inbox.clone(), cancel.clone());
    Tree {
        rig,
        kernel,
        agents,
        tools,
        registry,
        inbox,
        cancel,
    }
}

fn spec(task: &str) -> SpawnSpec {
    SpawnSpec {
        task: task.to_owned(),
        ..SpawnSpec::default()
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

/// A child runs its task on its own branch. Main's run does not wait for it
/// (decision 0032 §1): it completes, and the child's report — joining that
/// run if it was still going, else queued for main's next run, there being
/// no host waker here — reaches main.
#[tokio::test]
async fn a_child_runs_on_its_own_and_its_report_reaches_main() {
    let t = tree(AgentLimits::default(), "text-turn.jsonl").await;
    let hold = t.inbox.hold("the test spawns first");
    let kernel = t.kernel.clone();
    let lease = t.rig.lease().await;
    let first = TurnInput::new(t.rig.session, UserInput::text("split it"), t.rig.scope());
    let (inbox, cancel) = (t.inbox.clone(), t.cancel.clone());
    let main = tokio::spawn(async move { kernel.run(lease, first, inbox, cancel).await });

    let id = t
        .agents
        .spawn(MAIN, spec("count the crates"))
        .await
        .expect("spawned");
    assert_eq!(id, "sub-1");
    drop(hold);
    let stop = tokio::time::timeout(Duration::from_secs(10), main)
        .await
        .expect("main's run ends without waiting for the child")
        .unwrap()
        .unwrap();
    assert!(matches!(stop, RunStop::Completed { .. }), "{stop:?}");
    t.agents.end_main_run(&t.inbox);
    idle(&t.agents, &id).await;

    // Main's next run: the report, if it was not read already, is its queued input.
    let inbox = Arc::new(Inbox::new());
    let cancel = CancellationToken::new();
    t.agents
        .begin_run(t.rig.session, t.rig.scope(), inbox.clone(), cancel.clone());
    let lease = t.rig.lease().await;
    let next = TurnInput::new(t.rig.session, UserInput::text("go on"), t.rig.scope());
    let stop = tokio::time::timeout(
        Duration::from_secs(10),
        t.kernel.run(lease, next, inbox.clone(), cancel),
    )
    .await
    .expect("the next run ends")
    .unwrap();
    assert!(matches!(stop, RunStop::Completed { .. }), "{stop:?}");
    let child = orrery_agents::branch_of(&t.agents, &id).unwrap();
    let info = t.agents.get(&id).unwrap();
    t.agents.end_main_run(&inbox);
    assert!(
        !t.agents.in_run(),
        "nothing works and nothing is on its way: the tree ended"
    );

    let main_text = t.rig.materialised().await;
    assert!(
        main_text.contains("[sub-1 finished · completed]"),
        "{main_text}"
    );
    let rows = t.rig.sqlite.reader().turns_on(child).await.unwrap();
    assert!(
        rows.iter().any(
            |r| matches!(&r.kind, TurnKind::User { input, .. } if input.text == "count the crates")
        ),
        "the task is the first row of the child's own branch"
    );
    assert_eq!(info.parent.as_deref(), Some(MAIN));
    assert_eq!(info.depth, 1);
}

/// Invariant 13: limits and tools narrow; a request that would widen is
/// refused, naming what it asked for.
#[tokio::test]
async fn a_spawn_can_only_narrow() {
    let limits = AgentLimits {
        max_depth: 1,
        max_children: 1,
        ..AgentLimits::default()
    };
    let t = tree(limits, "text-turn.jsonl").await;
    let _hold = t.inbox.hold("keep the run");
    let first = t.agents.spawn(MAIN, spec("a")).await.unwrap();
    match t.agents.spawn(MAIN, spec("b")).await {
        Err(SpawnError::LimitExceeded { key, asked, limit }) => {
            assert_eq!(key, "tree.maxChildren");
            assert_eq!((asked, limit), (2, 1));
        }
        other => panic!("a second child is over the cap: {other:?}"),
    }
    match t.agents.spawn(&first, spec("grandchild")).await {
        Err(SpawnError::LimitExceeded { key, .. }) => assert_eq!(key, "tree.maxDepth"),
        other => panic!("depth 1 means no grandchildren: {other:?}"),
    }
    // Tools: the main agent sees `*`; a child asking for `*` is fine, but a
    // grandchild of a child that sees only `builtin.*` cannot ask for `git.*`.
    let t = tree(AgentLimits::default(), "text-turn.jsonl").await;
    let _hold = t.inbox.hold("keep the run");
    let narrow = t
        .agents
        .spawn(
            MAIN,
            SpawnSpec {
                tools: Some(vec!["builtin.*".to_owned()]),
                ..spec("read only")
            },
        )
        .await
        .unwrap();
    match t
        .agents
        .spawn(
            &narrow,
            SpawnSpec {
                tools: Some(vec!["git.push".to_owned()]),
                ..spec("push")
            },
        )
        .await
    {
        Err(SpawnError::Widens(what)) => assert!(what.contains("git.push"), "{what}"),
        other => panic!("a child cannot see more than its parent: {other:?}"),
    }
}

/// Availability: a steer to a focused agent is queued; a closed agent takes
/// messages only from its parent (or the person); a lock holder may steer.
#[tokio::test]
async fn availability_and_locks_decide_how_a_message_lands() {
    let t = tree(AgentLimits::default(), "text-turn.jsonl").await;
    let _hold = t.inbox.hold("keep the run");
    let a = t.agents.spawn(MAIN, spec("a")).await.unwrap();
    let b = t.agents.spawn(MAIN, spec("b")).await.unwrap();
    idle(&t.agents, &a).await;
    idle(&t.agents, &b).await;

    t.agents.set_availability(&b, Availability::Focused);
    let d = t
        .agents
        .send(&a, &b, "look at auth.rs", MessageMode::Steer)
        .unwrap();
    assert_eq!(d.mode, MessageMode::Queue, "focused: the steer is queued");
    assert!(!d.as_asked);

    t.agents.set_availability(&b, Availability::Closed);
    match t.agents.send(&a, &b, "hello", MessageMode::Queue) {
        Err(MessageError::Rejected(why)) => assert!(why.contains("closed"), "{why}"),
        other => panic!("a sibling cannot reach a closed agent: {other:?}"),
    }
    assert!(
        t.agents
            .send(MAIN, &b, "parent speaking", MessageMode::Queue)
            .is_ok()
    );
    assert!(
        t.agents
            .send("person", &b, "person speaking", MessageMode::Queue)
            .is_ok()
    );

    t.agents.set_availability(&b, Availability::Focused);
    let lock = t.agents.try_lock(&a, &b).expect("free");
    let d = t.agents.send(&a, &b, "now", MessageMode::Steer).unwrap();
    assert!(d.as_asked, "the lock holder steers a focused agent");
    assert_eq!(
        t.agents.get(&b).unwrap().locked_by.as_deref(),
        Some(a.as_str())
    );
    drop(lock);
    assert_eq!(t.agents.get(&b).unwrap().locked_by, None);
}

/// A lock is first come, first served; a waiter gets it when it is dropped.
#[tokio::test]
async fn a_lock_is_handed_on_in_order() {
    let t = tree(AgentLimits::default(), "text-turn.jsonl").await;
    let _hold = t.inbox.hold("keep the run");
    let a = t.agents.spawn(MAIN, spec("a")).await.unwrap();
    let b = t.agents.spawn(MAIN, spec("b")).await.unwrap();
    let first = t.agents.lock(MAIN, &a, None).await.unwrap();
    let agents = t.agents.clone();
    let (bb, aa) = (b.clone(), a.clone());
    let waiter =
        tokio::spawn(async move { agents.lock(&bb, &aa, Some(Duration::from_secs(5))).await });
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(t.agents.get(&a).unwrap().locked_by.as_deref(), Some(MAIN));
    drop(first);
    let second = waiter.await.unwrap().expect("handed on");
    assert_eq!(
        t.agents.get(&a).unwrap().locked_by.as_deref(),
        Some(b.as_str())
    );
    drop(second);
}

/// A cycle of waits fails every wait in it, naming the cycle, instead of
/// hanging the run.
#[tokio::test]
async fn a_cycle_of_asks_is_a_deadlock_both_sides_hear_about() {
    let t = tree(AgentLimits::default(), "text-turn.jsonl").await;
    let _hold = t.inbox.hold("keep the run");
    let a = t.agents.spawn(MAIN, spec("a")).await.unwrap();
    let b = t.agents.spawn(MAIN, spec("b")).await.unwrap();
    idle(&t.agents, &a).await;
    idle(&t.agents, &b).await;
    let agents = t.agents.clone();
    let (aa, bb) = (a.clone(), b.clone());
    let first = tokio::spawn(async move {
        agents
            .ask(
                &aa,
                &bb,
                "what do you touch?",
                Some(Duration::from_secs(10)),
            )
            .await
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(matches!(
        t.agents.get(&a).unwrap().status,
        AgentStatus::Waiting { .. }
    ));
    let second = t
        .agents
        .ask(&b, &a, "and you?", Some(Duration::from_secs(10)))
        .await;
    match second {
        Err(WaitError::Deadlock(cycle)) => {
            assert!(cycle.contains(&a) && cycle.contains(&b), "{cycle:?}");
        }
        other => panic!("the closing wait fails: {other:?}"),
    }
    match tokio::time::timeout(Duration::from_secs(5), first).await {
        Ok(Ok(Err(WaitError::Deadlock(_)))) => {}
        other => panic!("the other wait on the cycle fails too: {other:?}"),
    }
}

/// `ask` suspends the asker until the answer comes back through `reply`.
#[tokio::test]
async fn an_ask_is_answered_by_a_reply() {
    let t = tree(AgentLimits::default(), "text-turn.jsonl").await;
    let _hold = t.inbox.hold("keep the run");
    let a = t.agents.spawn(MAIN, spec("a")).await.unwrap();
    idle(&t.agents, &a).await;
    let agents = t.agents.clone();
    let aa = a.clone();
    let asked = tokio::spawn(async move { agents.ask(MAIN, &aa, "which files?", None).await });
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(t.agents.reply(&a, 1, "src/auth.rs").unwrap(), MAIN);
    let answer = asked.await.unwrap().unwrap();
    assert!(
        answer.contains("src/auth.rs") && answer.contains(&a),
        "{answer}"
    );
}

/// A router is the user's delegation algorithm: here, siblings go through the
/// parent.
#[tokio::test]
async fn a_router_redirects_a_sibling_message_to_the_parent() {
    let t = tree(AgentLimits::default(), "text-turn.jsonl").await;
    let _hold = t.inbox.hold("keep the run");
    t.agents.set_router(Arc::new(SiblingsViaParent));
    let a = t.agents.spawn(MAIN, spec("a")).await.unwrap();
    let b = t.agents.spawn(MAIN, spec("b")).await.unwrap();
    let d = t
        .agents
        .send(&a, &b, "your part overlaps mine", MessageMode::Queue)
        .unwrap();
    assert_eq!(d.to, MAIN);
}

/// Claims refuse a clash before the second edit, naming the holder; they die
/// with the run that took them.
#[tokio::test]
async fn a_claim_names_its_holder() {
    let t = tree(AgentLimits::default(), "text-turn.jsonl").await;
    let _hold = t.inbox.hold("keep the run");
    let a = t.agents.spawn(MAIN, spec("a")).await.unwrap();
    idle(&t.agents, &a).await;
    t.agents.claim(MAIN, "file:src/auth.rs").unwrap();
    assert_eq!(
        t.agents.claim(&a, "file:src/auth.rs").unwrap_err(),
        MAIN,
        "refused, naming who has it"
    );
    assert!(t.agents.release(MAIN, "file:src/auth.rs"));
    t.agents.claim(&a, "file:src/auth.rs").unwrap();
}

/// Cancelling an agent cancels its subtree.
#[tokio::test]
async fn cancelling_a_parent_cancels_its_children() {
    let t = tree(AgentLimits::default(), "never-ends.jsonl").await;
    let _hold = t.inbox.hold("keep the run");
    let a = t.agents.spawn(MAIN, spec("long")).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(t.agents.is_busy(&a));
    t.cancel.cancel();
    let started = std::time::Instant::now();
    while !matches!(
        t.agents.get(&a).map(|i| i.status),
        Some(AgentStatus::Stopped { .. })
    ) {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the child outlived its parent"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// A tool that cannot apply is not offered: alone, the main agent sees no
/// agent tools; with a child it sees messaging but not `report`; the child
/// sees `report` and `agent_done`.
#[tokio::test]
async fn the_internal_tools_are_offered_only_where_they_apply() {
    let t = tree(AgentLimits::default(), "text-turn.jsonl").await;
    let _hold = t.inbox.hold("keep the run");
    let names = |scope: &orrery_proto::AgentScope| -> Vec<String> {
        t.registry
            .visible(scope)
            .into_iter()
            .map(|d| d.name)
            .filter(|n| AgentTools::reference().iter().any(|(r, _)| r == n))
            .collect()
    };
    assert!(names(&t.rig.scope()).is_empty(), "alone: none");
    let a = t.agents.spawn(MAIN, spec("a")).await.unwrap();
    let main = names(&t.rig.scope());
    assert!(main.contains(&"send_message".to_owned()), "{main:?}");
    assert!(!main.contains(&"report".to_owned()), "{main:?}");
    let child_scope = orrery_proto::AgentScope {
        agent: a.clone(),
        ..t.rig.scope()
    };
    let child = names(&child_scope);
    assert!(
        child.contains(&"report".to_owned()) && child.contains(&"agent_done".to_owned()),
        "{child:?}"
    );
    let r = ToolRef {
        ext: ExtId::new("agent").unwrap(),
        name: "report".into(),
    };
    assert!(!t.tools.offered(&t.rig.scope(), &r));
}

fn call_ctx(agent: &str, t: &Tree) -> orrery_tools::CallCtx {
    orrery_tools::CallCtx::new(
        orrery_proto::CallId::new(),
        orrery_proto::Subject::SubAgent(agent.to_owned()),
        orrery_proto::AgentScope {
            agent: agent.to_owned(),
            ..t.rig.scope()
        },
        orrery_tools::ToolBudget::new(30_000, 1 << 20),
    )
}

async fn tool(
    t: &Tree,
    agent: &str,
    name: &str,
    input: serde_json::Value,
) -> orrery_proto::Outcome {
    let r = ToolRef {
        ext: ExtId::new("agent").unwrap(),
        name: name.to_owned(),
    };
    t.registry
        .dispatch(&r, input, call_ctx(agent, t))
        .await
        .unwrap()
}

fn said(o: &orrery_proto::Outcome) -> String {
    match o {
        orrery_proto::Outcome::Ok { value, .. } => {
            value.clone().map(|v| v.to_string()).unwrap_or_default()
        }
        other => format!("{other:?}"),
    }
}

/// Every internal tool, called the way the kernel calls it: through the
/// registry's one dispatch, as a given agent.
#[tokio::test]
async fn each_internal_tool_does_what_it_says() {
    let t = tree(AgentLimits::default(), "text-turn.jsonl").await;
    let _hold = t.inbox.hold("keep the run");
    let a = t.agents.spawn(MAIN, spec("a")).await.unwrap();
    let b = t.agents.spawn(MAIN, spec("b")).await.unwrap();
    idle(&t.agents, &a).await;
    idle(&t.agents, &b).await;

    let listed = tool(&t, &a, "list_agents", serde_json::json!({})).await;
    assert!(said(&listed).contains(&b), "{}", said(&listed));

    let o = tool(
        &t,
        &a,
        "send_message",
        serde_json::json!({ "to": b, "message": "hi", "mode": "queue" }),
    )
    .await;
    assert!(said(&o).contains("delivered"), "{}", said(&o));
    let o = tool(
        &t,
        &a,
        "send_message",
        serde_json::json!({ "to": b, "message": "hi", "mode": "shout" }),
    )
    .await;
    assert!(
        format!("{o:?}").contains("steer") && format!("{o:?}").contains("inject"),
        "a bad mode names the choices: {o:?}"
    );
    let o = tool(
        &t,
        &a,
        "send_message",
        serde_json::json!({ "message": "hi" }),
    )
    .await;
    assert!(
        format!("{o:?}").contains("to"),
        "a missing field is named: {o:?}"
    );

    let o = tool(
        &t,
        &a,
        "report",
        serde_json::json!({ "message": "half done" }),
    )
    .await;
    assert!(said(&o).contains(MAIN), "{}", said(&o));
    let o = tool(&t, MAIN, "report", serde_json::json!({ "message": "?" })).await;
    assert!(format!("{o:?}").contains("no creator"), "{o:?}");

    let o = tool(
        &t,
        &b,
        "set_availability",
        serde_json::json!({ "availability": "focused" }),
    )
    .await;
    assert_eq!(said(&o), "\"ok\"");
    assert_eq!(
        t.agents.get(&b).unwrap().availability,
        Availability::Focused
    );

    let o = tool(&t, &a, "claim", serde_json::json!({ "resource": "file:x" })).await;
    assert!(said(&o).contains("yours"));
    let o = tool(&t, &b, "claim", serde_json::json!({ "resource": "file:x" })).await;
    assert!(
        format!("{o:?}").contains(&format!("claimed by {a}")),
        "{o:?}"
    );
    let o = tool(
        &t,
        &a,
        "release",
        serde_json::json!({ "resource": "file:x" }),
    )
    .await;
    assert!(said(&o).contains("released"));

    let o = tool(
        &t,
        &a,
        "escalate",
        serde_json::json!({ "question": "which db?" }),
    )
    .await;
    assert!(
        said(&o).contains(MAIN),
        "escalate goes to the main agent: {}",
        said(&o)
    );

    let o = tool(
        &t,
        &a,
        "wait_for",
        serde_json::json!({ "agents": [b], "timeout_s": 5 }),
    )
    .await;
    assert!(
        said(&o).contains(r#""outcome":"report""#),
        "one outcome per agent (decision 0030): {}",
        said(&o)
    );

    let o = tool(&t, &a, "agent_inspect", serde_json::json!({ "id": b })).await;
    assert!(said(&o).contains(r#""state":"idle""#), "{}", said(&o));
    let o = tool(
        &t,
        &a,
        "agent_inspect",
        serde_json::json!({ "id": "nobody" }),
    )
    .await;
    assert!(
        format!("{o:?}").contains("there are"),
        "names the agents there are: {o:?}"
    );

    // ask / reply: the asker is suspended until the answer arrives.
    let asking = {
        let t2 = (t.registry.clone(), call_ctx(&a, &t), b.clone());
        tokio::spawn(async move {
            let r = ToolRef {
                ext: ExtId::new("agent").unwrap(),
                name: "ask".to_owned(),
            };
            t2.0.dispatch(
                &r,
                serde_json::json!({ "to": t2.2, "question": "ready?", "timeout_s": 5 }),
                t2.1,
            )
            .await
            .unwrap()
        })
    };
    tokio::time::sleep(Duration::from_millis(50)).await;
    let o = tool(
        &t,
        &b,
        "reply",
        serde_json::json!({ "id": 1, "answer": "yes" }),
    )
    .await;
    assert!(said(&o).contains(&a), "{}", said(&o));
    let answered = asking.await.unwrap();
    assert!(said(&answered).contains("yes"), "{}", said(&answered));

    let o = tool(
        &t,
        &a,
        "agent_done",
        serde_json::json!({ "summary": "all green" }),
    )
    .await;
    assert!(said(&o).contains("end your turn"));
    let o = tool(&t, &a, "agent_fail", serde_json::json!({})).await;
    assert!(format!("{o:?}").contains("reason"), "{o:?}");
}
