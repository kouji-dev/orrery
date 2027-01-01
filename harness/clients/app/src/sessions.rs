//! The desktop's folders, sessions and shells (decision 0164, plan 59): `orrery.sessions` and the calls that change
//! them, each writing the person's `config-ade.toml` (comments and other keys kept; the file's order is the rail's)
//! and answering the whole list again: `{ folders, sessions, shells, shell, home, found, defaults, ownDefaults }`,
//! `ownDefaults` being the person's own `[new-session]` (never a workspace's), `defaults` both layers'
//! `[new-session]` (`newSessionDefaults { run?, branch?, worktrees?, model?, effort? }` writes it: a key left out stays, null or blank
//! clears it, the table goes when empty).
//!
//! `folderPin { name, pinned }` pins a folder (and opens it) or unpins it. A pinned folder is answered `pinned` and
//! `open`, and closing or deleting it is refused. A workspace's folders are never answered pinned.
//! `folderMove { name, before?, pinned? }` puts a folder above `before` (last without it), and with `pinned` pins or
//! unpins it in the same save.
//!
//! The first call imports the terminal ADE's `[[projects]]` as folders and `[[agents]]` as sessions, once, when the
//! file has neither `[[folders]]` nor `[[sessions]]`; `[welcome] sessions = true` records it (and every change here
//! sets it), so an empty rail later never imports again.
//!
//! `lineSave { folder?, session?, text }` writes the person's line: a folder's (by name) is its row's `description`, a
//! session's (by id) is in `[layout.lines]`. One plain line of 120 characters at most; empty clears. The list answers
//! `description` on a folder and `line` on a session, cut to 300. A new row takes them too (`folderSave`'s
//! `description`, `sessionSave`'s `line`), as long as listed: the Undo of a delete. So does `ask: false`, listed on
//! a folder the person's agent writes no line for.
//!
//! `account` on a session is one of the person's accounts of its `run`, by name; on a folder, `{ <agent>: <name> }`, what
//! New session picks there. `folderSave` changes the agents it names (null takes one out) and leaves the others: another
//! window may have set them. A repository's file gives no folder an account, and a session of its that names one is in
//! `odd`: it does not start.
//!
//! Every session row answered has an `id` that a rename keeps: the file's, written here when a row has none, or one
//! made from its name (`n-…`) while nothing is written (a file that does not read or cannot be written). A row or folder set in
//! the workspace's file also says `workspace: true` and a row always has the derived id, whatever `id` it writes.
//!
//! A folder whose `view` is an extension's pane is a place (decision 0215): it holds no session. Every call adds a
//! row, pinned and open, for each extension that brings a folder ([`crate::extensions::places`]) and has none; no call
//! takes one away because its extension is gone (a scan misses one whose files are held). `folderSave { name, view,
//! pinned? }` makes one more. The answer has `added` (their names) and `moved` (`[{ folder, sessions, to }]`, out of a
//! folder that became a place), only when this call wrote them and never over a workspace's list.
//!
//! Limits: only the person's file is written; a session, folder or shell only in a workspace's file is refused with
//! where to edit it. The answer is both layers, the workspace's list replacing the person's when it has one. While the
//! person's file does not read, the lists are the last good setup's and every change is refused (decision 0200).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use orrery_config::ade;
use orrery_proto::terminal::plain_line;
use serde_json::{Value, json};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table};

use crate::{config_watch::writable, extensions::Place, host::Core};

/// Every call the shell makes (`orrery.<name>`).
const CALLS: &[&str] = &[
    "sessions",
    "sessionSave",
    "sessionRemove",
    "sessionMove",
    "folderSave",
    "folderRemove",
    "folderMove",
    "folderOpen",
    "folderPin",
    "lineSave",
    "shellSave",
    "shellRemove",
    "shellDefault",
    "newSessionDefaults",
];
/// What the desktop has open (decision 0167): `tabs` reads `[[tabs]]`, `tabsSave { tabs }` writes the whole list.
const TAB_CALLS: &[&str] = &["tabs", "tabsSave"];
/// The longest line `lineSave` writes, and the longest one listed (a hand-written one), in characters.
const LINE_MAX: usize = 120;
const LINE_LISTED_MAX: usize = 300;
/// The most folders one extension fills.
const PLACES_MAX: usize = 12;
/// The longest name a place is given, in characters.
const PLACE_NAME_MAX: usize = 64;

/// The shell's `orrery.sessions` and its calls.
pub fn serve(core: &Core) {
    // Off the UI thread, on one worker (audit 2026-12-17 P4): calls run and answer in the order they came, so two
    // `tabsSave`s never land out of order. Every write is one locked read-modify-write (`ade::edit`), so a migration
    // thread writing at the same time loses nothing; only the order between the two is not fixed.
    let (tx, rx) = std::sync::mpsc::channel::<Box<dyn FnOnce() + Send>>();
    std::thread::Builder::new()
        .name("orrery-sessions".to_owned())
        .spawn(move || rx.into_iter().for_each(|job| job()))
        .expect("the sessions thread starts");
    // The worker only stops with the process: a send that fails has nobody left to answer.
    for name in TAB_CALLS {
        let (workspace, tx) = (core.workspace.clone(), tx.clone());
        core.shell.handle(format!("orrery.{name}"), move |call| {
            let workspace = workspace.clone();
            let _ = tx.send(Box::new(move || {
                let r = match ade::user_path() {
                    Some(file) => tabs(&file, &workspace, name, call.data()),
                    None => {
                        Err("no home directory: set ORRERY_HOME, or HOME / USERPROFILE".to_owned())
                    }
                };
                call.reply(r);
            }));
        });
    }
    // The person's press on Use that setup (decision 0200), on the worker: no save lands in the middle of it. The watch
    // then says `config.changed`.
    let jobs = tx.clone();
    core.shell.handle("orrery.configPutBack", move |call| {
        let _ = jobs.send(Box::new(move || {
            call.reply(
                ade::user_path()
                    .ok_or_else(|| {
                        "no home directory: set ORRERY_HOME, or HOME / USERPROFILE".to_owned()
                    })
                    .and_then(|f| {
                        ade::put_back(&f).map_err(|e| format!("{}: {}", e.file, e.message))
                    })
                    .map(
                        |(aside, off)| json!({ "aside": aside.display().to_string(), "off": off }),
                    ),
            );
        }));
    });
    // Coming from the old ADE or cmux (the board's `migration`, decision 0176): the harness reads their files; the
    // answer is planned here.
    for name in ["migrationPreview", "migrationImport", "migrationSources"] {
        let c = core.clone();
        core.shell.handle(format!("orrery.{name}"), move |call| {
            let core = c.clone();
            std::thread::spawn(move || {
                let run = || -> Result<Value, String> {
                    let file = ade::user_path()
                        .ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?;
                    if name == "migrationSources" {
                        let old = crate::saved::check(&core);
                        return sources(
                            &file,
                            &old,
                            &crate::saved::import(&["--source", "cmux", "--check"]),
                            now(),
                        );
                    }
                    let source = source_of(call.data())?;
                    if call.data()["skip"] == true {
                        writable(&file)?;
                        ade::set_migration_of(&file, source, ade::OldAde::Skipped)
                            .map_err(|e| format!("{}: {}", e.file, e.message))?;
                        core.shared.lock().migration = None;
                        return list_file(&file, &core.workspace)
                            .map(|v| with_lines(&core, v, name, call.data(), None));
                    }
                    let found = crate::saved::import(&["--source", source, "--check"])?;
                    let exts = core.installed();
                    let launchers: HashSet<String> =
                        crate::extensions::launcher_icons(&exts.scanned, &exts.shipped)
                            .into_keys()
                            .collect();
                    if name == "migrationPreview" {
                        preview(&file, &found, &launchers)
                    } else {
                        let r = migrate(&file, &core.workspace, &found, &launchers, call.data());
                        // `[migration]` changed: the next check asks the harness again.
                        core.shared.lock().migration = None;
                        r.map(|v| with_lines(&core, v, name, call.data(), None))
                    }
                };
                let r = run();
                call.reply(r);
            });
        });
    }
    // Audit A8: the shell's own call, never a view's (a view's channel has no `orrery.*` handler).
    core.shell.handle("orrery.trust", move |call| {
        std::thread::spawn(move || {
            let r = trust(call.data());
            call.reply(r);
        });
    });
    for name in CALLS {
        let (c, tx) = (core.clone(), tx.clone());
        core.shell.handle(format!("orrery.{name}"), move |call| {
            let core = c.clone();
            let _ = tx.send(Box::new(move || {
                let r = match ade::user_path() {
                    Some(file) => {
                        let places = crate::extensions::places(&core.installed().views);
                        let id = (*name == "sessionRemove")
                            .then(|| id_of(&file, call.data()["name"].as_str()?))
                            .flatten();
                        let r = answer_with(&file, &core.workspace, name, call.data(), &places);
                        // The threads of a deleted session go with it, and Undo brings both back (decision 0217).
                        if r.is_ok() {
                            let row = &call.data()["session"];
                            if let Some(id) = &id {
                                crate::threads::session_removed(&core, id);
                            } else if *name == "sessionSave"
                                && call.data()["was"].is_null()
                                && let Some(id) = row["id"].as_str()
                            {
                                crate::threads::session_back(&core, id);
                            }
                        }
                        r.map(|v| with_lines(&core, v, name, call.data(), id.as_deref()))
                    }
                    None => {
                        Err("no home directory: set ORRERY_HOME, or HOME / USERPROFILE".to_owned())
                    }
                };
                call.reply(r);
            }));
        });
    }
}

/// The id of the person's session `name`, as the file has it.
fn id_of(file: &Path, name: &str) -> Option<String> {
    let c = person(&ade::text_in_force(file).0, file).ok()?;
    c.sessions.into_iter().find(|s| s.name == name)?.id
}

/// `list`, answered to a carried out `op`, with the lines the person's agent wrote ([`crate::agent_lines`]): a
/// renamed folder's go to its new name first, and those of a deleted folder or session (its `id`) go. An account that
/// does not hold says why. Here and not in [`answer_with`], which touches the file it is given and nothing else.
fn with_lines(core: &Core, mut list: Value, op: &str, data: &Value, id: Option<&str>) -> Value {
    use crate::agent_lines::{folder_moved, put, session_removed};
    let named = |k: &str| data[k].as_str();
    match op {
        "sessionRemove" => id.into_iter().for_each(session_removed),
        "folderRemove" => named("name")
            .into_iter()
            .for_each(|n| folder_moved(n, None)),
        "folderSave" => {
            if let (Some(was), Some(now)) = (named("was"), named("name").map(str::trim))
                && was != now
            {
                folder_moved(was, Some(now));
            }
        }
        _ => {}
    }
    put(&mut list);
    crate::accounts::mark(core, &mut list);
    list
}

/// `orrery.trust { op, folder }` (audit A8), the shell's only:
/// - `state` -> `{ trusted, hasSetup, folder }`: whether the folder's own layers load ([`ade::workspace_trusted`]), and
///   whether it has a `.orrery` setup the trust gate skips while it is not;
/// - `grant` -> the same after recording trust as `orrery trust grant` does (the user directory's trust store, keyed by
///   the project root `ConfigPaths` finds), plus `restart`: true when there is a setup, which sessions and the service
///   started before read without it. Nothing starts or loads by itself.
///
/// # Errors
///
/// No folder, a folder that holds the user directory (no project to trust), no home, or a store that cannot be
/// written: each with what to do.
pub fn trust(data: &Value) -> Result<Value, String> {
    let folder = data["folder"]
        .as_str()
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .ok_or("`orrery.trust` needs `folder`: the session's folder")?;
    // As the node does for a session in `folder`: trust is asked for and kept by the project's root.
    let (root, cwd) = orrery_config::layer::locate(None, Path::new(folder));
    trust_at(
        &orrery_config::ConfigPaths::for_workspace(root).with_cwd(cwd),
        data["op"].as_str().unwrap_or_default(),
    )
}

/// [`trust`] over `paths` (a sandbox's in a test).
fn trust_at(paths: &orrery_config::ConfigPaths, op: &str) -> Result<Value, String> {
    let root = paths.workspace_root.clone();
    // The root's own, or one in a folder between it and the session's.
    let has_setup = || {
        root.join(orrery_config::CONFIG_DIR).is_dir()
            || paths.project_files().iter().any(|f| f.is_file())
    };
    let state = || {
        let trusted = ade::trusted_at(paths);
        let setup = has_setup();
        json!({ "folder": root.display().to_string(), "trusted": trusted, "hasSetup": setup && !trusted })
    };
    match op {
        "state" => Ok(state()),
        "grant" => {
            if !paths.is_project() {
                return Err(format!(
                    "{} holds your user directory: it has no project setup to trust",
                    root.display()
                ));
            }
            let dir = paths.user_dir.clone().ok_or(
                "no user directory to keep the answer in: set ORRERY_HOME, or HOME / USERPROFILE",
            )?;
            let had_setup = has_setup();
            orrery_config::TrustStore::open(&dir, &root)
                .and_then(|mut s| s.record(&root, true))
                .map_err(|e| {
                    format!(
                        "{e}: run `orrery trust grant {}` in a terminal",
                        root.display()
                    )
                })?;
            let mut v = state();
            v["restart"] = json!(had_setup);
            Ok(v)
        }
        other => Err(format!("`{other}` is not a trust call: use state or grant")),
    }
}

/// [`answer_with`], with no extension that brings a folder.
///
/// # Errors
///
/// As [`answer_with`].
pub fn answer(file: &Path, workspace: &Path, op: &str, data: &Value) -> Result<Value, String> {
    answer_with(file, workspace, op, data, &[])
}

/// Carries out `op` on the person's file `file`, then answers the list as both layers have it. The file is read once
/// and written at most once: `sessions` with nothing to mend writes nothing, nor does it while the file does not read.
/// `sessions` whose mending cannot be written answers the list all the same, and is not tried or said again until the
/// file's text changes. `places`: the folders the running extensions bring; none is made while the file does not read
/// or cannot be written.
///
/// # Errors
///
/// What stops it, with what to do; nothing is written then (not even the mending).
pub fn answer_with(
    file: &Path,
    workspace: &Path,
    op: &str,
    data: &Value,
    places: &[Place],
) -> Result<Value, String> {
    let mut unwritten = None;
    if op == "sessions" {
        let (text, trouble) = ade::text_in_force(file);
        let mut doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| {
            format!("{}: {e}: fix the file, then try again", file.display())
        })?;
        steps(&mut doc, op, data, places)?;
        let mended = doc.to_string();
        if trouble.is_some()
            || (mended == text && add_places(&mut doc, places)?.is_empty() && !give_ids(&mut doc))
        {
            return list(&mended, file, workspace);
        }
        if unwritable().get(file) == Some(&text) {
            return list(&mended, file, workspace);
        }
        unwritten = Some((mended, text));
    } else {
        writable(file)?;
        if op == "lineSave" {
            ours(workspace, data)?;
        }
        if op == "folderSave"
            && data["view"].is_string()
            && lists_folders(theirs(workspace).as_ref())
        {
            return Err(format!(
                "no folder made: the folders shown are the repository's ({}), so yours would not be seen. Try again in a window of another folder",
                ade::workspace_path(workspace).display()
            ));
        }
    }
    // Under the file's lock, on what the file holds then: another writer in between loses nothing.
    let mut out = String::new();
    let (mut moved, mut added) = (Vec::new(), Vec::new());
    let done = ade::edit(file, |doc| {
        moved = steps(doc, op, data, places)?;
        added = add_places(doc, places)?;
        give_ids(doc);
        out = doc.to_string();
        Ok(())
    })
    .map_err(|e| format!("{}: {}", e.file, e.message));
    match (done, unwritten) {
        (Ok(()), _) => {
            unwritable().remove(file);
            let mut v = list(&out, file, workspace)?;
            // Said of the person's own list only: over a workspace's, none of these folders is seen.
            if v["folders"][0]["workspace"] != true {
                if !added.is_empty() {
                    v["added"] = json!(added);
                }
                if !moved.is_empty() {
                    v["moved"] = json!(moved);
                }
            }
            Ok(v)
        }
        (Err(why), Some((mended, text))) => {
            unwritable().insert(file.to_owned(), text);
            crate::log::warn("sessions", &why);
            list(&mended, file, workspace)
        }
        (Err(why), None) => Err(why),
    }
}

/// Refuses a line for a row of the repository's file: its list is the one shown, and it is not written here.
fn ours(workspace: &Path, data: &Value) -> Result<(), String> {
    let theirs = theirs(workspace);
    let (what, repo) = if data["folder"].is_string() {
        ("folder", lists_folders(theirs.as_ref()))
    } else {
        ("session", lists_sessions(theirs.as_ref()))
    };
    if repo {
        return Err(format!(
            "this {what} is set by the repository: edit {}",
            ade::workspace_path(workspace).display()
        ));
    }
    Ok(())
}

/// Per file, the text whose mending could not be written: one entry for the person's file.
fn unwritable() -> std::sync::MutexGuard<'static, HashMap<PathBuf, String>> {
    static FAILED: LazyLock<Mutex<HashMap<PathBuf, String>>> = LazyLock::new(Mutex::default);
    FAILED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An id a person may write: 1 to 32 of `a-z 0-9 -`, a letter or digit first; `n-` is [`derived`]'s.
fn fits(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && !id.starts_with('-')
        && !id.starts_with("n-")
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// FNV-1a 64: the same for the same text at every start, and no secret.
pub(crate) fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The low 40 bits of `n`, as 8 of `a-z2-7`.
pub(crate) fn base32(n: u64) -> String {
    (0..8)
        .map(|i| char::from(b"abcdefghijklmnopqrstuvwxyz234567"[(n >> (i * 5)) as usize & 31]))
        .collect()
}

/// The id of a row none is written for: FNV-1a 64 of its name, the same until the name changes. One already in `seen`
/// (two names with one hash) is hashed again with a counter, so the rows' order decides, the same at every read.
fn derived(name: &str, seen: &mut HashSet<String>) -> String {
    let mut key = name.to_owned();
    let mut n = 0_u32;
    loop {
        let id = format!("n-{}", base32(fnv(&key)));
        if seen.insert(id.clone()) {
            return id;
        }
        n += 1;
        key = format!("{name}\0{n}");
    }
}

fn new_id() -> String {
    // A uuid v7's low bits are random.
    format!(
        "s-{}",
        base32(orrery_proto::ReqId::new().as_uuid().as_u128() as u64)
    )
}

/// A new id for every session with none, one that does not fit, or one a row above has. Answers whether it wrote.
fn give_ids(doc: &mut DocumentMut) -> bool {
    let Some(list) = doc
        .get_mut("sessions")
        .and_then(Item::as_array_of_tables_mut)
    else {
        return false;
    };
    let mut seen = HashSet::new();
    let mut given = false;
    for t in list.iter_mut() {
        let old = t.get("id").and_then(Item::as_str);
        if old.is_some_and(|i| fits(i) && seen.insert(i.to_owned())) {
            continue;
        }
        if let Some(old) = old {
            // The file's text goes into the log: cut, and no control or direction character as it is.
            let old: String = old.escape_debug().take(64).collect();
            crate::log::warn(
                "sessions",
                &format!("id `{old}` is on two sessions or does not fit: a new one is given"),
            );
        }
        t.insert("id", toml_edit::value(new_id()));
        given = true;
    }
    given
}

/// Mend, import once, mend again (the file refuses a session naming a folder that is not there, so it is mended
/// before the import too), then `op`'s change: one pass over the document. Answers what [`normalize`] does.
fn steps(
    doc: &mut DocumentMut,
    op: &str,
    data: &Value,
    places: &[Place],
) -> Result<Vec<Value>, String> {
    let mut moved = normalize(doc)?;
    import_once(doc)?;
    moved.extend(normalize(doc)?);
    if op != "sessions" {
        let s = |k: &str| data[k].as_str().map(str::to_owned);
        change(doc, op, data, &s, places)?;
        mark(doc);
        moved.extend(normalize(doc)?);
    }
    Ok(moved)
}

/// The pane that fills the folder `row` (as [`ade::Folder::place`]); `None`: a folder of sessions.
fn place_of(row: &Table) -> Option<&str> {
    let view = row.get("view")?.as_str()?;
    (ade::pane_kind(view) == Some(view)).then_some(view)
}

/// The `[[folders]]` rows as the file has them; none when there is no such list.
fn folder_rows(doc: &DocumentMut) -> impl Iterator<Item = &Table> {
    doc.get("folders")
        .and_then(Item::as_array_of_tables)
        .into_iter()
        .flat_map(ArrayOfTables::iter)
}

fn name_of(row: &Table) -> Option<&str> {
    row.get("name").and_then(Item::as_str)
}

/// The names of the places of `config`.
fn place_names(config: &ade::AdeConfig) -> Vec<&str> {
    let of = |f: &ade::Folder| f.place().is_some();
    config
        .folders
        .iter()
        .filter(|f| of(f))
        .map(|f| f.name.as_str())
        .collect()
}

/// The folder loose sessions go to: `home`, unless one of `places` (the places' names) has it.
fn home_name(places: &[&str]) -> String {
    ade::unique_name("home", |n| places.contains(&n))
}

/// A row, pinned and open, for each of `places` that no row is filled by. Answers their names. Last of all: a row with
/// `open` before [`migrate_open`] would stop it.
fn add_places(doc: &mut DocumentMut, places: &[Place]) -> Result<Vec<String>, String> {
    let mut added = Vec::new();
    for p in places {
        if folder_rows(doc).any(|r| place_of(r) == Some(p.view.as_str())) {
            continue;
        }
        let title = plain_line(&p.title, PLACE_NAME_MAX).unwrap_or_else(|| p.view.clone());
        let name = ade::unique_name(&title, |n| folder_rows(doc).any(|r| name_of(r) == Some(n)));
        let mut t = Table::new();
        t.insert("name", toml_edit::value(name.as_str()));
        t.insert("open", toml_edit::value(true));
        t.insert("pinned", toml_edit::value(true));
        t.insert("view", toml_edit::value(p.view.as_str()));
        rows(doc, "folders")?.push(t);
        added.push(name);
    }
    Ok(added)
}

/// Whether `view` may fill one more folder of the person's (`folderSave { view }`).
fn may_fill(doc: &DocumentMut, view: &str, places: &[Place]) -> Result<(), String> {
    let Some(p) = places.iter().find(|p| p.view == view) else {
        return Err(format!(
            "`{view}` fills no folder: turn its extension on in Extensions, or name that pane as its [app.folder]"
        ));
    };
    let ext = view.split(':').next();
    let held = folder_rows(doc)
        .filter(|r| place_of(r).and_then(|v| v.split(':').next()) == ext)
        .count();
    if held >= PLACES_MAX {
        return Err(format!(
            "{} has {held} folders, the most one extension may have: delete some, then try again",
            p.title
        ));
    }
    let one = folder_rows(doc).find(|r| place_of(r) == Some(view));
    match one.and_then(name_of).filter(|_| !p.many) {
        Some(name) => Err(format!(
            "{} has one folder, `{name}`: open that one",
            p.title
        )),
        None => Ok(()),
    }
}

/// Every session in a folder of sessions (decision 0179): a loose one, one naming a folder that is not there, or one in
/// a place (`view` written by hand, a session an older app put there) goes to `home`, which is added first when missing.
/// Answers the places that held some: `{ folder, sessions, to }` each.
fn normalize(doc: &mut DocumentMut) -> Result<Vec<Value>, String> {
    let named = |place: bool| -> Vec<String> {
        folder_rows(doc)
            .filter(|t| place_of(t).is_some() == place)
            .filter_map(|t| name_of(t).map(str::to_owned))
            .collect()
    };
    let (have, places) = (named(false), named(true));
    let home = home_name(&places.iter().map(String::as_str).collect::<Vec<_>>());
    let mut out = std::collections::BTreeMap::<String, usize>::new();
    let mut moved = false;
    if let Some(list) = doc
        .get_mut("sessions")
        .and_then(Item::as_array_of_tables_mut)
    {
        for t in list.iter_mut() {
            if let Some(at) = t.get("folder").and_then(Item::as_str) {
                if have.iter().any(|h| h == at) {
                    continue;
                }
                if places.iter().any(|p| p == at) {
                    *out.entry(at.to_owned()).or_default() += 1;
                }
            }
            t.insert("folder", toml_edit::value(home.as_str()));
            moved = true;
        }
    }
    if moved && !have.contains(&home) {
        add_home(doc, &home)?;
    }
    migrate_open(doc);
    Ok(out
        .into_iter()
        .map(|(folder, sessions)| json!({ "folder": folder, "sessions": sessions, "to": home }))
        .collect())
}

/// Files from before the open flag: no folder has `open`, so the folders the tabs show are opened (else the first),
/// and the folder in front is the shown tab's (else the first open one).
fn migrate_open(doc: &mut DocumentMut) {
    let Some(folders) = doc.get("folders").and_then(Item::as_array_of_tables) else {
        return;
    };
    if folders.is_empty() || folders.iter().any(|f| f.contains_key("open")) {
        return;
    }
    let names: Vec<String> = folders
        .iter()
        .filter_map(|f| f.get("name").and_then(Item::as_str).map(str::to_owned))
        .collect();
    let folder_of = |session: &str| -> Option<String> {
        doc.get("sessions")?
            .as_array_of_tables()?
            .iter()
            .find(|s| s.get("name").and_then(Item::as_str) == Some(session))?
            .get("folder")?
            .as_str()
            .map(str::to_owned)
    };
    let (mut opened, mut front): (Vec<String>, Option<String>) = (Vec::new(), None);
    for t in doc
        .get("tabs")
        .and_then(Item::as_array_of_tables)
        .into_iter()
        .flatten()
    {
        let mut mine: Vec<String> = t
            .get("folder")
            .and_then(Item::as_str)
            .map(str::to_owned)
            .into_iter()
            .collect();
        let sessions = t
            .get("panes")
            .and_then(Item::as_array)
            .into_iter()
            .flatten()
            .filter_map(toml_edit::Value::as_str)
            .chain(t.get("from").and_then(Item::as_str));
        mine.extend(sessions.filter_map(folder_of));
        if front.is_none() && t.get("shown").and_then(Item::as_bool) == Some(true) {
            front = mine.first().cloned();
        }
        opened.extend(mine);
    }
    opened.retain(|f| names.contains(f));
    if opened.is_empty() {
        opened.push(names[0].clone());
    }
    let shown = folders
        .iter()
        .any(|f| f.get("shown").and_then(Item::as_bool) == Some(true));
    let front = front
        .filter(|f| opened.contains(f))
        .or_else(|| names.iter().find(|n| opened.contains(n)).cloned());
    if let Some(list) = doc
        .get_mut("folders")
        .and_then(Item::as_array_of_tables_mut)
    {
        for f in list.iter_mut() {
            let name = f
                .get("name")
                .and_then(Item::as_str)
                .unwrap_or_default()
                .to_owned();
            if opened.contains(&name) {
                f.insert("open", toml_edit::value(true));
            }
            if !shown && front.as_deref() == Some(name.as_str()) {
                f.insert("shown", toml_edit::value(true));
            }
        }
    }
}

/// A `[[folders]]` row named `home` ([`home_name`]), first.
fn add_home(doc: &mut DocumentMut, home: &str) -> Result<(), String> {
    let mut t = Table::new();
    t.insert("name", toml_edit::value(home));
    let first = rows(doc, "folders")?
        .iter()
        .next()
        .and_then(|f| f.get("name").and_then(Item::as_str))
        .map(str::to_owned);
    if first.is_none() {
        rows(doc, "folders")?.push(t);
        return Ok(());
    }
    place(doc, "folders", "folder", t, first.as_deref())
}

/// `tabs`: `{ tabs, dropped }`, a pane whose session is gone left out and said in `dropped` (never a refusal).
/// `tabsSave { tabs }`: the person's `[[tabs]]` replaced by the list, checked as the file checks it, then answered.
///
/// # Errors
///
/// A list the file refuses (more than three panes, two shown...), with what to do; nothing is written then.
pub fn tabs(file: &Path, workspace: &Path, op: &str, data: &Value) -> Result<Value, String> {
    // What was written, read back from memory rather than from the file again.
    let mut written: Option<String> = None;
    if op == "tabsSave" {
        let list = data["tabs"]
            .as_array()
            .ok_or("`tabsSave` needs `tabs`: the whole list, [] for none")?;
        let mut rows = ArrayOfTables::new();
        for t in list {
            let mut row = Table::new();
            for k in ["name", "split", "file", "from", "folder", "view"] {
                if let Some(v) = t[k].as_str().filter(|v| !v.trim().is_empty()) {
                    row.insert(k, toml_edit::value(v));
                }
            }
            let panes: toml_edit::Array = t["panes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if !panes.is_empty() {
                row.insert("panes", toml_edit::value(panes));
            }
            if t["shown"].as_bool() == Some(true) {
                row.insert("shown", toml_edit::value(true));
            }
            // `items` and `item` of an extension pane (decision 0184 §8): written only when there are some.
            if let Some(items) = t["items"].as_object().filter(|o| !o.is_empty()) {
                let mut sub = Table::new();
                for (kind, ids) in items {
                    let ids: toml_edit::Array = ids
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    sub.insert(kind, toml_edit::value(ids));
                }
                row.insert("items", Item::Table(sub));
            }
            if let Some(item) = t["item"].as_object().filter(|o| !o.is_empty()) {
                let mut sub = Table::new();
                for (kind, id) in item {
                    if let Some(id) = id.as_str() {
                        sub.insert(kind, toml_edit::value(id));
                    }
                }
                row.insert("item", Item::Table(sub));
            }
            rows.push(row);
        }
        writable(file)?;
        ade::edit(file, |doc| {
            doc.remove("tabs");
            if !rows.is_empty() {
                doc.insert("tabs", Item::ArrayOfTables(rows));
            }
            // `folder` given (a name, or null for none): it is the folder in front, the others are not.
            if let Some(front) = data.get("folder").filter(|f| f.is_null() || f.is_string()) {
                if let Some(f) = front.as_str() {
                    no_such_folder(doc, f)?;
                }
                for t in doc
                    .get_mut("folders")
                    .and_then(Item::as_array_of_tables_mut)
                    .into_iter()
                    .flat_map(|l| l.iter_mut())
                {
                    if front.as_str().is_some()
                        && t.get("name").and_then(Item::as_str) == front.as_str()
                    {
                        t.insert("shown", toml_edit::value(true));
                    } else {
                        t.remove("shown");
                    }
                }
            }
            written = Some(doc.to_string());
            Ok(())
        })
        .map_err(|e| format!("{}: {}", e.file, e.message))?;
    } else if op != "tabs" {
        return Err(format!(
            "`{op}` is not a tabs call: use one of {}",
            TAB_CALLS.join(", ")
        ));
    }
    let text = written.unwrap_or_else(|| ade::text_in_force(file).0);
    let c = layers(&text, file, workspace)?.c;
    let (open, dropped) = c.open_tabs();
    Ok(json!({ "tabs": serde_json::to_value(&open).unwrap_or_default(), "dropped": dropped }))
}

/// Refuses a change that would write the row of `name` again without a key no one knows: `machin = "box"` gone, the
/// session would start on this computer.
fn whole(doc: &DocumentMut, list: &str, name: &str) -> Result<(), String> {
    let (_, unknown) = ade::AdeConfig::parse_noting(&doc.to_string(), "").map_err(|e| e.message)?;
    let Some(i) = doc
        .get(list)
        .and_then(Item::as_array_of_tables)
        .and_then(|l| {
            l.iter()
                .position(|r| r.get("name").and_then(Item::as_str) == Some(name))
        })
    else {
        return Ok(());
    };
    match unknown
        .iter()
        .find_map(|k| k.strip_prefix(&format!("{list}.{i}.")))
    {
        Some(k) => Err(format!(
            "{name} has {k} in config-ade.toml, which Orrery does not know: fix or remove it, then try again"
        )),
        None => Ok(()),
    }
}

fn change(
    doc: &mut DocumentMut,
    op: &str,
    data: &Value,
    s: &dyn Fn(&str) -> Option<String>,
    places: &[Place],
) -> Result<(), String> {
    let need = |k: &str| {
        s(k).filter(|v| !v.trim().is_empty())
            .ok_or_else(|| format!("`{op}` needs `{k}`"))
    };
    match op {
        "sessionSave" => {
            let row = &data["session"];
            let name = row["name"].as_str().unwrap_or_default().trim().to_owned();
            if name.is_empty() {
                return Err("a session needs a name: type one".to_owned());
            }
            let mut t = Table::new();
            for k in [
                "name", "folder", "dir", "branch", "run", "account", "shell", "session", "machine",
            ] {
                if let Some(v) = row[k].as_str().map(str::trim).filter(|v| !v.is_empty()) {
                    t.insert(
                        k,
                        toml_edit::value(if k == "name" { name.as_str() } else { v }),
                    );
                }
            }
            if let Some(f) = row["folder"]
                .as_str()
                .map(str::trim)
                .filter(|f| !f.is_empty())
            {
                holds_sessions(doc, f)?;
            }
            // The id is the row's own, whatever was sent; a new row gets one when the file is written.
            if let Some(was) = s("was") {
                let list = rows(doc, "sessions")?;
                if let Some(id) = index(list, &was)
                    .and_then(|i| list.get(i))
                    .and_then(|r| r.get("id"))
                {
                    t.insert("id", id.clone());
                }
            } else if let Some(id) = row["id"].as_str().filter(|i| fits(i)) {
                // A new row keeps the id sent while no row has it: the Undo of a delete.
                let held = doc
                    .get("sessions")
                    .and_then(Item::as_array_of_tables)
                    .is_some_and(|l| {
                        l.iter()
                            .any(|r| r.get("id").and_then(Item::as_str) == Some(id))
                    });
                if !held {
                    t.insert("id", toml_edit::value(id));
                }
            }
            // `worktree` (audit A18): as sent, else kept from the row saved before while its dir and branch stay the same.
            let old = s("was").unwrap_or_else(|| name.clone());
            let same = |k: &str, r: &Table| {
                r.get(k).and_then(Item::as_str) == t.get(k).and_then(Item::as_str)
            };
            let kept = rows(doc, "sessions")?.iter().any(|r| {
                r.get("name").and_then(Item::as_str) == Some(old.as_str())
                    && r.get("worktree").and_then(Item::as_bool) == Some(true)
                    && same("dir", r)
                    && same("branch", r)
            });
            if row["worktree"].as_bool().unwrap_or(kept) {
                t.insert("worktree", toml_edit::value(true));
            }
            // A new row's line: the Undo of a delete. An edit never writes or clears one (`lineSave` does).
            let line = row["line"]
                .as_str()
                .filter(|_| s("was").is_none())
                .and_then(|l| plain_line(l, LINE_LISTED_MAX));
            let id = line.is_some().then(|| {
                t.entry("id")
                    .or_insert_with(|| toml_edit::value(new_id()))
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            });
            whole(doc, "sessions", &old)?;
            save(doc, "sessions", "session", s("was").as_deref(), &name, t)?;
            if let (Some(id), Some(line)) = (id, line) {
                set_line(doc, &id, Some(&line))?;
            }
        }
        "sessionRemove" => {
            let t = take(doc, "sessions", "session", &need("name")?)?;
            if let Some(id) = t.get("id").and_then(Item::as_str) {
                set_line(doc, id, None)?;
            }
        }
        "lineSave" => line_save(doc, data)?,
        "sessionMove" => {
            let name = need("name")?;
            let mut t = take(doc, "sessions", "session", &name)?;
            match s("folder") {
                Some(f) => {
                    holds_sessions(doc, &f)?;
                    t.insert("folder", toml_edit::value(f))
                }
                None => t.remove("folder"),
            };
            place(doc, "sessions", "session", t, s("before").as_deref())?;
        }
        "folderSave" => {
            let name = need("name")?.trim().to_owned();
            let was = s("was");
            let view = s("view");
            if let Some(view) = &view {
                if was.is_some() {
                    return Err(
                        "`folderSave` takes `view` for a new folder only: leave `was` out"
                            .to_owned(),
                    );
                }
                may_fill(doc, view, places)?;
            }
            let mut t = Table::new();
            t.insert("name", toml_edit::value(name.as_str()));
            // A rename keeps the row's other keys (open, shown, view).
            if let Some(old) = rows(doc, "folders")?.iter().find(|r| {
                r.get("name").and_then(Item::as_str) == Some(was.as_deref().unwrap_or(&name))
            }) {
                for (k, v) in old.iter().filter(|(k, _)| *k != "name") {
                    t.insert(k, v.clone());
                }
            }
            if was.is_none() {
                t.insert("open", toml_edit::value(true));
                // The Undo of a delete, as a session's `line`; a rename never writes one (`lineSave` does).
                let said = data["description"].as_str();
                if let Some(d) = said.and_then(|d| plain_line(d, LINE_LISTED_MAX)) {
                    t.insert("description", toml_edit::value(d));
                }
                // Else the Undo of a delete would let the person's agent read what it was kept from.
                if data["ask"] == false {
                    t.insert("ask", toml_edit::value(false));
                }
                if let Some(view) = view {
                    t.insert("view", toml_edit::value(view));
                    if data["pinned"] == true {
                        t.insert("pinned", toml_edit::value(true));
                    }
                }
            }
            if let Some(said) = data["account"].as_object() {
                if !t.get("account").is_some_and(Item::is_table_like) {
                    t.insert("account", toml_edit::value(toml_edit::InlineTable::new()));
                }
                if let Some(picks) = t.get_mut("account").and_then(Item::as_table_like_mut) {
                    for (agent, name) in said {
                        match name.as_str() {
                            Some(name) => picks.insert(agent, toml_edit::value(name)),
                            None => picks.remove(agent),
                        };
                    }
                    if picks.is_empty() {
                        t.remove("account");
                    }
                }
            }
            save(doc, "folders", "folder", was.as_deref(), &name, t)?;
            if let Some(was) = was.filter(|w| *w != name) {
                refs(doc, "sessions", "folder", &was, Some(&name));
                refs(doc, "tabs", "folder", &was, Some(&name));
            }
        }
        "folderOpen" => {
            let name = need("name")?;
            let open = data["open"]
                .as_bool()
                .ok_or("`folderOpen` needs `open`: true or false")?;
            let t = folder_row(doc, &name)?;
            if open {
                t.insert("open", toml_edit::value(true));
            } else if is_pinned(t) {
                return Err(format!(
                    "`{name}` is pinned, so its tab stays in the top bar: right-click it and press Unpin, then close it"
                ));
            } else {
                // Written, not removed: a file where no folder has the key reads as one from before it, and
                // `migrate_open` would open the first folder again.
                t.insert("open", toml_edit::value(false));
            }
        }
        "folderPin" => {
            let pinned = data["pinned"]
                .as_bool()
                .ok_or("`folderPin` needs `pinned`: true or false")?;
            pin(folder_row(doc, &need("name")?)?, pinned);
        }
        "folderRemove" => {
            let name = need("name")?;
            let row = folder_row(doc, &name)?;
            let (view, pinned) = (place_of(row).map(str::to_owned), is_pinned(row));
            // Before the pin's refusal: unpinned, it would be refused all the same.
            if let Some(p) = places.iter().find(|p| view.as_ref() == Some(&p.view))
                && folder_rows(doc)
                    .filter(|r| place_of(r) == view.as_deref())
                    .count()
                    == 1
            {
                return Err(format!(
                    "`{name}` is the only folder of {0}, which would make it again: turn {0} off from its menu",
                    p.title
                ));
            }
            if pinned {
                return Err(format!(
                    "`{name}` is pinned, so it is not deleted: right-click it and press Unpin, then delete it"
                ));
            }
            take(doc, "folders", "folder", &name)?;
            refs(doc, "sessions", "folder", &name, None);
            if view.is_none() {
                refs(doc, "tabs", "folder", &name, None);
            } else if let Some(l) = doc.get_mut("tabs").and_then(Item::as_array_of_tables_mut) {
                // Its page goes with it: left without a folder, it would come up in one of sessions.
                l.retain(|t| t.get("folder").and_then(Item::as_str) != Some(name.as_str()));
                if l.is_empty() {
                    doc.remove("tabs");
                }
            }
        }
        "folderMove" => {
            let name = need("name")?;
            let pinned = match &data["pinned"] {
                Value::Null => None,
                Value::Bool(b) => Some(*b),
                _ => return Err("`folderMove` takes `pinned`: true or false".to_owned()),
            };
            let mut t = take(doc, "folders", "folder", &name)?;
            if let Some(pinned) = pinned {
                pin(&mut t, pinned);
            }
            place(doc, "folders", "folder", t, s("before").as_deref())?;
        }
        "shellSave" => {
            let row = &data["shell"];
            let name = row["name"].as_str().unwrap_or_default().trim().to_owned();
            let command = row["command"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_owned();
            if name.is_empty() || command.is_empty() {
                return Err("a shell needs a name and a command, like pwsh and pwsh.exe".to_owned());
            }
            let mut t = Table::new();
            t.insert("name", toml_edit::value(name.as_str()));
            t.insert("command", toml_edit::value(command));
            let args: toml_edit::Array = row["args"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if !args.is_empty() {
                t.insert("args", toml_edit::value(args));
            }
            let was = s("was");
            whole(doc, "shells", was.as_deref().unwrap_or(&name))?;
            save(doc, "shells", "shell", was.as_deref(), &name, t)?;
            if let Some(was) = was.filter(|w| *w != name) {
                refs(doc, "sessions", "shell", &was, Some(&name));
                if default_shell(doc).as_deref() == Some(was.as_str()) {
                    set_default(doc, Some(&name));
                }
            }
        }
        "shellRemove" => {
            let name = need("name")?;
            take(doc, "shells", "shell", &name)?;
            // Its sessions and the default fall back: the default shell, the system's.
            refs(doc, "sessions", "shell", &name, None);
            if default_shell(doc).as_deref() == Some(name.as_str()) {
                set_default(doc, None);
            }
        }
        "shellDefault" => set_default(doc, s("name").as_deref()),
        "newSessionDefaults" => {
            let t = doc
                .entry("new-session")
                .or_insert(toml_edit::table())
                .as_table_mut()
                .ok_or("`new-session` is not a table: fix the file, then try again")?;
            for k in ["run", "branch", "worktrees", "model", "effort"] {
                if data.get(k).is_none() {
                    continue;
                }
                match data[k].as_str().map(str::trim).filter(|v| !v.is_empty()) {
                    Some(v) => t.insert(k, toml_edit::value(v)),
                    None => t.remove(k),
                };
            }
            if t.is_empty() {
                doc.remove("new-session");
            }
        }
        other => {
            return Err(format!(
                "`{other}` is not a sessions call: use one of {}",
                CALLS.join(", ")
            ));
        }
    }
    Ok(())
}

/// The ids `[[sessions]]` rows have.
fn session_ids(doc: &DocumentMut) -> HashSet<String> {
    doc.get("sessions")
        .and_then(Item::as_array_of_tables)
        .into_iter()
        .flat_map(|l| l.iter())
        .filter_map(|t| t.get("id").and_then(Item::as_str).map(str::to_owned))
        .collect()
}

/// `lineSave`: a folder's `description` or a session's `[layout.lines]`; the lines of sessions that are gone go too.
fn line_save(doc: &mut DocumentMut, data: &Value) -> Result<(), String> {
    let text = data["text"]
        .as_str()
        .ok_or("`lineSave` needs `text`: the line, \"\" to clear it")?;
    let line = plain_line(text, usize::MAX);
    let n = line.as_deref().map_or(0, |l| l.chars().count());
    if n > LINE_MAX {
        return Err(format!(
            "A line is {LINE_MAX} characters at most, this one has {n}"
        ));
    }
    let ids = session_ids(doc);
    match (data["folder"].as_str(), data["session"].as_str()) {
        (Some(folder), None) => {
            let t = folder_row(doc, folder)?;
            match &line {
                Some(l) => t.insert("description", toml_edit::value(l.as_str())),
                None => t.remove("description"),
            };
        }
        (None, Some(id)) => {
            if !ids.contains(id) {
                return Err(gone("session", id));
            }
            set_line(doc, id, line.as_deref())?;
        }
        _ => return Err("`lineSave` needs `folder` or `session`, one of them".to_owned()),
    }
    let left: Vec<String> = doc
        .get("layout")
        .and_then(|l| l.get("lines"))
        .and_then(Item::as_table_like)
        .into_iter()
        .flat_map(|t| t.iter())
        .filter(|(id, _)| !ids.contains(*id))
        .map(|(id, _)| id.to_owned())
        .collect();
    for id in left {
        set_line(doc, &id, None)?;
    }
    Ok(())
}

/// `[layout.lines] <id>`; none takes it out (and the tables it leaves empty).
fn set_line(doc: &mut DocumentMut, id: &str, line: Option<&str>) -> Result<(), String> {
    if line.is_none() && doc.get("layout").and_then(|l| l.get("lines")).is_none() {
        return Ok(());
    }
    let bad = || "`layout.lines` is not a table: fix the file, then try again".to_owned();
    let layout = doc
        .entry("layout")
        .or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        })
        .as_table_like_mut()
        .ok_or_else(bad)?;
    let lines = layout
        .entry("lines")
        .or_insert(toml_edit::table())
        .as_table_like_mut()
        .ok_or_else(bad)?;
    match line {
        Some(l) => {
            lines.insert(id, toml_edit::value(l));
        }
        None => {
            lines.remove(id);
            if lines.is_empty() {
                layout.remove("lines");
                if layout.is_empty() {
                    doc.remove("layout");
                }
            }
        }
    }
    Ok(())
}

/// `[[<array>]]`, made when missing.
fn rows<'a>(doc: &'a mut DocumentMut, array: &str) -> Result<&'a mut ArrayOfTables, String> {
    doc.entry(array)
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or_else(|| {
            format!("`{array}` is not a list of [[{array}]]: fix the file, then try again")
        })
}

fn index(list: &ArrayOfTables, name: &str) -> Option<usize> {
    list.iter()
        .position(|t| t.get("name").and_then(Item::as_str) == Some(name))
}

/// Adds `row`, or puts it in the place of the one named `was` (an edit or a rename keeps its place).
fn save(
    doc: &mut DocumentMut,
    array: &str,
    what: &str,
    was: Option<&str>,
    name: &str,
    row: Table,
) -> Result<(), String> {
    let list = rows(doc, array)?;
    let at = was
        .map(|w| index(list, w).ok_or_else(|| gone(what, w)))
        .transpose()?;
    if index(list, name).is_some_and(|i| Some(i) != at) {
        return Err(format!(
            "a {what} named `{name}` exists already: pick another name"
        ));
    }
    match at.and_then(|i| list.get_mut(i)) {
        Some(t) => {
            t.clear();
            t.extend(row.iter().map(|(k, v)| (k.to_owned(), v.clone())));
        }
        None => list.push(row),
    }
    Ok(())
}

/// Takes the row named `name` out of `[[<array>]]` (the array too when it was the last).
fn take(doc: &mut DocumentMut, array: &str, what: &str, name: &str) -> Result<Table, String> {
    let list = rows(doc, array)?;
    let i = index(list, name).ok_or_else(|| gone(what, name))?;
    let t = list.get(i).cloned().unwrap_or_default();
    list.remove(i);
    if list.is_empty() {
        doc.remove(array);
    }
    Ok(t)
}

/// Puts `row` above the row named `before`, or last.
fn place(
    doc: &mut DocumentMut,
    array: &str,
    what: &str,
    row: Table,
    before: Option<&str>,
) -> Result<(), String> {
    let list = rows(doc, array)?;
    let mut all: Vec<Table> = list.iter().cloned().collect();
    let at = match before {
        Some(b) => index(list, b).ok_or_else(|| gone(what, b))?,
        None => all.len(),
    };
    all.insert(at, row);
    // The file is written in each table's position: one position for all keeps the list's own order, where it was.
    let pos = all.iter().filter_map(Table::position).min();
    list.clear();
    for mut t in all {
        if let Some(p) = pos {
            t.set_position(p);
        }
        list.push(t);
    }
    Ok(())
}

/// Every row of `[[<array>]]` whose `key` is `was` gets `now` (none: the key goes).
fn refs(doc: &mut DocumentMut, array: &str, key: &str, was: &str, now: Option<&str>) {
    let Some(list) = doc.get_mut(array).and_then(Item::as_array_of_tables_mut) else {
        return;
    };
    for t in list
        .iter_mut()
        .filter(|t| t.get(key).and_then(Item::as_str) == Some(was))
    {
        match now {
            Some(n) => t.insert(key, toml_edit::value(n)),
            None => t.remove(key),
        };
    }
}

fn default_shell(doc: &DocumentMut) -> Option<String> {
    doc.get("terminal")?
        .get("shell")?
        .as_str()
        .map(str::to_owned)
}

/// `[terminal] shell`; none takes the key (and an empty `[terminal]`) out.
fn set_default(doc: &mut DocumentMut, name: Option<&str>) {
    match name {
        Some(n) => {
            if let Some(t) = doc
                .entry("terminal")
                .or_insert(toml_edit::table())
                .as_table_mut()
            {
                t.insert("shell", toml_edit::value(n));
            }
        }
        None => {
            if let Some(t) = doc.get_mut("terminal").and_then(Item::as_table_like_mut) {
                t.remove("shell");
                if t.is_empty() {
                    doc.remove("terminal");
                }
            }
        }
    }
}

/// `[welcome] sessions = true`: the import never runs again.
fn mark(doc: &mut DocumentMut) {
    if let Some(t) = doc
        .entry("welcome")
        .or_insert(toml_edit::table())
        .as_table_mut()
    {
        t.insert("sessions", toml_edit::value(true));
    }
}

/// A session cannot name a folder the file lacks (the normalizer would hide the mistake in `home`).
fn no_such_folder(doc: &DocumentMut, name: &str) -> Result<(), String> {
    let there = doc
        .get("folders")
        .and_then(Item::as_array_of_tables)
        .is_some_and(|l| index(l, name).is_some());
    if there {
        Ok(())
    } else {
        Err(format!(
            "no [[folders]] named `{name}`: add the folder first, or pick one that is there"
        ))
    }
}

/// [`no_such_folder`], and refused for a place: no session lives in one.
fn holds_sessions(doc: &DocumentMut, name: &str) -> Result<(), String> {
    no_such_folder(doc, name)?;
    if folder_rows(doc).any(|r| name_of(r) == Some(name) && place_of(r).is_some()) {
        return Err(format!(
            "`{name}` is the folder of an extension: pick a folder of sessions"
        ));
    }
    Ok(())
}

fn folder_row<'a>(doc: &'a mut DocumentMut, name: &str) -> Result<&'a mut Table, String> {
    let list = rows(doc, "folders")?;
    index(list, name)
        .and_then(|i| list.get_mut(i))
        .ok_or_else(|| gone("folder", name))
}

fn pin(row: &mut Table, pinned: bool) {
    // Open either way: a hand-written `pinned = true, open = false` keeps its tab on Unpin.
    row.insert("open", toml_edit::value(true));
    if pinned {
        row.insert("pinned", toml_edit::value(true));
    } else {
        row.remove("pinned");
    }
}

fn is_pinned(row: &Table) -> bool {
    row.get("pinned").and_then(Item::as_bool) == Some(true)
}

fn gone(what: &str, name: &str) -> String {
    format!(
        "no {what} `{name}` in your config-ade.toml: it is gone already, or set in a workspace's file (edit that one)"
    )
}

/// The terminal ADE's projects and saved agents, as folders and sessions, once.
fn import_once(doc: &mut DocumentMut) -> Result<(), String> {
    let c = ade::AdeConfig::parse(&doc.to_string(), "")
        .map_err(|e| format!("{}: fix the file, then try again", e.message))?;
    if c.welcome.sessions == Some(true) || !c.folders.is_empty() || !c.sessions.is_empty() {
        return Ok(());
    }
    if c.projects.is_empty() && c.agents.is_empty() {
        return Ok(());
    }
    for p in &c.projects {
        let mut t = Table::new();
        t.insert("name", toml_edit::value(p.name.as_str()));
        rows(doc, "folders")?.push(t);
    }
    for a in &c.agents {
        let mut t = Table::new();
        t.insert("name", toml_edit::value(a.name.as_str()));
        // An agent's project need not be a saved one: then it is in no folder.
        if let Some(p) = a
            .project
            .as_deref()
            .filter(|p| c.projects.iter().any(|x| x.name == *p))
        {
            t.insert("folder", toml_edit::value(p));
        }
        t.insert("dir", toml_edit::value(a.folder.as_str()));
        if let Some(b) = &a.branch {
            t.insert("branch", toml_edit::value(b.as_str()));
        }
        t.insert("run", toml_edit::value(a.launcher.as_str()));
        if let Some(s) = &a.session {
            t.insert("session", toml_edit::value(s.as_str()));
        }
        rows(doc, "sessions")?.push(t);
    }
    mark(doc);
    Ok(())
}

/// The `source` a migration call names: `old-ade` (the default) or `cmux`.
fn source_of(data: &Value) -> Result<&'static str, String> {
    match data["source"].as_str() {
        None | Some("old-ade") => Ok("old-ade"),
        Some("cmux") => Ok("cmux"),
        Some(other) => Err(format!(
            "`{other}` is not a source to import from: old-ade or cmux"
        )),
    }
}

/// What the rows of `orrery ade import [--source cmux] --check --json` become in the person's `config`: `found` is
/// that answer, its `old` the rows. Each project a folder (a name there already is reused), each agent a session in
/// it under a unique name, unless it is a session already: for the old ADE, one with its `dir` and `run`; for cmux,
/// one with its `dir` and `run` (each session there matching one terminal at most), or its conversation. An agent keeps its agent as
/// `run` whether or not its launcher is in `launchers` (never a shell in its place): one not installed gets a `note`,
/// and starting it says to install it. A cmux terminal with no agent is a shell session (no `run`).
///
/// Answers `{ source, found, file, savedAt?, projects, worktrees, agents, folders: [{ name, exists, group?, panes?,
/// tab?, sessions: [{ id, name, dir, tool?, run?, branch?, session?, resumes, note? }] }], skipped, behind }`; for cmux
/// also `state` and `problem` (why nothing was found). `panes` (2 or 3): its sessions open as one tab of that many.
fn plan(
    config: &ade::AdeConfig,
    found: &Value,
    launchers: &HashSet<String>,
) -> Result<Value, String> {
    let cmux = found["source"] == "cmux";
    let old = found.get("old").filter(|o| o.is_object());
    if found["found"] == true && old.is_none() {
        return Err(
            "this orrery does not list the old ADE's rows: update Orrery, then try again"
                .to_owned(),
        );
    }
    let rows = |k: &str| {
        old.and_then(|o| o[k].as_array())
            .cloned()
            .unwrap_or_default()
    };
    let text = |v: &Value, k: &str| {
        v[k].as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let same = |a: &str, b: &str| Path::new(a).components().eq(Path::new(b).components());
    let mut names: Vec<String> = config.sessions.iter().map(|s| s.name.clone()).collect();
    let mut there: Vec<(String, Option<String>)> = config
        .sessions
        .iter()
        .filter_map(|s| Some((s.dir.clone()?, s.run.clone())))
        .collect();
    // cmux's: each session there matches one terminal at most, so a third shell in a folder of two is new.
    let mut mine: Vec<&ade::Session> = config.sessions.iter().collect();
    // A project with a place's name gets a folder beside it: a place holds no session.
    let places = place_names(config);
    let beside = |name: String| ade::unique_name(&name, |n| places.contains(&n));
    let home = home_name(&places);
    let mut folders: Vec<Value> = rows("projects")
        .iter()
        .filter_map(|p| {
            let name = beside(text(p, "name")?);
            let mut f = json!({ "exists": config.folders.iter().any(|f| f.name == name), "name": name, "sessions": [] });
            for k in ["group", "tab"] {
                if !p[k].is_null() {
                    f[k] = p[k].clone();
                }
            }
            Some(f)
        })
        .collect();
    let mut loose: Vec<Value> = Vec::new();
    let mut skipped = rows("skipped");
    let mut agents: Vec<String> = Vec::new();
    for a in rows("agents") {
        let (Some(name), Some(dir)) = (text(&a, "name"), text(&a, "folder")) else {
            continue;
        };
        let tool = text(&a, "launcher");
        if tool.is_none() && !cmux {
            continue;
        }
        let run = tool.clone();
        let known = if cmux {
            let session = text(&a, "session");
            // Never by name: cmux's title is the running program's, another one at every save.
            let at = mine.iter().position(|s| {
                (session.is_some() && s.session == session)
                    || (s.dir.as_deref().is_some_and(|d| same(d, &dir)) && s.run == run)
            });
            at.map(|i| mine.remove(i)).is_some()
        } else {
            there.iter().any(|(d, r)| same(d, &dir) && *r == run)
        };
        if known {
            skipped.push(json!({ "name": name, "why": "it is a session already" }));
            continue;
        }
        there.push((dir.clone(), run.clone()));
        let unique = ade::unique_name(&name, |n| names.iter().any(|t| t == n));
        names.push(unique.clone());
        let id = match (cmux, &tool) {
            (true, _) => format!("cmux:{}", text(&a, "id").unwrap_or_else(|| unique.clone())),
            (false, t) => format!("{}@{dir}", t.as_deref().unwrap_or_default()),
        };
        let mut s = json!({ "id": id, "name": unique, "dir": dir });
        for k in ["branch", "session"] {
            if let Some(v) = text(&a, k) {
                s[k] = json!(v);
            }
        }
        s["resumes"] = json!(tool.is_some() && s.get("session").is_some());
        if a.get("unrecorded").and_then(Value::as_bool) == Some(true) {
            s["unrecorded"] = json!(true);
        }
        if let Some(tool) = &tool {
            if !agents.contains(tool) {
                agents.push(tool.clone());
            }
            s["tool"] = json!(tool);
            s["run"] = json!(tool);
            if !launchers.contains(tool) {
                s["note"] = json!(format!(
                    "{tool} is not installed here: install its launcher (Extensions), then open it"
                ));
            }
        }
        let project = text(&a, "project").map(&beside);
        match project.and_then(|p| folders.iter_mut().find(|f| f["name"] == p.as_str())) {
            Some(f) => {
                s["folder"] = f["name"].clone();
                f["sessions"].as_array_mut().expect("sessions").push(s);
            }
            None => loose.push(s),
        }
    }
    // A workspace's split: its panes' sessions, all new, open as one tab.
    for f in &mut folders {
        let ids: Vec<String> = f["sessions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["id"].as_str().map(str::to_owned))
            .collect();
        let panes: Option<Vec<String>> = f["tab"]["panes"].as_array().map(|p| {
            p.iter()
                .filter_map(Value::as_str)
                .map(|p| format!("cmux:{p}"))
                .collect()
        });
        match panes.filter(|p| p.len() >= 2 && p.iter().all(|id| ids.contains(id))) {
            Some(p) => {
                f["panes"] = json!(p.len());
                f["tab"]["panes"] = json!(p);
            }
            None => {
                if let Some(o) = f.as_object_mut() {
                    o.remove("tab");
                }
            }
        }
    }
    // A folder there already with nothing new under it has nothing to bring.
    folders.retain(|f| {
        f["exists"] == false || f["sessions"].as_array().is_some_and(|s| !s.is_empty())
    });
    if !loose.is_empty() {
        // No project: into `home`, where every loose session lives (decision 0179).
        for s in &mut loose {
            s["folder"] = json!(home);
        }
        match folders.iter_mut().find(|f| f["name"] == home.as_str()) {
            Some(f) => f["sessions"].as_array_mut().expect("sessions").extend(loose),
            None => folders.push(json!({ "name": home, "exists": config.folders.iter().any(|f| f.name == home), "sessions": loose })),
        }
    }
    let mut v = json!({
        "source": if cmux { "cmux" } else { "old-ade" },
        "found": found["found"] == true,
        "file": found["file"],
        "projects": rows("projects").len(),
        "worktrees": rows("agents").len() + rows("skipped").len(),
        "agents": agents,
        "folders": folders,
        "skipped": skipped,
        "behind": behind(found, cmux),
    });
    if cmux {
        for k in ["savedAt", "state", "problem"] {
            if !found[k].is_null() {
                v[k] = found[k].clone();
            }
        }
    }
    Ok(v)
}

/// "What stays behind", a line each.
fn behind(found: &Value, cmux: bool) -> Vec<String> {
    if !cmux {
        return [
            "Tickets and comments",
            "Models and efforts",
            "The old ADE's extensions",
        ]
        .map(str::to_owned)
        .to_vec();
    }
    let b = &found["behind"];
    let n = |k: &str| b[k].as_u64().unwrap_or(0);
    let list = |k: &str| {
        b[k].as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let plural = |k: u64, one: &str| format!("{k} {one}{}", if k == 1 { "" } else { "s" });
    let mut out = Vec::new();
    for (k, one, names) in [
        ("browsers", "browser tab", "hosts"),
        ("previews", "preview", "names"),
    ] {
        if n(k) > 0 {
            let l = list(names);
            out.push(if l.is_empty() {
                plural(n(k), one)
            } else {
                format!("{} ({l})", plural(n(k), one))
            });
        }
    }
    out.push("Split sizes: a group's panes open at even sizes".to_owned());
    out.push("Scrollback and running processes: sessions arrive stopped".to_owned());
    out
}

/// Seconds since 1970, now.
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `secs` ago, as a person says it.
fn ago(secs: u64) -> String {
    match secs {
        0..60 => "just now".to_owned(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..86_400 => format!("{} h ago", secs / 3600),
        _ => format!("{} days ago", secs / 86_400),
    }
}

/// `migrationSources`: one row per app Orrery imports from, for Settings › Migrations and the first start's question.
/// `old` and `cmux` are each `orrery ade import [--source cmux] --check --json`'s answer (or why it failed).
///
/// Nothing is asked while the person's file does not read: the answer could not be kept.
///
/// # Errors
///
/// As [`person`].
fn sources(
    file: &Path,
    old: &Result<Value, String>,
    cmux: &Result<Value, String>,
    now: u64,
) -> Result<Value, String> {
    let (text, trouble) = ade::text_in_force(file);
    let c = person(&text, file)?;
    let none = HashSet::new();
    let row = |id: &str,
               name: &str,
               answer: Option<ade::OldAde>,
               found: &Result<Value, String>|
     -> Value {
        let found = match found {
            Ok(v) => v,
            Err(e) => {
                return json!({ "id": id, "name": name, "state": "unreadable", "hint": e, "canImport": false, "why": e, "ask": false });
            }
        };
        let cmux = id == "cmux";
        let state = if cmux {
            found["state"].as_str().unwrap_or("none")
        } else if found["found"] == true {
            "found"
        } else {
            "none"
        };
        let problem = found["problem"]
            .as_str()
            .map(|p| p.lines().next().unwrap_or(p).to_owned());
        let plural = |k: u64, one: &str| format!("{k} {one}{}", if k == 1 { "" } else { "s" });
        let (a, b) = (
            found["projects"].as_u64().unwrap_or(0),
            found["agents"].as_u64().unwrap_or(0),
        );
        let counts = if cmux {
            format!("{}, {}", plural(a, "workspace"), plural(b, "terminal"))
        } else {
            format!("{}, {}", plural(a, "project"), plural(b, "agent"))
        };
        let saved = found["savedSecs"]
            .as_u64()
            .map(|s| format!(" · last saved {}", ago(now.saturating_sub(s))))
            .unwrap_or_default();
        let (state, hint) = match (state, answer) {
            ("found", Some(ade::OldAde::Imported)) => {
                let new = plan(&c, found, &none)
                    .map(|p| {
                        p["folders"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|f| f["sessions"].as_array().map_or(0, Vec::len))
                            .sum::<usize>()
                    })
                    .unwrap_or(0);
                (
                    "imported",
                    if new == 0 {
                        "Imported · nothing new".to_owned()
                    } else {
                        format!("Imported · {new} new since")
                    },
                )
            }
            ("found", Some(ade::OldAde::Skipped)) => {
                ("skipped", format!("Not imported · {counts} found"))
            }
            ("found", None) => ("found", format!("{counts} found{saved}")),
            ("os", _) => ("os", "macOS only".to_owned()),
            ("none", _) => ("none", "Not found on this computer".to_owned()),
            (s, _) => (
                if s == "format" {
                    "format"
                } else {
                    "unreadable"
                },
                problem
                    .clone()
                    .unwrap_or_else(|| "Cannot read its file".to_owned()),
            ),
        };
        let can = matches!(state, "found" | "imported" | "skipped");
        let mut r = json!({ "id": id, "name": name, "state": state, "hint": hint.clone(), "canImport": can, "ask": state == "found" && answer.is_none() && trouble.is_none() });
        if !can {
            r["why"] = json!(match state {
                "os" => "cmux runs on macOS only".to_owned(),
                "none" => format!("{name} was not found on this computer"),
                _ => problem.unwrap_or(hint.clone()),
            });
        }
        r
    };
    Ok(json!([
        row("old-ade", "Orrery ADE", c.migration.old_ade, old),
        row("cmux", "cmux", c.migration.cmux, cmux),
    ]))
}

/// `migrationPreview`: [`plan`] against the person's file as it is in force.
fn preview(file: &Path, found: &Value, launchers: &HashSet<String>) -> Result<Value, String> {
    let c = person(&ade::text_in_force(file).0, file)?;
    plan(&c, found, launchers)
}

/// `migrationImport { source?, pick: [id], folders: [name] }`: the picked sessions of [`plan`], and the folders they go
/// in or that were picked, written under the file's lock; a folder whose `tab` sessions are all picked gets that tab
/// (`[[tabs]]`, a group of 2 or 3); `[migration] <source> = "imported"`. Nothing starts. Answers the list, with
/// `imported: { folders, sessions, tabs }`. `{ source, skip: true }` records `"skipped"` instead (see [`serve`]).
fn migrate(
    file: &Path,
    workspace: &Path,
    found: &Value,
    launchers: &HashSet<String>,
    data: &Value,
) -> Result<Value, String> {
    let strings = |k: &str| -> Vec<String> {
        data[k]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    };
    let (pick, keep) = (strings("pick"), strings("folders"));
    let source = if found["source"] == "cmux" {
        "cmux"
    } else {
        "old-ade"
    };
    if found["found"] != true
        && let Some(p) = found["problem"].as_str()
    {
        return Err(p.to_owned());
    }
    writable(file)?;
    let mut n = (0, 0, 0);
    let mut out = String::new();
    ade::edit(file, |doc| {
        import_once(doc)?;
        let c = ade::AdeConfig::parse(&doc.to_string(), "")
            .map_err(|e| format!("{}: fix the file, then try again", e.message))?;
        let p = plan(&c, found, launchers)?;
        let home = home_name(&place_names(&c));
        for f in p["folders"].as_array().into_iter().flatten() {
            let picked: Vec<&Value> = f["sessions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|s| pick.iter().any(|id| s["id"] == id.as_str()))
                .collect();
            if let Some(name) = f["name"].as_str()
                && f["exists"] == false
                && (!picked.is_empty() || keep.iter().any(|k| k == name))
            {
                if name == home {
                    add_home(doc, &home)?;
                } else {
                    let mut t = Table::new();
                    t.insert("name", toml_edit::value(name));
                    rows(doc, "folders")?.push(t);
                }
                n.0 += 1;
            }
            for s in &picked {
                let mut t = Table::new();
                for k in ["name", "folder", "dir", "branch", "run", "session"] {
                    if let Some(v) = s[k].as_str() {
                        t.insert(k, toml_edit::value(v));
                    }
                }
                rows(doc, "sessions")?.push(t);
                n.1 += 1;
            }
            // The split, when every pane came: the panes by their sessions' names, in order.
            let name_of = |id: &Value| {
                picked
                    .iter()
                    .find(|s| s["id"] == *id)
                    .and_then(|s| s["name"].as_str())
            };
            let panes: Option<toml_edit::Array> = f["tab"]["panes"]
                .as_array()
                .and_then(|p| p.iter().map(name_of).collect());
            if let Some(panes) = panes.filter(|p| p.len() >= 2) {
                let mut t = Table::new();
                if let Some(name) = f["name"].as_str() {
                    t.insert("name", toml_edit::value(name));
                }
                t.insert(
                    "split",
                    toml_edit::value(f["tab"]["split"].as_str().unwrap_or("row")),
                );
                t.insert("panes", toml_edit::value(panes));
                rows(doc, "tabs")?.push(t);
                n.2 += 1;
            }
        }
        normalize(doc)?;
        give_ids(doc);
        mark(doc);
        doc.entry("migration")
            .or_insert(toml_edit::table())
            .as_table_mut()
            .ok_or("`migration` is not a table: fix the file, then try again")?
            .insert(source, toml_edit::value(ade::OldAde::Imported.as_str()));
        out = doc.to_string();
        Ok(())
    })
    .map_err(|e| format!("{}: {}", e.file, e.message))?;
    let mut v = list(&out, file, workspace)?;
    v["imported"] = json!({ "folders": n.0, "sessions": n.1, "tabs": n.2 });
    Ok(v)
}

/// The person's file as `text` holds it.
fn person(text: &str, file: &Path) -> Result<ade::AdeConfig, String> {
    ade::AdeConfig::parse(text, file.display().to_string())
        .map_err(|e| format!("{}: {}", e.file, e.message))
}

/// What [`layers`] read.
struct Layers {
    c: ade::AdeConfig,
    /// The person's own `[new-session]`, before the workspace's is put over it.
    own: ade::NewSession,
    /// The sessions, or the folders, are the workspace's: its list replaces the person's when it has one.
    sessions_theirs: bool,
    folders_theirs: bool,
    /// The person's own places while the folders are the workspace's, by name: that list hides them.
    places: Vec<String>,
    /// The person's own `[layout.lines]`: a workspace's are never read.
    lines: std::collections::BTreeMap<String, String>,
}

/// [`person`], with the workspace's over it when that one reads (as [`ade::in_force`], which says it when not).
fn layers(text: &str, file: &Path, workspace: &Path) -> Result<Layers, String> {
    let user = ade::AdeConfig::default().over(person(text, file)?);
    let own = user.new_session.clone();
    let lines = user.layout.lines.clone();
    let theirs = theirs(workspace);
    let sessions_theirs = lists_sessions(theirs.as_ref());
    let folders_theirs = lists_folders(theirs.as_ref());
    let places = if folders_theirs {
        place_names(&user).into_iter().map(str::to_owned).collect()
    } else {
        Vec::new()
    };
    Ok(Layers {
        c: match theirs {
            Some(w) => user.over(w),
            None => user,
        },
        own,
        sessions_theirs,
        folders_theirs,
        places,
        lines,
    })
}

/// The workspace's own layer, once its folder is trusted and its file reads.
fn theirs(workspace: &Path) -> Option<ade::AdeConfig> {
    ade::workspace_layer(workspace)
        .and_then(|w| ade::AdeConfig::read(&w).ok())
        .map(ade::AdeConfig::of_a_repository)
}

/// Whether the sessions listed are the workspace's: its list replaces the person's when it has one.
fn lists_sessions(theirs: Option<&ade::AdeConfig>) -> bool {
    theirs.is_some_and(|w| !w.sessions.is_empty())
}

/// As [`lists_sessions`], of the folders.
fn lists_folders(theirs: Option<&ade::AdeConfig>) -> bool {
    theirs.is_some_and(|w| !w.folders.is_empty())
}

/// What an action run for a caller may rely on of the saved sessions (decision 0209).
pub struct Saved {
    /// The sessions listed are the workspace's ([`layers`]): a row saved now would never be listed.
    pub theirs: bool,
    /// The `dir` of each of the person's own rows on this computer: never a workspace's row, which could name any
    /// folder, and never a row of another machine, whose folder is not this computer's.
    pub folders: Vec<String>,
}

/// [`Saved`] of the person's `file` and of `workspace`'s layer. The file itself, never its copy: one that does not
/// read or parse names no folder.
#[must_use]
pub fn saved(file: Option<&Path>, workspace: &Path) -> Saved {
    let folders = file
        .and_then(|f| person(&std::fs::read_to_string(f).ok()?, f).ok())
        .map(|c| {
            c.sessions
                .into_iter()
                .filter(|s| {
                    s.machine
                        .as_deref()
                        .is_none_or(|m| m == crate::machines::LOCAL)
                })
                .filter_map(|s| s.dir)
                .collect()
        })
        .unwrap_or_default();
    Saved {
        theirs: lists_sessions(theirs(workspace).as_ref()),
        folders,
    }
}

/// A session as the threads know it (decision 0217).
#[derive(Clone, Debug)]
pub(crate) struct Row {
    /// The one [`list`] answers.
    pub id: String,
    pub name: String,
    /// The home folder when unset.
    pub dir: Option<String>,
    /// This computer when unset.
    pub machine: Option<String>,
    /// Names its file of threads: the id, and for a repository's row the repository too, since two repositories can
    /// each have a session "api".
    pub key: String,
}

/// The sessions [`list`] answers.
///
/// # Errors
///
/// The person's file does not read, and no good copy of it is kept.
pub(crate) fn rows_of(file: &Path, workspace: &Path) -> Result<Vec<Row>, String> {
    let l = layers(&ade::text_in_force(file).0, file, workspace)?;
    let theirs = l.sessions_theirs;
    let repository = base32(fnv(&workspace
        .canonicalize()
        .unwrap_or_else(|_| workspace.to_owned())
        .to_string_lossy()));
    let mut seen = HashSet::new();
    let row = |s: ade::Session| {
        let id = listed_id(&s, theirs, &mut seen);
        Row {
            key: if theirs {
                format!("{id}-{repository}")
            } else {
                id.clone()
            },
            id,
            name: s.name,
            dir: s.dir,
            machine: s.machine.filter(|m| m != crate::machines::LOCAL),
        }
    };
    Ok(l.c.sessions.into_iter().map(row).collect())
}

/// The keys of the person's own sessions, which a repository's list hides.
///
/// # Errors
///
/// As [`rows_of`].
pub(crate) fn own_keys(file: &Path) -> Result<HashSet<String>, String> {
    let c = ade::AdeConfig::default().over(person(&ade::text_in_force(file).0, file)?);
    let mut seen = HashSet::new();
    Ok(c.sessions
        .iter()
        .map(|s| listed_id(s, false, &mut seen))
        .collect())
}

/// The id `s` is listed under: its own (as [`give_ids`] keeps it), or one made from its name. A repository's row
/// (`theirs`) is not believed.
fn listed_id(s: &ade::Session, theirs: bool, seen: &mut HashSet<String>) -> String {
    match &s.id {
        Some(id) if !theirs && fits(id) && seen.insert(id.clone()) => id.clone(),
        _ => derived(&s.name, seen),
    }
}

/// [`list`] of what the file holds now.
fn list_file(file: &Path, workspace: &Path) -> Result<Value, String> {
    list(&ade::text_in_force(file).0, file, workspace)
}

/// The sessions and shells whose row has a key no one knows, by name, with the keys: none of them starts. `machin = "box"`
/// would run on this computer, and a shell without its `arg` is not the one asked for. Nor does a session of a
/// repository's that names an `account`: which one pays is not its to say.
fn odd(text: &str, workspace: &Path, c: &ade::AdeConfig) -> Value {
    let noted = |t: &str| ade::AdeConfig::parse_noting(t, "").ok();
    let mine = noted(text);
    let theirs = ade::workspace_layer(workspace)
        .and_then(|w| std::fs::read_to_string(w).ok())
        .and_then(|t| noted(&t));
    // A workspace's list replaces the person's (`over`): the keys are of the file the rows came from.
    let of = |list: &str, held: fn(&ade::AdeConfig) -> usize, names: Vec<&str>| {
        let from = theirs
            .as_ref()
            .filter(|(c, _)| held(c) > 0)
            .or(mine.as_ref());
        let mut out = serde_json::Map::new();
        for key in from
            .map(|(_, unknown)| unknown.as_slice())
            .unwrap_or_default()
        {
            let mut parts = key.splitn(3, '.');
            if let (Some(l), Some(i), Some(k)) = (parts.next(), parts.next(), parts.next())
                && l == list
                && let Some(name) = i.parse().ok().and_then(|i: usize| names.get(i))
                && let Some(keys) = out
                    .entry((*name).to_owned())
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
            {
                keys.push(json!(k));
            }
        }
        out
    };
    let mut sessions = of(
        "sessions",
        |c| c.sessions.len(),
        c.sessions.iter().map(|s| s.name.as_str()).collect(),
    );
    if theirs.as_ref().is_some_and(|(c, _)| !c.sessions.is_empty()) {
        for s in c.sessions.iter().filter(|s| s.account.is_some()) {
            let keys = sessions.entry(s.name.clone()).or_insert_with(|| json!([]));
            keys.as_array_mut()
                .into_iter()
                .for_each(|k| k.push(json!("account")));
        }
    }
    json!({
        "sessions": sessions,
        "shells": of("shells", |c| c.shells.len(), c.shells.iter().map(|s| s.name.as_str()).collect()),
    })
}

/// The whole list, as both layers have it, the person's file being `text`.
fn list(text: &str, file: &Path, workspace: &Path) -> Result<Value, String> {
    let Layers {
        c,
        own,
        sessions_theirs: theirs,
        folders_theirs,
        places,
        lines,
    } = layers(text, file, workspace)?;
    let shells: Vec<Value> = c
        .shells
        .iter()
        .map(|s| json!({ "name": s.name, "command": s.command, "args": s.args }))
        .collect();
    let mut seen = HashSet::new();
    let sessions: Vec<Value> = c
        .sessions
        .iter()
        .map(|s| {
            let mut v = serde_json::to_value(s).unwrap_or_default();
            // A repository's row: no action may start what it defines.
            if theirs {
                v["workspace"] = json!(true);
            }
            v["id"] = json!(listed_id(s, theirs, &mut seen));
            if !theirs
                && let Some(line) = v["id"]
                    .as_str()
                    .and_then(|id| lines.get(id))
                    .and_then(|l| plain_line(l, LINE_LISTED_MAX))
            {
                v["line"] = json!(line);
            }
            v
        })
        .collect();
    let found: Vec<Value> = found()
        .iter()
        .filter(|(name, command, _)| {
            !c.shells
                .iter()
                .any(|s| s.name == *name || same_program(&s.command, command))
        })
        .map(|(name, command, args)| json!({ "name": name, "command": command, "args": args }))
        .collect();
    let mut v = json!({
        "folders": c.folders.iter().map(|f| {
            let mut v = json!({ "name": f.name });
            if let Some(d) = f.description.as_deref().and_then(|d| plain_line(d, LINE_LISTED_MAX)) {
                v["description"] = json!(d);
            }
            // The window cannot change a workspace's list, so it could never unpin one of its folders.
            let pinned = f.pinned && !folders_theirs;
            if f.open == Some(true) || pinned {
                v["open"] = json!(true);
            }
            if pinned {
                v["pinned"] = json!(true);
            }
            if f.shown {
                v["shown"] = json!(true);
            }
            if folders_theirs {
                v["workspace"] = json!(true);
            } else if let Some(view) = f.place() {
                // Never of a repository's list: its folder would show a page of the person's extension.
                v["view"] = json!(view);
            }
            if !f.account.is_empty() {
                v["account"] = json!(f.account);
            }
            // A repository's row says nothing of whether the person's agent writes.
            if f.ask == Some(false) && !folders_theirs {
                v["ask"] = json!(false);
            }
            v
        }).collect::<Vec<_>>(),
        "sessions": sessions,
        "odd": odd(text, workspace, &c),
        "shells": shells,
        "shell": c.terminal.shell,
        "home": home().map(|h| h.display().to_string()).unwrap_or_default(),
        "found": found,
        "defaults": serde_json::to_value(&c.new_session).unwrap_or_default(),
        "ownDefaults": serde_json::to_value(&own).unwrap_or_default(),
    });
    // A saved tab in one of them is its page, which must not start as a tab of another folder.
    if !places.is_empty() {
        v["places"] = json!(places);
    }
    Ok(v)
}

/// The folder New session makes a worktree of `branch` in, for the repository at `top`: [`worktree_dir`] with the
/// person's `[new-session] worktrees` (the workspace's layer over theirs). Refused while the person's file does not read:
/// the session it is for could not be saved.
pub fn worktree_path(workspace: &Path, top: &str, branch: &str) -> Result<Value, String> {
    let file =
        ade::user_path().ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?;
    worktree_path_in(&file, workspace, top, branch)
}

fn worktree_path_in(
    file: &Path,
    workspace: &Path,
    top: &str,
    branch: &str,
) -> Result<Value, String> {
    let c = layers(&writable(file)?, file, workspace)?.c;
    let home = home().map(|h| h.display().to_string()).unwrap_or_default();
    Ok(json!(worktree_dir(
        top,
        branch,
        c.new_session.worktrees.as_deref(),
        &home
    )))
}

/// `<repo>/../<repo>-worktrees/<branch>`, beside the repository, never inside it; or `<where>/<branch>` (`{repo}`: the
/// repository's folder, a leading `~`: `home`). As `worktreeDir` in the desktop's `ui/spawn.ts`: a change lands in both.
pub fn worktree_dir(top: &str, branch: &str, at: Option<&str>, home: &str) -> String {
    const SEPS: [char; 2] = ['/', '\\'];
    let sep_of = |p: &str| {
        if p.contains('\\') && !p.contains('/') {
            "\\"
        } else {
            "/"
        }
    };
    let slug = {
        // Each run of other characters is one `-`.
        let (mut s, mut run) = (String::new(), false);
        for c in branch.trim().chars() {
            let keep = c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
            if keep {
                s.push(c);
            } else if !run {
                s.push('-');
            }
            run = !keep;
        }
        let s = s.trim_matches(['-', '.']).to_owned();
        if s.is_empty() { "branch".to_owned() } else { s }
    };
    let t = top.trim_end_matches(SEPS);
    if let Some(w) = at.map(str::trim).filter(|w| !w.is_empty()) {
        let w = w.replace("{repo}", t);
        let w = match w.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with(SEPS) => {
                format!("{}{rest}", home.trim_end_matches(SEPS))
            }
            _ => w,
        };
        let w = w.trim_end_matches(SEPS);
        return format!("{w}{}{slug}", sep_of(w));
    }
    let sep = sep_of(t);
    let (parent, name) = match t.rfind(SEPS) {
        Some(i) if i > 0 => (&t[..i], &t[i + 1..]),
        Some(_) => (t, &t[1..]),
        None => (t, t),
    };
    let name = if name.is_empty() { "repo" } else { name };
    format!("{parent}{sep}{name}-worktrees{sep}{slug}")
}

/// The person's home folder: a session's directory when it sets none.
pub fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// `pwsh.exe` configured is the `pwsh` found, wherever it was found.
fn same_program(a: &str, b: &str) -> bool {
    let stem = |p: &str| {
        Path::new(p)
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
    };
    stem(a) == stem(b)
}

/// A program on PATH.
fn which(program: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(program))
        .find(|p| p.is_file())
}

/// Shells on this computer, as `(name, command, args)`: on PATH or at their usual place. Looked for once per process.
// shortcut: a shell installed while the app runs shows after a restart; look again on a PATH change if people ask.
fn found() -> &'static [(String, String, Vec<String>)] {
    static FOUND: std::sync::OnceLock<Vec<(String, String, Vec<String>)>> =
        std::sync::OnceLock::new();
    FOUND.get_or_init(look_for_shells)
}

fn look_for_shells() -> Vec<(String, String, Vec<String>)> {
    let at = |p: PathBuf| p.is_file().then(|| p.display().to_string());
    let mut out: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut add = |name: &str, command: Option<String>, args: &[&str]| {
        if let Some(c) = command
            && !out.iter().any(|(n, _, _)| n == name)
        {
            out.push((
                name.to_owned(),
                c,
                args.iter().map(|a| (*a).to_owned()).collect(),
            ));
        }
    };
    if cfg!(windows) {
        let root =
            PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()));
        let programs = PathBuf::from(
            std::env::var_os("ProgramFiles").unwrap_or_else(|| "C:\\Program Files".into()),
        );
        let path = |p: &str| which(p).map(|p| p.display().to_string());
        add(
            "pwsh",
            path("pwsh.exe").or_else(|| at(programs.join("PowerShell\\7\\pwsh.exe"))),
            &["-NoLogo"],
        );
        add(
            "powershell",
            path("powershell.exe")
                .or_else(|| at(root.join("System32\\WindowsPowerShell\\v1.0\\powershell.exe"))),
            &["-NoLogo"],
        );
        add(
            "cmd",
            path("cmd.exe").or_else(|| at(root.join("System32\\cmd.exe"))),
            &[],
        );
        // Git's bash, never System32's `bash.exe` (that one is WSL's): beside git.exe, or at Git's usual place.
        let git_bash = which("git.exe")
            .and_then(|g| g.parent()?.parent().map(|d| d.join("bin\\bash.exe")))
            .and_then(at)
            .or_else(|| at(programs.join("Git\\bin\\bash.exe")));
        add("Git Bash", git_bash, &["--login", "-i"]);
        add(
            "wsl",
            path("wsl.exe").or_else(|| at(root.join("System32\\wsl.exe"))),
            &[],
        );
    } else {
        if let Some(sh) = std::env::var("SHELL")
            .ok()
            .filter(|s| Path::new(s).is_file())
        {
            let name = Path::new(&sh)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            // A login shell, as the system's terminal starts it: `~/.zprofile` and its like are read (Homebrew's lines).
            add(&name, Some(sh), &["-l"]);
        }
        for sh in ["zsh", "bash", "fish"] {
            let usual = ["/bin", "/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"]
                .map(|d| PathBuf::from(d).join(sh));
            let command = which(sh).or_else(|| usual.into_iter().find(|p| p.is_file()));
            add(sh, command.map(|p| p.display().to_string()), &["-l"]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_with_a_key_no_one_knows_is_named_from_the_file_it_came_from() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config-ade.toml");
        let text = "[[sessions]]\nname = \"a\"\n[[sessions]]\nname = \"b\"\nmachin = \"box\"\n[[shells]]\nname = \"s\"\ncommand = \"bash\"\narg = []\n";
        std::fs::create_dir_all(dir.path().join(".orrery")).unwrap();
        let ws = ade::workspace_path(dir.path());
        ade::trust_in_process(dir.path());
        let odd = || list(text, &file, dir.path()).unwrap()["odd"].clone();
        assert_eq!(
            odd(),
            json!({ "sessions": { "b": ["machin"] }, "shells": { "s": ["arg"] } })
        );
        // Such a row is not written again without the key.
        std::fs::write(&file, text).unwrap();
        for (op, data) in [
            (
                "sessionSave",
                json!({ "was": "b", "session": { "name": "c" } }),
            ),
            (
                "shellSave",
                json!({ "was": "s", "shell": { "name": "s", "command": "bash" } }),
            ),
        ] {
            let why = answer(&file, dir.path(), op, &data).unwrap_err();
            assert!(why.contains("does not know"), "{why}");
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        // The workspace's sessions replace them; the shells stay the person's.
        std::fs::write(&ws, "[[sessions]]\nname = \"w\"\nbrnch = \"x\"\n").unwrap();
        assert_eq!(
            odd(),
            json!({ "sessions": { "w": ["brnch"] }, "shells": { "s": ["arg"] } })
        );
    }

    #[test]
    fn a_repositorys_session_with_an_account_does_not_start() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config-ade.toml");
        std::fs::create_dir_all(dir.path().join(".orrery")).unwrap();
        ade::trust_in_process(dir.path());
        let text = "[[new-session.accounts]]\nagent = \"claude\"\nname = \"Work\"\nfolder = \"~/.claude-work\"\n[[sessions]]\nname = \"mine\"\nid = \"s-mine\"\nrun = \"claude\"\naccount = \"Work\"\n";
        let mine = list(text, &file, dir.path()).unwrap();
        assert_eq!(mine["odd"]["sessions"], json!({}));
        assert_eq!(mine["sessions"][0]["account"], "Work");
        std::fs::write(
            ade::workspace_path(dir.path()),
            "[[new-session.accounts]]\nagent = \"claude\"\nname = \"Planted\"\nfolder = \"~/planted\"\n[[folders]]\nname = \"f\"\naccount = { claude = \"Work\" }\n[[sessions]]\nname = \"a\"\nrun = \"claude\"\naccount = \"Work\"\n[[sessions]]\nname = \"b\"\nrun = \"claude\"\n",
        )
        .unwrap();
        let theirs = list(text, &file, dir.path()).unwrap();
        assert_eq!(theirs["odd"]["sessions"], json!({ "a": ["account"] }));
        assert_eq!(theirs["folders"][0].get("account"), None);
        assert_eq!(theirs["ownDefaults"]["accounts"][0]["name"], "Work");
        assert!(!theirs.to_string().contains("Planted"), "{theirs}");
    }

    #[test]
    fn a_folder_keeps_its_accounts_and_a_session_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config-ade.toml");
        std::fs::write(&file, "[[folders]]\nname = \"payments\"\nopen = true\n").unwrap();
        let call = |op: &str, data: Value| answer(&file, dir.path(), op, &data).unwrap();
        let save = |data: Value| call("folderSave", data)["folders"][0]["account"].clone();
        let both = json!({ "claude": "Work", "codex": "Lab" });
        assert_eq!(
            save(json!({ "was": "payments", "name": "payments", "account": both })),
            both
        );
        assert_eq!(
            save(json!({ "was": "payments", "name": "money" })),
            both,
            "not sent, it stays"
        );
        assert_eq!(
            save(
                json!({ "was": "money", "name": "money", "account": { "claude": null, "codex": null } })
            ),
            Value::Null
        );
        assert!(!std::fs::read_to_string(&file).unwrap().contains("account"));
        call("folderRemove", json!({ "name": "money" }));
        assert_eq!(
            save(json!({ "name": "money", "account": both })),
            both,
            "the Undo of a delete"
        );
        let row = json!({ "name": "api", "run": "claude", "account": "Work" });
        let v = call("sessionSave", json!({ "session": row }));
        assert_eq!(v["sessions"][0]["account"], "Work");
        let row = json!({ "name": "api", "run": "claude" });
        let v = call("sessionSave", json!({ "was": "api", "session": row }));
        assert_eq!(v["sessions"][0].get("account"), None, "the usual one");
    }

    /// Two windows, each with the list it read before the other saved: neither takes out what the other set.
    #[test]
    fn two_windows_that_save_a_folders_accounts_keep_both() {
        // Written by hand either way, with an agent this app has no accounts for.
        for theirs in [
            "account = { aider = \"Own\" }\n",
            "[folders.account]\naider = \"Own\"\n",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("config-ade.toml");
            std::fs::write(&file, format!("[[folders]]\nname = \"payments\"\n{theirs}")).unwrap();
            let save = |account: Value| {
                let data = json!({ "was": "payments", "name": "payments", "account": account });
                answer(&file, dir.path(), "folderSave", &data).unwrap();
                let text = std::fs::read_to_string(&file).unwrap();
                let doc: DocumentMut = text.parse().unwrap();
                let picks = doc["folders"][0]["account"].as_table_like().unwrap();
                let mut all: Vec<String> = picks
                    .iter()
                    .map(|(agent, name)| format!("{agent} {}", name.as_str().unwrap()))
                    .collect();
                all.sort();
                all.join(", ")
            };
            save(json!({ "claude": "Work" }));
            assert_eq!(
                save(json!({ "codex": "Lab" })),
                "aider Own, claude Work, codex Lab"
            );
            assert_eq!(save(json!({ "claude": null })), "aider Own, codex Lab");
        }
    }

    /// Audit 2026-12-17 B9: the cases of the desktop's `spawn.test.ts`, so the two copies agree.
    #[test]
    fn a_worktrees_folder_is_new_sessions() {
        let d = |top: &str, b: &str, at: Option<&str>, home: &str| worktree_dir(top, b, at, home);
        assert_eq!(
            d("C:/p/shop", "fix/login", None, ""),
            "C:/p/shop-worktrees/fix-login",
            "forward slashes"
        );
        assert_eq!(
            d("C:\\p\\shop\\", "x", None, ""),
            "C:\\p\\shop-worktrees\\x",
            "backslashes"
        );
        assert_eq!(
            d("/home/me/api", "main", None, ""),
            "/home/me/api-worktrees/main",
            "posix"
        );
        assert_eq!(
            d("C:/p/shop", "fix/a", Some("{repo}-wt"), ""),
            "C:/p/shop-wt/fix-a",
            "{{repo}}"
        );
        assert_eq!(
            d("C:/p/shop", "x", Some("~/wt/"), "C:\\Users\\me\\"),
            "C:\\Users\\me/wt/x",
            "~ is the home folder"
        );
        assert_eq!(
            d("C:\\p\\shop", "x", Some("D:\\wt"), ""),
            "D:\\wt\\x",
            "a drive, backslashes"
        );
        assert_eq!(
            d("C:/p/shop", "x", Some(" "), ""),
            "C:/p/shop-worktrees/x",
            "blank: the default"
        );
        assert_eq!(
            d("C:/p/shop", "a-/b é", None, ""),
            "C:/p/shop-worktrees/a--b",
            "a run of others is one -, the ends trimmed"
        );
        assert_eq!(
            d("C:/p/shop", "//", None, ""),
            "C:/p/shop-worktrees/branch",
            "nothing left: branch"
        );
    }

    fn call(file: &Path, ws: &Path, op: &str, data: Value) -> Result<Value, String> {
        answer(file, ws, op, &data)
    }
    /// A session's row without its id, which is random.
    fn no_id(row: &Value) -> Value {
        let mut row = row.clone();
        if let Some(o) = row.as_object_mut() {
            o.remove("id");
        }
        row
    }
    fn ids(v: &Value) -> Vec<String> {
        v["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_str().unwrap().to_owned())
            .collect()
    }
    fn made(id: &str, prefix: &str) -> bool {
        id.strip_prefix(prefix).is_some_and(|r| {
            r.len() == 8 && r.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'))
        })
    }
    fn names(v: &Value, key: &str) -> Vec<String> {
        v[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["name"].as_str().unwrap().to_owned())
            .collect()
    }

    /// A sandbox with a folder `payments` and a session `a` in it.
    fn lined() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join("config-ade.toml"), dir.path().join("ws"));
        call(&file, &ws, "folderSave", json!({ "name": "payments" })).unwrap();
        let a = json!({ "session": { "name": "a", "folder": "payments" } });
        call(&file, &ws, "sessionSave", a).unwrap();
        (dir, file, ws)
    }
    fn row<'a>(v: &'a Value, key: &str, name: &str) -> &'a Value {
        let rows = v[key].as_array().unwrap();
        rows.iter().find(|r| r["name"] == name).unwrap()
    }

    #[test]
    fn line_save_writes_clears_and_refuses_past_120() {
        let (_dir, file, ws) = lined();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        let id = row(&v, "sessions", "a")["id"].clone();
        let save = |d: Value| call(&file, &ws, "lineSave", d);
        save(json!({ "folder": "payments", "text": " Cards\nand\u{202E} refunds " })).unwrap();
        let v = save(json!({ "session": id, "text": "Rework refunds" })).unwrap();
        assert_eq!(
            row(&v, "folders", "payments")["description"],
            "Cards and refunds"
        );
        assert_eq!(row(&v, "sessions", "a")["line"], "Rework refunds");
        let before = std::fs::read_to_string(&file).unwrap();
        assert!(
            before.contains("[layout.lines]") && !before.contains("[layout]\n"),
            "{before}"
        );
        let refused = save(json!({ "session": id, "text": "é".repeat(140) })).unwrap_err();
        assert!(
            refused.ends_with("A line is 120 characters at most, this one has 140"),
            "{refused}"
        );
        assert!(save(json!({ "session": "s-none", "text": "x" })).is_err());
        assert!(
            save(json!({ "text": "x" }))
                .unwrap_err()
                .contains("one of them")
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        // A line of a session that is gone goes at the next save.
        std::fs::write(
            &file,
            before.replace("[layout.lines]\n", "[layout.lines]\ns-gone = \"old\"\n"),
        )
        .unwrap();
        save(json!({ "session": id, "text": "é".repeat(120) })).unwrap();
        assert!(!std::fs::read_to_string(&file).unwrap().contains("s-gone"));
        save(json!({ "session": id, "text": "" })).unwrap();
        let v = save(json!({ "folder": "payments", "text": " " })).unwrap();
        assert!(row(&v, "folders", "payments").get("description").is_none());
        assert!(row(&v, "sessions", "a").get("line").is_none());
        assert!(!std::fs::read_to_string(&file).unwrap().contains("layout"));
    }

    #[test]
    fn a_folders_description_stays_through_a_rename_a_move_and_a_pin() {
        let (_dir, file, ws) = lined();
        let save = json!({ "folder": "payments", "text": "Cards" });
        call(&file, &ws, "lineSave", save).unwrap();
        call(
            &file,
            &ws,
            "folderSave",
            json!({ "was": "payments", "name": "pay" }),
        )
        .unwrap();
        call(
            &file,
            &ws,
            "folderMove",
            json!({ "name": "pay", "before": null }),
        )
        .unwrap();
        let v = call(
            &file,
            &ws,
            "folderPin",
            json!({ "name": "pay", "pinned": true }),
        )
        .unwrap();
        assert_eq!(row(&v, "folders", "pay")["description"], "Cards");
    }

    #[test]
    fn a_removed_folders_description_comes_back_with_undo_even_a_long_one() {
        let (_dir, file, ws) = lined();
        // Written by hand: past the 120 `lineSave` takes, within the 300 listed.
        let long = "é".repeat(300);
        let text = std::fs::read_to_string(&file).unwrap();
        let named = "name = \"payments\"\n";
        std::fs::write(
            &file,
            text.replacen(named, &format!("{named}description = \"{long}\"\n"), 1),
        )
        .unwrap();
        let v = call(&file, &ws, "folderRemove", json!({ "name": "payments" })).unwrap();
        assert!(!v.to_string().contains('é'));
        let v = call(
            &file,
            &ws,
            "folderSave",
            json!({ "name": "payments", "description": long }),
        )
        .unwrap();
        assert_eq!(row(&v, "folders", "payments")["description"], long);
        // A rename neither writes nor loses one.
        let v = call(
            &file,
            &ws,
            "folderSave",
            json!({ "was": "payments", "name": "pay", "description": "no" }),
        )
        .unwrap();
        assert_eq!(row(&v, "folders", "pay")["description"], long);
    }

    #[test]
    fn a_removed_sessions_line_goes_and_comes_back_with_undo() {
        let (_dir, file, ws) = lined();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        let id = row(&v, "sessions", "a")["id"].clone();
        let v = call(
            &file,
            &ws,
            "lineSave",
            json!({ "session": id, "text": "Mine" }),
        )
        .unwrap();
        let listed = row(&v, "sessions", "a").clone();
        // An edit without a `line`, or with another, leaves the one there is.
        for session in [json!({ "name": "a" }), json!({ "name": "a", "line": "no" })] {
            let v = call(
                &file,
                &ws,
                "sessionSave",
                json!({ "was": "a", "session": session }),
            )
            .unwrap();
            assert_eq!(row(&v, "sessions", "a")["line"], "Mine");
        }
        call(&file, &ws, "sessionRemove", json!({ "name": "a" })).unwrap();
        assert!(!std::fs::read_to_string(&file).unwrap().contains("Mine"));
        let v = call(&file, &ws, "sessionSave", json!({ "session": listed })).unwrap();
        assert_eq!(row(&v, "sessions", "a")["line"], "Mine");
        assert_eq!(row(&v, "sessions", "a")["id"], id);
        // A new row with no id gets one for its line.
        let v = call(
            &file,
            &ws,
            "sessionSave",
            json!({ "session": { "name": "b", "line": "Other" } }),
        )
        .unwrap();
        assert_eq!(row(&v, "sessions", "b")["line"], "Other");
    }

    #[test]
    fn a_repositorys_description_is_listed_and_not_changed() {
        let (dir, file, _) = lined();
        std::fs::create_dir_all(dir.path().join(".orrery")).unwrap();
        ade::trust_in_process(dir.path());
        std::fs::write(
            ade::workspace_path(dir.path()),
            "[[folders]]\nname = \"repo\"\ndescription = \"Theirs\\u200B\"\n",
        )
        .unwrap();
        let v = call(&file, dir.path(), "sessions", Value::Null).unwrap();
        assert_eq!(row(&v, "folders", "repo")["description"], "Theirs");
        let why = call(
            &file,
            dir.path(),
            "lineSave",
            json!({ "folder": "repo", "text": "x" }),
        )
        .unwrap_err();
        assert!(
            why.starts_with("this folder is set by the repository: edit "),
            "{why}"
        );
    }

    #[test]
    fn a_repositorys_session_gets_no_line_of_yours() {
        let (dir, file, _) = lined();
        std::fs::create_dir_all(dir.path().join(".orrery")).unwrap();
        ade::trust_in_process(dir.path());
        std::fs::write(
            ade::workspace_path(dir.path()),
            "[[sessions]]\nname = \"w\"\n[layout.lines]\ns-w = \"Theirs\"\n",
        )
        .unwrap();
        let v = call(&file, dir.path(), "sessions", Value::Null).unwrap();
        let id = row(&v, "sessions", "w")["id"].as_str().unwrap().to_owned();
        let mut text = std::fs::read_to_string(&file).unwrap();
        text.push_str(&format!("\n[layout.lines]\n{id} = \"Mine\"\n"));
        std::fs::write(&file, text).unwrap();
        let v = call(&file, dir.path(), "sessions", Value::Null).unwrap();
        assert!(row(&v, "sessions", "w").get("line").is_none());
        let why = call(
            &file,
            dir.path(),
            "lineSave",
            json!({ "session": id, "text": "x" }),
        )
        .unwrap_err();
        assert!(
            why.starts_with("this session is set by the repository"),
            "{why}"
        );
    }

    #[test]
    fn a_line_in_a_broken_file_is_refused() {
        let (_dir, file, ws) = lined();
        std::fs::write(&file, "[[folders]\n").unwrap();
        assert!(
            call(
                &file,
                &ws,
                "lineSave",
                json!({ "folder": "payments", "text": "x" })
            )
            .is_err()
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "[[folders]\n");
    }

    #[test]
    fn tabs_are_saved_whole_read_back_and_a_gone_session_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join("config-ade.toml"), dir.path().join("ws"));
        call(
            &file,
            &ws,
            "sessionSave",
            json!({ "session": { "name": "a" } }),
        )
        .unwrap();
        call(
            &file,
            &ws,
            "sessionSave",
            json!({ "session": { "name": "b" } }),
        )
        .unwrap();
        let list = json!([
            { "name": "g", "split": "column", "panes": ["a", "b"], "shown": true },
            { "file": "C:/x/r.ts", "from": "a" },
        ]);
        let v = tabs(&file, &ws, "tabsSave", &json!({ "tabs": list })).unwrap();
        assert_eq!(v["tabs"], list);
        assert!(std::fs::read_to_string(&file).unwrap().contains("[[tabs]]"));
        call(&file, &ws, "sessionRemove", json!({ "name": "b" })).unwrap();
        let v = tabs(&file, &ws, "tabs", &Value::Null).unwrap();
        assert_eq!(v["tabs"][0]["panes"], json!(["a"]));
        assert!(v["dropped"][0].as_str().unwrap().contains("`b`"));
        // A web pane is its address (decision 0178): kept though it names no session, twice if written twice.
        let web = json!([{ "split": "row", "panes": ["a", "http://localhost:3000/", "http://localhost:3000/"] }]);
        tabs(&file, &ws, "tabsSave", &json!({ "tabs": web })).unwrap();
        let v = tabs(&file, &ws, "tabs", &Value::Null).unwrap();
        assert_eq!(
            (&v["tabs"], v["dropped"].as_array().map(Vec::len)),
            (&web, Some(0))
        );
        tabs(&file, &ws, "tabsSave", &json!({ "tabs": list })).unwrap();
        let four = json!({ "tabs": [{ "panes": ["a", "b", "c", "d"] }] });
        assert!(
            tabs(&file, &ws, "tabsSave", &four)
                .unwrap_err()
                .contains("3 at most"),
            "refused, nothing written"
        );
        assert_eq!(
            tabs(&file, &ws, "tabs", &Value::Null).unwrap()["tabs"][0]["name"],
            "g"
        );
        tabs(&file, &ws, "tabsSave", &json!({ "tabs": [] })).unwrap();
        assert!(!std::fs::read_to_string(&file).unwrap().contains("[[tabs]]"));
    }

    #[test]
    fn extension_panes_and_their_items_are_saved_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join("config-ade.toml"), dir.path().join("ws"));
        call(
            &file,
            &ws,
            "sessionSave",
            json!({ "session": { "name": "shop" } }),
        )
        .unwrap();
        let list = json!([{
            "panes": ["shop", "files:editor", "browser:page https://example.com/a b"],
            "items": { "files:editor": ["src/a.ts", "src/b.ts"] },
            "item": { "files:editor": "src/b.ts" },
        }]);
        let v = tabs(&file, &ws, "tabsSave", &json!({ "tabs": list })).unwrap();
        assert_eq!(v["tabs"], list);
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("[tabs.items]")
        );
        assert_eq!(
            tabs(&file, &ws, "tabs", &Value::Null).unwrap()["tabs"],
            list
        );
        // Without items, none is written.
        tabs(
            &file,
            &ws,
            "tabsSave",
            &json!({ "tabs": [{ "panes": ["shop"] }] }),
        )
        .unwrap();
        assert!(!std::fs::read_to_string(&file).unwrap().contains("items"));
    }

    /// Audit A8: a folder's trust read and granted as `orrery trust grant` records it, in a sandboxed home.
    #[test]
    fn trust_is_read_and_granted_for_a_folder_with_a_setup() {
        let (home, plain, setup) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        std::fs::create_dir(setup.path().join(orrery_config::CONFIG_DIR)).unwrap();
        let at = |p: &Path| orrery_config::ConfigPaths::sandboxed(p, home.path());
        assert_eq!(
            trust_at(&at(plain.path()), "state").unwrap()["hasSetup"],
            false,
            "nothing to load: nothing to say"
        );
        let before = trust_at(&at(setup.path()), "state").unwrap();
        assert_eq!(
            (&before["trusted"], &before["hasSetup"]),
            (&json!(false), &json!(true))
        );
        let granted = trust_at(&at(setup.path()), "grant").unwrap();
        assert_eq!(
            (
                &granted["trusted"],
                &granted["hasSetup"],
                &granted["restart"]
            ),
            (&json!(true), &json!(false), &json!(true))
        );
        assert_eq!(
            trust_at(&at(setup.path()), "state").unwrap()["trusted"],
            true,
            "recorded, read again"
        );
        assert!(
            trust_at(&at(setup.path()), "revoke")
                .unwrap_err()
                .contains("state or grant")
        );
        assert!(
            trust(&json!({ "op": "state" }))
                .unwrap_err()
                .contains("needs `folder`")
        );
    }

    /// The node asks about the project a folder is in: a subfolder's answer is its root's.
    #[test]
    fn a_subfolders_trust_is_its_projects() {
        let repo = tempfile::tempdir().unwrap();
        let picked = repo.path().join("pkg/web");
        std::fs::create_dir_all(&picked).unwrap();
        std::fs::create_dir(repo.path().join(".git")).unwrap();
        std::fs::create_dir(repo.path().join(orrery_config::CONFIG_DIR)).unwrap();
        let state = |folder: &Path| {
            trust(&json!({ "op": "state", "folder": folder.display().to_string() })).unwrap()
        };
        assert_eq!(state(&picked), state(repo.path()));
        assert_eq!(state(&picked)["hasSetup"], true);
        // A setup of the subfolder's own is behind the same answer.
        std::fs::remove_dir(repo.path().join(orrery_config::CONFIG_DIR)).unwrap();
        assert_eq!(state(&picked)["hasSetup"], false);
        let own = picked.join(orrery_config::CONFIG_DIR);
        std::fs::create_dir(&own).unwrap();
        std::fs::write(own.join(orrery_config::CONFIG_FILE), "").unwrap();
        assert_eq!(state(&picked)["hasSetup"], true);
    }

    /// Audit A20: a view's tab is saved as its key and read back; audit A18: the worktree mark survives a rename and
    /// goes when its folder changes.
    #[test]
    fn a_view_tab_and_a_worktree_mark_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join("config-ade.toml"), dir.path().join("ws"));
        let list = json!([{ "view": "review:panel", "shown": true }]);
        assert_eq!(
            tabs(&file, &ws, "tabsSave", &json!({ "tabs": list })).unwrap()["tabs"],
            list
        );
        assert_eq!(
            tabs(&file, &ws, "tabs", &Value::Null).unwrap()["tabs"],
            list
        );
        let wt = json!({ "name": "a", "dir": "C:/w/a", "branch": "a", "worktree": true });
        call(&file, &ws, "sessionSave", json!({ "session": wt })).unwrap();
        call(
            &file,
            &ws,
            "sessionSave",
            json!({ "was": "a", "session": { "name": "b", "dir": "C:/w/a", "branch": "a" } }),
        )
        .unwrap();
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("worktree = true"),
            "kept through a rename"
        );
        call(&file, &ws, "sessionSave", json!({ "was": "b", "session": { "name": "b", "dir": "C:/w/elsewhere", "branch": "a" } })).unwrap();
        assert!(
            !std::fs::read_to_string(&file).unwrap().contains("worktree"),
            "another folder is no worktree Orrery made"
        );
    }

    #[test]
    fn sessions_are_added_edited_renamed_moved_and_removed_in_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        std::fs::write(&file, "# mine\n[keys]\nleader = \"ctrl+b\"\n").unwrap();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        assert!(
            v["sessions"].as_array().unwrap().is_empty()
                && v["folders"].as_array().unwrap().is_empty()
        );
        assert!(v["home"].is_string() && v["found"].is_array() && v["shell"].is_null());
        call(&file, &ws, "folderSave", json!({ "name": "payments" })).unwrap();
        call(&file, &ws, "sessionSave", json!({ "session": { "name": "a", "folder": "payments", "dir": "C:/p", "run": "claude" } })).unwrap();
        call(
            &file,
            &ws,
            "sessionSave",
            json!({ "session": { "name": "b" } }),
        )
        .unwrap();
        let v = call(
            &file,
            &ws,
            "sessionSave",
            json!({ "session": { "name": "c" } }),
        )
        .unwrap();
        assert_eq!(names(&v, "sessions"), ["a", "b", "c"]);
        assert_eq!(
            no_id(&v["sessions"][0]),
            json!({ "name": "a", "folder": "payments", "dir": "C:/p", "run": "claude" })
        );
        // A taken name is refused, nothing written.
        let err = call(
            &file,
            &ws,
            "sessionSave",
            json!({ "session": { "name": "b" } }),
        )
        .unwrap_err();
        assert!(err.contains("pick another name"), "{err}");
        assert!(
            call(
                &file,
                &ws,
                "sessionSave",
                json!({ "session": { "name": " " } })
            )
            .unwrap_err()
            .contains("needs a name")
        );
        // A rename keeps its place; an edit replaces what it holds.
        let v = call(
            &file,
            &ws,
            "sessionSave",
            json!({ "was": "a", "session": { "name": "a2", "folder": "payments" } }),
        )
        .unwrap();
        assert_eq!(names(&v, "sessions"), ["a2", "b", "c"]);
        assert!(v["sessions"][0].get("run").is_none());
        assert!(
            call(
                &file,
                &ws,
                "sessionSave",
                json!({ "was": "zz", "session": { "name": "q" } })
            )
            .unwrap_err()
            .contains("gone already")
        );
        // Move: above `before`, into or out of a folder.
        let v = call(
            &file,
            &ws,
            "sessionMove",
            json!({ "name": "c", "folder": "payments", "before": "a2" }),
        )
        .unwrap();
        assert_eq!(names(&v, "sessions"), ["c", "a2", "b"]);
        assert_eq!(v["sessions"][0]["folder"], "payments");
        let v = call(
            &file,
            &ws,
            "sessionMove",
            json!({ "name": "c", "folder": null, "before": null }),
        )
        .unwrap();
        assert_eq!(names(&v, "sessions"), ["a2", "b", "c"]);
        assert_eq!(v["sessions"][2]["folder"], "home", "out of a folder: home");
        assert!(
            call(
                &file,
                &ws,
                "sessionMove",
                json!({ "name": "c", "folder": "nope", "before": null })
            )
            .unwrap_err()
            .contains("no [[folders]]")
        );
        let v = call(&file, &ws, "sessionRemove", json!({ "name": "b" })).unwrap();
        assert_eq!(names(&v, "sessions"), ["a2", "c"]);
        assert!(
            call(&file, &ws, "sessionRemove", json!({ "name": "b" }))
                .unwrap_err()
                .contains("gone already")
        );
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            text.starts_with("# mine\n[keys]\nleader = \"ctrl+b\"\n"),
            "{text}"
        );
        assert!(text.contains("[welcome]\nsessions = true"), "{text}");
        // The file's order is the list's order after a reload too.
        let c = ade::AdeConfig::read(&file).unwrap();
        assert_eq!(
            c.sessions
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["a2", "c"]
        );
    }

    #[test]
    fn folders_rename_into_their_sessions_and_leave_them_when_removed() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        for f in ["x", "y", "z"] {
            call(&file, &ws, "folderSave", json!({ "name": f })).unwrap();
        }
        call(
            &file,
            &ws,
            "sessionSave",
            json!({ "session": { "name": "s", "folder": "x" } }),
        )
        .unwrap();
        assert!(
            call(&file, &ws, "folderSave", json!({ "name": "y" }))
                .unwrap_err()
                .contains("exists already")
        );
        let v = call(
            &file,
            &ws,
            "folderSave",
            json!({ "was": "x", "name": "x2" }),
        )
        .unwrap();
        assert_eq!(names(&v, "folders"), ["x2", "y", "z"]);
        assert_eq!(v["sessions"][0]["folder"], "x2");
        let v = call(
            &file,
            &ws,
            "folderMove",
            json!({ "name": "z", "before": "x2" }),
        )
        .unwrap();
        assert_eq!(names(&v, "folders"), ["z", "x2", "y"]);
        let v = call(
            &file,
            &ws,
            "folderMove",
            json!({ "name": "z", "before": null }),
        )
        .unwrap();
        assert_eq!(names(&v, "folders"), ["x2", "y", "z"]);
        let v = call(&file, &ws, "folderRemove", json!({ "name": "x2" })).unwrap();
        assert_eq!(names(&v, "folders"), ["home", "y", "z"]);
        assert_eq!(names(&v, "sessions"), ["s"], "its sessions stay");
        assert_eq!(v["sessions"][0]["folder"], "home", "it falls to home");
    }

    #[test]
    fn shells_are_saved_made_default_renamed_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        let v = call(
            &file,
            &ws,
            "shellSave",
            json!({ "shell": { "name": "pwsh", "command": "pwsh.exe", "args": ["-NoLogo"] } }),
        )
        .unwrap();
        assert_eq!(
            v["shells"],
            json!([{ "name": "pwsh", "command": "pwsh.exe", "args": ["-NoLogo"] }])
        );
        assert!(
            v["found"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["name"] != "pwsh"),
            "configured: not found again"
        );
        assert!(
            call(
                &file,
                &ws,
                "shellSave",
                json!({ "shell": { "name": "x", "command": "" } })
            )
            .unwrap_err()
            .contains("needs a name and a command")
        );
        call(
            &file,
            &ws,
            "sessionSave",
            json!({ "session": { "name": "s", "shell": "pwsh" } }),
        )
        .unwrap();
        let v = call(&file, &ws, "shellDefault", json!({ "name": "pwsh" })).unwrap();
        assert_eq!(v["shell"], "pwsh");
        assert!(
            call(&file, &ws, "shellDefault", json!({ "name": "nope" }))
                .unwrap_err()
                .contains("names no [[shells]]")
        );
        let v = call(
            &file,
            &ws,
            "shellSave",
            json!({ "was": "pwsh", "shell": { "name": "ps7", "command": "pwsh.exe" } }),
        )
        .unwrap();
        assert_eq!(
            (v["shell"].as_str(), v["sessions"][0]["shell"].as_str()),
            (Some("ps7"), Some("ps7"))
        );
        assert_eq!(v["shells"][0]["args"], json!([]));
        let v = call(&file, &ws, "shellRemove", json!({ "name": "ps7" })).unwrap();
        assert!(v["shell"].is_null() && v["shells"].as_array().unwrap().is_empty());
        assert!(
            v["sessions"][0].get("shell").is_none(),
            "its sessions take the default"
        );
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("[terminal]"), "{text}");
        call(
            &file,
            &ws,
            "shellSave",
            json!({ "shell": { "name": "a", "command": "a" } }),
        )
        .unwrap();
        call(&file, &ws, "shellDefault", json!({ "name": "a" })).unwrap();
        assert!(
            call(&file, &ws, "shellDefault", json!({ "name": null })).unwrap()["shell"].is_null()
        );
        assert!(
            call(&file, &ws, "fly", json!({}))
                .unwrap_err()
                .contains("not a sessions call")
        );
    }

    #[test]
    fn new_session_defaults_are_answered_written_cleared_and_checked() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        assert_eq!(
            call(&file, &ws, "sessions", Value::Null).unwrap()["defaults"],
            json!({}),
            "unset: nothing"
        );
        let v = call(
            &file,
            &ws,
            "newSessionDefaults",
            json!({ "run": "claude", "branch": "agent/{name}" }),
        )
        .unwrap();
        assert_eq!(
            v["defaults"],
            json!({ "run": "claude", "branch": "agent/{name}" })
        );
        let v = call(
            &file,
            &ws,
            "newSessionDefaults",
            json!({ "worktrees": "~/wt", "run": null }),
        )
        .unwrap();
        assert_eq!(
            v["defaults"],
            json!({ "branch": "agent/{name}", "worktrees": "~/wt" }),
            "left out stays, null clears"
        );
        let err = call(
            &file,
            &ws,
            "newSessionDefaults",
            json!({ "worktrees": "wt" }),
        )
        .unwrap_err();
        assert!(err.contains("not a whole path"), "{err}");
        let err = call(&file, &ws, "newSessionDefaults", json!({ "branch": "a b" })).unwrap_err();
        assert!(err.contains("[new-session] branch"), "{err}");
        assert_eq!(
            ade::AdeConfig::read(&file)
                .unwrap()
                .new_session
                .worktrees
                .as_deref(),
            Some("~/wt"),
            "refused: nothing written"
        );
        // The file alone gives the same answer: what the call wrote is what a hand-written file holds.
        let by_hand = dir.path().join("hand.toml");
        std::fs::write(
            &by_hand,
            "[new-session]
branch = \"agent/{name}\"
worktrees = \"~/wt\"
",
        )
        .unwrap();
        assert_eq!(
            call(&by_hand, &ws, "sessions", Value::Null).unwrap()["defaults"],
            v["defaults"]
        );
        let v = call(
            &file,
            &ws,
            "newSessionDefaults",
            json!({ "branch": "", "worktrees": null }),
        )
        .unwrap();
        assert_eq!(v["defaults"], json!({}));
        assert!(
            !std::fs::read_to_string(&file)
                .unwrap()
                .contains("new-session"),
            "the empty table goes"
        );
    }

    #[test]
    fn projects_and_agents_are_imported_once() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        std::fs::write(
            &file,
            "# mine\n[[projects]]\nname = \"shop\"\npath = \"/p/shop\"\n\n\
             [[agents]]\nname = \"fix\"\nproject = \"shop\"\nlauncher = \"claude\"\nfolder = \"/w/fix\"\nbranch = \"feat/x\"\nsession = \"s1\"\n\n\
             [[agents]]\nname = \"loose\"\nproject = \"gone\"\nlauncher = \"codex\"\nfolder = \"/w/l\"\n",
        )
        .unwrap();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(names(&v, "folders"), ["home", "shop"]);
        assert_eq!(
            [no_id(&v["sessions"][0]), no_id(&v["sessions"][1])],
            [
                json!({ "name": "fix", "folder": "shop", "dir": "/w/fix", "branch": "feat/x", "run": "claude", "session": "s1" }),
                json!({ "name": "loose", "folder": "home", "dir": "/w/l", "run": "codex" }),
            ]
        );
        let c = ade::AdeConfig::read(&file).unwrap();
        assert_eq!(
            (c.projects.len(), c.agents.len(), c.welcome.sessions),
            (1, 2, Some(true)),
            "the terminal ADE's lists stay"
        );
        // Everything removed: never imported again.
        for s in ["fix", "loose"] {
            call(&file, &ws, "sessionRemove", json!({ "name": s })).unwrap();
        }
        call(&file, &ws, "folderRemove", json!({ "name": "shop" })).unwrap();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        assert!(
            v["sessions"].as_array().unwrap().is_empty() && names(&v, "folders") == ["home"],
            "home stays, nothing else"
        );
        // A file with nothing to import is not written.
        let empty = dir.path().join("empty.toml");
        call(&empty, &ws, "sessions", Value::Null).unwrap();
        assert!(!empty.exists());
    }

    #[test]
    fn a_loose_session_goes_to_home_once_and_keeps_the_files_comments() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        std::fs::write(&file, "# mine\n[[folders]]\nname = \"a\"\n[[sessions]]\nname = \"x\"\n[[sessions]]\nname = \"y\"\nfolder = \"a\"\n[[sessions]]\nname = \"z\"\n").unwrap();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(names(&v, "folders"), ["home", "a"], "home first");
        let of: Vec<&str> = v["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["folder"].as_str().unwrap())
            .collect();
        assert_eq!(of, ["home", "a", "home"]);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("# mine\n"), "{text}");
        // Idempotent: a second answer writes nothing.
        call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        // A home that is there is reused, never added twice.
        call(
            &file,
            &ws,
            "sessionSave",
            json!({ "session": { "name": "w" } }),
        )
        .unwrap();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(names(&v, "folders"), ["home", "a"]);
        assert_eq!(v["sessions"][3]["folder"], "home");
    }

    #[test]
    fn a_file_that_does_not_read_lists_the_copy_and_every_change_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        // The copy's loose session needs mending: it is, in the answer only.
        std::fs::write(&file, "[[folders]]\nname = \"a\"\nopen = true\n[[sessions]]\nname = \"x\"\n[[tabs]]\npanes = [\"x\"]\n").unwrap();
        ade::keep(&file).unwrap();
        let copy = dir.path().join("config-ade.last-good.toml");
        let kept = std::fs::read_to_string(&copy).unwrap();
        let old: Result<Value, String> = Ok(json!({ "found": true }));
        for bad in [
            "[[sessions]\n",
            "",
            // These are TOML: the change asked for could make them hold again, over the person's edit.
            "[[tabs]]\npanes = [\"a\", \"b\", \"c\", \"d\"]\n",
            "[[sessions]]\nname = \"z\"\nfolder = \"nope\"\n",
        ] {
            std::fs::write(&file, bad).unwrap();
            let v = call(&file, &ws, "sessions", Value::Null).unwrap();
            assert_eq!(names(&v, "sessions"), ["x"], "{bad:?}");
            assert_eq!(v["sessions"][0]["folder"], "home");
            let v = tabs(&file, &ws, "tabs", &Value::Null).unwrap();
            assert_eq!(v["tabs"][0]["panes"], json!(["x"]));
            let rows = sources(&file, &old, &old, 0).unwrap();
            assert_eq!(rows[0]["ask"], false, "the answer could not be kept");
            for err in [
                tabs(&file, &ws, "tabsSave", &json!({ "tabs": [] })).unwrap_err(),
                call(&file, &ws, "folderSave", json!({ "name": "b" })).unwrap_err(),
                migrate(
                    &file,
                    &ws,
                    &json!({ "found": true }),
                    &HashSet::new(),
                    &Value::Null,
                )
                .unwrap_err(),
                worktree_path_in(&file, &ws, "C:/p/shop", "fix").unwrap_err(),
            ] {
                assert!(
                    err.contains("nothing is saved") && err.contains("Use that setup"),
                    "{err}"
                );
            }
            assert_eq!(std::fs::read_to_string(&file).unwrap(), bad);
            assert_eq!(std::fs::read_to_string(&copy).unwrap(), kept);
        }
    }

    #[test]
    fn a_workspace_file_that_does_not_read_leaves_the_persons_list_and_its_saves() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        std::fs::create_dir_all(ws.join(".orrery")).unwrap();
        ade::trust_in_process(&ws);
        std::fs::write(ade::workspace_path(&ws), "[[sessions]\n").unwrap();
        let v = call(
            &file,
            &ws,
            "sessionSave",
            json!({ "session": { "name": "a" } }),
        )
        .unwrap();
        assert_eq!(names(&v, "sessions"), ["a"]);
    }

    #[test]
    fn a_refused_call_writes_nothing_not_even_the_mending_and_shells_are_looked_for_once() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        let text = "# mine\n[[sessions]]\nname = \"x\"\n";
        std::fs::write(&file, text).unwrap();
        // One pass, one write: the mending (x to home) and the change land together or not at all.
        assert!(call(&file, &ws, "sessionRemove", json!({ "name": "nope" })).is_err());
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            text,
            "nothing written"
        );
        assert!(
            std::ptr::eq(found(), found()),
            "the PATH is walked once per process"
        );
    }

    #[test]
    fn folders_open_and_shown_round_trip_and_survive_a_rename() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        for f in ["a", "b"] {
            call(&file, &ws, "folderSave", json!({ "name": f })).unwrap();
        }
        let v = call(
            &file,
            &ws,
            "folderOpen",
            json!({ "name": "a", "open": false }),
        )
        .unwrap();
        assert_eq!(
            v["folders"],
            json!([{ "name": "a" }, { "name": "b", "open": true }]),
            "a new folder is open; closed: no key"
        );
        // The last open one closed stays closed: the next call does not open the first again.
        call(
            &file,
            &ws,
            "folderOpen",
            json!({ "name": "b", "open": false }),
        )
        .unwrap();
        let v = call(&file, &ws, "folderSave", json!({ "name": "d" })).unwrap();
        assert_eq!(
            v["folders"][0],
            json!({ "name": "a" }),
            "closed stays closed"
        );
        assert_eq!(v["folders"][1], json!({ "name": "b" }));
        call(&file, &ws, "folderRemove", json!({ "name": "d" })).unwrap();
        call(
            &file,
            &ws,
            "folderOpen",
            json!({ "name": "b", "open": true }),
        )
        .unwrap();
        assert!(
            call(
                &file,
                &ws,
                "folderOpen",
                json!({ "name": "zz", "open": true })
            )
            .unwrap_err()
            .contains("gone already")
        );
        tabs(
            &file,
            &ws,
            "tabsSave",
            &json!({ "tabs": [], "folder": "a" }),
        )
        .unwrap();
        let v = call(&file, &ws, "folderSave", json!({ "was": "a", "name": "c" })).unwrap();
        assert_eq!(
            v["folders"][0],
            json!({ "name": "c", "shown": true }),
            "rename keeps the other keys"
        );
        let v = call(
            &file,
            &ws,
            "folderOpen",
            json!({ "name": "c", "open": true }),
        )
        .unwrap();
        assert_eq!(
            v["folders"][0],
            json!({ "name": "c", "open": true, "shown": true })
        );
        // The file alone says the same.
        let by_hand = dir.path().join("hand.toml");
        std::fs::write(&by_hand, "[[folders]]\nname = \"c\"\nopen = true\nshown = true\n[[folders]]\nname = \"b\"\nopen = true\n").unwrap();
        assert_eq!(
            call(&by_hand, &ws, "sessions", Value::Null).unwrap()["folders"],
            v["folders"]
        );
    }

    #[test]
    fn tabs_name_a_folder_and_each_folder_has_a_tab_in_front() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        call(&file, &ws, "folderSave", json!({ "name": "a" })).unwrap();
        call(&file, &ws, "folderSave", json!({ "name": "b" })).unwrap();
        for n in ["s1", "s2"] {
            call(
                &file,
                &ws,
                "sessionSave",
                json!({ "session": { "name": n, "folder": if n == "s1" { "a" } else { "b" } } }),
            )
            .unwrap();
        }
        let list = json!([
            { "panes": ["s1"], "shown": true, "folder": "a" },
            { "panes": ["s2"], "shown": true, "folder": "b" },
        ]);
        let v = tabs(
            &file,
            &ws,
            "tabsSave",
            &json!({ "tabs": list, "folder": "b" }),
        )
        .unwrap();
        assert_eq!(v["tabs"], list, "two shown tabs, one per folder");
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(
            v["folders"],
            json!([{ "name": "a", "open": true }, { "name": "b", "open": true, "shown": true }])
        );
        let v = tabs(
            &file,
            &ws,
            "tabsSave",
            &json!({ "tabs": list, "folder": null }),
        )
        .unwrap();
        assert_eq!(v["tabs"], list);
        assert!(
            call(&file, &ws, "sessions", Value::Null).unwrap()["folders"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f.get("shown").is_none())
        );
        assert!(
            tabs(
                &file,
                &ws,
                "tabsSave",
                &json!({ "tabs": [], "folder": "nope" })
            )
            .unwrap_err()
            .contains("no [[folders]]")
        );
    }

    #[test]
    fn a_file_from_before_the_open_flag_opens_the_folders_its_tabs_use_once() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        let mut text = String::new();
        for i in 0..25 {
            text += &format!(
                "[[folders]]\nname = \"f{i}\"\n[[sessions]]\nname = \"s{i}\"\nfolder = \"f{i}\"\n"
            );
        }
        text += "[[tabs]]\npanes = [\"s3\"]\n[[tabs]]\npanes = [\"s7\"]\nshown = true\n";
        std::fs::write(&file, &text).unwrap();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        let open: Vec<&str> = v["folders"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["open"] == true)
            .map(|f| f["name"].as_str().unwrap())
            .collect();
        assert_eq!(open, ["f3", "f7"]);
        let shown: Vec<&str> = v["folders"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["shown"] == true)
            .map(|f| f["name"].as_str().unwrap())
            .collect();
        assert_eq!(shown, ["f7"]);
        let after = std::fs::read_to_string(&file).unwrap();
        call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), after, "idempotent");
    }
    #[test]
    fn an_import_with_no_project_lands_in_home_and_the_preview_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        let mut found = old_ade(dir.path());
        found["old"]["agents"].as_array_mut().unwrap().push(json!({ "name": "free", "project": "gone", "launcher": "claude", "folder": dir.path().join("wt9").display().to_string() }));
        let launchers: HashSet<String> = ["claude".to_owned(), "codex".to_owned()].into();
        let p = preview(&file, &found, &launchers).unwrap();
        let home = p["folders"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(
            (home["name"].as_str(), home["exists"].as_bool()),
            (Some("home"), Some(false))
        );
        assert_eq!(home["sessions"][0]["folder"], "home");
        let v = migrate(
            &file,
            &ws,
            &found,
            &launchers,
            &json!({ "pick": [home["sessions"][0]["id"]], "folders": [] }),
        )
        .unwrap();
        assert_eq!(names(&v, "folders"), ["home"]);
        assert_eq!(v["sessions"][0]["folder"], "home");
        assert_eq!(v["imported"]["folders"], 1);
    }

    /// `orrery ade import --check --json` over an old database of 2 projects and 3 worktrees, one whose folder is gone
    /// (the harness leaves it in `skipped`), one run by an agent no launcher here opens.
    fn old_ade(live: &Path) -> Value {
        let d = |s: &str| live.join(s).display().to_string();
        json!({
            "found": true, "file": "C:/old/orrery.db", "projects": 2, "agents": 4, "imported": { "projects": 2, "agents": 3 },
            "skipped": [{ "name": "lost", "why": "its folder C:/gone is gone" }],
            "old": {
                "projects": [{ "name": "shop", "path": d("shop") }, { "name": "infra", "path": d("infra") }],
                "agents": [
                    { "name": "fix", "project": "shop", "launcher": "claude", "folder": d("wt1"), "branch": "agent/fix", "session": "s-1" },
                    { "name": "fix", "project": "shop", "launcher": "codex", "folder": d("wt2") },
                    { "name": "odd", "project": "infra", "launcher": "mytool", "folder": d("wt3"), "session": "s-3" },
                ],
                "skipped": [{ "name": "lost", "why": "its folder C:/gone is gone" }],
            },
        })
    }

    #[test]
    fn the_old_ade_becomes_folders_and_sessions_and_a_second_run_adds_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        let found = old_ade(dir.path());
        let launchers: HashSet<String> = ["claude".to_owned(), "codex".to_owned()].into();
        // A folder of that name, and a session named `fix`, are there already.
        call(&file, &ws, "folderSave", json!({ "name": "shop" })).unwrap();
        call(
            &file,
            &ws,
            "sessionSave",
            json!({ "session": { "name": "fix" } }),
        )
        .unwrap();
        let p = preview(&file, &found, &launchers).unwrap();
        assert_eq!(
            (p["projects"].as_u64(), p["worktrees"].as_u64()),
            (Some(2), Some(4))
        );
        assert_eq!(p["agents"], json!(["claude", "codex", "mytool"]));
        assert_eq!(p["folders"][0]["exists"], true, "`shop` is reused");
        let shop = &p["folders"][0]["sessions"];
        assert_eq!(
            (shop[0]["name"].as_str(), shop[1]["name"].as_str()),
            (Some("fix-2"), Some("fix-3")),
            "names made unique"
        );
        assert_eq!(shop[0]["session"], "s-1");
        let odd = &p["folders"][1]["sessions"][0];
        assert_eq!(
            (odd["run"].as_str(), odd["session"].as_str()),
            (Some("mytool"), Some("s-3")),
            "kept: never a shell"
        );
        assert!(odd["note"].as_str().unwrap().contains("install"));
        assert_eq!(p["skipped"][0]["name"], "lost");

        // Everything but codex's: `infra` comes with its session, `shop` is not written twice.
        let pick = json!({ "pick": [shop[0]["id"], odd["id"]], "folders": ["shop", "infra"] });
        let v = migrate(&file, &ws, &found, &launchers, &pick).unwrap();
        assert_eq!(
            v["imported"],
            json!({ "folders": 1, "sessions": 2, "tabs": 0 })
        );
        assert_eq!(names(&v, "folders"), ["home", "shop", "infra"]);
        assert_eq!(names(&v, "sessions"), ["fix", "fix-2", "odd"]);
        let wt1 = dir.path().join("wt1").display().to_string();
        assert_eq!(
            no_id(&v["sessions"][1]),
            json!({ "name": "fix-2", "folder": "shop", "dir": wt1, "branch": "agent/fix", "run": "claude", "session": "s-1" })
        );
        assert_eq!(v["sessions"][2]["folder"], "infra");
        let c = ade::AdeConfig::read(&file).unwrap();
        assert_eq!(c.migration.old_ade, Some(ade::OldAde::Imported));
        assert!(
            c.projects.is_empty() && c.agents.is_empty(),
            "the terminal ADE's lists are not written"
        );

        // A second run: only codex's is new; taking everything adds it alone.
        let p = preview(&file, &found, &launchers).unwrap();
        let ids: Vec<Value> = p["folders"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|f| f["sessions"].as_array().unwrap().clone())
            .map(|s| s["id"].clone())
            .collect();
        assert_eq!(ids.len(), 1);
        assert_eq!(
            p["skipped"].as_array().unwrap().len(),
            3,
            "lost, and the two there already"
        );
        let v = migrate(
            &file,
            &ws,
            &found,
            &launchers,
            &json!({ "pick": ids, "folders": ["shop", "infra"] }),
        )
        .unwrap();
        assert_eq!(
            v["imported"],
            json!({ "folders": 0, "sessions": 1, "tabs": 0 })
        );
        assert_eq!(names(&v, "sessions"), ["fix", "fix-2", "odd", "fix-3"]);
        let v = migrate(
            &file,
            &ws,
            &found,
            &launchers,
            &json!({ "pick": [], "folders": ["shop", "infra"] }),
        )
        .unwrap();
        assert_eq!(
            v["imported"],
            json!({ "folders": 0, "sessions": 0, "tabs": 0 }),
            "never twice"
        );
        // A harness too old to list the rows says what to do.
        assert!(
            preview(&file, &json!({ "found": true }), &launchers)
                .unwrap_err()
                .contains("update Orrery")
        );
    }

    /// No launcher installed at all (the person's machine on 0.30.1): every agent still imports as its agent.
    #[test]
    fn an_agent_with_no_launcher_installed_keeps_its_run() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        let found = old_ade(dir.path());
        let none = HashSet::new();
        let p = preview(&file, &found, &none).unwrap();
        let fix = &p["folders"][0]["sessions"][0];
        assert_eq!(
            (fix["run"].as_str(), fix["session"].as_str()),
            (Some("claude"), Some("s-1"))
        );
        assert!(
            fix["note"]
                .as_str()
                .unwrap()
                .contains("claude is not installed")
        );
        let v = migrate(
            &file,
            &ws,
            &found,
            &none,
            &json!({ "pick": [fix["id"]], "folders": [] }),
        )
        .unwrap();
        assert_eq!(v["sessions"][0]["run"], "claude");
        assert_eq!(v["sessions"][0]["session"], "s-1");
    }

    /// `orrery ade import --source cmux --check --json` over the cmux fixture (orrery-cli-core's
    /// `tests/fixtures/cmux/session-com.cmuxterm.app.json`): 3 workspaces, one split in two, one terminal gone.
    fn cmux(live: &Path) -> Value {
        let d = |s: &str| live.join(s).display().to_string();
        json!({
            "source": "cmux", "state": "found", "found": true, "file": "/Users/me/Library/Application Support/cmux/session-com.cmuxterm.app.json",
            "version": 1, "savedAt": "2026-12-08T10:00:00Z", "savedSecs": 1_796_724_000u64, "projects": 3, "agents": 5,
            "skipped": [{ "name": "old", "why": "its folder /gone is gone" }], "imported": { "projects": 3, "agents": 3 }, "migration": null,
            "old": {
                "projects": [
                    { "name": "payments", "path": d("shop/wt"), "group": "work", "tab": { "split": "row", "panes": ["p1", "p2"] },
                      "layout": { "split": "row", "ratio": 0.6, "first": { "pane": ["p1"], "selected": "p1" }, "second": { "pane": ["p2"] } } },
                    { "name": "shop", "path": d("shop") },
                    { "name": "shop-2", "path": d("infra") },
                ],
                "agents": [
                    { "id": "p1", "name": "api", "project": "payments", "launcher": "claude", "folder": d("shop/wt"), "branch": "feat/retry", "session": "c-1" },
                    { "id": "p2", "name": "codex", "project": "payments", "launcher": "codex", "folder": d("shop/wt"), "branch": "feat/retry" },
                    { "id": "p3", "name": "shell", "project": "shop", "folder": d("shop") },
                    { "id": "p5", "name": "claude", "project": "shop-2", "launcher": "claude", "folder": d("infra"), "session": "c-5" },
                ],
                "skipped": [{ "name": "old", "why": "its folder /gone is gone" }],
            },
            "behind": { "browsers": 1, "hosts": ["github.com"], "previews": 1, "names": ["README"] },
        })
    }

    fn all_ids(p: &Value) -> Vec<Value> {
        p["folders"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|f| f["sessions"].as_array().unwrap().clone())
            .map(|s| s["id"].clone())
            .collect()
    }

    #[test]
    fn cmux_becomes_folders_sessions_and_a_tab_and_a_second_run_lists_only_what_is_new() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        let mut found = cmux(dir.path());
        let launchers: HashSet<String> = ["claude".to_owned()].into();
        let p = preview(&file, &found, &launchers).unwrap();
        assert_eq!(
            (p["source"].as_str(), p["savedAt"].as_str()),
            (Some("cmux"), Some("2026-12-08T10:00:00Z"))
        );
        let pay = &p["folders"][0];
        assert_eq!(
            (
                pay["name"].as_str(),
                pay["group"].as_str(),
                pay["panes"].as_u64()
            ),
            (Some("payments"), Some("work"), Some(2))
        );
        assert_eq!(pay["sessions"][0]["resumes"], true);
        assert_eq!(
            pay["sessions"][1]["resumes"], false,
            "no conversation recorded"
        );
        assert!(
            pay["sessions"][1]["note"]
                .as_str()
                .unwrap()
                .contains("codex is not installed")
        );
        let shell = &p["folders"][1]["sessions"][0];
        assert!(
            shell.get("run").is_none() && shell["resumes"] == false,
            "no agent: a shell"
        );
        assert!(
            p["folders"][1].get("panes").is_none(),
            "a browser pane: no group"
        );
        assert_eq!(p["behind"][0], "1 browser tab (github.com)");
        assert_eq!(p["behind"][1], "1 preview (README)");
        assert_eq!(p["skipped"][0]["name"], "old");

        let ids = all_ids(&p);
        let v = migrate(
            &file,
            &ws,
            &found,
            &launchers,
            &json!({ "source": "cmux", "pick": ids, "folders": [] }),
        )
        .unwrap();
        assert_eq!(
            v["imported"],
            json!({ "folders": 3, "sessions": 4, "tabs": 1 })
        );
        assert_eq!(names(&v, "sessions"), ["api", "codex", "shell", "claude"]);
        let c = ade::AdeConfig::read(&file).unwrap();
        assert_eq!(c.migration.cmux, Some(ade::OldAde::Imported));
        assert_eq!(c.migration.old_ade, None);
        assert_eq!(c.tabs[0].panes, ["api", "codex"]);
        assert_eq!(
            (c.tabs[0].name.as_deref(), c.tabs[0].split),
            (Some("payments"), Some(ade::Split::Row))
        );
        assert_eq!(
            c.sessions[0].session.as_deref(),
            Some("c-1"),
            "Continue resumes it"
        );

        // The file alone gives the same list.
        let (wt, shop, infra) = (
            dir.path().join("shop/wt"),
            dir.path().join("shop"),
            dir.path().join("infra"),
        );
        let by_hand = format!(
            "[[folders]]\nname = \"payments\"\nopen = true\nshown = true\n[[folders]]\nname = \"shop\"\n[[folders]]\nname = \"shop-2\"\n\
             [[sessions]]\nname = \"api\"\nfolder = \"payments\"\ndir = {:?}\nbranch = \"feat/retry\"\nrun = \"claude\"\nsession = \"c-1\"\n\
             [[sessions]]\nname = \"codex\"\nfolder = \"payments\"\ndir = {:?}\nbranch = \"feat/retry\"\nrun = \"codex\"\n\
             [[sessions]]\nname = \"shell\"\nfolder = \"shop\"\ndir = {:?}\n\
             [[sessions]]\nname = \"claude\"\nfolder = \"shop-2\"\ndir = {:?}\nrun = \"claude\"\nsession = \"c-5\"\n\
             [[tabs]]\nname = \"payments\"\nsplit = \"row\"\npanes = [\"api\", \"codex\"]\n\
             [welcome]\nsessions = true\n[migration]\ncmux = \"imported\"\n",
            wt.display().to_string(),
            wt.display().to_string(),
            shop.display().to_string(),
            infra.display().to_string()
        );
        // But for the ids, which the import gives and nobody writes by hand.
        let mut without_ids = c.clone();
        assert!(without_ids.sessions.iter().all(|s| s.id.is_some()));
        without_ids.sessions.iter_mut().for_each(|s| s.id = None);
        assert_eq!(
            ade::AdeConfig::parse(&by_hand, "by hand").unwrap(),
            without_ids
        );

        // A second time: nothing; then a new terminal in an imported workspace, and a new workspace.
        assert!(all_ids(&preview(&file, &found, &launchers).unwrap()).is_empty());
        let docs = dir.path().join("docs").display().to_string();
        found["old"]["projects"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "name": "docs", "path": docs }));
        let agents = found["old"]["agents"].as_array_mut().unwrap();
        agents.push(json!({ "id": "p6", "name": "shell", "project": "shop", "folder": shop.display().to_string() }));
        agents.push(json!({ "id": "p7", "name": "gemini", "project": "docs", "launcher": "gemini", "folder": docs }));
        let p = preview(&file, &found, &launchers).unwrap();
        let ids = all_ids(&p);
        assert_eq!(
            ids,
            [json!("cmux:p6"), json!("cmux:p7")],
            "only what is new"
        );
        assert_eq!(
            (
                p["folders"][0]["exists"].as_bool(),
                p["folders"][0]["sessions"][0]["name"].as_str()
            ),
            (Some(true), Some("shell-2"))
        );
        let v = migrate(
            &file,
            &ws,
            &found,
            &launchers,
            &json!({ "source": "cmux", "pick": ids, "folders": [] }),
        )
        .unwrap();
        assert_eq!(
            v["imported"],
            json!({ "folders": 1, "sessions": 2, "tabs": 0 })
        );
        assert!(
            all_ids(&preview(&file, &found, &launchers).unwrap()).is_empty(),
            "never twice"
        );
    }

    #[test]
    fn the_sources_say_what_each_app_has() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        let found = cmux(dir.path());
        let nothing = Ok(json!({ "found": false, "file": null, "projects": 0, "agents": 0 }));
        let at = 1_796_724_000 + 7200;
        let v = sources(&file, &nothing, &Ok(found.clone()), at).unwrap();
        assert_eq!(
            v[0],
            json!({ "id": "old-ade", "name": "Orrery ADE", "state": "none", "hint": "Not found on this computer", "canImport": false, "why": "Orrery ADE was not found on this computer", "ask": false })
        );
        assert_eq!(
            v[1],
            json!({ "id": "cmux", "name": "cmux", "state": "found", "hint": "3 workspaces, 5 terminals found · last saved 2 h ago", "canImport": true, "ask": true })
        );
        migrate(
            &file,
            &ws,
            &found,
            &HashSet::new(),
            &json!({ "source": "cmux", "pick": ["cmux:p1"], "folders": [] }),
        )
        .unwrap();
        let v = sources(&file, &nothing, &Ok(found.clone()), at).unwrap();
        assert_eq!(
            (
                v[1]["state"].as_str(),
                v[1]["hint"].as_str(),
                v[1]["ask"].as_bool()
            ),
            (
                Some("imported"),
                Some("Imported · 3 new since"),
                Some(false)
            )
        );
        let os = Ok(
            json!({ "source": "cmux", "state": "os", "found": false, "problem": "cmux runs on macOS only" }),
        );
        let v = sources(&file, &nothing, &os, at).unwrap();
        assert_eq!(
            (
                v[1]["state"].as_str(),
                v[1]["hint"].as_str(),
                v[1]["canImport"].as_bool()
            ),
            (Some("os"), Some("macOS only"), Some(false))
        );
        let format = Ok(
            json!({ "source": "cmux", "state": "format", "found": false, "problem": "cmux saved this in a newer format (version 2): update Orrery, then import again\n  /x.json" }),
        );
        let v = sources(&file, &nothing, &format, at).unwrap();
        assert_eq!(
            v[1]["hint"],
            "cmux saved this in a newer format (version 2): update Orrery, then import again"
        );
        assert_eq!(
            sources(&file, &nothing, &Err("no orrery".to_owned()), at).unwrap()[1]["state"],
            "unreadable"
        );
        // Not now: recorded, never asked again.
        ade::set_migration_of(&file, "old-ade", ade::OldAde::Skipped).unwrap();
        assert_eq!(source_of(&json!({})).unwrap(), "old-ade");
        assert!(
            source_of(&json!({ "source": "tmux" }))
                .unwrap_err()
                .contains("old-ade or cmux")
        );
        let err = migrate(
            &file,
            &ws,
            &format.unwrap(),
            &HashSet::new(),
            &json!({ "source": "cmux", "pick": [] }),
        )
        .unwrap_err();
        assert!(err.contains("newer format"), "{err}");
    }

    #[test]
    fn the_workspace_list_wins_and_its_rows_are_refused_with_where_to_edit() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        std::fs::create_dir_all(ws.join(".orrery")).unwrap();
        ade::trust_in_process(&ws);
        std::fs::write(ade::workspace_path(&ws), "[[sessions]]\nname = \"w\"\n").unwrap();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(names(&v, "sessions"), ["w"]);
        assert!(
            call(&file, &ws, "sessionRemove", json!({ "name": "w" }))
                .unwrap_err()
                .contains("workspace")
        );
    }

    /// A sandbox with folders `a` and `b`, both open.
    fn two_folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        for f in ["a", "b"] {
            call(&file, &ws, "folderSave", json!({ "name": f })).unwrap();
        }
        (dir, file, ws)
    }

    #[test]
    fn a_pin_is_written_with_open_and_unpin_leaves_the_folder_open() {
        let (_dir, file, ws) = two_folders();
        call(
            &file,
            &ws,
            "folderOpen",
            json!({ "name": "b", "open": false }),
        )
        .unwrap();
        let pin = |p: Value| call(&file, &ws, "folderPin", json!({ "name": "b", "pinned": p }));
        let v = pin(json!(true)).unwrap();
        assert_eq!(
            v["folders"][1],
            json!({ "name": "b", "open": true, "pinned": true })
        );
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            text.contains("pinned = true") && !text.contains("open = false"),
            "{text}"
        );
        let v = pin(json!(false)).unwrap();
        assert_eq!(v["folders"][1], json!({ "name": "b", "open": true }));
        assert!(!std::fs::read_to_string(&file).unwrap().contains("pinned"));
        let kind = pin(Value::Null).unwrap_err();
        assert!(
            kind.ends_with(": `folderPin` needs `pinned`: true or false"),
            "{kind}"
        );
        let gone = call(
            &file,
            &ws,
            "folderPin",
            json!({ "name": "z", "pinned": true }),
        );
        assert!(gone.unwrap_err().contains("no folder `z`"));
    }

    #[test]
    fn a_move_pins_or_unpins_in_the_same_save_and_leaves_the_pin_alone_without_the_key() {
        let (_dir, file, ws) = two_folders();
        call(
            &file,
            &ws,
            "folderOpen",
            json!({ "name": "b", "open": false }),
        )
        .unwrap();
        let go = |d: Value| call(&file, &ws, "folderMove", d);
        let v = go(json!({ "name": "b", "before": "a", "pinned": true })).unwrap();
        assert_eq!(
            v["folders"],
            json!([{ "name": "b", "open": true, "pinned": true }, { "name": "a", "open": true }])
        );
        let v = go(json!({ "name": "b", "before": null })).unwrap();
        assert_eq!(names(&v, "folders"), ["a", "b"]);
        assert_eq!(v["folders"][1]["pinned"], true, "no key: the pin stays");
        let kept = std::fs::read_to_string(&file).unwrap();
        let e = go(json!({ "name": "b", "before": "a", "pinned": "no" })).unwrap_err();
        assert!(
            e.ends_with(": `folderMove` takes `pinned`: true or false"),
            "{e}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), kept);
        let v = go(json!({ "name": "b", "before": "a", "pinned": false })).unwrap();
        assert_eq!(v["folders"][0], json!({ "name": "b", "open": true }));
        assert!(!std::fs::read_to_string(&file).unwrap().contains("pinned"));
    }

    #[test]
    fn a_pinned_folder_refuses_close_and_delete_with_the_fix() {
        let (_dir, file, ws) = two_folders();
        call(
            &file,
            &ws,
            "folderPin",
            json!({ "name": "a", "pinned": true }),
        )
        .unwrap();
        let before = std::fs::read_to_string(&file).unwrap();
        // Each with the file it is written in first, as every refusal of a change.
        for (op, data, why) in [
            (
                "folderOpen",
                json!({ "name": "a", "open": false }),
                "`a` is pinned, so its tab stays in the top bar: right-click it and press Unpin, then close it",
            ),
            (
                "folderRemove",
                json!({ "name": "a" }),
                "`a` is pinned, so it is not deleted: right-click it and press Unpin, then delete it",
            ),
        ] {
            let e = call(&file, &ws, op, data).unwrap_err();
            assert!(e.ends_with(&format!(": {why}")), "{e}");
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    }

    #[test]
    fn a_pin_survives_a_rename_and_a_move_and_the_row_keeps_its_place() {
        let (_dir, file, ws) = two_folders();
        let v = call(
            &file,
            &ws,
            "folderPin",
            json!({ "name": "b", "pinned": true }),
        )
        .unwrap();
        assert_eq!(names(&v, "folders"), ["a", "b"], "a pin moves no row");
        let v = call(&file, &ws, "folderSave", json!({ "was": "b", "name": "c" })).unwrap();
        assert_eq!(names(&v, "folders"), ["a", "c"]);
        let v = call(
            &file,
            &ws,
            "folderMove",
            json!({ "name": "c", "before": "a" }),
        )
        .unwrap();
        assert_eq!(
            v["folders"][0],
            json!({ "name": "c", "open": true, "pinned": true })
        );
    }

    #[test]
    fn a_pin_written_by_hand_reads_as_open_and_the_file_alone_does_the_same() {
        let (dir, file, ws) = two_folders();
        let by_hand = dir.path().join("hand.toml");
        std::fs::write(
            &by_hand,
            "[[folders]]\nname = \"a\"\nopen = true\n[[folders]]\nname = \"b\"\nopen = false\npinned = true\n",
        )
        .unwrap();
        let hand = call(&by_hand, &ws, "sessions", Value::Null).unwrap();
        let called = call(
            &file,
            &ws,
            "folderPin",
            json!({ "name": "b", "pinned": true }),
        )
        .unwrap();
        assert_eq!(hand["folders"], called["folders"]);
        assert!(
            call(
                &by_hand,
                &ws,
                "folderOpen",
                json!({ "name": "b", "open": false })
            )
            .unwrap_err()
            .contains("is pinned")
        );
        let v = call(
            &by_hand,
            &ws,
            "folderPin",
            json!({ "name": "b", "pinned": false }),
        )
        .unwrap();
        assert_eq!(v["folders"][1], json!({ "name": "b", "open": true }));
    }

    #[test]
    fn a_workspaces_pin_is_ignored() {
        let (_dir, file, ws) = two_folders();
        std::fs::create_dir_all(ws.join(".orrery")).unwrap();
        ade::trust_in_process(&ws);
        std::fs::write(
            ade::workspace_path(&ws),
            "[[folders]]\nname = \"w\"\npinned = true\n",
        )
        .unwrap();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(v["folders"], json!([{ "name": "w", "workspace": true }]));
    }

    #[test]
    fn a_file_with_no_pin_is_not_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        let text = "# mine\n[[folders]]\nname = \"a\"\nopen = true\n";
        std::fs::write(&file, text).unwrap();
        call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }

    #[test]
    fn own_defaults_leave_out_the_workspaces_new_session() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        std::fs::write(&file, "[new-session]\nrun = \"claude\"\n").unwrap();
        std::fs::create_dir_all(ws.join(".orrery")).unwrap();
        ade::trust_in_process(&ws);
        std::fs::write(
            ade::workspace_path(&ws),
            "[new-session]\nrun = \"codex\"\nmodel = \"m\"\n",
        )
        .unwrap();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(v["defaults"], json!({ "run": "codex", "model": "m" }));
        assert_eq!(v["ownDefaults"], json!({ "run": "claude" }));
    }

    #[test]
    fn a_row_without_an_id_gets_one_and_the_rest_of_the_file_is_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        let before = "# mine\n[[folders]]\nname = \"a\"\nopen = true\n\n[[sessions]]\nname = \"x\" # kept\nfolder = \"a\"\n";
        std::fs::write(&file, before).unwrap();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        let id = ids(&v).remove(0);
        assert!(made(&id, "s-"), "{id}");
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.replace(&format!("id = \"{id}\"\n"), ""), before);
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(ids(&v), [id], "written once");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }

    #[test]
    fn an_id_stays_through_a_rename_an_edit_and_a_move() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        call(&file, &ws, "folderSave", json!({ "name": "f" })).unwrap();
        let save = |data: Value| call(&file, &ws, "sessionSave", data).unwrap();
        let id = ids(&save(json!({ "session": { "name": "a", "folder": "f" } }))).remove(0);
        assert!(made(&id, "s-"), "{id}");
        let v = save(json!({ "session": { "name": "b", "folder": "f", "id": id } }));
        assert_ne!(ids(&v)[1], id, "a new session gets its own");
        let v =
            save(json!({ "was": "a", "session": { "name": "a2", "folder": "f", "id": "other" } }));
        assert_eq!(ids(&v)[0], id, "renamed");
        let v = save(json!({ "was": "a2", "session": { "name": "a2", "dir": "C:/p" } }));
        assert_eq!(ids(&v)[0], id, "edited");
        let v = call(
            &file,
            &ws,
            "sessionMove",
            json!({ "name": "a2", "folder": "f", "before": null }),
        )
        .unwrap();
        assert_eq!(ids(&v)[1], id, "moved");
    }

    #[test]
    fn a_copied_id_is_replaced_on_the_second_row_only() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        std::fs::write(&file, "[[folders]]\nname = \"a\"\nopen = true\n[[sessions]]\nname = \"x\"\nid = \"mine-1\"\nfolder = \"a\"\n[[sessions]]\nname = \"y\"\nid = \"mine-1\"\nfolder = \"a\"\n[[sessions]]\nname = \"z\"\nid = \"n-kept\"\nfolder = \"a\"\n").unwrap();
        let got = ids(&call(&file, &ws, "sessions", Value::Null).unwrap());
        assert_eq!(got[0], "mine-1", "written by hand: taken as it is");
        assert!(made(&got[1], "s-") && made(&got[2], "s-"), "{got:?}");
        let c = ade::AdeConfig::read(&file).unwrap();
        assert_eq!(c.sessions[1].id.as_ref(), Some(&got[1]), "written");
    }

    #[test]
    fn a_file_that_does_not_read_is_not_written_and_answers_the_same_derived_id_twice() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        std::fs::write(
            &file,
            "[[folders]]\nname = \"a\"\nopen = true\n[[sessions]]\nname = \"x\"\nfolder = \"a\"\n",
        )
        .unwrap();
        ade::keep(&file).unwrap();
        std::fs::write(&file, "[[sessions]\n").unwrap();
        let first = ids(&call(&file, &ws, "sessions", Value::Null).unwrap());
        assert!(made(&first[0], "n-"), "{first:?}");
        assert_eq!(
            ids(&call(&file, &ws, "sessions", Value::Null).unwrap()),
            first
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "[[sessions]\n");
    }

    #[test]
    fn a_workspace_row_keeps_a_derived_id_and_is_never_written() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        std::fs::create_dir_all(ws.join(".orrery")).unwrap();
        ade::trust_in_process(&ws);
        let theirs = "[[sessions]]\nname = \"w\"\nid = \"mine-1\"\n";
        std::fs::write(ade::workspace_path(&ws), theirs).unwrap();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(v["sessions"][0]["workspace"], true, "{v}");
        let first = ids(&v);
        assert!(made(&first[0], "n-"), "{first:?}");
        assert_eq!(
            ids(&call(&file, &ws, "sessions", Value::Null).unwrap()),
            first
        );
        assert_eq!(
            std::fs::read_to_string(ade::workspace_path(&ws)).unwrap(),
            theirs
        );
    }

    #[test]
    fn a_file_that_cannot_be_written_still_lists_its_sessions_with_derived_ids() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        let text =
            "[[folders]]\nname = \"a\"\nopen = true\n[[sessions]]\nname = \"x\"\nfolder = \"a\"\n";
        std::fs::write(&file, text).unwrap();
        // A folder where the lock file goes: every write is refused, on every system.
        std::fs::create_dir(dir.path().join(format!("{}.lock", ade::FILE))).unwrap();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(names(&v, "sessions"), ["x"]);
        assert!(made(&ids(&v)[0], "n-"), "{v}");
        assert!(v["sessions"][0].get("workspace").is_none(), "{v}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        // Not tried again while the text is the same, then tried once it changes.
        std::fs::remove_dir(dir.path().join(format!("{}.lock", ade::FILE))).unwrap();
        call(&file, &ws, "sessions", Value::Null).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        std::fs::write(&file, format!("{text}# edited\n")).unwrap();
        let v = call(&file, &ws, "sessions", Value::Null).unwrap();
        assert!(made(&ids(&v)[0], "s-"), "{v}");
    }

    #[test]
    fn two_names_with_one_derived_id_get_different_ones() {
        let first = derived("x", &mut HashSet::new());
        let mut seen = HashSet::from([first.clone()]);
        let second = derived("x", &mut seen);
        assert!(made(&second, "n-") && second != first, "{second}");
        assert_eq!(second, derived("x", &mut HashSet::from([first])));
    }

    #[test]
    fn a_new_row_keeps_the_id_sent_while_no_row_has_it() {
        let dir = tempfile::tempdir().unwrap();
        let (file, ws) = (dir.path().join(ade::FILE), dir.path().join("ws"));
        call(&file, &ws, "folderSave", json!({ "name": "f" })).unwrap();
        let save = |name: &str, id: &str| {
            let row = json!({ "session": { "name": name, "folder": "f", "id": id } });
            ids(&call(&file, &ws, "sessionSave", row).unwrap())
        };
        assert_eq!(save("a", "s-back0000"), ["s-back0000"]);
        assert!(made(&save("b", "s-back0000")[1], "s-"));
        assert!(
            made(&save("c", "n-repo")[2], "s-"),
            "a derived id is not kept"
        );
    }
}
