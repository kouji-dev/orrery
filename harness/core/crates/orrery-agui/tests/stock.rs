//! What a stock AG-UI client needs of the encoder (decision 0072): a run ends
//! once, `STATE_DELTA` is RFC 6902 only, and our extras ride in
//! `metadata.orrery`.

use orrery_agui::{AguiEvent, Encoder, Frame, PatchOp};
use orrery_proto::{
    CancelReason, ErrorDetail, ErrorScope, Event, Seq, Surface, SurfaceId, SurfaceKind,
    SurfacePatch, TurnId, Usage,
};

fn sid() -> SurfaceId {
    SurfaceId::from_uuid(uuid::Uuid::from_u128(
        0x0192_f3a0_0000_7000_8000_0000_0000_0001,
    ))
}

fn tid() -> TurnId {
    TurnId::from_uuid(uuid::Uuid::from_u128(
        0x0192_f3a0_0000_7000_8000_0000_0000_00ff,
    ))
}

fn started() -> Event {
    Event::TurnStarted {
        seq: Seq(1),
        turn: tid(),
    }
}

fn settled(input: u64) -> Event {
    Event::TurnSettled {
        seq: Seq(9),
        turn: tid(),
        usage: Usage {
            input_tokens: input,
            output_tokens: 2,
            ..Usage::default()
        },
    }
}

fn types(out: &[AguiEvent]) -> Vec<&'static str> {
    out.iter().map(AguiEvent::type_name).collect()
}

/// A failed turn ends in `RUN_ERROR` alone, at its settle, with what it cost.
#[test]
fn a_failed_run_ends_in_run_error_alone() {
    let mut e = Encoder::new("s");
    assert_eq!(types(&e.encode(&started())), ["RUN_STARTED"]);
    let error = e.encode(&Event::Error {
        seq: Seq(2),
        scope: ErrorScope::Turn,
        detail: ErrorDetail {
            code: "turn.budget".into(),
            message: "stopped by the budget".into(),
            retryable: false,
            data: None,
        },
    });
    assert!(error.is_empty(), "held until the run ends: {error:?}");
    let end = e.encode(&settled(5));
    match &end[..] {
        [
            AguiEvent::RunError {
                message,
                code,
                result,
                usage,
            },
        ] => {
            assert_eq!(message, "stopped by the budget");
            assert_eq!(code.as_deref(), Some("turn:turn.budget"));
            assert_eq!(result.as_ref().unwrap()["input_tokens"], 5);
            assert_eq!(usage.as_ref().unwrap()[0]["totalTokens"], 7);
        }
        other => panic!("one RUN_ERROR and no RUN_FINISHED, got {other:?}"),
    }
    // The next run starts clean.
    e.encode(&started());
    assert_eq!(types(&e.encode(&settled(1))), ["RUN_FINISHED"]);
}

/// A cancelled run finishes with AG-UI's own outcome, so it never reads as success.
#[test]
fn a_cancelled_run_finishes_cancelled() {
    let mut e = Encoder::new("s");
    e.encode(&started());
    e.encode(&Event::TurnCancelled {
        seq: Seq(2),
        turn: tid(),
        reason: CancelReason::User,
    });
    match &e.encode(&settled(1))[..] {
        [AguiEvent::RunFinished { outcome, usage, .. }] => {
            assert_eq!(outcome.as_ref().unwrap()["type"], "cancelled");
            assert_eq!(usage.as_ref().unwrap()[0]["inputTokens"], 1);
        }
        other => panic!("one RUN_FINISHED, got {other:?}"),
    }
}

fn ops(out: Vec<AguiEvent>) -> Vec<PatchOp> {
    out.into_iter()
        .flat_map(|ev| match ev {
            AguiEvent::StateDelta { delta } => delta,
            other => panic!("expected STATE_DELTA, got {other:?}"),
        })
        .collect()
}

/// A surface is created with `add`, and text streamed onto it is chunks: the
/// first an array, the rest `/-`. A new value drops the chunks first.
#[test]
fn surfaces_are_added_and_streamed_as_chunks() {
    let mut e = Encoder::new("s");
    let id = sid();
    let at = format!("/surfaces/{id}");
    let delta = |patch| Event::Delta {
        seq: Seq(3),
        surface: id,
        patch,
    };
    let surface = Surface {
        id: Some(id),
        requester: None,
        status: None,
        kind: SurfaceKind::Text {
            value: "$ ls\n".into(),
            style: None,
        },
    };

    let made = ops(e.encode(&delta(SurfacePatch::Replace { id, value: surface })));
    assert!(
        matches!(&made[..], [PatchOp::Add { path, .. }] if *path == at),
        "{made:?}"
    );

    let first = ops(e.encode(&delta(SurfacePatch::Append {
        id,
        text: "a".into(),
    })));
    assert_eq!(
        first,
        [PatchOp::Add {
            path: format!("{at}/kind/chunks"),
            value: serde_json::json!(["a"])
        }]
    );
    let next = ops(e.encode(&delta(SurfacePatch::Append {
        id,
        text: "b".into(),
    })));
    assert_eq!(
        next,
        [PatchOp::Add {
            path: format!("{at}/kind/chunks/-"),
            value: serde_json::json!("b")
        }]
    );

    let set = ops(e.encode(&delta(SurfacePatch::Set {
        id,
        path: vec!["kind".into(), "value".into()],
        value: serde_json::json!("fresh"),
    })));
    assert!(
        matches!(&set[..], [PatchOp::Remove { path }, PatchOp::Replace { .. }] if *path == format!("{at}/kind/chunks")),
        "{set:?}"
    );
    let again = ops(e.encode(&delta(SurfacePatch::Append {
        id,
        text: "c".into(),
    })));
    assert_eq!(
        again[0].path(),
        format!("{at}/kind/chunks"),
        "a fresh array"
    );
}

/// `seq`, `merged_from` and a tool result's `outcome` ride in
/// `metadata.orrery`, and come back out; a frame recorded with them beside the
/// event still reads.
#[test]
fn extras_ride_in_metadata() {
    let frame = Frame {
        seq: 7,
        merged_from: Some(5),
        event: AguiEvent::ToolCallResult {
            message_id: "m".into(),
            tool_call_id: "c".into(),
            content: "ok".into(),
            outcome: Some(serde_json::json!({ "t": "ok" })),
        },
    };
    let wire = serde_json::to_value(&frame).unwrap();
    assert_eq!(wire["metadata"]["orrery"]["seq"], 7);
    assert_eq!(wire["metadata"]["orrery"]["merged_from"], 5);
    assert_eq!(wire["metadata"]["orrery"]["outcome"]["t"], "ok");
    for top in ["seq", "merged_from", "outcome"] {
        assert!(
            wire.get(top).is_none(),
            "{top} is not beside AG-UI's fields: {wire}"
        );
    }
    assert_eq!(serde_json::from_value::<Frame>(wire).unwrap(), frame);

    let old = serde_json::json!({ "seq": 3, "type": "RUN_STARTED", "threadId": "s", "runId": "r" });
    assert_eq!(serde_json::from_value::<Frame>(old).unwrap().seq, 3);
}
