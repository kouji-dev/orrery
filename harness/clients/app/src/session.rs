//! Orrery's own agent in an app tab (plan 53 F2, F3; decision 0141 §5): the
//! host side of a session. Each tab opens its own WebSocket to the node, as
//! `orrery attach` does, folds the frames into a `SurfaceStore` and binds
//! every component node (decision 0092), then hands the result to the
//! shell's TSX as `session.state`. TSX only draws (`ui/catalog`).
//!
//! What a tab sends back goes through `orrery.session.send` on the shell's
//! channel, never a view's: consent answers and the input's text are the
//! host's own (decisions 0091, 0142 §5). The host fills `id` and `session`
//! and checks the request is one a tab may send.
//!
//! JSON surfaces (decision 0124, plan 53 F6) are bound here too:
//! `orrery.surfaces` answers every installed extension's `[surface.<id>]
//! path`, bound against its starting model, for the catalog to draw.
//!
//! # Limits
//!
//! - Every redraw sends the whole store: frames that arrive together are
//!   folded first and sent once, but a very long session costs its size per
//!   redraw.
//! - A JSON surface's `feeds` and `on` rules are not run by the app: its
//!   feeds show `loading`, its state is the file's `state`. In an Orrery tab
//!   the harness runs them and the surface arrives placed in the UI document.
//! - `/data` deltas apply `add`, `replace` and `remove`; other ops are
//!   dropped until the next snapshot.

use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
};

use futures_util::FutureExt as _;
use nsh_engine::HostChannel;
use orrery_bind::BindCtx;
use orrery_client::SurfaceStore;
use orrery_proto::NodeKind;
use orrery_transport::{frame::Hello, listener::ws};
use serde_json::{Map, Value, json};

use crate::host::Core;

/// What a tab may send (`t`). Everything else is refused with the list.
const SENT: &[&str] = &[
    "turn.submit",
    "turn.cancel",
    "consent.answer",
    "intent",
    "ui.intent",
    "command",
];

struct Tab {
    requests: ws::WsRequests,
    session: String,
    pump: tokio::task::AbortHandle,
}

type Tabs = Arc<Mutex<HashMap<String, Tab>>>;

/// The shell's session calls: `orrery.session.open {key, session?}` (an id,
/// `new` by default), `orrery.session.send {key, request}`,
/// `orrery.session.close {key}`, and `orrery.surfaces`. `node` and `token`
/// are the app's `--node` and `--token`.
pub fn serve(core: &Core, node: Option<String>, token: Option<String>) {
    let tabs: Tabs = Arc::default();
    let ch = &core.shell;

    let (t, rt, shell) = (Arc::clone(&tabs), core.rt.clone(), core.shell.clone());
    ch.handle("orrery.session.open", move |call| {
        let key = call.data()["key"].as_str().unwrap_or_default().to_owned();
        let session = call.data()["session"].as_str().unwrap_or("new").to_owned();
        let (tabs, shell, node, token, rt2) = (
            Arc::clone(&t),
            shell.clone(),
            node.clone(),
            token.clone(),
            rt.clone(),
        );
        rt.spawn(async move {
            match open(&key, &session, node.as_deref(), token, shell, &rt2, &tabs).await {
                Ok(ack) => call.resolve(ack),
                Err(why) => call.reject(json!({ "error": why }).to_string()),
            }
        });
    });

    let (t, rt) = (Arc::clone(&tabs), core.rt.clone());
    ch.handle("orrery.session.send", move |call| {
        let key = call.data()["key"].as_str().unwrap_or_default();
        let found = t
            .lock()
            .expect("tabs")
            .get(key)
            .map(|tab| (tab.requests.clone(), tab.session.clone()));
        let Some((requests, session)) = found else {
            call.reject(
                json!({ "error": "this tab has no session: close it and open Orrery again" })
                    .to_string(),
            );
            return;
        };
        let request = match request(call.data()["request"].clone(), &session) {
            Ok(r) => r,
            Err(why) => {
                call.reject(json!({ "error": why }).to_string());
                return;
            }
        };
        rt.spawn(async move {
            match requests.request(&request).await {
                Ok(value) => call.resolve(value),
                Err(e) => call.reject(json!({ "error": e.to_string() }).to_string()),
            }
        });
    });

    let t = Arc::clone(&tabs);
    ch.handle("orrery.session.close", move |call| {
        let key = call.data()["key"].as_str().unwrap_or_default();
        if let Some(tab) = t.lock().expect("tabs").remove(key) {
            tab.pump.abort();
        }
        call.resolve(Value::Null);
    });

    let workspace = core.workspace.clone();
    ch.handle("orrery.surfaces", move |call| {
        let (list, _) = crate::extensions::scan(&workspace);
        let mut out = Vec::new();
        for ext in &list {
            for (id, decl) in &ext.manifest.surfaces {
                let mut entry = match json_surface(&ext.dir, &decl.path) {
                    Ok(v) => v,
                    Err(why) => json!({ "refused": why }),
                };
                entry["key"] = json!(format!("{}:{id}", ext.id));
                entry["ext"] = json!(ext.id);
                entry["surface"] = json!(id);
                out.push(entry);
            }
        }
        call.resolve(Value::Array(out));
    });
}

/// Connect a tab to `session` and start forwarding its frames.
async fn open(
    key: &str,
    session: &str,
    node: Option<&str>,
    token: Option<String>,
    shell: HostChannel,
    rt: &tokio::runtime::Handle,
    tabs: &Tabs,
) -> Result<Value, String> {
    let url = crate::node::address(node).await?;
    let hello = Hello {
        session: Some(session.to_owned()),
        client: Some("orrery-app".to_owned()),
        token: token.clone(),
        // The app draws the whole Tier 1 set, consent included: its tabs answer prompts.
        draws: Some(
            orrery_ext_api::elements::REQUIRED_TO_RUN
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
        ),
        ..Hello::default()
    };
    let client = ws::connect(&url, hello, token.as_deref())
        .await
        .map_err(|e| {
            format!("could not attach to session `{session}` at {url} ({e}): `orrery node status` says whether the node runs")
        })?;
    let ack = client.ack().clone();
    if let Some(why) = ack.refused {
        return Err(why);
    }
    let Some(id) = ack.session.clone() else {
        return Err(format!(
            "the node holds no session `{session}`: open the tab with `new` to start one"
        ));
    };
    let conn = serde_json::to_value(ack.conn).unwrap_or(Value::Null);
    let (frames, requests) = client.into_split();
    let pump = rt
        .spawn(pump(frames, shell, key.to_owned(), conn.clone()))
        .abort_handle();
    let old = tabs.lock().expect("tabs").insert(
        key.to_owned(),
        Tab {
            requests,
            session: id.clone(),
            pump,
        },
    );
    if let Some(old) = old {
        old.pump.abort();
    }
    Ok(json!({ "session": id, "machine": ack.machine, "conn": conn }))
}

/// Frames in, `session.state` out: what arrived together is drawn once.
async fn pump(mut frames: ws::WsFrames, shell: HostChannel, key: String, conn: Value) {
    let mut store = SurfaceStore::new();
    let mut data = json!({});
    while let Some(frame) = frames.next_frame().await {
        store.apply(&frame);
        fold_data(&mut data, &frame);
        while let Some(Some(more)) = frames.next_frame().now_or_never() {
            store.apply(&more);
            fold_data(&mut data, &more);
        }
        let _ = shell.send(
            "session.state",
            json!({ "key": key, "conn": conn, "state": project(&store, &data) }),
        );
    }
    let _ = shell.send(
        "session.lost",
        json!({ "key": key, "why": "the session's connection closed: open the tab again, or check `orrery node status`" }),
    );
}

/// Fold a frame's `/data` into the carrier (decision 0092 §4): a UI snapshot
/// replaces it, a `STATE_DELTA` op under `/data` applies to it. True when
/// the frame touched it.
pub fn fold_data(data: &mut Value, frame: &impl serde::Serialize) -> bool {
    let Ok(frame) = serde_json::to_value(frame) else {
        return false;
    };
    match frame["type"].as_str() {
        Some("STATE_SNAPSHOT") if frame["snapshot"].get("ui").is_some() => {
            *data =
                json!({ "data": frame["snapshot"].get("data").cloned().unwrap_or(Value::Null) });
            true
        }
        Some("STATE_DELTA") => {
            let mut hit = false;
            for op in frame["delta"].as_array().into_iter().flatten() {
                let path = op["path"].as_str().unwrap_or_default();
                if path == "/data" || path.starts_with("/data/") {
                    // shortcut: add/replace/remove only; the next snapshot repairs the rest.
                    patch(
                        data,
                        op["op"].as_str().unwrap_or_default(),
                        path,
                        &op["value"],
                    );
                    hit = true;
                }
            }
            hit
        }
        _ => false,
    }
}

/// One RFC 6902 `add`, `replace` or `remove` at `path`; a missing parent drops it.
fn patch(doc: &mut Value, op: &str, path: &str, value: &Value) {
    let Some((parent, last)) = path.rsplit_once('/') else {
        return;
    };
    let last = last.replace("~1", "/").replace("~0", "~");
    let Some(target) = doc.pointer_mut(parent) else {
        return;
    };
    match (target, op) {
        (Value::Object(m), "add" | "replace") => {
            m.insert(last, value.clone());
        }
        (Value::Object(m), "remove") => {
            m.remove(&last);
        }
        (Value::Array(a), "add") if last == "-" => a.push(value.clone()),
        (Value::Array(a), op) => {
            let Ok(i) = last.parse::<usize>() else { return };
            match op {
                "add" if i <= a.len() => a.insert(i, value.clone()),
                "replace" if i < a.len() => a[i] = value.clone(),
                "remove" if i < a.len() => {
                    a.remove(i);
                }
                _ => {}
            }
        }
        _ => {}
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// What TSX draws: the store's state, plus `bound`, each component node of
/// the UI document bound to its `/data` (`{node}`, `{hidden}`, `{waiting}`
/// or `{refused}`), by node id.
pub fn project(store: &SurfaceStore, data: &Value) -> Value {
    let mut state = serde_json::to_value(store.state()).unwrap_or_else(|_| json!({}));
    let mut bound = Map::new();
    if let Some(doc) = store.ui() {
        let ctx = BindCtx::new(now_ms());
        for (id, node) in &doc.nodes {
            let NodeKind::Component {
                component,
                data: at,
            } = &node.kind
            else {
                continue;
            };
            let values = data.pointer(at).cloned().unwrap_or(Value::Null);
            let entry = match doc.components.get(component) {
                None => json!({ "waiting": true }),
                Some(s) => match orrery_bind::bind_checked(s, &values, &ctx) {
                    Ok(Some(n)) => json!({ "node": n }),
                    Ok(None) => json!({ "hidden": true }),
                    Err(e) => json!({ "refused": e.to_string() }),
                },
            };
            bound.insert(id.as_str().to_owned(), entry);
        }
    }
    state["bound"] = Value::Object(bound);
    state
}

/// A tab's request, checked: one of [`SENT`], with `id` and `session` the
/// host's.
fn request(mut v: Value, session: &str) -> Result<orrery_proto::Request, String> {
    let t = v["t"].as_str().unwrap_or_default().to_owned();
    if !SENT.contains(&t.as_str()) {
        return Err(format!(
            "`{t}` is not something a tab sends: {}",
            SENT.join(", ")
        ));
    }
    let Some(o) = v.as_object_mut() else {
        return Err("a request is a JSON object with `t`".into());
    };
    o.insert("id".into(), json!(orrery_proto::ReqId::new()));
    if t != "consent.answer" {
        o.insert("session".into(), json!(session));
    }
    serde_json::from_value(v).map_err(|e| format!("`{t}` is not well formed ({e})"))
}

/// An extension's JSON surface (decision 0124), bound against its starting
/// model as the harness builds it: `{title, place, node}`, `node` null when
/// the file only reacts or its root is hidden.
///
/// # Errors
///
/// The file cannot be read, is not JSON, leaves its package, or does not
/// bind: each with the fix.
pub fn json_surface(dir: &Path, path: &str) -> Result<Value, String> {
    let rel = Path::new(path.trim_start_matches("./"));
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!(
            "`{path}` leaves the extension's folder: fix `path` under [surface] in its orrery.toml"
        ));
    }
    let text = std::fs::read_to_string(dir.join(rel)).map_err(|e| {
        format!("`{path}` could not be read ({e}): fix `path` under [surface] in its orrery.toml")
    })?;
    let file: Value = serde_json::from_str(&text)
        .map_err(|e| format!("`{path}` is not JSON ({e}): fix the file"))?;
    let mut out = json!({ "title": file["title"], "place": file["place"], "node": null });
    let Some(create) = file.pointer("/a2ui/createSurface") else {
        return Ok(out);
    };
    let structure = json!({ "catalogId": create["catalogId"], "components": create["components"] });
    let feeds: Map<String, Value> = file["feeds"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, _)| {
            (
                k.clone(),
                json!({ "rows": [], "count": 0, "status": "loading", "error": null, "at": null }),
            )
        })
        .collect();
    let model = json!({
        "state": file.get("state").cloned().unwrap_or_else(|| json!({})),
        "feeds": feeds,
        "settings": {},
        "host": {},
    });
    match orrery_bind::bind_checked(&structure, &model, &BindCtx::new(now_ms())) {
        Ok(node) => {
            out["node"] = serde_json::to_value(node).unwrap_or(Value::Null);
            Ok(out)
        }
        Err(e) => Err(format!("`{path}` does not bind: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_follows_a_snapshot_then_its_deltas() {
        let mut data = json!({});
        let snap = json!({ "type": "STATE_SNAPSHOT", "snapshot": { "ui": {}, "data": { "ci": { "runs": [1] } } } });
        assert!(fold_data(&mut data, &snap));
        let delta = json!({ "type": "STATE_DELTA", "delta": [
            { "op": "add", "path": "/data/ci/runs/-", "value": 2 },
            { "op": "replace", "path": "/data/ci/name", "value": "main" },
            { "op": "add", "path": "/ui/nodes/x", "value": {} },
        ] });
        assert!(fold_data(&mut data, &delta));
        assert_eq!(
            data,
            json!({ "data": { "ci": { "runs": [1, 2], "name": "main" } } })
        );
        let off = json!({ "type": "STATE_DELTA", "delta": [
            { "op": "remove", "path": "/data/ci/name" },
            { "op": "add", "path": "/data/gone/x", "value": 1 },
        ] });
        fold_data(&mut data, &off);
        assert_eq!(data, json!({ "data": { "ci": { "runs": [1, 2] } } }));
    }

    #[test]
    fn a_tab_sends_only_its_own_requests_and_the_host_names_the_session() {
        let session = orrery_proto::SessionId::new().to_string();
        let r = request(
            json!({ "t": "turn.submit", "input": { "text": "hi" }, "session": "other" }),
            &session,
        )
        .unwrap();
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["session"], json!(session));
        assert!(
            request(json!({ "t": "session.create" }), &session)
                .unwrap_err()
                .contains("not something a tab sends")
        );
        assert!(request(json!({ "t": "consent.answer", "prompt": "x" }), &session).is_err());
    }

    #[test]
    fn a_json_surface_binds_its_state_and_refuses_a_path_outside() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("board.json"),
            r#"{"place":"pane.right","title":"Board","state":{"n":"3"},"a2ui":{"version":"1.0","createSurface":{"surfaceId":"board","catalogId":"https://getorrery.dev/a2ui/catalog/v1.json","components":[{"id":"root","component":"Text","text":{"@path":"/state/n"}}]}}}"#,
        )
        .unwrap();
        let v = json_surface(dir.path(), "./board.json").unwrap();
        assert_eq!(v["title"], "Board");
        assert_eq!(v["node"]["type"], "text");
        assert_eq!(v["node"]["value"], "3");
        assert!(
            json_surface(dir.path(), "../x.json")
                .unwrap_err()
                .contains("leaves")
        );
        assert!(
            json_surface(dir.path(), "missing.json")
                .unwrap_err()
                .contains("fix `path`")
        );
    }
}
