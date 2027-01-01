//! The thin host (decision 0141 §2): the node exposed to JSX through each
//! surface's host channel (`host.call` / `host.on` in TSX).
//!
//! The shell's channel answers `orrery.request` (any node request), and the
//! app's own calls (`orrery.launchers`, `orrery.extensions`, …). A view's
//! channel answers only `orrery.view` and `orrery.app`, and fills `ext` and
//! `surface` itself (decision 0143 §2): a view cannot claim another's id,
//! because its channel is its own.

use parking_lot::Mutex;
use std::{collections::HashMap, path::PathBuf, sync::Arc};

use base64::Engine as _;
use nsh_engine::{HostCall, HostChannel};
use serde_json::{Value, json};

use crate::node::{CallError, Listener, Node};
use crate::window::pass::QUIT_ANSWER;
use orrery_ext_api::ActionDescriptor;
use orrery_proto::terminal::plain_line;

/// A view block on screen, in cells, as the shell laid it out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub key: String,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    /// The radius of each corner in points, from the top left on, clockwise: a view's in the round frame it fills, a
    /// card's of its own. 0 is square.
    pub round: [u16; 4],
}

/// What the shell laid out for the views, as the window's loop reads it on every pass (every
/// 50 ms while seen). It sits behind one `Arc` in [`Shared::screen`]: a pass takes the `Arc` (no copy) and a pass
/// that finds the same one (`Arc::ptr_eq`) has nothing new. A write goes through `Arc::make_mut`, which gives a new
/// one while a pass holds the old: no write can be missed, since there is no other way in (audit 2026-12-17 P10).
#[derive(Clone, Debug, Default)]
pub struct Screen {
    pub blocks: Vec<Block>,
    /// The open popup's whole frame (title row included), keyed by its view: drawn last, over the body dimmed.
    pub popup: Option<Block>,
    /// The footer views: a press on one reaches it without taking the keys from the agent.
    pub footers: Vec<String>,
    /// Where the shell draws an open menu (and its submenu), in its units: cut out of every view's window over it,
    /// so the menu shows over the views while they stay on screen (`orrery.menus`).
    pub menus: Vec<Block>,
    /// The view block keys go to, or the shell: as the shell says, and as the window saw them move since
    /// ([`crate::window::pass::Pass::keys_moved`]).
    pub view_focus: Option<String>,
    /// Every open extension pane, as the desktop's shell names them (`orrery.panes`): `[{ key, ext, pane, id, place? }]`.
    /// `place`: it fills a folder of its own, so it is beside no session ([`beside_no_session`]).
    /// The window's pass makes a view copy for each.
    pub panes: Value,
}

impl Shared {
    /// The screen to write: a new one when a pass holds the last (see [`Screen`]).
    pub fn screen_mut(&mut self) -> &mut Screen {
        Arc::make_mut(&mut self.screen)
    }
}

/// The files not saved, as the shell last said (`orrery.unsaved`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unsaved {
    /// A name each, to show; empty: everything is saved.
    pub names: Vec<String>,
    /// Grows with each change: a Discard names the list it was given for.
    pub rev: u64,
}

/// What the shell, the views and the node's frames share.
#[derive(Default)]
pub struct Shared {
    /// The focused tab, as the shell posted it: `{ terminal, cwd, machine, name }`.
    pub focus: Value,
    /// The session of each view that has one of its own, by its key (`orrery.focus`): a tab as `focus` is, null for none,
    /// or `{ gone: true, session?, machine? }`. A view that is not in it follows `focus` ([`session_for`]).
    pub own: Value,
    /// Every tab, for the views' `tabs()`.
    pub tabs: Value,
    /// The desktop's tabs as its shell posted them with `orrery.focus` (decision 0184 §4): `{ folders, tabs, panes,
    /// sessions, folder, tab }`, passed to the views as `desk`.
    pub desk: Value,
    /// What each tab's needs-you asks, by its id (`{ "t-01": "Claude needs your permission to use Bash" }`): for a
    /// notification's body only, never told to the views (decision 0173 §7).
    pub ask_texts: Value,
    /// `{ colour }`, for the views' `theme()`.
    pub theme: Value,
    /// Where the shell put the views, read by the window's loop on every pass: see [`Screen`].
    pub screen: Arc<Screen>,
    pub quit: bool,
    /// The window comes in front at the next pass: what is asked is drawn there.
    pub front: bool,
    /// When the shell was asked about a quit ([`Core::ask_quit`]), until it says it heard.
    pub quit_asked: Option<std::time::Instant>,
    /// `None`: the shell has not said yet.
    pub unsaved: Option<Unsaved>,
    /// Views to load again (the shell's Reload).
    pub reload: Vec<String>,
    /// A node took the sessions' folders (`sessions.folders`, decision 0177): the views refused `outside` load again,
    /// so a pane restored before that post (Files at start) reads a stopped session's folder (audit A21).
    pub folders_told: bool,
    /// The shell's last `sessions.folders` request for this computer's node, kept so every node the app reaches is
    /// told it before a view asks ([`Core::tell_folders`]). Bounded: one request, replaced by the next.
    pub folders: Option<Value>,
    /// The direct chords the shell listens for now (`orrery.chords`), as `[keys.bind]` spells them: the window
    /// catches these before the focused view or terminal hears them. Empty while a screen has the keys.
    pub chords: Vec<String>,
    /// The extensions changed (an install): read them again.
    pub rescan: bool,
    /// The window loads no view yet: the node is still being reached (the desktop's boot screen). A view asks the
    /// node as it loads, and before the node is there it would only hear "not connected".
    pub hold_views: bool,
    /// Every machine as the shell lists them (`orrery.focus`), for a view's `machines()`.
    pub machines: Value,
    /// The views as the shell lists them (`views` event, `orrery.views`).
    pub views: Value,
    /// `orrery ade import --check --json`, or the answer since (decision 0159).
    pub migration: Option<Value>,
    /// `[[projects]]` and `[[agents]]` of `config-ade.toml`, and the agents' sessions.
    pub saved: crate::saved::Saved,
}

/// What the host keeps for the loaded views, under its own lock ([`Core::registry`]), apart from the shell-posted
/// state in [`Shared`] that the window's loop reads on every pass.
///
/// Lock order: [`Shared`] first, then [`ViewRegistry`]. Code that needs both takes `shared` and then `registry`, and
/// never locks `shared` while it holds `registry`.
#[derive(Default)]
pub struct ViewRegistry {
    /// The views' channels, by key, for frames and broadcasts.
    pub channels: HashMap<String, HostChannel>,
    /// The commands views declared (`{ key, ext, name }`): a shell that starts again asks for them
    /// (`orrery.viewCommands`), since a view declares its commands once, as it loads. A view that is gone takes
    /// its own with it ([`Core::forget_views`]).
    pub commands: Vec<Value>,
    /// Every installed extension's `[action.<id>]` descriptors, by extension (decision 0186 §6): known before any view
    /// loads. Filled each time the installed extensions are read ([`Core::installed`]).
    pub manifest_actions: Vec<(String, ActionDescriptor)>,
    /// The app's own described actions (`orrery.feedback`), extension `orrery`: [`Core::host_action`].
    host_actions: Vec<(ActionDescriptor, HostAction)>,
    /// Described actions' calls on their way, by call id: answered by the view's `answer`, else after 30 s.
    calls: HashMap<String, ActionCall>,
    next_call: u64,
    /// Refused machine calls, by view key, for its block.
    pub refused: Vec<(String, Value)>,
    /// A view's `run` / `openTab`, waiting for the shell's `orrery.answer`: by ask id, the asking view's key and
    /// its reply.
    pub asks: HashMap<String, (String, Reply)>,
    pub next_ask: u64,
    /// What `openTab(surface, props)` gave each view, by key (`props()`).
    pub props: HashMap<String, Value>,
    /// The file watches the views hold, each with the node it lives in (`watches.rs`).
    pub watches: crate::watches::Watches,
    /// `shared(key)`, per extension.
    kv: HashMap<(String, String), Value>,
    /// `stored(key)`, per extension, as last read from or written to its file ([`crate::stored`]).
    stored: HashMap<String, serde_json::Map<String, Value>>,
    /// The extensions whose file could not be read: their views were given nothing ([`Core::load_stored`]).
    unread: std::collections::HashSet<String>,
    /// Each view's pane state (`desk.self.status`), checked, by its key: a shell that starts again reads it
    /// (`orrery.viewStatus`). Forgotten with its view ([`Core::forget_views`]).
    pub status: HashMap<String, Value>,
    /// The notices' actions waiting for a press, oldest first, at most [`NOTICE_ACTIONS`]: the id the shell holds
    /// (unguessable), the view's key, the view's own id for its `run`.
    notices: std::collections::VecDeque<(String, String, String)>,
}

/// The most notice actions kept for a press: a newer one pushes the oldest out (the footer shows one at a time).
pub const NOTICE_ACTIONS: usize = 8;

/// An id no view can guess: 128 bits from two randomly keyed hashers (std seeds each from the OS), not a count.
fn unguessable() -> String {
    use std::hash::{BuildHasher, Hasher};
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut a = std::collections::hash_map::RandomState::new().build_hasher();
    a.write_u128(nanos);
    let mut b = std::collections::hash_map::RandomState::new().build_hasher();
    b.write_u64(a.finish());
    format!("n-{:016x}{:016x}", a.finish(), b.finish())
}

impl ViewRegistry {
    /// Keeps the view `key`'s notice action (`run`: the view's own id for it) for a press; answers the id the shell
    /// sends back. Past [`NOTICE_ACTIONS`] the oldest goes.
    pub fn offer_notice(&mut self, key: &str, run: &str) -> String {
        let id = unguessable();
        self.notices
            .push_back((id.clone(), key.to_owned(), run.to_owned()));
        while self.notices.len() > NOTICE_ACTIONS {
            self.notices.pop_front();
        }
        id
    }

    /// The press of the notice action `id`, once: the owning view's key and its own id; `None` for an id not kept
    /// (pressed already, pushed out, its view gone, or made up).
    pub fn notice_pressed(&mut self, id: &str) -> Option<(String, String)> {
        let at = self.notices.iter().position(|(i, _, _)| i == id)?;
        self.notices.remove(at).map(|(_, key, run)| (key, run))
    }

    /// Sends `event` to every view of extension `ext`.
    fn tell(&self, ext: &str, event: &str, data: &Value) {
        let prefix = format!("{ext}:");
        for (key, channel) in &self.channels {
            if key.starts_with(&prefix) {
                let _ = channel.send(event, data.clone());
            }
        }
    }

    /// Keeps the view `key`'s ask for the shell's `orrery.answer`, under a new ask id.
    pub(crate) fn ask(&mut self, key: &str, reply: Reply) -> String {
        self.next_ask += 1;
        let id = format!("ask-{}", self.next_ask);
        self.asks.insert(id.clone(), (key.to_owned(), reply));
        id
    }
}

/// The app's action that reloads the extensions ([`Core::reload_extensions`]), as `orrery command` names it.
pub const RELOAD_ACTION: &str = "orrery.extensions.reload";

/// How long a described action's call waits for its view to load and answer.
const ACTION_ANSWER: std::time::Duration = std::time::Duration::from_secs(30);

/// A described action the app answers itself, in Rust ([`Core::host_action`]): its checked input, the caller, the
/// reply. It answers within the node's 40 s itself: no 30 s timer runs for it.
pub type HostAction = Arc<dyn Fn(Value, Value, Reply) + Send + Sync>;

/// One described action's call (decision 0186), until its view answers.
struct ActionCall {
    action: ActionDescriptor,
    ext: String,
    input: Value,
    caller: Value,
    reply: Reply,
    /// The view it was sent to; `None` while no view of `ext` has declared it yet.
    key: Option<String>,
}

/// An action the app knows (decision 0186 §6), as [`Core::actions`] lists it. Its id and `exposed` are the
/// descriptor's.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct ActionInfo {
    /// The extension whose view runs it.
    pub ext: String,
    /// `id`, `title`, `description`, `input`, `returns`, `exposed`.
    pub action: ActionDescriptor,
    /// A view has declared its handler. A manifest's action is listed before, and a call to it waits for its view.
    pub loaded: bool,
}

/// The app's side of every channel.
#[derive(Clone)]
pub struct Core {
    pub rt: tokio::runtime::Handle,
    pub node: Arc<Mutex<Option<Node>>>,
    /// Traced in the log while `[log] trace` is on ([`crate::log::Shell`]).
    pub shell: crate::log::Shell,
    pub shared: Arc<Mutex<Shared>>,
    /// The views' channels, commands, calls, asks, props, values and watches; locked after `shared`, never before
    /// ([`ViewRegistry`]).
    pub registry: Arc<Mutex<ViewRegistry>>,
    pub workspace: PathBuf,
    /// JSON surfaces, their feeds and rules (decision 0155).
    pub surfaces: Arc<crate::surfaces::Runner>,
    /// Each shown terminal's subscription and its output on its way to the shell ([`Term`]), by the shell's id
    /// (`t-01`, `<machine>/t-01`), apart from `shared`, which the window's loop locks on every pass.
    terms: Arc<Mutex<HashMap<String, Term>>>,
    /// Bumped by each [`Self::listener`], made for each node connection: a new one hears `actions.serve` again.
    links: Arc<std::sync::atomic::AtomicU64>,
    /// The installed extensions as last read ([`Self::installed`]).
    installed: Arc<crate::cache::Cache<(), (), Exts>>,
    /// The comments of every session (decision 0217): locked on [`crate::stored::later`]'s worker alone, since a write
    /// syncs the disk.
    pub(crate) threads: Arc<Mutex<crate::threads::Store>>,
    /// This window's own word for its node (decision 0218), which gives it back with a call only once the caller's proof
    /// held: a caller never sees it, and an older node never sends it.
    seal: Arc<str>,
    /// The node checks who calls (`proves`, its answer to `actions.serve`); false until it said so.
    pub(crate) proves: Arc<std::sync::atomic::AtomicBool>,
    /// Orrery's own agent open in a tab: its session's id, to the tab's ([`crate::session`]).
    pub(crate) own_sessions: Arc<Mutex<HashMap<String, String>>>,
    /// A test's own Orrery home ([`Self::home`]).
    pub(crate) home: Option<PathBuf>,
}

/// The installed extensions as one read of the disk found them ([`Core::installed`]).
pub struct Exts {
    /// The person's and the workspace's ([`crate::extensions::scan`]).
    pub scanned: Vec<crate::extensions::Installed>,
    /// The ones that would not load.
    pub broken: Vec<crate::extensions::Broken>,
    /// Orrery's own ([`crate::extensions::shipped`]).
    pub shipped: Vec<crate::extensions::Installed>,
    /// The ones whose views the app runs ([`crate::extensions::with_views`]).
    pub views: Vec<crate::extensions::Installed>,
}

impl Exts {
    /// Every extension with views, turned off or not ([`crate::extensions::with_views`]), from this read: no disk.
    /// For a caller that runs often or on the UI thread (a menu opened, the Loaded switch): the scan it replaces
    /// took 9 ms for 15 extensions in a release build, over half a frame.
    pub fn with_views(&self) -> Vec<crate::extensions::Installed> {
        let copy = |i: &crate::extensions::Installed| crate::extensions::Installed {
            id: i.id.clone(),
            dir: i.dir.clone(),
            dev: i.dev,
            workspace: i.workspace,
            manifest: i.manifest.clone(),
        };
        let mut views: Vec<_> = self.scanned.iter().map(copy).collect();
        crate::extensions::add_shipped_views(&mut views, self.shipped.iter().map(copy).collect());
        views
    }

    fn read(workspace: &std::path::Path) -> Self {
        let (scanned, broken) = crate::extensions::scan(workspace);
        let shipped = crate::extensions::shipped();
        let mut read = Self {
            scanned,
            broken,
            shipped,
            views: Vec::new(),
        };
        let mut views = read.with_views();
        // Turned off with Loaded (`[extensions.<id>] enabled = false`): no view and no pane, at start and live alike.
        let off = crate::enabled::turned_off(workspace);
        views.retain(|i| !off.contains(&i.id));
        read.views = views;
        read
    }
}

/// A terminal as the host streams it: its subscription ([`crate::attach`]) and its batching ([`Outbox`]).
#[derive(Default)]
struct Term {
    sub: crate::attach::Sub,
    out: Outbox,
}

impl Core {
    pub fn new(rt: tokio::runtime::Handle, workspace: PathBuf) -> Self {
        Self {
            rt,
            node: Arc::default(),
            shell: crate::log::Shell::default(),
            shared: Arc::default(),
            registry: Arc::default(),
            workspace,
            surfaces: Arc::default(),
            terms: Arc::default(),
            links: Arc::default(),
            installed: Arc::new(crate::cache::Cache::new(1)),
            threads: Arc::default(),
            seal: unguessable().into(),
            proves: Arc::default(),
            own_sessions: Arc::default(),
            home: None,
        }
    }

    /// Where what the app keeps for its views is.
    pub(crate) fn home(&self) -> Option<PathBuf> {
        self.home.clone().or_else(orrery_config::layer::user_dir)
    }

    fn node(&self) -> Option<Node> {
        self.node.lock().clone()
    }

    /// The installed extensions, read from disk only the first time and after [`Self::refresh_installed`]: an
    /// install, a removal, the extensions screen opened. Never call it with `shared` locked.
    pub fn installed(&self) -> Arc<Exts> {
        self.installed.get(&(), (), || self.read_installed())
    }

    /// Tells `node` the folders the shell last sent (`sessions.folders`), before it is the app's node and a view asks
    /// it for a file. A node only knows what it was told: one reached after the shell sent them (a slow start, a node
    /// replaced after an update or started again) knew none, and refused every stopped session's folder until the
    /// sessions changed. An older node that does not take the request answers so; nothing changes there.
    pub async fn tell_folders(&self, node: &Node) {
        let Some(request) = self.shared.lock().folders.clone() else {
            return;
        };
        let _ = folders_told(&self.shared, node.request(request).await);
    }

    /// Makes `node` the app's node, told the sessions' folders first ([`Self::tell_folders`]): in this order, so no
    /// view can ask it for a file before it knows them. The one way a client that reaches its node after its window
    /// opened (the desktop's start, a node replaced) sets it.
    pub async fn take_node(&self, node: Node) {
        self.tell_folders(&node).await;
        *self.node.lock() = Some(node);
    }

    /// The installed extensions read from disk again, kept for every reader after; off the UI thread where it can.
    pub fn refresh_installed(&self) -> Arc<Exts> {
        crate::extensions::forget_detected();
        self.installed.put((), (), self.read_installed())
    }

    /// The one reload of extensions every entry point uses (an install, a removal, the Loaded switch,
    /// [`RELOAD_ACTION`]): read from disk again, then [`Self::rescan_views`]. Off the UI thread: it reads the disk.
    /// The number of installed extensions (the person's and the workspace's).
    pub fn reload_extensions(&self) -> usize {
        let exts = self.refresh_installed();
        self.rescan_views();
        // The JSON surfaces follow too (sent as `surfaces`): the shell asks for them only when the views changed,
        // so a surfaces-only extension never started.
        self.surfaces.sync(self);
        exts.scanned.len()
    }

    /// Every client's views are listed again at its next pass, from the list as last read: a view whose files moved
    /// loads again, a new one opens, a gone or turned-off one closes. The loop is woken for it.
    fn rescan_views(&self) {
        self.shared.lock().rescan = true;
        let _ = self.shell.send("extensions.changed", json!({}));
    }

    /// Adds [`RELOAD_ACTION`] to the app's actions: [`Self::reload_extensions`] for an agent or `orrery command`,
    /// after an install made outside the window. Answers `{ extensions }`.
    pub(crate) fn serve_reload(&self) {
        let core = self.clone();
        let handler: HostAction = Arc::new(move |_input, _caller, reply| {
            let core = core.clone();
            // Off the caller's thread: it reads the disk.
            std::thread::spawn(move || {
                reply(Ok(json!({ "extensions": core.reload_extensions() })));
            });
        });
        let descriptor = json!({
            "title": "Reload extensions",
            "description": "Reads the installed extensions again and shows their views in every session, without a restart.",
            "exposed": true,
            "returns": { "extensions": "number" },
        });
        if let Err(e) = self.host_action(RELOAD_ACTION, &descriptor, handler) {
            crate::log::warn(
                "host",
                &format!("`{RELOAD_ACTION}` is not offered to agents: {e}"),
            );
        }
    }

    /// The described actions are known from the manifests, before any view loads (decision 0186 §6), wherever the
    /// views are read: the terminal's and the window's alike.
    fn read_installed(&self) -> Exts {
        let exts = Exts::read(&self.workspace);
        self.registry.lock().manifest_actions = exts
            .views
            .iter()
            .flat_map(|i| {
                i.manifest
                    .described
                    .iter()
                    .map(|a| (i.id.clone(), a.clone()))
            })
            .collect();
        exts
    }

    /// What the host keeps for views, without the views a rescan closed (`gone`, by key: a closed pane's copy, a
    /// removed extension's view) and, for `shared(key)`, kept only for the installed extensions (`exts`): their
    /// commands, props, refusals and asks go (an ask is answered that its view closed), a closed pane's own values too
    /// (`shared("…@<pane>")`), their described calls wait
    /// for a view that declares them again, and their watches are stopped in the node that holds them. Only keys a
    /// rescan held are cut: what arrives for a pane before its copy is made (its props) stays.
    pub fn forget_views(
        &self,
        gone: &std::collections::HashSet<String>,
        exts: &std::collections::HashSet<String>,
    ) {
        let dead = |k: &str| gone.contains(k);
        let mut s = self.registry.lock();
        s.commands.retain(|c| !c["key"].as_str().is_some_and(dead));
        s.props.retain(|k, _| !dead(k));
        s.refused.retain(|(k, _)| !dead(k));
        // `<ext>:<pane>@<id>`: the panes that closed.
        let panes: Vec<(&str, &str)> = gone
            .iter()
            .filter_map(|k| Some((k.split_once(':')?.0, k.rsplit_once('@')?.1)))
            .collect();
        s.kv.retain(|(e, name), _| {
            let pane = name.rsplit_once('@').map(|(_, id)| (e.as_str(), id));
            exts.contains(e) && !pane.is_some_and(|p| panes.contains(&p))
        });
        s.stored.retain(|e, _| exts.contains(e));
        s.unread.retain(|e| exts.contains(e));
        let unset: Vec<String> = s.status.keys().filter(|k| dead(k)).cloned().collect();
        for k in &unset {
            s.status.remove(k);
        }
        s.notices.retain(|(_, key, _)| !dead(key));
        for c in s.calls.values_mut() {
            if c.key.as_deref().is_some_and(dead) {
                c.key = None;
            }
        }
        let asked: Vec<String> = s
            .asks
            .iter()
            .filter(|(_, (k, _))| dead(k))
            .map(|(id, _)| id.clone())
            .collect();
        let closed: Vec<Reply> = asked
            .iter()
            .filter_map(|id| s.asks.remove(id))
            .map(|(_, r)| r)
            .collect();
        let dropped = s.watches.drop_views(|v| !dead(v));
        drop(s);
        // The shell's copy goes with it: its map never outlives the views.
        for key in unset {
            let _ = self
                .shell
                .send("view.status", json!({ "key": key, "status": null }));
        }
        for reply in closed {
            reply(Err(CallError::fault(
                "its view closed before the window answered",
            )
            .to_string()));
        }
        unwatch(dropped);
        crate::threads::unfollow(self, gone.iter().cloned().collect());
    }

    /// The view `key` loads again (Reload, a save, a new look): its old VM's watches end with it, stopped in their
    /// node; the new one watches again by itself.
    pub fn view_reloaded(&self, key: &str) {
        let dropped = self.registry.lock().watches.drop_views(|v| v != key);
        unwatch(dropped);
        crate::threads::unfollow(self, vec![key.to_owned()]);
    }

    /// The node a shell's terminal id streams from (`<machine>/t-01` is another machine's), and its id there.
    fn node_for(&self, key: &str) -> Option<(Node, String)> {
        match key.split_once('/') {
            Some((machine, id)) => crate::machines::node(machine).map(|n| (n, id.to_owned())),
            None => self.node().map(|n| (n, key.to_owned())),
        }
    }

    /// `terminal.attach` for the shell's terminal `key`, on `node` (decision 0166): asked with `v: 2`; the
    /// snapshot (or an older node's replay) and what follows reach the shell as `terminal.output`, in order. The
    /// shell is answered without the snapshot.
    pub(crate) fn attach(&self, key: &str, node: Option<Node>, request: Value, reply: Reply) {
        if node.is_some() {
            self.terms
                .lock()
                .entry(key.to_owned())
                .or_default()
                .sub
                .begin();
        }
        self.send_attach(key.to_owned(), node, request, reply);
    }

    /// As [`Self::attach`], the subscription already waiting for it.
    fn send_attach(&self, key: String, node: Option<Node>, mut request: Value, reply: Reply) {
        request["v"] = json!(2);
        let core = self.clone();
        let node2 = node.clone();
        self.forward_to(node, reply, request, move |answer| {
            let mut terms = core.terms.lock();
            match (terms.get_mut(&key), &answer) {
                (Some(term), Ok(value)) => {
                    let takes = term.sub.attached(value);
                    let states = core.deliver(&key, term, takes);
                    drop(terms);
                    core.agent_states(&states);
                }
                (Some(term), Err(_)) => term.sub.failed(),
                // Detached while the attach was on its way: the subscription it made ends too.
                (None, Ok(value)) => {
                    if let (Some(node), Some(sub)) = (node2, value["sub"].as_u64()) {
                        node.post(&json!({ "t": "terminal.detach", "sub": sub }));
                    }
                }
                (None, Err(_)) => {}
            }
            answer.map(|mut v| {
                if let Some(o) = v.as_object_mut() {
                    o.remove("snapshot");
                }
                v
            })
        });
    }

    /// `terminal.detach` for the shell's terminal `key`: its subscription ends (the node's id for it is the
    /// host's); a terminal streamed without one (an older node) answers at once.
    pub(crate) fn detach(&self, key: &str, node: Option<Node>, reply: Reply) {
        let gone = self.terms.lock().remove(key);
        match gone.and_then(|t| t.sub.sub()) {
            Some(sub) => self.forward_to(
                node,
                reply,
                json!({ "t": "terminal.detach", "sub": sub }),
                |r| r,
            ),
            None => reply(Ok(json!({}))),
        }
    }

    /// `machine` has a new link: the subscriptions of the last one ended with it. Their numbers start again on a node
    /// started again, where an acknowledgement or a detach with an old one would reach another window's.
    pub(crate) fn forget_streams(&self, machine: &str) {
        let prefix = format!("{machine}/");
        self.terms.lock().retain(|key, _| !key.starts_with(&prefix));
    }

    /// What `takes` say, done for the shell's terminal `key`; the agent states sent, for
    /// [`Self::agent_states`] once the lock is let go.
    fn deliver(&self, key: &str, term: &mut Term, takes: Vec<crate::attach::Take>) -> Vec<String> {
        use crate::attach::Take;
        let now = std::time::Instant::now();
        let mut states = Vec::new();
        for take in takes {
            match take {
                Take::Reset { bytes, seq } => {
                    term.out.reset();
                    self.push(key, term, &bytes, seq, now);
                }
                Take::Bytes { bytes, seq } => self.push(key, term, &bytes, seq, now),
                // What it printed first reaches the shell first: an exit never passes its last output.
                Take::Size { cols, rows } => {
                    self.flush(key, term, now);
                    let _ = self.shell.send(
                        "terminal.size",
                        json!({ "terminal": key, "cols": cols, "rows": rows }),
                    );
                }
                Take::Frame(frame) => {
                    self.flush(key, term, now);
                    let t = frame["t"].as_str().unwrap_or_default().to_owned();
                    if t == "terminal.state"
                        && let Some(state) = frame["state"].as_str()
                    {
                        states.push(state.to_owned());
                    }
                    let _ = self.shell.send(t, frame);
                }
                Take::Reattach => {
                    if let Some((node, id)) = self.node_for(key) {
                        let request = json!({ "t": "terminal.attach", "terminal": id });
                        self.send_attach(key.to_owned(), Some(node), request, Box::new(|_| {}));
                    }
                }
            }
        }
        states
    }

    /// An agent's `working` and `done` are JSON surfaces' `turn.start` and `turn.end`.
    fn agent_states(&self, states: &[String]) {
        for state in states {
            self.surfaces.agent_state(self, state);
        }
    }

    /// A chunk into `term`'s outbox: sent now, or by a timer within a frame.
    fn push(&self, key: &str, term: &mut Term, bytes: &[u8], seq: u64, now: std::time::Instant) {
        match term.out.push(bytes, seq, now) {
            Some(Ok(())) => self.flush(key, term, now),
            Some(Err(wait)) => {
                let (core, key) = (self.clone(), key.to_owned());
                self.rt.spawn(async move {
                    tokio::time::sleep(wait).await;
                    let mut terms = core.terms.lock();
                    if let Some(term) = terms.get_mut(&key) {
                        core.flush(&key, term, std::time::Instant::now());
                    }
                });
            }
            None => {}
        }
    }

    /// What waits in `term`'s outbox, to the shell as one `terminal.output` (sent with the lock held, so the
    /// events keep the chunks' order), and acknowledged to the node: one ack a send, the latest chunk.
    fn flush(&self, key: &str, term: &mut Term, now: std::time::Instant) {
        let (text, reset) = term.out.take(now);
        if text.is_empty() && !reset {
            return;
        }
        let mut event = json!({ "terminal": key, "seq": term.out.seq, "text": text });
        if reset {
            event["reset"] = json!(true);
        }
        let _ = self.shell.send("terminal.output", event);
        if let (Some(sub), Some((node, _))) = (term.sub.sub(), self.node_for(key)) {
            node.post(&json!({ "t": "terminal.ack", "sub": sub, "seq": term.out.seq }));
        }
    }

    /// What the node sends that is not a reply, routed: terminal frames to the
    /// shell (decoded to text), a watch's changes to the view that holds it.
    pub fn listener(&self) -> Listener {
        self.links
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // Another node, until it says: `serve_actions` asks each new connection.
        self.proves
            .store(false, std::sync::atomic::Ordering::Relaxed);
        let shell = self.shell.clone();
        let registry = Arc::clone(&self.registry);
        let core = self.clone();
        Arc::new(move |frame: Value| {
            let t = frame["t"].as_str().unwrap_or_default().to_owned();
            let terminal = frame["terminal"].as_str().unwrap_or_default().to_owned();
            match t.as_str() {
                // `terminal.state` (decision 0151): what the CLI is doing, also after a snapshot.
                "terminal.output" | "terminal.resync" | "terminal.size" | "terminal.exit"
                | "terminal.state" | "terminal.renamed" => {
                    let mut terms = core.terms.lock();
                    // A terminal never attached here, or detached since (a late frame): it passes as it comes, and
                    // no entry is made for it (one a terminal ever heard of would never go).
                    let mut loose = Term::default();
                    let term = terms.get_mut(&terminal).unwrap_or(&mut loose);
                    let takes = term.sub.frame(&frame);
                    let states = core.deliver(&terminal, term, takes);
                    drop(terms);
                    core.agent_states(&states);
                }
                "node.lost" => {
                    crate::log::warn("node", "the link to this computer's node is lost");
                    registry.lock().watches.forget_gone();
                    core.surfaces.forget_gone();
                    let _ = shell.send(t, frame);
                }
                "view.changed" => {
                    let watch = frame["watch"].as_str().unwrap_or_default();
                    if core.surfaces.changed(watch) {
                        return;
                    }
                    let s = registry.lock();
                    for channel in s
                        .watches
                        .views(watch)
                        .iter()
                        .filter_map(|k| s.channels.get(k))
                    {
                        let _ = channel.send("view.changed", frame.clone());
                    }
                }
                "actions.call" => {
                    let mut frame = frame;
                    // An older node passes a caller's proof on as it came. Nothing here needs it, so nothing gets to see it.
                    if let Some(call) = frame.as_object_mut() {
                        call.remove("proof");
                    }
                    core.answer_call(&frame);
                }
                // AG-UI frames of a session: Orrery's own agent draws them in its tab.
                _ => {}
            }
        })
    }

    /// The person's quit from outside the window (the tray, cmd+Q, a Mac's menu and Dock): the window comes in front and
    /// the shell asks as its close does. One that does not say it heard is judged by the window's pass
    /// ([`QUIT_ANSWER`]): from `until` (Unix ms) on the answer was the system's box, so a shell that wakes later asks no
    /// second time.
    pub fn ask_quit(&self) {
        let left = {
            let mut s = self.shared.lock();
            s.front = true;
            let asked = s.quit_asked.get_or_insert_with(std::time::Instant::now);
            QUIT_ANSWER.saturating_sub(asked.elapsed())
        };
        let until = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            + left;
        let _ = self
            .shell
            .send("quit.ask", json!({ "until": until.as_millis() as u64 }));
    }

    /// The shell's handlers.
    pub fn serve_shell(&self) {
        let ch = &self.shell;
        let core = self.clone();
        ch.handle("orrery.request", move |call| {
            let mut request = call.data().clone();
            // New agent with a saved agent: its session is put in here, never in the shell.
            if request.get("saved").is_some() {
                let s = core.shared.lock();
                request = crate::saved::resume(request, &s.saved.sessions);
            }
            let terminal = request["terminal"].as_str().unwrap_or_default().to_owned();
            match request["t"].as_str() {
                Some("terminal.attach") => {
                    core.attach(&terminal, core.node(), request, reply_to(call))
                }
                Some("terminal.detach") => core.detach(&terminal, core.node(), reply_to(call)),
                Some("sessions.folders") => {
                    // Kept first, node or not: the next node reached is told them (`tell_folders`).
                    core.shared.lock().folders = Some(request.clone());
                    let shared = Arc::clone(&core.shared);
                    core.forward(call, request, move |r| folders_told(&shared, r));
                }
                _ => match withheld(&request) {
                    Some(why) => call.reject(why.to_string()),
                    None => {
                        let opens = request["t"] == "terminal.open";
                        let id = opens.then(|| core.saved_id(&request["name"])).flatten();
                        let c = core.clone();
                        let tied = move |r: Result<Value, CallError>| {
                            if let (Some(id), Ok(v)) = (id, &r)
                                && let Some(terminal) = v["terminal"].as_str()
                            {
                                crate::threads::tie(&c, terminal.to_owned(), id);
                            }
                            r
                        };
                        if !(opens && request.get("account").is_some()) {
                            return core.forward(call, request, tied);
                        }
                        // The name becomes variables, or nothing opens. Off the UI thread: it looks at the disk.
                        let core = core.clone();
                        std::thread::spawn(move || {
                            let node = core.node();
                            match crate::accounts::fill(&core, node.as_ref(), request) {
                                Ok(request) => core.forward_to(node, reply_to(call), request, tied),
                                Err(why) => call.reject(why),
                            }
                        });
                    }
                },
            }
        });
        let core = self.clone();
        ch.handle("orrery.input", move |call| {
            let text = call.data()["text"].as_str().unwrap_or_default();
            let request = json!({
                "t": "terminal.input",
                "terminal": call.data()["terminal"],
                "data": base64::engine::general_purpose::STANDARD.encode(text),
            });
            // Straight onto the node's connection, in the order typed (a task each let `echo` arrive as `ceo h`).
            if let Some(node) = core.node() {
                node.post(&request);
            }
        });
        // Needs you's Allow or Deny (decision 0173): `{ terminal, machine, launcher, ask, answer }`. The keys are the
        // launcher's `answers`, looked up here: the shell never sends them. The node types them only while that
        // question still holds; else it refuses with `not_asking`, passed on as it came.
        let core = self.clone();
        ch.handle("orrery.terminalAnswer", move |call| {
            let core = core.clone();
            std::thread::spawn(move || {
                let d = call.data().clone();
                let exts = core.installed();
                let launcher = d["launcher"].as_str().unwrap_or_default();
                let request = match crate::extensions::answer_keys(
                    &exts.scanned,
                    &exts.shipped,
                    launcher,
                    d["answer"].as_str().unwrap_or_default(),
                ) {
                    Ok(keys) => json!({
                        "t": "terminal.answer",
                        "terminal": d["terminal"],
                        "ask": d["ask"],
                        "input": base64::engine::general_purpose::STANDARD.encode(keys),
                    }),
                    Err(why) => return call.reject(CallError::fault(why).to_string()),
                };
                let node = match d["machine"].as_str() {
                    None | Some(crate::machines::LOCAL) => core.node(),
                    Some(m) => crate::machines::node(m),
                };
                core.forward_to(node, reply_to(call), request, |r| r);
            });
        });
        // Text plus Enter for a program (`sendText`): `{ terminal, machine, text, guard }`, answered once the node wrote
        // it, or refused it while the agent asks something.
        let core = self.clone();
        ch.handle("orrery.terminalSend", move |call| {
            let d = call.data();
            let request = json!({
                "t": "terminal.input",
                "terminal": d["terminal"],
                "data": base64::engine::general_purpose::STANDARD.encode(d["text"].as_str().unwrap_or_default()),
                "guard": d["guard"],
            });
            let node = match d["machine"].as_str() {
                None | Some(crate::machines::LOCAL) => core.node(),
                Some(m) => crate::machines::node(m),
            };
            core.forward_to(node, reply_to(call), request, |r| r);
        });
        // The window's mouse on a terminal whose program reads it, encoded as xterm does (`mouse_text`).
        ch.handle("orrery.mouse", |call| {
            let text = mouse_text(call.data());
            call.resolve(text.map_or(Value::Null, Value::from));
        });
        // `orrery.pasteImage`: a paste with no text in a session's terminal. The clipboard's PNG saved under
        // `<home>/tmp/paste` ([`paste_image`]). Old pastes go at start and at each one.
        ch.handle("orrery.pasteImage", |call| {
            std::thread::spawn(move || call.reply(paste_image()));
        });
        std::thread::spawn(|| {
            if let Some(home) = orrery_config::layer::user_dir() {
                prune_pasted(&paste_dir(&home), std::time::SystemTime::now());
            }
        });
        let core = self.clone();
        ch.handle("orrery.launchers", move |call| {
            let core = core.clone();
            std::thread::spawn(move || {
                let exts = core.installed();
                // `{ probe: false }`: the list as it is declared, nothing run (New session draws it while it checks).
                // `{ id }`: a session starts, so only its launcher is probed (the rest answer what is remembered).
                // `{ caller: true }`: it starts for an agent or an extension, so no repository's launcher is probed.
                let ask = call.data().clone();
                let list = crate::extensions::launchers_probing(
                    &exts.scanned,
                    &exts.shipped,
                    &|launcher: &str, workspace: bool| {
                        crate::extensions::probed(&ask, launcher, workspace)
                    },
                );
                call.resolve(Value::Array(list));
            });
        });
        let core = self.clone();
        ch.handle("orrery.extensions", move |call| {
            let core = core.clone();
            // Read from disk again, off the UI thread: the screen shows what is installed now (a CLI install too),
            // and every later reader gets it.
            std::thread::spawn(move || {
                let exts = core.refresh_installed();
                // Installed, updated or removed outside the window (`orrery install` in a session): the views follow
                // too. A rescan loads again only the views whose files moved, so asking every time costs a look at
                // each held view's folder, and an update at the same version is not missed.
                core.rescan_views();
                call.resolve(json!({
                    "installed": exts.scanned.iter().map(crate::extensions::describe).collect::<Vec<_>>(),
                    // Shipped views that need a consent before they run (Welcome offers them; `offered`).
                    "offered": crate::extensions::offered(&exts.scanned, &exts.shipped),
                    "broken": exts.broken.iter().map(|b| json!({ "id": b.id, "why": b.why })).collect::<Vec<_>>(),
                }));
            });
        });
        ch.handle("orrery.browse", |call| {
            std::thread::spawn(move || {
                call.reply(run_harness(&["--json", "ext", "browse"]).and_then(|out| {
                    serde_json::from_str(&out).map_err(|e| {
                        format!("`orrery ext browse --json` printed something else ({e})")
                    })
                }))
            });
        });
        let core = self.clone();
        let progress = ch.clone();
        ch.handle("orrery.install", move |call| {
            let id = call.data()["id"].as_str().unwrap_or_default().to_owned();
            let core = core.clone();
            let progress = progress.clone();
            std::thread::spawn(move || {
                // The consent was the app's dialog (decision 0144 §2): `--yes` is that answer.
                // Each step the CLI says on stderr is `install.progress { id, step, n, of }` as it comes.
                let result = run_install(&crate::node::harness_bin(), &id, &|step, n, of| {
                    let _ = progress.send(
                        "install.progress",
                        json!({ "id": id, "step": step, "n": n, "of": of }),
                    );
                });
                // Read here, off the UI thread; the views' rescan takes this list.
                core.reload_extensions();
                call.reply(result.map(|text| json!({ "text": text })));
            });
        });
        // `orrery.remove { id, purge }`: `orrery remove <id>` (`--purge-config` when `purge`), asked for on the
        // Add-ons screen.
        let core = self.clone();
        ch.handle("orrery.remove", move |call| {
            let id = call.data()["id"].as_str().unwrap_or_default().to_owned();
            let purge = call.data()["purge"].as_bool().unwrap_or(false);
            let core = core.clone();
            std::thread::spawn(move || {
                let mut argv = vec!["remove", id.as_str()];
                if purge {
                    argv.push("--purge-config");
                }
                let result = run_harness(&argv);
                core.reload_extensions();
                call.reply(result.map(|text| json!({ "text": text })));
            });
        });
        // `orrery.viewShared`: every value a view shared (`setShared`), for a shell that starts after it was set.
        let core = self.clone();
        ch.handle("orrery.viewShared", move |call| {
            let s = core.registry.lock();
            let all: Vec<Value> =
                s.kv.iter()
                    .map(|((ext, key), value)| json!({ "ext": ext, "key": key, "value": value }))
                    .collect();
            call.resolve(json!(all));
        });
        // `orrery.viewStatus`: every pane state the views set (`desk.self.status`), for a shell that starts after.
        let core = self.clone();
        ch.handle("orrery.viewStatus", move |call| {
            let s = core.registry.lock();
            let all: Vec<Value> = s
                .status
                .iter()
                .map(|(key, status)| json!({ "key": key, "status": status }))
                .collect();
            call.resolve(json!(all));
        });
        // `orrery.noticeAction { id }`: a notice's action pressed in the footer ([`Core::notice_pressed`]).
        let core = self.clone();
        ch.handle("orrery.noticeAction", move |call| {
            core.notice_pressed(call.data()["id"].as_str().unwrap_or_default());
        });
        let core = self.clone();
        ch.handle("orrery.chords", move |call| {
            let chords = call.data()["chords"]
                .as_array()
                // `ctrl+minus` and `ctrl+-` are one chord: kept as the window names the key (`-`).
                .map(|a| {
                    a.iter()
                        .filter_map(|c| c.as_str())
                        .map(|c| match c.strip_suffix("minus") {
                            Some(mods) if mods.is_empty() || mods.ends_with('+') => {
                                format!("{mods}-")
                            }
                            _ => c.to_owned(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            core.shared.lock().chords = chords;
            call.resolve(Value::Null);
        });
        let core = self.clone();
        ch.handle("orrery.viewCommands", move |call| {
            // A shell asks this as it starts. What views asked the shell before (`view.ask`) will never be
            // answered by the one that is gone: say so now, instead of leaving each to its 30 s timeout.
            let mut s = core.registry.lock();
            let left: Vec<Reply> = s.asks.drain().map(|(_, (_, reply))| reply).collect();
            let commands = json!(s.commands);
            drop(s);
            for reply in left {
                reply(Err(
                    "The window started again before it answered. Try again.".to_owned(),
                ));
            }
            call.resolve(commands);
        });
        let core = self.clone();
        ch.handle("orrery.views", move |call| {
            let views = core.shared.lock().views.clone();
            call.resolve(views);
        });
        let core = self.clone();
        ch.handle("orrery.blocks", move |call| {
            let blocks = call.data()["blocks"]
                .as_array()
                .map(|a| a.iter().filter_map(block).collect())
                .unwrap_or_default();
            let d = call.data();
            let mut s = core.shared.lock();
            let screen = s.screen_mut();
            screen.blocks = blocks;
            screen.popup = block(&d["popup"]);
            screen.footers = d["footers"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|k| k.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
        });
        let core = self.clone();
        ch.handle("orrery.menus", move |call| {
            let rects = call.data()["rects"]
                .as_array()
                .map(|a| a.iter().filter_map(block).collect())
                .unwrap_or_default();
            core.shared.lock().screen_mut().menus = rects;
        });
        let core = self.clone();
        ch.handle("orrery.processes", move |call| {
            let ext = call.data()["ext"].as_str().unwrap_or_default().to_owned();
            let core = core.clone();
            // The extensions are read from disk: not on the UI thread.
            std::thread::spawn(move || core.processes(&ext, reply_to(call)));
        });
        let core = self.clone();
        ch.handle("orrery.focus", move |call| {
            let mut s = core.shared.lock();
            let registry = core.registry.lock();
            s.focus = call.data()["tab"].clone();
            s.own = call.data()["own"].clone();
            s.tabs = call.data()["tabs"].clone();
            s.desk = call.data()["desk"].clone();
            s.ask_texts = call.data()["asks"].clone();
            let theme = call.data()["theme"].clone();
            // The desktop went light or dark: every view loads again, with the new look in its params.
            if theme["look"] != s.theme["look"] && !s.theme.is_null() {
                let keys: Vec<String> = registry.channels.keys().cloned().collect();
                s.reload.extend(keys);
            }
            s.theme = theme;
            s.machines = call.data()["machines"].clone();
            tell_state(&s, &registry);
        });
        // `orrery.panes { panes: [{ key, ext, pane, id, place? }] }`: the desktop's open extension panes; the window's pass
        // makes and drops their view copies.
        let core = self.clone();
        ch.handle("orrery.panes", move |call| {
            core.shared.lock().screen_mut().panes = call.data()["panes"].clone();
        });
        let core = self.clone();
        ch.handle("orrery.viewFocus", move |call| {
            core.shared.lock().screen_mut().view_focus =
                call.data()["key"].as_str().map(str::to_owned);
        });
        let core = self.clone();
        ch.handle("orrery.reload", move |call| {
            if let Some(key) = call.data()["key"].as_str() {
                core.shared.lock().reload.push(key.to_owned());
            }
        });
        let core = self.clone();
        ch.handle("orrery.viewCommand", move |call| {
            let d = call.data().clone();
            let name = d["name"].as_str().unwrap_or_default();
            // A described command from the palette (or a key): through the action's checks, a refusal said.
            if core.described(name).is_some() {
                let caller = if d["caller"].is_object() {
                    d["caller"].clone()
                } else {
                    json!({ "kind": "palette" })
                };
                let shell = core.shell.clone();
                let ext = d["key"]
                    .as_str()
                    .and_then(|k| k.split(':').next())
                    .unwrap_or_default()
                    .to_owned();
                return core.run_action(
                    name,
                    d["input"].clone(),
                    caller,
                    Box::new(move |r| {
                        if let Err(e) = r {
                            let text = format!("✗ {}", said(&e));
                            let _ = shell.send(
                                "view.ask",
                                json!({ "ext": ext, "ask": { "op": "notify", "text": text } }),
                            );
                        }
                    }),
                );
            }
            let s = core.registry.lock();
            if let Some(channel) = d["key"].as_str().and_then(|k| s.channels.get(k)) {
                let _ = channel.send("command", d);
            }
        });
        // `orrery.actions`: every described action the app knows ([`Core::actions`]).
        let core = self.clone();
        ch.handle("orrery.actions", move |call| {
            call.resolve(json!(core.actions()));
        });
        // `orrery.runAction { id, input, caller }`: one run by id ([`Core::run_action`]), answered with its result.
        let core = self.clone();
        ch.handle("orrery.runAction", move |call| {
            let d = call.data().clone();
            let id = d["id"].as_str().unwrap_or_default().to_owned();
            let caller = if d["caller"].is_object() {
                d["caller"].clone()
            } else {
                json!({ "kind": "menu" })
            };
            core.run_action(&id, d["input"].clone(), caller, reply_to(call));
        });
        let core = self.clone();
        ch.handle("orrery.quit", move |_| core.shared.lock().quit = true);
        // A Mac's menu and Dock ask the shell (nsh's `quitRequest`), which cannot bring its window in front.
        let core = self.clone();
        ch.handle("orrery.askQuit", move |_| core.ask_quit());
        let core = self.clone();
        ch.handle("orrery.quitHeard", move |_| {
            core.shared.lock().quit_asked = None;
        });
        // `orrery.unsaved { names, rev }`: once at start, then at each change.
        let core = self.clone();
        ch.handle("orrery.unsaved", move |call| {
            let d = call.data();
            // A name that shows nothing still counts: its file is not saved.
            let name = |n: &Value| {
                plain_line(n.as_str().unwrap_or_default(), 60)
                    .unwrap_or_else(|| "A file".to_owned())
            };
            core.shared.lock().unsaved = Some(Unsaved {
                names: d["names"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(name)
                    .collect(),
                rev: d["rev"].as_u64().unwrap_or_default(),
            });
        });
        // `orrery.said`: a failure or a warning the footer showed (`say` in ui/state.ts), kept in the log file.
        // Only a `✗` line is a failure; the other footer lines are plain notes, logged at INFO.
        // `mistake`: the person's own slip (nothing on the clipboard), said with its fix: never an error report.
        ch.handle("orrery.said", |call| {
            if let Some(said) = call.data()["text"].as_str() {
                let text = said.trim_start_matches('✗').trim();
                if said.starts_with('✗') && call.data()["mistake"] != true {
                    crate::log::warn("footer", text);
                } else {
                    crate::log::info("footer", text);
                }
            }
        });
        // `orrery.openLog`: the log file (`log.rs`) opened with the system's app for it, `{ path }`.
        ch.handle("orrery.openLog", |call| {
            let Some(path) = crate::log::path() else {
                return call.reply(Err(
                    "This Orrery keeps no log file: the desktop app has one".to_owned(),
                ));
            };
            call.reply(
                crate::fsops::open_with_os(&path, false)
                    .map(|()| json!({ "path": path.display().to_string() }))
                    .map_err(|e| {
                        format!(
                            "The log did not open ({e}): open {} by hand",
                            path.display()
                        )
                    }),
            );
        });
        self.serve_reload();
        self.serve_agent();
        crate::layout::serve(self);
        crate::config_watch::serve(self);
        crate::views::serve(self);
        crate::machines::serve(self);
        crate::surfaces::serve(self);
        crate::saved::serve(self);
        crate::sessions::serve(self);
        crate::threads::serve(self);
        crate::fsops::serve(self);
        crate::notify::serve(self);
        crate::enabled::serve(self);
        crate::menus::serve(self);
    }

    /// The calls about the person's own agent (decisions 0213, 0214): on the shell's channel alone, since each spends
    /// the person's plan or tells what they asked. Each on a thread of its own: `lineWrite` waits for its answer.
    fn serve_agent(&self) {
        type Run = fn(&Core, &Value) -> Result<Value, CallError>;
        let calls: [(&str, Run); 4] = [
            ("orrery.ask.status", crate::agent_ask::status),
            ("orrery.ask.again", |core, _| {
                crate::agent_ask::again(core);
                Ok(json!({}))
            }),
            ("orrery.ask.usage", Core::usage),
            ("orrery.lineWrite", crate::agent_lines::write),
        ];
        for (name, run) in calls {
            let core = self.clone();
            self.shell.handle(name, move |call| {
                let core = core.clone();
                std::thread::spawn(move || {
                    let r = run(&core, call.data()).map_err(|e| e.to_string());
                    call.reply(r);
                });
            });
        }
    }

    /// `orrery.ask.usage` ([`crate::ask_usage::usage`]) of the person's home, with the installed extensions' titles.
    fn usage(&self, input: &Value) -> Result<Value, CallError> {
        let home = orrery_config::layer::user_dir().ok_or_else(|| {
            CallError::refused(
                "no Orrery home was found",
                "Set ORRERY_HOME, or HOME / USERPROFILE",
            )
        })?;
        let exts = self.installed();
        crate::ask_usage::usage(&home, input, &|id| {
            let ext = exts
                .scanned
                .iter()
                .chain(&exts.shipped)
                .find(|i| i.id == id);
            ext.map(crate::extensions::title_of)
        })
    }

    /// A view's channel (decision 0143): machine calls with its own ids, and
    /// the app's state and commands.
    pub fn serve_view(&self, channel: &HostChannel, key: &str, ext: &str, surface: &str) {
        let core = self.clone();
        let (k, e, s) = (key.to_owned(), ext.to_owned(), surface.to_owned());
        channel.handle("orrery.view", move |call| {
            let request = call.data().clone();
            core.view_request(&k, &e, &s, request, reply_to(call));
        });
        let core = self.clone();
        let (k, e) = (key.to_owned(), ext.to_owned());
        channel.handle("orrery.app", move |call| {
            let d = call.data().clone();
            core.view_app(&k, &e, d, reply_to(call));
        });
    }

    /// A view's machine call (`view.*`), answered by the node of the machine
    /// its session runs on ([`session_for`]). JSX views (`orrery.view`) and Rust views
    /// (`wasm_views`) both come through here.
    pub(crate) fn view_request(
        &self,
        key: &str,
        ext: &str,
        surface: &str,
        mut request: Value,
        reply: Reply,
    ) {
        let t = request["t"].as_str().unwrap_or_default().to_owned();
        let t = t.as_str();
        if ![
            "view.exec",
            "view.read",
            "view.image",
            "view.write",
            "view.list",
            "view.watch",
            "view.unwatch",
            "view.call",
        ]
        .contains(&t)
        {
            return reply(Err(format!(
                "`{t}` is not a view call: exec, readTextFile, readImage, writeTextFile, listDir, watch or call"
            )));
        }
        let Some(o) = request.as_object_mut() else {
            return reply(Err("a view call is an object".to_owned()));
        };
        // The host's, never the view's (decision 0143 §2).
        o.insert("ext".into(), json!(ext));
        o.insert("surface".into(), json!(surface));
        // The end of a watch goes to the node that holds it, whatever became of the view's session.
        let on = if t == "view.unwatch" {
            Ok(Value::Null)
        } else {
            session_for(&self.shared.lock(), key)
        };
        let focus = match on {
            Ok(on) => on,
            Err(why) => return reply(Err(why.to_string())),
        };
        if t != "view.call"
            && !o.contains_key("cwd")
            && let Some(cwd) = focus.get("cwd").cloned()
        {
            o.insert("cwd".into(), cwd);
        }
        // The node of the machine its session runs on (decisions 0143, 0219).
        let mut node = match focus["machine"].as_str() {
            Some(m) if m != crate::machines::LOCAL => crate::machines::node(m),
            _ => self.node(),
        };
        if t == "view.unwatch" {
            // A watch whose node went away (replaced
            // after an update, a lost link) ended with it: answered here, not an error.
            let id = request["watch"].as_str().unwrap_or_default();
            match self.registry.lock().watches.release(id, key) {
                Some(holder) => node = Some(holder),
                None => return reply(Ok(json!({}))),
            }
        }
        let holder = node.clone();
        let registry = Arc::clone(&self.registry);
        let key = key.to_owned();
        let core = self.clone();
        let (ext, surface, kind) = (ext.to_owned(), surface.to_owned(), t.to_owned());
        // A program's call is small: kept to say, on a refusal, whether only its folder was the reason.
        let exec = (t == "view.exec").then(|| request.clone());
        let path = request["path"]
            .as_str()
            .map(|p| match request["cwd"].as_str() {
                Some(cwd) if !std::path::Path::new(p).is_absolute() => {
                    std::path::Path::new(cwd).join(p)
                }
                _ => PathBuf::from(p),
            });
        self.forward_to(node, reply, request, move |reply| match reply {
            Ok(value) => {
                if let (Some(watch), Some(holder)) = (value["watch"].as_str(), holder) {
                    registry.lock().watches.hold(watch, &key, holder);
                }
                Ok(value)
            }
            Err(e @ CallError::Refused { .. }) => {
                // Refused only because no running session's folder holds the path: said in the person's words,
                // and marked `outside`, so the shell tries the view again once a session starts there.
                let manifest = core.manifest_of(&ext).ok();
                let outside = manifest.as_ref().and_then(|m| match (&path, &exec) {
                    (Some(p), _) => outside_workspaces(m, &surface, &kind, p).then(|| p.clone()),
                    (None, Some(asked)) => exec_outside(m, &surface, asked),
                    _ => None,
                });
                let e = outside.map_or(e, |p| outside_refusal(&p));
                registry
                    .lock()
                    .refused
                    .push((key.clone(), e.wire()["refused"].take()));
                Err(e)
            }
            Err(e) => Err(e),
        });
    }

    /// The shell's ask for a view's `notify(text, { action })`: its text, and its action kept for a press under an id
    /// of the host's. A bad action (a label past the cap, no id) is dropped with a warning; the text still shows.
    pub(crate) fn notice(&self, k: &str, e: &str, d: &Value) -> Value {
        let mut ask = json!({ "op": "notify", "text": d["text"] });
        match orrery_policy::view::check_notice_action(&d["action"]) {
            Ok(Some((label, run))) => {
                let id = self.registry.lock().offer_notice(k, &run);
                ask["action"] = json!({ "label": label, "id": id });
            }
            Ok(None) => {}
            Err(why) => crate::log::warn(
                "host",
                &format!("{e}: a notice's action was dropped: {why}"),
            ),
        }
        ask
    }

    /// A press of a notice's action (`orrery.noticeAction`): its view, and only its, hears `notice.action` with its own
    /// id. One gone (or an id not kept) does nothing. Answers whether a view was told.
    pub(crate) fn notice_pressed(&self, id: &str) -> bool {
        let mut s = self.registry.lock();
        let Some((key, run)) = s.notice_pressed(id) else {
            return false;
        };
        s.channels
            .get(&key)
            .is_some_and(|c| c.send("notice.action", json!({ "id": run })).is_ok())
    }

    /// A view's `@getorrery/app` call (`{ op, … }`): state, commands, tabs,
    /// shared values, notices.
    pub(crate) fn view_app(&self, k: &str, e: &str, d: Value, reply: Reply) {
        let shell = &self.shell;
        match d["op"].as_str().unwrap_or_default() {
            // A view publishes a menu, or runs an item added to it (decision 0190 §5).
            "menu" => crate::menus::view_menu(self, e, &d, reply),
            "state" => {
                let (core, ext, key) = (self.clone(), e.to_owned(), k.to_owned());
                // The extension's own part, in this answer only: the `app.state` broadcast has none of it.
                let answer = move |reply: Reply, stored: serde_json::Map<String, Value>| {
                    let settings = settings(&ext);
                    let s = core.shared.lock();
                    let mut state = state_for(&s, &key);
                    state["settings"] = settings;
                    state["shared"] = core
                        .registry
                        .lock()
                        .kv
                        .iter()
                        .filter(|((e, _), _)| *e == ext)
                        .map(|((_, name), v)| (name.clone(), v.clone()))
                        .collect::<serde_json::Map<_, _>>()
                        .into();
                    drop(s);
                    state["stored"] = stored.into();
                    reply(Ok(state));
                };
                let kept = self.registry.lock().stored.get(e).cloned();
                match kept {
                    Some(stored) => answer(reply, stored),
                    None => {
                        let turn = match crate::stored::turn(e) {
                            Ok(turn) => turn,
                            Err(why) => return reply(Err(why)),
                        };
                        let (core, e) = (self.clone(), e.to_owned());
                        crate::stored::later(move || {
                            answer(reply, core.load_stored(&e).unwrap_or_default());
                            drop(turn);
                        });
                    }
                }
            }
            // The comments of a session (decision 0217).
            "threads" => crate::threads::view(self, k, e, d, reply),
            // The shell carries them out and answers (`orrery.answer`); a link only once its extension may and its scheme is one that opens.
            op @ ("run" | "openTab" | "openUrl") => {
                if op == "openUrl" {
                    let checked = self.manifest_of(e).and_then(|m| {
                        orrery_policy::check_open_url(&m, d["url"].as_str().unwrap_or_default())
                            .map_err(refused_by)
                    });
                    if let Err(why) = checked {
                        return reply(Err(why));
                    }
                }
                let name = d["name"].as_str().unwrap_or_default();
                // A described command (decision 0186): the host checks and routes it, and answers its result.
                if op == "run"
                    && let Some((owner, _)) = self.described(name)
                {
                    if owner != e {
                        let checked = self.manifest_of(e).and_then(|m| {
                            orrery_policy::view::check_run(&m, name).map_err(refused_by)
                        });
                        if let Err(why) = checked {
                            return reply(Err(why));
                        }
                    }
                    let title = self.ext_title(e);
                    let caller = json!({ "kind": "extension", "ext": e, "title": title });
                    return self.run_action(name, d["input"].clone(), caller, reply);
                }
                let consent = op == "run"
                    && orrery_policy::run_needs_consent(&self.registry.lock().commands, e, name);
                if consent {
                    let checked = self
                        .manifest_of(e)
                        .and_then(|m| orrery_policy::view::check_run(&m, name).map_err(refused_by));
                    if let Err(why) = checked {
                        return reply(Err(why));
                    }
                }
                // Here, not after a trip through the shell: another session could be in front by then.
                if op == "run" && crate::fsops::COMMANDS.contains(&name) {
                    return crate::fsops::asked(self, k, e, &d, reply);
                }
                let id = self.registry.lock().ask(k, reply);
                let _ = shell.send(
                    "view.ask",
                    json!({ "key": k, "ext": e, "ask": d, "id": id }),
                );
            }
            // Decision 0184: the desktop's shell opens, moves and closes panes; the caller only reaches its own kinds.
            "tabs" => {
                let desk = self.shared.lock().desk.clone();
                let ask = d["ask"].as_str().unwrap_or_default().to_owned();
                let mut args = d["args"].clone();
                let checked = self.manifest_of(e).and_then(|m| {
                    orrery_policy::check_tabs(&m, e, k, &ask, &args, &desk).map_err(refused_by)
                });
                if let Err(why) = checked {
                    return reply(Err(why));
                }
                // Who asks: what it opens is on the asking view's session.
                if let Some(args) = args.as_object_mut() {
                    args.insert("from".into(), json!(k));
                }
                let id = self.registry.lock().ask(k, reply);
                let _ = shell.send(
                    "view.ask",
                    json!({ "key": k, "ext": e, "ask": "tabs", "id": id, "what": ask, "args": args }),
                );
            }
            "command" => {
                if let Err(r) =
                    self.declare(k, e, d["name"].as_str().unwrap_or_default(), &d["action"])
                {
                    // Said in the view's block, as a refused machine call is.
                    self.registry.lock().refused.push((k.to_owned(), r.clone()));
                    return reply(Err(json!({ "refused": r }).to_string()));
                }
                let _ = shell.send("view.ask", json!({ "key": k, "ext": e, "ask": d }));
                reply(Ok(Value::Null));
            }
            "notify" => {
                let _ = shell.send(
                    "view.ask",
                    json!({ "key": k, "ext": e, "ask": self.notice(k, e, &d) }),
                );
                reply(Ok(Value::Null));
            }
            // The caller's own pane button (`desk.self.status`): by its key, so a view never sets another's.
            "status" => match orrery_policy::view::check_pane_status(&d["status"]) {
                Err(r) => reply(Err(refused_by(r))),
                Ok(status) => {
                    let wire = status.map_or(Value::Null, |s| s.wire());
                    let mut s = self.registry.lock();
                    if wire.is_null() {
                        s.status.remove(k);
                    } else {
                        s.status.insert(k.to_owned(), wire.clone());
                    }
                    drop(s);
                    let _ =
                        shell.send("view.status", json!({ "key": k, "ext": e, "status": wire }));
                    reply(Ok(Value::Null));
                }
            },
            // A described command's handler answered (`{ call, ok, value | error | refused }`): to its caller.
            "answer" => {
                let id = d["call"].as_str().unwrap_or_default();
                let mut s = self.registry.lock();
                // Only the view the call went to answers it.
                let mine = s.calls.get(id).is_some_and(|c| c.key.as_deref() == Some(k));
                let call = if mine { s.calls.remove(id) } else { None };
                drop(s);
                let Some(c) = call else {
                    return reply(Err(format!(
                        "no call `{id}` waits for this view's answer: it was answered, or 30 s passed"
                    )));
                };
                let answer = if d["ok"] == true {
                    let value = d.get("value").cloned().unwrap_or(Value::Null);
                    orrery_policy::view::check_action_result(&c.action, &value)
                        .map(|()| value)
                        .map_err(|e| CallError::fault(e).to_string())
                } else if d["refused"].is_object() {
                    Err(json!({ "refused": d["refused"] }).to_string())
                } else {
                    let error = d["error"].as_str().unwrap_or("its handler failed");
                    Err(CallError::fault(format!("`{}`: {error}", c.action.id)).to_string())
                };
                (c.reply)(answer);
                reply(Ok(Value::Null));
            }
            "props" => {
                let s = self.registry.lock();
                reply(Ok(s.props.get(k).cloned().unwrap_or(Value::Null)));
            }
            "shared" => {
                let s = self.registry.lock();
                let name = d["key"].as_str().unwrap_or_default().to_owned();
                reply(Ok(s
                    .kv
                    .get(&(e.to_owned(), name))
                    .cloned()
                    .unwrap_or(Value::Null)));
            }
            "setShared" => {
                let name = d["key"].as_str().unwrap_or_default().to_owned();
                self.set_shared(e, &name, |_| Some(d["value"].clone()));
                reply(Ok(Value::Null));
                crate::threads::queue_shared(self, e, &name);
            }
            // Kept across restarts, the extension's own file only, capped (`crate::stored`); every view of it hears it.
            "setStored" => {
                let turn = match crate::stored::turn(e) {
                    Ok(turn) => turn,
                    Err(why) => return reply(Err(why)),
                };
                let (core, e) = (self.clone(), e.to_owned());
                let name = d["key"].as_str().unwrap_or_default().to_owned();
                let value = d["value"].clone();
                crate::stored::later(move || {
                    let kept = core.change_stored(&e, |v| crate::stored::put(v, &name, value));
                    reply(kept.map(|()| Value::Null));
                    crate::threads::queue_stored(&core, &e, &name);
                    drop(turn);
                });
            }
            // A popup view closes itself, as Esc does: refused unless it is the popup open now.
            "closeSelf" => {
                let open = self
                    .shared
                    .lock()
                    .screen
                    .popup
                    .as_ref()
                    .is_some_and(|p| p.key == k);
                if !open {
                    return reply(Err(refusal(
                        "this view is not the popup open now".to_owned(),
                        "call closeSelf only from a view declared with place = \"popup\", while it is open".to_owned(),
                    )));
                }
                let _ = shell.send("popup.close", json!({}));
                reply(Ok(Value::Null));
            }
            // The folder New session makes a worktree in (`[new-session] worktrees`), for a view that makes one.
            "worktreePath" => {
                let (top, branch) = (
                    d["top"].as_str().unwrap_or_default(),
                    d["branch"].as_str().unwrap_or_default(),
                );
                if top.trim().is_empty() || branch.trim().is_empty() {
                    return reply(Err(refusal(
                        "worktreePath needs the repository's folder and a branch".to_owned(),
                        "pass both: worktreePath(top, branch)".to_owned(),
                    )));
                }
                reply(crate::sessions::worktree_path(&self.workspace, top, branch));
            }
            // The kit's `saveSetting`: the view's own `[extensions.<e>] <key>` only, as its manifest's `[settings]` allows.
            "setSetting" => {
                let (key, value) = (
                    d["key"].as_str().unwrap_or_default(),
                    d["value"].as_str().unwrap_or_default(),
                );
                reply(
                    crate::layout::ext_setting(&self.workspace, e, key, value)
                        .map(|f| json!({ "file": f.display().to_string() })),
                );
            }
            other => reply(Err(format!("`{other}` is not an @getorrery/app call"))),
        }
    }

    /// What extension `e` stored ([`crate::stored`]), read from its file the first time only; on that module's worker.
    /// A read that failed is never kept: the next one reads again, and the views then hear what they were not given.
    pub(crate) fn load_stored(&self, e: &str) -> Result<serde_json::Map<String, Value>, String> {
        if let Some(kept) = self.registry.lock().stored.get(e) {
            return Ok(kept.clone());
        }
        match crate::stored::read(&self.stored_home()?, e) {
            Ok(stored) => {
                let values = stored.values.clone();
                self.keep_stored(e, stored);
                Ok(values)
            }
            Err(why) => {
                crate::log::warn("host", &format!("what `{e}` stored: {why}"));
                self.registry.lock().unread.insert(e.to_owned());
                Err(why)
            }
        }
    }

    /// Changes what `e` stored, on the file as it is now, and tells its views what changed; on the worker.
    pub(crate) fn change_stored(
        &self,
        e: &str,
        f: impl FnOnce(&mut serde_json::Map<String, Value>),
    ) -> Result<(), String> {
        let late = self.registry.lock().unread.contains(e);
        self.load_stored(e)?;
        // The view made this value without the ones that were there: saved, it could replace them.
        if late {
            return Err(refusal(
                format!("what `{e}` had stored could not be read until now"),
                "It is back: try again".to_owned(),
            ));
        }
        let stored = crate::stored::change(&self.stored_home()?, e, f)?;
        self.keep_stored(e, stored);
        Ok(())
    }

    fn stored_home(&self) -> Result<PathBuf, String> {
        self.home().ok_or_else(|| {
            refusal(
                "No Orrery home was found".to_owned(),
                "Set ORRERY_HOME, or HOME / USERPROFILE".to_owned(),
            )
        })
    }

    /// Keeps what was read or written, and tells every view of `e` the keys that differ from what it was given.
    fn keep_stored(&self, e: &str, stored: crate::stored::Stored) {
        if let Some(aside) = &stored.aside {
            let title = self.ext_title(e);
            self.notice_from(
                e,
                &format!(
                    "What {title} had saved was damaged, so it starts empty. The old file is kept: {}",
                    aside.display()
                ),
            );
        }
        let now = stored.values;
        let mut s = self.registry.lock();
        let was = s.stored.insert(e.to_owned(), now.clone());
        let late = s.unread.remove(e);
        // The first read is answered to who asked for it.
        let Some(was) = was.or_else(|| late.then(serde_json::Map::new)) else {
            return;
        };
        let changed = now
            .iter()
            .filter(|(k, v)| was.get(*k) != Some(*v))
            .map(|(k, v)| (k, v.clone()));
        let gone = was
            .keys()
            .filter(|k| !now.contains_key(*k))
            .map(|k| (k, Value::Null));
        for (name, value) in changed.chain(gone) {
            s.tell(e, "stored", &json!({ "key": name, "value": value }));
        }
    }

    /// Sets the value `e`'s views share under `name` to what `f` makes of the present one; `None` leaves it.
    pub(crate) fn set_shared(
        &self,
        e: &str,
        name: &str,
        f: impl FnOnce(Option<&Value>) -> Option<Value>,
    ) {
        let mut s = self.registry.lock();
        let at = (e.to_owned(), name.to_owned());
        let Some(value) = f(s.kv.get(&at)) else {
            return;
        };
        s.kv.insert(at, value.clone());
        // The shell hears it too (`view.shared`): a count a bar shows, like Review's queued comments.
        let _ = self.shell.send(
            "view.shared",
            json!({ "ext": e, "key": name, "value": value }),
        );
        s.tell(e, "shared", &json!({ "key": name, "value": value }));
    }

    /// The value `e`'s views share under `name`.
    pub(crate) fn shared_value(&self, e: &str, name: &str) -> Option<Value> {
        let at = (e.to_owned(), name.to_owned());
        self.registry.lock().kv.get(&at).cloned()
    }

    /// A notice in `e`'s name, by the app itself.
    pub(crate) fn notice_from(&self, e: &str, text: &str) {
        let ask = json!({ "op": "notify", "text": text });
        let _ = self.shell.send("view.ask", json!({ "ext": e, "ask": ask }));
    }

    /// What a person calls the extension `e`.
    pub(crate) fn ext_title(&self, e: &str) -> String {
        self.manifest_of(e)
            .ok()
            .and_then(|m| m.listing.title)
            .unwrap_or_else(|| crate::extensions::title_case(e))
    }

    /// A view's `processes()` (decision 0160 §8, §9): refused unless its extension declares
    /// `[requires] read = ["processes"]`; else the node's answer, with the views and
    /// the agents on other machines added. `frame` (a draw's milliseconds) is 0: a window's backend reports none.
    fn processes(&self, ext: &str, reply: Reply) {
        let manifest = match self.manifest_of(ext) {
            Ok(m) => m,
            Err(why) => return reply(Err(why)),
        };
        if let Err(r) = orrery_policy::view::check_processes(&manifest) {
            return reply(Err(refused_by(r)));
        }
        let (views, remote) = {
            let s = self.shared.lock();
            let views: Vec<Value> = s
                .views
                .as_array()
                .into_iter()
                .flatten()
                .map(|v| {
                    let key = v["key"].as_str().unwrap_or_default();
                    json!({ "key": key, "ext": v["ext"], "title": v["title"], "frame": 0.0 })
                })
                .collect();
            // Agents on another machine are named, not measured (their numbers are that machine's).
            let remote: Vec<Value> = s
                .tabs
                .as_array()
                .into_iter()
                .flatten()
                .filter(|t| t["kind"] == "agent" && t["machine"] != crate::machines::LOCAL)
                .map(|t| json!({ "name": t["name"], "machine": t["machine"] }))
                .collect();
            (views, remote)
        };
        let request = json!({ "t": "node.processes", "app": std::process::id() });
        self.forward_to(self.node(), reply, request, move |r| {
            r.map(|mut v| {
                v["app"]["frame"] = json!(0.0);
                v["views"] = json!(views);
                v["remote"] = json!(remote);
                v
            })
        });
    }

    /// Every described action the app knows (decision 0186 §6): each installed manifest's `[action.<id>]` before its
    /// view loads, and each one a view described in code. Its `exposed` is the descriptor's: `orrery command list`
    /// shows only those (decision 0188).
    pub fn actions(&self) -> Vec<ActionInfo> {
        let s = self.registry.lock();
        let mut out: Vec<ActionInfo> = s
            .manifest_actions
            .iter()
            .map(|(ext, action)| ActionInfo {
                ext: ext.clone(),
                action: action.clone(),
                loaded: false,
            })
            .collect();
        for c in &s.commands {
            let Ok(action) = serde_json::from_value::<ActionDescriptor>(c["action"].clone()) else {
                continue;
            };
            match out.iter_mut().find(|i| i.action.id == action.id) {
                Some(i) => i.loaded = true,
                None => out.push(ActionInfo {
                    ext: c["ext"].as_str().unwrap_or_default().to_owned(),
                    action,
                    loaded: true,
                }),
            }
        }
        // First: an extension's action of the same id never stands in for the app's own.
        let own: Vec<ActionInfo> = s
            .host_actions
            .iter()
            .map(|(a, _)| ActionInfo {
                ext: "orrery".into(),
                action: a.clone(),
                loaded: true,
            })
            .collect();
        out.retain(|i| !own.iter().any(|o| o.action.id == i.action.id));
        out.splice(0..0, own);
        out
    }

    /// Adds the app's own action `id`, described as a view's `command(action)` is (checked by the same reader), run
    /// by `handler`. Given again, it replaces the one before.
    ///
    /// # Errors
    ///
    /// The descriptor does not read, with the key and the fix.
    pub fn host_action(
        &self,
        id: &str,
        descriptor: &Value,
        handler: HostAction,
    ) -> Result<(), String> {
        let action =
            orrery_ext_api::action::descriptor(id, &format!("host_action(\"{id}\")"), descriptor)?;
        let mut s = self.registry.lock();
        s.host_actions.retain(|(a, _)| a.id != id);
        s.host_actions.push((action, handler));
        Ok(())
    }

    /// The described action `id` and its extension.
    fn described(&self, id: &str) -> Option<(String, ActionDescriptor)> {
        self.actions()
            .into_iter()
            .find(|i| i.action.id == id)
            .map(|i| (i.ext, i.action))
    }

    /// Tells this machine's node that this window holds the app's actions (`actions.serve`, decision 0188), with the
    /// sessions its tabs show ([`Self::served`]) and its seal: on each new connection, when the tabs change, and every 15 s besides. A node
    /// that does not know the request is never sent it.
    pub fn serve_actions(&self) {
        use std::time::{Duration, Instant};
        let core = self.clone();
        self.rt.spawn(async move {
            let mut said: Option<(u64, Vec<String>, Instant)> = None;
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                let Some(node) = core.node() else { continue };
                let link = core.links.load(std::sync::atomic::Ordering::Relaxed);
                let sessions = core.served();
                if said.as_ref().is_some_and(|(l, s, at)| {
                    *l == link && *s == sessions && at.elapsed() < Duration::from_secs(15)
                }) {
                    continue;
                }
                let serve =
                    json!({ "t": "actions.serve", "sessions": sessions, "seal": &*core.seal });
                if let Ok(r) = node.request(serve).await {
                    core.proves
                        .store(r["proves"] == true, std::sync::atomic::Ordering::Relaxed);
                    said = Some((link, sessions, Instant::now()));
                }
            }
        });
    }

    /// The sessions this window shows, as its node names them: its terminals, and those of Orrery's own agent.
    fn served(&self) -> Vec<String> {
        let mut ids = local_terminals(&self.shared.lock().tabs);
        ids.extend(self.own_sessions.lock().keys().cloned());
        // A map's order is no change of the list.
        ids.sort();
        ids
    }

    /// Who runs an action, from the node's `actions.call`: `session` is the id of its tab, as the shell has it.
    /// `proved` only when the node gave this window's seal back; else `session` is the caller's own word.
    fn caller_of(&self, frame: &Value) -> Value {
        let session = self.tab_of(&frame["session"]);
        let mut caller = json!({ "kind": "agent", "session": session, "node": frame["node"] });
        if frame["seal"].as_str() == Some(&*self.seal) {
            caller["proved"] = json!(true);
        }
        caller
    }

    /// The tab of the session a call names: its own id for a terminal's.
    fn tab_of(&self, session: &Value) -> String {
        let session = session.as_str().unwrap_or_default();
        let tab = self.own_sessions.lock().get(session).cloned();
        tab.unwrap_or_else(|| session.to_owned())
    }

    /// The id of the one saved session of this computer the shell lists as `name`.
    fn saved_id(&self, name: &Value) -> Option<String> {
        let s = self.shared.lock();
        let here = |x: &&Value| x["name"] == *name && x["machine"] == crate::machines::LOCAL;
        let mut of = s.desk["sessions"].as_array()?.iter().filter(here);
        let one = of.next().filter(|_| of.next().is_none())?;
        one["sessionId"].as_str().map(str::to_owned)
    }

    /// A tab of Orrery's own agent is open: [`crate::threads::tie`], by the name it opened under.
    pub(crate) fn tie_tab(&self, tab: String) {
        let name = {
            let s = self.shared.lock();
            let mut tabs = s.tabs.as_array().into_iter().flatten();
            tabs.find(|t| t["terminal"] == *tab)
                .map(|t| t["name"].clone())
        };
        if let Some(id) = name.and_then(|n| self.saved_id(&n)) {
            crate::threads::tie(self, tab, id);
        }
    }

    /// Whose a call is, by its `session` and by `from`, the session its program runs in when that is another one. A proof
    /// is not asked for: a call that only says it is Orrery's own agent may do no more than one that shows it. A program
    /// that hides its variables says neither.
    fn asker(&self, frame: &Value) -> Asker {
        use orrery_proto::SessionId;
        let own = |session: &Value| {
            // Known by its shape too: its agent may still run once its tab is closed, or in another window.
            if session
                .as_str()
                .is_some_and(|s| s.parse::<SessionId>().is_ok())
            {
                return true;
            }
            let tab = self.tab_of(session);
            self.own_sessions.lock().values().any(|t| *t == tab)
                || self.shared.lock().tabs.as_array().is_some_and(|tabs| {
                    tabs.iter()
                        .any(|t| t["kind"] == "orrery" && t["terminal"] == *tab)
                })
        };
        if own(&frame["session"]) || own(&frame["from"]) {
            Asker::OwnAgent
        } else {
            Asker::Other
        }
    }

    /// The node's `actions.call` (decision 0188): `orrery command` asking through the node, as an agent. Only exposed
    /// actions are listed, shown or run, and of those the ones its [`Asker`] may; a run names a session this window's tabs
    /// show. Answered with `actions.answer`, posted to this machine's node.
    fn answer_call(&self, frame: &Value) {
        let Some(node) = self.node() else { return };
        let call = frame["call"].clone();
        self.answer_ask(frame, Box::new(move |r| node.post(&action_answer(call, r))));
    }

    fn answer_ask(&self, frame: &Value, done: Reply) {
        let id = frame["action"].as_str().unwrap_or_default();
        let caller = self.caller_of(frame);
        let session = caller["session"].as_str().unwrap_or_default();
        let asker = self.asker(frame);
        if frame["ask"] != "actions.list" && !asker.may(id) {
            return done(Err(refusal(
                "Orrery's own agent answers threads only".to_owned(),
                "Write it in your reply".to_owned(),
            )));
        }
        let exposed = || {
            let all = self.actions().into_iter();
            all.filter(|i| i.action.exposed && asker.may(&i.action.id))
        };
        match frame["ask"].as_str().unwrap_or_default() {
            "actions.list" => done(Ok(json!({ "actions": exposed().collect::<Vec<_>>() }))),
            "actions.show" => match exposed().find(|i| i.action.id == id) {
                Some(info) => done(Ok(json!(info))),
                None => done(Err(unknown_action(id))),
            },
            "actions.run" => {
                if !run_allowed(id, session, &local_terminals(&self.shared.lock().tabs)) {
                    return done(Err(refusal(
                        format!("no session `{session}` in this Orrery window"),
                        "run it from a terminal of a session the window shows (it sets ORRERY_SESSION), or pass `--session <id>` of one".to_owned(),
                    )));
                }
                self.run_action(id, frame["input"].clone(), caller, done);
            }
            ask => done(Err(CallError::fault(format!(
                "this Orrery window does not answer `{ask}`: update Orrery"
            ))
            .to_string())),
        }
    }

    /// Runs the described action `id` with `input` (`null` reads as no fields) for `caller` (`{ kind, ext?, session?,
    /// node?, proved? }`, told to the handler). Refused, with the fix, when no action has that id, or when `caller.kind` is
    /// `agent` and it is not exposed (decision 0188 §4: refused as unknown), or when the input does not fit. Else it
    /// goes to the view that declared it; a manifest's action whose view has not declared it yet waits for it to load
    /// (decision 0186 §6). `reply` gets the handler's result, checked against `returns`, or why not, within 30 s.
    pub fn run_action(&self, id: &str, input: Value, caller: Value, reply: Reply) {
        let agent = caller["kind"] == "agent";
        let Some((ext, action)) = self.described(id).filter(|(_, a)| !agent || a.exposed) else {
            return reply(Err(unknown_action(id)));
        };
        let input = if input.is_null() { json!({}) } else { input };
        if let Err(r) = orrery_policy::view::check_action_input(&action, &input) {
            return reply(Err(refusal(r.why, r.fix)));
        }
        let own = self
            .registry
            .lock()
            .host_actions
            .iter()
            .find(|(a, _)| a.id == action.id)
            .map(|(_, h)| Arc::clone(h));
        if let Some(handler) = own {
            return handler(input, caller, reply);
        }
        let mut s = self.registry.lock();
        s.next_call += 1;
        let call = format!("call-{}", s.next_call);
        let key = s
            .commands
            .iter()
            .find(|c| c["name"] == id && c["ext"] == ext.as_str())
            .and_then(|c| c["key"].as_str())
            .map(str::to_owned);
        s.calls.insert(
            call.clone(),
            ActionCall {
                action,
                ext,
                input,
                caller,
                reply,
                key: None,
            },
        );
        if let Some(key) = key {
            deliver(&mut s, &call, &key);
        }
        drop(s);
        let registry = Arc::clone(&self.registry);
        self.rt.spawn(async move {
            tokio::time::sleep(ACTION_ANSWER).await;
            let late = registry.lock().calls.remove(&call);
            if let Some(c) = late {
                let what = if c.key.is_none() {
                    "its view did not load"
                } else {
                    "its view did not answer"
                };
                let error = format!(
                    "`{}` got no answer in 30 s: {what}; look at `{}`'s view, then run it again",
                    c.action.id, c.ext
                );
                (c.reply)(Err(CallError::fault(error).to_string()));
            }
        });
    }

    /// A view's `command(name)` or `command(action)` (decision 0186 §2): kept with its descriptor (the code's, else
    /// its manifest's), and the calls waiting for it sent. A wrong descriptor, or one its manifest says otherwise, is
    /// refused (`{ why, fix }`) and nothing is kept.
    fn declare(&self, key: &str, ext: &str, name: &str, given: &Value) -> Result<(), Value> {
        let mut s = self.registry.lock();
        let manifest = s
            .manifest_actions
            .iter()
            .find(|(e, a)| e == ext && a.id == name)
            .map(|(_, a)| a.clone());
        let code = if given.is_null() {
            None
        } else {
            let at = format!("command(\"{name}\")");
            Some(
                orrery_ext_api::action::descriptor(name, &at, given)
                    .map_err(|why| json!({ "why": why, "fix": "correct the descriptor in the view's code, then save it" }))?,
            )
        };
        if let (Some(m), Some(c)) = (&manifest, &code)
            && let Some(why) = orrery_ext_api::action::disagreement(m, c)
        {
            return Err(json!({ "why": why, "fix": "change one of the two, then save" }));
        }
        let mut one = json!({ "key": key, "ext": ext, "name": name });
        if let Some(a) = code.or(manifest) {
            one["action"] = json!(a);
        }
        s.commands
            .retain(|c| !(c["key"] == key && c["name"] == name));
        s.commands.push(one);
        let waiting: Vec<String> = s
            .calls
            .iter()
            .filter(|(_, c)| c.key.is_none() && c.ext == ext && c.action.id == name)
            .map(|(id, _)| id.clone())
            .collect();
        for id in waiting {
            deliver(&mut s, &id, key);
        }
        Ok(())
    }

    /// The manifest of `ext`, an extension with views; else the error a view's call answers.
    pub(crate) fn manifest_of(
        &self,
        ext: &str,
    ) -> Result<orrery_ext_api::ExtensionManifest, String> {
        self.installed()
            .views
            .iter()
            .find(|i| i.id == ext)
            .map(|i| i.manifest.clone())
            .ok_or_else(|| {
                CallError::fault(format!(
                    "no extension `{ext}` is installed: install it, then ask again"
                ))
                .to_string()
            })
    }

    /// Sends `request` to the node and answers `call` with the reply, as
    /// `map` sees it. A refusal rejects with the reply as JSON, so TSX reads
    /// `refused.why` and `refused.fix`.
    fn forward(
        &self,
        call: HostCall,
        request: Value,
        map: impl FnOnce(Result<Value, CallError>) -> Result<Value, CallError> + Send + 'static,
    ) {
        self.forward_to(self.node(), reply_to(call), request, map);
    }

    /// As [`Self::forward`], to `node` (another machine's, or none). The error is typed until here, and written as
    /// its JSON only for `reply` (the channel's edge).
    fn forward_to(
        &self,
        node: Option<Node>,
        reply: Reply,
        request: Value,
        map: impl FnOnce(Result<Value, CallError>) -> Result<Value, CallError> + Send + 'static,
    ) {
        let Some(node) = node else {
            return reply(Err(CallError::Away(
                "not connected to the node: start it with `orrery node up`, then reopen the app"
                    .to_owned(),
            )
            .to_string()));
        };
        // A view's call is logged as the view's (`ext:surface`, the key's form); the shell's as the host's.
        let t = request["t"].as_str().unwrap_or_default().to_owned();
        let area = match (request["ext"].as_str(), request["surface"].as_str()) {
            (Some(e), Some(s)) => format!("view:{e}:{s}"),
            _ => "host".to_owned(),
        };
        let older = node.older;
        self.rt.spawn(async move {
            use crate::watches::{Failure, explained, failure};
            // Only a fault is a warning (and so an error report): a refusal is the policy answering, a missing path is
            // the file system answering (an empty state), a node that is away or older
            // is a state already said once, and the view shows each of them with its fix.
            let answer = map(node.request(request).await).map_err(|e| {
                let kind = failure(&e, older);
                let why = explained(e, kind).to_string();
                match kind {
                    Failure::Unsupported => {}
                    Failure::Refused => ::log::debug!("{area}: {t} refused: {why}"),
                    Failure::Missing => ::log::debug!("{area}: {t}: not there: {why}"),
                    Failure::Away => {
                        crate::log::info(&area, &format!("{t} not sent, the node is away: {why}"))
                    }
                    Failure::Older => {
                        crate::log::info(&area, &format!("{t} failed on the older node: {why}"))
                    }
                    Failure::Fault => crate::log::warn(&area, &format!("{t} failed: {why}")),
                }
                why
            });
            reply(answer);
        });
    }
}

/// Where a view's call is answered: a JSX view's `HostCall`, or a Rust view's
/// waiting thread. A refusal or an error is a [`CallError`]'s JSON.
// shortcut: the error is still a string here because `views.rs`, `pass.rs` and `wasm_views.rs` share this alias;
// it becomes `Result<Value, CallError>` once they take it (audit 2026-12-17 A5), and `CallError::from_wire` goes.
pub type Reply = Box<dyn FnOnce(Result<Value, String>) + Send>;

fn reply_to(call: HostCall) -> Reply {
    Box::new(move |r| call.reply(r))
}

/// A policy refusal as a [`Reply`] carries it.
/// A `sessions.folders` answer passed on as it came; taken, it marks [`Shared::folders_told`] for the next pass.
pub(crate) fn folders_told(
    shared: &Mutex<Shared>,
    r: Result<Value, CallError>,
) -> Result<Value, CallError> {
    if r.is_ok() {
        shared.lock().folders_told = true;
    }
    r
}

fn refused_by(r: orrery_proto::view::Refused) -> String {
    CallError::Refused {
        refused: r,
        outside: false,
    }
    .to_string()
}

/// Whether the view `key` is given no session's folder and no session's machine (decision 0215): a page that fills a
/// folder, and a dialog while such a folder is in front.
fn beside_no_session(s: &Shared, key: &str) -> bool {
    fn find<'a>(list: &'a Value, of: &str, id: &Value) -> Option<&'a Value> {
        list.as_array()?.iter().find(|x| x[of] == *id)
    }
    let own = json!(key);
    if let Some(pane) = find(&s.screen.panes, "key", &own) {
        return pane["place"] == true;
    }
    // By its place too: a dialog asks as it hears that it opened, before the shell posted where it drew it.
    let dialog = s.screen.popup.as_ref().is_some_and(|p| p.key == key)
        || find(&s.views, "key", &own).is_some_and(|v| v["place"] == "popup");
    dialog
        && find(&s.desk["folders"], "id", &s.desk["folder"]).is_some_and(|f| f["view"].is_string())
}

/// The session of the view `key` (decision 0219), as a tab: its own when the shell says one, null for a view beside none
/// ([`beside_no_session`]), else the one in front. What a view reads as `focused()` and where its calls go are this one.
///
/// # Errors
///
/// Its session is gone, or it is an extension's pane that has none the shell knows: nothing is asked of another machine.
pub(crate) fn session_for(s: &Shared, key: &str) -> Result<Value, CallError> {
    if beside_no_session(s, key) {
        return Ok(Value::Null);
    }
    let pane = s
        .screen
        .panes
        .as_array()
        .is_some_and(|l| l.iter().any(|p| p["key"] == key));
    let gone = match s.own.get(key) {
        Some(own) if own["gone"] != true => return Ok(own.clone()),
        // A shell that says none, or a view that follows the session in front.
        None if !pane || !s.own.is_object() => return Ok(s.focus.clone()),
        gone => gone.cloned().unwrap_or_default(),
    };
    let on = match gone["machine"].as_str() {
        None => "a session".to_owned(),
        Some(crate::machines::LOCAL) => "a session on this computer".to_owned(),
        Some(m) => format!("a session on `{m}`"),
    };
    let what = if pane { "pane" } else { "view" };
    let why = gone["session"].as_str().map_or_else(
        || format!("This {what} has no session"),
        |name| format!("The session `{name}` of this {what} is gone"),
    );
    let fix = if pane {
        format!("Put this pane beside {on}: its unsaved text stays")
    } else {
        format!("Close it, then open it again from {on}")
    };
    Err(CallError::refused(
        format!("{why}, so nothing was read or written"),
        fix,
    ))
}

/// Tells every view the app's state, each with its own session as `focused`.
pub(crate) fn tell_state(s: &Shared, registry: &ViewRegistry) {
    let all = app_state(s);
    for (key, channel) in &registry.channels {
        let mut state = all.clone();
        state["focused"] = session_for(s, key).unwrap_or_default();
        let _ = channel.send("app.state", state);
    }
}

/// [`app_state`] as the view `key` reads it.
pub(crate) fn state_for(s: &Shared, key: &str) -> Value {
    let mut state = app_state(s);
    state["focused"] = session_for(s, key).unwrap_or_default();
    state
}

/// Why the node request `request` is not the window's to make, or `None`. What was said in a session goes from its node
/// to the app's own service alone (decision 0213): any script in the window could ask for it here.
pub(crate) fn withheld(request: &Value) -> Option<CallError> {
    use orrery_proto::terminal::TerminalRequest;
    use serde::Deserialize as _;
    matches!(
        TerminalRequest::deserialize(request),
        Ok(TerminalRequest::Said { .. })
    )
    .then(|| {
        CallError::refused(
            "what was said in a session is not given to the window",
            "ask for the line of the session instead (`orrery.lineWrite`)",
        )
    })
}

/// Whether a view call `t` on `path`, refused by the node, was refused only because no workspace (a running
/// session's folder) holds `path`: with `path` itself a workspace, the extension's `[requires]` would allow it.
/// A refusal for anything else (no `[requires]` entry, `..`, an undeclared surface) is not.
fn outside_workspaces(
    manifest: &orrery_ext_api::ExtensionManifest,
    surface: &str,
    t: &str,
    path: &std::path::Path,
) -> bool {
    use orrery_policy::{ViewAccess, ViewCall, check_view_call};
    let access = match t {
        "view.read" | "view.image" | "view.list" | "view.watch" => ViewAccess::Read(path),
        "view.write" => ViewAccess::Write(path),
        _ => return false,
    };
    check_view_call(
        manifest,
        &ViewCall {
            surface,
            access,
            workspaces: &[path.to_path_buf()],
        },
    )
    .is_ok()
}

/// As [`outside_workspaces`], for a program (`view.exec`): the folder it would run in, when the extension may run
/// that program and only the folder was the reason (no running session works there). The node checks the program,
/// then the folder (`orrery_transport::view`); the same two checks here, with the folder itself as the workspace.
/// Without this a view that runs a program first (Changes) stayed refused until the app was restarted.
fn exec_outside(
    manifest: &orrery_ext_api::ExtensionManifest,
    surface: &str,
    asked: &Value,
) -> Option<PathBuf> {
    use orrery_policy::{ViewAccess, ViewCall, check_view_call, view::check_exec_cwd};
    let cwd = PathBuf::from(asked["cwd"].as_str()?);
    let args: Vec<String> = asked["args"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a.as_str().map(str::to_owned))
        .collect();
    let access = ViewAccess::Spawn {
        cmd: asked["cmd"].as_str()?,
        args: &args,
    };
    let may_run = check_view_call(
        manifest,
        &ViewCall {
            surface,
            access,
            workspaces: &[],
        },
    )
    .is_ok();
    (may_run && check_exec_cwd(manifest, Some(&cwd), std::slice::from_ref(&cwd)).is_ok())
        .then_some(cwd)
}

/// Who asks through the node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asker {
    /// Orrery's own agent. Its policy checks one command, `orrery`, and not what the action does: any other action here
    /// would do what the person's rules deny it (a push, the text of a file it may not read).
    OwnAgent,
    /// An agent CLI in a terminal, or a person.
    Other,
}

impl Asker {
    /// Whether it may see and run `action`. The one list of what Orrery's own agent may: a new action is not in it.
    fn may(self, action: &str) -> bool {
        match self {
            Self::OwnAgent => matches!(action, "orrery.thread.list" | "orrery.thread.reply"),
            Self::Other => true,
        }
    }
}

/// Whether a run asked through the node may go ahead: it names a session this window's tabs show. The reload is the
/// app's own and no session's, so `orrery install` from any terminal of this machine reaches it (found in the real
/// window: a terminal outside every session was refused, and the views waited for a restart).
fn run_allowed(action: &str, session: &str, shown: &[String]) -> bool {
    action == RELOAD_ACTION || shown.iter().any(|t| t == session)
}

/// The refusal [`outside_workspaces`] finds, in the person's words: what holds no file, and what to do.
fn outside_refusal(path: &std::path::Path) -> CallError {
    CallError::Refused {
        refused: orrery_proto::view::Refused::new(
            format!("no running session's folder holds {}", path.display()),
            "Start the session that works in this folder, or open the file from a session",
        ),
        outside: true,
    }
}

/// Sends the described action's call `id` to the view `key`: its handler gets `{ name, input, caller, call }`.
fn deliver(s: &mut ViewRegistry, id: &str, key: &str) {
    let Some(c) = s.calls.get_mut(id) else {
        return;
    };
    c.key = Some(key.to_owned());
    if let Some(channel) = s.channels.get(key) {
        let _ = channel.send(
            "command",
            json!({ "name": c.action.id, "input": c.input, "caller": c.caller, "call": id }),
        );
    }
}

/// A reply's refusal or error in words (`why: fix`, or the error), for a notice.
fn said(e: &str) -> String {
    CallError::from_wire(e).said()
}

/// A refusal as a view's call reads it: `{ refused: { why, fix } }`.
fn refusal(why: String, fix: String) -> String {
    CallError::refused(why, fix).to_string()
}

/// No action `id`, or one an agent may not see (decision 0188 §4: the same words).
fn unknown_action(id: &str) -> String {
    refusal(
        format!("no action `{id}`: no installed extension describes one by that name"),
        "`orrery command list` lists the actions; or install the extension that has it, then run it again".to_owned(),
    )
}

/// The node's terminal ids a shell's `tabs` show on this machine (another machine's are `<machine>/t-01`).
fn local_terminals(tabs: &Value) -> Vec<String> {
    tabs.as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["kind"] != "view")
        .filter_map(|t| t["terminal"].as_str())
        .filter(|id| !id.is_empty() && !id.contains('/'))
        .map(str::to_owned)
        .collect()
}

/// `actions.answer` for the node's call `call`: the result, or the refusal (`{ refused }`) or error (`{ error }`)
/// `run_action` gave as JSON.
fn action_answer(call: Value, r: Result<Value, String>) -> Value {
    let mut answer = json!({ "t": "actions.answer", "call": call, "ok": r.is_ok() });
    match r {
        Ok(value) => answer["value"] = value,
        Err(e) => match CallError::from_wire(&e) {
            refused @ CallError::Refused { .. } => {
                answer["refused"] = refused.wire()["refused"].take()
            }
            other => answer["error"] = json!(other.said()),
        },
    }
    answer
}

/// What a JSX view's `@getorrery/app` reads (`app.state`, op `state`), with the session in front as `focused`.
pub(crate) fn app_state(s: &Shared) -> Value {
    json!({
        "focused": s.focus, "tabs": s.tabs, "theme": s.theme, "desk": s.desk,
        "projects": s.saved.projects, "savedAgents": s.saved.agents,
        "machines": view_machines(s),
    })
}

/// `machines()` of `@getorrery/app`: this computer is `local`; this computer alone until the shell lists them.
pub(crate) fn view_machines(s: &Shared) -> Value {
    let Some(list) = s.machines.as_array() else {
        return json!([{ "name": "local", "local": true, "connected": true }]);
    };
    list.iter()
        .map(|m| {
            let local = m["local"] == true;
            let mut out = json!({
                "name": if local { "local" } else { m["name"].as_str().unwrap_or_default() },
                "local": local,
                "connected": m["state"] == "connected",
            });
            if let Some(ssh) = m["ssh"].as_str() {
                out["ssh"] = json!(ssh);
            }
            out
        })
        .collect()
}

/// A view's `settings()`: the person's `[extensions.<id>]` in `config.toml`, as JSON.
pub(crate) fn settings(ext: &str) -> Value {
    // shortcut: the user layer only, as surfaces.rs reads it; read the workspace layer once the app resolves config with trust.
    type Settings =
        crate::cache::Cache<PathBuf, Option<(std::time::SystemTime, u64)>, Option<toml::Table>>;
    // Read and parsed again only when the file's time or size moved: a view asks `state` at every load.
    static READ: std::sync::LazyLock<Settings> =
        std::sync::LazyLock::new(|| crate::cache::Cache::new(4));
    let Some(path) = orrery_config::layer::user_dir().map(|d| d.join("config.toml")) else {
        return json!({});
    };
    let table = READ.get(&path, crate::cache::file_stamp(&path), || {
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
    });
    table
        .as_ref()
        .as_ref()
        .and_then(|t| t.get("extensions")?.get(ext).cloned())
        .and_then(|v| serde_json::to_value(v).ok())
        .unwrap_or_else(|| json!({}))
}

/// Stops each `(watch, view key, node)` in the node that holds it, as the view's own `view.unwatch` would.
fn unwatch(dropped: Vec<(String, String, Node)>) {
    for (watch, key, node) in dropped {
        let (ext, rest) = key.split_once(':').unwrap_or((key.as_str(), ""));
        let surface = rest.split('@').next().unwrap_or_default();
        node.post(&json!({ "t": "view.unwatch", "watch": watch, "ext": ext, "surface": surface }));
    }
}

/// A block as the shell posted it.
fn block(v: &Value) -> Option<Block> {
    let n = |k: &str| v[k].as_u64().and_then(|n| u16::try_from(n).ok());
    Some(Block {
        key: v["key"].as_str()?.to_owned(),
        x: n("x")?,
        y: n("y")?,
        w: n("w")?,
        h: n("h")?,
        round: std::array::from_fn(|i| {
            v["round"][i]
                .as_u64()
                .and_then(|n| u16::try_from(n).ok())
                .unwrap_or(0)
        }),
    })
}

/// A terminal's output on its way to the shell: the first chunk at once, the next ones together, at most one
/// event a frame. An event a chunk swamped the shell: 40,000 lines printed in 6 s kept a typed key 4 s behind.
#[derive(Default)]
struct Outbox {
    /// A UTF-8 sequence cut between two chunks.
    carry: Vec<u8>,
    text: String,
    /// The last chunk's number.
    seq: u64,
    last: Option<std::time::Instant>,
    /// A send is due already (a timer runs).
    armed: bool,
    /// What waits starts with a screen to draw on a cleared terminal (a snapshot, a resync, a replay).
    reset: bool,
}

/// At most one output event a terminal in this time.
const OUT_FRAME: std::time::Duration = std::time::Duration::from_millis(16);

impl Outbox {
    /// A screen to draw anew comes next: what waits is of the screen it replaces, dropped.
    fn reset(&mut self) {
        self.carry.clear();
        self.text.clear();
        self.reset = true;
    }

    /// A chunk in: `Ok(())` to send now ([`Self::take`]), `Err(wait)` to send after `wait` (a timer to start),
    /// `None` held for the timer that runs.
    fn push(
        &mut self,
        bytes: &[u8],
        seq: u64,
        now: std::time::Instant,
    ) -> Option<Result<(), std::time::Duration>> {
        self.carry.extend_from_slice(bytes);
        self.text.push_str(&utf8_prefix(&mut self.carry));
        self.seq = seq;
        if self.armed || self.text.is_empty() {
            return None;
        }
        match self.last.map(|l| now.saturating_duration_since(l)) {
            Some(gone) if gone < OUT_FRAME => {
                self.armed = true;
                Some(Err(OUT_FRAME - gone))
            }
            _ => Some(Ok(())),
        }
    }

    /// What waits, sent now, and whether it starts with a screen to draw anew.
    fn take(&mut self, now: std::time::Instant) -> (String, bool) {
        self.armed = false;
        self.last = Some(now);
        (
            std::mem::take(&mut self.text),
            std::mem::take(&mut self.reset),
        )
    }
}

/// The longest whole-UTF-8 prefix of `buf`, taken out of it; a cut
/// sequence waits for the next chunk (bad bytes become U+FFFD).
fn utf8_prefix(buf: &mut Vec<u8>) -> String {
    let cut = match std::str::from_utf8(buf) {
        Ok(_) => buf.len(),
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        Err(_) => buf.len(),
    };
    let rest = buf.split_off(cut);
    let text = String::from_utf8_lossy(buf).into_owned();
    *buf = rest;
    text
}

/// Runs the harness beside this app (`orrery ext browse`, `orrery install`):
/// its stdout, or its stderr when it fails.
pub(crate) fn run_harness(args: &[&str]) -> Result<String, String> {
    run_bin(&crate::node::harness_bin(), args).inspect_err(|e| {
        crate::log::warn("host", &format!("`orrery {}` failed: {e}", args.join(" ")))
    })
}

/// As [`run_harness`], with `bin` as the harness.
pub(crate) fn run_bin(bin: &std::path::Path, args: &[&str]) -> Result<String, String> {
    let mut command = std::process::Command::new(bin);
    command.args(args).stdin(std::process::Stdio::null());
    // No console window flashes up over the app (window mode) while it runs.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let out = command.output().map_err(|e| {
        format!(
            "could not run `{}` ({e}): is Orrery installed?",
            bin.display()
        )
    })?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        Err(if err.is_empty() {
            format!("`orrery {}` failed", args.join(" "))
        } else {
            err
        })
    }
}

/// `orrery install <id> --yes` as [`run_bin`] runs it, with `on_step(step, n)` for each `orrery: <step> …` line
/// on its stderr as it comes (`downloading` 1, `verifying` 2, `installing` 3). Those lines are left out of the error.
pub(crate) fn run_install(
    bin: &std::path::Path,
    id: &str,
    on_step: &dyn Fn(&str, u32, u32),
) -> Result<String, String> {
    use std::io::{BufRead, Read};
    let args = ["install", id, "--yes", "--json"];
    let mut command = std::process::Command::new(bin);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let mut child = command.spawn().map_err(|e| {
        format!(
            "could not run `{}` ({e}): is Orrery installed?",
            bin.display()
        )
    })?;
    // stdout on its own thread, so a full pipe never stalls the child while stderr is read.
    let mut stdout = child.stdout.take().expect("piped");
    let out = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let mut err = Vec::new();
    for line in std::io::BufReader::new(child.stderr.take().expect("piped"))
        .lines()
        .map_while(Result::ok)
    {
        match step_of(&line) {
            Some((step, n, of)) => on_step(&step, n, of),
            None => err.push(line),
        }
    }
    let status = child
        .wait()
        .map_err(|e| format!("`orrery install {id}` failed ({e})"))?;
    let stdout = out.join().unwrap_or_default();
    if status.success() {
        return Ok(stdout);
    }
    let err = err.join("\n").trim().to_owned();
    let err = if err.is_empty() {
        format!("`orrery {}` failed", args.join(" "))
    } else {
        err
    };
    crate::log::warn(
        "host",
        &format!("`orrery {}` failed: {err}", args.join(" ")),
    );
    Err(err)
}

/// `{"step":2,"of":3,"verb":"verifying","id":"x"}` (`orrery install --json`) → `("verifying", 2, 3)`; any other
/// line is `None`.
fn step_of(line: &str) -> Option<(String, u32, u32)> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let n = u32::try_from(v["step"].as_u64()?).ok()?;
    let of = u32::try_from(v["of"].as_u64()?).ok()?;
    Some((v["verb"].as_str()?.to_owned(), n, of))
}

/// The largest image a paste saves, as the old ADE's (`pasted_image.rs`).
pub const PASTE_MAX: usize = 20 << 20;
/// Pasted images older than this go at start and at the next paste.
const PASTE_KEEP: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 60 * 60);
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Where pasted images are kept: `<ORRERY_HOME>/tmp/paste`.
pub(crate) fn paste_dir(home: &std::path::Path) -> PathBuf {
    home.join("tmp").join("paste")
}

/// Whether a file there is named as [`save_pasted`] names one.
pub(crate) fn is_paste(name: &str) -> bool {
    name.starts_with("paste-") && name.ends_with(".png")
}

/// The clipboard's image saved for a paste: `{ path, comments }`, `comments` when it can be commented on; `path` is null
/// when the clipboard holds no image.
fn paste_image() -> Result<Value, String> {
    let Some(png) = clipboard_png()? else {
        return Ok(json!({ "path": null }));
    };
    let home = orrery_config::layer::user_dir()
        .ok_or("No Orrery home was found: set ORRERY_HOME, or HOME / USERPROFILE")?;
    let path = save_pasted(&paste_dir(&home), &png, std::time::SystemTime::now())?;
    let comments = png.len() <= crate::threads::PICTURE_MAX;
    Ok(json!({ "path": path.display().to_string(), "comments": comments }))
}

/// Writes `png` as a new `paste-<ms>-<n>.png` in `dir` (made when missing), after removing the pastes there older
/// than [`PASTE_KEEP`].
pub fn save_pasted(
    dir: &std::path::Path,
    png: &[u8],
    now: std::time::SystemTime,
) -> Result<PathBuf, String> {
    if png.len() > PASTE_MAX {
        return Err(format!(
            "The image is {} MB; images up to {} MB can be pasted: save it and drag the file onto the session",
            png.len() >> 20,
            PASTE_MAX >> 20
        ));
    }
    if !png.starts_with(PNG_MAGIC) {
        return Err("The clipboard's image is not a PNG: copy it again from the Snipping Tool or a browser, or save it and drag the file onto the session".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| {
        format!(
            "{} could not be made ({e}): check that the folder can be written",
            dir.display()
        )
    })?;
    prune_pasted(dir, now);
    let ms = now
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    for n in 0..100 {
        let path = dir.join(format!("paste-{ms}-{n}.png"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                use std::io::Write as _;
                return f.write_all(png).map(|()| path.clone()).map_err(|e| {
                    format!(
                        "{} was not written ({e}): check the disk has room",
                        path.display()
                    )
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => {
                return Err(format!(
                    "{} was not written ({e}): check that the folder can be written",
                    path.display()
                ));
            }
        }
    }
    Err("Too many pastes this millisecond: paste again".into())
}

/// Removes the pastes in `dir` older than [`PASTE_KEEP`]; best effort (a file still open stays until the next).
pub fn prune_pasted(dir: &std::path::Path, now: std::time::SystemTime) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let ours = e.file_name().to_str().is_some_and(is_paste);
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > PASTE_KEEP));
        if ours && old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// The clipboard's PNG (what browsers, Office and the Snipping Tool put there), as nsh's Windows backend reads it.
#[cfg(windows)]
fn clipboard_png() -> Result<Option<Vec<u8>>, String> {
    use nsh_platform_windows::windows::{
        Win32::{
            Foundation::HGLOBAL,
            System::{
                DataExchange::{
                    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
                    RegisterClipboardFormatW,
                },
                Memory::{GlobalLock, GlobalSize, GlobalUnlock},
                Ole::CF_DIB,
            },
        },
        core::w,
    };
    // SAFETY: the clipboard is opened and closed here; its data is copied out while locked.
    unsafe {
        let png = RegisterClipboardFormatW(w!("PNG"));
        if IsClipboardFormatAvailable(png).is_err() {
            return match IsClipboardFormatAvailable(u32::from(CF_DIB.0)) {
                Ok(()) => Err("The clipboard holds a bitmap, not a PNG: copy the image from the Snipping Tool or a browser, or save it and drag the file onto the session".into()),
                Err(_) => Ok(None),
            };
        }
        OpenClipboard(None)
            .map_err(|_| "Another app has the clipboard open: paste again".to_owned())?;
        let bytes = GetClipboardData(png).ok().and_then(|h| {
            let memory = HGLOBAL(h.0);
            let ptr = GlobalLock(memory) as *const u8;
            if ptr.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(ptr, GlobalSize(memory)).to_vec();
            let _ = GlobalUnlock(memory);
            Some(bytes)
        });
        let _ = CloseClipboard();
        Ok(bytes)
    }
}

#[cfg(not(windows))]
fn clipboard_png() -> Result<Option<Vec<u8>>, String> {
    Err("Pasting an image works on Windows for now: save the image and drag the file onto the session".into())
}

/// A window's mouse event on a terminal, as xterm reports it to a program that asked (SGR `?1006`, else the first
/// encoding): `{ kind, button, col, row, shift, alt, ctrl, sgr, motion }`, the cell counted from 0. `kind`: `down`,
/// `up`, `drag`, `move`, `wheelUp`, `wheelDown`, `wheelLeft` or `wheelRight`; `motion`: the moves it asked for (0
/// none, `?1000`; 1 with a button held, `?1002`; 2 all, `?1003`). `None`: nothing to send (a move the program did
/// not ask for, or an event it cannot read).
///
/// shortcut: the first encoding is sent as text, right up to column and row 95; past that its bytes are UTF-8 (as
/// `?1005` would send). Upgrade if a CLI without SGR needs wider.
pub fn mouse_text(d: &Value) -> Option<String> {
    let button = match d["button"].as_str() {
        Some("right") => 2u32,
        Some("middle") => 1,
        _ => 0,
    };
    let (sgr, motion) = (d["sgr"] == true, d["motion"].as_u64().unwrap_or(0));
    let kind = d["kind"].as_str()?;
    let mut code = match kind {
        "down" => button,
        "up" if sgr => button,
        "up" => 3,
        // A move is a press with 32 added (3: no button), sent only as far as the program asked.
        "drag" if motion >= 1 => button + 32,
        "move" if motion >= 2 => 3 + 32,
        "wheelUp" => 64,
        "wheelDown" => 65,
        "wheelLeft" => 66,
        "wheelRight" => 67,
        _ => return None,
    };
    for (key, add) in [("shift", 4), ("alt", 8), ("ctrl", 16)] {
        if d[key] == true {
            code += add;
        }
    }
    let at = |k: &str| u32::from(u16::try_from(d[k].as_u64().unwrap_or(0)).unwrap_or(u16::MAX)) + 1;
    let (x, y) = (at("col"), at("row"));
    if sgr {
        let end = if kind == "up" { 'm' } else { 'M' };
        return Some(format!("\x1b[<{code};{x};{y}{end}"));
    }
    let byte = |n: u32| char::from_u32(n + 32);
    Some(format!("\x1b[M{}{}{}", byte(code)?, byte(x)?, byte(y)?))
}

#[cfg(test)]
mod tests {
    use super::{Arc, Core, Mutex, NOTICE_ACTIONS, Reply, Value};
    use super::{
        OUT_FRAME, Outbox, PASTE_MAX, mouse_text, outside_refusal, outside_workspaces, save_pasted,
        step_of, utf8_prefix,
    };

    /// The refusal a reply carries.
    fn refusal_of(r: Result<Value, String>) -> Value {
        serde_json::from_str::<Value>(&r.expect_err("refused")).expect("JSON")["refused"].clone()
    }

    #[test]
    fn an_install_step_line_is_progress_and_any_other_line_is_the_error() {
        assert_eq!(
            step_of(r#"{"step":2,"of":3,"verb":"verifying","id":"jira"}"#),
            Some(("verifying".to_owned(), 2, 3))
        );
        assert_eq!(
            step_of(r#"{"step":1,"of":2,"verb":"verifying","id":"./x"}"#).map(|s| s.2),
            Some(2)
        );
        assert_eq!(step_of("orrery: verifying ./x…"), None);
        assert_eq!(step_of("error: verifying failed"), None);
    }

    /// A watch that is not held any more (its node was replaced after an update, or it never was): stopping it is
    /// answered here, with no node and no error. Before, the new node refused it ("`files` holds no watch `w-6`")
    /// and that went out as an error report.
    #[test]
    fn stopping_a_watch_its_node_took_away_is_no_error() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        let (tx, rx) = std::sync::mpsc::channel();
        let reply: Reply = Box::new(move |r| tx.send(r).unwrap());
        core.view_request(
            "files:tree",
            "files",
            "tree",
            json!({ "t": "view.unwatch", "watch": "w-6" }),
            reply,
        );
        assert_eq!(
            rx.try_recv().unwrap(),
            Ok(json!({})),
            "answered at once, though no node is connected"
        );
    }

    /// Audit A1: a panic while the shared state is held does not poison it. With a std mutex every later lock
    /// panicked and the whole desktop went down with the one handler that failed.
    #[test]
    fn a_panic_holding_the_shared_state_leaves_it_usable() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        let shared = Arc::clone(&core.shared);
        let died = std::thread::spawn(move || {
            let mut s = shared.lock();
            s.rescan = true;
            panic!("a handler fails while it holds the state");
        })
        .join();
        assert!(died.is_err(), "the thread panicked");
        assert!(
            core.shared.lock().rescan,
            "the lock is taken again and the write before the panic is read"
        );
    }

    fn manifest(requires: &str) -> orrery_ext_api::ExtensionManifest {
        orrery_ext_api::ExtensionManifest::from_toml_str(
            &format!(
                "[extension]\napi = \"orrery-ext/2\"\nid = \"docs\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.panel]\nentry = \"views/panel.tsx\"\n\n[pane.editor]\nentry = \"panes/editor.tsx\"\ntitle = \"Docs\"\n\n[requires]\n{requires}\n"
            ),
            "orrery.toml",
        )
        .expect("a manifest")
    }

    /// Audit 2026-12-17 A9: the host keeps no consent rule of its own: `openUrl`, `tabs` and another extension's
    /// `run` are answered with the refusal `orrery_policy` gives, word for word.
    #[test]
    fn the_host_asks_policy_for_links_tabs_and_runs() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        let m = manifest("read = [\"workspace\"]");
        let installed = crate::extensions::Installed {
            id: "docs".into(),
            dir: std::env::temp_dir(),
            dev: false,
            workspace: false,
            manifest: m.clone(),
        };
        core.installed.put(
            (),
            (),
            super::Exts {
                scanned: Vec::new(),
                broken: Vec::new(),
                shipped: Vec::new(),
                views: vec![installed],
            },
        );
        {
            let mut s = core.shared.lock();
            s.desk = json!({ "panes": [{ "id": "p2", "kind": "files:editor" }] });
            core.registry.lock().commands =
                vec![json!({ "key": "review:panel", "ext": "review", "name": "review.comment" })];
        }
        let got: Got = Arc::default();
        let policy = |r: Result<(), orrery_proto::view::Refused>| {
            let r = r.unwrap_err();
            json!({ "why": r.why, "fix": r.fix })
        };
        core.view_app(
            "docs:panel",
            "docs",
            json!({ "op": "openUrl", "url": "https://getorrery.dev" }),
            keep(&got),
        );
        assert_eq!(
            refusal_of(got.lock().pop().unwrap()),
            policy(orrery_policy::check_open_url(&m, "https://getorrery.dev"))
        );
        let args = json!({ "pane": "p2" });
        core.view_app(
            "docs:panel",
            "docs",
            json!({ "op": "tabs", "ask": "closePane", "args": args }),
            keep(&got),
        );
        let desk = core.shared.lock().desk.clone();
        assert_eq!(
            refusal_of(got.lock().pop().unwrap()),
            policy(orrery_policy::check_tabs(
                &m,
                "docs",
                "docs:panel",
                "closePane",
                &args,
                &desk
            ))
        );
        core.view_app(
            "docs:panel",
            "docs",
            json!({ "op": "run", "name": "review.comment" }),
            keep(&got),
        );
        assert_eq!(
            refusal_of(got.lock().pop().unwrap()),
            policy(orrery_policy::view::check_run(&m, "review.comment"))
        );
    }

    #[test]
    fn a_view_without_the_run_line_is_refused_with_the_line_to_add() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        core.installed.put(
            (),
            (),
            super::Exts {
                scanned: Vec::new(),
                broken: Vec::new(),
                shipped: Vec::new(),
                views: vec![crate::extensions::Installed {
                    id: "docs".into(),
                    dir: std::env::temp_dir(),
                    dev: false,
                    workspace: false,
                    manifest: manifest("read = [\"workspace\"]"),
                }],
            },
        );
        let descriptor =
            json!({ "title": "Rename a session", "description": "Renames.", "exposed": true });
        core.host_action(
            "orrery.session.rename",
            &descriptor,
            Arc::new(|_, _, reply| reply(Ok(Value::Null))),
        )
        .unwrap();
        let got: Got = Arc::default();
        core.view_app(
            "docs:panel",
            "docs",
            json!({ "op": "run", "name": "orrery.session.rename" }),
            keep(&got),
        );
        let refused = refusal_of(got.lock().pop().unwrap());
        assert!(
            refused["fix"]
                .as_str()
                .unwrap()
                .contains("ui = [\"run:orrery.session.rename\"]"),
            "{refused}"
        );
    }

    fn names(l: &[&str]) -> std::collections::HashSet<String> {
        l.iter().map(|k| (*k).to_owned()).collect()
    }

    /// Feedback asks (board `#feedback-asks` 04): a bad pane state is refused and nothing kept; a good one is kept
    /// under the caller's own key; null and its view closing forget it.
    #[test]
    fn a_pane_status_is_checked_kept_by_its_view_and_forgotten_on_close() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        let got: Got = Arc::default();
        let status = |key: &str, s: Value| {
            core.view_app(
                key,
                "docs",
                json!({ "op": "status", "status": s }),
                keep(&got),
            )
        };
        for bad in [
            json!({ "count": -1 }),
            json!({ "count": 2.5 }),
            json!({ "loading": false }),
            json!({ "failed": "x".repeat(201) }),
            json!("3"),
        ] {
            status("docs:panel", bad);
            assert!(got.lock().pop().unwrap().is_err());
        }
        assert!(core.registry.lock().status.is_empty());
        status("docs:panel", json!({ "count": 3 }));
        assert!(got.lock().pop().unwrap().is_ok());
        assert_eq!(
            core.registry.lock().status.get("docs:panel"),
            Some(&json!({ "count": 3 }))
        );
        status("docs:panel", Value::Null);
        assert!(core.registry.lock().status.is_empty());
        status("docs:editor@p1", json!({ "loading": true }));
        status("docs:panel", json!({ "failed": "git is not installed" }));
        core.forget_views(&names(&["docs:editor@p1"]), &names(&["docs"]));
        let s = core.registry.lock();
        assert_eq!(s.status.keys().collect::<Vec<_>>(), vec!["docs:panel"]);
    }

    /// A value named after a pane (`drafts@p1`) goes when that pane closes, and only then: a rescan that keeps the pane, a
    /// reload and another pane or extension leave it.
    #[test]
    fn a_shared_value_of_a_closed_pane_goes_with_it_and_a_reload_keeps_it() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        for (ext, key) in [
            ("files", "drafts@p1"),
            ("files", "drafts@p11"),
            ("files", "changes"),
            ("docs", "drafts@p1"),
        ] {
            core.set_shared(ext, key, |_| Some(json!("text")));
        }
        let kept = |ext: &str, key: &str| core.shared_value(ext, key).is_some();
        let exts = names(&["files", "docs"]);
        core.view_reloaded("files:files@p1");
        core.forget_views(&names(&[]), &exts);
        assert!(kept("files", "drafts@p1"), "loaded again, not closed");
        core.forget_views(&names(&["files:files@p1"]), &exts);
        assert!(!kept("files", "drafts@p1"), "its pane closed");
        assert!(kept("files", "drafts@p11"), "another pane's");
        assert!(kept("files", "changes"), "no pane's");
        assert!(kept("docs", "drafts@p1"), "another extension's");
    }

    /// Feedback asks (board `#feedback-asks` 03): a notice's action label is capped (over it: the text alone), its id
    /// is the host's and not the view's, a press reaches only its own view, once, and nothing once that view is gone.
    #[test]
    fn a_notice_action_is_capped_and_goes_only_to_its_own_view() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        let ask = core.notice(
            "notes:pad",
            "notes",
            &json!({ "text": "Deleted", "action": { "label": "Undo", "id": "1" } }),
        );
        assert_eq!(ask["action"]["label"], "Undo");
        let id = ask["action"]["id"].as_str().unwrap().to_owned();
        assert_ne!(id, "1", "the shell never holds the view's own id");
        let other = core.notice(
            "todo:list",
            "todo",
            &json!({ "text": "Moved", "action": { "label": "Open", "id": "1" } }),
        );
        let other = other["action"]["id"].as_str().unwrap().to_owned();
        assert_ne!(id, other);
        let long = "x".repeat(orrery_policy::view::NOTICE_LABEL_MAX + 1);
        let capped = core.notice(
            "notes:pad",
            "notes",
            &json!({ "text": "Deleted", "action": { "label": long, "id": "2" } }),
        );
        assert_eq!(capped, json!({ "op": "notify", "text": "Deleted" }));
        assert_eq!(
            core.notice("notes:pad", "notes", &json!({ "text": "Saved" })),
            json!({ "op": "notify", "text": "Saved" })
        );

        assert_eq!(
            core.registry
                .lock()
                .notice_pressed("n-00000000000000000000000000000000"),
            None
        );
        assert_eq!(
            core.registry.lock().notice_pressed(&id),
            Some(("notes:pad".to_owned(), "1".to_owned()))
        );
        assert_eq!(
            core.registry.lock().notice_pressed(&id),
            None,
            "pressed once"
        );
        core.forget_views(&names(&["todo:list"]), &names(&["notes"]));
        assert!(
            !core.notice_pressed(&other),
            "its view is gone: nothing runs"
        );

        let ids: Vec<String> = (0..=NOTICE_ACTIONS)
            .map(|i| {
                core.registry
                    .lock()
                    .offer_notice("notes:pad", &i.to_string())
            })
            .collect();
        assert_eq!(
            core.registry.lock().notice_pressed(&ids[0]),
            None,
            "the oldest was pushed out"
        );
        assert!(
            core.registry
                .lock()
                .notice_pressed(&ids[NOTICE_ACTIONS])
                .is_some()
        );
    }

    /// A core whose installed extension `review` describes `review.comment` in its manifest (as `rescan` fills it),
    /// and a reply that keeps what it got.
    type Got = Arc<Mutex<Vec<Result<Value, String>>>>;

    fn with_action() -> (tokio::runtime::Runtime, Core, Got) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        let m = orrery_ext_api::ExtensionManifest::from_toml_str(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"review\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\
             [action.comment]\ntitle = \"Comment\"\ndescription = \"Adds a comment.\"\n\
             [action.comment.input]\npath = \"string\"\nline = \"number\"\n[action.comment.returns]\nid = \"string\"\n",
            "orrery.toml",
        )
        .expect("a manifest");
        core.registry.lock().manifest_actions = m
            .described
            .iter()
            .map(|a| ("review".to_owned(), a.clone()))
            .collect();
        (rt, core, Arc::default())
    }

    fn keep(got: &Got) -> Reply {
        let got = Arc::clone(got);
        Box::new(move |r| got.lock().push(r))
    }

    #[test]
    fn a_manifests_action_is_listed_before_its_view_and_a_call_waits_for_it() {
        let (_rt, core, got) = with_action();
        let listed = core.actions();
        assert_eq!(
            (listed.len(), listed[0].action.id.as_str(), listed[0].loaded),
            (1, "review.comment", false)
        );
        // Called before the view declared it: it waits, then reaches the view that does.
        core.run_action(
            "review.comment",
            json!({ "path": "a.rs", "line": 3 }),
            json!({ "kind": "menu" }),
            keep(&got),
        );
        assert!(got.lock().is_empty(), "nothing answered yet");
        core.view_app(
            "review:panel",
            "review",
            json!({ "op": "command", "name": "review.comment" }),
            keep(&got),
        );
        assert!(core.actions()[0].loaded);
        assert_eq!(
            got.lock().pop(),
            Some(Ok(Value::Null)),
            "the declaration answered"
        );
        // Another view cannot answer it; its own view's answer reaches the caller, checked against `returns`.
        core.view_app(
            "other:panel",
            "other",
            json!({ "op": "answer", "call": "call-1", "ok": true, "value": { "id": "c1" } }),
            keep(&got),
        );
        assert!(got.lock().pop().unwrap().is_err());
        core.view_app(
            "review:panel",
            "review",
            json!({ "op": "answer", "call": "call-1", "ok": true, "value": { "id": "c1" } }),
            keep(&got),
        );
        let answers = std::mem::take(&mut *got.lock());
        assert_eq!(answers, vec![Ok(json!({ "id": "c1" })), Ok(Value::Null)]);
        // A result that does not fit `returns` is an error naming the field.
        core.run_action(
            "review.comment",
            json!({ "path": "a.rs", "line": 3 }),
            json!({ "kind": "menu" }),
            keep(&got),
        );
        core.view_app(
            "review:panel",
            "review",
            json!({ "op": "answer", "call": "call-2", "ok": true, "value": { "id": 7 } }),
            keep(&got),
        );
        let first = got.lock().remove(0).unwrap_err();
        assert!(first.contains("`id` wants a string"), "{first}");
    }

    #[test]
    fn a_call_is_refused_for_its_input_exposure_or_name_with_the_fix() {
        let (_rt, core, got) = with_action();
        core.run_action(
            "review.comment",
            json!({ "path": "a.rs", "line": "3" }),
            json!({ "kind": "menu" }),
            keep(&got),
        );
        core.run_action(
            "review.comment",
            json!({ "path": "a.rs", "line": 3 }),
            json!({ "kind": "agent" }),
            keep(&got),
        );
        core.run_action(
            "review.nope",
            Value::Null,
            json!({ "kind": "agent" }),
            keep(&got),
        );
        let why: Vec<Value> = got.lock().drain(..).map(refusal_of).collect();
        assert_eq!(
            why[0]["why"],
            "`review.comment`: its input `line` wants a number, not a string"
        );
        // Not exposed, to an agent: the same words as no such action (decision 0188 §4).
        assert_eq!(
            why[1],
            why[2]
                .to_string()
                .replace("review.nope", "review.comment")
                .parse::<Value>()
                .unwrap()
        );
        assert!(
            why[2]["why"]
                .as_str()
                .unwrap()
                .contains("no action `review.nope`")
        );
        assert!(
            core.registry.lock().calls.is_empty(),
            "a refused call runs nothing"
        );
    }

    /// `orrery command`'s asks (decision 0188), relayed by a real node table to this core over the node wire, as
    /// `POST /control` would ask it, with no window drawn: only the exposed action is listed, shown and run, for a
    /// session the tabs show; the rest is refused with the fix.
    #[test]
    fn orrery_command_reaches_the_app_through_the_node() {
        use serde_json::json;
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        let m = orrery_ext_api::ExtensionManifest::from_toml_str(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"notes\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\
             [action.note]\ntitle = \"Note\"\ndescription = \"Adds a note.\"\nexposed = true\n\
             [action.note.input]\ntext = \"string\"\n[action.note.returns]\nid = \"string\"\n\
             [action.wipe]\ntitle = \"Wipe\"\ndescription = \"Deletes every note.\"\n",
            "orrery.toml",
        )
        .expect("a manifest");
        {
            let mut s = core.shared.lock();
            core.registry.lock().manifest_actions = m
                .described
                .iter()
                .map(|a| ("notes".to_owned(), a.clone()))
                .collect();
            s.tabs = json!([{ "terminal": "t-01", "kind": "agent" }, { "terminal": "box/t-01", "kind": "agent" }]);
        }
        let table = Arc::new(orrery_transport::node::Sessions::new());
        let served = Arc::clone(&table);
        rt.block_on(async {
            let (app_r, node_w) = tokio::io::duplex(1 << 16);
            let (node_r, app_w) = tokio::io::duplex(1 << 16);
            // The node's side, as `orrery node --stdio` serves an app: the Hello read, then node requests.
            tokio::spawn(async move {
                let mut lines = BufReader::new(node_r).lines();
                let _hello = lines.next_line().await.unwrap();
                let inbound = futures_util::stream::unfold(lines, |mut l| async move {
                    l.next_line().await.ok().flatten().map(|x| (x, l))
                });
                let (out, mut rx) = tokio::sync::mpsc::channel::<String>(64);
                let mut node_w = node_w;
                tokio::spawn(async move {
                    while let Some(t) = rx.recv().await {
                        if node_w.write_all(format!("{t}\n").as_bytes()).await.is_err() {
                            break;
                        }
                    }
                });
                orrery_transport::listener::channel::serve_node_only(
                    &served,
                    Box::pin(inbound),
                    &out,
                )
                .await;
            });
            let node = crate::node::Node::lines(app_r, app_w, core.listener())
                .await
                .unwrap();
            *core.node.lock() = Some(node);
        });
        let ask = |raw: Value| rt.block_on(table.node_request(&raw)).expect("answered");
        // Before the window has said it serves them: no window, at once.
        let early = ask(json!({ "t": "actions.list", "id": "l0" }));
        assert!(early.refused.is_some_and(|r| r.fix.contains("open Orrery")));
        core.serve_actions();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let list = loop {
            let r = ask(json!({ "t": "actions.list", "id": "l1" }));
            if r.ok {
                break r.value.unwrap();
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the window never served them: {r:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(100));
        };
        let ids: Vec<&str> = list["actions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|a| a["action"]["id"].as_str())
            .collect();
        assert_eq!(ids, ["notes.note"], "the unexposed one is not listed");
        let shown = ask(json!({ "t": "actions.show", "id": "s1", "action": "notes.note" }));
        assert_eq!(
            shown.value.unwrap()["action"]["input"]["text"]["type"],
            "string"
        );
        let why = |r: orrery_transport::reply::Reply| r.refused.expect("refused");
        let hidden = why(ask(
            json!({ "t": "actions.show", "id": "s2", "action": "notes.wipe" }),
        ));
        assert!(hidden.why.contains("no action `notes.wipe`"), "{hidden:?}");
        let run = |id: &str, input: Value, session: &str| json!({ "t": "actions.run", "id": "r", "action": id, "input": input, "session": session, "node": "n1" });
        assert_eq!(
            why(ask(run("notes.wipe", json!({}), "t-01"))).why,
            hidden.why,
            "not exposed reads as unknown"
        );
        let stranger = why(ask(run("notes.note", json!({ "text": "hi" }), "t-99")));
        assert!(
            stranger.why.contains("no session `t-99`") && stranger.fix.contains("--session"),
            "{stranger:?}"
        );
        let other = why(ask(run("notes.note", json!({ "text": "hi" }), "box/t-01")));
        assert!(
            other.why.contains("no session"),
            "another machine's terminal is not this node's: {other:?}"
        );
        let bad = why(ask(run("notes.note", json!({ "text": 3 }), "t-01")));
        assert!(bad.why.contains("`text` wants a string"), "{bad:?}");
        // A good call reaches the view that declared it, as an agent of the session; its answer comes back.
        let got: Got = Arc::default();
        core.view_app(
            "notes:panel",
            "notes",
            json!({ "op": "command", "name": "notes.note" }),
            keep(&got),
        );
        let t = Arc::clone(&table);
        let running = rt.spawn(async move {
            t.node_request(&run("notes.note", json!({ "text": "hi" }), "t-01"))
                .await
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let caller = loop {
            if let Some(c) = core.registry.lock().calls.get("call-1") {
                break c.caller.clone();
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the call never reached the app"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        assert_eq!(
            caller,
            json!({ "kind": "agent", "session": "t-01", "node": "n1" })
        );
        core.view_app(
            "notes:panel",
            "notes",
            json!({ "op": "answer", "call": "call-1", "ok": true, "value": { "id": "n1" } }),
            keep(&got),
        );
        let done = rt.block_on(running).unwrap().expect("answered");
        assert_eq!((done.ok, done.value), (true, Some(json!({ "id": "n1" }))));
    }

    /// Decision 0218: only the seal this window gave its node says that the caller's proof was checked.
    #[test]
    fn a_seal_of_another_window_is_no_proof() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        let other = Core::new(rt.handle().clone(), std::env::temp_dir());
        let from = |more: Value| {
            let mut frame = json!({ "session": "t-01", "node": "n1" });
            for (k, v) in more.as_object().unwrap() {
                frame[k.as_str()] = v.clone();
            }
            core.caller_of(&frame)
        };
        let claimed = json!({ "kind": "agent", "session": "t-01", "node": "n1" });
        for wrong in [
            json!({}),
            json!({ "seal": &*other.seal }),
            json!({ "seal": "" }),
            json!({ "seal": null }),
            json!({ "seal": true }),
            json!({ "proved": true, "proof": "x" }),
        ] {
            assert_eq!(from(wrong.clone()), claimed, "{wrong}");
        }
        assert_eq!(from(json!({ "seal": &*core.seal }))["proved"], true);
        assert!(core.seal.len() > 32);
    }

    #[test]
    fn orrerys_own_agent_is_one_of_the_sessions_served() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        core.shared.lock().tabs = json!([
            { "terminal": "t-01", "kind": "agent" },
            { "terminal": "orrery:7", "kind": "orrery" },
        ]);
        core.own_sessions
            .lock()
            .insert("0198-uuid".into(), "orrery:7".into());
        assert!(core.served().contains(&"0198-uuid".to_owned()));
        // The shell knows it by its tab.
        let frame = json!({ "session": "0198-uuid", "node": "n1", "seal": &*core.seal });
        let caller = core.caller_of(&frame);
        assert_eq!(
            caller,
            json!({ "kind": "agent", "session": "orrery:7", "node": "n1", "proved": true })
        );
        let shown = super::local_terminals(&core.shared.lock().tabs);
        assert!(super::run_allowed("orrery.thread.list", "orrery:7", &shown));
    }

    /// Decision 0218: one `allow` of `orrery` in its rules must not be a way around the others.
    #[test]
    fn orrerys_own_agent_may_list_and_answer_threads_and_nothing_else() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        core.shared.lock().tabs = json!([
            { "terminal": "t-01", "kind": "agent" },
            { "terminal": "orrery:7", "kind": "orrery" },
            // Its session is not known yet.
            { "terminal": "orrery:8", "kind": "orrery" },
        ]);
        core.own_sessions
            .lock()
            .insert("0198-uuid".into(), "orrery:7".into());
        let words = json!({ "title": "T", "description": "D.", "exposed": true });
        let threads = ["orrery.thread.list", "orrery.thread.reply"];
        let others = [
            "orrery.thread.add",
            "orrery.session.create",
            super::RELOAD_ACTION,
        ];
        for id in threads.into_iter().chain(others) {
            let run: super::HostAction = Arc::new(|_, _, reply| reply(Ok(json!("ran"))));
            core.host_action(id, &words, run).unwrap();
        }
        // An extension's, by its manifest.
        let push = orrery_ext_api::action::descriptor("changes.push", "push", &words).unwrap();
        core.registry
            .lock()
            .manifest_actions
            .push(("changes".to_owned(), push));
        let ask = |ask: &str, id: &str, session: &str, seal: &str| {
            let got: Got = Arc::default();
            let frame =
                json!({ "ask": ask, "action": id, "session": session, "seal": seal, "input": {} });
            core.answer_ask(&frame, keep(&got));
            got.lock().pop()
        };
        let seal = &*core.seal;
        // Shown with its proof, without it, and by its tab's id.
        for (session, seal) in [
            ("0198-uuid", seal),
            ("0198-uuid", ""),
            ("orrery:7", ""),
            ("orrery:8", ""),
        ] {
            let list = ask("actions.list", "", session, seal).unwrap().unwrap();
            let mut ids: Vec<&str> = list["actions"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|a| a["action"]["id"].as_str())
                .collect();
            ids.sort_unstable();
            assert_eq!(ids, threads, "{session}");
            for id in threads {
                assert!(ask("actions.show", id, session, seal).unwrap().is_ok());
                assert_eq!(
                    ask("actions.run", id, session, seal),
                    Some(Ok(json!("ran")))
                );
            }
            for id in others.into_iter().chain(["changes.push", "no.such", ""]) {
                for way in ["actions.show", "actions.run"] {
                    let said = ask(way, id, session, seal).unwrap().unwrap_err();
                    assert!(
                        said.contains("answers threads only") && said.contains("in your reply"),
                        "{way} {id} {session}: {said}"
                    );
                }
            }
        }
        // With another's session it is still itself, and answers in no thread of that one (no proof: `threads/agents.rs`).
        let from = |ask: &str, id: &str, from: &str| {
            let got: Got = Arc::default();
            let frame =
                json!({ "ask": ask, "action": id, "session": "t-01", "from": from, "input": {} });
            core.answer_ask(&frame, keep(&got));
            got.lock().pop()
        };
        for own in ["0198-uuid", "orrery:7", "orrery:8"] {
            let list = from("actions.list", "", own).unwrap().unwrap();
            assert_eq!(list["actions"].as_array().unwrap().len(), threads.len());
            for id in others.into_iter().chain(["changes.push"]) {
                let said = from("actions.run", id, own).unwrap().unwrap_err();
                assert!(said.contains("answers threads only"), "{id} {own}: {said}");
            }
        }
        // Its tab closed while it runs, or it is another window's: nothing here knows it but its id.
        let closed = orrery_proto::SessionId::new().to_string();
        for id in others {
            let said = from("actions.run", id, &closed).unwrap().unwrap_err();
            assert!(said.contains("answers threads only"), "{id}: {said}");
            let said = ask("actions.run", id, &closed, "").unwrap().unwrap_err();
            assert!(said.contains("answers threads only"), "{id}: {said}");
        }
        for other in ["t-02", ""] {
            let ran = from("actions.run", "orrery.session.create", other);
            assert_eq!(
                ran,
                Some(Ok(json!("ran"))),
                "a terminal's own call for another"
            );
        }
        // Another agent has what it had.
        let list = ask("actions.list", "", "t-01", seal).unwrap().unwrap();
        assert_eq!(list["actions"].as_array().unwrap().len(), 6);
        assert!(
            ask("actions.show", "changes.push", "t-01", seal)
                .unwrap()
                .is_ok()
        );
        for id in others {
            assert_eq!(ask("actions.run", id, "t-01", seal), Some(Ok(json!("ran"))));
        }
        // It waits for its view.
        assert_eq!(ask("actions.run", "changes.push", "t-01", seal), None);
    }

    /// Audit 2026-12-17 A12 + P14: a closed view's commands, props, shared values and asks stayed for the whole run,
    /// and a described call could still go to its key.
    #[test]
    fn a_closed_views_registrations_go_with_it_and_its_calls_wait_for_a_new_one() {
        let (_rt, core, got) = with_action();
        let (board, panel) = ("review:board@p1", "review:panel");
        core.view_app(
            board,
            "review",
            json!({ "op": "command", "name": "review.comment" }),
            keep(&got),
        );
        core.view_app(
            panel,
            "review",
            json!({ "op": "command", "name": "other" }),
            keep(&got),
        );
        core.run_action(
            "review.comment",
            json!({ "path": "a.rs", "line": 3 }),
            json!({ "kind": "menu" }),
            keep(&got),
        );
        got.lock().clear();
        {
            let mut s = core.registry.lock();
            s.props.insert(board.to_owned(), json!({ "x": 1 }));
            s.props.insert(panel.to_owned(), json!({ "x": 2 }));
            s.kv.insert(("review".to_owned(), "n".to_owned()), json!(1));
            s.kv.insert(("removed".to_owned(), "n".to_owned()), json!(1));
            s.asks
                .insert("ask-1".to_owned(), (board.to_owned(), keep(&got)));
            s.refused.push((board.to_owned(), json!({})));
        }
        let set = |l: &[&str]| {
            l.iter()
                .map(|k| (*k).to_owned())
                .collect::<std::collections::HashSet<String>>()
        };
        core.forget_views(&set(&[board]), &set(&["review"]));
        let s = core.registry.lock();
        let keys: Vec<&str> = s
            .commands
            .iter()
            .filter_map(|c| c["key"].as_str())
            .collect();
        assert_eq!(keys, [panel], "the closed view's commands go");
        assert_eq!(s.props.keys().collect::<Vec<_>>(), [panel]);
        assert_eq!(
            s.kv.keys().map(|(e, _)| e.as_str()).collect::<Vec<_>>(),
            ["review"],
            "a removed extension's values go"
        );
        assert!(s.asks.is_empty() && s.refused.is_empty());
        assert_eq!(
            s.calls["call-1"].key, None,
            "the call waits for a view that declares it again"
        );
        drop(s);
        let answered = got.lock().pop().expect("the ask is answered");
        assert!(answered.unwrap_err().contains("closed"));
    }

    /// UX audit 2026-12-17 B26: a view closes its own popup, and only while it is the one open.
    #[test]
    fn only_the_open_popup_closes_itself() {
        let (_rt, core, got) = with_action();
        let close = |k: &str| {
            core.view_app(k, "browser", json!({ "op": "closeSelf" }), keep(&got));
            got.lock().pop().expect("answered")
        };
        assert!(
            close("browser:open")
                .unwrap_err()
                .contains("not the popup open now"),
            "no popup open"
        );
        core.shared.lock().screen_mut().popup = Some(super::Block {
            key: "browser:open".to_owned(),
            ..super::Block::default()
        });
        assert!(
            close("browser:page@p1").is_err(),
            "another view of it cannot close it"
        );
        assert_eq!(close("browser:open"), Ok(Value::Null));
    }

    /// UX audit 2026-12-17 B9: the folder needs both parts.
    #[test]
    fn worktree_path_needs_a_folder_and_a_branch() {
        let (_rt, core, got) = with_action();
        core.view_app(
            "worktrees:panel",
            "worktrees",
            json!({ "op": "worktreePath", "top": "C:/p/shop" }),
            keep(&got),
        );
        assert!(
            got.lock()
                .pop()
                .unwrap()
                .unwrap_err()
                .contains("worktreePath(top, branch)")
        );
    }

    /// A core whose node answers every request with `{}`, and what reached it.
    fn with_node() -> (tokio::runtime::Runtime, Core, Arc<Mutex<Vec<Value>>>) {
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        rt.block_on(async {
            let (app_r, mut node_w) = tokio::io::duplex(1 << 16);
            let (node_r, app_w) = tokio::io::duplex(1 << 16);
            tokio::spawn(async move {
                let mut lines = BufReader::new(node_r).lines();
                let _hello = lines.next_line().await;
                let mut answer = json!({ "format": "json", "protocol": "1.0" });
                loop {
                    let line = format!("{answer}\n");
                    if node_w.write_all(line.as_bytes()).await.is_err() {
                        return;
                    }
                    let Ok(Some(line)) = lines.next_line().await else {
                        return;
                    };
                    let request: Value = serde_json::from_str(&line).unwrap();
                    answer =
                        json!({ "t": "reply", "reqId": request["id"], "ok": true, "value": {} });
                    log.lock().push(request);
                }
            });
            let node = crate::node::Node::lines(app_r, app_w, core.listener())
                .await
                .unwrap();
            *core.node.lock() = Some(node);
        });
        (rt, core, asked)
    }

    /// Browser as the shell posts it: its page in a folder, one beside a session, its dialog, and a session on
    /// `machine` that had the keys last.
    fn with_browser(core: &Core, machine: &str, front: &str) {
        let mut s = core.shared.lock();
        s.focus = json!({ "cwd": "C:/shop", "machine": machine });
        s.desk = json!({
            "folder": front,
            "folders": [{ "id": "shop" }, { "id": "Browser", "view": "browser:page" }],
        });
        s.views = json!([{ "key": "browser:open", "place": "popup" }]);
        s.screen_mut().panes = json!([
            { "key": "browser:page@p1", "ext": "browser", "pane": "page", "id": "p1", "place": true },
            { "key": "browser:page@p2", "ext": "browser", "pane": "page", "id": "p2" },
        ]);
    }

    fn asks(core: &Core, key: &str, request: Value) -> Result<Value, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        let reply: Reply = Box::new(move |r| tx.send(r).unwrap());
        core.view_request(key, "browser", "page", request, reply);
        rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap()
    }

    #[test]
    fn a_view_in_a_folder_borrows_no_session() {
        let (_rt, core, asked) = with_node();
        let cwd_of = |key: &str, request: Value| {
            asks(&core, key, request).unwrap();
            asked.lock().pop().unwrap()["cwd"].clone()
        };
        let exec = || json!({ "t": "view.exec", "cmd": "git", "args": [] });
        with_browser(&core, crate::machines::LOCAL, "Browser");
        assert_eq!(cwd_of("browser:page@p1", exec()), Value::Null);
        assert_eq!(cwd_of("browser:open", exec()), Value::Null, "its dialog");
        assert_eq!(cwd_of("browser:page@p2", exec()), "C:/shop");
        assert_eq!(
            cwd_of(
                "browser:page@p1",
                json!({ "t": "view.list", "path": ".", "cwd": "C:/api" })
            ),
            "C:/api",
            "one it names goes to the node, which checks it"
        );
        // The same dialog over a session is beside that session; the page in its folder still is not.
        with_browser(&core, crate::machines::LOCAL, "shop");
        assert_eq!(cwd_of("browser:open", exec()), "C:/shop");
        assert_eq!(cwd_of("browser:page@p1", exec()), Value::Null);
    }

    #[test]
    fn it_asks_this_computers_node_whatever_is_focused() {
        let (_rt, core, asked) = with_node();
        with_browser(&core, "run26-away", "Browser");
        let read = || json!({ "t": "view.read", "path": "C:/api/a.txt" });
        for key in ["browser:page@p1", "browser:open"] {
            asks(&core, key, read()).unwrap();
            assert_eq!(asked.lock().pop().unwrap()["path"], "C:/api/a.txt", "{key}");
        }
        assert!(
            asks(&core, "browser:page@p2", read()).is_err(),
            "beside a session: that session's machine, which is not connected"
        );
        assert!(asked.lock().is_empty());
    }

    /// Browser's two panes and a view tab, each on a session of its own, while one on another machine is in front.
    fn with_owned(core: &Core) {
        with_browser(core, "run33-away", "shop");
        core.shared.lock().own = json!({
            "browser:page@p2": { "name": "api", "cwd": "C:/api", "machine": crate::machines::LOCAL },
            "review:tab": { "gone": true, "session": "web", "machine": "box" },
        });
    }

    fn refused_in(r: Result<Value, String>) -> String {
        let v: Value = serde_json::from_str(&r.unwrap_err()).unwrap();
        format!("{}. {}", v["refused"]["why"], v["refused"]["fix"]).replace('"', "")
    }

    #[test]
    fn a_pane_asks_its_own_sessions_machine_whatever_is_focused() {
        let (_rt, core, asked) = with_node();
        with_owned(&core);
        let list = || json!({ "t": "view.list", "path": "." });
        asks(&core, "browser:page@p2", list()).unwrap();
        assert_eq!(asked.lock().pop().unwrap()["cwd"], "C:/api");
        // One that follows the session in front: its machine, which is not connected.
        assert!(asks(&core, "files:tree", list()).is_err());
        // An older shell says no view's session.
        core.shared.lock().own = Value::Null;
        assert!(asks(&core, "browser:page@p2", list()).is_err());
        assert!(asked.lock().is_empty());
    }

    #[test]
    fn a_check_and_its_write_reach_one_node_when_the_focus_moves() {
        let (_rt, core, asked) = with_node();
        with_owned(&core);
        core.shared.lock().focus["machine"] = json!(crate::machines::LOCAL);
        let key = "browser:page@p2";
        asks(&core, key, json!({ "t": "view.read", "path": "a.txt" })).unwrap();
        core.shared.lock().focus = json!({ "cwd": "/srv/shop", "machine": "run33-away" });
        let write = json!({ "t": "view.write", "path": "a.txt", "text": "b" });
        asks(&core, key, write).unwrap();
        let asked = asked.lock();
        let seen: Vec<_> = asked.iter().map(|r| (&r["t"], &r["cwd"])).collect();
        let (read, write, cwd) = (json!("view.read"), json!("view.write"), json!("C:/api"));
        assert_eq!(seen, [(&read, &cwd), (&write, &cwd)]);
    }

    #[test]
    fn a_pane_whose_session_is_gone_is_refused_and_still_stops_its_watch() {
        let (_rt, core, asked) = with_node();
        with_owned(&core);
        let key = "browser:page@p2";
        let holder = core.node.lock().clone().unwrap();
        core.registry.lock().watches.hold("w-1", key, holder);
        core.shared.lock().own[key] =
            json!({ "gone": true, "session": "api", "machine": crate::machines::LOCAL });
        let write = || json!({ "t": "view.write", "path": "C:/api/a.txt", "text": "b" });
        assert_eq!(
            refused_in(asks(&core, key, write())),
            "The session `api` of this pane is gone, so nothing was read or written. Put this pane beside a session on this computer: its unsaved text stays"
        );
        assert_eq!(
            refused_in(asks(&core, "review:tab", write())),
            "The session `web` of this view is gone, so nothing was read or written. Close it, then open it again from a session on `box`"
        );
        // One the shell says nothing of has none: never the one in front.
        core.shared.lock().own = json!({});
        let said = refused_in(asks(&core, key, write()));
        assert!(said.starts_with("This pane has no session"), "{said}");
        assert!(asked.lock().is_empty());
        asks(&core, key, json!({ "t": "view.unwatch", "watch": "w-1" })).unwrap();
        assert_eq!(asked.lock()[0]["t"], "view.unwatch");
    }

    #[test]
    fn each_view_is_told_its_own_focused_session() {
        let (_rt, core, _) = with_node();
        with_owned(&core);
        let s = core.shared.lock();
        let of = |key: &str| super::state_for(&s, key)["focused"].clone();
        assert_eq!(of("browser:page@p2")["name"], "api");
        assert_eq!(of("browser:page@p1"), Value::Null, "it fills a folder");
        assert_eq!(of("review:tab"), Value::Null, "its session is gone");
        assert_eq!(of("files:tree")["machine"], "run33-away");
        assert_eq!(super::app_state(&s)["focused"], s.focus);
    }

    /// Asked of the view's own session at once: the shell, which could bring another one to the front, never hears it.
    #[test]
    fn a_panes_trash_goes_to_its_own_session() {
        let (_rt, core, _) = with_node();
        with_owned(&core);
        core.shared.lock().focus["machine"] = json!(crate::machines::LOCAL);
        let ask = |key: &str| {
            let (tx, rx) = std::sync::mpsc::channel();
            let trash = json!({ "op": "run", "name": "fs.trash", "args": ["C:/api/a.txt"] });
            core.view_app(
                key,
                "browser",
                trash,
                Box::new(move |r| tx.send(r).unwrap()),
            );
            rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap()
        };
        core.shared.lock().own["browser:page@p2"]["machine"] = json!("box");
        let said = refused_in(ask("browser:page@p2"));
        assert!(said.contains("the agent runs on box"), "{said}");
        core.shared.lock().own["browser:page@p2"] = json!({ "gone": true, "session": "api" });
        let said = refused_in(ask("browser:page@p2"));
        assert!(
            said.contains("The session `api` of this pane is gone"),
            "{said}"
        );
    }

    /// Decision 0213: what was said goes from the node to the app's service alone.
    #[test]
    fn what_was_said_in_a_session_is_not_the_windows_to_ask() {
        let said = json!({ "t": "terminal.said", "terminal": "t-01" });
        assert!(
            super::withheld(&said)
                .unwrap()
                .to_string()
                .contains("refused")
        );
        for request in [
            json!({ "t": "terminal.list" }),
            json!({ "t": "terminal.input", "terminal": "t-01", "data": "terminal.said" }),
            json!({ "t": "sessions.folders", "folders": [] }),
        ] {
            assert!(super::withheld(&request).is_none(), "{request}");
        }
        let (_rt, core, asked) = with_node();
        assert!(
            asks(&core, "browser:page@p2", said).is_err(),
            "nor a view's"
        );
        assert!(asked.lock().is_empty());
    }

    const AGENT_CALLS: [&str; 4] = [
        "orrery.ask.status",
        "orrery.ask.again",
        "orrery.ask.usage",
        "orrery.lineWrite",
    ];

    /// The four calls spend the person's plan or tell what they asked: a view's channel, its `@getorrery/app` calls,
    /// its `run` and an agent's command all miss them; only the shell's channel has them.
    #[test]
    fn no_view_and_no_agent_reaches_the_calls_about_the_persons_agent() {
        let (_rt, core, got) = with_action();
        let channel = nsh_engine::HostChannel::new();
        core.serve_view(&channel, "review:panel", "review", "panel");
        core.serve_agent();
        let (theirs, own) = (format!("{channel:?}"), format!("{:?}", *core.shell));
        for name in AGENT_CALLS {
            let quoted = format!("{name:?}");
            assert!(own.contains(&quoted), "the shell has {name}: {own}");
            assert!(!theirs.contains(&quoted), "a view has {name}: {theirs}");
            let short = name.trim_start_matches("orrery.");
            for op in [name, short] {
                core.view_app("review:panel", "review", json!({ "op": op }), keep(&got));
                let why = got.lock().pop().unwrap().unwrap_err();
                assert!(why.contains("is not an @getorrery/app call"), "{op}: {why}");
                core.view_request(
                    "review:panel",
                    "review",
                    "panel",
                    json!({ "t": op }),
                    keep(&got),
                );
                let why = got.lock().pop().unwrap().unwrap_err();
                assert!(why.contains("is not a view call"), "{op}: {why}");
                for kind in ["agent", "extension", "menu"] {
                    core.run_action(op, Value::Null, json!({ "kind": kind }), keep(&got));
                    let refused = refusal_of(got.lock().pop().unwrap());
                    let why = refused["why"].as_str().unwrap();
                    assert!(why.starts_with("no action"), "{kind}, {op}: {why}");
                }
            }
        }
    }

    /// The same, from a view's own code: `host.call` of nsh, past `@getorrery/app`.
    #[test]
    fn a_views_own_script_is_told_there_is_no_such_call() {
        let (_rt, core, _) = with_action();
        let channel = nsh_engine::HostChannel::new();
        core.serve_view(&channel, "review:panel", "review", "panel");
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("views")).unwrap();
        std::fs::write(
            dir.path().join("views/panel.tsx"),
            format!(
                r#"import {{ host, signal, Text }} from "nsh";
export default function Panel() {{
  const said = signal("asking");
  const names = {AGENT_CALLS:?};
  Promise.allSettled(names.map((n) => host.call(n, {{ when: "menu", folder: "shop" }}))).then((all) =>
    said.set(all.map((r) => (r.status === "rejected" && String(r.reason).includes("is not granted") ? "no" : "YES")).join(" ")),
  );
  return <Text>{{said()}}</Text>;
}}
"#
            ),
        )
        .unwrap();
        let bundle = crate::bundles::view(dir.path(), "views/panel.tsx").expect("it compiles");
        let mut config = nsh_engine::EngineConfig::new(bundle);
        config.host = channel;
        config.ui_sets = vec![nsh_base::registry()];
        config.viewport = nsh_core::Size::new(nsh_core::Points(400.0), nsh_core::Points(200.0));
        let mut app = nsh_testing::Headless::start(config).expect("the view starts");
        app.wait_for("text:no no no no").unwrap();
    }

    /// Audit A8: trust is the shell's (`orrery.trust`); a view asking for it is refused and nothing is recorded.
    #[test]
    fn a_view_cannot_read_or_grant_trust() {
        let (_rt, core, got) = with_action();
        for op in ["trust", "orrery.trust"] {
            core.view_app(
                "x:panel",
                "x",
                json!({ "op": op, "ask": "grant", "folder": "C:/p/shop" }),
                keep(&got),
            );
            assert!(
                got.lock()
                    .pop()
                    .unwrap()
                    .unwrap_err()
                    .contains("is not an @getorrery/app call"),
                "{op}"
            );
        }
    }

    /// Audit 2026-12-17 P14: a frame for a terminal never attached here (or detached since) made an entry that never
    /// went.
    #[test]
    fn a_late_terminal_frame_passes_and_makes_no_entry() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        let listen = core.listener();
        listen(json!({ "t": "terminal.output", "terminal": "t-9", "data": "aGk=", "seq": 1 }));
        listen(json!({ "t": "terminal.exit", "terminal": "t-9" }));
        assert!(core.terms.lock().is_empty());
    }

    /// A node started again numbers its subscriptions from 1: an old number would end another window's.
    #[test]
    fn a_new_link_forgets_that_machines_streams_only() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        for key in ["devbox/t-1", "devbox2/t-1", "t-1"] {
            core.terms
                .lock()
                .insert(key.to_owned(), super::Term::default());
        }
        core.forget_streams("devbox");
        let mut left: Vec<String> = core.terms.lock().keys().cloned().collect();
        left.sort();
        assert_eq!(left, ["devbox2/t-1", "t-1"]);
    }

    /// Audit 2026-12-17 A10 + P7: every `openUrl`, `tabs`, run and refusal read every manifest from disk. Now the
    /// list is read once, and again only when it is refreshed (an install, a removal, the extensions screen); the
    /// manifests' actions come with it.
    #[test]
    fn the_installed_extensions_are_read_once_until_they_are_refreshed() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let ws = tempfile::tempdir().unwrap();
        orrery_config::ade::trust_in_process(ws.path());
        let dir = ws
            .path()
            .join(orrery_config::layer::CONFIG_DIR)
            .join("extensions")
            .join("memo");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("orrery.toml"),
            "[extension]\napi = \"orrery-ext/2\"\nid = \"memo\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.panel]\nentry = \"panel.tsx\"\n\n[action.jot]\ntitle = \"Jot\"\ndescription = \"Jots a memo down.\"\n",
        )
        .unwrap();
        let core = Core::new(rt.handle().clone(), ws.path().to_path_buf());
        assert!(core.manifest_of("memo").is_ok());
        assert!(
            core.actions().iter().any(|a| a.action.id == "memo.jot"),
            "its actions are known with it"
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(core.manifest_of("memo").is_ok(), "not read from disk again");
        core.refresh_installed();
        assert!(
            core.manifest_of("memo")
                .unwrap_err()
                .contains("no extension `memo`")
        );
        assert!(!core.actions().iter().any(|a| a.action.id == "memo.jot"));
    }

    /// A trusted workspace holding `board`, a surfaces-only extension, written after the core starts.
    fn surfaces_only(ws: &std::path::Path) {
        let dir = ws
            .join(orrery_config::layer::CONFIG_DIR)
            .join("extensions")
            .join("board");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("orrery.toml"),
            "[extension]\napi = \"orrery-ext/2\"\nid = \"board\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.board]\npath = \"./board.json\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("board.json"),
            r#"{"version":"1.0","createSurface":{"surfaceId":"board","catalogId":"https://getorrery.dev/a2ui/catalog/v1.json","components":[]}}"#,
        )
        .unwrap();
    }

    fn listed(core: &Core, ext: &str) -> bool {
        core.surfaces
            .list()
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["ext"] == ext)
    }

    /// A surfaces-only extension installed while the app runs starts at the reload, not at the next views change.
    #[test]
    fn a_reload_starts_a_surfaces_only_extension() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let ws = tempfile::tempdir().unwrap();
        orrery_config::ade::trust_in_process(ws.path());
        let core = Core::new(rt.handle().clone(), ws.path().to_path_buf());
        core.surfaces.set_state_dir(ws.path().join("state"));
        core.surfaces.sync(&core);
        assert!(!listed(&core, "board"));
        surfaces_only(ws.path());
        core.reload_extensions();
        assert!(listed(&core, "board"), "{:#}", core.surfaces.list());
    }

    /// A turned-off extension's surfaces stop, as its views do.
    #[test]
    fn a_turned_off_extension_has_no_surfaces() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let ws = tempfile::tempdir().unwrap();
        orrery_config::ade::trust_in_process(ws.path());
        surfaces_only(ws.path());
        let core = Core::new(rt.handle().clone(), ws.path().to_path_buf());
        core.surfaces.set_state_dir(ws.path().join("state"));
        core.surfaces.sync(&core);
        assert!(listed(&core, "board"), "on: listed");
        std::fs::write(
            ws.path()
                .join(orrery_config::layer::CONFIG_DIR)
                .join(orrery_config::CONFIG_FILE),
            "[extensions.board]\nenabled = false\n",
        )
        .unwrap();
        core.refresh_installed();
        core.surfaces.sync(&core);
        assert!(!listed(&core, "board"), "{:#}", core.surfaces.list());
    }

    #[test]
    fn the_answer_to_the_node_keeps_a_refusal_or_an_error() {
        use super::action_answer;
        use serde_json::json;
        let refused = action_answer(
            json!("a1"),
            Err(json!({ "refused": { "why": "w", "fix": "f" } }).to_string()),
        );
        assert_eq!(
            refused,
            json!({ "t": "actions.answer", "call": "a1", "ok": false, "refused": { "why": "w", "fix": "f" } })
        );
        let plain = action_answer(json!("a2"), Err("it broke".into()));
        assert_eq!(plain["error"], "it broke");
        assert_eq!(action_answer(json!("a3"), Ok(json!(1)))["value"], 1);
    }

    #[test]
    fn a_code_descriptor_must_agree_with_the_manifests() {
        let (_rt, core, got) = with_action();
        let differs = json!({ "op": "command", "name": "review.comment", "action": { "title": "Other", "description": "Adds a comment.", "input": { "path": "string", "line": "number" }, "returns": { "id": "string" } } });
        core.view_app("review:panel", "review", differs, keep(&got));
        let why = refusal_of(got.lock().pop().unwrap())["why"].clone();
        assert!(
            why.as_str().unwrap().contains(
                "orrery.toml says `title = \"Comment\"`, the code says `title = \"Other\"`"
            ),
            "{why}"
        );
        assert!(!core.actions()[0].loaded, "nothing kept");
        // Described in code only: listed once declared, with its own descriptor.
        let own = json!({ "op": "command", "name": "review.clear", "action": { "title": "Clear", "description": "Clears the comments.", "exposed": true } });
        core.view_app("review:panel", "review", own, keep(&got));
        let clear = core
            .actions()
            .into_iter()
            .find(|i| i.action.id == "review.clear")
            .expect("listed");
        assert!(clear.loaded && clear.action.exposed);
    }

    #[test]
    fn app_state_carries_the_desk_and_null_without_one() {
        let mut s = super::Shared::default();
        assert!(super::app_state(&s)["desk"].is_null());
        s.desk = serde_json::json!({ "folder": "f1", "tab": "t1", "panes": [] });
        assert_eq!(super::app_state(&s)["desk"]["tab"], "t1");
    }

    /// `orrery command run` names a session the window shows; the reload alone needs none.
    #[test]
    fn a_run_names_a_shown_session_except_the_reload() {
        let shown = ["t-01".to_owned()];
        assert!(super::run_allowed("files.open", "t-01", &shown));
        assert!(!super::run_allowed("files.open", "t-02", &shown));
        assert!(!super::run_allowed("files.open", "", &shown));
        assert!(super::run_allowed(super::RELOAD_ACTION, "", &shown));
        assert!(super::run_allowed(super::RELOAD_ACTION, "", &[]));
    }

    /// The Mac report at 0.30.20: Changes runs git first, was refused for its folder and never tried again. A program
    /// the extension may run, refused only for where it runs, is marked like a read; any other refusal is not.
    #[test]
    fn a_program_refused_only_for_its_folder_is_told_apart() {
        let dir = if cfg!(windows) {
            "C:/else/repo"
        } else {
            "/else/repo"
        };
        let git = manifest("spawn = [\"git\"]");
        let ask = |cmd: &str, cwd: &str| json!({ "t": "view.exec", "cmd": cmd, "args": ["status"], "cwd": cwd });
        assert_eq!(
            super::exec_outside(&git, "panel", &ask("git", dir)),
            Some(std::path::PathBuf::from(dir)),
            "only the folder was the reason"
        );
        assert_eq!(
            super::exec_outside(&git, "panel", &ask("rm", dir)),
            None,
            "a program it may not run"
        );
        assert_eq!(
            super::exec_outside(&git, "tree", &ask("git", dir)),
            None,
            "an undeclared surface"
        );
        assert_eq!(
            super::exec_outside(&git, "panel", &ask("git", "repo")),
            None,
            "a folder that is not absolute"
        );
        assert_eq!(
            super::exec_outside(&git, "panel", &json!({ "t": "view.exec", "cmd": "git" })),
            None,
            "no folder given: the folder was not the reason"
        );
    }

    #[test]
    fn a_read_refused_only_for_want_of_a_running_sessions_folder_is_told_apart() {
        let file = std::path::Path::new(if cfg!(windows) {
            "C:/else/a.md"
        } else {
            "/else/a.md"
        });
        let ws = manifest("read = [\"workspace\"]\nwrite = [\"workspace\"]");
        for t in [
            "view.read",
            "view.list",
            "view.watch",
            "view.image",
            "view.write",
        ] {
            assert!(outside_workspaces(&ws, "panel", t, file), "{t}");
        }
        // The author's cases: no such entry, an undeclared surface, a path with `..`, a call that is no file's.
        assert!(!outside_workspaces(
            &manifest("read = [\"processes\"]"),
            "panel",
            "view.read",
            file
        ));
        assert!(!outside_workspaces(&ws, "tree", "view.read", file));
        assert!(!outside_workspaces(
            &ws,
            "panel",
            "view.read",
            &file.join("..").join("b.md")
        ));
        assert!(!outside_workspaces(&ws, "panel", "view.exec", file));
        let r = outside_refusal(file).wire()["refused"].take();
        assert_eq!(r["outside"], true);
        assert!(
            r["why"]
                .as_str()
                .unwrap()
                .starts_with("no running session's folder holds"),
            "{r}"
        );
        assert_eq!(
            r["fix"],
            "Start the session that works in this folder, or open the file from a session"
        );
    }

    /// A scratch folder of its own under the system's temp folder, removed after.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("orrery-paste-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_pasted_png_is_saved_under_a_new_name_and_old_pastes_go() {
        use std::time::{Duration, SystemTime};
        let dir = scratch("save");
        let png = [b"\x89PNG\r\n\x1a\n".as_slice(), b"rest"].concat();
        let now = SystemTime::now();
        let a = save_pasted(&dir, &png, now).unwrap();
        let b = save_pasted(&dir, &png, now).unwrap();
        assert_ne!(a, b, "two pastes in one millisecond");
        assert!(
            a.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("paste-")
        );
        assert_eq!(std::fs::read(&a).unwrap(), png);
        // Eight days on: both are old, and the next paste removes them; a file not ours stays.
        std::fs::write(dir.join("notes.png"), b"x").unwrap();
        let c = save_pasted(&dir, &png, now + Duration::from_secs(8 * 24 * 3600)).unwrap();
        assert!(!a.exists() && !b.exists() && c.exists());
        assert!(dir.join("notes.png").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_paste_that_is_no_png_or_too_large_is_refused_with_the_fix() {
        let dir = scratch("refuse");
        let bmp = save_pasted(&dir, b"BM....", std::time::SystemTime::now()).unwrap_err();
        assert!(
            bmp.contains("not a PNG") && bmp.contains("drag the file"),
            "{bmp}"
        );
        let huge = [b"\x89PNG\r\n\x1a\n".as_slice(), &vec![0; PASTE_MAX]].concat();
        let big = save_pasted(&dir, &huge, std::time::SystemTime::now()).unwrap_err();
        assert!(big.contains("up to 20 MB"), "{big}");
        assert!(!dir.exists(), "nothing written for a refused paste");
    }

    /// The window's events encode as xterm's: SGR from cell 1,1; moves only as far as asked.
    #[test]
    fn a_window_mouse_event_is_encoded_as_the_terminal_clients() {
        let ev = |kind: &str, motion: u8| json!({ "kind": kind, "button": "left", "col": 4, "row": 2, "sgr": true, "motion": motion });
        assert_eq!(mouse_text(&ev("down", 0)).as_deref(), Some("\x1b[<0;5;3M"));
        assert_eq!(mouse_text(&ev("up", 0)).as_deref(), Some("\x1b[<0;5;3m"));
        assert_eq!(
            mouse_text(&ev("wheelDown", 0)).as_deref(),
            Some("\x1b[<65;5;3M")
        );
        assert_eq!(mouse_text(&ev("move", 0)), None);
        assert_eq!(mouse_text(&ev("drag", 0)), None);
        assert_eq!(mouse_text(&ev("drag", 1)).as_deref(), Some("\x1b[<32;5;3M"));
        assert_eq!(mouse_text(&ev("move", 2)).as_deref(), Some("\x1b[<35;5;3M"));
        let right = json!({ "kind": "down", "button": "right", "col": 0, "row": 0, "ctrl": true, "sgr": false });
        assert_eq!(mouse_text(&right).as_deref(), Some("\x1b[M2!!"));
        assert_eq!(mouse_text(&json!({ "kind": "nope" })), None);
    }
    use crate::attach::{Sub, Take};
    use base64::Engine as _;
    use serde_json::json;
    use std::time::{Duration, Instant};

    /// As the host pushes: what is due now is taken at once.
    fn push(
        out: &mut Outbox,
        bytes: &[u8],
        seq: u64,
        now: Instant,
    ) -> Option<Result<String, Duration>> {
        out.push(bytes, seq, now)
            .map(|r| r.map(|()| out.take(now).0))
    }

    #[test]
    fn the_first_chunk_goes_at_once_and_the_next_ones_together_within_a_frame() {
        let mut out = Outbox::default();
        let t0 = Instant::now();
        assert_eq!(push(&mut out, b"a", 1, t0), Some(Ok("a".to_owned())));
        // Within the frame: a timer for what is left of it, then held.
        assert_eq!(
            push(&mut out, b"b\x1b[3", 2, t0 + Duration::from_millis(4)),
            Some(Err(OUT_FRAME - Duration::from_millis(4)))
        );
        assert_eq!(
            push(&mut out, b"1mc", 3, t0 + Duration::from_millis(6)),
            None
        );
        // The timer: every byte, in order, the escape cut between chunks whole again; the last chunk's number.
        assert_eq!(out.take(t0 + OUT_FRAME), ("b\x1b[31mc".to_owned(), false));
        assert_eq!(out.seq, 3);
        // A frame after the last send: at once again.
        assert_eq!(
            push(&mut out, b"d", 4, t0 + OUT_FRAME * 2),
            Some(Ok("d".to_owned()))
        );
    }

    #[test]
    fn a_character_cut_at_a_chunks_end_waits_and_nothing_is_sent_for_it_alone() {
        let mut out = Outbox::default();
        let t0 = Instant::now();
        let euro = "€".as_bytes();
        assert_eq!(push(&mut out, &euro[..2], 1, t0), None);
        assert_eq!(push(&mut out, &euro[2..], 2, t0), Some(Ok("€".to_owned())));
    }

    #[test]
    fn a_reset_drops_what_waited_and_marks_the_next_send() {
        let mut out = Outbox::default();
        let t0 = Instant::now();
        assert_eq!(push(&mut out, b"a", 1, t0), Some(Ok("a".to_owned())));
        assert!(matches!(
            push(&mut out, b"old \xe2\x82", 2, t0),
            Some(Err(_))
        ));
        out.reset();
        assert_eq!(push(&mut out, b"\x1bcnew", 9, t0), None);
        assert_eq!(out.take(t0 + OUT_FRAME), ("\x1bcnew".to_owned(), true));
        assert_eq!(out.take(t0 + OUT_FRAME * 2), (String::new(), false));
    }

    #[test]
    fn many_chunks_are_never_dropped_or_reordered() {
        let mut out = Outbox::default();
        let t0 = Instant::now();
        let mut seen = String::new();
        for i in 0..1000u32 {
            let now = t0 + Duration::from_micros(u64::from(i) * 100);
            if let Some(Ok(text)) = push(&mut out, format!("{i},").as_bytes(), u64::from(i), now) {
                seen.push_str(&text);
            }
            // The timer fires a frame after it was armed.
            if out.armed && out.last.is_some_and(|l| now >= l + OUT_FRAME) {
                seen.push_str(&out.take(now).0);
            }
        }
        seen.push_str(&out.take(t0 + Duration::from_secs(1)).0);
        let want: String = (0..1000).map(|i| format!("{i},")).collect();
        assert_eq!(seen, want);
    }

    /// Drives a subscription and its outbox as the listener and its timers do: every frame read, a timer firing
    /// at random moments.
    fn deliver(
        sub: &mut Sub,
        out: &mut Outbox,
        frames: &[serde_json::Value],
        mut rng: u64,
    ) -> String {
        let mut now = Instant::now();
        let mut got = String::new();
        for frame in frames {
            rng = rng
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            now += Duration::from_millis(rng >> 60);
            for take in sub.frame(frame) {
                let (bytes, seq) = match take {
                    Take::Reset { bytes, seq } => {
                        out.reset();
                        (bytes, seq)
                    }
                    Take::Bytes { bytes, seq } => (bytes, seq),
                    other => panic!("{other:?}"),
                };
                if let Some(Ok(text)) = push(out, &bytes, seq, now) {
                    got.push_str(&text);
                }
            }
            if out.armed && (rng >> 33) % 3 == 0 {
                got.push_str(&out.take(now).0);
            }
        }
        got + &out.take(now + OUT_FRAME).0
    }

    fn v1(bytes: &[u8], seq: u64) -> serde_json::Value {
        json!({ "t": "terminal.output", "terminal": "t-01", "seq": seq, "data": base64::engine::general_purpose::STANDARD.encode(bytes) })
    }

    /// An older node (no `sub`): the fallback keeps today's behaviour.
    #[test]
    fn an_older_node_attached_twice_on_one_connection_shows_each_chunk_once_in_order() {
        // What the dev window showed: a shell's output and prompt twice, the cursor two rows off.
        let want: String = (1..=200u32)
            .map(|i| format!("\x1b[3{}m{i}\u{e9}\u{20ac}\r\n", i % 8))
            .collect();
        // Cut at every few bytes: inside escapes and inside characters.
        let (mut chunks, mut rest) = (Vec::new(), want.as_bytes());
        while !rest.is_empty() {
            let (a, b) = rest.split_at(rest.len().min(chunks.len() % 7 + 1));
            chunks.push(a.to_vec());
            rest = b;
        }
        for streams in 2..=3usize {
            for case in 0..200u64 {
                // `streams` forwarders each send every chunk in order, interleaved at random; some cut mid-character.
                let mut rng = case * 7919 + streams as u64;
                let mut next = vec![0usize; streams];
                let mut frames = Vec::new();
                while next.iter().any(|&n| n < chunks.len()) {
                    rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let s = (rng >> 33) as usize % streams;
                    if next[s] < chunks.len() {
                        frames.push(v1(&chunks[next[s]], next[s] as u64 + 1));
                        next[s] += 1;
                    }
                }
                let (mut sub, mut out) = (Sub::default(), Outbox::default());
                sub.begin();
                sub.attached(&json!({ "terminal": "t-01", "seq": 0 }));
                // The first frame is taken as the replay: drawn on a cleared terminal.
                assert_eq!(
                    deliver(&mut sub, &mut out, &frames, case),
                    format!("\x1bc{want}"),
                    "{streams} streams, case {case}"
                );
            }
        }
    }

    #[test]
    fn a_v2_stream_cut_anywhere_arrives_whole_and_once() {
        let want: String = (1..=300u32)
            .map(|i| format!("\x1b[3{}m{i}\u{e9}\u{20ac}\r\n", i % 8))
            .collect();
        let snapshot = "\x1bc\x1b[1;1Hscreen";
        let (mut chunks, mut rest) = (Vec::new(), want.as_bytes());
        while !rest.is_empty() {
            let (a, b) = rest.split_at(rest.len().min(chunks.len() % 5 + 1));
            chunks.push(a.to_vec());
            rest = b;
        }
        let b64 = base64::engine::general_purpose::STANDARD;
        for case in 0..50u64 {
            let (mut sub, mut out) = (Sub::default(), Outbox::default());
            sub.begin();
            let mut frames: Vec<_> = chunks
                .iter()
                .enumerate()
                .map(|(i, c)| json!({ "t": "terminal.output", "terminal": "t-01", "sub": 3, "seq": 11 + i as u64, "data": b64.encode(c) }))
                .collect();
            // A replaced subscription's frames mixed in: dropped.
            frames.insert(usize::try_from(case).unwrap_or(0) % frames.len(), json!({ "t": "terminal.output", "terminal": "t-01", "sub": 2, "seq": 5, "data": b64.encode("old") }));
            // Some chunks are heard before the attach's reply is read.
            let early = usize::try_from(case).unwrap_or(0) % 4;
            for f in &frames[..early] {
                assert!(sub.frame(f).is_empty());
            }
            let mut got = String::new();
            let now = Instant::now();
            for take in
                sub.attached(&json!({ "sub": 3, "seq": 10, "snapshot": b64.encode(snapshot) }))
            {
                match take {
                    Take::Reset { bytes, seq } => {
                        out.reset();
                        let _ = out.push(&bytes, seq, now);
                    }
                    Take::Bytes { bytes, seq } => {
                        let _ = out.push(&bytes, seq, now);
                    }
                    _ => {}
                }
            }
            got.push_str(&out.take(now).0);
            got.push_str(&deliver(&mut sub, &mut out, &frames[early..], case));
            assert_eq!(got, format!("{snapshot}{want}"), "case {case}");
        }
    }

    #[test]
    fn a_character_cut_between_chunks_waits_for_its_end() {
        let euro = "€".as_bytes();
        let mut buf = vec![b'a', euro[0], euro[1]];
        assert_eq!(utf8_prefix(&mut buf), "a");
        buf.push(euro[2]);
        assert_eq!(utf8_prefix(&mut buf), "€");
        assert!(buf.is_empty());
    }
}
