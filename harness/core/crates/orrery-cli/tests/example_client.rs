//! Plan 36 task 11: the example client + tools package
//! (`extensions/examples/node-client`) on the real binary, fixture provider.
//! It is what the tutorial in `extensions/README.md` walks through.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{args, base, home_with, orrery_in, quiet};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn example() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../extensions/examples/node-client")
        .canonicalize()
        .expect("the example package exists")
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

fn install_from(pkg: &Path, home: &Path, dir: &Path) -> std::process::Output {
    orrery_in(
        home,
        &args(
            &quiet(dir),
            &["install", &pkg.display().to_string(), "--yes"],
        ),
    )
}

fn install(home: &Path, dir: &Path) -> std::process::Output {
    install_from(&example(), home, dir)
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let name = entry.file_name();
        if name == "node_modules" {
            continue;
        }
        let dest = to.join(&name);
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

#[test]
fn install_passes_its_fixtures_and_says_nothing_about_elements() {
    if !node_or_skip() {
        return;
    }
    let (dir, home) = (common::workspace(), home_with(""));
    let out = install(home.path(), dir.path());
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let stderr = text(&out.stderr);
    assert!(
        !stderr.contains("does not draw") && !stderr.contains("fixture"),
        "{stderr}"
    );
    assert!(
        home.path()
            .join(".orrery/extensions/example-client/orrery.toml")
            .is_file()
    );
}

#[test]
fn ext_show_lists_the_client_the_element_and_the_tools() {
    if !node_or_skip() {
        return;
    }
    let (dir, home) = (common::workspace(), home_with(""));
    assert_eq!(install(home.path(), dir.path()).status.code(), Some(0));
    let shown = orrery_in(
        home.path(),
        &args(&quiet(dir.path()), &["ext", "show", "example-client"]),
    );
    let shown = text(&shown.stdout);
    assert!(
        shown.contains("example") && shown.contains("named"),
        "{shown}"
    );
    assert!(
        shown.contains("example.note") && shown.contains("text"),
        "the element and its fallback: {shown}"
    );
    assert!(
        shown.contains("word_count") && shown.contains("slug"),
        "the tools: {shown}"
    );
    assert!(shown.contains("consent"), "the grants: {shown}");
}

#[test]
fn the_client_draws_a_turn() {
    if !node_or_skip() {
        return;
    }
    let (dir, home) = (common::workspace(), home_with(""));
    assert_eq!(install(home.path(), dir.path()).status.code(), Some(0));
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(args(
            &base(dir.path(), &["text-turn.jsonl"]),
            &["--ui", "example"],
        ))
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("runs");
    child.stdin.take().unwrap().write_all(b"read it\n").unwrap();
    let out = child.wait_with_output().unwrap();
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert!(
        stdout.contains("three crates: proto, provider and kernel."),
        "the reply: {stdout}"
    );
    assert!(!stderr.contains("does not draw"), "{stderr}");
}

/// It draws `consent` and holds the grant, so the ask reaches it and its answer
/// settles the run.
#[test]
fn the_client_answers_an_ask() {
    if !node_or_skip() {
        return;
    }
    let dir = common::workspace();
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    let home = home_with(
        "[permissions]\nallow = [\"tool(*)\", \"read(./**)\", \"write(./**)\"]\nask = [\"write(./docs/**)\"]\n",
    );
    assert_eq!(install(home.path(), dir.path()).status.code(), Some(0));
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .args(args(
            &base(
                dir.path(),
                &["tool-call-write-docs.jsonl", "text-turn.jsonl"],
            ),
            &["--ui", "example"],
        ))
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("runs");
    let seen = Arc::new(Mutex::new(String::new()));
    let sink = Arc::clone(&seen);
    let stdout = child.stdout.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let mut s = sink.lock().unwrap();
            s.push_str(&line);
            s.push('\n');
        }
    });
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"write it\n").unwrap();
    let wait = |needle: &str| {
        let started = Instant::now();
        while !seen.lock().unwrap().contains(needle) {
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "no `{needle}` in: {}",
                seen.lock().unwrap()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    wait("[y] allow once");
    assert!(
        !dir.path().join("docs/notes.md").exists(),
        "the write waits for the answer"
    );
    stdin.write_all(b"y\n").unwrap();
    wait("three crates");
    assert!(
        dir.path().join("docs/notes.md").exists(),
        "allow once wrote the file"
    );
    drop(stdin);
    let _ = child.wait();
}

/// A package missing a required element is an error naming it, telling the
/// author to implement it, and nothing is left behind. This is a fixture copy,
/// not the tutorial example.
#[test]
fn a_package_missing_a_required_element_is_refused_at_install_naming_it() {
    if !node_or_skip() {
        return;
    }
    let (dir, home) = (common::workspace(), home_with(""));
    let copy = tempfile::tempdir().unwrap();
    let pkg = copy.path().join("example-client");
    copy_dir(&example(), &pkg);
    let manifest = std::fs::read_to_string(pkg.join("orrery.toml")).unwrap();
    std::fs::write(
        pkg.join("orrery.toml"),
        manifest.replace("\"exit\", \"notify\", \"mode\"", "\"exit\", \"notify\""),
    )
    .unwrap();
    let out = install_from(&pkg, home.path(), dir.path());
    assert_ne!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("mode")
            && stderr.contains("implement")
            && stderr.contains("Writing a client"),
        "{stderr}"
    );
    assert!(
        !home
            .path()
            .join(".orrery/extensions/example-client")
            .exists(),
        "nothing is left behind"
    );
}

/// Claiming an element the client cannot draw fails its fixture at install.
#[test]
fn a_claim_the_client_cannot_draw_is_refused_at_install() {
    if !node_or_skip() {
        return;
    }
    let (dir, home) = (common::workspace(), home_with(""));
    let copy = tempfile::tempdir().unwrap();
    let pkg = copy.path().join("example-client");
    copy_dir(&example(), &pkg);
    // A fixture the renderer cannot survive: `choices` is not a list.
    std::fs::write(
        pkg.join("fixtures/consent.json"),
        r#"{"base":{"choices":"not a list"}}"#,
    )
    .unwrap();
    let out = install_from(&pkg, home.path(), dir.path());
    assert_ne!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("consent") && stderr.contains("fixture"),
        "{stderr}"
    );
}
