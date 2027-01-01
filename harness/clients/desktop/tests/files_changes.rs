//! Files and Changes on the desktop, as the person reported them (2026-12-05): each `#[ignore]`d test reproduces one
//! bug and passes once it is fixed (the reason names the cause). Two halves: the desktop shell over the fake node
//! (`common`), and the Files extension's own views (`harness/extensions/views/files`) run headless with the
//! desktop's params, their `view.*` calls answered here as a node would.

use crate::common;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use common::*;
use nsh_core::{Points, Size};
use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use serde_json::{Value, json};

// ── The shell: which Changes a changed file opens in ──────────────────────────────────────────────────────────────

fn term(id: &str, name: &str, cwd: &str, command: &str) -> Value {
    json!({ "terminal": id, "name": name, "command": command, "cwd": cwd, "state": "running" })
}

/// An agent session in a repository, with Files and both Changes installed in the dev home's order
/// (`[layout] right = ["changes-rs:panel", "changes:panel", …]`, which the host's list follows).
fn both_changes() -> (Node, Headless) {
    let node = Node::new();
    node.channel.handle("orrery.sessions", |call| {
        call.resolve(json!({ "folders": [{ "name": "home", "open": true, "shown": true }], "sessions": [{ "name": "api", "folder": "home", "dir": "C:/p/pay", "run": "claude" }], "shells": [], "shell": null, "home": "C:/Users/me", "found": [] }))
    });
    node.on("git", |d: &Value| {
        let folder = d["folder"].as_str().unwrap_or_default();
        Ok(json!({ "code": 0, "out": format!("{folder}\nmain\n"), "err": "" }))
    });
    let with = |key: &str, title: &str, place: &str, shows: &str| {
        let mut v = view(key, title, place);
        v["shows"] = json!(shows);
        v
    };
    node.answer(
        "views",
        json!([
            with(
                "changes-rs:panel",
                "Changes (Rust)",
                "pane.right",
                "repository"
            ),
            with("changes:panel", "Changes", "pane.right", "repository"),
            with("files:tree", "Files", "pane.left", "agent"),
        ]),
    );
    node.terminals(json!([term("t-01", "api", "C:/p/pay", "claude")]));
    let app = start(&node);
    (node, app)
}

/// Files hands a changed file to the shell (`setShared("changes", { path })`): it must open in the Changes view that
/// shows a file's diff and honours `props.path` (`views/changes`, `views/desktop.tsx`). The Rust twin reads no
/// props and has no diff: opened there, the file the person double-clicked is never shown.
#[test]
fn a_changed_file_from_files_opens_in_the_changes_view_that_shows_it() {
    let (node, mut app) = both_changes();
    // The running session is a tab under its folder `home` (decisions 0167, 0179).
    app.wait_for("label:Changes (Rust)").unwrap();
    app.send_host_event("view.shared", json!({ "ext": "files", "key": "changes", "value": { "path": "C:/p/pay/notes.md", "at": 1 } })).unwrap();
    let asked = node.wait_call(&mut app, "viewProps", |d| {
        d["props"]["path"] == "C:/p/pay/notes.md"
    });
    assert_eq!(
        asked["key"], "changes:panel",
        "the file went to {}",
        asked["key"]
    );
}

// ── The Files extension's views, headless with the desktop's params ───────────────────────────────────────────────

/// The agent's folder as the dev home's sessions write it (`dir = 'C:\…'`): backslashes.
const ROOT: &str = r"C:\p\shop";

fn files_dir() -> PathBuf {
    here().join("../../extensions/views/files")
}

/// A folder's entries as `view.list` answers them.
fn entries(list: &[(&str, bool)]) -> Value {
    json!({ "entries": list.iter().map(|(n, d)| json!({ "name": n, "dir": d })).collect::<Vec<_>>() })
}

/// What the fake node holds: folders (path -> entries), files (path -> text), images (path -> png base64), git's
/// status and file list (`-z`), what the last commit holds (file name -> text), the extension's settings, and every call.
#[derive(Default)]
struct Disk {
    dirs: Vec<(String, Value)>,
    files: Vec<(String, String)>,
    images: Vec<(String, String)>,
    status: String,
    all: String,
    committed: Vec<(String, String)>,
    settings: Value,
    calls: Vec<Value>,
    /// The app refuses `threads.picture`.
    no_picture: bool,
}

/// The view `entry` of Files, as the desktop window loads it (`window.rs`: `window` and `desktop` set), its host
/// answered from `disk`; `props` is what `@getorrery/app`'s `props()` reads (a pane's copy: its `__pane`).
fn files_view(entry: &str, disk: Arc<Mutex<Disk>>, props: Value) -> Headless {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("window".into(), json!(true));
    params.insert("desktop".into(), json!(true));
    channel.set_params(params);
    let tab = json!({ "terminal": "t-01", "name": "api", "command": "claude", "cwd": ROOT, "machine": orrery_app::machines::LOCAL, "state": "running", "kind": "agent", "run": "claude", "branch": "main" });
    let calls = Arc::clone(&disk);
    channel.handle("orrery.app", move |call| {
        let d = call.data().clone();
        let (settings, no_picture) = {
            let mut disk = calls.lock().unwrap();
            disk.calls.push(json!({ "app": d }));
            (disk.settings.clone(), disk.no_picture)
        };
        match d["op"].as_str().unwrap_or_default() {
            "state" => call.resolve(json!({ "focused": tab, "tabs": [tab], "theme": { "colour": true, "look": "dark" }, "settings": settings, "shared": {}, "desk": { "folders": [], "tabs": [], "panes": [], "sessions": [{ "id": "api", "sessionId": "s-api", "name": "api", "dir": ROOT, "machine": orrery_app::machines::LOCAL, "running": true }] } })),
            "props" => call.resolve(props.clone()),
            "threads" if no_picture && d["ask"] == "picture" => {
                call.reply(Err(refused("it has too many pixels", "Make it smaller")))
            }
            _ => call.resolve(Value::Null),
        }
    });
    let d2 = Arc::clone(&disk);
    channel.handle("orrery.view", move |call| {
        let r = call.data().clone();
        let mut disk = d2.lock().unwrap();
        disk.calls.push(r.clone());
        let path = r["path"].as_str().unwrap_or_default().to_owned();
        let answer = match r["t"].as_str().unwrap_or_default() {
            "view.list" => disk.dirs.iter().find(|(p, _)| *p == path).map(|(_, e)| e.clone()).ok_or(format!("could not list `{path}`")),
            "view.read" => disk.files.iter().find(|(p, _)| *p == path).map(|(_, t)| json!({ "text": t })).ok_or(format!("could not read `{path}`")),
            "view.image" => disk.images.iter().find(|(p, _)| *p == path).map(|(_, b)| json!({ "mime": "image/png", "base64": b })).ok_or(format!("could not read `{path}`")),
            "view.watch" => Ok(json!({ "watch": "w-1" })),
            "view.exec" => {
                let args: Vec<&str> = r["args"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                Ok(match args.as_slice() {
                    ["rev-parse", "--show-prefix"] => json!({ "code": 0, "stdout": "\n", "stderr": "", "truncated": false }),
                    [.., "status", "--untracked-files=normal", "--ignored=matching", "--porcelain=v1", "-z"] => json!({ "code": 0, "stdout": disk.status, "stderr": "", "truncated": false }),
                    [_, "show", at] if disk.committed.iter().any(|(n, _)| at.strip_prefix("HEAD:./") == Some(n)) => {
                        let text = disk.committed.iter().find(|(n, _)| at.ends_with(n.as_str())).map(|(_, t)| t.clone());
                        json!({ "code": 0, "stdout": text, "stderr": "", "truncated": false })
                    }
                    [_, "ls-files", ..] => json!({ "code": 0, "stdout": disk.all, "stderr": "", "truncated": false }),
                    _ => json!({ "code": 1, "stdout": "", "stderr": "", "truncated": false }),
                })
            }
            _ => Ok(Value::Null),
        };
        drop(disk);
        match answer {
            Ok(v) => call.resolve(v),
            Err(e) => call.reply(Err(json!({ "error": e }).to_string())),
        }
    });
    let bundle = orrery_app::bundles::view(&files_dir(), entry).expect("the Files view compiles");
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.ui_sets = vec![nsh_base::registry()];
    config.viewport = Size::new(Points(320.0), Points(600.0));
    // A desktop, as the app is: a pointer to hover with.
    config.environment.os = nsh_core::platform::Os::Windows;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    Headless::start(config).expect("the Files view starts")
}

/// The pane listens for a save asked of it, and has had the time to read its props: a fixed wait is too short when every
/// test starts its view at once.
fn wait_for_pane(app: &mut Headless, disk: &Arc<Mutex<Disk>>) {
    for _ in 0..200 {
        app.wait(Duration::from_millis(50)).unwrap();
        if asked(disk, "command")
            .iter()
            .any(|c| c["name"] == "files.pane-save")
        {
            return app.wait(Duration::from_millis(300)).unwrap();
        }
    }
    panic!(
        "the pane never offered files.pane-save: {:?}",
        asked(disk, "command")
    );
}

/// The Files pane's own props (`__pane`, decision 0184) holding one item, the file at `path`, shown; `root` as the
/// tree sends it (none: an item restored from `[[tabs]]`, which has its id only).
fn pane_props(path: &str, root: Option<&str>) -> Value {
    let props = match root {
        Some(root) => json!({ "path": path, "root": root, "at": 1 }),
        None => Value::Null,
    };
    let mut item = json!({ "id": path, "title": path.rsplit(['\\', '/']).next().unwrap_or(path) });
    if !props.is_null() {
        item["props"] = props;
    }
    json!({ "__pane": { "id": "ed", "tab": "t1", "kind": "files:editor", "title": "Files", "items": [item], "item": path, "shown": true } })
}

/// `C:\p\shop` holding `src\` (`a.ts` changed), `docs\` (nothing changed) and `b.ts`.
fn shop() -> Arc<Mutex<Disk>> {
    let src = format!(r"{ROOT}\src");
    let docs = format!(r"{ROOT}\docs");
    Arc::new(Mutex::new(Disk {
        dirs: vec![
            (
                ROOT.to_owned(),
                entries(&[("b.ts", false), ("docs", true), ("src", true)]),
            ),
            (src, entries(&[("a.ts", false)])),
            (docs, entries(&[("readme.md", false)])),
        ],
        status: " M src/a.ts\0".to_owned(),
        ..Disk::default()
    }))
}

fn colour(app: &Headless, selector: &str) -> String {
    format!(
        "{:?}",
        app.screen()
            .span_style(selector)
            .unwrap_or_else(|e| panic!("{selector}: {e}"))
            .color
    )
}

/// A folder opened shows what it holds (read when it opens).
#[test]
fn a_folder_opened_in_the_tree_shows_its_files() {
    let disk = shop();
    let mut app = files_view("views/tree.tsx", Arc::clone(&disk), json!({}));
    app.wait_for("text:b.ts").unwrap();
    app.press("text:src").unwrap();
    app.wait_for("text:a.ts").unwrap();
}

/// The node's watch names what changed with `/` (`orrery-transport/src/view.rs`, `ViewFrame::Changed`); the tree
/// keys an open folder by the path it listed, which on Windows has `\`: a file the agent writes must still appear.
#[test]
fn a_file_written_into_an_open_folder_appears() {
    let disk = shop();
    let mut app = files_view("views/tree.tsx", Arc::clone(&disk), json!({}));
    app.wait_for("text:b.ts").unwrap();
    app.press("text:src").unwrap();
    app.wait_for("text:a.ts").unwrap();
    disk.lock().unwrap().dirs[1].1 = entries(&[("a.ts", false), ("new.ts", false)]);
    app.send_host_event(
        "view.changed",
        json!({ "watch": "w-1", "path": "C:/p/shop/src/new.ts" }),
    )
    .unwrap();
    app.wait_for("text:new.ts").unwrap();
}

/// The board (`design/ade`, the file tree): a changed file's name takes its status colour, and so does every folder
/// above it; an unchanged one keeps the plain colour.
#[test]
fn a_changed_file_and_the_folders_above_it_are_coloured() {
    let disk = shop();
    let mut app = files_view("views/tree.tsx", Arc::clone(&disk), json!({}));
    app.wait_for("text:b.ts").unwrap();
    app.press("text:src").unwrap();
    app.wait_for("text:a.ts").unwrap();
    app.wait_for("text:M").unwrap();
    assert_ne!(
        colour(&app, "text:a.ts"),
        colour(&app, "text:b.ts"),
        "a changed file is drawn as an unchanged one"
    );
    assert_ne!(
        colour(&app, "text:src"),
        colour(&app, "text:docs"),
        "a folder holding a change is drawn as one that holds none"
    );
    // Folded too: the folder's colour comes from git, not from what the tree has listed.
    app.press("text:src").unwrap();
    app.wait_for_gone("text:a.ts", Duration::from_secs(2))
        .unwrap();
    assert_ne!(
        colour(&app, "text:src"),
        colour(&app, "text:docs"),
        "a folded folder holding a change is drawn as one that holds none"
    );
}

/// What the view asked the shell (`orrery.app` calls) with `op`.
fn asked(disk: &Arc<Mutex<Disk>>, op: &str) -> Vec<Value> {
    disk.lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| c["app"]["op"] == op)
        .map(|c| c["app"].clone())
        .collect()
}

/// `src` opened, so `a.ts` (changed) and `b.ts` (unchanged) are rows.
fn tree_with_src_open() -> (Arc<Mutex<Disk>>, Headless) {
    let disk = shop();
    let mut app = files_view("views/tree.tsx", Arc::clone(&disk), json!({}));
    app.wait_for("text:b.ts").unwrap();
    app.press("text:src").unwrap();
    app.wait_for("text:a.ts").unwrap();
    app.wait_for("text:M").unwrap();
    (disk, app)
}

/// One press on a changed file opens Changes on it, once no second press came (no flash on a double press).
#[test]
fn a_single_press_on_a_changed_file_opens_changes_on_it() {
    let (disk, mut app) = tree_with_src_open();
    app.press("text:a.ts").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(
        asked(&disk, "setShared")
            .iter()
            .all(|c| c["key"] != "changes"),
        "Changes opened before a second press could come"
    );
    app.wait(Duration::from_millis(500)).unwrap();
    let path = format!(r"{ROOT}\src\a.ts");
    assert!(
        asked(&disk, "setShared")
            .iter()
            .any(|c| c["key"] == "changes" && c["value"]["path"] == path.as_str()),
        "{:?}",
        asked(&disk, "setShared")
    );
}

/// One press on an unchanged file only selects it: nothing opens.
#[test]
fn a_single_press_on_an_unchanged_file_opens_nothing() {
    let (disk, mut app) = tree_with_src_open();
    app.press("text:b.ts").unwrap();
    app.wait(Duration::from_millis(800)).unwrap();
    let shared = asked(&disk, "setShared");
    assert!(shared.iter().all(|c| c["key"] != "changes"), "{shared:?}");
    assert!(asked(&disk, "tabs").is_empty() && asked(&disk, "openTab").is_empty());
}

/// A double press on a file (changed or not) opens it as an item of the tab's Files pane (decision 0184): its path
/// as the id, its name as the title, no icon (the app gives the file's), and never opens Changes.
#[test]
fn a_double_press_opens_the_file_in_the_files_pane() {
    let (disk, mut app) = tree_with_src_open();
    app.press("text:a.ts").unwrap();
    app.press("text:a.ts").unwrap();
    app.wait(Duration::from_millis(800)).unwrap();
    let path = format!(r"{ROOT}\src\a.ts");
    let opens = asked(&disk, "tabs");
    let open = opens
        .iter()
        .find(|c| c["ask"] == "openItem")
        .unwrap_or_else(|| panic!("no openItem: {opens:?}"));
    assert_eq!(open["args"]["kind"], "files:editor");
    assert_eq!(open["args"]["once"], "tab");
    let item = &open["args"]["item"];
    assert_eq!(
        json!([
            item["id"],
            item["title"],
            item["props"]["path"],
            item["props"]["root"]
        ]),
        json!([path, "a.ts", path, ROOT])
    );
    assert!(item.get("icon").is_none(), "{item}");
    assert!(
        asked(&disk, "openTab").is_empty(),
        "a file tab of its own was asked for"
    );
    assert!(
        asked(&disk, "setShared")
            .iter()
            .all(|c| c["key"] != "changes"),
        "the first press flashed Changes"
    );
}

/// A file opened in the File tab: its text in the Editor, with its language's colours (Rust here).
#[test]
fn a_file_opened_in_the_file_tab_shows_its_text() {
    let disk = shop();
    let path = format!(r"{ROOT}\src\main.rs");
    disk.lock()
        .unwrap()
        .files
        .push((path.clone(), "fn main() {\n    let x = 1;\n}\n".to_owned()));
    let mut app = files_view(
        "views/file.tsx",
        Arc::clone(&disk),
        pane_props(&path, Some(ROOT)),
    );
    app.wait_for("text:/main\\.rs/").unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    let reads: Vec<Value> = disk
        .lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| c["t"] == "view.read")
        .cloned()
        .collect();
    assert!(
        reads.iter().any(|c| c["path"] == path.as_str()),
        "the file was never read: {reads:?}"
    );
    let shown = app.screen().texts().join(" | ");
    // shortcut: headless gives the Editor's lines as whole spans, one colour each, so the syntax colours cannot be
    // checked here; the window's (nsh-platform-windows) drawing of `language` is what to check.
    assert!(shown.contains("fn main() {"), "{shown}");
    assert!(!shown.contains("could not read"), "{shown}");
}

/// A Markdown file opens as a file (unchanged, so Files opens it here, not in Changes).
#[test]
fn a_markdown_file_opens_in_the_file_tab() {
    let disk = shop();
    let path = format!(r"{ROOT}\docs\readme.md");
    disk.lock().unwrap().files.push((
        path.clone(),
        "# Title\n\nSome *text*, a [link](https://x.y) and ![a picture](p.png).\n".to_owned(),
    ));
    let mut app = files_view(
        "views/file.tsx",
        Arc::clone(&disk),
        pane_props(&path, Some(ROOT)),
    );
    // Its name is on the pane's strip, the app's (decision 0184 §3): the view shows the text.
    app.wait_for("text:/Title/").unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    let shown = app.screen().texts().join(" | ");
    assert!(
        !shown.contains("could not read") && !shown.contains("✗"),
        "{shown}"
    );
}

/// The outline at the preview's left (board \`files-markdown-outline\`): a row a heading, a tick at rest, opening under
/// the pointer into its name; a file with one heading has none.
#[test]
fn a_markdown_files_outline_lists_its_headings_and_opens_under_the_pointer() {
    let disk = shop();
    let path = format!(r"{ROOT}\docs\outline.md");
    disk.lock().unwrap().files.push((
        path.clone(),
        "# Guide\n\ntext\n\n## Goals\n\ntext\n\n### Limits\n\ntext\n".to_owned(),
    ));
    let mut app = files_view(
        "views/file.tsx",
        Arc::clone(&disk),
        pane_props(&path, Some(ROOT)),
    );
    app.wait_for("label:Goals").unwrap();
    let closed = rect(&app, "label:Goals");
    assert!(closed.h <= 9.0, "resting, a row is a tick: {closed:?}");
    app.hover("label:Goals").unwrap();
    app.wait(Duration::from_millis(900)).unwrap();
    let open = rect(&app, "label:Goals");
    assert!(
        open.h >= 25.0 && open.w > closed.w + 100.0,
        "open, a row holds its name: {open:?} from {closed:?}"
    );

    let one = format!(r"{ROOT}\docs\one.md");
    disk.lock()
        .unwrap()
        .files
        .push((one.clone(), "# Alone\n\ntext\n".to_owned()));
    let mut app = files_view(
        "views/file.tsx",
        Arc::clone(&disk),
        pane_props(&one, Some(ROOT)),
    );
    app.wait_for("text:/Alone/").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(
        !app.screen().matches("label:Alone").unwrap(),
        "one heading: nothing to navigate"
    );
}

/// A tab restored after a restart is opened with its path only (`[[tabs]] file`): it takes the folder of the running
/// session that holds it (decision 0168). Seen through a comment, which needs a session running in the file's
/// folder: with the file's own folder taken instead, alt+m would only say that no session runs there.
/// The box is the app's (`threads`, decision 0217).
#[test]
fn a_restored_file_tab_takes_its_sessions_folder() {
    let disk = shop();
    let path = format!(r"{ROOT}\docs\readme.md");
    disk.lock()
        .unwrap()
        .files
        .push((path.clone(), "# Title\n".to_owned()));
    let mut app = files_view("views/file.tsx", Arc::clone(&disk), pane_props(&path, None));
    app.wait_for("text:Source").unwrap();
    app.press("text:Source").unwrap();
    app.wait_for("text:/Title/").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.press_key("alt+m").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let wrote = asked(&disk, "threads")
        .into_iter()
        .find(|a| a["ask"] == "write")
        .expect("the box was asked for");
    assert_eq!(wrote["session"], "s-api");
    assert_eq!(wrote["place"]["quote"], "# Title");
}

/// The File tab colours each common language (nsh's Editor picks it from the file's name, `language="retry.ts"`):
/// in each sample two words of different kinds take different colours. A language left plain would draw both alike.
#[test]
fn common_languages_are_highlighted() {
    let samples: &[(&str, &str, &str, &str)] = &[
        ("a.ts", "export const alpha = 'beta';\n", "export", "'beta'"),
        (
            "a.tsx",
            "export const alpha = <div>beta</div>;\n",
            "export",
            "alpha",
        ),
        (
            "a.js",
            "function gamma() { return 42; }\n",
            "function",
            "42",
        ),
        ("a.json", "{ \"key\": 12 }\n", "\"key\"", "12"),
        ("a.rs", "fn main() {}\n", "fn", "main"),
        ("a.toml", "name = \"orrery\"\n", "name", "\"orrery\""),
        (
            "a.md",
            "# Heading\n\nplain words\n",
            "Heading",
            "plain words",
        ),
        ("a.py", "def delta():\n    return 7\n", "def", "delta"),
        ("a.html", "<div class=\"x\">hi</div>\n", "class", "\"x\""),
        ("a.css", ".box { color: red; }\n", "color", "red"),
        ("a.sh", "echo \"hello\"\n", "echo", "\"hello\""),
        ("a.yaml", "name: orrery\n", "name", "orrery"),
    ];
    let mut plain = Vec::new();
    for (name, text, a, b) in samples {
        let disk = shop();
        let path = format!(r"{ROOT}\src\{name}");
        disk.lock()
            .unwrap()
            .files
            .push((path.clone(), (*text).to_owned()));
        let mut app = files_view(
            "views/file.tsx",
            Arc::clone(&disk),
            pane_props(&path, Some(ROOT)),
        );
        // A Markdown file opens on its preview (decision 0168): its source is one press away.
        if name.ends_with(".md") {
            app.wait_for("text:Source").unwrap();
            app.press("text:Source").unwrap();
        }
        app.wait_for("text:/1/").unwrap();
        // The highlighter parses off the engine thread: give it a moment.
        let mut differ = false;
        for _ in 0..20 {
            app.wait(Duration::from_millis(100)).unwrap();
            if colour(&app, &format!("text:{a}")) != colour(&app, &format!("text:{b}")) {
                differ = true;
                break;
            }
        }
        if !differ {
            plain.push(format!(
                "{name}: {a} {:?} / {b} {:?}",
                app.screen()
                    .span_style(&format!("text:{a}"))
                    .map(|s| s.color),
                app.screen()
                    .span_style(&format!("text:{b}"))
                    .map(|s| s.color)
            ));
        }
    }
    assert!(plain.is_empty(), "drawn without syntax colours: {plain:?}");
}

// ── The tree's filter, drag to move, images and autosave ──────────────────────────────────────────────────────────

/// The filter searches the whole folder as git lists it, not only the folders opened: a file in a folder never
/// opened shows, with its folder; the others go.
#[test]
fn the_filter_narrows_the_tree_to_the_matching_files() {
    let disk = shop();
    disk.lock().unwrap().all = "b.ts\0docs/readme.md\0src/a.ts\0".to_owned();
    let mut app = files_view("views/tree.tsx", Arc::clone(&disk), json!({}));
    app.wait_for("text:b.ts").unwrap();
    app.type_text("label:Filter files", "rdme").unwrap();
    app.wait_for_gone("text:b.ts", Duration::from_secs(2))
        .unwrap();
    let shown = app.screen().texts().join("");
    assert!(
        shown.contains("readme.md") && shown.contains("docs"),
        "{shown}"
    );
    assert!(!shown.contains("a.ts"), "{shown}");
    // Nothing matches: the empty state, and Clear filter brings the tree back.
    app.clear("label:Filter files").unwrap();
    app.type_text("label:Filter files", "zzz").unwrap();
    app.wait_for("text:No file matches").unwrap();
    app.press("text:Clear filter").unwrap();
    app.wait_for("text:b.ts").unwrap();
}

/// A file dragged onto a folder moves there through the app's rename, and the move can be undone.
#[test]
fn a_file_dragged_onto_a_folder_moves_into_it() {
    let disk = shop();
    let mut app = files_view("views/tree.tsx", Arc::clone(&disk), json!({}));
    app.wait_for("text:b.ts").unwrap();
    let (f, t) = (rect(&app, "text:b.ts"), rect(&app, "text:docs"));
    app.drag(
        "text:b.ts",
        nsh_core::geometry::point(
            Points(t.x - f.x + 4.0),
            Points(t.y - f.y + t.h / 2.0 - f.h / 2.0),
        ),
    )
    .unwrap();
    let from = format!(r"{ROOT}\b.ts");
    let to = format!(r"{ROOT}\docs\b.ts");
    let mut runs = Vec::new();
    for _ in 0..20 {
        runs = asked(&disk, "run");
        if !runs.is_empty() {
            break;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    assert_eq!(
        runs.first().map(|r| r["args"].clone()),
        Some(json!([from, to])),
        "{runs:?}"
    );
    assert_eq!(runs[0]["name"], "fs.rename");
    app.wait_for("text:Undo").unwrap();
}

/// A tiny png: one pixel.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/// An image opened in a file tab shows as an Image, with its file size, and no editor reads it as text. So it does in an
/// app that gives no picture to comment on, and when the app refuses it: alt+m then says why.
#[test]
fn an_image_opens_as_a_picture() {
    for refuses in [false, true] {
        let disk = shop();
        let path = format!(r"{ROOT}\logo.png");
        {
            let mut d = disk.lock().unwrap();
            d.images.push((path.clone(), PNG.to_owned()));
            d.no_picture = refuses;
        }
        let mut app = files_view(
            "views/file.tsx",
            Arc::clone(&disk),
            pane_props(&path, Some(ROOT)),
        );
        app.wait_for("id:file-image").unwrap();
        app.wait_for("text:/ B/").unwrap();
        app.press_key("alt+m").unwrap();
        app.wait(Duration::from_millis(300)).unwrap();
        assert!(!app.shows("Done"), "no comments on it");
        let calls = disk.lock().unwrap().calls.clone();
        if refuses {
            assert!(
                calls
                    .iter()
                    .any(|c| c["app"]["op"] == "notify" && c.to_string().contains("too many pixels")),
                "not said why: {calls:?}"
            );
        }
        assert!(
            calls.iter().all(|c| c["t"] != "view.read"),
            "an image was read as text: {calls:?}"
        );
    }
}

/// `autosave = "delay"`: a second after the last edit the file is written, once.
#[test]
fn autosave_delay_writes_once() {
    let disk = shop();
    let path = format!(r"{ROOT}\src\main.rs");
    {
        let mut d = disk.lock().unwrap();
        d.files.push((path.clone(), "fn main() {}\n".to_owned()));
        d.settings = json!({ "autosave": "delay" });
    }
    let mut app = files_view(
        "views/file.tsx",
        Arc::clone(&disk),
        pane_props(&path, Some(ROOT)),
    );
    app.wait_for("label:Text of main.rs").unwrap();
    app.type_text("label:Text of main.rs", "x").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    let writes = |disk: &Arc<Mutex<Disk>>| {
        disk.lock()
            .unwrap()
            .calls
            .iter()
            .filter(|c| c["t"] == "view.write" && c["path"] == path.as_str())
            .count()
    };
    assert_eq!(writes(&disk), 0, "saved before the delay");
    app.wait(Duration::from_millis(1500)).unwrap();
    assert_eq!(writes(&disk), 1);
    app.wait(Duration::from_millis(1500)).unwrap();
    assert_eq!(writes(&disk), 1, "saved again with no edit");
}

/// A folder with more files than the pane holds: the tree keeps to the pane and scrolls (it grew with its rows
/// instead, so the rows below the pane could not be reached).
#[test]
fn a_long_folder_scrolls_in_the_pane() {
    let names: Vec<String> = (0..80).map(|i| format!("file-{i:03}.ts")).collect();
    let list: Vec<(&str, bool)> = names.iter().map(|n| (n.as_str(), false)).collect();
    let disk = Arc::new(Mutex::new(Disk {
        dirs: vec![(ROOT.to_owned(), entries(&list))],
        ..Disk::default()
    }));
    let mut app = files_view("views/tree.tsx", Arc::clone(&disk), json!({}));
    app.wait_for("text:file-000.ts").unwrap();
    let list = app
        .screen()
        .layout_nodes()
        .into_iter()
        .find(|n| {
            n.scroll
                .as_ref()
                .and_then(|s| s.content_size)
                .is_some_and(|c| c.height > n.bounds.size.height)
        })
        .expect("the tree scrolls: its rows run past it");
    assert!(
        list.bounds.origin.y.0 + list.bounds.size.height.0 <= 600.5,
        "the tree runs past the pane: {:?}",
        list.bounds
    );
    for _ in 0..30 {
        app.wheel(
            &format!("view:{}", list.id),
            nsh_core::geometry::point(Points(0.0), Points(400.0)),
        )
        .unwrap();
        app.wait(std::time::Duration::from_millis(30)).unwrap();
    }
    app.wait_for("text:file-079.ts").unwrap();
}

/// A file a viewer draws (decision 0212: `drawnBy` in the pane's own props) stays an item here, and costs nothing here:
/// no read, no watch, no git, and a save asked of it answers that there was nothing to write. Text pressed: it is read
/// and shown.
#[test]
fn files_neither_reads_nor_watches_a_file_another_copy_draws() {
    let disk = shop();
    let path = format!(r"{ROOT}\prices.csv");
    disk.lock()
        .unwrap()
        .files
        .push((path.clone(), "sku,price\nSH-1,4\n".to_owned()));
    let mut drawn = pane_props(&path, Some(ROOT));
    drawn["__pane"]["drawnBy"] = json!("tables:table");
    drawn["__pane"]["shown"] = json!(false);
    let mut app = files_view("views/file.tsx", Arc::clone(&disk), drawn.clone());
    let node_calls = || {
        let disk = disk.lock().unwrap();
        disk.calls
            .iter()
            .filter(|c| c["t"].is_string())
            .cloned()
            .collect::<Vec<_>>()
    };
    wait_for_pane(&mut app, &disk);
    app.send_host_event(
        "command",
        json!({ "name": "files.pane-save", "call": 7, "input": { "path": path }, "caller": { "kind": "extension" } }),
    )
    .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let answers = asked(&disk, "answer");
    assert_eq!(answers.len(), 1, "{answers:?}");
    assert_eq!(answers[0]["ok"], true, "{answers:?}");
    assert_eq!(answers[0]["value"], json!({ "path": path, "saved": false }));
    assert!(node_calls().is_empty(), "{:?}", node_calls());

    // Text pressed, then the viewer again.
    app.send_host_event("tab.props", pane_props(&path, Some(ROOT)))
        .unwrap();
    app.wait_for("text:/SH-1,4/").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.send_host_event("tab.props", drawn).unwrap();
    app.wait_for_gone("text:/SH-1,4/", Duration::from_secs(2))
        .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let read = node_calls()
        .iter()
        .filter(|c| c["t"] == "view.read")
        .count();
    app.send_host_event(
        "view.changed",
        json!({ "watch": "w-1", "path": "C:/p/shop/prices.csv" }),
    )
    .unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let after = node_calls();
    assert_eq!(
        after.iter().filter(|c| c["t"] == "view.read").count(),
        read,
        "read for a change while the viewer draws it"
    );
    assert_eq!(
        after.iter().filter(|c| c["t"] == "view.unwatch").count(),
        1,
        "its watch ended"
    );
}

/// The Files pane's own props with `paths` open and `shown` in front, drawn by Tables when `drawn`.
fn open_props(paths: &[&str], shown: &str, drawn: bool) -> Value {
    let mut props = pane_props(shown, Some(ROOT));
    let items: Vec<Value> = paths
        .iter()
        .map(|p| pane_props(p, Some(ROOT))["__pane"]["items"][0].clone())
        .collect();
    props["__pane"]["items"] = json!(items);
    if drawn {
        props["__pane"]["drawnBy"] = json!("tables:table");
        props["__pane"]["shown"] = json!(false);
    }
    props
}

/// From a table to a text file and back, the table's file costs nothing here; its Text then opens as itself, not in
/// the form (Changes) of the file that was in front before it.
#[test]
fn a_move_between_a_table_and_a_text_file_reads_the_text_file_only() {
    let disk = shop();
    let (code, table) = (format!(r"{ROOT}\src\a.ts"), format!(r"{ROOT}\prices.csv"));
    let csv = "sku,price\nSH-1,4\n".to_owned();
    {
        let mut d = disk.lock().unwrap();
        d.files = vec![
            (code.clone(), "let a = 2;\n".to_owned()),
            (table.clone(), csv.clone()),
        ];
        d.committed = vec![
            ("a.ts".to_owned(), "let a = 1;\n".to_owned()),
            ("prices.csv".to_owned(), csv),
        ];
    }
    let both = [code.as_str(), table.as_str()];
    let mut app = files_view(
        "views/file.tsx",
        Arc::clone(&disk),
        open_props(&both, &code, false),
    );
    let on_changes = |app: &mut Headless| {
        app.wait_for("text:/let a = 1/").unwrap();
        app.wait(Duration::from_millis(400)).unwrap();
        assert!(!app.screen().matches("label:Text of a.ts").unwrap());
    };
    on_changes(&mut app);
    for _ in 0..2 {
        app.send_host_event("tab.props", open_props(&both, &table, true))
            .unwrap();
        app.wait_for_gone("text:/let a = 1/", Duration::from_secs(2))
            .unwrap();
        app.wait(Duration::from_millis(300)).unwrap();
        app.send_host_event("tab.props", open_props(&both, &code, false))
            .unwrap();
        on_changes(&mut app);
    }
    let of_table: Vec<Value> = {
        let d = disk.lock().unwrap();
        d.calls
            .iter()
            .filter(|c| c["t"].is_string() && c.to_string().contains("prices.csv"))
            .cloned()
            .collect()
    };
    assert!(of_table.is_empty(), "{of_table:?}");

    app.send_host_event("tab.props", open_props(&both, &table, true))
        .unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    app.send_host_event("tab.props", open_props(&both, &table, false))
        .unwrap();
    app.wait_for("label:Text of prices.csv").unwrap();
    app.wait_for("text:/SH-1,4/").unwrap();
}

/// Text left on a line, Table, Text again: the same row at the same height (`file_scroll.rs` says why that stands for
/// the scroll).
#[test]
fn text_after_the_table_is_where_it_was_left() {
    let disk = shop();
    let path = format!(r"{ROOT}\prices.csv");
    let rows: String = (1..=300).map(|i| format!("row {i:03}\n")).collect();
    disk.lock().unwrap().files.push((path.clone(), rows));
    let only = [path.as_str()];
    let mut app = files_view(
        "views/file.tsx",
        Arc::clone(&disk),
        open_props(&only, &path, false),
    );
    app.wait_for("text:row 001").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.press_key("ctrl+g").unwrap();
    app.type_text("label:Go to a line", "150").unwrap();
    app.submit("label:Go to a line").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    app.wheel(
        "text:row 150",
        nsh_core::geometry::point(Points(0.0), Points(100.0)),
    )
    .unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    let left = rect(&app, "text:row 150").y;

    app.send_host_event("tab.props", open_props(&only, &path, true))
        .unwrap();
    app.wait_for_gone("text:row 150", Duration::from_secs(2))
        .unwrap();
    app.send_host_event("tab.props", open_props(&only, &path, false))
        .unwrap();
    app.wait_for("text:row 150").unwrap();
    // The place is set again after the Editor's next layouts.
    app.wait(Duration::from_millis(400)).unwrap();
    let back = rect(&app, "text:row 150").y;
    assert!(
        (back - left).abs() < 1.0,
        "row 150 was at {left}, is at {back}"
    );
}

/// `files.save` answered by a pane with nothing to save, while a second Files pane holds the unsaved edits: refused,
/// with the tab they are in, whether this pane's file is a table or a text read here. Both clean: nothing was unsaved.
#[test]
fn a_save_says_where_the_unsaved_edits_are_when_another_pane_holds_them() {
    let disk = shop();
    let path = format!(r"{ROOT}\prices.csv");
    disk.lock()
        .unwrap()
        .files
        .push((path.clone(), "sku,price\nSH-1,4\n".to_owned()));
    let only = [path.as_str()];
    let mut app = files_view(
        "views/file.tsx",
        Arc::clone(&disk),
        open_props(&only, &path, true),
    );
    let two_panes = |dirty: bool| {
        let pane = |id: &str, tab: &str, dirty: bool| json!({ "id": id, "tab": tab, "kind": "files:editor", "title": "Files", "items": [{ "id": path, "title": "prices.csv", "dirty": dirty }], "item": path, "focused": false });
        let tab = |id: &str, title: &str, pane: &str| json!({ "id": id, "folder": "shop", "title": title, "layout": "one", "panes": [pane], "active": id == "t1" });
        json!({ "focused": null, "tabs": [], "theme": { "colour": true, "look": "dark" }, "desk": {
            "folders": [{ "id": "shop", "name": "shop", "dir": ROOT, "machine": "local", "tabs": ["t1", "t2"] }],
            "tabs": [tab("t1", "api", "ed"), tab("t2", "web", "ed2")],
            "panes": [pane("ed", "t1", false), pane("ed2", "t2", dirty)],
            "sessions": [], "folder": "shop", "tab": "t1",
        } })
    };
    let save = |app: &mut Headless, call: u32| {
        app.send_host_event(
            "command",
            json!({ "name": "files.pane-save", "call": call, "input": { "path": path }, "caller": { "kind": "extension" } }),
        )
        .unwrap();
        app.wait(Duration::from_millis(300)).unwrap();
        let answers = asked(&disk, "answer");
        answers
            .into_iter()
            .find(|a| a["call"] == call)
            .unwrap_or_else(|| panic!("call {call} has no answer"))
    };
    wait_for_pane(&mut app, &disk);
    app.send_host_event("app.state", two_panes(true)).unwrap();
    let table = save(&mut app, 7);
    app.send_host_event("tab.props", open_props(&only, &path, false))
        .unwrap();
    app.wait_for("text:/SH-1,4/").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let text = save(&mut app, 8);
    for a in [table, text] {
        assert_eq!(a["ok"], false, "{a}");
        let why = a["error"].as_str().unwrap_or_default();
        assert!(
            why.contains("the tab \"web\" of the folder shop") && why.contains("ctrl+s"),
            "{why}"
        );
    }

    app.send_host_event("app.state", two_panes(false)).unwrap();
    let clean = save(&mut app, 9);
    assert_eq!(clean["value"], json!({ "path": path, "saved": false }));
    let node = disk.lock().unwrap();
    assert!(node.calls.iter().all(|c| c["t"] != "view.write"));
}
