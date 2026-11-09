//! Plan 05, Task 6: the kernel retries, charged and audited. Providers never
//! sleep.

mod common;

use std::sync::Arc;

use common::{Passes, Rig, TestHost, fixture, registry, write_stream};
use orrery_audit::AuditEvent;
use orrery_kernel::{Kernel, KernelConfig, RetryPolicy, TurnInput, TurnOutcome};
use orrery_proto::UserInput;
use tokio_util::sync::CancellationToken;

/// A stream that fails with a 429 and says how long to wait.
const RATE_LIMITED: &[&str] = &[
    r#"{"t":"started","id":"msg_429"}"#,
    r#"{"error":{"code":"rate_limited","retry_after_ms":10}}"#,
];

/// A stream that fails terminally.
const UNAUTHORISED: &[&str] = &[r#"{"error":{"code":"auth","message":"the key was rejected"}}"#];

fn kernel(
    rig: &Rig,
    provider: Arc<dyn orrery_provider::Provider>,
    retry: RetryPolicy,
    audit: orrery_audit::Audit,
) -> Kernel {
    Kernel::new(
        rig.store.clone(),
        provider,
        Arc::new(registry(TestHost::echoing())),
        KernelConfig {
            retry,
            ..KernelConfig::default()
        },
    )
    .with_audit(audit)
}

async fn run(rig: &Rig, kernel: &Kernel) -> TurnOutcome {
    kernel
        .run_turn(
            rig.lease().await,
            TurnInput::new(rig.session, UserInput::text("go"), rig.scope()),
            CancellationToken::new(),
        )
        .await
        .expect("the harness carried the turn")
}

fn attempts(audit: &Arc<orrery_audit::MemorySink>) -> Vec<String> {
    audit
        .records()
        .into_iter()
        .filter_map(|r| match r.event {
            AuditEvent::Content { action, content } if action == "provider.attempt" => {
                Some(content.scope)
            }
            _ => None,
        })
        .collect()
}

/// Two rate limits, then a success: three attempts, all audited, and the
/// backoff counted against the turn's wall clock rather than paused outside it.
#[tokio::test]
async fn retryable_is_retried_and_charged() {
    let rig = Rig::open().await;
    let dir = tempfile::tempdir().unwrap();
    let audit = orrery_audit::memory();

    let provider = Passes::of(vec![
        write_stream(dir.path(), "a.jsonl", RATE_LIMITED),
        write_stream(dir.path(), "b.jsonl", RATE_LIMITED),
        fixture("text-turn.jsonl"),
    ]);
    let kernel = kernel(
        &rig,
        provider.clone(),
        RetryPolicy {
            max_attempts: 3,
            base_ms: 5,
            max_ms: 20,
            jitter: false,
        },
        audit.clone(),
    );

    let started = std::time::Instant::now();
    let outcome = run(&rig, &kernel).await;
    let elapsed = started.elapsed();

    assert!(
        matches!(outcome, TurnOutcome::Completed { .. }),
        "the third attempt succeeded: {outcome:?}"
    );
    assert_eq!(provider.served(), 3, "three attempts, one pass");
    assert_eq!(
        attempts(&audit),
        vec!["rate_limited", "rate_limited"],
        "every failed attempt is in the audit, with its code"
    );
    assert!(
        elapsed >= std::time::Duration::from_millis(20),
        "the provider asked for 10ms twice and the kernel waited: {elapsed:?}"
    );
}

/// A terminal failure is not retried: one attempt, and the turn reports it.
#[tokio::test]
async fn terminal_is_not_retried() {
    let rig = Rig::open().await;
    let dir = tempfile::tempdir().unwrap();
    let audit = orrery_audit::memory();

    let provider = Passes::repeating(write_stream(dir.path(), "auth.jsonl", UNAUTHORISED));
    let kernel = kernel(
        &rig,
        provider.clone(),
        RetryPolicy::default(),
        audit.clone(),
    );

    match run(&rig, &kernel).await {
        TurnOutcome::Failed { code, message, .. } => {
            assert_eq!(code, "auth");
            assert!(message.contains("1 attempt"), "{message}");
        }
        other => panic!("an auth failure is terminal: {other:?}"),
    }
    assert_eq!(provider.served(), 1, "retrying would send the same bytes");
}

/// Past the cap, the turn ends with a typed outcome rather than an error.
#[tokio::test]
async fn exhaustion_is_an_outcome() {
    let rig = Rig::open().await;
    let dir = tempfile::tempdir().unwrap();
    let audit = orrery_audit::memory();

    let provider = Passes::repeating(write_stream(dir.path(), "429.jsonl", RATE_LIMITED));
    let kernel = kernel(
        &rig,
        provider.clone(),
        RetryPolicy {
            max_attempts: 2,
            base_ms: 1,
            max_ms: 2,
            jitter: false,
        },
        audit.clone(),
    );

    // The assertion is the type: `run_turn` returned `Ok`, so exhaustion came
    // back as a value. A `?` here would have propagated an error instead.
    let outcome = run(&rig, &kernel).await;
    match outcome {
        TurnOutcome::Failed { code, message, .. } => {
            assert_eq!(code, "rate_limited");
            // Decision 0029 §1: the stop names the provider, the retries and
            // the wait.
            assert_eq!(
                message,
                "rate-limited by fixture · retried 1× · try again in 1s"
            );
        }
        other => panic!("exhaustion is an outcome: {other:?}"),
    }
    assert_eq!(provider.served(), 2);
    assert!(
        audit.records().iter().any(|r| matches!(
            &r.event,
            AuditEvent::Content { action, .. } if action == "provider.failed"
        )),
        "and the giving-up is in the audit too"
    );
}

/// Decision 0029 §1: a quota that resets far off (the provider says an hour)
/// is not sat out inside the turn: one attempt, then a stop that says when.
#[tokio::test]
async fn a_long_retry_after_stops_at_once_saying_when() {
    let rig = Rig::open().await;
    let dir = tempfile::tempdir().unwrap();
    let audit = orrery_audit::memory();
    let quota: &[&str] = &[
        r#"{"t":"started","id":"msg_quota"}"#,
        r#"{"error":{"code":"rate_limited","retry_after_ms":3600000}}"#,
    ];
    let provider = Passes::repeating(write_stream(dir.path(), "quota.jsonl", quota));
    let kernel = kernel(&rig, provider.clone(), RetryPolicy::default(), audit);

    let started = std::time::Instant::now();
    match run(&rig, &kernel).await {
        TurnOutcome::Failed { code, message, .. } => {
            assert_eq!(code, "rate_limited");
            assert_eq!(
                message,
                "rate-limited by fixture · retried 0× · try again in 60m"
            );
        }
        other => panic!("a provider limit ends the run as a value: {other:?}"),
    }
    assert_eq!(provider.served(), 1, "an hour is not waited out");
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

fn quick() -> RetryPolicy {
    RetryPolicy {
        max_attempts: 2,
        base_ms: 5,
        max_ms: 20,
        jitter: false,
    }
}

/// A stream that closes without a stop reason was cut: it is retried, and a
/// second cut answer fails the turn rather than passing for a finished one.
#[tokio::test]
async fn a_stream_cut_mid_answer_is_retried_then_fails() {
    let rig = Rig::open().await;
    let dir = tempfile::tempdir().unwrap();
    let cut = &[
        r#"{"t":"started","id":"m"}"#,
        r#"{"t":"text-delta","text":"Half an ans"}"#,
    ];
    let provider = Passes::of(vec![
        write_stream(dir.path(), "a.jsonl", cut),
        fixture("text-turn.jsonl"),
    ]);
    let outcome = run(
        &rig,
        &kernel(&rig, provider.clone(), quick(), orrery_audit::memory()),
    )
    .await;
    assert!(
        matches!(outcome, TurnOutcome::Completed { .. }),
        "{outcome:?}"
    );
    assert_eq!(provider.served(), 2, "the cut attempt was retried");

    let rig = Rig::open().await;
    let provider = Passes::repeating(write_stream(dir.path(), "b.jsonl", cut));
    let outcome = run(
        &rig,
        &kernel(&rig, provider, quick(), orrery_audit::memory()),
    )
    .await;
    assert!(
        matches!(&outcome, TurnOutcome::Failed { code, .. } if code == "connection"),
        "{outcome:?}"
    );
}

/// The output limit or a refusal ends the turn as failed, with what to do.
#[tokio::test]
async fn max_tokens_and_refusal_are_not_completed() {
    let dir = tempfile::tempdir().unwrap();
    for (stop, code) in [("max-tokens", "max-tokens"), ("refusal", "refusal")] {
        let rig = Rig::open().await;
        let done = format!(r#"{{"t":"done","stop":"{stop}"}}"#);
        let provider = Passes::repeating(write_stream(
            dir.path(),
            &format!("{stop}.jsonl"),
            &[
                r#"{"t":"started","id":"m"}"#,
                r#"{"t":"text-delta","text":"Some"}"#,
                &done,
            ],
        ));
        let outcome = run(
            &rig,
            &kernel(&rig, provider, quick(), orrery_audit::memory()),
        )
        .await;
        assert!(
            matches!(&outcome, TurnOutcome::Failed { code: c, .. } if c == code),
            "{stop}: {outcome:?}"
        );
    }
}

/// A call whose arguments were cut off gets a failed result and the model is
/// asked again; it never silently disappears.
#[tokio::test]
async fn a_broken_call_is_answered_and_the_model_goes_again() {
    let rig = Rig::open().await;
    let dir = tempfile::tempdir().unwrap();
    let provider = Passes::of(vec![
        write_stream(
            dir.path(),
            "broken.jsonl",
            &[
                r#"{"t":"started","id":"m"}"#,
                r#"{"t":"tool-use-start","call":"0192f3a0-0000-7000-8000-000000000001","name":"builtin.write"}"#,
                r#"{"t":"tool-use-delta","call":"0192f3a0-0000-7000-8000-000000000001","json_fragment":"{\"path\":\"a.md\",\"cont"}"#,
                r#"{"t":"tool-use-end","call":"0192f3a0-0000-7000-8000-000000000001"}"#,
                r#"{"t":"done","stop":"max-tokens"}"#,
            ],
        ),
        fixture("text-turn.jsonl"),
    ]);
    let outcome = run(
        &rig,
        &kernel(&rig, provider.clone(), quick(), orrery_audit::memory()),
    )
    .await;
    assert!(
        matches!(outcome, TurnOutcome::Completed { .. }),
        "{outcome:?}"
    );
    assert_eq!(provider.served(), 2, "the model was asked again");
    let rows = rig.rows().await;
    match common::first_outcome(&rows).expect("the broken call has a result") {
        orrery_proto::Outcome::Failed { code, .. } => assert_eq!(code, "bad-arguments"),
        other => panic!("{other:?}"),
    }
}

/// "Prompt is too long" recalibrates the window and the pass goes again once;
/// a second one in the same turn fails it.
#[tokio::test]
async fn a_context_overflow_is_tried_again_once() {
    let dir = tempfile::tempdir().unwrap();
    let overflow = &[r#"{"error":{"code":"context_too_long","tokens":300000,"max":200000}}"#];
    let rig = Rig::open().await;
    let provider = Passes::of(vec![
        write_stream(dir.path(), "over.jsonl", overflow),
        fixture("text-turn.jsonl"),
    ]);
    let outcome = run(
        &rig,
        &kernel(&rig, provider, quick(), orrery_audit::memory()),
    )
    .await;
    assert!(
        matches!(outcome, TurnOutcome::Completed { .. }),
        "{outcome:?}"
    );

    let rig = Rig::open().await;
    let provider = Passes::repeating(write_stream(dir.path(), "over2.jsonl", overflow));
    let outcome = run(
        &rig,
        &kernel(&rig, provider, quick(), orrery_audit::memory()),
    )
    .await;
    assert!(matches!(outcome, TurnOutcome::Failed { .. }), "{outcome:?}");
}

/// An attempt that reported usage and then broke is charged as well as the
/// retry that worked: the provider billed both.
#[tokio::test]
async fn a_failed_attempts_usage_is_charged() {
    let rig = Rig::open().await;
    let dir = tempfile::tempdir().unwrap();
    let broke = &[
        r#"{"t":"started","id":"m"}"#,
        r#"{"t":"usage","usage":{"input_tokens":1000,"output_tokens":7,"cache_hits":0}}"#,
        r#"{"error":{"code":"rate_limited","retry_after_ms":5}}"#,
    ];
    let provider = Passes::of(vec![
        write_stream(dir.path(), "broke.jsonl", broke),
        fixture("text-turn.jsonl"),
    ]);
    let outcome = run(
        &rig,
        &kernel(&rig, provider, quick(), orrery_audit::memory()),
    )
    .await;
    let TurnOutcome::Completed { usage, .. } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(usage.input_tokens >= 1000, "{usage:?}");
}
