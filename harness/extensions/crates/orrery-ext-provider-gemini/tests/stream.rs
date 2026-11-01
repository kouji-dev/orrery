//! The whole provider, driven end to end over committed `.sse` files through a
//! recording transport, in small slices so frames split across chunks are the
//! default. No socket is opened.

mod common;

use std::sync::Arc;

use common::{KEY, Seen, drain, events, fixture, provider, request, text_of, thinking_of};
use orrery_openai_wire::transport::RecordedTransport;
use orrery_proto::Usage;
use orrery_provider::{ModelEvent, Provider, ProviderError, StopReason, ToolCallAccumulator};

fn replay(name: &str) -> Arc<Seen> {
    Seen::new(RecordedTransport::ok(fixture(name)).with_chunk_size(7))
}

#[tokio::test]
async fn a_text_turn_is_posted_natively_and_maps() {
    let seen = replay("text-turn.sse");
    let p = provider(seen.clone()).await;
    let events = events(&p, request("gemini-2.0-flash")).await;

    assert!(
        matches!(&events[0], ModelEvent::Started { id } if id == "resp-text-1"),
        "{:?}",
        events[0]
    );
    assert_eq!(text_of(&events), "Hello, world");
    // Usage repeats on every chunk, cumulatively: it is emitted once, the last.
    let usages: Vec<&Usage> = events
        .iter()
        .filter_map(|e| match e {
            ModelEvent::Usage { usage } => Some(usage),
            _ => None,
        })
        .collect();
    assert_eq!(usages.len(), 1, "{events:?}");
    assert_eq!(usages[0].input_tokens, 12);
    assert_eq!(usages[0].output_tokens, 4);
    assert_eq!(
        events.last(),
        Some(&ModelEvent::Done {
            stop: StopReason::EndTurn
        })
    );

    let asked = seen.asked();
    let [("POST", req)] = asked.as_slice() else {
        panic!("one POST: {asked:?}")
    };
    assert_eq!(
        req.url,
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.0-flash:streamGenerateContent?alt=sse"
    );
    assert_eq!(
        req.cred,
        Some(orrery_ext_api::CredUse::header(
            "gemini",
            "x-goog-api-key",
            None
        )),
        "the key is named for x-goog-api-key, never carried"
    );
    assert!(
        !format!("{req:?}").contains(KEY),
        "the key reached the request"
    );
    assert!(
        !req.headers.iter().any(|(k, _)| k == "authorization"),
        "never a bearer"
    );
}

#[tokio::test]
async fn thoughts_stream_as_thinking_and_usage_counts_cache_and_thoughts() {
    let p = provider(replay("thinking.sse")).await;
    let events = events(&p, request("gemini-2.5-flash")).await;
    assert_eq!(
        thinking_of(&events),
        "**Weighing it.** The user wants a haiku."
    );
    assert_eq!(text_of(&events), "Old pond, a frog leaps in.");
    let usage = events
        .iter()
        .find_map(|e| match e {
            ModelEvent::Usage { usage } => Some(*usage),
            _ => None,
        })
        .expect("usage");
    // `promptTokenCount` includes the cached tokens, as `Usage` counts them;
    // the thoughts are billed as output.
    assert_eq!(usage.input_tokens, 40);
    assert_eq!(usage.cache_hits, 32);
    assert_eq!(usage.output_tokens, 8 + 30);

    // The signature on the last text part is remembered for the whole prose of
    // the pass, for this model only.
    assert_eq!(
        p.memo()
            .text_signature(false, "Old pond, a frog leaps in.", "gemini-2.5-flash")
            .as_deref(),
        Some("c2lnbmF0dXJlLXRleHQtMQ==")
    );
    assert_eq!(
        p.memo()
            .text_signature(false, "Old pond, a frog leaps in.", "gemini-2.5-pro"),
        None
    );
}

#[tokio::test]
async fn function_calls_arrive_whole_with_ids_made_unique() {
    let p = provider(replay("tool-call.sse")).await;
    let events = events(&p, request("gemini-3-pro-preview")).await;

    let mut acc = ToolCallAccumulator::new();
    let calls: Vec<_> = events
        .iter()
        .filter_map(|e| acc.feed(e).map(|r| r.expect("well-formed")))
        .collect();
    let names: Vec<&str> = calls.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["read", "read", "ls"]);
    assert_eq!(calls[0].input["path"], "src/lib.rs");
    assert_eq!(calls[2].input, serde_json::json!({}));

    // Gemini's id is kept; a duplicate and a missing one get `name_<n>`.
    let ids: Vec<String> = calls
        .iter()
        .map(|c| {
            p.memo()
                .call(c.call)
                .and_then(|m| m.wire_id)
                .expect("an id")
        })
        .collect();
    assert_eq!(ids[0], "call-a:1");
    assert!(ids[1].starts_with("read_") && ids[1] != ids[0], "{ids:?}");
    assert!(ids[2].starts_with("ls_"), "{ids:?}");
    // The signature is the first call's, and only the first call's.
    assert_eq!(
        p.memo()
            .call(calls[0].call)
            .and_then(|m| m.signature)
            .as_deref(),
        Some("Y2FsbC1zaWctMQ==")
    );
    assert_eq!(p.memo().call(calls[1].call).and_then(|m| m.signature), None);

    // STOP after a call is a tool round, and `Done` comes after the usage.
    let tail: Vec<&ModelEvent> = events.iter().rev().take(2).collect();
    assert_eq!(
        tail[0],
        &ModelEvent::Done {
            stop: StopReason::ToolUse
        }
    );
    assert!(
        matches!(tail[1], ModelEvent::Usage { usage } if usage.output_tokens == 95),
        "{tail:?}"
    );
}

#[tokio::test]
async fn max_tokens_is_said_as_a_truncation() {
    let p = provider(replay("max-tokens.sse")).await;
    let events = events(&p, request("gemini-2.5-flash")).await;
    assert_eq!(
        events.last(),
        Some(&ModelEvent::Done {
            stop: StopReason::MaxTokens
        })
    );
}

#[tokio::test]
async fn a_failure_mid_stream_is_classified_and_ends_it() {
    let p = provider(replay("midstream-error.sse")).await;
    let out = drain(&p, request("gemini-2.5-flash")).await;
    assert!(
        matches!(
            out.last(),
            Some(Err(ProviderError::ServerError { status: 503 }))
        ),
        "{out:?}"
    );
    assert!(
        !out.iter().any(|e| matches!(e, Ok(ModelEvent::Done { .. }))),
        "a broken stream never says it finished"
    );
}

#[tokio::test]
async fn a_stream_cut_before_its_finish_reason_is_an_error() {
    let p = provider(replay("no-finish.sse")).await;
    let out = drain(&p, request("gemini-2.5-flash")).await;
    let Some(Err(ProviderError::BadRequest(said))) = out.last() else {
        panic!("{out:?}")
    };
    assert!(said.contains("without a finish reason"), "{said}");
}

#[tokio::test]
async fn a_bad_key_is_an_auth_failure_that_says_where_to_fix_it() {
    let p = provider(Seen::new(RecordedTransport::failing(
        400,
        Vec::new(),
        fixture("bad-key.json"),
    )))
    .await;
    let out = drain(&p, request("gemini-2.5-flash")).await;
    let [Err(ProviderError::Auth(said))] = out.as_slice() else {
        panic!("{out:?}")
    };
    assert!(said.contains("API key not valid"), "{said}");
    assert!(said.contains("/providers gemini"), "{said}");
}

#[tokio::test]
async fn a_429_waits_for_the_retry_delay_google_gave() {
    let p = provider(Seen::new(RecordedTransport::failing(
        429,
        Vec::new(),
        fixture("rate-limited.json"),
    )))
    .await;
    let out = drain(&p, request("gemini-2.5-flash")).await;
    assert!(
        matches!(
            out.as_slice(),
            [Err(ProviderError::RateLimited {
                retry_after_ms: Some(13_000)
            })]
        ),
        "{out:?}"
    );

    // A `Retry-After` header wins over the body.
    let p = provider(Seen::new(RecordedTransport::failing(
        429,
        vec![("retry-after".to_owned(), "2".to_owned())],
        fixture("rate-limited.json"),
    )))
    .await;
    let out = drain(&p, request("gemini-2.5-flash")).await;
    assert!(
        matches!(
            out.as_slice(),
            [Err(ProviderError::RateLimited {
                retry_after_ms: Some(2_000)
            })]
        ),
        "{out:?}"
    );
}

#[tokio::test]
async fn an_overflow_is_context_too_long_with_its_numbers() {
    let p = provider(Seen::new(RecordedTransport::failing(
        400,
        Vec::new(),
        fixture("too-long.json"),
    )))
    .await;
    let out = drain(&p, request("gemini-2.5-flash")).await;
    assert!(
        matches!(
            out.as_slice(),
            [Err(ProviderError::ContextTooLong {
                tokens: 1_200_000,
                max: 1_048_576
            })]
        ),
        "{out:?}"
    );
}

#[test]
fn statuses_classify_like_every_other_provider() {
    use orrery_ext_provider_gemini::classify;
    assert!(matches!(classify(401, None, ""), ProviderError::Auth(_)));
    assert!(matches!(classify(403, None, "{}"), ProviderError::Auth(_)));
    assert!(matches!(
        classify(404, None, r#"{"error":{"code":404,"message":"models/nope is not found"}}"#),
        ProviderError::NoSuchModel(m) if m.contains("nope")
    ));
    assert!(matches!(
        classify(500, None, ""),
        ProviderError::ServerError { status: 500 }
    ));
    assert!(matches!(
        classify(503, None, ""),
        ProviderError::ServerError { status: 503 }
    ));
    assert!(matches!(
        classify(400, None, r#"{"error":{"message":"Invalid JSON payload"}}"#),
        ProviderError::BadRequest(m) if m == "Invalid JSON payload"
    ));
    // Decision 0029 §1: a quota is a rate limit whatever status carried it
    // — a mid-stream error chunk may say only `RESOURCE_EXHAUSTED`.
    assert!(matches!(
        classify(
            500,
            None,
            r#"{"error":{"message":"Quota exceeded","status":"RESOURCE_EXHAUSTED","details":[{"retryDelay":"40s"}]}}"#
        ),
        ProviderError::RateLimited {
            retry_after_ms: Some(40_000)
        }
    ));
}

#[tokio::test]
async fn no_key_is_said_before_anything_is_sent() {
    use orrery_ext_api::MemoryCredStore;
    use orrery_ext_provider_gemini::{BASE_URL, GeminiProvider};

    let seen = replay("text-turn.sse");
    let p = GeminiProvider::new(BASE_URL, seen.clone(), Arc::new(MemoryCredStore::default()));
    let out = drain(&p, request("gemini-2.5-flash")).await;
    let [Err(ProviderError::Auth(said))] = out.as_slice() else {
        panic!("{out:?}")
    };
    assert!(said.contains("/providers gemini"), "{said}");
    assert!(
        seen.asked().is_empty(),
        "nothing unsigned leaves the process"
    );
    assert!(matches!(
        p.auth().state().await.unwrap(),
        orrery_provider::AuthState::NeedsLogin { .. }
    ));
}

/// A server that sends one chunk and then never another byte.
struct Stalls;

impl orrery_openai_wire::transport::ChatTransport for Stalls {
    fn send(
        &self,
        _req: orrery_openai_wire::transport::HttpRequest,
        _cancel: tokio_util::sync::CancellationToken,
    ) -> futures_core::stream::BoxStream<
        'static,
        Result<orrery_openai_wire::transport::HttpEvent, ProviderError>,
    > {
        use futures_util::StreamExt;
        use orrery_openai_wire::transport::HttpEvent;
        let first = fixture("text-turn.sse")
            .split(|b| *b == b'\n')
            .next()
            .expect("a first line")
            .to_vec();
        let mut chunk = first;
        chunk.extend_from_slice(b"\n\n");
        Box::pin(
            futures_util::stream::iter(vec![
                Ok(HttpEvent::Head {
                    status: 200,
                    headers: Vec::new(),
                }),
                Ok(HttpEvent::Chunk(chunk)),
            ])
            .chain(futures_util::stream::pending()),
        )
    }
}

#[tokio::test]
async fn cancelling_ends_a_stalled_stream_without_a_finished_turn() {
    use futures_util::StreamExt;
    use tokio_util::sync::CancellationToken;

    let p = provider(Arc::new(Stalls)).await;
    let cancel = CancellationToken::new();
    let mut stream = p.stream(request("gemini-2.5-flash"), cancel.clone());
    let first = stream.next().await;
    assert!(
        matches!(first, Some(Ok(ModelEvent::Started { .. }))),
        "{first:?}"
    );
    cancel.cancel();
    let rest = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        stream.collect::<Vec<_>>(),
    )
    .await
    .expect("cancelling ends the stream rather than hanging it");
    assert!(
        !rest
            .iter()
            .any(|e| matches!(e, Ok(ModelEvent::Done { .. }))),
        "{rest:?}"
    );
}
