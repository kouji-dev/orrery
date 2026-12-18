//! A hand edit to `config-ade.toml` reaches the running shell (UX A30). The person's file and the workspace's are
//! watched; once a change settles the shell hears `config.changed` and reads its settings again (`orrery.about`).
//! Nothing is placed or loaded again: views keep running. A file that does not read sends `{ problem }` and the
//! setup before stays.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use ::notify::{RecursiveMode, Watcher as _};
use orrery_config::ade;

/// An editor's save is several events (truncate, write, rename): one read after this quiet time.
const SETTLE: Duration = Duration::from_millis(300);

/// What the shell hears for the files as they are now: `{}` when they read, else `{ problem }` with the file and why.
pub(crate) fn changed(workspace: &Path) -> serde_json::Value {
    match ade::AdeConfig::load(Some(workspace)) {
        Ok(_) => serde_json::json!({}),
        Err(e) => serde_json::json!({ "problem": format!("{}: {}", e.file, e.message) }),
    }
}

fn read(files: &[PathBuf]) -> Vec<Option<Vec<u8>>> {
    files.iter().map(|f| std::fs::read(f).ok()).collect()
}

/// Watches until `said` returns false or the watcher ends. `said` is called once per settled change of the files'
/// bytes: an event for another file of the folder, or a save that changed nothing, says nothing.
pub(crate) fn watch(
    files: Vec<PathBuf>,
    mut said: impl FnMut() -> bool + Send + 'static,
) -> Result<(), String> {
    let (tx, rx) = mpsc::channel::<::notify::Result<::notify::Event>>();
    let mut watcher = ::notify::recommended_watcher(tx).map_err(|e| e.to_string())?;
    // The folders, not the files: an editor replaces the file on save, and a watch on the file would end there.
    let mut dirs: Vec<&Path> = files
        .iter()
        .filter_map(|f| f.parent())
        .filter(|d| d.is_dir())
        .collect();
    dirs.sort();
    dirs.dedup();
    for d in dirs {
        watcher
            .watch(d, RecursiveMode::NonRecursive)
            .map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let names: Vec<std::ffi::OsString> = files
        .iter()
        .filter_map(|f| f.file_name().map(Into::into))
        .collect();
    std::thread::Builder::new()
        .name("config-watch".into())
        .spawn(move || {
            let _keep = watcher;
            let mut last = read(&files);
            while let Ok(event) = rx.recv() {
                let ours = |e: &::notify::Result<::notify::Event>| {
                    e.as_ref().is_ok_and(|e| {
                        e.paths
                            .iter()
                            .any(|p| p.file_name().is_some_and(|n| names.iter().any(|m| m == n)))
                    })
                };
                if !ours(&event) {
                    continue;
                }
                std::thread::sleep(SETTLE);
                while rx.try_recv().is_ok() {}
                let now = read(&files);
                if now == last {
                    continue;
                }
                last = now;
                if !said() {
                    return;
                }
            }
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Starts the watch for the app's life. A watch that cannot start is logged: a restart still applies an edit.
pub fn serve(core: &crate::host::Core) {
    let files: Vec<PathBuf> = ade::user_path()
        .into_iter()
        .chain([ade::workspace_path(&core.workspace)])
        .collect();
    let c = core.clone();
    if let Err(why) = watch(files, move || {
        let _ = c.shell.send("config.changed", changed(&c.workspace));
        true
    }) {
        crate::log::warn(
            "host",
            &format!(
                "config-ade.toml is not watched ({why}): restart Orrery after editing it by hand"
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_edit_is_said_once_and_an_equal_save_or_another_file_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config-ade.toml");
        std::fs::write(&file, "[layout]\nrail = \"full\"\n").unwrap();
        let (tx, rx) = mpsc::channel();
        watch(vec![file.clone()], move || tx.send(()).is_ok()).unwrap();
        let wait = Duration::from_secs(5);
        std::fs::write(dir.path().join("other.toml"), "x = 1\n").unwrap();
        std::fs::write(&file, "[layout]\nrail = \"full\"\n").unwrap();
        assert!(
            rx.recv_timeout(SETTLE * 4).is_err(),
            "nothing changed in the file"
        );
        std::fs::write(&file, "[layout]\nrail = \"icons\"\n").unwrap();
        rx.recv_timeout(wait).expect("the edit is said");
        assert!(rx.recv_timeout(SETTLE * 4).is_err(), "said once");
    }

    #[test]
    fn a_file_that_does_not_read_says_which_and_why() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".orrery")).unwrap();
        ade::trust_in_process(dir.path());
        assert_eq!(changed(dir.path()).get("problem"), None);
        std::fs::write(ade::workspace_path(dir.path()), "[layout\n").unwrap();
        let p = changed(dir.path())["problem"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        assert!(p.contains("config-ade.toml"), "{p}");
    }
}
