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
    assert!(stdout.contains("builtin"), "the builtin bundle: {stdout}");
    for tool in ["read", "write", "edit", "bash", "grep", "glob"] {
        assert!(stdout.contains(tool), "`{tool}` is missing: {stdout}");
    }
    assert!(stdout.contains("ok"), "and it says how it loaded: {stdout}");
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
    assert!(
        stdout.contains("graph"),
        "…with what it contributes: {stdout}"
    );
    assert!(
        stdout.contains("builtin"),
        "…and the compiled-in set is still there: {stdout}"
    );
    assert!(
        stdout.contains("user"),
        "…and which layer it came from: {stdout}"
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
    let managed = home.path().join("ProgramData").join("Orrery");
    std::fs::create_dir_all(&managed).expect("the managed directory");
    std::fs::write(
        managed.join("managed.toml"),
        "[registry]\nindex = \"https://registry.corp.internal/orrery/index.toml\"\n\
         unpinned = \"refuse\"\n",
    )
    .expect("managed.toml");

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

    let managed = home.path().join("ProgramData").join("Orrery");
    std::fs::create_dir_all(&managed).expect("the managed directory");
    std::fs::write(
        managed.join("managed.toml"),
        "[registry]\nindex = \"https://registry.corp.internal/orrery/index.toml\"\n\
         unpinned = \"refuse\"\n",
    )
    .expect("managed.toml");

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
    assert!(
        line.contains("guest not started"),
        "the listing says what it did not check: {listing}"
    );
    assert!(
        listing.contains("orrery ext test degrade"),
        "…and how to check it: {listing}"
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
        .find(|l| l.starts_with("builtin  "))
        .unwrap_or_else(|| panic!("the builtin bundle is not listed: {stdout}"));
    assert!(
        !line.contains("guest not started"),
        "there is nothing to start: {line}"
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
        .nth(2)
        .unwrap_or_else(|| panic!("no status word in `{line}`"));
    assert_eq!(
        status, "unchecked",
        "the column leads with what was checked, not with `ok`: {line}"
    );
}
