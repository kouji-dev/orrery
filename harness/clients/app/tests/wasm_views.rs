//! Views in Rust (plan 54 R2.5), headless: a tiny guest (`tests/fixtures/wasm-view`, built here for
//! wasm32-wasip2 with the orrery-view crate) run by the app's host, its calls answered by a node that is the
//! real `view.*` answerer (policy and all) over a pipe, and its block drawn by `ui/tree.tsx` on nsh's engine.
//! No paid API, no real node process.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use orrery_app::{
    host::Core,
    node::Node,
    views::Status,
    wasm_views::{Build, Rebuild, WasmView},
};
use orrery_ext_api::ExtensionManifest;
use orrery_transport::view::{ViewFailure, Views};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};

/// The fixture built, or `None` (said out loud) when this toolchain has no wasm32-wasip2.
fn fixture() -> Option<PathBuf> {
    let libdir = std::process::Command::new("rustc")
        .args(["--print", "target-libdir", "--target", "wasm32-wasip2"])
        .output()
        .ok()
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));
    if !libdir.is_some_and(|d| d.is_dir()) {
        eprintln!(
            "SKIPPED: the wasm32-wasip2 target is not installed; `rustup target add wasm32-wasip2` runs these tests"
        );
        return None;
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wasm-view");
    // The build goes where `CARGO_TARGET_DIR` points (one folder for every worktree), read back from there.
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| dir.join("target"), PathBuf::from);
    let status = std::process::Command::new(env!("CARGO"))
        .args(["build", "--release", "--target", "wasm32-wasip2", "-j", "4"])
        .arg("--target-dir")
        .arg(&target)
        .current_dir(&dir)
        .status()
        .expect("cargo runs");
    assert!(status.success(), "the fixture view did not build");
    Some(target.join("wasm32-wasip2/release/wasm_view_fixture.wasm"))
}

/// A node on the other end of a pipe whose `view.*` answers are the node's own ([`Views`]).
async fn node(core: &Core, manifest: ExtensionManifest, ws: &Path) -> Node {
    let (app_side, node_side) = tokio::io::duplex(1 << 20);
    let (app_r, app_w) = tokio::io::split(app_side);
    let (node_r, node_w) = tokio::io::split(node_side);
    let views = Arc::new(Views::new(Arc::new(move |ext: &str| {
        (manifest.name.as_str() == ext)
            .then(|| manifest.clone())
            .ok_or_else(|| format!("`{ext}` is not installed"))
    })));
    let ws = vec![ws.to_path_buf()];
    let out = Arc::new(tokio::sync::Mutex::new(node_w));
    tokio::spawn(async move {
        let mut lines = BufReader::new(node_r).lines();
        let _hello = lines.next_line().await.unwrap();
        out.lock()
            .await
            .write_all(b"{\"format\":\"json\",\"protocol\":\"1.0\"}\n")
            .await
            .unwrap();
        while let Ok(Some(line)) = lines.next_line().await {
            let raw: Value = serde_json::from_str(&line).unwrap();
            let (views, ws, o) = (Arc::clone(&views), ws.clone(), Arc::clone(&out));
            tokio::spawn(async move {
                let id = raw["id"].clone();
                let reply = match views.answer(&raw, &ws, None).await {
                    Ok(v) => json!({ "t": "reply", "reqId": id, "ok": true, "value": v }),
                    Err(ViewFailure::Refused(r)) => {
                        json!({ "t": "reply", "reqId": id, "ok": false, "error": r.to_string(), "refused": r })
                    }
                    Err(ViewFailure::Error(e)) => {
                        json!({ "t": "reply", "reqId": id, "ok": false, "error": e })
                    }
                };
                let _ = o
                    .lock()
                    .await
                    .write_all(format!("{reply}\n").as_bytes())
                    .await;
            });
        }
    });
    Node::lines(app_r, app_w, core.listener()).await.unwrap()
}

/// The extension `fx`, which may run git only, with the built view as its entry.
fn extension(wasm: &Path) -> (tempfile::TempDir, ExtensionManifest) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("orrery.toml"),
        "[extension]\napi = \"orrery-ext/2\"\nid = \"fx\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[requires]\nspawn = [\"git\"]\n\n[surface.panel]\nentry = \"views/panel.wasm\"\nplace = \"pane.right\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("views")).unwrap();
    std::fs::copy(wasm, dir.path().join("views/panel.wasm")).unwrap();
    let manifest = ExtensionManifest::from_path(dir.path().join("orrery.toml")).unwrap();
    (dir, manifest)
}

/// The next status the block would show, within 20 s.
fn status(view: &WasmView) -> Status {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(s) = view.take_status() {
            return s;
        }
        assert!(Instant::now() < deadline, "the view said nothing");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A stand-in for `orrery`, as a script: it records its arguments beside itself, says `stderr` and exits `code`.
fn fake_harness(dir: &Path, name: &str, stderr: &[&str], code: i32) -> PathBuf {
    if cfg!(windows) {
        let path = dir.join(format!("{name}.cmd"));
        let mut s = String::from("@echo off\r\necho %* > \"%~dp0args.txt\"\r\n");
        for line in stderr {
            s.push_str(&format!("echo {} 1>&2\r\n", line.replace('>', "^>")));
        }
        s.push_str(&format!("exit /b {code}\r\n"));
        std::fs::write(&path, s).unwrap();
        path
    } else {
        let path = dir.join(format!("{name}.sh"));
        let mut s = String::from("#!/bin/sh\necho \"$@\" > \"$(dirname \"$0\")/args.txt\"\n");
        for line in stderr {
            s.push_str(&format!("echo '{line}' >&2\n"));
        }
        s.push_str(&format!("exit {code}\n"));
        std::fs::write(&path, s).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }
}

/// What a rebuild says next, within 10 s.
fn next(build: &mut Rebuild) -> Build {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(b) = build.tick() {
            return b;
        }
        assert!(Instant::now() < deadline, "the rebuild said nothing");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The fixture running in its block: the host, its node, the block drawn by `ui/tree.tsx`. Dropped in order, the
/// runtime last.
struct Block {
    app: Headless,
    _view: WasmView,
    core: Core,
    _ext: tempfile::TempDir,
    _ws: tempfile::TempDir,
    _rt: tokio::runtime::Runtime,
}

/// Starts the fixture in a block with the channel's `params` (`desktop`, `theme`), the shell's `theme` (`colour`)
/// and a focused agent on branch `feat-x`.
fn block(wasm: &Path, params: Value, theme: Value) -> Block {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let (ext, manifest) = extension(wasm);
    let core = Core::new(rt.handle().clone(), ws.path().to_path_buf());
    let n = rt.block_on(node(&core, manifest, ws.path()));
    *core.node.lock().unwrap() = Some(n);
    {
        let tab = json!({ "terminal": "t1", "name": "api", "command": "claude", "cwd": ws.path(), "machine": "local", "state": "running", "kind": "agent", "run": "claude", "branch": "feat-x" });
        let mut s = core.shared.lock().unwrap();
        s.focus = tab.clone();
        s.tabs = json!([tab]);
        s.theme = theme;
    }
    let channel = HostChannel::new();
    if let Value::Object(p) = params {
        channel.set_params(p);
    }
    core.serve_view(&channel, "fx:panel", "fx", "panel");
    let view = WasmView::new(&core, &channel, "fx:panel", "fx", "panel");
    view.load(&ext.path().join("views/panel.wasm"));
    assert_eq!(status(&view), Status::Ready);
    let bundle = orrery_app::bundles::view(ext.path(), "views/panel.wasm").expect("tree.tsx");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    // Tall enough for every row of the fixture.
    config.viewport = Size::new(Points(80.0 * 8.0), Points(60.0 * 16.0));
    let mut app = Headless::start(config).expect("the block starts");
    app.wait_for("text:count 0").unwrap();
    Block { app, _view: view, core, _ext: ext, _ws: ws, _rt: rt }
}

#[test]
fn a_rust_view_draws_what_a_typescript_view_draws() {
    let Some(wasm) = fixture() else { return };
    let mut b = block(&wasm, json!({}), json!({ "colour": true }));
    let app = &mut b.app;

    // `Agent.branch`: the focused session's, as the host sends it.
    app.wait_for("text:branch feat-x").unwrap();

    // A slotted child is the Modal's `footer`: on screen, and its press reaches the guest.
    app.press("text:Open").unwrap();
    app.wait_for("text:Done").unwrap();
    app.wait_for("text:inside").unwrap();
    app.press("text:Done").unwrap();
    app.wait_for("text:done pressed").unwrap();
    app.wait_for_gone("text:inside", Duration::from_secs(5)).unwrap();

    // `after` fires once; the one cancelled never does.
    app.press("text:Later").unwrap();
    app.wait_for("text:laters 1 nevers 0").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    assert!(app.shows("laters 1 nevers 0"), "{:?}", app.screen().texts());

    // `set_setting` reaches the app's `setSetting`, which refuses a key `fx` does not declare, with why and fix.
    app.press("text:Save setting").unwrap();
    app.wait_for("text:/setting refused: .*nope.* is not a setting .*fx.* \\/ Declare it/")
        .unwrap();

    // A press carries its position.
    app.press("text:Where").unwrap();
    app.wait_for("text:pressed at x known").unwrap();

    // A Field's `change` carries the value; a key bound with `bind_key_always` fires while the Field has the keys.
    app.type_text("text:type here", "hi").unwrap();
    app.wait_for("text:typed hi saved 0").unwrap();
    app.press_key("ctrl+e").unwrap();
    app.wait_for("text:typed hi saved 1").unwrap();

    // A Check's `change` carries true.
    app.press("text:/Agree/").unwrap();
    app.wait_for("text:checked true").unwrap();
    drop(b);
}

#[test]
fn a_token_follows_light_dark_and_no_colour() {
    let Some(wasm) = fixture() else { return };
    let colour = |params: Value, theme: Value| {
        let mut b = block(&wasm, params, theme);
        let colourless = theme_off(&b);
        let read = |b: &Block| {
            let s = b.app.screen();
            (s.span_style("text:tok").unwrap().color, s.span_style("text:plain").unwrap().color)
        };
        if colourless {
            // The host's answer to the block's first state call turns colour off: wait for it to draw.
            b.app
                .wait_until("tok drawn without colour", Duration::from_secs(10), |s| {
                    s.span_style("text:tok").map(|t| t.color) == s.span_style("text:plain").map(|t| t.color)
                })
                .unwrap();
        } else {
            b.app.wait_for("text:tok").unwrap();
        }
        read(&b)
    };
    let (dark, dark_plain) = colour(json!({ "desktop": true, "theme": "dark" }), json!({ "colour": true }));
    let (light, _) = colour(json!({ "desktop": true, "theme": "light" }), json!({ "colour": true }));
    let (none, none_plain) = colour(json!({ "desktop": true, "theme": "dark" }), json!({ "colour": false }));
    assert_ne!(dark, dark_plain, "$ok draws in its colour");
    assert_ne!(dark, light, "$ok follows light and dark");
    assert_eq!(none, none_plain, "no colour: $ok draws as plain text");
}

/// The shell's theme says no colour.
fn theme_off(b: &Block) -> bool {
    b.core.shared.lock().unwrap().theme["colour"] == false
}

#[test]
fn a_saved_crate_is_built_again_and_a_failed_build_says_why() {
    let tools = tempfile::tempdir().unwrap();
    let krate = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(krate.path().join("src")).unwrap();
    std::fs::write(
        krate.path().join("Cargo.toml"),
        "[package]\nname = \"fx\"\n",
    )
    .unwrap();
    std::fs::write(krate.path().join("src/lib.rs"), "fn a() {}\n").unwrap();
    let broken = fake_harness(
        tools.path(),
        "broken",
        &[
            "   Compiling fx v0.1.0",
            "error[E0425]: cannot find value `nope` in this scope",
            " --> src/lib.rs:1:9",
        ],
        101,
    );
    let mut build = Rebuild::new("fx", krate.path()).with_bin(&broken);
    // Nothing changed: nothing is built.
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(build.tick(), None);

    std::thread::sleep(Duration::from_millis(50));
    std::fs::write(krate.path().join("src/lib.rs"), "fn a() { nope }\n").unwrap();
    assert_eq!(next(&mut build), Build::Building);
    match next(&mut build) {
        Build::Failed(why) => {
            assert!(
                why.starts_with("the build failed: error[E0425]: cannot find value `nope`"),
                "{why}"
            );
            assert!(why.contains("src/lib.rs:1:9"), "{why}");
            assert!(why.contains("`orrery ext dev --rebuild fx`"), "{why}");
        }
        other => panic!("{other:?}"),
    }
    let args = std::fs::read_to_string(tools.path().join("args.txt")).unwrap();
    assert_eq!(args.trim(), "ext dev --rebuild fx");

    // Fixed and saved: built; the block's status reads it so (the reload on save takes the .wasm).
    let fine = fake_harness(tools.path(), "fine", &[], 0);
    let mut build = Rebuild::new("fx", krate.path()).with_bin(&fine);
    std::thread::sleep(Duration::from_millis(50));
    std::fs::write(krate.path().join("src/lib.rs"), "fn a() {}\n").unwrap();
    assert_eq!(next(&mut build), Build::Building);
    assert_eq!(next(&mut build), Build::Built);
    assert_eq!(orrery_app::views::built(Build::Built, true), Status::Ready);
    assert!(matches!(
        orrery_app::views::built(Build::Failed("x".into()), true),
        Status::Stale(_)
    ));
    assert!(matches!(
        orrery_app::views::built(Build::Failed("x".into()), false),
        Status::Stopped(_)
    ));

    // What the build writes (target/, the .wasm) is not a save.
    std::fs::create_dir_all(krate.path().join("target")).unwrap();
    std::fs::write(krate.path().join("target/out.wasm"), "x").unwrap();
    std::fs::create_dir_all(krate.path().join("views")).unwrap();
    std::fs::write(krate.path().join("views/panel.wasm"), "x").unwrap();
    let deadline = Instant::now() + Duration::from_millis(700);
    while Instant::now() < deadline {
        assert_eq!(build.tick(), None);
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_rust_view_draws_hears_presses_is_refused_and_says_when_it_traps() {
    let Some(wasm) = fixture() else { return };
    let rt = tokio::runtime::Runtime::new().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let (ext, manifest) = extension(&wasm);
    let core = Core::new(rt.handle().clone(), ws.path().to_path_buf());
    let n = rt.block_on(node(&core, manifest, ws.path()));
    *core.node.lock().unwrap() = Some(n);

    let channel = HostChannel::new();
    core.serve_view(&channel, "fx:panel", "fx", "panel");
    let view = WasmView::new(&core, &channel, "fx:panel", "fx", "panel");
    let entry = ext.path().join("views/panel.wasm");
    view.load(&entry);
    assert_eq!(status(&view), Status::Ready);

    let bundle = orrery_app::bundles::view(ext.path(), "views/panel.wasm")
        .expect("a .wasm entry draws with tree.tsx");
    let events = channel.clone();
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(60.0 * 8.0), Points(20.0 * 16.0));
    let mut app = Headless::start(config).expect("the block starts");

    // It draws, a name the ADE does not draw included.
    app.wait_for("text:count 0").unwrap();
    // It heard `state` once on taking over: what changed while it loaded (a tab opened) is not lost.
    app.wait_for("text:/states [1-9]/").unwrap();
    // The host's broadcast (a tab took the focus) reaches `handle` as `state`, through the block.
    let _ = events.send("app.state", serde_json::json!({ "focused": null, "tabs": [], "theme": { "colour": true } }));
    app.wait_for("text:/states [2-9]/").unwrap();
    // A timer asked for in `init`, before the instance could hear events and before this block listened, still
    // fires, once: the asks are held until it takes the events, and a block that starts later asks for them.
    app.wait_for("text:boots 1").unwrap();
    app.wait_for("text:stars").unwrap();
    app.wait_for("text:/Sparkle is not a component this ADE draws/")
        .unwrap();

    // A press reaches `handle`, and the next render draws.
    app.press("text:More").unwrap();
    app.wait_for("text:count 1").unwrap();

    // A call the extension did not declare is refused with why and the fix; the block hears it too.
    app.press("text:Run gh").unwrap();
    app.wait_for("text:/refused: .*gh.* \\/ .*\\[requires\\]/")
        .unwrap();
    let refused = core.shared.lock().unwrap().refused.clone();
    assert!(
        refused
            .iter()
            .any(|(k, r)| k == "fx:panel" && r["fix"].is_string()),
        "{refused:?}"
    );

    // A load that is not a component keeps the last good view.
    let bad = ext.path().join("views/bad.wasm");
    std::fs::write(&bad, b"not wasm").unwrap();
    view.load(&bad);
    match status(&view) {
        Status::Stale(why) => assert!(why.contains("is not a WebAssembly component"), "{why}"),
        other => panic!("{other:?}"),
    }
    app.press("text:More").unwrap();
    app.wait_for("text:count 2").unwrap();

    // A trap stops it and says what to do.
    app.press("text:Boom").unwrap();
    match status(&view) {
        Status::Stopped(why) => {
            assert!(why.contains("fx:panel stopped: it panicked"), "{why}");
            assert!(why.contains("press Reload"), "{why}");
        }
        other => panic!("{other:?}"),
    }
    // Reload starts it again.
    view.load(&entry);
    assert_eq!(status(&view), Status::Ready);
    app.wait_for("text:count 0").unwrap();

    // The Changes example, when it has been built: its imports are all linked.
    let changes = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../extensions/examples/changes-rs/views/panel.wasm");
    if changes.is_file() {
        let other = HostChannel::new();
        core.serve_view(&other, "changes-rs:panel", "changes-rs", "panel");
        let example = WasmView::new(&core, &other, "changes-rs:panel", "changes-rs", "panel");
        example.load(&changes);
        assert_eq!(status(&example), Status::Ready);
    }
    drop(rt);
}
