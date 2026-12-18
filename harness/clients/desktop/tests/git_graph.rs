//! The Git graph extension's desktop view (`harness/extensions/views/git-graph`), run headless with the desktop's
//! params over a real repository made by `git` in a temp folder: its `view.exec` calls run the real git there.
//! A commit pressed shows its files; a file pressed shows its diff; a second commit compared shows the range; the
//! commit menu lists its items. Writes are not driven here (the extension's vitest runs them on a temp repository).

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A temp repository: First (a.txt), Second (a.txt changed, b.txt added), Third (c.txt added). Deleted on drop.
struct Repo(PathBuf);
impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn repo() -> Repo {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("orrery-git-graph-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ann"]);
    git(&dir, &["config", "user.email", "ann@x.y"]);
    git(&dir, &["config", "core.autocrlf", "false"]);
    let commit = |files: &[(&str, &str)], msg: &str| {
        for (f, t) in files {
            std::fs::write(dir.join(f), t).unwrap();
        }
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-q", "-m", msg]);
    };
    commit(&[("a.txt", "one\ntwo\n")], "First");
    commit(
        &[("a.txt", "one\nTWOCHANGED\n"), ("b.txt", "bee\n")],
        "Second",
    );
    commit(&[("c.txt", "sea\n")], "Third");
    Repo(dir)
}

/// The view as the desktop window loads it (`window` and `desktop` set), the focused agent in `dir`.
fn graph_view(dir: &Path) -> Headless {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let cwd = dir.to_string_lossy().into_owned();
    let tab = json!({ "terminal": "t-01", "name": "api", "command": "claude", "cwd": cwd, "machine": orrery_app::machines::LOCAL, "state": "running", "kind": "agent", "run": "claude", "branch": "main" });
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        match d["op"].as_str().unwrap_or_default() {
            "state" => call.resolve(json!({ "focused": tab, "tabs": [tab], "theme": { "colour": true, "look": "dark" }, "settings": {}, "shared": {} })),
            "props" => call.resolve(json!({})),
            _ => call.resolve(Value::Null),
        }
    });
    channel.handle("orrery.view", move |call| {
        let r = call.data().clone();
        if r["t"] != "view.exec" {
            return call.resolve(Value::Null);
        }
        let args: Vec<String> = r["args"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_str().map(str::to_owned))
            .collect();
        // Reads only: the view's writes are not driven by these tests.
        assert!(
            args.first().map(String::as_str) == Some("--no-optional-locks"),
            "a write ran: {args:?}"
        );
        let out = Command::new(r["cmd"].as_str().unwrap_or("git"))
            .args(&args)
            .current_dir(r["cwd"].as_str().unwrap_or("."))
            .output()
            .expect("git runs");
        call.resolve(json!({
            "code": out.status.code().unwrap_or(1),
            "stdout": String::from_utf8_lossy(&out.stdout),
            "stderr": String::from_utf8_lossy(&out.stderr),
            "truncated": false,
        }));
    });
    let ext = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/views/git-graph");
    let bundle =
        orrery_app::bundles::view(&ext, "views/panel.tsx").expect("the Git graph view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(1100.0), Points(800.0));
    config.environment.os = nsh_core::platform::Os::Windows;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    Headless::start(config).expect("the Git graph view starts")
}

fn shown(app: &Headless) -> String {
    app.screen().texts().join(" | ")
}

#[test]
fn a_commit_pressed_shows_its_details_and_files_and_a_file_its_diff() {
    let r = repo();
    let mut app = graph_view(&r.0);
    app.wait_for("text:Second").unwrap();
    app.press("text:Second").unwrap();
    app.wait_for("text:b.txt").unwrap();
    assert!(app.shows("Ann <ann@x.y>"), "{}", shown(&app));
    assert!(app.shows("2 files"), "{}", shown(&app));
    app.wait_for("text:Press a file to see its change.")
        .unwrap();
    app.press("text:a.txt").unwrap();
    // The diff draws both sides of the changed line.
    app.wait_for("text:TWOCHANGED").unwrap();
    assert!(app.shows("two"), "{}", shown(&app));
    app.wait_for_gone(
        "text:Press a file to see its change.",
        std::time::Duration::from_secs(3),
    )
    .unwrap();
    assert!(!shown(&app).contains("binary"), "{}", shown(&app));
}

#[test]
fn the_commit_menu_lists_its_items_and_compares_two_commits() {
    let r = repo();
    let mut app = graph_view(&r.0);
    app.wait_for("text:Third").unwrap();
    app.press("text:First").unwrap();
    app.wait_for("text:a.txt").unwrap();
    app.right_click("text:Third").unwrap();
    for item in [
        "Copy hash",
        "Copy message",
        "Create branch here…",
        "Checkout (detached HEAD)…",
        "Cherry-pick…",
        "Revert…",
        "Reset to here…",
    ] {
        app.wait_for(&format!("text:{item}"))
            .unwrap_or_else(|e| panic!("{item}: {e}\n{}", shown(&app)));
    }
    let first = git(&r.0, &["rev-parse", "--short=7", "HEAD~2"]);
    let third = git(&r.0, &["rev-parse", "--short=7", "HEAD"]);
    app.press(&format!("text:Compare with {first}")).unwrap();
    app.wait_for(&format!("text:Compare {first} → {third}"))
        .unwrap();
    // The range First..Third: a.txt changed, b.txt and c.txt added.
    app.wait_for("text:c.txt").unwrap();
    assert!(app.shows("3 files"), "{}", shown(&app));
}

#[test]
fn the_filter_keeps_the_matching_commits() {
    let r = repo();
    let mut app = graph_view(&r.0);
    app.wait_for("text:Third").unwrap();
    app.type_text("label:Filter commits", "sec").unwrap();
    app.wait_for_gone("text:Third", std::time::Duration::from_secs(3))
        .unwrap();
    assert!(app.shows("Second"), "{}", shown(&app));
}
