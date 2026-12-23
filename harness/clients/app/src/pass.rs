//! The window's loop, the same on every system (`window.rs` runs it): what the shell asked since the last pass
//! is done here, and every call into the system goes through [`Sys`] and [`Surface`], one implementation per
//! system. A duty the loop gains is a method there, so a system that lacks it does not compile: it is never
//! silently missing (the Mac's window once waited for ever for a views list only Windows' loop sent).
//!
//! Limits: the keys, the tray, the updater and the Start-menu shortcut are still Windows' own, in its loop; a
//! system whose window embeds no child view yet refuses [`Sys::surface`], and its views are listed as not shown.

use nsh_engine::{Bundle, HostChannel};
use serde_json::{Value, json};

use super::{Look, Rect};
use super::{font, font_installed};
use crate::{
    host::{Core, Screen},
    layout::AdeConfig,
    views::{Placed, Rules, Status, View},
};
use std::sync::Arc;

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
    /// Whether the window is seen: false while it is minimized or hidden (the tray), when no view is shown.
    fn seen(&self) -> bool;
}

/// One view's surface: a child of the window running the view's bundle (or, in the terminal, its `AppView`).
pub trait Surface {
    /// Runs this bundle; why not, when it cannot start (the window's always can: a VM's errors come later).
    fn load(&mut self, view: Bundle) -> Result<(), String>;
    /// Why its VM stopped since it was last asked, taken; never on a system that reports none.
    fn failed(&self) -> Option<String> {
        None
    }
    /// Shown at this rectangle of the window, in pixels; hidden with none.
    fn place(&mut self, at: Option<Rect>);
    /// Over every other view (the popup's).
    fn raise(&mut self);
    /// Its rectangle with these parts cut away (the shell draws there: a popup's frame, a menu); whole with none.
    fn clip(&mut self, cut: Option<&(Rect, Vec<Rect>)>);
    /// Stopped and gone.
    fn close(self);
}

/// The window's rules for its views: no consent asked again (the desktop has no screen for it yet), the look in the
/// params as a view loads.
pub(crate) const WINDOW: Rules = Rules {
    reask_grown_requires: false,
    reload_on_theme: true,
};

/// The client's `orrery.serveLocal` (the desktop's loopback file server, decision 0181), served to a pane copy whose
/// extension lists `file` under `[requires] web`. A client that sets none gives no copy the call.
pub type ServeLocal = std::sync::Arc<dyn Fn(nsh_engine::HostCall) + Send + Sync>;
pub(crate) static SERVE_LOCAL: std::sync::OnceLock<ServeLocal> = std::sync::OnceLock::new();

/// Sets the client's `orrery.serveLocal` for pane copies (once; a second call is ignored).
pub fn serve_local(handler: ServeLocal) {
    let _ = SERVE_LOCAL.set(handler);
}

/// The window's views, through both clients' rescan ([`crate::views::rescan`]): its own placement (a sidebar on the
/// desktop, the heights) and its surfaces, each view's params saying it runs in a window.
fn rescan<S: Sys>(
    list: &mut Vec<View<S::Surface>>,
    sys: &mut S,
    core: &Core,
    config: &AdeConfig,
    look: &Look,
    wanted: &Value,
    installed_again: bool,
) -> Value {
    crate::views::rescan(
        list,
        core,
        WINDOW,
        wanted,
        installed_again,
        |key, decl| {
            // Only the desktop has a sidebar: elsewhere a sidebar view is at `pane.left` (decision 0191 §7).
            let (place, order) = if look.desktop {
                config.place_with_sidebar(key, decl.place.as_str())
            } else {
                config.place(key, decl.place.as_str())
            };
            Placed {
                place,
                order,
                height: Some(config.height(key, decl.height).to_string()),
                hidden: None,
            }
        },
        |key, ext, surface| {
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
        },
    )
}

/// The loop's state between two passes.
pub struct Pass<S: Sys> {
    views: Vec<View<S::Surface>>,
    announced: Value,
    /// The shell's `panes` the copies were last made for.
    panes: Value,
    /// The screen as of the last pass: the same `Arc` as the shared one means nothing was laid out since.
    screen: Arc<Screen>,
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
        core.shared.lock().desktop = look.desktop;
        let mut views = Vec::new();
        let kinds = rescan(&mut views, sys, core, config, look, &Value::Null, false);
        Self {
            views,
            announced: Value::Null,
            panes: Value::Null,
            screen: Arc::default(),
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
        // The screen is taken, not copied (audit 2026-12-17 P10): a pass with nothing laid out since copies nothing.
        let (rescan_asked, reload, folders_told, refused, quit, hold, screen) = {
            let mut s = core.shared.lock();
            (
                std::mem::take(&mut s.rescan),
                std::mem::take(&mut s.reload),
                std::mem::take(&mut s.folders_told),
                std::mem::take(&mut core.registry.lock().refused),
                s.quit,
                s.hold_views,
                Arc::clone(&s.screen),
            )
        };
        if quit {
            return false;
        }
        let laid_out = !Arc::ptr_eq(&screen, &self.screen);
        self.screen = Arc::clone(&screen);
        let Screen {
            blocks,
            popup,
            footers,
            menus,
            view_focus,
            panes,
        } = &*screen;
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
        if rescan_asked || (laid_out && *panes != self.panes) {
            self.kinds = rescan(
                &mut self.views,
                sys,
                core,
                config,
                look,
                panes,
                rescan_asked,
            );
            self.panes = panes.clone();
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
            if !view.loaded
                || reload.contains(&view.key)
                || (folders_told && refused_outside(&view.status))
            {
                view.load(core, WINDOW);
            }
            // A linked view reloads on save (shortcut: polled each pass of the loop, like
            // the terminal's every 500 ms; a file watcher if folders get large).
            if view.dev && poll {
                let now = crate::views::stamp(&view.dir, &view.entry);
                if now.is_some() && now != view.stamp {
                    view.stamp = now;
                    view.load(core, WINDOW);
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
        let list = crate::views::describe(&self.views);
        if list != self.announced {
            // A view that stopped, kept its last good build, or was refused: why, once per change.
            for v in list.as_array().into_iter().flatten().filter(|v| {
                matches!(v["state"].as_str(), Some("stopped" | "stale" | "refused"))
                    && !self.announced.as_array().is_some_and(|a| a.contains(v))
            }) {
                crate::log::warn(
                    &format!("view:{}", v["key"].as_str().unwrap_or_default()),
                    &format!(
                        "{}: {}",
                        v["state"].as_str().unwrap_or_default(),
                        v["detail"]
                            .as_str()
                            .map_or_else(|| v["detail"].to_string(), str::to_owned)
                    ),
                );
            }
            core.shared.lock().views = list.clone();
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
        let menu_px: Vec<super::Rect> = menus
            .iter()
            .map(|m| super::pixels(m, look.unit, dpi))
            .collect();
        let seen = sys.seen();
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
            // Shown while placed in a window that is seen (`desk.self.shown()`); told when that changes.
            crate::views::tell_shown(
                core,
                &view.channel,
                &view.key,
                view.wasm.as_ref(),
                &mut view.told,
                at.is_some() && seen,
            );
            // The shell draws the popup's frame in the main window: the views under it are cut away there,
            // and the popup's own view goes over every other one.
            let is_popup = Some(view.key.as_str()) == popup_key;
            if is_popup && at.is_some() && self.raised.as_deref() != popup_key {
                view.app.raise();
                self.raised = Some(view.key.clone());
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
        if *view_focus != self.focus {
            sys.focus(
                view_focus
                    .as_ref()
                    .and_then(|k| self.views.iter().find(|v| &v.key == k))
                    .map(|v| &v.app),
            );
            self.focus = view_focus.clone();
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
    // No view has a surface here, so none is shown.
    fn seen(&self) -> bool {
        true
    }
}

impl Surface for Never {
    fn load(&mut self, _view: Bundle) -> Result<(), String> {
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

/// Refused only because no session's folder held its file (`outside`, host.rs): worth loading once the node is told
/// the sessions' folders.
fn refused_outside(status: &Status) -> bool {
    matches!(status, Status::Refused(r) if r["outside"] == true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Audit A21: only a refusal for want of a session's folder is tried again after `sessions.folders`.
    #[test]
    fn only_an_outside_refusal_is_tried_again_once_the_folders_are_told() {
        use crate::node::CallError;
        assert!(refused_outside(&Status::Refused(
            json!({ "why": "w", "fix": "f", "outside": true })
        )));
        assert!(!refused_outside(&Status::Refused(
            json!({ "why": "w", "fix": "f" })
        )));
        assert!(!refused_outside(&Status::Ready));
        let shared = parking_lot::Mutex::new(crate::host::Shared::default());
        assert!(crate::host::folders_told(&shared, Err(CallError::fault("no"))).is_err());
        assert!(!shared.lock().folders_told, "a refused post tells nothing");
        assert!(crate::host::folders_told(&shared, Ok(json!({}))).is_ok());
        assert!(shared.lock().folders_told);
    }

    /// What the Mac's window missed: with no surface at all, the shell is still told the views (an empty list, so
    /// its start goes on), and Quit ends the pass.
    #[test]
    fn a_window_with_no_surface_still_lists_the_views_and_quits() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        orrery_config::ade::trust_in_process(home.path());
        let core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        let config = AdeConfig {
            leader: String::new(),
            file: Default::default(),
        };
        let look = Look::cells();
        assert!(core.shared.lock().views.is_null());
        let mut sys = Closed;
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert_eq!(core.shared.lock().views, json!([]));
        core.shared.lock().quit = true;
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
        fn seen(&self) -> bool {
            true
        }
    }

    /// A window that is seen while its flag says so (minimized: not seen).
    struct Seen(std::rc::Rc<std::cell::Cell<bool>>);

    impl Sys for Seen {
        type Surface = Counted;
        fn surface(&mut self, _channel: &HostChannel) -> Result<Counted, String> {
            Ok(Counted(std::rc::Rc::default()))
        }
        fn reload_shell(&mut self, _shell: Bundle) {}
        fn scale(&self) -> u32 {
            96
        }
        fn in_front(&self) -> bool {
            true
        }
        fn focus(&mut self, _view: Option<&Counted>) {}
        fn seen(&self) -> bool {
            self.0.get()
        }
    }

    /// Audit 2026-12-17 P2: every view (a surface's too, not only a pane's) is told whether it is shown, in its props
    /// as a pane's `__pane` is: shown while its block is placed in a window that is seen; not while it has no block
    /// or the window is minimized.
    #[test]
    fn every_view_is_told_whether_it_is_shown_and_a_minimized_window_shows_none() {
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
            "[extension]\napi = \"orrery-ext/2\"\nid = \"fx\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.panel]\nentry = \"panel.tsx\"\nplace = \"sidebar.top\"\n",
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
        let mut look = Look::cells();
        look.desktop = true;
        let window = std::rc::Rc::new(std::cell::Cell::new(true));
        let mut sys = Seen(window.clone());
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        let key = "fx:panel";
        let shown = |core: &Core| {
            core.registry
                .lock()
                .props
                .get(key)
                .map(|p| p[crate::views::SHOWN].clone())
        };
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert_eq!(shown(&core), Some(json!(false)), "no block yet: not shown");
        core.shared.lock().screen_mut().blocks = vec![crate::host::Block {
            key: key.into(),
            x: 0,
            y: 0,
            w: 20,
            h: 10,
        }];
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert_eq!(
            shown(&core),
            Some(json!(true)),
            "placed in a seen window: shown"
        );
        window.set(false);
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert_eq!(
            shown(&core),
            Some(json!(false)),
            "the window minimized: not shown"
        );
        window.set(true);
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert_eq!(shown(&core), Some(json!(true)), "restored: shown again");
        core.shared.lock().screen_mut().blocks.clear();
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert_eq!(
            shown(&core),
            Some(json!(false)),
            "its block gone (another tab in front): not shown"
        );
    }

    /// Audit 2026-12-17 P10: a pass with nothing laid out since the last copies nothing (it holds the very screen the
    /// shell's last post made), and a write to any part of the screen is a new one, seen at the next pass.
    #[test]
    fn a_pass_with_nothing_laid_out_copies_nothing_and_sees_each_write() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        orrery_config::ade::trust_in_process(home.path());
        let core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        let config = AdeConfig {
            leader: String::new(),
            file: Default::default(),
        };
        let mut look = Look::cells();
        look.desktop = true;
        let mut sys = Counting(std::rc::Rc::default());
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert!(
            Arc::ptr_eq(&pass.screen, &core.shared.lock().screen),
            "the pass holds the shared screen, not a copy"
        );
        let held = Arc::clone(&pass.screen);
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert!(
            Arc::ptr_eq(&pass.screen, &held),
            "nothing laid out: the same screen, nothing copied"
        );
        let block = || crate::host::Block {
            key: "fx:panel".into(),
            x: 0,
            y: 0,
            w: 20,
            h: 10,
        };
        let writes: [(&str, Box<dyn Fn(&mut Screen)>); 6] = [
            ("blocks", Box::new(move |s| s.blocks = vec![block()])),
            ("popup", Box::new(move |s| s.popup = Some(block()))),
            ("footers", Box::new(|s| s.footers = vec!["fx:panel".into()])),
            ("menus", Box::new(move |s| s.menus = vec![block()])),
            (
                "view_focus",
                Box::new(|s| s.view_focus = Some("fx:panel".into())),
            ),
            ("panes", Box::new(|s| s.panes = json!([]))),
        ];
        for (name, write) in writes {
            let before = Arc::clone(&pass.screen);
            write(core.shared.lock().screen_mut());
            assert!(
                !Arc::ptr_eq(&before, &core.shared.lock().screen),
                "{name}: written while a pass holds it, a new screen"
            );
            assert!(pass.tick(&mut sys, &core, &config, &look));
            assert!(
                Arc::ptr_eq(&pass.screen, &core.shared.lock().screen),
                "{name}: seen at the next pass"
            );
        }
        assert!(pass.frame.is_some(), "the popup's frame was read");
        assert!(pass.menus_open, "the open menu was read");
        assert_eq!(
            pass.focus.as_deref(),
            Some("fx:panel"),
            "the focus was read"
        );
        assert_eq!(pass.panes, json!([]), "the panes were read");
    }

    impl Surface for Counted {
        fn load(&mut self, _view: Bundle) -> Result<(), String> {
            self.0.set(self.0.get() + 1);
            Ok(())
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
        let look = Look::cells();
        let loads = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut sys = Counting(loads.clone());
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        let mut tick = |rescan: bool| {
            core.shared.lock().rescan = rescan;
            assert!(pass.tick(&mut sys, &core, &config, &look));
            loads.get()
        };
        let first = tick(false);
        assert!(first >= 1, "the installed view loaded");
        assert_eq!(tick(true), first, "nothing new: nothing loads again");
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(
            dir.join("panel.tsx"),
            "export default function V() { return undefined; }\n",
        )
        .unwrap();
        assert_eq!(tick(false), first, "not before the install says so");
        assert_eq!(tick(true), first + 1, "the new version loads in place");
    }

    /// The workspace's extension folder (its `.orrery/extensions`, trusted) and a writer of `fx`'s files beside it,
    /// unpacked there as `orrery install` does before it moves them in. The real home's extensions are only counted
    /// around: every check is on `fx`.
    fn fx_fixture() -> (
        tempfile::TempDir,
        std::path::PathBuf,
        impl Fn(&str) -> std::path::PathBuf,
    ) {
        let home = tempfile::tempdir().unwrap();
        orrery_config::ade::trust_in_process(home.path());
        let root = home
            .path()
            .join(orrery_config::layer::CONFIG_DIR)
            .join("extensions");
        std::fs::create_dir_all(&root).unwrap();
        let base = home.path().to_path_buf();
        let unpack = move |body: &str| {
            let dir = base.join("unpacked");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("orrery.toml"),
                "[extension]\napi = \"orrery-ext/2\"\nid = \"fx\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.panel]\nentry = \"panel.tsx\"\nplace = \"pane.right\"\n",
            )
            .unwrap();
            std::fs::write(dir.join("panel.tsx"), body).unwrap();
            dir
        };
        (home, root, unpack)
    }

    /// The one reload ([`Core::reload_extensions`]) every entry point uses, over the real host and disk: an
    /// extension moved in shows its view, a same-version update loads it again once, the Loaded switch closes it and
    /// brings it back, a removal takes it away. No rescan asked by hand, no restart.
    #[test]
    fn one_reload_shows_updates_switches_and_removes_a_view() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let (home, root, unpack) = fx_fixture();
        let core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        let config = AdeConfig {
            leader: String::new(),
            file: Default::default(),
        };
        let look = Look::cells();
        let loads = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut sys = Counting(loads.clone());
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        let mut tick = || {
            assert!(pass.tick(&mut sys, &core, &config, &look));
            (loads.get(), pass.views().iter().any(|v| v.ext == "fx"))
        };
        let (before, shown) = tick();
        assert!(!shown, "not installed yet");
        // (a) Installed: moved into the folder, then the reload.
        std::fs::rename(
            unpack("export default function V() { return null; }\n"),
            root.join("fx"),
        )
        .unwrap();
        assert_eq!(tick(), (before, false), "nothing before the reload");
        core.reload_extensions();
        let (first, shown) = tick();
        assert!(shown && first == before + 1, "the new view loaded");
        assert_eq!(tick(), (first, true), "and only once");
        // (b) Updated at the same version: loads again once.
        std::thread::sleep(std::time::Duration::from_millis(50));
        let again = unpack("export default function V() { return undefined; }\n");
        std::fs::rename(root.join("fx"), home.path().join("old")).unwrap();
        std::fs::rename(again, root.join("fx")).unwrap();
        core.reload_extensions();
        assert_eq!(tick(), (first + 1, true), "the update loads in place");
        assert_eq!(tick(), (first + 1, true), "once");
        // (d) Turned off with Loaded, then on: closed, then back.
        let local = home.path().join(orrery_config::layer::CONFIG_DIR);
        crate::enabled::set(&local, home.path(), "fx", false, true).unwrap();
        core.reload_extensions();
        assert!(!tick().1, "turned off: its view closed");
        assert!(
            !core.installed().views.iter().any(|i| i.id == "fx"),
            "and no pane of it is offered"
        );
        crate::enabled::set(&local, home.path(), "fx", true, true).unwrap();
        core.reload_extensions();
        let (on, shown) = tick();
        assert!(shown && on == first + 2, "turned on: back and loaded");
        // (c) Removed: gone.
        std::fs::remove_dir_all(root.join("fx")).unwrap();
        core.reload_extensions();
        assert!(!tick().1, "the removed view is gone");
    }

    /// `orrery.extensions.reload`, run as an agent's `orrery command` runs it (the host's action path), is the same
    /// reload: an extension moved in shows its view, and the answer counts the installed extensions.
    #[test]
    fn the_reload_action_shows_an_extension_installed_outside_the_window() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let (home, root, unpack) = fx_fixture();
        let core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        core.serve_reload();
        let config = AdeConfig {
            leader: String::new(),
            file: Default::default(),
        };
        let look = Look::cells();
        let loads = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut sys = Counting(loads.clone());
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        assert!(pass.tick(&mut sys, &core, &config, &look));
        let before = loads.get();
        std::fs::rename(
            unpack("export default function V() { return null; }\n"),
            root.join("fx"),
        )
        .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        core.run_action(
            crate::host::RELOAD_ACTION,
            Value::Null,
            json!({ "kind": "agent" }),
            Box::new(move |r| tx.send(r).unwrap()),
        );
        let answer = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap()
            .unwrap();
        assert!(
            answer["extensions"].as_u64().is_some_and(|n| n >= 1),
            "{answer}"
        );
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert_eq!(loads.get(), before + 1, "its view loaded");
        assert!(pass.views().iter().any(|v| v.ext == "fx"));
    }

    /// Wave 2 (performance): a menu opened took the list from disk each time (9 ms for 15 extensions in release, on
    /// the UI thread). It now takes the list as last read: an extension whose folder is gone is still there until a
    /// reload, which proves no scan ran.
    #[test]
    fn a_menu_opened_reads_no_manifest_again() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let (home, root, unpack) = fx_fixture();
        std::fs::rename(
            unpack("export default function V() { return null; }\n"),
            root.join("fx"),
        )
        .unwrap();
        let core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        assert!(core.installed().with_views().iter().any(|i| i.id == "fx"));
        std::fs::remove_dir_all(root.join("fx")).unwrap();
        assert!(
            core.installed().with_views().iter().any(|i| i.id == "fx"),
            "the list was read from disk again"
        );
        assert_eq!(core.reload_extensions(), core.installed().scanned.len());
        assert!(
            !core.installed().with_views().iter().any(|i| i.id == "fx"),
            "a reload reads it again"
        );
    }

    /// Audit 2026-12-17 P5: opening or closing a pane read every installed manifest from disk again. Now only an
    /// install or a removal does; a pane opened takes the list as last read, and a closed copy's registrations go.
    #[test]
    fn opening_a_pane_reads_no_manifest_and_closing_it_forgets_its_copy() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        orrery_config::ade::trust_in_process(home.path());
        let dir = home
            .path()
            .join(orrery_config::layer::CONFIG_DIR)
            .join("extensions")
            .join("docs");
        std::fs::create_dir_all(dir.join("panes")).unwrap();
        std::fs::write(
            dir.join("orrery.toml"),
            "[extension]\napi = \"orrery-ext/2\"\nid = \"docs\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[pane.editor]\nentry = \"panes/editor.tsx\"\ntitle = \"Docs\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("panes/editor.tsx"),
            "export default function V() { return null; }\n",
        )
        .unwrap();
        let core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        let config = AdeConfig {
            leader: String::new(),
            file: Default::default(),
        };
        let mut look = Look::cells();
        look.desktop = true;
        let mut sys = Counting(std::rc::Rc::default());
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        // The manifest is gone from disk: a pane opened now still gets its copy, from the list as read.
        std::fs::remove_file(dir.join("orrery.toml")).unwrap();
        let key = "docs:editor@p1";
        core.shared.lock().screen_mut().panes =
            json!([{ "key": key, "ext": "docs", "pane": "editor", "id": "p1" }]);
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert!(
            pass.views().iter().any(|v| v.key == key),
            "the copy is made without reading the folder"
        );
        // Closed: its props go with it.
        core.registry
            .lock()
            .props
            .insert(key.to_owned(), json!({ "__pane": {} }));
        core.shared.lock().screen_mut().panes = json!([]);
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert!(!pass.views().iter().any(|v| v.key == key));
        assert!(
            !core.registry.lock().props.contains_key(key),
            "a closed copy's props go"
        );
    }

    /// A view placed in the sidebar (decision 0191): the desktop gets its place and height, the person's `[layout]`
    /// moves and sizes it, and a client with no sidebar gets it at `pane.left`.
    #[test]
    fn a_sidebar_view_is_listed_with_its_place_and_height_and_falls_back_to_the_left_pane() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        orrery_config::ade::trust_in_process(home.path());
        let dir = home
            .path()
            .join(orrery_config::layer::CONFIG_DIR)
            .join("extensions")
            .join("backlog");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("orrery.toml"),
            "[extension]\napi = \"orrery-ext/2\"\nid = \"backlog\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.list]\nentry = \"list.tsx\"\nplace = \"sidebar.top\"\nheight = \"140px\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("list.tsx"),
            "export default function V() { return null; }\n",
        )
        .unwrap();
        let core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        let listed = |config: &AdeConfig, desktop: bool| {
            let mut look = Look::cells();
            look.desktop = desktop;
            let mut sys = Counting(std::rc::Rc::default());
            let mut pass = Pass::new(&mut sys, &core, config, &look);
            assert!(pass.tick(&mut sys, &core, config, &look));
            let views = core.shared.lock().views.clone();
            let v = views
                .as_array()
                .and_then(|l| l.iter().find(|v| v["key"] == "backlog:list"))
                .cloned()
                .expect("listed");
            pass.close();
            (
                v["place"].as_str().unwrap_or_default().to_owned(),
                v["height"].as_str().unwrap_or_default().to_owned(),
            )
        };
        let plain = AdeConfig {
            leader: String::new(),
            file: Default::default(),
        };
        assert_eq!(listed(&plain, true), ("sidebar.top".into(), "140px".into()));
        let moved = AdeConfig {
            leader: String::new(),
            file: orrery_config::ade::AdeConfig::parse(
                "[layout]\nsidebar-bottom = [\"backlog:list\"]\n[layout.height]\n\"backlog:list\" = \"30%\"\n",
                "t",
            )
            .unwrap(),
        };
        assert_eq!(
            listed(&moved, true),
            ("sidebar.bottom".into(), "30%".into())
        );
        assert_eq!(
            listed(&plain, false).0,
            "pane.left",
            "no sidebar: the left pane"
        );
    }
}
