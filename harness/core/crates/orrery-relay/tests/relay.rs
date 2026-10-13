//! The relay in-process (platform plan 02 "done when"): a node dials out, two
//! clients attach to one of its sessions through the relay, a turn typed in
//! one shows in both, the other answers consent and the first sees it
//! settled. The node drops and dials again. The control plane is a mock: an
//! axum router with `/relay/verify` and `/relay/presence`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use base64::Engine as _;
use orrery_agui::{AguiEvent, Frame};
use orrery_proto::{
    Capability, ConsentAnswerKind, ConsentPrompt, Event, PromptId, ReqId, Request, Seq, SessionId,
    Subject, TurnId, UserInput,
};
use orrery_relay::link::{self, LinkConfig};
use orrery_relay::server::{self, RelayConfig};
use orrery_transport::auth::NodeKey;
use orrery_transport::frame::Hello;
use orrery_transport::listener::ws::{self, WsClient};
use orrery_transport::node::{NodeSession, Sessions};
use orrery_transport::{Hub, TransportError};

const RELAY_TOKEN: &str = "relay-secret";
const NODE_TOKEN: &str = "ocn_node";
const ALICE: &str = "occ_alice";
const MALLORY: &str = "occ_mallory";
/// A relay ticket for machine m-1, session `ticketed`.
const TICKET: &str = "occ_ticket";
const MACHINE: &str = "m-1";

type Presence = Arc<Mutex<Vec<(String, bool)>>>;

/// The control plane, as far as the relay asks it anything.
async fn mock_cloud(public_key: String) -> (String, Presence) {
    let presence: Presence = Arc::default();
    let seen = Arc::clone(&presence);
    let authed = |h: &HeaderMap| {
        h.get("authorization").and_then(|v| v.to_str().ok()) == Some(&format!("Bearer {RELAY_TOKEN}"))
    };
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
                        Some(ALICE) => serde_json::json!({ "account_id": "a-1", "scope": "client", "machine_id": null }),
                        Some(MALLORY) => serde_json::json!({ "account_id": "a-2", "scope": "client", "machine_id": null }),
                        Some(TICKET) => serde_json::json!({
                            "account_id": "a-1", "scope": "client", "machine_id": MACHINE, "session_id": "ticketed",
                        }),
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
                let seen = Arc::clone(&seen);
                async move {
                    if !authed(&h) {
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    seen.lock().unwrap().push((
                        b["machine_id"].as_str().unwrap_or_default().to_owned(),
                        b["online"].as_bool().unwrap_or_default(),
                    ));
                    Json(serde_json::json!({ "presence": "online" })).into_response()
                }
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (url, presence)
}

fn prompt_id() -> PromptId {
    PromptId::from_uuid(uuid::Uuid::from_u128(0x5eed))
}

/// A session whose turn asks for consent, and whose control surface records
/// the answer the way the kernel's does (first answer wins, announced).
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

struct World {
    relay: server::RelayServer,
    presence: Presence,
    session: NodeSession,
    link: link::Link,
    cfg: LinkConfig,
}

async fn world() -> World {
    world_on(None).await
}

/// The same world, the relay serving TLS itself from `(cert.pem, key.pem)`.
async fn world_on(tls: Option<(std::path::PathBuf, std::path::PathBuf)>) -> World {
    let key = Arc::new(NodeKey::generate().unwrap());
    let public = base64::engine::general_purpose::STANDARD.encode(key.public());
    let (cloud, presence) = mock_cloud(public).await;
    let mut cfg = RelayConfig::new(cloud, RELAY_TOKEN);
    cfg.ping = Duration::from_millis(200);
    let addr = "127.0.0.1:0".parse().unwrap();
    let relay = match &tls {
        Some((cert, key)) => server::serve_tls(addr, cfg, cert, key).await.unwrap(),
        None => server::serve(addr, cfg).await.unwrap(),
    };

    let session = asking_session();
    let sessions = Arc::new(Sessions::new());
    sessions.insert(session.clone());
    let cfg = LinkConfig {
        relay_url: relay.url(),
        machine_id: MACHINE.to_owned(),
        token: Arc::new(Mutex::new(NODE_TOKEN.to_owned())),
        key,
        sessions,
        tick: Duration::ZERO,
        reauth: None,
        on_hint: None,
        backoff: Duration::from_millis(50),
    };
    let link = link::spawn(cfg.clone());
    let r = relay.relay().clone();
    eventually("the node is online at the relay", || r.online() == vec![MACHINE.to_owned()]).await;
    World {
        relay,
        presence,
        session,
        link,
        cfg,
    }
}

fn client_url(w: &World) -> String {
    format!(
        "{}/client/{MACHINE}/{}",
        orrery_relay::cloud::ws_url(&w.relay.url()),
        w.session.id
    )
}

/// Two clients, one turn, consent answered from the other.
#[tokio::test]
async fn relay_two_clients_one_turn_consent_from_the_other() {
    let w = world().await;
    assert!(w.link.is_online());
    let presence = Arc::clone(&w.presence);
    eventually("presence online reported", || {
        presence.lock().unwrap().contains(&(MACHINE.to_owned(), true))
    })
    .await;

    // A: the token as a header. B: in the Hello, as a browser sends it.
    let mut a = ws::connect(&client_url(&w), Hello::default(), Some(ALICE))
        .await
        .expect("A attaches");
    assert_eq!(a.ack().session.as_deref(), Some(w.session.id.as_str()));
    let mut b = ws::connect(
        &client_url(&w),
        Hello {
            token: Some(ALICE.to_owned()),
            client: Some("phone".into()),
            draws: Some(vec!["consent".into()]),
            ..Hello::default()
        },
        None,
    )
    .await
    .expect("B attaches");
    eventually("both attached on the node", || w.session.hub.client_count() == 2).await;

    let session: SessionId = w.session.id.parse().unwrap();
    let answer = a
        .request(&Request::TurnSubmit {
            id: ReqId::new(),
            session,
            input: UserInput::text("ship it"),
        })
        .await
        .expect("A's turn is taken, and the reply comes back through the relay");
    assert_eq!(answer["submitted"], true);

    until(&mut a, "A sees its run start", |f| matches!(f.event, AguiEvent::RunStarted { .. })).await;
    until(&mut b, "B sees A's run start", |f| matches!(f.event, AguiEvent::RunStarted { .. })).await;
    let asked = until(&mut b, "B is asked", custom(orrery_agui::CONSENT_REQUEST)).await;
    let AguiEvent::Custom { value, .. } = &asked.event else { unreachable!() };
    assert_eq!(value["prompt"]["reason"], "write for: ship it");

    b.request(&Request::ConsentAnswer {
        id: ReqId::new(),
        prompt: prompt_id(),
        answer: ConsentAnswerKind::AllowOnce,
    })
    .await
    .expect("B answers");
    let settled = until(&mut a, "A sees it settled", custom(orrery_agui::CONSENT_RESOLVED)).await;
    let AguiEvent::Custom { value, .. } = &settled.event else { unreachable!() };
    assert_eq!(value["answer"], "allow-once");
    assert_eq!(value["by"], "user");

    // A second answer is refused, and the refusal comes back as a reply.
    let again = a
        .request(&Request::ConsentAnswer {
            id: ReqId::new(),
            prompt: prompt_id(),
            answer: ConsentAnswerKind::Deny,
        })
        .await;
    assert!(matches!(again, Err(TransportError::Refused(why)) if why.contains("already settled")));
}

/// Who may not attach: no token, an unknown one, another account's.
#[tokio::test]
async fn relay_refuses_strangers_by_name() {
    let w = world().await;
    let url = client_url(&w);
    let refused = |r: Result<WsClient, TransportError>| match r {
        Err(TransportError::Refused(why)) => why,
        Err(other) => panic!("a refusal, not {other:?}"),
        Ok(_) => panic!("let in"),
    };
    let why = refused(ws::connect(&url, Hello::default(), None).await);
    assert!(why.contains("orrery login"), "{why}");
    let why = refused(ws::connect(&url, Hello::default(), Some("occ_nobody")).await);
    assert!(why.contains("orrery login"), "{why}");
    let why = refused(ws::connect(&url, Hello::default(), Some(MALLORY)).await);
    assert!(why.contains("offline") && why.contains("orrery machines"), "{why}");
    let why = refused(
        ws::connect(
            &format!("{}/client/nope/x", orrery_relay::cloud::ws_url(&w.relay.url())),
            Hello::default(),
            Some(ALICE),
        )
        .await,
    );
    assert!(why.contains("`nope` is offline"), "{why}");
    // A node token is not a client's.
    let why = refused(ws::connect(&url, Hello::default(), Some(NODE_TOKEN)).await);
    assert!(why.contains("node token"), "{why}");
}

/// The node drops: the relay reports it offline and its clients' streams
/// end; the node dials again by itself, is reported online, and a client
/// re-attaches and carries on.
#[tokio::test]
async fn relay_node_drop_then_reconnect() {
    let w = world().await;
    let mut a = ws::connect(&client_url(&w), Hello::default(), Some(ALICE))
        .await
        .expect("attach");
    assert!(w.relay.relay().disconnect(MACHINE));

    let ended = tokio::time::timeout(Duration::from_secs(5), async {
        while a.next_frame().await.is_some() {}
    })
    .await;
    assert!(ended.is_ok(), "the client's stream ends with the node");
    let presence = Arc::clone(&w.presence);
    eventually("offline reported", || {
        presence.lock().unwrap().contains(&(MACHINE.to_owned(), false))
    })
    .await;
    eventually("online reported again", || {
        presence
            .lock()
            .unwrap()
            .iter()
            .filter(|p| *p == &(MACHINE.to_owned(), true))
            .count()
            == 2
    })
    .await;
    assert!(w.link.is_online());

    let mut again = ws::connect(&client_url(&w), Hello::default(), Some(ALICE))
        .await
        .expect("re-attach after the node came back");
    eventually("attached", || w.session.hub.client_count() == 1).await;
    w.session.hub.publish(&Event::TurnStarted {
        seq: Seq(1),
        turn: TurnId::new(),
    });
    until(&mut again, "frames flow again", |f| matches!(f.event, AguiEvent::RunStarted { .. })).await;
    drop(w.cfg);
}

/// A node whose key does not match its machine's paired key is turned away
/// at the challenge.
#[tokio::test]
async fn relay_refuses_a_node_with_the_wrong_key() {
    let w = world().await;
    w.link.stop();
    let mut cfg = w.cfg.clone();
    cfg.key = Arc::new(NodeKey::generate().unwrap());
    let r = w.relay.relay().clone();
    eventually("the first link is gone", || r.online().is_empty()).await;
    let impostor = link::spawn(cfg);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(!impostor.is_online());
    assert!(r.online().is_empty());
}

/// A token named on the upgrade is checked before the WebSocket opens: a
/// refused token or an offline machine is an HTTP answer saying what to do,
/// never an open socket that closes at once (found running the stack,
/// `docs/stack-walkthrough.md`).
#[tokio::test]
async fn relay_checks_a_header_token_before_the_upgrade() {
    use tokio_tungstenite::tungstenite::{self, client::IntoClientRequest as _};
    let w = world().await;
    let status_of = |url: String, token: &'static str| async move {
        let mut req = url.into_client_request().unwrap();
        req.headers_mut()
            .insert("authorization", format!("Bearer {token}").parse().unwrap());
        match tokio_tungstenite::connect_async(req).await {
            Err(tungstenite::Error::Http(r)) => {
                let body = String::from_utf8_lossy(r.body().as_deref().unwrap_or_default()).into_owned();
                (r.status().as_u16(), body)
            }
            Err(e) => panic!("an HTTP refusal, not {e}"),
            Ok(_) => (101, String::new()),
        }
    };
    let (status, body) = status_of(client_url(&w), "occ_nobody").await;
    assert_eq!(status, 401, "{body}");
    assert!(body.contains("orrery login"), "{body}");
    let (status, body) = status_of(client_url(&w), NODE_TOKEN).await;
    assert_eq!(status, 403, "{body}");
    let offline = format!("{}/client/nope/x", orrery_relay::cloud::ws_url(&w.relay.url()));
    let (status, body) = status_of(offline, ALICE).await;
    assert_eq!(status, 503, "{body}");
    assert!(body.contains("`nope` is offline"), "{body}");
    // Let in: the upgrade happens.
    let (status, _) = status_of(client_url(&w), ALICE).await;
    assert_eq!(status, 101);
}

/// A relay ticket (`POST /relay/ticket` on the control plane) opens its one
/// machine and session, nothing else: what a browser uses instead of pairing.
#[tokio::test]
async fn a_relay_ticket_opens_its_session_only() {
    let w = world().await;
    let base = orrery_relay::cloud::ws_url(&w.relay.url());
    let refused = |r: Result<WsClient, TransportError>| match r {
        Err(TransportError::Refused(why)) => why,
        Err(other) => panic!("a refusal, not {other:?}"),
        Ok(_) => panic!("let in"),
    };
    // Another session on the right machine: refused before the upgrade.
    let why = refused(ws::connect(&client_url(&w), Hello::default(), Some(TICKET)).await);
    assert!(why.contains("opens session `ticketed`"), "{why}");
    // In the Hello (a browser): refused after it, same words.
    let why = refused(
        ws::connect(
            &client_url(&w),
            Hello {
                token: Some(TICKET.to_owned()),
                ..Hello::default()
            },
            None,
        )
        .await,
    );
    assert!(why.contains("opens session `ticketed`"), "{why}");
    // Its own session: past the relay, to the node.
    match ws::connect(&format!("{base}/client/{MACHINE}/ticketed"), Hello::default(), Some(TICKET)).await {
        Ok(_) => {}
        Err(TransportError::Refused(why)) => assert!(!why.contains("ticket"), "the relay let it through: {why}"),
        Err(other) => panic!("{other:?}"),
    }
}

/// The relay serving TLS itself (`RELAY_TLS_CERT` / `RELAY_TLS_KEY`) with a
/// dev certificate: the node dials `wss://`, a client attaches over `wss://`,
/// both trusting the dev CA through `ORRERY_TLS_CA`, and a turn with consent
/// goes through (release-readiness §2, "built-in TLS").
#[tokio::test]
async fn relay_serves_tls_itself_node_and_client_over_wss() {
    let dir = std::env::temp_dir().join(format!("orrery-relay-tls-{}", uuid::Uuid::new_v4()));
    orrery_relay::devcert::write(&dir, &["localhost".to_owned(), "127.0.0.1".to_owned()]).expect("dev cert");
    // SAFETY: std's environment lock serialises this with every other read in
    // the process; no foreign code reads the environment here. Only this test
    // dials `wss://`, and the plain-`ws` tests do not care what it names.
    unsafe { std::env::set_var("ORRERY_TLS_CA", dir.join("ca.pem")) };

    let w = world_on(Some((dir.join("cert.pem"), dir.join("key.pem")))).await;
    assert!(w.relay.url().starts_with("https://"));
    let link = &w.link;
    eventually("the node joined over wss://", || link.is_online()).await;
    let url = client_url(&w);
    assert!(url.starts_with("wss://"), "{url}");

    let mut a = ws::connect(&url, Hello::default(), Some(ALICE)).await.expect("A attaches over wss://");
    let mut b = ws::connect(&url, Hello::default(), Some(ALICE)).await.expect("B attaches over wss://");
    eventually("both attached on the node", || w.session.hub.client_count() == 2).await;
    let session: SessionId = w.session.id.parse().unwrap();
    let answer = a
        .request(&Request::TurnSubmit {
            id: ReqId::new(),
            session,
            input: UserInput::text("over tls"),
        })
        .await
        .expect("the turn is taken");
    assert_eq!(answer["submitted"], true);
    let asked = until(&mut b, "B is asked", custom(orrery_agui::CONSENT_REQUEST)).await;
    let AguiEvent::Custom { value, .. } = &asked.event else { unreachable!() };
    assert_eq!(value["prompt"]["reason"], "write for: over tls");
    b.request(&Request::ConsentAnswer {
        id: ReqId::new(),
        prompt: prompt_id(),
        answer: ConsentAnswerKind::AllowOnce,
    })
    .await
    .expect("B answers");
    until(&mut a, "A sees it settled", custom(orrery_agui::CONSENT_RESOLVED)).await;

    // Plain `ws://` to a TLS port is not a WebSocket: it fails, it does not hang.
    let plain = url.replacen("wss://", "ws://", 1);
    let r = tokio::time::timeout(Duration::from_secs(5), ws::connect(&plain, Hello::default(), Some(ALICE))).await;
    assert!(matches!(r, Ok(Err(_))), "plain ws to a TLS relay fails fast");
    let _ = std::fs::remove_dir_all(&dir);
}
