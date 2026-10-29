//! Plan 38 task 2: the animation definition goes to a client that draws, at
//! attach, and never to the kernel's json output (decision 0043 section 2).
//! Provider is the fixture stream; nothing is paid for.

mod common;

use common::{args, base, event_types, home_with, orrery, orrery_in, orrery_with_stdin};

const ANIM: &str = "orrery.ui.anim";

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `run -p --json` is the kernel's output: events, no definition.
#[test]
fn run_json_prints_no_definition() {
    let dir = common::workspace();
    let out = orrery(&args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &["run", "-p", "hi", "--json"],
    ));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!event_types(&out.stdout).is_empty(), "it did stream events");
    assert!(
        !text(&out.stdout).contains(ANIM),
        "no definition in the kernel's output"
    );
    assert!(!text(&out.stdout).contains("viewBox"));
}

/// Bare `orrery` piped picks the json client; it is a machine, so it is given
/// no definition either, though it draws through the same channel.
#[test]
fn the_piped_json_client_is_given_no_definition() {
    let dir = common::workspace();
    let out = orrery_with_stdin(&base(dir.path(), &["text-turn.jsonl"]), "hi\n");
    assert!(event_types(&out.stdout).iter().any(|t| t == "RUN_FINISHED"));
    assert!(!text(&out.stdout).contains(ANIM), "{}", text(&out.stdout));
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

/// A package client speaking `orrery-client/1` over stdio receives the
/// definition before the first frame of the session, and only once.
#[test]
fn a_package_client_receives_the_definition_first() {
    if !node_or_skip() {
        return;
    }
    let dir = common::workspace();
    let home = home_with("");
    let pkg = home.path().join(".orrery/extensions/acme-pkg");
    std::fs::create_dir_all(&pkg).unwrap();
    let draws = [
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
    ]
    .map(|d| format!("\"{d}\""))
    .join(", ");
    std::fs::write(
        pkg.join("orrery.toml"),
        format!(
            "[extension]\napi = \"orrery-ext/1\"\nname = \"acme-pkg\"\nversion = \"0.1.0\"\nruntime = \"node\"\n\n\
             [[provides.clients]]\nid = \"acme\"\nrole = \"human\"\nentry = \"client.mjs\"\ndraws = [{draws}]\n\n\
             [grants]\nclient = [\"draw\"]\n"
        ),
    )
    .unwrap();
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/client-pkg/client.mjs"),
        pkg.join("client.mjs"),
    )
    .unwrap();
    std::fs::create_dir_all(home.path().join("ProgramData")).unwrap();
    let out_file = dir.path().join("client-out.json");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(args(
            &base(dir.path(), &["text-turn.jsonl"]),
            &["--ui", "acme"],
        ))
        .env("CLIENT_OUT", &out_file)
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(std::process::Stdio::null())
        .output()
        .expect("runs");
    let stderr = text(&out.stderr);
    let seen: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&out_file)
            .unwrap_or_else(|e| panic!("the client wrote nothing ({e}): {stderr}")),
    )
    .unwrap();
    assert_eq!(
        seen["anims"],
        serde_json::json!(["orrery"]),
        "once, by id: {seen}"
    );
    assert_eq!(
        seen["seqs"][0], 0,
        "before the session's own frames: {seen}"
    );
    let _ = orrery_in; // shared helper set; this file uses a subset
}
