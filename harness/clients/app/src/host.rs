//! The thin host (decision 0141 §2): the node exposed to JSX through each
//! surface's host channel (`host.call` / `host.on` in TSX).
//!
//! The shell's channel answers `orrery.request` (any node request), and the
//! app's own calls (`orrery.launchers`, `orrery.extensions`, …). A view's
//! channel answers only `orrery.view` and `orrery.app`, and fills `ext` and
//! `surface` itself (decision 0143 §2): a view cannot claim another's id,
//! because its channel is its own.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use base64::Engine as _;
use nsh_engine::{HostCall, HostChannel};
use serde_json::{Value, json};

use crate::node::{Listener, Node};
use orrery_ext_api::ActionDescriptor;

/// A view block on screen, in cells, as the shell laid it out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub key: String,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

/// What the shell, the views and the node's frames share.
/// The shown agent's terminal on screen (cells) and its program's mouse mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AgentBox {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    /// It asked for mouse reports (`?1000`, `?1002`, `?1003`).
    pub mouse: bool,
    /// In SGR (`?1006`), else xterm's first encoding.
    pub sgr: bool,
    /// The moves it asked for: 0 none (`?1000`), 1 with a button held (`?1002`), 2 every move (`?1003`).
    pub motion: u8,
}

#[derive(Default)]
pub struct Shared {
    /// The focused tab, as the shell posted it: `{ terminal, cwd, machine, name }`.
    pub focus: Value,
    /// Every tab, for the views' `tabs()`.
    pub tabs: Value,
    /// The desktop's tabs as its shell posted them with `orrery.focus` (decision 0184 §4): `{ folders, tabs, panes,
    /// sessions, folder, tab }`, passed to the views as `desk`; null from any other shell.
    pub desk: Value,
    /// Every open extension pane, as the desktop's shell names them (`orrery.panes`): `[{ key, ext, pane, id }]`.
    /// The window's pass makes a view copy for each; the terminal reads none.
    pub panes: Value,
    /// The desktop app's window runs this host: its shell draws panes and answers the `tabs` op.
    pub desktop: bool,
    /// What each tab's needs-you asks, by its id (`{ "t-01": "Claude needs your permission to use Bash" }`): for a
    /// notification's body only, never told to the views (decision 0173 §7).
    pub ask_texts: Value,
    /// `{ colour }`, for the views' `theme()`.
    pub theme: Value,
    pub blocks: Vec<Block>,
    /// The open popup's whole frame (title row included), keyed by its view: drawn last, over the body dimmed.
    pub popup: Option<Block>,
    /// The footer views: a press on one reaches it without taking the keys from the agent.
    pub footers: Vec<String>,
    /// Where the shell draws an open menu (and its submenu), in its units: cut out of every view's window over it,
    /// so the menu shows over the views while they stay on screen (`orrery.menus`).
    pub menus: Vec<Block>,
    /// The body's first row and its height, in cells: what a popup dims.
    pub body: (u16, u16),
    /// Each part's last draw time in milliseconds ("shell", each view's key, "frame"), for `processes()`.
    pub draw_ms: HashMap<String, f32>,
    /// The view block keys go to, or the shell.
    pub view_focus: Option<String>,
    /// The agent's terminal is shown and has the keys: the terminal client
    /// encodes them and sends them as `typed` (nsh's Terminal takes none there).
    pub keys_to_agent: bool,
    /// Where the shown agent's terminal is, in cells, and whether its program
    /// reads the mouse: a press there is the agent's, never the shell's.
    pub agent_box: Option<AgentBox>,
    pub quit: bool,
    /// Views to load again (the shell's Reload).
    pub reload: Vec<String>,
    /// The direct chords the shell listens for now (`orrery.chords`), as `[keys.bind]` spells them: the window
    /// catches these before the focused view or terminal hears them. Empty while a screen has the keys.
    pub chords: Vec<String>,
    /// The commands views declared (`{ key, ext, name }`): a shell that starts again asks for them
    /// (`orrery.viewCommands`), since a view declares its commands once, as it loads.
    /// shortcut: a removed extension's commands stay listed until the app closes (running one answers that its
    /// view is gone); clear them in `rescan` if that ever confuses.
    pub commands: Vec<Value>,
    /// Every installed extension's `[action.<id>]` descriptors, by extension (decision 0186 §6): known before any view
    /// loads. Filled where the views are read ([`crate::views::Views::rescan`]).
    pub manifest_actions: Vec<(String, ActionDescriptor)>,
    /// Described actions' calls on their way, by call id: answered by the view's `answer`, else after 30 s.
    calls: HashMap<String, ActionCall>,
    next_call: u64,
    /// The extensions changed (an install): read them again.
    pub rescan: bool,
    /// The window loads no view yet: the node is still being reached (the desktop's boot screen). A view asks the
    /// node as it loads, and before the node is there it would only hear "not connected".
    pub hold_views: bool,
    /// Refused machine calls, by view key, for its block.
    pub refused: Vec<(String, Value)>,
    /// Answers to a linked view's consent asked again (view key, allowed).
    pub consent: Vec<(String, bool)>,
    /// A view's `run` / `openTab`, waiting for the shell's `orrery.answer`.
    pub asks: HashMap<String, Reply>,
    pub next_ask: u64,
    /// What `openTab(surface, props)` gave each view, by key (`props()`).
    pub props: HashMap<String, Value>,
    /// The file watches the views hold, each with the node it lives in (`watches.rs`).
    pub watches: crate::watches::Watches,
    /// `shared(key)`, per extension.
    kv: HashMap<(String, String), Value>,
    /// Every machine as the shell lists them (`orrery.focus`), for a view's `machines()`.
    pub machines: Value,
    /// The views' channels, by key, for frames and broadcasts.
    pub channels: HashMap<String, HostChannel>,
    /// The views as the shell lists them (`views` event, `orrery.views`).
    pub views: Value,
    /// `orrery ade import --check --json`, or the answer since (decision 0159).
    pub migration: Option<Value>,
    /// `[[projects]]` and `[[agents]]` of `config-ade.toml`, and the agents' sessions.
    pub saved: crate::saved::Saved,
}

/// How long a described action's call waits for its view to load and answer.
const ACTION_ANSWER: std::time::Duration = std::time::Duration::from_secs(30);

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
    pub workspace: PathBuf,
    /// JSON surfaces, their feeds and rules (decision 0155).
    pub surfaces: Arc<crate::surfaces::Runner>,
    /// Each shown terminal's subscription and its output on its way to the shell ([`Term`]), by the shell's id
    /// (`t-01`, `<machine>/t-01`), apart from `shared`, which the window's loop locks on every pass.
    terms: Arc<Mutex<HashMap<String, Term>>>,
    /// Bumped by each [`Self::listener`], made for each node connection: a new one hears `actions.serve` again.
    links: Arc<std::sync::atomic::AtomicU64>,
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
            workspace,
            surfaces: Arc::default(),
            terms: Arc::default(),
            links: Arc::default(),
        }
    }

    fn node(&self) -> Option<Node> {
        self.node.lock().expect("node").clone()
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
            self.terms.lock().expect("terms").entry(key.to_owned()).or_default().sub.begin();
        }
        self.send_attach(key.to_owned(), node, request, reply);
    }

    /// As [`Self::attach`], the subscription already waiting for it.
    fn send_attach(&self, key: String, node: Option<Node>, mut request: Value, reply: Reply) {
        request["v"] = json!(2);
        let core = self.clone();
        let node2 = node.clone();
        self.forward_to(node, reply, request, move |answer| {
            let mut terms = core.terms.lock().expect("terms");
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
        let gone = self.terms.lock().expect("terms").remove(key);
        match gone.and_then(|t| t.sub.sub()) {
            Some(sub) => self.forward_to(node, reply, json!({ "t": "terminal.detach", "sub": sub }), |r| r),
            None => reply(Ok(json!({}))),
        }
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
                    let _ = self.shell.send("terminal.size", json!({ "terminal": key, "cols": cols, "rows": rows }));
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
                    let mut terms = core.terms.lock().expect("terms");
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
        self.links.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let shell = self.shell.clone();
        let shared = Arc::clone(&self.shared);
        let core = self.clone();
        Arc::new(move |frame: Value| {
            let t = frame["t"].as_str().unwrap_or_default().to_owned();
            let terminal = frame["terminal"].as_str().unwrap_or_default().to_owned();
            match t.as_str() {
                // `terminal.state` (decision 0151): what the CLI is doing, also after a snapshot.
                "terminal.output" | "terminal.resync" | "terminal.size" | "terminal.exit" | "terminal.state"
                | "terminal.renamed" => {
                    let mut terms = core.terms.lock().expect("terms");
                    let term = terms.entry(terminal.clone()).or_default();
                    let takes = term.sub.frame(&frame);
                    let states = core.deliver(&terminal, term, takes);
                    drop(terms);
                    core.agent_states(&states);
                }
                "node.lost" => {
                    crate::log::warn("node", "the link to this computer's node is lost");
                    shared.lock().expect("shared").watches.forget_gone();
                    let _ = shell.send(t, frame);
                }
                "view.changed" => {
                    let watch = frame["watch"].as_str().unwrap_or_default();
                    if core.surfaces.changed(watch) {
                        return;
                    }
                    let s = shared.lock().expect("shared");
                    for channel in s.watches.views(watch).iter().filter_map(|k| s.channels.get(k)) {
                        let _ = channel.send("view.changed", frame.clone());
                    }
                }
                "actions.call" => core.answer_call(&frame),
                // AG-UI frames of a session: Orrery's own agent draws them in its tab.
                _ => {}
            }
        })
    }

    /// The shell's handlers.
    pub fn serve_shell(&self) {
        let ch = &self.shell;
        let core = self.clone();
        ch.handle("orrery.request", move |call| {
            let mut request = call.data().clone();
            // New agent with a saved agent: its session is put in here, never in the shell.
            if request.get("saved").is_some() {
                let s = core.shared.lock().expect("shared");
                request = crate::saved::resume(request, &s.saved.sessions);
            }
            let terminal = request["terminal"].as_str().unwrap_or_default().to_owned();
            match request["t"].as_str() {
                Some("terminal.attach") => core.attach(&terminal, core.node(), request, reply_to(call)),
                Some("terminal.detach") => core.detach(&terminal, core.node(), reply_to(call)),
                _ => core.forward(call, request, |v| v),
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
                let (list, _) = crate::extensions::scan(&core.workspace);
                let launcher = d["launcher"].as_str().unwrap_or_default();
                let request = match crate::extensions::answer_keys(&list, &crate::extensions::shipped(), launcher, d["answer"].as_str().unwrap_or_default()) {
                    Ok(keys) => json!({
                        "t": "terminal.answer",
                        "terminal": d["terminal"],
                        "ask": d["ask"],
                        "input": base64::engine::general_purpose::STANDARD.encode(keys),
                    }),
                    Err(why) => return call.reject(json!({ "error": why }).to_string()),
                };
                let node = match d["machine"].as_str() {
                    None | Some(crate::machines::LOCAL) => core.node(),
                    Some(m) => crate::machines::node(m),
                };
                core.forward_to(node, reply_to(call), request, |r| r);
            });
        });
        // The window's mouse on a terminal whose program reads it, encoded as the terminal client's is (`mouse_text`).
        ch.handle("orrery.mouse", |call| {
            let text = mouse_text(call.data());
            call.resolve(text.map_or(Value::Null, Value::from));
        });
        // `orrery.pasteImage`: a paste with no text in a session's terminal. The clipboard's PNG saved under
        // `<home>/tmp/paste`, `{ path }`; `{ path: null }` when it holds no image. Old pastes go at start and at each one.
        ch.handle("orrery.pasteImage", |call| {
            std::thread::spawn(move || call.reply(paste_image().map(|p| json!({ "path": p }))));
        });
        std::thread::spawn(|| {
            if let Some(dir) = paste_dir() {
                prune_pasted(&dir, std::time::SystemTime::now());
            }
        });
        let core = self.clone();
        ch.handle("orrery.launchers", move |call| {
            let workspace = core.workspace.clone();
            // `{ probe: false }`: the list as it is declared, nothing run (New session draws it while it checks).
            let probe = call.data()["probe"] != false;
            std::thread::spawn(move || {
                let (list, _) = crate::extensions::scan(&workspace);
                call.resolve(Value::Array(crate::extensions::launchers_as(
                    &list,
                    &crate::extensions::shipped(),
                    probe,
                )));
            });
        });
        let core = self.clone();
        ch.handle("orrery.extensions", move |call| {
            let (list, broken) = crate::extensions::scan(&core.workspace);
            call.resolve(json!({
                "installed": list.iter().map(crate::extensions::describe).collect::<Vec<_>>(),
                // Shipped views that need a consent before they run (Welcome offers them; `offered`).
                "offered": crate::extensions::offered(&list, &crate::extensions::shipped()),
                "broken": broken.iter().map(|b| json!({ "id": b.id, "why": b.why })).collect::<Vec<_>>(),
            }));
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
            let shared = Arc::clone(&core.shared);
            let progress = progress.clone();
            std::thread::spawn(move || {
                // The consent was the app's dialog (decision 0144 §2): `--yes` is that answer.
                // Each step the CLI says on stderr is `install.progress { id, step, n, of }` as it comes.
                let result = run_install(&crate::node::harness_bin(), &id, &|step, n| {
                    let _ = progress.send("install.progress", json!({ "id": id, "step": step, "n": n, "of": 3 }));
                });
                shared.lock().expect("shared").rescan = true;
                call.reply(result.map(|text| json!({ "text": text })));
            });
        });
        // `orrery.remove { id, purge }`: `orrery remove <id>` (`--purge-config` when `purge`), asked for on the
        // Add-ons screen.
        let core = self.clone();
        ch.handle("orrery.remove", move |call| {
            let id = call.data()["id"].as_str().unwrap_or_default().to_owned();
            let purge = call.data()["purge"].as_bool().unwrap_or(false);
            let shared = Arc::clone(&core.shared);
            std::thread::spawn(move || {
                let mut argv = vec!["remove", id.as_str()];
                if purge {
                    argv.push("--purge-config");
                }
                let result = run_harness(&argv);
                shared.lock().expect("shared").rescan = true;
                call.reply(result.map(|text| json!({ "text": text })));
            });
        });
        // `orrery.viewShared`: every value a view shared (`setShared`), for a shell that starts after it was set.
        let core = self.clone();
        ch.handle("orrery.viewShared", move |call| {
            let s = core.shared.lock().expect("shared");
            let all: Vec<Value> = s
                .kv
                .iter()
                .map(|((ext, key), value)| json!({ "ext": ext, "key": key, "value": value }))
                .collect();
            call.resolve(json!(all));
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
                            Some(mods) if mods.is_empty() || mods.ends_with('+') => format!("{mods}-"),
                            _ => c.to_owned(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            core.shared.lock().expect("shared").chords = chords;
            call.resolve(Value::Null);
        });
        let core = self.clone();
        ch.handle("orrery.viewCommands", move |call| {
            // A shell asks this as it starts. What views asked the shell before (`view.ask`) will never be
            // answered by the one that is gone: say so now, instead of leaving each to its 30 s timeout.
            let mut s = core.shared.lock().expect("shared");
            let left: Vec<Reply> = s.asks.drain().map(|(_, reply)| reply).collect();
            let commands = json!(s.commands);
            drop(s);
            for reply in left {
                reply(Err("The window started again before it answered. Try again.".to_owned()));
            }
            call.resolve(commands);
        });
        let core = self.clone();
        ch.handle("orrery.views", move |call| {
            let views = core.shared.lock().expect("shared").views.clone();
            call.resolve(views);
        });
        let core = self.clone();
        ch.handle("orrery.blocks", move |call| {
            let blocks = call.data()["blocks"]
                .as_array()
                .map(|a| a.iter().filter_map(block).collect())
                .unwrap_or_default();
            let d = call.data();
            let n = |k: &str| u16::try_from(d["body"][k].as_u64().unwrap_or(0)).unwrap_or(u16::MAX);
            let mut s = core.shared.lock().expect("shared");
            s.blocks = blocks;
            s.popup = block(&d["popup"]);
            s.footers = d["footers"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|k| k.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            s.body = (n("y"), n("h"));
        });
        let core = self.clone();
        ch.handle("orrery.menus", move |call| {
            let rects = call.data()["rects"]
                .as_array()
                .map(|a| a.iter().filter_map(block).collect())
                .unwrap_or_default();
            core.shared.lock().expect("shared").menus = rects;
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
            let mut s = core.shared.lock().expect("shared");
            s.focus = call.data()["tab"].clone();
            s.tabs = call.data()["tabs"].clone();
            s.desk = call.data()["desk"].clone();
            s.ask_texts = call.data()["asks"].clone();
            let theme = call.data()["theme"].clone();
            // The desktop went light or dark: every view loads again, with the new look in its params.
            if theme["look"] != s.theme["look"] && !s.theme.is_null() {
                let keys: Vec<String> = s.channels.keys().cloned().collect();
                s.reload.extend(keys);
            }
            s.theme = theme;
            s.machines = call.data()["machines"].clone();
            let state = app_state(&s);
            for channel in s.channels.values() {
                let _ = channel.send("app.state", state.clone());
            }
        });
        // `orrery.panes { panes: [{ key, ext, pane, id }] }`: the desktop's open extension panes; the window's pass
        // makes and drops their view copies.
        let core = self.clone();
        ch.handle("orrery.panes", move |call| {
            core.shared.lock().expect("shared").panes = call.data()["panes"].clone();
        });
        let core = self.clone();
        ch.handle("orrery.viewFocus", move |call| {
            core.shared.lock().expect("shared").view_focus =
                call.data()["key"].as_str().map(str::to_owned);
        });
        let core = self.clone();
        ch.handle("orrery.keysToAgent", move |call| {
            let d = call.data();
            let mut s = core.shared.lock().expect("shared");
            s.keys_to_agent = d["on"] == true;
            let n = |k: &str| u16::try_from(d["box"][k].as_u64().unwrap_or(0)).unwrap_or(u16::MAX);
            s.agent_box = d["box"].is_object().then(|| AgentBox {
                x: n("x"),
                y: n("y"),
                w: n("w"),
                h: n("h"),
                mouse: d["mouse"] == true,
                sgr: d["sgr"] == true,
                motion: u8::try_from(d["motion"].as_u64().unwrap_or(0)).unwrap_or(0),
            });
        });
        let core = self.clone();
        ch.handle("orrery.reload", move |call| {
            if let Some(key) = call.data()["key"].as_str() {
                core.shared
                    .lock()
                    .expect("shared")
                    .reload
                    .push(key.to_owned());
            }
        });
        let core = self.clone();
        ch.handle("orrery.viewCommand", move |call| {
            let d = call.data().clone();
            let name = d["name"].as_str().unwrap_or_default();
            // A described command from the palette (or a key): through the action's checks, a refusal said.
            if core.described(name).is_some() {
                let caller = if d["caller"].is_object() { d["caller"].clone() } else { json!({ "kind": "palette" }) };
                let shell = core.shell.clone();
                let ext = d["key"].as_str().and_then(|k| k.split(':').next()).unwrap_or_default().to_owned();
                return core.run_action(name, d["input"].clone(), caller, Box::new(move |r| {
                    if let Err(e) = r {
                        let text = format!("✗ {}", said(&e));
                        let _ = shell.send("view.ask", json!({ "ext": ext, "ask": { "op": "notify", "text": text } }));
                    }
                }));
            }
            let s = core.shared.lock().expect("shared");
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
            let caller = if d["caller"].is_object() { d["caller"].clone() } else { json!({ "kind": "menu" }) };
            core.run_action(&id, d["input"].clone(), caller, reply_to(call));
        });
        let core = self.clone();
        ch.handle("orrery.quit", move |_| {
            core.shared.lock().expect("shared").quit = true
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
                return call.reply(Err("This Orrery keeps no log file: the desktop app has one".to_owned()));
            };
            call.reply(
                crate::fsops::open_with_os(&path, false)
                    .map(|()| json!({ "path": path.display().to_string() }))
                    .map_err(|e| format!("The log did not open ({e}): open {} by hand", path.display())),
            );
        });
        crate::layout::serve(self);
        crate::views::serve(self);
        crate::machines::serve(self);
        crate::surfaces::serve(self);
        crate::saved::serve(self);
        crate::sessions::serve(self);
        crate::fsops::serve(self);
        crate::notify::serve(self);
        crate::enabled::serve(self);
        crate::menus::serve(self);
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
    /// the focused agent runs on. JSX views (`orrery.view`) and Rust views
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
        let focus = self.shared.lock().expect("shared").focus.clone();
        if t != "view.call"
            && !o.contains_key("cwd")
            && let Some(cwd) = focus.get("cwd").cloned()
        {
            o.insert("cwd".into(), cwd);
        }
        // The node of the machine the focused agent runs on (decision 0143).
        let mut node = match focus["machine"].as_str() {
            Some(m) if m != crate::machines::LOCAL => crate::machines::node(m),
            _ => self.node(),
        };
        if t == "view.unwatch" {
            // To the node that holds the watch, whatever is focused now. A watch whose node went away (replaced
            // after an update, a lost link) ended with it: answered here, not an error.
            let id = request["watch"].as_str().unwrap_or_default();
            match self.shared.lock().expect("shared").watches.release(id, key) {
                Some(holder) => node = Some(holder),
                None => return reply(Ok(json!({}))),
            }
        }
        let holder = node.clone();
        let shared = Arc::clone(&self.shared);
        let key = key.to_owned();
        let core = self.clone();
        let (ext, surface, kind) = (ext.to_owned(), surface.to_owned(), t.to_owned());
        let path = request["path"].as_str().map(|p| match request["cwd"].as_str() {
            Some(cwd) if !std::path::Path::new(p).is_absolute() => std::path::Path::new(cwd).join(p),
            _ => PathBuf::from(p),
        });
        self.forward_to(node, reply, request, move |reply| match reply {
            Ok(value) => {
                if let (Some(watch), Some(holder)) = (value["watch"].as_str(), holder) {
                    shared.lock().expect("shared").watches.hold(watch, &key, holder);
                }
                Ok(value)
            }
            Err(r) if r.get("refused").is_some() => {
                // Refused only because no running session's folder holds the path: said in the person's words,
                // and marked `outside`, so the shell tries the view again once a session starts there.
                let refused = match &path {
                    Some(p) if core.manifest_of(&ext).is_ok_and(|m| outside_workspaces(&m, &surface, &kind, p)) => {
                        outside_refusal(p)
                    }
                    _ => r["refused"].clone(),
                };
                shared
                    .lock()
                    .expect("shared")
                    .refused
                    .push((key.clone(), refused.clone()));
                Err(json!({ "refused": refused }))
            }
            Err(r) => Err(r),
        });
    }

    /// A view's `@getorrery/app` call (`{ op, … }`): state, commands, tabs,
    /// shared values, notices.
    pub(crate) fn view_app(&self, k: &str, e: &str, d: Value, reply: Reply) {
        let shell = &self.shell;
        match d["op"].as_str().unwrap_or_default() {
            // A view publishes a menu, or runs an item added to it (decision 0190 §5).
            "menu" => crate::menus::view_menu(self, e, &d, reply),
            "state" => {
                // The extension's own part, in this answer only: the `app.state` broadcast is the same for every view.
                let settings = settings(e);
                let s = self.shared.lock().expect("shared");
                let mut state = app_state(&s);
                state["settings"] = settings;
                state["shared"] = s
                    .kv
                    .iter()
                    .filter(|((ext, _), _)| ext == e)
                    .map(|((_, name), v)| (name.clone(), v.clone()))
                    .collect::<serde_json::Map<_, _>>()
                    .into();
                reply(Ok(state));
            }
            // The shell carries them out and answers (`orrery.answer`); a link only once its extension may and its scheme is one that opens.
            op @ ("run" | "openTab" | "openUrl") => {
                if op == "openUrl" {
                    let checked = self
                        .manifest_of(e)
                        .and_then(|m| open_url_check(&m, d["url"].as_str().unwrap_or_default()));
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
                            orrery_policy::view::check_run(&m, name).map_err(|r| refusal(r.why, r.fix))
                        });
                        if let Err(why) = checked {
                            return reply(Err(why));
                        }
                    }
                    let caller = json!({ "kind": "extension", "ext": e });
                    return self.run_action(name, d["input"].clone(), caller, reply);
                }
                let consent = op == "run"
                    && run_needs_consent(&self.shared.lock().expect("shared").commands, e, name);
                if consent {
                    let checked = self.manifest_of(e).and_then(|m| {
                        orrery_policy::view::check_run(&m, name).map_err(|r| {
                            json!({ "refused": { "why": r.why, "fix": r.fix } }).to_string()
                        })
                    });
                    if let Err(why) = checked {
                        return reply(Err(why));
                    }
                }
                let mut s = self.shared.lock().expect("shared");
                s.next_ask += 1;
                let id = format!("ask-{}", s.next_ask);
                s.asks.insert(id.clone(), reply);
                drop(s);
                let _ = shell.send(
                    "view.ask",
                    json!({ "key": k, "ext": e, "ask": d, "id": id }),
                );
            }
            // Decision 0184: the desktop's shell opens, moves and closes panes; the caller only reaches its own kinds.
            "tabs" => {
                let (desktop, desk) = {
                    let s = self.shared.lock().expect("shared");
                    (s.desktop, s.desk.clone())
                };
                if !desktop {
                    return reply(Err(refusal(
                        "panes are the desktop app's".to_owned(),
                        "here, open the view as a tab with openTab".to_owned(),
                    )));
                }
                let ask = d["ask"].as_str().unwrap_or_default().to_owned();
                let args = d["args"].clone();
                if let Err(why) = self.manifest_of(e).and_then(|m| tabs_check(&m, e, k, &ask, &args, &desk)) {
                    return reply(Err(why));
                }
                let mut s = self.shared.lock().expect("shared");
                s.next_ask += 1;
                let id = format!("ask-{}", s.next_ask);
                s.asks.insert(id.clone(), reply);
                drop(s);
                let _ = shell.send(
                    "view.ask",
                    json!({ "key": k, "ext": e, "ask": "tabs", "id": id, "what": ask, "args": args }),
                );
            }
            "command" | "notify" => {
                if d["op"] == "command"
                    && let Err(r) = self.declare(k, e, d["name"].as_str().unwrap_or_default(), &d["action"])
                {
                    // Said in the view's block, as a refused machine call is.
                    self.shared.lock().expect("shared").refused.push((k.to_owned(), r.clone()));
                    return reply(Err(json!({ "refused": r }).to_string()));
                }
                let _ = shell.send("view.ask", json!({ "key": k, "ext": e, "ask": d }));
                reply(Ok(Value::Null));
            }
            // A described command's handler answered (`{ call, ok, value | error | refused }`): to its caller.
            "answer" => {
                let id = d["call"].as_str().unwrap_or_default();
                let mut s = self.shared.lock().expect("shared");
                // Only the view the call went to answers it.
                let mine = s.calls.get(id).is_some_and(|c| c.key.as_deref() == Some(k));
                let call = if mine { s.calls.remove(id) } else { None };
                drop(s);
                let Some(c) = call else {
                    return reply(Err(format!("no call `{id}` waits for this view's answer: it was answered, or 30 s passed")));
                };
                let answer = if d["ok"] == true {
                    let value = d.get("value").cloned().unwrap_or(Value::Null);
                    orrery_policy::view::check_action_result(&c.action, &value)
                        .map(|()| value)
                        .map_err(|e| json!({ "error": e }).to_string())
                } else if d["refused"].is_object() {
                    Err(json!({ "refused": d["refused"] }).to_string())
                } else {
                    let error = d["error"].as_str().unwrap_or("its handler failed");
                    Err(json!({ "error": format!("`{}`: {error}", c.action.id) }).to_string())
                };
                (c.reply)(answer);
                reply(Ok(Value::Null));
            }
            "props" => {
                let s = self.shared.lock().expect("shared");
                reply(Ok(s.props.get(k).cloned().unwrap_or(Value::Null)));
            }
            "shared" => {
                let s = self.shared.lock().expect("shared");
                let name = d["key"].as_str().unwrap_or_default().to_owned();
                reply(Ok(s
                    .kv
                    .get(&(e.to_owned(), name))
                    .cloned()
                    .unwrap_or(Value::Null)));
            }
            "setShared" => {
                let name = d["key"].as_str().unwrap_or_default().to_owned();
                let mut s = self.shared.lock().expect("shared");
                s.kv.insert((e.to_owned(), name.clone()), d["value"].clone());
                // The shell hears it too (`view.shared`): a count a bar shows, like Review's queued comments.
                let _ = shell.send("view.shared", json!({ "ext": e, "key": name, "value": d["value"] }));
                // Every view of the extension hears it.
                let prefix = format!("{e}:");
                for (key, channel) in &s.channels {
                    if key.starts_with(&prefix) {
                        let _ = channel.send("shared", json!({ "key": name, "value": d["value"] }));
                    }
                }
                reply(Ok(Value::Null));
            }
            // The kit's `saveSetting`: the view's own `[extensions.<e>] <key>` only, as its manifest's `[settings]` allows.
            "setSetting" => {
                let (key, value) = (d["key"].as_str().unwrap_or_default(), d["value"].as_str().unwrap_or_default());
                reply(crate::layout::ext_setting(&self.workspace, e, key, value).map(|f| json!({ "file": f.display().to_string() })));
            }
            other => reply(Err(format!("`{other}` is not an @getorrery/app call"))),
        }
    }

    /// A view's `processes()` (decision 0160 §8, §9): refused unless its extension declares
    /// `[requires] read = ["processes"]`; else the node's answer, with the app's and the views' frame
    /// times and the agents on other machines added.
    fn processes(&self, ext: &str, reply: Reply) {
        let manifest = match self.manifest_of(ext) {
            Ok(m) => m,
            Err(why) => return reply(Err(why)),
        };
        if let Err(r) = orrery_policy::view::check_processes(&manifest) {
            return reply(Err(
                json!({ "refused": { "why": r.why, "fix": r.fix } }).to_string()
            ));
        }
        let (views, remote, frame) = {
            let s = self.shared.lock().expect("shared");
            let ms = |k: &str| s.draw_ms.get(k).copied().unwrap_or(0.0);
            let views: Vec<Value> = s
                .views
                .as_array()
                .into_iter()
                .flatten()
                .map(|v| {
                    let key = v["key"].as_str().unwrap_or_default();
                    json!({ "key": key, "ext": v["ext"], "title": v["title"], "frame": ms(key) })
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
            (views, remote, ms("frame"))
        };
        let request = json!({ "t": "node.processes", "app": std::process::id() });
        self.forward_to(self.node(), reply, request, move |r| {
            r.map(|mut v| {
                v["app"]["frame"] = json!(frame);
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
        let s = self.shared.lock().expect("shared");
        let mut out: Vec<ActionInfo> = s
            .manifest_actions
            .iter()
            .map(|(ext, action)| ActionInfo { ext: ext.clone(), action: action.clone(), loaded: false })
            .collect();
        for c in &s.commands {
            let Ok(action) = serde_json::from_value::<ActionDescriptor>(c["action"].clone()) else {
                continue;
            };
            match out.iter_mut().find(|i| i.action.id == action.id) {
                Some(i) => i.loaded = true,
                None => out.push(ActionInfo { ext: c["ext"].as_str().unwrap_or_default().to_owned(), action, loaded: true }),
            }
        }
        out
    }

    /// The described action `id` and its extension.
    fn described(&self, id: &str) -> Option<(String, ActionDescriptor)> {
        self.actions().into_iter().find(|i| i.action.id == id).map(|i| (i.ext, i.action))
    }

    /// Tells this machine's node that this window holds the app's actions (`actions.serve`, decision 0188), with the
    /// node's terminal ids its tabs show: on each new connection, when the tabs change, and every 15 s besides. A node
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
                let sessions = local_terminals(&core.shared.lock().expect("shared").tabs);
                if said.as_ref().is_some_and(|(l, s, at)| *l == link && *s == sessions && at.elapsed() < Duration::from_secs(15)) {
                    continue;
                }
                if node.request(json!({ "t": "actions.serve", "sessions": sessions })).await.is_ok() {
                    said = Some((link, sessions, Instant::now()));
                }
            }
        });
    }

    /// The node's `actions.call` (decision 0188): `orrery command` asking through the node, as an agent. Only exposed
    /// actions are listed, shown or run; a run names a session this window's tabs show. Answered with
    /// `actions.answer`, posted to this machine's node.
    fn answer_call(&self, frame: &Value) {
        let Some(node) = self.node() else { return };
        let call = frame["call"].clone();
        let done: Reply = Box::new(move |r| node.post(&action_answer(call, r)));
        let id = frame["action"].as_str().unwrap_or_default();
        let exposed = || self.actions().into_iter().filter(|i| i.action.exposed);
        match frame["ask"].as_str().unwrap_or_default() {
            "actions.list" => done(Ok(json!({ "actions": exposed().collect::<Vec<_>>() }))),
            "actions.show" => match exposed().find(|i| i.action.id == id) {
                Some(info) => done(Ok(json!(info))),
                None => done(Err(unknown_action(id))),
            },
            "actions.run" => {
                let session = frame["session"].as_str().unwrap_or_default();
                let shown = local_terminals(&self.shared.lock().expect("shared").tabs).iter().any(|t| t == session);
                if !shown {
                    return done(Err(refusal(
                        format!("no session `{session}` in this Orrery window"),
                        "run it from a terminal of a session the window shows (it sets ORRERY_SESSION), or pass `--session <id>` of one".to_owned(),
                    )));
                }
                let caller = json!({ "kind": "agent", "session": session, "node": frame["node"] });
                self.run_action(id, frame["input"].clone(), caller, done);
            }
            ask => done(Err(json!({ "error": format!("this Orrery window does not answer `{ask}`: update Orrery") }).to_string())),
        }
    }

    /// Runs the described action `id` with `input` (`null` reads as no fields) for `caller` (`{ kind, ext?, session?,
    /// node? }`, told to the handler). Refused, with the fix, when no action has that id, or when `caller.kind` is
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
        let mut s = self.shared.lock().expect("shared");
        s.next_call += 1;
        let call = format!("call-{}", s.next_call);
        let key = s
            .commands
            .iter()
            .find(|c| c["name"] == id && c["ext"] == ext.as_str())
            .and_then(|c| c["key"].as_str())
            .map(str::to_owned);
        s.calls.insert(call.clone(), ActionCall { action, ext, input, caller, reply, key: None });
        if let Some(key) = key {
            deliver(&mut s, &call, &key);
        }
        drop(s);
        let shared = Arc::clone(&self.shared);
        self.rt.spawn(async move {
            tokio::time::sleep(ACTION_ANSWER).await;
            let late = shared.lock().expect("shared").calls.remove(&call);
            if let Some(c) = late {
                let what = if c.key.is_none() { "its view did not load" } else { "its view did not answer" };
                let error = format!("`{}` got no answer in 30 s: {what}; look at `{}`'s view, then run it again", c.action.id, c.ext);
                (c.reply)(Err(json!({ "error": error }).to_string()));
            }
        });
    }

    /// A view's `command(name)` or `command(action)` (decision 0186 §2): kept with its descriptor (the code's, else
    /// its manifest's), and the calls waiting for it sent. A wrong descriptor, or one its manifest says otherwise, is
    /// refused (`{ why, fix }`) and nothing is kept.
    fn declare(&self, key: &str, ext: &str, name: &str, given: &Value) -> Result<(), Value> {
        let mut s = self.shared.lock().expect("shared");
        let manifest = s.manifest_actions.iter().find(|(e, a)| e == ext && a.id == name).map(|(_, a)| a.clone());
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
        s.commands.retain(|c| !(c["key"] == key && c["name"] == name));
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
    fn manifest_of(&self, ext: &str) -> Result<orrery_ext_api::ExtensionManifest, String> {
        crate::extensions::with_views(&self.workspace)
            .into_iter()
            .find(|i| i.id == ext)
            .map(|i| i.manifest)
            .ok_or_else(|| {
                json!({ "error": format!("no extension `{ext}` is installed: install it, then ask again") }).to_string()
            })
    }

    /// Sends `request` to the node and answers `call` with the reply, as
    /// `map` sees it. A refusal rejects with the reply as JSON, so TSX reads
    /// `refused.why` and `refused.fix`.
    fn forward(
        &self,
        call: HostCall,
        request: Value,
        map: impl FnOnce(Result<Value, Value>) -> Result<Value, Value> + Send + 'static,
    ) {
        self.forward_to(self.node(), reply_to(call), request, map);
    }

    /// As [`Self::forward`], to `node` (another machine's, or none).
    fn forward_to(
        &self,
        node: Option<Node>,
        reply: Reply,
        request: Value,
        map: impl FnOnce(Result<Value, Value>) -> Result<Value, Value> + Send + 'static,
    ) {
        let Some(node) = node else {
            return reply(Err(
                json!({ "error": "not connected to the node: start it with `orrery node up`, then reopen the app" })
                    .to_string(),
            ));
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
            // Only a fault is a warning (and so an error report): a refusal is the policy answering, a node that
            // is away or older is a state already said once, and the view shows each of them with its fix.
            let answer = map(node.request(request).await).map_err(|r| {
                let kind = failure(&r, older);
                let why = explained(r, kind).to_string();
                match kind {
                    Failure::Unsupported => {}
                    Failure::Refused => ::log::debug!("{area}: {t} refused: {why}"),
                    Failure::Away => crate::log::info(&area, &format!("{t} not sent, the node is away: {why}")),
                    Failure::Older => crate::log::info(&area, &format!("{t} failed on the older node: {why}")),
                    Failure::Fault => crate::log::warn(&area, &format!("{t} failed: {why}")),
                }
                why
            });
            reply(answer);
        });
    }
}

/// Where a view's call is answered: a JSX view's `HostCall`, or a Rust view's
/// waiting thread. A refusal or an error is the reply as JSON.
pub type Reply = Box<dyn FnOnce(Result<Value, String>) + Send>;

fn reply_to(call: HostCall) -> Reply {
    Box::new(move |r| call.reply(r))
}

/// Whether a view of `caller` running `name` reaches another extension's command (`commands`, as views declared
/// them), so its manifest must say `ui = ["run:<name>"]`. Its own extension's commands, the app's (nobody declared
/// them) and `open-file` stay free.
fn run_needs_consent(commands: &[Value], caller: &str, name: &str) -> bool {
    let by = |c: &&Value| c["name"] == name;
    name != "open-file"
        && !commands.iter().filter(by).any(|c| c["ext"] == caller)
        && commands.iter().any(|c| by(&c))
}

/// Whether a view call `t` on `path`, refused by the node, was refused only because no workspace (a running
/// session's folder) holds `path`: with `path` itself a workspace, the extension's `[requires]` would allow it.
/// A refusal for anything else (no `[requires]` entry, `..`, an undeclared surface) is not.
fn outside_workspaces(manifest: &orrery_ext_api::ExtensionManifest, surface: &str, t: &str, path: &std::path::Path) -> bool {
    use orrery_policy::{ViewAccess, ViewCall, check_view_call};
    let access = match t {
        "view.read" | "view.image" | "view.list" | "view.watch" => ViewAccess::Read(path),
        "view.write" => ViewAccess::Write(path),
        _ => return false,
    };
    check_view_call(manifest, &ViewCall { surface, access, workspaces: &[path.to_path_buf()] }).is_ok()
}

/// The refusal [`outside_workspaces`] finds, in the person's words: what holds no file, and what to do.
fn outside_refusal(path: &std::path::Path) -> Value {
    json!({
        "why": format!("no running session's folder holds {}", path.display()),
        "fix": "Start the session that works in this folder, or open the file from a session",
        "outside": true,
    })
}

/// A view's `openUrl(url)`: refused, as the reply's JSON, unless its extension declares `[requires] ui = ["links"]`
/// and `url` is an `http`, `https` or `mailto` address. Any other scheme (`file:`, another app's) would hand the
/// view a way past `[requires] read` and `spawn`.
fn open_url_check(manifest: &orrery_ext_api::ExtensionManifest, url: &str) -> Result<(), String> {
    let refused = |why: String, fix: &str| Err(json!({ "refused": { "why": why, "fix": fix } }).to_string());
    if let Err(r) = orrery_policy::view::check_links(manifest) {
        return refused(r.why, &r.fix);
    }
    let lower = url.to_ascii_lowercase();
    let web = ["http://", "https://"]
        .iter()
        .any(|p| lower.strip_prefix(p).is_some_and(|host| !host.is_empty() && !host.starts_with('/')));
    let mail = lower.strip_prefix("mailto:").is_some_and(|to| !to.is_empty());
    if (web || mail) && !url.chars().any(char::is_control) {
        return Ok(());
    }
    let shown: String = url.chars().filter(|c| !c.is_control()).take(80).collect();
    refused(
        format!("`{}` may not open `{shown}`: only http, https and mailto links open", manifest.name.as_str()),
        "pass an address that starts with https://, http:// or mailto:",
    )
}

/// Sends the described action's call `id` to the view `key`: its handler gets `{ name, input, caller, call }`.
fn deliver(s: &mut Shared, id: &str, key: &str) {
    let Some(c) = s.calls.get_mut(id) else {
        return;
    };
    c.key = Some(key.to_owned());
    if let Some(channel) = s.channels.get(key) {
        let _ = channel.send("command", json!({ "name": c.action.id, "input": c.input, "caller": c.caller, "call": id }));
    }
}

/// A reply's refusal or error in words (`why: fix`, or the error), for a notice.
fn said(e: &str) -> String {
    match serde_json::from_str::<Value>(e) {
        Ok(v) if v["refused"].is_object() => format!(
            "{}: {}",
            v["refused"]["why"].as_str().unwrap_or_default(),
            v["refused"]["fix"].as_str().unwrap_or_default()
        ),
        Ok(v) if v["error"].is_string() => v["error"].as_str().unwrap_or_default().to_owned(),
        _ => e.to_owned(),
    }
}

/// A refusal as a view's call reads it: `{ refused: { why, fix } }`.
fn refusal(why: String, fix: String) -> String {
    json!({ "refused": { "why": why, "fix": fix } }).to_string()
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
        Err(e) => {
            let said: Value = serde_json::from_str(&e).unwrap_or(Value::Null);
            for k in ["refused", "error"] {
                if !said[k].is_null() {
                    answer[k] = said[k].clone();
                }
            }
            if said["refused"].is_null() && said["error"].is_null() {
                answer["error"] = json!(e);
            }
        }
    }
    answer
}

/// The `tabs` op's asks (decision 0184).
const TABS_ASKS: [&str; 9] =
    ["openPane", "openItem", "closePane", "focusPane", "movePane", "closeItem", "showItem", "setPane", "updateItem"];

/// Whether the view `key` of `ext` (its `manifest`) may make the `tabs` call `ask` with `args`: a new pane only of a
/// kind it declares (`args.kind`); any other only on a pane of its own kinds (`args.pane`, looked up in `desk.panes`);
/// `setPane` and `updateItem` only on its own copy. Each refusal says the fix.
fn tabs_check(
    manifest: &orrery_ext_api::ExtensionManifest,
    ext: &str,
    key: &str,
    ask: &str,
    args: &Value,
    desk: &Value,
) -> Result<(), String> {
    if !TABS_ASKS.contains(&ask) {
        return Err(refusal(format!("`{ask}` is not a tabs call"), format!("use one of: {}", TABS_ASKS.join(", "))));
    }
    let declared: Vec<String> = manifest.panes.iter().map(|p| format!("{ext}:{}", p.id)).collect();
    let fix_kinds = || {
        if declared.is_empty() {
            format!("declare a [pane.<id>] in {ext}'s orrery.toml, then open it as `{ext}:<id>`")
        } else {
            format!("use a kind {ext} declares: {}", declared.join(", "))
        }
    };
    if matches!(ask, "openPane" | "openItem") {
        let kind = args["kind"].as_str().unwrap_or_default();
        if !declared.iter().any(|d| d == kind) {
            return Err(refusal(format!("`{ext}` declares no pane kind `{kind}`"), fix_kinds()));
        }
        return Ok(());
    }
    let pane = match &args["pane"] {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let found = desk["panes"].as_array().into_iter().flatten().find(|p| match &p["id"] {
        Value::String(s) => *s == pane,
        other => other.to_string() == pane,
    });
    let Some(found) = found else {
        return Err(refusal(
            format!("no open pane `{pane}`"),
            "pass the id of an open pane of yours (`pane()` names your own)".to_owned(),
        ));
    };
    let kind = found["kind"].as_str().unwrap_or_default();
    if kind.split_once(':').map(|(e, _)| e) != Some(ext) {
        return Err(refusal(format!("pane `{pane}` is `{kind}`, not one of `{ext}`'s"), fix_kinds()));
    }
    if matches!(ask, "setPane" | "updateItem") && !key.ends_with(&format!("@{pane}")) {
        return Err(refusal(
            format!("`{ask}` changes only the caller's own pane, and `{key}` is not pane `{pane}`"),
            format!("call {ask} from pane `{pane}`'s own view"),
        ));
    }
    Ok(())
}

/// What a JSX view's `@getorrery/app` reads (`app.state`, op `state`).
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
    orrery_config::layer::user_dir()
        .and_then(|d| std::fs::read_to_string(d.join("config.toml")).ok())
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        .and_then(|t| t.get("extensions")?.get(ext).cloned())
        .and_then(|v| serde_json::to_value(v).ok())
        .unwrap_or_else(|| json!({}))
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
    fn push(&mut self, bytes: &[u8], seq: u64, now: std::time::Instant) -> Option<Result<(), std::time::Duration>> {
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
        (std::mem::take(&mut self.text), std::mem::take(&mut self.reset))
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
    run_bin(&crate::node::harness_bin(), args)
        .inspect_err(|e| crate::log::warn("host", &format!("`orrery {}` failed: {e}", args.join(" "))))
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
pub(crate) fn run_install(bin: &std::path::Path, id: &str, on_step: &dyn Fn(&str, u32)) -> Result<String, String> {
    use std::io::{BufRead, Read};
    let args = ["install", id, "--yes"];
    let mut command = std::process::Command::new(bin);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let mut child = command
        .spawn()
        .map_err(|e| format!("could not run `{}` ({e}): is Orrery installed?", bin.display()))?;
    // stdout on its own thread, so a full pipe never stalls the child while stderr is read.
    let mut stdout = child.stdout.take().expect("piped");
    let out = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let mut err = Vec::new();
    for line in std::io::BufReader::new(child.stderr.take().expect("piped")).lines().map_while(Result::ok) {
        match step_of(&line) {
            Some((step, n)) => on_step(step, n),
            None => err.push(line),
        }
    }
    let status = child.wait().map_err(|e| format!("`orrery install {id}` failed ({e})"))?;
    let stdout = out.join().unwrap_or_default();
    if status.success() {
        return Ok(stdout);
    }
    let err = err.join("\n").trim().to_owned();
    let err = if err.is_empty() { format!("`orrery {}` failed", args.join(" ")) } else { err };
    crate::log::warn("host", &format!("`orrery {}` failed: {err}", args.join(" ")));
    Err(err)
}

/// `orrery: verifying ./x…` → `("verifying", 2)`; any other line is `None`.
fn step_of(line: &str) -> Option<(&'static str, u32)> {
    let verb = line.strip_prefix("orrery: ")?.split_whitespace().next()?;
    ["downloading", "verifying", "installing"]
        .into_iter()
        .zip(1..)
        .find(|(s, _)| *s == verb)
}

/// The largest image a paste saves, as the old ADE's (`pasted_image.rs`).
pub const PASTE_MAX: usize = 20 << 20;
/// Pasted images older than this go at start and at the next paste.
const PASTE_KEEP: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 60 * 60);
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Where pasted images are kept: `<ORRERY_HOME>/tmp/paste`.
fn paste_dir() -> Option<PathBuf> {
    Some(orrery_config::layer::user_dir()?.join("tmp").join("paste"))
}

/// The clipboard's image saved for a paste, its path; `None` when the clipboard holds no image.
fn paste_image() -> Result<Option<String>, String> {
    let Some(png) = clipboard_png()? else { return Ok(None) };
    let dir = paste_dir().ok_or("No Orrery home was found: set ORRERY_HOME, or HOME / USERPROFILE")?;
    save_pasted(&dir, &png, std::time::SystemTime::now()).map(|p| Some(p.display().to_string()))
}

/// Writes `png` as a new `paste-<ms>-<n>.png` in `dir` (made when missing), after removing the pastes there older
/// than [`PASTE_KEEP`].
pub fn save_pasted(dir: &std::path::Path, png: &[u8], now: std::time::SystemTime) -> Result<PathBuf, String> {
    if png.len() > PASTE_MAX {
        return Err(format!("The image is {} MB; images up to {} MB can be pasted: save it and drag the file onto the session", png.len() >> 20, PASTE_MAX >> 20));
    }
    if !png.starts_with(PNG_MAGIC) {
        return Err("The clipboard's image is not a PNG: copy it again from the Snipping Tool or a browser, or save it and drag the file onto the session".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{} could not be made ({e}): check that the folder can be written", dir.display()))?;
    prune_pasted(dir, now);
    let ms = now.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    for n in 0..100 {
        let path = dir.join(format!("paste-{ms}-{n}.png"));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                use std::io::Write as _;
                return f.write_all(png).map(|()| path.clone()).map_err(|e| format!("{} was not written ({e}): check the disk has room", path.display()));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{} was not written ({e}): check that the folder can be written", path.display())),
        }
    }
    Err("Too many pastes this millisecond: paste again".into())
}

/// Removes the pastes in `dir` older than [`PASTE_KEEP`]; best effort (a file still open stays until the next).
pub fn prune_pasted(dir: &std::path::Path, now: std::time::SystemTime) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let ours = e.file_name().to_str().is_some_and(|n| n.starts_with("paste-") && n.ends_with(".png"));
        let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > PASTE_KEEP));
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
                DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW},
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
        OpenClipboard(None).map_err(|_| "Another app has the clipboard open: paste again".to_owned())?;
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

/// A window's mouse event on a terminal, as its program reads it: the terminal client's encoder
/// (`tui::mouse_report`) on `{ kind, button, col, row, shift, alt, ctrl, sgr, motion }`, the cell counted from 0.
/// `kind`: `down`, `up`, `drag`, `move`, `wheelUp`, `wheelDown`, `wheelLeft` or `wheelRight`. `None`: nothing to send
/// (a move the program did not ask for, or an event it cannot read).
pub fn mouse_text(d: &Value) -> Option<String> {
    use crossterm::event::{KeyModifiers as K, MouseButton as B, MouseEvent, MouseEventKind as M};
    let button = match d["button"].as_str() {
        Some("right") => B::Right,
        Some("middle") => B::Middle,
        _ => B::Left,
    };
    let kind = match d["kind"].as_str()? {
        "down" => M::Down(button),
        "up" => M::Up(button),
        "drag" => M::Drag(button),
        "move" => M::Moved,
        "wheelUp" => M::ScrollUp,
        "wheelDown" => M::ScrollDown,
        "wheelLeft" => M::ScrollLeft,
        "wheelRight" => M::ScrollRight,
        _ => return None,
    };
    let mut modifiers = K::NONE;
    for (key, m) in [("shift", K::SHIFT), ("alt", K::ALT), ("ctrl", K::CONTROL)] {
        if d[key] == true {
            modifiers |= m;
        }
    }
    let n = |k: &str| u16::try_from(d[k].as_u64().unwrap_or(0)).unwrap_or(u16::MAX);
    let at = MouseEvent { kind, column: n("col"), row: n("row"), modifiers };
    let b = AgentBox {
        w: u16::MAX,
        h: u16::MAX,
        mouse: true,
        sgr: d["sgr"] == true,
        motion: u8::try_from(d["motion"].as_u64().unwrap_or(0)).unwrap_or(0),
        ..AgentBox::default()
    };
    crate::tui::mouse_report(&at, b)
}

#[cfg(test)]
mod tests {
    use super::{
        OUT_FRAME, Outbox, PASTE_MAX, mouse_text, open_url_check, outside_refusal, outside_workspaces, run_needs_consent,
        save_pasted, step_of, utf8_prefix,
    };
    use super::{Arc, Core, Mutex, Reply, Value};

    /// The refusal a reply carries.
    fn refusal_of(r: Result<Value, String>) -> Value {
        serde_json::from_str::<Value>(&r.expect_err("refused")).expect("JSON")["refused"].clone()
    }

    #[test]
    fn an_install_step_line_is_progress_and_any_other_line_is_the_error() {
        assert_eq!(step_of("orrery: downloading jira…"), Some(("downloading", 1)));
        assert_eq!(step_of("orrery: verifying ./x…"), Some(("verifying", 2)));
        assert_eq!(step_of("orrery: installing jira…"), Some(("installing", 3)));
        assert_eq!(step_of("orrery: could not fetch the index"), None);
        assert_eq!(step_of("error: verifying failed"), None);
    }

    /// A watch that is not held any more (its node was replaced after an update, or it never was): stopping it is
    /// answered here, with no node and no error. Before, the new node refused it ("`files` holds no watch `w-6`")
    /// and that went out as an error report.
    #[test]
    fn stopping_a_watch_its_node_took_away_is_no_error() {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        let (tx, rx) = std::sync::mpsc::channel();
        let reply: Reply = Box::new(move |r| tx.send(r).unwrap());
        core.view_request("files:tree", "files", "tree", json!({ "t": "view.unwatch", "watch": "w-6" }), reply);
        assert_eq!(rx.try_recv().unwrap(), Ok(json!({})), "answered at once, though no node is connected");
    }

    #[test]
    fn only_another_extensions_command_asks_for_the_run_entry() {
        let commands = [
            serde_json::json!({ "key": "review:panel", "ext": "review", "name": "review.comment" }),
            serde_json::json!({ "key": "files:tree", "ext": "files", "name": "open-file" }),
        ];
        assert!(run_needs_consent(&commands, "changes", "review.comment"), "another extension's");
        assert!(!run_needs_consent(&commands, "review", "review.comment"), "its own");
        assert!(!run_needs_consent(&commands, "changes", "open-file"), "open-file is exempt");
        assert!(!run_needs_consent(&commands, "changes", "new-agent"), "the app's own");
        assert!(!run_needs_consent(&commands, "changes", "nobody.declared"), "the shell answers not a command");
    }

    fn manifest(requires: &str) -> orrery_ext_api::ExtensionManifest {
        orrery_ext_api::ExtensionManifest::from_toml_str(
            &format!(
                "[extension]\napi = \"orrery-ext/2\"\nid = \"docs\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.panel]\nentry = \"views/panel.tsx\"\n\n[requires]\n{requires}\n"
            ),
            "orrery.toml",
        )
        .expect("a manifest")
    }

    fn refused(r: Result<(), String>) -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(&r.unwrap_err()).expect("JSON")["refused"].clone()
    }

    /// A core whose installed extension `review` describes `review.comment` in its manifest (as `rescan` fills it),
    /// and a reply that keeps what it got.
    type Got = Arc<Mutex<Vec<Result<Value, String>>>>;

    fn with_action() -> (tokio::runtime::Runtime, Core, Got) {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        let m = orrery_ext_api::ExtensionManifest::from_toml_str(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"review\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\
             [action.comment]\ntitle = \"Comment\"\ndescription = \"Adds a comment.\"\n\
             [action.comment.input]\npath = \"string\"\nline = \"number\"\n[action.comment.returns]\nid = \"string\"\n",
            "orrery.toml",
        )
        .expect("a manifest");
        core.shared.lock().unwrap().manifest_actions = m.described.iter().map(|a| ("review".to_owned(), a.clone())).collect();
        (rt, core, Arc::default())
    }

    fn keep(got: &Got) -> Reply {
        let got = Arc::clone(got);
        Box::new(move |r| got.lock().unwrap().push(r))
    }

    #[test]
    fn a_manifests_action_is_listed_before_its_view_and_a_call_waits_for_it() {
        let (_rt, core, got) = with_action();
        let listed = core.actions();
        assert_eq!((listed.len(), listed[0].action.id.as_str(), listed[0].loaded), (1, "review.comment", false));
        // Called before the view declared it: it waits, then reaches the view that does.
        core.run_action("review.comment", json!({ "path": "a.rs", "line": 3 }), json!({ "kind": "menu" }), keep(&got));
        assert!(got.lock().unwrap().is_empty(), "nothing answered yet");
        core.view_app("review:panel", "review", json!({ "op": "command", "name": "review.comment" }), keep(&got));
        assert!(core.actions()[0].loaded);
        assert_eq!(got.lock().unwrap().pop(), Some(Ok(Value::Null)), "the declaration answered");
        // Another view cannot answer it; its own view's answer reaches the caller, checked against `returns`.
        core.view_app("other:panel", "other", json!({ "op": "answer", "call": "call-1", "ok": true, "value": { "id": "c1" } }), keep(&got));
        assert!(got.lock().unwrap().pop().unwrap().is_err());
        core.view_app("review:panel", "review", json!({ "op": "answer", "call": "call-1", "ok": true, "value": { "id": "c1" } }), keep(&got));
        let answers = std::mem::take(&mut *got.lock().unwrap());
        assert_eq!(answers, vec![Ok(json!({ "id": "c1" })), Ok(Value::Null)]);
        // A result that does not fit `returns` is an error naming the field.
        core.run_action("review.comment", json!({ "path": "a.rs", "line": 3 }), json!({ "kind": "menu" }), keep(&got));
        core.view_app("review:panel", "review", json!({ "op": "answer", "call": "call-2", "ok": true, "value": { "id": 7 } }), keep(&got));
        let first = got.lock().unwrap().remove(0).unwrap_err();
        assert!(first.contains("`id` wants a string"), "{first}");
    }

    #[test]
    fn a_call_is_refused_for_its_input_exposure_or_name_with_the_fix() {
        let (_rt, core, got) = with_action();
        core.run_action("review.comment", json!({ "path": "a.rs", "line": "3" }), json!({ "kind": "menu" }), keep(&got));
        core.run_action("review.comment", json!({ "path": "a.rs", "line": 3 }), json!({ "kind": "agent" }), keep(&got));
        core.run_action("review.nope", Value::Null, json!({ "kind": "agent" }), keep(&got));
        let why: Vec<Value> = got.lock().unwrap().drain(..).map(refusal_of).collect();
        assert_eq!(why[0]["why"], "`review.comment`: its input `line` wants a number, not a string");
        // Not exposed, to an agent: the same words as no such action (decision 0188 §4).
        assert_eq!(why[1], why[2].to_string().replace("review.nope", "review.comment").parse::<Value>().unwrap());
        assert!(why[2]["why"].as_str().unwrap().contains("no action `review.nope`"));
        assert!(core.shared.lock().unwrap().calls.is_empty(), "a refused call runs nothing");
    }

    /// `orrery command`'s asks (decision 0188), relayed by a real node table to this core over the node wire, as
    /// `POST /control` would ask it, with no window drawn: only the exposed action is listed, shown and run, for a
    /// session the tabs show; the rest is refused with the fix.
    #[test]
    fn orrery_command_reaches_the_app_through_the_node() {
        use serde_json::json;
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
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
            let mut s = core.shared.lock().unwrap();
            s.manifest_actions = m.described.iter().map(|a| ("notes".to_owned(), a.clone())).collect();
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
                orrery_transport::listener::channel::serve_node_only(&served, Box::pin(inbound), &out).await;
            });
            let node = crate::node::Node::lines(app_r, app_w, core.listener()).await.unwrap();
            *core.node.lock().unwrap() = Some(node);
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
            assert!(std::time::Instant::now() < deadline, "the window never served them: {r:?}");
            std::thread::sleep(std::time::Duration::from_millis(100));
        };
        let ids: Vec<&str> = list["actions"].as_array().unwrap().iter().filter_map(|a| a["action"]["id"].as_str()).collect();
        assert_eq!(ids, ["notes.note"], "the unexposed one is not listed");
        let shown = ask(json!({ "t": "actions.show", "id": "s1", "action": "notes.note" }));
        assert_eq!(shown.value.unwrap()["action"]["input"]["text"]["type"], "string");
        let why = |r: orrery_transport::reply::Reply| r.refused.expect("refused");
        let hidden = why(ask(json!({ "t": "actions.show", "id": "s2", "action": "notes.wipe" })));
        assert!(hidden.why.contains("no action `notes.wipe`"), "{hidden:?}");
        let run = |id: &str, input: Value, session: &str| {
            json!({ "t": "actions.run", "id": "r", "action": id, "input": input, "session": session, "node": "n1" })
        };
        assert_eq!(why(ask(run("notes.wipe", json!({}), "t-01"))).why, hidden.why, "not exposed reads as unknown");
        let stranger = why(ask(run("notes.note", json!({ "text": "hi" }), "t-99")));
        assert!(stranger.why.contains("no session `t-99`") && stranger.fix.contains("--session"), "{stranger:?}");
        let other = why(ask(run("notes.note", json!({ "text": "hi" }), "box/t-01")));
        assert!(other.why.contains("no session"), "another machine's terminal is not this node's: {other:?}");
        let bad = why(ask(run("notes.note", json!({ "text": 3 }), "t-01")));
        assert!(bad.why.contains("`text` wants a string"), "{bad:?}");
        // A good call reaches the view that declared it, as an agent of the session; its answer comes back.
        let got: Got = Arc::default();
        core.view_app("notes:panel", "notes", json!({ "op": "command", "name": "notes.note" }), keep(&got));
        let t = Arc::clone(&table);
        let running = rt.spawn(async move { t.node_request(&run("notes.note", json!({ "text": "hi" }), "t-01")).await });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let caller = loop {
            if let Some(c) = core.shared.lock().unwrap().calls.get("call-1") {
                break c.caller.clone();
            }
            assert!(std::time::Instant::now() < deadline, "the call never reached the app");
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        assert_eq!(caller, json!({ "kind": "agent", "session": "t-01", "node": "n1" }));
        core.view_app("notes:panel", "notes", json!({ "op": "answer", "call": "call-1", "ok": true, "value": { "id": "n1" } }), keep(&got));
        let done = rt.block_on(running).unwrap().expect("answered");
        assert_eq!((done.ok, done.value), (true, Some(json!({ "id": "n1" }))));
    }

    #[test]
    fn the_answer_to_the_node_keeps_a_refusal_or_an_error() {
        use super::action_answer;
        use serde_json::json;
        let refused = action_answer(json!("a1"), Err(json!({ "refused": { "why": "w", "fix": "f" } }).to_string()));
        assert_eq!(refused, json!({ "t": "actions.answer", "call": "a1", "ok": false, "refused": { "why": "w", "fix": "f" } }));
        let plain = action_answer(json!("a2"), Err("it broke".into()));
        assert_eq!(plain["error"], "it broke");
        assert_eq!(action_answer(json!("a3"), Ok(json!(1)))["value"], 1);
    }

    #[test]
    fn a_code_descriptor_must_agree_with_the_manifests() {
        let (_rt, core, got) = with_action();
        let differs = json!({ "op": "command", "name": "review.comment", "action": { "title": "Other", "description": "Adds a comment.", "input": { "path": "string", "line": "number" }, "returns": { "id": "string" } } });
        core.view_app("review:panel", "review", differs, keep(&got));
        let why = refusal_of(got.lock().unwrap().pop().unwrap())["why"].clone();
        assert!(why.as_str().unwrap().contains("orrery.toml says `title = \"Comment\"`, the code says `title = \"Other\"`"), "{why}");
        assert!(!core.actions()[0].loaded, "nothing kept");
        // Described in code only: listed once declared, with its own descriptor.
        let own = json!({ "op": "command", "name": "review.clear", "action": { "title": "Clear", "description": "Clears the comments.", "exposed": true } });
        core.view_app("review:panel", "review", own, keep(&got));
        let clear = core.actions().into_iter().find(|i| i.action.id == "review.clear").expect("listed");
        assert!(clear.loaded && clear.action.exposed);
    }

    /// `docs` with one pane kind, `docs:editor`.
    fn with_pane() -> orrery_ext_api::ExtensionManifest {
        orrery_ext_api::ExtensionManifest::from_toml_str(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"docs\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[pane.editor]\nentry = \"panes/editor.tsx\"\ntitle = \"Docs\"\n",
            "orrery.toml",
        )
        .expect("a manifest")
    }

    #[test]
    fn a_tabs_call_reaches_only_the_callers_own_kinds_and_panes() {
        use super::tabs_check;
        use serde_json::json;
        let m = with_pane();
        let desk = json!({ "panes": [{ "id": "p1", "kind": "docs:editor" }, { "id": "p2", "kind": "files:editor" }] });
        let own = "docs:editor@p1";
        let check = |ask: &str, args: serde_json::Value| tabs_check(&m, "docs", own, ask, &args, &desk);
        // Allowed: its own kind, its own pane, its own copy.
        check("openPane", json!({ "kind": "docs:editor" })).unwrap();
        check("openItem", json!({ "kind": "docs:editor", "item": { "id": "a.md" } })).unwrap();
        check("closePane", json!({ "pane": "p1" })).unwrap();
        check("setPane", json!({ "pane": "p1", "title": "a.md" })).unwrap();
        // Another extension's kind, or one it does not declare: the fix names the kinds it does.
        for kind in ["files:editor", "docs:viewer"] {
            let r = refused(check("openPane", json!({ "kind": kind })));
            assert!(r["fix"].as_str().unwrap().contains("docs:editor"), "{kind}: {r}");
        }
        // Another's pane, or one that is not open.
        let r = refused(check("closePane", json!({ "pane": "p2" })));
        assert!(r["why"].as_str().unwrap().contains("files:editor"), "{r}");
        assert!(refused(check("focusPane", json!({ "pane": "p9" })))["why"].as_str().unwrap().contains("p9"));
        // Its own kind but another copy: setPane and updateItem are the copy's own.
        let other = json!({ "panes": [{ "id": "p3", "kind": "docs:editor" }] });
        assert!(tabs_check(&m, "docs", own, "closePane", &json!({ "pane": "p3" }), &other).is_ok());
        assert!(tabs_check(&m, "docs", own, "updateItem", &json!({ "pane": "p3" }), &other).is_err());
        assert!(refused(check("dropPane", json!({})))["fix"].as_str().unwrap().contains("openItem"));
    }

    #[test]
    fn app_state_carries_the_desk_and_null_without_one() {
        let mut s = super::Shared::default();
        assert!(super::app_state(&s)["desk"].is_null());
        s.desk = serde_json::json!({ "folder": "f1", "tab": "t1", "panes": [] });
        assert_eq!(super::app_state(&s)["desk"]["tab"], "t1");
    }

    #[test]
    fn a_link_opens_only_with_ui_links_and_a_web_or_mail_scheme() {
        let m = manifest("ui = [\"links\"]");
        for ok in ["https://getorrery.dev/docs", "HTTP://localhost:4400", "mailto:team@example.com"] {
            open_url_check(&m, ok).unwrap_or_else(|e| panic!("{ok}: {e}"));
        }
        for bad in ["file:///C:/Windows/system32/calc.exe", "vscode://open", "ms-settings:", "getorrery.dev", "", "https://", "https:///x", "mailto:", "https://a.dev/\nx"] {
            let r = refused(open_url_check(&m, bad));
            assert!(r["why"].as_str().unwrap().contains("only http, https and mailto links open"), "{bad}: {r}");
            assert!(r["fix"].as_str().unwrap().contains("https://"), "{bad}: {r}");
        }
    }

    #[test]
    fn a_link_from_an_extension_without_ui_links_is_refused_with_the_fix() {
        let r = refused(open_url_check(&manifest("read = [\"workspace\"]"), "https://getorrery.dev"));
        assert!(r["why"].as_str().unwrap().contains("asks for no [requires] ui"), "{r}");
        assert!(r["fix"].as_str().unwrap().contains("ui = [\"links\"]"), "{r}");
    }

    #[test]
    fn a_read_refused_only_for_want_of_a_running_sessions_folder_is_told_apart() {
        let file = std::path::Path::new(if cfg!(windows) { "C:/else/a.md" } else { "/else/a.md" });
        let ws = manifest("read = [\"workspace\"]\nwrite = [\"workspace\"]");
        for t in ["view.read", "view.list", "view.watch", "view.image", "view.write"] {
            assert!(outside_workspaces(&ws, "panel", t, file), "{t}");
        }
        // The author's cases: no such entry, an undeclared surface, a path with `..`, a call that is no file's.
        assert!(!outside_workspaces(&manifest("read = [\"processes\"]"), "panel", "view.read", file));
        assert!(!outside_workspaces(&ws, "tree", "view.read", file));
        assert!(!outside_workspaces(&ws, "panel", "view.read", &file.join("..").join("b.md")));
        assert!(!outside_workspaces(&ws, "panel", "view.exec", file));
        let r = outside_refusal(file);
        assert_eq!(r["outside"], true);
        assert!(r["why"].as_str().unwrap().starts_with("no running session's folder holds"), "{r}");
        assert_eq!(r["fix"], "Start the session that works in this folder, or open the file from a session");
    }

    /// A scratch folder of its own under the system's temp folder, removed after.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orrery-paste-test-{name}-{}", std::process::id()));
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
        assert!(a.file_name().unwrap().to_str().unwrap().starts_with("paste-"));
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
        assert!(bmp.contains("not a PNG") && bmp.contains("drag the file"), "{bmp}");
        let huge = [b"\x89PNG\r\n\x1a\n".as_slice(), &vec![0; PASTE_MAX]].concat();
        let big = save_pasted(&dir, &huge, std::time::SystemTime::now()).unwrap_err();
        assert!(big.contains("up to 20 MB"), "{big}");
        assert!(!dir.exists(), "nothing written for a refused paste");
    }

    /// The window's events encode as the terminal client's: SGR from cell 1,1; moves only as far as asked.
    #[test]
    fn a_window_mouse_event_is_encoded_as_the_terminal_clients() {
        let ev = |kind: &str, motion: u8| json!({ "kind": kind, "button": "left", "col": 4, "row": 2, "sgr": true, "motion": motion });
        assert_eq!(mouse_text(&ev("down", 0)).as_deref(), Some("\x1b[<0;5;3M"));
        assert_eq!(mouse_text(&ev("up", 0)).as_deref(), Some("\x1b[<0;5;3m"));
        assert_eq!(mouse_text(&ev("wheelDown", 0)).as_deref(), Some("\x1b[<65;5;3M"));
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
    fn push(out: &mut Outbox, bytes: &[u8], seq: u64, now: Instant) -> Option<Result<String, Duration>> {
        out.push(bytes, seq, now).map(|r| r.map(|()| out.take(now).0))
    }

    #[test]
    fn the_first_chunk_goes_at_once_and_the_next_ones_together_within_a_frame() {
        let mut out = Outbox::default();
        let t0 = Instant::now();
        assert_eq!(push(&mut out, b"a", 1, t0), Some(Ok("a".to_owned())));
        // Within the frame: a timer for what is left of it, then held.
        assert_eq!(push(&mut out, b"b\x1b[3", 2, t0 + Duration::from_millis(4)), Some(Err(OUT_FRAME - Duration::from_millis(4))));
        assert_eq!(push(&mut out, b"1mc", 3, t0 + Duration::from_millis(6)), None);
        // The timer: every byte, in order, the escape cut between chunks whole again; the last chunk's number.
        assert_eq!(out.take(t0 + OUT_FRAME), ("b\x1b[31mc".to_owned(), false));
        assert_eq!(out.seq, 3);
        // A frame after the last send: at once again.
        assert_eq!(push(&mut out, b"d", 4, t0 + OUT_FRAME * 2), Some(Ok("d".to_owned())));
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
        assert!(matches!(push(&mut out, b"old \xe2\x82", 2, t0), Some(Err(_))));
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
    fn deliver(sub: &mut Sub, out: &mut Outbox, frames: &[serde_json::Value], mut rng: u64) -> String {
        let mut now = Instant::now();
        let mut got = String::new();
        for frame in frames {
            rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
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
        let want: String = (1..=200u32).map(|i| format!("\x1b[3{}m{i}\u{e9}\u{20ac}\r\n", i % 8)).collect();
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
                assert_eq!(deliver(&mut sub, &mut out, &frames, case), format!("\x1bc{want}"), "{streams} streams, case {case}");
            }
        }
    }

    #[test]
    fn a_v2_stream_cut_anywhere_arrives_whole_and_once() {
        let want: String = (1..=300u32).map(|i| format!("\x1b[3{}m{i}\u{e9}\u{20ac}\r\n", i % 8)).collect();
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
            for take in sub.attached(&json!({ "sub": 3, "seq": 10, "snapshot": b64.encode(snapshot) })) {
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
