//! Plan 40 W3.2: the hooks of decisions 0078 and 0080-0084 asked of a process
//! extension over its supervisor, with `at` set; their deadlines and fail
//! modes; `limits.inFlight`; host-held timers. The guest is a raw JSON-RPC
//! peer over an in-memory pipe: no process, no SDK.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::context::{ContextEdit, ContextSectionDecl, ContextView};
use orrery_ext_api::facades::TimerFacade;
use orrery_ext_api::hooks::{
    ContextBuilderHandler, InterceptorHandler, MemoryHandler, ToolSelectorHandler,
};
use orrery_ext_api::intercept::{InterceptFilter, InterceptMode, InterceptRule};
use orrery_ext_api::offer::{DriverHandler, ExtRegistry};
use orrery_ext_api::wire::{self, CallAt, HookWire, OffersWire, TimerSetParams, VerdictWire};
use orrery_host_rpc::runtime::{self, Door, ExtLimits, RpcDriver, RpcInterceptor, RpcSelector};
use orrery_host_rpc::supervisor::{Activity, CallError, HostTimers, Running, Start};
use orrery_host_rpc::workflow::GuestCalls;
use orrery_host_rpc::{Supervisor, SupervisorConfig, in_memory_pair};
use orrery_jsonrpc::{Handler, NoHandler, Peer, RpcError};
use orrery_proto::{BranchId, ExtId, SessionId, TokenBudget, ToolDescriptor};
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

fn ext() -> ExtId {
    ExtId::new("hooky").unwrap()
}

fn at() -> CallAt {
    CallAt::new(SessionId::new(), BranchId::new(), "sub-1")
}

/// Answers every hook, echoing the agent it was told it runs for; `slow`
/// never answers; notifications are kept.
#[derive(Default)]
struct Guest {
    told: Mutex<Vec<(String, Value)>>,
}

#[async_trait]
impl Handler for Guest {
    async fn request(&self, method: &str, p: Value) -> Result<Value, RpcError> {
        let agent = p["at"]["agent"].clone();
        Ok(match method {
            wire::LOAD => json!({}),
            wire::INTERCEPTOR_RUN => {
                json!({ "verdict": { "t": "rewrite", "payload": { "agent": agent } } })
            }
            wire::CONTEXT_BUILD => json!({ "edits": [{ "t": "omit", "entries": [agent] }] }),
            wire::CONTEXT_SECTION => json!({ "text": agent }),
            wire::DRIVER_AFTER_TASK => {
                json!({ "next": { "text": format!("again {}", p["tasks"]) } })
            }
            wire::TOOLS_SELECT => json!({ "declared": [], "searchable": ["a.b"] }),
            wire::MEMORY_SAVE => {
                json!({ "id": format!("m-{}", p["text"].as_str().unwrap_or_default()) })
            }
            "slow" => std::future::pending().await,
            other => return Err(RpcError::method_not_found(other)),
        })
    }

    async fn notify(&self, method: &str, params: Value) {
        self.told.lock().push((method.to_owned(), params));
    }
}

struct Fixture {
    sup: Arc<Supervisor>,
    door: Door,
    guest: Arc<Guest>,
    starts: Arc<AtomicUsize>,
}

/// A supervisor whose every start pipes to `Guest`.
fn fixture() -> Fixture {
    let guest = Arc::new(Guest::default());
    let starts = Arc::new(AtomicUsize::new(0));
    let peers: Arc<Mutex<Vec<Peer>>> = Arc::default();
    let start: Start = {
        let (guest, starts) = (guest.clone(), starts.clone());
        Arc::new(move |activity: Arc<Activity>| {
            let (guest, starts, peers) = (guest.clone(), starts.clone(), peers.clone());
            Box::pin(async move {
                starts.fetch_add(1, Ordering::SeqCst);
                let (host, far) = in_memory_pair(activity.wrap(Arc::new(NoHandler)), guest);
                peers.lock().push(far);
                Ok(Running {
                    conn: Arc::new(host),
                    guest: None,
                    load: json!({}),
                    holds: None,
                    ended: None,
                })
            })
        })
    };
    let sup = Arc::new(Supervisor::spawn(
        ext(),
        start,
        SupervisorConfig {
            idle_after: None,
            ..SupervisorConfig::default()
        },
    ));
    let door = Door::new();
    door.open(&(sup.clone() as Arc<dyn GuestCalls>));
    Fixture {
        sup,
        door,
        guest,
        starts,
    }
}

/// A timer that holds the run.
fn held(after_ms: u64, tag: &str) -> TimerSetParams {
    let mut p = TimerSetParams::new(after_ms, tag);
    p.hold = true;
    p
}

fn interceptor(name: &str, phase: &str, mode: InterceptMode) -> HookWire {
    HookWire {
        phase: Some(phase.into()),
        mode: Some(mode),
        filter: Some(InterceptFilter {
            tools: vec!["builtin.bash".into()],
            agents: Vec::new(),
        }),
        ..HookWire::new("interceptor", name)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_hook_kind_and_data_offer_registers() {
    let offers = ExtRegistry::new();
    let mut hooks: Vec<HookWire> = [
        "driver",
        "context",
        "section",
        "memory",
        "compactor",
        "selector",
        "connector",
    ]
    .iter()
    .map(|k| HookWire::new(*k, format!("my-{k}")))
    .collect();
    hooks.push(interceptor("guard", "tool.before", InterceptMode::Gate));
    hooks.push(HookWire::new("interceptor", "pointless"));
    hooks.push(HookWire::new("telepathy", "odd"));
    let offered = OffersWire {
        hooks,
        rules: vec![InterceptRule::Refuse {
            tools: vec!["builtin.web*".into()],
            reason: "offline".into(),
        }],
        context_sections: vec![
            ContextSectionDecl::from_state("todo", "items"),
            ContextSectionDecl::new("clock"),
        ],
        ..OffersWire::default()
    };
    let problems = runtime::register(
        &offers,
        &ext(),
        &Door::new(),
        Vec::new(),
        offered,
        |_, _, d| d.keep(),
    );
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0].contains("pointless") && problems[0].contains("phase"),
        "{problems:?}"
    );
    assert!(problems[1].contains("telepathy"), "{problems:?}");

    assert!(offers.driver("hooky.my-driver").is_ok());
    assert!(offers.context_builder("my-context").is_ok());
    assert!(offers.memory("my-memory").is_ok());
    assert!(offers.compactor("my-compactor").is_ok());
    assert!(offers.tool_selector("my-selector").is_ok());
    assert!(offers.mcp_connector("my-connector").is_ok());
    let at_gate = offers.interceptors_at("tool.before");
    assert_eq!(at_gate.len(), 1);
    assert_eq!(
        (at_gate[0].mode, at_gate[0].filter.tools.clone()),
        (InterceptMode::Gate, vec!["builtin.bash".to_owned()])
    );
    assert_eq!(offers.intercept_rules().len(), 1);
    let sections = offers.sections();
    assert_eq!(sections.len(), 3, "two declared, one hook");
    let todo = sections.iter().find(|s| s.1.name == "todo").unwrap();
    assert!(todo.2.is_none(), "a section from state is not asked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn interceptors_past_the_cap_are_refused_naming_the_key() {
    let offers = ExtRegistry::new();
    let door = Door::new();
    let hooks = (0..9)
        .map(|i| interceptor(&format!("i{i}"), "tool.after", InterceptMode::Rewrite))
        .collect();
    let problems = runtime::register(
        &offers,
        &ext(),
        &door,
        Vec::new(),
        OffersWire {
            hooks,
            ..OffersWire::default()
        },
        |_, _, d| d.keep(),
    );
    assert_eq!(offers.interceptors_at("tool.after").len(), 8);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("limits.interceptorsPerPhase"),
        "{problems:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hooks_reach_the_guest_with_where_they_run() {
    let f = fixture();
    let x = || ext();
    let rewrite = RpcInterceptor::new(
        f.door.clone(),
        x(),
        "r",
        "tool.before",
        InterceptMode::Rewrite,
    );
    assert_eq!(
        rewrite.run(&at(), json!({})).await,
        VerdictWire::Rewrite {
            payload: json!({ "agent": "sub-1" })
        }
    );

    let view = ContextView::new(
        Vec::new(),
        TokenBudget {
            max: 100,
            reserve: 0,
        },
    );
    let builder = runtime::RpcContextBuilder::new(f.door.clone(), x(), "b");
    assert_eq!(
        builder.build(&at(), view).await,
        vec![ContextEdit::Omit {
            entries: vec!["sub-1".into()]
        }]
    );

    let driver = RpcDriver::new(f.door.clone(), x(), "d");
    assert_eq!(
        driver.after_task_at(&at(), "done", 2).await.as_deref(),
        Some("again 2")
    );

    let selector = RpcSelector::new(f.door.clone(), x(), "s");
    assert_eq!(
        selector.select(&at(), &[]).await.searchable,
        vec!["a.b".to_owned()]
    );

    let memory = runtime::RpcMemory::new(f.door.clone(), x(), "m");
    assert_eq!(
        memory.save(&at(), "x", "project").await.as_deref(),
        Ok("m-x")
    );
    assert_eq!(
        memory.recall(&at(), "q").await,
        Ok(Vec::new()),
        "a guest without recall recalls nothing"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hook_with_no_answer_fails_by_its_mode() {
    let closed = Door::new();
    let gate = RpcInterceptor::new(
        closed.clone(),
        ext(),
        "g",
        "tool.before",
        InterceptMode::Gate,
    );
    let VerdictWire::Deny { reason } = gate.run(&at(), json!({})).await else {
        panic!("a gate fails closed")
    };
    assert!(
        reason.contains("`hooky`") && reason.contains("fails closed"),
        "{reason}"
    );
    let deny_rewrite = RpcInterceptor::new(
        closed.clone(),
        ext(),
        "r",
        "tool.before",
        InterceptMode::Rewrite,
    );
    assert!(
        matches!(
            deny_rewrite.run(&at(), json!({})).await,
            VerdictWire::Deny { .. }
        ),
        "a rewrite that can deny fails closed"
    );
    let open = RpcInterceptor::new(
        closed.clone(),
        ext(),
        "r",
        "tool.after",
        InterceptMode::Rewrite,
    );
    assert_eq!(
        open.run(&at(), json!({})).await,
        VerdictWire::Continue,
        "a rewrite-only interceptor is skipped"
    );

    assert_eq!(
        RpcDriver::new(closed.clone(), ext(), "d")
            .after_task_at(&at(), "x", 1)
            .await,
        None
    );
    assert_eq!(
        RpcDriver::new(closed.clone(), ext(), "d")
            .after_task("x", 1)
            .await,
        None,
        "no session: no input"
    );
    let visible = vec![ToolDescriptor {
        name: "builtin.read".into(),
        description: "reads".into(),
        input_schema: json!({}),
        atomic: false,
    }];
    let all = RpcSelector::new(closed.clone(), ext(), "s")
        .select(&at(), &visible)
        .await;
    assert_eq!(
        all.declared,
        vec!["builtin.read".to_owned()],
        "no selector answer declares the visible set"
    );
    let view = ContextView::new(
        Vec::new(),
        TokenBudget {
            max: 100,
            reserve: 0,
        },
    );
    assert!(
        runtime::RpcContextBuilder::new(closed, ext(), "b")
            .build(&at(), view)
            .await
            .is_empty()
    );
}

#[test]
fn limits_default_as_decision_0077_sets_them() {
    let limits = ExtLimits::default();
    assert_eq!(
        limits.interceptor_deadline("tool.before"),
        Duration::from_millis(1000)
    );
    assert_eq!(
        limits.phase_deadline("tool.after"),
        Duration::from_millis(6000)
    );
    assert_eq!(
        (
            limits.in_flight,
            limits.interceptors_per_phase,
            limits.hold_ms
        ),
        (16, 8, 600_000)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn calls_past_in_flight_are_refused_naming_the_key() {
    let f = fixture();
    f.sup.set_max_in_flight(1);
    let sup = f.sup.clone();
    let slow =
        tokio::spawn(async move { sup.call("slow", json!({}), &CancellationToken::new()).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    let refused = f
        .sup
        .call(wire::CONTEXT_SECTION, json!({}), &CancellationToken::new())
        .await;
    let Err(CallError::Unavailable(why)) = refused else {
        panic!("refused: {refused:?}")
    };
    assert!(
        why.contains("limits.inFlight") && why.contains("`hooky`"),
        "{why}"
    );
    slow.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_timer_fires_to_a_parked_guest_and_releases_its_hold() {
    let f = fixture();
    let timers = HostTimers::new();
    timers.attach("hooky", &f.sup);
    let released = Arc::new(AtomicUsize::new(0));
    struct Guard(Arc<AtomicUsize>);
    impl Drop for Guard {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let r = released.clone();
    timers.set_holds(Arc::new(move |_: &str, _: u64| {
        Some(Box::new(Guard(r.clone())) as Box<dyn Send>)
    }));

    assert_eq!(f.starts.load(Ordering::SeqCst), 0, "not started yet");
    let id = timers.set("hooky", held(20, "tick")).await.unwrap();
    let dropped = timers
        .set("hooky", TimerSetParams::new(10_000, "never"))
        .await
        .unwrap();
    assert!(timers.cancel("hooky", dropped).await.unwrap());
    assert!(!timers.cancel("hooky", dropped).await.unwrap(), "once");
    tokio::time::sleep(Duration::from_millis(300)).await;

    assert_eq!(f.starts.load(Ordering::SeqCst), 1, "the timer started it");
    let told = f.guest.told.lock().clone();
    assert_eq!(
        told,
        vec![(
            wire::TIMER_FIRED.to_owned(),
            json!({ "timer": id, "tag": "tick" })
        )]
    );
    assert_eq!(
        released.load(Ordering::SeqCst),
        1,
        "the hold went when it fired"
    );
    assert_eq!(f.sup.timers_pending(), 0);
    assert!(
        timers
            .set("nobody", TimerSetParams::new(1, "x"))
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hold_ends_at_hold_ms_though_the_timer_waits() {
    let f = fixture();
    let timers = HostTimers::new();
    timers.attach("hooky", &f.sup);
    timers.set_hold_ms(20);
    let released = Arc::new(AtomicUsize::new(0));
    struct Guard(Arc<AtomicUsize>);
    impl Drop for Guard {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let r = released.clone();
    timers.set_holds(Arc::new(move |_: &str, _: u64| {
        Some(Box::new(Guard(r.clone())) as Box<dyn Send>)
    }));
    timers.set("hooky", held(10_000, "later")).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        released.load(Ordering::SeqCst),
        1,
        "released at limits.holdMs"
    );
    assert_eq!(f.sup.timers_pending(), 1, "still pending");
    assert_eq!(f.starts.load(Ordering::SeqCst), 0, "not fired");
}

/// Decision 0081: interceptors and intercept rules need `[requires] intercept`;
/// without it they are withheld, each named, and the rest still registers.
#[test]
fn interceptors_without_the_intercept_grant_are_withheld() {
    let mut offered = OffersWire {
        hooks: vec![
            interceptor("gate", "tool.before", InterceptMode::Gate),
            HookWire::new("driver", "loop"),
        ],
        rules: vec![InterceptRule::Refuse {
            tools: vec!["builtin.web*".into()],
            reason: "offline".into(),
        }],
        ..OffersWire::default()
    };
    let problems = runtime::withhold_intercept(&ext(), &mut offered, false);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems.iter().all(|p| p.contains("intercept = true")),
        "{problems:?}"
    );
    assert_eq!(offered.hooks.len(), 1, "the driver stays");
    assert!(offered.rules.is_empty());

    let mut granted = OffersWire {
        hooks: vec![interceptor("gate", "tool.before", InterceptMode::Gate)],
        ..OffersWire::default()
    };
    assert!(runtime::withhold_intercept(&ext(), &mut granted, true).is_empty());
    assert_eq!(granted.hooks.len(), 1);
}
