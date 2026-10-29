//! Responses API events onto `ModelEvent`, replayed from committed fixtures.

use std::path::Path;
use std::sync::Arc;

use orrery_ext_provider_openai::map::EventMapper;
use orrery_ext_provider_openai::replay::Replay;
use orrery_openai_wire::sse::SseParser;
use orrery_proto::Usage;
use orrery_provider::{ModelEvent, ProviderError, StopReason};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Replays a fixture in `chunk`-byte slices; stops at the first error.
fn replay_in(
    name: &str,
    chunk: usize,
    replay: Arc<Replay>,
) -> Vec<Result<ModelEvent, ProviderError>> {
    let mut parser = SseParser::new();
    let mut mapper = EventMapper::new("gpt-5", replay);
    let mut out = Vec::new();
    let mut frames = Vec::new();
    for c in fixture(name).chunks(chunk) {
        frames.extend(parser.push(c).expect("utf-8"));
    }
    frames.extend(parser.finish());
    for frame in frames {
        match mapper.frame(&frame) {
            Ok(events) => out.extend(events.into_iter().map(Ok)),
            Err(e) => {
                out.push(Err(e));
                return out;
            }
        }
    }
    out
}

fn events(name: &str) -> Vec<ModelEvent> {
    let mut first: Option<Vec<ModelEvent>> = None;
    // Mapping must not depend on framing: every chunk size, the same events
    // (ids aside, which are minted fresh each run).
    for chunk in [1, 7, 64, usize::MAX] {
        let got: Vec<ModelEvent> = replay_in(name, chunk, Arc::new(Replay::new()))
            .into_iter()
            .map(|e| e.unwrap_or_else(|e| panic!("{name}/{chunk}: {e}")))
            .collect();
        match &first {
            None => first = Some(got),
            Some(f) => assert_eq!(f.len(), got.len(), "{name}/{chunk}"),
        }
    }
    first.expect("ran")
}

fn text_of(events: &[ModelEvent]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            ModelEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn thinking_of(events: &[ModelEvent]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            ModelEvent::ThinkingDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_text_turn_maps_with_its_usage() {
    let events = events("text.sse");
    assert_eq!(
        events.first(),
        Some(&ModelEvent::Started {
            id: "resp_text01".to_owned()
        })
    );
    assert_eq!(
        text_of(&events),
        "The workspace has three crates — ünïcode."
    );
    let n = events.len();
    assert_eq!(
        events[n - 2],
        ModelEvent::Usage {
            usage: Usage {
                // `input_tokens` already counts the cached ones.
                input_tokens: 1200,
                output_tokens: 12,
                cache_hits: 1024,
                micro_usd: None,
            }
        }
    );
    assert_eq!(
        events[n - 1],
        ModelEvent::Done {
            stop: StopReason::EndTurn
        }
    );
}

#[test]
fn a_reasoning_summary_streams_as_thinking_with_parts_separated() {
    let events = events("reasoning.sse");
    assert_eq!(
        thinking_of(&events),
        "**Counting crates** in the manifest.\n\nThree it is."
    );
    assert_eq!(text_of(&events), "Three crates.");
    assert!(events.contains(&ModelEvent::Usage {
        usage: Usage {
            input_tokens: 300,
            // Reasoning tokens are output tokens, and billed as such.
            output_tokens: 90,
            cache_hits: 0,
            micro_usd: None,
        }
    }));
}

#[test]
fn a_function_call_opens_streams_and_closes_once() {
    let events = events("function-call.sse");
    let (call, name) = events
        .iter()
        .find_map(|e| match e {
            ModelEvent::ToolUseStart { call, name } => Some((*call, name.clone())),
            _ => None,
        })
        .expect("a call opened");
    assert_eq!(name, "read_file");
    let args: String = events
        .iter()
        .filter_map(|e| match e {
            ModelEvent::ToolUseDelta {
                call: c,
                json_fragment,
            } if *c == call => Some(json_fragment.as_str()),
            _ => None,
        })
        .collect();
    // The deltas stopped short; `.done` supplied the rest, once.
    assert_eq!(args, r#"{"path":"Cargo.toml"}"#);
    let ends = events
        .iter()
        .filter(|e| matches!(e, ModelEvent::ToolUseEnd { call: c } if *c == call))
        .count();
    assert_eq!(ends, 1);
    assert_eq!(
        events.last(),
        Some(&ModelEvent::Done {
            stop: StopReason::ToolUse
        })
    );
    assert!(events.contains(&ModelEvent::Usage {
        usage: Usage {
            input_tokens: 500,
            output_tokens: 40,
            cache_hits: 256,
            micro_usd: None,
        }
    }));
}

#[test]
fn a_truncated_response_is_max_tokens_not_end_turn() {
    let events = events("incomplete.sse");
    assert_eq!(
        events.last(),
        Some(&ModelEvent::Done {
            stop: StopReason::MaxTokens
        })
    );
}

#[test]
fn a_refusal_is_text_and_a_refusal_stop() {
    let events = events("refusal.sse");
    assert_eq!(text_of(&events), "I cannot help with that.");
    assert_eq!(
        events.last(),
        Some(&ModelEvent::Done {
            stop: StopReason::Refusal
        })
    );
}

#[test]
fn a_failed_response_is_a_classified_server_error() {
    let out = replay_in("failed.sse", 7, Arc::new(Replay::new()));
    match out.last() {
        Some(Err(e)) => {
            assert!(matches!(e, ProviderError::ServerError { .. }), "{e:?}");
            assert!(e.is_retryable());
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_error_event_is_classified() {
    let out = replay_in("error.sse", 7, Arc::new(Replay::new()));
    assert!(
        matches!(out.last(), Some(Err(ProviderError::RateLimited { .. }))),
        "{out:?}"
    );
}

#[test]
fn an_unknown_incomplete_reason_is_an_error_rather_than_a_guess() {
    use orrery_openai_wire::sse::SseEvent;
    let mut mapper = EventMapper::new("gpt-5", Arc::new(Replay::new()));
    let frame = SseEvent {
        name: "response.incomplete".to_owned(),
        data: r#"{"type":"response.incomplete","response":{"id":"r","incomplete_details":{"reason":"something_new"}}}"#
            .to_owned(),
    };
    let err = mapper.frame(&frame).expect_err("refused");
    assert!(err.to_string().contains("something_new"), "{err}");
}

#[test]
fn a_finished_response_is_remembered_for_replay() {
    let replay = Arc::new(Replay::new());
    let out = replay_in("reasoning.sse", 13, Arc::clone(&replay));
    assert!(out.iter().all(Result::is_ok));
    let rec = replay.find(None, "Three crates.").expect("recorded");
    assert_eq!(rec.model, "gpt-5");
    assert_eq!(rec.items.len(), 2);
    assert_eq!(
        rec.items[0]["encrypted_content"],
        "gAAAAB-encrypted-reasoning-01"
    );
}

#[test]
fn encrypted_content_missing_from_the_item_is_taken_from_the_terminal_response() {
    let replay = Arc::new(Replay::new());
    let out = replay_in("function-call.sse", 64, Arc::clone(&replay));
    let call = out
        .iter()
        .find_map(|e| match e {
            Ok(ModelEvent::ToolUseStart { call, .. }) => Some(*call),
            _ => None,
        })
        .expect("a call");
    let rec = replay.find(Some(call), "").expect("recorded");
    assert_eq!(
        rec.items[0]["encrypted_content"],
        "gAAAAB-encrypted-call-01"
    );
    assert_eq!(replay.wire_id(call), "call_Xy12");
}
