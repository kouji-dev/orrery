//! A session moves between machines (platform decision 0014, plan 12 step
//! 3): the handoff state machine on its durable job table, the lease moved
//! by Cloud only once the bundle opens, the rollback on a timeout, who may
//! ask, and an offline source taken over once its lease ran out.
//! Run with `cargo test -p orrery-cloud --test handoffs`.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use ed25519_dalek::SigningKey;
use orrery_cloud::crypto::b64;
use orrery_cloud::testing::TestApp;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

struct Resp {
    status: StatusCode,
    body: Value,
    bytes: Vec<u8>,
}

async fn call(
    app: &TestApp,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Body>,
) -> Resp {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    let req = req
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.unwrap_or_else(Body::empty))
        .unwrap();
    let resp = app.router().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 16 << 20)
        .await
        .unwrap()
        .to_vec();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Resp {
        status,
        body,
        bytes,
    }
}

async fn post(app: &TestApp, uri: &str, token: Option<&str>, body: Value) -> Resp {
    call(
        app,
        Method::POST,
        uri,
        token,
        Some(Body::from(body.to_string())),
    )
    .await
}

async fn get(app: &TestApp, uri: &str, token: &str) -> Resp {
    call(app, Method::GET, uri, Some(token), None).await
}

fn cookie(resp: &axum::http::Response<Body>, name: &str) -> Option<String> {
    resp.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .find_map(|v| {
            v.to_str()
                .ok()?
                .split(';')
                .next()?
                .strip_prefix(&format!("{name}="))
                .map(str::to_owned)
        })
}

/// A web session token for `email` (magic link), used as a bearer.
async fn sign_in(app: &TestApp, email: &str) -> String {
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/auth/magic/start")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "email": email }).to_string()))
        .unwrap();
    let resp = app.router().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    // The link is spent in the browser that asked for it.
    let browser = format!("orrery_signin={}", cookie(&resp, "orrery_signin").unwrap());
    let t = {
        let sent = app.mailer.sent.lock().unwrap();
        let body = &sent.last().unwrap().2;
        let at = body.find("token=").unwrap() + 6;
        body[at..]
            .split(char::is_whitespace)
            .next()
            .unwrap()
            .to_owned()
    };
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/auth/magic/verify")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::COOKIE, browser)
        .body(Body::from(format!("token={t}")))
        .unwrap();
    let resp = app.router().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    cookie(&resp, "orrery_session").unwrap()
}

/// Pair a device of `kind` ("node" or "client"); returns (token, machine id).
async fn pair(app: &TestApp, web: &str, kind: &str, name: &str) -> (String, Option<String>) {
    let mut body = json!({ "kind": kind, "name": name, "os": "Linux" });
    if kind == "node" {
        let sk = SigningKey::from_bytes(&orrery_cloud::crypto::random_bytes::<32>());
        body["public_key"] = json!(b64(sk.verifying_key().as_bytes()));
    }
    let s = post(app, "/api/v1/pair/start", None, body).await;
    assert_eq!(s.status, StatusCode::CREATED, "{}", s.body);
    let r = post(
        app,
        "/api/v1/pair/approve",
        Some(web),
        json!({ "user_code": s.body["user_code"] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let r = post(
        app,
        "/api/v1/pair/poll",
        None,
        json!({ "device_code": s.body["device_code"] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    (
        r.body["access_token"].as_str().unwrap().into(),
        r.body["machine_id"].as_str().map(str::to_owned),
    )
}

async fn node(app: &TestApp, web: &str, name: &str) -> (String, String) {
    let (t, m) = pair(app, web, "node", name).await;
    (t, m.unwrap())
}

async fn lease(app: &TestApp, node: &str, sid: &str, epoch: Option<i64>, restart: bool) -> Resp {
    post(
        app,
        &format!("/api/v1/node/sessions/{sid}/lease"),
        Some(node),
        json!({ "epoch": epoch, "restart": restart, "ttl_secs": 60, "title": "fix the build" }),
    )
    .await
}

fn entry(seq: i64, text: &str) -> Value {
    let body = json!({ "text": text }).to_string();
    let hash: String = Sha256::digest(body.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    json!({ "seq": seq, "kind": "entry", "key": format!("entry:{seq}"), "hash": hash, "body": body })
}

async fn push(
    app: &TestApp,
    node: &str,
    sid: &str,
    epoch: i64,
    fork: bool,
    entries: Vec<Value>,
) -> Resp {
    post(
        app,
        &format!("/api/v1/node/sessions/{sid}/entries"),
        Some(node),
        json!({ "epoch": epoch, "fork": fork, "entries": entries }),
    )
    .await
}

const SID: &str = "0199f000-aaaa-7bbb-8ccc-0000000000aa";
const BUNDLE: &[u8] =
    b"# v2 git bundle\n0123456789abcdef0123456789abcdef01234567 refs/orrery/handoff/s\n\nPACK...";

async fn put(app: &TestApp, uri: &str, token: &str, bytes: &[u8]) -> Resp {
    call(
        app,
        Method::PUT,
        uri,
        Some(token),
        Some(Body::from(bytes.to_vec())),
    )
    .await
}

async fn beat(app: &TestApp, node: &str) {
    let r = post(
        app,
        "/api/v1/node/heartbeat",
        Some(node),
        json!({ "sessions": [] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
}

fn at(path: &str) -> String {
    format!("/api/v1{path}")
}

/// Two machines on one account, both online; the session on the first, two entries in.
async fn two_machines(app: &TestApp) -> (String, String, String, String, String) {
    let web = sign_in(app, "a@example.com").await;
    let (a, ma) = node(app, &web, "pc").await;
    let (b, mb) = node(app, &web, "vps").await;
    beat(app, &a).await;
    beat(app, &b).await;
    assert_eq!(lease(app, &a, SID, None, false).await.body["epoch"], 1);
    let r = push(app, &a, SID, 1, false, vec![entry(1, "one"), entry(2, "two")]).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    (web, a, ma, b, mb)
}

/// Bundle stored, ready: what a source does once it agreed.
async fn hand_over(app: &TestApp, source: &str, hid: &str) {
    let r = put(app, &at(&format!("/node/handoffs/{hid}/bundle")), source, BUNDLE).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    let r = post(
        app,
        &at(&format!("/node/handoffs/{hid}/ready")),
        Some(source),
        json!({ "via": "bundle", "last_seq": 2 }),
    )
    .await;
    assert_eq!(r.body["state"], "ready", "{}", r.body);
}

#[tokio::test]
async fn a_move_runs_asked_ready_claimed_done_and_cloud_moves_the_lease() {
    let app = TestApp::new();
    let (web, a, _ma, b, mb) = two_machines(&app).await;

    // The person asks from the web, naming the target by name.
    let ask = at(&format!("/sessions/{SID}/handoff"));
    let r = post(&app, &ask, Some(&web), json!({ "to": "vps" })).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.body);
    assert_eq!(r.body["state"], "asked");
    assert_eq!(r.body["requested_by"], "web");
    assert_eq!(r.body["target"]["machine_id"], json!(mb));
    let hid = r.body["id"].as_str().unwrap().to_owned();
    // One move at a time.
    let again = post(&app, &ask, Some(&web), json!({ "to": "vps" })).await;
    assert_eq!(again.body["error"], "handoff_open", "{}", again.body);

    // The source sees it; the target has nothing to claim yet.
    let seen = get(&app, &at("/node/handoffs"), &a).await;
    assert_eq!(seen.body["handoffs"][0]["id"], json!(hid), "{}", seen.body);
    assert_eq!(
        get(&app, &at("/node/handoffs"), &b).await.body["handoffs"],
        json!([])
    );
    // Only the source stores the bundle, and only a bundle.
    let bundle = at(&format!("/node/handoffs/{hid}/bundle"));
    assert_eq!(put(&app, &bundle, &b, BUNDLE).await.status, StatusCode::CONFLICT);
    assert_eq!(
        put(&app, &bundle, &a, b"not one").await.status,
        StatusCode::BAD_REQUEST
    );
    // Ready refuses while Cloud lacks what the source wrote, and without the bundle.
    let ready = at(&format!("/node/handoffs/{hid}/ready"));
    let r = post(&app, &ready, Some(&a), json!({ "via": "bundle", "last_seq": 3 })).await;
    assert_eq!(
        (r.body["error"].as_str(), r.body["expected"].as_i64()),
        (Some("not_synced"), Some(3)),
        "{}",
        r.body
    );
    let r = post(&app, &ready, Some(&a), json!({ "via": "bundle", "last_seq": 2 })).await;
    assert_eq!(r.body["error"], "no_bundle", "{}", r.body);
    assert_eq!(put(&app, &bundle, &a, BUNDLE).await.status, StatusCode::NO_CONTENT);
    let meta = json!({ "repo": "https://example.com/r.git", "agent": "default", "files": 3, "bytes": 120 });
    let r = post(
        &app,
        &ready,
        Some(&a),
        json!({ "via": "bundle", "last_seq": 2, "meta": meta }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["state"], "ready");
    // Ready, the lease is still the source's: it renews as before.
    assert_eq!(lease(&app, &a, SID, Some(1), false).await.body["epoch"], 1);

    // The target claims: Cloud moves the lease to (target, e+1).
    let todo = get(&app, &at("/node/handoffs"), &b).await;
    assert_eq!(todo.body["handoffs"][0]["meta"]["files"], 3, "{}", todo.body);
    let claim = at(&format!("/node/handoffs/{hid}/claim"));
    assert_eq!(
        post(&app, &claim, Some(&a), json!({})).await.status,
        StatusCode::CONFLICT,
        "the source cannot claim"
    );
    let r = post(&app, &claim, Some(&b), json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(
        (r.body["epoch"].as_i64(), r.body["next_seq"].as_i64()),
        (Some(2), Some(3))
    );
    let kept = get(&app, &at("/sessions/kept"), &web).await;
    assert_eq!(kept.body["sessions"][0]["machine_id"], json!(mb), "{}", kept.body);
    assert_eq!(kept.body["sessions"][0]["epoch"], 2);
    // The source's renewal is told to wait, not to fork.
    let r = lease(&app, &a, SID, Some(1), false).await;
    assert_eq!(r.body["error"], "handing_off", "{}", r.body);
    // The target reads the bundle (opened: the same bytes) and the log.
    let got = call(&app, Method::GET, &bundle, Some(&b), None).await;
    assert_eq!(got.bytes, BUNDLE);
    assert_eq!(
        call(&app, Method::GET, &bundle, Some(&a), None).await.status,
        StatusCode::CONFLICT
    );
    let log = at(&format!("/node/sessions/{SID}/log"));
    let read = get(&app, &log, &b).await;
    assert_eq!(read.body["entries"].as_array().map(Vec::len), Some(2), "{}", read.body);
    assert_eq!(get(&app, &log, &a).await.status, StatusCode::FORBIDDEN);
    // Progress, then done: the job says where it ended, the source stops.
    let r = post(
        &app,
        &at(&format!("/node/handoffs/{hid}/progress")),
        Some(&b),
        json!({ "step": "checking out" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = post(&app, &at(&format!("/node/handoffs/{hid}/done")), Some(&b), json!({})).await;
    assert_eq!(r.body["state"], "done", "{}", r.body);
    let r = lease(&app, &a, SID, Some(1), false).await;
    assert_eq!(
        (r.body["error"].as_str(), r.body["epoch"].as_i64()),
        (Some("handed_off"), Some(2)),
        "{}",
        r.body
    );
    assert_eq!(r.body["machine_id"], json!(mb));
    // The target writes on at epoch 2, after the source's entries.
    assert_eq!(lease(&app, &b, SID, Some(2), false).await.body["epoch"], 2);
    let r = push(&app, &b, SID, 2, false, vec![entry(3, "handoff")]).await;
    assert_eq!(r.body["next_seq"], 4, "{}", r.body);
    let latest = get(&app, &ask, &web).await;
    assert_eq!(latest.body["state"], "done");
    assert_eq!(latest.body["source"]["name"], "pc");
    assert_eq!(latest.body["step"], "attached on vps");
}

#[tokio::test]
async fn a_claim_that_never_finishes_rolls_the_lease_back_to_the_source() {
    let app = TestApp::new();
    let (_web, a, ma, b, _mb) = two_machines(&app).await;
    // Asked by a client on the source itself (`session.handoff`): it agrees.
    let r = post(
        &app,
        &at(&format!("/node/sessions/{SID}/handoff")),
        Some(&a),
        json!({ "to": "vps", "by": "orrery" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.body);
    assert_eq!(r.body["requested_by"], "orrery");
    let hid = r.body["id"].as_str().unwrap().to_owned();
    // A machine that does not hold the session does not move it.
    let r = post(
        &app,
        &at(&format!("/node/sessions/{SID}/handoff")),
        Some(&b),
        json!({ "to": "pc" }),
    )
    .await;
    assert_eq!(r.body["error"], "not_holder", "{}", r.body);
    hand_over(&app, &a, &hid).await;
    let r = post(&app, &at(&format!("/node/handoffs/{hid}/claim")), Some(&b), json!({})).await;
    assert_eq!(r.body["epoch"], 2, "{}", r.body);

    // The target dies mid-claim. Past the deadline the job fails and the
    // lease is the source's again, at a fresh epoch.
    app.state
        .clock
        .advance(orrery_cloud::routes::handoffs::CLAIM_TTL + 1);
    let j = get(&app, &at(&format!("/node/handoffs/{hid}")), &a).await;
    assert_eq!(
        (j.body["state"].as_str(), j.body["code"].as_str()),
        (Some("failed"), Some("timed_out")),
        "{}",
        j.body
    );
    assert!(
        j.body["error"].as_str().unwrap().contains("went back to pc"),
        "{}",
        j.body
    );
    let r = lease(&app, &a, SID, Some(1), false).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["machine_id"], json!(ma));
    let e = r.body["epoch"].as_i64().unwrap();
    assert!(e > 2, "fenced past the target's epoch: {}", r.body);
    // The source carries on from where Cloud's log is.
    assert_eq!(
        push(&app, &a, SID, e, false, vec![entry(3, "after")]).await.body["next_seq"],
        4
    );
    // The target's late writes are fenced.
    assert_eq!(
        push(&app, &b, SID, 2, false, vec![entry(4, "late")]).await.body["error"],
        "stale_epoch"
    );
    let r = post(&app, &at(&format!("/node/handoffs/{hid}/done")), Some(&b), json!({})).await;
    assert_eq!(r.body["error"], "handoff_state", "{}", r.body);
}

#[tokio::test]
async fn the_target_failing_a_claim_rolls_back_and_a_refusal_keeps_the_lease() {
    let app = TestApp::new();
    let (web, a, _ma, b, _mb) = two_machines(&app).await;
    let ask = at(&format!("/sessions/{SID}/handoff"));
    let r = post(&app, &ask, Some(&web), json!({ "to": "vps" })).await;
    let hid = r.body["id"].as_str().unwrap().to_owned();
    // The source refuses: a secret it will not move. The files reach the asker.
    let r = post(
        &app,
        &at(&format!("/node/handoffs/{hid}/refuse")),
        Some(&a),
        json!({ "code": "secret_file", "message": ".env.local looks like a secret",
                "detail": { "files": [".env.local"] } }),
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let latest = get(&app, &ask, &web).await;
    assert_eq!(latest.body["code"], "secret_file");
    assert_eq!(latest.body["detail"]["files"][0], ".env.local");
    assert_eq!(
        lease(&app, &a, SID, Some(1), false).await.body["epoch"],
        1,
        "the lease never moved"
    );

    // Asked again; the target fails its claim (its tree changed): rolled back.
    let r = post(&app, &ask, Some(&web), json!({ "to": "vps", "untracked": "skip" })).await;
    assert_eq!(r.body["untracked"], "skip", "{}", r.body);
    let hid = r.body["id"].as_str().unwrap().to_owned();
    hand_over(&app, &a, &hid).await;
    post(&app, &at(&format!("/node/handoffs/{hid}/claim")), Some(&b), json!({})).await;
    let r = post(
        &app,
        &at(&format!("/node/handoffs/{hid}/fail")),
        Some(&b),
        json!({ "code": "tree_changed", "message": "the workspace changed since the session left",
                "detail": { "files": ["src/a.rs"] } }),
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let kept = get(&app, &at("/sessions/kept"), &web).await;
    assert_eq!(kept.body["sessions"][0]["machine_name"], "pc", "{}", kept.body);
    assert_eq!(kept.body["sessions"][0]["epoch"], 3);
}

#[tokio::test]
async fn an_offline_source_is_taken_over_only_after_its_lease_ran_out() {
    let app = TestApp::new();
    let (web, _a, _ma, b, _mb) = two_machines(&app).await;
    // The source stops: its heartbeat goes stale and its lease (60 s) runs out.
    app.state.clock.advance(91);
    beat(&app, &b).await;
    let r = post(&app, &at(&format!("/sessions/{SID}/handoff")), Some(&web), json!({ "to": "vps" })).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.body);
    assert_eq!(
        (r.body["state"].as_str(), r.body["via"].as_str()),
        (Some("ready"), Some("none"))
    );
    let hid = r.body["id"].as_str().unwrap().to_owned();
    let r = post(&app, &at(&format!("/node/handoffs/{hid}/claim")), Some(&b), json!({})).await;
    assert_eq!(r.body["epoch"], 2, "{}", r.body);
    let r = post(&app, &at(&format!("/node/handoffs/{hid}/done")), Some(&b), json!({})).await;
    assert_eq!(r.body["state"], "done");
}

#[tokio::test]
async fn an_offline_source_holding_its_lease_is_not_taken_over() {
    let app = TestApp::new();
    let web = sign_in(&app, "a@example.com").await;
    let (a, _) = node(&app, &web, "pc").await;
    let _ = node(&app, &web, "vps").await;
    // Leased for 600 s, never a heartbeat: offline, and still holding it.
    let r = post(
        &app,
        &at(&format!("/node/sessions/{SID}/lease")),
        Some(&a),
        json!({ "epoch": null, "ttl_secs": 600 }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let r = post(&app, &at(&format!("/sessions/{SID}/handoff")), Some(&web), json!({ "to": "vps" })).await;
    assert_eq!(r.body["error"], "source_offline", "{}", r.body);
    assert!(
        r.body["message"].as_str().unwrap().contains("bring pc online"),
        "{}",
        r.body
    );
}

#[tokio::test]
async fn only_the_accounts_person_asks_and_never_to_the_same_machine() {
    let app = TestApp::new();
    let (web, a, _ma, _b, _mb) = two_machines(&app).await;
    let ask = at(&format!("/sessions/{SID}/handoff"));
    // A node token is not a person.
    let r = post(&app, &ask, Some(&a), json!({ "to": "vps" })).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    // Another account does not see the session.
    let other = sign_in(&app, "b@example.com").await;
    let _ = node(&app, &other, "theirs").await;
    let r = post(&app, &ask, Some(&other), json!({ "to": "theirs" })).await;
    assert_eq!(r.body["error"], "not_kept", "{}", r.body);
    // A client token asks too, and names itself.
    let (client, _) = pair(&app, &web, "client", "laptop").await;
    let r = post(&app, &ask, Some(&client), json!({ "to": "pc" })).await;
    assert_eq!(r.body["error"], "same_machine", "{}", r.body);
    let r = post(&app, &ask, Some(&client), json!({ "to": "nowhere" })).await;
    assert_eq!(r.body["error"], "no_machine");
    let r = post(&app, &ask, Some(&client), json!({ "to": "vps", "untracked": "maybe" })).await;
    assert_eq!(r.body["error"], "bad_untracked");
    let r = post(&app, &ask, Some(&client), json!({ "to": "vps", "client": "orrery" })).await;
    assert_eq!(r.body["requested_by"], "orrery", "{}", r.body);
    // The machines a node's `/handoff` picker lists.
    let m = get(&app, &at("/node/machines"), &a).await;
    let names: Vec<&str> = m.body["machines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["name"].as_str())
        .collect();
    assert_eq!(names, ["pc", "vps"], "{}", m.body);
    assert_eq!(m.body["machines"][0]["this"], true);
}

/// `PUT /node/sessions/:id/snapshot?meta=…` as `node`.
async fn put_snapshot(app: &TestApp, node: &str, bytes: &[u8], meta: &Value) -> Resp {
    let q: String = url_escape(&meta.to_string());
    put(app, &at(&format!("/node/sessions/{SID}/snapshot?meta={q}")), node, bytes).await
}

fn url_escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[tokio::test]
async fn a_hibernated_sessions_snapshot_is_kept_latest_only_for_the_accounts_machines() {
    let app = TestApp::new();
    let (web, a, _ma, b, _mb) = two_machines(&app).await;
    let meta = json!({ "snapshot": "c0ffee", "parent": "beef", "repo": "https://example.com/r.git" });
    let uri = at(&format!("/node/sessions/{SID}/snapshot"));
    // Only a bundle, naming its commit, from the lease holder.
    assert_eq!(put_snapshot(&app, &a, b"not one", &meta).await.status, StatusCode::BAD_REQUEST);
    let r = put_snapshot(&app, &a, BUNDLE, &json!({})).await;
    assert_eq!(r.body["error"], "bad_meta", "{}", r.body);
    let r = put_snapshot(&app, &b, BUNDLE, &meta).await;
    assert_eq!(r.body["error"], "not_holder", "{}", r.body);
    assert_eq!(get(&app, &uri, &b).await.status, StatusCode::NOT_FOUND);
    assert_eq!(put_snapshot(&app, &a, BUNDLE, &meta).await.status, StatusCode::NO_CONTENT);
    // The latest replaces the one before; any machine of the account reads it.
    let newer = [BUNDLE, b"more"].concat();
    assert_eq!(put_snapshot(&app, &a, &newer, &meta).await.status, StatusCode::NO_CONTENT);
    let got = call(&app, Method::GET, &uri, Some(&b), None).await;
    assert_eq!((got.status, got.bytes), (StatusCode::OK, newer));
    // Another account's machine does not.
    let other = sign_in(&app, "b@example.com").await;
    let (c, _) = node(&app, &other, "theirs").await;
    assert_eq!(get(&app, &uri, &c).await.status, StatusCode::NOT_FOUND);
    // Deleting the session deletes it (the retention sweep deletes the same way).
    let r = call(&app, Method::DELETE, &at(&format!("/sessions/{SID}")), Some(&web), None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(get(&app, &uri, &b).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_offline_source_with_a_kept_snapshot_is_taken_over_from_it() {
    let app = TestApp::new();
    let (web, a, _ma, b, _mb) = two_machines(&app).await;
    let meta = json!({ "snapshot": "c0ffee", "parent": "beef", "repo": "https://example.com/r.git", "agent": "default" });
    assert_eq!(put_snapshot(&app, &a, BUNDLE, &meta).await.status, StatusCode::NO_CONTENT);
    let taken = app.state.now();
    app.state.clock.advance(91);
    beat(&app, &b).await;
    let r = post(&app, &at(&format!("/sessions/{SID}/handoff")), Some(&web), json!({ "to": "vps" })).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.body);
    assert_eq!(
        (r.body["state"].as_str(), r.body["via"].as_str()),
        (Some("ready"), Some("snapshot")),
        "{}",
        r.body
    );
    assert!(r.body["step"].as_str().unwrap().contains("snapshot Cloud keeps"), "{}", r.body);
    assert_eq!(r.body["meta"]["snapshot"], "c0ffee");
    assert_eq!(r.body["meta"]["snapshot_at"], taken);
    let hid = r.body["id"].as_str().unwrap().to_owned();
    let r = post(&app, &at(&format!("/node/handoffs/{hid}/claim")), Some(&b), json!({})).await;
    assert_eq!((r.body["epoch"].as_i64(), r.body["via"].as_str()), (Some(2), Some("snapshot")), "{}", r.body);
    let got = call(&app, Method::GET, &at(&format!("/node/sessions/{SID}/snapshot")), Some(&b), None).await;
    assert_eq!(got.bytes, BUNDLE);
    let r = post(&app, &at(&format!("/node/handoffs/{hid}/done")), Some(&b), json!({})).await;
    assert_eq!(r.body["state"], "done");
}
