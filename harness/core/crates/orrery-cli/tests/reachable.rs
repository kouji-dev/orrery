//! What the **shipped binary** can actually reach.
//!
//! Every assertion here drives `CARGO_BIN_EXE_orrery`, not a library. That is
//! the whole point of the file: this tree spent a long while with crates that
//! were green under `cargo test` and unreachable from the product — 21 of 44
//! `orrery-*` crates were not in `cargo tree -p orrery-cli` at all, and
//! `ProviderChoice` had no variant a person could name to talk to a model.
//!
//! A green test the binary cannot reach does not count as done, so these are
//! the tests that would have caught that.
//!
//! Nothing here starts a session, opens a database, reaches the network or
//! needs a key: `ext list` and `--help` are the two surfaces that answer "what
//! is in this build" without doing anything.

use std::process::{Command, Output};

/// The shipped extensions folder, next to this test binary (`orrery` finds none beside itself).
fn shipped() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_BIN_EXE_orrery")).with_file_name("extensions")
}

fn orrery(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", shipped())
        .args(args)
        .env("COLUMNS", "100")
        .output()
        .expect("the orrery binary runs")
}

fn stdout(args: &[&str]) -> String {
    let out = orrery(args);
    String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n")
}

/// The bundles a default build ships, by name, from the binary's own mouth.
#[test]
fn ext_list_names_every_default_bundle() {
    let listed = stdout(&["ext", "list"]);
    for ext in ["builtin", "git", "lsp"] {
        assert!(
            listed.lines().any(|l| l.starts_with(&format!("{ext}  "))),
            "`orrery ext list` never mentions `{ext}`:\n{listed}"
        );
    }
}

/// No bundle the binary lists is missing something its own manifest promised,
/// and nothing is degraded except by a decision the operator made.
///
/// # Why this is two rules and not one
///
/// It used to be one: no first-party bundle may be `degraded`, because that
/// would mean the manifest asks for something the build does not grant, which
/// is a packaging mistake rather than a policy decision.
///
/// Plan 19 task B registered the provider bundles, and they ask for `net` and
/// `creds` — which the **workspace default rules deliberately do not give**.
/// That is a policy decision and it is the right one: a build that quietly
/// granted outbound network to every compiled-in bundle would be the bug. So
/// the two rules are separated:
///
/// 1. **Never** a contribution the manifest declared and the code does not
///    hand over. That is the packaging mistake, and it is newly detectable at
///    all — `ContributionKind::Provider` joined `orrery_host::host::CHECKED`
///    with the bundles that supply it, which is what caught `openai-compat`
///    registering a `gemini` its manifest never declared.
/// 2. A degradation is allowed only when every problem behind it is a grant
///    the operator withheld.
#[test]
fn nothing_listed_is_missing_a_contribution_it_promised() {
    let listed = stdout(&["ext", "list"]);
    let problems: Vec<&str> = listed
        .lines()
        .filter(|l| l.starts_with("    ") && !l.trim().is_empty())
        .collect();

    let unsupplied: Vec<&&str> = problems
        .iter()
        .filter(|p| p.contains("does not contribute"))
        .collect();
    assert!(
        unsupplied.is_empty(),
        "a manifest promised something nothing holds — that is a packaging \
         mistake, not a policy decision:\n{unsupplied:?}\n\nfull listing:\n{listed}"
    );

    let unexplained: Vec<&&str> = problems.iter().filter(|p| !p.contains("grant")).collect();
    assert!(
        unexplained.is_empty(),
        "a first-party bundle degraded for something other than a grant the \
         operator withheld:\n{unexplained:?}\n\nfull listing:\n{listed}"
    );
}

/// A bundle that asks for nothing outside the workspace loads clean.
///
/// The original form of the rule, kept for the bundles it still applies to:
/// `builtin`, `git` and `lsp` ask only for what the workspace default rules
/// already give, so any degradation of one of them is a packaging mistake.
#[test]
fn a_bundle_that_asks_for_nothing_unusual_loads_clean() {
    let listed = stdout(&["ext", "list"]);
    for ext in ["builtin", "git", "lsp", "views-default", "agents-default"] {
        let line = listed
            .lines()
            .find(|l| l.starts_with(&format!("{ext}  ")))
            .unwrap_or_else(|| panic!("no `{ext}` line:\n{listed}"));
        assert!(
            !line.contains("  degraded  "),
            "`{ext}` asks only for what the workspace grants: {line}"
        );
    }
}

/// The git bundle's verbs are reachable and named: the five read verbs and the
/// three write verbs (`commit`, `push`, `pr`), which ask consent by default. No
/// verb nothing implements — `branch` was declared by a scaffold that had none.
#[test]
fn the_git_bundle_offers_its_verbs() {
    let shown = stdout(&["ext", "show", "git"]);
    for verb in [
        "status", "log", "show", "diff", "blame", "commit", "push", "pr",
    ] {
        assert!(
            shown.lines().any(|l| l.starts_with(&format!("  {verb}  "))),
            "`{verb}` missing from:\n{shown}"
        );
    }
    assert!(
        !shown.lines().any(|l| l.starts_with("  branch  ")),
        "a verb nothing implements:\n{shown}"
    );
}

/// The language-server bundle's four verbs are reachable and named.
#[test]
fn the_lsp_bundle_offers_its_four_verbs() {
    let shown = stdout(&["ext", "show", "lsp"]);
    for verb in ["hover", "definition", "references", "diagnostics"] {
        assert!(
            shown.lines().any(|l| l.starts_with(&format!("  {verb}  "))),
            "`{verb}` missing from:\n{shown}"
        );
    }
    // `symbols` was declared while the crate was a scaffold and never existed.
    assert!(
        !shown.lines().any(|l| l.starts_with("  symbols  ")),
        "a verb nothing implements:\n{shown}"
    );
}

/// `ext test` runs a first-party package through the same load a session uses,
/// with no model and no network — and says so. It runs the package staged in
/// the shipped folder beside the binary: the source manifest is `native` and
/// has no host to load from disk.
#[test]
fn ext_test_runs_a_first_party_manifest_with_no_model_and_no_network() {
    let package = std::path::Path::new(env!("CARGO_BIN_EXE_orrery"))
        .parent()
        .expect("the binary has a directory")
        .join("extensions/git");
    assert!(
        package.join("orrery.toml").is_file(),
        "git is not staged at {}: run `cargo xtask dev-extensions --shipped` first",
        package.display()
    );
    let out = orrery(&["ext", "test", &package.display().to_string()]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("no model, no network"), "{text}");
    assert!(text.contains("git"), "{text}");
}

/// The floor the binary ships includes a renderer for the provider's auth
/// state — the one §6.7 event that had a rich typed variant and no binding.
///
/// Read through `ext test`, which names each bundle's contributions (views
/// included) after loading it. `ext show` names tools, clients and state only,
/// so it cannot say what the floor draws.
#[test]
fn the_shipped_floor_can_draw_a_login_prompt() {
    let tested = stdout(&["ext", "test", "views-default"]);
    let line = tested
        .lines()
        .find(|l| l.starts_with("views-default  "))
        .expect("the floor is a shipped bundle");
    for view in [
        "assistant.text",
        "tool.started",
        "tool.settled",
        "consent.request",
        "auth.state",
        "error",
    ] {
        assert!(line.contains(view), "`{view}` missing from: {line}");
    }
}

/// No provider is a cargo feature of the binary (plan 39 P9, decision 0066
/// §1): each is a process in `extensions/` beside it, so no `--features` line
/// can add or remove one, and none is left to name in a hint.
#[test]
fn no_provider_is_a_feature_of_the_binary() {
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .expect("this crate's own manifest");
    let features = manifest
        .split("[features]")
        .nth(1)
        .and_then(|rest| rest.split("\n[").next())
        .expect("a `[features]` table");
    for flag in [
        "anthropic",
        "openai",
        "openai-compat",
        "providers",
        "example-extensions",
    ] {
        assert!(
            !features
                .lines()
                .any(|l| l.starts_with(&format!("{flag} ="))),
            "`{flag}` is a provider feature again: {features}"
        );
    }
}

/// **A surface the kernel produced reaches an attached client.**
///
/// `orrery-surface` — validate, hash, diff, the per-turn store, the seal at
/// `turn.settled` — was absent from `cargo tree -p orrery-cli` entirely. Every
/// `ctx.ui.*` an extension made was described, returned in the tool's
/// `Outcome`, and thrown away by the extension table's session-wide
/// `SurfaceSink::discarding()`, so the only surfaces a client ever saw were the
/// ones the client itself had minted.
///
/// `builtin.read` describes what it read through `ctx.ui.markdown`. This drives
/// the binary through a real tool call and asserts that description arrives on
/// the wire **as its own frame**, not only folded into the tool result — which
/// is the difference between the kernel producing surfaces and clients
/// inventing them.
#[test]
fn a_surface_the_kernel_produced_reaches_the_client() {
    let dir = tempfile::tempdir().expect("a temporary workspace");
    std::fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"the-file-the-tool-really-read\"\n",
    )
    .expect("the target file");
    let streams = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams");

    let out = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", shipped())
        .args([
            "--workspace",
            &dir.path().display().to_string(),
            "--state-dir",
            &dir.path().join(".orrery").display().to_string(),
            "--provider",
            &format!("fixture:{}", streams.join("tool-call.jsonl").display()),
            "--provider",
            &format!("fixture:{}", streams.join("text-turn.jsonl").display()),
            "--json",
            "run",
            "-p",
            "what is in Cargo.toml?",
        ])
        .env("COLUMNS", "100")
        .output()
        .expect("the orrery binary runs");
    let stdout = String::from_utf8_lossy(&out.stdout);

    // The tool result carries the surface too — it always did. What is new is a
    // frame of its own, minted by the differ from the extension's description,
    // *before* the call is reported as ended.
    let frames: Vec<&str> = stdout.lines().collect();
    let settled = frames
        .iter()
        .position(|l| l.contains("TOOL_CALL_RESULT"))
        .expect("the call settled");
    let described = frames[..settled]
        .iter()
        .filter(|l| l.contains("the-file-the-tool-really-read"))
        .count();
    assert!(
        described > 0,
        "nothing the extension described reached the wire before the result:\n{stdout}"
    );
}
