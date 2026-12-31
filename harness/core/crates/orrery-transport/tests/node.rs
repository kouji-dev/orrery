//! One node, many sessions (platform plan 01): selecting, starting and
//! listing sessions, tokens, the consent board on a pipe, and the late-join
//! snapshot that goes to the joiner alone.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use orrery_agui::{AguiEvent, Frame};
use orrery_proto::{Event, Request, Seq, SessionId, TurnId};
use orrery_transport::auth::NodeKey;
use orrery_transport::frame::Hello;
use orrery_transport::listener::http::{self, AttachGate, AttachGuard, Declared, HttpConfig};
use orrery_transport::listener::pipe::{self, PipeClient};
use orrery_transport::node::{
    ColdReplay, HistoryFuture, NEW, NodeSession, SessionFactory, Sessions,
};
use orrery_transport::{Hub, TransportError};

fn unique(tag: &str) -> String {
    format!("orrery-node-test-{tag}-{}", uuid::Uuid::new_v4())
}

fn started(n: u128) -> Event {
    Event::TurnStarted {
        seq: Seq(1),
        turn: TurnId::from_uuid(uuid::Uuid::from_u128(n)),
    }
}

fn declared_screen() -> Event {
    Event::UiSnapshot {
        seq: Seq(1),
        doc: serde_json::from_value(serde_json::json!({ "root": "root", "nodes": {} }))
            .expect("a document"),
        data: Default::default(),
    }
}

/// A control surface that counts what it is asked.
fn counting(asked: &Arc<AtomicUsize>) -> Arc<dyn orrery_transport::listener::ControlHandler> {
    let asked = Arc::clone(asked);
    Arc::new(move |_: Request| {
        asked.fetch_add(1, Ordering::SeqCst);
        Ok(serde_json::Value::Null)
    })
}

fn session(asked: &Arc<AtomicUsize>) -> NodeSession {
    let id = SessionId::new().to_string();
    NodeSession::new(id.clone(), Hub::new(&id), counting(asked))
}

async fn next(client: &mut PipeClient<interprocess::local_socket::tokio::Stream>) -> Option<Frame> {
    tokio::time::timeout(Duration::from_secs(5), client.next_frame())
        .await
        .ok()
        .flatten()
}

async fn wait_for_clients(hub: &Hub, n: usize) {
    for _ in 0..200 {
        if hub.client_count() >= n {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{n} clients never attached");
}

/// reqwest is built without a crypto provider of its own; ring is the tree's.
fn http_client() -> reqwest::Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::new()
}

fn hello(session: Option<&str>) -> Hello {
    Hello {
        session: session.map(str::to_owned),
        ..Hello::default()
    }
}

/// `Hello.session` selects a session; a turn on one is not seen on the other.
#[tokio::test]
async fn node_hello_selects_one_of_many_sessions() {
    let asked = Arc::new(AtomicUsize::new(0));
    let (a, b) = (session(&asked), session(&asked));
    let table = Arc::new(Sessions::new());
    table.insert(a.clone());
    table.insert(b.clone());
    let name = unique("select");
    let server = pipe::serve_node(&name, Arc::clone(&table), Duration::ZERO).expect("listen");

    let mut on_b = pipe::connect(&name, hello(Some(&b.id)))
        .await
        .expect("connect");
    assert_eq!(on_b.ack().session.as_deref(), Some(b.id.as_str()));
    let mut on_default = pipe::connect(&name, hello(None)).await.expect("connect");
    assert_eq!(
        on_default.ack().session.as_deref(),
        Some(a.id.as_str()),
        "nothing named is the first"
    );
    wait_for_clients(&b.hub, 1).await;
    wait_for_clients(&a.hub, 1).await;

    b.hub.publish(&started(2));
    a.hub.publish(&started(1));
    let seen_b = next(&mut on_b).await.expect("b's frame");
    let seen_a = next(&mut on_default).await.expect("a's frame");
    let run_of = |f: &Frame| match &f.event {
        AguiEvent::RunStarted { run_id, .. } => run_id.clone(),
        other => panic!("not a run start: {other:?}"),
    };
    assert_ne!(
        run_of(&seen_a),
        run_of(&seen_b),
        "each client sees its own session's turn"
    );

    let refused = pipe::connect(&name, hello(Some(&SessionId::new().to_string()))).await;
    match refused {
        Err(TransportError::Refused(why)) => assert!(why.contains("sessions.list"), "{why}"),
        other => panic!("an unknown session is refused, naming the list: {other:?}"),
    }
    server.shutdown();
}

struct Factory(Arc<AtomicUsize>);
impl SessionFactory for Factory {
    fn create(&self) -> Result<NodeSession, String> {
        Ok(session(&self.0))
    }
}

/// `new` starts a session; it is listed, and two clients on it see each
/// other's turns.
#[tokio::test]
async fn node_new_starts_a_session_two_clients_share_it() {
    let asked = Arc::new(AtomicUsize::new(0));
    let table = Arc::new(Sessions::new().with_factory(Arc::new(Factory(Arc::clone(&asked)))));
    table.insert(session(&asked));
    let name = unique("new");
    let server = pipe::serve_node(&name, Arc::clone(&table), Duration::ZERO).expect("listen");

    let mut first = pipe::connect(&name, hello(Some(NEW))).await.expect("new");
    let made = first
        .ack()
        .session
        .clone()
        .expect("the new session is named");
    assert_eq!(table.len(), 2, "the node holds it");
    assert!(table.list().iter().any(|s| s.id == made));

    let mut second = pipe::connect(&name, hello(Some(&made)))
        .await
        .expect("join it");
    let hub = table.get(&made).expect("in the table").hub;
    wait_for_clients(&hub, 2).await;

    // The second client's request reaches the session both are on, and the
    // turn it starts is seen by both.
    second
        .send(&Request::TurnSubmit {
            id: orrery_proto::ReqId::new(),
            session: made.parse().expect("an id"),
            input: orrery_proto::UserInput::text("hi"),
        })
        .await
        .expect("send");
    for _ in 0..200 {
        if asked.load(Ordering::SeqCst) > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        asked.load(Ordering::SeqCst),
        1,
        "the request reached the session"
    );
    hub.publish(&started(7));
    let a = next(&mut first).await.expect("first sees the turn");
    let b = next(&mut second).await.expect("second sees the turn");
    assert_eq!(a.seq, b.seq);
    server.shutdown();
}

/// A token the node did not sign is refused on the pipe; no token from this
/// machine is let in; the node's own token is accepted.
#[tokio::test]
async fn node_token_refused_names_how_to_get_one() {
    let key = NodeKey::generate().expect("a key");
    let asked = Arc::new(AtomicUsize::new(0));
    let table = Arc::new(Sessions::new().with_auth(Arc::new(key.verifier())));
    table.insert(session(&asked));
    let name = unique("token");
    let server = pipe::serve_node(&name, Arc::clone(&table), Duration::ZERO).expect("listen");

    let bad = Hello {
        token: Some(NodeKey::generate().unwrap().issue("thief", 1)),
        ..Hello::default()
    };
    match pipe::connect(&name, bad).await {
        Err(TransportError::Refused(why)) => {
            assert!(
                why.contains("orrery node token"),
                "the refusal says how: {why}"
            );
        }
        other => panic!("another node's token is refused: {other:?}"),
    }
    assert!(
        pipe::connect(&name, Hello::default()).await.is_ok(),
        "the local TUI needs none"
    );
    let good = Hello {
        token: Some(key.issue("phone", 1)),
        ..Hello::default()
    };
    assert!(pipe::connect(&name, good).await.is_ok());
    server.shutdown();

    // HTTP: a bad bearer is a 401 whose body says how to get a token.
    let server = http::serve_node(
        "127.0.0.1:0".parse().unwrap(),
        Arc::clone(&table),
        HttpConfig::default(),
    )
    .await
    .expect("bind");
    let client = http_client();
    let url = format!("{}/control", server.base_url());
    let answer = client
        .post(&url)
        .bearer_auth("orrery1.nope.nope")
        .json(&serde_json::json!({ "t": "sessions.list" }))
        .send()
        .await
        .expect("answered");
    assert_eq!(answer.status(), 401);
    let body = answer.text().await.unwrap();
    assert!(body.contains("orrery node token"), "{body}");
    let ok = client
        .post(&url)
        .json(&serde_json::json!({ "t": "sessions.list" }))
        .send()
        .await
        .expect("answered");
    assert_eq!(
        ok.status(),
        200,
        "loopback without a token is the local TUI"
    );
    server.shutdown();
}

/// HTTP holds browsers to the same rule as `/ws` (security review H1): an
/// `Origin` not allowed is a `403`; `Sec-Fetch-Site` or a foreign `Host`
/// (DNS rebinding) on loopback needs a token; `node.stop` from a browser is
/// refused; the local client without headers is let in.
#[tokio::test]
async fn node_http_refuses_browser_requests_on_loopback() {
    let key = NodeKey::generate().expect("a key");
    let asked = Arc::new(AtomicUsize::new(0));
    let table = Arc::new(Sessions::new().with_auth(Arc::new(key.verifier())));
    table.insert(session(&asked));
    let server = http::serve_node(
        "127.0.0.1:0".parse().unwrap(),
        Arc::clone(&table),
        HttpConfig::default(),
    )
    .await
    .expect("bind");
    let client = http_client();
    let url = format!("{}/control", server.base_url());
    let list = serde_json::json!({ "t": "sessions.list" });

    let page = client
        .post(&url)
        .header("origin", "https://evil.example")
        .json(&list)
        .send()
        .await
        .expect("answered");
    assert_eq!(page.status(), 403);
    let body = page.text().await.unwrap();
    assert!(body.contains("node.allowed_origins"), "{body}");
    // Even with a good token, an origin nobody allowed stays out.
    let page = client
        .post(&url)
        .header("origin", "https://evil.example")
        .bearer_auth(key.issue("x", 1))
        .json(&list)
        .send()
        .await
        .expect("answered");
    assert_eq!(page.status(), 403);

    for (name, value) in [
        ("sec-fetch-site", "same-site"),
        ("host", "attacker.example"),
    ] {
        let answer = client
            .post(&url)
            .header(name, value)
            .json(&list)
            .send()
            .await
            .expect("answered");
        assert_eq!(answer.status(), 401, "{name}: {value}");
        let events = client
            .get(format!("{}/events", server.base_url()))
            .header(name, value)
            .send()
            .await
            .expect("answered");
        assert_eq!(events.status(), 401, "GET /events with {name}: {value}");
    }
    // A browser cannot stop the node, token or not.
    let stop = client
        .post(&url)
        .header("sec-fetch-site", "same-origin")
        .bearer_auth(key.issue("x", 1))
        .json(&serde_json::json!({ "t": "node.stop" }))
        .send()
        .await
        .expect("answered");
    assert_eq!(stop.status(), 403);

    let ok = client
        .post(&url)
        .json(&list)
        .send()
        .await
        .expect("answered");
    assert_eq!(ok.status(), 200, "the local client needs no token");
    server.shutdown();
}

/// `sessions.list` on `/control`, in both spellings.
#[tokio::test]
async fn node_sessions_list_on_control() {
    let asked = Arc::new(AtomicUsize::new(0));
    let table = Arc::new(Sessions::new());
    table.insert(session(&asked));
    table.insert(session(&asked));
    let server = http::serve_node(
        "127.0.0.1:0".parse().unwrap(),
        Arc::clone(&table),
        HttpConfig::default(),
    )
    .await
    .expect("bind");
    let client = http_client();
    let url = format!("{}/control", server.base_url());
    for body in [
        serde_json::json!({ "t": "sessions.list" }),
        serde_json::json!({ "t": "query", "id": orrery_proto::ReqId::new(), "of": { "t": "sessions" } }),
    ] {
        let listed: serde_json::Value = client
            .post(&url)
            .json(&body)
            .send()
            .await
            .expect("answered")
            .json()
            .await
            .expect("json");
        let ids: Vec<&str> = listed["sessions"]
            .as_array()
            .unwrap_or_else(|| panic!("a list: {listed}"))
            .iter()
            .map(|s| s["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, table.ids(), "{body}");
    }
    server.shutdown();
}

/// Cost and context are read off the session's own frames: the footer the
/// host keeps in its UI document, as each op moves it. Unknown until the
/// host says; a row carries `null`, never a guess.
#[test]
fn hub_usage_reads_the_footer_and_the_row_carries_it() {
    let asked = Arc::new(AtomicUsize::new(0));
    let s = session(&asked);
    let hub = s.hub.clone();
    let table = Sessions::new();
    table.insert(s);

    assert_eq!(
        hub.usage(),
        orrery_transport::SessionUsage::default(),
        "no screen yet"
    );
    hub.publish(&declared_screen());
    assert_eq!(hub.usage().cost_usd, None, "a screen with no footer");

    hub.publish(&Event::UiSnapshot {
        seq: Seq(1),
        doc: serde_json::from_value(serde_json::json!({
            "root": "root",
            "nodes": { "footer": { "type": "footer", "tokens": 823 } }
        }))
        .expect("a document"),
        data: Default::default(),
    });
    let row = table.list().remove(0);
    assert_eq!(
        (row.cost_usd, row.ctx_pct),
        (None, None),
        "an unpriced model, no limit"
    );
    let wire = serde_json::to_value(&row).unwrap();
    assert!(
        wire["cost_usd"].is_null() && wire["ctx_pct"].is_null(),
        "{wire}"
    );

    hub.publish(&Event::Ui {
        seq: Seq(1),
        ops: vec![
            orrery_proto::UiOp::Add {
                path: "/nodes/footer/micro_usd".into(),
                value: 834.into(),
            },
            orrery_proto::UiOp::Add {
                path: "/nodes/footer/context".into(),
                value: serde_json::json!({ "used": 41_250, "limit": 200_000 }),
            },
        ],
    });
    let usage = hub.usage();
    assert_eq!(usage.cost_usd, Some(0.000_834));
    assert_eq!(usage.ctx_pct, Some(21), "41 250 of 200 000, rounded");
    let row = table.list().remove(0);
    assert_eq!((row.cost_usd, row.ctx_pct), (Some(0.000_834), Some(21)));

    // Never past 100, and a zero limit is no limit.
    let over = serde_json::json!({ "nodes": { "f": { "type": "footer", "context": { "used": 9, "limit": 4 } } } });
    assert_eq!(
        orrery_transport::SessionUsage::of_ui(&over).ctx_pct,
        Some(100)
    );
    let zero = serde_json::json!({ "nodes": { "f": { "type": "footer", "context": { "used": 9, "limit": 0 } } } });
    assert_eq!(orrery_transport::SessionUsage::of_ui(&zero).ctx_pct, None);
}

/// Answers `workspace.read` of `ok.txt`, and refuses anything else as
/// `too_large`.
struct Files;
impl orrery_transport::node::WorkspaceOps for Files {
    fn answer(
        &self,
        _session: &str,
        workspace: &std::path::Path,
        request: &orrery_proto::WorkspaceRequest,
    ) -> Result<serde_json::Value, orrery_proto::WorkspaceFailure> {
        match request {
            orrery_proto::WorkspaceRequest::Read { path, .. } if path == "ok.txt" => Ok(
                serde_json::json!({ "path": path, "text": workspace.display().to_string(), "bytes": 1 }),
            ),
            _ => Err(orrery_proto::WorkspaceFailure::new(
                orrery_proto::WorkspaceErrorCode::TooLarge,
                "too large: open it on the machine",
            )),
        }
    }
}

/// `workspace.*` on `POST /control` (harness decision 0051): the answer in
/// the body; a refusal's words in the body and its code in `x-orrery-code`.
#[tokio::test]
async fn node_workspace_requests_on_control_carry_their_code() {
    let asked = Arc::new(AtomicUsize::new(0));
    let table = Arc::new(Sessions::new().with_workspace(Arc::new(Files)));
    let mut held = session(&asked);
    held.workspace = Some("/w/held".into());
    let id = held.id.clone();
    table.insert(held);
    let server = http::serve_node(
        "127.0.0.1:0".parse().unwrap(),
        Arc::clone(&table),
        HttpConfig::default(),
    )
    .await
    .expect("bind");
    let client = http_client();
    let url = format!("{}/control", server.base_url());
    let read = client
        .post(&url)
        .json(&serde_json::json!({ "t": "workspace.read", "id": "r1", "session": id, "path": "ok.txt" }))
        .send()
        .await
        .expect("answered");
    assert_eq!(read.status(), 200);
    let file: serde_json::Value = read.json().await.unwrap();
    assert_eq!(file["text"], "/w/held");
    let refused = client
        .post(&url)
        .json(
            &serde_json::json!({ "t": "workspace.read", "id": "r2", "session": id, "path": "big" }),
        )
        .send()
        .await
        .expect("answered");
    assert_eq!(refused.status(), 422);
    assert_eq!(
        refused
            .headers()
            .get(http::CODE_HEADER)
            .and_then(|v| v.to_str().ok()),
        Some("too_large")
    );
    assert!(refused.text().await.unwrap().contains("open it"));
    assert_eq!(
        asked.load(Ordering::SeqCst),
        0,
        "never reached the session's kernel"
    );
    server.shutdown();
}

/// Records who is on the board, as the CLI's gate does with `Answerers`.
#[derive(Debug, Default)]
struct Board {
    able: Mutex<Vec<String>>,
}

struct Leave(Arc<Board>, String);
impl Drop for Leave {
    fn drop(&mut self) {
        self.0.able.lock().unwrap().retain(|c| c != &self.1);
    }
}

#[derive(Debug)]
struct Gate(Arc<Board>);
impl AttachGate for Gate {
    fn attach(&self, declared: &Declared) -> Result<AttachGuard, String> {
        let Some(draws) = &declared.draws else {
            return Ok(Box::new(()));
        };
        let name = declared.client.clone().unwrap_or_default();
        if draws.iter().any(|d| d == "consent") {
            self.0.able.lock().unwrap().push(name.clone());
        }
        Ok(Box::new(Leave(Arc::clone(&self.0), name)))
    }
}

/// A pipe client that draws consent goes on the board for as long as it is
/// connected (platform plan 01 gap 5).
#[tokio::test]
async fn node_pipe_client_registers_as_a_consent_answerer() {
    let board = Arc::new(Board::default());
    let asked = Arc::new(AtomicUsize::new(0));
    let mut s = session(&asked);
    s.gate = Some(Arc::new(Gate(Arc::clone(&board))));
    let name = unique("consent");
    let server =
        pipe::serve_node(&name, Arc::new(Sessions::single(s)), Duration::ZERO).expect("listen");

    let watcher = pipe::connect(&name, Hello::default())
        .await
        .expect("connect");
    let answerer = pipe::connect(
        &name,
        Hello {
            client: Some("tui".into()),
            draws: Some(vec!["consent".into(), "thread".into()]),
            ..Hello::default()
        },
    )
    .await
    .expect("connect");
    assert_eq!(
        *board.able.lock().unwrap(),
        vec!["tui".to_owned()],
        "only the one that draws consent"
    );
    drop(answerer);
    for _ in 0..200 {
        if board.able.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        board.able.lock().unwrap().is_empty(),
        "leaving takes it off the board"
    );
    drop(watcher);
    server.shutdown();
}

/// A late joiner gets the screen; nobody already attached is sent it again.
#[tokio::test]
async fn node_late_join_snapshot_goes_to_the_joiner_only() {
    let asked = Arc::new(AtomicUsize::new(0));
    let s = session(&asked);
    let hub = s.hub.clone();
    hub.publish(&declared_screen());
    hub.publish(&started(1));
    let name = unique("late");
    let server =
        pipe::serve_node(&name, Arc::new(Sessions::single(s)), Duration::ZERO).expect("listen");

    let mut early = pipe::connect(&name, hello(None)).await.expect("connect");
    let mut early_frames = Vec::new();
    while let Some(f) = tokio::time::timeout(Duration::from_millis(300), early.next_frame())
        .await
        .ok()
        .flatten()
    {
        early_frames.push(f);
    }
    let last_before = hub.last_seq();

    let mut late = pipe::connect(
        &name,
        Hello {
            since: last_before,
            ..Hello::default()
        },
    )
    .await
    .expect("connect");
    let snapshot = next(&mut late)
        .await
        .expect("the joiner is sent the screen");
    assert!(
        matches!(snapshot.event, AguiEvent::StateSnapshot { .. }),
        "{snapshot:?}"
    );
    assert_eq!(
        Some(snapshot.seq),
        last_before,
        "it takes no number of its own"
    );
    assert_eq!(hub.last_seq(), last_before, "nothing was published for it");

    hub.publish(&started(2));
    let after = next(&mut early)
        .await
        .expect("the early client sees the next turn");
    assert!(
        !matches!(after.event, AguiEvent::StateSnapshot { .. }),
        "the early client was not sent the joiner's snapshot: {after:?}"
    );
    assert_eq!(
        Some(after.seq),
        last_before.map(|s| s + 1),
        "and no number was skipped"
    );
    server.shutdown();
}

struct History;
impl ColdReplay for History {
    fn history(&self) -> HistoryFuture<'_> {
        Box::pin(async {
            vec![Frame {
                seq: 1,
                merged_from: None,
                event: AguiEvent::Custom {
                    name: "from-the-store".into(),
                    value: serde_json::Value::Null,
                },
            }]
        })
    }
}

/// Past the ring, a joiner gets the store's history in front of what the
/// ring still holds (harness decision 0006).
#[tokio::test]
async fn node_late_join_past_the_ring_falls_back_to_the_store() {
    let id = SessionId::new().to_string();
    let hub = Hub::with_capacity(&id, 2);
    for n in 0..5 {
        hub.publish(&started(n));
    }
    let asked = Arc::new(AtomicUsize::new(0));
    let mut s = NodeSession::new(id, hub.clone(), counting(&asked));
    s.cold = Some(Arc::new(History));
    let name = unique("cold");
    let server =
        pipe::serve_node(&name, Arc::new(Sessions::single(s)), Duration::ZERO).expect("listen");

    let mut client = pipe::connect(&name, Hello::default())
        .await
        .expect("connect");
    assert_eq!(
        client.ack().replay_too_old,
        None,
        "the store answered for the ring"
    );
    let first = next(&mut client).await.expect("history first");
    assert!(
        matches!(&first.event, AguiEvent::Custom { name, .. } if name == "from-the-store"),
        "{first:?}"
    );
    let ring: Vec<u64> = [next(&mut client).await, next(&mut client).await]
        .into_iter()
        .map(|f| f.expect("ring frame").seq)
        .collect();
    assert!(
        first.seq < ring[0],
        "history sits below the ring: {} vs {ring:?}",
        first.seq
    );
    server.shutdown();
}

/// A container's or pod's `serve` (a bridge secret set) lets in only its
/// node's bridge, whoever reaches the port (G80): a `/ws` Hello without the
/// secret, or with a wrong one, is refused; HTTP is refused outright; the
/// bridge connects.
#[tokio::test]
async fn a_containers_serve_admits_only_its_nodes_bridge() {
    let asked = Arc::new(AtomicUsize::new(0));
    let table = Arc::new(Sessions::new().with_bridge(Some("s3cret".to_owned())));
    table.insert(session(&asked));
    let server = http::serve_node(
        "127.0.0.1:0".parse().unwrap(),
        Arc::clone(&table),
        HttpConfig::default(),
    )
    .await
    .expect("bind");
    let ws = format!(
        "{}{}",
        server.base_url().replacen("http", "ws", 1),
        orrery_transport::listener::ws::PATH
    );
    for presented in [None, Some("wrong!")] {
        let hello = Hello {
            bridge: presented.map(str::to_owned),
            ..Hello::default()
        };
        let refused = orrery_transport::listener::ws::connect(&ws, hello, None)
            .await
            .err()
            .unwrap_or_else(|| panic!("{presented:?} got in"));
        assert!(
            refused.to_string().contains("only that node's bridge"),
            "{refused}"
        );
    }
    let page = http_client()
        .post(format!("{}/control", server.base_url()))
        .json(&serde_json::json!({ "t": "sessions.list" }))
        .send()
        .await
        .expect("answered");
    assert_eq!(page.status(), 403);
    let bridge = Hello {
        bridge: Some("s3cret".to_owned()),
        ..Hello::default()
    };
    orrery_transport::listener::ws::connect(&ws, bridge, None)
        .await
        .expect("the bridge connects");
    server.shutdown();
}

/// A terminal's refusals a client acts on reach it as codes, not only as words.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminals_refusals_carry_their_code() {
    use orrery_proto::terminal as t;
    struct Says(&'static str);
    impl orrery_transport::node::Terminals for Says {
        fn answer(
            &self,
            _: &serde_json::Value,
            _: Option<orrery_transport::node::Push>,
        ) -> Result<serde_json::Value, String> {
            Err(self.0.to_owned())
        }
        fn cwds(&self) -> Vec<std::path::PathBuf> {
            Vec::new()
        }
    }
    for (says, code) in [
        (t::NOT_ASKING_MESSAGE, Some("not_asking")),
        (t::ASKING_MESSAGE, Some("asking")),
        (t::MAY_BE_ASKING_MESSAGE, Some("may_be_asking")),
        (t::LEFT_UNKNOWN_MESSAGE, Some("left_unknown")),
        ("`t-1` takes no input", None),
    ] {
        let table = Sessions::new().with_terminals(Arc::new(Says(says)));
        let raw =
            serde_json::json!({ "t": "terminal.input", "id": "r1", "terminal": "t-1", "data": "" });
        let reply = table.node_request(&raw).await.expect("answered");
        let wire = serde_json::to_value(reply).unwrap();
        assert_eq!(wire["code"].as_str(), code, "{wire}");
        assert_eq!(wire["error"], says);
    }
}
