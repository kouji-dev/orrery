//! Coming from the old ADE (decision 0159): the first run's question asks the
//! harness (`orrery ade import --check --json`), the answer runs it; the saved
//! projects and agents of `config-ade.toml` go to the views' state, their
//! session ids stay here.

use std::{collections::HashMap, path::Path};

use orrery_config::ade;
use serde_json::{Value, json};

use crate::host::Core;

/// What `config-ade.toml` saved: the views' part, and the sessions they never see.
#[derive(Clone, Debug, Default)]
pub struct Saved {
    /// `[{ name, path }]`.
    pub projects: Value,
    /// `[{ name, project?, launcher, folder, branch?, session, missing, icon? }]`.
    pub agents: Value,
    /// Agent name -> its session id.
    pub sessions: HashMap<String, String>,
    /// Each launcher's glyph and its brand's colour, for the terminal's last colour pass (`tui::graphite`).
    pub icons: Vec<(String, [u8; 3])>,
}

/// Both layers of `config-ade.toml`; nothing when they do not read (the app
/// has said why at start).
pub fn read(workspace: &Path) -> Saved {
    let Ok(c) = ade::AdeConfig::load(Some(workspace)) else {
        return Saved::default();
    };
    // Each agent's CLI's icon, from its launcher's manifest (none for a launcher that is not installed).
    let icons = crate::extensions::launcher_icons(
        &crate::extensions::scan(workspace).0,
        &crate::extensions::shipped(),
    );
    Saved {
        projects: c
            .projects
            .iter()
            .map(|p| json!({ "name": p.name, "path": p.path }))
            .collect(),
        agents: c
            .agents
            .iter()
            .map(|a| {
                let mut v = json!({
                    "name": a.name,
                    "launcher": a.launcher,
                    "folder": a.folder,
                    "session": a.session.is_some(),
                    "missing": !Path::new(&a.folder).is_dir(),
                });
                if let Some(p) = &a.project {
                    v["project"] = json!(p);
                }
                if let Some(b) = &a.branch {
                    v["branch"] = json!(b);
                }
                if let Some(icon) = icons.get(&a.launcher) {
                    v["icon"] = icon.clone();
                }
                v
            })
            .collect(),
        sessions: c
            .agents
            .iter()
            .filter_map(|a| Some((a.name.clone(), a.session.clone()?)))
            .collect(),
        icons: icons
            .values()
            .filter_map(|i| {
                let hex = i["color"].as_str()?.strip_prefix('#')?;
                let n = u32::from_str_radix(hex, 16).ok()?;
                Some((
                    i["glyph"].as_str()?.to_owned(),
                    [(n >> 16) as u8, (n >> 8) as u8, n as u8],
                ))
            })
            .collect(),
    }
}

/// A `terminal.open` from New agent with a saved agent (`saved`, the
/// launcher's `resume`): the resume arguments after `args`, `{session}`
/// replaced, when the agent has a session. The two fields never reach the node.
pub fn resume(mut request: Value, sessions: &HashMap<String, String>) -> Value {
    let Some(o) = request.as_object_mut() else {
        return request;
    };
    let saved = o.remove("saved");
    let template = o.remove("resume");
    let session = saved
        .as_ref()
        .and_then(Value::as_str)
        .and_then(|n| sessions.get(n));
    if let (Some(id), Some(Value::Array(template))) = (session, template) {
        let extra = template
            .iter()
            .filter_map(Value::as_str)
            .map(|a| json!(a.replace("{session}", id)));
        let mut args = o
            .get("args")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        args.extend(extra);
        o.insert("args".into(), Value::Array(args));
    }
    request
}

/// Takes a saved agent (`kind` "agent") or a project ("project") out of
/// `config-ade.toml`: the workspace's file first, then the person's, the one
/// that holds it. Its folder and its CLI's session are not touched.
///
/// # Errors
///
/// What stops it, with what to do.
pub fn remove(workspace: &Path, kind: &str, name: &str) -> Result<(), String> {
    let take = |path: &Path| match kind {
        "agent" => ade::remove_agent(path, name),
        "project" => ade::remove_project(path, name),
        other => Err(ade::AdeError {
            file: path.display().to_string(),
            message: format!("`{other}` is not something to remove: agent or project"),
        }),
    };
    let files = [Some(ade::workspace_path(workspace)), ade::user_path()];
    for path in files.iter().flatten() {
        if take(path).map_err(|e| format!("{}: {}", e.file, e.message))? {
            return Ok(());
        }
    }
    Err(format!(
        "no saved {kind} `{name}` in config-ade.toml: it is gone already (the ADE reads the list again when it opens)"
    ))
}

/// Saves the folder `folder` as a project in the person's config-ade.toml (`[[projects]]`), named after the
/// folder (`shop`, then `shop-2` when taken). Answers its name; a folder saved already answers the name it has.
///
/// # Errors
///
/// The folder is not one, or the file cannot be written, each with what to do.
pub fn add_project(workspace: &Path, folder: &str) -> Result<String, String> {
    let folder = folder.trim();
    let path = Path::new(folder);
    if folder.is_empty() || !path.is_dir() {
        return Err(format!(
            "`{folder}` is not a folder on this computer: give the full path of the project's folder"
        ));
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder.to_owned());
    // The same folder, however it was typed (`C:\a\b\`, `C:/a/b`): one project.
    let same = |a: &str| Path::new(a).components().eq(path.components());
    let all = ade::AdeConfig::load(Some(workspace)).unwrap_or_default();
    if let Some(p) = all.projects.iter().find(|p| same(&p.path)) {
        return Ok(p.name.clone());
    }
    let file =
        ade::user_path().ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?;
    let project = ade::Project {
        name,
        path: folder.to_owned(),
    };
    let added = ade::import(&file, &[project], &[], None)
        .map_err(|e| format!("{}: {}", e.file, e.message))?;
    Ok(added
        .projects
        .first()
        .map(|p| p.name.clone())
        .unwrap_or_default())
}

/// `orrery ade import --check --json`, once: what the first run asks about.
pub fn check(core: &Core) -> Result<Value, String> {
    if let Some(v) = core.shared.lock().migration.clone() {
        return Ok(v);
    }
    let v = import(&["--check"])?;
    core.shared.lock().migration = Some(v.clone());
    Ok(v)
}

/// `orrery ade import --json` with `extra`: the harness reads the old ADE's database (`sessions.rs` previews with it).
pub(crate) fn import(extra: &[&str]) -> Result<Value, String> {
    let mut args = vec!["ade", "import", "--json"];
    args.extend_from_slice(extra);
    let out = crate::host::run_harness(&args)?;
    serde_json::from_str(&out).map_err(|e| {
        format!("`orrery ade import --json` printed something else ({e}): update Orrery")
    })
}

/// Reads `config-ade.toml` again and tells every view (`app.state`).
pub fn refresh(core: &Core) {
    let saved = read(&core.workspace);
    let mut s = core.shared.lock();
    s.saved = saved;
    let state = crate::host::app_state(&s);
    for channel in core.registry.lock().channels.values() {
        let _ = channel.send("app.state", state.clone());
    }
}

/// The shell's `orrery.migration` (`{ op: "check" | "import" | "skip" }`, each
/// answered with the harness's JSON) and `orrery.saved` (the agents, no sessions).
pub fn serve(core: &Core) {
    core.shared.lock().saved = read(&core.workspace);
    let c = core.clone();
    core.shell.handle("orrery.migration", move |call| {
        let op = call.data()["op"].as_str().unwrap_or_default().to_owned();
        let core = c.clone();
        std::thread::spawn(move || {
            let r = match op.as_str() {
                "check" => check(&core),
                "import" | "skip" => {
                    let r = import(if op == "skip" { &["--skip"] } else { &[] });
                    // What is asked now: the answer, recorded.
                    core.shared.lock().migration = r.as_ref().ok().cloned();
                    refresh(&core);
                    r
                }
                other => Err(format!(
                    "`{other}` is not a migration op: check, import or skip"
                )),
            };
            call.reply(r);
        });
    });
    let c = core.clone();
    core.shell.handle("orrery.saved", move |call| {
        let s = c.shared.lock();
        call.resolve(json!({ "projects": s.saved.projects, "savedAgents": s.saved.agents }));
    });
    // A view's Remove (`orrery.savedRemove { kind, name }`): the file, then every view's state.
    let c = core.clone();
    core.shell.handle("orrery.savedRemove", move |call| {
        let (kind, name) = (
            call.data()["kind"].as_str().unwrap_or_default().to_owned(),
            call.data()["name"].as_str().unwrap_or_default().to_owned(),
        );
        let r = remove(&c.workspace, &kind, &name);
        if r.is_ok() {
            refresh(&c);
        }
        call.reply(r.map(|()| Value::Null));
    });
    // A view's Add (`orrery.savedAdd { folder }`): the file, then every view's state.
    let c = core.clone();
    core.shell.handle("orrery.savedAdd", move |call| {
        let folder = call.data()["folder"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let r = add_project(&c.workspace, &folder);
        if r.is_ok() {
            refresh(&c);
        }
        call.reply(r.map(|name| json!({ "name": name })));
    });
    // Asked at start, so the first run's question is ready when the shell asks.
    let c = core.clone();
    std::thread::spawn(move || {
        let _ = check(&c);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_is_added_only_for_a_folder_that_exists() {
        let ws = tempfile::tempdir().unwrap();
        let err = add_project(ws.path(), "Z:/no/such/folder/here").unwrap_err();
        assert!(err.contains("is not a folder"), "{err}");
        assert!(
            add_project(ws.path(), "  ")
                .unwrap_err()
                .contains("full path")
        );
    }

    #[test]
    fn a_saved_agent_with_a_session_opens_with_its_resume() {
        let sessions = HashMap::from([("checkout-fix".to_owned(), "0b6c".to_owned())]);
        let r = resume(
            json!({ "t": "terminal.open", "command": "claude", "args": ["--x"], "saved": "checkout-fix", "resume": ["--resume", "{session}"] }),
            &sessions,
        );
        assert_eq!(r["args"], json!(["--x", "--resume", "0b6c"]));
        assert!(r.get("saved").is_none() && r.get("resume").is_none());
        let fresh = resume(
            json!({ "t": "terminal.open", "saved": "other", "resume": ["--resume", "{session}"] }),
            &sessions,
        );
        assert!(fresh.get("args").is_none() && fresh.get("saved").is_none());
    }
}
