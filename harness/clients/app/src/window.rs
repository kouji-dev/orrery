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

/// A block (in cells) as a child window's rectangle in pixels at `dpi`.
pub fn pixels(b: &Block, dpi: u32) -> (i32, i32, i32, i32) {
    let px = |cells: u16, size: u32| (u32::from(cells) * size * dpi / 96) as i32;
    (
        px(b.x, CELL.0),
        px(b.y, CELL.1),
        px(b.w, CELL.0),
        px(b.h, CELL.1),
    )
}

#[cfg(windows)]
pub fn run(core: &Core, config: &AdeConfig) -> std::process::ExitCode {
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
            let code = win::run(&core, &config);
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

#[cfg(target_os = "macos")]
pub fn run(core: &Core, _config: &AdeConfig) -> std::process::ExitCode {
    use nsh_platform_macos::{AppOptions, AppSource, Limits, run_app, set_ui_sets};
    // The whole of nsh/base, as the terminal gets by default: the backend's own
    // default is its core part only, and the shell then mounts nothing.
    set_ui_sets(vec![nsh_base::registry()]);
    let options = AppOptions {
        host: core.shell.clone(),
        limits: Limits::standalone(),
        ..AppOptions::default()
    };
    run_app(AppSource::Bundle(crate::bundles::shell()), options)
}

#[cfg(target_os = "linux")]
pub fn run(core: &Core, _config: &AdeConfig) -> std::process::ExitCode {
    use nsh_platform_linux::{AppOptions, AppSource, Limits, run_app, set_ui_sets};
    // The whole of nsh/base, as the terminal gets by default: the backend's own
    // default is its core part only, and the shell then mounts nothing.
    set_ui_sets(vec![nsh_base::registry()]);
    let options = AppOptions {
        host: core.shell.clone(),
        limits: Limits::standalone(),
        ..AppOptions::default()
    };
    let _ = run_app(AppSource::Bundle(crate::bundles::shell()), options);
    std::process::ExitCode::SUCCESS
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn run(_core: &Core, _config: &AdeConfig) -> std::process::ExitCode {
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
                Foundation::HWND,
                System::{
                    Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile},
                    Ole::OleInitialize,
                },
                UI::{
                    HiDpi::{
                        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
                        SetProcessDpiAwarenessContext,
                    },
                    Input::KeyboardAndMouse::SetFocus,
                    Shell::{IShellLinkW, ShellLink},
                    WindowsAndMessaging::{
                        DispatchMessageW, IsIconic, MSG, MoveWindow, MsgWaitForMultipleObjects,
                        PM_REMOVE, PeekMessageW, PostQuitMessage, QS_ALLINPUT, SW_HIDE, SW_RESTORE,
                        SW_SHOW, SW_SHOWMINNOACTIVE, SetForegroundWindow, ShowWindow,
                        TranslateMessage, WM_QUIT,
                    },
                },
            },
            core::{HSTRING, Interface as _},
        },
    };
    use serde_json::{Value, json};

    use crate::{
        host::Core,
        layout::AdeConfig,
        window::tray::{self, Update},
    };

    /// The taskbar groups the app's windows by it.
    const APP_ID: &str = "dev.getorrery.ade";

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

    /// What a view's block shows (as `views::Status`, which the window keeps
    /// apart from while that list is the terminal's).
    #[derive(Clone, Debug, PartialEq)]
    enum Status {
        Ready,
        Stopped(String),
        Stale(String),
        Refused(Value),
    }

    /// An extension's view in the window: its own VM in a child window.
    struct View {
        key: String,
        ext: String,
        surface: String,
        title: String,
        place: String,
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
    }

    // shortcut: the view list repeats views.rs's for this backend (views.rs is
    // generic over the terminal's AppView only); fold it in once views.rs takes
    // either backend. Linked folders reload with the block's Reload here, not on save.
    fn rescan(list: &mut Vec<View>, core: &Core, config: &AdeConfig, parent: HWND) {
        let (installed, _) = crate::extensions::scan(&core.workspace);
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
                    (view.place, view.order, view.title) = (place, order, title);
                    next.push(view);
                    continue;
                }
                let channel = HostChannel::new();
                core.serve_view(&channel, &key, &ext.id, surface);
                let options = AppOptions {
                    app_id: APP_ID.to_owned(),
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
                    order,
                    dev: ext.dev,
                    dir: ext.dir.clone(),
                    entry: decl.entry.clone(),
                    app,
                    channel,
                    status: Status::Ready,
                    loaded: false,
                    good: false,
                    shown: None,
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

    fn load(view: &mut View) {
        view.loaded = true;
        match crate::bundles::view(&view.dir, &view.entry) {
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
                    };
                    json!({
                        "key": v.key, "ext": v.ext, "surface": v.surface, "title": v.title,
                        "place": v.place, "dev": v.dev, "state": state, "detail": detail,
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
    fn make_shortcut(path: &std::path::Path) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let home = std::env::var_os("USERPROFILE").unwrap_or_default();
        // SAFETY: COM calls on this thread's apartment (OleInitialize above).
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| e.to_string())?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))
                .map_err(|e| e.to_string())?;
            link.SetArguments(&HSTRING::from("--window"))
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

    pub fn run(core: &Core, config: &AdeConfig) -> i32 {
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
                title: "Orrery".to_owned(),
                app_id: APP_ID.to_owned(),
                host: core.shell.clone(),
                // The shell is our own code, run as an app on its own (0141 §2).
                limits: Limits::standalone(),
                notifications: true,
                ..AppOptions::default()
            },
        );
        let shell = match shell {
            Ok(shell) => shell,
            Err(e) => {
                fatal_error(&format!("Orrery could not open a window: {e}"));
                return 1;
            }
        };
        shell.load(App::Js(crate::bundles::shell()));
        shell.show();
        let main = shell.hwnd();

        let mut views = Vec::new();
        rescan(&mut views, core, config, main);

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
        let mut menu = tray::menu(&Value::Null, missing(), update);
        tray_channel.set_params(menu.as_object().cloned().unwrap_or_default());
        let tray_view = AppView::new(
            Some(main),
            AppOptions {
                app_id: APP_ID.to_owned(),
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
        let mut focus: Option<String> = None;
        let mut restart = false;
        'run: loop {
            let mut msg = MSG::default();
            // SAFETY: the standard message loop (nsh's thread hook keeps
            // captured keys from becoming text).
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        break 'run;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            let (rescan_asked, reload, refused, blocks, quit, view_focus, tabs) = {
                let mut s = core.shared.lock().expect("shared");
                (
                    std::mem::take(&mut s.rescan),
                    std::mem::take(&mut s.reload),
                    std::mem::take(&mut s.refused),
                    s.blocks.clone(),
                    s.quit,
                    s.view_focus.clone(),
                    s.tabs.clone(),
                )
            };
            if quit {
                break;
            }
            if rescan_asked {
                rescan(&mut views, core, config, main);
            }
            for view in &mut views {
                if !view.loaded || reload.contains(&view.key) {
                    load(view);
                }
                if let Some((_, r)) = refused.iter().rev().find(|(k, _)| *k == view.key) {
                    view.status = Status::Refused(r.clone());
                }
            }
            let list = describe(&views);
            if list != announced {
                core.shared.lock().expect("shared").views = list.clone();
                let _ = core.shell.send("views", list.clone());
                announced = list;
            }

            // Each view over its block; a view with none is hidden.
            // SAFETY: plain calls on our own windows.
            let dpi = unsafe { GetDpiForWindow(main) }.max(96);
            for view in &mut views {
                let at = blocks
                    .iter()
                    .find(|b| b.key == view.key)
                    .filter(|_| matches!(view.status, Status::Ready | Status::Stale(_)))
                    .map(|b| super::pixels(b, dpi));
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
                            && let Err(why) = make_shortcut(path)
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
                        if let Some(n) = tab.strip_prefix("tab:") {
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
            let next = tray::menu(&tabs, missing(), update);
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
                .arg("--window")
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
        assert_eq!(pixels(&b, 96), (80, 48, 160, 80));
        // 150 %: the shell's cells are points, the child window's pixels.
        assert_eq!(pixels(&b, 144), (120, 72, 240, 120));
    }
}
