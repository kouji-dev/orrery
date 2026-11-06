//! Thinking, effort, betas, cache lifetime and tool ids: what the settings put
//! on the wire, and signed thinking going back the way it came.

use std::path::Path;
use std::sync::Arc;

use orrery_ext_api::def::ProviderSettings;
use orrery_ext_provider_anthropic::map::EventMapper;
use orrery_ext_provider_anthropic::reasoning::{Reasoning, ReasoningMemory};
use orrery_ext_provider_anthropic::request::{
    CacheTtl, INTERLEAVED_THINKING_BETA, Options, Thinking, betas, build_body_with,
    sanitize_tool_id,
};
use orrery_ext_provider_anthropic::sse::SseParser;
use orrery_proto::{CallId, ContentBlock, Message, MessageRole, Outcome};
use orrery_provider::{Capabilities, ModelEvent, ModelRequest, ToolDescriptor};
use serde_json::json;

fn caps() -> Capabilities {
    Capabilities {
        tools: true,
        images: true,
        cache: true,
        max_context: 200_000,
        max_output: 64_000,
    }
}

fn settings(pairs: &[(&str, &str)]) -> ProviderSettings {
    pairs.iter().map(|(k, v)| (*k, *v)).collect()
}

fn opts(pairs: &[(&str, &str)]) -> Options {
    Options::from_settings(&settings(pairs)).expect("valid settings")
}

fn tool() -> ToolDescriptor {
    ToolDescriptor {
        name: "builtin.read".to_owned(),
        description: "Read a file".to_owned(),
        input_schema: json!({ "type": "object" }),
        atomic: false,
    }
}

/// Replays a fixture through a mapper that remembers into `memory`.
fn replay(name: &str, memory: &Arc<ReasoningMemory>) -> (Vec<ModelEvent>, Vec<Reasoning>) {
    let raw = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .expect("the fixture");
    let mut parser = SseParser::new();
    let mut mapper = EventMapper::with_memory(Arc::clone(memory)).with_tool_names(["builtin.read"]);
    let mut events = Vec::new();
    for chunk in raw.chunks(13) {
        for frame in parser.push(chunk).expect("well-formed") {
            events.extend(mapper.frame(&frame).expect("maps"));
        }
    }
    (events, mapper.reasoning().to_vec())
}

#[test]
fn settings_become_thinking_effort_and_cache_lifetime() {
    assert_eq!(opts(&[]), Options::default());
    assert_eq!(
        opts(&[("thinking", "low")]).thinking,
        Thinking::Budget(1_024)
    );
    assert_eq!(
        opts(&[("thinking", "medium")]).thinking,
        Thinking::Budget(8_192)
    );
    assert_eq!(
        opts(&[("thinking", "high")]).thinking,
        Thinking::Budget(32_768)
    );
    assert_eq!(opts(&[("thinking", "off")]).thinking, Thinking::Off);
    assert_eq!(
        opts(&[("thinking", "high"), ("effort", "medium")]).thinking,
        Thinking::Adaptive("medium"),
        "effort is the adaptive form and wins"
    );
    assert_eq!(opts(&[("cache_ttl", "1h")]).cache_ttl, CacheTtl::OneHour);

    for (key, bad, named) in [
        ("thinking", "huge", "thinking"),
        ("effort", "extreme", "effort"),
        ("cache_ttl", "2h", "cacheTtl"),
    ] {
        let err = Options::from_settings(&settings(&[(key, bad)]))
            .expect_err("refused")
            .to_string();
        assert!(
            err.contains(named) && err.contains("[providers.anthropic]"),
            "{err}"
        );
    }
}

#[test]
fn a_budget_is_enabled_thinking_with_room_for_the_answer_and_no_temperature() {
    let mut req = ModelRequest::new(
        "claude-sonnet-4-5",
        Arc::from([Message::text(MessageRole::User, "hi")]),
        4_096,
    );
    req.temperature = Some(0.2);
    let body = build_body_with(&req, &caps(), &opts(&[("thinking", "medium")]), None).unwrap();
    assert_eq!(
        body["thinking"],
        json!({ "type": "enabled", "budget_tokens": 8_192 })
    );
    assert_eq!(body["max_tokens"], 4_096 + 8_192);
    assert!(body.get("temperature").is_none(), "{body}");

    // Capped by the model's output ceiling, with the budget kept below it.
    let big = build_body_with(
        &ModelRequest::new("m", req.messages.clone(), 60_000),
        &caps(),
        &opts(&[("thinking", "high")]),
        None,
    )
    .unwrap();
    assert_eq!(big["max_tokens"], 64_000);
    assert!(big["thinking"]["budget_tokens"].as_u64().unwrap() < 64_000);

    let adaptive = build_body_with(&req, &caps(), &opts(&[("effort", "high")]), None).unwrap();
    assert_eq!(adaptive["thinking"], json!({ "type": "adaptive" }));
    assert_eq!(adaptive["output_config"], json!({ "effort": "high" }));
    assert_eq!(adaptive["max_tokens"], 4_096);

    let off = build_body_with(&req, &caps(), &opts(&[]), None).unwrap();
    assert!(off.get("thinking").is_none() && off.get("output_config").is_none());
    assert!(off.get("temperature").is_some());
}

#[test]
fn betas_follow_tools_thinking_and_oauth() {
    let thinking = opts(&[("thinking", "low")]);
    assert!(betas(&Options::default(), true, false).is_empty());
    assert!(
        betas(&thinking, false, false).is_empty(),
        "no tools, no tool betas"
    );
    // Tool input streams eagerly on the tool (`eager_input_streaming`), so the
    // legacy fine-grained beta is no longer sent.
    assert_eq!(betas(&thinking, true, false), [INTERLEAVED_THINKING_BETA]);
    assert_eq!(
        betas(&opts(&[("effort", "low")]), true, true),
        ["oauth-2025-04-20", INTERLEAVED_THINKING_BETA]
    );
}

#[test]
fn an_hour_cache_says_so_on_the_breakpoint() {
    let mut req = ModelRequest::new(
        "m",
        Arc::from([
            Message::text(MessageRole::User, "one"),
            Message::text(MessageRole::Assistant, "two"),
        ]),
        1_024,
    );
    req.cache_breakpoint = Some(0);
    let body = build_body_with(&req, &caps(), &opts(&[("cache_ttl", "1h")]), None).unwrap();
    assert_eq!(
        body["messages"][0]["content"][0]["cache_control"],
        json!({ "type": "ephemeral", "ttl": "1h" })
    );
    let body = build_body_with(&req, &caps(), &opts(&[]), None).unwrap();
    assert_eq!(
        body["messages"][0]["content"][0]["cache_control"],
        json!({ "type": "ephemeral" })
    );
}

#[test]
fn tool_ids_are_sanitised_to_the_accepted_alphabet_and_length() {
    assert_eq!(sanitize_tool_id("call.1:a/b"), "call_1_a_b");
    assert_eq!(sanitize_tool_id(&"x".repeat(100)).len(), 64);
    let id = CallId::new().to_string();
    assert_eq!(sanitize_tool_id(&id), id, "our own ids pass unchanged");
}

#[test]
fn signatures_and_redacted_blocks_are_kept_and_sent_back() {
    let memory = Arc::new(ReasoningMemory::new());
    let (events, reasoning) = replay("thinking-redacted.sse", &memory);

    assert_eq!(
        reasoning,
        [
            Reasoning::Redacted {
                data: "EmwKAhgBEgy3va3pzix/LafPsn4aDFIT".into()
            },
            Reasoning::Thinking {
                text: "The lockfile decides the version.".into(),
                signature: "EqQBCgIYAhIM1gbcDa9GJwZA".into(),
            },
        ]
    );
    let thinking: String = events
        .iter()
        .filter_map(|e| match e {
            ModelEvent::ThinkingDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(thinking, "The lockfile decides the version.");
    let call = events
        .iter()
        .find_map(|e| match e {
            ModelEvent::ToolUseStart { call, .. } => Some(*call),
            _ => None,
        })
        .expect("a tool call");

    // The assistant turn as the kernel records it: thinking text, text, call.
    let assistant = Message {
        role: MessageRole::Assistant,
        content: vec![
            ContentBlock::Thinking {
                text: thinking.clone(),
            },
            ContentBlock::Text {
                text: "Reading Cargo.lock.".into(),
            },
            ContentBlock::ToolUse {
                call,
                name: "builtin.read".into(),
                input: json!({ "path": "Cargo.lock" }),
            },
        ],
    };
    let result = Message {
        role: MessageRole::User,
        content: vec![ContentBlock::ToolResult {
            call,
            outcome: Outcome::Ok {
                value: Some(json!("[[package]]")),
                surface: None,
            },
        }],
    };
    let mut req = ModelRequest::new(
        "claude-sonnet-4-5",
        Arc::from([
            Message::text(MessageRole::User, "which version?"),
            assistant,
            result,
        ]),
        4_096,
    );
    req.tools = Arc::from([tool()]);

    let on = build_body_with(&req, &caps(), &opts(&[("thinking", "low")]), Some(&memory)).unwrap();
    let content = on["messages"][1]["content"].as_array().expect("blocks");
    assert_eq!(
        content[0],
        json!({ "type": "redacted_thinking", "data": "EmwKAhgBEgy3va3pzix/LafPsn4aDFIT" })
    );
    assert_eq!(
        content[1],
        json!({
            "type": "thinking",
            "thinking": "The lockfile decides the version.",
            "signature": "EqQBCgIYAhIM1gbcDa9GJwZA",
        })
    );
    assert_eq!(content[2]["type"], "text");
    assert_eq!(content[3]["type"], "tool_use");
    assert_eq!(
        content.len(),
        4,
        "the unsigned transcript copy stays off the wire"
    );
    assert_eq!(
        on["messages"][2]["content"][0]["tool_use_id"],
        content[3]["id"]
    );

    // Thinking off: nothing signed is sent, and the unsigned copy never is.
    let off = build_body_with(&req, &caps(), &opts(&[]), Some(&memory)).unwrap();
    let content = off["messages"][1]["content"].as_array().expect("blocks");
    assert!(
        content
            .iter()
            .all(|b| b["type"] != "thinking" && b["type"] != "redacted_thinking"),
        "{off}"
    );
}

/// A request's `effort` (an agent definition's) picks the level the settings'
/// form takes: a budget, or the adaptive effort.
#[test]
fn request_effort_overrides_the_settings_level() {
    assert_eq!(
        opts(&[]).with_effort(Some("medium")).thinking,
        Thinking::Budget(8_192)
    );
    assert_eq!(
        opts(&[("effort", "high")])
            .with_effort(Some("low"))
            .thinking,
        Thinking::Adaptive("low")
    );
    assert_eq!(
        opts(&[("thinking", "low")])
            .with_effort(Some("bogus"))
            .thinking,
        Thinking::Budget(1_024)
    );
    assert_eq!(opts(&[]).with_effort(None).thinking, Thinking::Off);
}

/// A process extension builds a provider for each stream. The signed reasoning
/// of a tool loop must reach the next one, or it is never sent back.
#[tokio::test]
async fn reasoning_outlives_the_provider_a_stream_was_built_for() {
    use futures_util::StreamExt;
    use orrery_ext_api::def::ProviderCtx;
    use orrery_ext_provider_anthropic::auth::{CredStore, MemoryCredStore};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_util::sync::CancellationToken;

    async fn read_request(sock: &mut tokio::net::TcpStream) -> String {
        let mut buf = Vec::new();
        let mut byte = [0u8; 1];
        while !buf.ends_with(b"\r\n\r\n") {
            sock.read_exact(&mut byte).await.expect("a head");
            buf.push(byte[0]);
        }
        let head = String::from_utf8_lossy(&buf).to_lowercase();
        let length: usize = head
            .lines()
            .find_map(|l| l.strip_prefix("content-length: "))
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);
        let mut body = vec![0; length];
        sock.read_exact(&mut body).await.expect("a body");
        String::from_utf8_lossy(&body).into_owned()
    }

    let sse = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/thinking-redacted.sse"),
    )
    .expect("the fixture");
    let reply = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{sse}",
        sse.len()
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    let server = tokio::spawn(async move {
        let mut bodies = Vec::new();
        for _ in 0..2 {
            let (mut sock, _) = listener.accept().await.expect("accept");
            bodies.push(read_request(&mut sock).await);
            sock.write_all(reply.as_bytes()).await.expect("reply");
        }
        bodies
    });

    let store: Arc<dyn CredStore> = Arc::new(MemoryCredStore::default());
    store.put("anthropic", "sk-key").await.expect("stored");
    let ctx = ProviderCtx::new(store);
    let def = orrery_ext_provider_anthropic::bundle::def();
    assert!(
        def.capabilities.expect("declared").cache,
        "the host must know it caches"
    );
    let settings = ProviderSettings::new()
        .with("base_url", url.as_str())
        .with("reasoning", "low");

    let first = (def.build)(&settings, &ctx).expect("builds");
    let request =
        |messages: Vec<Message>| ModelRequest::new("claude-sonnet-4-5", Arc::from(messages), 256);
    let user = Message::text(MessageRole::User, "which version?");
    let mut stream = first.stream(request(vec![user.clone()]), CancellationToken::new());
    let mut call = None;
    while let Some(event) = stream.next().await {
        if let Ok(ModelEvent::ToolUseStart { call: id, .. }) = event {
            call = call.or(Some(id));
        }
    }
    drop(stream);
    let call = call.expect("a tool call");

    let second = (def.build)(&settings, &ctx).expect("builds");
    let assistant = Message {
        role: MessageRole::Assistant,
        content: vec![ContentBlock::ToolUse {
            call,
            name: "builtin.read".into(),
            input: json!({ "path": "Cargo.lock" }),
        }],
    };
    let result = Message {
        role: MessageRole::User,
        content: vec![ContentBlock::ToolResult {
            call,
            outcome: Outcome::Ok {
                value: Some(json!("[[package]]")),
                surface: None,
            },
        }],
    };
    let mut stream = second.stream(
        request(vec![user, assistant, result]),
        CancellationToken::new(),
    );
    while stream.next().await.is_some() {}
    let bodies = server.await.expect("the server");
    assert!(
        bodies[1].contains("redacted_thinking"),
        "the signed block came back: {}",
        bodies[1]
    );
}
