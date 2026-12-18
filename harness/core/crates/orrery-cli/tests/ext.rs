//! `orrery ext` — the command plan 06 task 8 was waiting for.
//!
//! Both subcommands here run with **no model, no network and no database**:
//! they go through `orrery_ext_api::testing`, which is the same mock broker an
//! extension author writes their own tests against.

mod common;

use common::orrery;

/// `orrery ext test` answers with no provider named at all — no `--provider`,
/// no key, nothing to reach (plan 06 task 8).
///
/// Round 6 changed what the answer is, not what it costs. The fixture declares
/// `runtime = "native"` and sits on disk, and this build has no host that can
/// load a native extension from a directory — so the honest report is
/// `skipped`, with the reason, and a non-zero exit. It still parses the
/// manifest, still names the tools, and still records zero broker calls.
#[test]
fn test_runs_without_a_model() {
    let dir = tempfile::tempdir().expect("a temporary extension");
    std::fs::write(
        dir.path().join("orrery.toml"),
        "\
api = \"orrery-ext/1\"
runtime = \"native\"

[extension]
id = \"fixture-ext\"
version = \"0.1.0\"

[provides]
tools = [\"hello\"]

[requires]
read = [\"$WORKSPACE/**\"]
",
    )
    .expect("the manifest is writable");

    let out = orrery(&[
        "ext".to_owned(),
        "test".to_owned(),
        dir.path().display().to_string(),
    ]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(1),
        "a native extension on disk is skipped, not passed: {stdout}"
    );
    assert!(
        stdout.contains("skipped") && stdout.contains("compiled in"),
        "…and it says why: {stdout}"
    );
    assert!(stdout.contains("fixture-ext"), "it names it: {stdout}");
    assert!(
        stdout.contains("hello"),
        "…and what it contributes: {stdout}"
    );
    assert!(
        stdout.contains("no model, no network"),
        "…and says what it did not need: {stdout}"
    );
}

/// A manifest that will not parse is a usage error naming the file, not a panic.
#[test]
fn a_broken_manifest_is_usage() {
    let dir = tempfile::tempdir().expect("a temporary extension");
    std::fs::write(dir.path().join("orrery.toml"), "this is not toml = = =")
        .expect("the manifest is writable");
    let out = orrery(&[
        "ext".to_owned(),
        "test".to_owned(),
        dir.path().display().to_string(),
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("panicked"));
}

/// `orrery ext list` reports the first-party set this build has, with what each
/// one contributes.
#[test]
fn list_shows_the_ledger() {
    let out = orrery(&["ext".to_owned(), "list".to_owned()]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let head = stdout.lines().next().unwrap_or_default();
    assert!(
        head.contains("ID") && head.contains("STATE"),
        "the header names the columns: {head}"
    );
    let row = stdout
        .lines()
        .find(|l| l.starts_with("builtin "))
        .unwrap_or_else(|| panic!("the builtin bundle is not listed: {stdout}"));
    assert!(row.contains("stopped"), "not started, so stopped: {row}");
    // What a bundle contributes is not a `ext list` column; `ext show` lists its tools.
    let show = orrery(&["ext".to_owned(), "show".to_owned(), "builtin".to_owned()]);
    let shown = String::from_utf8_lossy(&show.stdout);
    assert_eq!(show.status.code(), Some(0), "{shown}");
    for tool in ["read", "write", "edit", "bash", "grep", "glob"] {
        assert!(shown.contains(tool), "`{tool}` is missing: {shown}");
    }
}

/// Round 5, item 4: `ext test <name>` works on a name, not only a path.
///
/// `orrery ext test builtin` used to fail with `could not read builtin\orrery.toml`,
/// because the argument was only ever treated as a directory. A compiled-in
/// bundle has no `orrery.toml` on disk to point at, so a name has to be a way in.
#[test]
fn test_takes_the_name_of_a_compiled_in_bundle() {
    let out = orrery(&["ext".to_owned(), "test".to_owned(), "builtin".to_owned()]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "stderr was: {stderr}");
    assert!(stdout.contains("builtin"), "it names it: {stdout}");
    assert!(
        stdout.contains("bash"),
        "…and what it contributes: {stdout}"
    );
    assert!(
        stdout.contains("no model, no network"),
        "…and says what it did not need: {stdout}"
    );
}

/// A name nothing answers to is a usage error that says where it looked.
#[test]
fn an_unknown_name_says_where_it_looked() {
    let out = orrery(&[
        "ext".to_owned(),
        "test".to_owned(),
        "no-such-extension".to_owned(),
    ]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("no-such-extension") && err.contains("compiled in"),
        "it says what it looked for and where: {err}"
    );
    assert!(!err.contains("panicked"));
}

/// Round 5, item 4: `ext list` reports the **installed** set, not only the
/// compiled-in one. Installing an extension and then not seeing it is the
/// clearest possible way for the command to be useless.
#[test]
fn list_shows_an_installed_extension() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");

    // A package on disk, installed into the user layer, which is a discovery
    // root whether or not the workspace is trusted.
    let pkg = work.path().join("buildgraph");
    std::fs::create_dir_all(&pkg).expect("the package directory");
    std::fs::write(
        pkg.join("orrery.toml"),
        "api = \"orrery-ext/1\"\nruntime = \"native\"\n\n\
         [extension]\nid = \"buildgraph\"\nversion = \"1.2.0\"\n\n\
         [provides]\ntools = [\"graph\"]\n\n[requires]\nread = [\"./**\"]\n",
    )
    .expect("the manifest");

    let run = |argv: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
            .args(argv)
            .current_dir(work.path())
            .env("ORRERY_SHIPPED_DIR", common::shipped())
            .env("COLUMNS", "100")
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("ProgramData", home.path().join("ProgramData"))
            .stdin(std::process::Stdio::null())
            .output()
            .expect("the orrery binary runs")
    };

    let installed = run(&[
        "--workspace",
        &work.path().display().to_string(),
        "install",
        "./buildgraph",
        "--yes",
    ]);
    assert!(
        installed.status.success(),
        "install: {}",
        String::from_utf8_lossy(&installed.stderr)
    );

    let out = run(&[
        "--workspace",
        &work.path().display().to_string(),
        "ext",
        "list",
    ]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0));
    assert!(
        stdout.contains("buildgraph"),
        "the installed extension is listed: {stdout}"
    );
    // A native package on disk is skipped in this build (see the test below).
    let line = stdout
        .lines()
        .find(|l| l.starts_with("buildgraph "))
        .unwrap_or_else(|| panic!("the installed extension is not listed: {stdout}"));
    assert!(line.contains("skipped"), "no host loads it: {line}");
    assert!(
        stdout.contains("builtin"),
        "…and the compiled-in set is still there: {stdout}"
    );
}

/// Round 5, item 1: the section 6.7 floor and the section 4.6 roles ship in the
/// default build.
///
/// Without `views-default` a client has nothing bound and can legitimately draw
/// a blank screen; without `agents-default` the five named roles are names
/// nothing answers to. Both were compiled nowhere near the binary — not even
/// with `--all-features` — so this asserts the shipped default set through the
/// binary, which is the only place the claim means anything.
#[test]
fn the_default_build_ships_the_floor() {
    let out = orrery(&["ext".to_owned(), "list".to_owned()]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    for ext in ["builtin", "views-default", "agents-default"] {
        assert!(stdout.contains(ext), "`{ext}` is missing: {stdout}");
    }
}

/// And each one loads through the same door a third-party bundle goes through.
#[test]
fn the_floor_loads_like_any_other_bundle() {
    for ext in ["views-default", "agents-default"] {
        let out = orrery(&["ext".to_owned(), "test".to_owned(), ext.to_owned()]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "`{ext}`: {stderr}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains(ext), "{stdout}");
        assert!(stdout.contains("no model, no network"), "{stdout}");
    }
}

// ── Round 6: `ext list` and `ext test` report the state the RUN PATH reaches ──
//
// A driven acceptance run found `ext list` printing `ok` for extensions the run
// path skips: a `runtime = "native"` manifest discovered on disk has no host in
// this build (`features::host_for` returns `None` for `Native` on purpose), and
// the session logged "this build has no host for that runtime, so the extension
// is skipped" while the listing said `ok`. `ext list --help` promises
// "including degraded and skipped ones with reasons", so the command was
// documented to do the thing it was not doing.

/// A sandboxed home, a workspace, and the binary with neither pointed at the
/// real machine.
fn sandboxed(
    home: &std::path::Path,
    work: &std::path::Path,
    argv: &[&str],
) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(argv)
        .current_dir(work)
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .env("COLUMNS", "100")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

/// A package on disk with the runtime and id a test asks for.
fn package(work: &std::path::Path, id: &str, runtime: &str) -> std::path::PathBuf {
    let pkg = work.join(id);
    std::fs::create_dir_all(&pkg).expect("the package directory");
    std::fs::write(
        pkg.join("orrery.toml"),
        format!(
            "api = \"orrery-ext/1\"\nruntime = \"{runtime}\"\n\n\
             [extension]\nid = \"{id}\"\nversion = \"1.2.0\"\n\n\
             [provides]\ntools = [\"graph\"]\n\n[requires]\nread = [\"./**\"]\n"
        ),
    )
    .expect("the manifest");
    pkg
}

/// DEFECT 2: a `native` extension installed from disk is **skipped** by the run
/// path, and the listing has to say so rather than printing `ok`.
#[test]
fn list_says_a_disk_native_extension_is_skipped() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    package(work.path(), "buildgraph", "native");

    let installed = sandboxed(
        home.path(),
        work.path(),
        &["install", "./buildgraph", "--yes"],
    );
    assert!(
        installed.status.success(),
        "install: {}",
        String::from_utf8_lossy(&installed.stderr)
    );

    let out = sandboxed(home.path(), work.path(), &["ext", "list"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let line = stdout
        .lines()
        .find(|l| l.contains("buildgraph"))
        .unwrap_or_else(|| panic!("buildgraph is not listed at all: {stdout}"));
    assert!(
        line.contains("skipped"),
        "the run path skips it, so the listing must not claim otherwise: {stdout}"
    );
    assert!(
        stdout.contains("native"),
        "…and says which runtime has no host: {stdout}"
    );
    assert!(
        stdout.contains("compiled in"),
        "…and why a native extension cannot be loaded from disk: {stdout}"
    );
}

/// The same fact through `ext test`, which reported `ok` for it too.
#[test]
fn test_says_a_disk_native_extension_is_skipped() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    package(work.path(), "buildgraph", "native");

    let installed = sandboxed(
        home.path(),
        work.path(),
        &["install", "./buildgraph", "--yes"],
    );
    assert!(installed.status.success());

    let out = sandboxed(home.path(), work.path(), &["ext", "test", "buildgraph"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_ne!(
        out.status.code(),
        Some(0),
        "an extension no turn can call is not a pass: {stdout}{stderr}"
    );
    assert!(
        stdout.contains("skipped") || stderr.contains("skipped"),
        "and it says so: {stdout}{stderr}"
    );
}

/// DEFECT 4, phase 8: the criterion is that unpinned extensions refuse to
/// **load**, not merely to install. An extension installed before the admin set
/// the pin used to go on loading afterwards.
#[test]
#[cfg_attr(
    not(windows),
    ignore = "off Windows the managed layer is one system file: run alone, in order (see test.yml)"
)]
fn an_unpinned_extension_refuses_to_load_once_the_pin_is_set() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    package(work.path(), "tool", "node");

    let installed = sandboxed(home.path(), work.path(), &["install", "./tool", "--yes"]);
    assert!(
        installed.status.success(),
        "install before the pin: {}",
        String::from_utf8_lossy(&installed.stderr)
    );

    // The admin arrives afterwards.
    let _managed = common::managed(
        home.path(),
        "[registry]\nindex = \"https://registry.corp.internal/orrery/index.toml\"\n\
         unpinned = \"refuse\"\n",
    );

    let out = sandboxed(home.path(), work.path(), &["ext", "list"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout
        .lines()
        .find(|l| l.starts_with("tool"))
        .unwrap_or_else(|| panic!("tool is not listed at all: {stdout}"));
    assert!(
        line.contains("skipped"),
        "an unpinned extension refuses to load under managed `refuse`: {stdout}"
    );
    assert!(
        stdout.contains("managed.toml"),
        "…and the refusal names the file that said so: {stdout}"
    );
}

/// `--workspace <PATH>` is where the workspace is, for this command too.
///
/// `orrery ext test` with no target read the **process cwd** and ignored the
/// global flag, so it only ever worked after a `cd` into the extension
/// directory — and said nothing about why it had not found a manifest
/// somewhere else. Every other command in this binary honours the flag.
#[test]
fn test_with_no_target_honours_the_workspace_flag() {
    let dir = tempfile::tempdir().expect("a temporary extension");
    std::fs::write(
        dir.path().join("orrery.toml"),
        "\
api = \"orrery-ext/1\"
runtime = \"native\"

[extension]
id = \"flagged-ext\"
version = \"0.1.0\"

[provides]
tools = [\"hello\"]
",
    )
    .expect("the manifest is writable");

    // No positional target, and the process cwd is this crate, not `dir`.
    let out = orrery(&[
        "--workspace".to_owned(),
        dir.path().display().to_string(),
        "ext".to_owned(),
        "test".to_owned(),
    ]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("flagged-ext"),
        "it read the manifest the flag pointed at: {stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A refusal to load is a decision, and a **run** has to record it.
///
/// `ext list` and `ext test` both said `skipped` for an unpinned extension
/// under managed `refuse`, and a fresh run said nothing at all: `audit/*.jsonl`
/// held two `model.request` lines and not one word about the extension the
/// session had just refused to load. Section 8 phase 3 says every decision is
/// logged, and the inspection commands seeing what the run path does not record
/// is the defect class this round is about.
#[test]
#[cfg_attr(
    not(windows),
    ignore = "off Windows the managed layer is one system file: run alone, in order (see test.yml)"
)]
fn a_refused_load_is_recorded_by_the_run_that_refused_it() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    package(work.path(), "tool", "node");

    let installed = sandboxed(home.path(), work.path(), &["install", "./tool", "--yes"]);
    assert!(
        installed.status.success(),
        "install before the pin: {}",
        String::from_utf8_lossy(&installed.stderr)
    );

    let _managed = common::managed(
        home.path(),
        "[registry]\nindex = \"https://registry.corp.internal/orrery/index.toml\"\n\
         unpinned = \"refuse\"\n",
    );

    let state = work.path().join(".orrery");
    let provider = format!("fixture:{}", common::stream("text-turn.jsonl").display());
    let out = sandboxed(
        home.path(),
        work.path(),
        &[
            "--state-dir",
            &state.display().to_string(),
            "--provider",
            &provider,
            "run",
            "-p",
            "say something",
        ],
    );
    assert!(
        out.status.success(),
        "the turn runs without the refused extension: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let mut stream = String::new();
    for entry in std::fs::read_dir(state.join("audit")).expect("the run wrote an audit directory") {
        let path = entry.expect("a directory entry").path();
        stream.push_str(&std::fs::read_to_string(&path).expect("an audit stream"));
    }
    let refusal = stream
        .lines()
        .find(|l| l.contains("\"ext\":\"tool\""))
        .unwrap_or_else(|| panic!("the refusal is in the stream: {stream}"));
    assert!(
        refusal.contains("\"status\":\"skipped\""),
        "recorded as the skip it was: {refusal}"
    );
    assert!(
        refusal.contains("managed.toml"),
        "…and it carries the reason, naming the file that said so: {refusal}"
    );
}

/// DEFECT 3: `ext list` checks a manifest and the run path's skip test. It
/// never boots the guest — so it must not print a word that claims it did.
///
/// Observed: an rpc extension listed as `degrade 0.1.0 ok user search,
/// shellout` while the run path logged
/// `Failed { stage: Activate, message: "the guest answered ext/load with
/// something unusable" }` and the turn answered no-such-tool for both its
/// tools. A listing that says `ok` for that is the same defect class as the
/// other five this round: two paths that must agree, and only one of them was
/// right.
#[test]
fn list_does_not_claim_a_guest_it_never_started() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    std::fs::create_dir_all(home.path().join("ProgramData")).expect("a sandboxed ProgramData");
    package(work.path(), "degrade", "node");

    let installed = sandboxed(home.path(), work.path(), &["install", "./degrade", "--yes"]);
    assert!(
        installed.status.success(),
        "install: {}",
        String::from_utf8_lossy(&installed.stderr)
    );

    let listed = sandboxed(home.path(), work.path(), &["ext", "list"]);
    let listing = String::from_utf8_lossy(&listed.stdout);
    let line = listing
        .lines()
        .find(|l| l.starts_with("degrade  "))
        .unwrap_or_else(|| panic!("the extension is not listed: {listing}"));
    let state = line.split_whitespace().nth(4).unwrap_or_default();
    assert!(
        matches!(state, "stopped" | "degraded"),
        "a guest never started is not running: {line}"
    );
    assert_eq!(
        line.split_whitespace().nth(5),
        Some("—"),
        "no PID for a guest that never started: {line}"
    );
}

/// The other half: a bundle this build compiled in has **no guest to start**,
/// so it is not hedged. `register_native` registered it at build time.
#[test]
fn a_compiled_in_bundle_is_not_hedged() {
    let out = orrery(&["ext".to_owned(), "list".to_owned()]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout
        .lines()
        .find(|l| l.starts_with("builtin "))
        .unwrap_or_else(|| panic!("the builtin bundle is not listed: {stdout}"));
    assert_eq!(
        line.split_whitespace().nth(4),
        Some("stopped"),
        "there is nothing to start, so no hedge word: {line}"
    );
}

/// DEFECT: `ext test <NAME>` meant a path whenever a directory of that name
/// happened to sit in the process cwd.
///
/// Reproduced on two runtimes: from the directory it was installed from,
/// `orrery ext test pyext` failed with
/// `Activate: can't open file '…\ws\pyext\pyext\main.py'` — the relative root
/// joined twice — while the same extension from an unrelated cwd answered
/// `pyext 0.1.0 ok`. One command, two answers, decided by what the shell
/// happened to be sitting in.
///
/// A name and a path are now told apart by how they are **written**: a path
/// says so (`./x`, `../x`, an absolute one, or one ending in `.toml`), and
/// everything else is a name. So a stray directory cannot shadow a bundle.
#[test]
fn a_name_is_not_shadowed_by_a_directory_of_the_same_name() {
    let work = tempfile::tempdir().expect("a workspace");
    // Something in the way: a directory called `builtin` that is not an
    // extension at all.
    std::fs::create_dir_all(work.path().join("builtin")).expect("the decoy directory");
    std::fs::write(work.path().join("builtin/notes.txt"), "not an extension").expect("a file");

    let out = std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(["ext", "test", "builtin"])
        .current_dir(work.path())
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .env("HOME", work.path())
        .env("USERPROFILE", work.path())
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the orrery binary runs");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "`builtin` is the compiled-in bundle wherever the shell is: {stdout}{stderr}"
    );
    assert!(stdout.contains("bash"), "it tested the bundle: {stdout}");
}

/// The same command run from two different directories gives the same answer.
///
/// This is the property the defect broke, asserted directly rather than through
/// one of its symptoms: `ext test <name>` from the directory the extension was
/// installed from used to resolve as a relative path and report a failure of
/// its own making, while the same command from anywhere else reported `ok`.
#[test]
fn ext_test_answers_the_same_from_any_directory() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    let elsewhere = tempfile::tempdir().expect("an unrelated directory");
    std::fs::create_dir_all(home.path().join("ProgramData")).expect("a sandboxed ProgramData");
    package(work.path(), "buildgraph", "native");

    let installed = sandboxed(
        home.path(),
        work.path(),
        &["install", "./buildgraph", "--yes"],
    );
    assert!(
        installed.status.success(),
        "install: {}",
        String::from_utf8_lossy(&installed.stderr)
    );

    // Same sandboxed home, so the same extension is installed for both runs;
    // only the directory the shell is sitting in differs — and `buildgraph/`
    // exists in one of them.
    let here = sandboxed(home.path(), work.path(), &["ext", "test", "buildgraph"]);
    let there = sandboxed(
        home.path(),
        elsewhere.path(),
        &["ext", "test", "buildgraph"],
    );

    assert_eq!(
        String::from_utf8_lossy(&here.stdout),
        String::from_utf8_lossy(&there.stdout),
        "the cwd is not part of the question; stderr here: {}",
        String::from_utf8_lossy(&here.stderr)
    );
    assert_eq!(
        here.status.code(),
        there.status.code(),
        "…and neither is the exit code"
    );
}

/// And a name nothing answers to says how to ask for the directory instead,
/// because that is the mistake somebody standing next to one will have made.
#[test]
fn an_unresolved_name_beside_a_directory_of_that_name_says_how_to_mean_the_directory() {
    let work = tempfile::tempdir().expect("a workspace");
    package(work.path(), "buildgraph", "native");

    let out = std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(["ext", "test", "buildgraph"])
        .current_dir(work.path())
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .env("HOME", work.path())
        .env("USERPROFILE", work.path())
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the orrery binary runs");
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("./buildgraph"),
        "it says what to write to mean the directory: {err}"
    );
}

/// An explicit path is still a path, and is resolved to an absolute one so a
/// host cannot join a relative root a second time.
#[test]
fn an_explicit_relative_path_is_still_a_path() {
    let work = tempfile::tempdir().expect("a workspace");
    package(work.path(), "buildgraph", "native");

    let out = std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(["ext", "test", "./buildgraph"])
        .current_dir(work.path())
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .env("HOME", work.path())
        .env("USERPROFILE", work.path())
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the orrery binary runs");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("buildgraph"),
        "`./buildgraph` names the directory: {stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// DEFECT: `ext list` printed the word `ok` first for an extension it had not
/// checked — `ok (manifest only; guest not started)`. The hedge is honest and
/// the column is not: an extension `ext test` has just proved broken scans
/// identically to a working one.
#[test]
fn an_unchecked_extension_does_not_scan_as_ok() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    std::fs::create_dir_all(home.path().join("ProgramData")).expect("a sandboxed ProgramData");
    package(work.path(), "degrade", "node");

    let installed = sandboxed(home.path(), work.path(), &["install", "./degrade", "--yes"]);
    assert!(
        installed.status.success(),
        "install: {}",
        String::from_utf8_lossy(&installed.stderr)
    );

    let listed = sandboxed(home.path(), work.path(), &["ext", "list"]);
    let listing = String::from_utf8_lossy(&listed.stdout);
    let line = listing
        .lines()
        .find(|l| l.starts_with("degrade  "))
        .unwrap_or_else(|| panic!("the extension is not listed: {listing}"));
    let status = line
        .split_whitespace()
        .nth(4)
        .unwrap_or_else(|| panic!("no status word in `{line}`"));
    assert!(
        matches!(status, "stopped" | "degraded"),
        "a listing never scans an unstarted extension as `ok`: {line}"
    );
}

/// `orrery ext list` with no node running: every extension is listed with a
/// state word, its live cells are dashes, and the totals say nothing runs.
#[test]
fn list_static_shows_the_columns_and_dashes() {
    let out = orrery(&["ext".to_owned(), "list".to_owned()]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let head = stdout.lines().next().unwrap_or_default();
    for col in [
        "ID", "RUNTIME", "STATE", "PID", "MEM", "CPU", "UP", "RESTARTS",
    ] {
        assert!(head.contains(col), "`{col}` is a column: {head}");
    }
    let builtin = stdout
        .lines()
        .find(|l| l.starts_with("builtin "))
        .unwrap_or_else(|| panic!("the builtin bundle is not listed: {stdout}"));
    assert!(
        builtin.contains("stopped"),
        "not started, so stopped: {builtin}"
    );
    assert!(
        builtin.contains('—'),
        "its live cells are dashes: {builtin}"
    );
    assert!(
        stdout.contains("extensions · — running · —"),
        "the totals say nothing is live: {stdout}"
    );
    assert!(
        stdout.contains("orrery node up"),
        "and where live numbers come from: {stdout}"
    );
}

/// `orrery ext list --json` is one object. `live` says whether a node answered,
/// and each row has the fields a script reads.
#[test]
fn list_json_is_one_object_that_says_it_is_not_live() {
    let out = orrery(&["ext".to_owned(), "list".to_owned(), "--json".to_owned()]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("one JSON object");
    assert_eq!(v["live"], false, "{v}");
    assert!(v["totals"]["running"].is_null(), "{v}");
    let row = &v["extensions"][0];
    for key in [
        "id",
        "runtime",
        "state",
        "pid",
        "memory_bytes",
        "cpu_percent",
        "uptime_secs",
        "restarts",
    ] {
        assert!(row.get(key).is_some(), "`{key}` is missing: {row}");
    }
}

/// `--watch` at a pipe writes one frame and exits, so a script never hangs.
#[test]
fn list_watch_at_a_pipe_writes_one_frame() {
    let out = orrery(&["ext".to_owned(), "list".to_owned(), "--watch".to_owned()]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.matches("extensions ·").count(), 1, "{stdout}");
}

/// `orrery ext ps` with no node running: no processes are known, and the
/// output says where live numbers come from.
#[test]
fn ps_without_a_node_names_where_live_numbers_come_from() {
    let out = orrery(&["ext".to_owned(), "ps".to_owned()]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("orrery node up"),
        "the hint names the node: {stdout}"
    );
    assert!(stdout.contains("/extensions"), "and the session: {stdout}");
}

/// `orrery ext ps --json` is one object with no processes when no node runs.
#[test]
fn ps_json_is_one_object_with_no_processes_without_a_node() {
    let out = orrery(&["ext".to_owned(), "ps".to_owned(), "--json".to_owned()]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("one JSON object");
    assert_eq!(v["live"], false, "{v}");
    assert_eq!(v["processes"], serde_json::json!([]), "{v}");
}

/// Plan 39 T4.4: a package staged in the shipped folder (`extensions/` beside
/// the binary, `ORRERY_SHIPPED_DIR` here) is listed by `ext list` and loaded by
/// `run -p`, and managed `unpinned = "refuse"` lets it through — it came with
/// the binary — while an unreceipted package dropped into the user layer is
/// still refused.
#[test]
#[cfg_attr(
    not(windows),
    ignore = "off Windows the managed layer is one system file: run alone, in order (see test.yml)"
)]
fn a_shipped_extension_is_listed_and_loaded_under_managed_refuse() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    let shipped = home.path().join("bin").join("extensions");
    package(&shipped, "shipped-tool", "node");
    package(
        &home.path().join(".orrery").join("extensions"),
        "dropped",
        "node",
    );
    // `orrery` links no provider (plan 39 P9), and a first run installs `builtin`
    // unless something fills that role: the run below needs both shipped beside
    // the one under test.
    // `builtin` ships its skills in a folder of its own (decision 0128).
    fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).expect("the shipped folder");
        for entry in std::fs::read_dir(from).expect("the staged extension") {
            let entry = entry.expect("a directory entry");
            let target = to.join(entry.file_name());
            if entry.file_type().expect("a file type").is_dir() {
                copy_tree(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).expect("the staged extension is copied");
            }
        }
    }
    for id in ["fixture", "builtin"] {
        copy_tree(&common::shipped().join(id), &shipped.join(id));
    }

    let _managed = common::managed(
        home.path(),
        "[registry]\nindex = \"https://registry.corp.internal/orrery/index.toml\"\n\
         unpinned = \"refuse\"\n",
    );

    let run = |argv: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
            .args(argv)
            .current_dir(work.path())
            .env("COLUMNS", "100")
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("ProgramData", home.path().join("ProgramData"))
            .env("ORRERY_SHIPPED_DIR", &shipped)
            .stdin(std::process::Stdio::null())
            .output()
            .expect("the orrery binary runs")
    };

    let out = run(&["ext", "list"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let row = |id: &str| {
        stdout
            .lines()
            .find(|l| l.starts_with(id))
            .unwrap_or_else(|| panic!("{id} is not listed at all: {stdout}"))
            .to_owned()
    };
    assert!(
        !row("shipped-tool").contains("skipped"),
        "a shipped extension counts as pinned: {stdout}"
    );
    assert!(
        row("dropped").contains("skipped"),
        "an unreceipted user one is still refused: {stdout}"
    );

    // The run path discovers the same set, through the same gate.
    let state = work.path().join(".orrery");
    let provider = format!("fixture:{}", common::stream("text-turn.jsonl").display());
    let out = run(&[
        "--state-dir",
        &state.display().to_string(),
        "--provider",
        &provider,
        "run",
        "-p",
        "say something",
    ]);
    assert!(
        out.status.success(),
        "the turn runs: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut stream = String::new();
    for entry in std::fs::read_dir(state.join("audit")).expect("the run wrote an audit directory") {
        let path = entry.expect("a directory entry").path();
        stream.push_str(&std::fs::read_to_string(&path).expect("an audit stream"));
    }
    let shipped_load = stream
        .lines()
        .find(|l| l.contains("\"ext\":\"shipped-tool\""))
        .unwrap_or_else(|| panic!("run -p tried to load the shipped extension: {stream}"));
    assert!(
        !shipped_load.contains("managed.toml"),
        "…and the managed gate let it through: {shipped_load}"
    );
    let dropped = stream
        .lines()
        .find(|l| l.contains("\"ext\":\"dropped\""))
        .unwrap_or_else(|| panic!("the refusal is in the stream: {stream}"));
    assert!(dropped.contains("\"status\":\"skipped\""), "{dropped}");
}

/// A node package with a manifest and nothing else, staged at `dir`.
fn staged(dir: &std::path::Path, id: &str) {
    std::fs::create_dir_all(dir).expect("the package folder");
    std::fs::write(
        dir.join("orrery.toml"),
        format!(
            "api = \"orrery-ext/1\"\nruntime = \"node\"\n\n\
             [extension]\nid = \"{id}\"\nversion = \"1.0.0\"\n\n\
             [provides]\ntools = [\"graph\"]\n\n[requires]\nread = [\"./**\"]\n"
        ),
    )
    .expect("the manifest");
}

/// `orrery` with a sandboxed home and `shipped` as its shipped folder.
fn with_shipped(
    home: &std::path::Path,
    work: &std::path::Path,
    shipped: &std::path::Path,
    argv: &[&str],
) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(argv)
        .current_dir(work)
        .env("COLUMNS", "100")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .env("ORRERY_SHIPPED_DIR", shipped)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

/// The rows of `ext list --json`.
fn json_rows(out: &std::process::Output) -> Vec<serde_json::Value> {
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("one JSON object");
    v["extensions"].as_array().expect("a list of rows").clone()
}

/// Plan 39 T4.4: a shipped extension is listed with the layer it comes from.
#[test]
fn a_shipped_extension_is_listed_with_its_layer() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    let shipped = home.path().join("bin").join("extensions");
    staged(&shipped.join("shipped-tool"), "shipped-tool");

    let out = with_shipped(
        home.path(),
        work.path(),
        &shipped,
        &["ext", "list", "--json"],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows = json_rows(&out);
    let row = rows
        .iter()
        .find(|r| r["id"] == "shipped-tool")
        .unwrap_or_else(|| panic!("not listed: {rows:?}"));
    assert_eq!(row["from"], "shipped", "{row}");
    assert_ne!(row["state"], "disabled", "{row}");
}

/// Plan 39 T4.4: an install of the same id shadows the shipped copy, so the
/// listing shows one row, and it is the install's.
#[test]
fn an_install_of_the_same_id_shadows_the_shipped_copy() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    let shipped = home.path().join("bin").join("extensions");
    staged(&shipped.join("shipped-tool"), "shipped-tool");
    staged(
        &home
            .path()
            .join(".orrery")
            .join("extensions")
            .join("shipped-tool"),
        "shipped-tool",
    );

    let out = with_shipped(
        home.path(),
        work.path(),
        &shipped,
        &["ext", "list", "--json"],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows = json_rows(&out);
    let matching: Vec<&serde_json::Value> =
        rows.iter().filter(|r| r["id"] == "shipped-tool").collect();
    assert_eq!(
        matching.len(),
        2,
        "the copy in use, then the one it hides: {rows:?}"
    );
    assert_eq!(matching[0]["from"], "user", "{rows:?}");
    assert!(matching[0].get("shadowed").is_none(), "{rows:?}");
    assert_eq!(matching[1]["from"], "shipped", "{rows:?}");
    assert_eq!(matching[1]["state"], "shadowed", "{rows:?}");
    assert_eq!(matching[1]["shadowed"], true, "{rows:?}");
}

/// `orrery` at `cols` columns, with the same sandbox as `with_shipped`.
fn run_at(
    home: &std::path::Path,
    work: &std::path::Path,
    shipped: &std::path::Path,
    cols: &str,
    argv: &[&str],
) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(argv)
        .current_dir(work)
        .env("COLUMNS", cols)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .env("ORRERY_SHIPPED_DIR", shipped)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

/// Decision 0069 §2: the user copy is in use and the shipped one is hidden
/// under it. The table keeps the copy's row at every width; FROM and the
/// columns follow the width (100 all, 80 without CPU and UP, 40 ID STATE MEM).
#[test]
fn the_listing_keeps_a_hidden_copy_under_its_row_at_every_width() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    let shipped = home.path().join("bin").join("extensions");
    staged(&shipped.join("shipped-tool"), "shipped-tool");
    staged(
        &home
            .path()
            .join(".orrery")
            .join("extensions")
            .join("shipped-tool"),
        "shipped-tool",
    );
    for (cols, has, lacks) in [
        ("100", &["FROM", "CPU", "UP", "RESTARTS"][..], &[][..]),
        ("80", &["FROM", "RESTARTS"][..], &["CPU", "UP"][..]),
        ("40", &["ID", "STATE", "MEM"][..], &["FROM", "RESTARTS"][..]),
    ] {
        let out = run_at(home.path(), work.path(), &shipped, cols, &["ext", "list"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let lines: Vec<&str> = stdout.lines().collect();
        for word in has {
            assert!(
                lines[0].contains(word),
                "{cols} columns: `{word}` in {}",
                lines[0]
            );
        }
        for word in lacks {
            assert!(
                !lines[0].contains(word),
                "{cols} columns: no `{word}` in {}",
                lines[0]
            );
        }
        let row = lines
            .iter()
            .position(|l| l.starts_with("shipped-tool"))
            .unwrap_or_else(|| panic!("listed: {stdout}"));
        let copy = lines[row + 1];
        assert!(
            copy.contains("shadowed"),
            "{cols} columns: the copy row: {copy}"
        );
        // FROM follows VERSION where it shows; else the second cell is the STATE the copy reads.
        let (at, want) = if has.contains(&"FROM") {
            (2, "shipped")
        } else {
            (1, "shadowed")
        };
        assert_eq!(
            copy.split_whitespace().nth(at),
            Some(want),
            "{cols} columns: {copy}"
        );
        assert!(
            stdout.contains(" · 1 shadowed · "),
            "{cols} columns: {stdout}"
        );
    }
}

/// Plan 39 T4.4, decision 0003: `enabled = false` written by hand turns a
/// shipped extension off, and `ext list` and `ext show` say so.
#[test]
fn a_hand_written_enabled_false_turns_a_shipped_extension_off() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    let shipped = home.path().join("bin").join("extensions");
    staged(&shipped.join("shipped-tool"), "shipped-tool");
    let user = home.path().join(".orrery");
    std::fs::create_dir_all(&user).expect("the user layer");
    std::fs::write(
        user.join("config.toml"),
        "[extensions.shipped-tool]\nenabled = false\n",
    )
    .expect("the config");

    let out = with_shipped(
        home.path(),
        work.path(),
        &shipped,
        &["ext", "list", "--json"],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows = json_rows(&out);
    let row = rows
        .iter()
        .find(|r| r["id"] == "shipped-tool")
        .unwrap_or_else(|| panic!("not listed: {rows:?}"));
    assert_eq!(row["state"], "disabled", "{row}");
    assert_eq!(row["from"], "shipped", "{row}");
    assert!(
        row["reason"]
            .as_str()
            .is_some_and(|r| r.contains("enabled = false")),
        "the reason names the key: {row}"
    );

    let out = with_shipped(
        home.path(),
        work.path(),
        &shipped,
        &["ext", "show", "shipped-tool"],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("shipped layer") && stdout.contains("turned off"),
        "{stdout}"
    );
}

// ── `orrery ext browse` (decision 0100 §6, plan 43 W1.3) ──

/// A list with `buildgraph` at 1.3.0 and `jira` not installed.
const BROWSE_LIST: &str = r#"{ "schema": 1, "extensions": [
  { "id": "buildgraph", "name": "buildgraph", "description": "Which modules a change touches.", "author": "example",
    "source": "npm:orrery-ext-buildgraph", "repository": "https://github.com/example/buildgraph", "version": "1.3.0", "kinds": ["tools"],
    "added": "2026-09-01", "updated": "2026-10-20" },
  { "id": "jira", "name": "Jira", "description": "Jira issues as tools.", "author": "example",
    "source": "npm:orrery-ext-jira", "repository": "https://github.com/example/jira", "version": "0.4.2", "kinds": ["tools"], "keywords": ["mcp"],
    "added": "2026-10-01", "updated": "2026-10-02" },
  { "id": "ollama-x", "name": "Ollama X", "description": "Local models.", "author": "example",
    "source": "npm:orrery-ext-ollama-x", "repository": "https://github.com/example/ollama-x", "version": "0.1.0", "kinds": ["provider"] }
] }"#;

/// `[registry] index` in the sandboxed user config.
fn registry_index(home: &std::path::Path, index: &str) {
    let dir = home.join(".orrery");
    std::fs::create_dir_all(&dir).expect("the user directory");
    std::fs::write(
        dir.join("config.toml"),
        format!("[registry]\nindex = '{index}'\n"),
    )
    .expect("the user config");
}

/// Installed `buildgraph` 1.2.0 against a local list at 1.3.0: marked an
/// update, `jira` available, in words; `--updates` keeps only the update;
/// `--json` carries the rows' fields. A local list needs no network.
#[test]
fn browse_merges_what_is_installed_with_the_list() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    package(work.path(), "buildgraph", "native");
    let installed = sandboxed(
        home.path(),
        work.path(),
        &["install", "./buildgraph", "--yes"],
    );
    assert!(
        installed.status.success(),
        "install: {}",
        String::from_utf8_lossy(&installed.stderr)
    );
    let list = home.path().join("extensions.json");
    std::fs::write(&list, BROWSE_LIST).expect("the list");
    registry_index(home.path(), &list.display().to_string());

    let out = sandboxed(home.path(), work.path(), &["ext", "browse"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let line = |id: &str| {
        stdout
            .lines()
            .find(|l| l.starts_with(id))
            .unwrap_or_else(|| panic!("{id} is not listed: {stdout}"))
            .to_owned()
    };
    assert!(line("buildgraph").contains("↑ update 1.3.0"), "{stdout}");
    assert!(
        line("jira").contains("○ available") && line("jira").contains("example"),
        "{stdout}"
    );
    assert!(
        stdout.contains(" installed · 1 update"),
        "the totals: {stdout}"
    );

    let updates = sandboxed(home.path(), work.path(), &["ext", "browse", "--updates"]);
    let text = String::from_utf8_lossy(&updates.stdout);
    assert!(
        text.contains("buildgraph") && !text.contains("jira"),
        "{text}"
    );

    let json = sandboxed(home.path(), work.path(), &["--json", "ext", "browse"]);
    let v: serde_json::Value = serde_json::from_slice(&json.stdout).expect("one JSON document");
    let rows = v["extensions"].as_array().expect("rows");
    let jira = rows.iter().find(|r| r["id"] == "jira").expect("jira");
    assert_eq!(jira["mark"], "available", "{jira}");
    assert_eq!(jira["installed"], false, "{jira}");
    assert_eq!(jira["kinds"], serde_json::json!(["tools"]), "{jira}");
    let bg = rows
        .iter()
        .find(|r| r["id"] == "buildgraph")
        .expect("buildgraph");
    assert_eq!(bg["update"], "1.3.0", "{bg}");
    assert_eq!(v["totals"]["updates"], 1, "{v}");
}

/// A query, `--kind`, `--tag` and `--sort` narrow and order the rows; an unknown kind fails with the fix.
#[test]
fn browse_narrows_by_query_kind_tag_and_sorts_by_date() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    let list = home.path().join("extensions.json");
    std::fs::write(&list, BROWSE_LIST).expect("the list");
    registry_index(home.path(), &list.display().to_string());
    let ids = |args: &[&str]| -> Vec<String> {
        let mut all = vec!["--json", "ext", "browse"];
        all.extend_from_slice(args);
        let out = sandboxed(home.path(), work.path(), &all);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("one JSON document");
        v["extensions"]
            .as_array()
            .expect("rows")
            .iter()
            .filter(|r| r["installed"] == false)
            .map(|r| r["id"].as_str().expect("an id").to_owned())
            .collect()
    };
    assert_eq!(ids(&["modules"]), ["buildgraph"]);
    assert_eq!(ids(&["--kind", "provider"]), ["ollama-x"]);
    assert_eq!(ids(&["--tag", "MCP"]), ["jira"]);
    assert_eq!(
        ids(&["--sort", "added"]),
        ["jira", "buildgraph", "ollama-x"],
        "newest first, undated last"
    );
    assert_eq!(
        ids(&["--sort", "updated"]),
        ["buildgraph", "jira", "ollama-x"]
    );

    let bad = sandboxed(
        home.path(),
        work.path(),
        &["ext", "browse", "--kind", "widget"],
    );
    assert_eq!(bad.status.code(), Some(2), "a usage error");
    let err = String::from_utf8_lossy(&bad.stderr);
    assert!(
        err.contains("no kind `widget`") && err.contains("session-store"),
        "{err}"
    );
}

/// Offline with a cached copy: the cached list, and a line saying so.
#[test]
fn browse_offline_shows_the_cached_list_and_says_so() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    // A loopback port nothing listens on: refused, never the network.
    let url = "http://127.0.0.1:1/extensions.json";
    registry_index(home.path(), url);
    let cache =
        orrery_registry::remote::cache_dir(&home.path().join(".orrery/registry/index-cache"), url);
    std::fs::create_dir_all(&cache).expect("the cache");
    std::fs::write(cache.join("extensions.json"), BROWSE_LIST).expect("the cached list");

    let out = sandboxed(home.path(), work.path(), &["ext", "browse"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.lines().any(|l| l.starts_with("jira")), "{stdout}");
    assert!(
        stdout.contains("offline: showing the list from"),
        "{stdout}"
    );
}

/// Offline with nothing cached: refused, with the way that needs no list.
#[test]
fn browse_with_no_list_fails_with_the_fix() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    registry_index(home.path(), "http://127.0.0.1:1/extensions.json");
    let out = sandboxed(home.path(), work.path(), &["ext", "browse"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(6), "{stderr}");
    assert!(
        stderr.contains("No list") && stderr.contains("orrery install"),
        "{stderr}"
    );
}

/// `[registry] extensionSources`: Orrery's own rows come from the folder (its
/// version, `path:` source, `[listing]` text), third-party rows still from the
/// list.
#[test]
fn browse_takes_ours_from_extension_sources() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    let src = tempfile::tempdir().expect("a staged folder");
    // An id nothing else installs: the row is the folder's alone.
    let git = src.path().join("tracer");
    std::fs::create_dir_all(&git).expect("the extension folder");
    std::fs::write(
        git.join("orrery.toml"),
        "[extension]\napi = \"orrery-ext/1\"\nname = \"tracer\"\nversion = \"7.7.7\"\nruntime = \"native\"\n\n\
         [provides]\ntools = [\"trace\"]\n\n[listing]\ntitle = \"Tracer\"\n\
         description = \"Traces of every tool call, kept for the agent to read.\"\n",
    )
    .expect("the manifest");
    let list = home.path().join("extensions.json");
    std::fs::write(&list, BROWSE_LIST).expect("the list");
    let dir = home.path().join(".orrery");
    std::fs::create_dir_all(&dir).expect("the user directory");
    std::fs::write(
        dir.join("config.toml"),
        format!(
            "[registry]\nindex = '{}'\nextensionSources = ['{}']\n",
            list.display(),
            src.path().display()
        ),
    )
    .expect("the user config");

    let json = sandboxed(home.path(), work.path(), &["--json", "ext", "browse"]);
    let v: serde_json::Value = serde_json::from_slice(&json.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&json.stderr)));
    let rows = v["extensions"].as_array().expect("rows");
    let row = rows
        .iter()
        .find(|r| r["id"] == "tracer")
        .expect("tracer, from the folder");
    assert_eq!(row["version"], "7.7.7", "{row}");
    assert_eq!(row["builtin"], true, "{row}");
    assert_eq!(row["source"], format!("path:{}", git.display()), "{row}");
    assert!(
        rows.iter().any(|r| r["id"] == "jira"),
        "third party kept: {v}"
    );
}

// ── Plan 53 stream B: `orrery ext dev` (decision 0147), `--ade` (0146 §6) ──

/// A view-only package (decision 0142): nothing to start, so `--yes` installs it.
fn view_package(work: &std::path::Path, id: &str) -> std::path::PathBuf {
    let pkg = work.join(id);
    std::fs::create_dir_all(pkg.join("views")).expect("the package directory");
    std::fs::write(pkg.join("views/panel.tsx"), "export default () => null;\n").expect("the view");
    std::fs::write(
        pkg.join("orrery.toml"),
        format!(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"{id}\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n\
             [surface.panel]\nentry = \"views/panel.tsx\"\nplace = \"pane.right\"\ntitle = \"Changes\"\n"
        ),
    )
    .expect("the manifest");
    pkg
}

/// `sandboxed`, with `ORRERY_HOME` cleared so the home is the sandbox's.
fn in_home(home: &std::path::Path, work: &std::path::Path, argv: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(argv)
        .current_dir(work)
        .env_remove("ORRERY_HOME")
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .env("COLUMNS", "100")
        .env("NO_COLOR", "1")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

/// Decision 0147: `ext dev` links the folder (no copy), records it as a
/// development install, lists it `dev` in the Workspace group, links again
/// over its own link, and `--off` removes the link and keeps the folder.
#[test]
fn ext_dev_links_lists_and_unlinks_a_folder() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    let pkg = view_package(work.path(), "changes");
    let ws = work.path().display().to_string();
    let pkg_arg = pkg.display().to_string();
    let run = |argv: &[&str]| {
        let mut all = vec!["--workspace", ws.as_str()];
        all.extend_from_slice(argv);
        in_home(home.path(), work.path(), &all)
    };

    let linked = run(&["ext", "dev", &pkg_arg, "--yes"]);
    assert!(
        linked.status.success(),
        "ext dev: {}",
        String::from_utf8_lossy(&linked.stderr)
    );
    let dest = home.path().join(".orrery/extensions/changes");
    assert!(
        dest.symlink_metadata()
            .expect("placed")
            .file_type()
            .is_symlink(),
        "a link, not a copy"
    );
    // The folder is what loads: a change in it shows through the link at once.
    std::fs::write(pkg.join("views/extra.tsx"), "x").expect("an edit");
    assert!(
        dest.join("views/extra.tsx").is_file(),
        "read from the folder"
    );
    let receipt =
        std::fs::read_to_string(home.path().join(".orrery/registry/receipts/changes.toml"))
            .expect("a receipt");
    assert!(receipt.contains("development = true"), "{receipt}");

    let list = run(&["ext", "list"]);
    let stdout = String::from_utf8_lossy(&list.stdout);
    let row = stdout
        .lines()
        .find(|l| l.starts_with("changes "))
        .unwrap_or_else(|| panic!("listed: {stdout}"));
    assert!(row.contains(" dev "), "listed dev: {row}");
    assert!(
        stdout.contains("Works with every agent"),
        "the Workspace group: {stdout}"
    );
    let json = run(&["--json", "ext", "list"]);
    let v: serde_json::Value = serde_json::from_slice(&json.stdout).expect("one JSON object");
    let r = v["extensions"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|r| r["id"] == "changes")
        .expect("the row")
        .clone();
    assert_eq!(r["dev"], true, "{r}");
    assert_eq!(r["groups"], serde_json::json!(["workspace"]), "{r}");

    let again = run(&["ext", "dev", &pkg_arg, "--yes"]);
    assert!(
        again.status.success(),
        "a link links again: {}",
        String::from_utf8_lossy(&again.stderr)
    );

    let off = run(&["ext", "dev", "--off", "changes"]);
    assert!(
        off.status.success(),
        "ext dev --off: {}",
        String::from_utf8_lossy(&off.stderr)
    );
    assert!(dest.symlink_metadata().is_err(), "the link is gone");
    assert!(
        pkg.join("orrery.toml").is_file() && pkg.join("views/extra.tsx").is_file(),
        "the folder is kept"
    );

    let twice = run(&["ext", "dev", "--off", "changes"]);
    assert_eq!(twice.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&twice.stderr);
    assert!(
        stderr.contains("not linked") && stderr.contains("orrery ext list"),
        "{stderr}"
    );
}

/// A copy installed under the id is never replaced by a link, and a folder
/// with no manifest says what to link.
#[test]
fn ext_dev_refuses_over_a_copy_and_without_a_manifest() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    let pkg = view_package(work.path(), "changes");
    let pkg_arg = pkg.display().to_string();
    let copy = in_home(home.path(), work.path(), &["install", &pkg_arg, "--yes"]);
    assert!(
        copy.status.success(),
        "install: {}",
        String::from_utf8_lossy(&copy.stderr)
    );
    let dev = in_home(home.path(), work.path(), &["ext", "dev", &pkg_arg, "--yes"]);
    assert_eq!(dev.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&dev.stderr);
    assert!(
        stderr.contains("installed as a copy") && stderr.contains("orrery remove changes"),
        "{stderr}"
    );
    let off = in_home(
        home.path(),
        work.path(),
        &["ext", "dev", "--off", "changes"],
    );
    assert!(String::from_utf8_lossy(&off.stderr).contains("orrery remove changes"));

    let empty = work.path().join("empty");
    std::fs::create_dir_all(&empty).expect("an empty folder");
    let none = in_home(
        home.path(),
        work.path(),
        &["ext", "dev", &empty.display().to_string()],
    );
    assert_eq!(none.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&none.stderr).contains("orrery ext dev ./my-extension"));
}

/// Decision 0146 §6: `--ade` looks for `orrery-app` beside `orrery`, and
/// without it says how to get it. Run from a link of the binary in a folder
/// with no app, so an `orrery-app` built into the shared target does not answer.
#[test]
fn ade_without_the_app_says_how_to_get_it() {
    let dir = tempfile::tempdir().expect("a folder with no app");
    let exe = dir
        .path()
        .join(format!("orrery{}", std::env::consts::EXE_SUFFIX));
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_orrery"));
    if std::fs::hard_link(bin, &exe).is_err() {
        std::fs::copy(bin, &exe).expect("a copy of orrery");
    }
    let home = tempfile::tempdir().expect("a sandboxed home");
    let ade = |args: &[&str]| {
        std::process::Command::new(&exe)
            .args(args)
            .env_remove("ORRERY_HOME")
            .env("NO_COLOR", "1")
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("ProgramData", home.path().join("ProgramData"))
            .stdin(std::process::Stdio::null())
            .output()
            .expect("orrery runs")
    };
    let out = ade(&["--ade"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("the ADE is not installed") && stderr.contains("orrery-app"),
        "{stderr}"
    );
    assert!(
        stderr.contains("cargo build -p orrery-app"),
        "the fix: {stderr}"
    );
    assert!(
        String::from_utf8_lossy(&ade(&["--ade", "ext", "list"]).stderr)
            .contains("takes no command")
    );
    assert_eq!(
        ade(&["--window"]).status.code(),
        Some(2),
        "--window needs --ade"
    );
}

/// `orrery ext check` lists every problem of a folder with its fix and exits 1, installs nothing,
/// and passes a clean folder; `--json` is one line a script reads.
#[test]
fn ext_check_lists_every_problem_and_passes_a_clean_folder() {
    let dir = tempfile::tempdir().expect("a folder");
    let manifest = "[extension]\napi = \"orrery-ext/2\"\nname = \"notes\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.notes]\nentry = \"views/notes.tsx\"\n";
    std::fs::write(
        dir.path().join("orrery.toml"),
        format!("{manifest}\n[requires]\nread = [\"~/notes\", \"/etc\"]\n"),
    )
    .expect("writable");
    let arg = dir.path().display().to_string();
    let out = orrery(&["ext".to_owned(), "check".to_owned(), arg.clone()]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    for want in [
        "grant `~/notes`",
        "grant `/etc`",
        "views/notes.tsx",
        "3 problem(s)",
    ] {
        assert!(stdout.contains(want), "{want}: {stdout}");
    }

    std::fs::write(dir.path().join("orrery.toml"), manifest).expect("writable");
    std::fs::create_dir_all(dir.path().join("views")).expect("views");
    std::fs::write(
        dir.path().join("views/notes.tsx"),
        "export default () => null;",
    )
    .expect("view");
    let out = orrery(&[
        "--json".to_owned(),
        "ext".to_owned(),
        "check".to_owned(),
        arg,
    ]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let line: serde_json::Value = serde_json::from_str(stdout.trim()).expect("one JSON line");
    assert_eq!(line["ok"], true);
    assert_eq!(line["id"], "notes");
    assert_eq!(line["problems"].as_array().map(Vec::len), Some(0));
}
