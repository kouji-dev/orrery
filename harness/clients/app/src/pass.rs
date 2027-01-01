//! The window's loop, the same on every system (`window.rs` runs it): what the shell asked since the last pass
//! is done here, and every call into the system goes through [`Sys`] and [`Surface`], one implementation per
//! system. A duty the loop gains is a method there, so a system that lacks it does not compile: it is never
//! silently missing (the Mac's window once waited for ever for a views list only Windows' loop sent).
//!
//! Limits: the keys, the tray, the updater and the Start-menu shortcut are still Windows' own, in its loop; a
//! system whose window embeds no child view yet refuses [`Sys::surface`], and its views are listed as not shown. Whether the shell
//! hangs is judged only when a quit is asked ([`Core::ask_quit`]): the ✕ of a shell that hangs does nothing.

use nsh_engine::{Bundle, HostChannel};
use serde_json::{Value, json};

use super::{Cut, Look, Rect};
use crate::{
    host::{Core, Screen},
    layout::AdeConfig,
    views::{Placed, Status, View},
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
    /// The window in front of the others, shown again when it is minimized or hidden.
    fn come_forward(&mut self);
    /// The system's own box, since the shell draws none: `text`, then OK (true) or Cancel, the default.
    fn ask_hung(&mut self, text: &str) -> bool;
}

/// How long the shell has to say it heard a quit ([`Core::ask_quit`]): past it, it hangs or never drew.
pub const QUIT_ANSWER: std::time::Duration = std::time::Duration::from_secs(3);

/// What the shell hears of a press (`view.focus`); `had`: a view had the keys before it. Nothing of
/// - a footer row, whose press leaves the keys where the shell has them;
/// - a press on a popup's own frame: the popup keeps them;
/// - a press in an open box or menu that has them already: the box remembers which view had them before.
fn press_told(screen: &Screen, had: bool, view: Option<&str>, at: (f64, f64)) -> Option<Value> {
    match view {
        Some(key) if screen.footers.iter().any(|f| f == key) => None,
        Some(key) => Some(json!({ "key": key })),
        None if screen.popup.is_some() => None,
        None if screen.menus.is_empty() => Some(json!({ "key": null, "x": at.0, "y": at.1 })),
        None => had.then(|| json!({ "key": null })),
    }
}

/// A quit the shell did not hear in time: whether the app ends. Not over unsaved files without a yes.
fn quit_unheard<S: Sys>(sys: &mut S, core: &Core) -> bool {
    let names = {
        let mut s = core.shared.lock();
        if s.quit_asked.is_none_or(|at| at.elapsed() < QUIT_ANSWER) {
            return false;
        }
        s.quit_asked = None;
        s.unsaved.clone().unwrap_or_default().names
    };
    let what = match &names[..] {
        [] => {
            crate::log::warn(
                "host",
                "quit: the window does not answer, nothing is unsaved",
            );
            return true;
        }
        [one] => format!("{one} has"),
        [first, rest @ ..] => format!("{first} and {} more have", rest.len()),
    };
    let yes = sys.ask_hung(&format!(
        "Orrery's window does not answer. {what} unsaved changes. Quit and drop them?"
    ));
    let said = if yes { "dropped" } else { "kept, not quit" };
    crate::log::warn(
        "host",
        &format!("quit: the window does not answer, {what} unsaved changes: {said}"),
    );
    yes
}

/// One view's surface: a child of the window running the view's bundle.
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
    /// Its rectangle less its round corners and what the shell draws over it (a popup's frame, a menu, a card); whole with none.
    fn clip(&mut self, cut: Option<&Cut>);
    /// Stopped and gone.
    fn close(self);
}

/// The client's `orrery.serveLocal` (the desktop's loopback file server, decision 0181), served to a pane copy whose
/// extension lists `file` under `[requires] web`. A client that sets none gives no copy the call.
pub type ServeLocal = std::sync::Arc<dyn Fn(nsh_engine::HostCall) + Send + Sync>;
pub(crate) static SERVE_LOCAL: std::sync::OnceLock<ServeLocal> = std::sync::OnceLock::new();

/// Sets the client's `orrery.serveLocal` for pane copies (once; a second call is ignored).
pub fn serve_local(handler: ServeLocal) {
    let _ = SERVE_LOCAL.set(handler);
}

/// The window's views ([`crate::views::rescan`]): where each goes, its height and its surface.
fn rescan<S: Sys>(
    list: &mut Vec<View<S::Surface>>,
    sys: &mut S,
    core: &Core,
    config: &AdeConfig,
    wanted: &Value,
    installed_again: bool,
) -> Value {
    crate::views::rescan(
        list,
        core,
        wanted,
        installed_again,
        |key, decl| {
            let (place, order) = config.place(key, decl.place.as_str());
            Placed {
                place,
                order,
                height: Some(config.height(key, decl.height).to_string()),
            }
        },
        |key, ext, surface| {
            let channel = HostChannel::new();
            // As the shell's: a view's text takes the window's colour and font from these.
            let mut params = serde_json::Map::new();
            params.insert("window".into(), json!(true));
            params.insert("desktop".into(), json!(true));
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
    /// The shell was told that another app is in front of the menu open now.
    menu_away: bool,
    shell_stamp: Option<std::time::SystemTime>,
}

impl<S: Sys> Pass<S> {
    /// The views found and given their surfaces; nothing loaded yet.
    pub fn new(sys: &mut S, core: &Core, config: &AdeConfig, look: &Look) -> Self {
        let mut views = Vec::new();
        let kinds = rescan(&mut views, sys, core, config, &Value::Null, false);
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
            menu_away: false,
            shell_stamp: look.stamp.as_ref().and_then(|stamp| stamp()),
        }
    }

    pub fn views(&self) -> &[View<S::Surface>] {
        &self.views
    }

    /// The person pressed in this view, or in the shell at this point of it (`at`, in its points): the shell hears it
    /// ([`press_told`]), since which pane has the frame, and whose the chords are, is its to say.
    pub fn pressed(&mut self, core: &Core, view: Option<&str>, at: (f64, f64)) {
        let had = self.focus.is_some();
        self.keys_moved(core, view);
        let screen = Arc::clone(&core.shared.lock().screen);
        if let Some(told) = press_told(&screen, had, view, at) {
            let _ = core.shell.send("view.focus", told);
        }
    }

    /// This view has the keys (none: the shell), as the system says. Kept as if the shell had said so, and not given
    /// again: that would take them from a page inside the view.
    pub fn keys_moved(&mut self, core: &Core, view: Option<&str>) {
        if self.focus.as_deref() == view {
            return;
        }
        self.focus = view.map(str::to_owned);
        core.shared
            .lock()
            .screen_mut()
            .view_focus
            .clone_from(&self.focus);
    }

    /// The system's focus is now in this view's window (none: in the shell's). It only takes the keys away from the view
    /// that had them: a view can focus itself, and that is no press. True when the shell must have them back: it has a
    /// menu or a box open, and what is typed for it would go into the view (an editor that focuses itself as it loads).
    #[must_use]
    pub fn keys_left(&mut self, core: &Core, holder: Option<&str>) -> bool {
        if self.focus.as_deref() == holder {
            return false;
        }
        self.keys_moved(core, None);
        if holder.is_none() {
            let _ = core.shell.send("view.focus", json!({ "key": null }));
        }
        holder.is_some() && self.menus_open
    }

    /// One pass, every 50 ms or sooner: false when the app was asked to quit.
    pub fn tick(&mut self, sys: &mut S, core: &Core, config: &AdeConfig, look: &Look) -> bool {
        // The screen is taken, not copied (audit 2026-12-17 P10): a pass with nothing laid out since copies nothing.
        let (rescan_asked, reload, folders_told, refused, front, quit, hold, screen) = {
            let mut s = core.shared.lock();
            (
                std::mem::take(&mut s.rescan),
                std::mem::take(&mut s.reload),
                std::mem::take(&mut s.folders_told),
                std::mem::take(&mut core.registry.lock().refused),
                std::mem::take(&mut s.front),
                s.quit,
                s.hold_views,
                Arc::clone(&s.screen),
            )
        };
        if front {
            sys.come_forward();
        }
        if quit || quit_unheard(sys, core) {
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
            self.menu_away = false;
        }
        self.menus_open = !menus.is_empty() && !self.menu_asked;
        // The window lost the focus (another app, a click on the desktop): a menu closes, as the system's does. A box
        // someone writes in stays, so it still counts as open and a press on a view closes it.
        if self.menus_open {
            let away = !sys.in_front();
            if away && !self.menu_away {
                let _ = core.shell.send("menu.close", json!({ "away": true }));
            }
            self.menu_away = away;
        }
        if rescan_asked || (laid_out && *panes != self.panes) {
            self.kinds = rescan(&mut self.views, sys, core, config, panes, rescan_asked);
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
                view.load(core);
            }
            // A linked view reloads on save (shortcut: polled each pass of the loop, every
            // 500 ms; a file watcher if folders get large).
            if view.dev && poll {
                let now = crate::views::stamp(&view.dir, &view.entry);
                if now.is_some() && now != view.stamp {
                    view.stamp = now;
                    view.load(core);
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
        self.frame = popup.as_ref().map(|p| super::pixels(p, dpi));
        let popup_key = popup.as_ref().map(|p| p.key.as_str());
        if popup_key.is_none() {
            self.raised = None;
        }
        let frame_round = popup.as_ref().map_or([0; 4], |p| super::corners(p, dpi));
        let menu_px: Vec<(Rect, super::Corners)> = menus
            .iter()
            .map(|m| (super::pixels(m, dpi), super::corners(m, dpi)))
            .collect();
        let seen = sys.seen();
        for view in &mut self.views {
            let block = blocks.iter().find(|b| b.key == view.key).filter(|_| {
                matches!(
                    view.status,
                    Status::Ready | Status::Stale(_) | Status::Building
                )
            });
            let at = block.map(|b| super::pixels(b, dpi));
            let round = block.map_or([0; 4], |b| super::corners(b, dpi));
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
                let mut holes: Vec<(Rect, super::Corners)> = menu_px
                    .iter()
                    .filter_map(|(m, c)| Some((super::hole(r, *m)?, *c)))
                    .collect();
                if !is_popup
                    && !footers.contains(&view.key)
                    && let Some(h) = self.frame.and_then(|f| super::hole(r, f))
                {
                    holes.push((h, frame_round));
                }
                (!holes.is_empty() || round != [0; 4]).then_some(Cut {
                    size: (r.2, r.3),
                    round,
                    holes,
                })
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
    // No tray, menu or key of its own asks a quit here.
    fn come_forward(&mut self) {}
    fn ask_hung(&mut self, _text: &str) -> bool {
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
    fn clip(&mut self, _cut: Option<&Cut>) {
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
        crate::agent_ask::end();
        crate::stored::finish();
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

    fn look() -> Look {
        Look::new("test", Arc::new(|| Err("no shell here".to_owned())))
    }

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
        let look = look();
        assert!(core.shared.lock().views.is_null());
        let mut sys = Closed;
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert_eq!(core.shared.lock().views, json!([]));
        core.shared.lock().quit = true;
        assert!(!pass.tick(&mut sys, &core, &config, &look));
    }

    /// Decision 0217: only the view the person pressed may open a box. The window says where the keys went, and a pass
    /// after it gives them to nobody again; the shell can still take them.
    #[test]
    fn the_view_that_was_pressed_has_the_keys_until_the_shell_is() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        orrery_config::ade::trust_in_process(home.path());
        let mut core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        core.home = Some(home.path().to_path_buf());
        let config = AdeConfig {
            leader: String::new(),
            file: Default::default(),
        };
        let look = look();
        let given = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut sys = Keys(given.clone());
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        // Whether a view's `threads.write` is refused for want of the keys, before anything else is looked at.
        let refused = |key: &str| {
            let got = Arc::new(parking_lot::Mutex::new(None));
            let keep = Arc::clone(&got);
            let d = json!({ "op": "threads", "ask": "write", "session": "none" });
            let reply = Box::new(move |r: Result<Value, String>| *keep.lock() = r.err());
            core.view_app(key, "fx", d, reply);
            crate::stored::settle();
            let why = got.lock().take().unwrap_or_default();
            why.contains("does not have the keys")
        };
        assert!(refused("fx:panel"), "never pressed");
        assert!(!pass.keys_left(&core, Some("fx:panel")));
        assert!(refused("fx:panel"), "it focused itself");
        pass.menus_open = true;
        assert!(
            pass.keys_left(&core, Some("fx:panel")),
            "under an open box: the shell takes them back"
        );
        assert!(!pass.keys_left(&core, None), "the shell has them");
        pass.keys_moved(&core, Some("fx:panel"));
        assert!(!pass.keys_left(&core, Some("fx:panel")), "it was pressed");
        pass.menus_open = false;
        assert!(!refused("fx:panel"));
        assert!(refused("fx:other"), "another view was pressed");
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert_eq!(given.get(), 0, "the view has them already");
        pass.keys_moved(&core, None);
        assert!(refused("fx:panel"), "the shell was pressed");
        pass.keys_moved(&core, Some("fx:panel"));
        assert!(!pass.keys_left(&core, Some("fx:other")));
        assert!(refused("fx:panel"), "another window has the focus");
        assert!(refused("fx:other"), "and was not pressed");
        // The shell takes them for a box of its own: given to it, once.
        pass.keys_moved(&core, Some("fx:panel"));
        core.shared.lock().screen_mut().view_focus = None;
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert_eq!(given.get(), 1);
        assert!(refused("fx:panel"));
    }

    /// Nobody told the shell which view was pressed once the terminal client was gone: its frame and its chords stayed
    /// on the terminal beside it.
    #[test]
    fn the_shell_hears_where_the_person_pressed() {
        let block = crate::host::Block {
            key: "menu".into(),
            x: 0,
            y: 0,
            w: 20,
            h: 10,
            ..Default::default()
        };
        let at = (12.0, 40.0);
        let mut screen = Screen {
            footers: vec!["perf:row".into()],
            ..Screen::default()
        };
        let files = Some(json!({ "key": "files:tree@1" }));
        assert_eq!(press_told(&screen, false, Some("files:tree@1"), at), files);
        assert_eq!(press_told(&screen, true, Some("perf:row"), at), None);
        // In the shell each time, a view's keys or not: the pane pressed may be another one.
        let shell = Some(json!({ "key": null, "x": 12.0, "y": 40.0 }));
        for had in [true, false] {
            assert_eq!(press_told(&screen, had, None, at), shell);
        }
        // Under an open menu or box the point is not the pane's, and the box keeps which view had the keys.
        screen.menus = vec![block.clone()];
        assert_eq!(
            press_told(&screen, true, None, at),
            Some(json!({ "key": null }))
        );
        assert_eq!(press_told(&screen, false, None, at), None);
        assert_eq!(press_told(&screen, false, Some("files:tree@1"), at), files);
        screen.popup = Some(block);
        assert_eq!(press_told(&screen, true, None, at), None);
    }

    /// Another app in front closes a menu, and leaves what the shell keeps open to a press on a view.
    #[test]
    fn another_app_in_front_is_told_once_and_leaves_it_open() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        let core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        let config = AdeConfig {
            leader: String::new(),
            file: Default::default(),
        };
        let look = look();
        let front = std::rc::Rc::new(std::cell::Cell::new(true));
        let mut sys = Seen(front.clone());
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        let block = crate::host::Block {
            key: "comments".into(),
            x: 0,
            y: 0,
            w: 20,
            h: 10,
            ..Default::default()
        };
        core.shared.lock().screen_mut().menus = vec![block];
        for (in_front, told) in [(true, false), (false, true), (false, true), (true, false)] {
            front.set(in_front);
            assert!(pass.tick(&mut sys, &core, &config, &look));
            assert_eq!((pass.menus_open, pass.menu_away), (true, told));
        }
        front.set(false);
        assert!(pass.tick(&mut sys, &core, &config, &look));
        core.shared.lock().screen_mut().menus.clear();
        assert!(pass.tick(&mut sys, &core, &config, &look));
        assert_eq!((pass.menus_open, pass.menu_away), (false, false));
    }

    /// A window that counts how often the keys are given.
    struct Keys(std::rc::Rc<std::cell::Cell<usize>>);

    impl Sys for Keys {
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
        fn focus(&mut self, _view: Option<&Counted>) {
            self.0.set(self.0.get() + 1);
        }
        fn seen(&self) -> bool {
            true
        }
        fn come_forward(&mut self) {}
        fn ask_hung(&mut self, _text: &str) -> bool {
            unreachable!("no quit is asked")
        }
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
        fn come_forward(&mut self) {}
        fn ask_hung(&mut self, _text: &str) -> bool {
            unreachable!("no quit is asked")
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
            self.0.get()
        }
        fn focus(&mut self, _view: Option<&Counted>) {}
        fn seen(&self) -> bool {
            self.0.get()
        }
        fn come_forward(&mut self) {}
        fn ask_hung(&mut self, _text: &str) -> bool {
            unreachable!("no quit is asked")
        }
    }

    /// A window whose system box is answered `yes`, and what it asked.
    struct Boxed {
        yes: bool,
        /// How often it came in front.
        front: u32,
        asked: Vec<String>,
    }

    impl Sys for Boxed {
        type Surface = Never;
        fn surface(&mut self, _channel: &HostChannel) -> Result<Never, String> {
            Err("no surface".to_owned())
        }
        fn reload_shell(&mut self, _shell: Bundle) {}
        fn scale(&self) -> u32 {
            96
        }
        fn in_front(&self) -> bool {
            true
        }
        fn focus(&mut self, _view: Option<&Never>) {}
        fn seen(&self) -> bool {
            true
        }
        fn come_forward(&mut self) {
            self.front += 1;
        }
        fn ask_hung(&mut self, text: &str) -> bool {
            self.asked.push(text.to_owned());
            self.yes
        }
    }

    /// Passes of a window whose shell was asked to quit `QUIT_ANSWER` ago, with `unsaved` last said: whether the first
    /// one goes on, whether the next does, and what the system's box asked. `heard`: the shell said so in time.
    fn quit_late(unsaved: Option<&[&str]>, yes: bool, heard: bool) -> (bool, bool, Vec<String>) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        let core = Core::new(rt.handle().clone(), home.path().to_path_buf());
        let config = AdeConfig {
            leader: String::new(),
            file: Default::default(),
        };
        let look = look();
        let mut sys = Boxed {
            yes,
            front: 0,
            asked: vec![],
        };
        let mut pass = Pass::new(&mut sys, &core, &config, &look);
        core.shared.lock().unsaved = unsaved.map(|names| crate::host::Unsaved {
            names: names.iter().map(|n| (*n).to_owned()).collect(),
            rev: 1,
        });
        core.ask_quit();
        assert!(
            pass.tick(&mut sys, &core, &config, &look),
            "it has time to answer"
        );
        core.shared.lock().quit_asked = (!heard).then(|| {
            std::time::Instant::now()
                .checked_sub(QUIT_ANSWER)
                .expect("the clock is past it")
        });
        let first = pass.tick(&mut sys, &core, &config, &look);
        let next = pass.tick(&mut sys, &core, &config, &look);
        assert_eq!(sys.front, 1, "in front once, heard or not");
        (first, next, sys.asked)
    }

    #[test]
    fn a_shell_that_does_not_answer_quit_is_ended_when_nothing_is_unsaved() {
        for unsaved in [None, Some(&[][..])] {
            let (goes_on, _, asked) = quit_late(unsaved, false, false);
            assert!(!goes_on, "ended: {unsaved:?}");
            assert!(asked.is_empty(), "nothing to ask about: {asked:?}");
        }
    }

    #[test]
    fn a_shell_that_does_not_answer_asks_in_the_systems_box_when_something_is() {
        let (goes_on, next, asked) = quit_late(Some(&["a.ts"]), false, false);
        assert!(
            goes_on && next,
            "Cancel keeps the window, and is not asked again"
        );
        assert_eq!(
            asked,
            ["Orrery's window does not answer. a.ts has unsaved changes. Quit and drop them?"]
        );
        let (goes_on, _, asked) = quit_late(Some(&["a.ts", "b.ts", "c.ts"]), true, false);
        assert!(!goes_on, "OK ends it");
        assert!(
            asked[0].contains("a.ts and 2 more have unsaved changes."),
            "{asked:?}"
        );
    }

    #[test]
    fn a_shell_that_heard_is_not_ended() {
        let (goes_on, next, asked) = quit_late(Some(&["a.ts"]), true, true);
        assert!(goes_on && next && asked.is_empty());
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
        let look = look();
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
            ..Default::default()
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
        let look = look();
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
            ..Default::default()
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
        fn clip(&mut self, _cut: Option<&Cut>) {}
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
        let look = look();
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
        let look = look();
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
        let look = look();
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
        let look = look();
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
    fn a_sidebar_view_is_listed_with_its_place_and_height() {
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
        let listed = |config: &AdeConfig| {
            let look = look();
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
        assert_eq!(listed(&plain), ("sidebar.top".into(), "140px".into()));
        let moved = AdeConfig {
            leader: String::new(),
            file: orrery_config::ade::AdeConfig::parse(
                "[layout]\nsidebar-bottom = [\"backlog:list\"]\n[layout.height]\n\"backlog:list\" = \"30%\"\n",
                "t",
            )
            .unwrap(),
        };
        assert_eq!(listed(&moved), ("sidebar.bottom".into(), "30%".into()));
    }
}
