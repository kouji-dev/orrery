//! Code mode over the wire (decision 0092 §3): `ui/show` with a component or
//! a structure and its data, `ui/data` set and patch, `ui/event` to the
//! handlers given to `on_ui_event`. The host is a bare `orrery_jsonrpc::Peer`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::wire::{self, PatchOp};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, Placement, ToolDef, UiFacade};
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

/// The host's side: records each `ui/*` request; refuses data for `gone`.
#[derive(Default)]
struct Host {
    got: Mutex<Vec<(String, Value)>>,
}

#[async_trait]
impl Handler for Host {
    async fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        if method == wire::UI_DATA && params["id"] == "gone" {
            return Err(RpcError::invalid_params(
                "ui.data `gone`: nothing is shown under that id",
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
async fn code_mode_shows_sets_patches_and_hears_events() {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let h = heard.clone();
    orrery_ext_sdk::on_ui_event(Arc::new(move |e| h.lock().unwrap().push(e)));
    let (host, recorder, rpc) = start().await;

    let show =
        orrery_ext_sdk::component("ci", Placement::PaneRight, "runs", json!({ "failed": 0 }));
    assert!(show.check().is_ok());
    rpc.show("ci", show).await.unwrap();
    let inline = orrery_ext_sdk::structure(
        "note",
        Placement::Band,
        json!({ "type": "text", "bind": "/msg" }),
        json!({ "msg": "hi" }),
    );
    assert!(inline.check().is_ok(), "{:?}", inline.check());
    rpc.show("ci", inline).await.unwrap();

    rpc.ui_data("ci").set(json!({ "failed": 2 })).await.unwrap();
    rpc.ui_data("ci")
        .patch(vec![PatchOp::Replace {
            path: "/failed".into(),
            value: json!(3),
        }])
        .await
        .unwrap();
    let not_object = rpc.ui_data("ci").set(json!([1])).await.unwrap_err();
    assert!(not_object.contains("one JSON object"), "{not_object}");
    let refused = rpc.ui_data("gone").set(json!({})).await.unwrap_err();
    assert!(refused.contains("nothing is shown"), "{refused}");

    let got = recorder.got.lock().unwrap().clone();
    let methods: Vec<&str> = got.iter().map(|(m, _)| m.as_str()).collect();
    assert_eq!(
        methods,
        [wire::UI_SHOW, wire::UI_SHOW, wire::UI_DATA, wire::UI_DATA]
    );
    assert_eq!(
        got[0].1,
        json!({ "id": "ci", "placement": "pane.right", "component": "runs", "data": { "failed": 0 } })
    );
    assert_eq!(got[1].1["structure"]["type"], "text");
    assert!(got[1].1.get("component").is_none());
    assert_eq!(got[2].1, json!({ "id": "ci", "set": { "failed": 2 } }));
    assert_eq!(
        got[3].1,
        json!({ "id": "ci", "patch": [{ "op": "replace", "path": "/failed", "value": 3 }] })
    );

    host.notify(
        wire::UI_EVENT,
        json!({ "id": "ci", "action": "rerun", "value": 7 }),
    );
    for _ in 0..100 {
        if !heard.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        *heard.lock().unwrap(),
        [wire::UiEventParams {
            id: "ci".into(),
            action: "rerun".into(),
            value: json!(7)
        }]
    );
}
