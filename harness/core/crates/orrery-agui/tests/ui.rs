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
    });
    let [AguiEvent::StateSnapshot { snapshot }] = out.as_slice() else {
        panic!("one STATE_SNAPSHOT: {out:?}");
    };
    assert_eq!(snapshot["ui"]["nodes"]["root"]["mode"], "fullscreen");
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
        ["/ui/nodes/n1", "/ui/nodes/thread/children/-", "/ui/nodes/old"]
    );
    assert!(matches!(delta[0], PatchOp::Add { .. }));
    assert!(matches!(delta[2], PatchOp::Remove { .. }));
}
