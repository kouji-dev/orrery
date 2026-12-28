//! A hand edit to `config-ade.toml` reaches the running shell (UX A30). The person's file and the workspace's are
//! watched; once a change settles the shell hears `config.changed` and reads its settings again (`orrery.about`).
//! Nothing is placed or loaded again: views keep running. A file that does not read sends its `problem`, and the last
//! setup that did stays in force (decision 0200): [`state`]. `orrery.configPutBack` is in `sessions.rs`, on its worker.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use ::notify::{RecursiveMode, Watcher as _};
use orrery_config::ade;
use serde_json::{Value, json};

/// An editor's save is several events (truncate, write, rename): one read after this quiet time.
const SETTLE: Duration = Duration::from_millis(300);

/// What `config.changed` carries and `orrery.configState` answers for the files as they are now:
/// `{ problem?, file?, kept?, yours?, unknown: [] }`. `problem`: why `file` does not read; `kept`: the seconds since 1970 of
/// the setup shown instead (none: the defaults); `yours`: the person's file, not the workspace's; `unknown`: what is ignored.
fn state(workspace: &Path) -> Value {
    let (_, trouble, unknown) = crate::layout::AdeConfig::load(workspace);
    said(trouble.as_ref(), &unknown)
}

fn said(trouble: Option<&ade::Trouble>, unknown: &[String]) -> Value {
    let mut v = json!({ "unknown": unknown });
    if let Some(t) = trouble {
        v["problem"] = json!(t.message);
        v["file"] = json!(t.file);
        v["yours"] = json!(t.yours);
        if let Some(at) = t.kept {
            v["kept"] = json!(at);
        }
    }
    v
}

/// The same in the log, as information: a slip in the person's file is never an error report.
pub(crate) fn log(trouble: Option<&ade::Trouble>, unknown: &[String]) {
    if let Some(t) = trouble {
        let now = match (t.yours, t.kept) {
            (false, _) => "your own setup applies",
            (true, Some(_)) => "the last setup that did is in force",
            (true, None) => "the defaults are in force",
        };
        crate::log::info(
            "config",
            &format!("{} is not read: {}: {now}", t.file, t.message),
        );
    }
    if !unknown.is_empty() {
        let named = &unknown[..unknown.len().min(20)];
        crate::log::info(
            "config",
            &format!(
                "config-ade.toml: {} ignored: {}",
                unknown.len(),
                named.join(", ")
            ),
        );
    }
}

/// Copies the person's file when it reads ([`ade::keep`]).
pub(crate) fn keep() {
    if let Some(Err(e)) = ade::user_path().map(|f| ade::keep(&f)) {
        crate::log::warn(
            "config",
            &format!("the copy of config-ade.toml was not written: {e}"),
        );
    }
}

/// The person's file as text, to change it or to act on it: never its copy.
///
/// # Errors
///
/// It does not read: why, and the way out. Nothing is written over it.
pub(crate) fn writable(file: &Path) -> Result<String, String> {
    match ade::text_in_force(file) {
        (text, None) => Ok(text),
        (_, Some(t)) => Err(format!(
            "{}: {}: nothing is saved until it reads: fix the file{}",
            t.file,
            t.message,
            if t.kept.is_some() {
                ", or press Use that setup in the footer"
            } else {
                ""
            }
        )),
    }
}

/// Where `file` really is ends in `.toml`, or it is not there.
fn is_toml(file: &Path) -> bool {
    file.canonicalize()
        .map_or(true, |f| f.extension().is_some_and(|e| e == "toml"))
}

/// The file `orrery.openConfig` opens: the workspace's when it is the one that does not read, else the person's.
fn to_open(trouble: Option<ade::Trouble>, user: Option<PathBuf>) -> Result<PathBuf, String> {
    let file = match trouble.filter(|t| !t.yours) {
        // A repository can commit a link there: the system's app for a script would run it.
        Some(t) if !is_toml(Path::new(&t.file)) => {
            return Err(format!(
                "{} is a link to a file that is not TOML: it is not opened",
                t.file
            ));
        }
        Some(t) => PathBuf::from(t.file),
        None => user.ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?,
    };
    if file.is_file() {
        Ok(file)
    } else {
        Err(format!(
            "{} is not there yet: change a setting to make it",
            file.display()
        ))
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
    // Before the thread runs: an edit it would find already made was never said.
    let mut last = read(&files);
    std::thread::Builder::new()
        .name("config-watch".into())
        .spawn(move || {
            let _keep = watcher;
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
    let c = core.clone();
    core.shell.handle("orrery.configState", move |call| {
        call.resolve(state(&c.workspace));
    });
    // With the system's app for it, as `orrery.openLog`: never a path of the call.
    let c = core.clone();
    core.shell.handle("orrery.openConfig", move |call| {
        let trouble = ade::in_force(Some(&c.workspace)).trouble;
        call.reply(to_open(trouble, ade::user_path()).and_then(|file| {
            crate::fsops::open_with_os(&file, false)
                .map(|()| json!({}))
                .map_err(|e| {
                    format!(
                        "The file did not open ({e}): open {} by hand",
                        file.display()
                    )
                })
        }));
    });
    let files: Vec<PathBuf> = ade::user_path()
        .into_iter()
        .chain([ade::workspace_path(&core.workspace)])
        .collect();
    let c = core.clone();
    // The app's own saves come here too: the log hears of the same thing once.
    let logged = parking_lot::Mutex::new((None, Vec::new()));
    if let Err(why) = watch(files, move || {
        let (_, trouble, unknown) = crate::layout::AdeConfig::load(&c.workspace);
        let now = (trouble.clone(), unknown.clone());
        if std::mem::replace(&mut *logged.lock(), now.clone()) != now {
            log(trouble.as_ref(), &unknown);
        }
        let _ = c
            .shell
            .send("config.changed", said(trouble.as_ref(), &unknown));
        keep();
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
        let file = ade::workspace_path(dir.path());
        assert_eq!(state(dir.path()).get("problem"), None);
        std::fs::write(&file, "[layout\n").unwrap();
        let s = state(dir.path());
        assert!(
            s["problem"].as_str().unwrap().starts_with("line 1"),
            "{s:?}"
        );
        assert_eq!(s["file"], file.display().to_string());
        assert_eq!((&s["yours"], s.get("kept")), (&json!(false), None));
        std::fs::write(
            &file,
            "[layout]\nrihgt = []\n[layout.height]\n\"a:b\" = \"tall\"\n",
        )
        .unwrap();
        let s = state(dir.path());
        assert_eq!(s.get("problem"), None);
        let notes = s["unknown"].to_string();
        assert!(
            notes.contains("layout.rihgt") && notes.contains("layout.height.a:b"),
            "{notes}"
        );
    }

    #[test]
    fn the_file_opened_is_the_workspaces_only_when_it_is_the_one_that_does_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let (user, ws) = (dir.path().join("user.toml"), dir.path().join("ws.toml"));
        let bad = |file: &Path, yours: bool| {
            Some(ade::Trouble {
                file: file.display().to_string(),
                message: "x".to_owned(),
                kept: None,
                yours,
            })
        };
        assert!(
            to_open(None, Some(user.clone()))
                .unwrap_err()
                .contains("not there yet")
        );
        std::fs::write(&user, "").unwrap();
        std::fs::write(&ws, "").unwrap();
        assert_eq!(to_open(None, Some(user.clone())), Ok(user.clone()));
        assert_eq!(
            to_open(bad(&user, true), Some(user.clone())),
            Ok(user.clone())
        );
        assert_eq!(to_open(bad(&ws, false), Some(user.clone())), Ok(ws));
        // What a link leads to is what counts.
        let script = dir.path().join("run.cmd");
        std::fs::write(&script, "").unwrap();
        assert!(
            to_open(bad(&script, false), Some(user))
                .unwrap_err()
                .contains("not TOML")
        );
    }
}
