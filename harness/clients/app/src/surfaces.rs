//! JSON surfaces in the app (decisions 0124, 0155; plan 53 F6): every
//! installed extension's `[surface.<id>] path`, drawn in a block beside the
//! agent by the same catalog as an Orrery tab, its feeds and rules run here.
//!
//! - **The file** is read and checked as the harness checks it
//!   ([`orrery_mods::load`]): a refusal is drawn in the block, with the fix.
//! - **Feeds** go through the node of the focused tab's machine, as a view's
//!   calls do (decision 0143): a `file` feed is `view.read` (a glob:
//!   `view.list` first), read again when its `view.watch` says it changed; an
//!   `http` feed is `view.fetch`, every `every` seconds. The node checks each
//!   against the extension's `[requires]` (`read`, `net`); a refusal is the
//!   feed's `error`, drawn under the surface with its fix.
//! - **State** (`/state`) is kept per workspace in the same file the
//!   harness keeps it in, so a session and the app share it.
//! - **Rules** (`on`) run here with the harness's limits: the host's events
//!   only, never `prompt.send`, never a tool call's verdict. `feed.updated`
//!   and `file.changed` fire from the feeds; `turn.start` and `turn.end` from
//!   an agent CLI's state (`working`, `done`, decision 0151).
//! - **Presses** resolve against the model here and run the host's events;
//!   `prompt.send` asks the person before it types into the agent (0153).
//!
//! The shell hears `surfaces` (the list, each bound) whenever one changes,
//! and draws them in its own blocks: a JSON surface never takes the keys.
//!
//! # Limits
//!
//! - A feed runs while its surface is open, shown or not (hidden by
//!   `[layout] hidden` still fetches); `surface.close` pauses it.
//! - Feeds follow the focused tab's machine and folder: a new focus reads
//!   again. With no tab, this computer and the app's workspace.
//! - A feed that sends a credential (`${/creds/…}`) is refused by the node
//!   for now; it runs in an Orrery tab.
//! - `/settings` is the person's `config.toml` `[extensions.<id>]` only; a
//!   workspace's own config is not read here.
//! - `/host` holds the focused tab (`session.id`, `session.title`),
//!   `machine` and `cwd`: no git, cost or mode.
//! - `tool.after` never fires: an agent CLI does not say its tool calls.
//! - A press on an action of the extension's own (not a host event) is
//!   refused: it reaches the process in an Orrery tab only.
//! - `after.tool` and `after.message` surfaces are not drawn here; their
//!   rules still run.
//! - State for a remote machine's folder is kept on this computer.

use parking_lot::Mutex;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use orrery_bind::BindCtx;
use orrery_ext_api::RuntimeKind;
use orrery_proto::mods::{Feed, ModFile, RuleEvent};
use serde_json::{Map, Value, json};
use tokio::sync::Notify;

use crate::{host::Core, node::Node};

/// How long a change settles before it is read: a writer's burst is one read.
const DEBOUNCE: Duration = Duration::from_millis(200);
/// How often a file feed with no watch (its file is missing) looks again,
/// and how soon a new focus is noticed.
const LOOK: Duration = Duration::from_secs(2);

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// One `[surface.<id>]`, loaded or refused.
struct Mod {
    key: String,
    ext: String,
    id: String,
    file: ModFile,
    /// What it was loaded from: a change starts it again.
    print: String,
    refused: Option<String>,
    title: String,
    /// `(place, order, hidden)` in the app's layout; `None` place: not drawn here.
    layout: Mutex<(Option<String>, usize, bool)>,
    /// `/state`, `/feeds/*`, `/settings`, `/host`.
    model: Mutex<Value>,
    fired: Mutex<HashMap<usize, Instant>>,
    /// Wakes its feeds (`feed.refresh`).
    wake: Notify,
    /// `surface.close`: not drawn, feeds paused.
    closed: AtomicBool,
    tasks: Mutex<Vec<tokio::task::AbortHandle>>,
}

impl Mod {
    fn stop(&self) {
        for t in self.tasks.lock().drain(..) {
            t.abort();
        }
    }
}

/// The app's JSON surfaces, and the watches their file feeds hold.
#[derive(Default)]
pub struct Runner {
    mods: Mutex<Vec<Arc<Mod>>>,
    /// The watches the file feeds hold, each with its node, by feed (`<key>/<feed>`), as the views' are kept.
    watches: Mutex<crate::watches::Watches<Node>>,
    /// Each file feed's wake, by feed.
    feeds: Mutex<HashMap<String, Weak<Notify>>>,
    /// Where state is kept: `ORRERY_HOME` (`~/.orrery`) unless set.
    state_dir: Mutex<Option<PathBuf>>,
}

/// Where a feed reaches: the focused tab's machine and folder.
#[derive(Clone)]
struct Here {
    node: Option<Node>,
    machine: String,
    cwd: String,
    tab: Value,
}

impl Here {
    fn tag(&self) -> String {
        format!("{}\u{0}{}", self.machine, self.cwd)
    }
}

/// The watch a file feed holds: where it was made (a [`Here::tag`]), its id, and the node that holds it.
struct Held<N> {
    tag: String,
    id: String,
    node: N,
}

/// Whether a file feed must watch (and read) again at `tag`: it holds none, it moved, or the node that holds it
/// went away (replaced after an update, decision 0180, or its link lost), so no change would ever come.
fn rewatch<N: crate::watches::Holder>(held: Option<&Held<N>>, tag: &str) -> bool {
    held.is_none_or(|h| h.tag != tag || h.node.gone())
}

fn here(core: &Core) -> Here {
    let tab = core.shared.lock().focus.clone();
    let machine = tab["machine"]
        .as_str()
        .unwrap_or(crate::machines::LOCAL)
        .to_owned();
    let node = if machine == crate::machines::LOCAL {
        core.node.lock().clone()
    } else {
        crate::machines::node(&machine)
    };
    let cwd = tab["cwd"]
        .as_str()
        .map_or_else(|| core.workspace.display().to_string(), str::to_owned);
    Here {
        node,
        machine,
        cwd,
        tab,
    }
}

/// A refusal or a failure as one line: the why and the fix, or the error.
fn explain(e: &crate::node::CallError) -> String {
    use crate::node::CallError;
    match e {
        CallError::Refused { refused, .. } => format!("{}. {}", refused.why, refused.fix),
        CallError::Unsupported(e) | CallError::Away(e) | CallError::Fault { error: e, .. } => {
            e.clone()
        }
    }
}

/// The app's block for a mod's `place`: its own places, the band, footer and
/// inline below; attached places are not drawn here.
fn block_place(place: Option<orrery_proto::Placement>) -> Option<&'static str> {
    use orrery_proto::Placement as P;
    match place {
        None | Some(P::PaneRight) => Some("pane.right"),
        Some(P::PaneLeft) => Some("pane.left"),
        Some(P::Band | P::Footer | P::Inline) => Some("below"),
        _ => None,
    }
}

impl Runner {
    /// Keep state under `dir` instead of the Orrery home (the tests' sandbox).
    pub fn set_state_dir(&self, dir: PathBuf) {
        *self.state_dir.lock() = Some(dir);
    }

    fn state_path(&self, cwd: &str, m: &Mod) -> Option<PathBuf> {
        let dir = self
            .state_dir
            .lock()
            .clone()
            .or_else(orrery_config::layer::user_dir)?;
        Some(orrery_mods::state_file(&dir, Path::new(cwd), &m.ext, &m.id))
    }

    /// Follow the installed extensions as last read ([`Core::installed`]): new or changed surfaces start,
    /// gone or turned-off ones stop, the rest keep running. Answers the list.
    pub fn sync(self: &Arc<Self>, core: &Core) -> Value {
        let exts = core.installed();
        // The person's and the workspace's, less the turned-off ones (which `views` already dropped).
        let list: Vec<_> = exts
            .scanned
            .iter()
            .filter(|i| exts.views.iter().any(|v| v.id == i.id))
            .map(|i| crate::extensions::Installed {
                id: i.id.clone(),
                dir: i.dir.clone(),
                dev: i.dev,
                workspace: i.workspace,
                manifest: i.manifest.clone(),
            })
            .collect();
        self.sync_from(core, &list)
    }

    /// [`Self::sync`] over `list`.
    pub fn sync_from(
        self: &Arc<Self>,
        core: &Core,
        list: &[crate::extensions::Installed],
    ) -> Value {
        let config = crate::layout::AdeConfig::load(&core.workspace).0;
        let limits = orrery_config::Limits::default();
        let at = here(core);
        let mut old = std::mem::take(&mut *self.mods.lock());
        let mut next = Vec::new();
        for ext in list {
            for (id, decl) in &ext.manifest.surfaces {
                let key = format!("{}:{id}", ext.id);
                let loaded = orrery_mods::load(
                    &ext.dir,
                    &ext.id,
                    id,
                    &decl.path,
                    &ext.manifest.runtime,
                    &limits,
                );
                let print = match &loaded {
                    Ok(f) => serde_json::to_string(f).unwrap_or_default(),
                    Err(why) => why.clone(),
                };
                let place = loaded.as_ref().ok().and_then(|f| block_place(f.place));
                let layout = match place {
                    Some(p) => {
                        let (p, order) = config.place(&key, p);
                        (Some(p), order, config.hidden(&key))
                    }
                    None => (None, usize::MAX, false),
                };
                if let Some(pos) = old.iter().position(|m| m.key == key && m.print == print) {
                    let m = old.remove(pos);
                    *m.layout.lock() = layout;
                    next.push(m);
                    continue;
                }
                let (file, refused) = match loaded {
                    Ok(f) => (f, None),
                    // A refused file still lists, drawn where it would be.
                    Err(why) => (ModFile::default(), Some(why)),
                };
                let title = file
                    .title
                    .clone()
                    .unwrap_or_else(|| crate::extensions::title_case(id));
                let layout = if refused.is_some() {
                    (Some("pane.right".to_owned()), usize::MAX, false)
                } else {
                    layout
                };
                let feeds: Map<String, Value> = file
                    .feeds
                    .keys()
                    .map(|k| (k.clone(), orrery_mods::loading()))
                    .collect();
                let m = Arc::new(Mod {
                    key,
                    ext: ext.id.clone(),
                    id: id.clone(),
                    print,
                    refused,
                    title,
                    layout: Mutex::new(layout),
                    model: Mutex::new(json!({
                        "state": Value::Object(file.state.clone()),
                        "feeds": feeds,
                        "settings": crate::host::settings(&ext.id),
                        "host": host_value(&at),
                    })),
                    file,
                    fired: Mutex::default(),
                    wake: Notify::new(),
                    closed: AtomicBool::new(false),
                    tasks: Mutex::default(),
                });
                if let Some(saved) = self
                    .state_path(&at.cwd, &m)
                    .and_then(|p| orrery_mods::saved_state(&p))
                {
                    m.model.lock()["state"] = saved;
                }
                self.start(core, &m);
                next.push(m);
            }
        }
        for gone in old {
            gone.stop();
        }
        *self.mods.lock() = next;
        self.push(core)
    }

    /// Start `m`'s feeds.
    fn start(self: &Arc<Self>, core: &Core, m: &Arc<Mod>) {
        let mut tasks = m.tasks.lock();
        for (fid, feed) in &m.file.feeds {
            let (me, core, mm, fid, feed) = (
                Arc::clone(self),
                core.clone(),
                Arc::clone(m),
                fid.clone(),
                feed.clone(),
            );
            let task = if feed.http.is_some() {
                core.rt.clone().spawn(run_http(me, core, mm, fid, feed))
            } else {
                core.rt.clone().spawn(run_file(me, core, mm, fid, feed))
            };
            tasks.push(task.abort_handle());
        }
    }

    /// The list as the shell draws it: each open surface, bound to its model.
    pub fn list(&self) -> Value {
        let mods = self.mods.lock().clone();
        Value::Array(mods.iter().filter_map(|m| entry(m)).collect())
    }

    /// Tell the shell; answers the list.
    fn push(&self, core: &Core) -> Value {
        let list = self.list();
        let _ = core.shell.send("surfaces", list.clone());
        list
    }

    fn find(&self, key: &str) -> Option<Arc<Mod>> {
        self.mods.lock().iter().find(|m| m.key == key).cloned()
    }

    /// A `view.changed` frame: true when it was one of ours. A watch of a node that went away is not: the new node
    /// numbers its watches from 1 again, and that id may be a view's.
    pub fn changed(&self, watch: &str) -> bool {
        let held = self.watches.lock().views(watch);
        let feeds = self.feeds.lock();
        let mut ours = false;
        for wake in held.iter().filter_map(|f| feeds.get(f)?.upgrade()) {
            wake.notify_one();
            ours = true;
        }
        ours
    }

    /// The node's link is lost: the watches it held go.
    pub fn forget_gone(&self) {
        self.watches.lock().forget_gone();
    }

    /// An agent CLI's state (decision 0151): `working` is `turn.start`,
    /// `done` is `turn.end`, for every mod's rules.
    pub fn agent_state(&self, core: &Core, state: &str) {
        let event = match state {
            "working" => RuleEvent::TurnStart,
            "done" => RuleEvent::TurnEnd,
            _ => return,
        };
        let at = here(core);
        let mods = self.mods.lock().clone();
        for m in &mods {
            m.model.lock()["host"] = host_value(&at);
            self.fire(core, m, event, &json!({}));
        }
        self.push(core);
    }

    /// A press on `key`'s bound action `handle`, with the chosen `value`.
    ///
    /// # Errors
    ///
    /// Not a surface, an action that does not resolve, or a host event that
    /// failed: each with the fix.
    pub fn press(&self, core: &Core, key: &str, handle: &str, value: &Value) -> Result<(), String> {
        let m = self
            .find(key)
            .ok_or_else(|| format!("`{key}` is not a JSON surface: install its extension again"))?;
        let structure = m
            .file
            .create()
            .map(orrery_proto::a2ui::CreateSurface::structure)
            .ok_or("this surface draws nothing to press")?;
        let model = m.model.lock().clone();
        let pressed =
            orrery_bind::action(&structure, &model, handle, value, &BindCtx::new(now_ms()))
                .map_err(|e| e.to_string())?;
        let done = self.host_event(core, &m, &pressed.name, &pressed.context, true);
        self.push(core);
        done
    }

    /// Fire `event` on `m`'s rules that listen to it.
    fn fire(&self, core: &Core, m: &Arc<Mod>, event: RuleEvent, payload: &Value) {
        for (i, rule) in m.file.on.iter().enumerate() {
            if rule.event != event {
                continue;
            }
            if let Some(cool) = rule.cooldown
                && m.fired
                    .lock()
                    .get(&i)
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(cool))
            {
                continue;
            }
            let scope = orrery_mods::scope(&m.model.lock(), payload.clone());
            let Some(actions) = orrery_mods::rule_actions(rule, &scope) else {
                continue;
            };
            m.fired.lock().insert(i, Instant::now());
            for (name, context) in actions {
                if let Err(why) = self.host_event(core, m, &name, &context, false) {
                    notify(
                        core,
                        &m.ext,
                        &format!("✗ a rule of [surface.{}] failed: {why}", m.id),
                    );
                }
            }
        }
    }

    /// One of the host's events (decision 0124 §7), from a rule or a press.
    fn host_event(
        &self,
        core: &Core,
        m: &Arc<Mod>,
        name: &str,
        context: &Value,
        pressed: bool,
    ) -> Result<(), String> {
        let text = || {
            context
                .get("text")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("`{name}` needs `text`"))
        };
        match name {
            "state.set" | "state.inc" | "state.append" => {
                // Kept under the model's lock: two events' writes land in the order of their changes, so
                // the file is the last state (written after the lock, an earlier one could land last).
                let path = self.state_path(&here(core).cwd, m);
                let mut model = m.model.lock();
                orrery_mods::state_event(&mut model, name, context)?;
                if let Some(path) = path
                    && let Err(e) = orrery_mods::keep_state(&path, &model["state"])
                {
                    log::warn!("the state of `{}` was not kept ({e})", m.key);
                }
                Ok(())
            }
            "prompt.stage" => {
                let _ = core
                    .shell
                    .send("surface.stage", json!({ "ext": m.ext, "text": text()? }));
                Ok(())
            }
            // A rule never sends (refused at load); a press asks the person first.
            "prompt.send" if pressed => {
                let _ = core
                    .shell
                    .send("surface.send", json!({ "ext": m.ext, "text": text()? }));
                Ok(())
            }
            "notify" => {
                notify(core, &m.ext, &text()?);
                Ok(())
            }
            "feed.refresh" => {
                m.wake.notify_waiters();
                Ok(())
            }
            "surface.open" | "surface.close" => {
                let target = context.get("id").and_then(Value::as_str).unwrap_or(&m.id);
                let t = self
                    .mods
                    .lock()
                    .iter()
                    .find(|x| {
                        x.ext == m.ext
                            && (x.id == target
                                || x.file.create().is_some_and(|c| c.surface_id == target))
                    })
                    .cloned()
                    .ok_or_else(|| format!("`{}` has no surface `{target}`", m.ext))?;
                t.closed.store(name == "surface.close", Ordering::Relaxed);
                t.wake.notify_waiters();
                Ok(())
            }
            "open" => Err(
                "a JSON surface in the app does not open links yet: copy it from the surface"
                    .into(),
            ),
            other => Err(format!(
                "`{other}` goes to `{}`'s own process, which the app does not reach from a JSON surface: press it in an Orrery tab",
                m.ext
            )),
        }
    }

    /// Put what a feed got at `/feeds/<fid>`, fire `feed.updated` when its
    /// rows changed, and tell the shell.
    fn settle(
        &self,
        core: &Core,
        m: &Arc<Mod>,
        fid: &str,
        feed: &Feed,
        got: Result<Value, String>,
    ) {
        let limits = orrery_config::Limits::default();
        let at = format!("/feeds/{fid}");
        let (before, value) = {
            let mut model = m.model.lock();
            let before = model.pointer(&at).cloned().unwrap_or(Value::Null);
            let value = orrery_mods::feed_value(
                got.and_then(|v| orrery_mods::shape(feed, v, limits.feed_rows)),
                &before,
            );
            let _ = orrery_mods::set_at(&mut model, &at, Some(value.clone()));
            (before, value)
        };
        let rows = |v: &Value| v["rows"].as_array().map_or(0, Vec::len);
        if value["rows"] != before["rows"] && (before["status"] != "loading" || rows(&value) > 0) {
            let added = i64::try_from(rows(&value)).unwrap_or(0)
                - i64::try_from(rows(&before)).unwrap_or(0);
            self.fire(
                core,
                m,
                RuleEvent::FeedUpdated,
                &json!({ "feed": fid, "count": rows(&value), "added": added }),
            );
        }
        self.push(core);
    }
}

/// `/host` in the app.
fn host_value(at: &Here) -> Value {
    json!({
        "session": { "id": at.tab["terminal"], "title": at.tab["name"] },
        "machine": at.machine,
        "cwd": at.cwd,
    })
}

fn notify(core: &Core, ext: &str, text: &str) {
    let _ = core.shell.send(
        "view.ask",
        json!({ "ext": ext, "ask": { "op": "notify", "text": text } }),
    );
}

/// One surface as the shell lists it, or `None` when it is closed or not
/// drawn in the app.
fn entry(m: &Mod) -> Option<Value> {
    if m.closed.load(Ordering::Relaxed) {
        return None;
    }
    let (place, order, hidden) = m.layout.lock().clone();
    let place = place?;
    let model = m.model.lock().clone();
    let mut problems: Vec<String> = model["feeds"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, f)| f["status"] == "error")
        .map(|(id, f)| format!("feed `{id}`: {}", f["error"].as_str().unwrap_or("failed")))
        .collect();
    let node = match m.file.create() {
        Some(c) if m.refused.is_none() => {
            match orrery_bind::bind_checked(&c.structure(), &model, &BindCtx::new(now_ms())) {
                Ok(n) => serde_json::to_value(n).unwrap_or(Value::Null),
                Err(e) => {
                    problems.push(format!("it does not bind: {e}"));
                    Value::Null
                }
            }
        }
        _ => Value::Null,
    };
    Some(json!({
        "key": m.key, "ext": m.ext, "surface": m.id, "title": m.title,
        "place": place, "order": order, "hidden": hidden, "dev": false,
        "kind": "json", "state": "ready",
        "detail": { "node": node, "refused": m.refused, "problems": problems },
    }))
}

/// Ask the node at `at` on `m`'s behalf: `ext` and `surface` are its own.
async fn ask(m: &Mod, at: &Here, mut request: Value) -> Result<Value, String> {
    request["ext"] = json!(m.ext);
    request["surface"] = json!(m.id);
    let node = at
        .node
        .clone()
        .ok_or("not connected to the node: start it with `orrery node up`, then reopen the app")?;
    node.request(request).await.map_err(|r| explain(&r))
}

/// A file feed: read (a glob: listed first), read again when its watch says
/// so, the focus moves, or it is refreshed. Stopped by [`Mod::stop`].
async fn run_file(runner: Arc<Runner>, core: Core, m: Arc<Mod>, fid: String, feed: Feed) {
    let pattern = feed.file.clone().unwrap_or_default();
    let (dir, name) = orrery_mods::split_glob(&pattern);
    let pattern = pattern.replace('\\', "/");
    let glob = name.contains('*');
    let changed = Arc::new(Notify::new());
    let me = format!("{}/{fid}", m.key);
    runner
        .feeds
        .lock()
        .insert(me.clone(), Arc::downgrade(&changed));
    // The watch the node holds for this feed.
    let mut watched: Option<Held<Node>> = None;
    let mut read_for: Option<String> = None;
    let mut last: HashMap<String, String> = HashMap::new();
    let limits = orrery_config::Limits::default();
    loop {
        let at = here(&core);
        let tag = at.tag();
        let again = rewatch(watched.as_ref(), &tag);
        let fresh = read_for.as_deref() != Some(&tag) || again;
        if !m.closed.load(Ordering::Relaxed) && fresh {
            if again {
                // Stopped in the node that holds it, whatever is focused now; a node that went took it with it.
                // shortcut: a feed stopped by a sync (its file changed) leaves its watch held until its node goes;
                // release it in `Mod::stop` if surfaces are ever edited often in one run.
                let held = watched.take().and_then(|old| {
                    let node = runner.watches.lock().release(&old.id, &me)?;
                    Some((old.id, node))
                });
                if let Some((id, node)) = held {
                    let unwatch =
                        json!({ "t": "view.unwatch", "watch": id, "ext": m.ext, "surface": m.id });
                    let _ = node.request(unwatch).await;
                }
                // A glob's folder with its `/`, so `notes/**` in [requires] read covers it; else the file.
                let target = if glob {
                    format!("{}/", if dir.is_empty() { "." } else { &dir })
                } else {
                    pattern.clone()
                };
                // A missing file has no watch: it is looked at again, and its read says why.
                if let Ok(v) = ask(
                    &m,
                    &at,
                    json!({ "t": "view.watch", "path": target, "cwd": at.cwd }),
                )
                .await
                    && let Some(id) = v["watch"].as_str()
                    && let Some(node) = at.node.clone()
                {
                    runner.watches.lock().hold(id, &me, node.clone());
                    watched = Some(Held {
                        tag: tag.clone(),
                        id: id.to_owned(),
                        node,
                    });
                }
            }
            let got = read_files(&m, &at, &pattern, &dir, glob, limits.feed_bytes)
                .await
                .map(|(v, texts)| {
                    if read_for.is_some() {
                        for (f, t) in &texts {
                            if last.get(f) != Some(t) {
                                runner.fire(
                                    &core,
                                    &m,
                                    RuleEvent::FileChanged,
                                    &json!({ "path": f }),
                                );
                            }
                        }
                    }
                    last = texts;
                    v
                });
            read_for = Some(tag);
            runner.settle(&core, &m, &fid, &feed, got);
        }
        tokio::select! {
            () = changed.notified() => {
                tokio::time::sleep(DEBOUNCE).await;
                read_for = None;
            }
            () = m.wake.notified() => read_for = None,
            () = tokio::time::sleep(LOOK) => {}
        }
    }
}

/// The feed's files as one value (a glob: a list of rows), with each file's text.
async fn read_files(
    m: &Mod,
    at: &Here,
    pattern: &str,
    dir: &str,
    glob: bool,
    cap: u64,
) -> Result<(Value, HashMap<String, String>), String> {
    let read = |file: String| async move {
        let v = ask(
            m,
            at,
            json!({ "t": "view.read", "path": file, "cwd": at.cwd }),
        )
        .await?;
        let text = v["text"].as_str().unwrap_or_default().to_owned();
        if text.len() as u64 > cap {
            return Err(format!(
                "`{file}` is {} bytes, over `limits.feedBytes` ({cap}): write less into it",
                text.len()
            ));
        }
        Ok((file, text))
    };
    let mut texts = HashMap::new();
    if !glob {
        let (file, text) = read(pattern.to_owned()).await?;
        let v = orrery_mods::file_value(&file, &text)?;
        texts.insert(file, text);
        return Ok((v, texts));
    }
    let folder = format!("{}/", if dir.is_empty() { "." } else { dir });
    let listed = ask(
        m,
        at,
        json!({ "t": "view.list", "path": folder, "cwd": at.cwd }),
    )
    .await?;
    let (_, name) = orrery_mods::split_glob(pattern);
    let mut rows = Vec::new();
    for e in listed["entries"].as_array().into_iter().flatten() {
        let n = e["name"].as_str().unwrap_or_default();
        if e["dir"] == true || !orrery_mods::wildcard(&name, n) {
            continue;
        }
        let rel = if dir.is_empty() {
            n.to_owned()
        } else {
            format!("{dir}/{n}")
        };
        let (file, text) = read(rel).await?;
        rows.push(orrery_mods::file_value(&file, &text)?);
        texts.insert(file, text);
    }
    Ok((Value::Array(rows), texts))
}

/// An `http` feed: `view.fetch` every `every` seconds, or when refreshed.
/// Stopped by [`Mod::stop`].
async fn run_http(runner: Arc<Runner>, core: Core, m: Arc<Mod>, fid: String, feed: Feed) {
    let limits = orrery_config::Limits::default();
    let Some(h) = feed.http.clone() else { return };
    let every = orrery_mods::every(&feed, &h.url, limits.feed_every_secs);
    loop {
        if !m.closed.load(Ordering::Relaxed) {
            let got = fetch(&m, &here(&core), &h, limits.feed_bytes).await;
            runner.settle(&core, &m, &fid, &feed, got);
        }
        tokio::select! {
            () = tokio::time::sleep(every) => {}
            () = m.wake.notified() => {}
        }
    }
}

/// One GET through the node, its body as JSON.
async fn fetch(
    m: &Mod,
    at: &Here,
    h: &orrery_proto::mods::HttpFeed,
    cap: u64,
) -> Result<Value, String> {
    let settings = m.model.lock()["settings"].clone();
    let url = orrery_mods::place_settings(&h.url, &m.ext, Some(&settings))?;
    let host = orrery_proto::mods::url_host(&url)
        .unwrap_or_default()
        .to_owned();
    let mut headers = h.headers.clone();
    headers
        .entry("accept".to_owned())
        .or_insert_with(|| "application/json".to_owned());
    headers
        .entry("user-agent".to_owned())
        .or_insert_with(|| format!("orrery-mod/{}", m.ext));
    let v = ask(
        m,
        at,
        json!({ "t": "view.fetch", "url": url, "headers": headers }),
    )
    .await?;
    let text = v["text"].as_str().unwrap_or_default();
    if v["truncated"] == true || text.len() as u64 > cap {
        return Err(format!(
            "{host} answered more than `limits.feedBytes` ({cap}): select less (`per_page`)"
        ));
    }
    let status = v["status"].as_u64().unwrap_or(0);
    if status >= 400 {
        return Err(format!(
            "{host} answered {status}: check the URL and its credential"
        ));
    }
    serde_json::from_str(text).map_err(|e| format!("{host} did not answer JSON ({e})"))
}

/// The shell's calls: `orrery.surfaces` (read the extensions again, answer
/// the list) and `orrery.surface.press {key, action, value}`.
pub fn serve(core: &Core) {
    let c = core.clone();
    core.shell.handle("orrery.surfaces", move |call| {
        let (c, runner) = (c.clone(), Arc::clone(&c.surfaces));
        // Scanning reads files: off the UI thread.
        std::thread::spawn(move || call.resolve(runner.sync(&c)));
    });
    let c = core.clone();
    core.shell.handle("orrery.surface.press", move |call| {
        let d = call.data().clone();
        let done = c.surfaces.press(
            &c,
            d["key"].as_str().unwrap_or_default(),
            d["action"].as_str().unwrap_or_default(),
            &d["value"],
        );
        match done {
            Ok(()) => call.resolve(Value::Null),
            Err(why) => call.reject(json!({ "error": why }).to_string()),
        }
    });
}

/// A file a JSON surface is drawn from, bound against its starting model as
/// the app first draws it (`{title, place, node}`); for previews and tests.
///
/// # Errors
///
/// The file is refused, or does not bind: each with the fix.
pub fn preview(dir: &Path, path: &str) -> Result<Value, String> {
    let file = orrery_mods::load(
        dir,
        "preview",
        "surface",
        path,
        &RuntimeKind::Process,
        &orrery_config::Limits::default(),
    )?;
    let feeds: Map<String, Value> = file
        .feeds
        .keys()
        .map(|k| (k.clone(), orrery_mods::loading()))
        .collect();
    let model = json!({ "state": file.state, "feeds": feeds, "settings": {}, "host": {} });
    let mut out = json!({ "title": file.title, "place": file.place, "node": null });
    if let Some(c) = file.create() {
        let node = orrery_bind::bind_checked(&c.structure(), &model, &BindCtx::new(now_ms()))
            .map_err(|e| format!("`{path}` does not bind: {e}"))?;
        out["node"] = serde_json::to_value(node).unwrap_or(Value::Null);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{Held, rewatch};
    use std::{cell::Cell, rc::Rc};

    #[derive(Clone)]
    struct Fake(Rc<Cell<bool>>);
    impl crate::watches::Holder for Fake {
        fn gone(&self) -> bool {
            self.0.get()
        }
    }

    /// Audit 2026-12-17 A4: the feed kept a watch whose node was replaced (same machine, same folder), so no change
    /// ever came again. Its node gone, it watches and reads again.
    #[test]
    fn a_file_feed_watches_again_once_its_node_is_gone() {
        let node = Fake(Rc::new(Cell::new(false)));
        let held = Held {
            tag: "local\0C:/p".to_owned(),
            id: "w-1".to_owned(),
            node: node.clone(),
        };
        assert!(rewatch::<Fake>(None, "local\0C:/p"), "none held");
        assert!(
            !rewatch(Some(&held), "local\0C:/p"),
            "held where it is: kept"
        );
        assert!(rewatch(Some(&held), "box\0/home/me"), "the focus moved");
        node.0.set(true);
        assert!(
            rewatch(Some(&held), "local\0C:/p"),
            "the node went: watched again on the new one"
        );
    }
}
