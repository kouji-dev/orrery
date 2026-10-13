//! The packages `orrery` installs itself: the default terminal client (plan 36
//! task 6, decision 0040 §1).
//!
//! ratatui is an extension like any other — `orrery.toml`, `orrery ext list`,
//! `orrery remove` — that happens to be installed for you. Two routes reach the
//! same files: the **first run** of a command that draws for a person, and
//! `orrery install ratatui` (a bare name a shipped package answers to, before
//! any registry is asked). Both write `<user layer>/extensions/<name>/`, and
//! nothing else: the package is the whole of what makes the client exist.
//!
//! # Removing it sticks
//!
//! `<user layer>/defaults-installed` lists what the first run has installed. A
//! person who runs `orrery remove ratatui` to use another client is not handed
//! ratatui back the next morning; `orrery install ratatui` puts it back on
//! purpose.

use std::path::{Path, PathBuf};

use orrery_harness::features::{DefaultPackage, default_packages};

/// What the first run has already installed, one name per line.
const MARKER: &str = "defaults-installed";

/// A shipped package by the name `orrery install` was given.
#[must_use]
pub fn find(name: &str) -> Option<DefaultPackage> {
    default_packages().into_iter().find(|p| p.name == name)
}

/// Write a package into the layer at `layer` (a directory holding
/// `extensions/`), replacing what is there.
///
/// # Errors
///
/// A sentence naming the path that could not be written.
pub fn install_into(layer: &Path, package: &DefaultPackage) -> Result<PathBuf, String> {
    let dir = layer.join("extensions").join(package.name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let file = dir.join("orrery.toml");
    std::fs::write(&file, package.manifest)
        .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    Ok(dir)
}

/// The first run: install every shipped package this home has not been given.
/// Returns the names it installed (none once done, none after a removal).
///
/// Best effort by design: a home that cannot be written still runs, and the
/// message for a missing client says how to install one.
pub fn ensure(user_dir: &Path) -> Vec<String> {
    let marker = user_dir.join(MARKER);
    let given: Vec<String> = std::fs::read_to_string(&marker)
        .map(|text| text.lines().map(str::to_owned).collect())
        .unwrap_or_default();
    let mut installed = Vec::new();
    let mut all = given.clone();
    for package in default_packages() {
        if given.iter().any(|n| n == package.name) {
            continue;
        }
        // A package already there (a person installed it first) is theirs.
        if !user_dir.join("extensions").join(package.name).exists()
            && install_into(user_dir, &package).is_err()
        {
            continue;
        }
        all.push(package.name.to_owned());
        installed.push(package.name.to_owned());
    }
    if !installed.is_empty() {
        let _ = std::fs::write(&marker, all.join("\n") + "\n");
    }
    installed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped() -> bool {
        !default_packages().is_empty()
    }

    /// The first run installs ratatui as a package, once.
    #[test]
    fn the_first_run_installs_the_default_client_once() {
        if !shipped() {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        assert_eq!(ensure(home.path()), ["ratatui"]);
        let file = home.path().join("extensions/ratatui/orrery.toml");
        assert!(file.is_file(), "the package is on disk");
        assert!(
            ensure(home.path()).is_empty(),
            "the second run has nothing to do"
        );
    }

    /// Removing it sticks: the first run does not hand it back.
    #[test]
    fn a_removed_default_is_not_installed_again() {
        if !shipped() {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        ensure(home.path());
        std::fs::remove_dir_all(home.path().join("extensions/ratatui")).unwrap();
        assert!(ensure(home.path()).is_empty());
        assert!(!home.path().join("extensions/ratatui").exists());
        // ...but asking for it by name puts it back.
        install_into(home.path(), &find("ratatui").unwrap()).unwrap();
        assert!(home.path().join("extensions/ratatui/orrery.toml").is_file());
    }

    /// A package a person put there first is left as they wrote it.
    #[test]
    fn an_existing_package_is_not_overwritten() {
        if !shipped() {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("extensions/ratatui");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("orrery.toml"), "# mine").unwrap();
        ensure(home.path());
        assert_eq!(
            std::fs::read_to_string(dir.join("orrery.toml")).unwrap(),
            "# mine"
        );
    }

    #[test]
    fn a_bare_name_finds_a_shipped_package() {
        if !shipped() {
            return;
        }
        assert!(find("ratatui").is_some());
        assert!(find("ink").is_none(), "ink is installed from its directory");
    }
    /// Plan 36 task 7 (decision 0040 §6): a package this binary ships passes
    /// the same install check any package does, and warns of nothing.
    #[test]
    fn a_shipped_client_draws_everything() {
        for package in default_packages() {
            let manifest =
                orrery_ext_api::ExtensionManifest::from_toml_str(package.manifest, "orrery.toml")
                    .unwrap();
            let warnings =
                orrery_ext_api::elements::check_package(&manifest, std::path::Path::new("."))
                    .unwrap_or_else(|e| panic!("{}: {e}", package.name));
            assert!(warnings.is_empty(), "{}: {warnings:?}", package.name);
        }
    }
}
