//! The window's loop, the same on every system (`window.rs` runs it): what the shell asked since the last pass
//! is done here, and every call into the system goes through [`Sys`] and [`Surface`], one implementation per
//! system. A duty the loop gains is a method there, so a system that lacks it does not compile: it is never
//! silently missing (the Mac's window once waited for ever for a views list only Windows' loop sent).
//!
//! Limits: the keys, the tray, the updater and the Start-menu shortcut are still Windows' own, in its loop; a
//! system whose window embeds no child view yet refuses [`Sys::surface`], and its views are listed as not shown.

use std::path::PathBuf;

use nsh_engine::{Bundle, HostChannel};
use serde_json::{Value, json};

use super::{Look, Rect};
use super::{font, font_installed};
use crate::{host::Core, layout::AdeConfig, views::Status};

/// The system's side of the window.
pub trait Sys {
    /// A view's own surface in the window.
    type Surface: Surface;
    /// A hidden surface for one view, served by `channel`; or why this window has none.
    fn surface(&mut self, channel: &HostChannel) -> Result<Self::Surface, String>;
    /// `--dev`: the shell's sources were saved, the window runs this one now.
    fn reload_shell(&mut self, shell: Bundle);
    /// The window's dots per inch (96 is one pixel a point).
    fn scale(&self) -> u32;
    /// Whether this app's window is the one the person is in: an open menu closes when it is not.
    fn in_front(&self) -> bool;
    /// The keys go to this view, or to the shell.
    fn focus(&mut self, view: Option<&Self::Surface>);
}

/// One view's surface: a child of the window running the view's bundle.
pub trait Surface {
    fn load(&self, view: Bundle);
    /// Shown at this rectangle of the window, in pixels; hidden with none.
    fn place(&mut self, at: Option<Rect>);
    /// Over every other view (the popup's).
    fn raise(&mut self);
    /// Its rectangle with these parts cut away (the shell draws there: a popup's frame, a menu); whole with none.
    fn clip(&mut self, cut: Option<&(Rect, Vec<Rect>)>);
    /// Stopped and gone.
    fn close(self);
}

/// An extension's view in the window: its own VM on a surface.
pub struct View<A> {
    pub key: String,
    /// Its launch parameters, without the look: `load` adds the one shown now.
    params: serde_json::Map<String, Value>,
    ext: String,
    surface: String,
    title: String,
    place: String,
    /// `[surface.<id>] shows` (decision 0164 §6).
    shows: &'static str,
    /// A sidebar section's height (`"25%"`, `"240px"`): `[layout.height]`, else the manifest's (decision 0191 §3).
    height: String,
    order: usize,
    dev: bool,
    dir: PathBuf,
    entry: String,
    pub app: A,
    channel: HostChannel,
    status: Status,
    loaded: bool,
    good: bool,
    shown: Option<Rect>,
    /// Its rectangle and what is cut out of it: the popup's frame, an open menu.
    clipped: Option<(Rect, Vec<Rect>)>,
    /// A Rust view's instance (decision 0157); its surface runs `ui/tree.tsx`.
    wasm: Option<crate::wasm_views::WasmView>,
    /// A linked Rust view's crate, built again on save.
    rebuild: Option<crate::wasm_views::Rebuild>,
    /// What a linked view's reload on save follows.
    stamp: Option<std::time::SystemTime>,
    /// A pane copy's `[requires] web` schemes (decision 0184 §9): its engine gets a web view for them. Empty for a
    /// surface's view, which never gets one.
    web: Vec<String>,
}

/// The client's `orrery.serveLocal` (the desktop's loopback file server, decision 0181), served to a pane copy whose
/// extension lists `file` under `[requires] web`. A client that sets none gives no copy the call.
pub type ServeLocal = std::sync::Arc<dyn Fn(nsh_engine::HostCall) + Send + Sync>;
static SERVE_LOCAL: std::sync::OnceLock<ServeLocal> = std::sync::OnceLock::new();

/// Sets the client's `orrery.serveLocal` for pane copies (once; a second call is ignored).
pub fn serve_local(handler: ServeLocal) {
    let _ = SERVE_LOCAL.set(handler);
}

// shortcut: the view list repeats views.rs's for this backend (views.rs is
// generic over the terminal's AppView only); fold it in once views.rs takes
// either backend. A linked view reloads on save as in the terminal; a changed
// `[requires]` is not asked again here (Reload asks the harness).
/// A held view of `ext` installed again (a newer version, in the same folder or another): it loads again in place,
/// so the new one shows without restarting the app. Its state in the old one is lost.
fn refresh<A>(view: &mut View<A>, ext: &crate::extensions::Installed, entry: &str) {
    let now = crate::views::stamp(&ext.dir, entry);
    if view.dir != ext.dir || view.entry != entry || view.stamp != now {
        (view.dir, view.entry, view.dev, view.stamp) = (ext.dir.clone(), entry.to_owned(), ext.dev, now);
        view.loaded = false;
    }
}

/// A new view's channel, served as `key` of `ext` (`surface`: its surface or pane id), with its params and its
/// surface in the window; or why the window gave it none.
fn open<S: Sys>(
    sys: &mut S,
    core: &Core,
    look: &Look,
    key: &str,
    ext: &str,
    surface: &str,
) -> Result<(HostChannel, serde_json::Map<String, Value>, S::Surface), String> {
    let channel = HostChannel::new();
    // As the shell's: a view's text takes the window's colour and font from these.
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(look.desktop));
    if !look.desktop
        && let Some(font) = font(font_installed)
    {
        params.insert("font".into(), font);
    }
    channel.set_params(params.clone());
    core.serve_view(&channel, key, ext, surface);
    let app = sys.surface(&channel)?;
    Ok((channel, params, app))
}

/// The views of the installed extensions, and a copy of a pane for each one `wanted` names (the shell's `panes`:
/// `[{ key, ext, pane, id }]`, decision 0184); the shell's `paneKinds` is returned.
fn rescan<S: Sys>(
    list: &mut Vec<View<S::Surface>>,
    sys: &mut S,
    core: &Core,
    config: &AdeConfig,
    look: &Look,
    wanted: &Value,
) -> Value {
    // Why views got no surface, each reason once (a system whose window runs none yet says so here).
    let mut refused: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let installed = crate::extensions::with_views(&core.workspace);
    let mut next = Vec::new();
    for ext in &installed {
        for (surface, decl) in &ext.manifest.views {
            let key = format!("{}:{surface}", ext.id);
            // Only the desktop has a sidebar: elsewhere a sidebar view is at `pane.left` (decision 0191 §7).
            let (place, order) = if look.desktop {
                config.place_with_sidebar(&key, decl.place.as_str())
            } else {
                config.place(&key, decl.place.as_str())
            };
            let height = config.height(&key, decl.height).to_string();
            let title = decl
                .title
                .clone()
                .unwrap_or_else(|| crate::extensions::title_case(surface));
            if let Some(pos) = list.iter().position(|v| v.key == key) {
                let mut view = list.remove(pos);
                (view.place, view.order, view.title, view.shows, view.height) = (place, order, title, decl.shows.as_str(), height);
                refresh(&mut view, ext, &decl.entry);
                next.push(view);
                continue;
            }
            let (channel, params, app) = match open(sys, core, look, &key, &ext.id, surface) {
                Ok(opened) => opened,
                Err(why) => {
                    *refused.entry(why).or_default() += 1;
                    continue;
                }
            };
            next.push(View {
                key,
                ext: ext.id.clone(),
                surface: surface.clone(),
                title,
                place,
                shows: decl.shows.as_str(),
                height,
                order,
                dev: ext.dev,
                dir: ext.dir.clone(),
                entry: decl.entry.clone(),
                app,
                channel,
                params,
                status: Status::Ready,
                loaded: false,
                good: false,
                shown: None,
                clipped: None,
                wasm: None,
                rebuild: crate::views::rebuild(ext, decl),
                // A linked view's reload on save follows it; an installed one's reload after an install (`rescan`).
                stamp: crate::views::stamp(&ext.dir, &decl.entry),
                web: Vec::new(),
            });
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
            refresh(&mut view, ext, &decl.entry);
            // shortcut: a newer version's `web` takes effect at its next load; `file` added later gets no
            // `orrery.serveLocal` until the pane is opened again.
            view.web = ext.manifest.web_schemes().to_vec();
            next.push(view);
            continue;
        }
        let (channel, params, app) = match open(sys, core, look, &key, &ext.id, pane) {
            Ok(opened) => opened,
            Err(why) => {
                *refused.entry(why).or_default() += 1;
                continue;
            }
        };
        let web = ext.manifest.web_schemes().to_vec();
        // The call is the client's; the copy's policy (`bundles::pane_view`) is what lets its VM reach it.
        if let Some(serve) = SERVE_LOCAL.get().filter(|_| web.iter().any(|s| s == "file")) {
            let serve = serve.clone();
            channel.handle("orrery.serveLocal", move |call| serve(call));
        }
        next.push(View {
            key,
            ext: ext.id.clone(),
            surface: pane.to_owned(),
            title: decl.title.clone(),
            place: PANE_PLACE.to_owned(),
            shows: "always",
            height: String::new(),
            order: 0,
            dev: ext.dev,
            dir: ext.dir.clone(),
            entry: decl.entry.clone(),
            app,
            channel,
            params,
            status: Status::Ready,
            loaded: false,
            good: false,
            shown: None,
            clipped: None,
            wasm: None,
            rebuild: None,
            stamp: crate::views::stamp(&ext.dir, &decl.entry),
            web,
        });
    }
    for (why, n) in refused {
        crate::log::warn("host", &format!("{n} view(s) are not shown: {why}"));
    }
    for gone in std::mem::take(list) {
        gone.app.close();
    }
    next.sort_by(|a, b| {
        (a.place.as_str(), a.order, a.key.as_str()).cmp(&(
            b.place.as_str(),
            b.order,
            b.key.as_str(),
        ))
    });
    core.shared.lock().expect("shared").channels = next
        .iter()
        .map(|v| (v.key.clone(), v.channel.clone()))
        .collect();
    *list = next;
    crate::extensions::pane_kinds(&installed)
}

/// The `place` the views list gives a pane's copy: the shell places it by its pane, never by a place.
const PANE_PLACE: &str = "pane";

fn load<A: Surface>(view: &mut View<A>, core: &Core) {
    view.loaded = true;
    // The desktop's look as the shell shows it now (`light` or `dark`): the kit reads it as the view loads.
    let look = core.shared.lock().expect("shared").theme["look"].clone();
    if look.is_string() {
        let mut params = view.params.clone();
        params.insert("theme".into(), look);
        view.channel.set_params(params);
    }
    let is_wasm = crate::wasm_views::is_wasm(&view.entry);
    if let Some(wasm) = view.wasm.as_ref().filter(|_| is_wasm) {
        // Its block's own VM again too: the kit there reads the look as it loads (light, dark).
        if let Ok(bundle) = crate::bundles::view(&view.dir, &view.entry) {
            view.app.load(bundle);
        }
        wasm.load(&view.dir.join(&view.entry));
        return;
    }
    match crate::bundles::pane_view(&view.dir, &view.entry, &view.web) {
        Ok(bundle) if is_wasm => {
            let wasm = crate::wasm_views::WasmView::new(
                core,
                &view.channel,
                &view.key,
                &view.ext,
                &view.surface,
            );
            wasm.load(&view.dir.join(&view.entry));
            view.wasm = Some(wasm);
            view.app.load(bundle);
        }
        Ok(bundle) => {
            view.app.load(bundle);
            view.status = Status::Ready;
            view.good = true;
        }
        // The last good one keeps running (decision 0147 §2).
        Err(why) if view.good => view.status = Status::Stale(why),
        Err(why) => view.status = Status::Stopped(why),
    }
}

/// The views as the shell lists them (the shape of `views::Views::describe`).

fn describe<A>(list: &[View<A>]) -> Value {
    Value::Array(
        list.iter()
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
                    "place": v.place, "shows": v.shows, "height": v.height, "dev": v.dev, "state": state, "detail": detail,
                })
            })
            .collect(),
    )
}

/// The loop's state between two passes.
pub struct Pass<S: Sys> {
    views: Vec<View<S::Surface>>,
    announced: Value,
    /// The shell's `panes` the copies were last made for.
    panes: Value,
    /// `paneKinds` as of the last scan, and as last sent to the shell.
    kinds: Value,
    kinds_announced: Value,
    last_poll: std::time::Instant,
    focus: Option<String>,
    /// The open popup's frame in pixels, as of the last pass.
    pub frame: Option<Rect>,
    /// The popup view last raised.
    raised: Option<String>,
    /// A menu is open in the shell (as of the last pass), and it has not been asked to close yet.
    pub menus_open: bool,
    pub menu_asked: bool,
    shell_stamp: Option<std::time::SystemTime>,
}

impl<S: Sys> Pass<S> {
    /// The views found and given their surfaces; nothing loaded yet.
    pub fn new(sys: &mut S, core: &Core, config: &AdeConfig, look: &Look) -> Self {
        // Only the desktop's shell draws panes and answers the `tabs` op (decision 0184).
        core.shared.lock().expect("shared").desktop = look.desktop;
        let mut views = Vec::new();
        let kinds = rescan(&mut views, sys, core, config, look, &Value::Null);
        Self {
            views,
            announced: Value::Null,
            panes: Value::Null,
            kinds,
            kinds_announced: Value::Null,
            last_poll: std::time::Instant::now(),
            focus: None,
            frame: None,
            raised: None,
            menus_open: false,
            menu_asked: false,
            shell_stamp: look.stamp.as_ref().and_then(|stamp| stamp()),
        }
    }

    pub fn views(&self) -> &[View<S::Surface>] {
        &self.views
    }

    /// One pass, every 50 ms or sooner: false when the app was asked to quit.
    pub fn tick(&mut self, sys: &mut S, core: &Core, config: &AdeConfig, look: &Look) -> bool {
        let (rescan_asked, reload, refused, blocks, quit, view_focus, popup, footers, hold, panes) = {
            let mut s = core.shared.lock().expect("shared");
            (
                std::mem::take(&mut s.rescan),
                std::mem::take(&mut s.reload),
                std::mem::take(&mut s.refused),
                s.blocks.clone(),
                s.quit,
                s.view_focus.clone(),
                s.popup.clone(),
                s.footers.clone(),
                s.hold_views,
                s.panes.clone(),
            )
        };
        if quit {
            return false;
        }
        let menus = core.shared.lock().expect("shared").menus.clone();
        if menus.is_empty() {
            self.menu_asked = false;
        }
        self.menus_open = !menus.is_empty() && !self.menu_asked;
        // The window lost the focus (another app, a click on the desktop): the menu closes, as the system's does.
        if self.menus_open && !sys.in_front() {
            let _ = core.shell.send("menu.close", json!({}));
            self.menus_open = false;
            self.menu_asked = true;
        }
        // shortcut: a change of the open panes reads the extensions from disk again, as an install does; cache the
        // scan if opening a pane ever feels slow.
        if rescan_asked || panes != self.panes {
            self.kinds = rescan(&mut self.views, sys, core, config, look, &panes);
            self.panes = panes;
        }
        if self.kinds != self.kinds_announced {
            let _ = core.shell.send("paneKinds", self.kinds.clone());
            self.kinds_announced = self.kinds.clone();
        }
        let poll = self.last_poll.elapsed() >= std::time::Duration::from_millis(500);
        if poll {
            self.last_poll = std::time::Instant::now();
        }
        if poll
            && let Some(file) = &look.commands
            && let Ok(text) = std::fs::read_to_string(file)
        {
            let _ = std::fs::remove_file(file);
            for line in text.lines().filter(|l| !l.trim().is_empty()) {
                let _ = core.shell.send("dev.run", json!({ "line": line }));
            }
        }
        // `--dev`: the shell's sources were saved. It loads again and is told the views anew; a file
        // that does not compile keeps the last good shell.
        if poll && let Some(stamp) = &look.stamp {
            let now = stamp();
            if now != self.shell_stamp {
                self.shell_stamp = now;
                match (look.shell)() {
                    Ok(bundle) => {
                        sys.reload_shell(bundle);
                        self.announced = Value::Null;
                        self.kinds_announced = Value::Null;
                        eprintln!("orrery --dev: reloaded");
                    }
                    Err(why) => eprintln!(
                        "orrery --dev: kept the last shell, this one does not compile:\n{why}"
                    ),
                }
            }
        }
        for view in &mut self.views {
            // Held while the node is reached (`hold_views`): loaded on the first pass after.
            if hold {
                continue;
            }
            if !view.loaded || reload.contains(&view.key) {
                load(view, core);
            }
            // A linked view reloads on save (shortcut: polled each pass of the loop, like
            // the terminal's every 500 ms; a file watcher if folders get large).
            if view.dev && poll {
                let now = crate::views::stamp(&view.dir, &view.entry);
                if now.is_some() && now != view.stamp {
                    view.stamp = now;
                    load(view, core);
                }
            }
            if let Some(build) = view.rebuild.as_mut().and_then(|r| r.tick()) {
                view.status = crate::views::built(build, view.good);
            }
            if let Some(status) = view.wasm.as_ref().and_then(|w| w.take_status()) {
                view.good |= status == Status::Ready;
                view.status = status;
            }
            if let Some((_, r)) = refused.iter().rev().find(|(k, _)| *k == view.key) {
                view.status = Status::Refused(r.clone());
            }
        }
        let list = describe(&self.views);
        if list != self.announced {
            // A view that stopped, kept its last good build, or was refused: why, once per change.
            for v in list.as_array().into_iter().flatten().filter(|v| matches!(v["state"].as_str(), Some("stopped" | "stale" | "refused")) && !self.announced.as_array().is_some_and(|a| a.contains(v))) {
                crate::log::warn(&format!("view:{}", v["key"].as_str().unwrap_or_default()), &format!("{}: {}", v["state"].as_str().unwrap_or_default(), v["detail"].as_str().map_or_else(|| v["detail"].to_string(), str::to_owned)));
            }
            core.shared.lock().expect("shared").views = list.clone();
            let _ = core.shell.send("views", list.clone());
            self.announced = list;
        }

        // Each view over its block; a view with none is hidden.
        let dpi = sys.scale();
        self.frame = popup.as_ref().map(|p| super::pixels(p, look.unit, dpi));
        let popup_key = popup.as_ref().map(|p| p.key.as_str());
        if popup_key.is_none() {
            self.raised = None;
        }
        let menu_px: Vec<super::Rect> =
            menus.iter().map(|m| super::pixels(m, look.unit, dpi)).collect();
        for view in &mut self.views {
            let at = blocks
                .iter()
                .find(|b| b.key == view.key)
                .filter(|_| {
                    matches!(
                        view.status,
                        Status::Ready | Status::Stale(_) | Status::Building
                    )
                })
                .map(|b| super::pixels(b, look.unit, dpi));
            if at != view.shown {
                view.app.place(at);
                view.shown = at;
            }
            // The shell draws the popup's frame in the main window: the views under it are cut away there,
            // and the popup's own view goes over every other one.
            let is_popup = Some(view.key.as_str()) == popup_key;
            if is_popup {
                if at.is_some() && self.raised.as_deref() != popup_key {
                    view.app.raise();
                    self.raised = Some(view.key.clone());
                }
            }
            // An open menu is cut out of every view (the popup's too): the shell draws it over them all.
            let cut = at.and_then(|r| {
                let mut holes: Vec<super::Rect> =
                    menu_px.iter().filter_map(|m| super::hole(r, *m)).collect();
                if !is_popup
                    && !footers.contains(&view.key)
                    && let Some(h) = self.frame.and_then(|f| super::hole(r, f))
                {
                    holes.push(h);
                }
                (!holes.is_empty()).then_some((r, holes))
            });
            if cut != view.clipped {
                view.app.clip(cut.as_ref());
                view.clipped = cut;
            }
        }
        // The shell decides which block has the keys (a click, an inner tab).
        if view_focus != self.focus {
            sys.focus(view_focus.as_ref().and_then(|k| self.views.iter().find(|v| &v.key == k)).map(|v| &v.app));
            self.focus = view_focus;
        }
        true
    }

    /// The app ends: every view stopped.
    pub fn close(self) {
        for view in self.views {
            view.app.close();
        }
    }
}

/// A window the host cannot reach into: nsh's own runner opened it (Linux today). Each answer is the
/// limit, said once; the pass still does everything that needs no surface (Quit, the views list, dev commands).
pub struct Closed;

/// No view has a surface in a [`Closed`] window.
pub enum Never {}

impl Sys for Closed {
    type Surface = Never;
    fn surface(&mut self, _channel: &HostChannel) -> Result<Never, String> {
        Err("this system's window shows no extension views yet".to_owned())
    }
    // `--dev` reloads the shell on Windows only.
    fn reload_shell(&mut self, _shell: Bundle) {}
    // No view is placed, so no pixel is counted.
    fn scale(&self) -> u32 {
        96
    }
    // The system closes its own menus; the shell's stay open when the app goes behind.
    fn in_front(&self) -> bool {
        true
    }
    fn focus(&mut self, _view: Option<&Never>) {}
}

impl Surface for Never {
    fn load(&self, _view: Bundle) {
        match *self {}
    }
    fn place(&mut self, _at: Option<Rect>) {
        match *self {}
    }
    fn raise(&mut self) {
        match *self {}
    }
    fn clip(&mut self, _cut: Option<&(Rect, Vec<Rect>)>) {
        match *self {}
    }
    fn close(self) {
        match self {}
    }
}

/// The pass beside a [`Closed`] window, every 50 ms on a thread of its own, until Quit ends the process
/// (sessions live in the node).
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
pub fn run_beside(core: &Core, config: &AdeConfig, look: Look) {
    let (core, config) = (core.clone(), config.clone());
    std::thread::spawn(move || {
        let mut sys = Closed;
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        while pass.tick(&mut sys, &core, &config, &look) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        std::process::exit(0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the Mac's window missed: with no surface at all, the shell is still told the views (an empty list, so
    /// its start goes on), and Quit ends the pass.
    #[test]
    fn a_window_with_no_surface_still_lists_the_views_and_quits() {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let home = tempfile::tempdir().unwrap();
        let core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        let config = AdeConfig { leader: String::new(), file: Default::default() };
        let look = Look::cells();
        assert!(core.shared.lock().unwrap().views.is_null());
        let mut sys = Closed;
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert_eq!(core.shared.lock().unwrap().views, json!([]));
        core.shared.lock().unwrap().quit = true;
        assert!(!pass.tick(&mut sys, &core, &config, &look));
    }

    /// A window that counts each view's loads.
    struct Counting(std::rc::Rc<std::cell::Cell<usize>>);
    struct Counted(std::rc::Rc<std::cell::Cell<usize>>);

    impl Sys for Counting {
        type Surface = Counted;
        fn surface(&mut self, _channel: &HostChannel) -> Result<Counted, String> {
            Ok(Counted(self.0.clone()))
        }
        fn reload_shell(&mut self, _shell: Bundle) {}
        fn scale(&self) -> u32 {
            96
        }
        fn in_front(&self) -> bool {
            true
        }
        fn focus(&mut self, _view: Option<&Counted>) {}
    }

    impl Surface for Counted {
        fn load(&self, _view: Bundle) {
            self.0.set(self.0.get() + 1);
        }
        fn place(&mut self, _at: Option<Rect>) {}
        fn raise(&mut self) {}
        fn clip(&mut self, _cut: Option<&(Rect, Vec<Rect>)>) {}
        fn close(self) {}
    }

    /// An extension installed again shows its new view at once: the view loads again on the rescan the install
    /// asks for, and a rescan that found nothing new loads nothing.
    #[test]
    fn a_view_installed_again_loads_again_without_a_restart() {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join(orrery_config::layer::CONFIG_DIR).join("extensions").join("fx");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("orrery.toml"),
            "[extension]\napi = \"orrery-ext/2\"\nid = \"fx\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.panel]\nentry = \"panel.tsx\"\nplace = \"pane.right\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("panel.tsx"), "export default function V() { return null; }\n").unwrap();
        let core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        let config = AdeConfig { leader: String::new(), file: Default::default() };
        let look = Look::cells();
        let loads = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut sys = Counting(loads.clone());
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        let mut tick = |rescan: bool| {
            core.shared.lock().unwrap().rescan = rescan;
            assert!(pass.tick(&mut sys, &core, &config, &look));
            loads.get()
        };
        let first = tick(false);
        assert!(first >= 1, "the installed view loaded");
        assert_eq!(tick(true), first, "nothing new: nothing loads again");
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(dir.join("panel.tsx"), "export default function V() { return undefined; }\n").unwrap();
        assert_eq!(tick(false), first, "not before the install says so");
        assert_eq!(tick(true), first + 1, "the new version loads in place");
    }

    /// A view placed in the sidebar (decision 0191): the desktop gets its place and height, the person's `[layout]`
    /// moves and sizes it, and a client with no sidebar gets it at `pane.left`.
    #[test]
    fn a_sidebar_view_is_listed_with_its_place_and_height_and_falls_back_to_the_left_pane() {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join(orrery_config::layer::CONFIG_DIR).join("extensions").join("backlog");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("orrery.toml"),
            "[extension]\napi = \"orrery-ext/2\"\nid = \"backlog\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.list]\nentry = \"list.tsx\"\nplace = \"sidebar.top\"\nheight = \"140px\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("list.tsx"), "export default function V() { return null; }\n").unwrap();
        let core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        let listed = |config: &AdeConfig, desktop: bool| {
            let mut look = Look::cells();
            look.desktop = desktop;
            let mut sys = Counting(std::rc::Rc::default());
            let mut pass = Pass::new(&mut sys, &core, config, &look);
            assert!(pass.tick(&mut sys, &core, config, &look));
            let views = core.shared.lock().unwrap().views.clone();
            let v = views.as_array().and_then(|l| l.iter().find(|v| v["key"] == "backlog:list")).cloned().expect("listed");
            pass.close();
            (v["place"].as_str().unwrap_or_default().to_owned(), v["height"].as_str().unwrap_or_default().to_owned())
        };
        let plain = AdeConfig { leader: String::new(), file: Default::default() };
        assert_eq!(listed(&plain, true), ("sidebar.top".into(), "140px".into()));
        let moved = AdeConfig {
            leader: String::new(),
            file: orrery_config::ade::AdeConfig::parse(
                "[layout]\nsidebar-bottom = [\"backlog:list\"]\n[layout.height]\n\"backlog:list\" = \"30%\"\n",
                "t",
            )
            .unwrap(),
        };
        assert_eq!(listed(&moved, true), ("sidebar.bottom".into(), "30%".into()));
        assert_eq!(listed(&plain, false).0, "pane.left", "no sidebar: the left pane");
    }
}
