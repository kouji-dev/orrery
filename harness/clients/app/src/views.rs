//! Extensions' views in the terminal (decisions 0142, 0147): each in an
//! `AppView` of its own (its own QuickJS VM, its own host channel), drawn
//! into the block the shell laid out for it.
//!
//! The window's views are the same [`View`], on the window's surface: one list, one [`rescan`], one load, each
//! client's own behaviour named in its [`Rules`].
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
    window::pass::Surface,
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

impl Status {
    /// Its `state` and `detail` in the views list the shell reads (both clients' lists).
    pub(crate) fn listed(&self) -> (&'static str, Value) {
        match self {
            Status::Ready => ("ready", Value::Null),
            Status::Stopped(why) => ("stopped", json!(why)),
            Status::Stale(why) => ("stale", json!(why)),
            Status::Refused(r) => ("refused", r.clone()),
            Status::Consent(c) => ("consent", c.clone()),
            Status::Building => ("building", Value::Null),
        }
    }
}

/// A held view's files after an install (both clients' rescans): `Some(stamp)` when they moved (another folder, entry
/// or build), so it loads again in place; `None` when nothing changed.
pub(crate) fn moved(
    dir: &Path,
    entry: &str,
    was: Option<SystemTime>,
    ext: &crate::extensions::Installed,
    now_entry: &str,
) -> Option<Option<SystemTime>> {
    let now = stamp(&ext.dir, now_entry);
    (dir != ext.dir || entry != now_entry || was != now).then_some(now)
}

/// Tells a view whether it is shown now (`desk.self.shown()`, `orrery_view::shown()`; audit 2026-12-17 P2), when it
/// changed (`told`): kept in its props as `__shown` and sent as `tab.props`, as a pane's `__pane` is, and to its Rust
/// instance, whose `every` waits while it is not shown.
pub(crate) fn tell_shown(
    core: &Core,
    channel: &HostChannel,
    key: &str,
    wasm: Option<&WasmView>,
    told: &mut Option<bool>,
    shown: bool,
) {
    if *told == Some(shown) {
        return;
    }
    *told = Some(shown);
    if let Some(w) = wasm {
        w.set_shown(shown);
    }
    let mut s = core.registry.lock();
    let props = s.props.entry(key.to_owned()).or_insert_with(|| json!({}));
    if !props.is_object() {
        *props = json!({});
    }
    props[SHOWN] = json!(shown);
    let _ = channel.send("tab.props", props.clone());
}

/// The props key [`tell_shown`] keeps.
pub(crate) const SHOWN: &str = "__shown";

/// What differs between the two clients' views, set once per client ([`TERMINAL`], `window::pass::WINDOW`). The list,
/// its rescan and a view's load are the same code for both (audit 2026-12-17 A3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// A linked view whose `[requires]` grew waits in its block for the person's consent before it loads (decision
    /// 0147 §4). The terminal only: the desktop has no consent screen for it yet (its Reload asks the harness).
    pub reask_grown_requires: bool,
    /// A view loads with the desktop's look (`light`, `dark`) in its params, and a Rust view's block loads again with
    /// it, so a theme change (the host asks every view to reload) shows in the view. The window only.
    pub reload_on_theme: bool,
}

/// The terminal's rules.
pub const TERMINAL: Rules = Rules {
    reask_grown_requires: true,
    reload_on_theme: false,
};

#[cfg(test)]
thread_local! {
    /// The rules the last [`rescan`] on this thread ran with: the spec that both clients go through it.
    pub(crate) static RESCANNED_WITH: std::cell::Cell<Option<Rules>> = const { std::cell::Cell::new(None) };
}

/// An extension's view in either client: its own VM on the client's surface (`A`: an `AppView` in the terminal, a
/// child of the window on the desktop).
pub struct View<A> {
    pub key: String,
    pub ext: String,
    pub surface: String,
    pub title: String,
    /// `[surface.<id>] icon`: drawn on its tab and in the pane switcher; unset, the app picks one.
    pub icon: Option<String>,
    pub place: String,
    /// `[surface.<id>] shows`: `always`, `repository` or `agent` (decision 0164 §6).
    pub shows: &'static str,
    /// A sidebar section's height (`"25%"`, `"240px"`; decision 0191 §3): listed by the window only.
    pub height: Option<String>,
    pub order: usize,
    pub dev: bool,
    /// `[layout] hidden` lists it: the shell keeps its block off screen. Listed by the terminal only.
    pub hidden: Option<bool>,
    pub(crate) dir: PathBuf,
    pub(crate) entry: String,
    pub app: A,
    pub channel: HostChannel,
    /// Its launch parameters, without the look: a load adds the one shown now ([`Rules::reload_on_theme`]).
    params: serde_json::Map<String, Value>,
    pub status: Status,
    /// What a linked view's reload on save follows; an installed one's reload after an install.
    pub(crate) stamp: Option<SystemTime>,
    pub(crate) loaded: bool,
    /// A bundle of it has run: a failed reload keeps it.
    pub(crate) good: bool,
    /// What the person consented to, as the extensions screen lists it ([`Rules::reask_grown_requires`]).
    requires: Value,
    /// A linked view's changed `[requires]`, waiting for the person's answer
    /// before it loads; the shell lists it as `consent`.
    asking: Option<Value>,
    /// A Rust view's instance (decision 0157); its block runs `ui/tree.tsx`.
    pub(crate) wasm: Option<WasmView>,
    /// A linked Rust view's crate, built again on save.
    pub(crate) rebuild: Option<Rebuild>,
    /// Whether it was last told it is shown; `None` before the first time.
    pub(crate) told: Option<bool>,
    /// Where the window placed it, in pixels (the terminal draws each view in its block itself).
    pub(crate) shown: Option<Rect>,
    /// Its rectangle and what is cut out of it: the popup's frame, an open menu (the window's).
    pub(crate) clipped: Option<(Rect, Vec<Rect>)>,
    /// A pane copy's `[requires] web` schemes (decision 0184 §9): its engine gets a web view for them. Empty for a
    /// surface's view, which never gets one.
    pub(crate) web: Vec<String>,
}

type Rect = (i32, i32, i32, i32);

/// Where a client puts a view, from its `[layout]`; `height` and `hidden` are listed only by the client that has them.
pub struct Placed {
    pub place: String,
    pub order: usize,
    pub height: Option<String>,
    pub hidden: Option<bool>,
}

/// The `place` the views list gives a pane's copy: the shell places it by its pane, never by a place.
const PANE_PLACE: &str = "pane";

/// A new view's channel, its launch params and its surface, opened by the client for `key` of `ext` (`surface`: its
/// surface or pane id); or why it gave it none.
pub type Opened<A> = (HostChannel, serde_json::Map<String, Value>, A);

/// Both clients' rescan: the views of the installed extensions, and a copy of a pane for each one `wanted` names (the
/// desktop shell's `panes`: `[{ key, ext, pane, id }]`, decision 0184; the terminal has none); the shell's
/// `paneKinds` is returned. `installed_again`: extensions were installed or removed, so a held view whose files moved
/// loads again; else (a pane opened or closed) only the copies change, and no folder is read. `placed` reads the
/// client's layout, `open` gives a new view its surface.
pub(crate) fn rescan<A: Surface>(
    list: &mut Vec<View<A>>,
    core: &Core,
    rules: Rules,
    wanted: &Value,
    installed_again: bool,
    mut placed: impl FnMut(&str, &orrery_ext_api::manifest::ViewDecl) -> Placed,
    mut open: impl FnMut(&str, &str, &str) -> Result<Opened<A>, String>,
) -> Value {
    #[cfg(test)]
    RESCANNED_WITH.with(|r| r.set(Some(rules)));
    // Why views got no surface, each reason once (a system whose window runs none yet says so here).
    let mut refused: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    // Read from disk where an install or removal ran; the manifests' actions come with it (decision 0186 §6).
    let exts = core.installed();
    let installed = &exts.views;
    let mut next = Vec::new();
    for ext in installed {
        // The installed manifest's `[requires]`: installing approved them (decision 0194).
        let requires = if rules.reask_grown_requires {
            crate::extensions::describe(ext)["requires"].clone()
        } else {
            Value::Null
        };
        for (surface, decl) in &ext.manifest.views {
            let key = format!("{}:{surface}", ext.id);
            let at = placed(&key, decl);
            let title = decl
                .title
                .clone()
                .unwrap_or_else(|| crate::extensions::title_case(surface));
            if let Some(pos) = list.iter().position(|v| v.key == key) {
                let mut view = list.remove(pos);
                (
                    view.place,
                    view.order,
                    view.title,
                    view.shows,
                    view.height,
                    view.hidden,
                ) = (
                    at.place,
                    at.order,
                    title,
                    decl.shows.as_str(),
                    at.height,
                    at.hidden,
                );
                view.icon.clone_from(&decl.icon);
                if installed_again {
                    view.refresh(ext, &decl.entry);
                }
                next.push(view);
                continue;
            }
            let (channel, params, app) = match open(&key, &ext.id, surface) {
                Ok(opened) => opened,
                Err(why) => {
                    *refused.entry(why).or_default() += 1;
                    continue;
                }
            };
            let mut view = View::fresh(key, ext, surface, &decl.entry, (channel, params, app));
            (
                view.title,
                view.place,
                view.order,
                view.shows,
                view.height,
                view.hidden,
            ) = (
                title,
                at.place,
                at.order,
                decl.shows.as_str(),
                at.height,
                at.hidden,
            );
            view.icon.clone_from(&decl.icon);
            view.rebuild = rebuild(ext, decl);
            view.requires = requires.clone();
            next.push(view);
        }
    }
    // A copy per open pane, its own VM and channel like a view's. A key naming an extension that is not installed,
    // or a pane it does not declare, gets none: the shell draws that pane as missing.
    for p in wanted.as_array().into_iter().flatten() {
        let (Some(ext_id), Some(pane)) = (p["ext"].as_str(), p["pane"].as_str()) else {
            continue;
        };
        let id = match &p["id"] {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        // The host makes the key: a post cannot take a surface's key, nor another extension's.
        let key = format!("{ext_id}:{pane}@{id}");
        if p["key"].as_str() != Some(key.as_str()) || next.iter().any(|v| v.key == key) {
            continue;
        }
        let Some(ext) = installed.iter().find(|i| i.id == ext_id) else {
            continue;
        };
        let Some(decl) = ext.manifest.panes.iter().find(|d| d.id == pane) else {
            continue;
        };
        if let Some(pos) = list.iter().position(|v| v.key == key) {
            let mut view = list.remove(pos);
            view.title = decl.title.clone();
            if installed_again {
                view.refresh(ext, &decl.entry);
            }
            // shortcut: a newer version's `web` takes effect at its next load; `file` added later gets no
            // `orrery.serveLocal` until the pane is opened again.
            view.web = ext.manifest.web_schemes().to_vec();
            next.push(view);
            continue;
        }
        let (channel, params, app) = match open(&key, &ext.id, pane) {
            Ok(opened) => opened,
            Err(why) => {
                *refused.entry(why).or_default() += 1;
                continue;
            }
        };
        let web = ext.manifest.web_schemes().to_vec();
        // The call is the client's; the copy's policy (`bundles::pane_view`) is what lets its VM reach it.
        if let Some(serve) = crate::window::pass::SERVE_LOCAL
            .get()
            .filter(|_| web.iter().any(|s| s == "file"))
        {
            let serve = serve.clone();
            channel.handle("orrery.serveLocal", move |call| serve(call));
        }
        let mut view = View::fresh(key, ext, pane, &decl.entry, (channel, params, app));
        // Only the desktop opens panes: its list gives every view a height, a copy none.
        (view.title, view.place, view.height, view.web) = (
            decl.title.clone(),
            PANE_PLACE.to_owned(),
            Some(String::new()),
            web,
        );
        next.push(view);
    }
    for (why, n) in refused {
        crate::log::warn("host", &format!("{n} view(s) are not shown: {why}"));
    }
    let mut closed = std::collections::HashSet::new();
    for gone in std::mem::take(list) {
        closed.insert(gone.key);
        gone.app.close();
    }
    next.sort_by(|a, b| {
        (a.place.as_str(), a.order, a.key.as_str()).cmp(&(
            b.place.as_str(),
            b.order,
            b.key.as_str(),
        ))
    });
    core.registry.lock().channels = next
        .iter()
        .map(|v| (v.key.clone(), v.channel.clone()))
        .collect();
    core.forget_views(&closed, &installed.iter().map(|i| i.id.clone()).collect());
    *list = next;
    crate::extensions::pane_kinds(installed)
}

/// The views as the shell lists them (both clients).
pub(crate) fn describe<A>(list: &[View<A>]) -> Value {
    Value::Array(
        list.iter()
            .map(|v| {
                let (state, detail) = v.status.listed();
                let mut o = json!({
                    "key": v.key, "ext": v.ext, "surface": v.surface, "title": v.title,
                    "place": v.place, "shows": v.shows, "dev": v.dev, "state": state, "detail": detail,
                });
                if let Some(i) = &v.icon {
                    o["icon"] = json!(i);
                }
                if let Some(h) = &v.height {
                    o["height"] = json!(h);
                }
                if let Some(h) = v.hidden {
                    o["hidden"] = json!(h);
                }
                o
            })
            .collect(),
    )
}

/// The terminal's surface for a view: its `AppView`, and the error its VM last reported.
pub struct TermApp {
    app: AppView,
    failed: Rc<RefCell<Option<String>>>,
}

impl std::ops::Deref for TermApp {
    type Target = AppView;
    fn deref(&self) -> &AppView {
        &self.app
    }
}

impl std::ops::DerefMut for TermApp {
    fn deref_mut(&mut self) -> &mut AppView {
        &mut self.app
    }
}

impl Surface for TermApp {
    fn load(&mut self, view: nsh_engine::Bundle) -> Result<(), String> {
        self.app.load(view).map_err(|e| e.to_string())
    }
    fn failed(&self) -> Option<String> {
        self.failed.borrow_mut().take()
    }
    // The terminal draws each view into its block itself (`tui.rs`): nothing is placed, raised or cut here.
    fn place(&mut self, _at: Option<Rect>) {}
    fn raise(&mut self) {}
    fn clip(&mut self, _cut: Option<&(Rect, Vec<Rect>)>) {}
    fn close(mut self) {
        self.app.stop();
    }
}

/// Every view of every installed extension, in the terminal.
pub struct Views {
    pub list: Vec<View<TermApp>>,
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
        let caps = &self.caps;
        // The terminal rescans only when extensions were installed or removed (and at start).
        rescan(
            &mut self.list,
            core,
            TERMINAL,
            &Value::Null,
            true,
            |key, decl| {
                let (place, order) = config.place(key, decl.place.as_str());
                Placed {
                    place,
                    order,
                    height: None,
                    hidden: Some(config.hidden(key)),
                }
            },
            |key, ext, surface| {
                let channel = HostChannel::new();
                core.serve_view(&channel, key, ext, surface);
                let mut options = AppOptions::default();
                options.capabilities = caps.clone();
                options.host = channel.clone();
                let mut app = AppView::new(options);
                let failed = Rc::new(RefCell::new(None));
                let sink = Rc::clone(&failed);
                app.on_app_error(move |e| *sink.borrow_mut() = Some(e.to_string()));
                Ok((channel, serde_json::Map::new(), TermApp { app, failed }))
            },
        );
    }

    /// Loads what has not loaded, reloads what was asked for or (linked)
    /// changed on disk, and takes in errors and refusals. True when the list
    /// the shell shows changed.
    pub fn tick(&mut self, core: &Core) -> bool {
        let (reload, refused, consent) = {
            let mut s = core.shared.lock();
            (
                std::mem::take(&mut s.reload),
                std::mem::take(&mut core.registry.lock().refused),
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
                    view.load(core, TERMINAL);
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
                if !(TERMINAL.reask_grown_requires && view.asks_again()) {
                    view.load(core, TERMINAL);
                }
            }
            if let Some(status) = view.wasm.as_ref().and_then(WasmView::take_status) {
                view.good |= status == Status::Ready;
                view.status = status;
            }
            if let Some(build) = view.rebuild.as_mut().and_then(Rebuild::tick) {
                view.status = built(build, view.good);
            }
            if let Some(why) = view.app.failed() {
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
        describe(&self.list)
    }
}

impl<A: Surface> View<A> {
    /// A new view of `ext` on its surface, not loaded yet: the rescan fills in where it goes.
    fn fresh(
        key: String,
        ext: &crate::extensions::Installed,
        surface: &str,
        entry: &str,
        (channel, params, app): Opened<A>,
    ) -> Self {
        Self {
            key,
            ext: ext.id.clone(),
            surface: surface.to_owned(),
            title: String::new(),
            icon: None,
            place: String::new(),
            shows: "always",
            height: None,
            order: 0,
            dev: ext.dev,
            hidden: None,
            dir: ext.dir.clone(),
            entry: entry.to_owned(),
            app,
            channel,
            params,
            status: Status::Ready,
            // A linked view's reload on save follows it; an installed one's reload after an install (`rescan`).
            stamp: stamp(&ext.dir, entry),
            loaded: false,
            good: false,
            requires: Value::Null,
            asking: None,
            wasm: None,
            rebuild: None,
            told: None,
            shown: None,
            clipped: None,
            web: Vec::new(),
        }
    }

    /// A held view of `ext` installed again (a newer version, in the same folder or another): it loads again in
    /// place, so the new one shows without restarting the app. Its state in the old one is lost.
    fn refresh(&mut self, ext: &crate::extensions::Installed, entry: &str) {
        if let Some(now) = moved(&self.dir, &self.entry, self.stamp, ext, entry) {
            (self.dir, self.entry, self.dev, self.stamp) =
                (ext.dir.clone(), entry.to_owned(), ext.dev, now);
            self.loaded = false;
        }
    }

    /// Its block is drawn (true) or not: told to the view when it changed.
    pub fn set_shown(&mut self, core: &Core, shown: bool) {
        tell_shown(
            core,
            &self.channel,
            &self.key,
            self.wasm.as_ref(),
            &mut self.told,
            shown,
        );
    }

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

    /// Loads it (again), in either client.
    pub(crate) fn load(&mut self, core: &Core, rules: Rules) {
        self.loaded = true;
        core.view_reloaded(&self.key);
        if rules.reload_on_theme {
            // The desktop's look as the shell shows it now (`light` or `dark`): the kit reads it as the view loads.
            let look = core.shared.lock().theme["look"].clone();
            if look.is_string() {
                let mut params = self.params.clone();
                params.insert("theme".into(), look);
                self.channel.set_params(params);
            }
        }
        let wasm_entry = is_wasm(&self.entry);
        if let Some(wasm) = self.wasm.as_ref().filter(|_| wasm_entry) {
            // The block's drawing keeps running; the instance is loaded again beside the old one. With the look, its
            // block's own VM loads again too: the kit there reads the look as it loads.
            if rules.reload_on_theme
                && let Ok(bundle) = crate::bundles::view(&self.dir, &self.entry)
            {
                let _ = self.app.load(bundle);
            }
            wasm.load(&self.dir.join(&self.entry));
            return;
        }
        match crate::bundles::pane_view(&self.dir, &self.entry, &self.web) {
            Ok(bundle) if wasm_entry => {
                let wasm = WasmView::new(core, &self.channel, &self.key, &self.ext, &self.surface);
                wasm.set_shown(self.told != Some(false));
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
            c.shared.lock().consent.push((key.to_owned(), allow));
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
            .and_then(|id| c.registry.lock().asks.remove(id));
        if let Some((_, view)) = waiting {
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
        let mut props = call.data()["props"].clone();
        let mut s = c.registry.lock();
        // The shell's props replace the view's; whether it is shown is the host's, and stays.
        if let (Some(p), Some(shown)) = (
            props.as_object_mut(),
            s.props.get(&key).and_then(|was| was.get(SHOWN)),
        ) {
            p.insert(SHOWN.to_owned(), shown.clone());
        }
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
    let (core, ext, dir) = (core.clone(), ext.to_owned(), dir.display().to_string());
    std::thread::spawn(move || {
        let linked = crate::host::run_harness(&["ext", "dev", &dir, "--yes"]);
        // The host's own checks (links, panes, runs) read the new `[requires]` from here on.
        core.refresh_installed();
        if let Err(why) = linked {
            let shell = &core.shell;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::{
        Look,
        pass::{Closed, Pass, WINDOW},
    };

    /// A surface that loads anything and draws nothing.
    struct Fake;

    impl Surface for Fake {
        fn load(&mut self, _view: nsh_engine::Bundle) -> Result<(), String> {
            Ok(())
        }
        fn place(&mut self, _at: Option<Rect>) {}
        fn raise(&mut self) {}
        fn clip(&mut self, _cut: Option<&(Rect, Vec<Rect>)>) {}
        fn close(self) {}
    }

    /// Audit 2026-12-17 A3: the terminal and the window list their views through the one [`rescan`] (and one load),
    /// each with its own rules: the terminal keeps what was consented to so it can ask again, the window loads a view
    /// with the desktop's look.
    #[test]
    fn both_clients_rescan_through_one_fn_each_with_its_own_rules() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        orrery_config::ade::trust_in_process(home.path());
        let dir = home
            .path()
            .join(orrery_config::layer::CONFIG_DIR)
            .join("extensions")
            .join("fx");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("orrery.toml"),
            "[extension]\napi = \"orrery-ext/2\"\nid = \"fx\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.panel]\nentry = \"panel.tsx\"\nplace = \"pane.right\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("panel.tsx"),
            "export default function V() { return null; }\n",
        )
        .unwrap();
        let core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        let config = AdeConfig {
            leader: String::new(),
            file: Default::default(),
        };
        let last = || RESCANNED_WITH.with(std::cell::Cell::get);

        let mut terminal = Views::new(TerminalCapabilities::default());
        terminal.rescan(&core, &config);
        assert_eq!(
            last(),
            Some(TERMINAL),
            "the terminal's rescan is the one rescan"
        );
        // The machine's own installed extensions are listed too: only ours is looked at.
        assert!(terminal.list.iter().any(|v| v.ext == "fx"));
        RESCANNED_WITH.with(|r| r.set(None));
        let _window = Pass::new(&mut Closed, &core, &config, &Look::cells());
        assert_eq!(
            last(),
            Some(WINDOW),
            "the window's rescan is the one rescan"
        );
        assert!(TERMINAL.reask_grown_requires && !TERMINAL.reload_on_theme);
        assert!(!WINDOW.reask_grown_requires && WINDOW.reload_on_theme);

        core.shared.lock().theme = json!({ "look": "light" });
        for rules in [TERMINAL, WINDOW] {
            let mut list: Vec<View<Fake>> = Vec::new();
            rescan(
                &mut list,
                &core,
                rules,
                &Value::Null,
                false,
                |_, _| Placed {
                    place: "pane.right".into(),
                    order: 0,
                    height: None,
                    hidden: None,
                },
                |key, ext, surface| {
                    let channel = HostChannel::new();
                    core.serve_view(&channel, key, ext, surface);
                    Ok((channel, serde_json::Map::new(), Fake))
                },
            );
            let view = list
                .iter_mut()
                .find(|v| v.ext == "fx")
                .expect("fx is listed");
            assert_eq!(
                view.requires.is_null(),
                !rules.reask_grown_requires,
                "{rules:?}: the consent is kept to ask again"
            );
            view.load(&core, rules);
            assert_eq!(view.status, Status::Ready, "{rules:?}");
            assert_eq!(
                view.channel.params().get("theme").cloned(),
                rules.reload_on_theme.then(|| json!("light")),
                "{rules:?}: the look in the params"
            );
        }
    }
}
