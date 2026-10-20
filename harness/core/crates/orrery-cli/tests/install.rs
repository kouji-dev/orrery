//! `orrery install` and `orrery remove`, as bare top-level verbs.
//!
//! Plan 17 task 7, amended by plan 15's Architecture section. Every test runs
//! with a **sandboxed home**, so nothing here can reach the developer's own
//! `~/.orrery`, and nothing here touches the network: the only sources
//! exercised from the binary are a local path and a bare registry name whose
//! index is on a closed loopback port. The remote index itself is driven in
//! `tests/publish.rs`, against a local HTTP server.

mod common;

use std::path::Path;

use common::{args, quiet};

/// The binary, with a **sandboxed home** and a working directory.
///
/// `orrery install ./x` resolves the path against the process's working
/// directory, the way a person typing it expects — so a test that installs a
/// relative path has to run from somewhere, and says where.
fn run(home: &Path, cwd: &Path, argv: &[String]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(argv)
        .current_dir(cwd)
        .env("COLUMNS", "100")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

/// A package on disk: a manifest and a file.
fn package(root: &Path, id: &str, version: &str, requires: &str) -> std::path::PathBuf {
    let dir = root.join(id);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("orrery.toml"),
        format!(
            "api = \"orrery-ext/1\"\nruntime = \"native\"\n\n[extension]\nid = \"{id}\"\nversion = \"{version}\"\n\n[provides]\ntools = [\"build\"]\n\n[requires]\n{requires}\n"
        ),
    )
    .unwrap();
    std::fs::write(dir.join("src/lib.rs"), "// an extension\n").unwrap();
    dir
}

#[test]
fn a_local_path_installs_into_the_user_layer() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let pkg = package(work.path(), "buildgraph", "1.2.0", "read = [\"./**\"]");

    let out = run(
        home.path(),
        work.path(),
        &args(
            &quiet(work.path()),
            &[
                "install",
                &format!("./{}", relative(&pkg, work.path())),
                "--yes",
            ],
        ),
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stdout: {stdout}\nstderr: {stderr}");

    let landed = home.path().join(".orrery/extensions/buildgraph");
    assert!(landed.join("orrery.toml").exists(), "{stdout}");
    assert!(stdout.contains("user layer"), "{stdout}");

    // A local path is not the registry, so it is visibly unpinned.
    assert!(stdout.contains("UNPINNED"), "{stdout}");

    // And `remove` takes it away again.
    let out = run(
        home.path(),
        work.path(),
        &args(&quiet(work.path()), &["remove", "buildgraph"]),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!landed.exists());
}

#[test]
fn the_workspace_layer_is_a_flag() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let pkg = package(work.path(), "buildgraph", "1.2.0", "read = [\"./**\"]");

    let out = run(
        home.path(),
        work.path(),
        &args(
            &quiet(work.path()),
            &[
                "install",
                &format!("./{}", relative(&pkg, work.path())),
                "--to",
                "workspace",
                "--yes",
            ],
        ),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        work.path()
            .join(".orrery/extensions/buildgraph/orrery.toml")
            .exists()
    );
    assert!(!home.path().join(".orrery/extensions/buildgraph").exists());
}

#[test]
fn remove_across_two_layers_asks_rather_than_guessing() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let pkg = package(work.path(), "buildgraph", "1.2.0", "read = [\"./**\"]");
    let source = format!("./{}", relative(&pkg, work.path()));

    for layer in ["user", "workspace"] {
        let out = run(
            home.path(),
            work.path(),
            &args(
                &quiet(work.path()),
                &["install", &source, "--to", layer, "--yes"],
            ),
        );
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let out = run(
        home.path(),
        work.path(),
        &args(&quiet(work.path()), &["remove", "buildgraph"]),
    );
    assert_eq!(
        out.status.code(),
        Some(2),
        "an ambiguous remove is a usage error"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("user"), "{stderr}");
    assert!(stderr.contains("workspace"), "{stderr}");
    assert!(
        out.stdout.is_empty(),
        "stdout is data, and nothing was removed"
    );

    // Naming one removes exactly that one.
    let out = run(
        home.path(),
        work.path(),
        &args(
            &quiet(work.path()),
            &["remove", "buildgraph", "--from", "workspace"],
        ),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(home.path().join(".orrery/extensions/buildgraph").exists());
}

/// A user `[registry] index` on a port nothing listens on: a bare name must
/// fetch an index, and must not reach the network in a test.
const CLOSED_INDEX: &str = "http://127.0.0.1:1/orrery/index.toml";
const SOME_KEY: &str = "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c";

fn user_index_on_a_closed_port(home: &Path) {
    let dir = home.join(".orrery");
    std::fs::create_dir_all(&dir).expect("the user layer");
    std::fs::write(
        dir.join("config.toml"),
        format!("[registry]\nindex = \"{CLOSED_INDEX}\"\nkey = \"{SOME_KEY}\"\n"),
    )
    .expect("config.toml");
}

#[test]
fn a_bare_name_names_the_index_and_never_another_host() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    user_index_on_a_closed_port(home.path());
    let out = run(
        home.path(),
        work.path(),
        &args(&quiet(work.path()), &["install", "buildgraph"]),
    );
    // The transport failed: 6, naming the index it tried.
    assert_eq!(out.status.code(), Some(6));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains(CLOSED_INDEX), "{stderr}");
    assert!(
        !stderr.contains("crates.io"),
        "a bare name must not fall through to another host: {stderr}"
    );
}

#[test]
fn a_denied_capability_is_denied_by_default_and_the_install_still_lands() {
    // The non-interactive rule: without `--yes`, nothing is granted. The
    // extension still installs — a denial degrades, it does not fail.
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let pkg = package(work.path(), "buildgraph", "1.2.0", "read = [\"./**\"]");

    let out = run(
        home.path(),
        work.path(),
        &args(
            &quiet(work.path()),
            &["install", &format!("./{}", relative(&pkg, work.path()))],
        ),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        home.path()
            .join(".orrery/extensions/buildgraph/orrery.toml")
            .exists()
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--yes"), "{stderr}");
    assert!(
        stderr.contains("read"),
        "the lost capability is named: {stderr}"
    );
}

#[test]
fn install_and_remove_are_no_longer_under_ext() {
    // They moved to the top level; `ext` keeps the things that are not
    // everyday actions.
    let work = tempfile::tempdir().unwrap();
    for sub in ["install", "remove"] {
        let out = run(
            work.path(),
            work.path(),
            &args(&quiet(work.path()), &["ext", sub, "buildgraph"]),
        );
        assert_eq!(
            out.status.code(),
            Some(2),
            "`orrery ext {sub}` should no longer parse"
        );
    }
    // And `ext list` and `ext test` still do.
    let out = run(
        work.path(),
        work.path(),
        &args(&quiet(work.path()), &["ext", "--help"]),
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("list"), "{stdout}");
    assert!(stdout.contains("test"), "{stdout}");
    assert!(!stdout.contains("install"), "{stdout}");
}

/// A path relative to the workspace, forward-slashed, so `./x` is what the
/// binary is handed.
fn relative(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
        .replace('\\', "/")
}

/// `--yes` grants, so nothing was denied, so the install must not say anything
/// was.
///
/// It did: `orrery install ./node-hello --to user --yes` printed "1 capability
/// request(s) were denied by default; pass --yes to grant them" **after** --yes
/// had been passed, and then succeeded. The line counted the defaults rather
/// than the decision, which is a sentence about a code path that did not run —
/// and the kind of line that makes a person doubt an install that worked.
#[test]
fn passing_yes_does_not_then_ask_for_yes() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let pkg = package(work.path(), "granted", "0.1.0", "read = [\"./**\"]");

    let out = run(
        home.path(),
        work.path(),
        &args(
            &quiet(work.path()),
            &[
                "install",
                &format!("./{}", relative(&pkg, work.path())),
                "--to",
                "user",
                "--yes",
            ],
        ),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("pass --yes"), "--yes was passed: {stderr}");
    assert!(
        !stderr.contains("denied by default"),
        "and nothing was denied by default: {stderr}"
    );
}

/// A managed layer that names a **remote** index and refuses everything else.
fn managed_remote(home: &Path) {
    let dir = home.join("ProgramData").join("Orrery");
    std::fs::create_dir_all(&dir).expect("the managed directory");
    std::fs::write(
        dir.join("managed.toml"),
        format!(
            "[registry]\nindex = \"https://127.0.0.1:1/orrery/index.toml\"\nkey = \"{SOME_KEY}\"\n\
             unpinned = \"refuse\"\n"
        ),
    )
    .expect("managed.toml");
}

/// DEFECT: a refused install recorded nothing.
///
/// A refused **load** is in `orrery ledger` — a round 9 fix. A refused
/// *install* exited 4 with a good message and left no trace at all: `ledger`,
/// `ledger --stream load` and `ledger --subject ext:buildgraph` all said
/// nothing recorded. Section 8 phase 3 is "every decision is logged", and a
/// refusal to install is a decision.
#[test]
fn a_refused_install_is_in_the_ledger() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    managed_remote(home.path());
    package(work.path(), "buildgraph", "1.0.0", "read = [\"./**\"]");
    let state = work.path().join(".orrery");

    let refused = run(
        home.path(),
        work.path(),
        &[
            "--workspace".to_owned(),
            work.path().display().to_string(),
            "--state-dir".to_owned(),
            state.display().to_string(),
            "install".to_owned(),
            "./buildgraph".to_owned(),
            "--yes".to_owned(),
        ],
    );
    assert_eq!(
        refused.status.code(),
        Some(4),
        "the refusal itself still works: {}",
        String::from_utf8_lossy(&refused.stderr)
    );

    for narrowing in [
        vec!["ledger"],
        vec!["ledger", "--stream", "load"],
        vec!["ledger", "--subject", "ext:buildgraph"],
    ] {
        let mut argv = vec![
            "--workspace".to_owned(),
            work.path().display().to_string(),
            "--state-dir".to_owned(),
            state.display().to_string(),
        ];
        argv.extend(narrowing.iter().map(|s| (*s).to_owned()));
        let out = run(home.path(), work.path(), &argv);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("buildgraph"),
            "`orrery {}` must show the refusal: {stdout}{}",
            narrowing.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            stdout.contains("managed.toml") || stdout.contains("skipped"),
            "…as the refusal it was: {stdout}"
        );
    }
}

/// DEFECT: `orrery install <bare-name>` under a managed **remote** index
/// answered `not in the registry index <url>` instantly, with no fetch. It
/// stated a fact it had not checked. The index is fetched now (decision 0065);
/// when the fetch fails it says that, never that it looked.
#[test]
fn a_remote_index_that_cannot_be_fetched_says_so_rather_than_that_it_looked() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    managed_remote(home.path());

    let out = run(
        home.path(),
        work.path(),
        &args(&quiet(work.path()), &["install", "buildgraph"]),
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("not in the registry index"),
        "it did not look, so it must not say it did: {stderr}"
    );
    assert!(
        stderr.contains("could not fetch the registry index https://127.0.0.1:1/orrery/index.toml"),
        "it says what actually happened, naming the index: {stderr}"
    );
    assert!(
        stderr.contains("--index"),
        "…and names the local path that does work: {stderr}"
    );
}

/// DEFECT: `install` took `crate:`, the index took `crates-io:`, and neither
/// took the other's word for the same concept. One vocabulary.
#[test]
fn one_vocabulary_for_a_crates_io_source() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();

    for spelling in ["crate:orrery-ext-x", "crates-io:orrery-ext-x"] {
        let out = run(
            home.path(),
            work.path(),
            &args(&quiet(work.path()), &["install", spelling]),
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !stderr.contains("is not an install source"),
            "`{spelling}` is one of the vocabulary: {stderr}"
        );
    }
}

/// DEFECT: `install` accepted `./path` and refused the absolute path it
/// resolves to. A path is a path.
#[test]
fn an_absolute_path_installs() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let pkg = package(work.path(), "buildgraph", "1.0.0", "read = [\"./**\"]");

    let out = run(
        home.path(),
        work.path(),
        &args(
            &quiet(work.path()),
            &["install", &pkg.display().to_string(), "--yes"],
        ),
    );
    assert!(
        out.status.success(),
        "an absolute path is a path: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
