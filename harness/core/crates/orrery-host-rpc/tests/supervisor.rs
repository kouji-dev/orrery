//! The supervisor (decision 0066 §2), driven over an in-memory connection:
//! no process, no node. The guest is a hand-written loop so a test can make
//! it crash, hang or stop answering pings.
//!
//! shortcut: real time with millisecond knobs, not `tokio::time::pause` —
//! that needs tokio's `test-util` feature, which this crate's dev-deps do not
//! enable; switch when they do.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use orrery_host::LifeEvent;
use orrery_host_rpc::supervisor::{Activity, CallError, Running, Start, StartFailed};
use orrery_host_rpc::{Supervisor, SupervisorConfig, SupervisorState};
use orrery_jsonrpc::framing::{read_frame, write_frame};
use orrery_jsonrpc::{Framing, NoHandler, Peer, RpcError};
use orrery_proto::{ExtId, LoadStage};
use serde_json::{Value, json};
use tokio::io::{BufReader, DuplexStream};
use tokio_util::sync::CancellationToken;

/// What the fake guest does.
#[derive(Default)]
struct Script {
    /// Leave `$/ping` unanswered.
    hung: AtomicBool,
    /// Never finish starting.
    never_starts: AtomicBool,
    /// How many times it was started.
    starts: AtomicUsize,
}

/// The guest: answers `ext/load` and `$/ping`; `call` with tool `crash` hangs
/// up, `hang` never answers, anything else echoes.
async fn serve(stream: DuplexStream, script: Arc<Script>) {
    let (reader, mut writer) = tokio::io::split(stream);
    let mut reader = BufReader::new(reader);
    while let Ok(Some(body)) = read_frame(&mut reader, Framing::ContentLength).await {
        let msg: Value = serde_json::from_slice(&body).unwrap_or_default();
        let Some(id) = msg.get("id").cloned() else {
            continue;
        };
        let method = msg["method"].as_str().unwrap_or_default();
        let tool = msg["params"]["tool"].as_str().unwrap_or_default();
        let result = match (method, tool) {
            ("$/ping", _) if script.hung.load(Ordering::SeqCst) => continue,
            ("call", "crash") => return,
            ("call", "hang") => continue,
            ("call", _) => json!({ "echo": msg["params"] }),
            _ => json!({}),
        };
        let frame = json!({ "jsonrpc": "2.0", "id": id, "result": result });
        if write_frame(
            &mut writer,
            Framing::ContentLength,
            frame.to_string().as_bytes(),
        )
        .await
        .is_err()
        {
            return;
        }
    }
}

fn starter(script: Arc<Script>) -> Start {
    Arc::new(move |activity: Arc<Activity>| {
        let script = script.clone();
        Box::pin(async move {
            script.starts.fetch_add(1, Ordering::SeqCst);
            if script.never_starts.load(Ordering::SeqCst) {
                std::future::pending::<()>().await;
            }
            let (host, guest) = tokio::io::duplex(64 * 1024);
            tokio::spawn(serve(guest, script));
            let (reader, writer) = tokio::io::split(host);
            let peer = Peer::spawn(
                reader,
                writer,
                Framing::ContentLength,
                activity.wrap(Arc::new(NoHandler)),
            );
            let load = peer
                .call("ext/load", json!({}), &CancellationToken::new())
                .await
                .map_err(|e| StartFailed {
                    stage: LoadStage::Activate,
                    message: e.to_string(),
                })?;
            Ok(Running {
                conn: Arc::new(peer),
                guest: None,
                load,
                holds: None,
                ended: None,
            })
        })
    })
}

/// Fast knobs; heartbeat and idle off unless a test turns them on.
fn quick() -> SupervisorConfig {
    SupervisorConfig {
        idle_after: None,
        start_timeout: Duration::from_secs(5),
        heartbeat: Duration::from_secs(3600),
        missed_beats: 2,
        crash_limit: 3,
        crash_window: Duration::from_secs(60),
        backoff_first: Duration::from_millis(10),
        backoff_cap: Duration::from_millis(50),
        lazy: true,
    }
}

fn ext() -> ExtId {
    "fake".parse().unwrap()
}

fn supervise(config: SupervisorConfig) -> (Supervisor, Arc<Script>) {
    let script = Arc::new(Script::default());
    (
        Supervisor::spawn(ext(), starter(script.clone()), config),
        script,
    )
}

async fn call(sup: &Supervisor, tool: &str) -> Result<Value, CallError> {
    sup.call("call", json!({ "tool": tool }), &CancellationToken::new())
        .await
}

async fn until(sup: &Supervisor, state: SupervisorState) {
    let reached = tokio::time::timeout(Duration::from_secs(5), async {
        while sup.state() != state {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(reached.is_ok(), "never reached {state}: {:?}", sup.status());
}

#[tokio::test]
async fn the_first_call_starts_it() {
    let (sup, script) = supervise(quick());
    assert_eq!(sup.state(), SupervisorState::NotStarted);
    assert_eq!(
        script.starts.load(Ordering::SeqCst),
        0,
        "nothing starts before a call"
    );

    let answered = call(&sup, "echo").await.expect("the call is answered");
    assert_eq!(answered["echo"]["tool"], "echo");
    assert_eq!(script.starts.load(Ordering::SeqCst), 1);
    let status = sup.status();
    assert_eq!(status.state, SupervisorState::Ready);
    assert_eq!(status.restarts, 0);
    assert_eq!(status.in_flight, 0);
    assert!(status.uptime.is_some() && status.last_activity.is_some());
}

#[tokio::test]
async fn an_idle_extension_is_parked_and_the_next_call_starts_it_again() {
    let (sup, script) = supervise(SupervisorConfig {
        idle_after: Some(Duration::from_millis(50)),
        ..quick()
    });
    call(&sup, "echo").await.unwrap();
    until(&sup, SupervisorState::Parked).await;
    assert_eq!(sup.status().pid, None);

    call(&sup, "echo")
        .await
        .expect("a parked extension is started again");
    assert_eq!(script.starts.load(Ordering::SeqCst), 2);
    assert_eq!(sup.status().restarts, 0, "parking is not a crash");
}

#[tokio::test]
async fn a_call_in_flight_keeps_it_from_being_parked() {
    let (sup, _script) = supervise(SupervisorConfig {
        idle_after: Some(Duration::from_millis(30)),
        ..quick()
    });
    let sup = Arc::new(sup);
    let cancel = CancellationToken::new();
    let waiting = {
        let (sup, cancel) = (sup.clone(), cancel.clone());
        tokio::spawn(async move { sup.call("call", json!({ "tool": "hang" }), &cancel).await })
    };
    until(&sup, SupervisorState::Ready).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(sup.state(), SupervisorState::Ready);
    assert_eq!(sup.status().in_flight, 1);

    cancel.cancel();
    let settled = waiting.await.unwrap();
    assert!(
        matches!(settled, Err(CallError::Rpc(RpcError::Cancelled))),
        "{settled:?}"
    );
    until(&sup, SupervisorState::Parked).await;
}

#[tokio::test]
async fn a_crash_fails_calls_in_flight_as_values_and_the_next_call_restarts_it() {
    let (sup, script) = supervise(quick());
    let sup = Arc::new(sup);
    call(&sup, "echo").await.unwrap();

    let waiting = {
        let sup = sup.clone();
        tokio::spawn(async move { call(&sup, "hang").await })
    };
    tokio::time::sleep(Duration::from_millis(20)).await;
    let crashed = call(&sup, "crash").await;
    assert!(
        matches!(crashed, Err(CallError::Rpc(RpcError::Closed))),
        "{crashed:?}"
    );
    let in_flight = waiting.await.unwrap();
    assert!(
        matches!(in_flight, Err(CallError::Rpc(RpcError::Closed))),
        "the other call in flight ends too: {in_flight:?}"
    );
    until(&sup, SupervisorState::Crashed).await;
    assert!(
        sup.status()
            .last_exit
            .is_some_and(|why| why.contains("closed"))
    );

    call(&sup, "echo").await.expect("the next call restarts it");
    assert_eq!(script.starts.load(Ordering::SeqCst), 2);
    assert_eq!(sup.status().restarts, 1);
    assert_eq!(sup.state(), SupervisorState::Ready);
}

#[tokio::test]
async fn three_crashes_break_it_and_calls_then_fail_at_once() {
    let (sup, script) = supervise(quick());
    for _ in 0..3 {
        let crashed = call(&sup, "crash").await;
        assert!(
            matches!(crashed, Err(CallError::Rpc(RpcError::Closed))),
            "{crashed:?}"
        );
    }
    until(&sup, SupervisorState::Broken).await;

    let refused = call(&sup, "echo").await;
    match refused {
        Err(CallError::Unavailable(why)) => {
            assert!(why.contains("orrery ext show fake"), "{why}");
        }
        other => panic!("a broken extension fails at once: {other:?}"),
    }
    assert_eq!(
        script.starts.load(Ordering::SeqCst),
        3,
        "a broken extension is not started"
    );

    sup.restart().await;
    assert_eq!(sup.state(), SupervisorState::NotStarted);
    call(&sup, "echo").await.expect("a restart clears it");
}

#[tokio::test]
async fn the_crash_window_passing_clears_broken() {
    let (sup, _script) = supervise(SupervisorConfig {
        crash_window: Duration::from_millis(200),
        ..quick()
    });
    for _ in 0..3 {
        let _ = call(&sup, "crash").await;
    }
    until(&sup, SupervisorState::Broken).await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    call(&sup, "echo").await.expect("the window passed");
}

#[tokio::test]
async fn missed_heartbeats_are_a_hang_and_handled_as_a_crash() {
    let (sup, script) = supervise(SupervisorConfig {
        heartbeat: Duration::from_millis(30),
        ..quick()
    });
    call(&sup, "echo").await.unwrap();
    // Answering pings for a while keeps it up.
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(sup.state(), SupervisorState::Ready);

    script.hung.store(true, Ordering::SeqCst);
    until(&sup, SupervisorState::Crashed).await;
    assert!(
        sup.status()
            .last_exit
            .is_some_and(|why| why.contains("heartbeat")),
        "{:?}",
        sup.status()
    );

    script.hung.store(false, Ordering::SeqCst);
    call(&sup, "echo").await.expect("the next call restarts it");
}

#[tokio::test]
async fn a_start_that_times_out_fails_the_call_as_a_value_naming_the_extension() {
    let (sup, script) = supervise(SupervisorConfig {
        start_timeout: Duration::from_millis(50),
        ..quick()
    });
    script.never_starts.store(true, Ordering::SeqCst);

    let refused = call(&sup, "echo").await;
    match refused {
        Err(CallError::Unavailable(why)) => {
            assert!(why.contains("`fake` did not start"), "{why}");
        }
        other => panic!("expected a value naming the extension: {other:?}"),
    }
    assert_eq!(sup.state(), SupervisorState::Crashed);
}

#[tokio::test]
async fn the_first_start_hands_back_the_load_answer() {
    let (sup, _script) = supervise(quick());
    let load = sup.start().await.expect("it starts");
    assert_eq!(load, json!({}));
    assert_eq!(sup.state(), SupervisorState::Ready);
}

/// Decision 0089 §2: a crash is announced once, each later crash once more,
/// and each restart after one.
#[tokio::test]
async fn a_crash_is_announced_once_per_crash() {
    let (sup, _script) = supervise(quick());
    let (events, mut heard) = tokio::sync::broadcast::channel(16);
    sup.report_to(events);
    call(&sup, "echo").await.unwrap();

    // The guest hangs up on `crash`: that is one crash.
    assert!(call(&sup, "crash").await.is_err());
    until(&sup, SupervisorState::Crashed).await;
    let first = heard.try_recv().expect("the crash is announced");
    assert!(
        matches!(&first, LifeEvent::Crashed { ext, .. } if ext.as_str() == "fake"),
        "{first:?}"
    );
    assert!(heard.try_recv().is_err(), "one crash, one announcement");

    // The next call restarts it, which is announced; a second crash is a
    // second announcement.
    call(&sup, "echo").await.expect("the next call restarts it");
    assert!(matches!(heard.try_recv(), Ok(LifeEvent::Restarted { ext }) if ext.as_str() == "fake"));
    assert!(call(&sup, "crash").await.is_err());
    until(&sup, SupervisorState::Crashed).await;
    assert!(matches!(heard.try_recv(), Ok(LifeEvent::Crashed { .. })));
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(
        heard.try_recv().is_err(),
        "nothing more is said until the next crash"
    );
}
