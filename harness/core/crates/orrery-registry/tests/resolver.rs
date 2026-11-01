//! Plan 19 group F: the source vocabulary is data, and a stranger can add to it.
//!
//! `tests/source.rs` is the other half of this file's argument: it pins the five
//! built-in forms and is **unchanged** by this work, which is what "behaviour
//! did not change" means. What is here is only what the seam bought.
//!
//! Offline, like everything else in this crate. The one test that runs a
//! program runs a stub script in a tempdir; nothing opens a socket.

mod common;

use std::path::{Path, PathBuf};

use orrery_registry::source::{HOSTS, ResolverRef, SourceRegistry, SourceResolver};
use orrery_registry::{
    GitRef, GitRunner, InstallOptions, RegistryError, Source, SystemGit, Target,
};

/// Adding a git host is a row in [`HOSTS`], not a branch in a parser.
///
/// The test is written against `gitlab` because `gitlab` is exactly one line of
/// data — if expanding it needed a code path of its own, this could not pass
/// while `github`'s behaviour stayed byte for byte the same.
#[test]
fn a_gitlab_shorthand_expands_without_new_code() {
    let Source::Git {
        url,
        reference,
        shorthand,
    } = "gitlab:owner/repo#v1.2"
        .parse::<Source>()
        .expect("a shorthand")
    else {
        panic!("a host shorthand is a git source");
    };
    assert_eq!(url, "https://gitlab.com/owner/repo.git");
    assert_eq!(reference, GitRef::Named("v1.2".to_owned()));
    assert_eq!(
        shorthand,
        Some("gitlab:owner/repo#v1.2".to_owned()),
        "the audit record shows what the person typed, not what it expanded to"
    );

    // The same refusal shape as every other host, out of the same row.
    let err = "gitlab:owner".parse::<Source>().unwrap_err().to_string();
    assert!(err.contains("`gitlab:owner/repo`"), "{err}");

    // And it really is one row: every shorthand host in the table expands, and
    // none of them is mentioned anywhere else in the parser.
    for (scheme, template) in HOSTS.iter().filter(|(_, t)| t.contains("{repo}")) {
        let source = format!("{scheme}:owner/repo")
            .parse::<Source>()
            .expect(scheme);
        assert_eq!(source.to_string(), format!("{scheme}:owner/repo"));
        let Source::Git { url, .. } = source else {
            panic!("{scheme} is a git source")
        };
        assert_eq!(url, template.replace("{repo}", "owner/repo"));
    }
}

/// A resolver this crate has never heard of, added from outside it.
///
/// Serves `pypi:<name>` out of a local directory, which is what an offline
/// mirror of anything looks like. The point is not PyPI: it is that every line
/// of this lives in the test file, and none of it is in `orrery-registry`.
#[derive(Clone)]
struct PypiResolver {
    mirror: PathBuf,
}

impl SourceResolver for PypiResolver {
    fn schemes(&self) -> &[&str] {
        &["pypi"]
    }

    fn parse(&self, scheme: &str, rest: &str) -> Result<Source, RegistryError> {
        if rest.is_empty() {
            return Err(RegistryError::SourceSyntax {
                input: format!("{scheme}:"),
                message: "a `pypi:` source needs a distribution name".to_owned(),
            });
        }
        Ok(Source::Scheme {
            scheme: scheme.to_owned(),
            rest: rest.to_owned(),
            resolver: ResolverRef::new(self.clone()),
        })
    }

    fn stage(&self, source: &Source, into: &Path) -> Result<(), RegistryError> {
        let Source::Scheme { rest, .. } = source else {
            panic!("a pypi source is a scheme source");
        };
        orrery_registry::fetch::copy_tree(&self.mirror.join(rest), into)
    }
}

#[test]
fn a_stranger_adds_a_scheme() {
    let fixture = common::Fixture::new();

    // The distribution, in a mirror only the stranger's resolver knows about.
    let mirror = fixture.tmp.path().join("pypi");
    common::write_package(
        &mirror,
        "orrery-ext-buildgraph",
        "1.2.0",
        "read = [\"./**\"]",
    );
    let sources = SourceRegistry::builtin().with(PypiResolver {
        mirror: mirror.clone(),
    });

    // 1. The built-in vocabulary does not know it, and says so usefully.
    let err = "pypi:orrery-ext-buildgraph"
        .parse::<Source>()
        .unwrap_err()
        .to_string();
    let (_, listed) = err
        .split_once("it is none of:")
        .expect("the vocabulary: {err}");
    assert!(
        !listed.contains("pypi"),
        "the builtin vocabulary has no business listing it: {listed}"
    );

    // 2. Through a registry that holds the stranger, it parses.
    let source = sources
        .parse("pypi:orrery-ext-buildgraph")
        .expect("a scheme core has never heard of");
    let Source::Scheme { scheme, rest, .. } = &source else {
        panic!("expected a scheme source, got {source:?}");
    };
    assert_eq!(
        (scheme.as_str(), rest.as_str()),
        ("pypi", "orrery-ext-buildgraph")
    );
    assert_eq!(source.label(), "pypi:orrery-ext-buildgraph");
    assert_eq!(source.provisional_id(), "buildgraph");
    assert!(
        !source.is_registry(),
        "a stranger's scheme is unverified, like every other non-registry form"
    );
    assert_eq!(
        sources.parse("pypi:orrery-ext-buildgraph").unwrap(),
        source,
        "parsing the same string twice is the same source"
    );

    // 3. That registry's refusals name it, so a typo gets help rather than a
    //    list the person's own machine knows to be incomplete.
    assert!(
        sources.vocabulary().contains("`pypi:…`"),
        "{}",
        sources.vocabulary()
    );
    assert!(
        sources.parse("pypi:").is_err(),
        "the stranger's own refusal"
    );

    // 4. And it installs: the resolver stages the bytes, and the installer does
    //    everything else it does for any unpinned source.
    let record = fixture
        .installer()
        .install(
            &source,
            &InstallOptions::to(Target::User).allowing_everything(),
        )
        .expect("a stranger's scheme installs");
    assert_eq!(record.ext.as_str(), "orrery-ext-buildgraph");
    assert!(!record.is_pinned(), "nothing outside the index is pinned");
    assert!(record.path.join("orrery.toml").exists());
}

/// Which `git` runs is configuration, not a string literal.
///
/// A machine whose git is a wrapper — credentials, a proxy, a vendored build —
/// was unreachable, because `Command::new("git")` was the only spelling this
/// crate had. The stub here answers `rev-parse` with a sha nothing else would
/// produce, so a pass cannot be the real git succeeding by accident.
#[test]
fn the_git_binary_is_configurable() {
    const STUB_SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    let tmp = tempfile::tempdir().expect("a tempdir");
    let stub = write_git_stub(tmp.path(), STUB_SHA);

    let git = SystemGit::program(stub.to_string_lossy().into_owned());
    assert_eq!(git.binary(), stub.to_string_lossy());
    assert_eq!(
        SystemGit.binary(),
        "git",
        "the default is still the one on PATH"
    );

    // The stub clones nothing, so the directory the later calls run in has to
    // be there already; a real git would have made it.
    let dest = tmp.path().join("dest");
    std::fs::create_dir_all(&dest).expect("a tempdir");

    let resolved = git
        .clone_at(
            "https://git.example.invalid/x/repo.git",
            &GitRef::Named("v1.2".to_owned()),
            &dest,
        )
        .expect("the stub stood in for git");
    assert_eq!(
        resolved, STUB_SHA,
        "the sha came from the program that was configured, not from `git`"
    );

    // The stub recorded every call, so "it ran the right thing" is not inferred
    // from the sha alone.
    let log = std::fs::read_to_string(tmp.path().join("calls.txt")).expect("the stub logged");
    assert!(log.contains("clone"), "{log}");
    assert!(log.contains("checkout"), "{log}");
    assert!(log.contains("rev-parse"), "{log}");
}

/// A program that behaves enough like `git` for [`GitRunner::clone_at`].
///
/// Logs its arguments beside itself and prints a fixed sha. Written for this
/// platform's shell, because the point is that the *program* is configurable,
/// not that this crate ships a portable one.
fn write_git_stub(dir: &Path, sha: &str) -> PathBuf {
    let log = dir.join("calls.txt").display().to_string();
    if cfg!(windows) {
        let stub = dir.join("stub-git.cmd");
        std::fs::write(
            &stub,
            format!("@echo off\r\necho %*>>\"{log}\"\r\necho {sha}\r\n"),
        )
        .expect("a tempdir");
        stub
    } else {
        let stub = dir.join("stub-git.sh");
        std::fs::write(
            &stub,
            format!("#!/bin/sh\necho \"$@\" >> '{log}'\necho {sha}\n"),
        )
        .expect("a tempdir");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755))
                .expect("a tempdir");
        }
        stub
    }
}
