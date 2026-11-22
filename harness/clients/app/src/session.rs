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
//! JSON surfaces beside an agent are `surfaces.rs`'s (decision 0155); in an
//! Orrery tab the harness runs them and they arrive placed in the UI document.
//!
//! # Limits
//!
//! - Every redraw sends the whole store: frames that arrive together are
//!   folded first and sent once, but a very long session costs its size per
//!   redraw.
//! - `/data` deltas apply `add`, `replace` and `remove`; other ops are
//!   dropped until the next snapshot.
//! - Without a `layout` root a settled turn is drawn as it was when it
//!   settled, as ratatui's scrollback is: a block republished in a later
//!   turn (decision 0025) keeps its earlier text there. Each settled turn is
//!   kept twice (store and scrollback) for the tab's life.
//! - Extension segments are grouped by the host from the frames it saw: a
//!   tab attached after a segment started draws its messages loose.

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
/// and `orrery.session.close {key}`. `node` and `token` are the app's
/// `--node` and `--token`.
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
    let mut thread = Thread::default();
    while let Some(frame) = frames.next_frame().await {
        store.apply(&frame);
        thread.fold(&store, &frame);
        while let Some(Some(more)) = frames.next_frame().now_or_never() {
            store.apply(&more);
            thread.fold(&store, &more);
        }
        let _ = shell.send(
            "session.state",
            json!({ "key": key, "conn": conn, "state": thread.project(&store) }),
        );
    }
    let _ = shell.send(
        "session.lost",
        json!({ "key": key, "why": "the session's connection closed: open the tab again, or check `orrery node status`" }),
    );
}

/// An extension's own model call or agent (decision 0076 §3): AG-UI's
/// sub-agent. The store keeps its messages flat; the host groups them, as
/// ratatui's `App` does.
struct Segment {
    id: String,
    /// The run it opened in.
    turn: Option<String>,
    /// `git.model` → `git · model`.
    label: String,
    description: Option<String>,
    /// The call that caused it.
    parent: Option<String>,
    /// `running`, `done` or `error`.
    state: &'static str,
    failed: Option<String>,
    /// `220 in · 7 out tokens`.
    usage: Option<String>,
}

/// What a tab's host keeps beside the store, folded frame by frame: the
/// `/data` carrier, each extension segment and which messages and calls are
/// its, and every settled turn as it was drawn when it settled. That last is
/// the thread's scrollback, as ratatui's inline screen writes it once: a
/// later replace of one of its blocks (decision 0025) does not redraw it.
/// Under a `layout` root the thread is live throughout, as ratatui's
/// fullscreen is.
#[derive(Default)]
pub struct Thread {
    data: Value,
    segments: Vec<Segment>,
    member: HashMap<String, String>,
    printed: HashMap<String, Value>,
}

impl Thread {
    /// Take in one frame, after `store` has applied it.
    pub fn fold(&mut self, store: &SurfaceStore, frame: &impl serde::Serialize) {
        let Ok(f) = serde_json::to_value(frame) else {
            return;
        };
        fold_data(&mut self.data, &f);
        let s = |k: &str| f[k].as_str().map(str::to_owned);
        let seg = s("subagentRunId");
        match f["type"].as_str() {
            Some("SUBAGENT_STARTED") => self.segments.push(Segment {
                id: seg.unwrap_or_default(),
                turn: store.live().map(|t| t.id.clone()),
                label: f["name"].as_str().map_or_else(String::new, |n| {
                    n.rsplit_once('.')
                        .map_or_else(|| n.to_owned(), |(ext, what)| format!("{ext} · {what}"))
                }),
                description: s("description"),
                parent: s("parentToolCallId"),
                state: "running",
                failed: None,
                usage: None,
            }),
            Some("TEXT_MESSAGE_START" | "TOOL_CALL_START") => {
                if let (Some(seg), Some(id)) = (seg, s("messageId").or_else(|| s("toolCallId"))) {
                    self.member.insert(id, seg);
                }
            }
            Some(t @ ("SUBAGENT_FINISHED" | "SUBAGENT_ERROR")) => {
                if let Some(g) = self
                    .segments
                    .iter_mut()
                    .find(|g| Some(&g.id) == seg.as_ref())
                {
                    g.state = if t == "SUBAGENT_FINISHED" {
                        "done"
                    } else {
                        "error"
                    };
                    g.failed = (t == "SUBAGENT_ERROR").then(|| s("message").unwrap_or_default());
                    let n = |k: &str| f["result"][k].as_u64();
                    g.usage = n("input_tokens")
                        .zip(n("output_tokens"))
                        .map(|(i, o)| format!("{i} in · {o} out tokens"));
                }
            }
            _ => {}
        }
        if !inline(store) {
            return;
        }
        for t in store.settled() {
            if !self.printed.contains_key(&t.id) {
                let mut v = serde_json::to_value(t).unwrap_or(Value::Null);
                self.segment(&mut v);
                self.printed.insert(t.id.clone(), v);
            }
        }
    }

    /// What TSX draws: [`project`], each segment folded into one block, and
    /// every turn already written to the scrollback as it was written.
    #[must_use]
    pub fn project(&self, store: &SurfaceStore) -> Value {
        let mut state = project(store, &self.data);
        let inline = inline(store);
        for turn in state["turns"].as_array_mut().into_iter().flatten() {
            match turn["id"].as_str().and_then(|id| self.printed.get(id)) {
                Some(printed) if inline => turn.clone_from(printed),
                _ => self.segment(turn),
            }
        }
        state
    }

    /// The turn as drawn: each segment's messages and calls folded into one
    /// nested block under the call that caused it, never loose among the
    /// main loop's answer.
    fn segment(&self, turn: &mut Value) {
        if self.segments.is_empty() {
            return;
        }
        let surfaces: Vec<Value> = turn["surfaces"].as_array().cloned().unwrap_or_default();
        let member = |s: &Value| {
            s["id"]
                .as_str()
                .and_then(|i| self.member.get(i))
                .map(String::as_str)
        };
        let id = turn["id"].as_str();
        let mine: Vec<&Segment> = self
            .segments
            .iter()
            .filter(|g| {
                g.turn.as_deref() == id || surfaces.iter().any(|s| member(s) == Some(&g.id))
            })
            .collect();
        if mine.is_empty() {
            return;
        }
        let view = |g: &Segment| {
            let members: Vec<&Value> = surfaces
                .iter()
                .filter(|s| member(s) == Some(&g.id))
                .collect();
            segment_view(g, &members)
        };
        let has_members = |g: &Segment| surfaces.iter().any(|s| member(s) == Some(&g.id));
        let mut placed: Vec<&str> = Vec::new();
        let mut out = Vec::with_capacity(surfaces.len());
        for s in &surfaces {
            if let Some(seg) = member(s) {
                if let Some(g) = mine.iter().find(|g| g.id == seg)
                    && !placed.contains(&seg)
                {
                    placed.push(&g.id);
                    out.push(view(g));
                }
                continue;
            }
            out.push(s.clone());
            // A segment with nothing said yet sits under its call.
            for g in mine
                .iter()
                .filter(|g| g.parent.as_deref() == s["id"].as_str())
            {
                if !placed.contains(&g.id.as_str()) && !has_members(g) {
                    placed.push(&g.id);
                    out.push(view(g));
                }
            }
        }
        for g in &mine {
            if !placed.contains(&g.id.as_str()) {
                out.push(view(g));
            }
        }
        turn["surfaces"] = Value::Array(out);
    }
}

/// Whether the thread is written to a scrollback (no `layout` root), as ratatui's inline screen.
fn inline(store: &SurfaceStore) -> bool {
    !store.ui().is_some_and(|doc| {
        matches!(
            doc.nodes.get(&doc.root).map(|n| &n.kind),
            Some(NodeKind::Layout { .. })
        )
    })
}

/// One segment as a sub-agent's block (`orrery.agent-result`): `<ext> ·
/// model` over what it was asked, what it answered and what it used; folded
/// to its header once it ended. A failed one is its header alone, in red.
fn segment_view(g: &Segment, members: &[&Value]) -> Value {
    let said = |s: &Value| match s["kind"]["t"].as_str() {
        Some("markdown" | "text") => s["kind"]["value"].as_str().map(|v| v.trim().to_owned()),
        Some("stack") => s["kind"]["title"].as_str().map(str::to_owned),
        _ => None,
    };
    let mut text: Vec<String> = g.description.iter().cloned().collect();
    text.extend(members.iter().filter_map(|s| said(s)));
    text.extend(g.failed.clone());
    text.extend(g.usage.clone());
    let status = match g.state {
        "running" => "running",
        "done" => "done",
        _ => "failed",
    };
    let muted = |v: &String| json!({ "kind": { "t": "text", "value": v, "style": "muted" } });
    let fallback = match &g.failed {
        Some(message) => json!({ "status": "failed", "kind": {
            "t": "text", "value": format!("✗ {} · {message}", g.label), "style": "error" } }),
        None => {
            let mut children: Vec<Value> = g.description.iter().map(muted).collect();
            children.extend(members.iter().map(|s| (*s).clone()));
            children.extend(g.usage.iter().map(muted));
            json!({ "status": status, "kind": { "t": "stack", "dir": "column", "title": g.label,
                "collapsed": g.state != "running", "children": children } })
        }
    };
    json!({ "id": g.id, "status": status, "kind": { "t": "custom", "kind": "orrery.agent-result",
        "payload": { "name": g.label, "state": g.state, "text": text.join("\n") }, "fallback": fallback } })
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
/// model: `{title, place, node}`, `node` null when the file only reacts or
/// its root is hidden. [`crate::surfaces::preview`], kept by this name.
///
/// # Errors
///
/// The file cannot be read, is not JSON, leaves its package, is refused, or
/// does not bind: each with the fix.
pub fn json_surface(dir: &Path, path: &str) -> Result<Value, String> {
    crate::surfaces::preview(dir, path)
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
