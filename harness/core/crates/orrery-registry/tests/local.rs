//! Decision 0104 §6, §8: `orrery install <path>` validated like a release
//! install — an extension folder, a release zip on disk, a folder of
//! extensions with `#<id>`. Offline: everything is a temp folder.

mod common;

use std::path::{Path, PathBuf};

use orrery_registry::{InstallOptions, Source, Target};
use sha2::{Digest, Sha256};

fn manifest(id: &str, version: &str, api: &str) -> String {
    format!(
        "[extension]\napi = \"{api}\"\nname = \"{id}\"\nversion = \"{version}\"\n\n\
         [provides]\ntools = [\"t\"]\n\n[lang.node]\nruntime = \"node\"\nentry = \"bin/{id}.mjs\"\n"
    )
}

fn folder(root: &Path, id: &str, api: &str, program: bool) -> PathBuf {
    let dir = root.join(id);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::write(dir.join("orrery.toml"), manifest(id, "1.0.0", api)).unwrap();
    if program {
        std::fs::write(dir.join(format!("bin/{id}.mjs")), "// js").unwrap();
    }
    dir
}

fn install(
    fixture: &common::Fixture,
    path: &Path,
) -> Result<orrery_registry::InstallRecord, String> {
    fixture
        .installer()
        .install(
            &Source::Path {
                path: path.to_path_buf(),
            },
            &InstallOptions::to(Target::User).allowing_everything(),
        )
        .map_err(|e| e.to_string())
}

/// A release zip of `jira` at 1.0.0 (`node`, platform-free), `manifest_id`
/// inside, in `dir`; with `SHA256SUMS` beside it when `sums` is given.
fn release_zip(dir: &Path, manifest_id: &str, sums: Option<&str>) -> PathBuf {
    let bytes = common::zip(&[
        (
            "orrery.toml",
            manifest(manifest_id, "1.0.0", "orrery-ext/1").as_bytes(),
        ),
        (&format!("bin/{manifest_id}.mjs"), b"// js"),
    ]);
    let file = dir.join("jira-1.0.0-node.zip");
    std::fs::write(&file, &bytes).unwrap();
    if let Some(sums) = sums {
        let hash = if sums.is_empty() {
            hex::encode(Sha256::digest(&bytes))
        } else {
            sums.to_owned()
        };
        std::fs::write(
            dir.join("SHA256SUMS"),
            format!("{hash}  jira-1.0.0-node.zip\n"),
        )
        .unwrap();
    }
    file
}

#[test]
fn a_folder_installs_and_records_its_absolute_path() {
    let fixture = common::Fixture::new();
    let src = tempfile::tempdir().unwrap();
    let dir = folder(src.path(), "jira", "orrery-ext/1", true);
    let record = install(&fixture, &dir).unwrap();
    assert_eq!(record.ext.as_str(), "jira");
    assert_eq!(record.source, Source::Path { path: dir });
}

#[test]
fn a_folder_whose_program_is_missing_is_refused_with_the_fix() {
    let fixture = common::Fixture::new();
    let src = tempfile::tempdir().unwrap();
    let dir = folder(src.path(), "jira", "orrery-ext/1", false);
    let err = install(&fixture, &dir).unwrap_err();
    assert!(
        err.contains("jira.mjs") && err.contains("build it first"),
        "{err}"
    );
    assert!(!fixture.layout.dir_for(Target::User, "jira").exists());
}

#[test]
fn a_newer_api_is_refused_with_update_orrery() {
    let fixture = common::Fixture::new();
    let src = tempfile::tempdir().unwrap();
    let dir = folder(src.path(), "jira", "orrery-ext/99", true);
    let err = install(&fixture, &dir).unwrap_err();
    assert!(
        err.contains("orrery-ext/99") && err.contains("update Orrery"),
        "{err}"
    );
}

#[test]
fn a_zip_with_sums_installs_hash_checked() {
    let fixture = common::Fixture::new();
    let dl = tempfile::tempdir().unwrap();
    let zip = release_zip(dl.path(), "jira", Some(""));
    let record = install(&fixture, &zip).unwrap();
    assert_eq!(record.ext.as_str(), "jira");
    assert!(record.notes.is_empty(), "{:?}", record.notes);
    assert_eq!(record.source, Source::Path { path: zip });
    assert!(record.path.join("bin/jira.mjs").is_file());
}

#[test]
fn a_zip_without_sums_installs_and_says_it_was_not_checked() {
    let fixture = common::Fixture::new();
    let dl = tempfile::tempdir().unwrap();
    let zip = release_zip(dl.path(), "jira", None);
    let record = install(&fixture, &zip).unwrap();
    assert!(
        record
            .notes
            .iter()
            .any(|n| n.contains("no SHA256SUMS beside it: not hash-checked")),
        "{:?}",
        record.notes
    );
}

#[test]
fn a_zip_whose_hash_differs_is_refused() {
    let fixture = common::Fixture::new();
    let dl = tempfile::tempdir().unwrap();
    let zip = release_zip(dl.path(), "jira", Some(&"0".repeat(64)));
    let err = install(&fixture, &zip).unwrap_err();
    assert!(
        err.contains("does not match") && err.contains("SHA256SUMS"),
        "{err}"
    );
}

#[test]
fn a_zip_whose_manifest_is_not_its_name_is_refused() {
    let fixture = common::Fixture::new();
    let dl = tempfile::tempdir().unwrap();
    let zip = release_zip(dl.path(), "other", None);
    let err = install(&fixture, &zip).unwrap_err();
    assert!(
        err.contains("does not match the manifest") && err.contains("id `other`"),
        "{err}"
    );
}

#[test]
fn a_folder_of_extensions_takes_an_id() {
    let fixture = common::Fixture::new();
    let src = tempfile::tempdir().unwrap();
    folder(src.path(), "jira", "orrery-ext/1", true);
    folder(src.path(), "lint", "orrery-ext/1", true);

    let err = install(&fixture, src.path()).unwrap_err();
    assert!(err.contains("#jira") && err.contains("#lint"), "{err}");

    let picked = PathBuf::from(format!("{}#lint", src.path().display()));
    let record = install(&fixture, &picked).unwrap();
    assert_eq!(record.ext.as_str(), "lint");
    assert_eq!(
        record.source,
        Source::Path {
            path: src.path().join("lint")
        }
    );
}

/// Audit #7: the consent comes after the package is verified and its asks are
/// known, and before anything is placed. A no places nothing; a yes grants all.
#[test]
fn the_consent_is_asked_before_placing_and_a_no_places_nothing() {
    let fixture = common::Fixture::new();
    let src = tempfile::tempdir().unwrap();
    let dir = folder(src.path(), "jira", "orrery-ext/1", true);
    let source = Source::Path { path: dir };
    let asked = std::cell::RefCell::new(Vec::new());
    let no = fixture.installer().install_asking(
        &source,
        &InstallOptions::to(Target::User),
        &|_| {},
        &|m, staged, _diff| {
            asked
                .borrow_mut()
                .push((m.name.to_string(), staged.join("orrery.toml").is_file()));
            orrery_registry::Consent::Declined
        },
    );
    assert!(
        matches!(no, Err(orrery_registry::RegistryError::Declined { ref id }) if id == "jira"),
        "{no:?}"
    );
    assert_eq!(
        asked.borrow().as_slice(),
        &[("jira".to_owned(), true)],
        "asked once, with the staged files to read"
    );
    assert!(
        !fixture
            .installer()
            .layout
            .dir_for(Target::User, "jira")
            .exists(),
        "a no places nothing"
    );
    let yes = fixture
        .installer()
        .install_asking(
            &source,
            &InstallOptions::to(Target::User),
            &|_| {},
            &|_, _, _| orrery_registry::Consent::Allow,
        )
        .unwrap();
    assert!(yes.path.join("orrery.toml").is_file());
}
