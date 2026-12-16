//! Framing, seq authority, the replay ring, the per-client coalescer and every listener.
//!
//! # The kernel is a server, even in-process
//!
//! Three listeners in phase 1 — an in-process channel, a named pipe or UDS, and
//! AG-UI's native HTTP+SSE — over one frame set. A CLI that skips serialisation
//! still goes through the same request and event types as a browser tab, so
//! there is no second code path to drift. That is also why ratatui and Ink can
//! sit on one session at the same time.
//!
//! # The three invariants
//!
//! - **`seq` is assigned once, per session, at the differ's output** — never per
//!   connection. See [`seq::SeqAuthority`].
//! - **One coalescer per connected client.** Two clients at different speeds
//!   must not share one. See [`coalesce::Coalescer`].
//! - **Rendering never applies backpressure to the agent loop.** A stalled
//!   client degrades its own view, not the run: it is marked lagged and told to
//!   re-attach, and [`Hub::publish`] never waits for anybody.
//!
//! Implementation plan: `harness/docs/plans/08-protocol-transport.md`

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod actions;
pub mod auth;
pub mod coalesce;
pub mod error;
pub mod frame;
pub mod listener;
pub mod node;
pub mod replay;
pub mod reply;
pub mod seq;
pub mod tls;
pub mod view;

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use indexmap::IndexMap;
use orrery_agui::{AguiEvent, Encoder, Frame};
use orrery_proto::{ConsentAnswerKind, Event, PromptId};
use tokio::sync::mpsc;

pub use coalesce::Coalescer;
pub use error::{ReplayError, TransportError};
pub use frame::{Codec, WireFormat};
pub use replay::ReplayRing;
pub use seq::SeqAuthority;

/// Which build of Orrery this is (decision 0180): `ORRERY_BUILD` at build
/// time, else the commit (`-dirty` with uncommitted changes), else `unknown`.
/// `node.info` answers it; an app compares it with its own.
pub const BUILD: &str = env!("ORRERY_BUILD");

/// How many frames a connected client may fall behind before its view is
/// abandoned.
///
/// Rendering never applies backpressure to the agent loop, so a client that
/// stops reading cannot be allowed to hold the session's memory hostage either.
/// Past this it is marked lagged and re-attaches with `since`.
pub const CLIENT_BACKLOG_LIMIT: usize = 4096;

/// How many frames the replay ring holds by default.
pub const REPLAY_RING_FRAMES: usize = 8192;

/// How many bytes a live session's replay ring holds at most, counted as the
/// frames cost in memory: their text plus a share per JSON token
/// ([`ReplayRing::bounded`]), since a held JSON tree is several times its text.
///
/// The count above bounds nothing on its own: one frame can carry a megabyte
/// of tool output. 4 MiB is about 8192 ordinary frames (a text delta is about
/// 150 bytes on the wire, 500 held), so the count stays near the bound for
/// those and this one for the large ones. A client that fell further behind
/// reads the session store.
pub const REPLAY_RING_BYTES: usize = 4 * 1024 * 1024;

/// A connected client's handle, for logs and for `per_client` assertions.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClientId(pub u64);

/// The kernel's monotonic clock (translation #12).
///
/// Consent deadlines are measured against **this**, not against wall time.
/// Wall time can jump — a laptop sleeping, an NTP correction — and a prompt
/// whose deadline moved is a prompt that was either answered for somebody or
/// left hanging.
#[derive(Clone, Debug)]
pub struct MonoClock {
    origin: Instant,
}

impl Default for MonoClock {
    fn default() -> Self {
        Self::new()
    }
}

impl MonoClock {
    /// Start a clock at zero.
    #[must_use]
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }

    /// Milliseconds since this clock started.
    #[must_use]
    pub fn now_ms(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// One outstanding or settled consent prompt.
#[derive(Clone, Debug, PartialEq)]
pub struct ConsentEntry {
    /// The frame the prompt was asked on.
    pub seq: u64,
    /// The prompt, as it went out.
    pub prompt: serde_json::Value,
    /// When it lapses, on the kernel's monotonic clock.
    pub expires_at_mono: u64,
    /// What applies if nobody answers in time.
    pub fallback: ConsentAnswerKind,
    /// What was actually answered, and by whom.
    pub answer: Option<(ConsentAnswerKind, &'static str)>,
}

impl ConsentEntry {
    /// How this prompt stands, given the clock.
    #[must_use]
    pub fn resolution(&self, now_ms: u64) -> Option<(ConsentAnswerKind, &'static str)> {
        self.answer
            .or_else(|| (now_ms >= self.expires_at_mono).then_some((self.fallback, "fallback")))
    }
}

/// The prompts a session has asked, and how they stand.
///
/// A declared fallback is not optional: a prompt with a deadline and no default
/// is a run that hangs when nobody is attending, which is the one thing §5.5's
/// non-interactive modes cannot survive.
#[derive(Debug, Default)]
pub struct ConsentLedger {
    entries: IndexMap<String, ConsentEntry>,
}

impl ConsentLedger {
    /// Record a prompt that has just gone out.
    pub fn asked(&mut self, id: String, entry: ConsentEntry) {
        self.entries.insert(id, entry);
    }

    /// Record an answer. Late answers are ignored: the fallback already applied.
    pub fn answered(&mut self, id: &str, answer: ConsentAnswerKind, now_ms: u64) -> bool {
        match self.entries.get_mut(id) {
            Some(e) if e.answer.is_none() && now_ms < e.expires_at_mono => {
                e.answer = Some((answer, "user"));
                true
            }
            _ => false,
        }
    }

    /// Look one up.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&ConsentEntry> {
        self.entries.get(id)
    }

    /// Whether any prompt is still a question at `now_ms`.
    #[must_use]
    pub fn open(&self, now_ms: u64) -> bool {
        self.entries
            .values()
            .any(|e| e.resolution(now_ms).is_none())
    }

    /// The run that asked was stopped while the prompt was open: it is
    /// denied, by `cancelled`. Returns false when it was already settled.
    pub fn cancelled(&mut self, id: &str) -> bool {
        match self.entries.get_mut(id) {
            Some(e) if e.answer.is_none() => {
                e.answer = Some((ConsentAnswerKind::Deny, "cancelled"));
                true
            }
            _ => false,
        }
    }

    /// A prompt settled somewhere else (a `orrery.consent.resolved` frame):
    /// it is no longer a question here either.
    pub fn settled(&mut self, id: &str) {
        if let Some(e) = self.entries.get_mut(id)
            && e.answer.is_none()
        {
            e.answer = Some((e.fallback, "elsewhere"));
        }
    }
}

struct ClientTx {
    id: ClientId,
    tx: mpsc::UnboundedSender<Frame>,
    queued: Arc<AtomicUsize>,
    lagged: Arc<AtomicBool>,
    last_sent: Arc<AtomicU64>,
}

struct Inner {
    encoder: Mutex<Encoder>,
    seq: SeqAuthority,
    ring: Mutex<ReplayRing>,
    clients: Mutex<Vec<ClientTx>>,
    consent: Mutex<ConsentLedger>,
    clock: MonoClock,
    next_client: AtomicU64,
    /// The UI document as the frames so far leave it (decision 0002), so a
    /// client that attaches after the ring has moved on can still be given
    /// the whole screen.
    ui: Mutex<Option<serde_json::Value>>,
    /// Components' data as the frames so far leave it (decision 0092 §4):
    /// the state root, `{"data": {...}}`, or `{}` while there is none.
    data: Mutex<serde_json::Value>,
    /// Held while frames are numbered, buffered and the UI document moved,
    /// so a joiner's replay and its snapshot describe the same instant.
    publishing: Mutex<()>,
    /// What the session is doing, as its frames say (platform plan 07: the
    /// heartbeat's `state`).
    run: Mutex<RunState>,
    /// When a frame was last published, on [`Inner::clock`].
    last_activity: AtomicU64,
    /// Observers of every published event ([`Hub::tap`]). Not clients: they
    /// count for nothing (presence, idleness, consent).
    taps: Mutex<Vec<Tap>>,
}

/// A [`Hub::tap`] observer.
pub type Tap = Arc<dyn Fn(&AguiEvent) + Send + Sync>;

/// What a session is doing, read off the frames it publishes.
///
/// `waiting` is not tracked here: it is a consent prompt still open, which
/// [`Hub::state`] reads off the ledger at the moment it is asked.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunState {
    /// Nothing has run yet.
    #[default]
    Idle,
    /// A run is in flight.
    Running,
    /// A run is in flight and waits for a person (an open consent prompt).
    Waiting,
    /// The last run finished.
    Done,
    /// The last run ended in an error.
    Failed,
}

impl RunState {
    /// The word the heartbeat and `sessions.list` carry.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            RunState::Idle => "idle",
            RunState::Running => "running",
            RunState::Waiting => "waiting",
            RunState::Done => "done",
            RunState::Failed => "failed",
        }
    }
}

/// What a session has cost and how full its context is, as its footer says
/// ([`Hub::usage`]): what `sessions.list` and the heartbeat carry.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct SessionUsage {
    /// What the session has cost so far, in USD, when the provider prices it.
    pub cost_usd: Option<f64>,
    /// How full its context window is, 0–100, when the limit is known.
    pub ctx_pct: Option<u8>,
}

impl SessionUsage {
    /// Read a UI document's `footer` node: `micro_usd` and `context`.
    #[must_use]
    pub fn of_ui(doc: &serde_json::Value) -> Self {
        let footer = doc
            .get("nodes")
            .and_then(serde_json::Value::as_object)
            .and_then(|nodes| {
                nodes
                    .values()
                    .find(|n| n.get("type").and_then(serde_json::Value::as_str) == Some("footer"))
            });
        let Some(f) = footer else {
            return Self::default();
        };
        #[allow(clippy::cast_precision_loss)]
        let cost_usd = f
            .get("micro_usd")
            .and_then(serde_json::Value::as_u64)
            .map(|m| m as f64 / 1_000_000.0);
        let ctx_pct = f.get("context").and_then(|c| {
            let used = c.get("used")?.as_u64()?;
            let limit = c.get("limit")?.as_u64().filter(|l| *l > 0)?;
            // Rounded to the nearest percent, as the chat draws it; never past 100.
            let pct = (u128::from(used) * 100 + u128::from(limit) / 2) / u128::from(limit);
            u8::try_from(pct.min(100)).ok()
        });
        Self { cost_usd, ctx_pct }
    }
}

/// One session's fan-out: the encoder, the seq authority, the replay ring and
/// every connected client.
///
/// Cheap to clone; every clone is the same session.
#[derive(Clone)]
pub struct Hub {
    inner: Arc<Inner>,
}

impl Hub {
    /// A hub for one session.
    #[must_use]
    pub fn new(thread_id: &str) -> Self {
        Self::with_ring(
            thread_id,
            ReplayRing::bounded(REPLAY_RING_FRAMES, REPLAY_RING_BYTES),
        )
    }

    /// A hub for a session nobody attaches to after it starts (`orrery run`,
    /// whose clients subscribe before its first frame): its ring keeps only
    /// the newest frame, so nothing is held for a replay no one will ask for.
    /// A late joiner is told `TooOld`, as one past any ring's reach is.
    #[must_use]
    pub fn without_replay(thread_id: &str) -> Self {
        Self::with_ring(thread_id, ReplayRing::bounded(1, 0))
    }

    /// A hub whose replay ring holds `ring` frames, each as it was published:
    /// no byte budget and nothing folded, which is what `orrery replay` reads
    /// a whole session back from.
    #[must_use]
    pub fn with_capacity(thread_id: &str, ring: usize) -> Self {
        Self::with_ring(thread_id, ReplayRing::new(ring))
    }

    fn with_ring(thread_id: &str, ring: ReplayRing) -> Self {
        Self {
            inner: Arc::new(Inner {
                encoder: Mutex::new(Encoder::new(thread_id)),
                seq: SeqAuthority::new(),
                ring: Mutex::new(ring),
                clients: Mutex::new(Vec::new()),
                consent: Mutex::new(ConsentLedger::default()),
                clock: MonoClock::new(),
                next_client: AtomicU64::new(1),
                ui: Mutex::new(None),
                data: Mutex::new(serde_json::json!({})),
                publishing: Mutex::new(()),
                run: Mutex::new(RunState::Idle),
                last_activity: AtomicU64::new(0),
                taps: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Whether `other` is this same hub (every clone is the same session).
    #[must_use]
    pub fn same(&self, other: &Hub) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    /// The session's monotonic clock.
    #[must_use]
    pub fn clock(&self) -> &MonoClock {
        &self.inner.clock
    }

    /// The last `seq` this session has handed out.
    #[must_use]
    pub fn last_seq(&self) -> Option<u64> {
        self.inner.seq.last()
    }

    /// Encode one kernel event, number it, buffer it and fan it out.
    ///
    /// **Never waits for a client.** A client that has stopped reading is
    /// marked lagged and its backlog is dropped; the turn completes either way.
    pub fn publish(&self, event: &Event) -> Vec<Frame> {
        let encoded = {
            let mut enc = self.inner.encoder.lock().expect("encoder");
            enc.encode(event)
        };
        let now = self.inner.clock.now_ms();
        let mut frames = Vec::with_capacity(encoded.len());
        {
            let _numbering = self.inner.publishing.lock().expect("publishing");
            for ev in encoded {
                self.track_ui(&ev);
                self.track_run(&ev, now);
                let frame = self.inner.seq.stamp(self.stamp_consent(ev, now));
                self.inner.ring.lock().expect("ring").push(frame.clone());
                frames.push(frame);
            }
        }
        self.fan_out(&frames);
        self.run_taps(&frames);
        frames
    }

    /// Publish AG-UI events another kernel already encoded: what a node does
    /// with the frames of a session it bridges (a session in a container,
    /// platform plan 07), and with events of its own such as
    /// `orrery.session.changes`. Numbered, buffered and fanned out exactly as
    /// [`Hub::publish`]'s; a consent prompt among them is put on this hub's
    /// ledger too, so an answer routes here.
    pub fn publish_agui(&self, events: Vec<AguiEvent>) -> Vec<Frame> {
        let now = self.inner.clock.now_ms();
        let mut frames = Vec::with_capacity(events.len());
        {
            let _numbering = self.inner.publishing.lock().expect("publishing");
            for ev in events {
                self.track_ui(&ev);
                self.track_run(&ev, now);
                let frame = self.inner.seq.stamp(self.stamp_consent(ev, now));
                self.inner.ring.lock().expect("ring").push(frame.clone());
                frames.push(frame);
            }
        }
        self.fan_out(&frames);
        self.run_taps(&frames);
        frames
    }

    /// Observe every event this hub publishes, after it is numbered and fanned
    /// out, on the publisher's thread (so the observer may publish itself).
    /// What a node uses to see a session's own tool results (a `git.push`
    /// that succeeded) without attaching as a client.
    pub fn tap(&self, tap: Tap) {
        self.inner.taps.lock().expect("taps").push(tap);
    }

    fn run_taps(&self, frames: &[Frame]) {
        let taps: Vec<Tap> = self.inner.taps.lock().expect("taps").clone();
        if taps.is_empty() {
            return;
        }
        for frame in frames {
            for tap in &taps {
                tap(&frame.event);
            }
        }
    }

    /// What the session is doing now: the frames' run state, `waiting` when
    /// a consent prompt is still open.
    #[must_use]
    pub fn state(&self) -> RunState {
        let run = *self.inner.run.lock().expect("run");
        if run == RunState::Running && self.needs_you() {
            return RunState::Waiting;
        }
        run
    }

    /// Whether a consent prompt is open: somebody has to answer.
    #[must_use]
    pub fn needs_you(&self) -> bool {
        let now = self.inner.clock.now_ms();
        self.inner.consent.lock().expect("consent").open(now)
    }

    /// The session failed outside a run (a container node's session whose
    /// container could not go on, decision 0009): its [`Self::state`] reads
    /// [`RunState::Failed`] until a run starts again.
    pub fn mark_failed(&self) {
        *self.inner.run.lock().expect("run") = RunState::Failed;
    }

    /// How long ago, in milliseconds, the session last published a frame.
    /// `None` when it never has.
    #[must_use]
    pub fn idle_ms(&self) -> Option<u64> {
        let last = self.inner.last_activity.load(Ordering::SeqCst);
        (last != 0).then(|| self.inner.clock.now_ms().saturating_sub(last))
    }

    fn track_run(&self, ev: &AguiEvent, now: u64) {
        // `now` 0 would read as "never"; a frame at the clock's first
        // millisecond counts as 1.
        self.inner.last_activity.store(now.max(1), Ordering::SeqCst);
        let next = match ev {
            AguiEvent::Custom { name, value } if name == orrery_agui::CONSENT_RESOLVED => {
                if let Some(id) = value.get("prompt_id").and_then(serde_json::Value::as_str) {
                    self.inner.consent.lock().expect("consent").settled(id);
                }
                return;
            }
            AguiEvent::RunStarted { .. } => RunState::Running,
            AguiEvent::RunFinished { .. } => RunState::Done,
            AguiEvent::RunError { .. } => RunState::Failed,
            _ => return,
        };
        *self.inner.run.lock().expect("run") = next;
    }

    /// Everything a client that joins now needs, for **that client only**
    /// (platform plan 01 gap 6): the replay from `since` and the screen as it
    /// stands, taken at one instant so the two agree.
    ///
    /// The snapshot is not published: nobody else is sent it, and it takes
    /// no number of its own. It carries the `seq` of the last frame it
    /// includes, so the joiner's next live frame is the next number.
    ///
    /// When the ring no longer reaches back to `since`, `replay` is the
    /// error and `held` is what the ring still has, for a caller that can
    /// put the session store's history in front of it.
    #[must_use]
    pub fn join(&self, since: Option<u64>) -> Join {
        let _numbering = self.inner.publishing.lock().expect("publishing");
        let (replay, held) = {
            let ring = self.inner.ring.lock().expect("ring");
            let replay = ring.since(since);
            let held = if replay.is_err() {
                ring.all()
            } else {
                Vec::new()
            };
            (replay, held)
        };
        let now = self.inner.clock.now_ms();
        let replay = {
            let ledger = self.inner.consent.lock().expect("consent");
            replay.map(|frames| {
                frames
                    .into_iter()
                    .map(|f| resolve_replayed_consent(f, &ledger, now))
                    .collect()
            })
        };
        let last = self.inner.seq.last();
        let snapshot = self.inner.ui.lock().expect("ui").clone().map(|doc| Frame {
            seq: last.unwrap_or(0),
            merged_from: None,
            event: AguiEvent::StateSnapshot {
                snapshot: self.whole_state(doc),
            },
        });
        Join {
            replay,
            held,
            snapshot,
            last,
        }
    }

    /// The whole state a snapshot sends: the UI document, and `/data` when
    /// a component has any.
    fn whole_state(&self, doc: serde_json::Value) -> serde_json::Value {
        let mut state = serde_json::json!({ orrery_agui::UI_KEY: doc });
        if let Some(data) = self
            .inner
            .data
            .lock()
            .expect("data")
            .get(orrery_agui::DATA_KEY)
        {
            state[orrery_agui::DATA_KEY] = data.clone();
        }
        state
    }

    /// Keep the UI document and components' data current as their frames
    /// go by.
    fn track_ui(&self, ev: &AguiEvent) {
        let mut ui = self.inner.ui.lock().expect("ui");
        match ev {
            AguiEvent::StateSnapshot { snapshot } => {
                if let Some(doc) = snapshot.get(orrery_agui::UI_KEY) {
                    *ui = Some(doc.clone());
                    let mut root = serde_json::json!({});
                    if let Some(data) = snapshot.get(orrery_agui::DATA_KEY) {
                        root[orrery_agui::DATA_KEY] = data.clone();
                    }
                    *self.inner.data.lock().expect("data") = root;
                }
            }
            AguiEvent::StateDelta { delta } => {
                // `/data` ops apply from the state root, with or without a screen.
                {
                    let mut root = self.inner.data.lock().expect("data");
                    let at = format!("/{}", orrery_agui::DATA_KEY);
                    for op in delta
                        .iter()
                        .filter(|op| op.path() == at || op.path().starts_with(&format!("{at}/")))
                    {
                        if let Err(why) = orrery_agui::apply_patch(&mut root, op, op.path()) {
                            tracing::warn!(path = op.path(), %why, "data op did not apply to the hub's copy");
                        }
                    }
                }
                let Some(doc) = ui.as_mut() else { return };
                for op in delta {
                    if let Some(rel) = op.path().strip_prefix(orrery_agui::UI_ROOT)
                        && (rel.is_empty() || rel.starts_with('/'))
                        && let Err(why) = orrery_agui::apply_patch(doc, op, rel)
                    {
                        tracing::warn!(path = op.path(), %why, "ui op did not apply to the hub's copy");
                    }
                }
            }
            _ => {}
        }
    }

    /// Send the whole UI document again, as a `STATE_SNAPSHOT`, to everyone.
    ///
    /// Called when a client attaches: whatever the ring still holds, the
    /// client leaves the handshake with the screen as it is now. Clients that
    /// already had it replace it with the same thing.
    pub fn resync_ui(&self) -> Option<Frame> {
        let doc = self.inner.ui.lock().expect("ui").clone()?;
        let ev = AguiEvent::StateSnapshot {
            snapshot: self.whole_state(doc),
        };
        let frame = {
            let _numbering = self.inner.publishing.lock().expect("publishing");
            let frame = self.inner.seq.stamp(ev);
            self.inner.ring.lock().expect("ring").push(frame.clone());
            frame
        };
        self.fan_out(std::slice::from_ref(&frame));
        Some(frame)
    }

    /// The UI document as it stands, if the host has declared one.
    #[must_use]
    pub fn ui(&self) -> Option<serde_json::Value> {
        self.inner.ui.lock().expect("ui").clone()
    }

    /// What the session has cost and how full its context is, read off its
    /// own frames: the Tier 1 `footer` the host keeps in the UI document
    /// (decision 0007), the same figures every chat shows. Both `None`
    /// until the host says (no footer, an unpriced model, no known limit).
    #[must_use]
    pub fn usage(&self) -> SessionUsage {
        self.inner
            .ui
            .lock()
            .expect("ui")
            .as_ref()
            .map(SessionUsage::of_ui)
            .unwrap_or_default()
    }

    /// Put the absolute deadline on a consent prompt, and remember it.
    ///
    /// The frame carries `deadline_ms` *and* `expires_at_mono`, because a client
    /// that re-attaches a minute later needs to know whether the question it is
    /// looking at is still a question.
    fn stamp_consent(&self, ev: AguiEvent, now_ms: u64) -> AguiEvent {
        let AguiEvent::Custom { name, mut value } = ev else {
            return ev;
        };
        if name != orrery_agui::CONSENT_REQUEST {
            return AguiEvent::Custom { name, value };
        }
        let deadline = value
            .get("deadline_ms")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let expires = now_ms.saturating_add(deadline);
        if let Some(obj) = value.as_object_mut() {
            obj.insert("expires_at_mono".into(), expires.into());
        }
        let prompt = value
            .get("prompt")
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        if let Some(id) = prompt.get("id").and_then(serde_json::Value::as_str) {
            self.inner.consent.lock().expect("consent").asked(
                id.to_owned(),
                ConsentEntry {
                    seq: self.inner.seq.peek(),
                    prompt: prompt.clone(),
                    expires_at_mono: expires,
                    // Deny, because a fallback that grants is a fallback that
                    // decides something irreversible on nobody's behalf.
                    fallback: ConsentAnswerKind::Deny,
                    answer: None,
                },
            );
        }
        AguiEvent::Custom { name, value }
    }

    /// Record a consent answer. Returns false if the deadline had already passed.
    pub fn answer(&self, prompt: PromptId, answer: ConsentAnswerKind) -> bool {
        let now = self.inner.clock.now_ms();
        self.inner
            .consent
            .lock()
            .expect("consent")
            .answered(&prompt.to_string(), answer, now)
    }

    /// Announce a settled prompt to every client, live: the first answer or
    /// the deadline has decided it, and each client drops its bar. `None` when
    /// the prompt is unknown or still open.
    pub fn consent_resolved(&self, prompt: &str) -> Option<Frame> {
        let now = self.inner.clock.now_ms();
        let entry = self.consent_state(prompt)?;
        let (answer, by) = entry.resolution(now)?;
        let ev = AguiEvent::Custom {
            name: orrery_agui::CONSENT_RESOLVED.to_owned(),
            value: serde_json::json!({
                "prompt": entry.prompt,
                "prompt_id": prompt,
                "answer": answer,
                "by": by,
            }),
        };
        let frame = {
            let _numbering = self.inner.publishing.lock().expect("publishing");
            let frame = self.inner.seq.stamp(ev);
            self.inner.ring.lock().expect("ring").push(frame.clone());
            frame
        };
        self.fan_out(std::slice::from_ref(&frame));
        Some(frame)
    }

    /// The run that asked was stopped (Esc, `turn.cancel`, quit) while the
    /// prompt was open: settle it as denied by `cancelled` and announce it,
    /// so every client drops its bar now rather than at the deadline.
    /// `None` when the prompt is unknown or was already settled.
    pub fn consent_cancelled(&self, prompt: &str) -> Option<Frame> {
        let now = self.inner.clock.now_ms();
        let open = {
            let mut ledger = self.inner.consent.lock().expect("consent");
            ledger
                .get(prompt)
                .is_some_and(|e| e.resolution(now).is_none())
                && ledger.cancelled(prompt)
        };
        if open {
            self.consent_resolved(prompt)
        } else {
            None
        }
    }

    /// How a prompt stands right now.
    #[must_use]
    pub fn consent_state(&self, prompt: &str) -> Option<ConsentEntry> {
        self.inner
            .consent
            .lock()
            .expect("consent")
            .get(prompt)
            .cloned()
    }

    /// Subscribe a new client, with its own coalescer.
    pub fn subscribe(&self, tick: Duration) -> ClientStream {
        let (tx, rx) = mpsc::unbounded_channel();
        let id = ClientId(self.inner.next_client.fetch_add(1, Ordering::SeqCst));
        let queued = Arc::new(AtomicUsize::new(0));
        let lagged = Arc::new(AtomicBool::new(false));
        let last_sent = Arc::new(AtomicU64::new(0));
        self.inner.clients.lock().expect("clients").push(ClientTx {
            id,
            tx,
            queued: Arc::clone(&queued),
            lagged: Arc::clone(&lagged),
            last_sent: Arc::clone(&last_sent),
        });
        ClientStream {
            id,
            rx,
            coalescer: Coalescer::new(tick),
            queued,
            lagged,
        }
    }

    /// How many clients are connected.
    #[must_use]
    pub fn client_count(&self) -> usize {
        // A client that left is pruned at the next publish; until then it is
        // not counted, so a listing right after it leaves is right.
        self.inner
            .clients
            .lock()
            .expect("clients")
            .iter()
            .filter(|c| !c.tx.is_closed())
            .count()
    }

    /// Replay from the ring, with expired consent prompts already resolved.
    ///
    /// # Errors
    ///
    /// [`ReplayError::TooOld`] when the ring no longer holds what is asked for;
    /// the caller falls back to `SessionStore::events_since`.
    pub fn attach(&self, since: Option<u64>) -> Result<Vec<Frame>, ReplayError> {
        let frames = self.inner.ring.lock().expect("ring").since(since)?;
        let now = self.inner.clock.now_ms();
        let ledger = self.inner.consent.lock().expect("consent");
        Ok(frames
            .into_iter()
            .map(|f| resolve_replayed_consent(f, &ledger, now))
            .collect())
    }

    fn fan_out(&self, frames: &[Frame]) {
        let mut clients = self.inner.clients.lock().expect("clients");
        clients.retain(|c| !c.tx.is_closed());
        for client in clients.iter() {
            if client.lagged.load(Ordering::SeqCst) {
                continue;
            }
            for frame in frames {
                if client.queued.load(Ordering::SeqCst) >= CLIENT_BACKLOG_LIMIT {
                    // Its view, not the run. It re-attaches with `since`.
                    client.lagged.store(true, Ordering::SeqCst);
                    tracing::warn!(
                        client = client.id.0,
                        "client fell behind; abandoning backlog"
                    );
                    break;
                }
                if client.tx.send(frame.clone()).is_ok() {
                    client.queued.fetch_add(1, Ordering::SeqCst);
                    client.last_sent.store(frame.seq, Ordering::SeqCst);
                }
            }
        }
        // A client that fell behind is let go: its stream ends once it has
        // read what was queued, so it re-attaches from `since` instead of
        // waiting, frozen, for frames that will never come.
        clients.retain(|c| !c.lagged.load(Ordering::SeqCst));
    }
}

/// What [`Hub::join`] hands one joining client.
#[derive(Debug)]
pub struct Join {
    /// The frames after `since`, or why the ring cannot serve them.
    pub replay: Result<Vec<Frame>, ReplayError>,
    /// When `replay` is too old: every frame the ring still holds.
    pub held: Vec<Frame>,
    /// The UI document as it stands, for the joiner alone.
    pub snapshot: Option<Frame>,
    /// The last `seq` this session had handed out at the instant of joining.
    pub last: Option<u64>,
}

/// A prompt whose deadline lapsed while nobody was attached replays as
/// *resolved*, not as a live question.
///
/// Otherwise a client that reconnects after a minute is asked to approve
/// something the kernel already denied — and whichever way the person answers,
/// the answer is about a decision that has been made.
fn resolve_replayed_consent(frame: Frame, ledger: &ConsentLedger, now_ms: u64) -> Frame {
    let AguiEvent::Custom { name, value } = &frame.event else {
        return frame;
    };
    if name != orrery_agui::CONSENT_REQUEST {
        return frame;
    }
    let Some(id) = value
        .get("prompt")
        .and_then(|p| p.get("id"))
        .and_then(serde_json::Value::as_str)
    else {
        return frame;
    };
    let Some((answer, by)) = ledger.get(id).and_then(|e| e.resolution(now_ms)) else {
        return frame;
    };
    Frame {
        seq: frame.seq,
        merged_from: frame.merged_from,
        event: AguiEvent::Custom {
            name: orrery_agui::CONSENT_RESOLVED.to_owned(),
            value: serde_json::json!({
                "prompt": value.get("prompt").cloned().unwrap_or(serde_json::Value::Null),
                "prompt_id": id,
                "answer": answer,
                "by": by,
            }),
        },
    }
}

/// One client's view of the session: its own receiver and its own coalescer.
#[derive(Debug)]
pub struct ClientStream {
    id: ClientId,
    rx: mpsc::UnboundedReceiver<Frame>,
    coalescer: Coalescer,
    queued: Arc<AtomicUsize>,
    lagged: Arc<AtomicBool>,
}

impl ClientStream {
    /// This client's handle.
    #[must_use]
    pub fn id(&self) -> ClientId {
        self.id
    }

    /// Whether this client fell behind and has to re-attach.
    #[must_use]
    pub fn is_lagged(&self) -> bool {
        self.lagged.load(Ordering::SeqCst)
    }

    /// Whether nothing is waiting, here or upstream.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.rx.is_empty() && !self.coalescer.has_pending()
    }

    /// The next batch of frames, merged over this client's tick.
    ///
    /// `None` when the session is over. A tick of zero returns everything
    /// available, unmerged.
    pub async fn next_batch(&mut self) -> Option<Vec<Frame>> {
        let first = self.rx.recv().await?;
        self.queued.fetch_sub(1, Ordering::SeqCst);
        self.coalescer.push(first);
        let tick = self.coalescer.tick();
        if !tick.is_zero() {
            tokio::time::sleep(tick).await;
        }
        while let Ok(frame) = self.rx.try_recv() {
            self.queued.fetch_sub(1, Ordering::SeqCst);
            self.coalescer.push(frame);
        }
        Some(self.coalescer.drain())
    }
}
