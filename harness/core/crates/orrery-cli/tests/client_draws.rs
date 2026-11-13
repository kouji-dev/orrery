//! Plan 36 tasks 7, 8 and 9: what a client must draw (decision 0040 §4-5) and
//! who may answer consent (decision 0041 §2-3), on the real binary.
//!
//! A package client is a real node program (`fixtures/client-pkg`); the
//! provider is the fixture stream, so nothing is paid for.

mod common;

use std::path::Path;

use common::{args, base, home_with, orrery_in, quiet};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Every Tier 1 element is required (plan 36 scope change, 2026-09-30).
const REQUIRED: &[&str] = &[
    "layout",
    "banner",
    "thread",
    "message",
    "dock",
    "input",
    "footer",
    "status",
    "fullscreen",
    "overlay",
    "consent",
    "trust",
    "toast",
    "retry",
    "update",
    "exit",
    "notify",
    "mode",
];

fn list(ids: &[&str]) -> String {
    ids.iter()
        .map(|d| format!("\"{d}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A one-client package: `draws` is what its manifest says it draws.
fn package(root: &Path, draws: &[&str], grants: &[&str]) -> std::path::PathBuf {
    let pkg = root.join("acme-pkg");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("orrery.toml"),
        format!(
            "[extension]\napi = \"orrery-ext/1\"\nname = \"acme-pkg\"\nversion = \"0.1.0\"\nruntime = \"node\"\n\n\
             [[provides.clients]]\nid = \"acme\"\nrole = \"human\"\nentry = \"client.mjs\"\ndraws = [{}]\n\n\
             [grants]\nclient = [{}]\n",
            list(draws),
            list(grants)
        ),
    )
    .unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/client-pkg/consent-client.mjs"),
        pkg.join("client.mjs"),
    )
    .unwrap();
    pkg
}

fn all_but(missing: &[&str]) -> Vec<&'static str> {
    REQUIRED
        .iter()
        .copied()
        .filter(|d| !missing.contains(d))
        .collect()
}

fn node_or_skip() -> bool {
    let ok = std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("skipped: no node on PATH");
    }
    ok
}

// ---- install ----

#[test]
fn install_refuses_a_client_that_cannot_run_naming_what_it_lacks() {
    let (dir, home) = (common::workspace(), home_with(""));
    let src = tempfile::tempdir().unwrap();
    let pkg = package(
        src.path(),
        &["layout", "message", "footer", "status", "fullscreen"],
        &["draw"],
    );
    let out = orrery_in(
        home.path(),
        &args(
            &quiet(dir.path()),
            &["install", &pkg.display().to_string(), "--yes"],
        ),
    );
    assert_ne!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("thread") && stderr.contains("input"),
        "{stderr}"
    );
    assert!(
        stderr.contains("implement") && stderr.contains("Writing a client"),
        "{stderr}"
    );
    assert!(
        !home.path().join(".orrery/extensions/acme-pkg").exists(),
        "a refused package leaves nothing behind"
    );
}

#[test]
fn install_refuses_a_client_missing_consent_and_says_how_to_fix() {
    let (dir, home) = (common::workspace(), home_with(""));
    let src = tempfile::tempdir().unwrap();
    let pkg = package(src.path(), &all_but(&["consent", "trust"]), &["draw"]);
    let out = orrery_in(
        home.path(),
        &args(
            &quiet(dir.path()),
            &["install", &pkg.display().to_string(), "--yes"],
        ),
    );
    assert_ne!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("consent") && stderr.contains("trust"),
        "{stderr}"
    );
    assert!(
        stderr.contains("implement") && stderr.contains("Writing a client"),
        "names the fix: {stderr}"
    );
    assert!(
        !home.path().join(".orrery/extensions/acme-pkg").exists(),
        "nothing is placed"
    );
}

#[test]
fn a_full_client_installs_without_a_word_about_elements() {
    let (dir, home) = (common::workspace(), home_with(""));
    let src = tempfile::tempdir().unwrap();
    let pkg = package(src.path(), &all_but(&[]), &["draw", "consent"]);
    let out = orrery_in(
        home.path(),
        &args(
            &quiet(dir.path()),
            &["install", &pkg.display().to_string(), "--yes"],
        ),
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        !text(&out.stderr).contains("does not draw"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn install_refuses_an_element_named_like_chrome() {
    let (dir, home) = (common::workspace(), home_with(""));
    let src = tempfile::tempdir().unwrap();
    let pkg = package(src.path(), &all_but(&[]), &["draw"]);
    let manifest = std::fs::read_to_string(pkg.join("orrery.toml")).unwrap();
    std::fs::write(
        pkg.join("orrery.toml"),
        manifest + "\n[[provides.elements]]\nid = \"consent\"\nfallback = \"text\"\nfixture = \"f.json\"\n",
    )
    .unwrap();
    let out = orrery_in(
        home.path(),
        &args(
            &quiet(dir.path()),
            &["install", &pkg.display().to_string(), "--yes"],
        ),
    );
    assert_ne!(out.status.code(), Some(0));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("consent") && stderr.contains("host"),
        "{stderr}"
    );
}

#[test]
fn install_runs_an_elements_fixture_and_refuses_a_broken_one() {
    let (dir, home) = (common::workspace(), home_with(""));
    let src = tempfile::tempdir().unwrap();
    let pkg = package(src.path(), &all_but(&[]), &["draw"]);
    let manifest = std::fs::read_to_string(pkg.join("orrery.toml")).unwrap();
    std::fs::write(
        pkg.join("orrery.toml"),
        manifest + "\n[[provides.elements]]\nid = \"acme.card\"\nfallback = \"text\"\nfixture = \"card.json\"\n",
    )
    .unwrap();
    let install = |home: &Path| {
        orrery_in(
            home,
            &args(
                &quiet(dir.path()),
                &["install", &pkg.display().to_string(), "--yes"],
            ),
        )
    };
    let broken = install(home.path());
    assert_ne!(broken.status.code(), Some(0), "the fixture is missing");
    assert!(
        text(&broken.stderr).contains("card.json"),
        "{}",
        text(&broken.stderr)
    );

    std::fs::write(pkg.join("card.json"), r#"{"props":{"title":"x"}}"#).unwrap();
    let ok = install(home.path());
    assert_eq!(ok.status.code(), Some(0), "{}", text(&ok.stderr));

    // `ext show` lists the client, the element, the grants and what is missing.
    let shown = orrery_in(
        home.path(),
        &args(&quiet(dir.path()), &["ext", "show", "acme-pkg"]),
    );
    assert_eq!(shown.status.code(), Some(0), "{}", text(&shown.stderr));
    let shown = text(&shown.stdout);
    assert!(shown.contains("acme") && shown.contains("human"), "{shown}");
    assert!(
        shown.contains("acme.card") && shown.contains("text"),
        "{shown}"
    );
    assert!(shown.contains("draw"), "{shown}");
}

#[test]
fn a_claim_nothing_defines_installs_warned_and_ext_show_says_so() {
    let (dir, home) = (common::workspace(), home_with(""));
    let src = tempfile::tempdir().unwrap();
    let mut draws = all_but(&[]);
    draws.push("acme.ghost");
    let pkg = package(src.path(), &draws, &["draw"]);
    let out = orrery_in(
        home.path(),
        &args(
            &quiet(dir.path()),
            &["install", &pkg.display().to_string(), "--yes"],
        ),
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains("acme.ghost") && text(&out.stderr).contains("not drawn"),
        "{}",
        text(&out.stderr)
    );
    let shown = orrery_in(
        home.path(),
        &args(&quiet(dir.path()), &["ext", "show", "acme-pkg"]),
    );
    let shown = text(&shown.stdout);
    assert!(
        shown.contains("acme.ghost") && shown.contains("not drawn"),
        "{shown}"
    );
}

// ---- attach, and who answers consent ----

/// Bare `orrery --ui acme` with the fixture client, on a workspace whose
/// `ask` list stops writes into `docs/`.
struct Ran {
    stderr: String,
    seen: serde_json::Value,
    written: bool,
}

fn run_client(draws: &[&str], grants: &[&str], managed: &str, declare: Option<&[&str]>) -> Ran {
    let dir = common::workspace();
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    let home = home_with(
        "[permissions]\nallow = [\"tool(*)\", \"read(./**)\", \"write(./**)\"]\nask = [\"write(./docs/**)\"]\n",
    );
    let pkg = package(&home.path().join(".orrery/extensions"), draws, grants);
    assert!(pkg.is_dir());
    let program_data = home.path().join("ProgramData");
    let _managed = (!managed.is_empty()).then(|| common::managed(home.path(), managed));
    std::fs::create_dir_all(&program_data).unwrap();
    let out_file = dir.path().join("client-out.json");
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_orrery"));
    cmd.env("ORRERY_SHIPPED_DIR", common::shipped());
    cmd.args(args(
        &base(
            dir.path(),
            &["tool-call-write-docs.jsonl", "text-turn.jsonl"],
        ),
        &["--ui", "acme"],
    ))
    .env("CLIENT_OUT", &out_file)
    .env("HOME", home.path())
    .env("USERPROFILE", home.path())
    .env("ProgramData", &program_data)
    .stdin(std::process::Stdio::null());
    if let Some(declare) = declare {
        cmd.env("CLIENT_DRAWS", format!("[{}]", list(declare)));
    }
    let out = cmd.output().expect("runs");
    let stderr = text(&out.stderr);
    let seen = std::fs::read_to_string(&out_file)
        .map(|s| serde_json::from_str(&s).unwrap())
        .unwrap_or(serde_json::Value::Null);
    Ran {
        stderr,
        seen,
        written: dir.path().join("docs/notes.md").exists(),
    }
}

#[test]
fn attach_refuses_a_client_missing_a_required_element_naming_it() {
    if !node_or_skip() {
        return;
    }
    // Installed by hand, so it is the attach that refuses.
    let ran = run_client(
        &["layout", "message", "footer", "status", "fullscreen"],
        &["draw"],
        "",
        None,
    );
    assert!(
        ran.stderr.contains("thread") && ran.stderr.contains("implement"),
        "{}",
        ran.stderr
    );
    assert!(ran.seen.is_null(), "the client never ran");
}

#[test]
fn a_client_without_a_consent_screen_is_refused_at_attach_naming_it() {
    if !node_or_skip() {
        return;
    }
    let ran = run_client(&all_but(&["consent"]), &["draw", "consent"], "", None);
    assert!(
        ran.stderr.contains("consent") && ran.stderr.contains("implement"),
        "{}",
        ran.stderr
    );
    assert!(ran.seen.is_null(), "the client never ran: {}", ran.seen);
    assert!(!ran.written);
}

#[test]
fn a_client_drawing_consent_with_the_grant_is_asked_and_answers() {
    if !node_or_skip() {
        return;
    }
    let ran = run_client(&all_but(&[]), &["draw", "consent"], "", None);
    assert_eq!(ran.seen["asked"], true, "{}", ran.stderr);
    assert_eq!(ran.seen["answer"], "ok", "{}", ran.stderr);
    assert!(ran.written, "allow-once wrote the file");
}

#[test]
fn a_client_declaring_at_attach_is_held_to_what_it_declares() {
    if !node_or_skip() {
        return;
    }
    // The manifest claims consent; the client, at attach, does not: refused.
    let declared = all_but(&["consent"]);
    let ran = run_client(&all_but(&[]), &["draw", "consent"], "", Some(&declared));
    let refusal = ran.seen["attachError"].as_str().unwrap_or_default();
    assert!(
        refusal.contains("consent") && refusal.contains("implement"),
        "{}",
        ran.seen
    );
    assert!(!ran.written);
}

#[test]
fn a_client_without_the_consent_grant_has_its_asks_denied_naming_the_grant() {
    if !node_or_skip() {
        return;
    }
    let ran = run_client(&all_but(&[]), &["draw"], "", None);
    assert_eq!(ran.seen["asked"], false, "{}", ran.stderr);
    assert!(!ran.written);
    let frames = ran.seen["frames"].to_string();
    assert!(frames.contains("consent grant"), "{frames}");
}

#[test]
#[cfg_attr(
    not(windows),
    ignore = "off Windows the managed layer is one system file: run alone, in order (see test.yml)"
)]
fn the_managed_layer_can_refuse_the_consent_grant() {
    if !node_or_skip() {
        return;
    }
    let ran = run_client(
        &all_but(&[]),
        &["draw", "consent"],
        "[ui]\nrefuse_grants = [\"consent\"]\n",
        None,
    );
    assert_eq!(ran.seen["asked"], false, "{}", ran.stderr);
    assert!(!ran.written);
    let frames = ran.seen["frames"].to_string();
    assert!(frames.contains("managed"), "{frames}");
}

// ---- install runs the client's fixtures (plan 36 gap 2, decision 0039 §5) ----

/// The package of [`package`], shipping fixtures for `with_fixtures`, which the
/// node client answers in probe mode (`ORRERY_CONFORMANCE=1`).
fn package_with_fixtures(
    root: &Path,
    draws: &[&str],
    grants: &[&str],
    with_fixtures: &[&str],
) -> std::path::PathBuf {
    let pkg = package(root, draws, grants);
    let manifest = pkg.join("orrery.toml");
    let src = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        src.replace("draws = [", "fixtures = \"fx\"\ndraws = ["),
    )
    .unwrap();
    std::fs::create_dir_all(pkg.join("fx")).unwrap();
    for id in with_fixtures {
        std::fs::write(
            pkg.join("fx").join(format!("{id}.json")),
            r#"{"base":{"title":"x"},"states":{"loading":{"busy":true}}}"#,
        )
        .unwrap();
    }
    pkg
}

fn install_with_failing(
    pkg: &Path,
    home: &Path,
    dir: &Path,
    failing: &str,
) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(args(
            &quiet(dir),
            &["install", &pkg.display().to_string(), "--yes"],
        ))
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .env("CLIENT_FAIL", failing)
        .env("ORRERY_PROBE_TIMEOUT_MS", "3000")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("runs")
}

#[test]
fn install_runs_the_fixtures_and_a_passing_client_installs_silently() {
    if !node_or_skip() {
        return;
    }
    let (dir, home) = (common::workspace(), home_with(""));
    let src = tempfile::tempdir().unwrap();
    let pkg = package_with_fixtures(
        src.path(),
        &all_but(&[]),
        &["draw", "consent"],
        &["thread", "consent"],
    );
    let out = install_with_failing(&pkg, home.path(), dir.path(), "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        !text(&out.stderr).contains("fixture"),
        "{}",
        text(&out.stderr)
    );
    assert!(
        home.path()
            .join(".orrery/extensions/acme-pkg/orrery.toml")
            .is_file()
    );
}

#[test]
fn install_refuses_a_client_failing_a_required_element_and_places_nothing() {
    if !node_or_skip() {
        return;
    }
    let (dir, home) = (common::workspace(), home_with(""));
    let src = tempfile::tempdir().unwrap();
    let pkg = package_with_fixtures(
        src.path(),
        &all_but(&[]),
        &["draw", "consent"],
        &["thread", "consent"],
    );
    let out = install_with_failing(&pkg, home.path(), dir.path(), "thread");
    assert_ne!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("thread") && stderr.contains("fixture") && stderr.contains("required"),
        "{stderr}"
    );
    assert!(
        !home.path().join(".orrery/extensions/acme-pkg").exists(),
        "nothing is left behind: {stderr}"
    );
}

#[test]
fn a_failing_consent_claim_refuses_the_install_like_not_drawing_it() {
    if !node_or_skip() {
        return;
    }
    let (dir, home) = (common::workspace(), home_with(""));
    let src = tempfile::tempdir().unwrap();
    let pkg = package_with_fixtures(
        src.path(),
        &all_but(&[]),
        &["draw", "consent"],
        &["thread", "consent"],
    );
    let out = install_with_failing(&pkg, home.path(), dir.path(), "consent");
    assert_ne!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("consent") && stderr.contains("fixture"),
        "{stderr}"
    );
    assert!(
        !home.path().join(".orrery/extensions/acme-pkg").exists(),
        "nothing is left behind"
    );
}

/// A claim outside the required set that fails its fixture installs, warned,
/// and is remembered as not drawn.
#[test]
fn a_failing_tier_two_claim_installs_warned_and_is_remembered_as_not_drawn() {
    if !node_or_skip() {
        return;
    }
    let (dir, home) = (common::workspace(), home_with(""));
    let src = tempfile::tempdir().unwrap();
    let mut draws = all_but(&[]);
    draws.push("markdown");
    let pkg = package_with_fixtures(
        src.path(),
        &draws,
        &["draw", "consent"],
        &["thread", "markdown"],
    );
    let out = install_with_failing(&pkg, home.path(), dir.path(), "markdown");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("markdown")
            && stderr.contains("fails its fixture")
            && stderr.contains("not drawn"),
        "{stderr}"
    );
    let receipt = home
        .path()
        .join(".orrery/registry/conformance/acme-pkg.json");
    let held =
        std::fs::read_to_string(&receipt).unwrap_or_else(|e| panic!("{}: {e}", receipt.display()));
    assert!(held.contains("markdown"), "{held}");
}

#[test]
fn a_client_that_never_answers_the_probe_is_refused_not_hung() {
    if !node_or_skip() {
        return;
    }
    let (dir, home) = (common::workspace(), home_with(""));
    let src = tempfile::tempdir().unwrap();
    let pkg = package_with_fixtures(src.path(), &all_but(&[]), &["draw"], &["thread"]);
    let out = install_with_failing(&pkg, home.path(), dir.path(), "*silent");
    assert_ne!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("thread") && stderr.contains("no answer"),
        "{stderr}"
    );
}

/// A client that leaves badly is said: the exit is never a silent non-zero.
#[test]
fn a_client_exiting_badly_is_named_in_the_message() {
    if !node_or_skip() {
        return;
    }
    let dir = common::workspace();
    let home = home_with("");
    package(
        &home.path().join(".orrery/extensions"),
        &all_but(&[]),
        &["draw", "consent", "tty"],
    );
    let out_file = dir.path().join("client-out.json");
    let ran = std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(args(
            &base(dir.path(), &["text-turn.jsonl"]),
            &["--ui", "acme"],
        ))
        .env("CLIENT_OUT", &out_file)
        .env("CLIENT_EXIT_CODE", "3")
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(std::process::Stdio::null())
        .output()
        .expect("runs");
    assert_ne!(ran.status.code(), Some(0));
    let stderr = text(&ran.stderr);
    assert!(
        stderr.contains("client \"acme\" exited") && stderr.contains('3'),
        "{stderr}"
    );
}
