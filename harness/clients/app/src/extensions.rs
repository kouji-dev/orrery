//! The installed extensions the app shows: `<layer>/extensions/<id>/orrery.toml`
//! for the person and for the workspace, read with `orrery-ext-api`'s
//! manifest. A folder that is a link (`orrery ext dev`, decision 0147) is
//! listed `dev` and its views reload on save.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use orrery_ext_api::{ExtensionManifest, Kinds, LauncherDecl};
use serde_json::{Value, json};

/// One installed (or linked) extension.
pub struct Installed {
    pub id: String,
    pub dir: PathBuf,
    pub dev: bool,
    pub manifest: ExtensionManifest,
}

/// One that would not load, said so on the extensions screen.
pub struct Broken {
    pub id: String,
    pub why: String,
}

/// Every installed extension: the person's first, then the workspace's (which
/// wins for the same id).
pub fn scan(workspace: &Path) -> (Vec<Installed>, Vec<Broken>) {
    let mut roots = Vec::new();
    if let Some(user) = orrery_config::layer::user_dir() {
        roots.push(user.join("extensions"));
    }
    roots.push(
        workspace
            .join(orrery_config::layer::CONFIG_DIR)
            .join("extensions"),
    );
    let (mut found, mut broken): (Vec<Installed>, Vec<Broken>) = (Vec::new(), Vec::new());
    for root in roots {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let dir = entry.path();
            let file = dir.join("orrery.toml");
            if !file.is_file() {
                continue;
            }
            let id = entry.file_name().to_string_lossy().into_owned();
            let (dev, dir) = linked(&dir);
            let file = dir.join("orrery.toml");
            match ExtensionManifest::from_path(&file) {
                Ok(manifest) => {
                    found.retain(|i| i.id != id);
                    found.push(Installed {
                        id,
                        dir,
                        dev,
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
    json!({
        "id": ext.id,
        "title": m.listing.title.clone().unwrap_or_else(|| title_case(&ext.id)),
        "description": m.listing.description.clone().unwrap_or_default(),
        "version": m.version.to_string(),
        "dev": ext.dev,
        "kinds": { "workspace": kinds.workspace, "agent": kinds.agent },
        "sentences": sentences(kinds),
        "views": m.views.iter().map(|(id, v)| json!({
            "surface": id, "title": v.title, "place": v.place.as_str(),
        })).collect::<Vec<_>>(),
        "launchers": m.launchers().iter().map(|l| l.title.clone()).collect::<Vec<_>>(),
        "requires": requires,
    })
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

/// New agent's list (decision 0148 §3): every launcher with whether its
/// `detect` succeeded within 2 s, found ones first.
pub fn launchers(list: &[Installed]) -> Vec<Value> {
    let checks: Vec<_> = list
        .iter()
        .flat_map(|ext| {
            ext.manifest
                .launchers()
                .iter()
                .map(move |l| (ext, l.clone()))
        })
        .map(|(ext, l)| {
            let dir = ext.dir.clone();
            let id = ext.id.clone();
            std::thread::spawn(move || {
                let found = detect(&l, &dir);
                json!({
                    "ext": id,
                    "id": l.id,
                    "title": l.title,
                    "command": program(&l.command, &dir),
                    "args": l.args,
                    "install": l.install,
                    // How the node reads its state (decision 0151), for `terminal.open`.
                    "state": l.state,
                    "found": found,
                })
            })
        })
        .collect();
    let mut out: Vec<Value> = checks.into_iter().filter_map(|h| h.join().ok()).collect();
    out.sort_by_key(|l| l["found"] != true);
    out
}

/// A launcher's program: on `PATH`, or inside its package when written as a path.
fn program(command: &str, dir: &Path) -> String {
    if command.starts_with("./") || command.starts_with("../") {
        dir.join(command).to_string_lossy().into_owned()
    } else {
        command.to_owned()
    }
}

/// Runs `detect` for at most 2 s (decision 0148 Limits); empty is installed.
fn detect(l: &LauncherDecl, dir: &Path) -> bool {
    let Some((first, rest)) = l.detect.split_first() else {
        return true;
    };
    let Ok(mut child) = Command::new(program(first, dir))
        .args(rest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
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
    #[test]
    fn an_id_reads_as_a_title() {
        assert_eq!(super::title_case("git-graph"), "Git Graph");
        assert_eq!(super::title_case("changes"), "Changes");
    }
}
