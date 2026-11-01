//! The client role's channel (decision 0038): frames out as `client/frames`,
//! intents back as `control/*`, refusals that name the grant, and the
//! in-process link carrying the very same messages.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use orrery_agui::{AguiEvent, Frame};
use orrery_client_host::wire::{self, ServeOpts};
use orrery_client_host::{Control, Frames};
use orrery_ext_api::ClientGrant;
use orrery_ext_api::client::{self, AttachParams, method};
use orrery_jsonrpc::{Framing, NoHandler, Peer, RpcError};
use orrery_proto::ConsentAnswerKind;
use serde_json::json;
use tokio_util::sync::CancellationToken;

/// Frames from a queue, ending when it does.
struct Queue(std::collections::VecDeque<Frame>);

#[async_trait]
impl Frames for Queue {
    async fn next_frame(&mut self) -> Option<Frame> {
        self.0.pop_front()
    }
    async fn next_batch(&mut self) -> Vec<Frame> {
        self.0.drain(..).collect()
    }
}

fn frames(n: u64) -> Queue {
    Queue(
        (1..=n)
            .map(|seq| {
                Frame::new(
                    seq,
                    AguiEvent::RunStarted {
                        thread_id: "t".into(),
                        run_id: format!("r{seq}"),
                    },
                )
            })
            .collect(),
    )
}

/// Records every control call.
#[derive(Default)]
struct Rec(Mutex<Vec<String>>);

impl Control for Rec {
    fn submit(&self, text: String) {
        self.0.lock().unwrap().push(format!("submit {text}"));
    }
    fn cancel(&self) {
        self.0.lock().unwrap().push("cancel".into());
    }
    fn consent(&self, prompt: &str, answer: ConsentAnswerKind) {
        self.0
            .lock()
            .unwrap()
            .push(format!("consent {prompt} {answer:?}"));
    }
    fn watch(&self, ext: &str, key: &str) -> Result<orrery_client_host::Watched, String> {
        Ok(orrery_client_host::Watched {
            watch: 7,
            value: json!(format!("{ext}/{key}")),
        })
    }
    fn extensions_status(&self) -> Result<serde_json::Value, String> {
        Ok(json!({ "extensions": [{ "id": "git", "state": "running" }], "kernel": { "pid": 1 } }))
    }
}

/// A host that reports no extensions: the default answer.
struct Quiet;
impl Control for Quiet {}

type Half = (
    tokio::io::ReadHalf<tokio::io::DuplexStream>,
    tokio::io::WriteHalf<tokio::io::DuplexStream>,
);

fn duplex() -> (Half, Half) {
    let (a, b) = tokio::io::duplex(1 << 20);
    (tokio::io::split(a), tokio::io::split(b))
}

async fn settle<T: Fn() -> bool>(done: T) {
    for _ in 0..100 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_receives_the_frames_in_order_then_the_end() {
    let ((hr, hw), (cr, cw)) = duplex();
    let _served = wire::serve(
        hr,
        hw,
        Framing::ContentLength,
        Box::new(frames(5)),
        Arc::new(Rec::default()),
        ServeOpts::new("acme", vec![ClientGrant::Draw]),
    );
    let (mut got, _control) = wire::connect(cr, cw, Framing::ContentLength, AttachParams::new())
        .await
        .expect("attach");
    let mut seqs = Vec::new();
    while let Some(f) = got.next_frame().await {
        seqs.push(f.seq);
    }
    assert_eq!(seqs, vec![1, 2, 3, 4, 5]);
}

#[tokio::test(flavor = "multi_thread")]
async fn control_calls_reach_the_host_in_order() {
    let ((hr, hw), (cr, cw)) = duplex();
    let rec = Arc::new(Rec::default());
    let _served = wire::serve(
        hr,
        hw,
        Framing::ContentLength,
        Box::new(frames(0)),
        rec.clone(),
        ServeOpts::new("acme", vec![ClientGrant::Draw, ClientGrant::Consent]),
    );
    let (_frames, control) = wire::connect(cr, cw, Framing::ContentLength, AttachParams::new())
        .await
        .unwrap();
    control.submit("hello".into());
    control.cancel();
    control.consent("p1", ConsentAnswerKind::AllowOnce);
    settle(|| rec.0.lock().unwrap().len() == 3).await;
    assert_eq!(
        *rec.0.lock().unwrap(),
        vec!["submit hello", "cancel", "consent p1 AllowOnce"]
    );
    let watched = control.watch("theme", "current").unwrap();
    assert_eq!(watched.watch, 7);
    assert_eq!(watched.value, json!("theme/current"));
}

/// A raw peer, the way a client in another language sees the host.
fn raw(grants: Vec<ClientGrant>) -> (Peer, Arc<Rec>) {
    let ((hr, hw), (cr, cw)) = duplex();
    let rec = Arc::new(Rec::default());
    let served = wire::serve(
        hr,
        hw,
        Framing::ContentLength,
        Box::new(frames(0)),
        rec.clone(),
        ServeOpts::new("acme", grants),
    );
    std::mem::forget(served);
    (
        Peer::spawn(cr, cw, Framing::ContentLength, Arc::new(NoHandler)),
        rec,
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_method_outside_the_grant_is_refused_naming_it_and_nothing_runs() {
    let (peer, rec) = raw(vec![ClientGrant::Draw]);
    let never = CancellationToken::new();
    peer.call(
        method::ATTACH,
        serde_json::to_value(AttachParams::new()).unwrap(),
        &never,
    )
    .await
    .expect("attach");
    let err = peer
        .call(
            method::CONSENT,
            json!({"prompt": "p", "answer": "allow-once"}),
            &never,
        )
        .await
        .unwrap_err();
    let RpcError::Rpc { message, .. } = err else {
        panic!("{err:?}")
    };
    assert!(
        message.contains("control/consent") && message.contains("`consent`"),
        "{message}"
    );
    assert!(message.contains("acme"), "{message}");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(
        rec.0.lock().unwrap().is_empty(),
        "a refused call must not run"
    );
    // Draw calls still work.
    peer.call(method::SUBMIT, json!({"text": "x"}), &never)
        .await
        .unwrap();
    assert_eq!(rec.0.lock().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn attach_names_the_protocol_and_a_wrong_one_is_refused() {
    let (peer, _rec) = raw(vec![ClientGrant::Draw]);
    let never = CancellationToken::new();
    let err = peer
        .call(
            method::ATTACH,
            json!({"protocol": "orrery-client/9"}),
            &never,
        )
        .await
        .unwrap_err();
    let RpcError::Rpc { message, .. } = err else {
        panic!()
    };
    assert!(message.contains(client::PROTOCOL), "{message}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_socket_channel_wants_its_token() {
    let ((hr, hw), (cr, cw)) = duplex();
    let _served = wire::serve(
        hr,
        hw,
        Framing::ContentLength,
        Box::new(frames(1)),
        Arc::new(Rec::default()),
        ServeOpts::new("acme", vec![ClientGrant::Draw]).with_token("s3cret"),
    );
    let Err(err) = wire::connect(cr, cw, Framing::ContentLength, AttachParams::new()).await else {
        panic!("no token, no attach");
    };
    assert!(err.to_string().contains("token"), "{err}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_in_process_link_carries_the_same_messages() {
    let rec = Arc::new(Rec::default());
    let (mut got, control) = wire::link(Box::new(frames(3)), rec.clone()).await;
    let mut seqs = Vec::new();
    while let Some(f) = got.next_frame().await {
        seqs.push(f.seq);
    }
    assert_eq!(seqs, vec![1, 2, 3]);
    control.submit("via the link".into());
    settle(|| !rec.0.lock().unwrap().is_empty()).await;
    assert_eq!(rec.0.lock().unwrap()[0], "submit via the link");
}

struct Never;

#[async_trait]
impl Frames for Never {
    async fn next_frame(&mut self) -> Option<Frame> {
        std::future::pending().await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn frames_end_when_the_host_goes_away() {
    let ((hr, hw), (cr, cw)) = duplex();
    let served = wire::serve(
        hr,
        hw,
        Framing::ContentLength,
        Box::new(Never),
        Arc::new(Rec::default()),
        ServeOpts::new("acme", vec![ClientGrant::Draw]),
    );
    let (mut got, _c) = wire::connect(cr, cw, Framing::ContentLength, AttachParams::new())
        .await
        .unwrap();
    drop(served);
    let ended = tokio::time::timeout(Duration::from_secs(3), got.next_batch()).await;
    assert!(
        ended
            .expect("the client learns the host is gone")
            .is_empty()
    );
}

// ---- plan 36 tasks 7 and 9: what a client draws, and who answers consent ----

use orrery_client_host::Answerers;
use orrery_ext_api::elements::REQUIRED_TO_RUN;

fn drawn(extra: &[&str]) -> Vec<String> {
    REQUIRED_TO_RUN
        .iter()
        .chain(extra.iter())
        .map(|s| (*s).to_owned())
        .collect()
}

fn attach_with(caps: Vec<String>) -> serde_json::Value {
    let mut p = AttachParams::new();
    p.capabilities = caps;
    serde_json::to_value(p).unwrap()
}

fn raw_drawing(
    draws: Vec<String>,
    grants: Vec<ClientGrant>,
    answerers: Option<Arc<Answerers>>,
) -> (Peer, Arc<Rec>, orrery_client_host::wire::ServedClient) {
    let ((hr, hw), (cr, cw)) = duplex();
    let rec = Arc::new(Rec::default());
    let mut opts = ServeOpts::new("acme", grants).with_draws(draws);
    if let Some(a) = answerers {
        opts = opts.with_answerers(a);
    }
    let served = wire::serve(
        hr,
        hw,
        Framing::ContentLength,
        Box::new(Never),
        rec.clone(),
        opts,
    );
    (
        Peer::spawn(cr, cw, Framing::ContentLength, Arc::new(NoHandler)),
        rec,
        served,
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn attach_refuses_a_client_missing_a_required_element_naming_it() {
    let never = CancellationToken::new();
    let caps: Vec<String> = drawn(&[]).into_iter().filter(|d| d != "thread").collect();
    let (peer, _rec, _s) = raw_drawing(caps.clone(), vec![ClientGrant::Draw], None);
    let err = peer
        .call(method::ATTACH, attach_with(caps), &never)
        .await
        .unwrap_err();
    let RpcError::Rpc { message, .. } = err else {
        panic!("{err:?}")
    };
    assert!(
        message.contains("thread") && message.contains("implement"),
        "{message}"
    );
    assert!(message.contains("acme"), "{message}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_without_a_consent_screen_is_refused_at_attach() {
    let never = CancellationToken::new();
    let caps: Vec<String> = drawn(&[]).into_iter().filter(|d| d != "consent").collect();
    let (peer, rec, _s) = raw_drawing(
        caps.clone(),
        vec![ClientGrant::Draw, ClientGrant::Consent],
        None,
    );
    let err = peer
        .call(method::ATTACH, attach_with(caps), &never)
        .await
        .unwrap_err();
    let RpcError::Rpc { message, .. } = err else {
        panic!("{err:?}")
    };
    assert!(
        message.contains("consent") && message.contains("implement"),
        "{message}"
    );
    assert!(rec.0.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_without_the_consent_grant_may_not_answer() {
    let never = CancellationToken::new();
    let (peer, rec, _s) = raw_drawing(drawn(&[]), vec![ClientGrant::Draw], None);
    peer.call(method::ATTACH, attach_with(drawn(&[])), &never)
        .await
        .unwrap();
    let err = peer
        .call(
            method::CONSENT,
            json!({"prompt": "p", "answer": "allow-once"}),
            &never,
        )
        .await
        .unwrap_err();
    let RpcError::Rpc { message, .. } = err else {
        panic!("{err:?}")
    };
    assert!(
        message.contains("consent") && message.contains("grant"),
        "{message}"
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(
        rec.0.lock().unwrap().is_empty(),
        "the answer must not reach the kernel"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_drawing_consent_with_the_grant_may_answer() {
    let never = CancellationToken::new();
    let grants = vec![ClientGrant::Draw, ClientGrant::Consent];
    let (peer, rec, _s) = raw_drawing(drawn(&["consent"]), grants, None);
    peer.call(method::ATTACH, attach_with(drawn(&["consent"])), &never)
        .await
        .unwrap();
    peer.call(
        method::CONSENT,
        json!({"prompt": "p", "answer": "allow-once"}),
        &never,
    )
    .await
    .unwrap();
    settle(|| !rec.0.lock().unwrap().is_empty()).await;
    assert_eq!(rec.0.lock().unwrap()[0], "consent p AllowOnce");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_answerers_know_who_can_answer_while_attached() {
    let never = CancellationToken::new();
    let board = Answerers::new();
    assert_eq!(board.verdict(), None, "nobody attached is not a verdict");

    // Draws everything, but its manifest holds no `consent` grant.
    let (peer, _rec, served) =
        raw_drawing(drawn(&[]), vec![ClientGrant::Draw], Some(board.clone()));
    peer.call(method::ATTACH, attach_with(drawn(&[])), &never)
        .await
        .unwrap();
    let why = board.verdict().expect("attached, and unable");
    assert!(
        why.contains("no attached client can answer consent")
            && why.contains("does not hold the consent grant"),
        "{why}"
    );

    // One able client is enough.
    let grants = vec![ClientGrant::Draw, ClientGrant::Consent];
    let (peer2, _rec2, _served2) = raw_drawing(drawn(&["consent"]), grants, Some(board.clone()));
    peer2
        .call(method::ATTACH, attach_with(drawn(&["consent"])), &never)
        .await
        .unwrap();
    assert_eq!(board.verdict(), None);

    // The unable one leaves; the able one stays. Then it leaves too.
    drop(served);
    settle(|| board.attached() == 1).await;
    assert_eq!(board.attached(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn extensions_status_round_trips_and_a_host_without_it_says_so() {
    let ((hr, hw), (cr, cw)) = duplex();
    let _served = wire::serve(
        hr,
        hw,
        Framing::ContentLength,
        Box::new(frames(0)),
        Arc::new(Rec::default()),
        ServeOpts::new("acme", vec![ClientGrant::Draw]),
    );
    let (_frames, control) = wire::connect(cr, cw, Framing::ContentLength, AttachParams::new())
        .await
        .unwrap();
    let answer = tokio::task::spawn_blocking(move || control.extensions_status())
        .await
        .unwrap()
        .expect("the host answers");
    assert_eq!(answer["extensions"][0]["id"], "git");
    assert_eq!(answer["kernel"]["pid"], 1);

    let ((hr, hw), (cr, cw)) = duplex();
    let _served = wire::serve(
        hr,
        hw,
        Framing::ContentLength,
        Box::new(frames(0)),
        Arc::new(Quiet),
        ServeOpts::new("acme", vec![ClientGrant::Draw]),
    );
    let (_frames, control) = wire::connect(cr, cw, Framing::ContentLength, AttachParams::new())
        .await
        .unwrap();
    let refused = tokio::task::spawn_blocking(move || control.extensions_status())
        .await
        .unwrap()
        .expect_err("nothing reports extensions here");
    assert!(refused.contains("does not report"), "{refused}");
    assert_eq!(
        client::required_grant(method::EXTENSIONS_STATUS),
        Some(ClientGrant::Draw)
    );
}
