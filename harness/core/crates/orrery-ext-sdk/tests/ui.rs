//! Surfaces over the wire (decision 0122): `ui/a2ui` messages to the host, and
//! an `action` back to the handlers given to `on_action`. The host is a bare
//! `orrery_jsonrpc::Peer`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::wire;
use orrery_ext_api::{CallCtx, HostError, NativeExtension, Placement, ToolDef};
use orrery_jsonrpc::{Framing, Handler, Peer, RpcError};
use orrery_proto::Outcome;
use serde_json::{Value, json};

const MANIFEST: &str = r#"
api = "orrery-ext/1"
runtime = "native"

[extension]
id = "ci"
version = "0.1.0"
"#;

struct Ci;

#[async_trait]
impl NativeExtension for Ci {
    fn manifest(&self) -> &str {
        MANIFEST
    }
    fn tools(&self) -> Vec<ToolDef> {
        vec![]
    }
    async fn call(&self, _tool: &str, _input: Value, _ctx: &CallCtx) -> Result<Outcome, HostError> {
        Ok(Outcome::Ok {
            surface: None,
            value: None,
        })
    }
}

/// The host's side: records each `ui/*` request; refuses an update for `gone`.
#[derive(Default)]
struct Host {
    got: Mutex<Vec<(String, Value)>>,
}

#[async_trait]
impl Handler for Host {
    async fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        if method == wire::UI_A2UI && params["updateDataModel"]["surfaceId"] == "gone" {
            return Err(RpcError::invalid_params(
                "`gone`: no surface of yours is shown under `gone`",
            ));
        }
        self.got.lock().unwrap().push((method.to_owned(), params));
        Ok(json!({}))
    }
}

/// The host's peer and its recorder; the guest's `RpcHost` once it is up.
async fn start() -> (Peer, Arc<Host>, orrery_ext_sdk::RpcHost) {
    let (a, b) = tokio::io::duplex(64 * 1024);
    let (ar, aw) = tokio::io::split(a);
    let (br, bw) = tokio::io::split(b);
    let recorder = Arc::new(Host::default());
    let host = Peer::spawn(ar, aw, Framing::ContentLength, recorder.clone());
    tokio::spawn(orrery_ext_sdk::serve_on(Arc::new(Ci), br, bw, None));
    for _ in 0..100 {
        if let Some(rpc) = orrery_ext_sdk::host() {
            return (host, recorder, rpc);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("serve_on never connected");
}

#[tokio::test]
async fn a_surface_is_sent_updated_and_its_presses_heard() {
    use orrery_ext_sdk::catalog::{Surface, c, path, set};
    let heard = Arc::new(Mutex::new(Vec::new()));
    let h = heard.clone();
    orrery_ext_sdk::on_action(Arc::new(move |a| h.lock().unwrap().push(a)));
    let (host, recorder, rpc) = start().await;

    let create = Surface::new("ci")
        .place(Placement::PaneRight)
        .data(json!({ "failed": 0 }))
        .component(c("root", "Text").prop("text", path("/failed")))
        .create();
    rpc.a2ui(create).await.unwrap();
    rpc.a2ui(set("ci", "/failed", json!(2))).await.unwrap();
    let refused = rpc.a2ui(set("gone", "/x", json!(1))).await.unwrap_err();
    assert!(refused.contains("no surface of yours"), "{refused}");

    let got = recorder.got.lock().unwrap().clone();
    assert_eq!(got.len(), 2);
    assert!(got.iter().all(|(m, _)| m == wire::UI_A2UI));
    assert_eq!(got[0].1["createSurface"]["surfaceId"], "ci");
    assert_eq!(
        got[1].1["updateDataModel"],
        json!({ "surfaceId": "ci", "path": "/failed", "value": 2 })
    );
    let _ = Placement::Band;

    host.notify(
        wire::UI_A2UI,
        json!({ "version": "1.0", "action": { "name": "rerun", "surfaceId": "ci",
                "sourceComponentId": "go", "context": { "run": 7 } } }),
    );
    for _ in 0..100 {
        if !heard.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let heard = heard.lock().unwrap();
    assert_eq!(heard.len(), 1);
    assert_eq!(
        (heard[0].name.as_str(), heard[0].context["run"].clone()),
        ("rerun", json!(7))
    );
}
