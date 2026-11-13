//! The one way to reach an extension's process (decision 0066 §2).
//!
//! One actor per extension — a tokio task with a mailbox — owns the process
//! and its [`Connection`]. Calls and notifications go in through the mailbox;
//! the guest's own requests come back through an [`Activity`]-counting
//! handler. The actor starts the process on first use, parks it when idle,
//! restarts it after a crash with a backoff, gives up on it (*broken*) after
//! too many crashes, and treats a missed heartbeat as a crash.
//!
//! ```text
//! NotStarted ─call─> Starting ─> Ready ─idle─> Parked ─call─> Starting
//!                       │          │
//!                       │          └─exit / missed beats─> Crashed ─call (after backoff)─> Starting
//!                       └─fails / times out──────────────> Crashed
//!                                                  N crashes in the window ─> Broken
//! ```

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use orrery_host::LifeEvent;
use orrery_jsonrpc::{Handler, Id, RpcError, StderrRing};
use orrery_proto::{ExtId, LoadStage};
use parking_lot::Mutex;
use serde_json::Value;
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::connection::Connection;
use crate::protocol;
use crate::spawn::Guest;

pub mod timers;

pub use timers::{HostTimers, RunHolds};

/// How long an extension with nothing to do stays up.
pub const IDLE_AFTER: Duration = Duration::from_secs(10 * 60);
/// How often a ready extension is pinged.
pub const HEARTBEAT: Duration = Duration::from_secs(15);
/// How many pings in a row may go unanswered before it counts as hung.
pub const MISSED_BEATS: u32 = 2;
/// How many crashes within [`CRASH_WINDOW`] make an extension broken.
pub const CRASH_LIMIT: usize = 3;
/// The window [`CRASH_LIMIT`] counts in.
pub const CRASH_WINDOW: Duration = Duration::from_secs(5 * 60);
/// The wait before the first restart; it doubles per crash in the window.
pub const BACKOFF_FIRST: Duration = Duration::from_millis(250);
/// The longest wait before a restart.
pub const BACKOFF_CAP: Duration = Duration::from_secs(30);
/// How long a guest gets to answer `ext/shutdown` before it is killed.
const SHUTDOWN_GRACE: Duration = Duration::from_millis(500);

/// The supervisor's knobs. [`Default`] is the shipped behaviour; tests shrink it.
#[derive(Clone, Debug)]
pub struct SupervisorConfig {
    /// Quiet this long with nothing open, it is parked. `None`: never.
    pub idle_after: Option<Duration>,
    /// Process start plus handshake.
    pub start_timeout: Duration,
    /// The ping interval, and how long one ping may take.
    pub heartbeat: Duration,
    /// Unanswered pings in a row that count as a hang.
    pub missed_beats: u32,
    /// Crashes within `crash_window` that make it broken.
    pub crash_limit: usize,
    /// See `crash_limit`.
    pub crash_window: Duration,
    /// The first restart's wait.
    pub backoff_first: Duration,
    /// The longest restart wait.
    pub backoff_cap: Duration,
    /// A load whose `ext/load` answer is cached for this executable registers
    /// from the cache and leaves the process for its first call (decision
    /// 0066 §8). `false`: every load starts it.
    pub lazy: bool,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            idle_after: Some(IDLE_AFTER),
            start_timeout: crate::node::LOAD_TIMEOUT,
            heartbeat: HEARTBEAT,
            missed_beats: MISSED_BEATS,
            crash_limit: CRASH_LIMIT,
            crash_window: CRASH_WINDOW,
            backoff_first: BACKOFF_FIRST,
            backoff_cap: BACKOFF_CAP,
            lazy: true,
        }
    }
}

/// Where an extension's process is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SupervisorState {
    /// Never started, or restarted by hand: the next call starts it.
    NotStarted,
    /// Being started.
    Starting,
    /// Up.
    Ready,
    /// Shut down for being idle. Its tools are still offered.
    Parked,
    /// It crashed; the next call restarts it after a backoff.
    Crashed,
    /// It crashed too often; calls fail at once.
    Broken,
}

impl std::fmt::Display for SupervisorState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotStarted => "not-started",
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Parked => "parked",
            Self::Crashed => "crashed",
            Self::Broken => "broken",
        })
    }
}

/// One extension's process, as `extensions/status` will show it.
#[derive(Clone, Debug)]
pub struct SupervisorStatus {
    /// Which extension.
    pub ext: ExtId,
    /// Where it is.
    pub state: SupervisorState,
    /// Its process, while it runs one.
    pub pid: Option<u32>,
    /// When the running process started.
    pub started_at: Option<SystemTime>,
    /// How long the running process has been up.
    pub uptime: Option<Duration>,
    /// How many times it was started again after a crash.
    pub restarts: u32,
    /// How the last process ended, when it crashed: why, exit code, stderr.
    pub last_exit: Option<String>,
    /// Calls waiting on it.
    pub in_flight: usize,
    /// When anything last crossed its connection, either way.
    pub last_activity: Option<Instant>,
    /// Resident memory of its process, bytes. Set by [`stats::fill`](crate::stats::fill), never by the supervisor.
    pub memory_bytes: Option<u64>,
    /// CPU of its process, percent of one core. Set by [`stats::fill`](crate::stats::fill).
    pub cpu_percent: Option<f32>,
}

/// What a start produced.
pub struct Running {
    /// The connection to it.
    pub conn: Arc<dyn Connection>,
    /// The process, when there is one: its pid, exit code and stderr, and
    /// dropping it kills the tree.
    pub guest: Option<Arc<Guest>>,
    /// Its answer to `ext/load`.
    pub load: Value,
    /// Whether it holds a watch or subscription open, which keeps it from
    /// being parked.
    pub holds: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
    /// Run once when this process's run ends - parked, crashed, stopped or
    /// restarted: what it registered after `ext/load` is disposed here
    /// (decision 0010 §2, plan 39 P8).
    pub ended: Option<Box<dyn FnOnce() + Send>>,
}

/// A start that did not produce a [`Running`].
#[derive(Clone, Debug)]
pub struct StartFailed {
    /// How far it got.
    pub stage: LoadStage,
    /// Why, for a person.
    pub message: String,
}

/// A boxed start.
pub type StartFuture = Pin<Box<dyn Future<Output = Result<Running, StartFailed>> + Send>>;

/// How to start the extension: spawn, connect, `ext/load`. Handed the
/// [`Activity`] to wrap the guest-facing handler in.
pub type Start = Arc<dyn Fn(Arc<Activity>) -> StartFuture + Send + Sync>;

/// A call that did not get an answer.
#[derive(Clone, Debug)]
pub enum CallError {
    /// The connection said so: cancelled, closed, or the guest's own error.
    Rpc(RpcError),
    /// It could not be reached: the start failed or timed out, or it is broken.
    Unavailable(String),
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rpc(e) => e.fmt(f),
            Self::Unavailable(why) => f.write_str(why),
        }
    }
}

/// Traffic on one run's connection, both ways.
pub struct Activity {
    last: Mutex<Instant>,
    inbound: AtomicUsize,
    stderr: Mutex<Option<Arc<StderrRing>>>,
}

impl std::fmt::Debug for Activity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Activity")
            .field("inbound", &self.inbound())
            .finish_non_exhaustive()
    }
}

impl Activity {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            last: Mutex::new(Instant::now()),
            inbound: AtomicUsize::new(0),
            stderr: Mutex::new(None),
        })
    }

    /// Something happened now.
    pub fn touch(&self) {
        *self.last.lock() = Instant::now();
    }

    /// When something last happened.
    #[must_use]
    pub fn last(&self) -> Instant {
        *self.last.lock()
    }

    /// Requests from the guest being answered right now.
    #[must_use]
    pub fn inbound(&self) -> usize {
        self.inbound.load(Ordering::SeqCst)
    }

    /// Where the process's output goes, so a start that times out can say
    /// what it printed.
    pub fn set_stderr(&self, ring: Arc<StderrRing>) {
        *self.stderr.lock() = Some(ring);
    }

    /// The handler the guest's requests reach, counted.
    #[must_use]
    pub fn wrap(self: &Arc<Self>, inner: Arc<dyn Handler>) -> Arc<dyn Handler> {
        Arc::new(Counted {
            activity: self.clone(),
            inner,
        })
    }

    fn enter(self: &Arc<Self>) -> Inbound {
        self.inbound.fetch_add(1, Ordering::SeqCst);
        self.touch();
        Inbound(self.clone())
    }
}

struct Inbound(Arc<Activity>);

impl Drop for Inbound {
    fn drop(&mut self) {
        self.0.inbound.fetch_sub(1, Ordering::SeqCst);
        self.0.touch();
    }
}

struct Counted {
    activity: Arc<Activity>,
    inner: Arc<dyn Handler>,
}

#[async_trait]
impl Handler for Counted {
    async fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        let _inbound = self.activity.enter();
        self.inner.request(method, params).await
    }

    async fn request_with_id(
        &self,
        id: &Id,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let _inbound = self.activity.enter();
        self.inner.request_with_id(id, method, params).await
    }

    // Forwarded, or the peer's default (`false`) races a pipelined `ui/show` then `ui/data`.
    fn ordered(&self, method: &str) -> bool {
        self.inner.ordered(method)
    }

    async fn notify(&self, method: &str, params: Value) {
        self.activity.touch();
        self.inner.notify(method, params).await;
    }
}

/// A call's params: a value, or compact JSON serialised already.
enum Params {
    Value(Value),
    Json(Vec<u8>),
}

enum Msg {
    Start(oneshot::Sender<Result<Value, StartFailed>>),
    Call {
        method: String,
        params: Params,
        cancel: CancellationToken,
        reply: oneshot::Sender<Result<Value, CallError>>,
    },
    Notify {
        method: String,
        params: Value,
    },
    /// A notification that starts a parked guest first: `timer/fired`.
    Wake {
        method: String,
        params: Value,
    },
    Beat {
        run: u64,
        answered: Result<Duration, RpcError>,
    },
    Restart(oneshot::Sender<()>),
    Shutdown(oneshot::Sender<()>),
}

struct Shared {
    state: SupervisorState,
    pid: Option<u32>,
    started_at: Option<(SystemTime, Instant)>,
    restarts: u32,
    last_exit: Option<String>,
    stderr: Option<Arc<StderrRing>>,
    activity: Option<Arc<Activity>>,
    /// Where a crash is announced, once [`Supervisor::report_to`] set it.
    events: Option<broadcast::Sender<LifeEvent>>,
}

/// The handle to one extension's actor. Dropping it stops the actor and the
/// process with it.
pub struct Supervisor {
    ext: ExtId,
    tx: mpsc::UnboundedSender<Msg>,
    shared: Arc<Mutex<Shared>>,
    in_flight: Arc<AtomicUsize>,
    /// Calls asked of it and not yet answered, queued behind a start included.
    asked: Arc<AtomicUsize>,
    /// `limits.inFlight`: how many `asked` may reach.
    max_in_flight: AtomicUsize,
    /// The timers it set, by id (decision 0078 §5): the host holds them, so
    /// a parked guest costs nothing while it waits.
    timers: Mutex<std::collections::HashMap<u64, tokio::task::AbortHandle>>,
    task: tokio::task::AbortHandle,
}

/// One call counted in [`Supervisor::asked`] until it is answered.
struct Asked(Arc<AtomicUsize>);

impl Drop for Asked {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl std::fmt::Debug for Supervisor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Supervisor")
            .field("ext", &self.ext.as_str())
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        self.task.abort();
        for (_, timer) in self.timers.lock().drain() {
            timer.abort();
        }
    }
}

impl Supervisor {
    /// An actor for one extension, not started yet. Needs a tokio runtime.
    #[must_use]
    pub fn spawn(ext: ExtId, start: Start, config: SupervisorConfig) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let shared = Arc::new(Mutex::new(Shared {
            state: SupervisorState::NotStarted,
            pid: None,
            started_at: None,
            restarts: 0,
            last_exit: None,
            stderr: None,
            activity: None,
            events: None,
        }));
        let in_flight = Arc::new(AtomicUsize::new(0));
        let actor = Actor {
            ext: ext.clone(),
            start,
            cfg: config,
            rx,
            me: tx.downgrade(),
            shared: shared.clone(),
            in_flight: in_flight.clone(),
            live: None,
            crashes: VecDeque::new(),
            retry_at: None,
            recovering: false,
            run: 0,
            idle_check: Instant::now(),
        };
        let task = tokio::spawn(actor.run()).abort_handle();
        Self {
            ext,
            tx,
            shared,
            in_flight,
            asked: Arc::new(AtomicUsize::new(0)),
            max_in_flight: AtomicUsize::new(crate::runtime::ExtLimits::default().in_flight),
            timers: Mutex::new(std::collections::HashMap::new()),
            task,
        }
    }

    /// Announce each crash on `events` as a [`LifeEvent::Crashed`], once per
    /// crash. A supervisor that was never told is silent.
    pub fn report_to(&self, events: broadcast::Sender<LifeEvent>) {
        self.shared.lock().events = Some(events);
    }

    /// At most `cap` calls in flight at once (`limits.inFlight`, decision
    /// 0077); one more is refused, naming the key.
    pub fn set_max_in_flight(&self, cap: usize) {
        self.max_in_flight.store(cap.max(1), Ordering::SeqCst);
    }

    /// Start it now, if it is not up, and hand back its `ext/load` answer —
    /// once: a later start's answer is not kept, what it offers having been
    /// captured from the first.
    ///
    /// # Errors
    ///
    /// [`StartFailed`] when it could not be started or is broken.
    pub async fn start(&self) -> Result<Value, StartFailed> {
        let (reply, rx) = oneshot::channel();
        let _ = self.tx.send(Msg::Start(reply));
        rx.await.unwrap_or_else(|_| {
            Err(StartFailed {
                stage: LoadStage::Activate,
                message: format!("`{}`'s supervisor stopped", self.ext),
            })
        })
    }

    /// Call it, starting it first if it is not up.
    ///
    /// # Errors
    ///
    /// [`CallError`]: never a hang, always a value naming why.
    pub async fn call(
        &self,
        method: &str,
        params: Value,
        cancel: &CancellationToken,
    ) -> Result<Value, CallError> {
        self.call_params(method, Params::Value(params), cancel)
            .await
    }

    /// [`Supervisor::call`] with `params` serialised already (compact JSON):
    /// written into the frame as they are.
    ///
    /// # Errors
    ///
    /// As [`Supervisor::call`].
    pub async fn call_serialized(
        &self,
        method: &str,
        params: Vec<u8>,
        cancel: &CancellationToken,
    ) -> Result<Value, CallError> {
        self.call_params(method, Params::Json(params), cancel).await
    }

    async fn call_params(
        &self,
        method: &str,
        params: Params,
        cancel: &CancellationToken,
    ) -> Result<Value, CallError> {
        let cap = self.max_in_flight.load(Ordering::SeqCst);
        if self.asked.fetch_add(1, Ordering::SeqCst) >= cap {
            self.asked.fetch_sub(1, Ordering::SeqCst);
            return Err(CallError::Unavailable(format!(
                "`{}` has {cap} requests in flight already, so `{method}` is refused; raise `limits.inFlight` \
                 in config.toml if it needs more",
                self.ext
            )));
        }
        let _asked = Asked(self.asked.clone());
        let (reply, rx) = oneshot::channel();
        let _ = self.tx.send(Msg::Call {
            method: method.to_owned(),
            params,
            cancel: cancel.clone(),
            reply,
        });
        tokio::select! {
            biased;
            answered = rx => answered.unwrap_or_else(|_| {
                Err(CallError::Unavailable(format!("`{}`'s supervisor stopped", self.ext)))
            }),
            // Waiting on a start or a backoff: the caller need not.
            () = cancel.cancelled() => Err(CallError::Rpc(RpcError::Cancelled)),
        }
    }

    /// Tell it something, if it is up. One that is not gets what it needs at
    /// its next start.
    pub fn notify(&self, method: &str, params: Value) {
        let _ = self.tx.send(Msg::Notify {
            method: method.to_owned(),
            params,
        });
    }

    /// Tell it something, starting it first if it is parked or not started:
    /// what a fired timer does (decision 0078 §5).
    pub fn wake(&self, method: &str, params: Value) {
        let _ = self.tx.send(Msg::Wake {
            method: method.to_owned(),
            params,
        });
    }

    /// Stop the process if it runs and forget its crashes: a broken extension
    /// is reachable again, and the next call starts it.
    pub async fn restart(&self) {
        let (reply, rx) = oneshot::channel();
        let _ = self.tx.send(Msg::Restart(reply));
        let _ = rx.await;
    }

    /// Stop it for good: `ext/shutdown`, briefly, then the tree is killed.
    pub async fn shutdown(&self) {
        let (reply, rx) = oneshot::channel();
        let _ = self.tx.send(Msg::Shutdown(reply));
        // An actor waiting out a backoff does not hold an unload up.
        if tokio::time::timeout(SHUTDOWN_GRACE * 2, rx).await.is_err() {
            self.task.abort();
        }
    }

    /// Where it is.
    #[must_use]
    pub fn state(&self) -> SupervisorState {
        self.shared.lock().state
    }

    /// Its process, as `extensions/status` shows it.
    #[must_use]
    pub fn status(&self) -> SupervisorStatus {
        let s = self.shared.lock();
        SupervisorStatus {
            ext: self.ext.clone(),
            state: s.state,
            pid: s.pid,
            started_at: s.started_at.map(|(at, _)| at),
            uptime: s.started_at.map(|(_, at)| at.elapsed()),
            restarts: s.restarts,
            last_exit: s.last_exit.clone(),
            in_flight: self.in_flight.load(Ordering::SeqCst),
            last_activity: s.activity.as_ref().map(|a| a.last()),
            memory_bytes: None,
            cpu_percent: None,
        }
    }

    /// What its latest process last printed, even after it died.
    #[must_use]
    pub fn stderr_tail(&self) -> Option<String> {
        self.shared.lock().stderr.as_ref().map(|r| r.tail())
    }
}

struct Live {
    conn: Arc<dyn Connection>,
    guest: Option<Arc<Guest>>,
    holds: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
    activity: Arc<Activity>,
    load: Option<Value>,
    next_beat: Instant,
    missed: u32,
    ended: Option<Box<dyn FnOnce() + Send>>,
}

impl Drop for Live {
    /// Every way a run ends drops its `Live`: that is where its runtime
    /// registrations go.
    fn drop(&mut self) {
        if let Some(ended) = self.ended.take() {
            ended();
        }
    }
}

struct Actor {
    ext: ExtId,
    start: Start,
    cfg: SupervisorConfig,
    rx: mpsc::UnboundedReceiver<Msg>,
    me: mpsc::WeakUnboundedSender<Msg>,
    shared: Arc<Mutex<Shared>>,
    in_flight: Arc<AtomicUsize>,
    live: Option<Live>,
    /// When it crashed, within the window.
    crashes: VecDeque<Instant>,
    /// No restart before this.
    retry_at: Option<Instant>,
    /// The next start is a restart after a crash.
    recovering: bool,
    /// Which run a ping belongs to.
    run: u64,
    /// No idle check before this: it was busy when last looked at.
    idle_check: Instant,
}

async fn at(when: Option<Instant>) {
    match when {
        Some(when) => tokio::time::sleep_until(when).await,
        None => std::future::pending().await,
    }
}

impl Actor {
    async fn run(mut self) {
        loop {
            let conn = self.live.as_ref().map(|l| l.conn.clone());
            let closed = async move {
                match conn {
                    Some(conn) => conn.closed().await,
                    None => std::future::pending().await,
                }
            };
            let beat = self.live.as_ref().map(|l| l.next_beat);
            let idle = self.idle_at();
            tokio::select! {
                msg = self.rx.recv() => match msg {
                    Some(Msg::Shutdown(reply)) => {
                        self.stop(SupervisorState::NotStarted).await;
                        let _ = reply.send(());
                        return;
                    }
                    Some(msg) => self.handle(msg).await,
                    None => {
                        self.stop(SupervisorState::NotStarted).await;
                        return;
                    }
                },
                () = closed => self.crashed("its connection closed"),
                () = at(beat) => self.beat(),
                () = at(idle) => self.idle().await,
            }
        }
    }

    async fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Start(reply) => {
                let started = self.ensure().await.map(|()| {
                    self.live
                        .as_mut()
                        .and_then(|l| l.load.take())
                        .unwrap_or(Value::Null)
                });
                let _ = reply.send(started);
            }
            Msg::Call {
                method,
                params,
                cancel,
                reply,
            } => {
                if reply.is_closed() {
                    return;
                }
                if let Err(failed) = self.ensure().await {
                    let _ = reply.send(Err(CallError::Unavailable(failed.message)));
                    return;
                }
                let live = self.live.as_ref().expect("ensure leaves it running");
                live.activity.touch();
                let (conn, activity, in_flight) = (
                    live.conn.clone(),
                    live.activity.clone(),
                    self.in_flight.clone(),
                );
                in_flight.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(async move {
                    let mut reply = reply;
                    // A caller that stops waiting drops the call, which sends
                    // `$/cancel` to the guest.
                    let answered = tokio::select! {
                        answered = async {
                            match params {
                                Params::Value(params) => conn.call(&method, params, &cancel).await,
                                Params::Json(json) => {
                                    conn.call_serialized(&method, &json, &cancel).await
                                }
                            }
                        } => Some(answered),
                        () = reply.closed() => None,
                    };
                    in_flight.fetch_sub(1, Ordering::SeqCst);
                    activity.touch();
                    if let Some(answered) = answered {
                        let _ = reply.send(answered.map_err(CallError::Rpc));
                    }
                });
            }
            Msg::Notify { method, params } => {
                if let Some(live) = &self.live {
                    live.activity.touch();
                    live.conn.notify(&method, params);
                }
            }
            Msg::Wake { method, params } => match self.ensure().await {
                Ok(()) => {
                    let live = self.live.as_ref().expect("ensure leaves it running");
                    live.activity.touch();
                    live.conn.notify(&method, params);
                }
                Err(failed) => tracing::warn!(
                    target: "orrery.host.supervisor",
                    ext = %self.ext,
                    method,
                    why = %failed.message,
                    "could not start an extension to tell it something"
                ),
            },
            Msg::Beat { run, answered } => {
                if run != self.run {
                    return;
                }
                let Some(live) = self.live.as_mut() else {
                    return;
                };
                match answered {
                    Ok(_) => live.missed = 0,
                    Err(RpcError::TimedOut(_)) => {
                        live.missed += 1;
                        if live.missed >= self.cfg.missed_beats {
                            let missed = live.missed;
                            self.crashed(&format!(
                                "it missed {missed} heartbeats and was killed as hung"
                            ));
                        }
                    }
                    // Closed: the connection's own end is the crash path.
                    Err(_) => {}
                }
            }
            Msg::Restart(reply) => {
                self.stop(SupervisorState::NotStarted).await;
                self.crashes.clear();
                self.retry_at = None;
                // Its next start is a recovery: `Restarted` flips what it
                // placed back to live (decision 0089 §2).
                self.recovering = true;
                let _ = reply.send(());
            }
            Msg::Shutdown(_) => unreachable!("handled in run"),
        }
    }

    fn set_state(&self, state: SupervisorState) {
        self.shared.lock().state = state;
    }

    fn prune(&mut self, now: Instant) {
        while self
            .crashes
            .front()
            .is_some_and(|t| now.duration_since(*t) >= self.cfg.crash_window)
        {
            self.crashes.pop_front();
        }
    }

    fn broken_message(&self) -> String {
        format!(
            "`{ext}` crashed {n} times within {secs}s and is stopped; see `orrery ext show {ext}`, \
             or restart it",
            ext = self.ext,
            n = self.crashes.len(),
            secs = self.cfg.crash_window.as_secs(),
        )
    }

    /// Up, or a value saying why not.
    async fn ensure(&mut self) -> Result<(), StartFailed> {
        // Gone before the actor saw it: the crash path first, so this call
        // restarts it rather than failing on a dead connection.
        if self.live.as_ref().is_some_and(|l| !l.conn.is_connected()) {
            self.crashed("its connection closed");
        }
        if self.live.is_some() {
            return Ok(());
        }
        self.prune(Instant::now());
        if self.crashes.len() >= self.cfg.crash_limit {
            self.set_state(SupervisorState::Broken);
            return Err(StartFailed {
                stage: LoadStage::Activate,
                message: self.broken_message(),
            });
        }
        if let Some(when) = self.retry_at.take() {
            tokio::time::sleep_until(when).await;
        }
        self.set_state(SupervisorState::Starting);

        let activity = Activity::new();
        let started =
            tokio::time::timeout(self.cfg.start_timeout, (self.start)(activity.clone())).await;
        let failed = match started {
            Ok(Ok(running)) => {
                self.up(running, activity);
                return Ok(());
            }
            Ok(Err(failed)) => failed,
            Err(_) => StartFailed {
                stage: LoadStage::Activate,
                message: format!(
                    "`{ext}` did not start within {secs}s; output: {tail}",
                    ext = self.ext,
                    secs = self.cfg.start_timeout.as_secs_f32(),
                    tail = activity
                        .stderr
                        .lock()
                        .as_ref()
                        .map(|r| r.tail())
                        .unwrap_or_default(),
                ),
            },
        };
        self.record_crash(failed.message.clone());
        Err(failed)
    }

    fn up(&mut self, running: Running, activity: Arc<Activity>) {
        self.run += 1;
        let now = Instant::now();
        {
            let mut s = self.shared.lock();
            if std::mem::take(&mut self.recovering) {
                s.restarts += 1;
                if let Some(events) = &s.events {
                    let _ = events.send(LifeEvent::Restarted {
                        ext: self.ext.clone(),
                    });
                }
            }
            s.state = SupervisorState::Ready;
            s.pid = running.guest.as_ref().and_then(|g| g.pid());
            s.started_at = Some((SystemTime::now(), now));
            s.stderr = running
                .guest
                .as_ref()
                .map(|g| g.stderr.clone())
                .or_else(|| activity.stderr.lock().clone());
            s.activity = Some(activity.clone());
        }
        self.live = Some(Live {
            conn: running.conn,
            guest: running.guest,
            holds: running.holds,
            activity,
            load: Some(running.load),
            next_beat: now + self.cfg.heartbeat,
            missed: 0,
            ended: running.ended,
        });
    }

    /// The process ended without being asked to: log it, count it, and set
    /// the next start's backoff. In-flight calls end on their own, with
    /// [`RpcError::Closed`].
    fn crashed(&mut self, why: &str) {
        let Some(live) = self.live.take() else {
            return;
        };
        live.conn.close();
        let exit = live
            .guest
            .as_ref()
            .and_then(|g| g.exit_status())
            .map_or_else(|| "unknown".to_owned(), |s| s.to_string());
        let tail = live
            .guest
            .as_ref()
            .map(|g| g.stderr_tail())
            .unwrap_or_default();
        tracing::warn!(
            target: "orrery.host.supervisor",
            ext = %self.ext,
            exit,
            stderr = %tail,
            why,
            "an extension crashed"
        );
        self.record_crash(format!("{why}; exit: {exit}; stderr: {tail}"));
        // Dropping the guest kills whatever is left of its tree.
        drop(live);
    }

    fn record_crash(&mut self, last_exit: String) {
        let now = Instant::now();
        self.crashes.push_back(now);
        self.prune(now);
        let n = self.crashes.len();
        self.recovering = true;
        let doubled = self
            .cfg
            .backoff_first
            .saturating_mul(1u32 << (n.saturating_sub(1)).min(16));
        self.retry_at = Some(now + doubled.min(self.cfg.backoff_cap));
        let mut s = self.shared.lock();
        s.state = if n >= self.cfg.crash_limit {
            SupervisorState::Broken
        } else {
            SupervisorState::Crashed
        };
        // Sent under the same lock that makes the state visible, so a reader
        // that sees `Crashed` finds the event already waiting.
        if let Some(events) = &s.events {
            let _ = events.send(LifeEvent::Crashed {
                ext: self.ext.clone(),
                why: last_exit.clone(),
            });
        }
        s.last_exit = Some(last_exit);
        s.pid = None;
        s.started_at = None;
    }

    fn beat(&mut self) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        live.next_beat = Instant::now() + self.cfg.heartbeat;
        let (conn, me, run, timeout) = (
            live.conn.clone(),
            self.me.clone(),
            self.run,
            self.cfg.heartbeat,
        );
        tokio::spawn(async move {
            let answered = conn.ping(timeout).await;
            if let Some(me) = me.upgrade() {
                let _ = me.send(Msg::Beat { run, answered });
            }
        });
    }

    fn idle_at(&self) -> Option<Instant> {
        let live = self.live.as_ref()?;
        let after = self.cfg.idle_after?;
        Some((live.activity.last() + after).max(self.idle_check))
    }

    /// Quiet for long enough: park it, unless something is still open.
    async fn idle(&mut self) {
        let (Some(live), Some(after)) = (&self.live, self.cfg.idle_after) else {
            return;
        };
        let busy = self.in_flight.load(Ordering::SeqCst) > 0
            || live.activity.inbound() > 0
            || live.holds.as_ref().is_some_and(|holds| holds());
        if busy {
            self.idle_check = Instant::now() + after;
            return;
        }
        if live.activity.last().elapsed() < after {
            return;
        }
        tracing::debug!(target: "orrery.host.supervisor", ext = %self.ext, "parking an idle extension");
        self.stop(SupervisorState::Parked).await;
    }

    /// Ask it to go, briefly, then kill it; it ends in `state`.
    async fn stop(&mut self, state: SupervisorState) {
        if let Some(live) = self.live.take() {
            if live.conn.is_connected() {
                let cancel = CancellationToken::new();
                let _ = tokio::time::timeout(
                    SHUTDOWN_GRACE,
                    live.conn
                        .call(protocol::SHUTDOWN, serde_json::json!({}), &cancel),
                )
                .await;
            }
            live.conn.close();
        }
        let mut s = self.shared.lock();
        s.state = state;
        s.pid = None;
        s.started_at = None;
    }
}
