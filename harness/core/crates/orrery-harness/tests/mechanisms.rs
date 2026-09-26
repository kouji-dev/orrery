//! Plan 29: the mechanisms of multi-agent work are core's, whatever shape an
//! extension gives them (decision 0014) — joining an agent, the watchdog,
//! the event bus, closing gracefully or by force.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::{Passes, Rig, TestHost, fixture, registry};
use orrery_agents::{AgentEvent, AgentLimits, AgentTools, Agents, MAIN, SpawnSpec, Timing, WithAgentTools};
use orrery_ext_api::events::{EventKind, Received};
use orrery_ext_api::lifecycle::{AgentLifecycle, Close};
use orrery_ext_api::offer::{ExtCtx, SpawnRequest};
use orrery_harness::{Harness, ResolvedConfig};
use orrery_kernel::{Inbox, Kernel, KernelConfig};
use orrery_proto::{AgentStatus, ExtId, Layer, UserInput};
use orrery_session::{NewTurn, TurnKind};
use tokio_util::sync::CancellationToken;

struct Tree {
    rig: Rig,
    agents: Arc<Agents>,
    inbox: Arc<Inbox>,
    cancel: CancellationToken,
}

async fn tree(stream: &str, timing: Timing) -> Tree {
    let rig = Rig::open().await;
    {
        let lease = rig.lease().await;
        rig.store
            .append(&lease, NewTurn::new(TurnKind::User { input: UserInput::text("start") }))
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
        Passes::repeating(fixture(stream)),
        Arc::new(reg),
        KernelConfig::default(),
    ));
    let agents = Agents::with_timing(kernel, rig.store.clone(), AgentLimits::default(), timing);
    tools.attach(&agents);
    let inbox = Arc::new(Inbox::new());
    let cancel = CancellationToken::new();
    agents.begin_run(rig.session, rig.scope(), inbox.clone(), cancel.clone());
    Tree { rig, agents, inbox, cancel }
}

fn spec(task: &str) -> SpawnSpec {
    SpawnSpec {
        task: task.to_owned(),
        ..SpawnSpec::default()
    }
}

/// Decision 0014 §3: a shape extension can wait for one agent and take its
/// report — the report is the joiner's, not queued to the creator.
#[tokio::test]
async fn joining_an_agent_takes_its_report_instead_of_its_creator() {
    let t = tree("text-turn.jsonl", Timing::default()).await;
    let id = t.agents.spawn(MAIN, spec("count the crates")).await.unwrap();
    let report = tokio::time::timeout(Duration::from_secs(10), t.agents.join(&id))
        .await
        .expect("it ends")
        .expect("a report");
    assert!(report.starts_with("[sub-1 finished · completed]"), "{report}");
    assert_eq!(t.inbox.pending(), (0, 0), "nothing was queued to the creator");
    assert!(t.agents.join("nobody").await.is_err(), "no such agent");
    drop(t.rig);
}

/// Decision 0014 §2, the watchdog: a run where every agent waits on an agent
/// that is done — nothing left to wake anyone — is stopped, naming the waits.
#[tokio::test]
async fn a_run_where_nothing_can_make_progress_is_stopped_naming_the_waits() {
    let timing = Timing {
        progress: Duration::from_millis(40),
        ..Timing::default()
    };
    let t = tree("text-turn.jsonl", timing).await;
    let helper = t.agents.spawn(MAIN, spec("count the crates")).await.unwrap();
    // It finishes without ever answering: the main agent's ask can only end
    // by its own ten-minute timeout — or the watchdog.
    let waited = std::time::Instant::now();
    while !matches!(t.agents.get(&helper).map(|a| a.status), Some(AgentStatus::Idle)) {
        assert!(waited.elapsed() < Duration::from_secs(10), "{:?}", t.agents.get(&helper));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let asked = {
        let agents = t.agents.clone();
        let helper = helper.clone();
        tokio::spawn(async move { agents.ask(MAIN, &helper, "and then?", None).await })
    };
    tokio::time::timeout(Duration::from_secs(10), t.cancel.cancelled())
        .await
        .expect("the watchdog stopped the run");
    let waits = t.agents.log().into_iter().find_map(|e| match e {
        AgentEvent::NoProgress { waits } => Some(waits),
        _ => None,
    });
    let waits = waits.expect("the stop is logged");
    assert!(waits.iter().any(|w| w.contains("main waits on sub-1")), "{waits:?}");
    let asked = tokio::time::timeout(Duration::from_secs(5), asked)
        .await
        .expect("a stopped run ends its waits")
        .unwrap();
    assert!(matches!(asked, Err(orrery_agents::WaitError::Stopped)), "{asked:?}");
}

/// …and a run that is merely busy is left alone.
#[tokio::test]
async fn a_busy_run_is_left_alone() {
    let timing = Timing {
        progress: Duration::from_millis(20),
        ..Timing::default()
    };
    let t = tree("text-turn.jsonl", timing).await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(!t.cancel.is_cancelled(), "the main agent works: no stop");
}

fn stream(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../clients/conformance/streams").join(name)
}

/// A harness whose model never finishes, so agents stay busy until stopped.
fn busy_harness(dir: &Path, grace: Duration) -> Arc<Harness> {
    let mut config = ResolvedConfig::fixture(dir, vec![stream("never-ends.jsonl")]);
    config.timing = Timing {
        close_grace: grace,
        ..Timing::default()
    };
    Arc::new(Harness::build(config).expect("builds"))
}

/// The main run in the background, and one agent spawned as `ext`.
struct Working {
    cancel: CancellationToken,
    id: String,
    run: tokio::task::JoinHandle<()>,
}

impl Working {
    /// Stop the run and wait for it, so the harness is dropped here, not in
    /// its own runtime.
    fn stop(self, h: &Harness) {
        self.cancel.cancel();
        let _ = h.block_on(self.run);
    }
}

/// Starts the main run in the background and spawns one agent as `ext`.
fn with_working_agent(h: &Arc<Harness>, ext: &str) -> Working {
    let cancel = CancellationToken::new();
    let run = {
        let (run, harness) = (cancel.clone(), Arc::clone(h));
        h.handle().spawn(async move {
            let _ = harness.run(UserInput::text("split it"), run).await;
        })
    };
    let ctx = ExtCtx::new(h.offers().clone(), ext, serde_json::json!({}));
    let id = h.block_on(async {
        for _ in 0..200 {
            if !h.agents().list().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        ctx.agents_handle()
            .get()
            .expect("a tree")
            .spawn(MAIN, SpawnRequest { task: "work".into(), ..SpawnRequest::default() })
            .await
            .expect("spawned")
    });
    Working { cancel, id, run }
}

struct Lingers {
    forced: Arc<AtomicBool>,
}

#[async_trait::async_trait]
impl AgentLifecycle for Lingers {
    async fn on_close(&self, _reason: &str) -> Close {
        Close::Wait
    }
    fn on_force_close(&self) {
        self.forced.store(true, Ordering::SeqCst);
    }
}

/// Decision 0014 §6: an extension that asks to wind down gets the grace; one
/// that does not finish by then is forced, and its agents are cancelled.
#[test]
fn an_extension_that_lingers_is_forced_at_the_grace() {
    let dir = tempfile::tempdir().unwrap();
    let h = busy_harness(dir.path(), Duration::from_millis(200));
    let forced = Arc::new(AtomicBool::new(false));
    ExtCtx::new(h.offers().clone(), "lingers", serde_json::json!({}))
        .lifecycle(Arc::new(Lingers { forced: forced.clone() }))
        .unwrap()
        .keep();
    let w = with_working_agent(&h, "lingers");
    assert_eq!(h.agents().owner(&w.id).as_deref(), Some("lingers"), "recorded as the extension's");
    assert_eq!(h.agents_working(), 1);
    let started = std::time::Instant::now();
    let out = h.block_on(h.close_agents("cancelled", CancellationToken::new()));
    assert_eq!(out, ["lingers"]);
    assert!(started.elapsed() >= Duration::from_millis(180), "it had its grace");
    assert!(forced.load(Ordering::SeqCst), "told on_force_close");
    h.block_on(async {
        for _ in 0..200 {
            if h.agents_working() == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    });
    assert_eq!(h.agents_working(), 0, "none of its agents is alive");
    w.stop(&h);
}

/// A second Esc forces at once: no waiting for the grace.
#[test]
fn forcing_does_not_wait_for_the_grace() {
    let dir = tempfile::tempdir().unwrap();
    let h = busy_harness(dir.path(), Duration::from_secs(30));
    ExtCtx::new(h.offers().clone(), "lingers", serde_json::json!({}))
        .lifecycle(Arc::new(Lingers { forced: Arc::default() }))
        .unwrap()
        .keep();
    let w = with_working_agent(&h, "lingers");
    let force = CancellationToken::new();
    force.cancel();
    let started = std::time::Instant::now();
    let out = h.block_on(h.close_agents("cancelled", force));
    assert_eq!(out, ["lingers"]);
    assert!(started.elapsed() < Duration::from_secs(5), "forced at once");
    w.stop(&h);
}

/// Without a lifecycle, an extension's agents are cancelled at once: nothing
/// is forced, nothing waits.
#[test]
fn by_default_an_extension_s_agents_are_cancelled_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let h = busy_harness(dir.path(), Duration::from_secs(30));
    let w = with_working_agent(&h, "plain");
    let started = std::time::Instant::now();
    let out = h.block_on(h.close_agents("cancelled", CancellationToken::new()));
    assert!(out.is_empty(), "{out:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
    w.stop(&h);
}

/// Decision 0014 §5: an extension subscribes to the run's events by kind —
/// the spawn it made, with its owner, and the run starting.
#[test]
fn an_extension_subscribes_to_the_run_s_events_by_kind() {
    let dir = tempfile::tempdir().unwrap();
    let h = busy_harness(dir.path(), Duration::from_millis(100));
    let ctx = ExtCtx::new(h.offers().clone(), "watcher", serde_json::json!({}));
    let mut agents = ctx.events().subscribe(&[EventKind::Agent]);
    let mut runs = ctx.events().subscribe(&[EventKind::Run]);
    let w = with_working_agent(&h, "watcher");
    let spawned = h.block_on(async {
        loop {
            match tokio::time::timeout(Duration::from_secs(5), agents.next()).await {
                Ok(Some(Received::Event { event })) if event.what == "spawned" => return event,
                Ok(Some(_)) => {}
                other => panic!("no spawn event: {other:?}"),
            }
        }
    });
    assert_eq!(spawned.agent.as_deref(), Some(w.id.as_str()));
    assert_eq!(spawned.detail["owner"], "watcher");
    assert_eq!(spawned.detail["creator"], MAIN);
    match runs.try_next() {
        Some(Received::Event { event }) => assert_eq!(event.what, "started"),
        other => panic!("the run started first: {other:?}"),
    }
    w.stop(&h);
}

/// Decision 0014 §2: the wait-for graph covers asks and locks alike — a
/// cycle across both is refused before it forms, naming every agent in it.
#[tokio::test]
async fn a_cycle_across_asks_and_a_lock_is_refused_naming_it() {
    let t = tree("text-turn.jsonl", Timing::default()).await;
    let one = t.agents.spawn(MAIN, spec("one")).await.unwrap();
    let two = t.agents.spawn(MAIN, spec("two")).await.unwrap();
    let three = t.agents.spawn(MAIN, spec("three")).await.unwrap();
    // main holds three's lock.
    let _held = t.agents.try_lock(MAIN, &three).expect("free");
    let a = {
        let (agents, one) = (t.agents.clone(), one.clone());
        tokio::spawn(async move { agents.ask(MAIN, &one, "?", None).await })
    };
    tokio::time::sleep(Duration::from_millis(50)).await;
    let b = {
        let (agents, one, two) = (t.agents.clone(), one.clone(), two.clone());
        tokio::spawn(async move { agents.ask(&one, &two, "?", None).await })
    };
    tokio::time::sleep(Duration::from_millis(50)).await;
    // two now waits for three's lock, held by main, who waits on one, who
    // waits on two: a cycle.
    let got = t.agents.lock(&two, &three, Some(Duration::from_secs(5))).await;
    match got {
        Err(orrery_agents::WaitError::Deadlock(cycle)) => {
            for who in [MAIN, one.as_str(), two.as_str()] {
                assert!(cycle.iter().any(|c| c == who), "{who} is named: {cycle:?}");
            }
        }
        other => panic!("refused as a deadlock: {other:?}"),
    }
    t.cancel.cancel();
    let _ = tokio::time::timeout(Duration::from_secs(5), a).await;
    let _ = tokio::time::timeout(Duration::from_secs(5), b).await;
}

/// A first pass that maps `tasks` over the pool, `max_parallel` at once.
fn mapping(dir: &Path, tasks: &[&str], max_parallel: u32) -> PathBuf {
    let path = dir.join("map.jsonl");
    let input = serde_json::json!({ "tasks": tasks, "max_parallel": max_parallel });
    let fragment = serde_json::to_string(&input.to_string()).unwrap();
    std::fs::write(
        &path,
        format!(
            "{{\"t\":\"started\",\"id\":\"msg_map\"}}\n\
             {{\"t\":\"tool-use-start\",\"call\":\"0192f3a0-0000-7000-8000-0000000000e2\",\"name\":\"pool.map\"}}\n\
             {{\"t\":\"tool-use-delta\",\"call\":\"0192f3a0-0000-7000-8000-0000000000e2\",\"json_fragment\":{fragment}}}\n\
             {{\"t\":\"tool-use-end\",\"call\":\"0192f3a0-0000-7000-8000-0000000000e2\"}}\n\
             {{\"t\":\"done\",\"stop\":\"tool-use\"}}\n"
        ),
    )
    .unwrap();
    path
}

/// Plan 29 step 7, the proof: the pool extension, built only on the core
/// API, maps four tasks two at a time — never more than two agents busy —
/// and core's lineage records the caller as each one's creator.
#[test]
fn the_pool_never_runs_more_than_it_was_asked_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = ResolvedConfig::fixture(dir.path(), vec![mapping(dir.path(), &["a", "b", "c", "d"], 2), stream("text-turn.jsonl")]);
    config
        .extension_params
        .insert("pool".to_owned(), serde_json::json!({ "max_parallel": 2 }));
    let h = Harness::build(config).expect("builds");
    assert_eq!(
        h.registry().reserved_by("agent_done").map(ToString::to_string).as_deref(),
        Some("agent"),
        "core's agent tools are reserved in a built harness"
    );
    let mut agents = h.offers().bus().subscribe(&[EventKind::Agent]);
    let stop = h
        .block_on(h.run(UserInput::text("map it"), CancellationToken::new()))
        .unwrap();
    assert!(matches!(stop, orrery_proto::RunStop::Completed { .. }), "{stop:?}");
    let (mut busy, mut most, mut spawned) = (std::collections::BTreeSet::new(), 0, Vec::new());
    while let Some(r) = agents.try_next() {
        let Received::Event { event } = r else { panic!("lagged") };
        let id = event.agent.clone().unwrap_or_default();
        match event.what.as_str() {
            "spawned" => {
                assert_eq!(event.detail["creator"], MAIN, "the caller created it");
                assert_eq!(event.detail["owner"], "pool");
                spawned.push(id);
            }
            "changed" if event.detail["status"]["state"] == "busy" && id != MAIN => {
                busy.insert(id);
                most = most.max(busy.len());
            }
            "changed" if id != MAIN => {
                busy.remove(&id);
            }
            _ => {}
        }
    }
    assert_eq!(spawned, ["pool-1", "pool-2", "pool-3", "pool-4"]);
    assert!(most <= 2, "at most two at once, saw {most}");
    assert!(most >= 1);
}
