//! Plan 14 (platform decisions 0022–0026): a machine has one identity, hosts
//! group machines, config syncs last-write-wins with a history, Cloud pushes
//! events, and a session on an offline machine can be continued.
//! Run one with `cargo test -p orrery-cloud --test identity <filter>`.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use ed25519_dalek::SigningKey;
use futures_util::StreamExt;
use orrery_cloud::crypto::b64;
use orrery_cloud::testing::TestApp;
use serde_json::{Value, json};
use tower::ServiceExt;

struct Resp {
    status: StatusCode,
    body: Value,
    text: String,
    headers: axum::http::HeaderMap,
}

async fn send_req(app: &TestApp, req: Request<Body>) -> Resp {
    let resp = app.router().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&bytes).to_string();
    let body = serde_json::from_str(&text).unwrap_or(Value::Null);
    Resp {
        status,
        body,
        text,
        headers,
    }
}

async fn call(
    app: &TestApp,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> Resp {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    let req = match body {
        Some(b) => req
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();
    send_req(app, req).await
}
async fn get(app: &TestApp, uri: &str, token: Option<&str>) -> Resp {
    call(app, Method::GET, uri, token, None).await
}
async fn post(app: &TestApp, uri: &str, token: Option<&str>, body: Value) -> Resp {
    call(app, Method::POST, uri, token, Some(body)).await
}
async fn put(app: &TestApp, uri: &str, token: Option<&str>, body: Value) -> Resp {
    call(app, Method::PUT, uri, token, Some(body)).await
}

/// A signed-in person, as a client token (a bearer: no CSRF to carry).
async fn person(app: &TestApp, email: &str) -> (String, String) {
    let account = app
        .state
        .db
        .call({
            let email = email.to_string();
            move |c| Ok(orrery_cloud::auth::account_for_email(c, 0, &email)?)
        })
        .await
        .unwrap();
    let now = app.state.now();
    let acct = account.clone();
    let token = app
        .state
        .db
        .call(move |c| {
            Ok(orrery_cloud::auth::issue_token(
                c,
                now,
                &acct,
                orrery_cloud::auth::Scope::Client,
                None,
                Some("test"),
                None,
            )?
            .1)
        })
        .await
        .unwrap();
    (token, account)
}

fn key() -> String {
    let sk = SigningKey::from_bytes(&orrery_cloud::crypto::random_bytes::<32>());
    b64(sk.verifying_key().as_bytes())
}

fn hex(c: char) -> String {
    std::iter::repeat_n(c, 64).collect()
}

fn fp(host: char, home: char) -> Value {
    json!({ "host": hex(host), "home": hex(home) })
}

/// Pair a node; returns the poll's answer. `take_over` is the person's tick.
async fn pair(
    app: &TestApp,
    person: &str,
    name: &str,
    pk: &str,
    fingerprint: Option<Value>,
    take_over: bool,
) -> Resp {
    let mut start = json!({ "kind": "node", "name": name, "os": "Linux", "public_key": pk });
    if let Some(f) = fingerprint {
        start["fingerprint"] = f;
    }
    let s = post(app, "/api/v1/pair/start", None, start).await;
    assert_eq!(s.status, StatusCode::CREATED, "{}", s.text);
    let code = s.body["user_code"].as_str().unwrap().to_string();
    let device = s.body["device_code"].as_str().unwrap().to_string();
    // Approving needs a web session.
    let web = web_session(app, person).await;
    let r = post(
        app,
        "/api/v1/pair/approve",
        Some(&web),
        json!({ "user_code": code, "take_over": take_over }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    post(
        app,
        "/api/v1/pair/poll",
        None,
        json!({ "device_code": device }),
    )
    .await
}

/// A web-scope token for the account `client` belongs to.
async fn web_session(app: &TestApp, client: &str) -> String {
    let client = client.to_string();
    let now = app.state.now();
    app.state
        .db
        .call(move |c| {
            let p = orrery_cloud::auth::lookup_token(c, now, &client)?.expect("a live token");
            Ok(orrery_cloud::auth::issue_token(
                c,
                now,
                &p.account_id,
                orrery_cloud::auth::Scope::Web,
                None,
                None,
                Some(3600),
            )?
            .1)
        })
        .await
        .unwrap()
}

async fn show_code(app: &TestApp, person: &str, name: &str, pk: &str, f: Value) -> Value {
    let s = post(
        app,
        "/api/v1/pair/start",
        None,
        json!({ "kind": "node", "name": name, "public_key": pk, "fingerprint": f }),
    )
    .await;
    let code = s.body["user_code"].as_str().unwrap().to_string();
    let web = web_session(app, person).await;
    get(app, &format!("/api/v1/pair/code/{code}"), Some(&web))
        .await
        .body
}

#[tokio::test]
async fn pairing_one_key_twice_is_the_same_machine() {
    let app = TestApp::new();
    let (me, _) = person(&app, "a@example.com").await;
    let pk = key();
    let first = pair(&app, &me, "dev-laptop", &pk, Some(fp('a', '1')), false).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["resolution"], "new");
    assert_eq!(first.body["machine_name"], "dev-laptop");
    let old = first.body["access_token"].as_str().unwrap().to_string();
    let again = pair(&app, &me, "dev-laptop", &pk, Some(fp('a', '1')), false).await;
    assert_eq!(again.body["resolution"], "same", "{}", again.text);
    assert_eq!(again.body["machine_id"], first.body["machine_id"]);
    let machines = get(&app, "/api/v1/machines", Some(&me)).await.body;
    assert_eq!(machines["machines"].as_array().unwrap().len(), 1);
    // A new node token; the old one is revoked.
    let r = post(
        &app,
        "/api/v1/node/heartbeat",
        Some(&old),
        json!({ "sessions": [] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
}

#[tokio::test]
async fn a_new_key_from_a_known_home_takes_over_only_with_the_tick() {
    let app = TestApp::with(|c| c.dev = false, |_| {});
    let (me, _) = person(&app, "b@example.com").await;
    let first = pair(&app, &me, "laptop", &key(), Some(fp('b', '1')), false).await;
    let mid = first.body["machine_id"].as_str().unwrap().to_string();

    // The approve page offers it (the machine is offline).
    let pk = key();
    let shown = show_code(&app, &me, "laptop", &pk, fp('b', '1')).await;
    assert_eq!(shown["take_over"]["machine_id"], mid.as_str(), "{shown}");
    assert_eq!(shown["take_over"]["machine_name"], "laptop");

    // Ticked: the same machine, its key swapped.
    let took = pair(&app, &me, "laptop", &pk, Some(fp('b', '1')), true).await;
    assert_eq!(took.body["resolution"], "took_over", "{}", took.text);
    assert_eq!(took.body["machine_id"], mid.as_str());

    // Not ticked: a new machine on the same host, with a suffix.
    let new = pair(&app, &me, "laptop", &key(), Some(fp('b', '1')), false).await;
    assert_eq!(new.body["resolution"], "new", "{}", new.text);
    assert_eq!(new.body["machine_name"], "laptop (2)");

    // A second home on the host, named by the join: `laptop (dev)`.
    let dev = pair(&app, &me, "dev", &key(), Some(fp('b', '2')), false).await;
    assert_eq!(dev.body["machine_name"], "laptop (dev)", "{}", dev.text);

    // One host, three machines.
    let hosts = get(&app, "/api/v1/hosts", Some(&me)).await.body;
    let hosts = hosts["hosts"].as_array().unwrap();
    assert_eq!(hosts.len(), 1, "{hosts:?}");
    assert_eq!(hosts[0]["kind"], "computer");
    assert_eq!(hosts[0]["machines"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn an_online_machine_cannot_take_over_and_its_key_is_refused_elsewhere() {
    let app = TestApp::new();
    let (me, _) = person(&app, "c@example.com").await;
    let pk = key();
    let first = pair(&app, &me, "desk", &pk, Some(fp('c', '1')), false).await;
    let node = first.body["access_token"].as_str().unwrap().to_string();
    let r = post(
        &app,
        "/api/v1/node/heartbeat",
        Some(&node),
        json!({ "sessions": [], "fingerprint": fp('c', '1') }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);

    // The same key heartbeats from another computer: refused while online.
    let r = post(
        &app,
        "/api/v1/node/heartbeat",
        Some(&node),
        json!({ "sessions": [], "fingerprint": fp('d', '1') }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert_eq!(r.body["error"], "key_in_use");
    assert!(r.text.contains("orrery node join --force"), "{}", r.text);
    // A join with that key from there: refused too.
    let r = pair(&app, &me, "desk", &pk, Some(fp('d', '1')), false).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert_eq!(r.body["error"], "key_in_use");

    // A new key from the same home while the machine is online: a new machine.
    let r = pair(&app, &me, "desk", &key(), Some(fp('c', '1')), true).await;
    assert_eq!(r.body["resolution"], "new", "{}", r.text);
}

#[tokio::test]
async fn a_join_token_joins_once_and_can_take_over() {
    let app = TestApp::with(|c| c.dev = false, |_| {});
    let (me, _) = person(&app, "d@example.com").await;
    let t = post(
        &app,
        "/api/v1/machines/join-token",
        Some(&me),
        json!({ "take_over": true }),
    )
    .await;
    assert_eq!(t.status, StatusCode::CREATED, "{}", t.text);
    for k in ["join_token", "cloud_url", "relay_url", "expires_at"] {
        assert!(!t.body[k].is_null(), "{k}: {}", t.text);
    }
    let token = t.body["join_token"].as_str().unwrap().to_string();
    let body = json!({ "join_token": token, "public_key": key(), "os": "Windows", "name": "dev-laptop", "fingerprint": fp('e', '1') });
    let j = post(&app, "/api/v1/machines/join", None, body.clone()).await;
    assert_eq!(j.status, StatusCode::OK, "{}", j.text);
    assert_eq!(j.body["resolution"], "new");
    assert_eq!(j.body["scope"], "node");
    let mid = j.body["machine_id"].as_str().unwrap().to_string();
    // One use.
    let again = post(&app, "/api/v1/machines/join", None, body).await;
    assert_eq!(again.status, StatusCode::UNAUTHORIZED, "{}", again.text);

    // A reinstall (new key, same home), with a token issued for take-over.
    let t = post(
        &app,
        "/api/v1/machines/join-token",
        Some(&me),
        json!({ "take_over": true }),
    )
    .await;
    let token = t.body["join_token"].as_str().unwrap();
    let j = post(
        &app,
        "/api/v1/machines/join",
        None,
        json!({ "join_token": token, "public_key": key(), "fingerprint": fp('e', '1') }),
    )
    .await;
    assert_eq!(j.body["resolution"], "took_over", "{}", j.text);
    assert_eq!(j.body["machine_id"], mid.as_str());

    // The desktop app dev build's home: the token's name is the suffix.
    let t = post(
        &app,
        "/api/v1/machines/join-token",
        Some(&me),
        json!({ "name": "dev" }),
    )
    .await;
    let token = t.body["join_token"].as_str().unwrap();
    let j = post(
        &app,
        "/api/v1/machines/join",
        None,
        json!({ "join_token": token, "public_key": key(), "fingerprint": fp('e', '2') }),
    )
    .await;
    assert_eq!(j.body["machine_name"], "dev-laptop (dev)", "{}", j.text);
}

#[tokio::test]
async fn limits_are_unset_until_put() {
    let app = TestApp::new();
    let (me, _) = person(&app, "e@example.com").await;
    let j = pair(&app, &me, "box", &key(), None, false).await;
    let mid = j.body["machine_id"].as_str().unwrap().to_string();
    let m = get(&app, &format!("/api/v1/machines/{mid}"), Some(&me))
        .await
        .body;
    assert!(m["cap"].is_null(), "{m}");
    assert!(!m["host_id"].is_null(), "{m}");
    let r = put(
        &app,
        &format!("/api/v1/machines/{mid}/limits"),
        Some(&me),
        json!({ "cpu": 2, "memory_mb": 4096 }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["cap"], json!({ "cpu": 2.0, "memory_mb": 4096 }));
    let r = put(
        &app,
        &format!("/api/v1/machines/{mid}/limits"),
        Some(&me),
        json!({ "cpu": -1 }),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = put(
        &app,
        &format!("/api/v1/machines/{mid}/limits"),
        Some(&me),
        json!({}),
    )
    .await;
    assert!(r.body["cap"].is_null(), "{}", r.text);
}

#[tokio::test]
async fn config_push_is_last_write_wins_with_a_history_and_restore() {
    let app = TestApp::new();
    let (me, _) = person(&app, "f@example.com").await;
    let a = pair(&app, &me, "a", &key(), None, false).await;
    let b = pair(&app, &me, "b", &key(), None, false).await;
    let (na, ma) = (
        a.body["access_token"].as_str().unwrap().to_string(),
        a.body["machine_id"].as_str().unwrap().to_string(),
    );
    let nb = b.body["access_token"].as_str().unwrap().to_string();

    let push = |node: String, changes: Value| {
        let app = &app;
        async move {
            post(
                app,
                "/api/v1/node/config/push",
                Some(&node),
                json!({ "changes": changes }),
            )
            .await
        }
    };
    let r = push(na.clone(), json!([{ "key": "providers.anthropic.model", "value": "opus", "origin": "join", "seen_at": 1 }])).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["applied"], json!(["providers.anthropic.model"]));
    let v1 = r.body["version"].as_i64().unwrap();
    // The later write wins, in the order Cloud receives them (whatever `seen_at` says).
    let r = push(nb.clone(), json!([{ "key": "providers.anthropic.model", "value": "sonnet", "origin": "hand", "seen_at": 0 }])).await;
    assert!(r.body["version"].as_i64().unwrap() > v1, "{}", r.text);
    let cfg = get(&app, "/api/v1/config", Some(&me)).await.body;
    let model = cfg["keys"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["key"] == "providers.anthropic.model")
        .unwrap()
        .clone();
    assert_eq!(model["value"], "sonnet");
    // A secret is sealed and shown masked; a bad key is skipped, not the push.
    let r = push(
        na.clone(),
        json!([
            { "key": "providers.anthropic.apiKey", "value": "sk-ant-123456789", "origin": "flow" },
            { "key": "notify.needs", "value": true, "origin": "hand" },
        ]),
    )
    .await;
    assert_eq!(
        r.body["applied"],
        json!(["providers.anthropic.apiKey"]),
        "{}",
        r.text
    );
    assert_eq!(r.body["skipped"][0]["key"], "notify.needs");
    // The node's config carries the version.
    let r = call(&app, Method::GET, "/api/v1/node/config", Some(&na), None).await;
    let version: i64 = r.headers["x-config-version"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(version >= 3, "{version}");

    // The history: who, from where, and the previous value (masked when secret).
    let h = get(
        &app,
        "/api/v1/config/history?key=providers.anthropic.model",
        Some(&me),
    )
    .await
    .body;
    let e = h["entries"].as_array().unwrap();
    assert_eq!(e.len(), 2, "{h}");
    assert_eq!(e[0]["new"], "sonnet");
    assert_eq!(e[0]["prev"], "opus");
    assert_eq!(e[0]["origin"], "hand");
    assert_eq!(e[1]["by_machine_id"], ma.as_str());
    let h = get(
        &app,
        "/api/v1/config/history?key=providers.anthropic.apiKey",
        Some(&me),
    )
    .await;
    assert!(!h.text.contains("sk-ant-123456789"), "{}", h.text);

    // Restore puts `opus` back, as a new write.
    let id = e[0]["id"].as_str().unwrap();
    let r = post(
        &app,
        &format!("/api/v1/config/history/{id}/restore"),
        Some(&me),
        json!({}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let cfg = get(&app, "/api/v1/config", Some(&me)).await.body;
    let model = cfg["keys"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["key"] == "providers.anthropic.model")
        .unwrap()
        .clone();
    assert_eq!(model["value"], "opus");
    let h = get(
        &app,
        "/api/v1/config/history?key=providers.anthropic.model",
        Some(&me),
    )
    .await
    .body;
    assert_eq!(h["entries"][0]["origin"], "restore");

    // `null` deletes the key where it lives.
    let r = push(
        nb,
        json!([{ "key": "providers.anthropic.model", "value": null, "origin": "hand" }]),
    )
    .await;
    assert_eq!(r.body["applied"], json!(["providers.anthropic.model"]));
    let cfg = get(&app, "/api/v1/config", Some(&me)).await.body;
    assert!(
        !cfg["keys"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["key"] == "providers.anthropic.model")
    );
    // The old per-key answers still work for older nodes.
    let r = get(&app, &format!("/api/v1/machines/{ma}/changes"), Some(&me)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
}

/// Read the event stream until `done` holds for what came, or 5 s.
async fn events(
    app: &TestApp,
    token: &str,
    last: Option<&str>,
    done: impl Fn(&str) -> bool,
) -> String {
    let mut req = Request::builder()
        .uri("/api/v1/events")
        .header("authorization", format!("Bearer {token}"));
    if let Some(l) = last {
        req = req.header("last-event-id", l);
    }
    let resp = app
        .router()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers()["content-type"], "text/event-stream");
    let mut body = resp.into_body().into_data_stream();
    let mut text = String::new();
    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while let Some(Ok(chunk)) = body.next().await {
            text.push_str(&String::from_utf8_lossy(&chunk));
            if done(&text) {
                break;
            }
        }
    })
    .await;
    text
}

#[tokio::test]
async fn every_kind_of_write_is_an_event_and_last_event_id_replays_it() {
    let app = TestApp::new();
    let (me, _) = person(&app, "g@example.com").await;
    let j = pair(&app, &me, "box", &key(), None, false).await;
    let node = j.body["access_token"].as_str().unwrap().to_string();
    let sid = "0192f0c0-0000-7000-8000-000000000001";
    post(
        &app,
        "/api/v1/node/heartbeat",
        Some(&node),
        json!({ "sessions": [{ "id": sid, "state": "running" }] }),
    )
    .await;
    post(
        &app,
        &format!("/api/v1/node/sessions/{sid}/lease"),
        Some(&node),
        json!({ "epoch": null, "ttl_secs": 60 }),
    )
    .await;
    put(
        &app,
        "/api/v1/config",
        Some(&me),
        json!({ "key": "providers.anthropic.model", "value": "opus" }),
    )
    .await;

    let all = events(&app, &me, Some("0"), |t| t.contains("event: config")).await;
    for kind in ["machine", "host", "session", "lease", "config"] {
        assert!(all.contains(&format!("event: {kind}\n")), "{kind} in {all}");
    }
    assert!(all.contains("\"change\":\"started\""), "{all}");
    assert!(all.contains("id: 1\n"), "{all}");
    // Ids only, never values.
    assert!(!all.contains("opus"), "{all}");

    // An id the server never gave: reset.
    let reset = events(&app, &me, Some("99999"), |t| t.contains("event: reset")).await;
    assert!(reset.contains("event: reset\n"), "{reset}");

    // A live write reaches an open stream.
    let app2 = &app;
    let me2 = me.clone();
    let reader = events(app2, &me2, None, |t| t.contains("\"change\":\"ended\""));
    let writer = async {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        post(
            &app,
            "/api/v1/node/heartbeat",
            Some(&node),
            json!({ "sessions": [{ "id": sid, "state": "done" }] }),
        )
        .await;
    };
    let (live, _) = tokio::join!(reader, writer);
    assert!(
        live.contains("event: session\n") && live.contains("\"change\":\"ended\""),
        "{live}"
    );

    // A node token cannot read it.
    let r = get(&app, "/api/v1/events", Some(&node)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn continue_attaches_online_and_says_how_to_start_an_offline_computer() {
    let app = TestApp::new();
    let (me, _) = person(&app, "h@example.com").await;
    let j = pair(&app, &me, "box", &key(), None, false).await;
    let node = j.body["access_token"].as_str().unwrap().to_string();
    let mid = j.body["machine_id"].as_str().unwrap().to_string();
    let sid = "0192f0c0-0000-7000-8000-000000000002";
    post(
        &app,
        "/api/v1/node/heartbeat",
        Some(&node),
        json!({ "sessions": [{ "id": sid, "state": "idle" }] }),
    )
    .await;
    let r = post(
        &app,
        &format!("/api/v1/sessions/{sid}/continue"),
        Some(&me),
        json!({}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["action"], "attach");
    assert_eq!(r.body["machine_id"], mid.as_str());
    app.state.clock.advance(3600);
    let r = post(
        &app,
        &format!("/api/v1/sessions/{sid}/continue"),
        Some(&me),
        json!({}),
    )
    .await;
    assert_eq!(r.body["action"], "start_node", "{}", r.text);
    assert!(r.body["command"].as_str().unwrap().contains("orrery node"));
    let r = post(&app, "/api/v1/sessions/nope/continue", Some(&me), json!({})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    // Move to… lists every machine with its kind, computers too.
    let r = get(&app, "/api/v1/node/machines", Some(&node)).await;
    assert_eq!(r.body["machines"][0]["kind"], "computer", "{}", r.text);
}

async fn wait_state(app: &TestApp, me: &str, id: &str, want: &str) -> Value {
    for _ in 0..200 {
        let r = get(app, &format!("/api/v1/instances/{id}"), Some(me)).await;
        if r.body["state"] == want {
            return r.body;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("instance never reached `{want}`");
}

#[tokio::test]
async fn an_instance_is_a_host_with_machines_added_and_removed() {
    let app = TestApp::new();
    let (me, _) = person(&app, "i@example.com").await;
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&me),
        json!({ "name": "box-1", "size": "cx23" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    let iid = r.body["id"].as_str().unwrap().to_string();
    wait_state(&app, &me, &iid, "installing").await;
    let ud = app.provider.created.lock().unwrap()[0].user_data.clone();
    let token = ud
        .split("ORRERY_JOIN_TOKEN=")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .trim()
        .to_string();
    let j = post(
        &app,
        "/api/v1/instances/join",
        None,
        json!({ "join_token": token, "public_key": key(), "fingerprint": fp('f', '1') }),
    )
    .await;
    assert_eq!(j.status, StatusCode::OK, "{}", j.text);
    assert_eq!(j.body["resolution"], "new");
    assert_eq!(j.body["machine_name"], "box-1");
    let node = j.body["access_token"].as_str().unwrap().to_string();
    post(
        &app,
        "/api/v1/node/heartbeat",
        Some(&node),
        json!({ "sessions": [] }),
    )
    .await;
    wait_state(&app, &me, &iid, "ready").await;

    // Add a machine: `add_home {name, join_token}` to `default`.
    let r = post(
        &app,
        &format!("/api/v1/instances/{iid}/machines"),
        Some(&me),
        json!({ "name": "work" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    assert!(r.body["machine_id"].is_null());
    assert!(r.body["pending_command_id"].is_string());
    let cmds = get(&app, "/api/v1/node/commands", Some(&node)).await.body;
    let add = cmds["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "add_home")
        .expect("add_home")
        .clone();
    assert_eq!(add["args"]["name"], "work");
    let jt = add["args"]["join_token"].as_str().unwrap();
    let w = post(
        &app,
        "/api/v1/machines/join",
        None,
        json!({ "join_token": jt, "public_key": key(), "fingerprint": fp('f', '2') }),
    )
    .await;
    assert_eq!(w.status, StatusCode::OK, "{}", w.text);
    assert_eq!(w.body["machine_name"], "box-1 (work)");
    let work = w.body["machine_id"].as_str().unwrap().to_string();
    let r = post(
        &app,
        &format!("/api/v1/instances/{iid}/machines"),
        Some(&me),
        json!({ "name": "default" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // One host, the instance's, with both machines; power names them.
    let hosts = get(&app, "/api/v1/hosts", Some(&me)).await.body;
    let h = &hosts["hosts"][0];
    assert_eq!(h["kind"], "instance");
    assert_eq!(h["instance_id"], iid.as_str());
    assert_eq!(h["power"], "on");
    assert_eq!(h["machines"].as_array().unwrap().len(), 2, "{hosts}");
    let m = get(&app, &format!("/api/v1/machines/{work}"), Some(&me))
        .await
        .body;
    assert_eq!(m["kind"], "instance");
    assert_eq!(m["instance"]["id"], iid.as_str());
    let off = post(
        &app,
        &format!("/api/v1/instances/{iid}/power-off"),
        Some(&me),
        json!({}),
    )
    .await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.text);
    assert_eq!(off.body["machines"], json!(["box-1", "box-1 (work)"]));
    // A session there: Start & continue powers the instance on.
    let wn = w.body["access_token"].as_str().unwrap().to_string();
    let sid = "0192f0c0-0000-7000-8000-000000000003";
    let _ = post(
        &app,
        "/api/v1/node/heartbeat",
        Some(&wn),
        json!({ "sessions": [{ "id": sid, "state": "idle" }] }),
    )
    .await;
    app.state.clock.advance(3600);
    let r = post(
        &app,
        &format!("/api/v1/sessions/{sid}/continue"),
        Some(&me),
        json!({}),
    )
    .await;
    assert_eq!(r.body["action"], "powering_on", "{}", r.text);
    assert_eq!(r.body["instance_id"], iid.as_str());
    wait_state(&app, &me, &iid, "ready").await;

    // Remove `work`: `remove_home {name}` to `default`; `default` itself is the instance.
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/machines/{work}"),
        Some(&me),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.text);
    let cmds = get(&app, "/api/v1/node/commands", Some(&node)).await.body;
    let rm = cmds["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "remove_home")
        .expect("remove_home")
        .clone();
    assert_eq!(rm["args"]["name"], "work");
    let mid = j.body["machine_id"].as_str().unwrap();
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/machines/{mid}"),
        Some(&me),
        None,
    )
    .await;
    assert_eq!(r.body["error"], "is_instance");
}
