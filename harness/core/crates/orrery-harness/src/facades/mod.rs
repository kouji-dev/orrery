//! The host services an extension asks for (plan 40 W3.3): the run (decision
//! 0078), models (0075), the session (0079), tool visibility (0082), the UI
//! (0083) and timers (0078), filled in over the kernel, the store and the
//! agent tree.
//!
//! One [`HostFacades`] implements all six `orrery_ext_api::facades` traits;
//! [`install`] sets it on the registry. What only a client or the supervisor
//! can do — start a run, draw a toast, keep a timer — arrives later through
//! the [`Ports`] `install` returns. Grants are checked where the call enters
//! (`orrery-host-rpc`'s guest calls); a facade checks scope (whose agent,
//! which branch) and limits.
//!
//! # Wiring (build.rs)
//!
//! After the kernel, the agent tree and `conversation` exist (next to
//! `offers.set_agents(TreeFacade { .. })`), and with `hides` added to the
//! registry as an offer filter (`Registry::with_offer(hides.clone())`):
//!
//! ```ignore
//! let ports = crate::facades::install(&offers, crate::facades::FacadeDeps {
//!     kernel: kernel.clone(),
//!     provider: provider.clone(),
//!     store: store.clone(),
//!     agents: agents.clone(),
//!     conversation: Arc::clone(&conversation),
//!     recorder: recorder.clone(),
//!     hides: hides.clone(),
//!     limits: config.limits.clone(),
//!     max_usd,          // ext id -> `extensions.<id>.maxUsd` in micro-USD, where set
//!     role_models,      // role word -> model of the agent `[roles]` binds it to
//!     named_models,     // ext id -> its manifest's `[requires] model` list
//!     audit: config.audit.clone(),
//!     window_of: None,  // or the harness's `window_of` resolver
//! });
//! // Later, once each exists:
//! ports.set_run(Arc::new(/* Harness::send + inbox + the client's start */));
//! ports.set_ui(Arc::new(/* the client's publisher */));
//! ports.set_timers(Arc::new(/* the host-rpc supervisor's timers */));
//! // On every person's input: ports.person_input();
//! ```

mod components;
mod model;
mod run;
mod session;
mod timers;
mod tools;
mod ui;

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Weak};

use orrery_ext_api::offer::ExtRegistry;
use orrery_ext_api::wire::{NotifyLevel, Shown};
use orrery_kernel::{Hold, Inbox, Kernel};
use orrery_proto::{BranchId, InputSource, SendTarget, SessionId, TurnId, UserInput};
use orrery_session::SessionStore;
use parking_lot::{Mutex, RwLock};

pub(crate) use components::set_at;
pub use components::{COMPONENT_KIND, ExtEvents, HOST_EVENTS, ModEvents, Routed};
pub use timers::TimerHost;
pub use ui::{Screen, follow_life};

/// What the facades are built over.
pub struct FacadeDeps {
    /// The kernel: main's model, prices, the registry in force.
    pub kernel: Arc<Kernel>,
    /// The provider the kernel talks to; an extension's call goes through it.
    pub provider: Arc<dyn orrery_provider::Provider>,
    /// The session store.
    pub store: Arc<dyn SessionStore>,
    /// The agent tree: owners, branches, models of spawned agents.
    pub agents: Arc<orrery_agents::Agents>,
    /// The conversation in use, as the harness shares it.
    pub conversation: Arc<RwLock<(SessionId, BranchId)>>,
    /// The session log.
    pub recorder: crate::resume::Recorder,
    /// This session's hides, also on the registry as an offer filter.
    pub hides: Arc<orrery_tools::Hides>,
    /// `[limits]` (decision 0077).
    pub limits: orrery_config::Limits,
    /// `extensions.<id>.maxUsd`, in micro-USD, for each extension that set it.
    pub max_usd: BTreeMap<String, u64>,
    /// Each bound role's model, by role word (`summariser`).
    pub role_models: BTreeMap<String, String>,
    /// The models each extension's manifest names under `[requires] model`.
    pub named_models: BTreeMap<String, Vec<String>>,
    /// Where model calls are audited.
    pub audit: orrery_audit::Audit,
    /// A model's window, over the provider's (decision 0070).
    pub window_of: Option<orrery_kernel::WindowOf>,
    /// `[ui.placements]`, `[ui.<element>] show`, `[views]` (decisions 0087,
    /// 0088).
    pub placements: orrery_config::Placements,
    /// Where `ui(<placement>)` is decided (decision 0088 §2). `None` allows
    /// every placement, as the default rules do.
    pub policy: Option<Arc<orrery_policy::PolicyEngine>>,
}

/// The session's run, as the client that owns it reaches it.
pub trait RunPort: Send + Sync {
    /// Join the run in flight at `target` (`Harness::send`); `false` when
    /// none is taking input.
    fn send(&self, input: UserInput, source: InputSource, target: SendTarget) -> bool;
    /// The run in flight's inbox (`Harness::inbox`).
    fn inbox(&self) -> Option<Arc<Inbox>>;
    /// Start a run on `input`, drawn as `shown` and never as the person's.
    ///
    /// # Errors
    ///
    /// When this host cannot start one, saying why.
    fn start(&self, input: UserInput, source: InputSource, shown: &Shown) -> Result<(), String>;
}

/// The client's screen, or its json stream.
pub trait UiPort: Send + Sync {
    /// The host's toast, labelled with `ext`.
    fn notify(&self, ext: &str, level: NotifyLevel, text: &str);
    /// Set (`Some`) or clear one status segment, keyed `(ext, key)`.
    fn status(&self, ext: &str, key: &str, text: Option<&str>);
    /// Text `ext` put in the thread (input it sent, an `ext.message`), drawn
    /// as `shown` says.
    fn shown(&self, ext: &str, text: &str, shown: &Shown);
    /// A frame event (`ext.segment.*`): the client stamps its own `seq`.
    fn event(&self, event: orrery_proto::Event);
    /// Place a surface, or replace the one `placed.owner` placed under
    /// `placed.id` (decision 0088). Already checked: draw it, publish
    /// `ui.placed`.
    fn place(&self, placed: orrery_proto::Placed, surface: orrery_proto::Surface) {
        let _ = (placed, surface);
    }
    /// Remove what `owner` placed under `id`, and publish `ui.unplaced`.
    fn unplace(&self, owner: &str, id: &str) {
        let _ = (owner, id);
    }
    /// `prompt.stage` (decision 0124 §7): put `text` in the person's input,
    /// labelled as `by`'s; the person sends it. Default: nothing, as a client
    /// with no input has nowhere to put it.
    fn stage(&self, by: &str, text: &str) {
        let _ = (by, text);
    }
    /// An extension crashed (`Stopped`) or came back (`Live`): what it
    /// placed and its status segments say so (decision 0089 §2).
    fn ext_state(&self, ext: &str, state: orrery_proto::PlacedState) {
        let _ = (ext, state);
    }
    /// An extension was unloaded or uninstalled: what it placed and its
    /// status segments go (decision 0089 §2).
    fn ext_removed(&self, ext: &str) {
        let _ = ext;
    }
    /// A structure for `/ui/components/<name>` (decision 0092 §4): sent
    /// before the first placement naming it, again only when an inline one
    /// changes. Default: nothing, as a client that does not bind needs none.
    fn structure(&self, name: &str, structure: &serde_json::Value) {
        let _ = (name, structure);
    }
    /// A component placed, or its data changed (decision 0092 §4).
    /// `surface` is a custom [`COMPONENT_KIND`]: its payload names
    /// `component` (the structure) and `data` (the pointer
    /// `/data/<owner>/<id>`) and holds the data as `value`; its fallback is
    /// the bound text form. `ops` change `/data/<owner>/<id>` from what this
    /// client was last sent, paths from the state root: the first is one
    /// `add` of the whole object, which the client adds with its parents.
    /// [`unplace`](Self::unplace) takes the data away with the node.
    /// Default: [`place`](Self::place) the surface, so a client that does
    /// not bind yet draws the text form.
    fn component(
        &self,
        placed: orrery_proto::Placed,
        surface: orrery_proto::Surface,
        ops: Vec<orrery_proto::UiOp>,
    ) {
        let _ = ops;
        self.place(placed, surface);
    }
    /// `[ui.<element>] show = false`: these Tier 1 elements are not drawn.
    fn chrome(&self, hidden: &[String]) {
        let _ = hidden;
    }
    /// Bound loop events whose placement is outside the thread
    /// (`architecture.md` §6.7): each frame the client publishes goes
    /// through `project`, and what comes back is placed.
    fn views(&self, project: Projector) {
        let _ = project;
    }
}

/// A loop event, projected through the view bindings into what to place
/// outside the thread. Empty for nearly every event.
pub type Projector = Arc<
    dyn Fn(&orrery_proto::Event) -> Vec<(orrery_proto::Placed, orrery_proto::Surface)>
        + Send
        + Sync,
>;

/// How many notices wait for a client before more are dropped (to tracing).
const EARLY_NOTES_MAX: usize = 256;

/// What the facades reach late: set once the client and the supervisor
/// exist. Unset, a call that needs one fails naming it, never hangs.
#[derive(Default)]
pub struct Ports {
    run: RwLock<Option<Arc<dyn RunPort>>>,
    ui: RwLock<Option<Arc<dyn UiPort>>>,
    timers: RwLock<Option<Arc<dyn TimerHost>>>,
    /// Runs each extension started since the person's last input.
    runs: Mutex<HashMap<String, u64>>,
    /// The order segment events are put on the wire in.
    seq: std::sync::atomic::AtomicU64,
    /// Status segments set before a client existed, latest per `(ext, key)`;
    /// handed over by [`Ports::set_ui`].
    early_status: Mutex<Vec<(String, String, Option<String>)>>,
    /// Notices given before a client existed (an extension's `ext/load`, an
    /// early ui call refused at replay), in order; handed over by
    /// [`Ports::set_ui`]. Never raw stderr: a screen may own the terminal.
    early_notes: Mutex<Vec<(String, NotifyLevel, String)>>,
    /// Placements: config, the policy, the log, and what waits for a client.
    pub(crate) placing: ui::Placing,
}

impl Ports {
    /// The run, through its client.
    pub fn set_run(&self, port: Arc<dyn RunPort>) {
        *self.run.write() = Some(port);
    }
    /// The client's screen.
    pub fn set_ui(&self, port: Arc<dyn UiPort>) {
        *self.ui.write() = Some(port.clone());
        // What was placed before a client existed: hidden chrome, a resumed
        // session's placements, the manifests' loading placements.
        self.placing.attach(&*port);
        for (ext, key, text) in std::mem::take(&mut *self.early_status.lock()) {
            port.status(&ext, &key, text.as_deref());
        }
        for (ext, level, text) in std::mem::take(&mut *self.early_notes.lock()) {
            port.notify(&ext, level, &text);
        }
    }

    /// `prompt.stage`: `text` into the person's input, as `by`'s. Nothing
    /// when no client is there to take it.
    pub fn stage(&self, by: &str, text: &str) {
        if let Some(ui) = self.ui() {
            ui.stage(by, text);
        }
    }

    /// A notice, or held until a client exists (at most [`EARLY_NOTES_MAX`]).
    pub(crate) fn notify(&self, ext: &str, level: NotifyLevel, text: &str) {
        if let Some(ui) = self.ui() {
            return ui.notify(ext, level, text);
        }
        let mut held = self.early_notes.lock();
        if held.len() < EARLY_NOTES_MAX {
            held.push((ext.to_owned(), level, text.to_owned()));
        } else {
            tracing::warn!(target: "orrery.ext", ext, text, "notice dropped: no client yet and the hold is full");
        }
    }

    /// A status segment, or held until a client exists (latest per key).
    pub(crate) fn status(&self, ext: &str, key: &str, text: Option<&str>) {
        if let Some(ui) = self.ui() {
            return ui.status(ext, key, text);
        }
        let mut held = self.early_status.lock();
        held.retain(|(e, k, _)| !(e == ext && k == key));
        held.push((ext.to_owned(), key.to_owned(), text.map(str::to_owned)));
    }
    /// The supervisor's timers.
    pub fn set_timers(&self, host: Arc<dyn TimerHost>) {
        *self.timers.write() = Some(host);
    }
    /// The person sent input: every extension's `limits.extensionRuns` count
    /// starts again.
    pub fn person_input(&self) {
        self.runs.lock().clear();
    }

    fn run(&self) -> Result<Arc<dyn RunPort>, String> {
        self.run.read().clone().ok_or_else(|| {
            "this host has no run to send to: `Ports::set_run` was not called".to_owned()
        })
    }
    fn ui(&self) -> Option<Arc<dyn UiPort>> {
        self.ui.read().clone()
    }
    fn inbox(&self) -> Option<Arc<Inbox>> {
        self.run
            .read()
            .as_ref()
            .and_then(|r| r.inbox())
            .filter(|i| i.is_open())
    }
    /// Publish a frame event, when a client is there to draw it.
    /// The next segment event's place in order, from 1.
    pub(crate) fn next_seq(&self) -> orrery_proto::Seq {
        orrery_proto::Seq(self.seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1)
    }

    pub(crate) fn event(&self, event: orrery_proto::Event) {
        if let Some(ui) = self.ui() {
            ui.event(event);
        }
    }
}

/// Every facade, over one set of deps.
pub struct HostFacades {
    deps: FacadeDeps,
    /// Weak: the registry holds this.
    offers: Weak<ExtRegistry>,
    ports: Arc<Ports>,
    /// Model calls per extension in its current turn.
    calls: Mutex<HashMap<String, (TurnId, u64)>>,
    /// What each extension spent with no run paying, in micro-USD.
    spent: Mutex<HashMap<String, u64>>,
    /// Holds timers keep on the run, by `(ext, timer)`.
    holds: Arc<Mutex<HashMap<(String, u64), Hold>>>,
}

/// Set every facade on `offers`; the ports to wire later.
pub fn install(offers: &Arc<ExtRegistry>, deps: FacadeDeps) -> Arc<Ports> {
    let ports = Arc::new_cyclic(|me| Ports {
        placing: ui::Placing::new(
            deps.placements.clone(),
            deps.policy.clone(),
            Some(deps.recorder.clone()),
            Arc::downgrade(offers),
            &deps.limits,
            me.clone(),
        ),
        ..Ports::default()
    });
    let host = Arc::new(HostFacades {
        deps,
        offers: Arc::downgrade(offers),
        ports: Arc::clone(&ports),
        calls: Mutex::default(),
        spent: Mutex::default(),
        holds: Arc::default(),
    });
    offers.set_run(host.clone());
    offers.set_model(host.clone());
    offers.set_session(host.clone());
    offers.set_tools(host.clone());
    offers.set_ui(host.clone());
    offers.set_timers(host);
    ports
}

impl HostFacades {
    /// The session's main model, as `provider:model`.
    fn session_model(&self) -> String {
        format!("{}:{}", self.deps.provider.id(), self.deps.kernel.model())
    }

    /// `ext`'s `[extensions.<id>]` settings.
    fn config_of(&self, ext: &str) -> serde_json::Value {
        self.offers
            .upgrade()
            .map_or_else(|| serde_json::json!({}), |o| o.config_of(ext))
    }
}

fn ext_id(ext: &str) -> Result<orrery_proto::ExtId, String> {
    orrery_proto::ExtId::new(ext).map_err(|e| format!("`{ext}` is not an extension id: {e}"))
}
