//! The WebSocket listener's contract (harness decision 0045): a `Hello` in, a
//! `HelloAck` out, frames one per message, a reply per request, and the
//! token rule the pipe and HTTP follow.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use orrery_proto::{Event, ReqId, Request, Seq, SessionId, TurnId, UserInput};
use orrery_transport::auth::NodeKey;
use orrery_transport::frame::Hello;
use orrery_transport::listener::pipe;
use orrery_transport::listener::ws;
use orrery_transport::node::{NodeSession, SessionFactory, Sessions};
use orrery_transport::reply::Reply;
use orrery_transport::{Hub, TransportError};
use tokio_tungstenite::tungstenite::Message;

fn session() -> NodeSession {
    let id = SessionId::new().to_string();
    NodeSession::new(
        id.clone(),
        Hub::new(&id),
        Arc::new(|r: Request| match r {
            Request::TurnCancel { .. } => Err(TransportError::Refused("nothing is running".into())),
            _ => Ok(serde_json::json!({ "took": r.id().to_string() })),
        }),
    )
}

fn started() -> Event {
    Event::TurnStarted {
        seq: Seq(1),
        turn: TurnId::new(),
    }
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

/// The raw wire: the `HelloAck` is the first message, a frame follows as one
/// message, and a request is answered by a `reply` naming its id.
#[tokio::test]
async fn ws_hello_ack_frames_and_a_reply_per_request() {
    let s = session();
    let table = Arc::new(Sessions::single(s.clone()));
    let server = ws::serve_node("127.0.0.1:0".parse().unwrap(), table, Duration::ZERO)
        .await
        .expect("listen");

    let (mut socket, _) = tokio_tungstenite::connect_async(server.url())
        .await
        .expect("connect");
    let hello = serde_json::to_string(&Hello::default()).unwrap();
    socket.send(Message::Text(hello)).await.unwrap();
    let ack = match socket.next().await.unwrap().unwrap() {
        Message::Text(t) => serde_json::from_str::<serde_json::Value>(&t).unwrap(),
        other => panic!("not text: {other:?}"),
    };
    assert_eq!(ack["format"], "json");
    assert_eq!(ack["session"], s.id.as_str());
    assert!(ack.get("refused").is_none(), "{ack}");

    wait_for_clients(&s.hub, 1).await;
    s.hub.publish(&started());
    let frame = loop {
        if let Message::Text(t) = socket.next().await.unwrap().unwrap() {
            break serde_json::from_str::<serde_json::Value>(&t).unwrap();
        }
    };
    assert!(
        frame["metadata"]["orrery"]["seq"].is_u64(),
        "one frame per message: {frame}"
    );
    assert_eq!(frame["type"], "RUN_STARTED");

    let req = Request::TurnSubmit {
        id: ReqId::new(),
        session: s.id.parse().unwrap(),
        input: UserInput::text("hi"),
    };
    socket
        .send(Message::Text(serde_json::to_string(&req).unwrap()))
        .await
        .unwrap();
    let reply: Reply = loop {
        if let Message::Text(t) = socket.next().await.unwrap().unwrap()
            && let Ok(reply) = serde_json::from_str::<Reply>(&t)
        {
            break reply;
        }
    };
    assert!(reply.ok);
    assert_eq!(reply.req_id.as_deref(), Some(req.id().to_string().as_str()));
    assert_eq!(reply.value.unwrap()["took"], req.id().to_string());
    server.shutdown();
}

/// The client: `request` resolves with the reply's value, a refusal with its
/// words, and `sessions.list` is the node's own answer.
#[tokio::test]
async fn ws_client_requests_get_their_replies() {
    let s = session();
    let table = Arc::new(Sessions::new());
    table.insert(s.clone());
    let server = ws::serve_node("127.0.0.1:0".parse().unwrap(), table, Duration::ZERO)
        .await
        .expect("listen");
    let client = ws::connect(&server.url(), Hello::default(), None)
        .await
        .expect("connect");
    let session: SessionId = client.ack().session.as_deref().unwrap().parse().unwrap();

    let id = ReqId::new();
    let took = client
        .request(&Request::TurnSubmit {
            id,
            session,
            input: UserInput::text("hi"),
        })
        .await
        .expect("answered");
    assert_eq!(took["took"], id.to_string());

    let refused = client
        .request(&Request::TurnCancel {
            id: ReqId::new(),
            session,
            turn: TurnId::new(),
        })
        .await;
    match refused {
        Err(TransportError::Refused(why)) => assert!(why.contains("nothing is running"), "{why}"),
        other => panic!("a refusal comes back as one: {other:?}"),
    }

    let (_, requests) = client.into_split();
    let listed = requests
        .raw(serde_json::json!({ "t": "sessions.list", "id": "l1" }))
        .await
        .expect("listed");
    assert_eq!(listed["sessions"][0]["id"], s.id.as_str());
    server.shutdown();
}

/// A node with a key: a token it did not sign is refused at the handshake,
/// with the way to get one; its own token is let in (in the `Hello`, or as a
/// bearer header).
#[tokio::test]
async fn ws_a_bad_token_is_refused_a_good_one_admitted() {
    let key = NodeKey::generate().unwrap();
    let table = Arc::new(Sessions::new().with_auth(Arc::new(key.verifier())));
    table.insert(session());
    let server = ws::serve_node("127.0.0.1:0".parse().unwrap(), table, Duration::ZERO)
        .await
        .expect("listen");

    let other = NodeKey::generate().unwrap().issue("phone", 1);
    let refused = ws::connect(
        &server.url(),
        Hello {
            token: Some(other),
            ..Hello::default()
        },
        None,
    )
    .await;
    match refused {
        Err(TransportError::Refused(why)) => assert!(why.contains("orrery node token"), "{why}"),
        other => panic!("a token the node did not sign is refused: {other:?}"),
    }

    let good = key.issue("phone", 1);
    ws::connect(
        &server.url(),
        Hello {
            token: Some(good.clone()),
            ..Hello::default()
        },
        None,
    )
    .await
    .expect("its own token in the Hello");
    ws::connect(&server.url(), Hello::default(), Some(&good))
        .await
        .expect("its own token as a header");
    // Loopback with no token: the local rule, as on the pipe.
    ws::connect(&server.url(), Hello::default(), None)
        .await
        .expect("loopback needs none");
    server.shutdown();
}

/// A browser page on this machine is not the local user (security review
/// H1): an upgrade with an `Origin` the node does not allow is a `403`; an
/// allowed origin, or a `Sec-Fetch-Site`, still needs a token; the plain
/// loopback client keeps coming in without one.
#[tokio::test]
async fn ws_a_browser_on_loopback_needs_an_allowed_origin_and_a_token() {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
    let key = NodeKey::generate().unwrap();
    let table = Arc::new(
        Sessions::new()
            .with_auth(Arc::new(key.verifier()))
            .with_allowed_origins(vec!["https://app.example".to_owned()]),
    );
    table.insert(session());
    let server = ws::serve_node("127.0.0.1:0".parse().unwrap(), table, Duration::ZERO)
        .await
        .expect("listen");
    let with = |pairs: &[(&'static str, &str)]| {
        let mut request = server.url().into_client_request().unwrap();
        for (k, v) in pairs {
            request.headers_mut().insert(*k, v.parse().unwrap());
        }
        request
    };
    // An origin nobody allowed: refused before the upgrade, naming the key.
    match tokio_tungstenite::connect_async(with(&[("origin", "https://evil.example")])).await {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status(), 403);
            let body = String::from_utf8_lossy(response.body().as_deref().unwrap_or_default())
                .into_owned();
            assert!(body.contains("node.allowed_origins"), "{body}");
        }
        other => panic!("a page on another site is refused: {other:?}"),
    }
    // An allowed origin, or any browser request, without a token: refused at
    // the handshake, saying how to get one.
    for headers in [
        &[("origin", "https://app.example")][..],
        &[("sec-fetch-site", "cross-site")][..],
        &[("host", "attacker.example")][..],
    ] {
        let (mut socket, _) = tokio_tungstenite::connect_async(with(headers))
            .await
            .expect("upgraded");
        let hello = serde_json::to_string(&Hello::default()).unwrap();
        socket.send(Message::Text(hello)).await.unwrap();
        let ack = loop {
            if let Message::Text(t) = socket.next().await.unwrap().unwrap() {
                break serde_json::from_str::<serde_json::Value>(&t).unwrap();
            }
        };
        let why = ack["refused"].as_str().unwrap_or_default();
        assert!(why.contains("orrery node token"), "{headers:?}: {ack}");
    }
    // The allowed origin with the node's token: in.
    let (mut socket, _) =
        tokio_tungstenite::connect_async(with(&[("origin", "https://app.example")]))
            .await
            .expect("upgraded");
    let hello = serde_json::to_string(&Hello {
        token: Some(key.issue("page", 1)),
        ..Hello::default()
    })
    .unwrap();
    socket.send(Message::Text(hello)).await.unwrap();
    let ack = loop {
        if let Message::Text(t) = socket.next().await.unwrap().unwrap() {
            break serde_json::from_str::<serde_json::Value>(&t).unwrap();
        }
    };
    assert!(ack.get("refused").is_none(), "{ack}");
    // `orrery attach` on this machine: no headers, no token, still in.
    ws::connect(&server.url(), Hello::default(), None)
        .await
        .expect("loopback needs none");
    server.shutdown();
}

struct Factory;
impl SessionFactory for Factory {
    fn create(&self) -> Result<NodeSession, String> {
        Ok(session())
    }
}

/// A node holding no session lets a client that names none in on no session
/// (the relay's rule, `listener::channel` docs): `sessions.new` starts one,
/// a session's request is refused naming the fix, and the new id attaches.
#[tokio::test]
async fn ws_no_session_named_on_an_empty_node_is_let_in_for_node_requests() {
    let table = Arc::new(Sessions::new().with_factory(Arc::new(Factory)));
    let server = ws::serve_node(
        "127.0.0.1:0".parse().unwrap(),
        Arc::clone(&table),
        Duration::ZERO,
    )
    .await
    .expect("listen");

    let client = ws::connect(&server.url(), Hello::default(), None)
        .await
        .expect("let in on no session");
    assert!(client.ack().session.is_none(), "{:?}", client.ack());
    assert!(client.ack().refused.is_none());
    let (_frames, requests) = client.into_split();

    let listed = requests
        .raw(serde_json::json!({ "t": "sessions.list", "id": "l1" }))
        .await
        .expect("listed");
    assert_eq!(
        listed["sessions"].as_array().map(Vec::len),
        Some(0),
        "{listed}"
    );

    let refused = requests
        .request(&Request::TurnSubmit {
            id: ReqId::new(),
            session: SessionId::new(),
            input: UserInput::text("hi"),
        })
        .await;
    match refused {
        Err(TransportError::Refused(why)) => assert!(why.contains("sessions.new"), "{why}"),
        other => panic!("a session's request is refused naming the fix: {other:?}"),
    }

    let made = requests
        .raw(serde_json::json!({ "t": "sessions.new", "id": "n1" }))
        .await
        .expect("started");
    let id = made["id"].as_str().expect("an id").to_owned();
    assert_eq!(table.len(), 1);

    let attached = ws::connect(
        &server.url(),
        Hello {
            session: Some(id.clone()),
            ..Hello::default()
        },
        None,
    )
    .await
    .expect("attach to the new id");
    assert_eq!(attached.ack().session.as_deref(), Some(id.as_str()));
    server.shutdown();
}

/// Naming `new` at the handshake on an empty node starts one, as before.
#[tokio::test]
async fn ws_new_at_the_handshake_starts_one_on_an_empty_node() {
    let table = Arc::new(Sessions::new().with_factory(Arc::new(Factory)));
    let server = ws::serve_node(
        "127.0.0.1:0".parse().unwrap(),
        Arc::clone(&table),
        Duration::ZERO,
    )
    .await
    .expect("listen");
    let client = ws::connect(
        &server.url(),
        Hello {
            session: Some("new".into()),
            ..Hello::default()
        },
        None,
    )
    .await
    .expect("started at the handshake");
    assert!(client.ack().session.is_some());
    assert_eq!(table.len(), 1);
    server.shutdown();
}

/// The pipe answers a request with the same reply frame, and its frame
/// reader steps over it.
#[tokio::test]
async fn pipe_requests_get_a_reply_frame_too() {
    let s = session();
    let table = Arc::new(Sessions::single(s.clone()));
    let name = format!("orrery-ws-test-{}", uuid::Uuid::new_v4());
    let server = pipe::serve_node(&name, table, Duration::ZERO).expect("listen");
    let mut client = pipe::connect(&name, Hello::default())
        .await
        .expect("connect");
    let id = ReqId::new();
    client
        .send(&Request::TurnSubmit {
            id,
            session: s.id.parse().unwrap(),
            input: UserInput::text("hi"),
        })
        .await
        .unwrap();
    let message = tokio::time::timeout(Duration::from_secs(5), client.next_message())
        .await
        .unwrap()
        .unwrap();
    match message {
        orrery_transport::reply::Inbound::Reply(r) => {
            assert!(r.ok);
            assert_eq!(r.req_id, Some(id.to_string()));
        }
        other => panic!("a reply: {other:?}"),
    }
    // A reply between frames does not end the frame reader.
    client
        .send(&Request::TurnSubmit {
            id: ReqId::new(),
            session: s.id.parse().unwrap(),
            input: UserInput::text("again"),
        })
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    s.hub.publish(&started());
    let frame = tokio::time::timeout(Duration::from_secs(5), client.next_frame())
        .await
        .unwrap()
        .expect("the frame after the reply");
    assert!(matches!(
        frame.event,
        orrery_agui::AguiEvent::RunStarted { .. }
    ));
    server.shutdown();
}
