//! System-tray icon behind the top bar's "Hide to tray" cell. The window's own
//! close button is unchanged (it quits); hiding is a separate, reversible act:
//! the tray icon is the way back. Left click shows and focuses the window; the
//! menu has Show and Quit. Quit goes through `AppHandle::exit`, so the usual
//! `RunEvent::ExitRequested` teardown (PTYs, in-flight agents) runs.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};

const ID_SHOW: &str = "tray-show";
const ID_QUIT: &str = "tray-quit";

/// What a tray menu entry asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Quit,
}

/// Map a menu item id to its action; unknown ids are ignored.
pub fn action_for(id: &str) -> Option<TrayAction> {
    match id {
        ID_SHOW => Some(TrayAction::Show),
        ID_QUIT => Some(TrayAction::Quit),
        _ => None,
    }
}

/// Bring the main window back: show it, restore it if minimised, focus it.
fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

/// Build the tray icon. Called once from `setup`; a failure leaves the app
/// without a tray (and the frontend's hide would then be unrecoverable, so the
/// command refuses when no tray exists — see `hide_to_tray`).
pub fn init<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, ID_SHOW, "Show", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, ID_QUIT, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Orrery")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match action_for(event.id().as_ref()) {
            Some(TrayAction::Show) => show_main(app),
            Some(TrayAction::Quit) => app.exit(0),
            None => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Hide the window to the tray. Refuses when there is no tray icon to bring it
/// back from, so a failed tray build can never strand a hidden window.
#[tauri::command]
pub fn hide_to_tray(app: AppHandle, window: tauri::WebviewWindow) -> Result<(), String> {
    if app.tray_by_id("main").is_none() {
        return Err("no tray icon is available, so the window was not hidden".into());
    }
    window.hide().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_map_to_actions() {
        assert_eq!(action_for("tray-show"), Some(TrayAction::Show));
        assert_eq!(action_for("tray-quit"), Some(TrayAction::Quit));
        assert_eq!(action_for("other"), None);
    }
}
