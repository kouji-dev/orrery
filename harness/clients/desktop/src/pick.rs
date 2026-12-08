//! `orrery.pickPath { kind: "folder" | "file", title?, start? }`: the system's open dialog for a path field
//! (`ui/path-field.tsx`). Answers `{ path }` with forward slashes, or `{ path: null }` when cancelled.
//!
//! nsh shows its dialogs only for Rust components (`nsh_core::element::pick_paths`); a host call has none, so the
//! dialog is shown here as nsh's Windows platform shows it: `IFileOpenDialog` on a thread of its own (a
//! single-threaded COM apartment), owned by the window in front, so the window's message loop never waits in it.
//!
//! Limits: this computer's paths only; Windows only (macOS refuses with the fix: type the path); one dialog at a
//! time is the person's doing, not enforced; `start` is used only when it is a folder or a file that exists.

use std::path::{Path, PathBuf};

use nsh_engine::HostCall;
use orrery_app::host::Core;
use serde_json::json;

/// Serves `orrery.pickPath` on the shell's channel.
pub fn serve(core: &Core) {
    core.shell.handle("orrery.pickPath", |call: HostCall| {
        let d = call.data().clone();
        std::thread::spawn(move || {
            let folders = d["kind"].as_str() != Some("file");
            let start = d["start"].as_str().and_then(start_dir);
            let picked = show(folders, d["title"].as_str(), start.as_deref());
            call.reply(picked.map(|p| json!({ "path": p.as_deref().map(shown) })));
        });
    });
}

/// The folder the dialog opens in for the field's value: the folder itself, a file's folder, else none.
pub fn start_dir(value: &str) -> Option<PathBuf> {
    let v = value.trim();
    let path = match v.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .map(PathBuf::from)?
                .join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(v),
    };
    if v.is_empty() || !path.is_absolute() {
        return None;
    }
    if path.is_dir() {
        Some(path)
    } else if path.is_file() {
        path.parent().map(Path::to_path_buf)
    } else {
        None
    }
}

/// A picked path as the fields show one: forward slashes.
pub fn shown(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(windows)]
fn show(folders: bool, title: Option<&str>, start: Option<&Path>) -> Result<Option<PathBuf>, String> {
    use nsh_platform_windows::windows::{
        Win32::{
            Foundation::ERROR_CANCELLED,
            System::Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
                CoUninitialize,
            },
            UI::{
                Shell::{
                    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
                    IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
                },
                WindowsAndMessaging::GetForegroundWindow,
            },
        },
        core::{HRESULT, HSTRING},
    };
    let failed = |e: nsh_platform_windows::windows::core::Error| format!("The dialog did not open ({}): type the path", e.message());
    // SAFETY: COM initialized for this thread, which owns the dialog until it returns; the strings outlive the calls
    // that read them; the name the shell allocated is freed once copied.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(failed)?;
        let result = (|| {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM | if folders { FOS_PICKFOLDERS } else { FOS_FILEMUSTEXIST };
            dialog.SetOptions(options)?;
            if let Some(title) = title {
                dialog.SetTitle(&HSTRING::from(title))?;
            }
            if let Some(folder) = start {
                let item: Result<IShellItem, _> = SHCreateItemFromParsingName(&HSTRING::from(folder.as_os_str()), None);
                if let Ok(item) = item {
                    dialog.SetFolder(&item)?;
                }
            }
            // The window in front is ours: the button that asked was just pressed.
            match dialog.Show(Some(GetForegroundWindow())) {
                Ok(()) => {}
                Err(e) if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => return Ok(None),
                Err(e) => return Err(e),
            }
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(name.0 as *const _));
            Ok(path)
        })();
        CoUninitialize();
        result.map_err(failed)
    }
}

#[cfg(not(windows))]
fn show(_folders: bool, _title: Option<&str>, _start: Option<&Path>) -> Result<Option<PathBuf>, String> {
    Err("This system has no picker in Orrery yet: type the path".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_path_has_forward_slashes() {
        assert_eq!(shown(Path::new(r"C:\p\shop")), "C:/p/shop");
        assert_eq!(shown(Path::new("/home/me/api")), "/home/me/api");
    }

    #[test]
    fn the_dialog_starts_in_the_fields_folder_or_its_files_folder() {
        let dir = std::env::temp_dir();
        assert_eq!(start_dir(&dir.to_string_lossy()), Some(dir.clone()));
        let exe = std::env::current_exe().unwrap();
        assert_eq!(start_dir(&exe.to_string_lossy()).as_deref(), exe.parent());
        assert_eq!(start_dir(""), None);
        assert_eq!(start_dir("relative/dir"), None);
        assert_eq!(start_dir(&dir.join("no-such-folder-here").to_string_lossy()), None);
    }
}
