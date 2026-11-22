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
#[derive(Default)]
pub struct Shared {
    /// The focused tab, as the shell posted it: `{ terminal, cwd, machine, name }`.
    pub focus: Value,
    /// Every tab, for the views' `tabs()`.
    pub tabs: Value,
    /// `{ colour }`, for the views' `theme()`.
    pub theme: Value,
    pub blocks: Vec<Block>,
    /// The view block keys go to, or the shell.
    pub view_focus: Option<String>,
    pub quit: bool,
    /// Views to load again (the shell's Reload).
    pub reload: Vec<String>,
    /// The extensions changed (an install): read them again.
    pub rescan: bool,
    /// Refused machine calls, by view key, for its block.
    pub refused: Vec<(String, Value)>,
    /// Answers to a linked view's consent asked again (view key, allowed).
    pub consent: Vec<(String, bool)>,
    /// A view's `run` / `openTab`, waiting for the shell's `orrery.answer`.
    pub asks: HashMap<String, HostCall>,
    pub next_ask: u64,
    /// What `openTab(surface, props)` gave each view, by key (`props()`).
    pub props: HashMap<String, Value>,
    /// `view.watch` id -> the view key it belongs to.
    watches: HashMap<String, String>,
    /// `shared(key)`, per extension.
    kv: HashMap<(String, String), Value>,
    /// The views' channels, by key, for frames and broadcasts.
    pub channels: HashMap<String, HostChannel>,
    /// The views as the shell lists them (`views` event, `orrery.views`).
    pub views: Value,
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
}

impl Core {
    pub fn new(rt: tokio::runtime::Handle, workspace: PathBuf) -> Self {
        Self {
            rt,
            node: Arc::default(),
            shell: HostChannel::new(),
            shared: Arc::default(),
            workspace,
            surfaces: Arc::default(),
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
                "terminal.exit" | "terminal.state" | "node.lost" => {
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
            let request = call.data().clone();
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
                core.rt.spawn(async move { node.request(request).await });
            }
        });
        let core = self.clone();
        ch.handle("orrery.launchers", move |call| {
            let workspace = core.workspace.clone();
            std::thread::spawn(move || {
                let (list, _) = crate::extensions::scan(&workspace);
                call.resolve(Value::Array(crate::extensions::launchers(&list)));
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
            core.shared.lock().expect("shared").blocks = blocks;
        });
        let core = self.clone();
        ch.handle("orrery.focus", move |call| {
            let mut s = core.shared.lock().expect("shared");
            s.focus = call.data()["tab"].clone();
            s.tabs = call.data()["tabs"].clone();
            s.theme = call.data()["theme"].clone();
            let state = json!({ "focused": s.focus, "tabs": s.tabs, "theme": s.theme });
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
    }

    /// A view's channel (decision 0143): machine calls with its own ids, and
    /// the app's state and commands.
    pub fn serve_view(&self, channel: &HostChannel, key: &str, ext: &str, surface: &str) {
        let core = self.clone();
        let (k, e, s) = (key.to_owned(), ext.to_owned(), surface.to_owned());
        channel.handle("orrery.view", move |call| {
            let mut request = call.data().clone();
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
                call.reject(format!(
                    "`{t}` is not a view call: exec, readTextFile, writeTextFile, listDir, watch or call"
                ));
                return;
            }
            let Some(o) = request.as_object_mut() else {
                call.reject("a view call is an object");
                return;
            };
            // The host's, never the view's (decision 0143 §2).
            o.insert("ext".into(), json!(e));
            o.insert("surface".into(), json!(s));
            let focus = core.shared.lock().expect("shared").focus.clone();
            if t != "view.call"
                && !o.contains_key("cwd")
                && let Some(cwd) = focus.get("cwd").cloned()
            {
                o.insert("cwd".into(), cwd);
            }
            // The node of the machine the focused agent runs on (decision 0143).
            let node = match focus["machine"].as_str() {
                Some(m) if m != crate::machines::LOCAL => crate::machines::node(m),
                _ => core.node(),
            };
            let shared = Arc::clone(&core.shared);
            let key = k.clone();
            core.forward_to(node, call, request, move |reply| {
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
        });
        let core = self.clone();
        let (k, e) = (key.to_owned(), ext.to_owned());
        channel.handle("orrery.app", move |call| {
            let d = call.data().clone();
            let shell = &core.shell;
            match d["op"].as_str().unwrap_or_default() {
                "state" => {
                    let s = core.shared.lock().expect("shared");
                    call.resolve(json!({ "focused": s.focus, "tabs": s.tabs, "theme": s.theme }));
                }
                // The shell carries them out and answers (`orrery.answer`).
                "run" | "openTab" => {
                    let mut s = core.shared.lock().expect("shared");
                    s.next_ask += 1;
                    let id = format!("ask-{}", s.next_ask);
                    s.asks.insert(id.clone(), call);
                    drop(s);
                    let _ = shell.send(
                        "view.ask",
                        json!({ "key": k, "ext": e, "ask": d, "id": id }),
                    );
                }
                "command" | "notify" => {
                    let _ = shell.send("view.ask", json!({ "key": k, "ext": e, "ask": d }));
                    call.resolve(Value::Null);
                }
                "props" => {
                    let s = core.shared.lock().expect("shared");
                    call.resolve(s.props.get(&k).cloned().unwrap_or(Value::Null));
                }
                "shared" => {
                    let s = core.shared.lock().expect("shared");
                    let name = d["key"].as_str().unwrap_or_default().to_owned();
                    call.resolve(s.kv.get(&(e.clone(), name)).cloned().unwrap_or(Value::Null));
                }
                "setShared" => {
                    let name = d["key"].as_str().unwrap_or_default().to_owned();
                    let mut s = core.shared.lock().expect("shared");
                    s.kv.insert((e.clone(), name.clone()), d["value"].clone());
                    // Every view of the extension hears it.
                    let prefix = format!("{e}:");
                    for (key, channel) in &s.channels {
                        if key.starts_with(&prefix) {
                            let _ =
                                channel.send("shared", json!({ "key": name, "value": d["value"] }));
                        }
                    }
                    call.resolve(Value::Null);
                }
                other => call.reject(format!("`{other}` is not an @getorrery/app call")),
            }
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
        self.forward_to(self.node(), call, request, map);
    }

    /// As [`Self::forward`], to `node` (another machine's, or none).
    fn forward_to(
        &self,
        node: Option<Node>,
        call: HostCall,
        request: Value,
        map: impl FnOnce(Result<Value, Value>) -> Result<Value, Value> + Send + 'static,
    ) {
        let Some(node) = node else {
            call.reject(
                json!({ "error": "not connected to the node: start it with `orrery node up`, then reopen the app" })
                    .to_string(),
            );
            return;
        };
        self.rt.spawn(async move {
            match map(node.request(request).await) {
                Ok(value) => call.resolve(value),
                Err(reply) => call.reject(reply.to_string()),
            }
        });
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
    let bin = crate::node::harness_bin();
    let out = std::process::Command::new(&bin)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| {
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
