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
/// A token only the limits test presents: the mock counts how often it is asked.
const JUNK: &str = "occ_junk";
static JUNK_ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Tokens starting with this are Alice's (account a-1) until [`REVOKED`] names them.
const REVOCABLE: &str = "occ_rev_";
/// What the mock control plane has revoked.
static REVOKED: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// A token that expires a second after each answer; the mock counts the asks.
const BRIEF: &str = "occ_brief";
static BRIEF_ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

type Presence = Arc<Mutex<Vec<(String, bool)>>>;

/// The control plane, as far as the relay asks it anything.
async fn mock_cloud(public_key: String) -> (String, Presence) {
    let presence: Presence = Arc::default();
    let seen = Arc::clone(&presence);
    let authed = |h: &HeaderMap| {
        h.get("authorization").and_then(|v| v.to_str().ok())
            == Some(&format!("Bearer {RELAY_TOKEN}"))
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
                    if b["token"] == JUNK {
                        JUNK_ASKED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    }
                    let token = b["token"].as_str().unwrap_or_default();
                    let revoked = REVOKED.lock().unwrap().iter().any(|t| t == token);
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_secs();
                    let body = match b["token"].as_str() {
                        Some(t) if t.starts_with(REVOCABLE) && !revoked => {
                            serde_json::json!({ "account_id": "a-1", "scope": "client", "machine_id": null })
                        }
                        Some(BRIEF) => {
                            BRIEF_ASKED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            serde_json::json!({ "account_id": "a-1", "scope": "client", "machine_id": null, "expires_at": now + 1 })
                        }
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
    world_full(tls, server::Limits::default()).await
}

/// The same world, the relay holding to `limits`.
async fn world_full(
    tls: Option<(std::path::PathBuf, std::path::PathBuf)>,
    limits: server::Limits,
) -> World {
    let key = Arc::new(NodeKey::generate().unwrap());
    let public = base64::engine::general_purpose::STANDARD.encode(key.public());
    let (cloud, presence) = mock_cloud(public).await;
    let mut cfg = RelayConfig::new(cloud, RELAY_TOKEN);
    cfg.ping = Duration::from_millis(200);
    cfg.limits = limits;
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
        pending: None,
        backoff: Duration::from_millis(50),
    };
    let link = link::spawn(cfg.clone());
    let r = relay.relay().clone();
    eventually("the node is online at the relay", || {
        r.online() == vec![MACHINE.to_owned()]
    })
    .await;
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
        presence
            .lock()
            .unwrap()
            .contains(&(MACHINE.to_owned(), true))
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
    eventually("both attached on the node", || {
        w.session.hub.client_count() == 2
    })
    .await;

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

    until(&mut a, "A sees its run start", |f| {
        matches!(f.event, AguiEvent::RunStarted { .. })
    })
    .await;
    until(&mut b, "B sees A's run start", |f| {
        matches!(f.event, AguiEvent::RunStarted { .. })
    })
    .await;
    let asked = until(&mut b, "B is asked", custom(orrery_agui::CONSENT_REQUEST)).await;
    let AguiEvent::Custom { value, .. } = &asked.event else {
        unreachable!()
    };
    assert_eq!(value["prompt"]["reason"], "write for: ship it");

    b.request(&Request::ConsentAnswer {
        id: ReqId::new(),
        prompt: prompt_id(),
        answer: ConsentAnswerKind::AllowOnce,
    })
    .await
    .expect("B answers");
    let settled = until(
        &mut a,
        "A sees it settled",
        custom(orrery_agui::CONSENT_RESOLVED),
    )
    .await;
    let AguiEvent::Custom { value, .. } = &settled.event else {
        unreachable!()
    };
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
    assert!(
        why.contains("offline") && why.contains("orrery machines"),
        "{why}"
    );
    let why = refused(
        ws::connect(
            &format!(
                "{}/client/nope/x",
                orrery_relay::cloud::ws_url(&w.relay.url())
            ),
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
        presence
            .lock()
            .unwrap()
            .contains(&(MACHINE.to_owned(), false))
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
    until(&mut again, "frames flow again", |f| {
        matches!(f.event, AguiEvent::RunStarted { .. })
    })
    .await;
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

/// A second node socket for a machine whose socket is live is refused before
/// the upgrade (platform decision 0025 §3: a copied home, a cloned VM), and
/// the first keeps the machine.
#[tokio::test]
async fn relay_refuses_a_second_live_node_socket() {
    let w = world().await;
    let url = format!("{}/node", w.relay.url().replacen("http", "ws", 1));
    let Err((status, body)) = raw_as(&url, NODE_TOKEN, None).await else {
        panic!("refused before the upgrade");
    };
    assert_eq!(status, 409, "{body}");
    assert!(
        body.contains("key_in_use") && body.contains("--force"),
        "{body}"
    );
    assert!(w.link.is_online());
    assert_eq!(w.relay.relay().online(), vec![MACHINE.to_owned()]);
    drop(w.cfg);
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
                let body =
                    String::from_utf8_lossy(r.body().as_deref().unwrap_or_default()).into_owned();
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
    let offline = format!(
        "{}/client/nope/x",
        orrery_relay::cloud::ws_url(&w.relay.url())
    );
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
    match ws::connect(
        &format!("{base}/client/{MACHINE}/ticketed"),
        Hello::default(),
        Some(TICKET),
    )
    .await
    {
        Ok(_) => {}
        Err(TransportError::Refused(why)) => {
            assert!(!why.contains("ticket"), "the relay let it through: {why}")
        }
        Err(other) => panic!("{other:?}"),
    }
    // Single use (security review L4): spent on the socket it opened, the
    // relay refuses it from its cache, not only the control plane.
    let why = refused(
        ws::connect(
            &format!("{base}/client/{MACHINE}/ticketed"),
            Hello::default(),
            Some(TICKET),
        )
        .await,
    );
    assert!(why.contains("not accepted"), "{why}");
}

/// The relay serving TLS itself (`RELAY_TLS_CERT` / `RELAY_TLS_KEY`) with a
/// dev certificate: the node dials `wss://`, a client attaches over `wss://`,
/// both trusting the dev CA through `ORRERY_TLS_CA`, and a turn with consent
/// goes through (release-readiness §2, "built-in TLS").
#[tokio::test]
async fn relay_serves_tls_itself_node_and_client_over_wss() {
    let dir = std::env::temp_dir().join(format!("orrery-relay-tls-{}", uuid::Uuid::new_v4()));
    orrery_relay::devcert::write(&dir, &["localhost".to_owned(), "127.0.0.1".to_owned()])
        .expect("dev cert");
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

    let mut a = ws::connect(&url, Hello::default(), Some(ALICE))
        .await
        .expect("A attaches over wss://");
    let mut b = ws::connect(&url, Hello::default(), Some(ALICE))
        .await
        .expect("B attaches over wss://");
    eventually("both attached on the node", || {
        w.session.hub.client_count() == 2
    })
    .await;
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
    let AguiEvent::Custom { value, .. } = &asked.event else {
        unreachable!()
    };
    assert_eq!(value["prompt"]["reason"], "write for: over tls");
    b.request(&Request::ConsentAnswer {
        id: ReqId::new(),
        prompt: prompt_id(),
        answer: ConsentAnswerKind::AllowOnce,
    })
    .await
    .expect("B answers");
    until(
        &mut a,
        "A sees it settled",
        custom(orrery_agui::CONSENT_RESOLVED),
    )
    .await;

    // Plain `ws://` to a TLS port is not a WebSocket: it fails, it does not hang.
    let plain = url.replacen("wss://", "ws://", 1);
    let r = tokio::time::timeout(
        Duration::from_secs(5),
        ws::connect(&plain, Hello::default(), Some(ALICE)),
    )
    .await;
    assert!(
        matches!(r, Ok(Err(_))),
        "plain ws to a TLS relay fails fast"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Behind the one-image compose the relay reaches the cloud on a private
/// address; `/info` must tell clients the public one (`orrery login <relay>`).
#[tokio::test]
async fn info_names_the_public_cloud_when_one_is_set() {
    let info = |cfg: RelayConfig| async move {
        let running = server::serve("127.0.0.1:0".parse().unwrap(), cfg)
            .await
            .unwrap();
        let url = format!("http://{}", running.addr());
        let got = orrery_relay::cloud::relay_info(&url).await.unwrap();
        running.shutdown();
        got.cloud_url
    };
    let plain = RelayConfig::new("http://cloud:8787", RELAY_TOKEN);
    assert_eq!(info(plain.clone()).await, "http://cloud:8787");
    let mut public = plain;
    public.public_cloud_url = Some("https://orrery.example".into());
    assert_eq!(info(public).await, "https://orrery.example");
}

/// Makes [`asking_session`]s for `sessions.new`.
struct Factory;

impl orrery_transport::node::SessionFactory for Factory {
    fn create(&self) -> Result<NodeSession, String> {
        Ok(asking_session())
    }
}

/// A relay and a node linked to it, holding `sessions`.
async fn linked(
    sessions: Arc<Sessions>,
    pending: Option<link::Pending>,
) -> (server::RelayServer, link::Link) {
    let key = Arc::new(NodeKey::generate().unwrap());
    let public = base64::engine::general_purpose::STANDARD.encode(key.public());
    let (cloud, _) = mock_cloud(public).await;
    let relay = server::serve(
        "127.0.0.1:0".parse().unwrap(),
        RelayConfig::new(cloud, RELAY_TOKEN),
    )
    .await
    .unwrap();
    let link = link::spawn(LinkConfig {
        relay_url: relay.url(),
        machine_id: MACHINE.to_owned(),
        token: Arc::new(Mutex::new(NODE_TOKEN.to_owned())),
        key,
        sessions,
        tick: Duration::ZERO,
        reauth: None,
        on_hint: None,
        pending,
        backoff: Duration::from_millis(50),
    });
    let r = relay.relay().clone();
    eventually("the node is online at the relay", || {
        r.online() == vec![MACHINE.to_owned()]
    })
    .await;
    (relay, link)
}

/// Found on the stack: a container node holds no session until the first
/// `sessions.new`, and a client that named none was refused ("holds no
/// session yet") before it could ask for one; the socket closed (1005).
#[tokio::test]
async fn sessions_new_through_the_relay_on_a_node_with_no_session() {
    let sessions = Arc::new(Sessions::new().with_factory(Arc::new(Factory)));
    let (relay, _link) = linked(Arc::clone(&sessions), None).await;
    let url = format!(
        "{}/client/{MACHINE}",
        orrery_relay::cloud::ws_url(&relay.url())
    );
    let client = ws::connect(&url, Hello::default(), Some(ALICE))
        .await
        .expect("let in on no session");
    assert_eq!(client.ack().session, None);
    let (_frames, requests) = client.into_split();
    let made = requests
        .raw(serde_json::json!({ "t": "sessions.new", "id": "r1" }))
        .await
        .expect("sessions.new is answered through the relay");
    let id = made["id"]
        .as_str()
        .expect("the new session's id")
        .to_owned();
    assert!(sessions.find(Some(&id)).is_ok());
    // A session request on that connection says what to do.
    let why = requests
        .request(&Request::TurnSubmit {
            id: ReqId::new(),
            session: SessionId::new(),
            input: UserInput::text("hi"),
        })
        .await
        .unwrap_err();
    assert!(
        matches!(&why, TransportError::Refused(w) if w.contains("attach to its id")),
        "{why:?}"
    );
}

/// Answers `workspace.*` with what it was asked and where.
struct Workspaces;
impl orrery_transport::node::WorkspaceOps for Workspaces {
    fn answer(
        &self,
        session: &str,
        workspace: &std::path::Path,
        request: &orrery_proto::WorkspaceRequest,
    ) -> Result<serde_json::Value, orrery_proto::WorkspaceFailure> {
        if matches!(request, orrery_proto::WorkspaceRequest::Push { .. }) {
            return Err(orrery_proto::WorkspaceFailure::new(
                orrery_proto::WorkspaceErrorCode::NoRemote,
                "no remote: `git remote add origin <url>`",
            ));
        }
        Ok(serde_json::json!({ "t": request.tag(), "session": session, "workspace": workspace }))
    }
}

/// `workspace.read` / `workspace.commit` / `workspace.push` reach the
/// session's node through the relay (harness decision 0051), and a refusal
/// keeps its code on the way back.
#[tokio::test]
async fn workspace_requests_through_the_relay_reach_the_node() {
    let sessions = Arc::new(Sessions::new().with_workspace(Arc::new(Workspaces)));
    let mut held = asking_session();
    held.workspace = Some("/w/held".into());
    let id = held.id.clone();
    sessions.insert(held);
    let (relay, _link) = linked(Arc::clone(&sessions), None).await;
    let url = format!(
        "{}/client/{MACHINE}",
        orrery_relay::cloud::ws_url(&relay.url())
    );
    let client = ws::connect(&url, Hello::default(), Some(ALICE))
        .await
        .expect("attached");
    let (_frames, requests) = client.into_split();
    let read = requests
        .raw(serde_json::json!({ "t": "workspace.read", "id": "w1", "session": id, "path": "a.txt" }))
        .await
        .expect("answered through the relay");
    assert_eq!(read["t"], "workspace.read");
    assert_eq!(read["workspace"], "/w/held");
    let commit = requests
        .raw(serde_json::json!({ "t": "workspace.commit", "id": "w2", "session": id, "message": "m" }))
        .await
        .expect("answered through the relay");
    assert_eq!(commit["t"], "workspace.commit");
    let why = requests
        .raw(serde_json::json!({ "t": "workspace.push", "id": "w3", "session": id }))
        .await
        .unwrap_err();
    assert!(
        // The reply's stable code survives the relay (decision 0051).
        matches!(&why, TransportError::Denied { code, message } if code == "no_remote" && message.contains("git remote add")),
        "{why:?}"
    );
}

/// An attach that arrives before the node holds its session (the control
/// plane queued the start a moment ago) is held, then served.
#[tokio::test]
async fn an_early_attach_is_held_until_the_session_is_up() {
    let sessions = Arc::new(Sessions::new().with_factory(Arc::new(Factory)));
    let creating = Arc::new(Mutex::new(true));
    let said = Arc::clone(&creating);
    let pending: link::Pending = Arc::new(move |_id: &str| {
        (*said.lock().unwrap()).then(|| "cloning the repository".to_owned())
    });
    let (relay, _link) = linked(Arc::clone(&sessions), Some(pending)).await;
    let session = asking_session();
    let url = format!(
        "{}/client/{MACHINE}/{}",
        orrery_relay::cloud::ws_url(&relay.url()),
        session.id
    );
    let (table, later) = (Arc::clone(&sessions), session.clone());
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(400)).await;
        table.insert(later);
    });
    let client = ws::connect(&url, Hello::default(), Some(ALICE))
        .await
        .expect("held, then let in");
    assert_eq!(client.ack().session.as_deref(), Some(session.id.as_str()));
}

/// Past the wait, the refusal names what the node knows of the session.
#[tokio::test]
async fn a_session_never_made_is_refused_with_its_state() {
    let sessions = Sessions::new();
    let creating: link::Pending = Arc::new(|_id: &str| Some("cloning the repository".to_owned()));
    let why = link::hold_for_within(
        &sessions,
        "s-1",
        Some(&creating),
        None,
        Duration::from_millis(200),
        Duration::from_millis(100),
    )
    .await
    .unwrap_err();
    assert!(
        why.contains("still being created") && why.contains("cloning the repository"),
        "{why}"
    );
    let hinted = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = Arc::clone(&hinted);
    let hint: link::OnHint = Arc::new(move |what: &str| seen.lock().unwrap().push(what.to_owned()));
    let why = link::hold_for_within(
        &sessions,
        "s-1",
        None,
        Some(&hint),
        Duration::ZERO,
        Duration::from_millis(100),
    )
    .await
    .unwrap_err();
    assert!(
        why.contains("not creating one") && why.contains("sessions.list"),
        "{why}"
    );
    assert_eq!(
        *hinted.lock().unwrap(),
        ["commands"],
        "the node is asked to fetch its commands now"
    );
}

// ---------------------------------------------------------------- limits

type Raw =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// A bare WebSocket to `url` with Alice's token as a header: what a
/// misbehaving client can do that `ws::connect` never would.
async fn raw(url: &str) -> Result<Raw, (u16, String)> {
    raw_as(url, ALICE, None).await
}

/// A bare WebSocket with `token`, and `X-Forwarded-For: forwarded` if given.
async fn raw_as(url: &str, token: &str, forwarded: Option<&str>) -> Result<Raw, (u16, String)> {
    use tokio_tungstenite::tungstenite::{self, client::IntoClientRequest as _};
    let mut req = url.into_client_request().unwrap();
    req.headers_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    if let Some(f) = forwarded {
        req.headers_mut()
            .insert("x-forwarded-for", f.parse().unwrap());
    }
    match tokio_tungstenite::connect_async(req).await {
        Ok((ws, _)) => Ok(ws),
        Err(tungstenite::Error::Http(r)) => Err((
            r.status().as_u16(),
            String::from_utf8_lossy(r.body().as_deref().unwrap_or_default()).into_owned(),
        )),
        Err(e) => panic!("an HTTP answer, not {e}"),
    }
}

async fn send_hello(ws: &mut Raw) {
    use futures_util::SinkExt as _;
    let hello = serde_json::to_string(&Hello::default()).unwrap();
    ws.send(tokio_tungstenite::tungstenite::Message::Text(hello))
        .await
        .unwrap();
}

/// Read until the relay closes; its close code and reason.
async fn close_of(ws: &mut Raw) -> (u16, String) {
    use futures_util::StreamExt as _;
    use tokio_tungstenite::tungstenite::Message;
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
        .expect("the relay closes the socket")
}

fn tight() -> server::Limits {
    server::Limits {
        max_message_bytes: 4096,
        client_rate: 5,
        clients_per_session: 2,
        sessions_per_node: 1,
        hello_timeout: Duration::from_millis(300),
        idle_timeout: Duration::from_secs(1),
        ..server::Limits::default()
    }
}

/// `/info` says what is in force.
#[tokio::test]
async fn relay_limits_show_in_info() {
    let w = world_full(None, tight()).await;
    let info: serde_json::Value = reqwest::get(format!("{}/info", w.relay.url()))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let l = &info["limits"];
    assert_eq!(l["max_message_bytes"], 4096, "{info}");
    assert_eq!(l["client_msgs_per_sec"], 5);
    assert_eq!(l["node_msgs_per_sec"], 2000);
    assert_eq!(l["clients_per_session"], 2);
    assert_eq!(l["sessions_per_node"], 1);
    assert_eq!(l["connections_per_ip"], 64);
    assert_eq!(l["connects_per_minute"], 120);
    assert_eq!(l["idle_timeout_secs"], 1);
    assert_eq!(l["trust_forwarded"], false);
}

/// Each socket-level limit closes with its own code and a reason naming the
/// setting: too big (1009), too fast (4429), no Hello (4408), idle (4408).
#[tokio::test]
async fn relay_limits_close_politely_with_a_code_and_a_reason() {
    use futures_util::SinkExt as _;
    use tokio_tungstenite::tungstenite::Message;
    let w = world_full(None, tight()).await;
    let url = client_url(&w).replacen("http", "ws", 1);

    let mut big = raw(&url).await.expect("attach");
    send_hello(&mut big).await;
    let _ = big.send(Message::Text("x".repeat(8192))).await;
    let (code, why) = close_of(&mut big).await;
    assert_eq!(code, 1009, "{why}");
    assert!(
        why.contains("4096") && why.contains("RELAY_MAX_MESSAGE_BYTES"),
        "{why}"
    );

    let mut fast = raw(&url).await.expect("attach");
    send_hello(&mut fast).await;
    for _ in 0..40 {
        if fast.send(Message::Text("{}".into())).await.is_err() {
            break;
        }
    }
    let (code, why) = close_of(&mut fast).await;
    assert_eq!(code, server::CLOSE_RATE, "{why}");
    assert!(why.contains("RELAY_MAX_CLIENT_RATE"), "{why}");

    let mut mute = raw(&url).await.expect("attach");
    let (code, why) = close_of(&mut mute).await;
    assert_eq!(code, server::CLOSE_TIMEOUT, "{why}");
    assert!(
        why.contains("no Hello") && why.contains("RELAY_HELLO_TIMEOUT_SECS"),
        "{why}"
    );

    // Attached, then silent: not even a pong (nothing is read for 2 s).
    let mut idle = raw(&url).await.expect("attach");
    send_hello(&mut idle).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let (code, why) = close_of(&mut idle).await;
    assert_eq!(code, server::CLOSE_TIMEOUT, "{why}");
    assert!(
        why.contains("idle") && why.contains("RELAY_IDLE_TIMEOUT_SECS"),
        "{why}"
    );

    // A client that answers pings stays past the idle timeout.
    let mut a = ws::connect(&client_url(&w), Hello::default(), Some(ALICE))
        .await
        .expect("attach");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    w.session.hub.publish(&Event::TurnStarted {
        seq: Seq(1),
        turn: TurnId::new(),
    });
    until(&mut a, "frames still flow after the idle timeout", |f| {
        matches!(f.event, AguiEvent::RunStarted { .. })
    })
    .await;
    // The node answered the relay's pings too: still online.
    assert_eq!(w.relay.relay().online(), vec![MACHINE.to_owned()]);
}

/// Clients per session and sessions per node are refused at attach, by name.
#[tokio::test]
async fn relay_limits_clients_per_session_and_sessions_per_node() {
    let w = world_full(None, tight()).await;
    let refused = |r: Result<WsClient, TransportError>| match r {
        Err(TransportError::Refused(why)) => why,
        Err(other) => panic!("a refusal, not {other:?}"),
        Ok(_) => panic!("let in"),
    };
    let _a = ws::connect(&client_url(&w), Hello::default(), Some(ALICE))
        .await
        .expect("A");
    let _b = ws::connect(&client_url(&w), Hello::default(), Some(ALICE))
        .await
        .expect("B");
    let why = refused(ws::connect(&client_url(&w), Hello::default(), Some(ALICE)).await);
    assert!(
        why.contains("already has 2 clients") && why.contains("RELAY_MAX_CLIENTS_PER_SESSION"),
        "{why}"
    );
    let other = format!(
        "{}/client/{MACHINE}/another",
        orrery_relay::cloud::ws_url(&w.relay.url())
    );
    let why = refused(ws::connect(&other, Hello::default(), Some(ALICE)).await);
    assert!(
        why.contains("1 sessions open") && why.contains("RELAY_MAX_SESSIONS_PER_NODE"),
        "{why}"
    );
}

/// Sockets per address: refused before the upgrade with `429`; one closing
/// frees its slot. A junk token is asked about once, then refused from the
/// cache.
#[tokio::test]
async fn relay_limits_connections_per_address_and_cached_refusals() {
    let limits = server::Limits {
        // The node's own socket is one of the two (it dials from loopback too).
        connections_per_ip: 2,
        ..server::Limits::default()
    };
    let w = world_full(None, limits).await;
    let url = client_url(&w).replacen("http", "ws", 1);
    let mut first = raw(&url).await.expect("the second socket from 127.0.0.1");
    send_hello(&mut first).await;
    let (status, body) = raw(&url).await.expect_err("a third is refused");
    assert_eq!(status, 429, "{body}");
    assert!(body.contains("RELAY_MAX_CONNECTIONS_PER_IP"), "{body}");
    drop(first);
    let w2 = &w;
    let mut freed = false;
    for _ in 0..100 {
        if raw(&client_url(w2).replacen("http", "ws", 1)).await.is_ok() {
            freed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(freed, "a closed socket frees its slot");

    let w = world().await;
    let before = JUNK_ASKED.load(std::sync::atomic::Ordering::SeqCst);
    for _ in 0..3 {
        let r = ws::connect(&client_url(&w), Hello::default(), Some(JUNK)).await;
        assert!(matches!(r, Err(TransportError::Refused(_))));
    }
    assert_eq!(
        JUNK_ASKED.load(std::sync::atomic::Ordering::SeqCst) - before,
        1,
        "refusals are cached"
    );
}

/// New sockets per address per minute: over the rate, `429` before the
/// upgrade with `Retry-After` and the setting's name; `/info` lists it.
#[tokio::test]
async fn relay_limits_connects_per_minute() {
    use tokio_tungstenite::tungstenite::{self, client::IntoClientRequest as _};
    let limits = server::Limits {
        // The node's own socket is the first of the three (loopback too).
        connects_per_minute: 3,
        ..server::Limits::default()
    };
    let w = world_full(None, limits).await;
    let info: serde_json::Value = reqwest::get(format!("{}/info", w.relay.url()))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info["limits"]["connects_per_minute"], 3, "{info}");
    let url = client_url(&w).replacen("http", "ws", 1);
    // Closed sockets still count: it is the rate of new ones, not the open ones.
    for _ in 0..2 {
        let mut ws = raw(&url).await.expect("within the rate");
        send_hello(&mut ws).await;
        drop(ws);
    }
    let mut req = url.as_str().into_client_request().unwrap();
    req.headers_mut()
        .insert("authorization", format!("Bearer {ALICE}").parse().unwrap());
    let Err(tungstenite::Error::Http(r)) = tokio_tungstenite::connect_async(req).await else {
        panic!("the fourth new socket in a minute is refused over HTTP");
    };
    assert_eq!(r.status().as_u16(), 429);
    let retry: u64 = r.headers()["retry-after"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=20).contains(&retry), "{retry}");
    let body = String::from_utf8_lossy(r.body().as_deref().unwrap_or_default()).into_owned();
    assert!(
        body.contains("RELAY_MAX_CONNECTS_PER_MINUTE") && body.contains("3 a minute"),
        "{body}"
    );
}

/// A start the node gave up on is refused at once, with its reason.
#[tokio::test]
async fn a_failed_start_is_refused_at_once_with_its_reason() {
    let sessions = Sessions::new();
    let failed: link::Pending = Arc::new(|_id: &str| {
        Some("failed: `node.max_sessions = 2`: 2 sessions are running".to_owned())
    });
    let started = std::time::Instant::now();
    let why = link::hold_for_within(
        &sessions,
        "s-1",
        Some(&failed),
        None,
        Duration::from_secs(30),
        Duration::from_secs(30),
    )
    .await
    .unwrap_err();
    assert!(
        why.contains("did not start") && why.contains("node.max_sessions"),
        "{why}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "not after the whole wait"
    );
}

// ---------------------------------------------------------------- revocation

fn sha256_hex(s: &str) -> String {
    ring::digest::digest(&ring::digest::SHA256, s.as_bytes())
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `POST <relay>/revoke` with `body`: the status and the body.
async fn post_revoke(w: &World, bearer: &str, body: serde_json::Value) -> (u16, String) {
    let r = reqwest::Client::new()
        .post(format!("{}/revoke", w.relay.url()))
        .bearer_auth(bearer)
        .json(&body)
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.text().await.unwrap())
}

/// Security review M1 (a): an open socket whose token the control plane now
/// refuses is closed at its next re-check, with 4401 `token_revoked`; the
/// others stay.
#[tokio::test]
async fn relay_reverify_closes_a_revoked_socket() {
    let w = world_full(
        None,
        server::Limits {
            reverify: Duration::from_secs(1),
            ..server::Limits::default()
        },
    )
    .await;
    let url = client_url(&w).replacen("http", "ws", 1);
    let token = "occ_rev_reverify";
    let mut doomed = raw_as(&url, token, None).await.expect("attach");
    send_hello(&mut doomed).await;
    let mut kept = raw(&url).await.expect("attach");
    send_hello(&mut kept).await;
    let r = w.relay.relay().clone();
    eventually("the node and both clients are in", || r.open_sockets() == 3).await;
    REVOKED.lock().unwrap().push(token.to_owned());
    let (code, why) = close_of(&mut doomed).await;
    assert_eq!(code, server::CLOSE_REVOKED, "{why}");
    assert!(
        why.starts_with("token_revoked") && why.contains("orrery login"),
        "{why}"
    );
    // Alice's socket is still relayed after more re-checks, the node online.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    w.session.hub.publish(&Event::TurnStarted {
        seq: Seq(1),
        turn: TurnId::new(),
    });
    let read = async {
        use futures_util::StreamExt as _;
        while let Some(Ok(m)) = kept.next().await {
            assert!(!m.is_close(), "Alice's socket was closed: {m:?}");
            if m.to_text().is_ok_and(|t| t.contains("RUN_STARTED")) {
                return;
            }
        }
        panic!("Alice's socket ended");
    };
    tokio::time::timeout(Duration::from_secs(5), read)
        .await
        .expect("Alice still gets frames");
    assert_eq!(w.relay.relay().online(), vec![MACHINE.to_owned()]);
}

/// Security review M1 (b): `POST /revoke` closes the matching sockets now
/// (by token hash; by machine: its node and the clients on it; by account)
/// and drops their cached answers. It takes only the relay token.
#[tokio::test]
async fn relay_revoke_closes_matching_sockets_at_once() {
    let w = world().await;
    let url = client_url(&w).replacen("http", "ws", 1);

    let (status, _) = post_revoke(&w, ALICE, serde_json::json!({ "account_id": "a-1" })).await;
    assert_eq!(status, 401, "only the relay token");
    let (status, why) = post_revoke(&w, RELAY_TOKEN, serde_json::json!({})).await;
    assert_eq!(status, 400, "{why}");
    assert!(why.contains("token_hash"), "{why}");

    // By token: the control plane revoked it, then told the relay.
    let token = "occ_rev_hash";
    let mut one = raw_as(&url, token, None).await.expect("attach");
    send_hello(&mut one).await;
    let mut other = raw(&url).await.expect("attach");
    send_hello(&mut other).await;
    let r = w.relay.relay().clone();
    eventually("the node and both clients are in", || r.open_sockets() == 3).await;
    REVOKED.lock().unwrap().push(token.to_owned());
    let (status, body) = post_revoke(
        &w,
        RELAY_TOKEN,
        serde_json::json!({ "token_hash": sha256_hex(token) }),
    )
    .await;
    assert_eq!((status, body.as_str()), (200, r#"{"closed":1}"#));
    let (code, why) = close_of(&mut one).await;
    assert_eq!(code, server::CLOSE_REVOKED, "{why}");
    // Its cached answer went with it: the relay asks again, and is refused.
    let (status, why) = raw_as(&url, token, None).await.expect_err("refused");
    assert_eq!(status, 401, "{why}");

    // By machine: its node and every client on it.
    let (status, body) = post_revoke(
        &w,
        RELAY_TOKEN,
        serde_json::json!({ "machine_id": MACHINE }),
    )
    .await;
    assert_eq!(status, 200);
    let closed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(closed["closed"], 2, "the node and Alice's socket: {body}");
    let (code, why) = close_of(&mut other).await;
    assert_eq!(code, server::CLOSE_REVOKED, "{why}");
    // The mock still vouches for the node, so it dials back in.
    let mut again = None;
    for _ in 0..250 {
        if let Ok(ws) = raw(&url).await {
            again = Some(ws);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut again = again.expect("the node dialled again");

    // By account: everything of it.
    send_hello(&mut again).await;
    eventually("the new node and the client are in", || {
        r.open_sockets() == 2
    })
    .await;
    let (status, body) =
        post_revoke(&w, RELAY_TOKEN, serde_json::json!({ "account_id": "a-1" })).await;
    assert_eq!(status, 200);
    let closed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(closed["closed"], 2, "{body}");
    let (code, why) = close_of(&mut again).await;
    assert_eq!(code, server::CLOSE_REVOKED, "{why}");
}

/// Security review L4 (relay half): an answer is reused no longer than the
/// token's own `expires_at`, not the full cache minute.
#[tokio::test]
async fn relay_cache_ends_with_the_token() {
    let w = world().await;
    let url = client_url(&w).replacen("http", "ws", 1);
    let mut first = raw_as(&url, BRIEF, None).await.expect("attach");
    send_hello(&mut first).await;
    let asked = BRIEF_ASKED.load(std::sync::atomic::Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(2200)).await;
    let mut second = raw_as(&url, BRIEF, None).await.expect("attach");
    send_hello(&mut second).await;
    assert!(
        BRIEF_ASKED.load(std::sync::atomic::Ordering::SeqCst) > asked,
        "asked again once the token's own expiry passed"
    );
}

/// Security review M7 (relay half): an IPv6 client counts by its /64.
#[tokio::test]
async fn relay_limits_count_an_ipv6_prefix_as_one_address() {
    let w = world_full(
        None,
        server::Limits {
            connects_per_minute: 2,
            trust_forwarded: true,
            ..server::Limits::default()
        },
    )
    .await;
    let url = client_url(&w).replacen("http", "ws", 1);
    for host in ["2001:db8::1", "2001:db8::2"] {
        let mut ws = raw_as(&url, ALICE, Some(host))
            .await
            .expect("within the rate");
        send_hello(&mut ws).await;
    }
    let (status, body) = raw_as(&url, ALICE, Some("2001:db8::ffff:3"))
        .await
        .expect_err("the same /64");
    assert_eq!(status, 429, "{body}");
    let mut ws = raw_as(&url, ALICE, Some("2001:db8:0:1::1"))
        .await
        .expect("another /64 is another address");
    send_hello(&mut ws).await;
}
