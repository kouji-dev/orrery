//! `orrery.pickPath { kind: "folder" | "file", title?, start? }`: the system's open dialog for a path field
//! (`ui/path-field.tsx`). Answers `{ path }` with forward slashes, or `{ path: null }` when cancelled.
//!
//! nsh shows its dialogs only for Rust components (`nsh_core::element::pick_paths`); a host call has none, so the
//! dialog is shown here as nsh's Windows platform shows it: `IFileOpenDialog` on a thread of its own (a
//! single-threaded COM apartment), owned by the window in front, so the window's message loop never waits in it.
//!
//! On macOS and Linux the dialog is a program the platform layer names (`Desktop::pick_command`: AppleScript's
//! `choose folder`, `zenity`), run here and read: the path it prints, or nothing when cancelled.
//!
//! Limits: this computer's paths only; one dialog at a time is the person's doing, not enforced; `start` is used
//! only when it is a folder or a file that exists; Linux needs `zenity` (the refusal says so); a refusal is said
//! in the footer and written to the log.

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
            if let Err(why) = &picked {
                orrery_app::log::warn("host", &format!("the path picker did not open: {why}"));
            }
            call.reply(picked.map(|p| json!({ "path": p.as_deref().map(shown) })));
        });
    });
}

/// The folder the dialog opens in for the field's value: the folder itself, a file's folder, else none.
pub fn start_dir(value: &str) -> Option<PathBuf> {
    let v = value.trim();
    let path = match v.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            <orrery_platform::Os as orrery_platform::Paths>::home()?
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
fn show(
    folders: bool,
    title: Option<&str>,
    start: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    use nsh_platform_windows::windows::{
        Win32::{
            Foundation::ERROR_CANCELLED,
            System::Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize,
            },
            UI::{
                Shell::{
                    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog,
                    IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
                },
                WindowsAndMessaging::GetForegroundWindow,
            },
        },
        core::{HRESULT, HSTRING},
    };
    let failed = |e: nsh_platform_windows::windows::core::Error| {
        format!("The dialog did not open ({}): type the path", e.message())
    };
    // SAFETY: COM initialized for this thread, which owns the dialog until it returns; the strings outlive the calls
    // that read them; the name the shell allocated is freed once copied.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(failed)?;
        let result = (|| {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let options = dialog.GetOptions()?
                | FOS_FORCEFILESYSTEM
                | if folders {
                    FOS_PICKFOLDERS
                } else {
                    FOS_FILEMUSTEXIST
                };
            dialog.SetOptions(options)?;
            if let Some(title) = title {
                dialog.SetTitle(&HSTRING::from(title))?;
            }
            if let Some(folder) = start {
                let item: Result<IShellItem, _> =
                    SHCreateItemFromParsingName(&HSTRING::from(folder.as_os_str()), None);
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
fn show(
    folders: bool,
    title: Option<&str>,
    start: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    use orrery_platform::{Desktop, Os};
    let title = title.unwrap_or(if folders {
        "Choose a folder"
    } else {
        "Choose a file"
    });
    let Some((program, args)) = Os::pick_command(folders, title, start) else {
        return Err("This system has no picker in Orrery yet: type the path".to_owned());
    };
    let out = std::process::Command::new(&program)
        .args(&args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| {
            format!(
                "The dialog did not open (`{program}`: {e}): {}",
                Os::PICK_MISSING
            )
        })?;
    picked(
        out.status.success(),
        &String::from_utf8_lossy(&out.stdout),
        &String::from_utf8_lossy(&out.stderr),
        Os::PICK_CANCELLED,
    )
}

/// What the dialog's program answered: the path it printed, none when the person cancelled, else what it said.
#[cfg_attr(windows, allow(dead_code))]
fn picked(
    ok: bool,
    stdout: &str,
    stderr: &str,
    cancelled: &str,
) -> Result<Option<PathBuf>, String> {
    let path = stdout.trim_end_matches(['\r', '\n']);
    if ok && !path.is_empty() {
        return Ok(Some(PathBuf::from(path)));
    }
    let said = stderr.trim();
    if said.is_empty() || (!cancelled.is_empty() && said.contains(cancelled)) {
        return Ok(None);
    }
    Err(format!(
        "The dialog did not open ({}): type the path",
        said.lines().last().unwrap_or(said)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dialogs_program_answers_a_path_a_cancel_or_why_not() {
        assert_eq!(
            picked(true, "/Users/me/api/\n", "", "-128"),
            Ok(Some(PathBuf::from("/Users/me/api/")))
        );
        // Cancel: AppleScript says -128, zenity says nothing.
        assert_eq!(
            picked(false, "", "execution error: User canceled. (-128)", "-128"),
            Ok(None)
        );
        assert_eq!(picked(false, "", "", ""), Ok(None));
        let why = picked(false, "", "Gtk-WARNING\ncannot open display", "").unwrap_err();
        assert!(
            why.contains("cannot open display") && why.ends_with("type the path"),
            "{why}"
        );
    }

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
        assert_eq!(
            start_dir(&dir.join("no-such-folder-here").to_string_lossy()),
            None
        );
    }
}
