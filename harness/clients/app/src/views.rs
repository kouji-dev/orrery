//! Extensions' views in the terminal (decisions 0142, 0147): each in an
//! `AppView` of its own (its own QuickJS VM, its own host channel), drawn
//! into the block the shell laid out for it.
//!
//! A linked view (`orrery ext dev`) is read again when a file of its folder
//! changes; a save that does not compile keeps the last good view running and
//! says why in its block. A save that changes its `[requires]` asks the consent
//! again, in its block, before it loads (decision 0147 §4); declining keeps the
//! last good view.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant, SystemTime},
};

use nsh_engine::HostChannel;
use nsh_platform_tui::{AppOptions, AppView, TerminalCapabilities};
use serde_json::{Value, json};

use crate::{
    host::Core,
    layout::AdeConfig,
    wasm_views::{Build, Rebuild, WasmView, is_wasm},
};

/// What a view's block shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Ready,
    /// It never loaded, or its VM stopped: the block says why, with Reload.
    Stopped(String),
    /// A save that did not compile; the last good view still runs.
    Stale(String),
    /// A machine call it did not declare: nothing ran (decision 0143 §3).
    Refused(Value),
    /// A linked view's `[requires]` changed: `{ asks, was }`, waiting for the
    /// person's answer before it loads (the last good view keeps running).
    Consent(Value),
    /// A linked Rust view's crate is being built again (decision 0157 §5);
    /// the last good view keeps running.
    Building,
}

pub struct View {
    pub key: String,
    pub ext: String,
    pub surface: String,
    pub title: String,
    pub place: String,
    /// `[surface.<id>] shows`: `always`, `repository` or `agent` (decision 0164 §6).
    pub shows: &'static str,
    pub order: usize,
    pub dev: bool,
    /// `[layout] hidden` lists it: the shell keeps its block off screen.
    pub hidden: bool,
    dir: PathBuf,
    entry: String,
    pub app: AppView,
    pub channel: HostChannel,
    pub status: Status,
    /// Set by the VM's error callback, read on the UI thread.
    failed: Rc<RefCell<Option<String>>>,
    stamp: Option<SystemTime>,
    loaded: bool,
    /// A bundle of it has run: a failed reload keeps it.
    good: bool,
    /// What the person consented to, as the extensions screen lists it.
    requires: Value,
    /// A linked view's changed `[requires]`, waiting for the person's answer
    /// before it loads; the shell lists it as `consent`.
    asking: Option<Value>,
    /// A Rust view's instance (decision 0157); its block runs `ui/tree.tsx`.
    wasm: Option<WasmView>,
    /// A linked Rust view's crate, built again on save.
    rebuild: Option<Rebuild>,
}

/// Every view of every installed extension.
pub struct Views {
    pub list: Vec<View>,
    caps: TerminalCapabilities,
    last_poll: Instant,
}

impl Views {
    pub fn new(caps: TerminalCapabilities) -> Self {
        Self {
            list: Vec::new(),
            caps,
            last_poll: Instant::now(),
        }
    }

    /// Reads the installed extensions again: new views start, gone ones stop,
    /// the rest keep running.
    pub fn rescan(&mut self, core: &Core, config: &AdeConfig) {
        // Layout mode writes the file while the app runs: read it again.
        let fresh = AdeConfig::load(&core.workspace).ok();
        let config = fresh.as_ref().unwrap_or(config);
        let installed = crate::extensions::with_views(&core.workspace);
        let mut next = Vec::new();
        for ext in &installed {
            let requires = crate::extensions::describe(ext)["requires"].clone();
            for (surface, decl) in &ext.manifest.views {
                let key = format!("{}:{surface}", ext.id);
                let (place, order) = config.place(&key, decl.place.as_str());
                let title = decl
                    .title
                    .clone()
                    .unwrap_or_else(|| crate::extensions::title_case(surface));
                let hidden = config.hidden(&key);
                if let Some(pos) = self.list.iter().position(|v| v.key == key) {
                    let mut view = self.list.remove(pos);
                    (view.place, view.order, view.title, view.hidden, view.shows) =
                        (place, order, title, hidden, decl.shows.as_str());
                    // Installed again (a newer version): it loads again in place, without restarting the app.
                    if view.loaded && (view.dir != ext.dir || view.entry != decl.entry || view.stamp != stamp(&ext.dir, &decl.entry)) {
                        (view.dir, view.entry, view.dev) = (ext.dir.clone(), decl.entry.clone(), ext.dev);
                        view.stamp = stamp(&ext.dir, &decl.entry);
                        view.loaded = false;
                    }
                    next.push(view);
                    continue;
                }
                let channel = HostChannel::new();
                core.serve_view(&channel, &key, &ext.id, surface);
                let mut options = AppOptions::default();
                options.capabilities = self.caps.clone();
                options.host = channel.clone();
                let mut app = AppView::new(options);
                let failed = Rc::new(RefCell::new(None));
                let sink = Rc::clone(&failed);
                app.on_app_error(move |e| *sink.borrow_mut() = Some(e.to_string()));
                next.push(View {
                    key,
                    ext: ext.id.clone(),
                    surface: surface.clone(),
                    title,
                    place,
                    shows: decl.shows.as_str(),
                    order,
                    dev: ext.dev,
                    hidden,
                    dir: ext.dir.clone(),
                    entry: decl.entry.clone(),
                    app,
                    channel,
                    status: Status::Ready,
                    failed,
                    stamp: None,
                    loaded: false,
                    good: false,
                    requires: requires.clone(),
                    asking: None,
                    wasm: None,
                    rebuild: rebuild(ext, decl),
                });
            }
        }
        for mut gone in std::mem::take(&mut self.list) {
            gone.app.stop();
        }
        next.sort_by(|a, b| {
            (a.place.as_str(), a.order, a.key.as_str()).cmp(&(
                b.place.as_str(),
                b.order,
                b.key.as_str(),
            ))
        });
        let mut shared = core.shared.lock().expect("shared");
        // Described actions are known from the manifests, before any view loads (decision 0186 §6).
        shared.manifest_actions = installed
            .iter()
            .flat_map(|i| i.manifest.described.iter().map(|a| (i.id.clone(), a.clone())))
            .collect();
        shared.channels = next
            .iter()
            .map(|v| (v.key.clone(), v.channel.clone()))
            .collect();
        drop(shared);
        self.list = next;
    }

    /// Loads what has not loaded, reloads what was asked for or (linked)
    /// changed on disk, and takes in errors and refusals. True when the list
    /// the shell shows changed.
    pub fn tick(&mut self, core: &Core) -> bool {
        let (reload, refused, consent) = {
            let mut s = core.shared.lock().expect("shared");
            (
                std::mem::take(&mut s.reload),
                std::mem::take(&mut s.refused),
                std::mem::take(&mut s.consent),
            )
        };
        let poll = self.last_poll.elapsed() >= Duration::from_millis(500);
        if poll {
            self.last_poll = Instant::now();
        }
        let mut changed = false;
        for view in &mut self.list {
            let before = view.status.clone();
            // shortcut: a linked folder is polled for its newest change every
            // 500 ms; switch to a file watcher if folders get large.
            let stamp = (poll && view.dev).then(|| view.newest()).flatten();
            let edited = stamp.is_some() && stamp != view.stamp;
            if let Some(&(_, allowed)) = consent.iter().rev().find(|(k, _)| *k == view.key)
                && let Some(asks) = view.asking.take()
            {
                if allowed {
                    // The harness records the consent, as `orrery ext dev` does.
                    view.requires = asks;
                    relink(core, &view.ext, &view.dir);
                    view.load(core);
                } else {
                    view.status = if view.good {
                        Status::Ready
                    } else {
                        Status::Stopped(format!(
                            "{} asks for more than you allowed: edit its [requires] back, or Reload to be asked again",
                            view.key
                        ))
                    };
                }
            } else if !view.loaded || reload.contains(&view.key) || edited {
                view.stamp = stamp.or(view.stamp).or_else(|| view.newest());
                if !view.asks_again() {
                    view.load(core);
                }
            }
            if let Some(status) = view.wasm.as_ref().and_then(WasmView::take_status) {
                view.good |= status == Status::Ready;
                view.status = status;
            }
            if let Some(build) = view.rebuild.as_mut().and_then(Rebuild::tick) {
                view.status = built(build, view.good);
            }
            if let Some(why) = view.failed.borrow_mut().take() {
                view.status = Status::Stopped(why);
            }
            if let Some((_, r)) = refused.iter().rev().find(|(k, _)| *k == view.key) {
                view.status = Status::Refused(r.clone());
            }
            changed |= view.status != before;
        }
        changed
    }

    /// The views as the shell lists them.
    pub fn describe(&self) -> Value {
        Value::Array(
            self.list
                .iter()
                .map(|v| {
                    let (state, detail) = match &v.status {
                        Status::Ready => ("ready", Value::Null),
                        Status::Stopped(why) => ("stopped", json!(why)),
                        Status::Stale(why) => ("stale", json!(why)),
                        Status::Refused(r) => ("refused", r.clone()),
                        Status::Consent(c) => ("consent", c.clone()),
                        Status::Building => ("building", Value::Null),
                    };
                    json!({
                        "key": v.key, "ext": v.ext, "surface": v.surface, "title": v.title,
                        "place": v.place, "shows": v.shows, "dev": v.dev, "hidden": v.hidden, "state": state, "detail": detail,
                    })
                })
                .collect(),
        )
    }
}

impl View {
    /// A linked view whose `[requires]` is no longer what the person allowed:
    /// it waits in its block for the consent (true), nothing loaded.
    fn asks_again(&mut self) -> bool {
        if !self.dev {
            return false;
        }
        let Ok(manifest) =
            orrery_ext_api::ExtensionManifest::from_path(self.dir.join("orrery.toml"))
        else {
            // A manifest that does not load says so when the view loads.
            return false;
        };
        let installed = crate::extensions::Installed {
            id: self.ext.clone(),
            dir: self.dir.clone(),
            dev: true,
            manifest,
        };
        let now = crate::extensions::describe(&installed)["requires"].clone();
        if now == self.requires {
            return false;
        }
        self.status = Status::Consent(json!({ "asks": now, "was": self.requires }));
        self.asking = Some(now);
        true
    }

    fn newest(&self) -> Option<SystemTime> {
        stamp(&self.dir, &self.entry)
    }

    fn load(&mut self, core: &Core) {
        self.loaded = true;
        if is_wasm(&self.entry) && self.wasm.is_some() {
            // The block's drawing keeps running; the instance is loaded again beside the old one.
            if let Some(wasm) = &self.wasm {
                wasm.load(&self.dir.join(&self.entry));
            }
            return;
        }
        match crate::bundles::view(&self.dir, &self.entry) {
            Ok(bundle) if is_wasm(&self.entry) => {
                let wasm = WasmView::new(core, &self.channel, &self.key, &self.ext, &self.surface);
                wasm.load(&self.dir.join(&self.entry));
                self.wasm = Some(wasm);
                if let Err(e) = self.app.load(bundle) {
                    self.status = Status::Stopped(format!("{} could not start: {e}", self.key));
                }
            }
            Ok(bundle) => match self.app.load(bundle) {
                Ok(()) => {
                    self.status = Status::Ready;
                    self.good = true;
                }
                Err(e) => {
                    self.status = Status::Stopped(format!("{} could not start: {e}", self.key))
                }
            },
            // The last good one keeps running (decision 0147 §2).
            Err(why) if self.good => {
                self.status = Status::Stale(why);
            }
            Err(why) => self.status = Status::Stopped(why),
        }
    }
}

/// The shell's answer to a consent asked again (`orrery.consent { key, allow }`).
pub fn serve(core: &Core) {
    let c = core.clone();
    core.shell.handle("orrery.consent", move |call| {
        if let Some(key) = call.data()["key"].as_str() {
            let allow = call.data()["allow"] == true;
            c.shared
                .lock()
                .expect("shared")
                .consent
                .push((key.to_owned(), allow));
        }
        call.resolve(Value::Null);
    });
    // The shell's answer to a view's `run` / `openTab`: `{ id, ok, value }`,
    // or `{ id, ok: false, refused | error }`, read by the bridge as a Result.
    let c = core.clone();
    core.shell.handle("orrery.answer", move |call| {
        let d = call.data().clone();
        let waiting = d["id"]
            .as_str()
            .and_then(|id| c.shared.lock().expect("shared").asks.remove(id));
        if let Some(view) = waiting {
            if d["ok"] == true {
                view(Ok(d.get("value").cloned().unwrap_or(Value::Null)));
            } else {
                let mut reply = d.clone();
                if let Some(o) = reply.as_object_mut() {
                    o.remove("id");
                }
                view(Err(reply.to_string()));
            }
        }
        call.resolve(Value::Null);
    });
    // `openTab(surface, props)`: the view hears its props, and reads them later with `props()`.
    let c = core.clone();
    core.shell.handle("orrery.viewProps", move |call| {
        let Some(key) = call.data()["key"].as_str().map(str::to_owned) else {
            return call.resolve(Value::Null);
        };
        let props = call.data()["props"].clone();
        let mut s = c.shared.lock().expect("shared");
        if let Some(channel) = s.channels.get(&key) {
            let _ = channel.send("tab.props", props.clone());
        }
        s.props.insert(key, props);
        drop(s);
        call.resolve(Value::Null);
    });
}

/// Links `dir` again with `--yes` (the app's consent was the answer), so the
/// node holds the new `[requires]`; a failure is said on the status row.
fn relink(core: &Core, ext: &str, dir: &Path) {
    let (shell, ext, dir) = (
        core.shell.clone(),
        ext.to_owned(),
        dir.display().to_string(),
    );
    std::thread::spawn(move || {
        if let Err(why) = crate::host::run_harness(&["ext", "dev", &dir, "--yes"]) {
            let _ = shell.send(
                "view.ask",
                json!({ "ext": ext, "ask": { "op": "notify", "text": format!("✗ the new consent was not recorded: {why}") } }),
            );
        }
    });
}

/// What a linked view's reload follows: a Rust view's built `.wasm` and
/// manifest (its crate's `target/` is not read), a JSX view's folder.
pub(crate) fn stamp(dir: &Path, entry: &str) -> Option<SystemTime> {
    if !is_wasm(entry) {
        return newest(dir);
    }
    let modified = |p: PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    modified(dir.join(entry)).max(modified(dir.join("orrery.toml")))
}

/// A linked Rust view's crate to build on save, when its `[surface] rust` names one.
pub(crate) fn rebuild(
    ext: &crate::extensions::Installed,
    decl: &orrery_ext_api::manifest::ViewDecl,
) -> Option<Rebuild> {
    let rust = decl.rust.as_ref().filter(|_| ext.dev)?;
    Some(Rebuild::new(&ext.id, &ext.dir.join(rust)))
}

/// The block's status for a build's news; a failure keeps the last good view.
pub fn built(build: Build, good: bool) -> Status {
    match build {
        Build::Building => Status::Building,
        // The `.wasm` changed: the reload on save loads it.
        Build::Built => Status::Ready,
        Build::Failed(why) if good => Status::Stale(why),
        Build::Failed(why) => Status::Stopped(why),
    }
}

/// The newest modification under `dir`, `node_modules` and dot folders aside.
fn newest(dir: &Path) -> Option<SystemTime> {
    let mut best = None;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name == "node_modules" || name.starts_with('.') {
                continue;
            }
            let Ok(meta) = e.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(e.path());
            } else if let Ok(m) = meta.modified() {
                best = best.max(Some(m));
            }
        }
    }
    best
}
