//! Pooled relays (platform plan 13, decision 0015 §6): two relay replicas in
//! one process and a mock control plane that keeps presence the way Cloud
//! does. A client that lands on the replica without the node is carried to
//! the one with it; the node moves and its clients re-attach; a revoke on the
//! holder reaches a client carried from the other; a relay of one routes
//! nothing to a peer.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use base64::Engine as _;
use futures_util::{SinkExt as _, StreamExt as _};
use orrery_agui::{AguiEvent, Frame};
use orrery_proto::{
    Capability, ConsentAnswerKind, ConsentPrompt, Event, PromptId, ReqId, Request, Seq, SessionId,
    Subject, TurnId, UserInput,
};
use orrery_relay::link::{self, LinkConfig};
use orrery_relay::server::{self, RelayConfig, RelayServer};
use orrery_transport::auth::NodeKey;
use orrery_transport::frame::Hello;
use orrery_transport::listener::ws::{self, WsClient};
use orrery_transport::node::{NodeSession, Sessions};
use orrery_transport::{Hub, TransportError};
use tokio_tungstenite::tungstenite::{self, Message, client::IntoClientRequest as _};

const RELAY_TOKEN: &str = "relay-secret";
const NODE_TOKEN: &str = "ocn_node";
const ALICE: &str = "occ_alice";
const MACHINE: &str = "m-1";

/// What the mock control plane knows: who holds the machine, and how often
/// it was asked where it is.
#[derive(Default)]
struct Board {
    /// (relay_id, internal_url, online).
    holder: Option<(Option<String>, Option<String>, bool)>,
    located: usize,
}

type Shared = Arc<Mutex<Board>>;

/// `/relay/verify`, `/relay/presence` (the latest replica to say online holds
/// the machine; an offline from another is ignored) and `/relay/locate`.
async fn mock_cloud(public_key: String) -> (String, Shared) {
    let board: Shared = Arc::default();
    let authed = |h: &HeaderMap| {
        h.get("authorization").and_then(|v| v.to_str().ok())
            == Some(&format!("Bearer {RELAY_TOKEN}"))
    };
    let (b1, b2) = (Arc::clone(&board), Arc::clone(&board));
    let app = axum::Router::new()
        .route(
            "/api/v1/relay/verify",
            post(move |h: HeaderMap, Json(b): Json<serde_json::Value>| {
                let public_key = public_key.clone();
                async move {
                    if !authed(&h) {
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    let body = match b["token"].as_str() {
                        Some(NODE_TOKEN) => serde_json::json!({
                            "account_id": "a-1", "scope": "node", "machine_id": MACHINE, "public_key": public_key,
                        }),
                        Some(ALICE) => serde_json::json!({ "account_id": "a-1", "user_id": "a-1", "scope": "client" }),
                        _ => {
                            return (
                                StatusCode::UNAUTHORIZED,
                                Json(serde_json::json!({ "error": "unauthorized", "message": "unknown token" })),
                            )
                                .into_response();
                        }
                    };
                    Json(body).into_response()
                }
            }),
        )
        .route(
            "/api/v1/relay/presence",
            post(move |h: HeaderMap, Json(b): Json<serde_json::Value>| {
                let board = Arc::clone(&b1);
                async move {
                    if !authed(&h) {
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    let id = b["relay_id"].as_str().map(str::to_owned);
                    let url = b["internal_url"].as_str().map(str::to_owned);
                    let online = b["online"].as_bool().unwrap_or_default();
                    let mut board = board.lock().unwrap();
                    let held_by = board.holder.as_ref().and_then(|h| h.0.clone());
                    let same = held_by.is_none() || held_by == id;
                    let mut replaced = None;
                    if online {
                        if !same {
                            replaced = board.holder.as_ref().and_then(|h| h.1.clone());
                        }
                        board.holder = Some((id, url, true));
                    } else if same && let Some(h) = board.holder.as_mut() {
                        h.2 = false;
                    }
                    Json(serde_json::json!({ "presence": "online", "replaced": replaced }))
                        .into_response()
                }
            }),
        )
        .route(
            "/api/v1/relay/locate",
            post(move |h: HeaderMap, Json(b): Json<serde_json::Value>| {
                let board = Arc::clone(&b2);
                async move {
                    if !authed(&h) {
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    let mut board = board.lock().unwrap();
                    board.located += 1;
                    if b["machine_id"] != MACHINE {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    let (relay_id, url, online) = board.holder.clone().unwrap_or((None, None, false));
                    Json(serde_json::json!({
                        "account_id": "a-1", "online": online, "relay_id": relay_id, "internal_url": url,
                    }))
                    .into_response()
                }
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (url, board)
}

/// A relay replica named `id`, pooled when `pooled`.
async fn replica(cloud: &str, id: &str, pooled: bool) -> RelayServer {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut cfg = RelayConfig::new(cloud, RELAY_TOKEN);
    cfg.ping = Duration::from_millis(200);
    if pooled {
        cfg.relay_id = Some(id.to_owned());
        cfg.internal_url = Some(format!("http://{addr}"));
        cfg.peer_secret = Some("peers-only".into());
    }
    server::serve(addr, cfg).await.unwrap()
}

fn prompt_id() -> PromptId {
    PromptId::from_uuid(uuid::Uuid::from_u128(0x5eed))
}

/// A session whose turn asks for consent; the answer is announced settled.
fn asking_session() -> NodeSession {
    let id = SessionId::new().to_string();
    let hub = Hub::new(&id);
    let on = hub.clone();
    let control = move |request: Request| -> Result<serde_json::Value, TransportError> {
        match request {
            Request::TurnSubmit { input, .. } => {
                on.publish(&Event::TurnStarted {
                    seq: Seq(1),
                    turn: TurnId::new(),
                });
                on.publish(&Event::ConsentRequest {
                    seq: Seq(2),
                    prompt: ConsentPrompt {
                        id: prompt_id(),
                        subject: Subject::Ext("builtin".parse().expect("ext id")),
                        capabilities: Vec::<Capability>::new(),
                        reason: format!("write for: {}", input.text),
                        rule: None,
                        surface: None,
                    },
                    deadline_ms: 60_000,
                });
                Ok(serde_json::json!({ "submitted": true }))
            }
            Request::ConsentAnswer { prompt, answer, .. } => {
                if !on.answer(prompt, answer) {
                    return Err(TransportError::Refused("already settled".into()));
                }
                on.consent_resolved(&prompt.to_string());
                Ok(serde_json::json!({ "answered": true }))
            }
            _ => Ok(serde_json::Value::Null),
        }
    };
    NodeSession::new(id, hub, Arc::new(control))
}

async fn eventually(what: &str, mut ok: impl FnMut() -> bool) {
    for _ in 0..500 {
        if ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never: {what}");
}

async fn until(client: &mut WsClient, what: &str, pick: impl Fn(&Frame) -> bool) -> Frame {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), client.next_frame())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
            .unwrap_or_else(|| panic!("closed before {what}"));
        if pick(&frame) {
            return frame;
        }
    }
}

fn custom(name: &'static str) -> impl Fn(&Frame) -> bool {
    move |f| matches!(&f.event, AguiEvent::Custom { name: n, .. } if n == name)
}

struct Pool {
    a: RelayServer,
    b: RelayServer,
    board: Shared,
    key: Arc<NodeKey>,
    session: NodeSession,
    sessions: Arc<Sessions>,
}

impl Pool {
    fn link_to(&self, relay: &RelayServer) -> link::Link {
        link::spawn(LinkConfig {
            relay_url: relay.url(),
            machine_id: MACHINE.to_owned(),
            token: Arc::new(Mutex::new(NODE_TOKEN.to_owned())),
            key: Arc::clone(&self.key),
            sessions: Arc::clone(&self.sessions),
            tick: Duration::ZERO,
            reauth: None,
            on_hint: None,
            pending: None,
            backoff: Duration::from_millis(50),
        })
    }

    fn client_url(&self, relay: &RelayServer) -> String {
        format!(
            "{}/client/{MACHINE}/{}",
            orrery_relay::cloud::ws_url(&relay.url()),
            self.session.id
        )
    }

    fn held_by(&self) -> Option<String> {
        self.board
            .lock()
            .unwrap()
            .holder
            .clone()
            .filter(|h| h.2)
            .and_then(|h| h.0)
    }
}

async fn pool(pooled: bool) -> Pool {
    let key = Arc::new(NodeKey::generate().unwrap());
    let public = base64::engine::general_purpose::STANDARD.encode(key.public());
    let (cloud, board) = mock_cloud(public).await;
    let a = replica(&cloud, "relay-a", pooled).await;
    let b = replica(&cloud, "relay-b", pooled).await;
    let session = asking_session();
    let sessions = Arc::new(Sessions::new());
    sessions.insert(session.clone());
    Pool {
        a,
        b,
        board,
        key,
        session,
        sessions,
    }
}

type Raw =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn raw(url: &str, token: &str) -> Raw {
    let mut req = url.into_client_request().unwrap();
    req.headers_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    tokio_tungstenite::connect_async(req)
        .await
        .expect("upgraded")
        .0
}

async fn close_of(ws: &mut Raw) -> (u16, String) {
    let read = async {
        while let Some(message) = ws.next().await {
            match message {
                Ok(Message::Close(Some(f))) => return (u16::from(f.code), f.reason.into_owned()),
                Ok(Message::Close(None)) => return (1005, String::new()),
                Ok(_) => {}
                Err(e) => panic!("closed without a frame: {e}"),
            }
        }
        panic!("ended without a close frame")
    };
    tokio::time::timeout(Duration::from_secs(5), read)
        .await
        .expect("the socket closes")
}

/// A client on B reaches the node on A, takes a turn, and answers its
/// consent; the reply and the frames come back through both replicas.
#[tokio::test]
async fn pool_a_client_on_one_replica_reaches_the_node_on_the_other() {
    let p = pool(true).await;
    let _link = p.link_to(&p.a);
    eventually("A holds the machine", || {
        p.held_by().as_deref() == Some("relay-a")
    })
    .await;
    assert!(p.b.relay().online().is_empty());

    let mut c = ws::connect(&p.client_url(&p.b), Hello::default(), Some(ALICE))
        .await
        .expect("attached through B");
    assert_eq!(c.ack().session.as_deref(), Some(p.session.id.as_str()));
    eventually("the client is on the node", || {
        p.session.hub.client_count() == 1
    })
    .await;

    let session: SessionId = p.session.id.parse().unwrap();
    let answer = c
        .request(&Request::TurnSubmit {
            id: ReqId::new(),
            session,
            input: UserInput::text("ship it"),
        })
        .await
        .expect("the reply comes back through B");
    assert_eq!(answer["submitted"], true);
    until(
        &mut c,
        "the consent prompt",
        custom(orrery_agui::CONSENT_REQUEST),
    )
    .await;
    c.request(&Request::ConsentAnswer {
        id: ReqId::new(),
        prompt: prompt_id(),
        answer: ConsentAnswerKind::AllowOnce,
    })
    .await
    .expect("answered through B");
    let settled = until(&mut c, "settled", custom(orrery_agui::CONSENT_RESOLVED)).await;
    let AguiEvent::Custom { value, .. } = &settled.event else {
        unreachable!()
    };
    assert_eq!(value["answer"], "allow-once");

    // A stranger to the pool is not let into `/internal`.
    let url = format!(
        "{}/internal/client/{MACHINE}/{}",
        orrery_relay::cloud::ws_url(&p.a.url()),
        p.session.id
    );
    let mut req = url.into_client_request().unwrap();
    req.headers_mut()
        .insert(server::PEER_HEADER, "1.forged".parse().unwrap());
    req.headers_mut()
        .insert("x-orrery-account", "a-1".parse().unwrap());
    match tokio_tungstenite::connect_async(req).await {
        Err(tungstenite::Error::Http(r)) => assert_eq!(r.status().as_u16(), 401),
        other => panic!("refused, not {other:?}"),
    }
}

/// The node moves from A to B: the client carried to A loses its stream and
/// attaches again (here through A, carried to B now), and frames flow.
#[tokio::test]
async fn pool_the_node_moves_and_its_clients_reattach() {
    let p = pool(true).await;
    let on_a = p.link_to(&p.a);
    eventually("A holds the machine", || {
        p.held_by().as_deref() == Some("relay-a")
    })
    .await;
    let mut c = ws::connect(&p.client_url(&p.b), Hello::default(), Some(ALICE))
        .await
        .expect("attached through B");
    eventually("on the node", || p.session.hub.client_count() == 1).await;

    on_a.stop();
    let _on_b = p.link_to(&p.b);
    let ended = tokio::time::timeout(Duration::from_secs(5), async {
        while c.next_frame().await.is_some() {}
    })
    .await;
    assert!(
        ended.is_ok(),
        "the carried client's stream ends with the move"
    );
    eventually("B holds the machine", || {
        p.held_by().as_deref() == Some("relay-b")
    })
    .await;
    assert_eq!(p.b.relay().online(), vec![MACHINE.to_owned()]);
    assert!(p.a.relay().online().is_empty());

    let mut again = ws::connect(&p.client_url(&p.a), Hello::default(), Some(ALICE))
        .await
        .expect("attached again, through A to B");
    eventually("on the node again", || p.session.hub.client_count() == 1).await;
    p.session.hub.publish(&Event::TurnStarted {
        seq: Seq(1),
        turn: TurnId::new(),
    });
    until(&mut again, "frames flow again", |f| {
        matches!(f.event, AguiEvent::RunStarted { .. })
    })
    .await;
}

/// A replica that still thinks it holds the node (its socket half-open) is
/// told to let go when the node shows up on another.
#[tokio::test]
async fn pool_the_replica_that_held_a_moved_node_lets_go() {
    let p = pool(true).await;
    // A node socket to A by hand, which never dials again.
    let mut old = raw(
        &format!("{}/node", orrery_relay::cloud::ws_url(&p.a.url())),
        NODE_TOKEN,
    )
    .await;
    let challenge: serde_json::Value = match old.next().await {
        Some(Ok(Message::Text(t))) => serde_json::from_str(&t).unwrap(),
        other => panic!("a challenge, not {other:?}"),
    };
    let nonce = challenge["nonce"].as_str().unwrap();
    let signature = base64::engine::general_purpose::STANDARD.encode(
        p.key
            .sign(orrery_relay::challenge_message(MACHINE, nonce).as_bytes()),
    );
    old.send(Message::Text(
        serde_json::json!({ "t": "auth", "signature": signature }).to_string(),
    ))
    .await
    .unwrap();
    eventually("A holds the machine", || {
        p.held_by().as_deref() == Some("relay-a")
    })
    .await;

    let _on_b = p.link_to(&p.b);
    let (code, why) = close_of(&mut old).await;
    assert_eq!(code, 1012, "{why}");
    eventually("A let go", || p.a.relay().online().is_empty()).await;
    assert_eq!(p.held_by().as_deref(), Some("relay-b"));
}

/// Revoking the machine on the replica that holds it closes a client
/// carried there from the other, with the holder's code and reason.
#[tokio::test]
async fn pool_a_revoke_on_the_holder_reaches_a_carried_client() {
    let p = pool(true).await;
    let _link = p.link_to(&p.a);
    eventually("A holds the machine", || {
        p.held_by().as_deref() == Some("relay-a")
    })
    .await;
    let mut c = raw(&p.client_url(&p.b), ALICE).await;
    c.send(Message::Text(
        serde_json::to_string(&Hello::default()).unwrap(),
    ))
    .await
    .unwrap();
    eventually("on the node", || p.session.hub.client_count() == 1).await;

    let r = reqwest::Client::new()
        .post(format!("{}/revoke", p.a.url()))
        .bearer_auth(RELAY_TOKEN)
        .json(&serde_json::json!({ "machine_id": MACHINE }))
        .send()
        .await
        .unwrap();
    let body: serde_json::Value = r.json().await.unwrap();
    assert_eq!(body["closed"], 2, "the node and the carried client: {body}");
    let (code, why) = close_of(&mut c).await;
    assert_eq!(code, server::CLOSE_REVOKED, "{why}");
    assert!(why.starts_with("token_revoked"), "{why}");
}

/// No `--internal-url`: a relay of one. It never asks where a machine is,
/// refuses a client whose node is elsewhere as offline, and has no
/// `/internal`.
#[tokio::test]
async fn pool_a_relay_of_one_routes_nothing_to_a_peer() {
    let p = pool(false).await;
    let _link = p.link_to(&p.a);
    let a = p.a.relay().clone();
    eventually("A has the node", || a.online() == vec![MACHINE.to_owned()]).await;

    let refused = ws::connect(&p.client_url(&p.b), Hello::default(), Some(ALICE)).await;
    let Err(e) = refused else {
        panic!("refused on B")
    };
    assert!(e.to_string().contains("is offline"), "{e}");
    assert_eq!(p.board.lock().unwrap().located, 0, "never asked");

    let r = reqwest::Client::new()
        .post(format!("{}/internal/disconnect", p.a.url()))
        .json(&serde_json::json!({ "machine_id": MACHINE }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 401);
    assert_eq!(a.online(), vec![MACHINE.to_owned()]);

    // The one replica still serves its own node's clients.
    ws::connect(&p.client_url(&p.a), Hello::default(), Some(ALICE))
        .await
        .expect("attached on A");
}
