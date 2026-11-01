//! The four things `lsp/client.rs` could not do, asserted.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use orrery_jsonrpc::{
    Framing, Handler, MAX_INBOUND_REQUESTS, NOTES_CAPACITY, Peer, RpcError, StderrRing, cancel,
};
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// A far side that answers after however long the caller asked it to wait, and
/// remembers every notification it was sent.
#[derive(Default)]
struct Slow {
    notifications: Mutex<Vec<(String, Value)>>,
}

#[async_trait]
impl Handler for Slow {
    async fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        let delay = params.get("delay_ms").and_then(Value::as_u64).unwrap_or(0);
        tokio::time::sleep(Duration::from_millis(delay)).await;
        Ok(json!({ "echo": method, "params": params }))
    }

    async fn notify(&self, method: &str, params: Value) {
        self.notifications.lock().push((method.to_owned(), params));
    }
}

/// Two peers over one in-memory pipe. No process, no node, no network.
fn pair(near: Arc<dyn Handler>, far: Arc<dyn Handler>) -> (Peer, Peer) {
    let (a, b) = tokio::io::duplex(64 * 1024);
    let (ar, aw) = tokio::io::split(a);
    let (br, bw) = tokio::io::split(b);
    (
        Peer::spawn(ar, aw, Framing::ContentLength, near),
        Peer::spawn(br, bw, Framing::ContentLength, far),
    )
}

#[tokio::test]
async fn concurrent_calls_demux() {
    let far = Arc::new(Slow::default());
    let (near, _far_peer) = pair(Arc::new(orrery_jsonrpc::NoHandler), far);

    // Three in flight, answered in the reverse of the order they were sent.
    let never = CancellationToken::new();
    let a = near.call("a", json!({ "delay_ms": 90 }), &never);
    let b = near.call("b", json!({ "delay_ms": 40 }), &never);
    let c = near.call("c", json!({ "delay_ms": 5 }), &never);
    let (a, b, c) = tokio::join!(a, b, c);

    assert_eq!(a.unwrap()["echo"], "a", "each caller gets its own reply");
    assert_eq!(b.unwrap()["echo"], "b");
    assert_eq!(c.unwrap()["echo"], "c");
}

#[tokio::test]
async fn cancel_reaches_one_call() {
    let far = Arc::new(Slow::default());
    let (near, _far_peer) = pair(Arc::new(orrery_jsonrpc::NoHandler), far.clone());

    let never = CancellationToken::new();
    let cancel_two = CancellationToken::new();
    let one = near.call("one", json!({ "delay_ms": 30 }), &never);
    let two = near.call("two", json!({ "delay_ms": 5_000 }), &cancel_two);
    let three = near.call("three", json!({ "delay_ms": 30 }), &never);

    let canceller = async {
        tokio::time::sleep(Duration::from_millis(30)).await;
        cancel_two.cancel();
    };

    let (one, two, three, ()) = tokio::join!(one, two, three, canceller);
    // The notification is on the wire the moment the call returns; give the far
    // side a turn of the loop to take delivery of it.
    tokio::time::sleep(Duration::from_millis(50)).await;

    assert!(one.is_ok(), "call 1 completes: {one:?}");
    assert!(three.is_ok(), "call 3 completes: {three:?}");
    assert!(
        matches!(two, Err(RpcError::Cancelled)),
        "only call 2 is cancelled: {two:?}"
    );

    // `turn.cancel` reaches one in-flight call, not the connection.
    let sent = far.notifications.lock().clone();
    let cancels: Vec<&(String, Value)> = sent.iter().filter(|(m, _)| m == cancel::METHOD).collect();
    assert_eq!(cancels.len(), 1, "one cancel, for one call: {sent:?}");
    assert_eq!(cancels[0].1["id"], 2, "and it names call 2");
}

/// Runs for `delay_ms`, or until its own call is cancelled.
struct Sleep;

#[async_trait]
impl orrery_jsonrpc::Method for Sleep {
    async fn call(&self, params: Value, cancel: CancellationToken) -> Result<Value, RpcError> {
        let delay = params.get("delay_ms").and_then(Value::as_u64).unwrap_or(0);
        tokio::select! {
            () = tokio::time::sleep(Duration::from_millis(delay)) => Ok(json!({ "done": true })),
            () = cancel.cancelled() => Err(RpcError::Cancelled),
        }
    }
}

#[tokio::test]
async fn cancel_by_id_stops_one_of_two_concurrent_calls() {
    // The far side is a Router: its per-call token is found by the request id.
    let router = orrery_jsonrpc::Router::new().on("sleep", Arc::new(Sleep));
    let (near, _far) = pair(Arc::new(orrery_jsonrpc::NoHandler), Arc::new(router));

    let never = CancellationToken::new();
    let stop_two = CancellationToken::new();
    let one = near.call("sleep", json!({ "delay_ms": 60 }), &never);
    let two = near.call("sleep", json!({ "delay_ms": 5_000 }), &stop_two);
    let canceller = async {
        tokio::time::sleep(Duration::from_millis(20)).await;
        stop_two.cancel();
    };

    let (one, two, ()) = tokio::join!(one, two, canceller);
    assert_eq!(one.unwrap()["done"], true, "the other call completes");
    assert!(matches!(two, Err(RpcError::Cancelled)), "{two:?}");
}

/// The guest calling back into the broker: a request that travels the other way
/// down the same connection.
#[derive(Default)]
struct Broker {
    asked: Mutex<Vec<String>>,
}

#[async_trait]
impl Handler for Broker {
    async fn request(&self, method: &str, _params: Value) -> Result<Value, RpcError> {
        self.asked.lock().push(method.to_owned());
        match method {
            "broker/read" => Ok(json!({ "bytes": "hello", "eof": true })),
            other => Err(RpcError::method_not_found(other)),
        }
    }
}

#[tokio::test]
async fn server_initiated_request() {
    let broker = Arc::new(Broker::default());
    let (_near, far) = pair(broker.clone(), Arc::new(orrery_jsonrpc::NoHandler));

    // The far side (the guest) calls back into the near side (the host).
    let answer = far
        .call(
            "broker/read",
            json!({ "path": "a.txt" }),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(answer["bytes"], "hello");
    assert_eq!(&*broker.asked.lock(), &["broker/read"]);

    // And a method the host does not have is an error, not a hang.
    let missing = far
        .call(
            "broker/launch-missiles",
            json!({}),
            &CancellationToken::new(),
        )
        .await;
    assert!(
        matches!(missing, Err(RpcError::Rpc { code, .. }) if code == RpcError::METHOD_NOT_FOUND),
        "{missing:?}"
    );
}

#[tokio::test]
async fn stderr_is_ringed() {
    // A chatty child must not grow the host without bound.
    let ring = StderrRing::new(512);
    for i in 0..100_000 {
        ring.push(format!("line {i} with a good deal of padding on it\n").as_bytes());
    }
    assert!(
        ring.len() <= 512,
        "the ring is bounded, not the child: {}",
        ring.len()
    );
    let tail = ring.tail();
    assert!(
        tail.ends_with("padding on it\n"),
        "and it keeps the *end*, which is where the reason lives: {tail:?}"
    );
}

#[tokio::test]
async fn a_dead_connection_fails_every_pending_call() {
    // The far end is a bare pipe with nobody on it. Dropping it is a child
    // process dying mid-call, which is the case that matters.
    let (near_end, far_end) = tokio::io::duplex(64 * 1024);
    let (reader, writer) = tokio::io::split(near_end);
    let near = Peer::spawn(
        reader,
        writer,
        Framing::ContentLength,
        Arc::new(orrery_jsonrpc::NoHandler),
    );

    let never = CancellationToken::new();
    let pending = near.call("slow", json!({ "delay_ms": 5_000 }), &never);
    let kill = async {
        tokio::time::sleep(Duration::from_millis(20)).await;
        drop(far_end);
    };

    let (result, ()) = tokio::time::timeout(Duration::from_secs(2), async {
        tokio::join!(pending, kill)
    })
    .await
    .expect("a dead far side must not hang the caller");

    assert!(
        matches!(result, Err(RpcError::Closed)),
        "a call whose connection died is Closed, not forgotten: {result:?}"
    );
    assert_eq!(near.in_flight(), 0, "and the pending map is emptied");
}

/// A caller that stops waiting — the kernel drops a tool call's future the
/// moment the turn is stopped — still tells the far side (decision 0005).
#[tokio::test]
async fn a_dropped_call_is_cancelled_on_the_far_side() {
    let far = Arc::new(Slow::default());
    let (near, _far_peer) = pair(Arc::new(orrery_jsonrpc::NoHandler), far.clone());

    let never = CancellationToken::new();
    let dropped = tokio::time::timeout(
        Duration::from_millis(30),
        near.call("slow", json!({ "delay_ms": 5_000 }), &never),
    )
    .await;
    assert!(dropped.is_err(), "the wait was abandoned, not answered");
    tokio::time::sleep(Duration::from_millis(50)).await;

    let sent = far.notifications.lock().clone();
    let cancels: Vec<&(String, Value)> = sent.iter().filter(|(m, _)| m == cancel::METHOD).collect();
    assert_eq!(
        cancels.len(),
        1,
        "one cancel for the abandoned call: {sent:?}"
    );
    assert_eq!(near.in_flight(), 0, "and nothing is left pending");
}

/// A stream of notifications (`client/frames`, decision 0038) is a stream: the
/// handler sees them in the order they were sent.
#[tokio::test]
async fn notifications_arrive_in_order() {
    let far = Arc::new(Slow::default());
    let (near, _far_peer) = pair(Arc::new(orrery_jsonrpc::NoHandler), far.clone());
    for n in 0..200 {
        near.notify("n", json!({ "n": n }));
    }
    for _ in 0..100 {
        if far.notifications.lock().len() == 200 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let seen: Vec<u64> = far
        .notifications
        .lock()
        .iter()
        .map(|(_, p)| p["n"].as_u64().unwrap())
        .collect();
    assert_eq!(seen, (0..200).collect::<Vec<u64>>());
}

/// A far side whose requests and notifications wait on a gate the test opens.
#[derive(Default)]
struct Gated {
    gate: CancellationToken,
    entered: std::sync::atomic::AtomicUsize,
    notifications: Mutex<Vec<u64>>,
}

#[async_trait]
impl Handler for Gated {
    async fn request(&self, _method: &str, _params: Value) -> Result<Value, RpcError> {
        self.entered
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.gate.cancelled().await;
        Ok(json!("done"))
    }

    async fn notify(&self, _method: &str, params: Value) {
        self.gate.cancelled().await;
        self.notifications
            .lock()
            .push(params["n"].as_u64().unwrap());
    }
}

async fn wait_until(what: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !what() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("condition never held");
}

/// A guest cannot grow the host with requests: past the cap it is told `busy`
/// at once, and what was admitted still finishes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn requests_past_the_cap_are_busy_at_once() {
    let far = Arc::new(Gated::default());
    let (near, _far_peer) = pair(Arc::new(orrery_jsonrpc::NoHandler), far.clone());

    let admitted: Vec<_> = (0..MAX_INBOUND_REQUESTS)
        .map(|_| {
            let near = near.clone();
            tokio::spawn(async move {
                near.call("hold", json!({}), &CancellationToken::new())
                    .await
            })
        })
        .collect();
    wait_until(|| far.entered.load(std::sync::atomic::Ordering::SeqCst) == MAX_INBOUND_REQUESTS)
        .await;

    for _ in 0..10 {
        let extra = tokio::time::timeout(
            Duration::from_secs(2),
            near.call("hold", json!({}), &CancellationToken::new()),
        )
        .await
        .expect("an extra is refused at once, not queued");
        assert!(
            matches!(&extra, Err(RpcError::Rpc { code, message, .. })
                if *code == RpcError::BUSY && message.contains(&MAX_INBOUND_REQUESTS.to_string())),
            "{extra:?}"
        );
    }
    assert_eq!(
        far.entered.load(std::sync::atomic::Ordering::SeqCst),
        MAX_INBOUND_REQUESTS,
        "no handler ran for a refused request"
    );

    far.gate.cancel();
    for call in admitted {
        assert_eq!(call.await.unwrap().unwrap(), json!("done"));
    }
}

/// A notification flood past the channel's capacity pushes back through the
/// pipe: every one arrives, in order.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_notification_flood_arrives_whole_and_in_order() {
    let far = Arc::new(Gated::default());
    let (near, _far_peer) = pair(Arc::new(orrery_jsonrpc::NoHandler), far.clone());
    let total = (NOTES_CAPACITY * 3) as u64;

    for n in 0..total {
        near.notify("n", json!({ "n": n }));
    }
    // Let the far side's channel fill and its reader stall before opening.
    tokio::time::sleep(Duration::from_millis(100)).await;
    far.gate.cancel();

    wait_until(|| far.notifications.lock().len() as u64 == total).await;
    assert_eq!(*far.notifications.lock(), (0..total).collect::<Vec<u64>>());
}

/// The near side at its cap, every handler calling back to the far side: the
/// reader still reads those replies, so nothing deadlocks.
struct CallsBack {
    far: std::sync::OnceLock<Peer>,
}

#[async_trait]
impl Handler for CallsBack {
    async fn request(&self, _method: &str, _params: Value) -> Result<Value, RpcError> {
        let far = self.far.get().expect("set before any request").clone();
        far.call("ping", json!({}), &CancellationToken::new()).await
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_handler_at_the_cap_can_call_back() {
    let near_handler = Arc::new(CallsBack {
        far: std::sync::OnceLock::new(),
    });
    let far_handler = Arc::new(Gated::default());
    let (near, far) = pair(near_handler.clone(), far_handler.clone());
    near_handler.far.set(near.clone()).unwrap();

    // `far` asks `near` MAX times; each of near's handlers calls back to far,
    // which holds every ping until the gate opens. Near is at its cap.
    let admitted: Vec<_> = (0..MAX_INBOUND_REQUESTS)
        .map(|_| {
            let far = far.clone();
            tokio::spawn(
                async move { far.call("work", json!({}), &CancellationToken::new()).await },
            )
        })
        .collect();
    wait_until(|| {
        far_handler
            .entered
            .load(std::sync::atomic::Ordering::SeqCst)
            == MAX_INBOUND_REQUESTS
    })
    .await;

    let extra = far.call("work", json!({}), &CancellationToken::new()).await;
    assert!(
        matches!(&extra, Err(RpcError::Rpc { code, .. }) if *code == RpcError::BUSY),
        "{extra:?}"
    );

    far_handler.gate.cancel();
    tokio::time::timeout(Duration::from_secs(10), async {
        for call in admitted {
            assert_eq!(call.await.unwrap().unwrap(), json!("done"));
        }
    })
    .await
    .expect("handlers that call back at the cap must not deadlock");
}

/// The heartbeat is the peer's own: a far side whose handler answers nothing
/// still answers `$/ping`.
#[tokio::test]
async fn ping_is_answered_by_a_peer_with_no_handler() {
    let (near, _far) = pair(
        Arc::new(orrery_jsonrpc::NoHandler),
        Arc::new(orrery_jsonrpc::NoHandler),
    );
    let took = near.ping(Duration::from_secs(5)).await.expect("pong");
    assert!(took < Duration::from_secs(5));
    assert_eq!(near.in_flight(), 0);
}

/// A far side that is there but never reads is what a heartbeat exists to
/// find: the ping times out rather than waiting forever.
#[tokio::test]
async fn ping_times_out_against_a_peer_that_never_reads() {
    let (a, _never_read) = tokio::io::duplex(64 * 1024);
    let (ar, aw) = tokio::io::split(a);
    let near = Peer::spawn(
        ar,
        aw,
        Framing::ContentLength,
        Arc::new(orrery_jsonrpc::NoHandler),
    );
    let err = near.ping(Duration::from_millis(100)).await.unwrap_err();
    assert!(matches!(err, RpcError::TimedOut(_)), "{err:?}");
    assert!(near.is_connected(), "a slow far side is not a closed one");
    assert_eq!(
        near.in_flight(),
        0,
        "the abandoned ping leaves nothing pending"
    );
}

#[tokio::test]
async fn closed_resolves_when_the_far_side_closes() {
    let (near, far) = pair(
        Arc::new(orrery_jsonrpc::NoHandler),
        Arc::new(orrery_jsonrpc::NoHandler),
    );
    far.close();
    tokio::time::timeout(Duration::from_secs(5), near.closed())
        .await
        .expect("closed resolves");
    assert!(!near.is_connected());
}

/// Ordered methods (`ui/show` then `ui/data`) a guest pipelines without
/// awaiting are handled in the order sent, even when an earlier one is the
/// slower; an unordered call stuck on a gate holds none of them up.
#[derive(Default)]
struct Lane {
    gate: CancellationToken,
    seen: Mutex<Vec<u64>>,
}

#[async_trait]
impl Handler for Lane {
    fn ordered(&self, method: &str) -> bool {
        method.starts_with("ui/")
    }

    async fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        if method == "stuck" {
            self.gate.cancelled().await;
            return Ok(json!("unstuck"));
        }
        let n = params["n"].as_u64().unwrap();
        // Earlier ones sleep longer: spawned, they would finish backwards.
        tokio::time::sleep(Duration::from_millis(20 - n)).await;
        self.seen.lock().push(n);
        Ok(json!(n))
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ordered_requests_are_handled_in_arrival_order() {
    use std::future::Future;
    use std::pin::Pin;
    use std::task::Poll;

    let far = Arc::new(Lane::default());
    let (near, _far_peer) = pair(Arc::new(orrery_jsonrpc::NoHandler), far.clone());
    let never = CancellationToken::new();

    let stuck = tokio::spawn({
        let near = near.clone();
        async move {
            near.call("stuck", json!({}), &CancellationToken::new())
                .await
        }
    });
    wait_until(|| near.in_flight() == 1).await;

    // Pipelined: each call's frame goes out on its first poll, in this order.
    type Call<'a> = Pin<Box<dyn Future<Output = Result<Value, RpcError>> + Send + 'a>>;
    let mut calls: Vec<Call<'_>> = (0..20u64)
        .map(|n| {
            let method = if n % 2 == 0 { "ui/show" } else { "ui/data" };
            Box::pin(near.call(method, json!({ "n": n }), &never)) as Pin<Box<_>>
        })
        .collect();
    std::future::poll_fn(|cx| {
        for call in &mut calls {
            assert!(
                call.as_mut().poll(cx).is_pending(),
                "no reply before the frame is read"
            );
        }
        Poll::Ready(())
    })
    .await;
    for (n, call) in calls.into_iter().enumerate() {
        assert_eq!(call.await.expect("answered"), json!(n));
    }

    assert_eq!(
        *far.seen.lock(),
        (0..20).collect::<Vec<u64>>(),
        "handled in the order sent"
    );
    assert!(
        !stuck.is_finished(),
        "the unordered call is still waiting and blocked nothing"
    );
    far.gate.cancel();
    assert_eq!(stuck.await.unwrap().unwrap(), json!("unstuck"));
}
