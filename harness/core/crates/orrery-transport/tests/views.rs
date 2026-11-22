//! A view's machine calls on the node (decision 0143): `view.*` routed by the
//! sessions table, checked against the extension's `[requires]`, and their
//! replies and `view.changed` frames sent through the connection's push.

use std::sync::Arc;
use std::time::Duration;

use orrery_ext_api::ExtensionManifest;
use orrery_transport::Hub;
use orrery_transport::node::{NodeAnswer, NodeSession, PUSH_DEPTH, Push, Sessions};
use orrery_transport::reply::Reply;
use orrery_transport::view::Views;
use serde_json::{Value, json};
use tokio::sync::mpsc;

/// The shell every machine has, and how it runs one line.
fn shell() -> (&'static str, Vec<String>) {
    if cfg!(windows) {
        ("cmd", vec!["/c".into(), "echo hi".into()])
    } else {
        ("sh", vec!["-c".into(), "echo hi".into()])
    }
}

/// `changes`, with one view `panel`, asking for the shell and the workspace.
fn table(workspace: &std::path::Path) -> Sessions {
    let (sh, _) = shell();
    let manifest = ExtensionManifest::from_toml_str(
        &format!(
            r#"
[extension]
api = "orrery-ext/2"
id = "changes"
version = "0.1.0"
runtime = "none"

[surface.panel]
entry = "views/panel.tsx"

[requires]
spawn = ["{sh}"]
read = ["workspace"]
"#
        ),
        "changes/orrery.toml",
    )
    .expect("a manifest");
    let views = Views::new(Arc::new(move |ext: &str| {
        if ext == "changes" {
            Ok(manifest.clone())
        } else {
            Err(format!("`{ext}` is not installed on this machine"))
        }
    }));
    let mut held = NodeSession::new(
        "s1",
        Hub::new("s1"),
        Arc::new(|_: orrery_proto::Request| Ok(Value::Null)),
    );
    held.workspace = Some(workspace.to_path_buf());
    let table = Sessions::new().with_views(Arc::new(views));
    table.insert(held);
    table
}

/// Send `raw` on a connection with a push, and wait for its reply there.
async fn ask(table: &Sessions, push: &Push, rx: &mut mpsc::Receiver<Value>, raw: Value) -> Reply {
    match table.node_request_on(&raw, Some(push)).await {
        Some(NodeAnswer::Pushed) => {}
        other => panic!("a view call is answered through the push: {other:?}"),
    }
    loop {
        let value = tokio::time::timeout(Duration::from_secs(20), rx.recv())
            .await
            .expect("a reply in time")
            .expect("the push is open");
        if value["t"] == "reply" {
            return serde_json::from_value(value).expect("a reply");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn exec_runs_a_declared_program() {
    let dir = tempfile::tempdir().unwrap();
    let table = table(dir.path());
    let (push, mut rx) = mpsc::channel(PUSH_DEPTH);
    let (sh, args) = shell();
    let reply = ask(
        &table,
        &push,
        &mut rx,
        json!({ "t": "view.exec", "id": "r3", "ext": "changes", "surface": "panel",
                "cmd": sh, "args": args, "cwd": dir.path() }),
    )
    .await;
    assert!(reply.ok, "{reply:?}");
    assert_eq!(reply.req_id.as_deref(), Some("r3"));
    let value = reply.value.unwrap();
    assert_eq!(value["code"], 0);
    assert!(value["stdout"].as_str().unwrap().contains("hi"), "{value}");
    assert_eq!(value["truncated"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn exec_of_an_undeclared_program_is_refused_with_the_fix() {
    let dir = tempfile::tempdir().unwrap();
    let table = table(dir.path());
    let raw = json!({ "t": "view.exec", "id": "r4", "ext": "changes", "surface": "panel",
                      "cmd": "gh", "args": ["run", "list"] });
    // Without a push (`POST /control`) it is answered at once.
    let reply = table.node_request(&raw).await.expect("answered");
    assert!(!reply.ok);
    let refused = reply.refused.expect("a refusal, not an error");
    assert!(refused.why.contains("may not run `gh`"), "{refused:?}");
    assert!(refused.why.contains("lists"), "{refused:?}");
    assert_eq!(
        refused.fix,
        "add \"gh\" to [requires] spawn in its orrery.toml, then accept the consent again"
    );
    let wire = serde_json::to_value(Reply::refused(Some("r4".into()), refused)).unwrap();
    assert_eq!(
        wire["refused"]["fix"].as_str().map(|f| f.contains("gh")),
        Some(true)
    );

    let unknown =
        json!({ "t": "view.exec", "id": "r5", "ext": "nope", "surface": "panel", "cmd": "git" });
    let reply = table.node_request(&unknown).await.expect("answered");
    assert!(reply.error.unwrap().contains("not installed"));
}

#[tokio::test(flavor = "multi_thread")]
async fn read_and_list_inside_the_workspace_only() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "hello").unwrap();
    let table = table(dir.path());
    let (push, mut rx) = mpsc::channel(PUSH_DEPTH);
    let reply = ask(
        &table,
        &push,
        &mut rx,
        json!({ "t": "view.read", "id": "r1", "ext": "changes", "surface": "panel",
                "path": "a.txt", "cwd": dir.path() }),
    )
    .await;
    assert!(reply.ok, "{reply:?}");
    assert_eq!(reply.value.unwrap()["text"], "hello");

    let reply = ask(
        &table,
        &push,
        &mut rx,
        json!({ "t": "view.list", "id": "r2", "ext": "changes", "surface": "panel", "path": dir.path() }),
    )
    .await;
    assert_eq!(
        reply.value.unwrap()["entries"],
        json!([{ "name": "a.txt", "dir": false }])
    );

    let elsewhere = tempfile::tempdir().unwrap();
    let reply = ask(
        &table,
        &push,
        &mut rx,
        json!({ "t": "view.read", "id": "r3", "ext": "changes", "surface": "panel",
                "path": elsewhere.path().join("x") }),
    )
    .await;
    assert!(
        reply.refused.is_some(),
        "outside every workspace: {reply:?}"
    );

    let write = ask(
        &table,
        &push,
        &mut rx,
        json!({ "t": "view.write", "id": "r4", "ext": "changes", "surface": "panel",
                "path": dir.path().join("a.txt"), "text": "x" }),
    )
    .await;
    assert!(
        write.refused.unwrap().why.contains("[requires] write"),
        "no write asked for"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.txt")).unwrap(),
        "hello"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn watch_streams_changes_until_unwatched() {
    let dir = tempfile::tempdir().unwrap();
    let table = table(dir.path());
    let (push, mut rx) = mpsc::channel(PUSH_DEPTH);
    let raw = json!({ "t": "view.watch", "id": "w1", "ext": "changes", "surface": "panel", "path": dir.path() });
    let reply = table.node_request(&raw).await.expect("answered");
    assert!(
        reply.error.unwrap().contains("not `POST /control`"),
        "a watch needs a connection that streams"
    );

    let reply = ask(&table, &push, &mut rx, raw).await;
    assert!(reply.ok, "{reply:?}");
    let watch = reply.value.unwrap()["watch"].as_str().unwrap().to_owned();
    std::fs::write(dir.path().join("new.txt"), "x").unwrap();
    let changed = loop {
        let value = tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .expect("a change in time")
            .expect("the push is open");
        if value["t"] == "view.changed" {
            break value;
        }
    };
    assert_eq!(changed["watch"], watch.as_str());
    assert!(
        changed["path"].as_str().unwrap().ends_with("new.txt"),
        "{changed}"
    );

    let reply = ask(
        &table,
        &push,
        &mut rx,
        json!({ "t": "view.unwatch", "id": "u1", "ext": "changes", "surface": "panel", "watch": watch }),
    )
    .await;
    assert!(reply.ok, "{reply:?}");
    let again = ask(
        &table,
        &push,
        &mut rx,
        json!({ "t": "view.unwatch", "id": "u2", "ext": "changes", "surface": "panel", "watch": watch }),
    )
    .await;
    assert!(again.error.unwrap().contains("holds no watch"));
}

/// What a fake process answers: the method and its params, back.
struct Echo;

impl orrery_transport::view::ExtCalls for Echo {
    fn call<'a>(
        &'a self,
        manifest: &'a ExtensionManifest,
        surface: &'a str,
        method: &'a str,
        params: Value,
        _workspaces: &'a [std::path::PathBuf],
    ) -> orrery_transport::view::CallFuture<'a> {
        Box::pin(async move {
            if method == "boom" {
                return Err("it broke".to_owned());
            }
            Ok(
                json!({ "ext": manifest.name.as_str(), "surface": surface, "method": method, "params": params }),
            )
        })
    }
}

/// `review`, a process with one view and two methods it serves to it.
fn review() -> ExtensionManifest {
    ExtensionManifest::from_toml_str(
        r#"
api = "orrery-ext/2"
runtime = "process"

[extension]
id = "review"
version = "0.1.0"

[provides]
calls = ["summary", "boom"]

[process]
command = "./review"

[surface.panel]
entry = "views/panel.tsx"
"#,
        "review/orrery.toml",
    )
    .expect("a manifest")
}

#[tokio::test(flavor = "multi_thread")]
async fn call_reaches_the_process_for_a_declared_method_only() {
    let manifest = review();
    let views = Views::new(Arc::new(move |ext: &str| match ext {
        "review" => Ok(manifest.clone()),
        _ => Err(format!("`{ext}` is not installed on this machine")),
    }));
    let bare = Sessions::new().with_views(Arc::new(Views::new(Arc::new(|_: &str| Ok(review())))));
    let table = Sessions::new().with_views(Arc::new(views.with_calls(Arc::new(Echo))));
    let (push, mut rx) = mpsc::channel(PUSH_DEPTH);
    let call = |id: &str, method: &str| {
        json!({ "t": "view.call", "id": id, "ext": "review", "surface": "panel",
                "method": method, "params": { "file": "a.rs" } })
    };

    let reply = ask(&table, &push, &mut rx, call("c1", "summary")).await;
    assert!(reply.ok, "{reply:?}");
    assert_eq!(
        reply.value.unwrap(),
        json!({ "ext": "review", "surface": "panel", "method": "summary", "params": { "file": "a.rs" } })
    );

    let reply = ask(&table, &push, &mut rx, call("c2", "stage")).await;
    let refused = reply.refused.expect("an undeclared method is refused");
    assert!(
        refused.why.contains("does not serve `stage`"),
        "{refused:?}"
    );
    assert!(refused.fix.contains("[provides] calls"), "{refused:?}");

    let reply = ask(&table, &push, &mut rx, call("c3", "boom")).await;
    assert_eq!(reply.error.as_deref(), Some("it broke"), "{reply:?}");

    let reply = bare
        .node_request(&call("c4", "summary"))
        .await
        .expect("answered");
    assert!(
        reply.error.unwrap().contains("runs no extension processes"),
        "a listener with no processes says so"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn call_on_an_extension_with_no_process_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let table = table(dir.path());
    let raw = json!({ "t": "view.call", "id": "c1", "ext": "changes", "surface": "panel", "method": "stage" });
    let reply = table.node_request(&raw).await.expect("answered");
    let refused = reply.refused.expect("a refusal");
    assert!(refused.why.contains("has no process"), "{refused:?}");
}

/// A GET over a plain socket to `localhost`: what the node's transport does, without TLS.
struct LocalGet;

impl orrery_transport::view::Fetch for LocalGet {
    fn get<'a>(
        &'a self,
        url: &'a str,
        _headers: &'a std::collections::BTreeMap<String, String>,
        _ceiling: u64,
    ) -> orrery_transport::view::CallFuture<'a> {
        Box::pin(async move {
            use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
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
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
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

/// `board`, a JSON surface, asking for `net`.
fn board_table(net: &str) -> Sessions {
    let manifest = ExtensionManifest::from_toml_str(
        &format!(
            r#"
[extension]
api = "orrery-ext/2"
id = "board"
version = "0.1.0"
runtime = "none"

[surface.board]
path = "./board.json"

[requires]
net = {net}
"#
        ),
        "board/orrery.toml",
    )
    .expect("a manifest");
    let views =
        Views::new(Arc::new(move |_: &str| Ok(manifest.clone()))).with_fetch(Arc::new(LocalGet));
    Sessions::new().with_views(Arc::new(views))
}

#[tokio::test(flavor = "multi_thread")]
async fn fetch_reaches_a_host_requires_net_names_and_nothing_else() {
    let port = serve_json(r#"{"runs":[{"name":"lint"}]}"#).await;
    let fetch = |url: String| json!({ "t": "view.fetch", "id": "f1", "ext": "board", "surface": "board", "url": url });
    let url = format!("http://localhost:{port}/runs");

    let reply = board_table(r#"["localhost"]"#)
        .node_request(&fetch(url.clone()))
        .await
        .expect("answered");
    assert!(reply.ok, "{reply:?}");
    let value = reply.value.unwrap();
    assert_eq!(value["status"], 200);
    assert!(value["text"].as_str().unwrap().contains("lint"), "{value}");

    let reply = board_table(r#"["api.github.com"]"#)
        .node_request(&fetch(url.clone()))
        .await
        .expect("answered");
    let refused = reply.refused.expect("an undeclared host is refused");
    assert_eq!(
        refused.why,
        "`board` may not fetch from `localhost`: its [requires] net lists api.github.com only"
    );
    assert!(
        refused.fix.contains("add \"localhost\" to [requires] net"),
        "{refused:?}"
    );

    // Declared or not, the feed's address rules hold, and no credential is placed.
    let any = board_table("true");
    let reply = any
        .node_request(&fetch("http://example.com/x".into()))
        .await
        .expect("answered");
    assert!(reply.error.unwrap().contains("`localhost` only"));
    let reply = any
        .node_request(&fetch(format!("{url}?key=${{/creds/gh}}")))
        .await
        .expect("answered");
    assert!(reply.error.unwrap().contains("credential"));
    // A surface the manifest does not declare is refused before anything runs.
    let raw =
        json!({ "t": "view.fetch", "id": "f2", "ext": "board", "surface": "nope", "url": url });
    assert!(any.node_request(&raw).await.unwrap().refused.is_some());
}
