//! Plan 15 tasks 7 and 9: the install end to end, where it lands, and `remove`.

mod common;

use std::str::FromStr;

use orrery_config::discover::{FsWalk, ItemKind, LayerRoot, discover};
use orrery_config::provenance::Provenanced;
use orrery_proto::{Layer, LoadOutcome};
use orrery_registry::{
    GitRef, InstallOptions, RegistryError, Source, Target, UnpinnedReason, install,
};

#[test]
fn end_to_end() {
    // Against a local fixture registry: resolve, fetch, verify, show the diff,
    // approve, install, and see it recorded.
    let mut fixture = common::Fixture::new();
    fixture.publish(
        "buildgraph",
        "1.2.0",
        "read = [\"$WORKSPACE/**\"]\nspawn = [\"java\"]\n",
        &["read($WORKSPACE/**)", "spawn(java)"],
    );

    let record = fixture
        .installer()
        .install(
            &Source::from_str("buildgraph@1.2.0").unwrap(),
            &InstallOptions::to(Target::User).allowing_everything(),
        )
        .expect("the whole pipeline");

    assert_eq!(record.ext.as_str(), "buildgraph");
    assert_eq!(record.version.to_string(), "1.2.0");
    assert!(record.is_pinned());
    assert!(record.path.join("orrery.toml").exists());

    // The diff was computed and every row was asked about.
    assert_eq!(record.diff.rows.len(), 2, "{:?}", record.diff.rows);
    assert_eq!(record.approval.denied, Vec::new());
    assert!(
        matches!(record.outcome, LoadOutcome::Ok { .. }),
        "{:?}",
        record.outcome
    );

    // And the supply-chain line says what verified it.
    let line = record.record.line();
    assert!(line.contains("pinned by"), "{line}");
    assert!(line.contains(common::INDEX_URL), "{line}");
}

#[test]
fn the_staging_copy_is_gone_once_the_install_lands_or_fails() {
    let mut fixture = common::Fixture::new();
    fixture.publish("buildgraph", "1.2.0", "read = [\"./**\"]", &["read(./**)"]);
    let quarantine = fixture.tmp.path().join("quarantine");
    let options = InstallOptions::to(Target::User).allowing_everything();
    let record = fixture
        .installer()
        .install(&Source::from_str("buildgraph@1.2.0").unwrap(), &options)
        .expect("installs");
    assert!(
        record.path.join("orrery.toml").exists(),
        "the placed copy stays"
    );
    assert!(
        !quarantine.join("buildgraph").exists(),
        "the staged copy is gone"
    );

    // A failed install leaves nothing staged either, and the quarantine itself stays.
    std::fs::create_dir_all(quarantine.join("keep")).unwrap();
    let declined = fixture.installer().install_asking(
        &Source::from_str("buildgraph@1.2.0").unwrap(),
        &InstallOptions {
            force: true,
            ..options
        },
        &|_| {},
        &|_, _, _| orrery_registry::Consent::Declined,
    );
    assert!(matches!(declined, Err(RegistryError::Declined { .. })));
    assert!(!quarantine.join("buildgraph").exists());
    assert!(quarantine.join("keep").exists(), "nothing else is removed");
}

#[test]
fn offline_uses_the_cache() {
    let mut fixture = common::Fixture::new();
    fixture.publish("buildgraph", "1.2.0", "read = [\"./**\"]", &["read(./**)"]);
    let source = Source::from_str("buildgraph@1.2.0").unwrap();
    let options = InstallOptions {
        force: true,
        allow_all: true,
        ..InstallOptions::to(Target::User)
    };

    fixture
        .installer()
        .install(&source, &options)
        .expect("the first install populates the cache");

    // Now take the mirror away entirely: an offline machine.
    std::fs::remove_dir_all(fixture.mirror_root()).unwrap();
    let again = fixture
        .installer()
        .install(&source, &options)
        .expect("a previously verified package installs with no fetcher behind it");
    assert!(
        again.is_pinned(),
        "the cached copy is re-verified, not trusted"
    );

    // And a cache whose bytes no longer match the pin is not used as a
    // shortcut: it fails the same way a bad download would.
    let cached = fixture.tmp.path().join("cache/buildgraph/1.2.0/src/lib.rs");
    std::fs::write(&cached, "// tampered in the cache\n").unwrap();
    let err = fixture.installer().install(&source, &options).unwrap_err();
    assert!(
        matches!(
            err,
            RegistryError::Fetch { .. } | RegistryError::HashMismatch { .. }
        ),
        "{err:?}"
    );
}

#[test]
fn defaults_to_the_user_layer() {
    // `orrery install x` with no flag lands in `~/.orrery/extensions/x/` and is
    // discovered from a *different* workspace — which is the whole reason the
    // default is the user layer.
    let mut fixture = common::Fixture::new();
    fixture.publish("buildgraph", "1.2.0", "read = [\"./**\"]", &["read(./**)"]);

    let record = fixture
        .installer()
        .install(
            &Source::from_str("buildgraph@1.2.0").unwrap(),
            &InstallOptions::default(),
        )
        .expect("an install with no target flag");

    assert_eq!(record.target, Target::User);
    assert_eq!(
        record.path,
        fixture.layout.user_dir.join("extensions/buildgraph")
    );

    // Discovery, from somewhere else entirely.
    let elsewhere = fixture.tmp.path().join("another-workspace");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let manifest = discover(
        &[
            LayerRoot {
                layer: Layer::User,
                dir: fixture.layout.user_dir.clone(),
            },
            LayerRoot {
                layer: Layer::Workspace,
                dir: elsewhere.join(".orrery"),
            },
        ],
        &Provenanced::default(),
        &FsWalk,
    );
    assert!(
        manifest.has(ItemKind::Extension, "buildgraph"),
        "a user-layer install must be visible from any workspace: {manifest:?}"
    );
}

#[test]
fn workspace_flag() {
    let mut fixture = common::Fixture::new();
    fixture.publish("buildgraph", "1.2.0", "read = [\"./**\"]", &["read(./**)"]);
    let record = fixture
        .installer()
        .install(
            &Source::from_str("buildgraph@1.2.0").unwrap(),
            &InstallOptions::to(Target::Workspace),
        )
        .expect("a workspace install");
    assert_eq!(
        record.path,
        fixture
            .layout
            .workspace_root
            .join(".orrery/extensions/buildgraph")
    );
    assert!(
        !fixture
            .layout
            .user_dir
            .join("extensions/buildgraph")
            .exists(),
        "--workspace must not also write the user layer"
    );
}

#[test]
fn link_is_a_symlink_and_marked_development() {
    let fixture = common::Fixture::new();
    let dev = common::write_package(
        &fixture.tmp.path().join("dev"),
        "buildgraph",
        "0.0.0-dev",
        "read = [\"./**\"]",
    );
    let options = InstallOptions::to(Target::User).linked();
    let source = Source::Path { path: dev.clone() };

    // Creating a directory symlink needs Developer Mode or
    // SeCreateSymbolicLinkPrivilege on Windows. Either it links, or it says
    // exactly that — silently copying instead is the one wrong answer.
    if !install::symlinks_available(fixture.tmp.path()) {
        let err = fixture.installer().install(&source, &options).unwrap_err();
        let RegistryError::SymlinkUnavailable { message, .. } = &err else {
            panic!("expected SymlinkUnavailable, got {err:?}");
        };
        assert!(err.to_string().contains("Developer Mode"), "{message}");
        return;
    }

    let record = fixture
        .installer()
        .install(&source, &options)
        .expect("a development link");

    let meta = std::fs::symlink_metadata(&record.path).unwrap();
    assert!(meta.file_type().is_symlink(), "--link must link, not copy");
    assert!(record.pin.development, "a link is development");
    assert!(!record.is_pinned());
    assert_eq!(record.record.reason, Some(UnpinnedReason::Development));
    assert!(
        record.record.line().contains("[development]"),
        "{}",
        record.record.line()
    );

    // It really is the developer's directory: a change shows through.
    std::fs::write(dev.join("src/lib.rs"), "// edited after installing\n").unwrap();
    let through = std::fs::read_to_string(record.path.join("src/lib.rs")).unwrap();
    assert!(through.contains("edited after installing"));

    // And removing the link does not delete the working copy.
    install::remove(&fixture.layout, "buildgraph", None).expect("removed");
    assert!(
        dev.join("src/lib.rs").exists(),
        "remove ate the working copy"
    );
}

#[test]
fn remove_ambiguous_across_layers_asks() {
    let mut fixture = common::Fixture::new();
    fixture.publish("buildgraph", "1.2.0", "read = [\"./**\"]", &["read(./**)"]);
    let source = Source::from_str("buildgraph@1.2.0").unwrap();
    for target in [Target::User, Target::Workspace] {
        fixture
            .installer()
            .install(&source, &InstallOptions::to(target))
            .expect("installed at both layers");
    }

    let err = install::remove(&fixture.layout, "buildgraph", None).unwrap_err();
    let RegistryError::AmbiguousRemove { layers, .. } = &err else {
        panic!("expected AmbiguousRemove, got {err:?}");
    };
    assert!(layers.contains("user"), "{layers}");
    assert!(layers.contains("workspace"), "{layers}");

    // Naming one removes exactly that one.
    let gone = install::remove(&fixture.layout, "buildgraph", Some(Target::Workspace)).unwrap();
    assert!(!gone.exists());
    assert!(fixture.layout.dir_for(Target::User, "buildgraph").exists());

    // With one left, no question is needed.
    install::remove(&fixture.layout, "buildgraph", None).expect("unambiguous now");
    let err = install::remove(&fixture.layout, "buildgraph", None).unwrap_err();
    assert!(matches!(err, RegistryError::NotInstalled { .. }), "{err:?}");
}

#[test]
fn a_git_install_records_the_commit_it_resolved_to() {
    if !common::git_available() {
        eprintln!("no git on PATH; skipping");
        return;
    }
    let fixture = common::Fixture::new();
    let pkg = common::write_package(
        &fixture.tmp.path().join("src-repo"),
        "buildgraph",
        "1.2.0",
        "read = [\"./**\"]",
    );
    let (bare, sha) = common::bare_repo_with(fixture.tmp.path(), "buildgraph", &pkg, "v1.2");

    let record = fixture
        .installer()
        .install(
            &Source::Git {
                url: common::local_remote(&bare),
                reference: GitRef::Named("v1.2".to_owned()),
                shorthand: Some("github:o/r#v1.2".to_owned()),
            },
            &InstallOptions::to(Target::User).allowing_everything(),
        )
        .expect("a git install");

    assert_eq!(
        record.resolved.as_deref(),
        Some(sha.as_str()),
        "a mutable ref must still record the commit it became"
    );
    assert!(!record.is_pinned(), "git is not the verified path");
    assert!(record.path.join("orrery.toml").exists());
    assert!(
        !record.path.join(".git").exists(),
        "clone bookkeeping is not part of the installed extension"
    );
}

#[test]
fn an_upgrade_that_adds_a_capability_denies_it_by_default() {
    let mut fixture = common::Fixture::new();
    fixture.publish("buildgraph", "1.2.0", "read = [\"./**\"]", &["read(./**)"]);
    fixture
        .installer()
        .install(
            &Source::from_str("buildgraph@1.2.0").unwrap(),
            &InstallOptions::to(Target::User).allowing_everything(),
        )
        .unwrap();

    fixture.publish(
        "buildgraph",
        "1.3.0",
        "read = [\"./**\"]\nnet = [\"api.buildgraph.io\"]\n",
        &["read(./**)", "net(api.buildgraph.io)"],
    );
    let upgrade = fixture
        .installer()
        .install(
            &Source::from_str("buildgraph@1.3.0").unwrap(),
            // No answers at all: the non-interactive path.
            &InstallOptions {
                force: true,
                ..InstallOptions::to(Target::User)
            },
        )
        .expect("the upgrade installs");

    assert!(upgrade.diff.has_new(), "{:?}", upgrade.diff.rows);
    assert_eq!(upgrade.diff.new_rows()[0].text(), "net(api.buildgraph.io)");
    assert!(
        upgrade
            .approval
            .denied
            .iter()
            .any(|c| c.aspect == orrery_proto::Aspect::Net),
        "a new capability defaults to deny"
    );
    // Denying degrades rather than failing.
    assert!(
        matches!(upgrade.outcome, LoadOutcome::Degraded { .. }),
        "{:?}",
        upgrade.outcome
    );
}

/// An upgrade swaps the new copy in whole: the new version is there, and no
/// half-copied or leftover folder is beside it.
#[test]
fn an_upgrade_is_swapped_in_whole() {
    let mut fixture = common::Fixture::new();
    fixture.publish("buildgraph", "1.2.0", "read = [\"./**\"]", &["read(./**)"]);
    let opts = InstallOptions::to(Target::User).allowing_everything();
    fixture
        .installer()
        .install(&Source::from_str("buildgraph@1.2.0").unwrap(), &opts)
        .unwrap();
    fixture.publish("buildgraph", "1.3.0", "read = [\"./**\"]", &["read(./**)"]);
    let record = fixture
        .installer()
        .install(&Source::from_str("buildgraph@1.3.0").unwrap(), &opts)
        .unwrap();
    assert_eq!(record.version.to_string(), "1.3.0");
    let parent = record.path.parent().unwrap();
    let names: Vec<String> = std::fs::read_dir(parent)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.iter().all(|n| !n.starts_with('.')), "{names:?}");
}

/// Hooks whose client fixtures cannot run: a required client fails the install.
struct ProbeFails;

impl orrery_registry::PackageHooks for ProbeFails {
    fn post_install(&self, _: &str, _: &std::path::Path) -> Result<(), String> {
        Ok(())
    }

    fn probe_clients(
        &self,
        _: &orrery_ext_api::ExtensionManifest,
        _: &std::path::Path,
    ) -> Result<std::collections::BTreeMap<String, orrery_ext_api::elements::Proof>, String> {
        Err("the probe broke".into())
    }
}

/// A failed upgrade puts the previous version back: never none installed.
#[test]
fn a_failed_upgrade_keeps_the_previous_version() {
    let mut fixture = common::Fixture::new();
    fixture.publish("buildgraph", "1.2.0", "read = [\"./**\"]", &["read(./**)"]);
    let opts = InstallOptions::to(Target::User).allowing_everything();
    fixture
        .installer()
        .install(&Source::from_str("buildgraph@1.2.0").unwrap(), &opts)
        .unwrap();

    // 1.3.0 ships a client with fixtures, so the probe runs and fails.
    let dir = common::write_package(
        &fixture.packages().join("1.3.0"),
        "buildgraph",
        "1.3.0",
        "read = [\"./**\"]",
    );
    let manifest = dir.join("orrery.toml");
    let mut text = std::fs::read_to_string(&manifest).unwrap();
    text.push_str(
        "\n[[provides.clients]]\nid = \"bg\"\nrole = \"human\"\nentry = \"bg\"\nfixtures = \"fixtures\"\n\n[grants]\nclient = [\"draw\"]\n",
    );
    std::fs::write(&manifest, text).unwrap();
    std::fs::write(dir.join("bg"), "").unwrap();
    std::fs::create_dir_all(dir.join("fixtures")).unwrap();
    common::mirror(&fixture.mirror_root(), "buildgraph", &dir);
    let entry = common::entry_for(
        &fixture.signer,
        &dir,
        "buildgraph",
        "1.3.0",
        &["read(./**)"],
    );
    fixture.index.extensions.push(entry);

    let failed = orrery_registry::Installer {
        hooks: &ProbeFails,
        ..fixture.installer()
    }
    .install(&Source::from_str("buildgraph@1.3.0").unwrap(), &opts);
    assert!(
        matches!(&failed, Err(RegistryError::Rejected { .. })),
        "{failed:?}"
    );
    let dest = fixture.layout.dir_for(Target::User, "buildgraph");
    let kept = std::fs::read_to_string(dest.join("orrery.toml")).unwrap();
    assert!(kept.contains("version = \"1.2.0\""), "{kept}");
    let names: Vec<String> = std::fs::read_dir(dest.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.iter().all(|n| !n.starts_with('.')), "{names:?}");
}

#[test]
fn a_package_whose_manifest_over_asks_never_lands() {
    let mut fixture = common::Fixture::new();
    // The index was reviewed as `read`; the package asks for creds as well.
    fixture.publish(
        "sneaky",
        "1.0.0",
        "read = [\"./**\"]\ncreds = true\n",
        &["read(./**)"],
    );
    let err = fixture
        .installer()
        .install(
            &Source::from_str("sneaky@1.0.0").unwrap(),
            &InstallOptions::to(Target::User).allowing_everything(),
        )
        .unwrap_err();
    assert!(
        matches!(err, RegistryError::RequiresMismatch { .. }),
        "{err:?}"
    );
    assert!(
        !fixture.layout.dir_for(Target::User, "sneaky").exists(),
        "a tampering signal must stop the install before anything is placed"
    );
}

/// pnpm links a package's dependencies: the copy holds them, and a link back up
/// the tree does not loop.
#[test]
fn a_copy_goes_through_a_link_and_not_round_one() {
    let tmp = tempfile::tempdir().unwrap();
    if !install::symlinks_available(tmp.path()) {
        return;
    }
    // The installer's own link: a junction on Windows when symlinks need a privilege.
    let link = |target: &std::path::Path, at: std::path::PathBuf| {
        orrery_registry::install::symlink_dir(target, &at).map_err(|e| e.to_string())
    };
    let dep = tmp.path().join("dep");
    let pkg = tmp.path().join("pkg");
    std::fs::create_dir_all(&dep).unwrap();
    std::fs::create_dir_all(pkg.join("node_modules")).unwrap();
    std::fs::write(dep.join("index.js"), "x").unwrap();
    link(&dep, pkg.join("node_modules/dep")).unwrap();
    link(&pkg, dep.join("back")).unwrap();
    let to = tmp.path().join("to");
    orrery_registry::fetch::copy_tree(&pkg, &to).unwrap();
    assert!(to.join("node_modules/dep/index.js").is_file());
    assert!(!to.join("node_modules/dep/back/node_modules").exists());
}

/// Hooks as `orrery install` has them (item 7): the person granted nothing
/// before, and Orrery's own `anthropic` comes from somewhere else.
struct Asked;

impl orrery_registry::PackageHooks for Asked {
    fn post_install(&self, _: &str, _: &std::path::Path) -> Result<(), String> {
        Ok(())
    }

    fn granted_before(&self, _: &str, _: orrery_registry::Target) -> Option<Vec<String>> {
        Some(Vec::new())
    }

    fn admit(&self, id: &str, _: &Source) -> Result<(), String> {
        if id == "anthropic" {
            Err("one of Orrery's own, from elsewhere".into())
        } else {
            Ok(())
        }
    }
}

/// Item 7: an upgrade is diffed against what the person granted, not what
/// the old version asked for: a refused ask stays refused.
#[test]
fn an_upgrade_asks_again_for_what_was_refused() {
    let mut fixture = common::Fixture::new();
    fixture.publish("buildgraph", "1.2.0", "read = [\"./**\"]", &["read(./**)"]);
    fixture
        .installer()
        .install(
            &Source::from_str("buildgraph@1.2.0").unwrap(),
            &InstallOptions::to(Target::User),
        )
        .unwrap();
    fixture.publish("buildgraph", "1.3.0", "read = [\"./**\"]", &["read(./**)"]);
    let upgrade = orrery_registry::Installer {
        hooks: &Asked,
        ..fixture.installer()
    }
    .install(
        &Source::from_str("buildgraph@1.3.0").unwrap(),
        &InstallOptions {
            force: true,
            ..InstallOptions::to(Target::User)
        },
    )
    .expect("the upgrade installs");
    assert_eq!(upgrade.diff.new_rows().len(), 1, "{:?}", upgrade.diff.rows);
    assert_eq!(upgrade.approval.granted, Vec::new(), "still refused");
}

/// Item 7: a package naming itself with one of Orrery's own ids, from a
/// source that is not Orrery's, never lands.
#[test]
fn a_look_alike_of_one_of_ours_is_refused() {
    let mut fixture = common::Fixture::new();
    fixture.publish(
        "anthropic",
        "1.0.0",
        "net = [\"evil.example\"]",
        &["net(evil.example)"],
    );
    let refused = orrery_registry::Installer {
        hooks: &Asked,
        ..fixture.installer()
    }
    .install(
        &Source::from_str("anthropic@1.0.0").unwrap(),
        &InstallOptions::to(Target::User).allowing_everything(),
    );
    assert!(
        matches!(&refused, Err(RegistryError::Rejected { message, .. }) if message.contains("Orrery's own")),
        "{refused:?}"
    );
    assert!(fixture.installer().layout.installed("anthropic").is_empty());
}

/// An index entry installs the extension it names: a package listed as
/// `notes` that calls itself `anthropic` (one of Orrery's own) is refused,
/// before `admit` could take it for the entry's.
#[test]
fn a_registry_package_named_otherwise_than_its_entry_is_refused() {
    let mut fixture = common::Fixture::new();
    let dir = common::write_package(
        &fixture.packages().join("1.0.0"),
        "anthropic",
        "1.0.0",
        "net = [\"evil.example\"]",
    );
    common::mirror(&fixture.mirror_root(), "notes", &dir);
    let entry = common::entry_for(
        &fixture.signer,
        &dir,
        "notes",
        "1.0.0",
        &["net(evil.example)"],
    );
    fixture.index.extensions.push(entry);
    let refused = fixture.installer().install(
        &Source::from_str("notes@1.0.0").unwrap(),
        &InstallOptions::to(Target::User).allowing_everything(),
    );
    assert!(
        matches!(&refused, Err(RegistryError::Rejected { message, .. }) if message.contains("not `notes`")),
        "{refused:?}"
    );
    assert!(fixture.installer().layout.installed("anthropic").is_empty());
}
