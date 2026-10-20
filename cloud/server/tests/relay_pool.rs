//! Pooled relays (platform plan 13, decision 0015 §6): `/relay/presence`
//! names the replica holding a machine (the latest to say online; an offline
//! from another, or a report older than the stored one, changes nothing),
//! `/relay/locate` answers it, and the control plane's hints and revokes go
//! to that replica.

use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use orrery_cloud::integrations::{HttpRelayHint, RevokeTarget, relay_http_client};
use orrery_cloud::testing::TestApp;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn hook(app: &TestApp, path: &str, token: &str, body: Value) -> (StatusCode, Value) {
    let req = Request::post(format!("/api/v1/relay/{path}"))
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let resp = app.router().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn presence(app: &TestApp, body: Value) -> Value {
    let (status, body) = hook(app, "presence", "relay-secret", body).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

async fn locate(app: &TestApp, machine: &str) -> (StatusCode, Value) {
    hook(app, "locate", "relay-secret", json!({ "machine_id": machine })).await
}

/// Account `a-1` with machines `m-1` and `m-2`.
async fn machines(app: &TestApp) {
    app.state
        .db
        .call(|c| {
            c.execute_batch(
                "INSERT INTO accounts (id, created_at) VALUES ('a-1', 0);
                 INSERT INTO machines (id, account_id, name, kind, created_at) VALUES
                   ('m-1', 'a-1', 'one', 'computer', 0), ('m-2', 'a-1', 'two', 'computer', 0);",
            )?;
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn presence_names_the_replica_holding_a_machine() {
    let app = TestApp::new();
    machines(&app).await;
    let on = |id: &str, online: bool, at: i64| {
        json!({ "machine_id": "m-1", "online": online, "relay_id": id, "internal_url": format!("http://{id}"), "at": at })
    };

    let r = presence(&app, on("a", true, 100)).await;
    assert_eq!(r["replaced"], Value::Null);
    let (_, at) = locate(&app, "m-1").await;
    assert_eq!(
        at,
        json!({ "machine_id": "m-1", "account_id": "a-1", "online": true, "relay_id": "a", "internal_url": "http://a" })
    );

    // The node moved to B (whose clock is behind A's): B holds it, and is
    // told A held it before.
    let r = presence(&app, on("b", true, 50)).await;
    assert_eq!(r["replaced"], "http://a");
    assert_eq!(locate(&app, "m-1").await.1["relay_id"], "b");
    // A notices its old socket is gone: changes nothing.
    presence(&app, on("a", false, 200)).await;
    let (_, at) = locate(&app, "m-1").await;
    assert_eq!((at["online"].clone(), at["relay_id"].clone()), (json!(true), json!("b")));

    // B's reports cross on the way: the later one (by B's clock) wins.
    presence(&app, on("b", false, 300)).await;
    presence(&app, on("b", true, 250)).await;
    assert_eq!(locate(&app, "m-1").await.1["online"], false);

    // A relay of one says neither who it is nor when: as before.
    presence(&app, json!({ "machine_id": "m-1", "online": true })).await;
    assert_eq!(locate(&app, "m-1").await.1["online"], true);

    assert_eq!(locate(&app, "m-x").await.0, StatusCode::NOT_FOUND);
    let (status, _) = hook(&app, "locate", "wrong", json!({ "machine_id": "m-1" })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

type Seen = Arc<Mutex<Vec<(String, Value)>>>;

/// A relay replica that records each `/hint` and `/revoke`.
async fn mock_relay() -> (String, Seen) {
    let seen: Seen = Arc::default();
    let record = |path: &'static str, seen: Seen| {
        axum::routing::post(move |axum::Json(body): axum::Json<Value>| {
            let seen = Arc::clone(&seen);
            async move {
                seen.lock().unwrap().push((path.to_owned(), body));
                axum::Json(json!({ "sent": true }))
            }
        })
    };
    let app = axum::Router::new()
        .route("/hint", record("/hint", Arc::clone(&seen)))
        .route("/revoke", record("/revoke", Arc::clone(&seen)));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (url, seen)
}

fn paths(seen: &Seen) -> Vec<String> {
    std::mem::take(&mut *seen.lock().unwrap())
        .into_iter()
        .map(|(p, _)| p)
        .collect()
}

#[tokio::test]
async fn hints_and_revokes_go_to_the_replica_holding_the_machine() {
    let (service, at_service) = mock_relay().await;
    let (a, at_a) = mock_relay().await;
    let (b, at_b) = mock_relay().await;
    let base = service.clone();
    let app = TestApp::with(
        |_| {},
        move |s| {
            s.relay = Arc::new(HttpRelayHint::new(
                base,
                "relay-secret".into(),
                relay_http_client(None).unwrap(),
            ));
        },
    );
    machines(&app).await;
    for (m, id, url) in [("m-1", "a", &a), ("m-2", "b", &b)] {
        presence(
            &app,
            json!({ "machine_id": m, "online": true, "relay_id": id, "internal_url": url, "at": 1 }),
        )
        .await;
    }
    let relay = &app.state.svc.relay;

    relay.hint("m-1", "config").await.unwrap();
    assert_eq!(paths(&at_a), ["/hint"]);
    assert!(paths(&at_b).is_empty() && paths(&at_service).is_empty());

    relay.revoke(&RevokeTarget::MachineId("m-2".into())).await.unwrap();
    assert_eq!(paths(&at_b), ["/revoke"]);
    assert!(paths(&at_a).is_empty() && paths(&at_service).is_empty());

    // A token's or an account's clients may be on any replica: all of them.
    relay.revoke(&RevokeTarget::AccountId("a-1".into())).await.unwrap();
    for seen in [&at_a, &at_b, &at_service] {
        assert_eq!(paths(seen), ["/revoke"]);
    }

    // No replica holds it: the Service, as with a relay of one.
    relay.hint("m-x", "config").await.unwrap();
    assert_eq!(paths(&at_service), ["/hint"]);
    assert!(paths(&at_a).is_empty() && paths(&at_b).is_empty());
}
