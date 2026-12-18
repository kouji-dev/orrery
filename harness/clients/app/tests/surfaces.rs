//! JSON surfaces in the app (decision 0155), headless: the host's runner
//! against a node that is the real `view.*` answerer (policy and all) over a
//! pipe, a local HTTP server for the `http` feed, and the shell drawn into an
//! in-memory buffer for the keys. No paid API, no real node process.

use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use nsh_engine::HostChannel;
use nsh_platform_tui::{AppOptions, AppView, Input, Modifiers, MouseButton, MouseInput, MouseKind};
use orrery_app::{extensions::Installed, host::Core, node::Node};
use orrery_ext_api::ExtensionManifest;
use orrery_transport::view::{CallFuture, Fetch, ViewFailure, Views};
use ratatui_core::{backend::TestBackend, terminal::Terminal};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};

/// A GET over a plain socket to `localhost`: the node's transport, without TLS.
struct LocalGet;

impl Fetch for LocalGet {
    fn get<'a>(
        &'a self,
        url: &'a str,
        _headers: &'a std::collections::BTreeMap<String, String>,
        _ceiling: u64,
    ) -> CallFuture<'a> {
        Box::pin(async move {
            let rest = url
                .strip_prefix("http://localhost:")
                .ok_or("localhost only")?;
            let (port, path) = rest.split_once('/').unwrap_or((rest, ""));
            let port: u16 = port.parse().map_err(|_| "a port".to_owned())?;
            let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .map_err(|e| e.to_string())?;
            let ask = format!("GET /{path} HTTP/1.0\r\nHost: localhost\r\n\r\n");
            s.write_all(ask.as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            let mut buf = Vec::new();
            s.read_to_end(&mut buf).await.map_err(|e| e.to_string())?;
            let text = String::from_utf8_lossy(&buf).into_owned();
            let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
            let status: u16 = head
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            Ok(json!({ "status": status, "text": body, "truncated": false }))
        })
    }
}

/// A local server answering every GET with `body`.
async fn serve_json(body: &'static str) -> u16 {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            tokio::spawn(async move {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf).await;
                let answer = format!(
                    "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(answer.as_bytes()).await;
            });
        }
    });
    port
}

/// A node on the other end of a pipe whose `view.*` answers are the node's
/// own ([`Views`]), over `manifests` and the workspace `ws`.
async fn node(core: &Core, manifests: Vec<ExtensionManifest>, ws: &Path) -> Node {
    let (app_side, node_side) = tokio::io::duplex(1 << 20);
    let (app_r, app_w) = tokio::io::split(app_side);
    let (node_r, node_w) = tokio::io::split(node_side);
    let views = Arc::new(
        Views::new(Arc::new(move |ext: &str| {
            manifests
                .iter()
                .find(|m| m.name.as_str() == ext)
                .cloned()
                .ok_or_else(|| format!("`{ext}` is not installed"))
        }))
        .with_fetch(Arc::new(LocalGet)),
    );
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
        let (push, mut frames) = tokio::sync::mpsc::channel::<Value>(256);
        let o = Arc::clone(&out);
        tokio::spawn(async move {
            while let Some(f) = frames.recv().await {
                let _ = o.lock().await.write_all(format!("{f}\n").as_bytes()).await;
            }
        });
        while let Ok(Some(line)) = lines.next_line().await {
            let raw: Value = serde_json::from_str(&line).unwrap();
            let (views, ws, push, o) = (
                Arc::clone(&views),
                ws.clone(),
                push.clone(),
                Arc::clone(&out),
            );
            tokio::spawn(async move {
                let id = raw["id"].clone();
                let reply = match views.answer(&raw, &ws, Some(&push)).await {
                    Ok(v) => json!({ "t": "reply", "reqId": id, "ok": true, "value": v }),
                    Err(ViewFailure::Refused(r)) => {
                        json!({ "t": "reply", "reqId": id, "ok": false, "error": r.to_string(), "refused": r })
                    }
                    Err(ViewFailure::Error(e)) => {
                        json!({ "t": "reply", "reqId": id, "ok": false, "error": e })
                    }
                    Err(ViewFailure::Missing(e)) => {
                        json!({ "t": "reply", "reqId": id, "ok": false, "error": e, "code": orrery_transport::reply::MISSING })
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

/// An extension folder with `orrery.toml` (`requires`) and `board.json` (`file`).
fn extension(id: &str, requires: &str, file: &Value) -> (tempfile::TempDir, Installed) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("orrery.toml"),
        format!(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"{id}\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[requires]\n{requires}\n\n[surface.board]\npath = \"./board.json\"\n"
        ),
    )
    .unwrap();
    std::fs::write(dir.path().join("board.json"), file.to_string()).unwrap();
    let manifest = ExtensionManifest::from_path(dir.path().join("orrery.toml")).unwrap();
    let installed = Installed {
        id: id.to_owned(),
        dir: dir.path().to_path_buf(),
        dev: false,
        manifest,
    };
    (dir, installed)
}

fn text(t: &str) -> Value {
    json!({ "@call": "formatString", "args": { "value": t } })
}

fn surface(components: Value) -> Value {
    json!({ "version": "1.0", "createSurface": { "surfaceId": "board",
        "catalogId": "https://getorrery.dev/a2ui/catalog/v1.json", "components": components } })
}

/// Waits until the list's entry `key` (as JSON text) holds `want`.
fn wait_for(core: &Core, key: &str, want: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let list = core.surfaces.list();
        let entry = list
            .as_array()
            .and_then(|l| l.iter().find(|e| e["key"] == key))
            .cloned()
            .unwrap_or(Value::Null);
        if entry.to_string().contains(want) {
            return entry;
        }
        assert!(
            Instant::now() < deadline,
            "`{want}` never showed in {entry:#}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn feeds_read_through_the_node_follow_their_file_and_server_and_rules_keep_state() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let ws = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(ws.path().join(".ci")).unwrap();
    std::fs::write(
        ws.path().join(".ci/status.json"),
        r#"{"workflow":"ci","status":"passing"}"#,
    )
    .unwrap();
    let port = rt.block_on(serve_json(r#"{"runs":[{"n":1},{"n":2}]}"#));
    let board = json!({
        "place": "pane.right", "title": "CI", "state": { "seen": 0 },
        "feeds": {
            "status": { "file": ".ci/status.json" },
            "api": { "http": { "url": format!("http://localhost:{port}/runs") }, "every": 3, "select": "/runs" }
        },
        "on": [{ "event": "feed.updated", "if": { "@path": "/event/added" },
                 "do": [{ "event": { "name": "state.inc", "context": { "path": "/seen" } } }] }],
        "a2ui": surface(json!([
            { "id": "root", "component": "Column", "children": ["head", "api", "seen"] },
            { "id": "head", "component": "Text", "text": text("${/feeds/status/rows/0/workflow} is ${/feeds/status/rows/0/status}") },
            { "id": "api", "component": "Text", "text": text("${/feeds/api/count} runs") },
            { "id": "seen", "component": "Text", "text": text("seen ${/state/seen}") }
        ])),
    });
    let (_ext, ci) = extension(
        "ci",
        "read = [\"$WORKSPACE/.ci/**\"]\nnet = [\"localhost\"]",
        &board,
    );
    // The same file feed, but nothing in [requires] lets it read.
    let (_bare, bare) = extension(
        "bare",
        "",
        &json!({ "feeds": { "status": { "file": ".ci/status.json" } },
                 "a2ui": surface(json!([{ "id": "root", "component": "Text", "text": "bare" }])) }),
    );
    let core = Core::new(rt.handle().clone(), ws.path().to_path_buf());
    let state = tempfile::tempdir().unwrap();
    core.surfaces.set_state_dir(state.path().to_path_buf());
    let manifests = vec![ci.manifest.clone(), bare.manifest.clone()];
    let n = rt.block_on(node(&core, manifests, ws.path()));
    *core.node.lock() = Some(n);
    core.surfaces.sync_from(&core, &[ci, bare]);

    // A file feed shows the file, and the next write.
    wait_for(&core, "ci:board", "ci is passing");
    std::fs::write(
        ws.path().join(".ci/status.json"),
        r#"{"workflow":"ci","status":"failing"}"#,
    )
    .unwrap();
    wait_for(&core, "ci:board", "ci is failing");
    // An http feed, fetched by the node from a local server.
    wait_for(&core, "ci:board", "2 runs");
    // `feed.updated` with rows added: the rule counted, and the state is kept for the workspace.
    let entry = wait_for(&core, "ci:board", "seen 2");
    assert_eq!(entry["place"], "pane.right");
    assert_eq!(entry["kind"], "json");
    let kept = orrery_mods::state_file(state.path(), ws.path(), "ci", "board");
    let deadline = Instant::now() + Duration::from_secs(5);
    // The rule runs once per feed frame: wait for the second write, not only for the file.
    let read = || -> Value {
        std::fs::read_to_string(&kept)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null)
    };
    while read()["seen"].as_u64().unwrap_or(0) < 2 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    let saved = read();
    assert!(saved["seen"].as_u64().unwrap_or(0) >= 2, "{saved}");

    // A refused feed says why and the fix in the block.
    let entry = wait_for(&core, "bare:board", "may not read");
    let problems = entry["detail"]["problems"].to_string();
    assert!(problems.contains("feed `status`"), "{problems}");
    assert!(problems.contains("[requires] read"), "{problems}");
    drop(rt);
}

#[test]
fn a_press_runs_a_host_event_and_a_file_that_is_refused_lists_why() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let board = json!({
        "state": { "n": 0 },
        "a2ui": surface(json!([
            { "id": "root", "component": "Column", "children": ["count", "more"] },
            { "id": "count", "component": "Text", "text": text("n is ${/state/n}") },
            { "id": "more", "component": "Button", "child": "l",
              "action": { "event": { "name": "state.inc", "context": { "path": "/n" } } } },
            { "id": "l", "component": "Text", "text": "More" }
        ])),
    });
    let (_ext, counter) = extension("counter", "", &board);
    // A rule that sends a prompt is refused at load, as the harness refuses it.
    let (_bad, bad) = extension(
        "bad",
        "",
        &json!({ "on": [{ "event": "turn.end", "do": [{ "event": { "name": "prompt.send", "context": { "text": "x" } } }] }] }),
    );
    let core = Core::new(rt.handle().clone(), ws.path().to_path_buf());
    let state = tempfile::tempdir().unwrap();
    core.surfaces.set_state_dir(state.path().to_path_buf());
    core.surfaces.sync_from(&core, &[counter, bad]);
    wait_for(&core, "counter:board", "n is 0");
    core.surfaces
        .press(&core, "counter:board", "more", &Value::Null)
        .unwrap();
    wait_for(&core, "counter:board", "n is 1");
    let refused = wait_for(&core, "bad:board", "never sends a prompt");
    assert!(
        refused["detail"]["refused"]
            .as_str()
            .unwrap()
            .contains("prompt.stage")
    );
    // An agent CLI's `done` is `turn.end`; nothing here listens, and nothing breaks.
    core.surfaces.agent_state(&core, "done");
    drop(rt);
}

/// Presses `text`'s first cell on screen.
fn click(view: &mut AppView, lines: &[String], text: &str) {
    let (row, col) = lines
        .iter()
        .enumerate()
        .find_map(|(y, r)| r.find(text).map(|x| (y, r[..x].chars().count())))
        .unwrap_or_else(|| panic!("`{text}` is not drawn: {lines:#?}"));
    for kind in [
        MouseKind::Down(MouseButton::Left),
        MouseKind::Up(MouseButton::Left),
    ] {
        let mut m = MouseInput::default();
        m.kind = kind;
        m.column = u16::try_from(col).unwrap();
        m.row = u16::try_from(row).unwrap();
        let _ = view.handle(Input::Mouse(m));
    }
}

/// The shell with one agent and one JSON surface beside it, drawn at 120 × 30:
/// the surface is the shell's own (no block for the host, never the keys), a
/// press reaches the host, and the next key is the shell's.
#[test]
fn a_json_surface_is_drawn_by_the_shell_and_never_takes_the_keys() {
    let channel = HostChannel::new();
    let mut params = serde_json::Map::new();
    params.insert("cwd".into(), json!("C:/p/shop"));
    params.insert("leader".into(), json!("ctrl+space"));
    params.insert(
        "sizes".into(),
        json!({ "right": 39, "left": 32, "below": 10 }),
    );
    params.insert("mono".into(), json!(false));
    params.insert("window".into(), json!(false));
    channel.set_params(params);
    let posts = Arc::new(Mutex::new(Vec::<(String, Value)>::new()));
    channel.handle("orrery.request", |call| {
        match call.data()["t"].as_str().unwrap_or_default() {
            "terminal.list" => call.resolve(json!({ "terminals": [{ "terminal": "t-01", "name": "claude · shop", "command": "claude", "cwd": "C:/p/shop", "state": "running" }] })),
            _ => call.resolve(json!({})),
        }
    });
    channel.handle("orrery.views", |call| call.resolve(json!([])));
    // Bound by the host as it binds every JSON surface.
    let dir = tempfile::tempdir().unwrap();
    let file = json!({ "a2ui": surface(json!([
        { "id": "root", "component": "Column", "children": ["note", "refresh"] },
        { "id": "note", "component": "Text", "text": "the board" },
        { "id": "refresh", "component": "Button", "child": "l",
          "action": { "event": { "name": "feed.refresh", "context": {} } } },
        { "id": "l", "component": "Text", "text": "Refresh" }
    ])) });
    std::fs::write(dir.path().join("board.json"), file.to_string()).unwrap();
    let node = orrery_app::session::json_surface(dir.path(), "board.json").unwrap()["node"].clone();
    let list = json!([{ "key": "ci:board", "ext": "ci", "surface": "board", "title": "CI", "place": "pane.right",
        "order": 0, "hidden": false, "dev": false, "kind": "json", "state": "ready",
        "detail": { "node": node, "refused": null, "problems": ["feed `status`: `ci` may not read `.ci/status.json`. add the path to [requires] read"] } }]);
    channel.handle("orrery.surfaces", move |call| call.resolve(list.clone()));
    for name in [
        "orrery.surface.press",
        "orrery.blocks",
        "orrery.viewFocus",
        "orrery.input",
    ] {
        let log = Arc::clone(&posts);
        channel.handle(name, move |call| {
            log.lock()
                .unwrap()
                .push((name.to_owned(), call.data().clone()));
            call.resolve(Value::Null);
        });
    }
    let events = channel.clone();
    let mut options = AppOptions::default();
    options.host = channel;
    let mut view = AppView::new(options);
    let mut term = Terminal::new(TestBackend::new(120, 30)).unwrap();
    term.draw(|f| view.render(f, f.area())).unwrap();
    view.load(orrery_app::bundles::shell()).unwrap();
    let mut until = |view: &mut AppView, what: &dyn Fn(&[String]) -> bool| -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            term.draw(|f| view.render(f, f.area())).unwrap();
            let buf = term.backend().buffer().clone();
            let lines: Vec<String> = (0..30)
                .map(|y| (0..120).map(|x| buf[(x, y)].symbol().to_owned()).collect())
                .collect();
            if what(&lines) {
                return lines;
            }
            assert!(Instant::now() < deadline, "{lines:#?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let posted = |name: &str| -> Vec<Value> {
        posts
            .lock()
            .unwrap()
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
            .collect()
    };
    let lines = until(&mut view, &|l| l.iter().any(|r| r.contains("the board")));
    // A refused feed says why and the fix under the surface.
    assert!(
        lines.iter().any(|r| r.contains("may not read")),
        "{lines:#?}"
    );
    click(&mut view, &lines, "Refresh");
    until(&mut view, &|_| !posted("orrery.surface.press").is_empty());
    let press = &posted("orrery.surface.press")[0];
    assert_eq!(
        (press["key"].as_str(), press["action"].as_str()),
        (Some("ci:board"), Some("refresh"))
    );
    // A press on what uses nothing, and on its header, gives it no keys either.
    click(&mut view, &lines, "the board");
    click(&mut view, &lines, " CI ");
    until(&mut view, &|_| true);
    assert!(
        posted("orrery.viewFocus")
            .iter()
            .all(|v| v["key"] != "ci:board"),
        "{:?}",
        posted("orrery.viewFocus")
    );
    assert!(
        posted("orrery.blocks")
            .iter()
            .all(|b| !b.to_string().contains("ci:board")),
        "the host draws nothing there, so it never routes keys there: {:?}",
        posted("orrery.blocks")
    );
    // The keys are the shell's: a surface's `prompt.send` asks, and Enter answers it.
    events
        .send(
            "surface.send",
            json!({ "ext": "ci", "text": "Review PR #1." }),
        )
        .unwrap();
    until(&mut view, &|l| {
        l.iter().any(|r| r.contains("Send to claude · shop?"))
    });
    let handled = view.handle(Input::Key {
        key: "Enter".into(),
        modifiers: Modifiers::default(),
        release: false,
    });
    assert!(
        matches!(handled, nsh_platform_tui::Handled::Yes),
        "{handled:?}"
    );
    until(&mut view, &|_| {
        posted("orrery.input").iter().any(|v| {
            v["text"]
                .as_str()
                .is_some_and(|t| t.contains("Review PR #1."))
        })
    });
    view.stop();
}
