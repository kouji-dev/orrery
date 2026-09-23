//! The `POST /v1/responses` body, asserted key by key, and reasoning replayed
//! across two requests.

use std::path::Path;
use std::sync::Arc;

use futures_util::StreamExt;
use orrery_ext_provider_openai::replay::{Replay, foreign_id};
use orrery_ext_provider_openai::request::{Effort, MIN_OUTPUT_TOKENS, build_body};
use orrery_ext_provider_openai::transport::RecordedTransport;
use orrery_ext_provider_openai::{OpenAiProvider, default_capabilities};
use orrery_openai_wire::auth::MemoryCredStore;
use orrery_proto::{CallId, ContentBlock, Message, MessageRole, Outcome, ToolDescriptor};
use orrery_provider::{ModelEvent, ModelRequest, Provider};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

fn req(messages: Vec<Message>) -> ModelRequest {
    ModelRequest::new("gpt-5", Arc::from(messages), 1024)
}

fn body(r: &ModelRequest, effort: Option<Effort>) -> Value {
    build_body(r, &default_capabilities(), effort, &Replay::new()).expect("builds")
}

fn assistant(content: Vec<ContentBlock>) -> Message {
    Message {
        role: MessageRole::Assistant,
        content,
    }
}

fn result(call: CallId, text: &str) -> Message {
    Message {
        role: MessageRole::User,
        content: vec![ContentBlock::ToolResult {
            call,
            outcome: Outcome::Ok {
                surface: None,
                value: Some(json!(text)),
            },
        }],
    }
}

#[test]
fn the_top_level_keys_are_the_responses_api_ones() {
    let mut r = req(vec![Message::text(MessageRole::User, "hi")]);
    r.system = Some(Arc::from("be brief"));
    r.stop = vec!["END".to_owned()];
    let b = body(&r, None);
    assert_eq!(b["model"], "gpt-5");
    assert_eq!(b["instructions"], "be brief");
    assert_eq!(b["max_output_tokens"], 1024);
    assert_eq!(b["store"], false);
    assert_eq!(b["stream"], true);
    assert_eq!(
        b["input"],
        json!([{ "role": "user", "content": [{ "type": "input_text", "text": "hi" }] }])
    );
    for absent in [
        "messages",
        "stop",
        "tools",
        "reasoning",
        "include",
        "prompt_cache_key",
    ] {
        assert!(b.get(absent).is_none(), "`{absent}` in {b}");
    }
}

#[test]
fn the_output_cap_is_never_below_the_apis_minimum() {
    let r = ModelRequest::new(
        "gpt-5",
        Arc::from([Message::text(MessageRole::User, "x")]),
        3,
    );
    assert_eq!(body(&r, None)["max_output_tokens"], MIN_OUTPUT_TOKENS);
}

#[test]
fn tools_are_flat_function_tools_and_not_strict() {
    let mut r = req(vec![Message::text(MessageRole::User, "x")]);
    r.tools = Arc::from([ToolDescriptor {
        name: "read_file".to_owned(),
        description: "Read a file".to_owned(),
        input_schema: json!({ "type": "object", "properties": { "path": { "type": "string" } } }),
        atomic: true,
    }]);
    assert_eq!(
        body(&r, None)["tools"],
        json!([{
            "type": "function",
            "name": "read_file",
            "description": "Read a file",
            "parameters": { "type": "object", "properties": { "path": { "type": "string" } } },
            "strict": false,
        }])
    );
}

#[test]
fn effort_asks_for_a_summary_and_the_encrypted_reasoning() {
    let r = req(vec![Message::text(MessageRole::User, "x")]);
    let b = body(&r, Some(Effort::High));
    assert_eq!(
        b["reasoning"],
        json!({ "effort": "high", "summary": "auto" })
    );
    assert_eq!(b["include"], json!(["reasoning.encrypted_content"]));

    let off = body(&r, Some(Effort::None));
    assert_eq!(off["reasoning"], json!({ "effort": "none" }));
    assert!(off.get("include").is_none(), "{off}");
}

#[test]
fn a_bad_effort_names_the_values_it_takes() {
    let err = Effort::parse("max").expect_err("refused");
    let said = err.to_string();
    assert!(said.contains("none, low, medium, high"), "{said}");
    assert_eq!(Effort::parse(" Medium ").expect("parses"), Effort::Medium);
}

#[test]
fn calls_and_results_pair_under_one_id_even_from_another_provider() {
    let call = CallId::new();
    let r = req(vec![
        Message::text(MessageRole::User, "read it"),
        assistant(vec![
            ContentBlock::Thinking {
                text: "from another provider".to_owned(),
            },
            ContentBlock::Text {
                text: "Reading.".to_owned(),
            },
            ContentBlock::ToolUse {
                call,
                name: "read_file".to_owned(),
                input: json!({ "path": "a" }),
            },
        ]),
        result(call, "contents"),
    ]);
    let input = body(&r, None)["input"].clone();
    let id = foreign_id(call);
    assert_eq!(
        input,
        json!([
            { "role": "user", "content": [{ "type": "input_text", "text": "read it" }] },
            // Thinking with nothing to replay it with stays in the transcript.
            { "role": "assistant", "content": "Reading." },
            { "type": "function_call", "call_id": id, "name": "read_file",
              "arguments": "{\"path\":\"a\"}" },
            { "type": "function_call_output", "call_id": id, "output": "\"contents\"" },
        ])
    );
}

#[test]
fn an_image_is_an_input_image_data_url() {
    let r = req(vec![Message {
        role: MessageRole::User,
        content: vec![ContentBlock::Image {
            media_type: "image/png".to_owned(),
            data: "AAAA".to_owned(),
        }],
    }]);
    assert_eq!(
        body(&r, None)["input"][0]["content"][0],
        json!({ "type": "input_image", "detail": "auto", "image_url": "data:image/png;base64,AAAA" })
    );
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .expect("fixture")
}

async fn run(provider: &OpenAiProvider, r: ModelRequest) -> Vec<ModelEvent> {
    provider
        .stream(r, CancellationToken::new())
        .map(|e| e.expect("no error"))
        .collect()
        .await
}

/// The whole round trip: a response with reasoning and a call, then the next
/// request, which must carry the encrypted reasoning back before the call,
/// under the server's ids.
#[tokio::test]
async fn reasoning_is_replayed_before_the_call_it_preceded() {
    let provider = OpenAiProvider::new(
        "https://api.openai.com",
        Arc::new(RecordedTransport::ok(fixture("function-call.sse"))),
        Arc::new(MemoryCredStore::default()),
    )
    .with_effort(Some(Effort::Medium));

    let first = req(vec![Message::text(MessageRole::User, "read Cargo.toml")]);
    let events = run(&provider, first).await;
    let call = events
        .iter()
        .find_map(|e| match e {
            ModelEvent::ToolUseStart { call, .. } => Some(*call),
            _ => None,
        })
        .expect("a call");

    // What the kernel writes into the transcript.
    let history = vec![
        Message::text(MessageRole::User, "read Cargo.toml"),
        assistant(vec![ContentBlock::ToolUse {
            call,
            name: "read_file".to_owned(),
            input: json!({ "path": "Cargo.toml" }),
        }]),
        result(call, "[workspace]"),
    ];
    let input = provider.body(&req(history.clone())).expect("builds")["input"].clone();
    assert_eq!(
        input[1],
        json!({ "id": "rs_call01", "type": "reasoning", "summary": [],
                "encrypted_content": "gAAAAB-encrypted-call-01" })
    );
    assert_eq!(
        input[2],
        json!({ "type": "function_call", "id": "fc_call01", "call_id": "call_Xy12",
                "name": "read_file", "arguments": "{\"path\":\"Cargo.toml\"}" })
    );
    assert_eq!(input[3]["type"], "function_call_output");
    assert_eq!(input[3]["call_id"], "call_Xy12");
    assert_eq!(input.as_array().map(Vec::len), Some(4));

    // Another model cannot read that reasoning: it goes out plain, and the
    // call keeps the server's id so it still pairs with its result.
    let mut other = req(history);
    other.model = "gpt-4.1".to_owned();
    let input = provider.body(&other).expect("builds")["input"].clone();
    assert_eq!(
        input[1],
        json!({ "type": "function_call", "call_id": "call_Xy12", "name": "read_file",
                "arguments": "{\"path\":\"Cargo.toml\"}" })
    );
    assert!(
        !input.to_string().contains("encrypted"),
        "no reasoning for another model: {input}"
    );
}

#[tokio::test]
async fn a_text_answer_is_found_again_by_its_text() {
    let provider = OpenAiProvider::new(
        "https://api.openai.com",
        Arc::new(RecordedTransport::ok(fixture("reasoning.sse"))),
        Arc::new(MemoryCredStore::default()),
    );
    run(
        &provider,
        req(vec![Message::text(MessageRole::User, "how many?")]),
    )
    .await;

    let history = vec![
        Message::text(MessageRole::User, "how many?"),
        assistant(vec![
            ContentBlock::Thinking {
                text: "**Counting crates** in the manifest.\n\nThree it is.".to_owned(),
            },
            ContentBlock::Text {
                text: "Three crates.".to_owned(),
            },
        ]),
        Message::text(MessageRole::User, "thanks"),
    ];
    let input = provider.body(&req(history)).expect("builds")["input"].clone();
    assert_eq!(input[1]["type"], "reasoning");
    assert_eq!(
        input[1]["encrypted_content"],
        "gAAAAB-encrypted-reasoning-01"
    );
    assert_eq!(
        input[2],
        json!({ "type": "message", "role": "assistant", "id": "msg_reason01",
                "status": "completed", "phase": "final_answer",
                "content": [{ "type": "output_text", "text": "Three crates.", "annotations": [] }] })
    );
    assert_eq!(input[3]["role"], "user");
}
