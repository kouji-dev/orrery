//! The `streamGenerateContent` body, and what goes back out after a response:
//! signatures, call ids and merged function responses.

mod common;

use std::sync::Arc;

use common::{Seen, events, fixture, provider};
use orrery_ext_api::MemoryCredStore;
use orrery_ext_provider_gemini::memo::SignatureMemo;
use orrery_ext_provider_gemini::request::{Thinking, build_body};
use orrery_ext_provider_gemini::{BASE_URL, GeminiProvider, default_capabilities};
use orrery_openai_wire::transport::RecordedTransport;
use orrery_proto::{CallId, ContentBlock, Message, MessageRole, Outcome, ToolDescriptor};
use orrery_provider::{ModelRequest, ToolCallAccumulator};
use serde_json::{Value, json};

fn req(model: &str, messages: Vec<Message>) -> ModelRequest {
    ModelRequest::new(model, Arc::from(messages), 2048)
}

fn body(r: &ModelRequest, thinking: Thinking) -> Value {
    build_body(r, &default_capabilities(), thinking, &SignatureMemo::new()).expect("builds")
}

fn tool(name: &str) -> ToolDescriptor {
    ToolDescriptor {
        name: name.to_owned(),
        description: format!("{name} a file"),
        input_schema: json!({ "type": "object", "properties": { "path": { "type": "string" } } }),
        atomic: true,
    }
}

#[test]
fn the_body_is_contents_system_generation_config_and_tools() {
    let mut r = req(
        "gemini-2.5-flash",
        vec![
            Message::text(MessageRole::User, "hi"),
            Message::text(MessageRole::Assistant, "hello"),
            Message::text(MessageRole::User, "read it"),
        ],
    );
    r.system = Some(Arc::from("You are terse."));
    r.temperature = Some(0.5);
    r.stop = vec!["END".to_owned()];
    r.tools = Arc::from([tool("read")]);
    let b = body(&r, Thinking::Dynamic);

    assert_eq!(
        b["contents"],
        json!([
            { "role": "user", "parts": [{ "text": "hi" }] },
            { "role": "model", "parts": [{ "text": "hello" }] },
            { "role": "user", "parts": [{ "text": "read it" }] },
        ])
    );
    assert_eq!(
        b["systemInstruction"],
        json!({ "parts": [{ "text": "You are terse." }] })
    );
    let g = &b["generationConfig"];
    assert_eq!(g["maxOutputTokens"], 2048);
    assert_eq!(g["temperature"], 0.5);
    assert_eq!(g["stopSequences"], json!(["END"]));
    assert_eq!(g["thinkingConfig"], json!({ "includeThoughts": true }));
    assert_eq!(
        b["tools"][0]["functionDeclarations"][0],
        json!({
            "name": "read",
            "description": "read a file",
            "parametersJsonSchema": { "type": "object", "properties": { "path": { "type": "string" } } },
        })
    );
    assert_eq!(b["toolConfig"]["functionCallingConfig"]["mode"], "AUTO");
    // None of the chat-completions spellings.
    for key in [
        "model",
        "messages",
        "max_tokens",
        "max_completion_tokens",
        "stream",
    ] {
        assert!(b.get(key).is_none(), "`{key}` is not a Gemini field: {b}");
    }
}

#[test]
fn no_tools_means_no_tools_key_and_no_tool_config() {
    let b = body(
        &req(
            "gemini-2.5-flash",
            vec![Message::text(MessageRole::User, "hi")],
        ),
        Thinking::Dynamic,
    );
    assert!(b.get("tools").is_none());
    assert!(b.get("toolConfig").is_none());
    assert!(b.get("systemInstruction").is_none());
}

#[test]
fn thinking_is_a_level_on_gemini_3_a_budget_on_2_5_and_absent_on_2_0() {
    let hi = |m: &str, t| body(&req(m, vec![Message::text(MessageRole::User, "x")]), t);
    assert_eq!(
        hi("gemini-3-flash-preview", Thinking::High)["generationConfig"]["thinkingConfig"],
        json!({ "includeThoughts": true, "thinkingLevel": "HIGH" })
    );
    assert_eq!(
        hi("gemini-2.5-pro", Thinking::Low)["generationConfig"]["thinkingConfig"],
        json!({ "includeThoughts": true, "thinkingBudget": 2048 })
    );
    assert!(
        hi("gemini-2.0-flash", Thinking::High)["generationConfig"]
            .get("thinkingConfig")
            .is_none()
    );
}

#[test]
fn a_system_message_mid_conversation_joins_the_system_instruction() {
    let mut r = req(
        "gemini-2.5-flash",
        vec![
            Message::text(MessageRole::User, "hi"),
            Message::text(MessageRole::System, "Now be verbose."),
        ],
    );
    r.system = Some(Arc::from("Be terse."));
    let b = body(&r, Thinking::Dynamic);
    assert_eq!(
        b["systemInstruction"]["parts"][0]["text"],
        "Be terse.\n\nNow be verbose."
    );
    assert_eq!(b["contents"].as_array().unwrap().len(), 1);
}

#[test]
fn images_go_inline() {
    let r = req(
        "gemini-2.5-flash",
        vec![Message {
            role: MessageRole::User,
            content: vec![
                ContentBlock::Text {
                    text: "what is this".to_owned(),
                },
                ContentBlock::Image {
                    media_type: "image/png".to_owned(),
                    data: "iVBORw0KGgo=".to_owned(),
                },
            ],
        }],
    );
    let b = body(&r, Thinking::Dynamic);
    assert_eq!(
        b["contents"][0]["parts"][1],
        json!({ "inlineData": { "mimeType": "image/png", "data": "iVBORw0KGgo=" } })
    );
}

/// Two calls, their results in two separate user messages: one user turn.
fn tool_round() -> (Vec<Message>, CallId, CallId) {
    let (a, b) = (CallId::new(), CallId::new());
    let messages = vec![
        Message::text(MessageRole::User, "look"),
        Message {
            role: MessageRole::Assistant,
            content: vec![
                ContentBlock::ToolUse {
                    call: a,
                    name: "read".to_owned(),
                    input: json!({ "path": "a" }),
                },
                ContentBlock::ToolUse {
                    call: b,
                    name: "ls".to_owned(),
                    input: json!({}),
                },
            ],
        },
        Message {
            role: MessageRole::User,
            content: vec![ContentBlock::ToolResult {
                call: a,
                outcome: Outcome::Ok {
                    surface: None,
                    value: Some(json!("fn main() {}")),
                },
            }],
        },
        Message {
            role: MessageRole::User,
            content: vec![ContentBlock::ToolResult {
                call: b,
                outcome: Outcome::Failed {
                    code: "io".to_owned(),
                    message: "no such dir".to_owned(),
                },
            }],
        },
    ];
    (messages, a, b)
}

#[test]
fn every_result_of_a_round_goes_in_one_user_turn_named_for_its_call() {
    let (messages, _, _) = tool_round();
    let b = body(&req("gemini-2.5-flash", messages), Thinking::Dynamic);
    let contents = b["contents"].as_array().unwrap();
    assert_eq!(contents.len(), 3, "{b}");
    assert_eq!(contents[1]["role"], "model");
    assert_eq!(
        contents[1]["parts"][0],
        json!({ "functionCall": { "name": "read", "args": { "path": "a" } } }),
        "Gemini 2.x takes no ids"
    );
    let results = &contents[2];
    assert_eq!(results["role"], "user");
    let parts = results["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0]["functionResponse"]["name"], "read");
    assert!(parts[0]["functionResponse"]["response"]["output"].is_string());
    assert_eq!(parts[1]["functionResponse"]["name"], "ls");
    let error = parts[1]["functionResponse"]["response"]["error"]
        .as_str()
        .unwrap();
    assert!(error.contains("no such dir"), "{error}");
    assert!(parts[0]["functionResponse"].get("id").is_none());
}

#[test]
fn gemini_3_gets_matching_sanitised_ids_on_call_and_response() {
    let (messages, a, _) = tool_round();
    let b = body(&req("gemini-3-pro-preview", messages), Thinking::Dynamic);
    let call_id = b["contents"][1]["parts"][0]["functionCall"]["id"]
        .as_str()
        .unwrap();
    let response_id = b["contents"][2]["parts"][0]["functionResponse"]["id"]
        .as_str()
        .unwrap();
    assert_eq!(call_id, response_id);
    assert_eq!(call_id, a.to_string(), "a uuid is already a valid id");
}

/// The whole point of the memo: a response's signatures and Gemini's own call
/// ids go back on the next request, to the same model, and to no other.
#[tokio::test]
async fn signatures_and_ids_from_a_response_go_back_on_the_next_request() {
    let p = provider(Seen::new(
        RecordedTransport::ok(fixture("tool-call.sse")).with_chunk_size(11),
    ))
    .await;
    let model = "gemini-3-pro-preview";
    let got = events(&p, common::request(model)).await;

    // Rebuild the assistant turn the way the kernel does: thinking, text, calls.
    let thinking = common::thinking_of(&got);
    let mut acc = ToolCallAccumulator::new();
    let calls: Vec<_> = got
        .iter()
        .filter_map(|e| acc.feed(e).map(|r| r.expect("well-formed")))
        .collect();
    let mut content = vec![ContentBlock::Thinking { text: thinking }];
    content.extend(calls.iter().map(|c| ContentBlock::ToolUse {
        call: c.call,
        name: c.name.clone(),
        input: c.input.clone(),
    }));
    let mut messages = vec![
        Message::text(MessageRole::User, "hello"),
        Message {
            role: MessageRole::Assistant,
            content,
        },
    ];
    for c in &calls {
        messages.push(Message {
            role: MessageRole::User,
            content: vec![ContentBlock::ToolResult {
                call: c.call,
                outcome: Outcome::ok(),
            }],
        });
    }

    let next = p.body(&req(model, messages.clone())).expect("builds");
    let parts = next["contents"][1]["parts"].as_array().unwrap();
    assert_eq!(
        parts[0],
        json!({ "thought": true, "text": "Checking the tree.", "thoughtSignature": "dGhvdWdodC1zaWc=" })
    );
    assert_eq!(
        parts[1]["functionCall"]["id"], "call-a_1",
        "Gemini's id, sanitised"
    );
    assert_eq!(parts[1]["thoughtSignature"], "Y2FsbC1zaWctMQ==");
    assert!(parts[2].get("thoughtSignature").is_none());
    assert!(
        parts[2]["functionCall"]["id"]
            .as_str()
            .unwrap()
            .starts_with("read_")
    );
    // Three results, one user turn, each id matching its call.
    let results = next["contents"][2]["parts"].as_array().unwrap();
    assert_eq!(next["contents"].as_array().unwrap().len(), 3, "{next}");
    for (call, result) in parts[1..].iter().zip(results) {
        assert_eq!(call["functionCall"]["id"], result["functionResponse"]["id"]);
        assert_eq!(
            call["functionCall"]["name"],
            result["functionResponse"]["name"]
        );
    }

    // Another model is sent neither the signatures nor the thought.
    let other = p
        .body(&req("gemini-3-flash-preview", messages))
        .expect("builds");
    let parts = other["contents"][1]["parts"].as_array().unwrap();
    assert!(
        parts.iter().all(|p| p.get("thoughtSignature").is_none()),
        "{other}"
    );
    assert!(parts.iter().all(|p| p.get("thought").is_none()), "{other}");
}

#[tokio::test]
async fn a_text_signature_goes_back_on_the_text() {
    let p = provider(Seen::new(RecordedTransport::ok(fixture("thinking.sse")))).await;
    let got = events(&p, common::request("gemini-2.5-flash")).await;
    let messages = vec![
        Message::text(MessageRole::User, "hello"),
        Message {
            role: MessageRole::Assistant,
            content: vec![
                ContentBlock::Thinking {
                    text: common::thinking_of(&got),
                },
                ContentBlock::Text {
                    text: common::text_of(&got),
                },
            ],
        },
        Message::text(MessageRole::User, "another"),
    ];
    let next = p.body(&req("gemini-2.5-flash", messages)).expect("builds");
    let parts = next["contents"][1]["parts"].as_array().unwrap();
    // The thoughts carried no signature, so they stay in the transcript and
    // off the wire; the prose goes back with its own.
    assert_eq!(
        parts.as_slice(),
        [
            json!({ "text": "Old pond, a frog leaps in.", "thoughtSignature": "c2lnbmF0dXJlLXRleHQtMQ==" })
        ]
    );
}

#[tokio::test]
async fn the_model_list_is_a_signed_get_of_generating_models() {
    let seen = Seen::new(RecordedTransport::ok(fixture("models.json")).with_chunk_size(13));
    let p = provider(seen.clone()).await;
    let models = orrery_provider::Provider::models(&p)
        .await
        .expect("a list")
        .expect("gemini can list");
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(
        ids,
        ["gemini-2.5-flash", "gemini-3-pro-preview"],
        "no embedding model"
    );
    assert_eq!(models[0].label.as_deref(), Some("Gemini 2.5 Flash"));
    assert_eq!(models[0].max_output, Some(65_536), "its outputTokenLimit");

    let asked = seen.asked();
    let [("GET", r)] = asked.as_slice() else {
        panic!("{asked:?}")
    };
    assert_eq!(
        r.url,
        "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000"
    );
    assert_eq!(
        r.cred,
        Some(orrery_ext_api::CredUse::header(
            "gemini",
            "x-goog-api-key",
            None
        ))
    );
}

#[tokio::test]
async fn a_bad_key_fails_the_model_list_as_auth() {
    let p = provider(Seen::new(RecordedTransport::failing(
        400,
        Vec::new(),
        fixture("bad-key.json"),
    )))
    .await;
    let err = orrery_provider::Provider::models(&p).await.unwrap_err();
    assert!(
        matches!(err, orrery_provider::ProviderError::Auth(_)),
        "{err}"
    );
}

#[test]
fn an_old_openai_compat_base_url_still_reaches_the_native_api() {
    let p = GeminiProvider::new(
        "https://generativelanguage.googleapis.com/v1beta/openai/",
        Arc::new(RecordedTransport::ok(Vec::new())),
        Arc::new(MemoryCredStore::default()),
    );
    assert_eq!(
        p.endpoint("models/gemini-2.5-flash"),
        format!("{BASE_URL}/v1beta/models/gemini-2.5-flash:streamGenerateContent?alt=sse")
    );
}
