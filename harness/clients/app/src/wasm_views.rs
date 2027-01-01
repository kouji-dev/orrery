//! Views written in Rust (decision 0157, plan 54 R2): a `.wasm` entry is a
//! WebAssembly component of the `orrery:view` world
//! (`orrery-wit/wit/orrery-view.wit`).
//!
//! Each view runs on a thread of its own, in one wasmtime store on
//! `orrery-host-wasm`'s engine (component model, epochs, no fuel), with its
//! memory ceiling and a WASI context with nothing in it. Its `app` imports are
//! answered by the bridge JSX views use (`Core::view_request`,
//! `Core::view_app`): the host fills in the extension and surface ids, and a
//! machine call blocks the view's thread until the node answers (30 s at
//! most). The tree it renders is drawn in the view's block by `ui/tree.tsx`,
//! which sends the person's input, bound keys, commands, watches and state
//! changes back as `handle` events, each followed by a render.
//!
//! A load compiles and starts a new instance beside the running one; it takes
//! over only once its first render is good, so a broken build keeps the last
//! good view (`Stale`). A trap stops the instance and says why in the block.

use parking_lot::Mutex;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use nsh_engine::HostChannel;
use orrery_host_wasm::{Ceilings, WasmHost};
use serde_json::{Value, json};
use wasmtime::{
    Store, StoreLimits, UpdateDeadline,
    component::{Component, HasSelf, Linker, ResourceTable},
};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use crate::{
    host::{Core, Reply},
    views::Status,
};

mod bindings {
    wasmtime::component::bindgen!({
        path: "../../core/crates/orrery-wit/wit/orrery-view.wit",
        world: "view",
    });
}

use bindings::orrery::view::types::{Event, Outcome, Refusal, Tree};

/// How long a machine call waits for its node.
const ANSWER: Duration = Duration::from_secs(30);

/// The reserved `run` names a Rust view sends (`set_setting`, `command_with`, `run_action`, `answer`): never in the
/// command list. Defined once, in orrery-view.
use orrery_view::reserved::{ACTION, ANSWER as ANSWER_CALL, DESCRIBE, SET_SETTING};

/// What a view's thread needs to answer its imports.
#[derive(Clone)]
struct Bridge {
    core: Core,
    channel: HostChannel,
    key: String,
    ext: String,
    surface: String,
    /// The desktop client draws it (`params.desktop`): `state().theme.name` is `desktop`, else `terminal`.
    desktop: bool,
    /// What the view asked `tree.tsx` to hold.
    asked: Arc<Mutex<Asked>>,
    /// This load's asks, held until it takes the events.
    gate: Arc<Mutex<Gate>>,
}

/// The asks an instance makes while it starts (`init`, its first `render`), held until it takes the events: a timer
/// asked for then would fire at an instance that is not there yet, and its event went nowhere (`after(0, …)` in a
/// dialog's first read: it stayed on its loading notice).
#[derive(Default)]
struct Gate {
    open: bool,
    early: Vec<String>,
}

/// Sends `chord` to `tree.tsx` and holds it for one that starts later.
fn ask(channel: &HostChannel, asked: &Mutex<Asked>, chord: &str) {
    let n = asked.lock().take(chord);
    let _ = channel.send("wasm.keys", json!({ "chord": chord, "n": n }));
}

/// What a view asked of `tree.tsx` and it must still hold: its bound keys, its `every`, an `after` that has not
/// fired. The view starts before `tree.tsx` listens when the window does, and each ask is sent once: `tree.tsx`
/// asks for these when it starts (`op: "asked"`), by number so one that also reached it live is taken in once.
#[derive(Default)]
struct Asked {
    last: u64,
    held: Vec<(u64, String)>,
}

/// The id of `after:<ms>:<id>`.
fn after_id(chord: &str) -> Option<&str> {
    chord
        .strip_prefix("after:")?
        .split_once(':')
        .map(|(_, id)| id)
}

impl Asked {
    /// Takes `chord` in, as `tree.tsx` does: a `cancel` drops what it stops, a newer `after` replaces the older one
    /// of its id. Answers its number.
    fn take(&mut self, chord: &str) -> u64 {
        self.last += 1;
        if let Some(id) = chord.strip_prefix("cancel:") {
            self.held.retain(|(_, c)| {
                after_id(c) != Some(id) && !(id == "tick" && c.starts_with("every:"))
            });
        } else if let Some(id) = after_id(chord) {
            self.held.retain(|(_, c)| after_id(c) != Some(id));
            self.held.push((self.last, chord.to_owned()));
        } else if !self.held.iter().any(|(_, c)| c == chord) {
            self.held.push((self.last, chord.to_owned()));
        }
        self.last
    }

    /// The event `handler` came back: an `after` of that id has fired.
    fn fired(&mut self, handler: &str) {
        self.held.retain(|(_, c)| after_id(c) != Some(handler));
    }

    fn list(&self) -> Value {
        self.held
            .iter()
            .map(|(n, chord)| json!({ "chord": chord, "n": n }))
            .collect()
    }
}

/// The theme a Rust view reads in `state()`: `desktop` in the desktop client, `terminal` in a terminal and the
/// cell-drawn window.
fn theme(desktop: bool, shell: &Value) -> Value {
    json!({
        "name": if desktop { "desktop" } else { "terminal" },
        // Light only when the desktop's shell says so (`look`); a terminal is the desktop app's dark page.
        "dark": shell["look"] != "light",
        "colour": shell["colour"].as_bool().unwrap_or(true),
    })
}

/// The running instance's events, tagged with its load.
type Slot = Arc<Mutex<Option<(u64, mpsc::Sender<Event>)>>>;

/// Whether the view is shown, for its `every` (audit 2026-12-17 P2): a `tick` while it is not shown is skipped, and
/// one skipped is made up once when it is shown again. Shown until the host says otherwise.
#[derive(Debug)]
struct Shown {
    shown: std::sync::atomic::AtomicBool,
    missed: std::sync::atomic::AtomicBool,
}

impl Default for Shown {
    fn default() -> Self {
        Self {
            shown: true.into(),
            missed: false.into(),
        }
    }
}

impl Shown {
    /// Whether the event `handler` reaches the view now.
    fn passes(&self, handler: &str) -> bool {
        if handler != "tick" || self.shown.load(Ordering::SeqCst) {
            return true;
        }
        self.missed.store(true, Ordering::SeqCst);
        false
    }

    /// Shown or not from now on: true when a tick was skipped meanwhile and is due now.
    fn set(&self, shown: bool) -> bool {
        self.shown.store(shown, Ordering::SeqCst);
        shown && self.missed.swap(false, Ordering::SeqCst)
    }
}

/// One Rust view: the running instance (if any) and what it last drew.
pub struct WasmView {
    bridge: Bridge,
    /// The running instance's events, tagged with its load.
    slot: Slot,
    /// The newest load: an older one that finishes later does not take over.
    latest: Arc<AtomicU64>,
    /// A status change for the block, taken by the view list.
    report: Arc<Mutex<Option<Status>>>,
    /// The last good tree, for `tree.tsx` when it starts.
    tree: Arc<Mutex<Value>>,
    /// Whether it is shown: its `every` waits while it is not.
    shown: Arc<Shown>,
}

/// True when a `[surface] entry` names a Rust view.
pub fn is_wasm(entry: &str) -> bool {
    entry.ends_with(".wasm")
}

impl WasmView {
    /// A view whose block is drawn through `channel` (the view's own, already
    /// served by [`Core::serve_view`]). Nothing runs until [`Self::load`].
    pub fn new(core: &Core, channel: &HostChannel, key: &str, ext: &str, surface: &str) -> Self {
        let view = Self {
            bridge: Bridge {
                core: core.clone(),
                channel: channel.clone(),
                key: key.to_owned(),
                ext: ext.to_owned(),
                surface: surface.to_owned(),
                // The view list set it on the channel before making the view.
                desktop: channel.params().get("desktop") == Some(&Value::Bool(true)),
                asked: Arc::default(),
                gate: Arc::default(),
            },
            slot: Arc::default(),
            latest: Arc::default(),
            report: Arc::default(),
            tree: Arc::new(Mutex::new(Value::Null)),
            shown: Arc::default(),
        };
        let (slot, tree, asked, shown) = (
            Arc::clone(&view.slot),
            Arc::clone(&view.tree),
            Arc::clone(&view.bridge.asked),
            Arc::clone(&view.shown),
        );
        channel.handle("orrery.wasm", move |call| {
            let d = call.data().clone();
            match d["op"].as_str().unwrap_or_default() {
                "tree" => call.resolve(tree.lock().clone()),
                "asked" => call.resolve(asked.lock().list()),
                "event" => {
                    let event = Event {
                        handler: d["handler"].as_str().unwrap_or_default().to_owned(),
                        data: d.get("data").unwrap_or(&Value::Null).to_string(),
                    };
                    asked.lock().fired(&event.handler);
                    if !shown.passes(&event.handler) {
                        return call.resolve(Value::Null);
                    }
                    if let Some((_, tx)) = slot.lock().as_ref() {
                        let _ = tx.send(event);
                    }
                    call.resolve(Value::Null);
                }
                other => call.reject(format!("`{other}` is not a Rust view's call")),
            }
        });
        view
    }

    /// Starts `wasm` beside the running instance; it takes over once its
    /// `init` and first `render` are good.
    pub fn load(&self, wasm: &Path) {
        let generation = self.latest.fetch_add(1, Ordering::SeqCst) + 1;
        let (mut bridge, path) = (self.bridge.clone(), wasm.to_path_buf());
        bridge.gate = Arc::default();
        let (slot, latest, report, tree) = (
            Arc::clone(&self.slot),
            Arc::clone(&self.latest),
            Arc::clone(&self.report),
            Arc::clone(&self.tree),
        );
        let name = format!("orrery-view {}", self.bridge.key);
        let spawned = std::thread::Builder::new().name(name).spawn(move || {
            run(&path, generation, bridge, &slot, &latest, &report, &tree);
        });
        if let Err(e) = spawned {
            self.say(Status::Stopped(format!(
                "{} could not start a thread ({e}): close other views, then Reload",
                self.bridge.key
            )));
        }
    }

    /// Shown or not (its place drawn, the window seen): its `every` ticks only while shown, and once at once when it
    /// is shown again after one was skipped.
    pub fn set_shown(&self, shown: bool) {
        if self.shown.set(shown)
            && let Some((_, tx)) = self.slot.lock().as_ref()
        {
            let _ = tx.send(Event {
                handler: "tick".to_owned(),
                data: "null".to_owned(),
            });
        }
    }

    /// The status the block should show now, once per change.
    pub fn take_status(&self) -> Option<Status> {
        self.report.lock().take()
    }

    /// Stops the running instance (after the call it is in, if any).
    pub fn stop(&self) {
        self.slot.lock().take();
    }

    fn say(&self, status: Status) {
        *self.report.lock() = Some(status);
    }
}

impl Drop for WasmView {
    fn drop(&mut self) {
        self.stop();
        self.bridge.channel.remove_handler("orrery.wasm");
    }
}

/// How long a crate's sources stay unchanged before they are built.
const DEBOUNCE: Duration = Duration::from_millis(300);

/// What a linked Rust view's crate is doing, for its block.
#[derive(Clone, Debug, PartialEq)]
pub enum Build {
    Building,
    /// Built into the view's `.wasm`: the reload on save picks it up.
    Built,
    /// The compiler's first lines, with the fix.
    Failed(String),
}

/// A linked Rust view's crate (`[surface] rust`), built again on save
/// (decision 0157 §5) with `orrery ext dev --rebuild <ext>`. Only `src/` and
/// `Cargo.toml` are watched: `target/` and the built `.wasm` are not.
pub struct Rebuild {
    ext: String,
    dir: std::path::PathBuf,
    bin: std::path::PathBuf,
    stamp: Option<std::time::SystemTime>,
    polled: Instant,
    /// When a change was last seen, for the debounce.
    seen: Option<Instant>,
    running: Option<mpsc::Receiver<Result<String, String>>>,
}

impl Rebuild {
    /// Watches `crate_dir`, built by the harness beside this app.
    pub fn new(ext: &str, crate_dir: &Path) -> Self {
        Self {
            ext: ext.to_owned(),
            dir: crate_dir.to_path_buf(),
            bin: crate::node::harness_bin(),
            stamp: sources(crate_dir),
            polled: Instant::now(),
            seen: None,
            running: None,
        }
    }

    /// The same, built by `bin` (tests).
    #[must_use]
    pub fn with_bin(mut self, bin: &Path) -> Self {
        self.bin = bin.to_path_buf();
        self
    }

    /// Polled by the view list: what the block should say, once per change.
    /// A save during a build is built after it.
    pub fn tick(&mut self) -> Option<Build> {
        if self.polled.elapsed() >= Duration::from_millis(100) {
            self.polled = Instant::now();
            let now = sources(&self.dir);
            if now != self.stamp {
                (self.stamp, self.seen) = (now, Some(Instant::now()));
            }
        }
        if let Some(rx) = &self.running {
            let done = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return None,
                Ok(Ok(_)) => Build::Built,
                Ok(Err(e)) => Build::Failed(failed(&self.ext, &e)),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Build::Failed(failed(&self.ext, "the build stopped without an answer"))
                }
            };
            self.running = None;
            return Some(done);
        }
        if !self.seen.is_some_and(|t| t.elapsed() >= DEBOUNCE) {
            return None;
        }
        self.seen = None;
        let (tx, rx) = mpsc::channel();
        let (bin, ext) = (self.bin.clone(), self.ext.clone());
        std::thread::spawn(move || {
            let _ = tx.send(crate::host::run_bin(
                &bin,
                &["ext", "dev", "--rebuild", &ext],
            ));
        });
        self.running = Some(rx);
        Some(Build::Building)
    }
}

/// The newest change of a crate's `src/` and `Cargo.toml`.
fn sources(dir: &Path) -> Option<std::time::SystemTime> {
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let mut best = modified(&dir.join("Cargo.toml"));
    let mut stack = vec![dir.join("src")];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                best = best.max(modified(&path));
            }
        }
    }
    best
}

/// A failed build as the block says it: the compiler's first lines from the
/// first error, and the fix.
fn failed(ext: &str, stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect();
    let from = lines
        .iter()
        .position(|l| l.starts_with("error"))
        .unwrap_or(0);
    let first = lines[from.min(lines.len())..]
        .iter()
        .take(4)
        .copied()
        .collect::<Vec<_>>()
        .join(" · ");
    format!(
        "the build failed: {first}. Fix it and save; `orrery ext dev --rebuild {ext}` prints the whole error"
    )
}

/// One load: compile, start, `init`, first `render`; then take over and
/// answer events until the next load takes over, the view stops or it traps.
fn run(
    path: &Path,
    generation: u64,
    bridge: Bridge,
    slot: &Mutex<Option<(u64, mpsc::Sender<Event>)>>,
    latest: &AtomicU64,
    report: &Mutex<Option<Status>>,
    tree: &Mutex<Value>,
) {
    let key = bridge.key.clone();
    let channel = bridge.channel.clone();
    let say = |s: Status| *report.lock() = Some(s);
    let publish = |t: Value| {
        if let Some(t) = changed(tree, t) {
            let _ = channel.send("wasm.tree", t);
        }
    };
    let (asked, gate) = (Arc::clone(&bridge.asked), Arc::clone(&bridge.gate));
    let (mut store, view, first) = match start(path, bridge) {
        Ok(started) => started,
        Err(Failure::Trap(why) | Failure::Tree(why)) => {
            if latest.load(Ordering::SeqCst) == generation {
                // The last good one keeps running (decision 0147 §2).
                let running = slot.lock().is_some();
                say(if running {
                    Status::Stale(why)
                } else {
                    Status::Stopped(why)
                });
            }
            return;
        }
    };
    let (tx, rx) = mpsc::channel();
    {
        let mut s = slot.lock();
        if latest.load(Ordering::SeqCst) != generation {
            return;
        }
        // What changed between its `init` and now (a tab opened while it compiled) reached no one: it
        // reads the state once more, first.
        let _ = tx.send(Event {
            handler: "state".to_owned(),
            data: "null".to_owned(),
        });
        // The old instance's sender goes: its thread ends after its call.
        *s = Some((generation, tx));
    }
    // Its events reach it from here on: what it asked while starting goes out now.
    let early = {
        let mut g = gate.lock();
        g.open = true;
        std::mem::take(&mut g.early)
    };
    for chord in early {
        ask(&channel, &asked, &chord);
    }
    publish(first);
    say(Status::Ready);
    let mut bad_tree = false;
    while let Ok(event) = rx.recv() {
        let done = call(&mut store, |s| view.call_handle(s, &event))
            .map_err(|e| Failure::Trap(stopped(&key, &e)))
            .and_then(|()| render(&mut store, &view, &key));
        match done {
            Ok(t) => {
                publish(t);
                if std::mem::take(&mut bad_tree) {
                    say(Status::Ready);
                }
            }
            // A bad tree is a bug in `render`, not a dead instance: the next good one draws.
            Err(Failure::Tree(why)) => {
                bad_tree = true;
                say(Status::Stopped(why));
            }
            Err(Failure::Trap(why)) => {
                let mut s = slot.lock();
                if s.as_ref().is_some_and(|(g, _)| *g == generation) {
                    *s = None;
                    say(Status::Stopped(why));
                }
                return;
            }
        }
    }
}

/// `t` to send, kept as the last tree; None when it equals the last one (a 1 s `tick` drawing the same tree sends
/// nothing, and `tree.tsx` reads nothing again).
fn changed(last: &Mutex<Value>, t: Value) -> Option<Value> {
    let mut last = last.lock();
    if *last == t {
        return None;
    }
    *last = t.clone();
    Some(t)
}

enum Failure {
    /// It did not load, trapped or ran past its deadline: the instance is gone.
    Trap(String),
    /// `render` returned something that is not a tree.
    Tree(String),
}

fn start(path: &Path, bridge: Bridge) -> Result<(Store<Guest>, bindings::View, Value), Failure> {
    let key = bridge.key.clone();
    let shown = path.display().to_string();
    let host = engine().map_err(Failure::Trap)?;
    let component =
        compiled(path, |bytes| Component::new(host.engine(), bytes)).map_err(Failure::Trap)?;
    let props = {
        let s = bridge.core.registry.lock();
        s.props.get(&key).cloned().unwrap_or_else(|| json!({}))
    }
    .to_string();
    let settings = crate::host::settings(&bridge.ext);
    let mut store = Store::new(
        host.engine(),
        Guest {
            wasi: orrery_host_wasm::store::no_preopens(),
            table: ResourceTable::new(),
            limits: Ceilings::DEFAULT.limiter(),
            bridge,
            settings,
            spent: Duration::ZERO,
            since: Instant::now(),
        },
    );
    store.limiter(|g| &mut g.limits);
    // The deadline counts the guest's own time: a wait for the node does not.
    let deadline = Duration::from_millis(Ceilings::DEFAULT.wall_clock_ms);
    store.set_epoch_deadline(1);
    store.epoch_deadline_callback(move |ctx| {
        let g = ctx.data();
        Ok(if g.spent + g.since.elapsed() > deadline {
            UpdateDeadline::Interrupt
        } else {
            UpdateDeadline::Continue(1)
        })
    });
    let view =
        bindings::View::instantiate(&mut store, &component, linker().map_err(Failure::Trap)?)
            .map_err(|e| Failure::Trap(not_started(&key, &shown, &e)))?;
    call(&mut store, |s| view.call_init(s, &props))
        .map_err(|e| Failure::Trap(stopped(&key, &e)))?;
    let first = render(&mut store, &view, &key)?;
    Ok((store, view, first))
}

/// An export call, with the deadline counted from its start.
fn call<T>(
    store: &mut Store<Guest>,
    f: impl FnOnce(&mut Store<Guest>) -> wasmtime::Result<T>,
) -> wasmtime::Result<T> {
    let g = store.data_mut();
    (g.spent, g.since) = (Duration::ZERO, Instant::now());
    f(store)
}

fn render(store: &mut Store<Guest>, view: &bindings::View, key: &str) -> Result<Value, Failure> {
    let tree = call(store, |s| view.call_render(s)).map_err(|e| Failure::Trap(stopped(key, &e)))?;
    to_json(tree).map_err(|why| {
        Failure::Tree(format!(
            "{key} drew a tree that is not one: {why}. Fix its `render`, build it again and save"
        ))
    })
}

/// The tree as `tree.tsx` reads it, checked: one root, every child in range
/// and with one parent, props a JSON object.
pub(crate) fn to_json(tree: Tree) -> Result<Value, String> {
    let n = tree.nodes.len();
    if n == 0 {
        return Err("it has no nodes (`nodes[0]` is the root)".to_owned());
    }
    let mut parented = vec![false; n];
    let mut nodes = Vec::with_capacity(n);
    for (i, e) in tree.nodes.into_iter().enumerate() {
        for &c in &e.children {
            let c = c as usize;
            if c >= n {
                return Err(format!(
                    "node {i} (`{}`) lists child {c}, and the tree has {n} nodes",
                    e.kind
                ));
            }
            if c == 0 || c == i || std::mem::replace(&mut parented[c], true) {
                return Err(format!(
                    "node {c} is listed as a child twice, or is the root or its own child: each node has one parent"
                ));
            }
        }
        let props = if e.props.trim().is_empty() {
            json!({})
        } else {
            match serde_json::from_str::<Value>(&e.props) {
                Ok(p @ Value::Object(_)) => p,
                Ok(_) => {
                    return Err(format!(
                        "node {i} (`{}`): its props are not a JSON object",
                        e.kind
                    ));
                }
                Err(err) => {
                    return Err(format!(
                        "node {i} (`{}`): its props are not JSON ({err})",
                        e.kind
                    ));
                }
            }
        };
        let on: serde_json::Map<String, Value> =
            e.on.into_iter()
                .map(|(ev, h)| (ev, Value::String(h)))
                .collect();
        nodes.push(json!({
            "kind": e.kind, "props": props, "text": e.text, "children": e.children, "on": on, "key": e.key,
        }));
    }
    Ok(json!({ "nodes": nodes }))
}

/// A trap, deadline or failed call, said with what to do.
fn stopped(key: &str, e: &wasmtime::Error) -> String {
    let why = match trap_of(e) {
        Some(wasmtime::Trap::Interrupt) => format!(
            "it ran for more than {} s in one call",
            Ceilings::DEFAULT.wall_clock_ms / 1000
        ),
        Some(wasmtime::Trap::UnreachableCodeReached | wasmtime::Trap::MemoryOutOfBounds) => {
            "it panicked, or ran past its memory ceiling".to_owned()
        }
        Some(trap) => format!("it trapped: {trap}"),
        None => root(e),
    };
    format!(
        "{key} stopped: {why}. Fix the view and build it again (a linked view reloads on save), or press Reload"
    )
}

/// Why a view did not start: its own code runs then too, so a trap is the view's, and anything else is a wrong build.
fn not_started(key: &str, shown: &str, e: &wasmtime::Error) -> String {
    if trap_of(e).is_some() {
        return stopped(key, e);
    }
    // The whole chain: its first part names the import this host does not have.
    format!(
        "`{shown}` is not an orrery:view@1.0.0 component ({e:#}): build it with the orrery-view crate of this Orrery"
    )
}

/// The trap somewhere in this error's chain, if there is one.
fn trap_of(e: &wasmtime::Error) -> Option<wasmtime::Trap> {
    e.chain()
        .find_map(|c| c.downcast_ref::<wasmtime::Trap>().copied())
}

/// The deepest cause, where the guest's or our own words end up.
fn root(e: &wasmtime::Error) -> String {
    e.chain()
        .last()
        .map_or_else(|| e.to_string(), ToString::to_string)
}

/// The process's wasm engine: `orrery-host-wasm`'s, with its epoch ticker.
fn engine() -> Result<&'static WasmHost, String> {
    static HOST: OnceLock<Result<WasmHost, String>> = OnceLock::new();
    HOST.get_or_init(|| WasmHost::new().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(|e| format!("Rust views cannot run here: {e}"))
}

/// Compiled views by path, at the file's (time, size).
type Compiled<T> =
    crate::cache::Cache<PathBuf, Option<(std::time::SystemTime, u64)>, Result<T, String>>;

/// The view at `path`, compiled once per (path, time, size) and kept for every load after (audit 2026-12-17 P11): a
/// reload, a second pane or a restarted instance reuses it; a rebuilt `.wasm` compiles again. A failure is kept too,
/// so a broken file is not compiled again until it changes. At most 64 views are kept.
fn compiled(
    path: &Path,
    compile: impl FnOnce(&[u8]) -> wasmtime::Result<Component>,
) -> Result<Component, String> {
    static KEPT: OnceLock<Compiled<Component>> = OnceLock::new();
    compiled_in(KEPT.get_or_init(|| Compiled::new(64)), path, compile)
}

fn compiled_in<T: Clone>(
    kept: &Compiled<T>,
    path: &Path,
    compile: impl FnOnce(&[u8]) -> wasmtime::Result<T>,
) -> Result<T, String> {
    let shown = path.display().to_string();
    let make = || {
        let bytes = std::fs::read(path).map_err(|e| {
            format!(
                "`{shown}` could not be read ({e}): build the view with `cargo build --target wasm32-wasip2 --release` and copy the .wasm to its `entry`"
            )
        })?;
        compile(&bytes).map_err(|e| {
            format!("`{shown}` is not a WebAssembly component ({}): build it for wasm32-wasip2 with the orrery-view crate", root(&e))
        })
    };
    // The stamp before the read: a file written in between is compiled again at the next load.
    (*kept.get(&path.to_path_buf(), crate::cache::file_stamp(path), make)).clone()
}

fn linker() -> Result<&'static Linker<Guest>, String> {
    static LINKER: OnceLock<Result<Linker<Guest>, String>> = OnceLock::new();
    LINKER
        .get_or_init(|| {
            let mut linker = Linker::new(engine()?.engine());
            link_wasi(&mut linker).map_err(|e| e.to_string())?;
            bindings::View::add_to_linker::<Guest, HasSelf<Guest>>(&mut linker, |g| g)
                .map_err(|e| e.to_string())?;
            Ok(linker)
        })
        .as_ref()
        .map_err(|e| format!("Rust views cannot run here: {e}"))
}

/// The WASI a Rust std guest built for wasm32-wasip2 imports whatever it
/// does, and nothing more: `wasi:io`, `wasi:cli` (stdio, environment, exit,
/// terminals), `wasi:clocks` (monotonic and wall), `wasi:random/insecure-seed`.
/// No filesystem, no sockets, no wall clock; the context behind them is
/// orrery-host-wasm's `no_preopens` (no env, no args, stdio closed).
fn link_wasi(l: &mut Linker<Guest>) -> wasmtime::Result<()> {
    use wasmtime_wasi::{
        cli::{WasiCli, WasiCliView as _},
        clocks::{WasiClocks, WasiClocksView as _},
        p2::bindings::{cli, clocks, random, sync::io},
        random::WasiRandom,
    };
    struct Io;
    impl wasmtime::component::HasData for Io {
        type Data<'a> = &'a mut ResourceTable;
    }
    io::error::add_to_linker::<Guest, Io>(l, |g| &mut g.table)?;
    io::poll::add_to_linker::<Guest, Io>(l, |g| &mut g.table)?;
    io::streams::add_to_linker::<Guest, Io>(l, |g| &mut g.table)?;
    clocks::monotonic_clock::add_to_linker::<Guest, WasiClocks>(l, Guest::clocks)?;
    // std's `Instant` and `SystemTime` import it: a view that reads the time did not load without it.
    clocks::wall_clock::add_to_linker::<Guest, WasiClocks>(l, Guest::clocks)?;
    random::insecure_seed::add_to_linker::<Guest, WasiRandom>(l, |g| g.wasi.random())?;
    cli::exit::add_to_linker::<Guest, WasiCli>(l, Guest::cli)?;
    cli::environment::add_to_linker::<Guest, WasiCli>(l, Guest::cli)?;
    cli::stdin::add_to_linker::<Guest, WasiCli>(l, Guest::cli)?;
    cli::stdout::add_to_linker::<Guest, WasiCli>(l, Guest::cli)?;
    cli::stderr::add_to_linker::<Guest, WasiCli>(l, Guest::cli)?;
    cli::terminal_input::add_to_linker::<Guest, WasiCli>(l, Guest::cli)?;
    cli::terminal_output::add_to_linker::<Guest, WasiCli>(l, Guest::cli)?;
    cli::terminal_stdin::add_to_linker::<Guest, WasiCli>(l, Guest::cli)?;
    cli::terminal_stdout::add_to_linker::<Guest, WasiCli>(l, Guest::cli)?;
    cli::terminal_stderr::add_to_linker::<Guest, WasiCli>(l, Guest::cli)?;
    Ok(())
}

/// One store's state: WASI with nothing in it, the memory ceiling, the bridge.
struct Guest {
    wasi: WasiCtx,
    table: ResourceTable,
    limits: StoreLimits,
    bridge: Bridge,
    /// `settings()`, read once per load: `state()` is asked on every render.
    settings: Value,
    /// The guest's own time in this call, its waits for answers aside.
    spent: Duration,
    since: Instant,
}

impl WasiView for Guest {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl Guest {
    /// Asks the bridge and waits for its answer (30 s at most).
    fn wait(&mut self, ask: impl FnOnce(&Bridge, Reply)) -> Result<Value, String> {
        self.spent += self.since.elapsed();
        let (tx, rx) = mpsc::channel();
        ask(
            &self.bridge,
            Box::new(move |r| {
                let _ = tx.send(r);
            }),
        );
        let answer = match rx.recv_timeout(ANSWER) {
            Ok(r) => r,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(json!({
                "error": "no answer in 30 s: the machine may be gone; check it under Machines, then try again"
            })
            .to_string()),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err("the call was dropped unanswered".to_owned())
            }
        };
        self.since = Instant::now();
        answer
    }

    fn machine(&mut self, request: Value, map: impl FnOnce(Value) -> Value) -> Outcome {
        let r = self.wait(|b, reply| {
            b.core
                .view_request(&b.key, &b.ext, &b.surface, request, reply)
        });
        outcome(r, map)
    }

    fn app(&mut self, op: Value) -> Result<Value, String> {
        self.wait(|b, reply| b.core.view_app(&b.key, &b.ext, op, reply))
    }
}

/// A bridge answer as the three outcomes, read as `@getorrery/app` reads it.
fn outcome(r: Result<Value, String>, map: impl FnOnce(Value) -> Value) -> Outcome {
    match r {
        Ok(v) => Outcome::Ok(map(v).to_string()),
        Err(message) => match serde_json::from_str::<Value>(&message) {
            Ok(reply) if reply["refused"].is_object() => Outcome::Refused(Refusal {
                why: reply["refused"]["why"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                fix: reply["refused"]["fix"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            }),
            Ok(reply) if reply["error"].is_string() => {
                Outcome::Error(reply["error"].as_str().unwrap_or_default().to_owned())
            }
            _ => Outcome::Error(message),
        },
    }
}

/// A JSON argument from the guest, or the error it gets.
fn parse(what: &str, text: &str) -> Result<Value, Outcome> {
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(text).map_err(|e| Outcome::Error(format!("{what} is not JSON ({e})")))
}

/// A shell tab as `@getorrery/app`'s `Agent` (ui/sdk/app.ts `agent`).
fn agent(t: &Value) -> Value {
    let state = t["state"]
        .as_str()
        .filter(|s| matches!(*s, "exited" | "needs-you"))
        .unwrap_or("running");
    let machine = match t["machine"].as_str() {
        None | Some(crate::machines::LOCAL) => "local",
        Some(m) => m,
    };
    json!({
        "id": t["terminal"], "name": t["name"], "command": t["command"].as_str().unwrap_or_default(),
        "args": [], "cwd": t["cwd"], "machine": machine, "state": state,
        // The desktop's session (decision 0164 §6): its launcher id (null: a shell) and branch, when the shell sends them.
        "run": t.get("run").cloned().unwrap_or(Value::Null), "branch": t.get("branch").cloned().unwrap_or(Value::Null),
    })
}

/// What a Rust view's `state()` reads: the state a JSX view gets ([`crate::host::state_for`], decision 0157 parity:
/// `desk`, `machines`, `projects`, `savedAgents`), read as `@getorrery/app` reads it (`agents`, `tabs` and `focused`
/// as the SDK's, the theme as [`theme`]), with the extension's settings and the view's props.
fn rust_state(
    s: &crate::host::Shared,
    key: &str,
    desktop: bool,
    settings: &Value,
    props: Value,
) -> Value {
    let mut state = crate::host::state_for(s, key);
    let tabs = s.tabs.as_array().cloned().unwrap_or_default();
    let is_view = |t: &Value| t["kind"] == "view";
    state["agents"] = tabs.iter().filter(|t| !is_view(t)).map(agent).collect();
    state["tabs"] = tabs
        .iter()
        .map(|t| if is_view(t) {
            json!({ "id": t["terminal"], "title": t["name"], "kind": "view", "view": t["view"] })
        } else {
            json!({ "id": t["terminal"], "title": t["name"], "kind": "agent", "agent": t["terminal"] })
        })
        .collect();
    let on = state["focused"].take();
    state["focused"] = Some(&on)
        .filter(|f| f.is_object() && !is_view(f))
        .map_or(Value::Null, agent);
    state["theme"] = theme(desktop, &s.theme);
    state["settings"] = settings.clone();
    state["props"] = props;
    state
}

impl bindings::orrery::view::types::Host for Guest {}

impl bindings::orrery::view::app::Host for Guest {
    fn state(&mut self) -> String {
        let s = self.bridge.core.shared.lock();
        let props = self
            .bridge
            .core
            .registry
            .lock()
            .props
            .get(&self.bridge.key)
            .cloned()
            .unwrap_or_else(|| json!({}));
        rust_state(
            &s,
            &self.bridge.key,
            self.bridge.desktop,
            &self.settings,
            props,
        )
        .to_string()
    }

    fn run(&mut self, name: String, args: Vec<String>) -> Outcome {
        // orrery-view's `set_setting`: the kit's `saveSetting`, with its checks against the manifest's `[settings]`.
        let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
        if name == SET_SETTING {
            let op = json!({ "op": "setSetting", "key": arg(0), "value": arg(1) });
            return outcome(self.app(op), |v| v);
        }
        // orrery-view's described commands (decision 0186), over the same `run` (no new WIT call).
        let json_arg = |i: usize| serde_json::from_str::<Value>(&arg(i)).unwrap_or(Value::Null);
        let op = match name.as_str() {
            DESCRIBE => Some(json!({ "op": "command", "name": arg(0), "action": json_arg(1) })),
            ACTION => Some(json!({ "op": "run", "name": arg(0), "input": json_arg(1) })),
            ANSWER_CALL => {
                let mut a = json_arg(1);
                a["op"] = json!("answer");
                a["call"] = json!(arg(0));
                Some(a)
            }
            _ => None,
        };
        if let Some(op) = op {
            return outcome(self.app(op), |v| v);
        }
        outcome(
            self.app(json!({ "op": "run", "name": name, "args": args })),
            |v| v,
        )
    }

    fn open_tab(&mut self, surface: String, props: String) -> Outcome {
        let props = match parse("props", &props) {
            Ok(p) => p,
            Err(o) => return o,
        };
        let r = self.app(json!({ "op": "openTab", "surface": surface, "props": props }));
        outcome(
            r,
            |v| json!({ "tab": v["tab"].as_str().unwrap_or(&surface) }),
        )
    }

    fn command(&mut self, name: String) {
        let _ = self.app(json!({ "op": "command", "name": name }));
    }

    fn bind_key(&mut self, chord: String) {
        {
            let mut g = self.bridge.gate.lock();
            if !g.open {
                g.early.push(chord);
                return;
            }
        }
        ask(&self.bridge.channel, &self.bridge.asked, &chord);
    }

    fn exec(&mut self, cmd: String, args: Vec<String>, cwd: Option<String>) -> Outcome {
        let mut request = json!({ "t": "view.exec", "cmd": cmd, "args": args });
        if let Some(cwd) = cwd {
            request["cwd"] = json!(cwd);
        }
        self.machine(request, |v| v)
    }

    fn read_text_file(&mut self, path: String) -> Outcome {
        self.machine(json!({ "t": "view.read", "path": path }), |v| {
            v["text"].clone()
        })
    }

    fn write_text_file(&mut self, path: String, text: String) -> Outcome {
        self.machine(
            json!({ "t": "view.write", "path": path, "text": text }),
            |_| Value::Null,
        )
    }

    fn list_dir(&mut self, path: String) -> Outcome {
        self.machine(json!({ "t": "view.list", "path": path }), |v| {
            let entries = v["entries"].as_array().cloned().unwrap_or_default();
            entries
                .iter()
                .map(|e| json!({ "name": e["name"], "kind": if e["dir"] == true { "dir" } else { "file" } }))
                .collect()
        })
    }

    fn watch(&mut self, path: String) -> Outcome {
        self.machine(json!({ "t": "view.watch", "path": path }), |v| {
            v["watch"].clone()
        })
    }

    fn unwatch(&mut self, id: String) {
        let _ = self.machine(json!({ "t": "view.unwatch", "watch": id }), |v| v);
    }

    fn call(&mut self, method: String, params: String) -> Outcome {
        let params = match parse("params", &params) {
            Ok(p) => p,
            Err(o) => return o,
        };
        self.machine(
            json!({ "t": "view.call", "method": method, "params": params }),
            |v| v,
        )
    }

    fn shared(&mut self, key: String) -> Option<String> {
        self.app(json!({ "op": "shared", "key": key }))
            .ok()
            .filter(|v| !v.is_null())
            .map(|v| v.to_string())
    }

    fn set_shared(&mut self, key: String, value: String) {
        // A value that is not JSON is kept as the text it is.
        let value = serde_json::from_str(&value).unwrap_or(Value::String(value));
        let _ = self.app(json!({ "op": "setShared", "key": key, "value": value }));
    }

    fn notify(&mut self, text: String) {
        let _ = self.app(json!({ "op": "notify", "text": text }));
    }

    fn log(&mut self, text: String) {
        log::info!("{}: {text}", self.bridge.key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bindings::orrery::view::types::Element;

    fn el(kind: &str, children: Vec<u32>) -> Element {
        Element {
            kind: kind.to_owned(),
            props: String::new(),
            text: None,
            children,
            on: vec![],
            key: None,
        }
    }

    #[test]
    fn a_view_is_compiled_once_per_file_and_again_when_it_is_rebuilt() {
        let dir = tempfile::tempdir().unwrap();
        let wasm = dir.path().join("view.wasm");
        std::fs::write(&wasm, b"one").unwrap();
        let kept: Compiled<usize> = Compiled::new(4);
        let compiles = std::cell::Cell::new(0);
        let compile = |b: &[u8]| -> wasmtime::Result<usize> {
            compiles.set(compiles.get() + 1);
            Ok(b.len())
        };
        assert_eq!(compiled_in(&kept, &wasm, compile), Ok(3));
        assert_eq!(
            compiled_in(&kept, &wasm, compile),
            Ok(3),
            "the second load reuses it"
        );
        assert_eq!(compiles.get(), 1);
        std::fs::write(&wasm, b"rebuilt").unwrap();
        assert_eq!(
            compiled_in(&kept, &wasm, compile),
            Ok(7),
            "a new size: compiled again"
        );
        assert_eq!(compiles.get(), 2);
        assert!(
            compiled_in(&kept, &dir.path().join("gone.wasm"), compile)
                .unwrap_err()
                .contains("could not be read")
        );
    }

    #[test]
    fn a_tree_is_checked_before_it_is_drawn() {
        let ok = to_json(Tree {
            nodes: vec![el("View", vec![1]), el("Text", vec![])],
        })
        .unwrap();
        assert_eq!(ok["nodes"][0]["children"], json!([1]));
        assert_eq!(ok["nodes"][1]["props"], json!({}));
        let err = |nodes| to_json(Tree { nodes }).unwrap_err();
        assert!(err(vec![]).contains("no nodes"));
        assert!(err(vec![el("View", vec![9])]).contains("lists child 9"));
        assert!(err(vec![el("View", vec![1, 1]), el("Text", vec![])]).contains("one parent"));
        assert!(err(vec![el("View", vec![0])]).contains("one parent"));
        let mut bad = el("Text", vec![]);
        bad.props = "[1]".to_owned();
        assert!(err(vec![bad]).contains("not a JSON object"));
    }

    #[test]
    fn what_a_view_asked_is_held_for_a_tree_that_starts_late() {
        let mut a = Asked::default();
        for c in [
            "r",
            "every:1",
            "r",
            "after:0:work",
            "after:200:save",
            "after:0:work",
        ] {
            a.take(c);
        }
        // A key asked twice is held once, and a newer `after` replaces the older one of its id.
        assert_eq!(
            a.list(),
            json!([{ "chord": "r", "n": 1 }, { "chord": "every:1", "n": 2 }, { "chord": "after:200:save", "n": 5 }, { "chord": "after:0:work", "n": 6 }])
        );
        // Fired or cancelled, an `after` is not asked again; `cancel:tick` stops every `every`.
        a.fired("work");
        a.take("cancel:save");
        a.take("cancel:tick");
        assert_eq!(a.list(), json!([{ "chord": "r", "n": 1 }]));
        // An id with a colon in it, as `after(0, "work:1")` sends.
        a.take("after:0:work:1");
        a.fired("work:1");
        assert_eq!(a.list(), json!([{ "chord": "r", "n": 1 }]));
    }

    #[test]
    fn an_equal_tree_is_sent_once() {
        let last = Mutex::new(Value::Null);
        let a = json!({ "nodes": [{ "kind": "Text", "text": "a" }] });
        let b = json!({ "nodes": [{ "kind": "Text", "text": "b" }] });
        assert_eq!(changed(&last, a.clone()), Some(a.clone()));
        assert_eq!(changed(&last, a.clone()), None);
        assert_eq!(changed(&last, b.clone()), Some(b.clone()));
        assert_eq!(*last.lock(), b);
        assert_eq!(changed(&last, a.clone()), Some(a));
    }

    /// Audit 2026-12-17 P2: a Rust view's `every` waits while it is not shown, and the tick it missed comes once
    /// when it is shown again; nothing else is held back.
    #[test]
    fn a_hidden_view_skips_its_ticks_and_ticks_once_when_shown_again() {
        let s = Shown::default();
        assert!(s.passes("tick"), "shown until told otherwise");
        assert!(!s.set(false));
        assert!(!s.passes("tick") && !s.passes("tick"), "hidden: no tick");
        assert!(s.passes("press") && s.passes("state"), "only ticks wait");
        assert!(s.set(true), "shown again: the tick it missed, once");
        assert!(!s.set(true));
        assert!(
            !s.set(false) && !s.set(true),
            "hidden with no tick asked: none made up"
        );
    }

    /// Audit 2026-12-17 A8 (decision 0157 parity): a Rust view's `state()` is the JSX view's (`desk` too), read as the
    /// SDK reads it.
    #[test]
    fn a_rust_views_state_is_the_jsx_views_read_as_the_sdk_reads_it() {
        let mut s = crate::host::Shared::default();
        s.desk = json!({ "folder": "f1", "tab": "t1", "panes": [] });
        s.tabs = json!([
            { "terminal": "a1", "name": "claude · shop", "cwd": "C:/shop", "machine": crate::machines::LOCAL, "state": "working" },
            { "terminal": "v1", "name": "Notes", "kind": "view", "view": "notes:pad" },
        ]);
        s.focus = s.tabs[0].clone();
        let state = rust_state(
            &s,
            "notes:pad",
            true,
            &json!({ "k": "v" }),
            json!({ "__shown": true }),
        );
        for key in crate::host::app_state(&s).as_object().unwrap().keys() {
            assert!(state.get(key).is_some(), "{key} is missing: {state}");
        }
        assert_eq!(state["desk"]["tab"], "t1");
        assert_eq!(state["agents"][0]["machine"], "local");
        assert_eq!(state["agents"][0]["state"], "running");
        assert_eq!(
            state["tabs"][1],
            json!({ "id": "v1", "title": "Notes", "kind": "view", "view": "notes:pad" })
        );
        assert_eq!(state["focused"]["id"], "a1");
        assert_eq!(state["theme"]["name"], "desktop");
        assert_eq!(
            (
                state["settings"]["k"].clone(),
                state["props"]["__shown"].clone()
            ),
            (json!("v"), json!(true))
        );
    }

    #[test]
    fn the_theme_names_the_client() {
        assert_eq!(theme(true, &json!({ "colour": true }))["name"], "desktop");
        assert_eq!(
            theme(false, &json!({ "colour": false })),
            json!({ "name": "terminal", "dark": true, "colour": false })
        );
        // The desktop's light look reaches a Rust view; no word from the shell yet is dark, in colour.
        assert_eq!(
            theme(true, &json!({ "colour": true, "look": "light" }))["dark"],
            false
        );
        assert_eq!(
            theme(true, &Value::Null),
            json!({ "name": "desktop", "dark": true, "colour": true })
        );
    }

    #[test]
    fn a_view_that_traps_while_it_starts_is_not_called_a_wrong_build() {
        let trap = wasmtime::Error::from(wasmtime::Trap::UnreachableCodeReached);
        let why = not_started("fx:panel", "panel.wasm", &trap.context("starting"));
        assert!(why.contains("fx:panel stopped: it panicked"), "{why}");
        let build = wasmtime::Error::msg("no export `handle` found");
        let why = not_started("fx:panel", "panel.wasm", &build);
        assert!(why.contains("build it with the orrery-view crate"), "{why}");
    }

    #[test]
    fn a_refusal_reaches_the_guest_with_its_why_and_fix() {
        let r = json!({ "ok": false, "refused": { "why": "may run git only", "fix": "add gh" } });
        match outcome(Err(r.to_string()), |v| v) {
            Outcome::Refused(Refusal { why, fix }) => {
                assert_eq!((why.as_str(), fix.as_str()), ("may run git only", "add gh"))
            }
            _ => panic!("not refused"),
        }
        assert!(matches!(outcome(Err("plain".into()), |v| v), Outcome::Error(e) if e == "plain"));
        assert!(
            matches!(outcome(Ok(json!({ "text": "hi" })), |v| v["text"].clone()), Outcome::Ok(s) if s == "\"hi\"")
        );
    }
}
