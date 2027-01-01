//! The desktop's window (decisions 0141 §1, 0152, 0163), on each system's own backend.
//!
//! On Windows the app runs its own message loop: the shell is the top-level
//! view, each extension's view a child window placed over the block the
//! shell laid out for it, and the tray a hidden child (`crate::tray`).
//!
//! The loop itself is `pass.rs`, the same on every system: each implements its `Sys` here, and nothing else.
//!
//! On macOS nsh's own runner opens the window and the pass runs on its main thread: each view is a child `NSView`
//! (`mac::Sys`). shortcut: on Linux the pass runs beside the window with no surface (`pass::Closed`), so the
//! window runs the shell alone until that backend embeds child views.

use crate::host::{Block, Core};
use crate::layout::AdeConfig;

// Declared here, not in lib.rs (stream ownership); `crate::window::tray`.
#[path = "pass.rs"]
pub mod pass;
#[path = "tray.rs"]
pub mod tray;

/// A block (in points) as a child window's rectangle in pixels at `dpi`.
pub fn pixels(b: &Block, dpi: u32) -> (i32, i32, i32, i32) {
    let px = |n: u16| (u32::from(n) * dpi / 96) as i32;
    (px(b.x), px(b.y), px(b.w), px(b.h))
}

/// The shell's bundle, made when the window opens and again when [`Look::stamp`] moves.
pub type ShellSource = std::sync::Arc<dyn Fn() -> Result<nsh_engine::Bundle, String> + Send + Sync>;

/// What the program that opens the window gives it.
#[derive(Clone)]
pub struct Look {
    pub title: String,
    /// The taskbar groups a client's windows by it.
    pub app_id: String,
    /// The window's first size in points; the backend's own when `None`.
    pub size: Option<(i32, i32)>,
    pub shell: ShellSource,
    /// When the shell's sources last changed (`--dev`): the shell loads again when it moves.
    pub stamp: Option<std::sync::Arc<dyn Fn() -> Option<std::time::SystemTime> + Send + Sync>>,
    /// `--dev`: a file whose lines reach the shell as `dev.run` events, then it is deleted. A state of the
    /// window is reached with no key and no click, so a check never takes the person's keyboard.
    pub commands: Option<std::path::PathBuf>,
    /// The window's icon, an `.ico` file, for an executable that carries none (the installer puts
    /// `orrery.ico` beside the desktop app). Windows only.
    pub icon: Option<std::path::PathBuf>,
}

impl Look {
    /// A window titled Orrery running `shell`, everything else the backend's own.
    pub fn new(app_id: &str, shell: ShellSource) -> Self {
        Self {
            title: "Orrery".to_owned(),
            app_id: app_id.to_owned(),
            size: None,
            shell,
            stamp: None,
            commands: None,
            icon: None,
        }
    }
}

/// A rectangle in pixels: x, y, width, height.
pub(crate) type Rect = (i32, i32, i32, i32);

/// Whether a point (the main window's client pixels) lies outside `r`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn outside(r: Rect, x: i32, y: i32) -> bool {
    x < r.0 || y < r.1 || x >= r.0 + r.2 || y >= r.1 + r.3
}

/// The corners' radii of a rectangle in pixels, from the top left on, clockwise.
pub type Corners = [i32; 4];

/// `b`'s corners on a screen of `dpi`.
pub fn corners(b: &Block, dpi: u32) -> Corners {
    b.round.map(|r| (u32::from(r) * dpi / 96) as i32)
}

/// What a view's window shows of its rectangle.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cut {
    pub size: (i32, i32),
    /// Its own corners: the round frame it fills shows there.
    pub round: Corners,
    /// The cards over it, relative to it, each with its corners: what is under one's corner stays the view's.
    pub holes: Vec<(Rect, Corners)>,
}

/// `frame` relative to a view window at `view`, whole, so that its corners stay where they are; `None` when they do
/// not meet.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn hole(view: Rect, frame: Rect) -> Option<Rect> {
    let (l, t) = (frame.0.max(view.0), frame.1.max(view.1));
    let (r, b) = (
        (frame.0 + frame.2).min(view.0 + view.2),
        (frame.1 + frame.3).min(view.1 + view.3),
    );
    (l < r && t < b).then_some((frame.0 - view.0, frame.1 - view.1, frame.2, frame.3))
}

/// A virtual key that types no character, named as the terminal's `key_name` names it; `None` for the rest.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn vk_name(vk: u16) -> Option<String> {
    let name = match vk {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x1B => "Escape",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "ArrowLeft",
        0x26 => "ArrowUp",
        0x27 => "ArrowRight",
        0x28 => "ArrowDown",
        0x2D => "Insert",
        0x2E => "Delete",
        0x70..=0x87 => return Some(format!("F{}", vk - 0x6F)),
        _ => return None,
    };
    Some(name.to_owned())
}

/// A key press as `[keys.bind]` spells a chord (`ctrl+shift+p`, `alt+1`, `f12`, `ctrl+up`): what the window
/// compares with the chords the shell listens for. `name` is the key as [`vk_name`] or the keyboard names it.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn chord_name(name: &str, ctrl: bool, alt: bool, shift: bool) -> String {
    let key = match name {
        " " => "space".to_owned(),
        // `+` joins a chord's parts, so the key has a name; `-` is written as it is (`ctrl+-`).
        "+" => "plus".to_owned(),
        n => n.strip_prefix("Arrow").unwrap_or(n).to_ascii_lowercase(),
    };
    [(ctrl, "ctrl+"), (alt, "alt+"), (shift, "shift+")]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, m)| *m)
        .chain([key.as_str()])
        .collect()
}

/// A key as AppKit gives its character (`charactersIgnoringModifiers`), named as [`vk_name`] names it: the arrows and
/// the other keys that type nothing are in Unicode's private area there. `None` for a control character.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn mac_key_name(c: char) -> Option<String> {
    let name = match u32::from(c) {
        0x03 | 0x0D => "Enter",
        0x09 | 0x19 => "Tab",
        0x1B => "Escape",
        0x7F => "Backspace",
        0xF700 => "ArrowUp",
        0xF701 => "ArrowDown",
        0xF702 => "ArrowLeft",
        0xF703 => "ArrowRight",
        n @ 0xF704..=0xF71B => return Some(format!("F{}", n - 0xF703)),
        0xF727 => "Insert",
        0xF728 => "Delete",
        0xF729 => "Home",
        0xF72B => "End",
        0xF72C => "PageUp",
        0xF72D => "PageDown",
        n if n < 0x20 => return None,
        _ => return Some(c.to_string()),
    };
    Some(name.to_owned())
}

/// One key through the leader (decision 0146 §3), as the terminal does it: `Some(key)` goes to the shell as
/// `leader` (`None` = the leader itself) and the key is swallowed; `None` lets it through.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn leader_step(pending: &mut bool, is_leader: bool, name: &str) -> Option<Option<String>> {
    if std::mem::take(pending) {
        // Twice: the view with the keys gets it.
        return (!is_leader).then(|| Some(name.to_owned()));
    }
    *pending = is_leader;
    is_leader.then_some(None)
}

/// How long the loop waits for a message when none comes (audit 2026-12-17 P10): a tick every 50 ms while the window
/// is seen, every 500 ms while it is minimized or hidden in the tray. A message wakes it at once either way.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn idle_wait_ms(seen: bool) -> u32 {
    if seen { 50 } else { 500 }
}

/// The window, as `look` says.
#[cfg(windows)]
pub fn run_as(core: &Core, config: &AdeConfig, look: Look) -> std::process::ExitCode {
    win::detach_console();
    let (core, config) = (core.clone(), config.clone());
    let (done, ended) = std::sync::mpsc::channel();
    // As nsh's `run_app`: the UI on a thread of its own, which never ends; this
    // thread ends the process, so the graphics devices are never torn down
    // under the loader lock (a driver hang that leaves the process behind).
    let ui = std::thread::Builder::new()
        .name("orrery-ui".into())
        .stack_size(8 << 20)
        .spawn(move || {
            let code = win::run(&core, &config, &look);
            let _ = done.send(code);
            loop {
                std::thread::park();
            }
        });
    if let Err(e) = ui {
        eprintln!("orrery-desktop: could not start the window's thread: {e}");
        return std::process::ExitCode::FAILURE;
    }
    let code = ended.recv().unwrap_or(1);
    crate::agent_ask::end();
    crate::stored::finish();
    std::process::exit(code)
}

/// macOS: nsh's runner opens the window and owns its loop. Each view is a child `NSView` over the window's content,
/// as a child window is on Windows, and the pass runs on the main thread, 20 times a second.
///
/// shortcut: a view is hidden whole while the shell draws over a part of it (a popup's frame, an open menu), where
/// Windows cuts only that part away: a layer mask would not let the clicks through to the shell.
#[cfg(target_os = "macos")]
mod mac {
    use std::{cell::RefCell, rc::Rc};

    use nsh_engine::{Bundle, HostChannel};
    use nsh_platform_macos::{
        App, AppOptions, AppView,
        objc2::{MainThreadMarker, rc::Retained},
        objc2_app_kit::{
            NSAlert, NSAlertSecondButtonReturn, NSApplication, NSAutoresizingMaskOptions,
            NSResponder, NSView, NSWindow, NSWindowOrderingMode,
        },
        objc2_foundation::{NSPoint, NSRect, NSSize, NSString},
    };

    use super::{Cut, Look, Rect, pass};
    use crate::{host::Core, layout::AdeConfig};

    struct Sys {
        mtm: MainThreadMarker,
        window: Retained<NSWindow>,
        /// The window's content: the shell's own view, and the parent of every view's.
        content: Retained<NSView>,
        app_id: String,
        /// Who had the keys before a view took them: given back when the shell asks for them.
        shell_keys: Option<Retained<NSResponder>>,
        on_view: bool,
    }

    /// A view's own `NSView`, over the shell's.
    struct Child {
        app: Rc<AppView>,
        view: Retained<NSView>,
        content: Retained<NSView>,
        placed: bool,
        cut: bool,
    }

    impl Child {
        fn show(&self) {
            self.view.setHidden(!self.placed || self.cut);
        }
    }

    impl pass::Sys for Sys {
        type Surface = Child;
        fn surface(&mut self, channel: &HostChannel) -> Result<Child, String> {
            let options = AppOptions {
                app_id: self.app_id.clone(),
                host: channel.clone(),
                size: (1, 1),
                ..AppOptions::default()
            };
            let app = AppView::new(self.mtm, options);
            let view = app.view();
            // Its place and size are the shell's to say (`place`); between two, it keeps its distance to the top.
            view.setAutoresizingMask(if self.content.isFlipped() {
                NSAutoresizingMaskOptions::ViewMaxYMargin
            } else {
                NSAutoresizingMaskOptions::ViewMinYMargin
            });
            view.setHidden(true);
            self.content
                .addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Above, None);
            Ok(Child {
                app,
                view,
                content: self.content.clone(),
                placed: false,
                cut: false,
            })
        }
        // `--dev` reloads the shell on Windows only: nsh's runner holds this window's shell.
        fn reload_shell(&mut self, _shell: Bundle) {}
        // A block's rectangle is in points here, and AppKit places in points.
        fn scale(&self) -> u32 {
            96
        }
        fn in_front(&self) -> bool {
            NSApplication::sharedApplication(self.mtm).isActive()
        }
        fn focus(&mut self, view: Option<&Child>) {
            match view {
                Some(child) => {
                    if !self.on_view {
                        self.shell_keys = self.window.firstResponder();
                        self.on_view = true;
                    }
                    // The surface inside the view's container takes the keys.
                    if let Some(inner) = child.view.subviews().to_vec().into_iter().next() {
                        let inner: &NSResponder = &inner;
                        self.window.makeFirstResponder(Some(inner));
                    }
                }
                None => {
                    if self.on_view
                        && let Some(shell) = self.shell_keys.take()
                    {
                        self.window.makeFirstResponder(Some(&*shell));
                    }
                    self.on_view = false;
                }
            }
        }
        fn seen(&self) -> bool {
            self.window.isVisible() && !self.window.isMiniaturized()
        }
        fn come_forward(&mut self) {
            NSApplication::sharedApplication(self.mtm).activate();
            if self.window.isMiniaturized() {
                self.window.deminiaturize(None);
            }
            self.window.makeKeyAndOrderFront(None);
        }
        fn ask_hung(&mut self, text: &str) -> bool {
            let alert = NSAlert::new(self.mtm);
            alert.setMessageText(&NSString::from_str(text));
            // The first is the default.
            alert.addButtonWithTitle(&NSString::from_str("Cancel"));
            alert.addButtonWithTitle(&NSString::from_str("OK"));
            alert.runModal() == NSAlertSecondButtonReturn
        }
    }

    impl pass::Surface for Child {
        fn load(&mut self, view: Bundle) -> Result<(), String> {
            self.app.load(App::Js(view));
            Ok(())
        }
        fn place(&mut self, at: Option<Rect>) {
            if let Some((x, y, w, h)) = at {
                let (x, y, w, h) = (f64::from(x), f64::from(y), f64::from(w), f64::from(h));
                // A block counts from the top; AppKit from the bottom unless the parent is flipped.
                let y = if self.content.isFlipped() {
                    y
                } else {
                    self.content.bounds().size.height - y - h
                };
                self.view
                    .setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)));
            }
            self.placed = at.is_some();
            self.show();
        }
        fn raise(&mut self) {
            // Added again, it goes over its siblings.
            self.content.addSubview_positioned_relativeTo(
                &self.view,
                NSWindowOrderingMode::Above,
                None,
            );
        }
        /// shortcut: its own round corners stay square here; a layer's `maskedCorners` would round them.
        fn clip(&mut self, cut: Option<&Cut>) {
            self.cut = cut.is_some_and(|c| !c.holes.is_empty());
            self.show();
        }
        fn close(self) {
            self.app.stop();
            self.view.removeFromSuperview();
        }
    }

    /// The pass's state: on the main thread only, where AppKit's views live.
    struct Run {
        core: Core,
        config: AdeConfig,
        look: Look,
        /// Made at the first tick that finds the window: nsh's runner opens it after this starts.
        live: Option<(Sys, pass::Pass<Sys>)>,
    }

    thread_local! {
        static RUN: RefCell<Option<Run>> = const { RefCell::new(None) };
    }

    /// The leader and the shell's chords, whichever view has the keys, as the Windows loop catches them: a monitor
    /// hears a key before the view it is for, and a key it takes goes no further. Kept for the app's life.
    fn watch_keys(core: &Core, config: &AdeConfig) {
        use nsh_platform_macos::objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags};
        let leader = crate::layout::parse_leader(&config.leader);
        if leader.is_none() {
            crate::log::warn(
                "host",
                &format!(
                    "`[keys] leader = \"{}\"` in config-ade.toml is not a key: write it like `ctrl+space` or `ctrl+b`",
                    config.leader
                ),
            );
        }
        let core = core.clone();
        let pending = std::cell::Cell::new(false);
        let block =
            block2::RcBlock::new(move |event: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
                // SAFETY: AppKit passes a valid event.
                let e = unsafe { event.as_ref() };
                let flags = e.modifierFlags();
                let ctrl = flags.contains(NSEventModifierFlags::Control);
                let alt = flags.contains(NSEventModifierFlags::Option);
                let shift = flags.contains(NSEventModifierFlags::Shift);
                let one = |s: Option<Retained<NSString>>| {
                    let s = s?.to_string();
                    let mut chars = s.chars();
                    let c = chars.next()?;
                    chars
                        .next()
                        .is_none()
                        .then(|| super::mac_key_name(c))
                        .flatten()
                };
                if flags.contains(NSEventModifierFlags::Command) {
                    // As typed with it, as the menus read it: "Dvorak - QWERTY ⌘" is QWERTY while Command is down.
                    if one(e.characters()).as_deref() == Some("q") && !(ctrl || alt || shift) {
                        core.ask_quit();
                        return std::ptr::null_mut();
                    }
                    // Command's other keys are the menu's and nsh's.
                    return event.as_ptr();
                }
                // As typed with shift (`:` and `?` are leader keys): ctrl and alt change nothing here.
                if let (Some(l), Some(name)) = (&leader, one(e.charactersIgnoringModifiers())) {
                    let is = ctrl == l.0 && alt == l.1 && name == l.2;
                    // The leader held down is one press.
                    if is && e.isARepeat() {
                        return std::ptr::null_mut();
                    }
                    let mut now = pending.get();
                    let twice = now && is;
                    let step = super::leader_step(&mut now, is, &name);
                    pending.set(now);
                    if let Some(key) = step {
                        let _ = core.shell.send("leader", serde_json::json!({ "key": key }));
                        return std::ptr::null_mut();
                    }
                    if twice {
                        let _ = core
                            .shell
                            .send("leader", serde_json::json!({ "key": "Escape" }));
                    }
                }
                // The key itself, whatever shift does to it: how a chord is written.
                if let Some(name) =
                    one(e.charactersByApplyingModifiers(NSEventModifierFlags::empty()))
                {
                    let chord = super::chord_name(&name, ctrl, alt, shift);
                    if core.shared.lock().chords.contains(&chord) {
                        let _ = core
                            .shell
                            .send("chord", serde_json::json!({ "chord": chord }));
                        return std::ptr::null_mut();
                    }
                }
                event.as_ptr()
            });
        // SAFETY: the block returns the event it got, or null (taken).
        let monitor = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block)
        };
        std::mem::forget(monitor);
    }

    impl Sys {
        /// The press gives the keys to a view or to the shell: noted as [`pass::Sys::focus`] does when it gives them, so
        /// they can go back.
        fn pressed(&mut self, view: bool) {
            if view && !self.on_view {
                self.shell_keys = self.window.firstResponder();
            }
            self.on_view = view;
        }
    }

    /// Tells the pass which view a press is for, before the view hears it. Kept for the app's life.
    ///
    /// shortcut: a press only; keys a view gets from the keyboard are not seen here as they are on Windows.
    fn watch_presses() {
        use nsh_platform_macos::objc2_app_kit::{NSEvent, NSEventMask};
        let block =
            block2::RcBlock::new(move |event: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
                // SAFETY: AppKit passes a valid event.
                let e = unsafe { event.as_ref() };
                RUN.with(|run| {
                    let Ok(mut run) = run.try_borrow_mut() else {
                        return;
                    };
                    let Some(Run {
                        core,
                        live: Some((sys, pass)),
                        ..
                    }) = run.as_mut()
                    else {
                        return;
                    };
                    if e.windowNumber() != sys.window.windowNumber() {
                        return;
                    }
                    // SAFETY: the content's parent lives as long as the window, held here.
                    let parent = unsafe { sys.content.superview() };
                    let hit = parent.and_then(|p| {
                        let at = p.convertPoint_fromView(e.locationInWindow(), None);
                        sys.content.hitTest(at)
                    });
                    let view = hit.and_then(|hit| {
                        pass.views()
                            .iter()
                            .find(|v| hit.isDescendantOf(&v.app.view))
                            .map(|v| v.key.clone())
                    });
                    sys.pressed(view.is_some());
                    // The shell counts from the top; AppKit from the bottom unless the content is flipped.
                    let p = sys
                        .content
                        .convertPoint_fromView(e.locationInWindow(), None);
                    let y = if sys.content.isFlipped() {
                        p.y
                    } else {
                        sys.content.bounds().size.height - p.y
                    };
                    pass.pressed(core, view.as_deref(), (p.x, y));
                });
                event.as_ptr()
            });
        let presses = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown;
        // SAFETY: the block returns the event it got.
        let monitor =
            unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(presses, &block) };
        std::mem::forget(monitor);
    }

    /// Called on the main thread, before nsh's runner takes it: a thread asks the main queue for a pass every 50 ms.
    pub fn run_beside(core: &Core, config: &AdeConfig, look: Look) {
        RUN.with(|run| {
            *run.borrow_mut() = Some(Run {
                core: core.clone(),
                config: config.clone(),
                look,
                live: None,
            });
        });
        std::thread::spawn(|| {
            loop {
                std::thread::sleep(std::time::Duration::from_millis(50));
                dispatch2::DispatchQueue::main().exec_async(tick);
            }
        });
    }

    fn tick() {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        RUN.with(|run| {
            // A pass that is still running (a dialog's own loop ran the queue) is not entered again.
            let Ok(mut run) = run.try_borrow_mut() else {
                return;
            };
            let Some(run) = run.as_mut() else {
                return;
            };
            if run.live.is_none() {
                let app = NSApplication::sharedApplication(mtm);
                let window = app
                    .mainWindow()
                    .or_else(|| app.keyWindow())
                    .or_else(|| app.windows().to_vec().into_iter().next());
                let Some(window) = window else {
                    return;
                };
                let Some(content) = window.contentView() else {
                    return;
                };
                let mut sys = Sys {
                    mtm,
                    window,
                    content,
                    app_id: run.look.app_id.clone(),
                    shell_keys: None,
                    on_view: false,
                };
                let pass = pass::Pass::new(&mut sys, &run.core, &run.config, &run.look);
                crate::log::info(
                    "host",
                    &format!("the window's views: {}", pass.views().len()),
                );
                watch_keys(&run.core, &run.config);
                watch_presses();
                run.live = Some((sys, pass));
            }
            let Run {
                core,
                config,
                look,
                live,
            } = run;
            if let Some((sys, pass)) = live
                && !pass.tick(sys, core, config, look)
            {
                // Quit: sessions live in the node.
                crate::agent_ask::end();
                crate::stored::finish();
                std::process::exit(0);
            }
        });
    }
}

#[cfg(target_os = "macos")]
pub fn run_as(core: &Core, config: &AdeConfig, look: Look) -> std::process::ExitCode {
    use nsh_platform_macos::{AppOptions, AppSource, Limits, run_app, set_ui_sets};
    // The whole of nsh/base, as the terminal gets by default: the backend's own
    // default is its core part only, and the shell then mounts nothing.
    set_ui_sets(vec![nsh_base::registry()]);
    let options = AppOptions {
        host: (*core.shell).clone(),
        limits: Limits::standalone(),
        ..AppOptions::default()
    };
    match (look.shell)() {
        Ok(bundle) => {
            mac::run_beside(core, config, look);
            let code = run_app(AppSource::Bundle(bundle), options);
            crate::stored::finish();
            code
        }
        Err(why) => {
            eprintln!("orrery: the shell does not compile: {why}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "linux")]
pub fn run_as(core: &Core, config: &AdeConfig, look: Look) -> std::process::ExitCode {
    use nsh_platform_linux::{AppOptions, AppSource, Limits, run_app, set_ui_sets};
    // The whole of nsh/base, as the terminal gets by default: the backend's own
    // default is its core part only, and the shell then mounts nothing.
    set_ui_sets(vec![nsh_base::registry()]);
    let options = AppOptions {
        host: (*core.shell).clone(),
        limits: Limits::standalone(),
        ..AppOptions::default()
    };
    match (look.shell)() {
        Ok(bundle) => {
            pass::run_beside(core, config, look);
            let _ = run_app(AppSource::Bundle(bundle), options);
            crate::stored::finish();
            std::process::ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("orrery: the shell does not compile: {why}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn run_as(_core: &Core, _config: &AdeConfig, _look: Look) -> std::process::ExitCode {
    eprintln!("orrery-desktop: no window on this system: run `orrery` in a terminal");
    std::process::ExitCode::FAILURE
}

#[cfg(windows)]
mod win {
    use parking_lot::Mutex;
    use std::{rc::Rc, sync::Arc};

    use nsh_engine::HostChannel;
    use nsh_platform_windows::{
        App, AppOptions, AppView, Bundle, Limits, fatal_error,
        windows::Win32::{
            Foundation::{HWND, POINT},
            Graphics::Gdi::{
                CombineRgn, CreateEllipticRgn, CreateRectRgn, DeleteObject, HRGN, MapWindowPoints,
                RGN_DIFF, SetWindowRgn,
            },
            System::Ole::OleInitialize,
            UI::{
                HiDpi::{
                    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
                    SetProcessDpiAwarenessContext,
                },
                Input::KeyboardAndMouse::{
                    GetFocus, GetKeyState, GetKeyboardState, SetFocus, ToUnicode, VK_CONTROL,
                    VK_ESCAPE, VK_SHIFT,
                },
                WindowsAndMessaging::{
                    DestroyWindow, DispatchMessageW, GetForegroundWindow, HWND_TOP, IDOK, IsChild,
                    IsIconic, IsWindowVisible, MB_DEFBUTTON2, MB_ICONWARNING, MB_OKCANCEL, MSG,
                    MessageBoxW, MoveWindow, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW,
                    QS_ALLINPUT, SW_HIDE, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE,
                    SWP_NOSIZE, SetForegroundWindow, SetWindowPos, ShowWindow, TranslateMessage,
                    WM_APP, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MBUTTONDBLCLK,
                    WM_MBUTTONDOWN, WM_POINTERDOWN, WM_QUIT, WM_RBUTTONDBLCLK, WM_RBUTTONDOWN,
                    WM_SYSKEYDOWN,
                },
            },
        },
        windows::core::{HSTRING, w},
    };
    use serde_json::{Value, json};

    use super::Look;
    use crate::{host::Core, layout::AdeConfig, window::tray};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
        fn FreeConsole() -> i32;
    }

    /// Started from the Start menu, the console is this app's alone: it goes.
    /// From a terminal it is shared and stays.
    pub fn detach_console() {
        let mut ids = [0u32; 2];
        // SAFETY: a buffer of the length given.
        let n = unsafe { GetConsoleProcessList(ids.as_mut_ptr(), 2) };
        if n == 1 {
            // SAFETY: a plain call.
            unsafe { FreeConsole() };
        }
    }

    use super::pass::Pass;

    /// Windows' side of the pass: the shell's window, and a child window for each view.
    struct Sys<'a> {
        shell: &'a AppView,
        main: HWND,
        app_id: String,
    }

    /// A view's child window.
    struct Child(Rc<AppView>);

    impl Child {
        fn hwnd(&self) -> HWND {
            self.0.hwnd()
        }
    }

    /// The view whose window `at` is: its own, or one inside it (a web page).
    fn view_at(pass: &Pass<Sys<'_>>, at: HWND) -> Option<String> {
        let view = pass.views().iter().find(|v| {
            let w = v.app.hwnd();
            // SAFETY: a plain call on our own windows.
            w == at || unsafe { IsChild(w, at) }.as_bool()
        });
        view.map(|v| v.key.clone())
    }

    /// The person's press, by mouse, pen or finger.
    fn is_press(msg: &MSG) -> bool {
        matches!(
            msg.message,
            WM_LBUTTONDOWN
                | WM_LBUTTONDBLCLK
                | WM_RBUTTONDOWN
                | WM_RBUTTONDBLCLK
                | WM_MBUTTONDOWN
                | WM_MBUTTONDBLCLK
                | WM_POINTERDOWN
        )
    }

    /// Tells the pass when the system's focus went to another window since `last`.
    ///
    /// shortcut: a key gives a view nothing: the shell says which view its own keys went to. A press inside a web page
    /// is that page's process's to hear, not ours.
    fn follow_keys(main: HWND, last: &mut HWND, pass: &mut Pass<Sys<'_>>, core: &Core) {
        // SAFETY: reads this thread's focus.
        let now = unsafe { GetFocus() };
        // None while another app is in front: they come back to where they were.
        if now.is_invalid() || now == *last {
            return;
        }
        *last = now;
        let holder = view_at(pass, now);
        if pass.keys_left(core, holder.as_deref()) {
            // SAFETY: our own window.
            unsafe {
                let _ = SetFocus(Some(main));
                *last = GetFocus();
            }
        }
    }

    impl super::pass::Sys for Sys<'_> {
        type Surface = Child;
        fn surface(&mut self, channel: &HostChannel) -> Result<Child, String> {
            let options = AppOptions {
                app_id: self.app_id.clone(),
                host: channel.clone(),
                size: (1, 1),
                ..AppOptions::default()
            };
            let app = AppView::new(Some(self.main), options)
                .map_err(|e| format!("no child window: {e}"))?;
            // SAFETY: our own child window.
            unsafe {
                let _ = ShowWindow(app.hwnd(), SW_HIDE);
            }
            Ok(Child(app))
        }
        fn reload_shell(&mut self, shell: Bundle) {
            self.shell.load(App::Js(shell));
        }
        fn scale(&self) -> u32 {
            // SAFETY: a plain call on our own window.
            unsafe { GetDpiForWindow(self.main) }.max(96)
        }
        fn in_front(&self) -> bool {
            // SAFETY: a plain call.
            unsafe { GetForegroundWindow() == self.main }
        }
        fn focus(&mut self, view: Option<&Child>) {
            // SAFETY: our own window.
            unsafe {
                let _ = SetFocus(Some(view.map_or(self.main, Child::hwnd)));
            }
        }
        fn seen(&self) -> bool {
            // SAFETY: reads our own window's state.
            unsafe { IsWindowVisible(self.main).as_bool() && !IsIconic(self.main).as_bool() }
        }
        fn come_forward(&mut self) {
            bring_forward(self.main);
        }
        fn ask_hung(&mut self, text: &str) -> bool {
            // SAFETY: valid strings, our own window.
            let pressed = unsafe {
                MessageBoxW(
                    Some(self.main),
                    &HSTRING::from(text),
                    w!("Orrery"),
                    MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2,
                )
            };
            pressed == IDOK
        }
    }

    impl super::pass::Surface for Child {
        fn load(&mut self, view: Bundle) -> Result<(), String> {
            self.0.load(App::Js(view));
            Ok(())
        }
        fn place(&mut self, at: Option<super::Rect>) {
            // SAFETY: plain calls on our own window.
            unsafe {
                match at {
                    Some((x, y, w, h)) => {
                        let _ = MoveWindow(self.hwnd(), x, y, w, h, true);
                        let _ = ShowWindow(self.hwnd(), SW_SHOW);
                    }
                    None => {
                        let _ = ShowWindow(self.hwnd(), SW_HIDE);
                    }
                }
            }
        }
        fn raise(&mut self) {
            // SAFETY: our own child window.
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd(),
                    Some(HWND_TOP),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        fn clip(&mut self, cut: Option<&super::Cut>) {
            clip(self.hwnd(), cut);
        }
        fn close(self) {
            self.0.stop();
            // SAFETY: our own child window, gone with its view.
            unsafe {
                let _ = DestroyWindow(self.hwnd());
            }
        }
    }

    fn bring_forward(hwnd: HWND) {
        // SAFETY: plain calls on our own window, after the person's click.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let _ = SetForegroundWindow(hwnd);
        }
    }

    /// Whether `msg` closes the popup at `frame` (the main window's client pixels): `esc`, or a press outside it.
    fn closes_popup(msg: &MSG, main: HWND, frame: super::Rect) -> bool {
        match msg.message {
            WM_KEYDOWN => msg.wParam.0 == usize::from(VK_ESCAPE.0),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                let at = press_at(msg, main);
                super::outside(frame, at.x, at.y)
            }
            _ => false,
        }
    }

    /// Where a press is, in the main window's client pixels.
    fn press_at(msg: &MSG, main: HWND) -> POINT {
        let l = msg.lParam.0;
        let mut at = [POINT {
            x: i32::from((l & 0xffff) as i16),
            y: i32::from(((l >> 16) & 0xffff) as i16),
        }];
        // A mouse press is in the coordinates of the window under it, a view's or the shell's; a pointer's in the screen's.
        let from = (msg.message != WM_POINTERDOWN).then_some(msg.hwnd);
        // SAFETY: windows of this thread, a buffer of one point.
        unsafe { MapWindowPoints(from, Some(main), &mut at) };
        at[0]
    }

    // nsh's captured key downs (its `pub(crate)` WM_NSH_KEYDOWN / WM_NSH_SYSKEYDOWN, nsh =0.6.1): a Terminal turns ctrl+space into these.
    const NSH_KEYDOWN: u32 = WM_APP + 12;
    const NSH_SYSKEYDOWN: u32 = WM_APP + 13;

    /// A key down as the terminal's `key_name` names it, with whether ctrl and alt are held; `None` for
    /// anything else, a modifier alone or a dead key.
    fn key_down(msg: &MSG) -> Option<(String, bool, bool)> {
        key_named(msg, true)
    }

    /// As [`key_down`]; `shifted: false` names the key itself whatever shift does to it (`` ` `` not `~`, `1` not
    /// `!`): how a chord is written (`ctrl+shift+1`), on any keyboard layout.
    fn key_named(msg: &MSG, shifted: bool) -> Option<(String, bool, bool)> {
        if !matches!(
            msg.message,
            WM_KEYDOWN | WM_SYSKEYDOWN | NSH_KEYDOWN | NSH_SYSKEYDOWN
        ) {
            return None;
        }
        let vk = msg.wParam.0 as u16;
        let bits = msg.lParam.0 as usize;
        // Alt from the message's context bit: a posted key carries it, the thread's key state does not.
        let alt = (bits >> 29) & 1 == 1;
        // SAFETY: reads this thread's key state.
        let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
        let name = match super::vk_name(vk) {
            Some(n) => n,
            None => {
                let mut state = [0u8; 256];
                // SAFETY: a buffer of 256 key states and one of 4 UTF-16 units, as the calls take.
                let mut buf = [0u16; 4];
                let n = unsafe {
                    let _ = GetKeyboardState(&mut state);
                    // Without ctrl and alt, so ctrl+e reads `e`, as the terminal names it.
                    for k in [0x11, 0x12, 0xA2, 0xA3, 0xA4, 0xA5] {
                        state[k] = 0;
                    }
                    if !shifted {
                        // Shift, both of them, and caps lock.
                        for k in [0x10, 0xA0, 0xA1, 0x14] {
                            state[k] = 0;
                        }
                    }
                    // Flag 4: leaves the keyboard's dead-key state alone.
                    ToUnicode(
                        u32::from(vk),
                        ((bits >> 16) & 0xFF) as u32,
                        Some(&state),
                        &mut buf,
                        4,
                    )
                };
                if n != 1 {
                    return None;
                }
                String::from_utf16(&buf[..1]).ok()?
            }
        };
        Some((name, ctrl, alt))
    }

    /// Takes `gap` out of `all`, and frees it.
    fn take(all: HRGN, gap: HRGN) {
        // SAFETY: two regions of the caller's; `gap` is not used again.
        unsafe {
            let _ = CombineRgn(Some(all), Some(all), Some(gap), RGN_DIFF);
            let _ = DeleteObject(gap.into());
        }
    }

    /// A rectangle's region less what is outside its round corners; the caller owns it.
    pub(super) fn region((x, y, w, h): super::Rect, round: super::Corners) -> HRGN {
        // SAFETY: plain calls; each region made here is freed by `take` or handed over.
        unsafe {
            let all = CreateRectRgn(x, y, x + w, y + h);
            for (i, r) in round.into_iter().enumerate() {
                let r = r.min(w / 2).min(h / 2);
                if r <= 0 {
                    continue;
                }
                let (right, below) = (i == 1 || i == 2, i > 1);
                let left = if right { x + w - r } else { x };
                let top = if below { y + h - r } else { y };
                let corner = CreateRectRgn(left, top, left + r, top + r);
                // The circle it is a quarter of. GDI leaves out an ellipse's last column and row.
                let (cx, cy) = (
                    if right { x + w - 2 * r } else { x },
                    if below { y + h - 2 * r } else { y },
                );
                take(
                    corner,
                    CreateEllipticRgn(cx, cy, cx + 2 * r + 1, cy + 2 * r + 1),
                );
                take(all, corner);
            }
            all
        }
    }

    /// Shows only what `cut` leaves of a view's window, or gives it back whole.
    fn clip(hwnd: HWND, cut: Option<&super::Cut>) {
        // SAFETY: our own child window; SetWindowRgn owns the region it is given.
        unsafe {
            match cut {
                Some(cut) => {
                    let all = region((0, 0, cut.size.0, cut.size.1), cut.round);
                    for (at, round) in &cut.holes {
                        take(all, region(*at, *round));
                    }
                    let _ = SetWindowRgn(hwnd, Some(all), true);
                }
                None => {
                    let _ = SetWindowRgn(hwnd, None, true);
                }
            }
        }
    }

    pub fn run(core: &Core, config: &AdeConfig, look: &Look) -> i32 {
        // SAFETY: process setup before any window, as nsh's run_app does it.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let _ = OleInitialize(None);
        }
        // Every part of `nsh/base`, as the terminal backend serves by default:
        // Windows' default is the core part alone (enough for a Rust app), so
        // the shell's and the views' imports (`Terminal`, …) did not resolve
        // and nothing mounted.
        nsh_platform_windows::set_ui_sets(vec![nsh_base::registry()]);
        let shell = AppView::new(
            None,
            AppOptions {
                title: look.title.clone(),
                app_id: look.app_id.clone(),
                host: (*core.shell).clone(),
                // The shell is our own code, run as an app on its own (0141 §2).
                limits: Limits::standalone(),
                notifications: true,
                icon: look.icon.clone(),
                size: look.size.unwrap_or(AppOptions::default().size),
                ..AppOptions::default()
            },
        );
        let shell = match shell {
            Ok(shell) => shell,
            Err(e) => {
                crate::log::write("ERROR", "host", &format!("could not open a window: {e}"));
                fatal_error(&format!("Orrery could not open a window: {e}"));
                return 1;
            }
        };
        match (look.shell)() {
            Ok(bundle) => shell.load(App::Js(bundle)),
            Err(why) => {
                crate::log::write(
                    "ERROR",
                    "host",
                    &format!("the shell does not compile: {why}"),
                );
                fatal_error(&format!("Orrery's shell does not compile: {why}"));
                return 1;
            }
        }
        shell.show();
        let main = shell.hwnd();
        let mut sys = Sys {
            shell: &shell,
            main,
            app_id: look.app_id.clone(),
        };
        let mut pass = Pass::new(&mut sys, core, config, look);

        // The tray: a hidden child running `tray::BUNDLE`.
        let picks: Arc<Mutex<Vec<String>>> = Arc::default();
        let tray_channel = HostChannel::new();
        let sink = Arc::clone(&picks);
        tray_channel.handle("orrery.tray", move |call| {
            if let Some(id) = call.data()["id"].as_str() {
                sink.lock().push(id.to_owned());
            }
        });
        let mut menu = tray::menu(&Value::Null);
        // The tabs the tray menu was last made from: made again only when they move.
        let mut menu_of = Value::Null;
        tray_channel.set_params(menu.as_object().cloned().unwrap_or_default());
        let tray_view = AppView::new(
            Some(main),
            AppOptions {
                app_id: look.app_id.clone(),
                host: tray_channel.clone(),
                limits: Limits::standalone(),
                size: (1, 1),
                ..AppOptions::default()
            },
        );
        let tray_view = match tray_view {
            Ok(view) => {
                // SAFETY: our own child window.
                unsafe {
                    let _ = ShowWindow(view.hwnd(), SW_HIDE);
                }
                // `Tray.set` needs `application`; `host.post("orrery.tray")` needs the host channel.
                let policy =
                    crate::bundles::policy(r#"{ "application": true, "host": ["orrery.tray"] }"#);
                view.load(App::Js(
                    Bundle::source(tray::BUNDLE.to_owned()).with_policy(policy),
                ));
                Some(view)
            }
            Err(e) => {
                log::warn!("no tray: {e}");
                None
            }
        };

        let leader = crate::layout::parse_leader(&config.leader);
        if leader.is_none() {
            log::warn!(
                "`[keys] leader = \"{}\"` in config-ade.toml is not a key: write it like `ctrl+space` or `ctrl+b`",
                config.leader
            );
        }
        let mut pending_leader = false;
        // The window that had the keys last.
        let mut keys = main;
        'run: loop {
            let mut msg = MSG::default();
            // SAFETY: the standard message loop (nsh's thread hook keeps
            // captured keys from becoming text).
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        break 'run;
                    }
                    // The leader, whichever window has the focus; a swallowed key is never translated, so no WM_CHAR follows.
                    if let Some(l) = &leader
                        && let Some((name, ctrl, alt)) = key_down(&msg)
                    {
                        let is = ctrl == l.0 && alt == l.1 && name == l.2;
                        let twice = pending_leader && is;
                        if let Some(key) = super::leader_step(&mut pending_leader, is, &name) {
                            let _ = core.shell.send("leader", json!({ "key": key }));
                            continue;
                        }
                        if twice {
                            // The view gets it, and the key bar leaves "pending" (as the terminal).
                            let _ = core.shell.send("leader", json!({ "key": "Escape" }));
                        }
                    }
                    // A direct chord the shell listens for (`[keys] preset`, `[keys.bind]`), whichever window has
                    // the focus: an agent's terminal would take it otherwise. Swallowed, as the leader is.
                    if let Some((name, ctrl, alt)) = key_named(&msg, false) {
                        // SAFETY: reads this thread's key state.
                        let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
                        let chord = super::chord_name(&name, ctrl, alt, shift);
                        if core.shared.lock().chords.contains(&chord) {
                            let _ = core.shell.send("chord", json!({ "chord": chord }));
                            continue;
                        }
                    }
                    // A menu is open: nsh hears only the shell's presses, so one on a view's window closes the
                    // menu here, then goes on to the view (a desktop menu's press outside).
                    if pass.menus_open
                        && matches!(
                            msg.message,
                            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN
                        )
                        && pass.views().iter().any(|v| {
                            let w = v.app.hwnd();
                            w == msg.hwnd || IsChild(w, msg.hwnd).as_bool()
                        })
                    {
                        let _ = core.shell.send("menu.close", json!({}));
                        pass.menus_open = false;
                        pass.menu_asked = true;
                    }
                    // As the terminal: `esc` or a press outside closes the popup, and nothing else hears it;
                    // not while a menu is open over it (its own Esc and presses are the menu's).
                    if !pass.menus_open
                        && let Some(f) = pass.frame
                        && closes_popup(&msg, main, f)
                    {
                        let _ = core.shell.send("popup.close", json!({}));
                        pass.frame = None;
                        continue;
                    }
                    // Before the view hears it: it answers a press with a call that is refused without the keys.
                    if is_press(&msg) {
                        let view = view_at(&pass, msg.hwnd);
                        let at = press_at(&msg, main);
                        let dpi = f64::from(GetDpiForWindow(main).max(96));
                        let points = |px: i32| f64::from(px) * 96.0 / dpi;
                        pass.pressed(core, view.as_deref(), (points(at.x), points(at.y)));
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    follow_keys(main, &mut keys, &mut pass, core);
                }
            }

            if !pass.tick(&mut sys, core, config, look) {
                break;
            }
            follow_keys(main, &mut keys, &mut pass, core);
            // The tabs, cloned only when they moved since the menu was made.
            let tabs = {
                let s = core.shared.lock();
                (s.tabs != menu_of).then(|| s.tabs.clone())
            };
            // The tray: what was chosen, then what it shows.
            let chosen = std::mem::take(&mut *picks.lock());
            for id in chosen {
                match id.as_str() {
                    "open" => bring_forward(main),
                    "quit" => core.ask_quit(),
                    tab => {
                        // The desktop's session, by name: its tab opened, started when it is not running.
                        if let Some(name) = tab.strip_prefix("session:") {
                            bring_forward(main);
                            let _ = core.shell.send("session.show", json!({ "name": name }));
                        }
                    }
                }
            }
            if let Some(tabs) = tabs {
                let next = tray::menu(&tabs);
                menu_of = tabs;
                if next != menu {
                    let _ = tray_channel.send("tray", next.clone());
                    menu = next;
                }
            }

            // SAFETY: reads the main window's state; then waits for a message, or the next tick.
            unsafe {
                let seen = IsWindowVisible(main).as_bool() && !IsIconic(main).as_bool();
                let _ =
                    MsgWaitForMultipleObjects(None, false, super::idle_wait_ms(seen), QS_ALLINPUT);
            }
        }
        pass.close();
        if let Some(t) = &tray_view {
            t.stop();
        }
        shell.stop();
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_window_waits_longer() {
        assert_eq!((idle_wait_ms(true), idle_wait_ms(false)), (50, 500));
    }

    #[test]
    fn a_block_in_points_is_its_rectangle_in_pixels() {
        let b = Block {
            key: "changes:panel".into(),
            x: 10,
            y: 3,
            w: 20,
            h: 5,
            round: [0, 8, 8, 0],
        };
        assert_eq!(corners(&b, 144), [0, 12, 12, 0]);
        assert_eq!(pixels(&b, 96), (10, 3, 20, 5));
        // 150 %: the shell's points, the child window's pixels.
        assert_eq!(pixels(&b, 144), (15, 4, 30, 7));
    }

    #[test]
    fn a_press_outside_the_popup_frame_is_outside() {
        let frame = (100, 50, 200, 100);
        assert!(!outside(frame, 100, 50));
        assert!(!outside(frame, 299, 149));
        assert!(outside(frame, 300, 100));
        assert!(outside(frame, 150, 150));
        assert!(outside(frame, 99, 60));
        assert!(outside(frame, 150, 49));
    }

    #[test]
    fn a_view_under_the_popup_loses_the_part_the_frame_covers() {
        let frame = (100, 50, 200, 100);
        // A pane on the right, partly under it: the frame in the pane's own coordinates, past its edge too.
        assert_eq!(hole((250, 0, 200, 400), frame), Some((-150, 50, 200, 100)));
        // A view wholly inside the frame is cut away whole.
        assert_eq!(hole((120, 60, 10, 10), frame), Some((-20, -10, 200, 100)));
        // Beside it or touching its edge: nothing.
        assert_eq!(hole((300, 0, 100, 400), frame), None);
        assert_eq!(hole((0, 150, 500, 20), frame), None);
    }

    /// A card's corner shows the view under it, and a view's corner the frame it fills, not the window's ground.
    #[cfg(windows)]
    #[test]
    fn a_round_corner_is_cut_round() {
        use nsh_platform_windows::windows::Win32::Graphics::Gdi::{DeleteObject, PtInRegion};
        let r = super::win::region((10, 20, 100, 60), [0, 0, 12, 12]);
        // SAFETY: a region of ours, freed at the end.
        let at = |x, y| unsafe { PtInRegion(r, x, y) }.as_bool();
        assert!(at(10, 20) && at(109, 20), "square above");
        assert!(!at(10, 79) && !at(109, 79), "round below");
        assert!(at(14, 75) && at(105, 75), "inside the round");
        assert!(at(10, 60) && at(60, 79) && !at(110, 40) && !at(60, 80));
        // SAFETY: as above.
        unsafe {
            let _ = DeleteObject(r.into());
        }
    }

    #[test]
    fn keys_without_a_character_have_the_terminals_names() {
        assert_eq!(vk_name(0x1B).as_deref(), Some("Escape"));
        assert_eq!(vk_name(0x28).as_deref(), Some("ArrowDown"));
        assert_eq!(vk_name(0x70).as_deref(), Some("F1"));
        assert_eq!(vk_name(0x87).as_deref(), Some("F24"));
        assert_eq!(vk_name(0x45), None, "e types a character");
        assert_eq!(vk_name(0x11), None, "ctrl alone is no key");
    }

    #[test]
    fn a_key_press_is_named_as_a_chord_is_written() {
        assert_eq!(chord_name("p", true, false, false), "ctrl+p");
        assert_eq!(chord_name("P", true, false, true), "ctrl+shift+p");
        assert_eq!(chord_name("1", false, true, false), "alt+1");
        assert_eq!(chord_name("F12", false, false, false), "f12");
        assert_eq!(chord_name("ArrowUp", true, true, false), "ctrl+alt+up");
        assert_eq!(chord_name(" ", true, false, false), "ctrl+space");
        assert_eq!(chord_name("-", true, false, false), "ctrl+-");
        // The key is named without shift: ctrl+shift+` is that key, whatever shift types on it.
        assert_eq!(chord_name("`", true, false, true), "ctrl+shift+`");
        // The spelling `orrery_config::ade::parse_chord` keeps: one comparison, no second table.
        for chord in ["ctrl+shift+p", "alt+1", "f12", "ctrl+alt+up"] {
            assert_eq!(orrery_config::ade::parse_chord(chord).as_deref(), Ok(chord));
        }
    }

    #[test]
    fn a_mac_key_is_named_as_the_leader_and_a_chord_write_it() {
        assert_eq!(mac_key_name(' ').as_deref(), Some(" "));
        assert_eq!(mac_key_name(':').as_deref(), Some(":"));
        assert_eq!(mac_key_name('\u{F700}').as_deref(), Some("ArrowUp"));
        assert_eq!(mac_key_name('\u{F704}').as_deref(), Some("F1"));
        assert_eq!(mac_key_name('\u{F70F}').as_deref(), Some("F12"));
        assert_eq!(mac_key_name('\u{1B}').as_deref(), Some("Escape"));
        assert_eq!(
            mac_key_name('\u{0}'),
            None,
            "ctrl+space as a control character names nothing"
        );
        assert_eq!(
            chord_name(&mac_key_name('\u{F72D}').unwrap(), true, true, false),
            "ctrl+alt+pagedown"
        );
    }

    #[test]
    fn the_leader_then_one_key_goes_to_the_shell_and_twice_to_the_view() {
        let mut pending = false;
        assert_eq!(leader_step(&mut pending, false, "e"), None);
        assert_eq!(leader_step(&mut pending, true, " "), Some(None));
        assert_eq!(
            leader_step(&mut pending, false, "e"),
            Some(Some("e".into()))
        );
        assert!(!pending);
        assert_eq!(leader_step(&mut pending, true, " "), Some(None));
        assert_eq!(
            leader_step(&mut pending, true, " "),
            None,
            "twice: the view gets it"
        );
        assert!(!pending);
    }
}
