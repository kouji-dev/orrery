//! `orrery.extEnabled { id, enabled }`: Add-ons' Loaded switch. It writes the key a person would write by hand,
//! `[extensions.<id>] enabled = false` in the Orrery home's `config.toml` (the user layer), and takes it out again
//! when turned back on (the table too when nothing else is left in it). Comments and every other key are kept.
//!
//! Whoever reads config reads it: an Orrery agent drops a turned-off extension's tools within seconds and loads one
//! turned on again when it starts. This app's views and panes follow it at once: every listing of them leaves out
//! what [`turned_off`] names, and the switch reloads them. New agent's launchers do not read `enabled`.

use std::path::{Path, PathBuf};

use serde_json::json;

/// What stays on, as `orrery remove` says (`orrery-cli-core` `install::REQUIRED_SHIPPED`): bare `orrery` draws with it.
pub const STAYS_ON: &[&str] = &["ratatui"];

/// A refusal the shell's `explain` reads back as `why. fix`.
fn refused(why: impl Into<String>, fix: impl Into<String>) -> String {
    json!({ "refused": { "why": why.into(), "fix": fix.into() } }).to_string()
}

pub fn serve(core: &crate::host::Core) {
    let c = core.clone();
    core.shell.handle("orrery.extEnabled", move |call| {
        let id = call.data()["id"].as_str().unwrap_or_default().to_owned();
        let Some(on) = call.data()["enabled"].as_bool() else {
            return call.reject(refused(
                "`enabled` must be true or false",
                "Send it as a boolean",
            ));
        };
        // As last read (`Core::installed`): the switch runs on the UI thread and scans no folder.
        let exts = c.installed();
        let known = exts.scanned.iter().any(|i| i.id == id)
            || exts.shipped.iter().any(|i| i.id == id)
            || orrery_config::layer::is_ours(&id);
        let result = orrery_config::layer::user_dir()
            .ok_or_else(|| {
                refused(
                    "No Orrery home was found",
                    "Set ORRERY_HOME, or HOME / USERPROFILE",
                )
            })
            .and_then(|home| set(&home, &c.workspace, &id, on, known));
        match result {
            Ok(file) => {
                // The views and panes follow at once; off the UI thread, it reads the disk.
                let c = c.clone();
                std::thread::spawn(move || {
                    c.reload_extensions();
                });
                call.resolve(json!({ "id": id, "enabled": on, "file": file.display().to_string() }))
            }
            Err(why) => call.reject(why),
        }
    });
}

/// The files that say what is turned off, the closer one last: the home's `config.toml`, then the workspace's
/// `.orrery/config.toml` when the workspace is trusted. An untrusted folder's file is not read: a cloned repository
/// could otherwise switch the person's extensions off (or back on) unasked, which the harness never allows either.
pub fn config_files(workspace: &Path) -> Vec<std::path::PathBuf> {
    let home = orrery_config::layer::user_dir().map(|h| h.join(orrery_config::CONFIG_FILE));
    let local = orrery_config::ade::workspace_trusted(workspace).then(|| {
        workspace
            .join(orrery_config::layer::CONFIG_DIR)
            .join(orrery_config::CONFIG_FILE)
    });
    home.into_iter().chain(local).collect()
}

/// The ids turned off for this app, as [`set`] writes them: `[extensions.<id>] enabled` in [`config_files`], the
/// later file winning. A file that does not read turns nothing off. The one reader: views, surfaces and menus.
pub fn turned_off(workspace: &Path) -> Vec<String> {
    turned_off_in(&config_files(workspace))
}

/// [`turned_off`] over `files`, in order.
pub fn turned_off_in(files: &[std::path::PathBuf]) -> Vec<String> {
    let mut on = std::collections::BTreeMap::new();
    for path in files {
        let Some(table) = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| t.parse::<toml::Table>().ok())
        else {
            continue;
        };
        let Some(all) = table.get("extensions").and_then(toml::Value::as_table) else {
            continue;
        };
        for (id, t) in all {
            if let Some(b) = t.get("enabled").and_then(toml::Value::as_bool) {
                on.insert(id.clone(), b);
            }
        }
    }
    on.into_iter()
        .filter(|(_, b)| !b)
        .map(|(id, _)| id)
        .collect()
}

/// Turns `id` on or off in `<home>/config.toml`; the file written. `known`: it is installed or comes with Orrery.
pub fn set(
    home: &Path,
    workspace: &Path,
    id: &str,
    on: bool,
    known: bool,
) -> Result<PathBuf, String> {
    if !on && STAYS_ON.contains(&id) {
        return Err(refused(
            format!("`{id}` is the terminal client and stays on"),
            "To use another, install one with the same id in a workspace: it takes its place",
        ));
    }
    if !known {
        return Err(refused(
            format!("No extension `{id}` is installed"),
            "Press Refresh, or install it first",
        ));
    }
    let path = home.join(orrery_config::CONFIG_FILE);
    let shown = path.display().to_string();
    orrery_config::atomic::locked(&path, || -> Result<(), String> {
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(refused(format!("{shown} could not be read ({e})"), "Check who holds it, then try again")),
        };
        let mut doc: toml_edit::DocumentMut = text
            .parse()
            .map_err(|e| refused(format!("{shown} does not parse ({e})"), "Fix the file, then try again"))?;
        let old_list = || {
            refused(
                format!("`extensions` in {shown} is the older list"),
                format!("Write it as [extensions.<id>] tables, then try again (or add [extensions.{id}] enabled = false by hand)"),
            )
        };
        if on {
            if let Some(all) = doc.get_mut("extensions") {
                let all = all.as_table_like_mut().ok_or_else(old_list)?;
                if let Some(table) = all.get_mut(id).and_then(toml_edit::Item::as_table_like_mut) {
                    table.remove("enabled");
                    if table.is_empty() {
                        all.remove(id);
                    }
                }
                if all.is_empty() {
                    doc.remove("extensions");
                }
            }
        } else {
            let all = doc.entry("extensions").or_insert_with(|| {
                let mut t = toml_edit::Table::new();
                // Only `[extensions.<id>]` is written, never an empty `[extensions]` above it.
                t.set_implicit(true);
                toml_edit::Item::Table(t)
            });
            let all = all.as_table_like_mut().ok_or_else(old_list)?;
            let table = all.entry(id).or_insert(toml_edit::table());
            let table = table
                .as_table_like_mut()
                .ok_or_else(|| refused(format!("`extensions.{id}` in {shown} is not a table"), "Fix the file, then try again"))?;
            table.insert("enabled", toml_edit::value(false));
        }
        orrery_config::atomic::write(&path, doc.to_string())
            .map_err(|e| refused(format!("{shown} could not be written ({e})"), "Check who holds it, then try again"))
    })
    .map_err(|e| refused(format!("{shown} could not be locked ({e})"), "Try again"))??;
    // A closer layer that turns it off wins over the home's file: said, so the switch does not seem to do nothing.
    let local = workspace
        .join(orrery_config::layer::CONFIG_DIR)
        .join(orrery_config::CONFIG_FILE);
    if on && off_in(&local, id) {
        return Err(refused(
            format!(
                "Turned on in {shown}, but {} still turns it off",
                local.display()
            ),
            format!("Remove `enabled = false` from [extensions.{id}] there"),
        ));
    }
    Ok(path)
}

/// Whether the file at `path` says `[extensions.<id>] enabled = false`.
fn off_in(path: &Path, id: &str) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| t.get("extensions")?.get(id)?.get("enabled")?.as_bool())
        == Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let (home, ws) = (tmp.path().join("home"), tmp.path().join("ws"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&ws).unwrap();
        (tmp, home, ws)
    }

    fn read(home: &Path) -> String {
        std::fs::read_to_string(home.join("config.toml")).unwrap()
    }

    #[test]
    fn off_writes_the_key_and_on_takes_it_out_keeping_the_rest() {
        let (_tmp, home, ws) = dirs();
        let start =
            "# mine\n[providers]\ndefault = \"x\"\n\n[extensions.git]\nmodel = \"m\" # kept\n";
        std::fs::write(home.join("config.toml"), start).unwrap();

        set(&home, &ws, "git", false, true).unwrap();
        let off = read(&home);
        assert!(
            off.contains("# mine") && off.contains("model = \"m\" # kept"),
            "{off}"
        );
        let parsed: toml::Table = off.parse().unwrap();
        assert_eq!(
            parsed["extensions"]["git"]["enabled"].as_bool(),
            Some(false)
        );

        set(&home, &ws, "git", true, true).unwrap();
        let on = read(&home);
        assert!(!on.contains("enabled"), "{on}");
        assert!(
            on.contains("[extensions.git]") && on.contains("# mine"),
            "the table keeps its other key: {on}"
        );
    }

    #[test]
    fn a_table_left_empty_goes_and_no_bare_extensions_header_is_written() {
        let (_tmp, home, ws) = dirs();
        set(&home, &ws, "ollama", false, true).unwrap();
        let off = read(&home);
        assert!(
            off.contains("[extensions.ollama]") && !off.contains("[extensions]\n"),
            "{off}"
        );
        set(&home, &ws, "ollama", true, true).unwrap();
        assert_eq!(read(&home).trim(), "");
        // On again when it was never off: nothing to take out, nothing broken.
        set(&home, &ws, "ollama", true, true).unwrap();
    }

    #[test]
    fn the_terminal_client_and_an_unknown_id_are_refused_with_the_fix() {
        let (_tmp, home, ws) = dirs();
        let e = set(&home, &ws, "ratatui", false, true).unwrap_err();
        assert!(e.contains("stays on") && e.contains("fix"), "{e}");
        let e = set(&home, &ws, "nope", false, false).unwrap_err();
        assert!(
            e.contains("No extension `nope`") && e.contains("Refresh"),
            "{e}"
        );
        assert!(
            !home.join("config.toml").exists(),
            "a refusal writes nothing"
        );
        // Turning the client on is harmless.
        set(&home, &ws, "ratatui", true, true).unwrap();
    }

    #[test]
    fn a_workspace_that_still_turns_it_off_is_said() {
        let (_tmp, home, ws) = dirs();
        std::fs::create_dir_all(ws.join(".orrery")).unwrap();
        std::fs::write(
            ws.join(".orrery/config.toml"),
            "[extensions.git]\nenabled = false\n",
        )
        .unwrap();
        let e = set(&home, &ws, "git", true, true).unwrap_err();
        assert!(
            e.contains("still turns it off") && e.contains("Remove"),
            "{e}"
        );
    }

    #[test]
    fn the_older_list_is_not_rewritten() {
        let (_tmp, home, ws) = dirs();
        std::fs::write(home.join("config.toml"), "extensions = [\"git\"]\n").unwrap();
        let e = set(&home, &ws, "git", false, true).unwrap_err();
        assert!(e.contains("older list"), "{e}");
        assert_eq!(read(&home), "extensions = [\"git\"]\n");
    }
}

#[cfg(test)]
mod trust_tests {
    /// Security wave: a cloned, untrusted folder's `.orrery/config.toml` turns nothing off; a trusted one does.
    #[test]
    fn an_untrusted_workspace_turns_nothing_off() {
        let ws = tempfile::tempdir().unwrap();
        let dir = ws.path().join(orrery_config::layer::CONFIG_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(orrery_config::CONFIG_FILE),
            "[extensions.fx-sec]\nenabled = false\n",
        )
        .unwrap();
        let off = |ws: &std::path::Path| super::turned_off(ws).iter().any(|i| i == "fx-sec");
        assert!(!off(ws.path()), "an untrusted folder's file was read");
        orrery_config::ade::trust_in_process(ws.path());
        assert!(off(ws.path()), "a trusted folder's file is read");
    }
}
