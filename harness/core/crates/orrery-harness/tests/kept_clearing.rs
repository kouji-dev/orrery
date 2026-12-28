//! Above `tools.clearAt`, a pass with nothing to clear is still a pure append:
//! its request goes in parts on the chain it is on. A pass that clears starts
//! one new chain, sent whole once, and the passes after it go in parts again
//! (decision 0131; what is cleared and when is decision 0119's, unchanged).

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{Passes, Rig, TestHost, registry, write_stream};
use futures_util::stream::BoxStream;
use orrery_harness::stage::StageLimits;
use orrery_kernel::{Kernel, KernelConfig, RemoteStage, StagePoint, TurnInput, TurnOutcome};
use orrery_proto::UserInput;
use orrery_provider::{
    Capabilities, ModelEvent, ModelRequest, Provider, ProviderAuth, ProviderError, TokenCounter,
};
use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

/// The window: 10,000 tokens, so a clear must free at least 1,000.
const WINDOW: u64 = 10_000;

/// What each request was sent as: its chain and its base (`None`: whole).
struct Chains {
    inner: Arc<Passes>,
    seen: Mutex<Vec<(String, Option<usize>)>>,
}

impl Provider for Chains {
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
        let chain = orrery_session::Continuation::current();
        self.seen
            .lock()
            .push(chain.map_or((String::new(), None), |c| (c.key, c.base)));
        self.inner.stream(req, cancel)
    }
    fn counter(&self) -> Arc<dyn TokenCounter> {
        self.inner.counter()
    }
    fn auth(&self) -> Arc<dyn ProviderAuth> {
        self.inner.auth()
    }
}

/// A pass asking `builtin.read` for a 400-character path: its echoed result
/// counts 103 tokens when cleared.
fn big_call(dir: &std::path::Path) -> orrery_ext_provider_fixture::FixtureProvider {
    let call = "0192f3a0-0000-7000-8000-0000000000c1";
    let input = serde_json::json!({ "path": "x".repeat(400) }).to_string();
    let lines = [
        serde_json::json!({ "t": "started", "id": "msg_big" }).to_string(),
        serde_json::json!({ "t": "tool-use-start", "call": call, "name": "builtin.read" })
            .to_string(),
        serde_json::json!({ "t": "tool-use-delta", "call": call, "json_fragment": input })
            .to_string(),
        serde_json::json!({ "t": "tool-use-end", "call": call }).to_string(),
        serde_json::json!({ "t": "done", "stop": "tool-use" }).to_string(),
    ];
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    write_stream(dir, "big-call.jsonl", &lines)
}

fn answer(dir: &std::path::Path) -> orrery_ext_provider_fixture::FixtureProvider {
    let lines = [
        serde_json::json!({ "t": "started", "id": "msg_text" }).to_string(),
        serde_json::json!({ "t": "text-delta", "text": "Done." }).to_string(),
        serde_json::json!({ "t": "done", "stop": "end-turn" }).to_string(),
    ];
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    write_stream(dir, "answer.jsonl", &lines)
}

/// `turns[i]` tool passes then an answer, per turn, behind [`Chains`].
fn provider(rig: &Rig, turns: &[usize]) -> Arc<Chains> {
    let (call, done) = (big_call(&rig.workspace), answer(&rig.workspace));
    let mut streams = Vec::new();
    for passes in turns {
        streams.extend((0..*passes).map(|_| call.clone()));
        streams.push(done.clone());
    }
    let passes = Passes::of(streams).with_capabilities(Capabilities {
        tools: true,
        images: false,
        cache: false,
        max_context: WINDOW,
        max_output: 4_096,
    });
    Arc::new(Chains {
        inner: passes,
        seen: Mutex::new(Vec::new()),
    })
}

fn kernel(rig: &Rig, provider: Arc<Chains>) -> Kernel {
    Kernel::new(
        rig.store.clone(),
        provider,
        Arc::new(registry(TestHost::echoing())),
        KernelConfig {
            // Above `clearAt` from the first pass.
            clear_at: 0.001,
            ..KernelConfig::default()
        },
    )
}

async fn turn(rig: &Rig, kernel: &Kernel) -> orrery_proto::TurnId {
    let outcome = kernel
        .run_turn(
            rig.lease().await,
            TurnInput::new(rig.session, UserInput::text("go"), rig.scope()),
            CancellationToken::new(),
        )
        .await
        .expect("the harness carried the turn");
    match outcome {
        TurnOutcome::Completed { turn, .. } => turn,
        other => panic!("the turn completes: {other:?}"),
    }
}

/// The passes of `turn` that cleared something, one-based, as the session log
/// recorded them.
async fn clearing_passes(rig: &Rig, turn: orrery_proto::TurnId) -> Vec<u32> {
    rig.store
        .entries(rig.session, None)
        .await
        .expect("the log reads back")
        .into_iter()
        .filter_map(|e| match e.kind {
            orrery_session::EntryKind::ContextEdit { turn: t, pass, .. } if t == turn => Some(pass),
            _ => None,
        })
        .collect()
}

/// One turn, every result its own and so never clearable: the first request
/// is whole (the one `materialise`), every later one goes in parts on its
/// chain, each based on all the one before had.
#[tokio::test]
async fn above_clear_at_with_nothing_to_clear_every_pass_is_an_append() {
    let rig = Rig::open().await;
    let provider = provider(&rig, &[8]);
    let kernel = kernel(&rig, provider.clone());
    turn(&rig, &kernel).await;

    let seen = provider.seen.lock().clone();
    assert_eq!(seen.len(), 9, "eight calls and the answer: {seen:?}");
    assert_eq!(seen[0].1, None, "the first request is whole");
    assert!(!seen[0].0.is_empty(), "on a chain");
    for (i, (key, base)) in seen.iter().enumerate().skip(1) {
        assert_eq!(key, &seen[0].0, "pass {i} stays on the chain: {seen:?}");
        assert!(base.is_some(), "pass {i} goes in parts: {seen:?}");
    }
    let wholes = seen.iter().filter(|(_, base)| base.is_none()).count();
    assert_eq!(wholes, 1, "materialised once: {seen:?}");
}

/// A first turn of fourteen results, then a second: as the second turn's
/// results push the first turn's out of the kept window, enough of them come
/// into reach to clear (a clear must free a tenth of the window). The turn's
/// first request and the request of each pass that cleared are whole, each
/// clear on a new chain; every other request goes in parts on the chain it
/// is on, whether or not clearing looked.
#[tokio::test]
async fn a_clear_mid_turn_sends_one_whole_request_on_a_new_chain() {
    let rig = Rig::open().await;
    let provider = provider(&rig, &[14, 4]);
    let kernel = kernel(&rig, provider.clone());
    let one = turn(&rig, &kernel).await;
    assert!(
        clearing_passes(&rig, one).await.is_empty(),
        "a turn never clears its own"
    );
    let first = provider.seen.lock().len();
    assert_eq!(first, 15);
    let two = turn(&rig, &kernel).await;

    let seen = provider.seen.lock()[first..].to_vec();
    assert_eq!(seen.len(), 5, "four calls and the answer: {seen:?}");
    let cleared = clearing_passes(&rig, two).await;
    assert_eq!(cleared.len(), 1, "one clear, mid-turn: {cleared:?}");
    assert!(cleared[0] > 1, "after the turn's first pass: {cleared:?}");
    let at = cleared[0] as usize - 1;
    assert_eq!(seen[0].1, None, "a turn's first request is whole: {seen:?}");
    for (i, (key, base)) in seen.iter().enumerate().skip(1) {
        if i == at {
            assert_eq!(*base, None, "the pass that cleared is whole: {seen:?}");
            assert_ne!(key, &seen[i - 1].0, "on a new chain: {seen:?}");
        } else {
            assert_eq!(key, &seen[i - 1].0, "pass {i} stays on its chain: {seen:?}");
            assert!(base.is_some(), "pass {i} goes in parts: {seen:?}");
        }
    }
}

/// Interceptors at one point, or at none, counting how often a pass asks.
struct At(Option<StagePoint>, AtomicUsize);

#[async_trait::async_trait]
impl RemoteStage for At {
    fn covers(&self, point: StagePoint) -> bool {
        if point == StagePoint::ProviderBefore {
            self.1.fetch_add(1, Ordering::Relaxed);
        }
        self.0 == Some(point)
    }
    fn fail_closed(&self, _point: StagePoint) -> bool {
        false
    }
}

/// The stage is always there (an extension may join at any time), so only one
/// that can change the request may cost the kept conversation.
#[tokio::test]
async fn only_an_interceptor_of_the_request_costs_the_kept_conversation() {
    for (point, appends) in [
        (None, true),
        (Some(StagePoint::ToolBefore), true),
        (Some(StagePoint::ToolAfter), true),
        (Some(StagePoint::ContextBuild), false),
        (Some(StagePoint::ProviderBefore), false),
    ] {
        let rig = Rig::open().await;
        let provider = provider(&rig, &[3]);
        let kernel = kernel(&rig, provider.clone());
        let stage = Arc::new(At(point, AtomicUsize::new(0)));
        kernel.set_remote_stage(Some((stage.clone(), StageLimits::default().budgets())));
        turn(&rig, &kernel).await;
        let seen = provider.seen.lock().clone();
        assert_eq!(seen.len(), 4, "{point:?}");
        assert_eq!(
            seen[1..].iter().all(|(_, base)| base.is_some()),
            appends,
            "{point:?}: {seen:?}"
        );
        assert_eq!(
            stage.1.load(Ordering::Relaxed),
            4,
            "one answer holds for the whole pass"
        );
    }
}
