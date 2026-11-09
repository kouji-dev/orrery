//! The encoder's contract: every kernel frame maps, and the three shapes that
//! carry meaning beyond a name.

use orrery_agui::{AguiEvent, Encoder, PatchOp};
use orrery_proto::{
    CancelReason, Capability, ConsentPrompt, ErrorDetail, ErrorScope, Event, Outcome, PromptId,
    Subject, Surface, SurfaceId, SurfaceKind, SurfacePatch, ToolRef, TurnId, Usage,
};

fn sid(n: u8) -> SurfaceId {
    SurfaceId::from_uuid(uuid::Uuid::from_u128(
        0x0192_f3a0_0000_7000_8000_0000_0000_0000 + n as u128,
    ))
}

fn tid() -> TurnId {
    TurnId::from_uuid(uuid::Uuid::from_u128(
        0x0192_f3a0_0000_7000_8000_0000_0000_00ff,
    ))
}

fn enc() -> Encoder {
    Encoder::new("session-1")
}

/// Every `Event` variant produces at least one AG-UI event, and the ones the
/// mapping table names produce exactly what it says.
#[test]
fn maps_every_frame() {
    let call = orrery_proto::CallId::from_uuid(uuid::Uuid::from_u128(7));
    let cases: Vec<(Event, Vec<&'static str>)> = vec![
        (
            Event::TurnStarted {
                seq: orrery_proto::Seq(1),
                turn: tid(),
            },
            vec!["RUN_STARTED"],
        ),
        (
            Event::Delta {
                seq: orrery_proto::Seq(2),
                surface: sid(1),
                patch: SurfacePatch::Replace {
                    id: sid(1),
                    value: Surface {
                        id: Some(sid(1)),
                        requester: None,
                        status: None,
                        kind: SurfaceKind::Markdown {
                            value: String::new(),
                            complete: false,
                        },
                    },
                },
            },
            vec!["TEXT_MESSAGE_START"],
        ),
        (
            Event::Delta {
                seq: orrery_proto::Seq(3),
                surface: sid(1),
                patch: SurfacePatch::Append {
                    id: sid(1),
                    text: "hi".into(),
                },
            },
            vec!["TEXT_MESSAGE_CONTENT"],
        ),
        (
            Event::ToolStarted {
                seq: orrery_proto::Seq(4),
                call,
                r#ref: "builtin.read".parse::<ToolRef>().unwrap(),
            },
            vec!["TOOL_CALL_START"],
        ),
        (
            Event::ToolSettled {
                seq: orrery_proto::Seq(5),
                call,
                outcome: Outcome::ok(),
            },
            vec!["TOOL_CALL_END", "TOOL_CALL_RESULT"],
        ),
        (
            Event::ConsentRequest {
                seq: orrery_proto::Seq(6),
                prompt: ConsentPrompt {
                    id: PromptId::from_uuid(uuid::Uuid::from_u128(9)),
                    subject: Subject::Ext("builtin".parse().unwrap()),
                    capabilities: Vec::<Capability>::new(),
                    reason: "rm -rf target".into(),
                    rule: None,
                    surface: None,
                },
                deadline_ms: 30_000,
            },
            vec!["CUSTOM"],
        ),
        (
            Event::TurnSettled {
                seq: orrery_proto::Seq(7),
                turn: tid(),
                usage: Usage::default(),
            },
            // The markdown surface opened two cases up is still open, so the
            // turn closes it before it finishes. A client never holds an
            // unterminated message across a turn boundary.
            vec!["TEXT_MESSAGE_END", "RUN_FINISHED"],
        ),
        (
            Event::Error {
                seq: orrery_proto::Seq(8),
                scope: ErrorScope::Turn,
                detail: ErrorDetail {
                    code: "provider.unavailable".into(),
                    message: "nope".into(),
                    retryable: true,
                    data: None,
                },
            },
            vec!["RUN_ERROR"],
        ),
    ];

    let mut e = enc();
    for (frame, expected) in cases {
        let got: Vec<&str> = e.encode(&frame).iter().map(AguiEvent::type_name).collect();
        assert_eq!(got, expected, "mapping for {frame:?}");
    }

    // The cancelled outcome is the one `Outcome` the table folds into the same
    // pair rather than into RUN_ERROR.
    let mut e = enc();
    let got: Vec<&str> = e
        .encode(&Event::ToolSettled {
            seq: orrery_proto::Seq(9),
            call,
            outcome: Outcome::Cancelled {
                reason: CancelReason::User,
            },
        })
        .iter()
        .map(AguiEvent::type_name)
        .collect();
    assert_eq!(got, vec!["TOOL_CALL_END", "TOOL_CALL_RESULT"]);
}

/// `SurfacePatch::Set` is an RFC 6902 `replace`, pointed at the field it names.
#[test]
fn state_delta_is_json_patch_shaped() {
    let mut e = enc();
    let out = e.encode(&Event::Delta {
        seq: orrery_proto::Seq(1),
        surface: sid(2),
        patch: SurfacePatch::Set {
            id: sid(2),
            path: vec!["kind".into(), "rows".into()],
            value: serde_json::json!([]),
        },
    });
    let AguiEvent::StateDelta { delta } = &out[0] else {
        panic!("expected STATE_DELTA, got {:?}", out[0]);
    };
    assert_eq!(
        delta,
        &vec![PatchOp::Replace {
            path: format!("/surfaces/{}/kind/rows", sid(2)),
            value: serde_json::json!([]),
        }]
    );
}

/// Consent rides `Custom`, name and payload intact.
#[test]
fn consent_is_custom() {
    let prompt = ConsentPrompt {
        id: PromptId::from_uuid(uuid::Uuid::from_u128(9)),
        subject: Subject::Ext("builtin".parse().unwrap()),
        capabilities: Vec::<Capability>::new(),
        reason: "rm -rf target".into(),
        rule: None,
        surface: None,
    };
    let mut e = enc();
    let out = e.encode(&Event::ConsentRequest {
        seq: orrery_proto::Seq(1),
        prompt: prompt.clone(),
        deadline_ms: 30_000,
    });
    let AguiEvent::Custom { name, value } = &out[0] else {
        panic!("expected CUSTOM");
    };
    assert_eq!(name, orrery_agui::CONSENT_REQUEST);
    assert_eq!(value["deadline_ms"], 30_000);
    assert_eq!(
        value["prompt"],
        serde_json::to_value(&prompt).expect("prompt serialises")
    );
}

/// A tool call's arguments reach the client, and a client can rebuild the input
/// from the event stream alone.
///
/// Our frame vocabulary has no "tool arguments" event and AG-UI does. The
/// bridge is the surface a call streams into: a `delta` on the surface whose id
/// **is** the call's id, while that call is open, is that call's arguments.
#[test]
fn tool_args_are_emitted() {
    let call = orrery_proto::CallId::from_uuid(uuid::Uuid::from_u128(11));
    let as_surface = SurfaceId::from_uuid(*call.as_uuid());
    let mut encoder = enc();

    let started = encoder.encode(&Event::ToolStarted {
        seq: orrery_proto::Seq(1),
        call,
        r#ref: "builtin.read".parse::<ToolRef>().unwrap(),
    });
    assert_eq!(
        started.iter().map(AguiEvent::type_name).collect::<Vec<_>>(),
        vec!["TOOL_CALL_START"]
    );

    // The fragments a streaming provider emits, split mid-token.
    let mut rebuilt = String::new();
    for fragment in ["{\"pa", "th\":\"Cargo.toml\"}"] {
        let out = encoder.encode(&Event::Delta {
            seq: orrery_proto::Seq(2),
            surface: as_surface,
            patch: SurfacePatch::Append {
                id: as_surface,
                text: fragment.to_owned(),
            },
        });
        match out.as_slice() {
            [
                AguiEvent::ToolCallArgs {
                    tool_call_id,
                    delta,
                },
            ] => {
                assert_eq!(tool_call_id, &call.to_string(), "argued under its own call");
                rebuilt.push_str(delta);
            }
            other => panic!("a delta on an open call is its arguments, not {other:?}"),
        }
    }
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&rebuilt).expect("valid JSON"),
        serde_json::json!({ "path": "Cargo.toml" }),
        "the input is reconstructible from the stream alone"
    );

    let settled = encoder.encode(&Event::ToolSettled {
        seq: orrery_proto::Seq(4),
        call,
        outcome: Outcome::ok(),
    });
    assert_eq!(
        settled.iter().map(AguiEvent::type_name).collect::<Vec<_>>(),
        vec!["TOOL_CALL_END", "TOOL_CALL_RESULT"]
    );

    // With the call settled, the same surface is an ordinary surface again.
    let after = encoder.encode(&Event::Delta {
        seq: orrery_proto::Seq(5),
        surface: as_surface,
        patch: SurfacePatch::Append {
            id: as_surface,
            text: "late".into(),
        },
    });
    assert_eq!(
        after.iter().map(AguiEvent::type_name).collect::<Vec<_>>(),
        vec!["STATE_DELTA"],
        "arguments are a thing an open call has, not a property of the id"
    );
}

/// Two calls open at once keep their arguments apart.
#[test]
fn interleaved_calls_keep_their_arguments() {
    let one = orrery_proto::CallId::from_uuid(uuid::Uuid::from_u128(21));
    let two = orrery_proto::CallId::from_uuid(uuid::Uuid::from_u128(22));
    let mut encoder = enc();
    for call in [one, two] {
        encoder.encode(&Event::ToolStarted {
            seq: orrery_proto::Seq(1),
            call,
            r#ref: "builtin.read".parse::<ToolRef>().unwrap(),
        });
    }

    let mut rebuilt = std::collections::BTreeMap::<String, String>::new();
    for (call, fragment) in [
        (one, "{\"path\":"),
        (two, "{\"pattern\":"),
        (one, "\"a.txt\"}"),
        (two, "\"TODO\"}"),
    ] {
        let id = SurfaceId::from_uuid(*call.as_uuid());
        let out = encoder.encode(&Event::Delta {
            seq: orrery_proto::Seq(2),
            surface: id,
            patch: SurfacePatch::Append {
                id,
                text: fragment.to_owned(),
            },
        });
        let [
            AguiEvent::ToolCallArgs {
                tool_call_id,
                delta,
            },
        ] = out.as_slice()
        else {
            panic!("arguments, not {out:?}");
        };
        rebuilt
            .entry(tool_call_id.clone())
            .or_default()
            .push_str(delta);
    }

    assert_eq!(rebuilt[&one.to_string()], "{\"path\":\"a.txt\"}");
    assert_eq!(rebuilt[&two.to_string()], "{\"pattern\":\"TODO\"}");
}

/// A tool's markdown output, published while its call is open, stays a
/// surface: it is not the model speaking, and must not read as an assistant
/// message.
#[test]
fn markdown_while_a_call_is_open_is_the_tools_not_the_models() {
    let mut enc = Encoder::new("s");
    let call = orrery_proto::CallId::from_uuid(uuid::Uuid::from_u128(7));
    enc.encode(&Event::ToolStarted {
        seq: orrery_proto::Seq(1),
        call,
        r#ref: "builtin.read".parse::<ToolRef>().unwrap(),
    });
    let out = enc.encode(&Event::Delta {
        seq: orrery_proto::Seq(2),
        surface: sid(2),
        patch: SurfacePatch::Replace {
            id: sid(2),
            value: orrery_proto::Surface::new(orrery_proto::SurfaceKind::Markdown {
                value: "file contents".into(),
                complete: true,
            }),
        },
    });
    let types: Vec<&str> = out.iter().map(AguiEvent::type_name).collect();
    assert_eq!(types, ["STATE_DELTA"], "a surface, not a text message");
}

/// Reasoning is streamed as AG-UI's five `REASONING_*` events (decision 0005):
/// opened once, closed by its end frame, and closed by the turn if the end
/// never came.
#[test]
fn reasoning_is_streamed_and_closed() {
    let mut e = enc();
    let names = |events: Vec<AguiEvent>| -> Vec<&'static str> {
        events.iter().map(AguiEvent::type_name).collect()
    };
    let think = |seq: u64, text: &str, at_ms: u64| Event::Reasoning {
        seq: orrery_proto::Seq(seq),
        turn: tid(),
        text: text.into(),
        at_ms,
    };
    let first = e.encode(&think(1, "let me see", 1_000));
    assert_eq!(
        names(first.clone()),
        vec![
            "REASONING_START",
            "REASONING_MESSAGE_START",
            "REASONING_MESSAGE_CONTENT"
        ]
    );
    assert!(matches!(
        &first[0],
        AguiEvent::ReasoningStart {
            timestamp: Some(1_000),
            ..
        }
    ));
    assert_eq!(
        names(e.encode(&think(2, " more", 1_500))),
        vec!["REASONING_MESSAGE_CONTENT"]
    );
    let end = e.encode(&Event::ReasoningEnd {
        seq: orrery_proto::Seq(3),
        turn: tid(),
        at_ms: 4_000,
    });
    assert_eq!(
        names(end.clone()),
        vec!["REASONING_MESSAGE_END", "REASONING_END"]
    );
    assert!(matches!(
        &end[1],
        AguiEvent::ReasoningEnd {
            timestamp: Some(4_000),
            ..
        }
    ));

    // A second block opens a new message; the turn closes it.
    e.encode(&think(4, "again", 5_000));
    let settled = e.encode(&Event::TurnSettled {
        seq: orrery_proto::Seq(5),
        turn: tid(),
        usage: Usage::default(),
    });
    assert_eq!(
        names(settled),
        vec!["REASONING_MESSAGE_END", "REASONING_END", "RUN_FINISHED"]
    );

    // On the wire: camelCase fields under AG-UI's own type names.
    let wire = serde_json::to_value(&first[2]).unwrap();
    assert_eq!(wire["type"], "REASONING_MESSAGE_CONTENT");
    assert_eq!(wire["delta"], "let me see");
    assert!(wire["messageId"].as_str().unwrap().contains(":reasoning:"));
}

/// A stopped turn says so, as the custom event every client reads.
#[test]
fn a_cancelled_turn_is_the_custom_event() {
    let out = enc().encode(&Event::TurnCancelled {
        seq: orrery_proto::Seq(1),
        turn: tid(),
        reason: CancelReason::User,
    });
    match &out[..] {
        [AguiEvent::Custom { name, value }] => {
            assert_eq!(name, orrery_agui::TURN_CANCELLED);
            assert_eq!(value["reason"], "user");
            assert_eq!(value["run_id"], tid().to_string());
        }
        other => panic!("expected one custom event, got {other:?}"),
    }
}

/// A notice with no screen is its own custom event (decision 0083 §2), not a
/// state change in disguise.
#[test]
fn a_notice_is_the_custom_event() {
    let out = enc().encode(&Event::Notice {
        seq: orrery_proto::Seq(1),
        ext: "git".into(),
        level: orrery_proto::ui::NoticeLevel::Warn,
        text: "3 commits behind".into(),
    });
    match &out[..] {
        [AguiEvent::Custom { name, value }] => {
            assert_eq!(name, orrery_agui::NOTICE);
            assert_eq!(
                value,
                &serde_json::json!({ "ext": "git", "level": "warn", "text": "3 commits behind" })
            );
        }
        other => panic!("expected one custom event, got {other:?}"),
    }
}

/// A placement is `orrery.placed` with its text form beside the node, and its
/// removal `orrery.unplaced` (decisions 0086, 0088).
#[test]
fn a_placement_is_the_custom_event_with_its_text() {
    let surface = Surface::new(SurfaceKind::Custom {
        kind: "ci.run".into(),
        payload: serde_json::json!({ "state": "red" }),
        fallback: None,
    });
    let placed = orrery_proto::Placed {
        matches: None,
        id: "ci".into(),
        placement: orrery_proto::Placement::Band,
        owner: "ext:ci".into(),
        title: Some("CI".into()),
        state: orrery_proto::PlacedState::Loading,
        fallback: None,
    };
    let out = enc().encode(&Event::Placed {
        seq: orrery_proto::Seq(1),
        placed: placed.clone(),
        surface: surface.clone(),
    });
    match &out[..] {
        [AguiEvent::Custom { name, value }] => {
            assert_eq!(name, orrery_agui::PLACED);
            assert_eq!(
                value,
                &serde_json::json!({ "id": "ci", "placement": "band", "owner": "ext:ci", "title": "CI",
                    "state": "loading", "surface": surface, "text": "state red" })
            );
        }
        other => panic!("expected one custom event, got {other:?}"),
    }

    // Live and untitled: neither key; the placement's fallback is the text.
    let placed = orrery_proto::Placed {
        title: None,
        state: orrery_proto::PlacedState::Live,
        fallback: Some(Surface::new(SurfaceKind::Text {
            value: "CI red".into(),
            style: None,
        })),
        ..placed
    };
    let out = enc().encode(&Event::Placed {
        seq: orrery_proto::Seq(2),
        placed,
        surface,
    });
    let [AguiEvent::Custom { value, .. }] = &out[..] else {
        panic!("{out:?}")
    };
    assert_eq!(value["text"], "CI red");
    assert!(value.get("title").is_none() && value.get("state").is_none());

    let out = enc().encode(&Event::Unplaced {
        seq: orrery_proto::Seq(3),
        id: "ci".into(),
        owner: "ext:ci".into(),
    });
    match &out[..] {
        [AguiEvent::Custom { name, value }] => {
            assert_eq!(name, orrery_agui::UNPLACED);
            assert_eq!(value, &serde_json::json!({ "id": "ci", "owner": "ext:ci" }));
        }
        other => panic!("expected one custom event, got {other:?}"),
    }
}

/// An extension's model call is AG-UI's own sub-agent segment (decision 0076):
/// opened, its messages attributed, closed.
#[test]
fn an_extension_segment_is_a_subagent() {
    let mut e = enc();
    let call = orrery_proto::CallId::from_uuid(uuid::Uuid::from_u128(9));
    let started = e.encode(&Event::ExtSegmentStarted {
        seq: orrery_proto::Seq(1),
        id: "seg-1".into(),
        ext: orrery_proto::ExtId::new("git").unwrap(),
        via: orrery_proto::Via::Model,
        parent_call: Some(call),
        parent_turn: None,
        prompt: "summarise".into(),
    });
    assert_eq!(
        started,
        vec![AguiEvent::SubagentStarted {
            subagent_run_id: "seg-1".into(),
            name: "git.model".into(),
            description: Some("summarise".into()),
            parent_tool_call_id: Some(call.to_string()),
            parent_message_id: None,
        }]
    );
    let json = serde_json::to_value(&started[0]).unwrap();
    assert_eq!(json["type"], "SUBAGENT_STARTED");
    assert_eq!(json["subagentRunId"], "seg-1");
    assert_eq!(json["parentToolCallId"], call.to_string());

    let text = e.encode(&Event::Delta {
        seq: orrery_proto::Seq(2),
        surface: sid(1),
        patch: SurfacePatch::Replace {
            id: sid(1),
            value: Surface::new(SurfaceKind::Markdown {
                value: "hi".into(),
                complete: false,
            }),
        },
    });
    match &text[0] {
        AguiEvent::TextMessageStart {
            subagent_run_id, ..
        } => assert_eq!(subagent_run_id.as_deref(), Some("seg-1")),
        other => panic!("not a message start: {other:?}"),
    }
    assert_eq!(
        serde_json::to_value(&text[0]).unwrap()["subagentRunId"],
        "seg-1"
    );

    let done = e.encode(&Event::ExtSegmentSettled {
        seq: orrery_proto::Seq(3),
        id: "seg-1".into(),
        outcome: Outcome::ok(),
        usage: Usage::default(),
    });
    match &done[..] {
        [
            AguiEvent::SubagentFinished {
                subagent_run_id,
                outcome,
                ..
            },
        ] => {
            assert_eq!(subagent_run_id, "seg-1");
            assert_eq!(outcome.as_ref().unwrap()["type"], "success");
        }
        other => panic!("not finished: {other:?}"),
    }

    // Closed: what comes next is the main loop's, unattributed.
    let after = e.encode(&Event::ToolStarted {
        seq: orrery_proto::Seq(4),
        call,
        r#ref: "git.diff".parse::<ToolRef>().unwrap(),
    });
    let json = serde_json::to_value(&after[0]).unwrap();
    assert!(json.get("subagentRunId").is_none());
}

/// A failed segment is `SUBAGENT_ERROR`, not `RUN_ERROR`: the run goes on.
#[test]
fn a_failed_segment_is_a_subagent_error() {
    let mut e = enc();
    let out = e.encode(&Event::ExtSegmentSettled {
        seq: orrery_proto::Seq(1),
        id: "seg-2".into(),
        outcome: Outcome::Failed {
            code: "model.refused".into(),
            message: "no".into(),
        },
        usage: Usage::default(),
    });
    match &out[..] {
        [
            AguiEvent::SubagentError {
                subagent_run_id,
                message,
                code,
                ..
            },
        ] => {
            assert_eq!(subagent_run_id, "seg-2");
            assert_eq!(message, "no");
            assert_eq!(code.as_deref(), Some("model.refused"));
        }
        other => panic!("not an error: {other:?}"),
    }
}

/// The person's message says who sent it (decision 0076): a person by default.
#[test]
fn the_user_message_carries_by() {
    let AguiEvent::Custom { value, .. } =
        orrery_agui::user_message_event("r:user", "r", "hi", &[], false)
    else {
        panic!("not custom")
    };
    assert_eq!(value["by"]["kind"], "person");

    let AguiEvent::Custom { value, .. } = orrery_agui::user_message_event_by(
        "r:user",
        "r",
        "hi",
        &[],
        false,
        &orrery_proto::Origin::Extension {
            id: "git".into(),
            via: orrery_proto::Via::Input,
        },
    ) else {
        panic!("not custom")
    };
    assert_eq!(value["by"]["kind"], "extension");
    assert_eq!(value["by"]["via"], "input");
}
