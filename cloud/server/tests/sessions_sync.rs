//! Sessions kept in Cloud (platform decision 0013, plan 12 step 2): the
//! lease's compare-and-swap, the strict-order push, forks, reads by a person
//! with the machine offline, deletion, retention and account isolation.
//! Run with `cargo test -p orrery-cloud --test sessions_sync`.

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

const SID: &str = "0199f000-aaaa-7bbb-8ccc-000000000001";

#[tokio::test]
async fn the_lease_is_a_compare_and_swap_on_clouds_clock() {
    let app = TestApp::new();
    let web = sign_in(&app, "a@example.com").await;
    let (a, ma) = node(&app, &web, "pc").await;
    let (b, mb) = node(&app, &web, "vps").await;

    let r = lease(&app, &a, SID, None, false).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(
        (r.body["epoch"].as_i64(), r.body["next_seq"].as_i64()),
        (Some(1), Some(1))
    );
    assert_eq!(r.body["machine_id"], json!(ma));
    // Renewal keeps the epoch; a restart moves it.
    assert_eq!(lease(&app, &a, SID, Some(1), false).await.body["epoch"], 1);
    assert_eq!(lease(&app, &a, SID, Some(1), true).await.body["epoch"], 2);
    // Another machine waits for the TTL...
    let r = lease(&app, &b, SID, None, false).await;
    assert_eq!(
        (r.status, r.body["error"].as_str()),
        (StatusCode::CONFLICT, Some("lease_held"))
    );
    // ...then takes it with a new epoch.
    app.state.clock.advance(61);
    let r = lease(&app, &b, SID, None, false).await;
    assert_eq!(r.body["epoch"], 3, "{}", r.body);
    assert_eq!(r.body["machine_id"], json!(mb));
    // The old holder is fenced: its renewal is stale.
    let r = lease(&app, &a, SID, Some(2), false).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(
        (r.body["error"].as_str(), r.body["epoch"].as_i64()),
        (Some("stale_epoch"), Some(3))
    );
    // An expired lease nobody took is renewed at the same epoch.
    app.state.clock.advance(120);
    assert_eq!(lease(&app, &b, SID, Some(3), false).await.body["epoch"], 3);
    // TTL bounds.
    let r = post(
        &app,
        &format!("/api/v1/node/sessions/{SID}/lease"),
        Some(&b),
        json!({ "epoch": 3, "ttl_secs": 5 }),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    // A person's token is not a node's.
    let r = lease(&app, &web, SID, None, false).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn entries_land_in_order_replays_are_idempotent_and_gaps_say_expected() {
    let app = TestApp::new();
    let web = sign_in(&app, "a@example.com").await;
    let (a, _) = node(&app, &web, "pc").await;
    // No lease yet.
    let r = push(&app, &a, SID, 1, false, vec![entry(1, "one")]).await;
    assert_eq!(r.body["error"], "no_lease");
    lease(&app, &a, SID, None, false).await;

    let r = push(
        &app,
        &a,
        SID,
        1,
        false,
        vec![entry(1, "one"), entry(2, "two"), entry(3, "three")],
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(
        (r.body["stored"].as_i64(), r.body["next_seq"].as_i64()),
        (Some(3), Some(4))
    );
    // At-least-once: the same batch again stores nothing and is fine.
    let r = push(
        &app,
        &a,
        SID,
        1,
        false,
        vec![entry(2, "two"), entry(3, "three"), entry(4, "four")],
    )
    .await;
    assert_eq!(
        (r.body["stored"].as_i64(), r.body["next_seq"].as_i64()),
        (Some(1), Some(5))
    );
    // A gap names where to resend from.
    let r = push(&app, &a, SID, 1, false, vec![entry(7, "seven")]).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(
        (r.body["error"].as_str(), r.body["expected"].as_i64()),
        (Some("gap"), Some(5))
    );
    assert!(r.body["message"].as_str().unwrap().contains("expected=5"));
    // The same seq with other content is refused, and the batch is all or nothing.
    let r = push(
        &app,
        &a,
        SID,
        1,
        false,
        vec![entry(4, "FOUR"), entry(5, "five")],
    )
    .await;
    assert_eq!(r.body["error"], "hash_mismatch");
    // A hash that is not the body's is a bad request.
    let mut bad = entry(5, "five");
    bad["hash"] = json!("00");
    assert_eq!(
        push(&app, &a, SID, 1, false, vec![bad]).await.status,
        StatusCode::BAD_REQUEST
    );
    // A batch must itself be contiguous.
    assert_eq!(
        push(&app, &a, SID, 1, false, vec![entry(5, "x"), entry(7, "y")])
            .await
            .status,
        StatusCode::BAD_REQUEST
    );

    // A restart moves the epoch; the log goes on from the same seq.
    assert_eq!(
        lease(&app, &a, SID, Some(1), true).await.body["next_seq"],
        5
    );
    let r = push(&app, &a, SID, 1, false, vec![entry(5, "five")]).await;
    assert_eq!(r.body["error"], "stale_epoch", "the old epoch is fenced");
    let r = push(&app, &a, SID, 2, false, vec![entry(5, "five")]).await;
    assert_eq!(r.body["stored"], 1, "{}", r.body);

    let log = get(&app, &format!("/api/v1/sessions/{SID}/log"), &web).await;
    assert_eq!(log.status, StatusCode::OK, "{}", log.body);
    let seqs: Vec<(i64, i64)> = log.body["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["epoch"].as_i64().unwrap(), e["seq"].as_i64().unwrap()))
        .collect();
    assert_eq!(seqs, vec![(1, 1), (1, 2), (1, 3), (1, 4), (2, 5)]);
    assert_eq!(log.body["entries"][3]["body"]["text"], "four");
    // The cursor: after (1,3), two at a time.
    let page = get(
        &app,
        &format!("/api/v1/sessions/{SID}/log?after=1,3&limit=1"),
        &web,
    )
    .await;
    assert_eq!(page.body["entries"][0]["seq"], 4);
    assert_eq!(page.body["next"], json!({ "epoch": 1, "seq": 4 }));
    let page = get(
        &app,
        &format!("/api/v1/sessions/{SID}/log?after=1,4&limit=5"),
        &web,
    )
    .await;
    assert_eq!(page.body["entries"][0]["seq"], 5);
    assert_eq!(page.body["next"], Value::Null);

    // At rest it is ciphertext.
    let raw: Vec<Vec<u8>> = app
        .state
        .db
        .call(|c| {
            let mut st = c.prepare("SELECT ciphertext FROM session_entries")?;
            let rows = st.query_map([], |r| r.get(0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
        .unwrap();
    assert!(
        raw.iter()
            .all(|ct| !String::from_utf8_lossy(ct).contains("four"))
    );
}

#[tokio::test]
async fn split_brain_keeps_the_losers_writes_as_a_fork() {
    let app = TestApp::new();
    let web = sign_in(&app, "a@example.com").await;
    let (a, ma) = node(&app, &web, "laptop").await;
    let (b, _) = node(&app, &web, "vps").await;
    lease(&app, &a, SID, None, false).await;
    push(
        &app,
        &a,
        SID,
        1,
        false,
        vec![entry(1, "one"), entry(2, "two")],
    )
    .await;
    // A goes offline past its TTL; B takes the session and writes on.
    app.state.clock.advance(61);
    assert_eq!(lease(&app, &b, SID, None, false).await.body["epoch"], 2);
    push(&app, &b, SID, 2, false, vec![entry(3, "b three")]).await;
    // A comes back with work it wrote offline: refused, then kept as a fork.
    let r = push(
        &app,
        &a,
        SID,
        1,
        false,
        vec![entry(3, "a three"), entry(4, "a four")],
    )
    .await;
    assert_eq!(r.body["error"], "stale_epoch");
    let r = push(
        &app,
        &a,
        SID,
        1,
        true,
        vec![entry(3, "a three"), entry(4, "a four")],
    )
    .await;
    assert_eq!(
        (r.status, r.body["stored"].as_i64()),
        (StatusCode::OK, Some(2)),
        "{}",
        r.body
    );
    // Resent: idempotent; a gap inside the fork says expected too.
    assert_eq!(
        push(&app, &a, SID, 1, true, vec![entry(4, "a four")])
            .await
            .body["stored"],
        0
    );
    assert_eq!(
        push(&app, &a, SID, 1, true, vec![entry(9, "x")]).await.body["expected"],
        5
    );

    let kept = get(&app, "/api/v1/sessions/kept", &web).await;
    let s = &kept.body["sessions"][0];
    assert_eq!(s["entries"], 3);
    assert_eq!(s["forks"][0]["label"], "unsynced work from laptop");
    assert_eq!(
        (
            s["forks"][0]["entries"].as_i64(),
            s["forks"][0]["from_seq"].as_i64()
        ),
        (Some(2), Some(3))
    );
    // The log is B's; the fork is read on its own, never merged.
    let log = get(&app, &format!("/api/v1/sessions/{SID}/log"), &web).await;
    assert_eq!(log.body["entries"][2]["body"]["text"], "b three");
    let fork = s["forks"][0]["fork"].as_str().unwrap();
    assert_eq!(fork, format!("{ma},1"));
    let f = get(
        &app,
        &format!("/api/v1/sessions/{SID}/log?fork={fork}"),
        &web,
    )
    .await;
    let texts: Vec<&str> = f.body["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["body"]["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["a three", "a four"]);
}

#[tokio::test]
async fn node_killed_its_session_is_read_from_the_web_and_a_client() {
    let app = TestApp::new();
    let web = sign_in(&app, "a@example.com").await;
    let (a, ma) = node(&app, &web, "pc").await;
    let (client, _) = pair(&app, &web, "client", "phone").await;
    let hb = post(
        &app,
        "/api/v1/node/heartbeat",
        Some(&a),
        // Its last word: two entries still only on it (the outbox backlog).
        json!({ "sessions": [{ "id": SID, "state": "running", "unsynced": 2 }] }),
    )
    .await;
    assert_eq!(hb.status, StatusCode::OK, "{}", hb.body);
    let heard = app.state.clock.now();
    lease(&app, &a, SID, None, false).await;
    push(
        &app,
        &a,
        SID,
        1,
        false,
        (1..=3).map(|i| entry(i, &format!("turn {i}"))).collect(),
    )
    .await;
    // The node dies: no more heartbeats, the lease runs out.
    app.state.clock.advance(600);
    for token in [&web, &client] {
        let kept = get(&app, "/api/v1/sessions/kept", token).await;
        assert_eq!(kept.status, StatusCode::OK, "{}", kept.body);
        let s = &kept.body["sessions"][0];
        assert_eq!(
            (s["id"].as_str(), s["machine_id"].as_str()),
            (Some(SID), Some(ma.as_str()))
        );
        assert_eq!(
            (s["presence"].as_str(), s["lease"].as_str()),
            (Some("offline"), Some("expired"))
        );
        assert_eq!(
            (s["title"].as_str(), s["entries"].as_i64()),
            (Some("fix the build"), Some(3))
        );
        assert_eq!(s["last"], json!({ "epoch": 1, "seq": 3 }));
        // "Node offline since … · 2 not synced".
        assert_eq!(s["offline_since"], json!(heard));
        assert_eq!(s["unsynced"], 2);
        let log = get(
            &app,
            &format!("/api/v1/sessions/{SID}/log?after=1,1"),
            token,
        )
        .await;
        let texts: Vec<&str> = log.body["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["body"]["text"].as_str().unwrap())
            .collect();
        assert_eq!(texts, ["turn 2", "turn 3"]);
    }
}

#[tokio::test]
async fn accounts_never_see_each_others_sessions() {
    let app = TestApp::new();
    let web1 = sign_in(&app, "one@example.com").await;
    let web2 = sign_in(&app, "two@example.com").await;
    let (n1, _) = node(&app, &web1, "pc").await;
    let (n2, _) = node(&app, &web2, "pc").await;
    lease(&app, &n1, SID, None, false).await;
    push(&app, &n1, SID, 1, false, vec![entry(1, "secret plan")]).await;
    // The other account's node gets its own session under the same id, not this one.
    let r = lease(&app, &n2, SID, None, false).await;
    assert_eq!(
        (r.body["epoch"].as_i64(), r.body["next_seq"].as_i64()),
        (Some(1), Some(1))
    );
    assert_eq!(
        get(&app, &format!("/api/v1/sessions/{SID}/log"), &web2)
            .await
            .body["entries"],
        json!([])
    );
    assert_eq!(
        get(&app, "/api/v1/sessions/kept", &web2).await.body["sessions"][0]["entries"],
        0
    );
    assert_eq!(
        get(&app, &format!("/api/v1/sessions/{SID}/log"), &web1)
            .await
            .body["entries"][0]["body"]["text"],
        "secret plan"
    );
    // Deleting it in one account leaves the other's.
    let d = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/sessions/{SID}"),
        Some(&web2),
        None,
    )
    .await;
    assert_eq!(d.status, StatusCode::NO_CONTENT);
    assert_eq!(
        get(&app, &format!("/api/v1/sessions/{SID}/log"), &web1)
            .await
            .status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn blobs_go_first_and_come_back() {
    let app = TestApp::new();
    let web = sign_in(&app, "a@example.com").await;
    let (a, _) = node(&app, &web, "pc").await;
    lease(&app, &a, SID, None, false).await;
    let bytes = b"a very large tool output".to_vec();
    let hash: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let mut e = entry(1, "tool result");
    e["blobs"] = json!([hash]);
    let r = push(&app, &a, SID, 1, false, vec![e.clone()]).await;
    assert_eq!(r.body["error"], "missing_blob");
    let wrong = call(
        &app,
        Method::PUT,
        &format!("/api/v1/node/sessions/{SID}/blobs/{}", "0".repeat(64)),
        Some(&a),
        Some(Body::from(bytes.clone())),
    )
    .await;
    assert_eq!(wrong.status, StatusCode::BAD_REQUEST);
    let put = call(
        &app,
        Method::PUT,
        &format!("/api/v1/node/sessions/{SID}/blobs/{hash}"),
        Some(&a),
        Some(Body::from(bytes.clone())),
    )
    .await;
    assert_eq!(put.status, StatusCode::NO_CONTENT);
    assert_eq!(
        push(&app, &a, SID, 1, false, vec![e]).await.body["stored"],
        1
    );
    let back = get(&app, &format!("/api/v1/sessions/{SID}/blobs/{hash}"), &web).await;
    assert_eq!((back.status, back.bytes), (StatusCode::OK, bytes));
}

/// G33: a row too big for a push is kept whole as a blob its shortened
/// entry names (`whole_blob`): a person's read gets the short row, the
/// node's read (to take the session over) gets the whole one back.
#[tokio::test]
async fn a_row_too_big_for_a_push_comes_back_whole_to_the_node() {
    let app = TestApp::new();
    let web = sign_in(&app, "a@example.com").await;
    let (a, _) = node(&app, &web, "pc").await;
    lease(&app, &a, SID, None, false).await;
    let whole = json!({ "text": "x".repeat(5000) }).to_string();
    let hash: String = Sha256::digest(whole.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let put = call(
        &app,
        Method::PUT,
        &format!("/api/v1/node/sessions/{SID}/blobs/{hash}"),
        Some(&a),
        Some(Body::from(whole.clone())),
    )
    .await;
    assert_eq!(put.status, StatusCode::NO_CONTENT);
    let short = json!({ "text": "[5000 bytes not synced]", "whole_blob": hash }).to_string();
    let short_hash: String = Sha256::digest(short.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let e = json!({ "seq": 1, "kind": "entry", "key": "entry:1", "hash": short_hash,
                    "body": short, "blobs": [hash] });
    assert_eq!(push(&app, &a, SID, 1, false, vec![e]).await.body["stored"], 1);

    let person = get(&app, &format!("/api/v1/sessions/{SID}/log"), &web).await;
    assert_eq!(person.body["entries"][0]["body"]["text"], "[5000 bytes not synced]");
    let node_read = get(&app, &format!("/api/v1/node/sessions/{SID}/log"), &a).await;
    assert_eq!(node_read.status, StatusCode::OK, "{:?}", node_read.body);
    assert_eq!(
        node_read.body["entries"][0]["body"]["text"].as_str().map(str::len),
        Some(5000),
        "the whole row, from its blob"
    );
}

#[tokio::test]
async fn deletion_tombstones_retention_sweeps_and_closing_destroys_the_key() {
    let app = TestApp::new();
    let web = sign_in(&app, "a@example.com").await;
    let (a, _) = node(&app, &web, "pc").await;
    lease(&app, &a, SID, None, false).await;
    push(&app, &a, SID, 1, false, vec![entry(1, "one")]).await;
    let d = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/sessions/{SID}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(d.status, StatusCode::NO_CONTENT);
    assert_eq!(
        get(&app, &format!("/api/v1/sessions/{SID}/log"), &web)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    // The node is told to stop, not given a fresh session.
    let r = lease(&app, &a, SID, Some(1), false).await;
    assert_eq!(
        (r.status, r.body["error"].as_str()),
        (StatusCode::GONE, Some("session_deleted"))
    );
    assert_eq!(
        push(&app, &a, SID, 1, false, vec![entry(2, "two")])
            .await
            .status,
        StatusCode::GONE
    );

    // Retention: `cloud.retention.days = 7` in the account's user layer.
    let other = "0199f000-aaaa-7bbb-8ccc-000000000002";
    lease(&app, &a, other, None, false).await;
    let acct: String = app
        .state
        .db
        .call(|c| Ok(c.query_row("SELECT account_id FROM synced_sessions", [], |r| r.get(0))?))
        .await
        .unwrap();
    let now = app.state.now();
    app.state.db.call(move |c| {
        c.execute("INSERT INTO config_keys (account_id, layer, key, value, updated_at) VALUES (?1, 'user', 'cloud.retention.days', '7', ?2)", rusqlite::params![acct, now])?;
        Ok(())
    }).await.unwrap();
    let swept = |at: i64| {
        let db = app.state.db.clone();
        async move {
            db.call(move |c| Ok(orrery_cloud::routes::sessions::sweep(c, at)?))
                .await
                .unwrap()
        }
    };
    assert_eq!(swept(now + 6 * 86400).await, 0);
    assert_eq!(swept(now + 8 * 86400).await, 1);
    assert_eq!(
        get(&app, "/api/v1/sessions/kept", &web).await.body["sessions"],
        json!([])
    );

    // Closing the account destroys its session key with the rest.
    let third = "0199f000-aaaa-7bbb-8ccc-000000000003";
    lease(&app, &a, third, None, false).await;
    push(&app, &a, third, 1, false, vec![entry(1, "one")]).await;
    let keys = |db: orrery_cloud::db::Db| async move {
        db.call(|c| {
            Ok(c.query_row("SELECT COUNT(*) FROM session_keys", [], |r| {
                r.get::<_, i64>(0)
            })?)
        })
        .await
        .unwrap()
    };
    assert_eq!(keys(app.state.db.clone()).await, 1);
    let r = call(
        &app,
        Method::DELETE,
        "/api/v1/account",
        Some(&web),
        Some(Body::from(
            json!({ "confirm": "a@example.com" }).to_string(),
        )),
    )
    .await;
    assert!(r.status.is_success(), "{} {}", r.status, r.body);
    assert_eq!(keys(app.state.db.clone()).await, 0);
    let rows: i64 = app
        .state
        .db
        .call(|c| Ok(c.query_row("SELECT COUNT(*) FROM session_entries", [], |r| r.get(0))?))
        .await
        .unwrap();
    assert_eq!(rows, 0);
}
