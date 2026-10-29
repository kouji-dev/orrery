//! `.orrery/environment.toml`: roundtrip, merge order, the proposed file.

use std::collections::BTreeMap;

use orrery_runner::manifest::{self, ManifestError};
use orrery_runner::{EnvironmentManifest, Install, Resources, Service, Source, Toolchain};

fn sample() -> EnvironmentManifest {
    EnvironmentManifest {
        image: None,
        test: Some("pnpm test".into()),
        registries: vec!["registry.npmjs.org".into()],
        toolchains: vec![Toolchain {
            tool: "node".into(),
            version: "22".into(),
            dir: ".".into(),
        }],
        installs: vec![Install {
            dir: ".".into(),
            cmd: "pnpm install --frozen-lockfile".into(),
        }],
        services: vec![Service {
            name: "db".into(),
            image: "postgres:16".into(),
            env: BTreeMap::from([("POSTGRES_PASSWORD".into(), "secret".into())]),
        }],
        resources: Resources::default(),
    }
}

#[test]
fn manifest_roundtrips_through_toml() {
    let mut m = sample();
    m.resources.memory = Some("2g".into());
    m.resources.cpus = Some(1.5);
    let text = m.to_toml();
    assert_eq!(EnvironmentManifest::from_toml(&text).unwrap(), m);
}

#[test]
fn manifest_propose_is_stable_and_parses_back() {
    let m = sample();
    let text = manifest::propose(&m);
    let expected = r#"# .orrery/environment.toml: how a session's container is set up.
# Proposed from what Orrery detected in this repo. Edit and commit it;
# this file wins over detection entry by entry.

# false: use only this file, never merge in what is detected.
detect = true
# image = "ghcr.io/kouji-dev/orrery-universal:2026.10"
test = "pnpm test"
# Hosts the installs reach.
registries = ["registry.npmjs.org"]

# Toolchains, per directory (mise switches versions per directory).
[[toolchain]]
tool = "node"
version = "22"
dir = "."

# One install per package root; run once, then cached with the lockfiles.
[[install]]
dir = "."
cmd = "pnpm install --frozen-lockfile"

# Sidecar services, reachable on 127.0.0.1 from the session.
[[service]]
name = "db"
image = "postgres:16"
env = { POSTGRES_PASSWORD = "secret" }

# Limits for this repo, capped by the instance.
# [resources]
# memory = "4g"
# cpus = 2
# pids = 1024
# disk = "20g"
"#;
    assert_eq!(text, expected);
    assert_eq!(manifest::propose(&m), text, "byte-stable");
    assert_eq!(
        EnvironmentManifest::from_toml(&text).unwrap(),
        m,
        "parses back to the same manifest"
    );
}

#[test]
fn manifest_repo_file_wins_entry_by_entry() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("package.json"),
        r#"{"name":"x","scripts":{"test":"jest"}}"#,
    )
    .unwrap();
    std::fs::write(dir.path().join("pnpm-lock.yaml"), "").unwrap();
    std::fs::create_dir_all(dir.path().join(".orrery")).unwrap();
    std::fs::write(
        dir.path().join(manifest::FILE),
        "test = \"pnpm test:ci\"\n[[toolchain]]\ntool = \"node\"\nversion = \"20\"\n[[service]]\nname = \"cache\"\nimage = \"redis:7\"\n",
    )
    .unwrap();
    let r = manifest::resolve(dir.path()).unwrap();
    assert_eq!(r.source, Source::RepoFileAndDetected);
    assert_eq!(r.manifest.test.as_deref(), Some("pnpm test:ci"));
    assert_eq!(r.manifest.toolchains.len(), 1);
    assert_eq!(
        r.manifest.toolchains[0].version, "20",
        "the file's pin replaces the detected one"
    );
    assert_eq!(
        r.manifest.installs[0].cmd, "pnpm install --frozen-lockfile",
        "detected install kept"
    );
    assert_eq!(r.manifest.services[0].name, "cache");

    // detect = false: the file alone.
    std::fs::write(
        dir.path().join(manifest::FILE),
        "detect = false\n[[install]]\ncmd = \"make deps\"\n",
    )
    .unwrap();
    let r = manifest::resolve(dir.path()).unwrap();
    assert_eq!(r.source, Source::RepoFile);
    assert!(r.manifest.toolchains.is_empty());
    assert_eq!(
        r.manifest.installs,
        vec![Install {
            dir: ".".into(),
            cmd: "make deps".into()
        }]
    );
}

#[test]
fn manifest_broken_file_is_an_error_with_the_fix() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".orrery")).unwrap();
    std::fs::write(dir.path().join(manifest::FILE), "[[install]]\ndir = 3\n").unwrap();
    let err = manifest::resolve(dir.path()).unwrap_err();
    assert!(matches!(err, ManifestError::Parse { .. }));
    assert!(err.to_string().contains("fix:"), "{err}");
}

/// A misspelled section is refused, naming the typo, its line and the
/// nearest valid key; it is never silently dropped (the file would then set
/// up nothing it says).
#[test]
fn manifest_unknown_section_is_refused_with_the_nearest_key() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".orrery")).unwrap();
    let text = "detect = false\n\n[[installs]]\ndir = \".\"\ncmd = \"pnpm install\"\n";
    std::fs::write(dir.path().join(manifest::FILE), text).unwrap();
    let err = manifest::resolve(dir.path()).unwrap_err().to_string();
    assert!(
        err.contains("unknown section `[[installs]]` (line 3)"),
        "{err}"
    );
    assert!(err.contains("did you mean `[[install]]`?"), "{err}");
    assert!(err.contains("fix:"), "{err}");

    // The same through the string API, for each kind of mistake.
    let msg = |t: &str| {
        EnvironmentManifest::from_toml(t)
            .unwrap_err()
            .message()
            .to_owned()
    };
    assert!(msg("[resource]\nmemory = \"2g\"\n").contains("did you mean `[resources]`?"));
    assert!(
        msg("tests = \"make\"\n").contains("unknown key `tests` (line 1); did you mean `test`?")
    );
    assert!(msg("[[toolchains]]\ntool = \"node\"\nversion = \"22\"\n").contains("`[[toolchain]]`"));
    assert!(msg("colour = 1\n").contains("the keys are detect, image"));
    // An unknown field inside an entry is refused by the entry, naming the
    // fields it takes.
    let inner = msg("[[install]]\ncommand = \"make\"\n");
    assert!(
        inner.contains("unknown field `command`") && inner.contains("`cmd`"),
        "{inner}"
    );
    // The singular forms still parse.
    assert!(
        EnvironmentManifest::from_toml(
            "[[install]]\ncmd = \"make\"\n[[service]]\nname = \"db\"\nimage = \"postgres:16\"\n"
        )
        .is_ok()
    );
}

#[test]
fn manifest_detected_without_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("go.mod"), "module x\n\ngo 1.23\n").unwrap();
    let r = manifest::resolve(dir.path()).unwrap();
    assert_eq!(r.source, Source::Detected);
    // The proposed file, written by hand, reproduces the same manifest
    // (harness decision 0003: both routes are one).
    std::fs::create_dir_all(dir.path().join(".orrery")).unwrap();
    std::fs::write(
        dir.path().join(manifest::FILE),
        manifest::propose(&r.manifest),
    )
    .unwrap();
    let again = manifest::resolve(dir.path()).unwrap();
    assert_eq!(again.manifest, r.manifest);
}
