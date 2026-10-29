//! Streamed text arrives as `kind/chunks` (decision 0072); the store folds it
//! into `kind.value`, and a new value starts over.

use orrery_agui::{AguiEvent, Frame, PatchOp};
use orrery_client::SurfaceStore;
use orrery_proto::SurfaceKind;

fn delta(seq: u64, delta: Vec<PatchOp>) -> Frame {
    Frame::new(seq, AguiEvent::StateDelta { delta })
}

#[test]
fn chunks_fold_into_the_value() {
    let at = "/surfaces/s1";
    let mut store = SurfaceStore::new();
    store.apply(&Frame::new(
        1,
        AguiEvent::RunStarted {
            thread_id: "t".into(),
            run_id: "r".into(),
        },
    ));
    store.apply(&delta(
        2,
        vec![PatchOp::Add {
            path: at.into(),
            value: serde_json::json!({ "kind": { "t": "text", "value": "$ ls\n" } }),
        }],
    ));
    store.apply(&delta(
        3,
        vec![PatchOp::Add {
            path: format!("{at}/kind/chunks"),
            value: serde_json::json!(["a"]),
        }],
    ));
    store.apply(&delta(
        4,
        vec![PatchOp::Add {
            path: format!("{at}/kind/chunks/-"),
            value: serde_json::json!("b"),
        }],
    ));
    let text = |store: &SurfaceStore| match &store.state().turns[0]
        .surface("s1")
        .expect("the surface")
        .kind
    {
        SurfaceKind::Text { value, .. } => value.clone(),
        other => panic!("not text: {other:?}"),
    };
    assert_eq!(text(&store), "$ ls\nab");

    store.apply(&delta(
        5,
        vec![
            PatchOp::Remove {
                path: format!("{at}/kind/chunks"),
            },
            PatchOp::Replace {
                path: format!("{at}/kind/value"),
                value: serde_json::json!("fresh"),
            },
        ],
    ));
    assert_eq!(text(&store), "fresh");
}
