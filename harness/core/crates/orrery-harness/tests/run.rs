//! Plan 27, step 2: a run — input that joins it, holds that keep it, and the
//! budget that ends it whatever anybody sends (decision 0008).

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::{Passes, Rig, TestHost, fixture, registry};
use futures_util::stream::BoxStream;
use orrery_kernel::{Inbox, Kernel, KernelConfig, TurnInput};
use orrery_proto::{Budget, BudgetKind, CancelReason, InputSource, RunStop, SendTarget, UserInput};
use orrery_provider::{
    Capabilities, ModelEvent, ModelRequest, Provider, ProviderAuth, ProviderError, TokenCounter,
};
use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

/// A model that, on the passes it is told to, has someone send the run input
/// while it streams — the person typing while the agent works.
struct Talking {
    inner: Arc<Passes>,
    inbox: Mutex<Option<Arc<Inbox>>>,
    /// Which passes send (0-based), and what, where.
    sends: Vec<(usize, &'static str, SendTarget)>,
    /// Send on every pass from this one on, forever.
    always_from: Option<usize>,
    pass: AtomicUsize,
}

impl Talking {
    fn new(inner: Arc<Passes>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            inbox: Mutex::new(None),
            sends: Vec::new(),
            always_from: None,
            pass: AtomicUsize::new(0),
        })
    }
    fn sending(inner: Arc<Passes>, sends: Vec<(usize, &'static str, SendTarget)>) -> Arc<Self> {
        let mut t = Arc::into_inner(Self::new(inner)).expect("fresh");
        t.sends = sends;
        Arc::new(t)
    }
    fn nagging(inner: Arc<Passes>) -> Arc<Self> {
        let mut t = Arc::into_inner(Self::new(inner)).expect("fresh");
        t.always_from = Some(0);
        Arc::new(t)
    }
    fn attach(&self, inbox: &Arc<Inbox>) {
        *self.inbox.lock() = Some(Arc::clone(inbox));
    }
}

impl std::fmt::Debug for Talking {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Talking").finish_non_exhaustive()
    }
}

impl Provider for Talking {
    fn id(&self) -> &str {
        "fixture"
    }
    fn capabilities(&self) -> &Capabilities {
        self.inner.capabilities()
    }
    fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> BoxStream<'static, Result<ModelEvent, ProviderError>> {
        let pass = self.pass.fetch_add(1, Ordering::SeqCst);
        if let Some(inbox) = self.inbox.lock().as_ref() {
            for (at, text, target) in &self.sends {
                if *at == pass {
                    inbox.send(UserInput::text(*text), InputSource::Person, *target);
                }
            }
            if self.always_from.is_some_and(|from| pass >= from) {
                inbox.send(
                    UserInput::text("keep going"),
                    InputSource::Extension { id: "hook".into() },
                    SendTarget::Steer,
                );
            }
        }
        self.inner.stream(req, cancel)
    }
    fn counter(&self) -> Arc<dyn TokenCounter> {
        self.inner.counter()
    }
    fn auth(&self) -> Arc<dyn ProviderAuth> {
        self.inner.auth()
    }
}

fn kernel(rig: &Rig, provider: Arc<dyn Provider>, config: KernelConfig) -> Kernel {
    Kernel::new(
        rig.store.clone(),
        provider,
        Arc::new(registry(TestHost::echoing())),
        config,
    )
}

fn first(rig: &Rig, text: &str) -> TurnInput {
    TurnInput::new(rig.session, UserInput::text(text), rig.scope())
}

/// Typed while the model streams, a steer lands in the very next pass: the
/// turn that was about to end goes round again with it in the context.
#[tokio::test]
async fn a_steer_sent_mid_stream_lands_in_the_next_pass() {
    let rig = Rig::open().await;
    let model = Talking::sending(
        Passes::repeating(fixture("text-turn.jsonl")),
        vec![(0, "use vitest, not jest", SendTarget::Steer)],
    );
    let inbox = Arc::new(Inbox::new());
    model.attach(&inbox);
    let stop = kernel(&rig, model.clone(), KernelConfig::default())
        .run(
            rig.lease().await,
            first(&rig, "fix the test"),
            Arc::clone(&inbox),
            CancellationToken::new(),
        )
        .await
        .expect("the harness carried the run");

    assert!(matches!(stop, RunStop::Completed { .. }), "{stop:?}");
    assert_eq!(
        rig.transcript().await,
        ["user", "assistant", "user", "assistant"],
        "the steer is a user row between the two passes"
    );
    assert!(rig.materialised().await.contains("use vitest, not jest"));
    assert!(!inbox.is_open(), "a finished run takes no more input");
}

/// Decision 0201 §4: a message sent while the last allowed repeat runs is
/// answered, and the count starts again: three more passes, not a lost steer.
#[tokio::test]
async fn a_steer_sent_as_the_agent_is_stopped_for_repeating_is_not_lost() {
    let rig = Rig::open().await;
    let model = Talking::sending(
        Passes::repeating(fixture("tool-call.jsonl")),
        vec![(2, "read the other file", SendTarget::Steer)],
    );
    let inbox = Arc::new(Inbox::new());
    model.attach(&inbox);
    let config = KernelConfig {
        repeat_limit: 3,
        ..KernelConfig::default()
    };
    let stop = kernel(&rig, model.clone(), config)
        .run(
            rig.lease().await,
            first(&rig, "read it"),
            Arc::clone(&inbox),
            CancellationToken::new(),
        )
        .await
        .expect("the harness carried the run");

    assert!(!matches!(stop, RunStop::Completed { .. }), "{stop:?}");
    assert!(rig.materialised().await.contains("read the other file"));
    assert_eq!(model.pass.load(Ordering::SeqCst), 6);
}

/// Queued input is its own task: a second turn in the same run, after the
/// first one ends.
#[tokio::test]
async fn queued_input_runs_as_the_next_turn_of_the_same_run() {
    let rig = Rig::open().await;
    let model = Talking::sending(
        Passes::repeating(fixture("text-turn.jsonl")),
        vec![(0, "then update the changelog", SendTarget::Queue)],
    );
    let inbox = Arc::new(Inbox::new());
    model.attach(&inbox);
    let stop = kernel(&rig, model.clone(), KernelConfig::default())
        .run(
            rig.lease().await,
            first(&rig, "fix the test"),
            Arc::clone(&inbox),
            CancellationToken::new(),
        )
        .await
        .expect("the harness carried the run");

    assert!(matches!(stop, RunStop::Completed { .. }), "{stop:?}");
    assert_eq!(
        rig.transcript().await,
        ["user", "assistant", "user", "assistant"]
    );
    assert_eq!(model.pass.load(Ordering::SeqCst), 2);
}

/// Invariant 6: a hook that steers on every pass does not keep the run alive
/// past its budget — the run owns one budget, checked before every pass.
#[tokio::test]
async fn input_on_every_pass_still_stops_at_the_budget() {
    let rig = Rig::open().await;
    let model = Talking::nagging(Passes::repeating(fixture("text-turn.jsonl")));
    let inbox = Arc::new(Inbox::new());
    model.attach(&inbox);
    let config = KernelConfig {
        budget: Budget {
            max_turns: 3,
            max_tokens: 0,
            wall_clock_ms: 0,
            max_micro_usd: None,
        },
        ..KernelConfig::default()
    };
    let stop = kernel(&rig, model.clone(), config)
        .run(
            rig.lease().await,
            first(&rig, "go"),
            Arc::clone(&inbox),
            CancellationToken::new(),
        )
        .await
        .expect("the harness carried the run");

    match stop {
        RunStop::BudgetExhausted { budget, .. } => assert_eq!(budget, BudgetKind::Turns),
        other => panic!("the cap ends it: {other:?}"),
    }
    assert_eq!(model.pass.load(Ordering::SeqCst), 3);
    assert!(!inbox.is_open(), "a run stopped early closes its inbox");
}

/// A hold keeps a finished run alive, at no cost, until it is released —
/// and input that arrives meanwhile is picked up as a new turn.
#[tokio::test]
async fn a_hold_keeps_the_run_alive_until_it_is_released() {
    let rig = Rig::open().await;
    let model = Passes::repeating(fixture("text-turn.jsonl"));
    let inbox = Arc::new(Inbox::new());
    let hold = inbox.hold("a sub-agent is still working");
    let later = Arc::clone(&inbox);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(80)).await;
        later.send(
            UserInput::text("the sub-agent reports: done"),
            InputSource::Agent { id: "sub-1".into() },
            SendTarget::Queue,
        );
        tokio::time::sleep(Duration::from_millis(40)).await;
        drop(hold);
    });
    let started = std::time::Instant::now();
    let stop = kernel(&rig, model.clone(), KernelConfig::default())
        .run(
            rig.lease().await,
            first(&rig, "split the work"),
            Arc::clone(&inbox),
            CancellationToken::new(),
        )
        .await
        .expect("the harness carried the run");

    assert!(matches!(stop, RunStop::Completed { .. }), "{stop:?}");
    assert!(started.elapsed() >= Duration::from_millis(100));
    assert_eq!(model.served(), 2, "no model call while it only waited");
    assert_eq!(
        rig.transcript().await,
        ["user", "assistant", "user", "assistant"]
    );
}

/// Cancelling a run that only waits on a hold ends it at once, as cancelled.
#[tokio::test]
async fn cancelling_a_held_run_ends_it() {
    let rig = Rig::open().await;
    let model = Passes::repeating(fixture("text-turn.jsonl"));
    let inbox = Arc::new(Inbox::new());
    let _hold = inbox.hold("never released");
    let cancel = CancellationToken::new();
    let token = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        token.cancel();
    });
    let stop = tokio::time::timeout(
        Duration::from_secs(5),
        kernel(&rig, model, KernelConfig::default()).run(
            rig.lease().await,
            first(&rig, "go"),
            Arc::clone(&inbox),
            cancel,
        ),
    )
    .await
    .expect("a cancel does not wait for the hold")
    .expect("the harness carried the run");
    match stop {
        RunStop::Cancelled { reason, .. } => assert_eq!(reason, CancelReason::User),
        other => panic!("cancelled: {other:?}"),
    }
}

/// A loop driver that answers once: "act, then verify" (decision 0009 q3).
struct VerifyOnce;

#[async_trait::async_trait]
impl orrery_kernel::Driver for VerifyOnce {
    async fn after_task(&self, _last: &str, tasks: u32) -> Option<UserInput> {
        (tasks == 1).then(|| UserInput::text("now verify what you did"))
    }
}

/// One that never lets go.
struct Forever;

#[async_trait::async_trait]
impl orrery_kernel::Driver for Forever {
    async fn after_task(&self, _last: &str, _tasks: u32) -> Option<UserInput> {
        Some(UserInput::text("again"))
    }
}

/// The driver decides the next task; the run is still one run.
#[tokio::test]
async fn a_driver_decides_what_comes_next() {
    let rig = Rig::open().await;
    let k = kernel(
        &rig,
        Passes::repeating(fixture("text-turn.jsonl")),
        KernelConfig::default(),
    );
    k.set_driver(Some(Arc::new(VerifyOnce)));
    let stop = k
        .run(
            rig.lease().await,
            first(&rig, "fix it"),
            Arc::new(Inbox::new()),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(matches!(stop, RunStop::Completed { .. }), "{stop:?}");
    assert_eq!(
        rig.transcript().await,
        ["user", "assistant", "user", "assistant"]
    );
    assert!(rig.materialised().await.contains("now verify what you did"));
}

/// A driver cannot extend a run past its cap: the kernel keeps the budget.
#[tokio::test]
async fn a_driver_that_never_stops_stops_at_the_budget() {
    let rig = Rig::open().await;
    let config = KernelConfig {
        budget: Budget {
            max_turns: 4,
            max_tokens: 0,
            wall_clock_ms: 0,
            max_micro_usd: None,
        },
        ..KernelConfig::default()
    };
    let k = kernel(&rig, Passes::repeating(fixture("text-turn.jsonl")), config);
    k.set_driver(Some(Arc::new(Forever)));
    let stop = k
        .run(
            rig.lease().await,
            first(&rig, "go"),
            Arc::new(Inbox::new()),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(matches!(stop, RunStop::BudgetExhausted { .. }), "{stop:?}");
}
