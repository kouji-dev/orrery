//! The Changes dialog in Rust (`extensions/examples/changes-rs`, its `desktop.rs`), headless as the desktop runs it:
//! the crate built for wasm32-wasip2, run by the app's host with `params.desktop`, its block drawn by `ui/tree.tsx`,
//! and its `view.*` calls answered by a fake node from a fake repository (`a.ts` staged, `b.ts` changed). No git, no
//! paid API.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use orrery_app::{host::Core, views::Status, wasm_views::WasmView};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};

const ROOT: &str = "C:/p/pay";

/// How long the fake node takes over each `view.exec`, in ms: a real git run takes about 50 here.
static EXEC_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The crate built for wasm32-wasip2 as `orrery ext dev` builds it, or `None` (said out loud) without the target.
fn built() -> Option<PathBuf> {
    let libdir = std::process::Command::new("rustc")
        .args(["--print", "target-libdir", "--target", "wasm32-wasip2"])
        .output()
        .ok()
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));
    if !libdir.is_some_and(|d| d.is_dir()) {
        eprintln!("SKIPPED: the wasm32-wasip2 target is not installed; `rustup target add wasm32-wasip2` runs this test");
        return None;
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/examples/changes-rs");
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| dir.join("target"), PathBuf::from);
    let status = std::process::Command::new(env!("CARGO"))
        .args(["build", "--release", "--target", "wasm32-wasip2", "-j", "4"])
        .arg("--target-dir")
        .arg(&target)
        .current_dir(&dir)
        .status()
        .expect("cargo runs");
    assert!(status.success(), "changes-rs did not build");
    Some(target.join("wasm32-wasip2/release/changes_rs.wasm"))
}

/// The fake repository: git's status (`-z`) and numstats, and every `view.*` call that reached the node.
struct Repo {
    status: String,
    numstat: String,
    cached: String,
    calls: Vec<Value>,
}

/// What the node answers `r` with, as git would on the fake repository.
fn answer(repo: &mut Repo, r: &Value) -> Value {
    let args: Vec<String> = r["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_owned)).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ok = |out: &str| json!({ "code": 0, "stdout": out, "stderr": "", "truncated": false });
    match r["t"].as_str().unwrap_or_default() {
        "view.exec" => match args.as_slice() {
            ["add", "--", "b.ts"] => {
                repo.status = repo.status.replace(" M b.ts", "M  b.ts");
                repo.cached.push_str("1\t0\tb.ts\0");
                repo.numstat.clear();
                ok("")
            }
            ["commit", "-q", "-m", _] => {
                repo.status.clear();
                repo.cached.clear();
                ok("")
            }
            [.., "status", "--porcelain=v1", "-z"] => ok(&repo.status),
            [.., "diff", "--numstat", "-z"] => ok(&repo.numstat),
            [.., "diff", "--cached", "--numstat", "-z"] => ok(&repo.cached),
            [.., "symbolic-ref", "--short", "-q", "HEAD"] => ok("main\n"),
            [.., "for-each-ref", _, "refs/heads/main"] => ok("origin/main\0\n"),
            [.., "rev-parse", "--show-toplevel"] => ok(&format!("{ROOT}\n")),
            [.., "cat-file", "-s", _] => ok("4\n"),
            [.., "show", _] => ok("one\n"),
            _ => ok(""),
        },
        "view.read" => json!({ "text": "one\ntwo\n" }),
        "view.list" => json!({ "entries": [] }),
        "view.watch" => json!({ "watch": "w-1" }),
        _ => Value::Null,
    }
}

/// A node on the other end of a pipe that answers from `repo`.
async fn node(core: &Core, repo: Arc<Mutex<Repo>>) -> orrery_app::node::Node {
    let (app_side, node_side) = tokio::io::duplex(1 << 20);
    let (app_r, app_w) = tokio::io::split(app_side);
    let (node_r, mut node_w) = tokio::io::split(node_side);
    tokio::spawn(async move {
        let mut lines = BufReader::new(node_r).lines();
        let _hello = lines.next_line().await.unwrap();
        node_w.write_all(b"{\"format\":\"json\",\"protocol\":\"1.0\"}\n").await.unwrap();
        while let Ok(Some(line)) = lines.next_line().await {
            let raw: Value = serde_json::from_str(&line).unwrap_or_default();
            let Some(id) = raw.get("id").cloned() else { continue };
            let ms = EXEC_MS.load(std::sync::atomic::Ordering::Relaxed);
            if ms > 0 && raw["t"] == "view.exec" {
                tokio::time::sleep(Duration::from_millis(ms)).await;
            }
            let value = {
                let mut repo = repo.lock().unwrap();
                if raw["t"].as_str().is_some_and(|t| t.starts_with("view.")) {
                    repo.calls.push(raw.clone());
                }
                answer(&mut repo, &raw)
            };
            let reply = json!({ "t": "reply", "reqId": id, "ok": true, "value": value });
            if node_w.write_all(format!("{reply}\n").as_bytes()).await.is_err() {
                return;
            }
        }
    });
    orrery_app::node::Node::lines(app_r, app_w, core.listener()).await.unwrap()
}

/// The git actions that reached the node, in order (git's reads, `--no-optional-locks`, left out).
fn actions(repo: &Arc<Mutex<Repo>>) -> Vec<String> {
    repo.lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| c["t"] == "view.exec" && c["cmd"] == "git")
        .map(|c| c["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_owned()).collect::<Vec<_>>())
        .filter(|a| a.first().map(String::as_str) != Some("--no-optional-locks"))
        .map(|a| a.join(" "))
        .collect()
}

fn ready(view: &WasmView) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(s) = view.take_status() {
            assert_eq!(s, Status::Ready);
            return;
        }
        assert!(Instant::now() < deadline, "the view said nothing");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The dialog on `repo`, as the desktop runs it: the runtime and the view to keep alive, the workspace to delete, the block.
fn dialog(wasm: &Path, repo: &Arc<Mutex<Repo>>) -> (tokio::runtime::Runtime, PathBuf, (Core, HostChannel, WasmView), Headless) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let ws = std::env::temp_dir().join(format!("orrery-changes-rs-{}", std::process::id()));
    std::fs::create_dir_all(&ws).unwrap();
    let core = Core::new(rt.handle().clone(), ws.clone());
    let n = rt.block_on(node(&core, Arc::clone(repo)));
    *core.node.lock().unwrap() = Some(n);
    {
        let tab = json!({ "terminal": "t1", "name": "pay", "command": "claude", "cwd": ROOT, "machine": orrery_app::machines::LOCAL, "state": "running", "kind": "agent", "run": "claude", "branch": "main" });
        let mut s = core.shared.lock().unwrap();
        s.focus = tab.clone();
        s.tabs = json!([tab]);
        s.theme = json!({ "colour": true, "look": "dark" });
    }
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    core.serve_view(&channel, "changes-rs:panel", "changes-rs", "panel");
    let view = WasmView::new(&core, &channel, "changes-rs:panel", "changes-rs", "panel");
    view.load(wasm);
    ready(&view);

    let mut config = EngineConfig::new(orrery_app::bundles::tree());
    config.host = channel.clone();
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(1100.0), Points(700.0));
    let app = Headless::start(config).expect("the block starts");

    (rt, ws, (core, channel, view), app)
}

#[test]
fn the_rust_dialog_stages_with_a_checkbox_and_commits_the_message_typed() {
    let Some(wasm) = built() else { return };
    let repo = Arc::new(Mutex::new(Repo {
        status: "M  a.ts\0 M b.ts\0".to_owned(),
        numstat: "1\t0\tb.ts\0".to_owned(),
        cached: "1\t0\ta.ts\0".to_owned(),
        calls: Vec::new(),
    }));
    let (rt, ws, view, mut app) = dialog(&wasm, &repo);

    app.wait_for("text:STAGED").unwrap();
    app.wait_for("text:UNSTAGED").unwrap();
    app.wait_for("text:Commit 1 staged").unwrap();

    let head = app.screen().id("text:STAGED").unwrap();
    app.press("label:Stage b.ts").unwrap();
    app.wait_for("text:Commit 2 staged").unwrap();
    // Drawn again in place: what did not change is the node it was, and a dialog of two files stays a few hundred
    // nodes (a list made again at each render had made 79,000 by here, and ran past a script's 2 s at 24 files).
    assert_eq!(app.screen().id("text:STAGED").unwrap(), head, "the group's head was made again");
    let made = app.screen().id("text:Unstage all").unwrap();
    assert!(made < 3000, "{made} nodes made for two files");

    app.type_text("label:Commit message", "Fix the totals").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.press("text:Commit 2 staged").unwrap();
    app.wait_for("text:No changes").unwrap();

    assert_eq!(actions(&repo), ["add -- b.ts", "commit -q -m Fix the totals"]);
    drop(app);
    drop(view);
    drop(rt);
    let _ = std::fs::remove_dir_all(ws);
}

/// A repository with 300 changed files (the size the dev home's own repository has): the dialog draws them and stays
/// alive. Seen in the window on 2026-12-06: a view's script ran out of its 256 MB nine seconds after the start.
#[test]
fn three_hundred_changed_files_draw_and_the_view_stays_alive() {
    let Some(wasm) = built() else { return };
    let mut status = String::new();
    let mut numstat = String::new();
    for i in 0..300 {
        let path = format!("src/area{}/part{}/file{i}.ts", i % 12, i % 5);
        status.push_str(&format!(" M {path}\0"));
        numstat.push_str(&format!("{}\t{}\t{path}\0", i % 9 + 1, i % 4));
    }
    let repo = Arc::new(Mutex::new(Repo { status, numstat, cached: String::new(), calls: Vec::new() }));
    let started = Instant::now();
    let (rt, ws, view, mut app) = dialog(&wasm, &repo);
    app.wait_for("text:UNSTAGED").unwrap();
    let drawn = started.elapsed();
    let first = app.screen().layout_nodes().iter().map(|v| v.id).max().unwrap_or(0);
    // Left to itself for a while (its watch and its timers run): still drawn, and no louder than a few reads.
    app.wait(Duration::from_millis(1500)).unwrap();
    let settled = app.screen().layout_nodes().iter().map(|v| v.id).max().unwrap_or(0);
    app.wait(Duration::from_secs(6)).unwrap();
    let idle = app.screen().layout_nodes().iter().map(|v| v.id).max().unwrap_or(0);
    // A tick that changes nothing draws nothing: the bridge skips an equal tree (it made 6,000 nodes a second).
    assert_eq!(idle, settled, "an idle dialog made {} nodes in 6 s (first draw {first})", idle - settled);
    assert!(app.shows("UNSTAGED"), "the view stopped: {:?}", app.screen().texts().iter().take(8).collect::<Vec<_>>());
    let reads = repo.lock().unwrap().calls.len();
    let nodes = app.screen().layout_nodes();
    eprintln!("300 files: drawn in {drawn:?}, {reads} view calls in all, {} views on screen, {} made in all", nodes.len(), nodes.iter().map(|v| v.id).max().unwrap_or(0));
    assert!(drawn < Duration::from_secs(10), "300 files took {drawn:?} to draw");
    assert!(reads < 60, "{reads} calls for one idle dialog");
    // The file pane is a windowed list: the rows in view, however many files changed (3,673 views before).
    assert!(nodes.len() < 1200, "{} views on screen for 300 files", nodes.len());
    drop(app);
    drop(view);
    drop(rt);
    let _ = std::fs::remove_dir_all(ws);
}

/// One file staged: how long from the press to the dialog showing it, each git run taking what a real one does.
#[test]
fn staging_one_file_is_quick_and_reads_once() {
    let Some(wasm) = built() else { return };
    let repo = Arc::new(Mutex::new(Repo {
        status: "M  a.ts\0 M b.ts\0".to_owned(),
        numstat: "1\t0\tb.ts\0".to_owned(),
        cached: "1\t0\ta.ts\0".to_owned(),
        calls: Vec::new(),
    }));
    let (rt, ws, view, mut app) = dialog(&wasm, &repo);
    app.wait_for("text:Commit 1 staged").unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    let before = repo.lock().unwrap().calls.len();
    EXEC_MS.store(50, std::sync::atomic::Ordering::Relaxed);
    let started = Instant::now();
    app.press("label:Stage b.ts").unwrap();
    app.wait_for("text:Commit 2 staged").unwrap();
    let took = started.elapsed();
    let calls: Vec<String> = repo.lock().unwrap().calls[before..]
        .iter()
        .map(|c| format!("{} {}", c["t"].as_str().unwrap_or_default(), c["args"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" ")).unwrap_or_default()))
        .collect();
    EXEC_MS.store(0, std::sync::atomic::Ordering::Relaxed);
    eprintln!("staged in {took:?} with {} calls:\n  {}", calls.len(), calls.join("\n  "));
    // The file moves before git answers (each run takes 50 ms here): a click waited for 12 runs (~0.9 s in a real
    // repository) before the list moved, then for 7.
    assert!(took < Duration::from_millis(250), "staging one file took {took:?}");
    // And git's own answer, read after the stage, keeps it there.
    app.wait(Duration::from_millis(1000)).unwrap();
    assert!(app.shows("Commit 2 staged"), "git's answer moved it back");
    drop(app);
    drop(view);
    drop(rt);
    let _ = std::fs::remove_dir_all(ws);
}
