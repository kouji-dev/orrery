//! The UI document on the wire (decision 0002): the whole of it as
//! `STATE_SNAPSHOT` under `ui`, each change as `STATE_DELTA` under `/ui`.

use orrery_agui::{AguiEvent, Encoder, PatchOp};
use orrery_proto::{Event, Seq, UiDoc, UiOp};

fn doc() -> UiDoc {
    serde_json::from_value(serde_json::json!({
        "root": "root",
        "nodes": {
            "root": { "type": "layout", "mode": "fullscreen", "children": ["thread"] },
            "thread": { "type": "thread" }
        }
    }))
    .expect("a document")
}

#[test]
fn a_snapshot_is_the_whole_document_under_ui() {
    let out = Encoder::new("s").encode(&Event::UiSnapshot {
        seq: Seq(1),
        doc: doc(),
        data: Default::default(),
    });
    let [AguiEvent::StateSnapshot { snapshot }] = out.as_slice() else {
        panic!("one STATE_SNAPSHOT: {out:?}");
    };
    assert_eq!(snapshot["ui"]["nodes"]["root"]["mode"], "fullscreen");
    assert!(snapshot.get("data").is_none(), "no data, no `/data`");
    let back: UiDoc = serde_json::from_value(snapshot["ui"].clone()).expect("parses back");
    assert_eq!(back, doc());
}

#[test]
fn ops_land_under_ui_in_order() {
    let out = Encoder::new("s").encode(&Event::Ui {
        seq: Seq(2),
        ops: vec![
            UiOp::Add {
                path: "/nodes/n1".into(),
                value: serde_json::json!({ "type": "button", "label": "Retry", "action": "press" }),
            },
            UiOp::Add {
                path: "/nodes/thread/children/-".into(),
                value: serde_json::json!("n1"),
            },
            UiOp::Remove {
                path: "/nodes/old".into(),
            },
        ],
    });
    let [AguiEvent::StateDelta { delta }] = out.as_slice() else {
        panic!("one STATE_DELTA: {out:?}");
    };
    let paths: Vec<&str> = delta.iter().map(PatchOp::path).collect();
    assert_eq!(
        paths,
        [
            "/ui/nodes/n1",
            "/ui/nodes/thread/children/-",
            "/ui/nodes/old"
        ]
    );
    assert!(matches!(delta[0], PatchOp::Add { .. }));
    assert!(matches!(delta[2], PatchOp::Remove { .. }));
}

/// Decision 0092 §4: structures ride the UI document under
/// `/ui/components/<name>`: whole in the snapshot, added by a delta, and a
/// placed component node names its structure and its data pointer.
#[test]
fn component_structures_and_nodes_ride_under_ui() {
    let mut with = doc();
    with.components.insert(
        "ci.runs".into(),
        serde_json::json!({ "type": "text", "value": "${/failed} failed" }),
    );
    let out = Encoder::new("s").encode(&Event::UiSnapshot {
        seq: Seq(1),
        doc: with,
        data: Default::default(),
    });
    let [AguiEvent::StateSnapshot { snapshot }] = out.as_slice() else {
        panic!("one STATE_SNAPSHOT: {out:?}");
    };
    assert_eq!(snapshot["ui"]["components"]["ci.runs"]["type"], "text");

    let out = Encoder::new("s").encode(&Event::Ui {
        seq: Seq(2),
        ops: vec![
            UiOp::Add {
                path: "/components/ext:ci#x".into(),
                value: serde_json::json!({ "type": "text", "value": "hi" }),
            },
            UiOp::Add {
                path: "/nodes/placed:ext:ci:x".into(),
                value: serde_json::json!({ "type": "component", "component": "ext:ci#x", "data": "/data/ext:ci/x" }),
            },
        ],
    });
    let [AguiEvent::StateDelta { delta }] = out.as_slice() else {
        panic!("one STATE_DELTA: {out:?}");
    };
    let paths: Vec<&str> = delta.iter().map(PatchOp::path).collect();
    assert_eq!(
        paths,
        ["/ui/components/ext:ci#x", "/ui/nodes/placed:ext:ci:x"]
    );
    let node: orrery_proto::Node =
        serde_json::from_value(serde_json::json!({ "type": "component", "component": "ext:ci#x", "data": "/data/ext:ci/x" }))
            .expect("a component node parses");
    assert!(matches!(
        node.kind,
        orrery_proto::NodeKind::Component { .. }
    ));
}

/// Decision 0092 §4: each instance's data is AG-UI shared state at
/// `/data/<owner>/<id>`, a sibling of `/ui`: whole in the snapshot, and its
/// changes as `STATE_DELTA` ops from the root, never moved under `/ui`.
#[test]
fn component_data_rides_at_the_root_beside_ui() {
    let mut data = std::collections::BTreeMap::new();
    data.insert(
        "ext:ci".to_owned(),
        serde_json::json!({ "runs": { "failed": 2 } }),
    );
    let out = Encoder::new("s").encode(&Event::UiSnapshot {
        seq: Seq(1),
        doc: doc(),
        data,
    });
    let [AguiEvent::StateSnapshot { snapshot }] = out.as_slice() else {
        panic!("one STATE_SNAPSHOT: {out:?}");
    };
    assert_eq!(snapshot["data"]["ext:ci"]["runs"]["failed"], 2);
    assert_eq!(
        snapshot["ui"]["root"], "root",
        "the document stays under `ui`"
    );

    let out = Encoder::new("s").encode(&Event::Data {
        seq: Seq(2),
        ops: vec![
            UiOp::Add {
                path: "/data".into(),
                value: serde_json::json!({ "ext:ci": { "runs": { "failed": 0 } } }),
            },
            UiOp::Replace {
                path: "/data/ext:ci/runs/failed".into(),
                value: serde_json::json!(3),
            },
            UiOp::Remove {
                path: "/data/ext:ci/runs".into(),
            },
        ],
    });
    let [AguiEvent::StateDelta { delta }] = out.as_slice() else {
        panic!("one STATE_DELTA: {out:?}");
    };
    let paths: Vec<&str> = delta.iter().map(PatchOp::path).collect();
    assert_eq!(
        paths,
        ["/data", "/data/ext:ci/runs/failed", "/data/ext:ci/runs"]
    );

    // A stock client applies them to its state as plain RFC 6902.
    let mut state = snapshot.clone();
    for op in delta.iter().take(2) {
        orrery_agui::apply_patch(&mut state, op, op.path()).expect("applies");
    }
    assert_eq!(state["data"]["ext:ci"]["runs"]["failed"], 3);
}

/// Plan 42 W2.5: `orrery.placed` for a component names its structure and
/// its data pointer beside the text form.
#[test]
fn a_placed_component_names_its_structure_and_data() {
    let placed: orrery_proto::Placed = serde_json::from_value(serde_json::json!({
        "id": "runs", "placement": "pane.right", "owner": "ext:ci"
    }))
    .expect("a placement");
    let surface = orrery_proto::Surface::new(orrery_proto::SurfaceKind::Custom {
        kind: orrery_proto::ui::COMPONENT_KIND.to_owned(),
        payload: serde_json::json!({ "component": "ci.runs", "data": "/data/ext:ci/runs", "value": { "failed": 2 } }),
        fallback: Some(Box::new(orrery_proto::Surface::new(
            orrery_proto::SurfaceKind::Text {
                value: "2 failed".into(),
                style: None,
            },
        ))),
    });
    let out = Encoder::new("s").encode(&Event::Placed {
        seq: Seq(1),
        placed,
        surface,
    });
    let [AguiEvent::Custom { value, .. }] = out.as_slice() else {
        panic!("one CUSTOM: {out:?}");
    };
    assert_eq!(value["component"], "ci.runs");
    assert_eq!(value["data"], "/data/ext:ci/runs");
    assert_eq!(value["text"], "2 failed");
}
