//! Extensions from this machine (decision 0104 §6, §8): `orrery install <path>`
//! and `[registry] extensionSources`.
//!
//! # A path is one of three things
//!
//! - an **extension folder**: `orrery.toml` at its root;
//! - a **release zip**, `<id>-<version>[-<target>]-<lang>.zip`: unpacked to
//!   scratch and held to its name like a downloaded one
//!   ([`crate::github::unpack_checked`]), and hashed against a `SHA256SUMS`
//!   beside it when there is one;
//! - a **folder of extensions** (`<id>/orrery.toml` each, what `cargo xtask
//!   dev-extensions --shipped --no-install` stages): `<path>#<id>` picks one.
//!
//! Either way the manifest is checked before consent: it parses (unknown keys
//! warn), its api is one this Orrery speaks, and the program it starts is there.
//!
//! # `extensionSources`
//!
//! Folders of extensions Orrery's own ids install from instead of
//! `orrery-releases` ([`find`]), and list from ([`overlay`]): a dev build
//! installs what it just built.
//!
//! # Limits
//!
//! - A `[process] command` that is a bare word (`node`) is taken to be on
//!   `PATH` and not checked; only a path-like one (`./x`, `bin/x`) is.
//! - An update from a folder is a newer version, or the same version with a
//!   newer `orrery.toml` or program (by mtime): a rebuilt file with an older
//!   mtime than the installed copy is not seen.
//! - `#` in a path is read as `#<id>` only when the whole path does not exist.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use orrery_ext_api::ExtensionManifest;

use crate::error::RegistryError;
use crate::install::MANIFEST_FILE;
use crate::list::{Kind, List, Listed};
use crate::zipname::ZipName;

/// What builds and stages Orrery's own extensions for `extensionSources`.
pub const BUILD: &str = "pnpm orrery:build";

/// What a path names, once `#<id>` is applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Local {
    /// An extension folder.
    Folder(PathBuf),
    /// A release zip on disk.
    Zip(PathBuf),
}

fn reject(id: &str, message: String) -> RegistryError {
    RegistryError::Rejected {
        id: id.to_owned(),
        message,
    }
}

/// The ids under a folder of extensions: each `<id>/orrery.toml`, by name.
fn ids_in(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join(MANIFEST_FILE).is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// Read `path` (absolute) as one of the three forms.
///
/// # Errors
///
/// [`RegistryError::Rejected`] with the fix: nothing there, a file that is not
/// a zip, a folder of extensions without `#<id>` (naming the ids), or an
/// `#<id>` that is not there.
pub fn resolve(path: &Path) -> Result<Local, RegistryError> {
    let shown = path.display().to_string();
    let (base, id) = match path.to_string_lossy().rsplit_once('#') {
        Some((base, id)) if !path.exists() && !id.is_empty() => {
            (PathBuf::from(base), Some(id.to_owned()))
        }
        _ => (path.to_path_buf(), None),
    };
    if base.is_file() {
        let is_zip = base
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
        if !is_zip || id.is_some() {
            return Err(reject(
                &shown,
                format!(
                    "{shown} is a file, not an extension folder or a release zip \
                     (`<id>-<version>[-<target>]-<lang>.zip`); give the folder holding \
                     orrery.toml, or the zip"
                ),
            ));
        }
        return Ok(Local::Zip(base));
    }
    if !base.is_dir() {
        return Err(reject(
            &shown,
            format!(
                "{} does not exist; check the path (a folder holding orrery.toml, a folder of \
                 them with `#<id>`, or a release zip)",
                base.display()
            ),
        ));
    }
    let found = ids_in(&base);
    let syntax = |ids: &[String]| {
        ids.iter()
            .map(|i| format!("orrery install {}#{i}", base.display()))
            .collect::<Vec<_>>()
            .join("; ")
    };
    match id {
        Some(id) => {
            let dir = base.join(&id);
            if dir.join(MANIFEST_FILE).is_file() {
                Ok(Local::Folder(dir))
            } else if found.is_empty() {
                Err(reject(
                    &id,
                    format!(
                        "{} holds no extension folders (`<id>/orrery.toml`)",
                        base.display()
                    ),
                ))
            } else {
                Err(reject(
                    &id,
                    format!(
                        "{} holds no `{id}/orrery.toml`; it has: {}",
                        base.display(),
                        syntax(&found)
                    ),
                ))
            }
        }
        None if base.join(MANIFEST_FILE).is_file() => Ok(Local::Folder(base)),
        None if found.is_empty() => Err(reject(
            &shown,
            format!(
                "{shown} holds no orrery.toml, and no folder under it does; give an extension \
                 folder, a folder of them with `#<id>`, or a release zip"
            ),
        )),
        None => Err(reject(
            &shown,
            format!(
                "{shown} is a folder of {} extensions; pick one with `#<id>`: {}",
                found.len(),
                syntax(&found)
            ),
        )),
    }
}

/// Unpack the zip at `zip` into `into`, checked as a release install is: its
/// name against the manifest inside, and its hash against a `SHA256SUMS` beside
/// it. Returns a note when there is no `SHA256SUMS` to check against.
///
/// # Errors
///
/// A name that is not a zip name, a hash that differs, or what
/// [`crate::github::unpack_checked`] refuses.
pub fn stage_zip(zip: &Path, target: &str, into: &Path) -> Result<Option<String>, RegistryError> {
    let file = zip
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = ZipName::parse(&file).map_err(|e| {
        reject(
            &file,
            format!("{e}; rename it as `orrery ext pack` names zips, or install its folder"),
        )
    })?;
    let bytes = std::fs::read(zip).map_err(|e| RegistryError::io(zip, &e))?;
    let sums_path = zip.with_file_name(crate::github::SUMS);
    let (expected, note) = match std::fs::read_to_string(&sums_path) {
        Ok(sums) => {
            let hash = crate::github::expected_sha256(&sums, &file).ok_or_else(|| {
                reject(
                    &name.id,
                    format!(
                        "{} has no line for {file}; regenerate it (`sha256sum *.zip > SHA256SUMS`) \
                         or remove it to install unchecked",
                        sums_path.display()
                    ),
                )
            })?;
            (Some(hash), None)
        }
        Err(_) => (
            None,
            Some(format!(
                "{file}: no {} beside it: not hash-checked",
                crate::github::SUMS
            )),
        ),
    };
    let origin = zip.display().to_string();
    crate::github::unpack_checked(&name, &bytes, expected.as_deref(), target, into, &origin)
        .map_err(|e| match e {
            RegistryError::HashMismatch {
                id,
                expected,
                actual,
            } => reject(
                &id,
                format!(
                    "{file} does not match {}: expected sha256 {expected}, it is {actual}; \
                     the zip changed or the sums are stale. Re-download it, or regenerate the sums",
                    sums_path.display()
                ),
            ),
            other => other,
        })?;
    Ok(note)
}

/// The file `command` names in `dir`, with this platform's executable suffix
/// tried too. `None` for a bare word, which is looked up on `PATH`.
fn program_in(dir: &Path, command: &str) -> Option<PathBuf> {
    let path_like = command.contains(['/', '\\']) || dir.join(command).exists();
    if !path_like {
        return None;
    }
    let base = if Path::new(command).is_absolute() {
        PathBuf::from(command)
    } else {
        dir.join(command)
    };
    let suffix = std::env::consts::EXE_SUFFIX;
    let with = PathBuf::from(format!("{}{suffix}", base.display()));
    Some(if !base.is_file() && with.is_file() {
        with
    } else {
        base
    })
}

/// What the default `[lang.*]` (or the top-level `[process]`) starts, and its
/// entry file: the files an install from `dir` needs.
fn needed(dir: &Path, m: &ExtensionManifest) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = m
        .process
        .as_ref()
        .and_then(|p| program_in(dir, &p.command))
        .into_iter()
        .collect();
    if let Ok(Some((_, lang))) = m.lang(None)
        && let Some(entry) = &lang.entry
    {
        out.push(dir.join(entry));
    }
    out
}

/// Refuse an extension folder whose program (or entry) is not there, before
/// anything is placed or asked.
///
/// # Errors
///
/// [`RegistryError::Rejected`] naming the missing file and how to get it.
pub fn check_folder(dir: &Path, m: &ExtensionManifest) -> Result<(), RegistryError> {
    for file in needed(dir, m) {
        if !file.is_file() {
            return Err(reject(
                m.name.as_str(),
                format!(
                    "{} names {}, which is not there; build it first (for Orrery's own: `{BUILD}`), \
                     or fix `[process] command` (or `[lang.*] entry`) in its orrery.toml",
                    dir.join(MANIFEST_FILE).display(),
                    file.display()
                ),
            ));
        }
    }
    Ok(())
}

/// The folder holding `<id>/orrery.toml` in the first of `sources` that has one.
///
/// # Errors
///
/// [`RegistryError::Rejected`] naming every folder searched and how to fill
/// them.
pub fn find(sources: &[PathBuf], id: &str) -> Result<PathBuf, RegistryError> {
    sources
        .iter()
        .map(|s| s.join(id))
        .find(|d| d.join(MANIFEST_FILE).is_file())
        .ok_or_else(|| {
            let searched = sources
                .iter()
                .map(|s| s.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            reject(
                id,
                format!(
                    "`[registry] extensionSources` is set and none of its folders holds \
                     `{id}/orrery.toml` (searched: {searched}); run `{BUILD}` to stage Orrery's \
                     extensions there, or remove the key to install from orrery-releases"
                ),
            )
        })
}

/// A manifest's kinds, as the list spells them (`session-store`).
#[must_use]
pub fn kinds_of(m: &ExtensionManifest) -> Vec<String> {
    let p = &m.provides;
    let ui = !p.views.is_empty()
        || !p.renderers.is_empty()
        || !p.elements.is_empty()
        || !m.surfaces.is_empty()
        || !m.views.is_empty()
        || !p.placements.is_empty();
    [
        ("provider", !p.providers.is_empty()),
        ("session-store", p.session.is_some()),
        ("client", !p.clients.is_empty()),
        ("tools", !p.tools.is_empty() || !p.mcp.is_empty()),
        ("commands", !p.commands.is_empty()),
        ("ui", ui),
        ("agents", !p.agents.is_empty()),
        // An ACP agent (decision 0126 §1): a provider whose package runs the
        // `acp` extension's program.
        // shortcut: recognised by the program it runs; a manifest field once a second program serves agents.
        (
            "agent",
            !p.providers.is_empty()
                && m.process.as_ref().is_some_and(|proc| {
                    proc.command
                        .trim_start_matches("./")
                        .trim_start_matches(".\\")
                        .starts_with("orrery-ext-acp")
                }),
        ),
    ]
    .into_iter()
    .filter(|(_, on)| *on)
    .map(|(k, _)| k.to_owned())
    .collect()
}

/// Every extension in `sources` as a list entry (`builtin`, `source =
/// "path:<folder>"`), the first folder winning per id; hidden ones and
/// manifests that do not parse are left out.
#[must_use]
pub fn listed(sources: &[PathBuf]) -> Vec<Listed> {
    let mut out: Vec<Listed> = Vec::new();
    for source in sources {
        for id in ids_in(source) {
            if out.iter().any(|l| l.id == id) {
                continue;
            }
            let dir = source.join(&id);
            let Ok(m) = ExtensionManifest::from_path(dir.join(MANIFEST_FILE)) else {
                continue;
            };
            if m.hidden {
                continue;
            }
            out.push(Listed {
                id: m.name.to_string(),
                name: m.listing.title.clone().unwrap_or_else(|| id.clone()),
                description: m.listing.description.clone().unwrap_or_default(),
                author: "kouji-dev".to_owned(),
                source: format!("path:{}", dir.display()),
                repository: "https://github.com/kouji-dev/orrery".to_owned(),
                version: m.version.to_string(),
                keywords: Vec::new(),
                capabilities: Vec::new(),
                kinds: kinds_of(&m)
                    .into_iter()
                    .filter_map(|k| serde_json::from_value::<Kind>(k.into()).ok())
                    .collect(),
                groups: m.kinds().names().into_iter().map(str::to_owned).collect(),
                npm: None,
                builtin: true,
                added: None,
                updated: None,
                release: None,
                local: Some(dir),
            });
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// `list` with Orrery's own entries taken from `sources` instead; third-party
/// entries are kept as they are. Unchanged when `sources` is empty.
#[must_use]
pub fn overlay(list: Option<List>, sources: &[PathBuf]) -> Option<List> {
    if sources.is_empty() {
        return list;
    }
    let mut list = list.unwrap_or(List {
        schema: crate::list::LIST_SCHEMA,
        extensions: Vec::new(),
    });
    list.extensions.retain(|e| !e.builtin);
    let ours = listed(sources);
    list.extensions
        .retain(|e| !ours.iter().any(|o| o.id == e.id));
    list.extensions.extend(ours);
    Some(list)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Whether the folder `from` has a newer `orrery.toml` or program than the
/// installed copy at `installed` (or one the copy lacks).
#[must_use]
pub fn newer_files(from: &Path, installed: &Path) -> bool {
    let Ok(m) = ExtensionManifest::from_path(from.join(MANIFEST_FILE)) else {
        return false;
    };
    let mut files = vec![from.join(MANIFEST_FILE)];
    files.extend(needed(from, &m));
    files.iter().any(|file| {
        let Ok(rel) = file.strip_prefix(from) else {
            return false;
        };
        match (modified(file), modified(&installed.join(rel))) {
            (Some(a), Some(b)) => a > b,
            (Some(_), None) => true,
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {

    #[test]
    fn an_acp_agent_package_is_of_kind_agent() {
        let manifest = |command: &str| {
            ExtensionManifest::from_toml_str(
                &format!(
                    "api = \"orrery-ext/1\"
runtime = \"process\"
[extension]
id = \"pi-acp\"
version = \"0.1.0\"
[provides]
providers = [\"pi-acp\"]
[process]
command = \"{command}\"
channel = \"pipe\"
"
                ),
                "orrery.toml",
            )
            .expect("parses")
        };
        assert_eq!(
            kinds_of(&manifest("./orrery-ext-acp")),
            ["provider", "agent"]
        );
        assert_eq!(
            kinds_of(&manifest("./orrery-ext-provider-openai")),
            ["provider"]
        );
    }
    use super::*;

    fn ext(root: &Path, id: &str, version: &str, program: Option<&str>) -> PathBuf {
        let dir = root.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(MANIFEST_FILE),
            format!(
                "[extension]\napi = \"orrery-ext/1\"\nname = \"{id}\"\nversion = \"{version}\"\n\
                 runtime = \"process\"\n\n[provides]\ntools = [\"t\"]\n\n[process]\n\
                 command = \"./prog-{id}\"\n\n[listing]\ntitle = \"Tools {id}\"\n"
            ),
        )
        .unwrap();
        if let Some(p) = program {
            std::fs::write(dir.join(p), "bin").unwrap();
        }
        dir
    }

    #[test]
    fn find_takes_the_first_folder_and_names_them_all_when_missing() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        ext(b.path(), "git", "1.0.0", None);
        let sources = vec![a.path().to_path_buf(), b.path().to_path_buf()];
        assert_eq!(find(&sources, "git").unwrap(), b.path().join("git"));
        let err = find(&sources, "lsp").unwrap_err().to_string();
        assert!(err.contains(&a.path().display().to_string()), "{err}");
        assert!(err.contains(&b.path().display().to_string()), "{err}");
        assert!(err.contains(BUILD), "{err}");
    }

    #[test]
    fn overlay_replaces_ours_and_keeps_third_party() {
        let dir = tempfile::tempdir().unwrap();
        ext(dir.path(), "git", "9.0.0", Some("prog-git"));
        let list = List::parse(
            r#"{ "schema": 1, "extensions": [
              { "id": "git", "name": "git", "description": "d", "author": "o", "source": "github:x/y",
                "repository": "r", "version": "0.1.0", "builtin": true },
              { "id": "lsp", "name": "lsp", "description": "d", "author": "o", "source": "github:x/y",
                "repository": "r", "version": "0.1.0", "builtin": true },
              { "id": "jira", "name": "Jira", "description": "d", "author": "a", "source": "npm:jira",
                "repository": "r", "version": "0.4.2" }
            ] }"#,
            "t",
        )
        .unwrap();
        let out = overlay(Some(list), &[dir.path().to_path_buf()]).unwrap();
        let ids: Vec<&str> = out.extensions.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["jira", "git"]);
        let git = &out.extensions[1];
        assert_eq!(git.version, "9.0.0");
        assert_eq!(git.name, "Tools git");
        assert!(git.builtin && git.source.starts_with("path:"));
        assert_eq!(git.kinds, [Kind::Tools]);
    }

    #[test]
    fn a_folder_of_extensions_needs_an_id() {
        let dir = tempfile::tempdir().unwrap();
        ext(dir.path(), "git", "1.0.0", None);
        ext(dir.path(), "lsp", "1.0.0", None);
        let err = resolve(dir.path()).unwrap_err().to_string();
        assert!(err.contains("#git") && err.contains("#lsp"), "{err}");
        let picked = PathBuf::from(format!("{}#lsp", dir.path().display()));
        assert_eq!(
            resolve(&picked).unwrap(),
            Local::Folder(dir.path().join("lsp"))
        );
        let wrong = PathBuf::from(format!("{}#nope", dir.path().display()));
        let err = resolve(&wrong).unwrap_err().to_string();
        assert!(err.contains("#git"), "{err}");
    }

    #[test]
    fn a_missing_program_is_refused_with_the_fix() {
        let dir = tempfile::tempdir().unwrap();
        let folder = ext(dir.path(), "git", "1.0.0", None);
        let m = ExtensionManifest::from_path(folder.join(MANIFEST_FILE)).unwrap();
        let err = check_folder(&folder, &m).unwrap_err().to_string();
        assert!(err.contains("prog-git") && err.contains(BUILD), "{err}");
        std::fs::write(folder.join("prog-git"), "bin").unwrap();
        check_folder(&folder, &m).unwrap();
    }

    #[test]
    fn a_rebuilt_program_is_newer_than_the_installed_copy() {
        let (src, inst) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let from = ext(src.path(), "git", "1.0.0", Some("prog-git"));
        let installed = inst.path().join("git");
        crate::fetch::copy_tree(&from, &installed).unwrap();
        let later = SystemTime::now() + std::time::Duration::from_secs(60);
        std::fs::File::options()
            .write(true)
            .open(installed.join("prog-git"))
            .unwrap()
            .set_modified(SystemTime::now() - std::time::Duration::from_secs(60))
            .unwrap();
        std::fs::File::options()
            .write(true)
            .open(installed.join(MANIFEST_FILE))
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(newer_files(&from, &installed));
        std::fs::File::options()
            .write(true)
            .open(installed.join("prog-git"))
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(!newer_files(&from, &installed));
    }
}
