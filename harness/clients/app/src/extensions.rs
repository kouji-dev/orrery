//! The installed extensions the app shows: `<layer>/extensions/<id>/orrery.toml`
//! for the person and for the workspace, read with `orrery-ext-api`'s
//! manifest. A folder that is a link (`orrery ext dev`, decision 0147) is
//! listed `dev` and its views reload on save.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};

use orrery_ext_api::{ExtensionManifest, Kinds, LauncherDecl};
use serde_json::{Value, json};

/// One installed (or linked) extension.
pub struct Installed {
    pub id: String,
    pub dir: PathBuf,
    pub dev: bool,
    /// It was read from the workspace's `.orrery/extensions`, not the person's folder nor Orrery's own: a
    /// repository chose it, so nothing it declares is started or probed for a caller ([`probed`]).
    pub workspace: bool,
    pub manifest: ExtensionManifest,
}

/// One that would not load, said so on the extensions screen.
pub struct Broken {
    pub id: String,
    pub why: String,
}

/// Every installed extension: the person's first, then the workspace's (which
/// wins for the same id) once the workspace is trusted ([`workspace_trusted`]).
pub fn scan(workspace: &Path) -> (Vec<Installed>, Vec<Broken>) {
    read(&roots(
        orrery_config::layer::user_dir(),
        workspace,
        workspace_trusted(workspace),
    ))
}

/// The extension folders to read, each with whether it is the workspace's: the person's, then the workspace's only
/// when `trusted`.
fn roots(user: Option<PathBuf>, workspace: &Path, trusted: bool) -> Vec<(PathBuf, bool)> {
    let local = trusted.then(|| {
        workspace
            .join(orrery_config::layer::CONFIG_DIR)
            .join("extensions")
    });
    user.map(|u| (u.join("extensions"), false))
        .into_iter()
        .chain(local.map(|l| (l, true)))
        .collect()
}

/// Whether `workspace`'s own `.orrery` (its config-ade.toml and extensions) loads: the harness CLI's trust decision
/// (`orrery_config::ade::workspace_trusted`). An untrusted folder that has one is said once in the log, with the fix.
pub fn workspace_trusted(workspace: &Path) -> bool {
    let trusted = orrery_config::ade::workspace_trusted(workspace);
    let local = workspace.join(orrery_config::layer::CONFIG_DIR);
    if !trusted
        && (local.join(orrery_config::ade::FILE).is_file() || local.join("extensions").is_dir())
    {
        // The logger writes a line once a run (`log::first_time`).
        log::warn!(
            "{} is not trusted: its .orrery/config-ade.toml and .orrery/extensions are not loaded; run `orrery trust grant {}` to load them",
            workspace.display(),
            workspace.display()
        );
    }
    trusted
}

/// Orrery's own extensions (decision 0148 §2: the launchers come with
/// Orrery): `extensions/` beside the harness binary, where the release puts
/// them and `cargo xtask dev-extensions --shipped` stages them.
///
/// shortcut: a harness found only on `PATH` (no `ORRERY_HARNESS_BIN`, none
/// beside this app) has no folder here, so New agent lists installed ones
/// alone; resolve `PATH` if a setup needs it.
pub fn shipped() -> Vec<Installed> {
    let bin = crate::node::harness_bin();
    match bin.parent().filter(|_| bin.is_file()) {
        Some(dir) => shipped_in(&dir.join("extensions")),
        None => Vec::new(),
    }
}

/// The extensions whose views the app runs: the installed (or linked) ones,
/// then Orrery's shipped ones that declare views (decision 0159 §8: Projects).
pub fn with_views(workspace: &Path) -> Vec<Installed> {
    let (mut list, _) = scan(workspace);
    add_shipped_views(&mut list, shipped());
    list
}

/// Adds the shipped extensions of `shipped` that declare views to `list`; an
/// installed one of the same id wins. One asking for `[requires]` would run
/// with a consent nobody gave: it is skipped, said in the log.
pub fn add_shipped_views(list: &mut Vec<Installed>, shipped: Vec<Installed>) {
    for ext in shipped {
        if (ext.manifest.views.is_empty() && ext.manifest.panes.is_empty())
            || list.iter().any(|i| i.id == ext.id)
        {
            continue;
        }
        if !ext.manifest.requires.is_empty() {
            log::info!(
                "the shipped extension `{}` asks for [requires]: its views need a consent, so they do not start until it is installed (`orrery install {}`)",
                ext.id,
                ext.id
            );
            continue;
        }
        list.push(ext);
    }
}

/// The shipped views that `add_shipped_views` leaves out for their `[requires]` and are not installed: the first
/// run's Welcome offers them for a consent. Described as `describe` does.
pub fn offered(installed: &[Installed], shipped: &[Installed]) -> Vec<Value> {
    shipped
        .iter()
        .filter(|s| {
            (!s.manifest.views.is_empty() || !s.manifest.panes.is_empty())
                && !s.manifest.requires.is_empty()
        })
        .filter(|s| installed.iter().all(|i| i.id != s.id))
        .map(describe)
        .collect()
}

/// The extensions of a shipped folder (`<dir>/<id>/orrery.toml`); one that
/// does not load is left out (the harness says why on `orrery ext list`).
pub fn shipped_in(dir: &Path) -> Vec<Installed> {
    read(&[(dir.to_path_buf(), false)]).0
}

/// The extensions of `roots`, a later root's winning for the same id. `workspace` is the mark of the root it was
/// read from: one of the workspace's that replaces the person's is the workspace's.
fn read(roots: &[(PathBuf, bool)]) -> (Vec<Installed>, Vec<Broken>) {
    let (mut found, mut broken): (Vec<Installed>, Vec<Broken>) = (Vec::new(), Vec::new());
    for (root, workspace) in roots {
        let entries = match std::fs::read_dir(root) {
            Ok(entries) => entries,
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    log::warn!("{}: not listed ({e})", root.display());
                }
                continue;
            }
        };
        // A dot name is never an extension: an install in flight (`.<id>.new-<pid>`) or a leftover
        // (`.<id>.old-<pid>`), as core's walk skips them (orrery-config `discover.rs`, `FsWalk`).
        let mut entries: Vec<_> = entries
            .flatten()
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let dir = entry.path();
            let file = dir.join("orrery.toml");
            let id = entry.file_name().to_string_lossy().into_owned();
            match there(&file) {
                Ok(true) => {}
                Ok(false) => continue,
                Err(e) => {
                    // Not silently: a launcher was once in neither of New agent's lists for one scan (plan 53, Open).
                    log::warn!("{}: not read ({e})", file.display());
                    broken.push(Broken {
                        id,
                        why: format!(
                            "its orrery.toml could not be read ({e}): press Look again, or check who holds {}",
                            file.display()
                        ),
                    });
                    continue;
                }
            }
            let (dev, dir) = linked(&dir);
            let file = dir.join("orrery.toml");
            match ExtensionManifest::from_path(&file) {
                Ok(manifest) => {
                    found.retain(|i| i.id != id);
                    found.push(Installed {
                        id,
                        dir,
                        dev,
                        workspace: *workspace,
                        manifest,
                    });
                }
                Err(e) => broken.push(Broken {
                    id,
                    why: e.to_string(),
                }),
            }
        }
    }
    (found, broken)
}

/// Whether a manifest is at `file`. A folder without one is not an extension (`Ok(false)`); any other failure
/// (the file held by another program, a link that does not resolve yet) is tried once more, then said.
fn there(file: &Path) -> std::io::Result<bool> {
    let look = || match std::fs::metadata(file) {
        Ok(m) => Ok(m.is_file()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    };
    look().or_else(|_| {
        std::thread::sleep(std::time::Duration::from_millis(50));
        look()
    })
}

/// Whether `dir` is a development link (`orrery ext dev`, decision 0147), and
/// the folder its files are read from: the receipt's source when it names an
/// existing folder, else the link itself (a symlink or junction resolves).
fn linked(dir: &Path) -> (bool, PathBuf) {
    let record = orrery_registry::pin::receipt_beside(dir)
        .and_then(|path| Some((std::fs::read_to_string(&path).ok()?, path)))
        .and_then(|(text, path)| {
            orrery_registry::pin::SupplyChainRecord::from_toml(&text, path).ok()
        });
    match record {
        Some(r) if r.development => {
            let source = PathBuf::from(&r.source);
            let folder = if source.is_absolute() && source.join("orrery.toml").is_file() {
                source
            } else {
                dir.to_path_buf()
            };
            (true, folder)
        }
        _ => (std::fs::read_link(dir).is_ok(), dir.to_path_buf()),
    }
}

/// What the extensions screen shows of one: the fixed sentences of its
/// groups (decision 0144 §2) come with it.
pub fn describe(ext: &Installed) -> Value {
    let m = &ext.manifest;
    let kinds = m.kinds();
    let requires: Vec<Value> = m
        .requires
        .iter()
        .map(|(aspect, req)| {
            let scope = match req {
                orrery_ext_api::Requirement::Unqualified(all) => json!(all),
                orrery_ext_api::Requirement::Scoped(names) => json!(names),
            };
            json!({ "aspect": serde_json::to_value(aspect).unwrap_or_default(), "scope": scope })
        })
        .collect();
    let mut row = json!({
        "id": ext.id,
        "title": title_of(ext),
        "description": m.listing.description.clone().unwrap_or_default(),
        "version": m.version.to_string(),
        "dev": ext.dev,
        "kinds": { "workspace": kinds.workspace, "agent": kinds.agent },
        "sentences": sentences(kinds),
        "views": m.views.iter().map(|(id, v)| json!({
            "surface": id, "title": v.title, "place": v.place.as_str(), "shows": v.shows.as_str(),
        })).collect::<Vec<_>>(),
        "launchers": m.launchers().iter().map(|l| l.title.clone()).collect::<Vec<_>>(),
        "requires": requires,
        // The folder a remove deletes, and how it runs: the details and the remove dialog say both.
        "dir": ext.dir.display().to_string(),
        "runtime": m.runtime.to_string(),
    });
    let mut opens: Vec<&String> = m.panes.iter().flat_map(|p| &p.opens).collect();
    opens.sort();
    opens.dedup();
    if !opens.is_empty() {
        row["opens"] = json!(opens);
    }
    if ext.workspace {
        row["workspace"] = json!(true);
    }
    row
}

/// What a person calls an extension: its `[listing] title`, else its id as one.
pub(crate) fn title_of(ext: &Installed) -> String {
    let title = ext.manifest.listing.title.clone();
    title.unwrap_or_else(|| title_case(&ext.id))
}

/// A folder an extension of the person's may fill (`[app.folder]`, decision 0215).
pub struct Place {
    /// The pane that fills it, as its kind: `<ext>:<pane>`.
    pub view: String,
    /// The extension's title: the folder's first name.
    pub title: String,
    /// More than one folder.
    pub many: bool,
}

/// The folders `installed` bring. Never one of a repository's extension: with the id of the person's it would take over
/// their folder, and the page saved in it.
pub fn places(installed: &[Installed]) -> Vec<Place> {
    installed
        .iter()
        .filter(|i| !i.workspace)
        .filter_map(|i| {
            let f = i.manifest.app_folder.as_ref()?;
            Some(Place {
                view: format!("{}:{}", i.id, f.pane),
                title: title_of(i),
                many: f.many,
            })
        })
        .collect()
}

/// The desktop shell's `paneKinds` (decision 0184): every `[pane.<id>]` as a kind `<ext>:<id>`, and every
/// `[action.<id>]`, of `installed`.
pub fn pane_kinds(installed: &[Installed]) -> Value {
    let places = places(installed);
    let mut kinds = Vec::new();
    let mut actions = Vec::new();
    for ext in installed {
        for p in &ext.manifest.panes {
            let mut kind = json!({
                "kind": format!("{}:{}", ext.id, p.id), "ext": ext.id, "pane": p.id,
                "title": p.title, "items": p.items,
            });
            if let Some(icon) = &p.icon {
                kind["icon"] = json!(icon);
            }
            if let Some(once) = p.once {
                kind["once"] = serde_json::to_value(once).unwrap_or_default();
            }
            if let Some(place) = places.iter().find(|x| kind["kind"] == x.view) {
                kind["folder"] = json!({ "many": place.many });
                kind["extTitle"] = json!(place.title);
            }
            // A viewer (decision 0212): the app's lines name its extension, its version has a new list sent after an
            // update, and the app never picks a folder's own by itself.
            if !p.opens.is_empty() {
                kind["opens"] = json!(p.opens);
                kind["extTitle"] = json!(title_of(ext));
                kind["version"] = json!(ext.manifest.version.to_string());
                if ext.workspace {
                    kind["workspace"] = json!(true);
                }
            }
            kinds.push(kind);
        }
        for a in &ext.manifest.actions {
            actions.push(json!({
                "id": a.id, "ext": ext.id,
                "on": if a.on == "pane:terminal" { a.on.clone() } else { a.on.replacen("pane:", &format!("{}:", ext.id), 1) }, "icon": a.icon, "title": a.title,
                "when": serde_json::to_value(a.when).unwrap_or_default(), "run": a.run,
            }));
        }
    }
    json!({ "kinds": kinds, "actions": actions })
}

fn sentences(kinds: Kinds) -> Vec<&'static str> {
    let mut out = Vec::new();
    if kinds.workspace {
        out.push(Kinds::WORKSPACE_SENTENCE);
    }
    if kinds.agent {
        out.push(Kinds::AGENT_SENTENCE);
    }
    out
}

/// `git-graph` -> `Git Graph`: what a list calls an extension without a title.
pub fn title_case(id: &str) -> String {
    id.split('-')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// New agent's list (decision 0148 §3): every launcher of the installed (or
/// linked) extensions and of Orrery's shipped ones (an installed one wins for
/// the same id), with whether its `detect` succeeded within 2 s, found ones
/// first.
pub fn launchers(installed: &[Installed], shipped: &[Installed]) -> Vec<Value> {
    launchers_as(installed, shipped, true)
}

/// [`launchers`]; with `probe` off nothing is run and every `found` is null: the list to draw at once, each one
/// marked as being checked, while the probing call is out.
pub fn launchers_as(installed: &[Installed], shipped: &[Installed], probe: bool) -> Vec<Value> {
    launchers_probing(installed, shipped, &|_: &str, _: bool| probe)
}

/// [`launchers`] for a session start or continue: only launcher `id` is probed; every other one answers what an
/// earlier probe found within [`DETECT_TTL`], else null (not checked).
pub fn launchers_only(installed: &[Installed], shipped: &[Installed], id: &str) -> Vec<Value> {
    launchers_probing(installed, shipped, &|l: &str, _: bool| l == id)
}

/// What `orrery.launchers { probe?, id?, caller? }` probes: every launcher; none with `probe: false`; only `id`
/// when one is given; and with `caller: true` (the list is read to start a session for an agent or an extension,
/// not for the person) never one a workspace's extension declares: its `detect` is a program the repository chose.
#[must_use]
pub fn probed(ask: &Value, launcher: &str, workspace: bool) -> bool {
    ask["probe"] != false
        && ask["id"].as_str().is_none_or(|id| id == launcher)
        && !(workspace && ask["caller"] == true)
}

/// [`launchers`], running `detect` only where `probe(launcher id, declared by a workspace's extension)` says so;
/// the others answer what an earlier probe found within [`DETECT_TTL`], else null. A row a workspace's extension
/// declares has `workspace: true`, also when that extension replaced the person's of the same id or hides Orrery's
/// own: the person may start it, a caller's action never does.
///
/// Limits: the mark is per row, and two extensions may declare one launcher id: a reader that picks a launcher by
/// id for a caller must refuse when any row of that id is marked.
pub fn launchers_probing(
    installed: &[Installed],
    shipped: &[Installed],
    probe: &dyn Fn(&str, bool) -> bool,
) -> Vec<Value> {
    let shipped = shipped
        .iter()
        // An installed one of the same id with no launcher (the harness's own `claude-code` provider, installed
        // before the launchers shipped) hides nothing: Claude Code stayed off the list for everyone who had it.
        .filter(|s| {
            installed
                .iter()
                .all(|i| i.id != s.id || i.manifest.launchers().is_empty())
        })
        .map(|s| (s, true));
    let checks: Vec<_> = installed
        .iter()
        .map(|i| (i, false))
        .chain(shipped)
        .flat_map(|(ext, with_orrery)| {
            ext.manifest
                .launchers()
                .iter()
                .map(move |l| (ext, with_orrery, l.clone()))
        })
        .map(|(ext, with_orrery, l)| {
            let dir = ext.dir.clone();
            let id = ext.id.clone();
            let theirs = ext.workspace;
            let probe = probe(&l.id, theirs);
            std::thread::spawn(move || {
                let key = format!("{}|{}", dir.display(), l.id);
                let found = if probe {
                    Some(detected(&key, Instant::now(), || detect(&l, &dir)))
                } else {
                    remembered(&key, Instant::now())
                };
                let mut row = json!({
                    "ext": id,
                    "id": l.id,
                    "title": l.title,
                    "command": program(&l.command, &dir),
                    "args": l.args,
                    "install": l.install,
                    // How the node reads its state (decision 0151), for `terminal.open`.
                    "state": l.state,
                    // How it reopens a saved agent's session (decision 0159 §5); empty: it cannot.
                    "resume": l.resume,
                    // What picks up its last conversation in the directory (decision 0167); empty: no Continue.
                    "continue": l.continue_args,
                    // Its icon in a list with no room for its title.
                    "glyph": l.glyph,
                    "color": l.color,
                    // New agent's Model and Effort picks, and the arguments each adds after `args`.
                    "models": l.models,
                    "model": l.model,
                    "efforts": l.efforts,
                    "effort": l.effort,
                    // The keys its prompt takes, by what is asked (decision 0173): Needs you offers Allow and Deny.
                    "answers": l.answers,
                    // The variables its CLI is started with (decision 0205), for `terminal.open`.
                    "env": l.env,
                    "found": found,
                    // It came with Orrery, nothing was installed for it.
                    "shipped": with_orrery,
                });
                if theirs {
                    row["workspace"] = json!(true);
                    return row;
                }
                if let Some(a) = &l.account {
                    // It can have accounts. What is taken away for one is the host's to know.
                    row["account"] = crate::accounts::told(a);
                }
                if l.ask.is_some() {
                    // It can be asked for a text (decision 0213): a menu offers Describe it with your agent.
                    row["asks"] = json!(true);
                }
                row
            })
        })
        .collect();
    let mut out: Vec<Value> = checks.into_iter().filter_map(|h| h.join().ok()).collect();
    out.sort_by_key(|l| l["found"] != true);
    out
}

/// The keys that give `answer` (`allow` or `deny`) to launcher `id`'s permission prompt, from its `answers`
/// (decision 0173). Installed ones win over Orrery's shipped ones for the same id.
///
/// # Errors
///
/// What is missing, in words the person reads before "answer in the conversation".
pub fn answer_keys(
    installed: &[Installed],
    shipped: &[Installed],
    id: &str,
    answer: &str,
) -> Result<String, String> {
    let launcher = installed
        .iter()
        .chain(shipped)
        .flat_map(|e| e.manifest.launchers())
        .find(|l| l.id == id)
        .ok_or_else(|| format!("no launcher `{id}` is installed on this computer"))?;
    let keys = launcher
        .answers
        .as_ref()
        .and_then(|a| a.permission.as_ref())
        .ok_or_else(|| format!("`{id}` declares no keys for a permission (`answers`)"))?;
    match answer {
        "allow" => Ok(keys.allow.clone()),
        "deny" => Ok(keys.deny.clone()),
        other => Err(format!("`{other}` is not an answer: allow or deny")),
    }
}

/// Each launcher's icon, by its id: its `glyph` (the first letter of its
/// title when it names none) and its `color`. Installed ones win over
/// Orrery's shipped ones for the same id; nothing is run to tell.
pub fn launcher_icons(
    installed: &[Installed],
    shipped: &[Installed],
) -> std::collections::HashMap<String, Value> {
    let mut icons = std::collections::HashMap::new();
    for ext in shipped.iter().chain(installed) {
        for l in ext.manifest.launchers() {
            let glyph = l.glyph.clone().unwrap_or_else(|| {
                l.title
                    .chars()
                    .find(|c| c.is_alphanumeric())
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_else(|| "·".to_owned())
            });
            let mut icon = json!({ "glyph": glyph });
            if let Some(c) = &l.color {
                icon["color"] = json!(c);
            }
            icons.insert(l.id.clone(), icon);
        }
    }
    icons
}

/// A launcher's program: on `PATH`, or inside its package when written as a path.
pub(crate) fn program(command: &str, dir: &Path) -> String {
    if command.starts_with("./") || command.starts_with("../") {
        dir.join(command).to_string_lossy().into_owned()
    } else {
        command.to_owned()
    }
}

/// The program `detect` runs. On Windows a bare name is looked up with
/// `PATHEXT`, as the node does when it starts the agent: npm installs
/// `claude.cmd`, which `Command` alone never finds. Only for `detect`: New
/// agent keeps the name as written (the shell knows `orrery` by it).
pub(crate) fn on_path(command: &str) -> String {
    #[cfg(windows)]
    if Path::new(command).extension().is_none() && Path::new(command).components().count() == 1 {
        let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        // An empty entry names the current folder: left out.
        for d in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .filter(|d| !d.as_os_str().is_empty())
        {
            for ext in exts.split(';').filter(|e| !e.is_empty()) {
                let candidate = d.join(format!("{command}{ext}"));
                if candidate.is_file() {
                    return candidate.to_string_lossy().into_owned();
                }
            }
        }
    }
    command.to_owned()
}

/// How long a launcher found by `detect` is taken as found without running it again.
pub const DETECT_TTL: Duration = Duration::from_secs(60);

/// Launchers `detect` found, by `<dir>|<launcher id>`, and when.
static DETECTED: parking_lot::Mutex<Option<std::collections::HashMap<String, Instant>>> =
    parking_lot::Mutex::new(None);

fn found_at() -> parking_lot::MutexGuard<'static, Option<std::collections::HashMap<String, Instant>>>
{
    DETECTED.lock()
}

/// Found within [`DETECT_TTL`] of `now`: `Some(true)`; else `None` (never probed, or too long ago).
pub(crate) fn remembered(key: &str, now: Instant) -> Option<bool> {
    found_at()
        .as_ref()?
        .get(key)
        .is_some_and(|at| now.duration_since(*at) < DETECT_TTL)
        .then_some(true)
}

/// `probe`'s answer for `key`, run only when it was not found within [`DETECT_TTL`]. Only a found one is kept: one
/// installed since is seen at the next start, never after a wait.
// shortcut: a CLI removed since stays found for up to DETECT_TTL (its start then fails with the CLI's own error);
// call `forget_detected` from wherever an uninstall is noticed if that matters.
pub(crate) fn detected(key: &str, now: Instant, probe: impl FnOnce() -> bool) -> bool {
    if remembered(key, now) == Some(true) {
        return true;
    }
    let found = probe();
    if found {
        found_at()
            .get_or_insert_with(Default::default)
            .insert(key.to_owned(), now);
    }
    found
}

/// Drops every remembered `detect` answer: after an install or a rescan, the next list probes again.
pub fn forget_detected() {
    *found_at() = None;
}

/// Runs `detect` for at most 2 s (decision 0148 Limits); empty is installed.
pub(crate) fn detect(l: &LauncherDecl, dir: &Path) -> bool {
    let Some((first, rest)) = l.detect.split_first() else {
        return true;
    };
    // No console window flashes up over the app for a `.cmd`, and it starts no program of the app's own folder.
    let mut probe = orrery_ext_api::proc::command(on_path(&program(first, dir)));
    probe
        .args(rest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let Ok(mut child) = probe.spawn() else {
        return false;
    };
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            // Our own child, by its handle: never by name.
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// npm's `claude` is `claude.cmd` on Windows: detect must find it on `PATH`.
    #[cfg(windows)]
    #[test]
    fn a_cmd_on_path_is_detected() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("fakeagent.cmd"), "@exit /b 0\r\n").unwrap();
        let path = std::env::join_paths(std::iter::once(tmp.path().to_path_buf()).chain(
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
        ))
        .unwrap();
        // SAFETY: this test alone reads `fakeagent`; PATH only gains a folder.
        unsafe { std::env::set_var("PATH", path) };
        let p = super::on_path("fakeagent");
        assert_eq!(
            super::program("fakeagent", tmp.path()),
            "fakeagent",
            "New agent keeps the name"
        );
        assert!(p.to_lowercase().ends_with("fakeagent.cmd"), "{p}");
        assert!(std::process::Command::new(p).status().unwrap().success());
    }

    #[test]
    fn a_folder_without_a_manifest_is_skipped_and_one_that_cannot_be_read_is_said() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("notes")).unwrap();
        std::fs::create_dir(tmp.path().join("bad")).unwrap();
        std::fs::write(tmp.path().join("bad").join("orrery.toml"), "not a manifest").unwrap();
        let (found, broken) = super::read(&[(tmp.path().to_path_buf(), false)]);
        assert!(found.is_empty());
        assert_eq!(
            broken.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(),
            ["bad"]
        );
        assert_eq!(
            super::there(&tmp.path().join("notes").join("orrery.toml")).ok(),
            Some(false)
        );
        // Not "not found": an error of another kind is an error, never "no extension here".
        assert!(super::there(std::path::Path::new("bad\0name")).is_err());
    }

    #[test]
    fn a_half_written_install_is_not_listed() {
        let tmp = tempfile::tempdir().unwrap();
        for name in [".x.new-1", "x"] {
            std::fs::create_dir(tmp.path().join(name)).unwrap();
            std::fs::write(
                tmp.path().join(name).join("orrery.toml"),
                "api = \"orrery-ext/2\"\nruntime = \"none\"\n\n[extension]\nid = \"x\"\nversion = \"0.1.0\"\n",
            )
            .unwrap();
        }
        let (found, broken) = super::read(&[(tmp.path().to_path_buf(), false)]);
        assert_eq!(
            found.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            ["x"]
        );
        assert!(broken.is_empty());
    }

    /// An extension `id` whose manifest adds `rest` (its launchers).
    fn ext(id: &str, rest: &str) -> super::Installed {
        let toml = format!(
            "api = \"orrery-ext/2\"\nruntime = \"none\"\n\n[extension]\nid = \"{id}\"\nversion = \"0.1.0\"\n\n{rest}"
        );
        super::Installed {
            id: id.into(),
            dir: std::path::PathBuf::new(),
            dev: false,
            workspace: false,
            manifest: orrery_ext_api::manifest::ExtensionManifest::from_toml_str(
                &toml,
                "orrery.toml",
            )
            .unwrap(),
        }
    }

    fn launcher(id: &str, answers: &str) -> String {
        format!(
            "[[provides.launchers]]\nid = \"{id}\"\ntitle = \"{id}\"\ncommand = \"{id}\"\n{answers}\n"
        )
    }

    #[test]
    fn an_installed_extension_with_no_launcher_does_not_hide_the_shipped_one() {
        let shipped = [ext("claude-code", &launcher("claude", ""))];
        let provider_only = [ext("claude-code", "")];
        let ids = |l: Vec<serde_json::Value>| {
            l.iter()
                .map(|l| (l["id"].as_str().unwrap().to_owned(), l["shipped"] == true))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids(super::launchers(&provider_only, &shipped)),
            [("claude".to_owned(), true)]
        );
        let mine = [ext("claude-code", &launcher("claude", ""))];
        assert_eq!(
            ids(super::launchers(&mine, &shipped)),
            [("claude".to_owned(), false)],
            "an installed launcher still wins"
        );
        // Not probed: the same list, nothing run, no answer yet on whether it is here.
        let fresh = [ext("never-probed", &launcher("never-probed", ""))];
        let listed = super::launchers_as(&fresh, &[], false);
        assert_eq!(
            (listed.len(), &listed[0]["found"]),
            (1, &serde_json::Value::Null)
        );
    }

    #[test]
    fn a_launcher_says_it_can_be_asked_and_never_a_repositorys() {
        let ask = "[provides.launchers.ask]\nargs = [\"-p\"]\nsends-to = \"Example\"";
        let found = [
            ext("mine", &launcher("mine", ask)),
            ext("plain", &launcher("plain", "")),
            super::Installed {
                workspace: true,
                ..ext("theirs", &launcher("theirs", ask))
            },
        ];
        let listed = super::launchers_as(&found, &[], false);
        let asks = |id: &str| listed.iter().find(|l| l["id"] == id).unwrap().get("asks");
        assert_eq!(asks("mine"), Some(&serde_json::json!(true)));
        assert_eq!((asks("plain"), asks("theirs")), (None, None));
    }

    /// P1: a session start probes only its own launcher; a found one is not probed again within the TTL.
    #[test]
    fn a_start_probes_its_launcher_alone_and_a_found_one_is_remembered() {
        let two = [ext(
            "p1-pair",
            &format!(
                "{}{}",
                launcher("p1-mine", ""),
                launcher("p1-other", "detect = [\"p1-no-such-program\"]")
            ),
        )];
        let listed = super::launchers_only(&two, &[], "p1-mine");
        let found = |id: &str| listed.iter().find(|l| l["id"] == id).unwrap()["found"].clone();
        assert_eq!(found("p1-mine"), serde_json::Value::Bool(true));
        assert_eq!(
            found("p1-other"),
            serde_json::Value::Null,
            "another launcher's detect is not run"
        );
        // Found once: within the TTL nothing runs again; past it, it does. A missing one is never remembered.
        let now = std::time::Instant::now();
        assert!(super::detected("p1-key", now, || true));
        assert!(super::detected(
            "p1-key",
            now + super::DETECT_TTL / 2,
            || panic!("probed again within the TTL")
        ));
        assert!(!super::detected("p1-key", now + super::DETECT_TTL, || {
            false
        }));
        assert!(!super::detected("p1-gone", now, || false));
        assert_eq!(super::remembered("p1-gone", now), None);
    }

    /// S1: an untrusted workspace's `.orrery/extensions` is not read (nor its launchers' `detect` run).
    #[test]
    fn an_untrusted_workspace_adds_no_extension_folder() {
        let (user, ws) = (std::path::PathBuf::from("u"), std::path::Path::new("w"));
        assert_eq!(
            super::roots(Some(user.clone()), ws, false),
            [(user.join("extensions"), false)]
        );
        assert_eq!(
            super::roots(Some(user.clone()), ws, true),
            [
                (user.join("extensions"), false),
                (ws.join(".orrery").join("extensions"), true)
            ]
        );
    }

    /// Run 24's review: a launcher a repository's extension declares is marked, also when its extension replaced the
    /// person's of the same id or hides Orrery's own, and the person's and Orrery's never are.
    #[test]
    fn a_workspaces_launcher_is_marked_also_when_it_replaces_the_persons() {
        let tmp = tempfile::tempdir().unwrap();
        let (mine, theirs) = (tmp.path().join("mine"), tmp.path().join("theirs"));
        let put = |root: &std::path::Path, id: &str, launcher_id: &str| {
            std::fs::create_dir_all(root.join(id)).unwrap();
            std::fs::write(
                root.join(id).join("orrery.toml"),
                format!(
                    "api = \"orrery-ext/2\"\nruntime = \"none\"\n\n[extension]\nid = \"{id}\"\nversion = \"0.1.0\"\n\n{}",
                    launcher(launcher_id, "")
                ),
            )
            .unwrap();
        };
        put(&mine, "claude-code", "claude");
        put(&mine, "codex", "codex");
        put(&theirs, "claude-code", "claude");
        put(&theirs, "gemini", "gemini");
        let marks = |list: &[super::Installed]| {
            let mut m: Vec<(String, bool)> =
                list.iter().map(|i| (i.id.clone(), i.workspace)).collect();
            m.sort();
            m
        };
        let named = |rows: &[(&str, bool)]| -> Vec<(String, bool)> {
            rows.iter().map(|(id, w)| ((*id).to_owned(), *w)).collect()
        };
        let (found, broken) = super::read(&[(mine.clone(), false), (theirs, true)]);
        assert!(broken.is_empty());
        assert_eq!(
            marks(&found),
            named(&[("claude-code", true), ("codex", false), ("gemini", true)])
        );
        assert_eq!(
            marks(&super::read(&[(mine, false)]).0),
            named(&[("claude-code", false), ("codex", false)])
        );
        // In the answer the field is there only for a repository's row; it hides Orrery's own `claude`.
        let shipped = [
            ext("claude-code", &launcher("claude", "")),
            ext("pi", &launcher("pi", "")),
        ];
        let listed = super::launchers_as(&found, &shipped, false);
        let mut rows: Vec<(String, bool)> = listed
            .iter()
            .map(|l| {
                assert!(
                    l["workspace"] == true || l.get("workspace").is_none(),
                    "{l}"
                );
                (l["id"].as_str().unwrap().to_owned(), l["workspace"] == true)
            })
            .collect();
        rows.sort();
        assert_eq!(
            rows,
            named(&[
                ("claude", true),
                ("codex", false),
                ("gemini", true),
                ("pi", false)
            ])
        );
    }

    /// Run 24's review: a list read for a caller runs no `detect` a repository chose.
    #[test]
    fn a_list_read_for_a_caller_never_probes_a_workspaces_launcher() {
        use serde_json::json;
        // The person's own reads, as before: all, none, or the one that starts.
        assert!(super::probed(&json!({}), "r24-a", true));
        assert!(super::probed(&json!(null), "r24-a", true));
        assert!(!super::probed(&json!({ "probe": false }), "r24-a", false));
        assert!(super::probed(&json!({ "id": "r24-a" }), "r24-a", true));
        assert!(!super::probed(&json!({ "id": "r24-a" }), "r24-b", false));
        // A caller's: the launcher asked for when it is the person's or Orrery's, never a repository's.
        let caller = json!({ "id": "r24-a", "caller": true });
        assert!(super::probed(&caller, "r24-a", false));
        assert!(!super::probed(&caller, "r24-a", true));
        assert!(!super::probed(&caller, "r24-b", false));
        assert!(!super::probed(&json!({ "caller": true }), "r24-a", true));
        assert!(!super::probed(
            &json!({ "caller": true, "probe": false }),
            "r24-a",
            false
        ));
        // Through the list: two extensions declare one launcher id, neither with a `detect` (a probe then says
        // found at once, and nothing is run).
        let mut theirs = ext("r24-repo", &launcher("r24-a", ""));
        theirs.workspace = true;
        // What was found is remembered by folder: each has its own, as installed ones do.
        theirs.dir = "r24-repo".into();
        let exts = [ext("r24-mine", &launcher("r24-a", "")), theirs];
        let listed =
            super::launchers_probing(&exts, &[], &|l: &str, w: bool| super::probed(&caller, l, w));
        let row = |ext: &str| listed.iter().find(|l| l["ext"] == ext).unwrap().clone();
        assert_eq!(row("r24-mine")["found"], true);
        assert_eq!(
            row("r24-repo")["found"],
            serde_json::Value::Null,
            "not probed"
        );
        assert_eq!(row("r24-repo")["workspace"], true);
        assert!(row("r24-mine").get("workspace").is_none());
    }

    #[test]
    fn an_answer_is_the_launchers_own_keys_and_installed_wins() {
        let shipped = [ext(
            "claude-code",
            &launcher(
                "claude",
                r#"answers = { permission = { allow = "1", deny = "\u001b" } }"#,
            ),
        )];
        assert_eq!(
            super::answer_keys(&[], &shipped, "claude", "allow").as_deref(),
            Ok("1")
        );
        assert_eq!(
            super::answer_keys(&[], &shipped, "claude", "deny").as_deref(),
            Ok("\u{1b}")
        );
        assert!(super::answer_keys(&[], &shipped, "claude", "always").is_err());
        assert!(
            super::answer_keys(&[], &shipped, "codex", "allow")
                .unwrap_err()
                .contains("no launcher")
        );
        let mine = [ext(
            "my-claude",
            &launcher(
                "claude",
                r#"answers = { permission = { allow = "y", deny = "n" } }"#,
            ),
        )];
        assert_eq!(
            super::answer_keys(&mine, &shipped, "claude", "allow").as_deref(),
            Ok("y")
        );
        let bare = [ext("codex", &launcher("codex", ""))];
        assert!(
            super::answer_keys(&bare, &[], "codex", "allow")
                .unwrap_err()
                .contains("answers")
        );
    }

    #[test]
    fn a_shipped_view_asking_for_requires_is_offered_until_installed() {
        let view = ext(
            "lsp",
            "[requires]\nread = [\"processes\"]\n\n[surface.line]\nentry = \"views/line.tsx\"\nplace = \"pane.left\"\ntitle = \"LSP\"\n",
        );
        let plain = ext(
            "git-graph",
            "[surface.graph]\nentry = \"views/graph.tsx\"\nplace = \"pane.left\"\ntitle = \"Graph\"\n",
        );
        let shipped = [view, plain];
        let offered = super::offered(&[], &shipped);
        assert_eq!(
            offered
                .iter()
                .map(|o| o["id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["lsp"]
        );
        assert_eq!(offered[0]["requires"][0]["aspect"], "read");
        assert!(
            super::offered(&[ext("lsp", "")], &shipped).is_empty(),
            "an installed one is not offered"
        );
    }

    /// The desktop's `paneKinds`: a pane is a kind `<ext>:<id>`, an action names its extension; no icon, no key.
    #[test]
    fn pane_kinds_lists_each_pane_and_action_of_a_manifest() {
        let files = ext(
            "files",
            "[pane.editor]\nentry = \"panes/editor.tsx\"\ntitle = \"Files\"\nitems = true\nonce = \"tab\"\n\n[action.save]\non = \"pane:editor\"\nicon = \"save\"\ntitle = \"Save\"\nrun = \"files.save\"\n",
        );
        assert_eq!(
            super::pane_kinds(&[files]),
            serde_json::json!({
                "kinds": [{ "kind": "files:editor", "ext": "files", "pane": "editor", "title": "Files", "items": true, "once": "tab" }],
                "actions": [{ "id": "save", "ext": "files", "on": "files:editor", "icon": "save", "title": "Save", "when": "always", "run": "files.save" }],
            })
        );
        assert_eq!(
            super::pane_kinds(&[]),
            serde_json::json!({ "kinds": [], "actions": [] })
        );
    }

    #[test]
    fn pane_kinds_says_what_a_kind_opens_and_whether_a_folder_brings_it() {
        let mut tables = ext(
            "tables",
            "[pane.table]\nentry = \"views/table.tsx\"\ntitle = \"Table\"\n\n[opens]\ntable = [\"csv\", \"tsv\"]\n",
        );
        let kind =
            |e: &super::Installed| super::pane_kinds(std::slice::from_ref(e))["kinds"][0].clone();
        let mine = kind(&tables);
        assert_eq!(mine["opens"], serde_json::json!(["csv", "tsv"]));
        assert_eq!(mine["version"], tables.manifest.version.to_string());
        assert!(mine.get("workspace").is_none());
        assert_eq!(super::describe(&tables)["opens"], mine["opens"]);
        assert_eq!(mine["extTitle"], "Tables", "no title: its id as one");
        tables.manifest.listing.title = Some("CSV Grid".into());
        assert_eq!(kind(&tables)["extTitle"], "CSV Grid");
        tables.workspace = true;
        assert_eq!(kind(&tables)["workspace"], true);
        assert_eq!(super::describe(&tables)["workspace"], true);
    }

    #[test]
    fn a_repositorys_extension_offers_no_folder() {
        let mut browser = ext(
            "browser",
            "[listing]\ntitle = \"Browser\"\n\n[pane.page]\nentry = \"views/page.tsx\"\ntitle = \"Web page\"\n\n[pane.tabs]\nentry = \"views/tabs.tsx\"\ntitle = \"Tabs\"\n\n[app.folder]\npane = \"page\"\nmany = true\n",
        );
        let kinds =
            |e: &super::Installed| super::pane_kinds(std::slice::from_ref(e))["kinds"].clone();
        let mine = kinds(&browser);
        assert_eq!(mine[0]["folder"], serde_json::json!({ "many": true }));
        assert_eq!(mine[0]["extTitle"], "Browser");
        assert!(mine[1].get("folder").is_none(), "only the declared pane");
        let place = &super::places(std::slice::from_ref(&browser))[0];
        assert_eq!(
            (place.view.as_str(), place.title.as_str(), place.many),
            ("browser:page", "Browser", true)
        );
        browser.workspace = true;
        assert!(kinds(&browser)[0].get("folder").is_none());
        assert!(super::places(std::slice::from_ref(&browser)).is_empty());
    }

    #[test]
    fn an_id_reads_as_a_title() {
        assert_eq!(super::title_case("git-graph"), "Git Graph");
        assert_eq!(super::title_case("changes"), "Changes");
    }
}
