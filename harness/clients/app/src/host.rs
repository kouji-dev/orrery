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
    /// `{ colour }`, for the views' `theme()`.
    pub theme: Value,
    pub blocks: Vec<Block>,
    /// The open popup's whole frame (title row included), keyed by its view: drawn last, over the body dimmed.
    pub popup: Option<Block>,
    /// The footer views: a press on one reaches it without taking the keys from the agent.
    pub footers: Vec<String>,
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
    /// The extensions changed (an install): read them again.
    pub rescan: bool,
    /// Refused machine calls, by view key, for its block.
    pub refused: Vec<(String, Value)>,
    /// Answers to a linked view's consent asked again (view key, allowed).
    pub consent: Vec<(String, bool)>,
    /// A view's `run` / `openTab`, waiting for the shell's `orrery.answer`.
    pub asks: HashMap<String, Reply>,
    pub next_ask: u64,
    /// What `openTab(surface, props)` gave each view, by key (`props()`).
    pub props: HashMap<String, Value>,
    /// `view.watch` id -> the view key it belongs to.
    watches: HashMap<String, String>,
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
    /// A UTF-8 sequence cut between two output chunks, per terminal.
    carry: HashMap<String, Vec<u8>>,
}

/// The app's side of every channel.
#[derive(Clone)]
pub struct Core {
    pub rt: tokio::runtime::Handle,
    pub node: Arc<Mutex<Option<Node>>>,
    pub shell: HostChannel,
    pub shared: Arc<Mutex<Shared>>,
    pub workspace: PathBuf,
    /// JSON surfaces, their feeds and rules (decision 0155).
    pub surfaces: Arc<crate::surfaces::Runner>,
    /// What is typed into an agent, with the node it goes to: sent one at a time, in the order typed.
    pub typed: tokio::sync::mpsc::UnboundedSender<(Node, Value)>,
}

impl Core {
    pub fn new(rt: tokio::runtime::Handle, workspace: PathBuf) -> Self {
        // One sender for everything typed. Each input in a task of its own let two keys of a burst pass
        // each other on the way to the node: `echo` reached the agent as `ceo h`.
        let (typed, mut inputs) = tokio::sync::mpsc::unbounded_channel::<(Node, Value)>();
        rt.spawn(async move {
            while let Some((node, request)) = inputs.recv().await {
                let _ = node.request(request).await;
            }
        });
        Self {
            rt,
            node: Arc::default(),
            shell: HostChannel::new(),
            shared: Arc::default(),
            workspace,
            surfaces: Arc::default(),
            typed,
        }
    }

    fn node(&self) -> Option<Node> {
        self.node.lock().expect("node").clone()
    }

    /// What the node sends that is not a reply, routed: terminal frames to the
    /// shell (decoded to text), a watch's changes to the view that holds it.
    pub fn listener(&self) -> Listener {
        let shell = self.shell.clone();
        let shared = Arc::clone(&self.shared);
        let core = self.clone();
        Arc::new(move |frame: Value| {
            let t = frame["t"].as_str().unwrap_or_default().to_owned();
            match t.as_str() {
                "terminal.output" => {
                    let terminal = frame["terminal"].as_str().unwrap_or_default().to_owned();
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(frame["data"].as_str().unwrap_or_default())
                        .unwrap_or_default();
                    let text = {
                        let mut s = shared.lock().expect("shared");
                        let carry = s.carry.entry(terminal.clone()).or_default();
                        carry.extend_from_slice(&bytes);
                        utf8_prefix(carry)
                    };
                    let _ = shell.send(
                        "terminal.output",
                        json!({ "terminal": terminal, "seq": frame["seq"], "text": text }),
                    );
                }
                // `terminal.state` (decision 0151): what the CLI is doing, also after a replay.
                "terminal.exit" | "terminal.state" | "terminal.renamed" | "node.lost" => {
                    // An agent's `working` and `done` are JSON surfaces' `turn.start` and `turn.end`.
                    if t == "terminal.state"
                        && let Some(state) = frame["state"].as_str()
                    {
                        core.surfaces.agent_state(&core, state);
                    }
                    let _ = shell.send(t, frame);
                }
                "view.changed" => {
                    let watch = frame["watch"].as_str().unwrap_or_default();
                    if core.surfaces.changed(watch) {
                        return;
                    }
                    let s = shared.lock().expect("shared");
                    if let Some(channel) = s.watches.get(watch).and_then(|k| s.channels.get(k)) {
                        let _ = channel.send("view.changed", frame.clone());
                    }
                }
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
            core.forward(call, request, |v| v);
        });
        let core = self.clone();
        ch.handle("orrery.input", move |call| {
            let text = call.data()["text"].as_str().unwrap_or_default();
            let request = json!({
                "t": "terminal.input",
                "terminal": call.data()["terminal"],
                "data": base64::engine::general_purpose::STANDARD.encode(text),
            });
            if let Some(node) = core.node() {
                let _ = core.typed.send((node, request));
            }
        });
        let core = self.clone();
        ch.handle("orrery.launchers", move |call| {
            let workspace = core.workspace.clone();
            std::thread::spawn(move || {
                let (list, _) = crate::extensions::scan(&workspace);
                call.resolve(Value::Array(crate::extensions::launchers(
                    &list,
                    &crate::extensions::shipped(),
                )));
            });
        });
        let core = self.clone();
        ch.handle("orrery.extensions", move |call| {
            let (list, broken) = crate::extensions::scan(&core.workspace);
            call.resolve(json!({
                "installed": list.iter().map(crate::extensions::describe).collect::<Vec<_>>(),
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
        ch.handle("orrery.install", move |call| {
            let id = call.data()["id"].as_str().unwrap_or_default().to_owned();
            let shared = Arc::clone(&core.shared);
            std::thread::spawn(move || {
                // The consent was the app's dialog (decision 0144 §2): `--yes` is that answer.
                let result = run_harness(&["install", &id, "--yes"]);
                shared.lock().expect("shared").rescan = true;
                call.reply(result.map(|text| json!({ "text": text })));
            });
        });
        // `orrery.remove { id }`: `orrery remove <id>`, asked for on the Add-ons screen.
        let core = self.clone();
        ch.handle("orrery.remove", move |call| {
            let id = call.data()["id"].as_str().unwrap_or_default().to_owned();
            let shared = Arc::clone(&core.shared);
            std::thread::spawn(move || {
                let result = run_harness(&["remove", &id]);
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
            let s = core.shared.lock().expect("shared");
            if let Some(channel) = call.data()["key"].as_str().and_then(|k| s.channels.get(k)) {
                let _ = channel.send("command", call.data().clone());
            }
        });
        let core = self.clone();
        ch.handle("orrery.quit", move |_| {
            core.shared.lock().expect("shared").quit = true
        });
        crate::layout::serve(self);
        crate::views::serve(self);
        crate::machines::serve(self);
        crate::surfaces::serve(self);
        crate::saved::serve(self);
        crate::fsops::serve(self);
        crate::notify::serve(self);
        crate::enabled::serve(self);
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
            "view.write",
            "view.list",
            "view.watch",
            "view.unwatch",
            "view.call",
        ]
        .contains(&t)
        {
            return reply(Err(format!(
                "`{t}` is not a view call: exec, readTextFile, writeTextFile, listDir, watch or call"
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
        let node = match focus["machine"].as_str() {
            Some(m) if m != crate::machines::LOCAL => crate::machines::node(m),
            _ => self.node(),
        };
        let shared = Arc::clone(&self.shared);
        let key = key.to_owned();
        self.forward_to(node, reply, request, move |reply| {
            match &reply {
                Ok(value) => {
                    if let Some(watch) = value["watch"].as_str() {
                        shared
                            .lock()
                            .expect("shared")
                            .watches
                            .insert(watch.to_owned(), key.clone());
                    }
                }
                Err(r) if r.get("refused").is_some() => {
                    shared
                        .lock()
                        .expect("shared")
                        .refused
                        .push((key.clone(), r["refused"].clone()));
                }
                Err(_) => {}
            }
            reply
        });
    }

    /// A view's `@getorrery/app` call (`{ op, … }`): state, commands, tabs,
    /// shared values, notices.
    pub(crate) fn view_app(&self, k: &str, e: &str, d: Value, reply: Reply) {
        let shell = &self.shell;
        match d["op"].as_str().unwrap_or_default() {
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
            // The shell carries them out and answers (`orrery.answer`).
            "run" | "openTab" => {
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
            "command" | "notify" => {
                if d["op"] == "command" {
                    let mut s = self.shared.lock().expect("shared");
                    let one = json!({ "key": k, "ext": e, "name": d["name"] });
                    if !s.commands.contains(&one) {
                        s.commands.push(one);
                    }
                }
                let _ = shell.send("view.ask", json!({ "key": k, "ext": e, "ask": d }));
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
            other => reply(Err(format!("`{other}` is not an @getorrery/app call"))),
        }
    }

    /// A view's `processes()` (decision 0160 §8, §9): refused unless its extension declares
    /// `[requires] read = ["processes"]`; else the node's answer, with the app's and the views' frame
    /// times and the agents on other machines added.
    fn processes(&self, ext: &str, reply: Reply) {
        let Some(manifest) = crate::extensions::with_views(&self.workspace)
            .into_iter()
            .find(|i| i.id == ext)
            .map(|i| i.manifest)
        else {
            return reply(Err(json!({ "error": format!("no extension `{ext}` is installed: install it, then ask again") }).to_string()));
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
        self.rt.spawn(async move {
            reply(map(node.request(request).await).map_err(|r| r.to_string()));
        });
    }
}

/// Where a view's call is answered: a JSX view's `HostCall`, or a Rust view's
/// waiting thread. A refusal or an error is the reply as JSON.
pub type Reply = Box<dyn FnOnce(Result<Value, String>) + Send>;

fn reply_to(call: HostCall) -> Reply {
    Box::new(move |r| call.reply(r))
}

/// What a JSX view's `@getorrery/app` reads (`app.state`, op `state`).
pub(crate) fn app_state(s: &Shared) -> Value {
    json!({
        "focused": s.focus, "tabs": s.tabs, "theme": s.theme,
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

#[cfg(test)]
mod tests {
    use super::utf8_prefix;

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
