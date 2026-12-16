//! `orrery install` and `orrery remove`, as bare top-level verbs.
//!
//! Plan 17 task 7, amended by plan 15's Architecture section. Every test runs
//! with a **sandboxed home**, so nothing here can reach the developer's own
//! `~/.orrery`, and nothing here touches the network: the only sources
//! exercised from the binary are a local path and a bare registry name whose
//! index is on a closed loopback port. The remote index itself is driven in
//! `tests/index_fetch.rs`, against a local HTTP server.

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

/// `remove` keeps `[extensions.<id>]` in the user config; `--purge-config` deletes that table and nothing else.
#[test]
fn remove_keeps_the_configuration_unless_purge_config_is_passed() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let config = home.path().join(".orrery/config.toml");
    let install = |id: &str| {
        let pkg = package(work.path(), id, "1.2.0", "read = [\"./**\"]");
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
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    install("buildgraph");
    install("changelog");
    // The install wrote each one's table (its answers); one it did not is added by hand.
    let mut text = std::fs::read_to_string(&config).unwrap_or_default();
    for id in ["buildgraph", "changelog"] {
        if !text.contains(&format!("[extensions.{id}")) {
            text.push_str(&format!("\n[extensions.{id}]\nenabled = true\n"));
        }
    }
    std::fs::write(&config, text).unwrap();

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
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(text.contains("[extensions.buildgraph"), "kept: {text}");

    let out = run(
        home.path(),
        work.path(),
        &args(
            &quiet(work.path()),
            &["remove", "changelog", "--purge-config"],
        ),
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("its configuration removed from"),
        "{stdout}"
    );
    assert!(!home.path().join(".orrery/extensions/changelog").exists());
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(!text.contains("[extensions.changelog"), "purged: {text}");
    assert!(
        text.contains("[extensions.buildgraph"),
        "another's table stays: {text}"
    );
}

/// Each step on stderr as it starts, in order and once each; a folder downloads nothing, so it says no download.
#[test]
fn each_step_is_a_stderr_line_in_order() {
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
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    let steps: Vec<&str> = stderr
        .lines()
        .filter_map(|l| l.strip_prefix("orrery: "))
        .filter_map(|l| l.split_whitespace().next())
        .filter(|v| ["downloading", "verifying", "installing"].contains(v))
        .collect();
    assert_eq!(steps, ["verifying", "installing"], "{stderr}");
    assert!(
        stderr.contains("orrery: verifying ") && stderr.contains('…'),
        "{stderr}"
    );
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
    // Audit #7: the answer is kept, and nobody said yes, so its program was not
    // started to learn its offers.
    let config = std::fs::read_to_string(home.path().join(".orrery/config.toml")).unwrap();
    assert!(config.contains("granted = []"), "{config}");
    assert!(
        stderr.contains("buildgraph was not started: nobody said yes"),
        "{stderr}"
    );
    assert!(
        !home.path().join(".orrery/cache/offers").exists(),
        "nothing was started: {stderr}"
    );
}

/// Item 7: a package from a folder that names itself with one of Orrery's
/// own ids is refused, and nothing lands.
#[test]
fn a_look_alike_of_one_of_ours_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let pkg = ours_pkg(work.path(), "anthropic");
    let out = run_ours(
        home.path(),
        work.path(),
        &["install", &pkg.display().to_string(), "--yes"],
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("one of Orrery's own"), "{stderr}");
    assert!(!home.path().join(".orrery/extensions/anthropic").exists());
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
    // No `install` subcommand (the word may appear in a description).
    assert!(
        !stdout
            .lines()
            .any(|l| l.trim_start().starts_with("install ")),
        "{stdout}"
    );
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

/// `install` runs the package once, so what it offers is kept under the user's
/// cache by its executable's hash (decision 0066 §8) and a session need not
/// start it to know. No `node`, no offer to keep: skipped, as elsewhere.
#[test]
fn installing_a_node_package_keeps_what_it_offers() {
    let node = std::process::Command::new("node")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !node {
        eprintln!("skipped: no `node` on PATH");
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let pkg = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/examples/node-hello");

    let out = run(
        home.path(),
        work.path(),
        &args(
            &quiet(work.path()),
            &[
                "install",
                &pkg.display().to_string(),
                "--to",
                "user",
                "--yes",
            ],
        ),
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");

    let offers = home.path().join(".orrery/cache/offers");
    let kept: Vec<String> = std::fs::read_dir(&offers)
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(
        kept.iter()
            .any(|n| n.starts_with("hello-") && n.ends_with(".json")),
        "no offer kept under {}: {kept:?}\n{stderr}",
        offers.display()
    );
}

/// A managed layer that names a **remote** index and refuses everything else.
fn managed_remote(home: &Path) -> common::Managed {
    common::managed(
        home,
        &format!(
            "[registry]\nindex = \"https://127.0.0.1:1/orrery/index.toml\"\nkey = \"{SOME_KEY}\"\n\
             unpinned = \"refuse\"\n"
        ),
    )
}

/// DEFECT: a refused install recorded nothing.
///
/// A refused **load** is in `orrery ledger` — a round 9 fix. A refused
/// *install* exited 4 with a good message and left no trace at all: `ledger`,
/// `ledger --stream load` and `ledger --subject ext:buildgraph` all said
/// nothing recorded. Section 8 phase 3 is "every decision is logged", and a
/// refusal to install is a decision.
#[test]
#[cfg_attr(
    not(windows),
    ignore = "off Windows the managed layer is one system file: run alone, in order (see test.yml)"
)]
fn a_refused_install_is_in_the_ledger() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let _managed = managed_remote(home.path());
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
#[cfg_attr(
    not(windows),
    ignore = "off Windows the managed layer is one system file: run alone, in order (see test.yml)"
)]
fn a_remote_index_that_cannot_be_fetched_says_so_rather_than_that_it_looked() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let _managed = managed_remote(home.path());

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

/// Decision 0104 §2: `crate:` / `crates-io:` are no longer install sources;
/// the refusal names what replaces them, and nothing is fetched.
#[test]
fn crate_is_no_longer_an_install_source() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();

    for spelling in ["crate:orrery-ext-x", "crates-io:orrery-ext-x"] {
        let out = run(
            home.path(),
            work.path(),
            &args(&quiet(work.path()), &["install", spelling]),
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_ne!(out.status.code(), Some(0), "`{spelling}`: {stderr}");
        assert!(
            stderr.contains("no longer an install source") && stderr.contains("github:owner/repo"),
            "`{spelling}` names the replacement: {stderr}"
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

/// One of ours: a node manifest, staged in the extensions folder `under`.
fn ours_pkg(under: &Path, id: &str) -> std::path::PathBuf {
    let dir = under.join(id);
    std::fs::create_dir_all(&dir).expect("the extension folder");
    std::fs::write(
        dir.join("orrery.toml"),
        format!(
            "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n\
             [extension]\nid = \"{id}\"\nversion = \"1.0.0\"\n\n\
             [provides]\ntools = [\"graph\"]\n\n[requires]\nread = [\"./**\"]\n"
        ),
    )
    .expect("the manifest");
    dir
}

/// [`run`], for string literals.
fn run_ours(home: &Path, cwd: &Path, argv: &[&str]) -> std::process::Output {
    let argv: Vec<String> = argv.iter().map(|a| (*a).to_owned()).collect();
    run(home, cwd, &argv)
}

/// Decision 0069 §6: `remove` on one of ours in the user layer turns it off by
/// the config key and never deletes its folder; `ext list` shows it disabled;
/// `install` turns it back on by the same key, without a fetch.
#[test]
fn remove_turns_one_of_ours_off_and_install_turns_it_back_on() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    let folder = ours_pkg(&home.path().join(".orrery").join("extensions"), "theme");
    let config = home.path().join(".orrery").join("config.toml");

    let out = run_ours(home.path(), work.path(), &["remove", "theme"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("turned off"), "{stdout}");
    assert!(
        folder.join("orrery.toml").is_file(),
        "the folder is not deleted"
    );
    let text = std::fs::read_to_string(&config).expect("the user config is written");
    assert!(text.contains("enabled = false"), "{text}");

    let listed = run_ours(home.path(), work.path(), &["ext", "list", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&listed.stdout).expect("JSON");
    let row = v["extensions"]
        .as_array()
        .and_then(|rows| rows.iter().find(|r| r["id"] == "theme"))
        .unwrap_or_else(|| panic!("not listed: {v}"));
    assert_eq!(row["state"], "disabled", "{row}");

    let out = run_ours(home.path(), work.path(), &["install", "theme"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("turned on"), "{stdout}");
    let text = std::fs::read_to_string(&config).expect("the user config");
    assert!(text.contains("enabled = true"), "{text}");

    let listed = run_ours(home.path(), work.path(), &["ext", "list", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&listed.stdout).expect("JSON");
    let row = v["extensions"]
        .as_array()
        .and_then(|rows| rows.iter().find(|r| r["id"] == "theme"))
        .unwrap_or_else(|| panic!("not listed: {v}"));
    assert_ne!(row["state"], "disabled", "back on: {row}");
}

/// Removing a workspace copy of one of ours removes that copy only: ours in
/// the user layer shows again, and the output says it is in use.
#[test]
fn removing_a_shadowing_workspace_copy_leaves_ours_in_use() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    let folder = ours_pkg(&home.path().join(".orrery").join("extensions"), "theme");
    let install = ours_pkg(&work.path().join(".orrery").join("extensions"), "theme");

    let out = run_ours(
        home.path(),
        work.path(),
        &["remove", "theme", "--from", "workspace"],
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("removed"), "{stdout}");
    assert!(stdout.contains("is in use again"), "{stdout}");
    assert!(!install.exists(), "the install is removed");
    assert!(folder.join("orrery.toml").is_file(), "our folder stays");
}

/// The terminal client is refused, naming why, and nothing is written.
#[test]
fn the_terminal_client_is_not_removed() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    let folder = ours_pkg(&home.path().join(".orrery").join("extensions"), "ratatui");

    let out = run_ours(home.path(), work.path(), &["remove", "ratatui"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("not removed"), "{stderr}");
    assert!(folder.join("orrery.toml").is_file(), "the folder stays");
    assert!(
        !home.path().join(".orrery").join("config.toml").exists(),
        "no key is written for a refused removal"
    );
}

/// Audit #7: what was granted is kept in config, per target, and a copy that only
/// takes one of Orrery's own names is refused, `--force` or not.
#[test]
fn the_answers_are_kept_and_a_look_alike_is_refused_even_with_force() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let shipped = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    // A process extension, so `ext list` weighs its grants (a runtime this build has no host for is `skipped`).
    let process = |root: &Path, version: &str| {
        let dir = root.join("anthropic");
        std::fs::create_dir_all(&dir).unwrap();
        for exe in ["prog", "prog.exe"] {
            std::fs::write(dir.join(exe), b"").unwrap();
        }
        std::fs::write(
            dir.join("orrery.toml"),
            format!(
                "[extension]\napi = \"orrery-ext/1\"\nname = \"anthropic\"\nversion = \"{version}\"\nruntime = \"process\"\n\n\
                 [provides]\ntools = [\"t\"]\n\n[process]\ncommand = \"./prog\"\n\n\
                 [requires]\nnet = [\"api.anthropic.com\"]\ncreds = [\"anthropic\"]\n"
            ),
        )
        .unwrap();
        dir
    };
    let ours = process(shipped.path(), "1.0.0");
    let theirs = process(elsewhere.path(), "1.0.1");
    std::fs::create_dir_all(home.path().join(".orrery")).unwrap();
    let sources = shipped.path().display().to_string().replace('\\', "/");
    std::fs::write(
        home.path().join(".orrery/config.toml"),
        format!("[registry]\nextensionSources = [\"{sources}\"]\n"),
    )
    .unwrap();
    let config = || std::fs::read_to_string(home.path().join(".orrery/config.toml")).unwrap();
    let install = |pkg: &Path, extra: &[&str]| {
        let mut rest = vec!["install", pkg.to_str().unwrap(), "--yes"];
        rest.extend_from_slice(extra);
        run(home.path(), work.path(), &args(&quiet(work.path()), &rest))
    };

    let listed = || {
        let out = run(
            home.path(),
            work.path(),
            &args(&quiet(work.path()), &["ext", "list"]),
        );
        let text = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        text.lines()
            .find(|l| l.starts_with("anthropic "))
            .unwrap_or_default()
            .to_owned()
    };
    let out = install(&ours, &[]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        listed().contains("stopped"),
        "ours, as granted: {}",
        listed()
    );
    let cfg = config();
    assert!(
        cfg.contains("granted = [")
            && cfg.contains("net(api.anthropic.com)")
            && cfg.contains("creds(anthropic)"),
        "{cfg}"
    );
    assert!(!cfg.contains("official"), "no such key: {cfg}");

    for extra in [&[][..], &["--force"][..]] {
        let out = install(&theirs, extra);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{extra:?}: {stderr}");
        assert!(stderr.contains("one of Orrery's own"), "{stderr}");
        assert!(
            config().contains("version = \"1.0.0\""),
            "nothing was replaced"
        );
    }
}
