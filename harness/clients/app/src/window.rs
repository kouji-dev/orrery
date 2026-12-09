//! `orrery --ade --window` (decisions 0141 §1, 0152): the same shell in a
//! native window, on each desktop's own backend.
//!
//! On Windows the app runs its own message loop: the shell is the top-level
//! view, each extension's view a child window placed over the block the
//! shell laid out for it, and the tray a hidden child (`crate::tray`).
//!
//! shortcut: on macOS and Linux the window runs the shell alone; their views
//! draw in the terminal until their backends embed child views the same way.

use crate::host::{Block, Core};
use crate::layout::AdeConfig;

// Declared here, not in lib.rs (stream ownership); `crate::window::tray`.
#[path = "tray.rs"]
pub mod tray;
#[cfg_attr(not(windows), allow(dead_code))]
#[path = "update.rs"]
pub mod update;

/// A cell of the shell's layout in points: `CW` and `CH` in `ui/state.ts`,
/// which lays the window out in cells of this size.
pub const CELL: (u32, u32) = (8, 16);

/// The window's monospace font, sized so one glyph is exactly a cell wide
/// (`CELL.0` points; the shell sets the line height to `CELL.1`): the first
/// of Cascadia Mono and Consolas installed, from their advance widths
/// (1200 and 1126 of 2048 units). `None`: neither, the system's default.
pub fn font(installed: impl Fn(&str) -> bool) -> Option<serde_json::Value> {
    [
        ("Cascadia Mono", "CascadiaMono.ttf", 1200.0),
        ("Consolas", "consola.ttf", 1126.0),
    ]
    .into_iter()
    .find(|(_, file, _)| installed(file))
    .map(|(family, _, advance)| {
        let size = f64::from(CELL.0) * 2048.0 / advance;
        serde_json::json!({ "family": family, "size": size })
    })
}

/// Whether `file` is in the system's or the user's font folder (Windows).
pub fn font_installed(file: &str) -> bool {
    let system = std::env::var_os("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts"));
    let user = std::env::var_os("LOCALAPPDATA")
        .map(|l| std::path::PathBuf::from(l).join(r"Microsoft\Windows\Fonts"));
    [system, user]
        .into_iter()
        .flatten()
        .any(|d| d.join(file).is_file())
}

/// A block (in `unit`s: cells, or points on the desktop) as a child window's rectangle in pixels at `dpi`.
pub fn pixels(b: &Block, unit: (u32, u32), dpi: u32) -> (i32, i32, i32, i32) {
    let px = |n: u16, size: u32| (u32::from(n) * size * dpi / 96) as i32;
    (
        px(b.x, unit.0),
        px(b.y, unit.1),
        px(b.w, unit.0),
        px(b.h, unit.1),
    )
}

/// The shell's bundle, made when the window opens and again when [`Look::stamp`] moves.
pub type ShellSource = std::sync::Arc<dyn Fn() -> Result<nsh_engine::Bundle, String> + Send + Sync>;

/// What differs between the cell-drawn window and the desktop client (decision 0163): the same runner,
/// views, tray and keys for both.
#[derive(Clone)]
pub struct Look {
    pub title: String,
    /// The taskbar groups a client's windows by it.
    pub app_id: String,
    /// One unit of a block in points: a cell, or one point on the desktop.
    pub unit: (u32, u32),
    /// The views get `params.desktop`: the components' desktop drawing, no cell font.
    pub desktop: bool,
    /// The window's first size in points; the backend's own when `None`.
    pub size: Option<(i32, i32)>,
    pub shell: ShellSource,
    /// When the shell's sources last changed (`--dev`): the shell loads again when it moves.
    pub stamp: Option<std::sync::Arc<dyn Fn() -> Option<std::time::SystemTime> + Send + Sync>>,
    /// What this program is started with again after an update, and from its shortcut.
    pub restart: Vec<String>,
    /// `--dev`: a file whose lines reach the shell as `dev.run` events, then it is deleted. A state of the
    /// window is reached with no key and no click, so a check never takes the person's keyboard.
    pub commands: Option<std::path::PathBuf>,
    /// The window's icon, an `.ico` file, for an executable that carries none (the installer puts
    /// `orrery.ico` beside the desktop app). Windows only.
    pub icon: Option<std::path::PathBuf>,
}

impl Look {
    /// `orrery --ade --window`: the shell laid out in cells (decision 0152).
    pub fn cells() -> Self {
        Self {
            title: "Orrery".to_owned(),
            app_id: "dev.getorrery.ade".to_owned(),
            unit: CELL,
            desktop: false,
            size: None,
            shell: std::sync::Arc::new(|| Ok(crate::bundles::shell())),
            stamp: None,
            restart: vec!["--window".to_owned()],
            commands: None,
            icon: None,
        }
    }
}

/// `orrery --ade --window`.
pub fn run(core: &Core, config: &AdeConfig) -> std::process::ExitCode {
    run_as(core, config, Look::cells())
}

/// A rectangle in pixels: x, y, width, height.
type Rect = (i32, i32, i32, i32);

/// Whether a point (the main window's client pixels) lies outside `r`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn outside(r: Rect, x: i32, y: i32) -> bool {
    x < r.0 || y < r.1 || x >= r.0 + r.2 || y >= r.1 + r.3
}

/// The part of `frame` over a view window at `view`, relative to that window; `None` when they do not meet.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn hole(view: Rect, frame: Rect) -> Option<Rect> {
    let (l, t) = (frame.0.max(view.0), frame.1.max(view.1));
    let (r, b) = (
        (frame.0 + frame.2).min(view.0 + view.2),
        (frame.1 + frame.3).min(view.1 + view.3),
    );
    (l < r && t < b).then(|| (l - view.0, t - view.1, r - l, b - t))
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

/// The window, as `look` says: the cell-drawn one, or the desktop client's.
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
        eprintln!("orrery --ade --window: could not start the window's thread: {e}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::exit(ended.recv().unwrap_or(1))
}

/// Quit (the start screen's, the close question's, an update's restart) sets `Shared::quit`. nsh's own loop runs
/// the window here and never reads it, so this watches for it and ends the process: sessions live in the node.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn quit_when_asked(core: &Core) {
    let core = core.clone();
    std::thread::spawn(move || {
        loop {
            if core.shared.lock().expect("shared").quit {
                std::process::exit(0);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
}

#[cfg(target_os = "macos")]
pub fn run_as(core: &Core, _config: &AdeConfig, look: Look) -> std::process::ExitCode {
    use nsh_platform_macos::{AppOptions, AppSource, Limits, run_app, set_ui_sets};
    // The whole of nsh/base, as the terminal gets by default: the backend's own
    // default is its core part only, and the shell then mounts nothing.
    set_ui_sets(vec![nsh_base::registry()]);
    quit_when_asked(core);
    let options = AppOptions {
        host: (*core.shell).clone(),
        limits: Limits::standalone(),
        ..AppOptions::default()
    };
    match (look.shell)() {
        Ok(bundle) => run_app(AppSource::Bundle(bundle), options),
        Err(why) => {
            eprintln!("orrery: the shell does not compile: {why}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "linux")]
pub fn run_as(core: &Core, _config: &AdeConfig, look: Look) -> std::process::ExitCode {
    use nsh_platform_linux::{AppOptions, AppSource, Limits, run_app, set_ui_sets};
    // The whole of nsh/base, as the terminal gets by default: the backend's own
    // default is its core part only, and the shell then mounts nothing.
    set_ui_sets(vec![nsh_base::registry()]);
    quit_when_asked(core);
    let options = AppOptions {
        host: (*core.shell).clone(),
        limits: Limits::standalone(),
        ..AppOptions::default()
    };
    match (look.shell)() {
        Ok(bundle) => {
            let _ = run_app(AppSource::Bundle(bundle), options);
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
    eprintln!("orrery-app: no window on this system; run `orrery --ade` without --window");
    std::process::ExitCode::FAILURE
}

#[cfg(windows)]
mod win {
    use std::{
        path::PathBuf,
        rc::Rc,
        sync::{Arc, Mutex},
    };

    use nsh_engine::HostChannel;
    use nsh_platform_windows::{
        App, AppOptions, AppView, Bundle, Limits, fatal_error,
        windows::{
            Win32::{
                Foundation::{HWND, POINT},
                Graphics::Gdi::{
                    CombineRgn, CreateRectRgn, DeleteObject, MapWindowPoints, RGN_DIFF,
                    SetWindowRgn,
                },
                System::{
                    Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile},
                    Ole::OleInitialize,
                },
                UI::{
                    HiDpi::{
                        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
                        SetProcessDpiAwarenessContext,
                    },
                    Input::KeyboardAndMouse::{
                        GetKeyState, GetKeyboardState, SetFocus, ToUnicode, VK_CONTROL, VK_ESCAPE, VK_SHIFT,
                    },
                    Shell::{IShellLinkW, ShellLink},
                    WindowsAndMessaging::{
                        DispatchMessageW, GetForegroundWindow, HWND_TOP, IsChild, IsIconic, MSG, MoveWindow,
                        MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostQuitMessage,
                        QS_ALLINPUT, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWMINNOACTIVE,
                        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowPos,
                        ShowWindow, TranslateMessage, WM_APP, WM_KEYDOWN, WM_LBUTTONDOWN,
                        WM_MBUTTONDOWN, WM_QUIT, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
                    },
                },
            },
            core::{HSTRING, Interface as _},
        },
    };
    use serde_json::{Value, json};

    use super::Look;
    use crate::{
        host::Core,
        layout::AdeConfig,
        window::tray::{self, Update},
    };

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
        fn FreeConsole() -> i32;
    }

    /// Started from the Start menu, the console is this app's alone: it goes.
    /// From a terminal (`orrery --ade --window`) it is shared and stays.
    pub fn detach_console() {
        let mut ids = [0u32; 2];
        // SAFETY: a buffer of the length given.
        let n = unsafe { GetConsoleProcessList(ids.as_mut_ptr(), 2) };
        if n == 1 {
            // SAFETY: a plain call.
            unsafe { FreeConsole() };
        }
    }

    /// What a view's block shows, as in the terminal.
    use crate::views::Status;

    /// An extension's view in the window: its own VM in a child window.
    struct View {
        key: String,
        /// Its launch parameters, without the look: `load` adds the one shown now.
        params: serde_json::Map<String, Value>,
        ext: String,
        surface: String,
        title: String,
        place: String,
        /// `[surface.<id>] shows` (decision 0164 §6).
        shows: &'static str,
        order: usize,
        dev: bool,
        dir: PathBuf,
        entry: String,
        app: Rc<AppView>,
        channel: HostChannel,
        status: Status,
        loaded: bool,
        good: bool,
        shown: Option<(i32, i32, i32, i32)>,
        /// Its rectangle and what is cut out of it: the popup's frame, an open menu.
        clipped: Option<(super::Rect, Vec<super::Rect>)>,
        /// A Rust view's instance (decision 0157); its child window runs `ui/tree.tsx`.
        wasm: Option<crate::wasm_views::WasmView>,
        /// A linked Rust view's crate, built again on save.
        rebuild: Option<crate::wasm_views::Rebuild>,
        /// What a linked view's reload on save follows.
        stamp: Option<std::time::SystemTime>,
    }

    // shortcut: the view list repeats views.rs's for this backend (views.rs is
    // generic over the terminal's AppView only); fold it in once views.rs takes
    // either backend. A linked view reloads on save as in the terminal; a changed
    // `[requires]` is not asked again here (Reload asks the harness).
    fn rescan(
        list: &mut Vec<View>,
        core: &Core,
        config: &AdeConfig,
        parent: HWND,
        look: &Look,
    ) {
        let installed = crate::extensions::with_views(&core.workspace);
        let mut next = Vec::new();
        for ext in &installed {
            for (surface, decl) in &ext.manifest.views {
                let key = format!("{}:{surface}", ext.id);
                let (place, order) = config.place(&key, decl.place.as_str());
                let title = decl
                    .title
                    .clone()
                    .unwrap_or_else(|| crate::extensions::title_case(surface));
                if let Some(pos) = list.iter().position(|v| v.key == key) {
                    let mut view = list.remove(pos);
                    (view.place, view.order, view.title, view.shows) = (place, order, title, decl.shows.as_str());
                    next.push(view);
                    continue;
                }
                let channel = HostChannel::new();
                // As the shell's: a view's text takes the window's colour and font from these.
                let mut params = serde_json::Map::new();
                params.insert("window".into(), json!(true));
                params.insert("desktop".into(), json!(look.desktop));
                if !look.desktop
                    && let Some(font) = super::font(super::font_installed)
                {
                    params.insert("font".into(), font);
                }
                channel.set_params(params.clone());
                core.serve_view(&channel, &key, &ext.id, surface);
                let options = AppOptions {
                    app_id: look.app_id.clone(),
                    host: channel.clone(),
                    size: (1, 1),
                    ..AppOptions::default()
                };
                let app = match AppView::new(Some(parent), options) {
                    Ok(app) => app,
                    Err(e) => {
                        log::error!("{key}: no child window: {e}");
                        continue;
                    }
                };
                // SAFETY: our own child window.
                unsafe {
                    let _ = ShowWindow(app.hwnd(), SW_HIDE);
                }
                next.push(View {
                    key,
                    ext: ext.id.clone(),
                    surface: surface.clone(),
                    title,
                    place,
                    shows: decl.shows.as_str(),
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
                    stamp: ext
                        .dev
                        .then(|| crate::views::stamp(&ext.dir, &decl.entry))
                        .flatten(),
                });
            }
        }
        for gone in std::mem::take(list) {
            gone.app.stop();
            // SAFETY: our own child window, gone with its view.
            unsafe {
                let _ =
                    nsh_platform_windows::windows::Win32::UI::WindowsAndMessaging::DestroyWindow(
                        gone.app.hwnd(),
                    );
            }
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
    }

    fn load(view: &mut View, core: &Core) {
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
                view.app.load(App::Js(bundle));
            }
            wasm.load(&view.dir.join(&view.entry));
            return;
        }
        match crate::bundles::view(&view.dir, &view.entry) {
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
                view.app.load(App::Js(bundle));
            }
            Ok(bundle) => {
                view.app.load(App::Js(bundle));
                view.status = Status::Ready;
                view.good = true;
            }
            // The last good one keeps running (decision 0147 §2).
            Err(why) if view.good => view.status = Status::Stale(why),
            Err(why) => view.status = Status::Stopped(why),
        }
    }

    /// The views as the shell lists them (the shape of `views::Views::describe`).
    fn describe(list: &[View]) -> Value {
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
                        "place": v.place, "shows": v.shows, "dev": v.dev, "state": state, "detail": detail,
                    })
                })
                .collect(),
        )
    }

    /// `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Orrery ADE.lnk`.
    fn shortcut_path() -> Option<PathBuf> {
        let appdata = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs\Orrery ADE.lnk"))
    }

    /// A per-user Start-menu shortcut to this program, `--window`, chosen
    /// from the tray (never made unasked).
    fn make_shortcut(path: &std::path::Path, args: &[String]) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let home = std::env::var_os("USERPROFILE").unwrap_or_default();
        // SAFETY: COM calls on this thread's apartment (OleInitialize above).
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| e.to_string())?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))
                .map_err(|e| e.to_string())?;
            link.SetArguments(&HSTRING::from(args.join(" ")))
                .map_err(|e| e.to_string())?;
            link.SetWorkingDirectory(&HSTRING::from(home))
                .map_err(|e| e.to_string())?;
            link.SetDescription(&HSTRING::from(
                "Orrery: agent CLIs in tabs, extensions' views beside them",
            ))
            .map_err(|e| e.to_string())?;
            // The console this program starts with flashes minimized, then goes.
            link.SetShowCmd(SW_SHOWMINNOACTIVE)
                .map_err(|e| e.to_string())?;
            let file: IPersistFile = link.cast().map_err(|e| e.to_string())?;
            file.Save(&HSTRING::from(path.as_os_str()), true)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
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
                let l = msg.lParam.0;
                let mut at = [POINT {
                    x: i32::from((l & 0xffff) as i16),
                    y: i32::from(((l >> 16) & 0xffff) as i16),
                }];
                // The press is in the coordinates of the window under it, a view's or the shell's.
                // SAFETY: windows of this thread, a buffer of one point.
                unsafe { MapWindowPoints(Some(msg.hwnd), Some(main), &mut at) };
                super::outside(frame, at[0].x, at[0].y)
            }
            _ => false,
        }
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
        if !matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN | NSH_KEYDOWN | NSH_SYSKEYDOWN) {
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
                    ToUnicode(u32::from(vk), ((bits >> 16) & 0xFF) as u32, Some(&state), &mut buf, 4)
                };
                if n != 1 {
                    return None;
                }
                String::from_utf16(&buf[..1]).ok()?
            }
        };
        Some((name, ctrl, alt))
    }

    /// Cuts `cut` = (its rectangle, the holes) out of a view's window, or gives it back whole.
    fn clip(hwnd: HWND, cut: Option<&(super::Rect, Vec<super::Rect>)>) {
        // SAFETY: our own child window; SetWindowRgn owns the region it is given.
        unsafe {
            match cut {
                Some(((_, _, w, h), holes)) => {
                    let all = CreateRectRgn(0, 0, *w, *h);
                    for &(x, y, hw, hh) in holes {
                        let gap = CreateRectRgn(x, y, x + hw, y + hh);
                        let _ = CombineRgn(Some(all), Some(all), Some(gap), RGN_DIFF);
                        let _ = DeleteObject(gap.into());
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
                crate::log::write("ERROR", "host", &format!("the shell does not compile: {why}"));
                fatal_error(&format!("Orrery's shell does not compile: {why}"));
                return 1;
            }
        }
        shell.show();
        let main = shell.hwnd();
        let mut shell_stamp = look.stamp.as_ref().and_then(|stamp| stamp());

        let mut views = Vec::new();
        rescan(&mut views, core, config, main, look);

        // The tray: a hidden child running `tray::BUNDLE`.
        let picks: Arc<Mutex<Vec<String>>> = Arc::default();
        let tray_channel = HostChannel::new();
        let sink = Arc::clone(&picks);
        tray_channel.handle("orrery.tray", move |call| {
            if let Some(id) = call.data()["id"].as_str() {
                sink.lock().expect("picks").push(id.to_owned());
            }
        });
        let exe = std::env::current_exe().ok();
        let profile = std::env::var_os("USERPROFILE").map(PathBuf::from);
        let install_dir = exe
            .as_deref()
            .and_then(|e| crate::window::update::installed_dir(e, profile.as_deref()));
        let mut update = if install_dir.is_some() {
            Update::Offered
        } else {
            Update::NotOffered
        };
        let mut installer: Option<std::process::Child> = None;
        let shortcut = shortcut_path();
        let missing = || shortcut.as_deref().is_some_and(|p| !p.exists());
        let mut menu = tray::menu(&Value::Null, missing(), update, look.desktop);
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
                view.load(App::Js(Bundle::source(tray::BUNDLE.to_owned())));
                Some(view)
            }
            Err(e) => {
                log::warn!("no tray: {e}");
                None
            }
        };

        let mut announced = Value::Null;
        let mut last_poll = std::time::Instant::now();
        let mut focus: Option<String> = None;
        let mut restart = false;
        // The open popup's frame in pixels, as of the last pass, and the popup view last raised.
        let mut frame: Option<super::Rect> = None;
        let mut raised: Option<String> = None;
        // A menu is open in the shell (as of the last pass), and it has not been asked to close yet.
        let mut menus_open = false;
        let mut menu_asked = false;
        let leader = crate::layout::parse_leader(&config.leader);
        if leader.is_none() {
            log::warn!(
                "`[keys] leader = \"{}\"` in config-ade.toml is not a key: write it like `ctrl+space` or `ctrl+b`",
                config.leader
            );
        }
        let mut pending_leader = false;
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
                        if core.shared.lock().expect("shared").chords.contains(&chord) {
                            let _ = core.shell.send("chord", json!({ "chord": chord }));
                            continue;
                        }
                    }
                    // A menu is open: nsh hears only the shell's presses, so one on a view's window closes the
                    // menu here, then goes on to the view (a desktop menu's press outside).
                    if menus_open
                        && matches!(msg.message, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN)
                        && views.iter().any(|v| {
                            let w = v.app.hwnd();
                            w == msg.hwnd || IsChild(w, msg.hwnd).as_bool()
                        })
                    {
                        let _ = core.shell.send("menu.close", json!({}));
                        menus_open = false;
                        menu_asked = true;
                    }
                    // As the terminal: `esc` or a press outside closes the popup, and nothing else hears it;
                    // not while a menu is open over it (its own Esc and presses are the menu's).
                    if !menus_open
                        && let Some(f) = frame
                        && closes_popup(&msg, main, f)
                    {
                        let _ = core.shell.send("popup.close", json!({}));
                        frame = None;
                        continue;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            let (rescan_asked, reload, refused, blocks, quit, view_focus, tabs, popup, footers, hold) = {
                let mut s = core.shared.lock().expect("shared");
                (
                    std::mem::take(&mut s.rescan),
                    std::mem::take(&mut s.reload),
                    std::mem::take(&mut s.refused),
                    s.blocks.clone(),
                    s.quit,
                    s.view_focus.clone(),
                    s.tabs.clone(),
                    s.popup.clone(),
                    s.footers.clone(),
                    s.hold_views,
                )
            };
            if quit {
                break;
            }
            let menus = core.shared.lock().expect("shared").menus.clone();
            if menus.is_empty() {
                menu_asked = false;
            }
            menus_open = !menus.is_empty() && !menu_asked;
            // The window lost the focus (another app, a click on the desktop): the menu closes, as the system's does.
            // SAFETY: a plain call.
            if menus_open && unsafe { GetForegroundWindow() } != main {
                let _ = core.shell.send("menu.close", json!({}));
                menus_open = false;
                menu_asked = true;
            }
            if rescan_asked {
                rescan(&mut views, core, config, main, look);
            }
            let poll = last_poll.elapsed() >= std::time::Duration::from_millis(500);
            if poll {
                last_poll = std::time::Instant::now();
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
                if now != shell_stamp {
                    shell_stamp = now;
                    match (look.shell)() {
                        Ok(bundle) => {
                            shell.load(App::Js(bundle));
                            announced = Value::Null;
                            eprintln!("orrery --dev: reloaded");
                        }
                        Err(why) => eprintln!(
                            "orrery --dev: kept the last shell, this one does not compile:\n{why}"
                        ),
                    }
                }
            }
            for view in &mut views {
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
            let list = describe(&views);
            if list != announced {
                // A view that stopped, kept its last good build, or was refused: why, once per change.
                for v in list.as_array().into_iter().flatten().filter(|v| matches!(v["state"].as_str(), Some("stopped" | "stale" | "refused")) && !announced.as_array().is_some_and(|a| a.contains(v))) {
                    crate::log::warn(&format!("view:{}", v["key"].as_str().unwrap_or_default()), &format!("{}: {}", v["state"].as_str().unwrap_or_default(), v["detail"].as_str().map_or_else(|| v["detail"].to_string(), str::to_owned)));
                }
                core.shared.lock().expect("shared").views = list.clone();
                let _ = core.shell.send("views", list.clone());
                announced = list;
            }

            // Each view over its block; a view with none is hidden.
            // SAFETY: plain calls on our own windows.
            let dpi = unsafe { GetDpiForWindow(main) }.max(96);
            frame = popup.as_ref().map(|p| super::pixels(p, look.unit, dpi));
            let popup_key = popup.as_ref().map(|p| p.key.as_str());
            if popup_key.is_none() {
                raised = None;
            }
            let menu_px: Vec<super::Rect> =
                menus.iter().map(|m| super::pixels(m, look.unit, dpi)).collect();
            for view in &mut views {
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
                    let hwnd = view.app.hwnd();
                    unsafe {
                        match at {
                            Some((x, y, w, h)) => {
                                let _ = MoveWindow(hwnd, x, y, w, h, true);
                                let _ = ShowWindow(hwnd, SW_SHOW);
                            }
                            None => {
                                let _ = ShowWindow(hwnd, SW_HIDE);
                            }
                        }
                    }
                    view.shown = at;
                }
                // The shell draws the popup's frame in the main window: the views under it are cut away there,
                // and the popup's own view goes over every other one.
                let is_popup = Some(view.key.as_str()) == popup_key;
                if is_popup {
                    if at.is_some() && raised.as_deref() != popup_key {
                        // SAFETY: our own child window.
                        unsafe {
                            let _ = SetWindowPos(
                                view.app.hwnd(),
                                Some(HWND_TOP),
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                            );
                        }
                        raised = Some(view.key.clone());
                    }
                }
                // An open menu is cut out of every view (the popup's too): the shell draws it over them all.
                let cut = at.and_then(|r| {
                    let mut holes: Vec<super::Rect> =
                        menu_px.iter().filter_map(|m| super::hole(r, *m)).collect();
                    if !is_popup
                        && !footers.contains(&view.key)
                        && let Some(h) = frame.and_then(|f| super::hole(r, f))
                    {
                        holes.push(h);
                    }
                    (!holes.is_empty()).then_some((r, holes))
                });
                if cut != view.clipped {
                    clip(view.app.hwnd(), cut.as_ref());
                    view.clipped = cut;
                }
            }
            // The shell decides which block has the keys (a click, an inner tab).
            if view_focus != focus {
                let target = view_focus
                    .as_ref()
                    .and_then(|k| views.iter().find(|v| &v.key == k))
                    .map_or(main, |v| v.app.hwnd());
                // SAFETY: our own window.
                unsafe {
                    let _ = SetFocus(Some(target));
                }
                focus = view_focus;
            }

            // The tray: what was chosen, then what it shows.
            let chosen = std::mem::take(&mut *picks.lock().expect("picks"));
            for id in chosen {
                match id.as_str() {
                    "open" => bring_forward(main),
                    "quit" => unsafe { PostQuitMessage(0) },
                    "shortcut" => {
                        if let Some(path) = &shortcut
                            && let Err(why) = make_shortcut(path, &look.restart)
                        {
                            fatal_error(&format!(
                                "The Start-menu shortcut could not be made ({why}): {} is where it goes",
                                path.display()
                            ));
                        }
                    }
                    "update" => {
                        if let Some(dir) = &install_dir {
                            match crate::window::update::start(dir) {
                                Ok(child) => {
                                    installer = Some(child);
                                    update = Update::Running;
                                }
                                Err(e) => fatal_error(&format!(
                                    "The installer did not start ({e}): run `irm {} | iex` in PowerShell",
                                    crate::window::update::INSTALLER
                                )),
                            }
                        }
                    }
                    "restart" => {
                        restart = true;
                        unsafe { PostQuitMessage(0) };
                    }
                    tab => {
                        // The desktop's session, by name: its tab opened, started when it is not running.
                        if let Some(name) = tab.strip_prefix("session:") {
                            bring_forward(main);
                            let _ = core.shell.send("session.show", json!({ "name": name }));
                        } else if let Some(n) = tab.strip_prefix("tab:") {
                            bring_forward(main);
                            // The shell's own leader keys: 1–9 picks a tab.
                            let _ = core.shell.send("leader", json!({ "key": n }));
                        }
                    }
                }
            }
            if let Some(child) = &mut installer
                && let Ok(Some(status)) = child.try_wait()
            {
                update = if status.success() {
                    Update::Installed
                } else {
                    Update::Failed
                };
                installer = None;
            }
            let next = tray::menu(&tabs, missing(), update, look.desktop);
            if next != menu {
                let _ = tray_channel.send("tray", next.clone());
                menu = next;
            }

            // SAFETY: waits for a message, or 50 ms for the next tick.
            unsafe {
                let _ = MsgWaitForMultipleObjects(None, false, 50, QS_ALLINPUT);
            }
        }
        for view in &views {
            view.app.stop();
        }
        if let Some(t) = &tray_view {
            t.stop();
        }
        shell.stop();
        if restart && let Some(exe) = exe {
            let started = std::process::Command::new(exe)
                .args(&look.restart)
                .arg("--workspace")
                .arg(&core.workspace)
                .spawn();
            if let Err(e) = started {
                fatal_error(&format!(
                    "Orrery did not start again ({e}): open it from the Start menu"
                ));
            }
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_in_cells_is_its_rectangle_in_pixels() {
        let b = Block {
            key: "changes:panel".into(),
            x: 10,
            y: 3,
            w: 20,
            h: 5,
        };
        assert_eq!(pixels(&b, CELL, 96), (80, 48, 160, 80));
        // 150 %: the shell's cells are points, the child window's pixels.
        assert_eq!(pixels(&b, CELL, 144), (120, 72, 240, 120));
        // The desktop client's blocks are points already.
        assert_eq!(pixels(&b, (1, 1), 144), (15, 4, 30, 7));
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
        // A pane on the right, partly under it: the hole is in the pane's own coordinates.
        assert_eq!(hole((250, 0, 200, 400), frame), Some((0, 50, 50, 100)));
        // A view wholly inside the frame is cut away whole.
        assert_eq!(hole((120, 60, 10, 10), frame), Some((0, 0, 10, 10)));
        // Beside it or touching its edge: nothing.
        assert_eq!(hole((300, 0, 100, 400), frame), None);
        assert_eq!(hole((0, 150, 500, 20), frame), None);
    }

    #[test]
    fn the_font_is_one_cell_wide() {
        let cascadia = font(|f| f == "CascadiaMono.ttf").unwrap();
        assert_eq!(cascadia["family"], "Cascadia Mono");
        let size = cascadia["size"].as_f64().unwrap();
        assert!((size * 1200.0 / 2048.0 - 8.0).abs() < 1e-9);
        let consolas = font(|f| f == "consola.ttf").unwrap();
        assert_eq!(consolas["family"], "Consolas");
        assert!(font(|_| false).is_none());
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
    fn the_leader_then_one_key_goes_to_the_shell_and_twice_to_the_view() {
        let mut pending = false;
        assert_eq!(leader_step(&mut pending, false, "e"), None);
        assert_eq!(leader_step(&mut pending, true, " "), Some(None));
        assert_eq!(leader_step(&mut pending, false, "e"), Some(Some("e".into())));
        assert!(!pending);
        assert_eq!(leader_step(&mut pending, true, " "), Some(None));
        assert_eq!(leader_step(&mut pending, true, " "), None, "twice: the view gets it");
        assert!(!pending);
    }
}
