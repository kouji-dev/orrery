//! The production layer: routes the web app needed, the real integrations
//! against mock servers (SMTP transport, Web Push, Stripe, Hetzner), and the
//! hardening (CSRF, rate limits, CORS, JSON errors, static serving).
//! Run one with `cargo test -p orrery-cloud --test production <filter>`.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use ed25519_dalek::SigningKey;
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

impl Resp {
    fn cookies(&self) -> Vec<String> {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().to_string())
            .collect()
    }
    fn cookie(&self, name: &str) -> Option<String> {
        self.cookies().iter().find_map(|c| {
            c.split(';')
                .next()
                .and_then(|kv| kv.strip_prefix(&format!("{name}=")))
                .map(str::to_string)
        })
    }
}

async fn send(
    app: &TestApp,
    method: Method,
    uri: &str,
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> Resp {
    let mut req = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        req = req.header(*k, *v);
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
    let auth = token.map(|t| format!("Bearer {t}"));
    let h: Vec<(&str, &str)> = auth.iter().map(|a| ("authorization", a.as_str())).collect();
    send(app, method, uri, &h, body).await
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

fn magic_token_from(body: &str) -> String {
    let at = body.find("token=").unwrap() + 6;
    body[at..]
        .split(|c: char| c.is_whitespace())
        .next()
        .unwrap()
        .to_string()
}

/// Sign in by magic link; returns the verify response (cookies) and the session token.
async fn sign_in_resp(app: &TestApp, email: &str) -> (Resp, String) {
    let r = post(
        app,
        "/api/v1/auth/magic/start",
        None,
        json!({ "email": email }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    // The link works in the browser that asked for it (its `orrery_signin` cookie).
    let browser = format!(
        "orrery_signin={}",
        r.cookie("orrery_signin").expect("orrery_signin")
    );
    let t = {
        let sent = app.mailer.sent.lock().unwrap();
        magic_token_from(&sent.last().expect("a mail").2)
    };
    // The link opens a confirm page and spends nothing (review I2)...
    let page = send(
        app,
        Method::GET,
        &format!("/api/v1/auth/magic/verify?token={t}"),
        &[("cookie", browser.as_str())],
        None,
    )
    .await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert!(
        page.text
            .contains(r#"<form method="post" action="/api/v1/auth/magic/verify">"#),
        "{}",
        page.text
    );
    // ...and its "Sign in" button POSTs the token, which signs in.
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/auth/magic/verify")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::COOKIE, browser.as_str())
        .body(Body::from(format!("token={t}")))
        .unwrap();
    let r = send_req(app, req).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.text);
    let s = r.cookie("orrery_session").unwrap();
    (r, s)
}

async fn sign_in(app: &TestApp, email: &str) -> String {
    sign_in_resp(app, email).await.1
}

async fn pair_node(app: &TestApp, web: &str, name: &str) -> (String, String) {
    let sk = SigningKey::from_bytes(&orrery_cloud::crypto::random_bytes::<32>());
    let pk = b64(sk.verifying_key().as_bytes());
    let s = post(
        app,
        "/api/v1/pair/start",
        None,
        json!({ "kind": "node", "name": name, "os": "Linux", "public_key": pk }),
    )
    .await;
    assert_eq!(s.status, StatusCode::CREATED, "{}", s.text);
    let code = s.body["user_code"].as_str().unwrap().to_string();
    let device = s.body["device_code"].as_str().unwrap().to_string();
    let r = post(
        app,
        "/api/v1/pair/approve",
        Some(web),
        json!({ "user_code": code }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = post(
        app,
        "/api/v1/pair/poll",
        None,
        json!({ "device_code": device }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    (
        r.body["access_token"].as_str().unwrap().into(),
        r.body["machine_id"].as_str().unwrap().into(),
    )
}

async fn heartbeat(app: &TestApp, node: &str, body: Value) -> Resp {
    let r = post(app, "/api/v1/node/heartbeat", Some(node), body).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r
}

fn http() -> reqwest::Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::new()
}

// ---------------------------------------------------------------- gaps

#[tokio::test]
async fn start_session_reaches_the_node_and_its_row_waits_for_the_report() {
    let app = TestApp::new();
    let web = sign_in(&app, "s@example.com").await;
    let (node, mid) = pair_node(&app, &web, "laptop").await;

    // Offline: refused with what to do.
    let body = json!({ "machine_id": mid, "repo": "kouji/orrery", "agent": "claude", "prompt": "fix the flaky test", "profile": "work" });
    let r = post(&app, "/api/v1/sessions", Some(&web), body.clone()).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert_eq!(r.body["error"], "machine_offline");

    heartbeat(&app, &node, json!({ "sessions": [] })).await;
    let r = post(&app, "/api/v1/sessions", Some(&web), body).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    let sid = r.body["id"].as_str().unwrap().to_string();
    assert_eq!(r.body["attach_url"], format!("/relay/attach/{mid}/{sid}"));
    assert_eq!(r.body["woken"], true);
    assert_eq!(
        app.hint.sent.lock().unwrap().last().unwrap(),
        &(mid.clone(), "commands".to_string())
    );

    // The session shows at once.
    let r = get(&app, "/api/v1/sessions", Some(&web)).await;
    let s = &r.body["sessions"][0];
    assert_eq!(s["id"], sid.as_str());
    assert_eq!(s["repo"], "kouji/orrery");
    assert_eq!(s["attach_url"], format!("/relay/attach/{mid}/{sid}"));

    // A client token cannot fetch node commands; the node can, prompt opened.
    let r = get(&app, "/api/v1/node/commands", Some(&web)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = get(&app, "/api/v1/node/commands", Some(&node)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let cmd = &r.body["commands"][0];
    assert_eq!(cmd["kind"], "start_session");
    assert_eq!(cmd["session_id"], sid.as_str());
    assert_eq!(cmd["prompt"], "fix the flaky test");
    assert_eq!(cmd["args"]["agent"], "claude");
    assert_eq!(
        cmd["args"]["profile"], "work",
        "the picked profile reaches the node"
    );
    let cid = cmd["id"].as_str().unwrap().to_string();

    // The prompt is stored sealed, never in the clear.
    let raw: Vec<u8> = app
        .state
        .db
        .call(|c| Ok(c.query_row("SELECT sealed FROM node_commands", [], |r| r.get(0))?))
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&raw).contains("flaky"));

    // A heartbeat that does not list it yet keeps the row; the heartbeat says work waits.
    let r = heartbeat(&app, &node, json!({ "sessions": [] })).await;
    assert_eq!(r.body["pending_commands"], 1);
    let r = get(&app, "/api/v1/sessions", Some(&web)).await;
    assert_eq!(r.body["sessions"].as_array().unwrap().len(), 1);

    // Ack erases the sealed message; then the node's report rules.
    let r = post(
        &app,
        &format!("/api/v1/node/commands/{cid}/ack"),
        Some(&node),
        json!({ "ok": true }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let sealed: Option<Vec<u8>> = app
        .state
        .db
        .call(|c| Ok(c.query_row("SELECT sealed FROM node_commands", [], |r| r.get(0))?))
        .await
        .unwrap();
    assert!(sealed.is_none());
    heartbeat(&app, &node, json!({ "sessions": [] })).await;
    let r = get(&app, "/api/v1/sessions", Some(&web)).await;
    assert!(r.body["sessions"].as_array().unwrap().is_empty());

    // Bad input says what to do.
    let r = post(
        &app,
        "/api/v1/sessions",
        Some(&web),
        json!({ "machine_id": mid, "repo": "", "agent": "a", "prompt": "x" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = post(
        &app,
        "/api/v1/sessions",
        Some(&web),
        json!({ "machine_id": mid, "repo": "r", "agent": "a", "prompt": "x", "profile": "a b" }),
    )
    .await;
    assert_eq!(r.body["error"], "bad_profile", "{}", r.text);
    let r = post(
        &app,
        "/api/v1/sessions",
        Some(&web),
        json!({ "machine_id": "nope", "repo": "r", "agent": "a", "prompt": "x" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

/// "Install from a source" (plan 03): queued for the node, woken by the
/// relay hint, `running` from its first progress line (never handed out
/// twice), its output and the node's inventory read back by the web app.
#[tokio::test]
async fn install_from_a_source_runs_on_the_node_and_reports_back() {
    let app = TestApp::new();
    let web = sign_in(&app, "i@example.com").await;
    let (node, mid) = pair_node(&app, &web, "pc").await;
    let install = format!("/api/v1/machines/{mid}/extensions/install");

    // Offline: refused with what to do.
    let r = post(&app, &install, Some(&web), json!({ "source": "./ext" })).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert_eq!(r.body["error"], "machine_offline");

    heartbeat(
        &app,
        &node,
        json!({ "sessions": [], "extensions": [{ "id": "git", "version": "0.1.0" }] }),
    )
    .await;
    // Never an option, never credentials in the source.
    for (bad, code) in [
        ("--yes", "bad_source"),
        (
            "https://me:ghp_x@github.com/a/b.git",
            "source_has_credentials",
        ),
    ] {
        let r = post(&app, &install, Some(&web), json!({ "source": bad })).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
        assert_eq!(r.body["error"], code, "{}", r.text);
    }
    let r = post(
        &app,
        &install,
        Some(&web),
        json!({ "source": "./ext/buildgraph" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    assert_eq!(r.body["state"], "pending");
    assert_eq!(r.body["woken"], true);
    let cid = r.body["id"].as_str().unwrap().to_string();
    assert_eq!(
        app.hint.sent.lock().unwrap().last().unwrap(),
        &(mid.clone(), "commands".to_string())
    );
    let status = format!("/api/v1/machines/{mid}/commands/{cid}");

    // The node fetches it; another account cannot read it.
    let r = get(&app, "/api/v1/node/commands", Some(&node)).await;
    let cmd = &r.body["commands"][0];
    assert_eq!(cmd["kind"], "install_extension");
    assert_eq!(cmd["args"]["source"], "./ext/buildgraph");
    let other = sign_in(&app, "o@example.com").await;
    assert_eq!(
        get(&app, &status, Some(&other)).await.status,
        StatusCode::NOT_FOUND
    );

    // Its first lines: running, and no longer handed out.
    let progress = format!("/api/v1/node/commands/{cid}/progress");
    let r = post(
        &app,
        &progress,
        Some(&node),
        json!({ "lines": ["installing ./ext/buildgraph"] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = get(&app, "/api/v1/node/commands", Some(&node)).await;
    assert!(
        r.body["commands"].as_array().unwrap().is_empty(),
        "{}",
        r.text
    );
    post(
        &app,
        &progress,
        Some(&node),
        json!({ "lines": ["installed buildgraph 1.2.0 into the user layer"] }),
    )
    .await;
    let r = get(&app, &status, Some(&web)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["state"], "running");
    assert_eq!(r.body["progress"].as_array().unwrap().len(), 2);
    // A web token cannot post a node's progress.
    assert_eq!(
        post(&app, &progress, Some(&web), json!({ "lines": ["x"] }))
            .await
            .status,
        StatusCode::FORBIDDEN
    );

    // Done, with the inventory after it: the machine's list shows it at once.
    let r = post(
        &app,
        &format!("/api/v1/node/commands/{cid}/ack"),
        Some(&node),
        json!({ "ok": true, "extensions": [{ "id": "git", "version": "0.1.0", "source": "builtin" }, { "id": "buildgraph", "version": "1.2.0", "source": "user" }] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = get(&app, &status, Some(&web)).await;
    assert_eq!(r.body["state"], "done");
    assert!(r.body["failure"].is_null());
    let m = get(&app, &format!("/api/v1/machines/{mid}"), Some(&web)).await;
    assert_eq!(m.body["extensions"][1]["id"], "buildgraph");

    // A refusal is the node's words.
    let r = post(&app, &install, Some(&web), json!({ "source": "nope" })).await;
    let cid = r.body["id"].as_str().unwrap().to_string();
    post(
        &app,
        &format!("/api/v1/node/commands/{cid}/ack"),
        Some(&node),
        json!({ "ok": false, "error": "nope: not in the registry index; pass --index <path>" }),
    )
    .await;
    let r = get(
        &app,
        &format!("/api/v1/machines/{mid}/commands/{cid}"),
        Some(&web),
    )
    .await;
    assert_eq!(r.body["state"], "failed");
    assert!(r.body["failure"].as_str().unwrap().contains("--index"));

    // A started install that never finishes fails by itself.
    let r = post(&app, &install, Some(&web), json!({ "source": "./slow" })).await;
    let cid = r.body["id"].as_str().unwrap().to_string();
    post(
        &app,
        &format!("/api/v1/node/commands/{cid}/progress"),
        Some(&node),
        json!({ "lines": ["cloning"] }),
    )
    .await;
    app.state.clock.advance(901);
    let r = get(
        &app,
        &format!("/api/v1/machines/{mid}/commands/{cid}"),
        Some(&web),
    )
    .await;
    assert_eq!(r.body["state"], "failed", "{}", r.text);
    assert!(
        r.body["failure"]
            .as_str()
            .unwrap()
            .contains("did not finish")
    );
}

#[tokio::test]
async fn unacknowledged_start_expires_and_fails_its_session() {
    let app = TestApp::new();
    let web = sign_in(&app, "e@example.com").await;
    let (node, mid) = pair_node(&app, &web, "pc").await;
    heartbeat(&app, &node, json!({})).await;
    let r = post(
        &app,
        "/api/v1/sessions",
        Some(&web),
        json!({ "machine_id": mid, "repo": "r", "agent": "a", "prompt": "hi" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    app.state.clock.advance(601);
    let r = get(&app, "/api/v1/node/commands", Some(&node)).await;
    assert!(r.body["commands"].as_array().unwrap().is_empty());
    let r = get(&app, "/api/v1/sessions", Some(&web)).await;
    assert_eq!(r.body["sessions"][0]["state"], "failed");
}

#[tokio::test]
async fn stop_cancels_a_pending_start_or_tells_the_node() {
    let app = TestApp::new();
    let web = sign_in(&app, "stop@example.com").await;
    let (node, mid) = pair_node(&app, &web, "pc").await;
    heartbeat(&app, &node, json!({})).await;
    let r = post(
        &app,
        "/api/v1/sessions",
        Some(&web),
        json!({ "machine_id": mid, "repo": "r", "agent": "a", "prompt": "hi" }),
    )
    .await;
    let sid = r.body["id"].as_str().unwrap().to_string();
    let r = post(
        &app,
        &format!("/api/v1/sessions/{mid}/{sid}/stop"),
        Some(&web),
        json!({}),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    assert_eq!(r.body["state"], "cancelled");
    let r = get(&app, "/api/v1/node/commands", Some(&node)).await;
    assert!(
        r.body["commands"].as_array().unwrap().is_empty(),
        "{}",
        r.text
    );

    // A running session: the node is asked to stop it.
    heartbeat(
        &app,
        &node,
        json!({ "sessions": [{ "id": "live", "state": "running" }] }),
    )
    .await;
    let r = post(
        &app,
        &format!("/api/v1/sessions/{mid}/live/stop"),
        Some(&web),
        json!({}),
    )
    .await;
    assert_eq!(r.body["state"], "stopping", "{}", r.text);
    let r = get(&app, "/api/v1/node/commands", Some(&node)).await;
    assert_eq!(r.body["commands"][0]["kind"], "stop_session");
    assert_eq!(r.body["commands"][0]["session_id"], "live");
    let r = post(
        &app,
        &format!("/api/v1/sessions/{mid}/nope/stop"),
        Some(&web),
        json!({}),
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn restart_a_node_or_reboot_an_instance() {
    let app = TestApp::new();
    let web = sign_in(&app, "r@example.com").await;
    let (node, mid) = pair_node(&app, &web, "pc").await;
    let r = post(
        &app,
        &format!("/api/v1/machines/{mid}/restart"),
        Some(&web),
        json!({}),
    )
    .await;
    assert_eq!(r.status, StatusCode::CONFLICT, "offline: {}", r.text);
    heartbeat(&app, &node, json!({})).await;
    let r = post(
        &app,
        &format!("/api/v1/machines/{mid}/restart"),
        Some(&web),
        json!({}),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    assert_eq!(r.body["restart"], "node");
    let r = get(&app, "/api/v1/node/commands", Some(&node)).await;
    assert_eq!(r.body["commands"][0]["kind"], "restart");
    let r = get(&app, &format!("/api/v1/machines/{mid}"), Some(&web)).await;
    assert!(r.body["restart_requested_at"].is_i64());
    let r = post(
        &app,
        &format!("/api/v1/machines/{mid}/restart"),
        Some(&web),
        json!({ "hard": true }),
    )
    .await;
    assert_eq!(
        r.status,
        StatusCode::BAD_REQUEST,
        "a computer cannot be rebooted: {}",
        r.text
    );
    let r = post(&app, "/api/v1/machines/nope/restart", Some(&web), json!({})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

/// `ctx_pct` passes through to `/sessions`: as the node said it, kept when a
/// later report leaves it out, refused past 100.
#[tokio::test]
async fn heartbeat_ctx_pct_is_served_on_sessions() {
    let app = TestApp::new();
    let web = sign_in(&app, "ctx@example.com").await;
    let (node, _mid) = pair_node(&app, &web, "pc").await;
    heartbeat(
        &app,
        &node,
        json!({ "sessions": [{ "id": "s1", "state": "running", "cost_usd": 0.42, "ctx_pct": 63 }] }),
    )
    .await;
    let s = get(&app, "/api/v1/sessions", Some(&web)).await;
    let row = &s.body["sessions"][0];
    assert_eq!(
        (row["cost_usd"].clone(), row["ctx_pct"].clone()),
        (json!(0.42), json!(63)),
        "{}",
        s.text
    );
    heartbeat(
        &app,
        &node,
        json!({ "sessions": [{ "id": "s1", "state": "done" }] }),
    )
    .await;
    let s = get(&app, "/api/v1/sessions", Some(&web)).await;
    assert_eq!(s.body["sessions"][0]["ctx_pct"], 63, "kept: {}", s.text);
    let r = post(
        &app,
        "/api/v1/node/heartbeat",
        Some(&node),
        json!({ "sessions": [{ "id": "s1", "state": "running", "ctx_pct": 140 }] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
    assert!(r.text.contains("ctx_pct"), "{}", r.text);
}

#[tokio::test]
async fn heartbeat_metadata_extensions_and_session_fields_are_served() {
    let app = TestApp::new();
    let web = sign_in(&app, "h@example.com").await;
    let (node, mid) = pair_node(&app, &web, "pc").await;
    heartbeat(
        &app,
        &node,
        json!({
            "uptime_s": 100, "latency_ms": 42, "location": "Paris",
            "extensions": [{ "id": "git", "version": "1.2.0" }, { "id": "pi", "version": "0.3.1", "enabled": false, "kind": "agent" }],
            "sessions": [{ "id": "s1", "state": "running", "repo": "r", "branch": "feat/x", "model": "claude-sonnet",
                           "tokens": { "input": 1200, "output": 340 }, "cost_usd": 0.12, "open_in": ["tui", "web"] }]
        }),
    )
    .await;
    app.state.clock.advance(10);
    let m = get(&app, &format!("/api/v1/machines/{mid}"), Some(&web)).await;
    assert_eq!(m.body["extensions"][0]["id"], "git");
    assert_eq!(m.body["extensions"][1]["enabled"], false);
    // The test clock is the wall clock plus an offset: a second may tick
    // between the heartbeat and this read.
    let up = m.body["uptime_s"].as_i64().unwrap();
    assert!((110..=111).contains(&up), "{up}");
    assert_eq!(m.body["latency_ms"], 42);
    assert_eq!(m.body["location"], "Paris");
    let s = &m.body["sessions"][0];
    assert_eq!(s["branch"], "feat/x");
    assert_eq!(s["model"], "claude-sonnet");
    assert_eq!(s["tokens"]["input"], 1200);
    assert_eq!(s["cost_usd"], 0.12);
    assert_eq!(s["open_in"], json!(["tui", "web"]));
    // A heartbeat without `extensions` keeps the last inventory.
    heartbeat(&app, &node, json!({ "sessions": [] })).await;
    let m = get(&app, &format!("/api/v1/machines/{mid}"), Some(&web)).await;
    assert_eq!(m.body["extensions"].as_array().unwrap().len(), 2);
    // Offline: no uptime.
    app.state.clock.advance(1000);
    let m = get(&app, &format!("/api/v1/machines/{mid}"), Some(&web)).await;
    assert!(m.body["uptime_s"].is_null());
    let r = post(
        &app,
        "/api/v1/node/heartbeat",
        Some(&node),
        json!({ "sessions": [{ "id": "x", "state": "running", "open_in": [""] }] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn notify_keys_are_validated_kept_off_nodes_and_honoured_by_push() {
    let app = TestApp::new();
    let web = sign_in(&app, "n@example.com").await;
    let (node, mid) = pair_node(&app, &web, "pc").await;
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "key": "notify.done", "value": true }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "key": "notify.bogus", "value": true }),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "key": "notify.quietStart", "value": "25:00" }),
    )
    .await;
    assert_eq!(r.body["error"], "bad_value");
    let r = put(
        &app,
        &format!("/api/v1/machines/{mid}/config"),
        Some(&web),
        json!({ "key": "notify.done", "value": true }),
    )
    .await;
    assert_eq!(r.body["error"], "user_layer_only");

    // Quiet hours around now: `done` is held, `needs` still comes through.
    let now = app.state.now();
    let mins = now.rem_euclid(86_400) / 60;
    let hhmm = |m: i64| {
        format!(
            "{:02}:{:02}",
            m.rem_euclid(1440) / 60,
            m.rem_euclid(1440) % 60
        )
    };
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "keys": [
            { "key": "notify.quiet", "value": true },
            { "key": "notify.quietStart", "value": hhmm(mins - 60) },
            { "key": "notify.quietEnd", "value": hhmm(mins + 60) },
            { "key": "notify.utcOffset", "value": 0 },
            { "key": "providers.anthropic.model", "value": "claude" }
        ] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = post(
        &app,
        "/api/v1/push/subscriptions",
        Some(&web),
        json!({ "endpoint": "https://fcm.googleapis.com/fcm/send/sub-1", "keys": { "p256dh": "k", "auth": "a" } }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED);
    let r = post(
        &app,
        "/api/v1/node/notify",
        Some(&node),
        json!({ "session_id": "s", "kind": "done" }),
    )
    .await;
    assert_eq!(r.body["suppressed"], "quiet hours", "{}", r.text);
    let r = post(
        &app,
        "/api/v1/node/notify",
        Some(&node),
        json!({ "session_id": "s", "kind": "needs" }),
    )
    .await;
    assert_eq!(r.body["sent"], 1, "{}", r.text);
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "key": "notify.needs", "value": false }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = post(
        &app,
        "/api/v1/node/notify",
        Some(&node),
        json!({ "session_id": "s", "kind": "needs" }),
    )
    .await;
    assert_eq!(r.body["suppressed"], "turned off in settings");

    // The node's config.toml has the provider key but no notify section.
    let r = get(&app, "/api/v1/node/config", Some(&node)).await;
    assert!(r.text.contains("anthropic"), "{}", r.text);
    assert!(!r.text.contains("notify"), "{}", r.text);

    // A gone subscription is dropped.
    post(
        &app,
        "/api/v1/push/subscriptions",
        Some(&web),
        json!({ "endpoint": "https://fcm.googleapis.com/fcm/send/gone/2", "keys": { "p256dh": "k", "auth": "a" } }),
    )
    .await;
    put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "key": "notify.needs", "value": true }),
    )
    .await;
    let r = post(
        &app,
        "/api/v1/node/notify",
        Some(&node),
        json!({ "session_id": "s", "kind": "needs" }),
    )
    .await;
    assert_eq!(r.body["removed"], 1, "{}", r.text);
    let r = get(&app, "/api/v1/push/subscriptions", Some(&web)).await;
    assert_eq!(r.body["subscriptions"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn config_batch_is_atomic() {
    let app = TestApp::new();
    let web = sign_in(&app, "b@example.com").await;
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "keys": [
            { "key": "providers.openai.apiKey", "value": "sk-good-one-1234567890" },
            { "key": "extensions.git.enabled", "value": true },
            { "key": "nonsense.key", "value": 1 }
        ] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
    assert!(
        r.body["message"].as_str().unwrap().contains("nonsense"),
        "{}",
        r.text
    );
    let r = get(&app, "/api/v1/config", Some(&web)).await;
    assert!(
        r.body["keys"].as_array().unwrap().is_empty(),
        "nothing written: {}",
        r.text
    );

    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "keys": [
            { "key": "providers.openai.apiKey", "value": "sk-good-one-1234567890" },
            { "key": "extensions.git.enabled", "value": true }
        ] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    // The two, and `providers.default`: the first provider saved (decision 0012 §6).
    assert_eq!(r.body["keys"].as_array().unwrap().len(), 3, "{}", r.text);
    assert_eq!(r.body["keys"][1]["key"], "providers.default");
    assert_eq!(r.body["keys"][1]["value"], "openai");
    assert_eq!(r.body["keys"][2]["secret"], true);

    // Delete and set in one save.
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "delete": ["extensions.git.enabled"], "keys": [{ "key": "extensions.git", "value": { "enabled": false } }] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let keys: Vec<&str> = r.body["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        vec![
            "extensions.git",
            "providers.default",
            "providers.openai.apiKey"
        ]
    );
    let r = put(&app, "/api/v1/config", Some(&web), json!({ "keys": [] })).await;
    assert_eq!(r.body["error"], "empty_batch");
}

#[tokio::test]
async fn me_has_the_relay_display_currency_and_push_key() {
    let app = TestApp::new();
    let web = sign_in(&app, "m@example.com").await;
    let r = get(&app, "/api/v1/me", Some(&web)).await;
    assert_eq!(r.body["relay"]["url"], "wss://relay.test");
    assert_eq!(r.body["relay"]["attach_base"], "/relay/attach");
    assert_eq!(r.body["account"]["display_currency"], "EUR");
    assert_eq!(r.body["push"]["vapid_public_key"], "BTestVapidPublicKey");
    let r = call(
        &app,
        Method::PATCH,
        "/api/v1/me",
        Some(&web),
        Some(json!({ "display_currency": "usd" })),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["account"]["display_currency"], "USD");
    let r = call(
        &app,
        Method::PATCH,
        "/api/v1/me",
        Some(&web),
        Some(json!({ "display_currency": "XYZ" })),
    )
    .await;
    assert_eq!(r.body["error"], "bad_currency");

    let r = get(&app, "/api/v1/instances/sizes", Some(&web)).await;
    assert_eq!(r.body["currency"], "EUR");
    assert_eq!(r.body["display_currency"], "USD");
    let small = &r.body["sizes"][0];
    assert_eq!(small["total_cents"], 999);
    assert_eq!(small["display"]["currency"], "USD");
    assert_eq!(small["display"]["cents"], 1079);
    assert_eq!(small["display"]["approximate"], true);
    let r = get(&app, "/api/v1/instances/sizes?currency=GBP", None).await;
    assert_eq!(r.body["sizes"][0]["display"]["currency"], "GBP");
    let r = get(&app, "/api/v1/push/vapid", None).await;
    assert_eq!(r.body["public_key"], "BTestVapidPublicKey");
}

#[tokio::test]
async fn ssh_keys_reach_cloud_init_and_the_firewall() {
    let app = TestApp::new();
    let web = sign_in(&app, "k@example.com").await;
    let key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl me@laptop";
    let r = post(
        &app,
        "/api/v1/ssh-keys",
        Some(&web),
        json!({ "public_key": key }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    let kid = r.body["id"].as_str().unwrap().to_string();
    assert_eq!(r.body["name"], "me@laptop");
    let r = post(
        &app,
        "/api/v1/ssh-keys",
        Some(&web),
        json!({ "public_key": key }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    let r = post(
        &app,
        "/api/v1/ssh-keys",
        Some(&web),
        json!({ "public_key": "ssh-ed25519 nope" }),
    )
    .await;
    assert_eq!(r.body["error"], "bad_ssh_key");

    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "box", "size": "cx22", "ssh_keys": [kid] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    let iid = r.body["id"].as_str().unwrap().to_string();
    assert_eq!(r.body["ssh_keys"][0]["id"], kid.as_str());
    // Wait for provisioning to send the request.
    for _ in 0..200 {
        if !app.provider.created.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let req = app.provider.created.lock().unwrap()[0].clone();
    assert!(req.user_data.contains("ssh_authorized_keys:"));
    assert!(req.user_data.contains(key));
    assert!(req.user_data.contains("ufw allow 22/tcp"));
    assert!(req.user_data.contains("PasswordAuthentication no"));
    let (fw_id, fw) = app.provider.firewalls.lock().unwrap()[0].clone();
    assert!(fw.allow_ssh);
    assert_eq!(req.firewall_ids, vec![fw_id.clone()]);

    // Without keys, port 22 stays shut.
    let r = put(
        &app,
        &format!("/api/v1/instances/{iid}/ssh-keys"),
        Some(&web),
        json!({ "key_ids": [] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["port_22"], "closed");
    assert!(!app.provider.firewalls.lock().unwrap()[0].1.allow_ssh);
    let r = put(
        &app,
        &format!("/api/v1/instances/{iid}/ssh-keys"),
        Some(&web),
        json!({ "key_ids": ["not-mine"] }),
    )
    .await;
    assert_eq!(r.body["error"], "bad_ssh_key");

    // Destroy deletes the instance's firewall too.
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/instances/{iid}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    for _ in 0..200 {
        if !app.provider.firewalls_deleted.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(app.provider.firewalls_deleted.lock().unwrap()[0], fw_id);

    // A second instance without keys: no SSH anywhere.
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "quiet", "size": "cx22" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    for _ in 0..200 {
        if app.provider.created.lock().unwrap().len() == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let req = app.provider.created.lock().unwrap()[1].clone();
    assert!(!req.user_data.contains("ssh_authorized_keys"));
    assert!(!req.user_data.contains("22/tcp"));
}

#[tokio::test]
async fn card_setup_and_billing_summary_with_the_mock() {
    let app = TestApp::new();
    let web = sign_in(&app, "c@example.com").await;
    let r = get(&app, "/api/v1/billing", Some(&web)).await;
    assert!(r.body["card"].is_null());
    assert_eq!(r.body["card_required"], false);
    assert_eq!(r.body["display"]["currency"], "EUR");
    let r = post(&app, "/api/v1/billing/card", Some(&web), json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(
        r.body["url"]
            .as_str()
            .unwrap()
            .starts_with("https://billing.test/setup")
    );
}

// ---------------------------------------------------------------- hardening

#[tokio::test]
async fn csrf_guards_cookie_writes_and_not_bearer_ones() {
    let app = TestApp::new();
    let (verify, session) = sign_in_resp(&app, "x@example.com").await;
    let csrf = verify
        .cookie("orrery_csrf")
        .expect("csrf cookie with the session");
    let cookie_line = verify
        .cookies()
        .into_iter()
        .find(|c| c.starts_with("orrery_csrf="))
        .unwrap();
    assert!(!cookie_line.contains("HttpOnly"), "the page must read it");
    assert!(cookie_line.contains("SameSite=Strict"));
    let sess_line = verify
        .cookies()
        .into_iter()
        .find(|c| c.starts_with("orrery_session="))
        .unwrap();
    assert!(sess_line.contains("HttpOnly") && sess_line.contains("SameSite=Lax"));

    let cookie = format!("orrery_session={session}; orrery_csrf={csrf}");
    // Reads need nothing.
    let r = send(
        &app,
        Method::GET,
        "/api/v1/me",
        &[("cookie", &cookie)],
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    // A cookie write without the header is refused.
    let r = send(
        &app,
        Method::PUT,
        "/api/v1/config",
        &[("cookie", &cookie)],
        Some(json!({ "key": "notify.done", "value": false })),
    )
    .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text);
    assert_eq!(r.body["error"], "csrf");
    let r = send(
        &app,
        Method::PUT,
        "/api/v1/config",
        &[("cookie", &cookie), ("x-csrf-token", "wrong")],
        Some(json!({ "key": "notify.done", "value": false })),
    )
    .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = send(
        &app,
        Method::PUT,
        "/api/v1/config",
        &[("cookie", &cookie), ("x-csrf-token", &csrf)],
        Some(json!({ "key": "notify.done", "value": false })),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    // GET /csrf returns the same token.
    let r = send(
        &app,
        Method::GET,
        "/api/v1/csrf",
        &[("cookie", &cookie)],
        None,
    )
    .await;
    assert_eq!(r.body["token"], csrf.as_str());
    // A browser that lost the csrf cookie gets it back on its next request.
    let r = send(
        &app,
        Method::GET,
        "/api/v1/me",
        &[("cookie", &format!("orrery_session={session}"))],
        None,
    )
    .await;
    assert_eq!(r.cookie("orrery_csrf").as_deref(), Some(csrf.as_str()));
    // Bearer clients (TUI, desktop app, nodes) are not cookie-borne.
    let r = put(
        &app,
        "/api/v1/config",
        Some(&session),
        json!({ "key": "notify.done", "value": true }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    // Logout clears both cookies.
    let r = send(
        &app,
        Method::POST,
        "/api/v1/auth/logout",
        &[("cookie", &cookie), ("x-csrf-token", &csrf)],
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.text);
    assert_eq!(r.cookie("orrery_csrf").as_deref(), Some(""));
}

#[tokio::test]
async fn rate_limiter_trips_on_magic_links_and_pairing_codes() {
    let app = TestApp::with(|c| c.rate_limit_per_minute = 5, |_| {});
    for i in 0..5 {
        let r = post(
            &app,
            "/api/v1/auth/magic/start",
            None,
            json!({ "email": format!("u{i}@example.com") }),
        )
        .await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    }
    let r = post(
        &app,
        "/api/v1/auth/magic/start",
        None,
        json!({ "email": "u@example.com" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS, "{}", r.text);
    assert_eq!(r.body["error"], "rate_limited");
    assert!(r.headers.get(header::RETRY_AFTER).is_some());
    // Another group has its own bucket.
    let r = post(
        &app,
        "/api/v1/pair/start",
        None,
        json!({ "kind": "client", "name": "tui" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED);
}

/// Magic links per email address (on top of per IP): the 6th within 15 minutes
/// gets the same 202 but no mail, and is counted; `+tags` and case share a bucket.
#[tokio::test]
async fn magic_links_limited_per_email_without_enumeration() {
    let app = TestApp::new();
    let start = |email: &'static str| {
        let app = &app;
        async move {
            post(
                app,
                "/api/v1/auth/magic/start",
                None,
                json!({ "email": email }),
            )
            .await
        }
    };
    let sent = || app.mailer.sent.lock().unwrap().len();
    let first = start("ada@example.com").await;
    assert_eq!(first.status, StatusCode::ACCEPTED, "{}", first.text);
    for e in [
        "ADA@example.com",
        "ada+1@example.com",
        " ada@Example.com",
        "ada@example.com",
    ] {
        assert_eq!(start(e).await.status, StatusCode::ACCEPTED);
    }
    assert_eq!(sent(), 5);
    let r = start("ada+x@example.com").await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "no 429: {}", r.text);
    assert_eq!(r.body, first.body, "the same answer");
    assert_eq!(sent(), 5, "dropped: no mail");
    // Another address has its own bucket.
    assert_eq!(start("bob@example.com").await.status, StatusCode::ACCEPTED);
    assert_eq!(sent(), 6);
    let text = app.state.metrics.render(&Default::default());
    assert!(
        text.contains(
            "orrery_cloud_limited_total{reason=\"dropped\",limit=\"magic-link-email\"} 1"
        ),
        "{text}"
    );
    // `0` turns it off.
    app.state.limiter.set_limits(orrery_cloud::web::WebLimits {
        magic_links_per_email: 0,
        ..Default::default()
    });
    start("ada@example.com").await;
    assert_eq!(sent(), 7);
}

/// Ask for a mail; answers with the `orrery_signin` cookie pair, the link's token and the code.
async fn magic_mail(app: &TestApp, email: &str, cookie: Option<&str>) -> (String, String, String) {
    let headers: Vec<(&str, &str)> = cookie.map(|c| ("cookie", c)).into_iter().collect();
    let r = send(
        app,
        Method::POST,
        "/api/v1/auth/magic/start",
        &headers,
        Some(json!({ "email": email })),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    let body = app.mailer.sent.lock().unwrap().last().unwrap().2.clone();
    let code = body.split("asked to sign in: ").nth(1).unwrap();
    (
        format!("orrery_signin={}", r.cookie("orrery_signin").unwrap()),
        magic_token_from(&body),
        code.split_whitespace().next().unwrap().to_string(),
    )
}

async fn magic_code(app: &TestApp, cookie: Option<&str>, code: &str) -> Resp {
    let headers: Vec<(&str, &str)> = cookie.map(|c| ("cookie", c)).into_iter().collect();
    send(
        app,
        Method::POST,
        "/api/v1/auth/magic/code",
        &headers,
        Some(json!({ "code": code })),
    )
    .await
}

/// The code in the mail signs in the browser that asked, once, as the link does.
#[tokio::test]
async fn magic_code_signs_in_the_browser_that_asked_once() {
    let app = TestApp::with(|c| c.rate_limit_per_minute = 0, |_| {});
    let (mine, link, code) = magic_mail(&app, "ada@example.com", None).await;
    let (theirs, _, _) = magic_mail(&app, "eve@example.com", None).await;
    // No cookie, another browser, a wrong code: one answer, no session.
    let mut answers = Vec::new();
    for (cookie, typed) in [
        (None, code.as_str()),
        (Some(theirs.as_str()), code.as_str()),
        (Some(mine.as_str()), "AAAA-AAAA"),
        (Some(mine.as_str()), ""),
    ] {
        let r = magic_code(&app, cookie, typed).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
        assert_eq!(r.body["error"], "code_wrong_or_expired");
        assert!(r.cookie("orrery_session").is_none());
        answers.push(r.body);
    }
    assert!(answers.iter().all(|a| *a == answers[0]), "{answers:?}");
    let stored = one_string(
        &app,
        "SELECT code_hash FROM magic_links WHERE email = 'ada@example.com'",
    )
    .await;
    assert!(!stored.contains(&code) && stored != orrery_cloud::crypto::sha256_hex(&code));

    // As a person types it: lower case, no dash.
    let typed = format!(" {} ", code.to_lowercase().replace('-', ""));
    let r = magic_code(&app, Some(&mine), &typed).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let session = r.cookie("orrery_session").unwrap();
    assert_eq!(r.cookie("orrery_signin").as_deref(), Some(""), "spent");
    let me = get(&app, "/api/v1/me", Some(&session)).await;
    assert_eq!(
        me.body["account"]["email"], "ada@example.com",
        "{}",
        me.text
    );
    // Spent: neither the code nor the link of that mail works again.
    let r = magic_code(&app, Some(&mine), &code).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
    let r = send(
        &app,
        Method::GET,
        &format!("/api/v1/auth/magic/verify?token={link}"),
        &[("cookie", mine.as_str())],
        None,
    )
    .await;
    assert_eq!(r.body["error"], "link_used_or_expired", "{}", r.text);

    // Fifteen minutes later a code is no good.
    let (mine, _, code) = magic_mail(&app, "ada@example.com", None).await;
    app.state.clock.advance(901);
    let r = magic_code(&app, Some(&mine), &code).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
}

/// Wrong tries: five and a mail's code is dead (its link is not); ten codes in
/// fifteen minutes for one address, whatever the browser, and it is refused.
#[tokio::test]
async fn magic_code_wrong_tries_are_limited_per_mail_and_per_address() {
    let app = TestApp::with(|c| c.rate_limit_per_minute = 0, |_| {});
    let (one, link, code) = magic_mail(&app, "ada@example.com", None).await;
    for _ in 0..5 {
        magic_code(&app, Some(&one), "AAAA-AAAA").await;
    }
    let r = magic_code(&app, Some(&one), &code).await;
    assert_eq!(r.body["error"], "code_wrong_or_expired", "{}", r.text);
    let page = send(
        &app,
        Method::GET,
        &format!("/api/v1/auth/magic/verify?token={link}"),
        &[("cookie", one.as_str())],
        None,
    )
    .await;
    assert_eq!(page.status, StatusCode::OK, "the link still works");

    let (two, _, _) = magic_mail(&app, "ADA+x@example.com", None).await;
    for _ in 0..5 {
        magic_code(&app, Some(&two), "AAAA-AAAA").await;
    }
    let (three, _, code) = magic_mail(&app, "ada@example.com", None).await;
    let r = magic_code(&app, Some(&three), &code).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS, "{}", r.text);
    assert!(r.headers.get(header::RETRY_AFTER).is_some());
    assert!(
        r.body["message"].as_str().unwrap().contains("link"),
        "{}",
        r.text
    );
    // Another address has its own count.
    let (bob, _, code) = magic_mail(&app, "bob@example.com", None).await;
    assert_eq!(
        magic_code(&app, Some(&bob), &code).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn cors_allow_list_and_preflight() {
    let app = TestApp::new();
    let pre = |origin: &'static str| {
        let app = &app;
        async move {
            send(
                app,
                Method::OPTIONS,
                "/api/v1/me",
                &[("origin", origin), ("access-control-request-method", "PUT")],
                None,
            )
            .await
        }
    };
    let r = pre("https://app.test").await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(r.headers["access-control-allow-origin"], "https://app.test");
    assert_eq!(r.headers["access-control-allow-credentials"], "true");
    assert!(
        r.headers["access-control-allow-headers"]
            .to_str()
            .unwrap()
            .contains("x-csrf-token")
    );
    let r = pre("https://evil.test").await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = send(
        &app,
        Method::GET,
        "/api/v1/instances/sizes",
        &[("origin", "https://evil.test")],
        None,
    )
    .await;
    assert!(r.headers.get("access-control-allow-origin").is_none());
}

#[tokio::test]
async fn health_ready_request_ids_and_json_errors() {
    let app = TestApp::new();
    let r = get(&app, "/healthz", None).await;
    assert_eq!(r.status, StatusCode::OK);
    let r = get(&app, "/readyz", None).await;
    assert_eq!(r.body["database"], "ok");
    let r = send(
        &app,
        Method::GET,
        "/api/v1/health",
        &[("x-request-id", "req-123")],
        None,
    )
    .await;
    assert_eq!(r.headers["x-request-id"], "req-123");
    assert_eq!(r.headers["x-content-type-options"], "nosniff");
    let r = get(&app, "/api/v1/health", None).await;
    assert_eq!(r.headers["x-request-id"].len(), 36);
    // Unknown route, wrong method and bad JSON all answer {error, message}.
    let r = get(&app, "/api/v1/nope", None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.body["error"], "not_found");
    let r = call(&app, Method::PATCH, "/api/v1/instances/sizes", None, None).await;
    assert_eq!(r.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(r.body["error"], "method_not_allowed");
    let r = send(
        &app,
        Method::POST,
        "/api/v1/auth/magic/start",
        &[("content-type", "application/json")],
        None,
    )
    .await;
    assert!(r.status.is_client_error());
    assert!(r.body["error"].is_string(), "{}", r.text);
    assert!(r.body["message"].is_string());
}

#[tokio::test]
async fn static_web_app_with_index_fallback() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("index.html"),
        "<!doctype html><title>Orrery</title>",
    )
    .unwrap();
    std::fs::write(dir.path().join("main-ABCD1234.js"), "console.log(1)").unwrap();
    let dist = dir.path().to_path_buf();
    let app = TestApp::with(move |c| c.web_dist = Some(dist), |_| {});
    let r = get(&app, "/", None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.text.contains("<title>Orrery"));
    let r = get(&app, "/machines/abc?x=1", None).await;
    assert_eq!(r.status, StatusCode::OK, "deep link → index.html");
    assert!(r.text.contains("<title>Orrery"));
    assert_eq!(r.headers[header::CACHE_CONTROL], "no-cache");
    let r = get(&app, "/main-ABCD1234.js", None).await;
    assert_eq!(r.text, "console.log(1)");
    assert!(
        r.headers[header::CACHE_CONTROL]
            .to_str()
            .unwrap()
            .contains("immutable")
    );
    // The API keeps its JSON 404s.
    let r = get(&app, "/api/v1/nope", None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.body["error"], "not_found");
}

#[tokio::test]
async fn rotate_key_rewraps_every_data_key() {
    let app = TestApp::new();
    let web = sign_in(&app, "v@example.com").await;
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "key": "providers.x.apiKey", "value": "sk-very-secret-value-123" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    let (old, new) = ([7u8; 32], [9u8; 32]);
    let n = app
        .state
        .db
        .call(move |c| {
            orrery_cloud::rotate::rotate_master_key(c, old, new)
                .map_err(orrery_cloud::error::ApiError::internal)
        })
        .await
        .unwrap();
    assert_eq!(n, 1);
    let rows: Vec<(String, Vec<u8>, Vec<u8>)> = app
        .state
        .db
        .call(|c| {
            let mut st = c.prepare("SELECT account_id, wrapped_key, nonce FROM vault_keys")?;
            Ok(st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<_, _>>()?)
        })
        .await
        .unwrap();
    let (a, w, nn) = &rows[0];
    assert!(
        orrery_cloud::crypto::Vault::new(new)
            .unwrap_dek(a, w, nn)
            .is_ok()
    );
    assert!(
        orrery_cloud::crypto::Vault::new(old)
            .unwrap_dek(a, w, nn)
            .is_err()
    );
    // The start-up check: the new key opens every data key, the old one is refused by name.
    let checked = app
        .state
        .db
        .call(move |c| Ok(orrery_cloud::rotate::check_master_key(c, new)))
        .await
        .unwrap();
    assert_eq!(checked, Ok(1));
    let refused = app
        .state
        .db
        .call(move |c| Ok(orrery_cloud::rotate::check_master_key(c, old)))
        .await
        .unwrap()
        .unwrap_err();
    assert!(
        refused.contains("CLOUD_MASTER_KEY does not open 1 of the vault's 1")
            && refused.contains("CLOUD_NEW_MASTER_KEY"),
        "{refused}"
    );
    // A wrong old key changes nothing.
    let err = app
        .state
        .db
        .call(move |c| {
            Ok(orrery_cloud::rotate::rotate_master_key(
                c, [1u8; 32], [2u8; 32],
            ))
        })
        .await
        .unwrap();
    assert!(err.is_err());
}

// ---------------------------------------------------------------- integrations

#[tokio::test]
async fn smtp_mailer_sends_the_magic_link() {
    use orrery_cloud::mail::{RecordingTransport, SmtpMailer};
    let transport = RecordingTransport::default();
    let t2 = transport.clone();
    let app = TestApp::with(
        |_| {},
        move |s| s.mailer = Arc::new(SmtpMailer::new(t2, "Orrery <login@cloud.test>").unwrap()),
    );
    let r = post(
        &app,
        "/api/v1/auth/magic/start",
        None,
        json!({ "email": "Person@Example.com" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    let sent = transport.sent.lock().unwrap();
    let (env, raw) = &sent[0];
    assert_eq!(env.to()[0].to_string(), "person@example.com");
    assert_eq!(env.from().unwrap().to_string(), "login@cloud.test");
    assert!(raw.contains("Subject: Your Orrery sign-in link"));
    // Long lines go quoted-printable; any mail client decodes it.
    let decoded = raw
        .replace("=\r\n", "")
        .replace("=\n", "")
        .replace("=3D", "=");
    assert!(
        decoded.contains("http://cloud.test/api/v1/auth/magic/verify?token=ocm_"),
        "{raw}"
    );
}

#[tokio::test]
async fn no_mailer_says_how_to_turn_email_on() {
    let app = TestApp::with(
        |_| {},
        |s| s.mailer = Arc::new(orrery_cloud::mail::NoMailer),
    );
    let r = post(
        &app,
        "/api/v1/auth/magic/start",
        None,
        json!({ "email": "a@example.com" }),
    )
    .await;
    assert!(
        r.body["message"].as_str().unwrap().contains("SMTP_URL"),
        "{}",
        r.text
    );
}

#[tokio::test]
async fn web_push_encrypts_the_payload_and_signs_vapid() {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use hkdf::Hkdf;
    use orrery_cloud::crypto::{b64_decode, b64url, random_bytes};
    use orrery_cloud::integrations::{PushError, PushSender, PushTarget};
    use orrery_cloud::webpush::{PushEndpoints, Vapid, WebPushSender};
    use p256::ecdsa::signature::Verifier;
    use sha2::Sha256;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/push/abc"))
        .respond_with(ResponseTemplate::new(201))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/push/gone"))
        .respond_with(ResponseTemplate::new(410))
        .mount(&server)
        .await;

    // The browser's side: a P-256 key and a 16-byte auth secret.
    let ua = p256::SecretKey::from_slice(&random_bytes::<32>()).unwrap();
    let ua_pub = ua.public_key().to_sec1_bytes();
    let auth = random_bytes::<16>();
    let (private, public) = Vapid::generate();
    // The mock push service is plain HTTP on loopback: the endpoint check is off.
    let sender = WebPushSender::with(
        Vapid::from_base64(&private, "mailto:ops@example.com").unwrap(),
        http(),
        PushEndpoints::unchecked(),
    );
    assert_eq!(sender.public_key().unwrap(), public);
    let target = PushTarget {
        endpoint: format!("{}/push/abc", server.uri()),
        p256dh: b64url(&ua_pub),
        auth: b64url(&auth),
    };
    let payload = r#"{"kind":"needs","machine_id":"m","session_id":"s"}"#;
    sender.send(&target, payload).await.unwrap();

    let reqs = server.received_requests().await.unwrap();
    let req = &reqs[0];
    let h = |n: &str| req.headers.get(n).unwrap().to_str().unwrap().to_string();
    assert_eq!(h("content-encoding"), "aes128gcm");
    assert_eq!(h("ttl"), "86400");
    assert_eq!(h("content-type"), "application/octet-stream");
    let authz = h("authorization");
    let rest = authz.strip_prefix("vapid t=").unwrap();
    let (jwt, k) = rest.split_once(", k=").unwrap();
    assert_eq!(k, public);
    let (signing_input, sig) = jwt.rsplit_once('.').unwrap();
    let vk = p256::ecdsa::VerifyingKey::from_sec1_bytes(&b64_decode(k).unwrap()).unwrap();
    let sig = p256::ecdsa::Signature::from_slice(&b64_decode(sig).unwrap()).unwrap();
    vk.verify(signing_input.as_bytes(), &sig)
        .expect("ES256 signature verifies");
    let claims: Value =
        serde_json::from_slice(&b64_decode(signing_input.split('.').nth(1).unwrap()).unwrap())
            .unwrap();
    assert_eq!(claims["aud"], server.uri());
    assert_eq!(claims["sub"], "mailto:ops@example.com");

    // Decrypt as the browser would (RFC 8291).
    let body = &req.body;
    let (salt, rest) = body.split_at(16);
    let rs = u32::from_be_bytes(rest[..4].try_into().unwrap());
    assert_eq!(rs, 4096);
    let idlen = rest[4] as usize;
    let as_pub = &rest[5..5 + idlen];
    let ct = &rest[5 + idlen..];
    let shared = p256::ecdh::diffie_hellman(
        ua.to_nonzero_scalar(),
        p256::PublicKey::from_sec1_bytes(as_pub)
            .unwrap()
            .as_affine(),
    );
    let mut info = b"WebPush: info\0".to_vec();
    info.extend_from_slice(&ua_pub);
    info.extend_from_slice(as_pub);
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(&auth), shared.raw_secret_bytes())
        .expand(&info, &mut ikm)
        .unwrap();
    let hk = Hkdf::<Sha256>::new(Some(salt), &ikm);
    let (mut cek, mut nonce) = ([0u8; 16], [0u8; 12]);
    hk.expand(b"Content-Encoding: aes128gcm\0", &mut cek)
        .unwrap();
    hk.expand(b"Content-Encoding: nonce\0", &mut nonce).unwrap();
    let plain = aes_gcm::Aes128Gcm::new_from_slice(&cek)
        .unwrap()
        .decrypt(
            aes_gcm::Nonce::from_slice(&nonce),
            Payload { msg: ct, aad: b"" },
        )
        .unwrap();
    assert_eq!(plain.last(), Some(&2u8), "last-record delimiter");
    assert_eq!(&plain[..plain.len() - 1], payload.as_bytes());

    // 410 means the subscription is gone.
    let gone = PushTarget {
        endpoint: format!("{}/push/gone", server.uri()),
        ..target
    };
    assert!(matches!(
        sender.send(&gone, payload).await,
        Err(PushError::Gone)
    ));
}

#[tokio::test]
async fn stripe_flow_card_subscription_cancel_and_webhook() {
    use orrery_cloud::stripe::{Stripe, sign};
    use wiremock::matchers::{body_string_contains, header as hdr, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/customers"))
        .and(hdr("authorization", "Bearer sk_test_1"))
        .and(body_string_contains("metadata%5Baccount_id%5D="))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": "cus_1" })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/checkout/sessions"))
        .and(body_string_contains("mode=setup"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(
                json!({ "id": "cs_1", "url": "https://checkout.stripe.test/c/cs_1" }),
            ),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/customers/cus_1"))
        .and(body_string_contains(
            "invoice_settings%5Bdefault_payment_method%5D=pm_1",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": "cus_1" })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/subscriptions"))
        .and(body_string_contains("items%5B0%5D%5Bprice%5D=price_small"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": "sub_1" })))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/v1/subscriptions/sub_1"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "id": "sub_1", "status": "canceled" })),
        )
        .mount(&server)
        .await;

    let base = server.uri();
    let app = TestApp::with(
        |_| {},
        move |s| {
            s.billing = Arc::new(Stripe::new(
                "sk_test_1".into(),
                base,
                http(),
                BTreeMap::from([("cx23".to_string(), "price_small".to_string())]),
                None,
            ))
        },
    );
    let web = sign_in(&app, "pay@example.com").await;

    // No card: creating an instance is refused with what to do.
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "box", "size": "cx23" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::PAYMENT_REQUIRED, "{}", r.text);
    assert_eq!(r.body["error"], "card_required");

    let r = post(&app, "/api/v1/billing/card", Some(&web), json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["url"], "https://checkout.stripe.test/c/cs_1");

    // Stripe reports the card by webhook.
    let event = json!({ "id": "evt_1", "type": "payment_method.attached", "data": { "object": {
        "id": "pm_1", "customer": "cus_1", "card": { "brand": "visa", "last4": "4242", "exp_month": 12, "exp_year": 2030 } } } })
    .to_string();
    let bad = send(
        &app,
        Method::POST,
        "/api/v1/billing/stripe/webhook",
        &[("stripe-signature", "t=1,v1=00")],
        None,
    )
    .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    let hook = |body: String| {
        let app = &app;
        async move {
            let sig = sign("whsec_test", app.state.now(), body.as_bytes());
            let req = Request::builder()
                .method(Method::POST)
                .uri("/api/v1/billing/stripe/webhook")
                .header("stripe-signature", sig)
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap();
            let resp = app.router().oneshot(req).await.unwrap();
            let status = resp.status();
            let b = axum::body::to_bytes(resp.into_body(), 1 << 20)
                .await
                .unwrap();
            (
                status,
                serde_json::from_slice::<Value>(&b).unwrap_or(Value::Null),
            )
        }
    };
    let (st, b) = hook(event.clone()).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["handled"], true);
    let (_, b) = hook(event).await;
    assert_eq!(b["duplicate"], true, "an event counts once");
    let r = get(&app, "/api/v1/billing", Some(&web)).await;
    assert_eq!(r.body["card"]["last4"], "4242");
    assert_eq!(r.body["provider"], "stripe");

    // Create → a subscription; destroy → cancelled.
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "box", "size": "cx23" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    let iid = r.body["id"].as_str().unwrap().to_string();
    let subs: Vec<_> = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|q| q.url.path() == "/v1/subscriptions")
        .collect();
    assert_eq!(subs.len(), 1);
    let sub_body = String::from_utf8_lossy(&subs[0].body).to_string();
    assert!(
        sub_body.contains(&format!("metadata%5Binstance_id%5D={iid}")),
        "{sub_body}"
    );
    assert!(sub_body.contains("billing_cycle_anchor="));
    assert_eq!(
        subs[0]
            .headers
            .get("idempotency-key")
            .unwrap()
            .to_str()
            .unwrap(),
        format!("subscription-{iid}")
    );
    assert!(subs[0].headers.get("stripe-version").is_some());
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/instances/{iid}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let cancelled = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .any(|q| q.method.as_str() == "DELETE" && q.url.path() == "/v1/subscriptions/sub_1");
    assert!(cancelled, "destroy cancels the subscription");
    let r = get(&app, "/api/v1/billing", Some(&web)).await;
    assert!(r.body["items"].as_array().unwrap().is_empty());

    // A failed invoice marks the account past due; a paid one clears it.
    let (_, b) = hook(json!({ "id": "evt_2", "type": "invoice.payment_failed", "data": { "object": { "customer": "cus_1" } } }).to_string()).await;
    assert_eq!(b["handled"], true);
    let r = get(&app, "/api/v1/billing", Some(&web)).await;
    assert_eq!(r.body["status"], "past_due");
}

#[tokio::test]
async fn hetzner_request_shapes() {
    use orrery_cloud::provider::{
        CloudProvider, CreateFirewall, CreateServer, Hetzner, ServerStatus,
    };
    use wiremock::matchers::{body_partial_json, header as hdr, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/firewalls")).and(hdr("authorization", "Bearer htok"))
        .and(body_partial_json(json!({ "name": "orrery-1", "rules": [{ "direction": "in", "protocol": "tcp", "port": "22" }] })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "firewall": { "id": 77 } })))
        .mount(&server).await;
    Mock::given(method("POST")).and(path("/servers"))
        .and(body_partial_json(json!({
            "name": "orrery-1", "server_type": "cx23", "location": "fsn1", "image": "ubuntu-24.04",
            "start_after_create": true, "firewalls": [{ "firewall": 77 }], "labels": { "orrery-instance": "i1" }
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "server": { "id": 42, "status": "initializing",
            "public_net": { "ipv4": { "ip": "203.0.113.5" } } } })))
        .mount(&server).await;
    Mock::given(method("GET"))
        .and(path("/servers/42"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "server": { "id": 42, "status": "running" } })),
        )
        .mount(&server)
        .await;
    for a in ["shutdown", "poweron", "reboot"] {
        Mock::given(method("POST"))
            .and(path(format!("/servers/42/actions/{a}")))
            .respond_with(
                ResponseTemplate::new(201)
                    .set_body_json(json!({ "action": { "id": 1, "status": "running" } })),
            )
            .mount(&server)
            .await;
    }
    Mock::given(method("POST"))
        .and(path("/firewalls/77/actions/set_rules"))
        .and(body_partial_json(json!({ "rules": [] })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "actions": [] })))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/servers/42"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "action": { "id": 2 } })))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/servers/43"))
        .respond_with(ResponseTemplate::new(404).set_body_json(
            json!({ "error": { "code": "not_found", "message": "server not found" } }),
        ))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/firewalls/77"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/servers/99/actions/poweron"))
        .respond_with(
            ResponseTemplate::new(423).set_body_json(
                json!({ "error": { "code": "locked", "message": "server is locked" } }),
            ),
        )
        .mount(&server)
        .await;

    let h = Hetzner::with_base("htok".into(), server.uri(), http());
    let fw = h
        .create_firewall(CreateFirewall {
            name: "orrery-1".into(),
            allow_ssh: true,
            labels: BTreeMap::new(),
        })
        .await
        .unwrap();
    assert_eq!(fw, "77");
    let user_data = orrery_cloud::provider::cloud_init(&orrery_cloud::provider::CloudInitParams {
        instance_id: "i1".into(),
        cloud_url: "https://cloud.test".into(),
        relay_url: "wss://relay.test".into(),
        join_token: "ocj_x".into(),
        install_url: "https://cloud.test/install.sh".into(),
        image: "img".into(),
        ssh_keys: vec![],
        size: "cx23".into(),
    });
    let info = h
        .create_server(CreateServer {
            name: "orrery-1".into(),
            // What the provisioner sends: the catalogue's server type for the size.
            server_type: orrery_cloud::provider::find_size("cx23")
                .unwrap()
                .server_type
                .clone(),
            location: "fsn1".into(),
            image: "ubuntu-24.04".into(),
            user_data: user_data.clone(),
            labels: BTreeMap::from([("orrery-instance".into(), "i1".into())]),
            firewall_ids: vec![fw.clone()],
        })
        .await
        .unwrap();
    assert_eq!(info.id, "42");
    assert_eq!(info.ipv4.as_deref(), Some("203.0.113.5"));
    let sent = server.received_requests().await.unwrap();
    let create: Value = serde_json::from_slice(
        &sent
            .iter()
            .find(|r| r.url.path() == "/servers")
            .unwrap()
            .body,
    )
    .unwrap();
    assert_eq!(
        create["user_data"],
        user_data.as_str(),
        "cloud-init goes in user_data, verbatim"
    );
    assert!(user_data.starts_with("#cloud-config\n"));
    assert_eq!(h.server_status("42").await.unwrap(), ServerStatus::Running);
    h.power_off("42").await.unwrap();
    h.power_on("42").await.unwrap();
    h.reboot("42").await.unwrap();
    h.set_firewall_ssh("77", false).await.unwrap();
    h.destroy("42").await.unwrap();
    h.destroy("43")
        .await
        .expect("already gone counts as destroyed");
    h.delete_firewall("77").await.unwrap();
    let e = h.power_on("99").await.unwrap_err();
    assert!(e.contains("423") && e.contains("server is locked"), "{e}");
}

/// The node's side of the wire, as `orrery node` sends it (harness decision
/// 0046 §8), found running the stack (`scripts/stack`, docs/stack-walkthrough.md):
/// a web start keeps its repo/agent/branch when the node's report omits
/// them, the inventory keeps `source`, a waiting session makes the machine
/// `needs`, and a config edit wakes the node.
#[tokio::test]
async fn node_reports_keep_the_web_start_and_config_edits_hint_the_node() {
    let app = TestApp::new();
    let web = sign_in(&app, "n@example.com").await;
    let (node, mid) = pair_node(&app, &web, "box").await;
    heartbeat(&app, &node, json!({ "sessions": [] })).await;
    let r = post(
        &app,
        "/api/v1/sessions",
        Some(&web),
        json!({ "machine_id": mid, "repo": "kouji/orrery", "agent": "main", "branch": "main", "prompt": "hi" }),
    )
    .await;
    let sid = r.body["id"].as_str().unwrap().to_string();
    let cid = get(&app, "/api/v1/node/commands", Some(&node)).await.body["commands"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    post(
        &app,
        &format!("/api/v1/node/commands/{cid}/ack"),
        Some(&node),
        json!({ "ok": true, "error": null }),
    )
    .await;

    // Exactly what `orrery node` heartbeats: no repo/agent, a title, `source`.
    let r = heartbeat(
        &app,
        &node,
        json!({
            "sessions": [{ "id": sid, "title": "kouji/orrery · agent/x", "state": "waiting", "needs_you": true }],
            "extensions": [{ "id": "git", "version": "0.1.0", "source": "builtin" }],
        }),
    )
    .await;
    assert_eq!(r.body["presence"], "needs", "{}", r.text);
    let s = &get(&app, "/api/v1/sessions", Some(&web)).await.body["sessions"][0];
    assert_eq!(s["state"], "waiting");
    assert_eq!(s["needs_you"], true);
    assert_eq!(s["repo"], "kouji/orrery", "the web start's repo stays: {s}");
    assert_eq!(s["agent"], "main");
    assert_eq!(s["branch"], "main");
    assert_eq!(s["title"], "kouji/orrery · agent/x");
    // An absolute attach address, for a relay on another domain.
    assert_eq!(
        s["attach_ws_url"],
        format!("wss://relay.test/client/{mid}/{sid}")
    );
    let me = get(&app, "/api/v1/me", Some(&web)).await.body;
    assert_eq!(
        me["relay"]["attach_base_url"], "wss://relay.test/client",
        "{me}"
    );
    let m = get(&app, &format!("/api/v1/machines/{mid}"), Some(&web))
        .await
        .body;
    assert_eq!(m["extensions"][0]["source"], "builtin", "{m}");
    // A session the node stops reporting goes.
    heartbeat(&app, &node, json!({ "sessions": [] })).await;
    assert!(
        get(&app, "/api/v1/sessions", Some(&web)).await.body["sessions"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // Every config write tells the node to fetch now.
    let hints = |app: &TestApp| {
        app.hint
            .sent
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, w)| w == "config")
            .count()
    };
    let before = hints(&app);
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "key": "permissions.ask", "value": ["tool(git.push)"] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(hints(&app), before + 1, "user layer → every machine");
    put(
        &app,
        &format!("/api/v1/machines/{mid}/config"),
        Some(&web),
        json!({ "key": "extensions.git.enabled", "value": true }),
    )
    .await;
    assert_eq!(hints(&app), before + 2, "machine layer → that machine");
    let r = call(
        &app,
        Method::DELETE,
        "/api/v1/config/keys/permissions.ask",
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.text);
    assert_eq!(hints(&app), before + 3, "a delete too");
    assert!(app.hint.sent.lock().unwrap().iter().all(|(m, _)| m == &mid));
}

/// Platform plan 10, found live: a key the machine's own layer keeps over a
/// delivered one (decision 0007 §4) is named by its heartbeat and served on
/// the machine, so the web app can say so where the key is set. Names only;
/// an older node's heartbeat without `overrides` keeps the last report; `[]`
/// clears it; a malformed list is refused.
#[tokio::test]
async fn a_heartbeat_names_the_delivered_keys_the_machine_overrides() {
    let app = TestApp::new();
    let web = sign_in(&app, "ov@example.com").await;
    let (node, mid) = pair_node(&app, &web, "dev-laptop").await;
    let path = format!("/api/v1/machines/{mid}");
    heartbeat(&app, &node, json!({ "sessions": [] })).await;
    assert_eq!(
        get(&app, &path, Some(&web)).await.body["overrides"],
        json!([])
    );

    heartbeat(
        &app,
        &node,
        json!({ "sessions": [], "overrides": ["providers.gemini.model", "providers.default"] }),
    )
    .await;
    let m = get(&app, &path, Some(&web)).await.body;
    assert_eq!(
        m["overrides"],
        json!(["providers.default", "providers.gemini.model"]),
        "{m}"
    );
    let list = get(&app, "/api/v1/machines", Some(&web)).await.body;
    assert_eq!(
        list["machines"][0]["overrides"][0], "providers.default",
        "{list}"
    );

    // An older node says nothing about it: the last report stays.
    heartbeat(&app, &node, json!({ "sessions": [] })).await;
    assert_eq!(
        get(&app, &path, Some(&web)).await.body["overrides"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    // Taken out on the machine: cleared.
    heartbeat(&app, &node, json!({ "sessions": [], "overrides": [] })).await;
    assert_eq!(
        get(&app, &path, Some(&web)).await.body["overrides"],
        json!([])
    );

    let r = post(
        &app,
        "/api/v1/node/heartbeat",
        Some(&node),
        json!({ "sessions": [], "overrides": ["bad\nkey"] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
    assert!(r.text.contains("overrides"), "{}", r.text);
}

#[test]
fn cloud_init_runs_the_node_agents_contract() {
    let ud = orrery_cloud::provider::cloud_init(&orrery_cloud::provider::CloudInitParams {
        instance_id: "i1".into(),
        cloud_url: "https://cloud.test".into(),
        relay_url: "wss://relay.test".into(),
        join_token: "ocj_x".into(),
        install_url: "https://cloud.test/install.sh".into(),
        image: "ghcr.io/kouji-dev/orrery-universal:2026.10".into(),
        ssh_keys: vec![],
        size: "cx32".into(),
    });
    // Decision 0009: the size's `[node]` limits and the `[budget]` guard, as
    // keys a person could write by hand.
    assert!(
        ud.contains("  - path: /var/lib/orrery/homes/default/.orrery/config.toml\n    owner: root:root\n    permissions: '0600'\n    content: |\n      [node]\n      sessions = \"container\"\n      image = \"ghcr.io/kouji-dev/orrery-universal:2026.10\"\n      max_sessions = 3\n      reserve_memory = \"1.5g\"\n      idle_minutes = 15\n      retain_days = 14\n      [budget]\n      wallClockMs = 3600000\n      toolTimeoutMs = 600000\n      maxUsd = 10\n"),
        "{ud}"
    );
    // The file the node reads is valid TOML with those values.
    let block: String = ud
        .split("/var/lib/orrery/homes/default/.orrery/config.toml\n")
        .nth(1)
        .unwrap()
        .lines()
        .skip(3)
        .take_while(|l| l.starts_with("      "))
        .map(|l| format!("{}\n", &l[6..]))
        .collect();
    let toml: toml::Table = toml::from_str(&block).expect("config.toml parses");
    assert_eq!(
        toml["node"]["max_sessions"].as_integer(),
        Some(3),
        "{block}"
    );
    assert_eq!(
        toml["node"]["reserve_memory"].as_str(),
        Some("1.5g"),
        "{block}"
    );
    assert_eq!(toml["budget"]["maxUsd"].as_integer(), Some(10), "{block}");
    // Another size, another row; an unknown size leaves the node to derive them.
    let params = |size: &str| orrery_cloud::provider::CloudInitParams {
        instance_id: "i2".into(),
        cloud_url: "c".into(),
        relay_url: "r".into(),
        join_token: "t".into(),
        install_url: "u".into(),
        image: "img".into(),
        ssh_keys: vec![],
        size: size.into(),
    };
    let small = orrery_cloud::provider::cloud_init(&params("cx22"));
    assert!(
        small.contains("      max_sessions = 2\n      reserve_memory = \"1g\"\n"),
        "{small}"
    );
    let unknown = orrery_cloud::provider::cloud_init(&params("cx99"));
    assert!(
        !unknown.contains("max_sessions") && unknown.contains("      maxUsd = 10\n"),
        "{unknown}"
    );
    let rows: Vec<(u32, &str)> = orrery_cloud::provider::sizes()
        .iter()
        .map(|s| (s.max_sessions, s.fits.as_str()))
        .collect();
    assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), [2, 3, 5]);
    assert!(
        rows[0].1.starts_with("up to 2 agents at once") && rows[0].1.contains("1.25 GiB"),
        "{rows:?}"
    );
    let runcmd = ud.split("runcmd:\n").nth(1).unwrap();
    let pull = runcmd
        .find("  - docker pull ghcr.io/kouji-dev/orrery-universal:2026.10\n")
        .expect("pull");
    // Plan 14 (decisions 0025 §4, 0026): a new machine id first, then the
    // install, then `default` joins (no autostart of its own: the templated
    // unit is it), the file is shredded and `orrery-node@default` runs.
    let machine_id = runcmd
        .find("  - rm -f /etc/machine-id /var/lib/dbus/machine-id\n  - systemd-machine-id-setup\n")
        .expect("a fresh /etc/machine-id");
    let install = runcmd
        .find("  - curl -fsSL https://cloud.test/install.sh | sh\n")
        .expect("install");
    let join = runcmd
        .find("  - ORRERY_NO_AUTOSTART=1 orrery node join --env-file /etc/orrery/join.env\n")
        .expect("join");
    let shred = runcmd
        .find("  - shred -u /etc/orrery/join.env")
        .expect("shred");
    let unit = runcmd
        .find("  - systemctl enable --now orrery-node@default\n")
        .expect("the default machine's unit");
    let home = runcmd
        .find("  - export HOME=/var/lib/orrery/homes/default\n")
        .expect("HOME for the node");
    assert!(
        machine_id < home
            && home < pull
            && pull < install
            && install < join
            && join < shred
            && shred < unit,
        "{runcmd}"
    );
    assert!(
        ud.contains("  - path: /etc/systemd/system/orrery-node@.service\n")
            && ud.contains("      Environment=HOME=/var/lib/orrery/homes/%i\n")
            && ud.contains("      ExecStart=/usr/local/bin/orrery node run\n"),
        "{ud}"
    );
    // Never a node key in the user data.
    assert!(
        !ud.contains("node.key") && !ud.contains("PRIVATE KEY"),
        "{ud}"
    );
    // Session bridges cannot reach the instance or its metadata address
    // (docs/security.md §2.5): the script and its unit are written, the
    // unit is enabled after Docker, before the pull and the join.
    let sh = "  - path: /etc/orrery/docker-user.sh
    owner: root:root
    permissions: '0755'
    content: |
      #!/bin/sh
";
    assert!(ud.contains(sh), "{ud}");
    for line in [
        "      B='orr+'
",
        "      ipt -A ORRERY-FWD -m conntrack --ctstate ESTABLISHED,RELATED -j RETURN
",
        "      ipt -A ORRERY-FWD -d 169.254.0.0/16 -j DROP
",
        "      ipt -A ORRERY-FWD -o \"$B\" -j DROP
",
        "      top DOCKER-USER ORRERY-FWD
",
        "      ipt -A ORRERY-IN -j DROP
",
        "      top INPUT ORRERY-IN
",
        // The same in IPv6 (security review I5): Docker IPv6 opens nothing.
        "        ip6 -N ORRERY-FWD 2>/dev/null || ip6 -F ORRERY-FWD
",
        "        ip6 -A ORRERY-FWD -m conntrack --ctstate ESTABLISHED,RELATED -j RETURN
",
        "        ip6 -A ORRERY-FWD -d fe80::/10 -j DROP
",
        "        ip6 -A ORRERY-FWD -o \"$B\" -j DROP
",
        "        top6 DOCKER-USER ORRERY-FWD
",
        "        top6 FORWARD ORRERY-FWD
",
        "        ip6 -A ORRERY-IN -j DROP
",
        "        top6 INPUT ORRERY-IN
",
    ] {
        assert!(ud.contains(line), "missing {line:?}");
    }
    // Idempotent: every chain is flushed when it exists, every jump removed
    // before it is put first again.
    let sh_body = orrery_cloud::provider::DOCKER_USER_SH;
    for chain in ["ORRERY-FWD", "ORRERY-IN"] {
        assert!(sh_body.contains(&format!("ipt -N {chain} 2>/dev/null || ipt -F {chain}")));
        assert!(sh_body.contains(&format!("ip6 -N {chain} 2>/dev/null || ip6 -F {chain}")));
    }
    assert!(sh_body.contains("while ip6 -D \"$1\" -i \"$B\" -j \"$2\" 2>/dev/null; do :; done"));
    assert!(!sh_body.contains("ip6 -A INPUT") && !sh_body.contains("ip6 -A FORWARD"));
    assert!(!ud.contains("LOG"), "no LOG rule");
    assert!(
        ud.contains(
            "  - path: /etc/systemd/system/orrery-docker-user.service
    owner: root:root
    permissions: '0644'
    content: |
      [Unit]
"
        ),
        "{ud}"
    );
    for line in [
        "      After=docker.service ufw.service
",
        "      PartOf=docker.service
",
        "      Type=oneshot
",
        "      ExecStart=/etc/orrery/docker-user.sh
",
        "      WantedBy=docker.service multi-user.target
",
    ] {
        assert!(ud.contains(line), "missing {line:?}");
    }
    let docker = runcmd
        .find(
            "  - systemctl enable --now docker
",
        )
        .expect("docker");
    let fw = runcmd
        .find(
            "  - systemctl enable --now orrery-docker-user.service
",
        )
        .expect("firewall unit");
    let ufw = runcmd
        .find(
            "  - ufw --force enable
",
        )
        .expect("ufw");
    assert!(ufw < docker && docker < fw && fw < pull, "{runcmd}");
    // The user data is still one YAML document.
    let doc: serde_yaml_ng::Value = serde_yaml_ng::from_str(&ud).expect("user data is YAML");
    let files = doc["write_files"].as_sequence().expect("write_files");
    let script = files
        .iter()
        .find(|f| f["path"] == "/etc/orrery/docker-user.sh")
        .expect("script entry");
    assert_eq!(
        script["content"].as_str(),
        Some(orrery_cloud::provider::DOCKER_USER_SH)
    );
    assert_eq!(
        orrery_cloud::config::DEFAULT_INSTALL_URL,
        "https://getorrery.dev/install.sh"
    );
}

/// Not a check: renders the user data for a local boot of the template
/// (`scripts/stack/stack.py instance`, docs/stack-walkthrough.md "Instance
/// join on Ubuntu"). `ORRERY_CLOUD_INIT_PARAMS` names a `CloudInitParams`
/// JSON file; the user data goes next to it as `user-data`.
#[test]
#[ignore = "a tool: run by stack.py instance"]
fn cloud_init_user_data_for_a_local_boot() {
    let path = std::path::PathBuf::from(
        std::env::var("ORRERY_CLOUD_INIT_PARAMS").expect("ORRERY_CLOUD_INIT_PARAMS=<params.json>"),
    );
    let params: orrery_cloud::provider::CloudInitParams =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("read params"))
            .expect("CloudInitParams JSON");
    let out = path.with_file_name("user-data");
    std::fs::write(&out, orrery_cloud::provider::cloud_init(&params)).expect("write user-data");
    println!("{}", out.display());
}

/// `POST /relay/ticket`: a 60-second client token bound to one machine and
/// session, which the relay's verify reports and no API route accepts.
#[tokio::test]
async fn relay_ticket_is_short_bound_and_reaches_no_api() {
    let app = TestApp::new();
    let web = sign_in(&app, "t@example.com").await;
    let (_node, mid) = pair_node(&app, &web, "box").await;
    let r = post(
        &app,
        "/api/v1/relay/ticket",
        Some(&web),
        json!({ "machine_id": mid, "session_id": "s-1" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["expires_in"], 60);
    assert_eq!(
        r.body["attach_ws_url"],
        format!("wss://relay.test/client/{mid}/s-1")
    );
    let ticket = r.body["ticket"].as_str().unwrap().to_string();
    let v = post(
        &app,
        "/api/v1/relay/verify",
        Some("relay-secret"),
        json!({ "token": ticket }),
    )
    .await;
    assert_eq!(v.status, StatusCode::OK, "{}", v.text);
    assert_eq!(v.body["scope"], "client");
    assert_eq!(v.body["machine_id"], mid.as_str());
    assert_eq!(v.body["session_id"], "s-1");
    let r = get(&app, "/api/v1/machines", Some(&ticket)).await;
    assert_eq!(
        r.status,
        StatusCode::FORBIDDEN,
        "a ticket is not an API token: {}",
        r.text
    );
    let r = post(
        &app,
        "/api/v1/relay/ticket",
        Some(&web),
        json!({ "machine_id": "not-mine" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

/// The web app writes the per-action form (`permissions.shell = "ask"`),
/// which the harness now reads; anything else under it is refused saying
/// what is accepted.
#[tokio::test]
async fn permission_keys_take_the_per_action_form_or_the_lists() {
    let app = TestApp::new();
    let web = sign_in(&app, "p@example.com").await;
    for (k, v) in [
        ("permissions.shell", json!("ask")),
        ("permissions.network", json!("deny")),
        ("permissions.pr", json!("allow")),
        ("permissions.ask", json!(["tool(git.push)"])),
    ] {
        let r = put(
            &app,
            "/api/v1/config",
            Some(&web),
            json!({ "key": k, "value": v }),
        )
        .await;
        assert_eq!(r.status, StatusCode::OK, "{k}: {}", r.text);
    }
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "key": "permissions.shell", "value": "sometimes" }),
    )
    .await;
    assert_eq!(r.body["error"], "bad_value", "{}", r.text);
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "key": "permissions.docker", "value": "ask" }),
    )
    .await;
    assert_eq!(r.body["error"], "bad_key", "{}", r.text);
    assert!(r.text.contains("permissions.shell"), "{}", r.text);
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "key": "permissions.allow", "value": "tool(*)" }),
    )
    .await;
    assert_eq!(r.body["error"], "bad_value", "{}", r.text);
}

/// The node refuses a start (`node.max_sessions` reached): the session is
/// marked failed with the node's reason as its last error, stays listed
/// past the next heartbeat so the person reads it, and stopping it removes it.
#[tokio::test]
async fn a_start_the_node_refuses_shows_why() {
    let app = TestApp::new();
    let web = sign_in(&app, "refused@example.com").await;
    let (node, mid) = pair_node(&app, &web, "box").await;
    heartbeat(&app, &node, json!({ "sessions": [] })).await;
    let r = post(
        &app,
        "/api/v1/sessions",
        Some(&web),
        json!({ "machine_id": mid, "repo": "r", "agent": "a", "prompt": "hi" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    let sid = r.body["id"].as_str().unwrap().to_string();
    let cid = get(&app, "/api/v1/node/commands", Some(&node)).await.body["commands"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let why = "`node.max_sessions = 2`: 2 sessions are already running on this machine";
    let r = post(
        &app,
        &format!("/api/v1/node/commands/{cid}/ack"),
        Some(&node),
        json!({ "ok": false, "error": why }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    heartbeat(&app, &node, json!({ "sessions": [] })).await;
    let r = get(&app, "/api/v1/sessions", Some(&web)).await;
    let s = &r.body["sessions"][0];
    assert_eq!(s["id"], sid.as_str(), "kept past the heartbeat: {}", r.text);
    assert_eq!(s["state"], "failed");
    assert_eq!(s["metrics"]["last_error"], why);
    let r = post(
        &app,
        &format!("/api/v1/sessions/{mid}/{sid}/stop"),
        Some(&web),
        json!({}),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    assert_eq!(r.body["state"], "cancelled");
    let r = get(&app, "/api/v1/sessions", Some(&web)).await;
    assert!(r.body["sessions"].as_array().unwrap().is_empty());
}

/// The whole Stripe flow against `stripe/stripe-mock` (Stripe's own OpenAPI
/// spec: it validates every parameter and answers real object shapes):
/// customer → Checkout (setup) → a signed `payment_method.attached` → a
/// subscription per instance (price id, and inline `price_data`) → cancel on
/// destroy → `invoice.payment_failed` / `invoice.paid` →
/// `customer.subscription.deleted`. Webhook bodies are stripe-mock's own
/// fixtures (event, payment method, invoice, subscription) pointed at our
/// customer and signed with the test secret, as Stripe signs them.
///
/// ```text
/// docker run --rm -p 12111:12111 stripe/stripe-mock
/// STRIPE_MOCK_URL=http://127.0.0.1:12111 cargo test -p orrery-cloud --test production stripe_mock_ -- --ignored
/// ```
#[tokio::test]
#[ignore = "needs stripe-mock: STRIPE_MOCK_URL=http://127.0.0.1:12111"]
async fn stripe_mock_full_flow_customer_checkout_webhook_subscription_cancel() {
    use orrery_cloud::integrations::{BillingLine, BillingProvider};
    use orrery_cloud::stripe::Stripe;

    let base = std::env::var("STRIPE_MOCK_URL")
        .expect("STRIPE_MOCK_URL (docker run --rm -p 12111:12111 stripe/stripe-mock)");
    let stripe = |product: Option<&str>| {
        Stripe::new(
            "sk_test_123".into(),
            base.clone(),
            http(),
            BTreeMap::from([("cx23".to_string(), "price_1".to_string())]),
            product.map(str::to_string),
        )
    };

    // 1. Every call the client makes, straight against the spec.
    let s = stripe(Some("prod_orrery"));
    let customer = s
        .ensure_customer("acct-1", Some("pay@example.com"))
        .await
        .expect("customer");
    assert!(customer.starts_with("cus_"), "{customer}");
    let url = s
        .card_setup_url(&customer, "http://localhost/settings")
        .await
        .expect("checkout session (setup mode)");
    assert!(url.starts_with("https://checkout.stripe.com/"), "{url}");
    s.set_default_card(&customer, "pm_card_visa")
        .await
        .expect("default payment method");
    let mut line = BillingLine {
        instance_id: "i-1".into(),
        size: "cx23".into(),
        description: "Orrery Cloud instance box".into(),
        amount_cents: 999,
        currency: "EUR".into(),
        anchor: orrery_cloud::routes::billing::next_invoice_ts(1_791_763_200),
    };
    let sub = s
        .add_item(&customer, &line)
        .await
        .expect("subscription (price id)");
    assert!(sub.starts_with("sub_"), "{sub}");
    line.size = "cx33".into(); // no price id: inline price_data on STRIPE_PRODUCT
    let sub2 = s
        .add_item(&customer, &line)
        .await
        .expect("subscription (price_data)");
    assert!(sub2.starts_with("sub_"), "{sub2}");
    s.end_item(&sub)
        .await
        .expect("cancel, prorated, invoiced now");
    assert!(
        stripe(None).add_item(&customer, &line).await.is_err(),
        "no price and no product: refused before any call"
    );

    // 2. Through the API: card required → Checkout → webhook → instance → destroy.
    let b2 = base.clone();
    let app = TestApp::with(
        |_| {},
        move |svc| {
            svc.billing = Arc::new(Stripe::new(
                "sk_test_123".into(),
                b2,
                http(),
                BTreeMap::from([("cx23".to_string(), "price_1".to_string())]),
                None,
            ))
        },
    );
    let web = sign_in(&app, "pay@example.com").await;
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "box", "size": "cx23" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::PAYMENT_REQUIRED, "{}", r.text);
    let r = post(&app, "/api/v1/billing/card", Some(&web), json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(
        r.body["url"]
            .as_str()
            .unwrap()
            .starts_with("https://checkout.stripe.com/"),
        "{}",
        r.text
    );
    let cust = one_string(&app, "SELECT customer_id FROM billing_customers").await;
    assert!(
        cust.starts_with("cus_"),
        "the customer is stripe-mock's: {cust}"
    );

    let pm = stripe_fixture(&base, "/v1/payment_methods/pm_card_visa").await;
    assert_eq!(pm["object"], "payment_method", "{pm}");
    let (st, b) = stripe_hook(&app, &base, "payment_method.attached", pm, "evt_pm").await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["handled"], true, "{b}");
    let r = get(&app, "/api/v1/billing", Some(&web)).await;
    assert_eq!(r.body["card"]["last4"], "4242", "{}", r.text);

    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "box", "size": "cx23" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    let iid = r.body["id"].as_str().unwrap().to_string();
    let r = get(&app, "/api/v1/billing", Some(&web)).await;
    assert_eq!(r.body["items"].as_array().unwrap().len(), 1, "{}", r.text);
    let ext = one_string(&app, "SELECT external_id FROM billing_items").await;
    assert!(
        ext.starts_with("sub_"),
        "the subscription is stripe-mock's: {ext}"
    );
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/instances/{iid}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = get(&app, "/api/v1/billing", Some(&web)).await;
    assert!(r.body["items"].as_array().unwrap().is_empty(), "{}", r.text);

    // 3. Failed invoice → past due; paid → ok; a subscription deleted in Stripe ends its line.
    let inv = stripe_fixture(&base, "/v1/invoices/in_1").await;
    assert_eq!(inv["object"], "invoice", "{inv}");
    let (_, b) = stripe_hook(
        &app,
        &base,
        "invoice.payment_failed",
        inv.clone(),
        "evt_failed",
    )
    .await;
    assert_eq!(b["handled"], true, "{b}");
    let r = get(&app, "/api/v1/billing", Some(&web)).await;
    assert_eq!(r.body["status"], "past_due", "{}", r.text);
    let (_, b) = stripe_hook(&app, &base, "invoice.paid", inv, "evt_paid").await;
    assert_eq!(b["handled"], true, "{b}");
    let r = get(&app, "/api/v1/billing", Some(&web)).await;
    assert_eq!(r.body["status"], "ok", "{}", r.text);
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "box2", "size": "cx23" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    let ext = one_string(
        &app,
        "SELECT external_id FROM billing_items WHERE ended_at IS NULL",
    )
    .await;
    let mut subobj = stripe_fixture(&base, &format!("/v1/subscriptions/{ext}")).await;
    assert_eq!(subobj["object"], "subscription", "{subobj}");
    subobj["id"] = json!(ext);
    let (_, b) = stripe_hook(
        &app,
        &base,
        "customer.subscription.deleted",
        subobj,
        "evt_sub_deleted",
    )
    .await;
    assert_eq!(b["handled"], true, "{b}");
    let r = get(&app, "/api/v1/billing", Some(&web)).await;
    assert!(r.body["items"].as_array().unwrap().is_empty(), "{}", r.text);
}

async fn one_string(app: &TestApp, sql: &'static str) -> String {
    app.state
        .db
        .call(move |c| Ok(c.query_row(sql, [], |r| r.get::<_, String>(0))?))
        .await
        .unwrap()
}

/// A stripe-mock fixture object (its answer to a GET).
async fn stripe_fixture(base: &str, path: &str) -> Value {
    http()
        .get(format!("{}{path}", base.trim_end_matches('/')))
        .bearer_auth("sk_test_123")
        .send()
        .await
        .expect("stripe-mock answers")
        .json::<Value>()
        .await
        .expect("a JSON fixture")
}

/// stripe-mock's event fixture carrying `object` (pointed at the account's
/// customer), signed with the test secret and posted to the webhook.
async fn stripe_hook(
    app: &TestApp,
    base: &str,
    kind: &str,
    mut object: Value,
    id: &str,
) -> (StatusCode, Value) {
    let mut ev = stripe_fixture(base, "/v1/events/evt_1").await;
    assert_eq!(ev["object"], "event", "stripe-mock's event fixture: {ev}");
    object["customer"] = json!(one_string(app, "SELECT customer_id FROM billing_customers").await);
    ev["id"] = json!(id);
    ev["type"] = json!(kind);
    ev["data"] = json!({ "object": object });
    let body = ev.to_string();
    let sig = orrery_cloud::stripe::sign("whsec_test", app.state.now(), body.as_bytes());
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/billing/stripe/webhook")
        .header("stripe-signature", sig)
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap();
    let resp = app.router().oneshot(req).await.unwrap();
    let st = resp.status();
    let b = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    (
        st,
        serde_json::from_slice::<Value>(&b).unwrap_or(Value::Null),
    )
}

/// The real Hetzner client and the real provisioner against the fake
/// Hetzner (`orrery_cloud::fake_hetzner`, no boot): request shapes the fake
/// checks as Hetzner does (auth, required fields, user data ≤ 32 KiB, rule
/// shape, firewall ids), and its answers parsed by the client. The walkthrough
/// (`walkthrough.py instance`) is the same fake booting the user data.
#[tokio::test]
async fn fake_hetzner_answers_the_real_client_and_the_provisioner() {
    use orrery_cloud::fake_hetzner::{FakeConfig, FakeHetzner};
    use orrery_cloud::provider::{
        CloudProvider, CreateFirewall, CreateServer, Hetzner, ServerStatus,
    };

    let fake = FakeHetzner::new(FakeConfig {
        token: "htok".into(),
        detach_after: std::time::Duration::from_millis(20),
        ..FakeConfig::default()
    });
    let base = fake.serve("127.0.0.1:0").await.unwrap();
    let wrong = Hetzner::with_base("nope".into(), base.clone(), http());
    let e = wrong
        .server_status("1")
        .await
        .expect_err("a wrong token is refused");
    assert!(
        e.contains("401") && e.contains("unable to authenticate"),
        "{e}"
    );

    let h = Hetzner::with_base("htok".into(), base.clone(), http());
    let fw = h
        .create_firewall(CreateFirewall {
            name: "orrery-1".into(),
            allow_ssh: true,
            labels: BTreeMap::new(),
        })
        .await
        .unwrap();
    h.set_firewall_ssh(&fw, false).await.unwrap();
    let req = |name: &str, user_data: String, fws: Vec<String>| CreateServer {
        name: name.into(),
        server_type: "cx23".into(),
        location: "fsn1".into(),
        image: "ubuntu-24.04".into(),
        user_data,
        labels: BTreeMap::from([("orrery-instance".into(), "i1".into())]),
        firewall_ids: fws,
    };
    let e = h
        .create_server(req("big", "x".repeat(40_000), vec![]))
        .await
        .expect_err("user data over 32 KiB");
    assert!(e.contains("422"), "{e}");
    let e = h
        .create_server(req("nofw", String::new(), vec!["999".into()]))
        .await
        .expect_err("an unknown firewall");
    assert!(e.contains("404"), "{e}");
    let info = h
        .create_server(req("orrery-1", "#cloud-config\n".into(), vec![fw.clone()]))
        .await
        .unwrap();
    assert!(info.ipv4.is_some());
    assert_eq!(
        h.server_status(&info.id).await.unwrap(),
        ServerStatus::Running
    );
    h.power_off(&info.id).await.unwrap();
    assert_eq!(h.server_status(&info.id).await.unwrap(), ServerStatus::Off);
    h.power_on(&info.id).await.unwrap();
    h.reboot(&info.id).await.unwrap();
    let e = h.delete_firewall(&fw).await.expect_err("still attached");
    assert!(e.contains("409") && e.contains("in use"), "{e}");
    h.destroy(&info.id).await.unwrap();
    h.destroy(&info.id)
        .await
        .expect("already gone counts as deleted");
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    h.delete_firewall(&fw)
        .await
        .expect("detached after the delete");
    h.delete_firewall(&fw)
        .await
        .expect("already gone counts as deleted");

    // The provisioner: POST /instances → firewall + server on the fake → installing;
    // DELETE → the server and then its firewall deleted on the fake.
    let b2 = base.clone();
    let app = TestApp::with(
        |_| {},
        move |s| s.provider = Some(Arc::new(Hetzner::with_base("htok".into(), b2, http()))),
    );
    let web = sign_in(&app, "fake@example.com").await;
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "box", "size": "cx23" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    let iid = r.body["id"].as_str().unwrap().to_string();
    let mut st = String::new();
    for _ in 0..100 {
        st = get(&app, &format!("/api/v1/instances/{iid}"), Some(&web))
            .await
            .body["state"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        if st == "installing" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(st, "installing");
    let world: Value = http()
        .get(format!("{base}/_fake/servers"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let server = &world["servers"][0];
    assert_eq!(server["server_type"]["name"], "cx23", "{world}");
    assert_eq!(server["labels"]["orrery-instance"], iid.as_str(), "{world}");
    assert_eq!(
        world["firewalls"][0]["rules"],
        json!([]),
        "no inbound rule: {world}"
    );
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/instances/{iid}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let mut calls = Value::Null;
    for _ in 0..100 {
        calls = http()
            .get(format!("{base}/_fake/calls"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let ok = calls["calls"].as_array().unwrap().iter().any(|c| {
            c["method"] == "DELETE"
                && c["path"].as_str().unwrap().starts_with("/firewalls/")
                && c["status"] == 204
        });
        if ok {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let seen: Vec<String> = calls["calls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            format!(
                "{} {} {}",
                c["method"].as_str().unwrap(),
                c["path"].as_str().unwrap(),
                c["status"]
            )
        })
        .collect();
    assert!(
        seen.iter()
            .any(|c| c.starts_with("DELETE /servers/") && c.ends_with(" 200")),
        "{seen:?}"
    );
    assert!(
        seen.iter()
            .any(|c| c.starts_with("DELETE /firewalls/") && c.ends_with(" 204")),
        "the firewall goes once Hetzner lets go of it: {seen:?}"
    );
}

// ---------------------------------------------------------------- drain

/// The real binary: a slow request in flight, `POST /admin/drain` (what a
/// signal does, reachable on every OS) → `/readyz` 503 during the grace →
/// the listener closes (a new connection is refused) while the slow request
/// still runs → it completes 200 → the process exits 0 within the timeout.
#[tokio::test]
async fn drain_finishes_in_flight_refuses_new_and_exits_zero() {
    let dir = tempfile::tempdir().unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let base = format!("http://127.0.0.1:{port}");
    let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_orrery-cloud"))
        .env("CLOUD_DEV", "1")
        .env("CLOUD_BIND", format!("127.0.0.1:{port}"))
        .env("CLOUD_BASE_URL", &base)
        .env("CLOUD_DATABASE_URL", dir.path().join("cloud.db"))
        .env("CLOUD_METRICS_TOKEN", "drill-token")
        .env("CLOUD_DRAIN_GRACE_SECS", "1")
        .env("CLOUD_DRAIN_TIMEOUT_SECS", "15")
        .env_remove("HETZNER_TOKEN")
        .env_remove("STRIPE_SECRET_KEY")
        .env_remove("CLOUD_PROVIDER")
        .env_remove("CLOUD_MASTER_KEY")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let client = http();
    let up = async {
        loop {
            if let Ok(r) = client.get(format!("{base}/readyz")).send().await
                && r.status().is_success()
            {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(30), up)
        .await
        .expect("the server answers /readyz");

    // The in-flight request, on its own connection.
    let slow = tokio::spawn({
        let url = format!("{base}/dev/slow?ms=6000");
        async move {
            let r = reqwest::Client::new().get(url).send().await.unwrap();
            (r.status(), r.text().await.unwrap())
        }
    });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    let r = client
        .post(format!("{base}/admin/drain"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN, "no token, no drain");
    let r = client
        .post(format!("{base}/admin/drain"))
        .bearer_auth("drill-token")
        .header("x-forwarded-for", "203.0.113.9")
        .send()
        .await
        .unwrap();
    assert_eq!(
        r.status(),
        StatusCode::FORBIDDEN,
        "a forwarded request, no drain"
    );
    let started = std::time::Instant::now();
    let r = client
        .post(format!("{base}/admin/drain"))
        .bearer_auth("drill-token")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::ACCEPTED);
    let body: Value = r.json().await.unwrap();
    assert_eq!(body["draining"], true);
    assert_eq!(body["timeout_secs"], 15);

    // During the grace: still taking connections, not ready.
    let r = reqwest::Client::new()
        .get(format!("{base}/readyz"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body: Value = r.json().await.unwrap();
    assert_eq!(body["error"], "draining");

    // After the grace: a new connection is refused, the slow one still runs.
    tokio::time::sleep(std::time::Duration::from_millis(1800)).await;
    assert!(!slow.is_finished(), "the slow request is still in flight");
    let refused = tokio::net::TcpStream::connect(("127.0.0.1", port)).await;
    assert!(
        refused.is_err(),
        "a new connection after the grace is refused"
    );
    assert!(!slow.is_finished());

    let (status, text) = slow.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains("\"slept_ms\":6000"), "{text}");

    let exit = loop {
        if let Some(st) = child.try_wait().unwrap() {
            break st;
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(16),
            "the process exits within grace + timeout"
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };
    assert!(exit.success(), "exit 0 after a clean drain: {exit:?}");
}

// ---------------------------------------------------------------- plan 11: local changes

fn config_hints(app: &TestApp) -> Vec<(String, String)> {
    app.hint.sent.lock().unwrap().clone()
}

async fn node_config_json(app: &TestApp, node: &str) -> Resp {
    let auth = format!("Bearer {node}");
    send(
        app,
        Method::GET,
        "/api/v1/node/config",
        &[
            ("authorization", auth.as_str()),
            ("accept", "application/json, application/toml;q=0.5"),
        ],
        None,
    )
    .await
}

#[tokio::test]
async fn local_changes_are_listed_against_clouds_value_with_secrets_masked() {
    let app = TestApp::new();
    let web = sign_in(&app, "lc@example.com").await;
    let (node, mid) = pair_node(&app, &web, "dev-laptop").await;
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "keys": [
            { "key": "providers.anthropic.apiKey", "value": "sk-ant-cloud-secret-9999" },
            { "key": "providers.default", "value": "anthropic" },
        ] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);

    // The first report after pairing is the join's.
    heartbeat(
        &app,
        &node,
        json!({ "sessions": [], "overrides": ["providers.default"], "local_changes": [
            { "key": "providers.default", "kind": "changed", "shown": "ollama", "secret": false, "origin": "hand" },
            { "key": "providers.anthropic.apiKey", "kind": "changed", "shown": "••••1234", "secret": true, "origin": "hand" },
            { "key": "providers.ollama.model", "kind": "added", "shown": "qwen3", "secret": false, "origin": "hand" },
        ] }),
    )
    .await;
    let path = format!("/api/v1/machines/{mid}/changes");
    let r = get(&app, &path, Some(&web)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["machine_id"], mid.as_str());
    let ch = r.body["changes"].as_array().unwrap();
    assert_eq!(ch.len(), 3, "{}", r.text);
    let by = |k: &str| ch.iter().find(|c| c["key"] == k).unwrap().clone();
    let key = by("providers.anthropic.apiKey");
    assert_eq!(key["shown"], "••••1234");
    assert_eq!(key["cloud"], "••••9999", "Cloud's secret, masked");
    assert_eq!(key["origin"], "join");
    assert!(key["seen_at"].is_i64());
    assert_eq!(by("providers.default")["cloud"], "anthropic", "a conflict");
    assert_eq!(
        by("providers.ollama.model")["cloud"],
        Value::Null,
        "an import"
    );
    assert!(
        !r.text.contains("sk-ant-cloud"),
        "never the secret: {}",
        r.text
    );
    // The machine's provider in effect: its own while the change waits.
    let m = get(&app, &format!("/api/v1/machines/{mid}"), Some(&web))
        .await
        .body;
    assert_eq!(m["provider"], "ollama", "{m}");
    assert_eq!(
        m["overrides"],
        json!(["providers.default"]),
        "overrides kept"
    );

    // A later report: unchanged entries keep their origin, a new one is a hand edit.
    heartbeat(
        &app,
        &node,
        json!({ "sessions": [], "local_changes": [
            { "key": "providers.default", "kind": "changed", "shown": "ollama", "secret": false, "origin": "hand" },
            { "key": "agents.default.model", "kind": "added", "shown": "qwen3", "secret": false },
        ] }),
    )
    .await;
    let ch = get(&app, &path, Some(&web)).await.body["changes"].clone();
    assert_eq!(
        ch.as_array().unwrap().len(),
        2,
        "the report replaces the set: {ch}"
    );
    assert_eq!(ch[0]["key"], "agents.default.model");
    assert_eq!(ch[0]["origin"], "hand");
    assert_eq!(ch[1]["origin"], "join");

    // An older node, without the field, leaves the set.
    heartbeat(&app, &node, json!({ "sessions": [] })).await;
    assert_eq!(
        get(&app, &path, Some(&web)).await.body["changes"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn a_heartbeat_drops_a_secret_in_clear_and_bad_entries_and_keeps_the_machine_online() {
    let app = TestApp::new();
    let web = sign_in(&app, "lcb@example.com").await;
    let (node, mid) = pair_node(&app, &web, "pc").await;
    for (entry, _why) in [
        (
            json!({ "key": "providers.openai.apiKey", "kind": "added", "shown": "sk-live-abcdef", "secret": false }),
            "secret",
        ),
        (
            json!({ "key": "providers.openai.apiKey", "kind": "added", "shown": "sk-live-abcdef", "secret": true }),
            "never the value",
        ),
        (
            json!({ "key": "providers.x.model", "kind": "moved", "shown": "a" }),
            "kind",
        ),
        (
            json!({ "key": "providers.x.model", "kind": "added", "shown": "a", "origin": "join" }),
            "origin",
        ),
        (
            json!({ "key": "node.sessions", "kind": "added", "shown": "a" }),
            "cannot be synced",
        ),
        (
            json!({ "key": "notify.done", "kind": "added", "shown": "true" }),
            "Cloud setting",
        ),
    ] {
        let r = post(
            &app,
            "/api/v1/node/heartbeat",
            Some(&node),
            json!({ "sessions": [], "local_changes": [
                entry,
                { "key": "providers.default", "kind": "added", "shown": "ollama", "secret": false },
            ] }),
        )
        .await;
        // The heartbeat is taken (the machine stays online); the bad entry is not stored.
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        let list = get(&app, &format!("/api/v1/machines/{mid}/changes"), Some(&web)).await;
        assert_eq!(list.status, StatusCode::OK, "{}", list.text);
        assert!(!list.text.contains("sk-live"), "{}", list.text);
        let keys: Vec<String> = list.body["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["key"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(keys, vec!["providers.default".to_owned()], "{}", list.text);
    }
}

#[tokio::test]
async fn an_answer_is_stored_hinted_without_values_and_served_to_the_node() {
    let app = TestApp::new();
    let web = sign_in(&app, "lca@example.com").await;
    let (node, mid) = pair_node(&app, &web, "pc").await;
    let (other, _) = pair_node(&app, &web, "other").await;
    heartbeat(
        &app,
        &node,
        json!({ "sessions": [], "local_changes": [
            { "key": "providers.default", "kind": "added", "shown": "ollama", "secret": false },
            { "key": "providers.openai.apiKey", "kind": "added", "shown": "••••cdef", "secret": true },
            { "key": "providers.openai.model", "kind": "added", "shown": "gpt-5", "secret": false },
        ] }),
    )
    .await;
    let path = format!("/api/v1/machines/{mid}/changes/resolve");

    // People only: a node token is refused, another account sees no machine.
    let r = post(
        &app,
        &path,
        Some(&node),
        json!({ "upload": ["providers.default"] }),
    )
    .await;
    assert!(r.status.is_client_error(), "{}", r.text);
    let stranger = sign_in(&app, "stranger@example.com").await;
    let r = post(
        &app,
        &path,
        Some(&stranger),
        json!({ "upload": ["providers.default"] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
    let list = format!("/api/v1/machines/{mid}/changes");
    let r = get(&app, &list, Some(&stranger)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
    let r = get(&app, &list, Some(&other)).await;
    assert!(r.status.is_client_error(), "a node token: {}", r.text);

    for (body, code) in [
        (json!({}), "empty_answer"),
        (
            json!({ "upload": ["providers.default"], "use_cloud": ["providers.default"] }),
            "two_answers",
        ),
        (
            json!({ "upload": ["providers.default"], "scope": "galaxy" }),
            "bad_scope",
        ),
        (
            json!({ "upload": ["providers.nope.model"] }),
            "no_such_change",
        ),
    ] {
        let r = post(&app, &path, Some(&web), body).await;
        assert!(r.status.is_client_error(), "{}", r.text);
        assert!(r.text.contains(code), "{code}: {}", r.text);
    }

    let before = config_hints(&app).len();
    let r = post(
        &app,
        &path,
        Some(&web),
        json!({ "upload": ["providers.openai.apiKey", "providers.openai.model"], "use_cloud": ["providers.default"] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(
        r.body["changes"],
        json!([]),
        "nothing left waiting: {}",
        r.text
    );
    let sent = config_hints(&app);
    assert_eq!(
        sent[before..],
        [(mid.clone(), "config".to_string())],
        "one hint, a word only"
    );

    // The node reads its answers; an older node still gets TOML.
    let r = node_config_json(&app, &node).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(
        r.body["answers"],
        json!({ "upload": ["providers.openai.apiKey", "providers.openai.model"], "use_cloud": ["providers.default"] })
    );
    assert!(r.body["config"].is_string(), "{}", r.text);
    let r = get(&app, "/api/v1/node/config", Some(&node)).await;
    assert!(
        !r.text.trim_start().starts_with('{'),
        "TOML for an older node: {}",
        r.text
    );
    // The other machine has no answers.
    let r = node_config_json(&app, &other).await;
    assert_eq!(r.body["answers"], json!({ "upload": [], "use_cloud": [] }));
}

#[tokio::test]
async fn an_upload_seals_secrets_writes_the_layer_clears_the_change_and_hints_every_node() {
    let app = TestApp::new();
    let web = sign_in(&app, "lcu@example.com").await;
    let (node, mid) = pair_node(&app, &web, "pc").await;
    let (other, other_mid) = pair_node(&app, &web, "other").await;
    heartbeat(
        &app,
        &node,
        json!({ "sessions": [], "local_changes": [
            { "key": "providers.openai.apiKey", "kind": "added", "shown": "••••cdef", "secret": true },
            { "key": "providers.openai.model", "kind": "added", "shown": "gpt-5", "secret": false },
            { "key": "agents.default.model", "kind": "added", "shown": "gpt-5", "secret": false },
        ] }),
    )
    .await;
    let upload = "/api/v1/node/config/upload";

    // Not answered yet: refused, nothing written.
    let r = post(
        &app,
        upload,
        Some(&node),
        json!({ "keys": { "providers.openai.apiKey": "sk-live-abcdef" } }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert!(r.text.contains("not_answered"), "{}", r.text);

    let resolve = format!("/api/v1/machines/{mid}/changes/resolve");
    let r = post(
        &app,
        &resolve,
        Some(&web),
        json!({ "upload": ["providers.openai.apiKey", "providers.openai.model"] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = post(
        &app,
        &resolve,
        Some(&web),
        json!({ "upload": ["agents.default.model"], "scope": "machine" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);

    // People cannot upload; another machine cannot upload this one's answers.
    let body = json!({ "keys": { "providers.openai.apiKey": "sk-live-0123456789abcdef", "providers.openai.model": "gpt-5" } });
    let r = post(&app, upload, Some(&web), body.clone()).await;
    assert!(r.status.is_client_error(), "{}", r.text);
    let r = post(&app, upload, Some(&other), body.clone()).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);

    let before = config_hints(&app).len();
    let r = post(&app, upload, Some(&node), body).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let sent = config_hints(&app)[before..].to_vec();
    assert_eq!(sent.len(), 2, "every machine of the account: {sent:?}");
    assert!(sent.iter().all(|(_, w)| w == "config"));

    // The account layer holds it, the secret sealed and masked; the first
    // provider became the default.
    let cfg = get(&app, "/api/v1/config", Some(&web)).await;
    assert!(!cfg.text.contains("sk-live"), "{}", cfg.text);
    let keys = cfg.body["keys"].as_array().unwrap();
    let k = |n: &str| keys.iter().find(|k| k["key"] == n).cloned().unwrap();
    assert_eq!(k("providers.openai.apiKey")["masked"], "••••cdef");
    assert_eq!(k("providers.openai.apiKey")["secret"], true);
    assert_eq!(k("providers.openai.model")["value"], "gpt-5");
    assert_eq!(k("providers.default")["value"], "openai");
    // The other node gets it, decrypted, on its own channel.
    let r = node_config_json(&app, &other).await;
    assert!(
        r.body["config"]
            .as_str()
            .unwrap()
            .contains("sk-live-0123456789abcdef"),
        "{}",
        r.text
    );
    assert_eq!(r.body["secrets"], json!(["providers.openai.apiKey"]));
    let m = get(&app, &format!("/api/v1/machines/{other_mid}"), Some(&web))
        .await
        .body;
    assert_eq!(m["provider"], "openai", "{m}");

    // Cleared: the uploaded keys wait no more; the machine-only one is still answered.
    let r = node_config_json(&app, &node).await;
    assert_eq!(
        r.body["answers"],
        json!({ "upload": ["agents.default.model"], "use_cloud": [] })
    );
    let r = post(
        &app,
        upload,
        Some(&node),
        json!({ "keys": { "agents.default.model": "gpt-5" } }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let ml = get(&app, &format!("/api/v1/machines/{mid}/config"), Some(&web)).await;
    assert_eq!(
        ml.body["keys"][0]["key"], "agents.default.model",
        "{}",
        ml.text
    );
    let user = get(&app, "/api/v1/config", Some(&web)).await.body;
    assert!(
        user["keys"]
            .as_array()
            .unwrap()
            .iter()
            .all(|k| k["key"] != "agents.default.model"),
        "machine only: {user}"
    );

    // Audited, key names only.
    let d = get(&app, "/api/v1/config/deliveries", Some(&web)).await;
    assert!(!d.text.contains("sk-live"), "{}", d.text);
    let up = d.body["uploads"].as_array().unwrap();
    assert_eq!(up.len(), 2, "{}", d.text);
    assert!(
        up.iter()
            .any(|u| u["secret_keys"] == json!(["providers.openai.apiKey"])
                && u["layers"] == json!(["account"]))
    );
    assert!(up.iter().any(|u| u["layers"] == json!(["machine"])));
}

#[tokio::test]
async fn a_flows_change_is_answered_sync_to_cloud_on_its_own() {
    let app = TestApp::new();
    let web = sign_in(&app, "lcf@example.com").await;
    let (node, mid) = pair_node(&app, &web, "pc").await;
    heartbeat(&app, &node, json!({ "sessions": [], "local_changes": [] })).await;
    let before = config_hints(&app).len();
    heartbeat(
        &app,
        &node,
        json!({ "sessions": [], "local_changes": [
            { "key": "providers.gemini.model", "kind": "added", "shown": "gemini-3", "secret": false, "origin": "flow" },
            { "key": "providers.default", "kind": "added", "shown": "gemini", "secret": false, "origin": "hand" },
        ] }),
    )
    .await;
    assert_eq!(
        config_hints(&app)[before..],
        [(mid.clone(), "config".to_string())]
    );
    let ch = get(&app, &format!("/api/v1/machines/{mid}/changes"), Some(&web))
        .await
        .body;
    assert_eq!(
        ch["changes"].as_array().unwrap().len(),
        1,
        "only the hand edit waits: {ch}"
    );
    assert_eq!(ch["changes"][0]["origin"], "hand");
    let r = node_config_json(&app, &node).await;
    assert_eq!(
        r.body["answers"]["upload"],
        json!(["providers.gemini.model"])
    );
    // A key removed on the machine, uploaded as null, leaves Cloud too.
    put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "key": "providers.gemini.model", "value": "old" }),
    )
    .await;
    let r = post(
        &app,
        "/api/v1/node/config/upload",
        Some(&node),
        json!({ "keys": { "providers.gemini.model": null } }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let keys = get(&app, "/api/v1/config", Some(&web)).await.body["keys"].clone();
    assert!(
        keys.as_array()
            .unwrap()
            .iter()
            .all(|k| k["key"] != "providers.gemini.model"),
        "{keys}"
    );
}

#[tokio::test]
async fn the_first_saved_provider_becomes_the_default() {
    let app = TestApp::new();
    let web = sign_in(&app, "fp@example.com").await;
    let (_node, mid) = pair_node(&app, &web, "pc").await;
    let machine = format!("/api/v1/machines/{mid}");
    assert_eq!(
        get(&app, &machine, Some(&web)).await.body["provider"],
        Value::Null
    );
    put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "key": "providers.anthropic.apiKey", "value": "sk-ant-1234" }),
    )
    .await;
    let default_of = |b: &Value| {
        b["keys"]
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["key"] == "providers.default")
            .map(|k| k["value"].clone())
    };
    let b = get(&app, "/api/v1/config", Some(&web)).await.body;
    assert_eq!(default_of(&b), Some(json!("anthropic")));
    // A second provider does not take it over.
    put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "key": "providers.openai.model", "value": "gpt-5" }),
    )
    .await;
    let b = get(&app, "/api/v1/config", Some(&web)).await.body;
    assert_eq!(default_of(&b), Some(json!("anthropic")));
    assert_eq!(
        get(&app, &machine, Some(&web)).await.body["provider"],
        "anthropic"
    );
    // Deleting it on purpose, in the same batch as a provider save, is respected.
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        json!({ "keys": [{ "key": "providers.openai.model", "value": "gpt-5.1" }], "delete": ["providers.default"] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(default_of(&r.body), None);
}

/// Decision 0013 §9: `cloud.retention.days` is settable from the web, in the
/// account's layer only, and no other `cloud.*` key syncs; harness decision
/// 0061: `profiles.default` syncs with the profiles.
#[tokio::test]
async fn retention_and_the_default_profile_sync_and_nothing_else_of_cloud_does() {
    let app = TestApp::new();
    let web = sign_in(&app, "r@example.com").await;
    let (node, mid) = pair_node(&app, &web, "pc").await;
    let set = |key: &str, value: Value| json!({ "key": key, "value": value });
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        set("cloud.retention.days", json!(30)),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = put(
        &app,
        "/api/v1/config",
        Some(&web),
        set("profiles.default", json!("work")),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    for (key, value, error) in [
        ("cloud.token", json!("x"), "bad_key"),
        ("cloud.retention.days", json!(0), "bad_value"),
        ("cloud.retention.days", json!("30"), "bad_value"),
        ("profiles.other", json!("x"), "bad_key"),
        ("profiles.default", json!("a b"), "bad_value"),
    ] {
        let r = put(&app, "/api/v1/config", Some(&web), set(key, value)).await;
        assert_eq!(r.body["error"], error, "{key}: {}", r.text);
    }
    let r = put(
        &app,
        &format!("/api/v1/machines/{mid}/config"),
        Some(&web),
        set("cloud.retention.days", json!(5)),
    )
    .await;
    assert_eq!(r.body["error"], "user_layer_only");
    // Delivered, so the node's file holds what the web set (decision 0003).
    let r = get(&app, "/api/v1/node/config", Some(&node)).await;
    let toml: toml::Table = toml::from_str(&r.text).expect("TOML");
    assert_eq!(
        toml["cloud"]["retention"]["days"].as_integer(),
        Some(30),
        "{}",
        r.text
    );
    assert_eq!(toml["profiles"]["default"].as_str(), Some("work"));
}

/// An unpaid invoice stops new servers, with the fix in the refusal.
#[tokio::test]
async fn past_due_refuses_a_new_instance() {
    let app = TestApp::new();
    let web = sign_in(&app, "late@example.com").await;
    app.state
        .db
        .call(|c| {
            let acct: String = c.query_row("SELECT id FROM accounts LIMIT 1", [], |r| r.get(0))?;
            c.execute(
                "INSERT INTO billing_customers (account_id, customer_id, status) VALUES (?1, 'cus_x', 'past_due')
                 ON CONFLICT (account_id) DO UPDATE SET status = 'past_due'",
                [&acct],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "box", "size": "cx22" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::PAYMENT_REQUIRED, "{}", r.text);
    assert_eq!(r.body["error"], "past_due");
    assert!(r.text.contains("Settings → Billing"), "{}", r.text);
}

/// A billing line a cancel did not reach stays open, and the reconcile loop
/// ends it once Stripe answers.
#[tokio::test]
async fn reconcile_ends_billing_a_cancel_left_open() {
    let app = TestApp::new();
    let _ = sign_in(&app, "gone@example.com").await;
    app.state
        .db
        .call(|c| {
            let acct: String = c.query_row("SELECT id FROM accounts LIMIT 1", [], |r| r.get(0))?;
            c.execute(
                "INSERT INTO instances (id, account_id, name, size, region, provider, state, provider_cents, fee_cents, currency, created_at)
                 VALUES ('i1', ?1, 'old', 'cx22', 'fsn1', 'mock', 'destroyed', 0, 0, 'EUR', 0)",
                [&acct],
            )?;
            c.execute(
                "INSERT INTO billing_items (id, account_id, instance_id, description, amount_cents, currency, external_id, started_at)
                 VALUES ('b1', ?1, 'i1', 'old', 100, 'EUR', 'si_open', 0)",
                [&acct],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    app.billing
        .items
        .lock()
        .unwrap()
        .push(orrery_cloud::integrations::MockItem {
            id: "si_open".into(),
            customer: "cus".into(),
            size: "cx22".into(),
            amount_cents: 100,
            ended: false,
        });
    orrery_cloud::routes::instances::reconcile(&app.state)
        .await
        .unwrap();
    assert!(
        app.billing.items.lock().unwrap()[0].ended,
        "Stripe was told"
    );
    let ended: Option<i64> = app
        .state
        .db
        .call(|c| {
            Ok(c.query_row(
                "SELECT ended_at FROM billing_items WHERE id = 'b1'",
                [],
                |r| r.get(0),
            )?)
        })
        .await
        .unwrap();
    assert!(ended.is_some(), "and the line is closed");
}
