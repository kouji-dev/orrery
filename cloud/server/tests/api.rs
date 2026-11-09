//! End-to-end API tests against the router, every outside service mocked.
//! Run one area with `cargo test -p orrery-cloud --test api <filter>`.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use ed25519_dalek::{Signer, SigningKey};
use orrery_cloud::crypto::b64;
use orrery_cloud::integrations::GitHubUser;
use orrery_cloud::testing::TestApp;
use serde_json::{Value, json};
use std::sync::atomic::Ordering;
use tower::ServiceExt;

struct Resp {
    status: StatusCode,
    body: Value,
    text: String,
    headers: axum::http::HeaderMap,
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
        req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    let req = match body {
        Some(b) => req
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();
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

async fn get(app: &TestApp, uri: &str, token: Option<&str>) -> Resp {
    call(app, Method::GET, uri, token, None).await
}
async fn post(app: &TestApp, uri: &str, token: Option<&str>, body: Value) -> Resp {
    call(app, Method::POST, uri, token, Some(body)).await
}

fn session_from(resp: &Resp) -> String {
    let c = resp
        .headers
        .get(header::SET_COOKIE)
        .expect("set-cookie")
        .to_str()
        .unwrap();
    c.split(';')
        .next()
        .unwrap()
        .strip_prefix("orrery_session=")
        .unwrap()
        .to_string()
}

fn magic_token(app: &TestApp) -> String {
    let sent = app.mailer.sent.lock().unwrap();
    let body = &sent.last().expect("a mail").2;
    let at = body.find("token=").unwrap() + 6;
    body[at..].split_whitespace().next().unwrap().to_string()
}

/// The `orrery_signin=<nonce>` pair a magic-link start set (the browser binding).
fn signin_cookie(resp: &Resp) -> String {
    resp.headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|c| c.starts_with("orrery_signin="))
        .expect("an orrery_signin cookie")
        .split(';')
        .next()
        .unwrap()
        .to_string()
}

/// Sign in by magic link, in one browser; returns the web session token.
async fn sign_in(app: &TestApp, email: &str) -> String {
    let r = post(
        app,
        "/api/v1/auth/magic/start",
        None,
        json!({ "email": email }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    let browser = signin_cookie(&r);
    let t = magic_token(app);
    let r = magic_open(app, &t, Some(&browser)).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.text);
    session_from(&r)
}

fn keypair() -> (SigningKey, String) {
    let sk = SigningKey::from_bytes(&orrery_cloud::crypto::random_bytes::<32>());
    let pk = b64(sk.verifying_key().as_bytes());
    (sk, pk)
}

/// Pair a node through the device-code flow; returns (node token, machine id, signing key).
async fn pair_node(app: &TestApp, web: &str, name: &str) -> (String, String, SigningKey) {
    let (sk, pk) = keypair();
    let s = post(
        app,
        "/api/v1/pair/start",
        None,
        json!({ "kind": "node", "name": name, "os": "Windows 11", "public_key": pk }),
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
        sk,
    )
}

async fn heartbeat(app: &TestApp, node: &str, sessions: Value) -> Resp {
    post(
        app,
        "/api/v1/node/heartbeat",
        Some(node),
        json!({ "sessions": sessions }),
    )
    .await
}

async fn pair_client(app: &TestApp, web: &str) -> String {
    let s = post(
        app,
        "/api/v1/pair/start",
        None,
        json!({ "kind": "client", "name": "phone" }),
    )
    .await;
    let code = s.body["user_code"].as_str().unwrap().to_string();
    post(
        app,
        "/api/v1/pair/approve",
        Some(web),
        json!({ "user_code": code }),
    )
    .await;
    let r = post(
        app,
        "/api/v1/pair/poll",
        None,
        json!({ "device_code": s.body["device_code"] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.body["access_token"].as_str().unwrap().into()
}

// ---------------------------------------------------------------- sign-in

#[tokio::test]
async fn magic_link_issue_and_consume_once() {
    let app = TestApp::new();
    let r = post(
        &app,
        "/api/v1/auth/magic/start",
        None,
        json!({ "email": "Ada@Example.com" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    assert_eq!(app.mailer.sent.lock().unwrap()[0].0, "ada@example.com");
    let browser = signin_cookie(&r);
    let t = magic_token(&app);

    let first = magic_open(&app, &t, Some(&browser)).await;
    assert_eq!(first.status, StatusCode::SEE_OTHER);
    let cookie = first.headers[header::SET_COOKIE].to_str().unwrap();
    assert!(
        cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"),
        "{cookie}"
    );
    let web = session_from(&first);

    let again = magic_open(&app, &t, Some(&browser)).await;
    assert_eq!(again.status, StatusCode::BAD_REQUEST);
    assert_eq!(again.body["error"], "link_used_or_expired");

    let me = get(&app, "/api/v1/me", Some(&web)).await;
    assert_eq!(me.body["account"]["email"], "ada@example.com");
    assert_eq!(me.body["scope"], "web");

    // Expired links fail too.
    post(
        &app,
        "/api/v1/auth/magic/start",
        None,
        json!({ "email": "ada@example.com" }),
    )
    .await;
    let t2 = magic_token(&app);
    app.state.clock.advance(16 * 60);
    let late = magic_open(&app, &t2, Some(&browser)).await;
    assert_eq!(late.status, StatusCode::BAD_REQUEST);

    let bad = post(
        &app,
        "/api/v1/auth/magic/start",
        None,
        json!({ "email": "nope" }),
    )
    .await;
    assert_eq!(bad.body["error"], "bad_email");
}

/// M3: a magic link signs in only the browser that asked for it. Opened in
/// another browser (no `orrery_signin` cookie, or another one) it lands on
/// `/sign-in?error=link_other_browser`, creates no account and stays usable
/// where it was asked for. The start answer keeps its shape.
#[tokio::test]
async fn magic_link_is_bound_to_the_browser_that_asked() {
    let app = TestApp::new();
    let accounts = |app: &TestApp| {
        let db = app.state.db.clone();
        async move {
            db.call(|c| {
                Ok(c.query_row("SELECT COUNT(*) FROM accounts", [], |r| r.get::<_, i64>(0))?)
            })
            .await
            .unwrap()
        }
    };
    let start = post(
        &app,
        "/api/v1/auth/magic/start",
        None,
        json!({ "email": "ada@example.com" }),
    )
    .await;
    assert_eq!(start.status, StatusCode::ACCEPTED);
    assert_eq!(start.body, json!({ "sent": true, "expires_in": 900 }));
    let set = set_cookies(&start)
        .into_iter()
        .find(|c| c.starts_with("orrery_signin="))
        .unwrap();
    for attr in [
        "HttpOnly",
        "SameSite=Lax",
        "Path=/api/v1/auth/magic",
        "Max-Age=900",
    ] {
        assert!(set.contains(attr), "{set}");
    }
    let mine = signin_cookie(&start);
    let t = magic_token(&app);

    // Another browser: none of its own, or one from its own sign-in.
    let other_start = post(
        &app,
        "/api/v1/auth/magic/start",
        None,
        json!({ "email": "eve@example.com" }),
    )
    .await;
    let theirs = signin_cookie(&other_start);
    assert_ne!(theirs, mine);
    for cookie in [
        None,
        Some(theirs.as_str()),
        Some("orrery_signin=osn_forged"),
    ] {
        let r = magic_open(&app, &t, cookie).await;
        assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.text);
        assert_eq!(
            location(&r),
            "http://cloud.test/sign-in?error=link_other_browser"
        );
        assert!(
            set_cookies(&r)
                .iter()
                .all(|c| !c.starts_with("orrery_session=")),
            "{:?}",
            set_cookies(&r)
        );
    }
    assert_eq!(
        accounts(&app).await,
        0,
        "no account is created by a refused link"
    );

    // A second link asked for in the same browser keeps its nonce: both work there.
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/auth/magic/start")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::COOKIE, &mine);
    let r2 = app
        .router()
        .oneshot(
            req.body(Body::from(
                json!({ "email": "ada@example.com" }).to_string(),
            ))
            .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r2.status(), StatusCode::ACCEPTED);
    let kept = r2
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|c| c.starts_with("orrery_signin="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    assert_eq!(kept, mine);

    // The browser that asked: signed in, and the binding cookie is cleared.
    let ok = magic_open(&app, &t, Some(&mine)).await;
    assert_eq!(ok.status, StatusCode::SEE_OTHER, "{}", ok.text);
    assert_eq!(location(&ok), "http://cloud.test/");
    let web = session_from(&ok);
    assert!(
        set_cookies(&ok)
            .iter()
            .any(|c| c.starts_with("orrery_signin=;") && c.contains("Max-Age=0"))
    );
    let me = get(&app, "/api/v1/me", Some(&web)).await;
    assert_eq!(me.body["account"]["email"], "ada@example.com");
    assert_eq!(accounts(&app).await, 1);
    // Used once: the other browser now gets the ordinary answer.
    let r = magic_open(&app, &t, None).await;
    assert_eq!(r.body["error"], "link_used_or_expired");
}

/// I2: opening the link spends nothing (a mail scanner's fetch is harmless);
/// the page names the account and its button POSTs the token. A POST from
/// another browser is refused like a GET; a signed-in browser needs no CSRF
/// header for it.
#[tokio::test]
async fn magic_link_get_shows_a_page_and_only_the_post_signs_in() {
    let app = TestApp::new();
    let web = sign_in(&app, "old@example.com").await;
    let start = post(
        &app,
        "/api/v1/auth/magic/start",
        None,
        json!({ "email": "ada@example.com" }),
    )
    .await;
    assert_eq!(start.status, StatusCode::ACCEPTED);
    assert_eq!(start.body, json!({ "sent": true, "expires_in": 900 }));
    let mine = signin_cookie(&start);
    let t = magic_token(&app);
    let uri = format!("/api/v1/auth/magic/verify?token={t}");
    for _ in 0..2 {
        let page = get_with_cookie(&app, &uri, Some(&mine)).await;
        assert_eq!(page.status, StatusCode::OK, "{}", page.text);
        assert!(
            page.headers[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/html")
        );
        assert_eq!(page.headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(page.headers[header::REFERRER_POLICY], "no-referrer");
        assert!(
            page.text.contains("<b>ada@example.com</b>"),
            "{}",
            page.text
        );
        assert!(page.text.contains(&format!(r#"name="token" value="{t}""#)));
        assert!(set_cookies(&page).is_empty(), "a GET sets nothing");
    }
    // Another browser's POST: refused, the link stays live.
    let r = post_form(&app, &t, None).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.text);
    assert_eq!(
        location(&r),
        "http://cloud.test/sign-in?error=link_other_browser"
    );
    // A browser already signed in (session cookie, no X-CSRF-Token) may post it.
    let both = format!("{mine}; orrery_session={web}");
    let ok = post_form(&app, &t, Some(&both)).await;
    assert_eq!(ok.status, StatusCode::SEE_OTHER, "{}", ok.text);
    let me = get(&app, "/api/v1/me", Some(&session_from(&ok))).await;
    assert_eq!(me.body["account"]["email"], "ada@example.com");
    let r = get_with_cookie(&app, &uri, Some(&mine)).await;
    assert_eq!(r.body["error"], "link_used_or_expired");
}

/// M2: signing out of the web app revokes its relay tokens with it: the live
/// tickets and the account-wide client tokens the web chat used to keep.
/// Other paired devices stay signed in.
#[tokio::test]
async fn logout_revokes_the_web_apps_relay_tokens() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    let (_, machine_id, _) = pair_node(&app, &web, "studio-pc").await;
    let phone = pair_client(&app, &web).await;
    // A legacy web chat token, minted as the old web app did.
    let s = post(
        &app,
        "/api/v1/pair/start",
        None,
        json!({ "kind": "client", "name": "Web chat · Chrome" }),
    )
    .await;
    post(
        &app,
        "/api/v1/pair/approve",
        Some(&web),
        json!({ "user_code": s.body["user_code"] }),
    )
    .await;
    let legacy = post(
        &app,
        "/api/v1/pair/poll",
        None,
        json!({ "device_code": s.body["device_code"] }),
    )
    .await;
    let legacy = legacy.body["access_token"].as_str().unwrap().to_string();
    let t = post(
        &app,
        "/api/v1/relay/ticket",
        Some(&web),
        json!({ "machine_id": machine_id, "session_id": "s1" }),
    )
    .await;
    assert_eq!(t.status, StatusCode::OK, "{}", t.text);
    let ticket = t.body["ticket"].as_str().unwrap().to_string();
    let t = post(
        &app,
        "/api/v1/relay/ticket",
        Some(&web),
        json!({ "machine_id": machine_id, "session_id": "s1" }),
    )
    .await;
    let unspent = t.body["ticket"].as_str().unwrap().to_string();
    let verify = |tok: String| {
        let app = &app;
        async move {
            post(
                app,
                "/api/v1/relay/verify",
                Some("relay-secret"),
                json!({ "token": tok }),
            )
            .await
            .status
        }
    };
    assert_eq!(verify(ticket.clone()).await, StatusCode::OK);
    // A ticket is single use (security review L4): spent by that check.
    assert_eq!(verify(ticket).await, StatusCode::UNAUTHORIZED);
    assert_eq!(verify(legacy.clone()).await, StatusCode::OK);

    let out = post(&app, "/api/v1/auth/logout", Some(&web), json!({})).await;
    assert_eq!(out.status, StatusCode::NO_CONTENT, "{}", out.text);
    assert_eq!(
        get(&app, "/api/v1/me", Some(&web)).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(verify(unspent).await, StatusCode::UNAUTHORIZED);
    assert_eq!(verify(legacy).await, StatusCode::UNAUTHORIZED);
    assert_eq!(
        get(&app, "/api/v1/me", Some(&phone)).await.status,
        StatusCode::OK
    );
}

/// Open a magic link as a browser does: the link (`GET`), then, when it shows
/// the "Sign in" page, its button (`POST` form). Returns the last answer.
async fn magic_open(app: &TestApp, token: &str, cookie: Option<&str>) -> Resp {
    let page = get_with_cookie(
        app,
        &format!("/api/v1/auth/magic/verify?token={token}"),
        cookie,
    )
    .await;
    if page.status != StatusCode::OK {
        return page;
    }
    assert!(
        page.text
            .contains(r#"<form method="post" action="/api/v1/auth/magic/verify">"#),
        "{}",
        page.text
    );
    post_form(app, token, cookie).await
}

/// The "Sign in" button's `POST`, from a browser holding `cookie`.
async fn post_form(app: &TestApp, token: &str, cookie: Option<&str>) -> Resp {
    let mut req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/auth/magic/verify")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(c) = cookie {
        req = req.header(header::COOKIE, c);
    }
    send(app, req.body(Body::from(format!("token={token}"))).unwrap()).await
}

/// A GET carrying a `Cookie:` header, as the browser sends on the callback.
async fn get_with_cookie(app: &TestApp, uri: &str, cookie: Option<&str>) -> Resp {
    let mut req = Request::builder().method(Method::GET).uri(uri);
    if let Some(c) = cookie {
        req = req.header(header::COOKIE, c);
    }
    let resp = app
        .router()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&bytes).to_string();
    Resp {
        status,
        body: serde_json::from_str(&text).unwrap_or(Value::Null),
        text,
        headers,
    }
}

fn location(r: &Resp) -> String {
    r.headers[header::LOCATION].to_str().unwrap().to_string()
}

fn set_cookies(r: &Resp) -> Vec<String> {
    r.headers
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().to_string())
        .collect()
}

/// Start a GitHub sign-in: (state, the cookie the browser now holds).
async fn github_start(app: &TestApp) -> (String, String) {
    let start = get(app, "/api/v1/auth/github/start", None).await;
    assert_eq!(start.status, StatusCode::SEE_OTHER, "{}", start.text);
    let loc = location(&start);
    assert!(loc.starts_with("https://github.test/authorize?"), "{loc}");
    let state = loc
        .split("state=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .to_string();
    let cookie = set_cookies(&start)
        .into_iter()
        .find(|c| c.starts_with("orrery_oauth_state="))
        .expect("the state cookie");
    assert_eq!(
        cookie,
        format!(
            "orrery_oauth_state={state}; Path=/api/v1/auth/github; HttpOnly; SameSite=Lax; Max-Age=600"
        )
    );
    (state.clone(), format!("orrery_oauth_state={state}"))
}

fn refused(r: &Resp, code: &str) {
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.text);
    assert_eq!(
        location(r),
        format!("http://cloud.test/sign-in?error={code}")
    );
    let cookies = set_cookies(r);
    assert!(
        cookies
            .iter()
            .any(|c| c.starts_with("orrery_oauth_state=;") && c.contains("Max-Age=0")),
        "the state cookie is cleared: {cookies:?}"
    );
    assert!(
        !cookies.iter().any(|c| c.starts_with("orrery_session=")),
        "no session: {cookies:?}"
    );
}

#[tokio::test]
async fn github_oauth_with_mock_provider() {
    let app = TestApp::new();
    let ada = sign_in(&app, "ada@example.com").await;
    app.github.add(
        "good-code",
        GitHubUser {
            id: 42,
            login: "ada".into(),
            verified_email: Some("ada@example.com".into()),
            name: Some("Ada".into()),
        },
    );
    let (state, cookie) = github_start(&app).await;

    // A changed state, with the right cookie: refused; the real one stays usable.
    let bad = get_with_cookie(
        &app,
        "/api/v1/auth/github/callback?code=good-code&state=forged",
        Some(&cookie),
    )
    .await;
    refused(&bad, "bad_state");
    // The right state from another browser: no cookie, or another sign-in's.
    let uri = format!("/api/v1/auth/github/callback?code=good-code&state={state}");
    refused(&get_with_cookie(&app, &uri, None).await, "bad_state");
    let (_, other) = github_start(&app).await;
    refused(
        &get_with_cookie(&app, &uri, Some(&other)).await,
        "bad_state",
    );

    let cb = get_with_cookie(&app, &uri, Some(&cookie)).await;
    assert_eq!(cb.status, StatusCode::SEE_OTHER, "{}", cb.text);
    // Always CLOUD_BASE_URL's root: nothing in the request picks where it lands.
    assert_eq!(location(&cb), "http://cloud.test/");
    let web = session_from(&cb);
    let me = get(&app, "/api/v1/me", Some(&web)).await;
    let me_email = get(&app, "/api/v1/me", Some(&ada)).await;
    assert_eq!(
        me.body["account"]["id"], me_email.body["account"]["id"],
        "verified email links to the existing account"
    );
    assert_eq!(me.body["account"]["github_login"], "ada");

    // Single use.
    refused(
        &get_with_cookie(&app, &uri, Some(&cookie)).await,
        "bad_state",
    );

    // Denied at GitHub, and a code GitHub refuses.
    let (s2, c2) = github_start(&app).await;
    refused(
        &get_with_cookie(
            &app,
            &format!("/api/v1/auth/github/callback?error=access_denied&state={s2}"),
            Some(&c2),
        )
        .await,
        "github_denied",
    );
    let (s3, c3) = github_start(&app).await;
    refused(
        &get_with_cookie(
            &app,
            &format!("/api/v1/auth/github/callback?code=nope&state={s3}"),
            Some(&c3),
        )
        .await,
        "github_failed",
    );

    // A second sign-in finds the account by its GitHub id; `?next=` is not followed.
    let (s4, c4) = github_start(&app).await;
    let cb = get_with_cookie(
        &app,
        &format!("/api/v1/auth/github/callback?code=good-code&state={s4}&next=https://evil.test/"),
        Some(&c4),
    )
    .await;
    assert_eq!(location(&cb), "http://cloud.test/");
    let again = get(&app, "/api/v1/me", Some(&session_from(&cb))).await;
    assert_eq!(again.body["account"]["id"], me_email.body["account"]["id"]);
}

/// The real client against a stand-in GitHub: the exchange is server-side
/// with the secret, and only a verified primary email is taken.
#[tokio::test]
async fn github_web_client_takes_only_a_verified_primary_email() {
    use orrery_cloud::integrations::{GitHubOAuth, GitHubWeb};
    use wiremock::matchers::{body_string_contains, header as hdr, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let _ = rustls::crypto::ring::default_provider().install_default();
    let gh = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/login/oauth/access_token"))
        .and(body_string_contains("client_id=cid"))
        .and(body_string_contains("client_secret=csecret"))
        .and(body_string_contains("code=the-code"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "access_token": "gho_1", "token_type": "bearer" })),
        )
        .mount(&gh)
        .await;
    Mock::given(method("POST"))
        .and(path("/login/oauth/access_token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "error": "bad_verification_code",
            "error_description": "The code passed is incorrect or expired."
        })))
        .mount(&gh)
        .await;
    Mock::given(method("GET"))
        .and(path("/user"))
        .and(hdr("authorization", "Bearer gho_1"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "id": 7, "login": "octo", "name": "Octo" })),
        )
        .mount(&gh)
        .await;
    Mock::given(method("GET"))
        .and(path("/user/emails"))
        .and(hdr("authorization", "Bearer gho_1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            { "email": "Unverified@Example.com", "primary": true, "verified": false },
            { "email": "side@example.com", "primary": false, "verified": true },
        ])))
        .mount(&gh)
        .await;

    let client = GitHubWeb::with_bases(
        "cid".into(),
        "csecret".into(),
        format!("{}/", gh.uri()),
        gh.uri(),
        orrery_cloud::integrations::relay_http_client(None).unwrap(),
    );
    let url = client.authorize_url("st1", "http://cloud.test/api/v1/auth/github/callback");
    assert!(
        url.starts_with(&format!(
            "{}/login/oauth/authorize?client_id=cid&",
            gh.uri()
        )),
        "{url}"
    );
    assert!(url.contains("state=st1"), "{url}");

    let u = client
        .exchange("the-code", "http://cloud.test/cb")
        .await
        .unwrap();
    assert_eq!((u.id, u.login.as_str()), (7, "octo"));
    assert_eq!(
        u.verified_email, None,
        "an unverified primary or a verified secondary is not taken"
    );

    let err = client
        .exchange("wrong", "http://cloud.test/cb")
        .await
        .unwrap_err();
    assert!(err.contains("incorrect or expired"), "{err}");
}

// ---------------------------------------------------------------- pairing

#[tokio::test]
async fn pairing_flow_node_and_client() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    let (sk, pk) = keypair();

    let s = post(
        &app,
        "/api/v1/pair/start",
        None,
        json!({ "kind": "node", "name": "studio-pc", "os": "Windows 11", "public_key": pk }),
    )
    .await;
    assert_eq!(s.status, StatusCode::CREATED);
    let code = s.body["user_code"].as_str().unwrap().to_string();
    let device = s.body["device_code"].as_str().unwrap().to_string();
    assert_eq!(s.body["interval"], 5);

    let p = post(
        &app,
        "/api/v1/pair/poll",
        None,
        json!({ "device_code": device }),
    )
    .await;
    assert_eq!(p.body["error"], "authorization_pending");
    let p = post(
        &app,
        "/api/v1/pair/poll",
        None,
        json!({ "device_code": device }),
    )
    .await;
    assert_eq!(p.body["error"], "slow_down");

    // What the web shows before approving; the code is accepted without the dash, any case.
    let shown = get(
        &app,
        &format!("/api/v1/pair/code/{}", code.replace('-', "").to_lowercase()),
        Some(&web),
    )
    .await;
    assert_eq!(shown.body["name"], "studio-pc");
    assert_eq!(shown.body["kind"], "node");
    // When the request started (security review I1).
    assert_eq!(shown.body["started_at"], app.state.now());
    // `os` is bounded (security review I8).
    let r = post(
        &app,
        "/api/v1/pair/start",
        None,
        json!({ "kind": "client", "name": "x", "os": "o".repeat(65) }),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
    assert_eq!(r.body["error"], "bad_field");

    // A client token may not approve: it needs the web session.
    let client = pair_client(&app, &web).await;
    let r = post(
        &app,
        "/api/v1/pair/approve",
        Some(&client),
        json!({ "user_code": code }),
    )
    .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = post(
        &app,
        "/api/v1/pair/approve",
        Some(&web),
        json!({ "user_code": code }),
    )
    .await;
    assert_eq!(r.body["status"], "approved");

    app.state.clock.advance(5);
    let p = post(
        &app,
        "/api/v1/pair/poll",
        None,
        json!({ "device_code": device }),
    )
    .await;
    assert_eq!(p.status, StatusCode::OK, "{}", p.text);
    assert_eq!(p.body["scope"], "node");
    let node = p.body["access_token"].as_str().unwrap().to_string();
    let machine_id = p.body["machine_id"].as_str().unwrap().to_string();
    assert!(node.starts_with("ocn_"));

    app.state.clock.advance(5);
    let again = post(
        &app,
        "/api/v1/pair/poll",
        None,
        json!({ "device_code": device }),
    )
    .await;
    assert_eq!(
        again.body["error"], "invalid_grant",
        "a device code yields one token"
    );

    let list = get(&app, "/api/v1/machines", Some(&web)).await;
    assert_eq!(list.body["machines"][0]["id"], machine_id.as_str());
    assert_eq!(list.body["machines"][0]["kind"], "computer");

    // The node proves its ed25519 identity to get a fresh token.
    let ts = app.state.now();
    let sig = sk.sign(format!("orrery-node-auth:{machine_id}:{ts}").as_bytes());
    let r = post(
        &app,
        "/api/v1/node/auth",
        None,
        json!({ "machine_id": machine_id, "timestamp": ts, "signature": b64(&sig.to_bytes()) }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let (other, _) = keypair();
    let bad = other.sign(format!("orrery-node-auth:{machine_id}:{ts}").as_bytes());
    let r = post(
        &app,
        "/api/v1/node/auth",
        None,
        json!({ "machine_id": machine_id, "timestamp": ts, "signature": b64(&bad.to_bytes()) }),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    // Denied and expired codes.
    let s2 = post(
        &app,
        "/api/v1/pair/start",
        None,
        json!({ "kind": "client", "name": "tui" }),
    )
    .await;
    post(
        &app,
        "/api/v1/pair/deny",
        Some(&web),
        json!({ "user_code": s2.body["user_code"] }),
    )
    .await;
    let p = post(
        &app,
        "/api/v1/pair/poll",
        None,
        json!({ "device_code": s2.body["device_code"] }),
    )
    .await;
    assert_eq!(p.body["error"], "access_denied");
    let s3 = post(
        &app,
        "/api/v1/pair/start",
        None,
        json!({ "kind": "client", "name": "ade" }),
    )
    .await;
    app.state.clock.advance(601);
    let p = post(
        &app,
        "/api/v1/pair/poll",
        None,
        json!({ "device_code": s3.body["device_code"] }),
    )
    .await;
    assert_eq!(p.body["error"], "expired_token");

    let r = post(
        &app,
        "/api/v1/pair/start",
        None,
        json!({ "kind": "node", "name": "x" }),
    )
    .await;
    assert_eq!(r.body["error"], "bad_public_key");
}

// ---------------------------------------------------------------- scopes + vault

#[tokio::test]
async fn token_scopes_client_cannot_fetch_secrets_node_can() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    let client = pair_client(&app, &web).await;
    let (node, _, _) = pair_node(&app, &web, "studio-pc").await;

    let r = post(&app, "/api/v1/config", Some(&web), json!({})).await;
    assert_eq!(r.status, StatusCode::METHOD_NOT_ALLOWED);
    let put = call(
        &app,
        Method::PUT,
        "/api/v1/config",
        Some(&web),
        Some(json!({ "key": "providers.anthropic.apiKey", "value": "sk-ant-0123456789abcdef" })),
    )
    .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.text);

    let r = get(&app, "/api/v1/node/config", Some(&client)).await;
    assert_eq!(
        r.status,
        StatusCode::FORBIDDEN,
        "client token cannot reach node config"
    );
    let r = get(&app, "/api/v1/node/config", Some(&web)).await;
    assert_eq!(
        r.status,
        StatusCode::FORBIDDEN,
        "web session cannot reach node config"
    );
    let r = get(&app, "/api/v1/node/config", None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    let r = get(&app, "/api/v1/node/config", Some(&node)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.text.contains("sk-ant-0123456789abcdef"));

    // A node token is not a person.
    let r = get(&app, "/api/v1/machines", Some(&node)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    // A client sees the masked view only.
    let r = get(&app, "/api/v1/config", Some(&client)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(!r.text.contains("sk-ant-0123456789abcdef"));

    // Revoked tokens stop working.
    let tokens = get(&app, "/api/v1/tokens", Some(&web)).await;
    let node_tok = tokens.body["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["scope"] == "node")
        .unwrap()["id"]
        .clone();
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/tokens/{}", node_tok.as_str().unwrap()),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        get(&app, "/api/v1/node/config", Some(&node)).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn vault_roundtrip_masked_web_view_and_audit() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    let (node, machine_id, _) = pair_node(&app, &web, "studio-pc").await;
    let secret = "sk-ant-api03-SECRETVALUE-wxyz";
    let put = |key: &'static str, value: Value| {
        let app = &app;
        let web = web.clone();
        async move {
            call(
                app,
                Method::PUT,
                "/api/v1/config",
                Some(&web),
                Some(json!({ "key": key, "value": value })),
            )
            .await
        }
    };
    assert_eq!(
        put("providers.anthropic.apiKey", json!(secret))
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        put("providers.anthropic.model", json!("claude-sonnet"))
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        put("permissions.push", json!("ask")).await.status,
        StatusCode::OK
    );
    assert_eq!(
        put("extensions.git.enabled", json!(true)).await.status,
        StatusCode::OK
    );

    let view = get(&app, "/api/v1/config", Some(&web)).await;
    assert!(
        !view.text.contains(secret),
        "web never sees the secret: {}",
        view.text
    );
    assert!(!view.text.contains("SECRETVALUE"));
    let key = view.body["keys"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["key"] == "providers.anthropic.apiKey")
        .unwrap();
    assert_eq!(key["secret"], true);
    assert_eq!(key["value"], Value::Null);
    assert_eq!(key["masked"], "••••wxyz");
    assert!(view.body["toml"].as_str().unwrap().contains("••••wxyz"));

    let r = get(&app, "/api/v1/node/config", Some(&node)).await;
    assert_eq!(r.headers[header::CACHE_CONTROL], "no-store");
    let parsed: toml::Table = toml::from_str(&r.text).unwrap();
    assert_eq!(
        parsed["providers"]["anthropic"]["apiKey"].as_str(),
        Some(secret)
    );

    let audit = get(&app, "/api/v1/config/deliveries", Some(&web)).await;
    let d = &audit.body["deliveries"][0];
    assert_eq!(d["machine_id"], machine_id.as_str());
    assert_eq!(d["secret_keys"], json!(["providers.anthropic.apiKey"]));
    assert!(!audit.text.contains(secret));

    // Stored ciphertext never holds the plaintext.
    let raw: Vec<u8> = app
        .state
        .db
        .call(|c| {
            Ok(c.query_row(
                "SELECT ciphertext FROM config_keys WHERE key = 'providers.anthropic.apiKey'",
                [],
                |r| r.get(0),
            )?)
        })
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&raw).contains("SECRETVALUE"));

    // Validation.
    assert_eq!(
        put("theme.color", json!("x")).await.body["error"],
        "bad_section"
    );
    assert_eq!(
        put("providers.anthropic.apiKey.sub", json!("x")).await.body["error"],
        "key_clash"
    );
    assert_eq!(
        put("providers.openai.apiKey", json!(5)).await.body["error"],
        "bad_secret"
    );
}

#[tokio::test]
async fn config_merge_produces_valid_toml() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    let (node, machine_id, _) = pair_node(&app, &web, "build-box").await;
    let user = [
        ("providers.anthropic.model", json!("claude-sonnet")),
        ("providers.gemini.apiKey", json!("$GEMINI_API_KEY")),
        ("agents.reviewer.model", json!("gemini-2.5-pro")),
        ("agents.reviewer.tools", json!(["read", "grep"])),
        ("permissions.shell", json!("ask")),
        ("permissions.commit", json!("allow")),
        ("extensions.web-search.enabled", json!(false)),
        (
            "extensions.git.limits",
            json!({ "max_files": 50, "ratio": 0.5 }),
        ),
    ];
    for (k, v) in user {
        let r = call(
            &app,
            Method::PUT,
            "/api/v1/config",
            Some(&web),
            Some(json!({ "key": k, "value": v, "secret": false })),
        )
        .await;
        assert_eq!(r.status, StatusCode::OK, "{k}: {}", r.text);
    }
    // The machine layer overrides the user layer.
    let mpath = format!("/api/v1/machines/{machine_id}/config");
    let r = call(
        &app,
        Method::PUT,
        &mpath,
        Some(&web),
        Some(json!({ "key": "permissions.shell", "value": "allow" })),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    call(
        &app,
        Method::PUT,
        &mpath,
        Some(&web),
        Some(json!({ "key": "providers.ollama.baseUrl", "value": "http://localhost:11434" })),
    )
    .await;
    let r = get(&app, &mpath, Some(&web)).await;
    let merged_web: toml::Table = toml::from_str(r.body["merged_toml"].as_str().unwrap())
        .expect("web merged view is valid TOML");
    assert_eq!(merged_web["permissions"]["shell"].as_str(), Some("allow"));

    let r = get(&app, "/api/v1/node/config", Some(&node)).await;
    let t: toml::Table =
        toml::from_str(&r.text).unwrap_or_else(|e| panic!("invalid TOML: {e}\n{}", r.text));
    assert_eq!(t["permissions"]["shell"].as_str(), Some("allow"));
    assert_eq!(t["permissions"]["commit"].as_str(), Some("allow"));
    assert_eq!(
        t["providers"]["gemini"]["apiKey"].as_str(),
        Some("$GEMINI_API_KEY")
    );
    assert_eq!(
        t["providers"]["ollama"]["baseUrl"].as_str(),
        Some("http://localhost:11434")
    );
    assert_eq!(
        t["agents"]["reviewer"]["tools"].as_array().unwrap().len(),
        2
    );
    assert_eq!(
        t["extensions"]["web-search"]["enabled"].as_bool(),
        Some(false)
    );
    assert_eq!(
        t["extensions"]["git"]["limits"]["max_files"].as_integer(),
        Some(50)
    );

    // Delete a key; it leaves the merged file.
    let r = call(
        &app,
        Method::DELETE,
        &format!("{mpath}/keys/providers.ollama.baseUrl"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = get(&app, "/api/v1/node/config", Some(&node)).await;
    let t: toml::Table = toml::from_str(&r.text).unwrap();
    assert!(t["providers"].get("ollama").is_none());
}

/// Platform decision 0017: `profile`, `mcp_servers` and `skills` sync both
/// ways; a profile's `env` only as `$VAR` or a vault key.
#[tokio::test]
async fn profiles_mcp_servers_and_skills_sync_and_a_literal_env_is_refused() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    let (node, _machine_id, _) = pair_node(&app, &web, "build-box").await;
    let put = |key: &str, value: Value, secret: Option<bool>| {
        let body = match secret {
            Some(s) => json!({ "key": key, "value": value, "secret": s }),
            None => json!({ "key": key, "value": value }),
        };
        call(&app, Method::PUT, "/api/v1/config", Some(&web), Some(body))
    };
    for (k, v) in [
        ("profile.work.extensions", json!(["git", "mcp.jira"])),
        ("profile.work.env.GITHUB_TOKEN", json!("$GITHUB_TOKEN")),
        ("mcp_servers.jira.command", json!("jira-mcp")),
        ("skills.paths", json!(["~/skills"])),
    ] {
        let r = put(k, v, None).await;
        assert_eq!(r.status, StatusCode::OK, "{k}: {}", r.text);
    }
    let r = put("profile.work.env.REGION", json!("eu"), Some(false)).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
    assert_eq!(r.body["error"], "literal_env");
    assert!(
        r.text.contains("use `$VAR` or a key in the vault"),
        "{}",
        r.text
    );
    let r = put(
        "profile.work.env",
        json!({ "A": "$A", "B": "literal" }),
        Some(false),
    )
    .await;
    assert_eq!(r.body["error"], "literal_env", "{}", r.text);
    // A value sealed in the vault is a key in the vault.
    let r = put("profile.work.env.API", json!("sk-sealed"), Some(true)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);

    let r = get(&app, "/api/v1/node/config", Some(&node)).await;
    let t: toml::Table = toml::from_str(&r.text).unwrap_or_else(|e| {
        panic!(
            "{e}
{}",
            r.text
        )
    });
    assert_eq!(
        t["profile"]["work"]["env"]["GITHUB_TOKEN"].as_str(),
        Some("$GITHUB_TOKEN")
    );
    assert_eq!(
        t["profile"]["work"]["extensions"].as_array().unwrap().len(),
        2
    );
    assert_eq!(
        t["mcp_servers"]["jira"]["command"].as_str(),
        Some("jira-mcp")
    );
    assert!(t["skills"]["paths"].is_array());
    assert!(t["profile"]["work"]["env"].get("REGION").is_none());
}

// ---------------------------------------------------------------- presence

#[tokio::test]
async fn presence_transitions() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    let (node, machine_id, _) = pair_node(&app, &web, "studio-pc").await;
    let mpath = format!("/api/v1/machines/{machine_id}");
    assert_eq!(
        get(&app, &mpath, Some(&web)).await.body["presence"],
        "offline",
        "paired but never heard from"
    );

    let r = post(
        &app,
        "/api/v1/node/register",
        Some(&node),
        json!({ "os": "Windows 11", "node_version": "0.25.0", "repos": ["kouji-dev/orrery"] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(
        r.body["presence"], "offline",
        "described (`orrery node join`), but no node runs yet"
    );
    let r = heartbeat(&app, &node, json!([])).await;
    assert_eq!(r.body["presence"], "online", "its node heartbeats");
    let r = post(
        &app,
        "/api/v1/node/register",
        Some(&node),
        json!({ "kind": "instance" }),
    )
    .await;
    assert_eq!(r.body["error"], "kind_fixed");

    let r = heartbeat(&app, &node, json!([{ "id": "api-refactor", "repo": "kouji-dev/orrery", "state": "waiting", "needs_you": true }])).await;
    assert_eq!(r.body["presence"], "needs");
    let m = get(&app, &mpath, Some(&web)).await.body;
    assert_eq!(m["sessions"][0]["id"], "api-refactor");
    assert_eq!(m["repos"], json!(["kouji-dev/orrery"]));

    let r = heartbeat(
        &app,
        &node,
        json!([{ "id": "api-refactor", "state": "running" }]),
    )
    .await;
    assert_eq!(r.body["presence"], "online");

    // The relay says the node dropped: offline at once.
    let r = post(
        &app,
        "/api/v1/relay/presence",
        Some("relay-secret"),
        json!({ "machine_id": machine_id, "online": false }),
    )
    .await;
    assert_eq!(r.body["presence"], "offline");
    let r = post(
        &app,
        "/api/v1/relay/presence",
        Some("wrong"),
        json!({ "machine_id": machine_id, "online": true }),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = post(
        &app,
        "/api/v1/relay/presence",
        Some("relay-secret"),
        json!({ "machine_id": machine_id, "online": true }),
    )
    .await;
    assert_eq!(r.body["presence"], "online");

    // Heartbeats stop: offline after the stale window.
    app.state.clock.advance(91);
    assert_eq!(
        get(&app, &mpath, Some(&web)).await.body["presence"],
        "offline"
    );
    let r = heartbeat(&app, &node, json!([])).await;
    assert_eq!(r.body["presence"], "online");

    let r = heartbeat(&app, &node, json!([{ "id": "x", "state": "sleeping" }])).await;
    assert_eq!(r.body["error"], "bad_session_state");

    // A session the node holds with nothing running (a host session after a
    // node restart): shown hibernated, not lost.
    let r = heartbeat(&app, &node, json!([{ "id": "h1", "state": "hibernated" }])).await;
    assert_eq!(r.body["presence"], "online", "{:?}", r.body);
    let listed = get(&app, "/api/v1/sessions", Some(&web)).await;
    let row = listed.body["sessions"]
        .as_array()
        .and_then(|s| s.iter().find(|s| s["id"] == "h1").cloned())
        .unwrap_or_else(|| panic!("h1 listed: {:?}", listed.body));
    assert_eq!(row["state"], "hibernated");

    // The relay can check who holds a token.
    let r = post(
        &app,
        "/api/v1/relay/verify",
        Some("relay-secret"),
        json!({ "token": node }),
    )
    .await;
    assert_eq!(r.body["scope"], "node");
    assert_eq!(r.body["machine_id"], machine_id.as_str());
    assert!(r.body["user_id"].is_null(), "a node is no person");
    let r = post(
        &app,
        "/api/v1/relay/verify",
        Some("relay-secret"),
        json!({ "token": web.clone() }),
    )
    .await;
    assert_eq!(
        r.body["user_id"], r.body["account_id"],
        "the relay stamps `user` from this"
    );

    // Removing a machine revokes its node token.
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/machines/{machine_id}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        heartbeat(&app, &node, json!([])).await.status,
        StatusCode::UNAUTHORIZED
    );
}

// ---------------------------------------------------------------- instances + billing

async fn wait_state(app: &TestApp, web: &str, id: &str, want: &str) -> Value {
    for _ in 0..200 {
        let r = get(app, &format!("/api/v1/instances/{id}"), Some(web)).await;
        if r.body["state"] == want {
            return r.body;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("instance never reached `{want}`");
}

#[tokio::test]
async fn instance_create_to_ready_with_mock_provider_and_billing() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;

    let sizes = get(&app, "/api/v1/instances/sizes", None).await;
    assert_eq!(sizes.body["sizes"][0]["id"], "cx23");
    assert_eq!(sizes.body["sizes"][0]["server_type"], "cx23");
    assert_eq!(sizes.body["sizes"][0]["total_cents"], 999);
    assert!(sizes.body["sizes"][0].get("aliases").is_none());

    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "cloud-orrery-2", "size": "cx22", "region": "fsn1" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    assert_eq!(r.body["state"], "creating");
    assert_eq!(r.body["price"]["monthly_cents"], 999);
    // An older name (`cx22`, before Hetzner's CX Gen3) resolves to its successor.
    assert_eq!(r.body["size"], "cx23");
    assert_eq!(r.body["server_type"], "cx23");
    let id = r.body["id"].as_str().unwrap().to_string();

    let inst = wait_state(&app, &web, &id, "installing").await;
    assert_eq!(inst["provider_server_id"], "1000");

    // cloud-init carries the one-time token, the image and the firewall.
    let user_data = app.provider.created.lock().unwrap()[0].user_data.clone();
    assert!(user_data.starts_with("#cloud-config"));
    assert!(user_data.contains("ufw default deny incoming"));
    assert!(user_data.contains("docker pull ghcr.io/kouji-dev/orrery-universal:latest"));
    assert!(
        user_data.contains("orrery node join --env-file /etc/orrery/join.env")
            && user_data.contains("systemctl enable --now orrery-node@default"),
        "the default machine joins and runs as orrery-node@default"
    );
    let join_token = user_data
        .split("ORRERY_JOIN_TOKEN=")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .trim()
        .to_string();
    assert!(join_token.starts_with("ocj_"));
    assert_eq!(app.provider.created.lock().unwrap()[0].server_type, "cx23");

    // The node joins with the token, once.
    let (_, pk) = keypair();
    let j = post(&app, "/api/v1/instances/join", None, json!({ "join_token": join_token, "public_key": pk, "os": "Ubuntu 24.04", "node_version": "0.25.0" })).await;
    assert_eq!(j.status, StatusCode::OK, "{}", j.text);
    let node = j.body["access_token"].as_str().unwrap().to_string();
    let machine_id = j.body["machine_id"].as_str().unwrap().to_string();
    let again = post(
        &app,
        "/api/v1/instances/join",
        None,
        json!({ "join_token": join_token, "public_key": pk }),
    )
    .await;
    assert_eq!(again.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        get(&app, &format!("/api/v1/instances/{id}"), Some(&web))
            .await
            .body["state"],
        "joining"
    );

    // First heartbeat → ready.
    post(
        &app,
        "/api/v1/node/heartbeat",
        Some(&node),
        json!({ "sessions": [] }),
    )
    .await;
    let inst = get(&app, &format!("/api/v1/instances/{id}"), Some(&web))
        .await
        .body;
    assert_eq!(inst["state"], "ready");
    let steps: Vec<&str> = inst["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["state"].as_str().unwrap())
        .collect();
    assert_eq!(steps.first(), Some(&"creating"));
    assert!(
        steps.ends_with(&["installing", "joining", "ready"]),
        "{steps:?}"
    );

    // It is a machine like any other, with its price.
    let m = get(&app, &format!("/api/v1/machines/{machine_id}"), Some(&web))
        .await
        .body;
    assert_eq!(m["kind"], "instance");
    assert_eq!(m["presence"], "online");
    assert_eq!(m["instance"]["monthly_cents"], 999);
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/machines/{machine_id}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.body["error"], "is_instance");

    // A second, larger instance; the bill is the sum.
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "big-one", "size": "cx42" }),
    )
    .await;
    let id2 = r.body["id"].as_str().unwrap().to_string();
    let bill = get(&app, "/api/v1/billing", Some(&web)).await.body;
    assert_eq!(bill["total_cents"], 999 + 2549);
    assert_eq!(bill["items"].as_array().unwrap().len(), 2);
    assert_eq!(bill["currency"], "EUR");
    assert!(bill["next_invoice_date"].as_str().unwrap().ends_with("-01"));
    assert_eq!(app.billing.items.lock().unwrap().len(), 2);

    // Power off and on.
    let r = post(
        &app,
        &format!("/api/v1/instances/{id}/power-off"),
        Some(&web),
        json!({}),
    )
    .await;
    assert_eq!(r.body["state"], "off", "{}", r.text);
    let r = post(
        &app,
        &format!("/api/v1/instances/{id}/power-off"),
        Some(&web),
        json!({}),
    )
    .await;
    assert_eq!(r.body["error"], "bad_state");
    let r = post(
        &app,
        &format!("/api/v1/instances/{id}/power-on"),
        Some(&web),
        json!({}),
    )
    .await;
    assert_eq!(r.body["state"], "ready");

    // Destroy: server gone, machine gone, node token revoked, billing ended.
    wait_state(&app, &web, &id2, "installing").await;
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/instances/{id}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["state"], "destroyed");
    assert!(
        app.provider
            .destroyed
            .lock()
            .unwrap()
            .contains(&"1000".to_string())
    );
    assert_eq!(
        get(&app, &format!("/api/v1/machines/{machine_id}"), Some(&web))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        post(&app, "/api/v1/node/heartbeat", Some(&node), json!({}))
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    let bill = get(&app, "/api/v1/billing", Some(&web)).await.body;
    assert_eq!(bill["total_cents"], 2549);
    assert_eq!(
        app.billing
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|i| i.ended)
            .count(),
        1
    );
    let list = get(&app, "/api/v1/instances", Some(&web)).await.body;
    assert_eq!(list["instances"].as_array().unwrap().len(), 1);

    // Validation.
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "big-one", "size": "cx22" }),
    )
    .await;
    assert_eq!(r.body["error"], "name_taken");
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "x", "size": "cx99" }),
    )
    .await;
    assert_eq!(r.body["error"], "bad_size");
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "Bad Name", "size": "cx22" }),
    )
    .await;
    assert_eq!(r.body["error"], "bad_name");
}

/// Security review M5: account closure is marked before it starts, and an
/// account being closed gets no instance — not from `POST /instances`, not
/// from a provisioner that was already running.
#[tokio::test]
async fn instance_creation_refused_while_the_account_is_closing() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    let acct: String = app
        .state
        .db
        .call(|c| {
            Ok(c.query_row(
                "SELECT id FROM accounts WHERE email = 'ada@example.com'",
                [],
                |r| r.get(0),
            )?)
        })
        .await
        .unwrap();

    // An instance still being created (no server yet): the mark is refused,
    // naming it, and nothing is marked.
    let a = acct.clone();
    let refused = app
        .state
        .db
        .call(move |c| {
            c.execute(
                "INSERT INTO instances (id, account_id, name, size, region, provider, state, provider_cents, fee_cents, currency, created_at)
                 VALUES ('i-1', ?1, 'cloud-new', 'cx23', 'fsn1', 'mock', 'creating', 599, 400, 'EUR', 0)",
                [&a],
            )?;
            let refused = orrery_cloud::db::mark_closing(c, &a, 5).unwrap_err();
            assert!(!orrery_cloud::db::is_closing(c, &a)?);
            Ok(refused)
        })
        .await
        .unwrap();
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert_eq!(refused.code, "instance_creating");
    assert!(refused.message.contains("cloud-new"), "{}", refused.message);

    // Once it has its server, the mark goes through (idempotently).
    let a = acct.clone();
    app.state
        .db
        .call(move |c| {
            c.execute(
                "UPDATE instances SET provider_server_id = '999' WHERE id = 'i-1'",
                [],
            )?;
            orrery_cloud::db::mark_closing(c, &a, 5)?;
            orrery_cloud::db::mark_closing(c, &a, 9)?;
            let at: i64 =
                c.query_row("SELECT closing_at FROM accounts WHERE id = ?1", [&a], |r| {
                    r.get(0)
                })?;
            assert_eq!(at, 5, "a retried closure keeps the first mark");
            assert!(orrery_cloud::db::is_closing(c, &a)?);
            Ok(())
        })
        .await
        .unwrap();

    // POST /instances: 409 account_closing, nothing made, nothing billed.
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "late", "size": "cx22" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert_eq!(r.body["error"], "account_closing");
    assert!(app.provider.created.lock().unwrap().is_empty());
    assert_eq!(
        get(&app, "/api/v1/billing", Some(&web)).await.body["total_cents"],
        0
    );

    // A provisioner already running for this account stops before any
    // server exists, and the instance is failed.
    let a = acct.clone();
    app.state
        .db
        .call(move |c| {
            c.execute(
                "INSERT INTO instances (id, account_id, name, size, region, provider, state, provider_cents, fee_cents, currency, created_at)
                 VALUES ('i-2', ?1, 'racing', 'cx23', 'fsn1', 'mock', 'creating', 599, 400, 'EUR', 0)",
                [&a],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    orrery_cloud::routes::instances::provision(app.state.clone(), "i-2".into()).await;
    assert!(app.provider.created.lock().unwrap().is_empty());
    let (state, failure): (String, String) = app
        .state
        .db
        .call(|c| {
            Ok(c.query_row(
                "SELECT state, failure FROM instances WHERE id = 'i-2'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?)
        })
        .await
        .unwrap();
    assert_eq!(state, "failed");
    assert!(failure.contains("being closed"), "{failure}");
}

#[tokio::test]
async fn instance_failure_stops_billing() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    app.provider.fail_create.store(true, Ordering::SeqCst);
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "doomed", "size": "cx32" }),
    )
    .await;
    let id = r.body["id"].as_str().unwrap().to_string();
    let inst = wait_state(&app, &web, &id, "failed").await;
    assert!(inst["failure"].as_str().unwrap().contains("unavailable"));
    assert_eq!(
        get(&app, "/api/v1/billing", Some(&web)).await.body["total_cents"],
        0
    );

    // A server that never starts times out, is deleted, and billing stops.
    app.provider.fail_create.store(false, Ordering::SeqCst);
    app.provider.never_running.store(true, Ordering::SeqCst);
    let r = post(
        &app,
        "/api/v1/instances",
        Some(&web),
        json!({ "name": "stuck", "size": "cx22" }),
    )
    .await;
    let id = r.body["id"].as_str().unwrap().to_string();
    wait_state(&app, &web, &id, "failed").await;
    assert_eq!(app.provider.destroyed.lock().unwrap().len(), 1);
    assert_eq!(
        get(&app, "/api/v1/billing", Some(&web)).await.body["total_cents"],
        0
    );
}

// ---------------------------------------------------------------- push

/// M4: an endpoint is a known push service's https URL; anything else (an
/// internal host, an IP, a look-alike, userinfo) is refused with what to do.
#[tokio::test]
async fn push_endpoints_must_be_known_push_services() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    for ok in [
        "https://fcm.googleapis.com/fcm/send/abc",
        "https://updates.push.services.mozilla.com/wpush/v2/abc",
        "https://web.push.apple.com/QGx",
        "https://wns2-par02p.notify.windows.com/w/?token=abc",
    ] {
        let r = post(
            &app,
            "/api/v1/push/subscriptions",
            Some(&web),
            json!({ "endpoint": ok, "keys": { "p256dh": "BPk", "auth": "xyz" } }),
        )
        .await;
        assert_eq!(r.status, StatusCode::CREATED, "{ok}: {}", r.text);
    }
    for bad in [
        "https://push.example/abc",
        "https://169.254.169.254/latest/meta-data",
        "https://127.0.0.1:8080/x",
        "https://[::1]/x",
        "https://fcm.googleapis.com.attacker.test/x",
        "https://fcm.googleapis.com@10.0.0.1/x",
        "http://fcm.googleapis.com/fcm/send/abc",
    ] {
        let r = post(
            &app,
            "/api/v1/push/subscriptions",
            Some(&web),
            json!({ "endpoint": bad, "keys": { "p256dh": "BPk", "auth": "xyz" } }),
        )
        .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}: {}", r.text);
        assert_eq!(r.body["error"], "bad_endpoint", "{bad}");
    }
    let r = post(&app, "/api/v1/push/subscriptions", Some(&web), json!({ "endpoint": "https://push.example/abc", "keys": { "p256dh": "BPk", "auth": "xyz" } })).await;
    assert!(
        r.body["message"]
            .as_str()
            .unwrap()
            .contains("CLOUD_PUSH_ENDPOINT_ALLOW"),
        "{}",
        r.text
    );
    let r = get(&app, "/api/v1/push/subscriptions", Some(&web)).await;
    assert_eq!(r.body["subscriptions"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn push_subscribe_and_needs_you_notify() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    let (node, machine_id, _) = pair_node(&app, &web, "studio-pc").await;
    let r = post(&app, "/api/v1/push/subscriptions", Some(&web), json!({ "endpoint": "https://fcm.googleapis.com/fcm/send/abc", "keys": { "p256dh": "BPk", "auth": "xyz" } })).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    let r = post(
        &app,
        "/api/v1/push/subscriptions",
        Some(&web),
        json!({ "endpoint": "http://insecure", "keys": { "p256dh": "a", "auth": "b" } }),
    )
    .await;
    assert_eq!(r.body["error"], "bad_endpoint");

    let r = post(
        &app,
        "/api/v1/node/notify",
        Some(&node),
        json!({ "session_id": "api-refactor" }),
    )
    .await;
    assert_eq!(r.body["sent"], 1);
    let sent = app.push.sent.lock().unwrap().clone();
    let payload: Value = serde_json::from_str(&sent[0].1).unwrap();
    assert_eq!(
        payload,
        json!({ "kind": "needs", "machine_id": machine_id, "session_id": "api-refactor" }),
        "ids only, no content"
    );

    let r = post(
        &app,
        "/api/v1/relay/notify",
        Some("relay-secret"),
        json!({ "machine_id": machine_id, "session_id": "s2", "kind": "done" }),
    )
    .await;
    assert_eq!(r.body["sent"], 1);
    let r = post(
        &app,
        "/api/v1/node/notify",
        Some(&web),
        json!({ "session_id": "x" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
}

// ---------------------------------------------------------------- observability

/// The node's pending `logs` commands for a session: `(id, since)`.
async fn logs_commands(app: &TestApp, node: &str, session: &str) -> Vec<(String, Value)> {
    let r = get(app, "/api/v1/node/commands", Some(node)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.body["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["kind"] == "logs" && c["session_id"] == session)
        .map(|c| {
            (
                c["id"].as_str().unwrap().to_owned(),
                c["args"]["since"].clone(),
            )
        })
        .collect()
}

fn lines(from: u64, n: u64) -> Value {
    Value::Array(
        (from..from + n)
            .map(|i| json!({ "seq": i, "at": 1_760_000_000, "level": "info", "source": "node", "text": format!("line {i}") }))
            .collect(),
    )
}

#[tokio::test]
async fn session_logs_come_from_the_node_through_a_logs_command() {
    let app = TestApp::new();
    let web = sign_in(&app, "logs@example.com").await;
    let (node, mid, _) = pair_node(&app, &web, "pc").await;
    heartbeat(&app, &node, json!([{ "id": "s1", "state": "running" }])).await;
    let url = format!("/api/v1/sessions/{mid}/s1/logs");

    // Nothing stored yet: the node is asked, and woken.
    let r = get(&app, &url, Some(&web)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["lines"], json!([]));
    assert_eq!(r.body["refreshing"], true);
    assert!(
        app.hint
            .sent
            .lock()
            .unwrap()
            .iter()
            .any(|(m, w)| m == &mid && w == "commands")
    );
    let asked = logs_commands(&app, &node, "s1").await;
    assert_eq!(asked.len(), 1);
    assert!(asked[0].1.is_null(), "first ask has no `since`");

    // Asked again while one is pending: no second command.
    get(&app, &url, Some(&web)).await;
    assert_eq!(logs_commands(&app, &node, "s1").await.len(), 1);

    // The node answers in the ack.
    let ack = post(
        &app,
        &format!("/api/v1/node/commands/{}/ack", asked[0].0),
        Some(&node),
        json!({ "ok": true, "logs": { "lines": lines(100, 3) } }),
    )
    .await;
    assert_eq!(ack.status, StatusCode::OK, "{}", ack.text);
    let r = get(&app, &url, Some(&web)).await;
    let texts: Vec<&str> = r.body["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["line 100", "line 101", "line 102"]);
    assert_eq!(r.body["next"], 102);
    assert_eq!(r.body["refreshing"], false, "asked less than {}s ago", 2);
    let r = get(&app, &format!("{url}?since=101"), Some(&web)).await;
    assert_eq!(r.body["lines"].as_array().unwrap().len(), 1);

    // Later: asked again from the newest line it has.
    app.state.clock.advance(3);
    let r = get(&app, &url, Some(&web)).await;
    assert_eq!(r.body["refreshing"], true);
    let asked = logs_commands(&app, &node, "s1").await;
    assert_eq!(asked[0].1, 102);

    // Bounded: only the last 500 lines stay.
    post(
        &app,
        &format!("/api/v1/node/commands/{}/ack", asked[0].0),
        Some(&node),
        json!({ "ok": true, "logs": { "lines": lines(103, 500) } }),
    )
    .await;
    let r = get(&app, &url, Some(&web)).await;
    let got = r.body["lines"].as_array().unwrap();
    assert_eq!(got.len(), 500);
    assert_eq!(got[0]["seq"], 103);

    // A node that cannot send its log says why; it is not asked again at once.
    app.state.clock.advance(3);
    get(&app, &url, Some(&web)).await;
    let asked = logs_commands(&app, &node, "s1").await;
    post(
        &app,
        &format!("/api/v1/node/commands/{}/ack", asked[0].0),
        Some(&node),
        json!({ "ok": false, "error": "`logs` is not something this node does; update it" }),
    )
    .await;
    app.state.clock.advance(3);
    let r = get(&app, &url, Some(&web)).await;
    assert!(
        r.body["note"].as_str().unwrap().contains("update it"),
        "{}",
        r.text
    );
    assert_eq!(r.body["refreshing"], false);
    assert!(logs_commands(&app, &node, "s1").await.is_empty());
    // A refused `logs` never fails the session.
    let m = get(&app, &format!("/api/v1/machines/{mid}"), Some(&web)).await;
    assert_eq!(m.body["sessions"][0]["state"], "running");

    // Another account sees nothing.
    let other = sign_in(&app, "other@example.com").await;
    assert_eq!(
        get(&app, &url, Some(&other)).await.status,
        StatusCode::NOT_FOUND
    );

    // The log goes with the session.
    heartbeat(&app, &node, json!([])).await;
    assert_eq!(
        get(&app, &url, Some(&web)).await.status,
        StatusCode::NOT_FOUND
    );
    let left: i64 = app
        .state
        .db
        .call(|c| Ok(c.query_row("SELECT COUNT(*) FROM session_logs", [], |r| r.get(0))?))
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn session_metrics_ride_the_heartbeat() {
    let app = TestApp::new();
    let web = sign_in(&app, "metrics@example.com").await;
    let (node, mid, _) = pair_node(&app, &web, "box").await;
    let now = app.state.now();
    heartbeat(
        &app,
        &node,
        json!([{
            "id": "s1", "state": "running", "tokens": { "input": 1500, "output": 420 }, "cost_usd": 0.0125,
            "metrics": { "turns": 3, "started_at": now - 600, "last_activity_at": now - 5, "cpu_pct": 37.5,
                         "mem_bytes": 512_000_000u64, "mem_limit_bytes": 2_147_483_648u64,
                         "last_error": "x".repeat(900), "secret": "dropped" }
        }]),
    )
    .await;
    let r = get(
        &app,
        &format!("/api/v1/sessions/{mid}/s1/metrics"),
        Some(&web),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let m = &r.body;
    assert_eq!(m["turns"], 3);
    assert_eq!(m["tokens"]["input"], 1500);
    assert_eq!(m["cost_usd"], 0.0125);
    assert_eq!(m["duration_s"], 600);
    assert_eq!(m["cpu_pct"], 37.5);
    assert_eq!(m["mem_limit_bytes"], 2_147_483_648u64);
    assert!(m["idle_s"].is_null(), "running: not idle");
    assert_eq!(m["last_error"].as_str().unwrap().chars().count(), 500);
    assert!(m.get("secret").is_none());
    // The machine's session rows carry the same numbers.
    let d = get(&app, &format!("/api/v1/machines/{mid}"), Some(&web)).await;
    assert_eq!(d.body["sessions"][0]["metrics"]["turns"], 3);
    // A report without `metrics` keeps the last; a finished one shows how long it has idled.
    app.state.clock.advance(30);
    heartbeat(&app, &node, json!([{ "id": "s1", "state": "done" }])).await;
    let r = get(
        &app,
        &format!("/api/v1/sessions/{mid}/s1/metrics"),
        Some(&web),
    )
    .await;
    assert_eq!(r.body["turns"], 3);
    assert_eq!(r.body["idle_s"], 35);
    assert_eq!(
        get(
            &app,
            &format!("/api/v1/sessions/{mid}/nope/metrics"),
            Some(&web)
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
}

async fn scrape(app: &TestApp, token: Option<&str>, peer: Option<&str>, forwarded: bool) -> Resp {
    let mut req = Request::builder().method(Method::GET).uri("/metrics");
    if let Some(t) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    if forwarded {
        req = req.header("x-forwarded-for", "203.0.113.9");
    }
    let mut req = req.body(Body::empty()).unwrap();
    if let Some(p) = peer {
        req.extensions_mut().insert(axum::extract::ConnectInfo(
            p.parse::<std::net::SocketAddr>().unwrap(),
        ));
    }
    let resp = app.router().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&bytes).to_string();
    Resp {
        status,
        body: Value::Null,
        text,
        headers,
    }
}

/// Security review I7: behind a trusted proxy, loopback is the proxy, so the
/// token is the only way in.
#[tokio::test]
async fn server_metrics_behind_a_proxy_need_the_token() {
    let app = TestApp::with(
        |c| {
            c.metrics_token = Some("scrape-me".into());
            c.trust_proxy = true;
        },
        |_| {},
    );
    assert_eq!(
        scrape(&app, None, Some("127.0.0.1:5555"), false)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        scrape(&app, Some("scrape-me"), Some("127.0.0.1:5555"), false)
            .await
            .status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn server_metrics_need_the_token_or_loopback() {
    let app = TestApp::with(|c| c.metrics_token = Some("scrape-me".into()), |_| {});
    let web = sign_in(&app, "ops@example.com").await;
    let (node, _mid, _) = pair_node(&app, &web, "pc").await;
    heartbeat(&app, &node, json!([{ "id": "a", "state": "running" }, { "id": "b", "state": "waiting", "needs_you": true }])).await;
    get(&app, "/api/v1/machines", Some(&web)).await;

    let r = scrape(&app, None, None, false).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert!(r.text.contains("CLOUD_METRICS_TOKEN"), "{}", r.text);
    assert_eq!(
        scrape(&app, Some("wrong"), None, false).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        scrape(&app, None, Some("127.0.0.1:5555"), true)
            .await
            .status,
        StatusCode::UNAUTHORIZED,
        "forwarded by a proxy: not loopback"
    );
    assert_eq!(
        scrape(&app, None, Some("10.0.0.2:5555"), false)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );

    let r = scrape(&app, None, Some("127.0.0.1:5555"), false).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = scrape(&app, Some("scrape-me"), None, false).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(
        r.headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/plain; version=0.0.4")
    );
    let t = &r.text;
    assert!(
        t.contains("# TYPE orrery_cloud_http_requests_total counter"),
        "{t}"
    );
    assert!(t.contains("orrery_cloud_http_requests_total{method=\"GET\",route=\"/api/v1/machines\",status=\"200\"} 1"), "{t}");
    assert!(t.contains("route=\"/api/v1/auth/magic/verify\""), "{t}");
    assert!(!t.contains("token="), "never a raw path or query: {t}");
    assert!(
        t.contains("orrery_cloud_machines{presence=\"needs\"} 1"),
        "{t}"
    );
    assert!(
        t.contains("orrery_cloud_sessions{state=\"running\"} 1"),
        "{t}"
    );
    assert!(
        t.contains("orrery_cloud_sessions{state=\"waiting\"} 1"),
        "{t}"
    );
    assert!(
        t.contains("orrery_cloud_push_total{result=\"sent\"}"),
        "{t}"
    );
    assert!(
        t.contains("orrery_cloud_relay_hints_total{result=\"failed\"} 0"),
        "{t}"
    );
}

// ---------------------------------------------------------------- token lifetimes

const DAY: i64 = 24 * 3600;

/// A client token lives 30 days since its last use: in use it never runs out,
/// forgotten it does, with `401 token_expired` saying how to sign in again
/// (the relay's verification slides it too). A web session is a fixed 30
/// days; a node token never expires.
#[tokio::test]
async fn token_ttl_client_slides_web_fixed_node_forever() {
    let app = TestApp::new();
    let web = sign_in(&app, "ttl@example.com").await;
    let client = pair_client(&app, &web).await;
    let (node, _machine, _sk) = pair_node(&app, &web, "box").await;

    let listed = get(&app, "/api/v1/tokens", Some(&web)).await;
    let row = listed.body["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["scope"] == "client")
        .unwrap()
        .clone();
    let issued = row["expires_at"].as_i64().expect("a client token expires");
    assert_eq!(issued - row["created_at"].as_i64().unwrap(), 30 * DAY);

    // Used every 20 days: still in after 60.
    for _ in 0..3 {
        app.state.clock.advance(20 * DAY);
        let me = get(&app, "/api/v1/me", Some(&client)).await;
        assert_eq!(me.status, StatusCode::OK, "{}", me.text);
    }
    // The relay's check is a use too.
    app.state.clock.advance(20 * DAY);
    let v = call(
        &app,
        Method::POST,
        "/api/v1/relay/verify",
        Some(app.state.cfg.relay_token.as_deref().unwrap()),
        Some(json!({ "token": client })),
    )
    .await;
    assert_eq!(v.status, StatusCode::OK, "{}", v.text);

    // The web session ran out at 30 days, fixed.
    let me = get(&app, "/api/v1/me", Some(&web)).await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
    assert_eq!(me.body["error"], "token_expired", "{}", me.text);
    // The node token did not.
    assert_eq!(
        heartbeat(&app, &node, json!([])).await.status,
        StatusCode::OK
    );

    // Forgotten for 31 days: refused, saying how to sign in again.
    app.state.clock.advance(31 * DAY);
    let me = get(&app, "/api/v1/me", Some(&client)).await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
    assert_eq!(me.body["error"], "token_expired", "{}", me.text);
    assert!(
        me.body["message"]
            .as_str()
            .unwrap()
            .contains("orrery login"),
        "{}",
        me.text
    );
    let v = call(
        &app,
        Method::POST,
        "/api/v1/relay/verify",
        Some(app.state.cfg.relay_token.as_deref().unwrap()),
        Some(json!({ "token": client })),
    )
    .await;
    assert_eq!(v.status, StatusCode::UNAUTHORIZED);
    // An unknown token is not "expired".
    let me = get(&app, "/api/v1/me", Some("occ_nobody")).await;
    assert_eq!(me.body["error"], "unauthorized");
    assert_eq!(
        heartbeat(&app, &node, json!([])).await.status,
        StatusCode::OK
    );
}

/// A paired device may revoke devices, never the browser's session.
#[tokio::test]
async fn token_revoke_client_cannot_sign_out_the_browser() {
    let app = TestApp::new();
    let web = sign_in(&app, "revoke@example.com").await;
    let client = pair_client(&app, &web).await;
    let other = pair_client(&app, &web).await;
    let tokens = get(&app, "/api/v1/tokens", Some(&web)).await;
    let id_of = |pick: &dyn Fn(&Value) -> bool| {
        tokens.body["tokens"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| pick(t))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let web_id = id_of(&|t| t["scope"] == "web");
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/tokens/{web_id}"),
        Some(&client),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text);
    assert!(r.text.contains("web app"), "{}", r.text);
    assert_eq!(
        get(&app, "/api/v1/me", Some(&web)).await.status,
        StatusCode::OK
    );

    // Another device: allowed.
    let mine = get(&app, "/api/v1/me", Some(&other)).await;
    assert_eq!(mine.status, StatusCode::OK);
    let other_id =
        id_of(&|t| t["scope"] == "client" && t["current"] == false && t["label"].is_string());
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/tokens/{other_id}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.text);
    // The browser itself may.
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/tokens/{web_id}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.text);
}

// ---------------------------------------------------------------- limits

/// One request as built, read back like `call`.
async fn send(app: &TestApp, req: Request<Body>) -> Resp {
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

fn assert_too_large(r: &Resp, max: usize, knob: &str) {
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", r.text);
    assert_eq!(r.body["error"], "too_large", "{}", r.text);
    let msg = r.body["message"].as_str().unwrap();
    assert!(
        msg.contains(&max.to_string()) && msg.contains(knob),
        "{msg}"
    );
}

/// Over `CLOUD_MAX_BODY`: `413` JSON naming the limit, whether the size is
/// declared or the body streams; config uploads and logs ingest have their own.
#[tokio::test]
async fn body_limit_413_names_the_setting_and_routes_have_their_own() {
    use orrery_cloud::web::WebLimits;
    let app = TestApp::new();
    assert_eq!(
        app.state.limiter.limits().max_body,
        1 << 20,
        "1 MiB by default"
    );
    let web = sign_in(&app, "ada@example.com").await;
    app.state.limiter.set_limits(WebLimits {
        max_body: 64,
        max_config_body: 4096,
        max_logs_body: 128,
        max_session_body: 256,
        ..WebLimits::default()
    });
    let big = json!({ "email": "x".repeat(200) });

    // No Content-Length: the body is read up to the limit, then refused.
    let r = post(&app, "/api/v1/auth/magic/start", None, big.clone()).await;
    assert_too_large(&r, 64, "CLOUD_MAX_BODY");

    // Declared: refused before a byte is read.
    let text = big.to_string();
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/auth/magic/start")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CONTENT_LENGTH, text.len())
        .body(Body::from(text))
        .unwrap();
    assert_too_large(&send(&app, req).await, 64, "CLOUD_MAX_BODY");

    // A config upload takes its own, larger ceiling...
    let cfg = json!({ "toml": format!("# {}\n", "x".repeat(200)) });
    let r = call(&app, Method::PUT, "/api/v1/config", Some(&web), Some(cfg)).await;
    assert_ne!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", r.text);
    let r = call(
        &app,
        Method::PUT,
        "/api/v1/config",
        Some(&web),
        Some(json!({ "toml": "x".repeat(5000) })),
    )
    .await;
    assert_too_large(&r, 4096, "CLOUD_MAX_CONFIG_BODY");
    // ...and so does logs ingest. Declared, so refused before anything else.
    let declared = |uri: &str, body: Value| {
        let text = body.to_string();
        Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header(header::AUTHORIZATION, "Bearer ocn_nobody")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::CONTENT_LENGTH, text.len())
            .body(Body::from(text))
            .unwrap()
    };
    let r = send(
        &app,
        declared("/api/v1/node/commands/c1/ack", json!({ "logs": "x".repeat(200) })),
    )
    .await;
    assert_too_large(&r, 128, "CLOUD_MAX_LOGS_BODY");
    // ...and a session push its own (a turn's inline attachments, G33).
    let r = send(
        &app,
        declared("/api/v1/node/sessions/s1/entries", json!({ "entries": "x".repeat(200) })),
    )
    .await;
    assert_ne!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", r.text);
    let r = send(
        &app,
        declared("/api/v1/node/sessions/s1/entries", json!({ "entries": "x".repeat(400) })),
    )
    .await;
    assert_too_large(&r, 256, "CLOUD_MAX_SESSION_BODY");
    // Streamed, with no sign-in: refused as unknown before a byte is held.
    let r = post(
        &app,
        "/api/v1/node/sessions/s1/entries",
        Some("ocn_nobody"),
        json!({ "entries": "x".repeat(400) }),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);

    // Under the limit, the route answers as before.
    let r = post(
        &app,
        "/api/v1/auth/magic/start",
        None,
        json!({ "email": "b@x.io" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);

    // axum's own 2 MiB cut is off: a 3 MiB config upload reaches the route at the defaults.
    app.state.limiter.set_limits(WebLimits::default());
    let r = call(
        &app,
        Method::PUT,
        "/api/v1/config",
        Some(&web),
        Some(json!({ "toml": format!("# {}\n", "x".repeat(3 << 20)) })),
    )
    .await;
    assert_ne!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", r.text);
}

fn assert_limited(r: &Resp, knob: &str) {
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS, "{}", r.text);
    assert_eq!(r.body["error"], "rate_limited", "{}", r.text);
    let wait: u64 = r.headers[header::RETRY_AFTER]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(wait >= 1, "{wait}");
    let msg = r.body["message"].as_str().unwrap();
    assert!(msg.contains(knob) && msg.contains("wait"), "{msg}");
}

/// Writes are limited per token and per address (`429` + `Retry-After`,
/// naming the setting); reads are not; the relay's own calls are exempt;
/// `X-Forwarded-For` counts only with `CLOUD_TRUST_FORWARDED`.
#[tokio::test]
async fn rate_limit_writes_per_token_per_address_and_forwarded() {
    use orrery_cloud::web::WebLimits;
    let app = TestApp::new();
    let d = app.state.limiter.limits();
    assert_eq!(
        (d.writes_per_ip, d.writes_per_token, d.polls_per_minute),
        (600, 300, 60),
        "the documented defaults"
    );
    let ada = sign_in(&app, "ada@example.com").await;
    let bob = sign_in(&app, "bob@example.com").await;
    app.state.limiter.set_limits(WebLimits {
        writes_per_token: 3,
        ..WebLimits::default()
    });
    async fn patch(app: &TestApp, t: &str) -> Resp {
        call(app, Method::PATCH, "/api/v1/me", Some(t), Some(json!({}))).await
    }
    for _ in 0..3 {
        let r = patch(&app, &ada).await;
        assert_ne!(r.status, StatusCode::TOO_MANY_REQUESTS, "{}", r.text);
    }
    assert_limited(&patch(&app, &ada).await, "CLOUD_WRITE_RATE_LIMIT_TOKEN");
    // Reads go on; another token has its own bucket.
    assert_eq!(
        get(&app, "/api/v1/me", Some(&ada)).await.status,
        StatusCode::OK
    );
    assert_ne!(
        patch(&app, &bob).await.status,
        StatusCode::TOO_MANY_REQUESTS
    );

    // Per address, by the last X-Forwarded-For hop when trusted.
    let fwd = |ip: &str| {
        Request::builder()
            .method(Method::POST)
            .uri("/api/v1/auth/logout")
            .header("x-forwarded-for", format!("198.51.100.1, {ip}"))
            .body(Body::empty())
            .unwrap()
    };
    app.state.limiter.set_limits(WebLimits {
        writes_per_ip: 2,
        trust_forwarded: true,
        ..WebLimits::default()
    });
    for _ in 0..2 {
        let r = send(&app, fwd("203.0.113.5")).await;
        assert_ne!(r.status, StatusCode::TOO_MANY_REQUESTS, "{}", r.text);
    }
    assert_limited(
        &send(&app, fwd("203.0.113.5")).await,
        "CLOUD_WRITE_RATE_LIMIT_IP",
    );
    let r = send(&app, fwd("203.0.113.6")).await;
    assert_ne!(
        r.status,
        StatusCode::TOO_MANY_REQUESTS,
        "another address: {}",
        r.text
    );
    // Untrusted, the header is ignored: every caller is the one peer.
    app.state.limiter.set_limits(WebLimits {
        writes_per_ip: 2,
        ..WebLimits::default()
    });
    let mut last = StatusCode::OK;
    for i in 0..3 {
        last = send(&app, fwd(&format!("192.0.2.{i}"))).await.status;
    }
    assert_eq!(
        last,
        StatusCode::TOO_MANY_REQUESTS,
        "a spoofed hop does not reset the bucket"
    );

    // The relay speaks for every client: its token skips the write buckets.
    for _ in 0..5 {
        let r = post(
            &app,
            "/api/v1/relay/verify",
            Some("relay-secret"),
            json!({ "token": "occ_x" }),
        )
        .await;
        assert_ne!(r.status, StatusCode::TOO_MANY_REQUESTS, "{}", r.text);
    }

    // Counted for /metrics.
    let text = app.state.metrics.render(&Default::default());
    assert!(
        text.contains(
            "orrery_cloud_limited_total{reason=\"rate_limited\",limit=\"writes-token\"} 1"
        ),
        "{text}"
    );
}

/// `/pair/poll` and `/relay/ticket` have their own per-address bucket.
#[tokio::test]
async fn rate_limit_pair_poll_and_relay_ticket() {
    use orrery_cloud::web::WebLimits;
    let app = TestApp::new();
    app.state.limiter.set_limits(WebLimits {
        polls_per_minute: 2,
        ..WebLimits::default()
    });
    let poll = || {
        post(
            &app,
            "/api/v1/pair/poll",
            None,
            json!({ "device_code": "nope" }),
        )
    };
    for _ in 0..2 {
        let r = poll().await;
        assert_ne!(r.status, StatusCode::TOO_MANY_REQUESTS, "{}", r.text);
    }
    assert_limited(&poll().await, "CLOUD_POLL_RATE_LIMIT");
    for _ in 0..2 {
        let r = post(&app, "/api/v1/relay/ticket", None, json!({})).await;
        assert_ne!(r.status, StatusCode::TOO_MANY_REQUESTS, "{}", r.text);
    }
    assert_limited(
        &post(&app, "/api/v1/relay/ticket", None, json!({})).await,
        "CLOUD_POLL_RATE_LIMIT",
    );
}

// ---------------------------------------------------------------- account closure

use orrery_cloud::provider::{
    CloudProvider, CreateFirewall, CreateServer, MockProvider, ServerInfo, ServerStatus,
};

/// An instance through create → ready on `mock` (the provider the app was
/// built with); returns (instance id, node token).
async fn ready_instance(
    app: &TestApp,
    mock: &MockProvider,
    web: &str,
    name: &str,
) -> (String, String) {
    let r = post(
        app,
        "/api/v1/instances",
        Some(web),
        json!({ "name": name, "size": "cx23", "region": "fsn1" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
    let id = r.body["id"].as_str().unwrap().to_string();
    wait_state(app, web, &id, "installing").await;
    let user_data = mock
        .created
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .user_data
        .clone();
    let join_token = user_data
        .split("ORRERY_JOIN_TOKEN=")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .trim()
        .to_string();
    let (_, pk) = keypair();
    let j = post(
        app,
        "/api/v1/instances/join",
        None,
        json!({ "join_token": join_token, "public_key": pk }),
    )
    .await;
    assert_eq!(j.status, StatusCode::OK, "{}", j.text);
    let node = j.body["access_token"].as_str().unwrap().to_string();
    heartbeat(app, &node, json!([])).await;
    wait_state(app, web, &id, "ready").await;
    (id, node)
}

/// `DELETE /api/v1/account` the way the browser sends it: the session cookie
/// and, unless `csrf` is false, the matching `X-CSRF-Token`.
async fn close_by_cookie(app: &TestApp, web: &str, confirm: &str, csrf: bool) -> Resp {
    let mut req = Request::builder()
        .method(Method::DELETE)
        .uri("/api/v1/account")
        .header(header::COOKIE, format!("orrery_session={web}"))
        .header(header::CONTENT_TYPE, "application/json");
    if csrf {
        let t = orrery_cloud::web::csrf_token(&app.state.cfg.master_key, web);
        req = req.header("x-csrf-token", t);
    }
    send(
        app,
        req.body(Body::from(json!({ "confirm": confirm }).to_string()))
            .unwrap(),
    )
    .await
}

/// Security review L1: a non-`Bearer` `Authorization` neither skips CSRF nor
/// falls back to the session cookie.
#[tokio::test]
async fn other_authorization_schemes_skip_neither_csrf_nor_cookie() {
    let app = TestApp::new();
    let web = sign_in(&app, "l1@example.com").await;
    let with = |method: Method, uri: &str| {
        Request::builder()
            .method(method)
            .uri(uri)
            .header(header::COOKIE, format!("orrery_session={web}"))
            .header(header::AUTHORIZATION, "Basic Zm9vOmJhcg==")
            .header(header::CONTENT_TYPE, "application/json")
    };
    let r = send(
        &app,
        with(Method::DELETE, "/api/v1/account")
            .body(Body::from(
                json!({ "confirm": "l1@example.com" }).to_string(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text);
    assert_eq!(r.body["error"], "csrf");
    let r = send(
        &app,
        with(Method::GET, "/api/v1/me").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.text);
    assert_eq!(
        get(&app, "/api/v1/me", Some(&web)).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn account_close_destroys_instances_billing_tokens_and_rows() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    let (_, inode) = ready_instance(&app, &app.provider, &web, "cloud-ada").await;
    let (node, _, _) = pair_node(&app, &web, "laptop").await;
    heartbeat(
        &app,
        &node,
        json!([{ "id": "s1", "title": "fix", "state": "running" }]),
    )
    .await;
    let client = pair_client(&app, &web).await;
    let put = call(
        &app,
        Method::PUT,
        "/api/v1/config",
        Some(&web),
        Some(json!({ "key": "providers.anthropic.apiKey", "value": "sk-ant-0123456789abcdef" })),
    )
    .await;
    assert!(put.status.is_success(), "{}", put.text);
    let r = post(
        &app,
        "/api/v1/push/subscriptions",
        Some(&web),
        json!({ "endpoint": "https://fcm.googleapis.com/fcm/send/abc", "keys": { "p256dh": "BPk", "auth": "xyz" } }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED);
    // Someone else's account is left alone.
    let other = sign_in(&app, "bob@example.com").await;
    let (onode, _, _) = pair_node(&app, &other, "bob-box").await;

    // A paired device cannot close the account; nor a wrong confirmation; nor a forged request.
    let r = call(
        &app,
        Method::DELETE,
        "/api/v1/account",
        Some(&client),
        Some(json!({ "confirm": "ada@example.com" })),
    )
    .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text);
    let r = close_by_cookie(&app, &web, "bob@example.com", true).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
    assert_eq!(r.body["error"], "confirm_mismatch");
    let r = close_by_cookie(&app, &web, "ada@example.com", false).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.body["error"], "csrf");
    assert_eq!(
        get(&app, "/api/v1/me", Some(&web)).await.status,
        StatusCode::OK
    );
    assert!(app.provider.destroyed.lock().unwrap().is_empty());

    // Typed right (case and spaces do not matter): everything goes.
    let r = close_by_cookie(&app, &web, "  Ada@Example.com ", true).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["closed"], true);
    let d = &r.body["destroyed"];
    assert_eq!(d["instances"], 1);
    assert_eq!(d["instances_destroyed"], 1);
    assert_eq!(d["subscriptions_cancelled"], 1);
    assert_eq!(d["machines"], 2);
    assert_eq!(d["sessions"], 1);
    // The key and the `providers.default` the first provider sets (decision 0012 §6).
    assert_eq!(d["config_keys"], 2);
    assert_eq!(d["vault_keys"], 1);
    assert_eq!(d["push_subscriptions"], 1);
    assert!(d["tokens"].as_i64().unwrap() >= 4, "{d}");
    assert_eq!(r.body["failures"], json!([]));
    assert!(r.body["kept"].as_str().unwrap().contains("backups"));
    let cookie = r.headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(
        cookie.contains("orrery_session=;") && cookie.contains("Max-Age=0"),
        "{cookie}"
    );

    assert_eq!(
        *app.provider.destroyed.lock().unwrap(),
        vec!["1000".to_string()]
    );
    assert!(app.billing.items.lock().unwrap().iter().all(|i| i.ended));
    // Every token is dead: the browser, the paired device, both nodes.
    for t in [&web, &client] {
        assert_eq!(
            get(&app, "/api/v1/me", Some(t)).await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    for t in [&node, &inode] {
        assert_eq!(
            heartbeat(&app, t, json!([])).await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    // No row of the account is left.
    let left: i64 = app
        .state
        .db
        .call(|c| {
            Ok(c.query_row(
                "SELECT (SELECT COUNT(*) FROM accounts WHERE email = 'ada@example.com')
                      + (SELECT COUNT(*) FROM machines m WHERE NOT EXISTS (SELECT 1 FROM accounts a WHERE a.id = m.account_id))
                      + (SELECT COUNT(*) FROM tokens t WHERE NOT EXISTS (SELECT 1 FROM accounts a WHERE a.id = t.account_id))
                      + (SELECT COUNT(*) FROM config_keys) + (SELECT COUNT(*) FROM vault_keys)
                      + (SELECT COUNT(*) FROM push_subscriptions) + (SELECT COUNT(*) FROM instances)
                      + (SELECT COUNT(*) FROM billing_items) + (SELECT COUNT(*) FROM machine_sessions)
                      + (SELECT COUNT(*) FROM magic_links WHERE email = 'ada@example.com')",
                [],
                |r| r.get(0),
            )?)
        })
        .await
        .unwrap();
    assert_eq!(left, 0);
    // Bob still works; Ada signing in again gets a new, empty account.
    assert_eq!(
        heartbeat(&app, &onode, json!([])).await.status,
        StatusCode::OK
    );
    let again = sign_in(&app, "ada@example.com").await;
    let m = get(&app, "/api/v1/machines", Some(&again)).await;
    assert_eq!(m.body["machines"], json!([]), "{}", m.text);
}

/// The mock provider, except that it cannot delete a server while the flag
/// is set.
struct NoDelete(
    std::sync::Arc<MockProvider>,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
);

#[async_trait::async_trait]
impl CloudProvider for NoDelete {
    fn name(&self) -> &'static str {
        "mock"
    }
    async fn create_server(&self, req: CreateServer) -> Result<ServerInfo, String> {
        self.0.create_server(req).await
    }
    async fn server_status(&self, id: &str) -> Result<ServerStatus, String> {
        self.0.server_status(id).await
    }
    async fn power_off(&self, id: &str) -> Result<(), String> {
        self.0.power_off(id).await
    }
    async fn power_on(&self, id: &str) -> Result<(), String> {
        self.0.power_on(id).await
    }
    async fn reboot(&self, id: &str) -> Result<(), String> {
        self.0.reboot(id).await
    }
    async fn destroy(&self, id: &str) -> Result<(), String> {
        if self.1.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("hetzner 503: service unavailable".into());
        }
        self.0.destroy(id).await
    }
    async fn create_firewall(&self, req: CreateFirewall) -> Result<String, String> {
        self.0.create_firewall(req).await
    }
    async fn delete_firewall(&self, id: &str) -> Result<(), String> {
        self.0.delete_firewall(id).await
    }
    async fn set_firewall_ssh(&self, id: &str, allow_ssh: bool) -> Result<(), String> {
        self.0.set_firewall_ssh(id, allow_ssh).await
    }
}

#[tokio::test]
async fn account_close_keeps_the_account_until_the_provider_deletes() {
    let mock = std::sync::Arc::new(MockProvider::default());
    let refuse = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (m2, r2) = (mock.clone(), refuse.clone());
    let app = TestApp::with(
        |_| {},
        move |s| s.provider = Some(std::sync::Arc::new(NoDelete(m2, r2))),
    );
    let web = sign_in(&app, "ada@example.com").await;
    let _ = ready_instance(&app, &mock, &web, "cloud-ada").await;
    let r = close_by_cookie(&app, &web, "ada@example.com", true).await;
    // Item 16: the account stays, the server that stayed is named with the
    // provider's words, and the person can sign in and try again.
    assert_eq!(r.status, StatusCode::BAD_GATEWAY, "{}", r.text);
    assert_eq!(r.body["error"], "close_incomplete", "{}", r.text);
    let msg = r.body["message"].as_str().unwrap();
    assert!(msg.contains("instance cloud-ada") && msg.contains("503"), "{msg}");
    assert_eq!(get(&app, "/api/v1/me", Some(&web)).await.status, StatusCode::OK);

    refuse.store(false, std::sync::atomic::Ordering::SeqCst);
    let r = close_by_cookie(&app, &web, "ada@example.com", true).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    // The subscription went the first time: the retry does only the server.
    assert_eq!(r.body["destroyed"]["instances_destroyed"], 1);
    assert_eq!(r.body["destroyed"]["subscriptions_cancelled"], 0);
    assert_eq!(
        get(&app, "/api/v1/me", Some(&web)).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn account_close_waits_for_an_instance_being_created() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    let id: String = app
        .state
        .db
        .call(|c| {
            let acct: String = c.query_row(
                "SELECT id FROM accounts WHERE email = 'ada@example.com'",
                [],
                |r| r.get(0),
            )?;
            c.execute(
                "INSERT INTO instances (id, account_id, name, size, region, provider, state, provider_cents, fee_cents, currency, created_at)
                 VALUES ('i-1', ?1, 'cloud-new', 'cx23', 'fsn1', 'mock', 'creating', 599, 400, 'EUR', 0)",
                [&acct],
            )?;
            Ok(acct)
        })
        .await
        .unwrap();
    let r = close_by_cookie(&app, &web, "ada@example.com", true).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert_eq!(r.body["error"], "instance_creating");
    assert!(r.body["message"].as_str().unwrap().contains("cloud-new"));
    assert!(!id.is_empty());
    assert_eq!(
        get(&app, "/api/v1/me", Some(&web)).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn account_close_legal_pages_render_with_the_draft_banner() {
    let app = TestApp::new();
    for (doc, title) in [
        ("terms", "Terms of Service"),
        ("privacy", "Privacy notice"),
        ("refunds", "Refund policy"),
    ] {
        let r = get(&app, &format!("/legal/{doc}"), None).await;
        assert_eq!(r.status, StatusCode::OK, "{doc}");
        assert!(
            r.headers[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/html")
        );
        assert!(
            r.text
                .contains(&format!("<title>{title} · Orrery Cloud</title>"))
        );
        assert!(r.text.contains("<blockquote class=\"draft\""), "{doc}");
        assert!(r.text.contains("DRAFT — not confirmed"), "{doc}");
        assert!(r.text.contains("<h1>Orrery Cloud — "), "{doc}");
        assert!(r.text.contains("prefers-color-scheme: light"));
    }
    let terms = get(&app, "/legal/terms", None).await;
    assert!(
        terms
            .text
            .contains("<a href=\"/legal/privacy\">Privacy notice</a>")
    );
    let r = get(&app, "/legal/cookies", None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert!(r.text.contains("/legal/terms"));
}

/// Sign `/node/auth` over a fresh challenge.
async fn node_auth_signed(
    app: &TestApp,
    sk: &SigningKey,
    machine_id: &str,
    bearer: Option<&str>,
) -> (Resp, Value) {
    let c = get(app, "/api/v1/node/auth/challenge", None).await;
    assert_eq!(c.status, StatusCode::OK, "{}", c.text);
    assert_eq!(c.body["expires_in"], 60);
    let nonce = c.body["nonce"].as_str().unwrap().to_string();
    let ts = app.state.now();
    let sig = sk
        .sign(orrery_cloud::routes::machines::node_auth_message(&nonce, machine_id, ts).as_bytes());
    let body = json!({ "machine_id": machine_id, "timestamp": ts, "nonce": nonce,
                       "signature": b64(&sig.to_bytes()) });
    (
        post(app, "/api/v1/node/auth", bearer, body.clone()).await,
        body,
    )
}

/// docs/security.md §2.1: a sign-in challenge is single-use and 60 s, bound
/// to the signature; a stale clock is named; a valid token comes back as is.
#[tokio::test]
async fn node_auth_nonce_is_single_use_and_fresh() {
    let app = TestApp::new();
    let web = sign_in(&app, "nonce@example.com").await;
    let (paired, machine_id, sk) = pair_node(&app, &web, "box").await;

    // The token it holds is valid: it comes back unchanged.
    let (r, body) = node_auth_signed(&app, &sk, &machine_id, Some(&paired)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["access_token"], paired.as_str());
    assert_eq!(r.body["rotated"], false);

    // The same signed body again: the challenge is spent.
    let again = post(&app, "/api/v1/node/auth", None, body).await;
    assert_eq!(again.status, StatusCode::UNAUTHORIZED, "{}", again.text);
    assert!(again.text.contains("challenge"), "{}", again.text);

    // A challenge older than 60 s is refused.
    let c = get(&app, "/api/v1/node/auth/challenge", None).await;
    let nonce = c.body["nonce"].as_str().unwrap().to_string();
    app.state.clock.advance(61);
    let ts = app.state.now();
    let sig = sk.sign(
        orrery_cloud::routes::machines::node_auth_message(&nonce, &machine_id, ts).as_bytes(),
    );
    let late = post(&app, "/api/v1/node/auth", None,
        json!({ "machine_id": machine_id, "timestamp": ts, "nonce": nonce, "signature": b64(&sig.to_bytes()) })).await;
    assert_eq!(late.status, StatusCode::UNAUTHORIZED, "{}", late.text);
    assert!(late.text.contains("older than 60 s"), "{}", late.text);

    // A clock 10 minutes off is told to check the machine clock.
    let c = get(&app, "/api/v1/node/auth/challenge", None).await;
    let nonce = c.body["nonce"].as_str().unwrap().to_string();
    let ts = app.state.now() - 600;
    let sig = sk.sign(
        orrery_cloud::routes::machines::node_auth_message(&nonce, &machine_id, ts).as_bytes(),
    );
    let skew = post(&app, "/api/v1/node/auth", None,
        json!({ "machine_id": machine_id, "timestamp": ts, "nonce": nonce, "signature": b64(&sig.to_bytes()) })).await;
    assert_eq!(skew.status, StatusCode::BAD_REQUEST, "{}", skew.text);
    assert_eq!(skew.body["error"], "clock_skew", "{}", skew.text);
    assert!(
        skew.text.contains("check the machine clock"),
        "{}",
        skew.text
    );

    // A signature over another nonce is refused.
    let c = get(&app, "/api/v1/node/auth/challenge", None).await;
    let ts = app.state.now();
    let sig = sk.sign(
        orrery_cloud::routes::machines::node_auth_message("ona_other", &machine_id, ts).as_bytes(),
    );
    let forged = post(&app, "/api/v1/node/auth", None,
        json!({ "machine_id": machine_id, "timestamp": ts, "nonce": c.body["nonce"], "signature": b64(&sig.to_bytes()) })).await;
    assert_eq!(forged.status, StatusCode::UNAUTHORIZED, "{}", forged.text);
}

/// docs/security.md §2.1: one live node token per machine; the pre-nonce
/// form still signs in (one release) but never twice with one signature.
/// (Apart from the test above: `/node/auth` allows 20 calls a minute.)
#[tokio::test]
async fn node_auth_keeps_one_token_per_machine_and_legacy_once() {
    let app = TestApp::new();
    let web = sign_in(&app, "one@example.com").await;
    let (paired, machine_id, sk) = pair_node(&app, &web, "box").await;

    // Lost its token: a new one, and the old one stops working.
    let (r, _) = node_auth_signed(&app, &sk, &machine_id, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["rotated"], true);
    let fresh = r.body["access_token"].as_str().unwrap().to_string();
    assert_ne!(fresh, paired);
    assert_eq!(
        heartbeat(&app, &paired, json!([])).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        heartbeat(&app, &fresh, json!([])).await.status,
        StatusCode::OK
    );
    // A revoked token presented again does not come back.
    let (r, _) = node_auth_signed(&app, &sk, &machine_id, Some(&paired)).await;
    assert_ne!(r.body["access_token"], paired.as_str());
    let fresh = r.body["access_token"].as_str().unwrap().to_string();
    // One live node token for the machine, however many sign-ins.
    for _ in 0..3 {
        let (r, _) = node_auth_signed(&app, &sk, &machine_id, Some(&fresh)).await;
        assert_eq!(r.body["access_token"], fresh.as_str());
    }
    let mid = machine_id.clone();
    let live: i64 = app
        .state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT COUNT(*) FROM tokens WHERE scope = 'node' AND machine_id = ?1 AND revoked_at IS NULL",
                [&mid],
                |r| r.get(0),
            )?)
        })
        .await
        .unwrap();
    assert_eq!(live, 1);

    // The pre-nonce form (one release): accepted with a warning, once.
    let ts = app.state.now();
    let sig = sk.sign(format!("orrery-node-auth:{machine_id}:{ts}").as_bytes());
    let legacy =
        json!({ "machine_id": machine_id, "timestamp": ts, "signature": b64(&sig.to_bytes()) });
    let r = post(&app, "/api/v1/node/auth", Some(&fresh), legacy.clone()).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(
        r.body["warning"]
            .as_str()
            .unwrap()
            .contains("orrery update"),
        "{}",
        r.text
    );
    let replay = post(&app, "/api/v1/node/auth", None, legacy).await;
    assert_eq!(replay.status, StatusCode::UNAUTHORIZED, "{}", replay.text);
    assert!(replay.text.contains("already used"), "{}", replay.text);
    // The same signature in the other base64 alphabet is the same signature.
    let other_alphabet = json!({ "machine_id": machine_id, "timestamp": ts,
        "signature": orrery_cloud::crypto::b64url(&sig.to_bytes()) });
    let replay = post(&app, "/api/v1/node/auth", None, other_alphabet).await;
    assert_eq!(replay.status, StatusCode::UNAUTHORIZED, "{}", replay.text);
    assert!(replay.text.contains("already used"), "{}", replay.text);
}

/// Migration 0004 keeps, per machine, the node token used last and revokes
/// the duplicates earlier sign-ins left behind.
#[tokio::test]
async fn node_auth_migration_revokes_duplicate_node_tokens() {
    let app = TestApp::new();
    if app.state.db.is_postgres() {
        // It replays SQLite's 0004 itself; Postgres runs its own copy at open.
        return;
    }
    let web = sign_in(&app, "dups@example.com").await;
    let (paired, machine_id, _) = pair_node(&app, &web, "box").await;
    let mid = machine_id.clone();
    app.state
        .db
        .call(move |c| {
            let acct: String = c.query_row("SELECT account_id FROM machines WHERE id = ?1", [&mid], |r| r.get(0))?;
            for (i, used) in [(1, Some(10)), (2, None)] {
                c.execute(
                    "INSERT INTO tokens (id, hash, account_id, scope, machine_id, label, created_at, last_used_at)
                     VALUES (?1, ?2, ?3, 'node', ?4, 'node-auth', ?5, ?6)",
                    rusqlite::params![format!("dup-{i}"), format!("hash-{i}"), acct, mid, i, used],
                )?;
            }
            // The paired token is the one the node uses.
            c.execute("UPDATE tokens SET last_used_at = 1000000 WHERE label IS NOT 'node-auth' AND machine_id = ?1", [&mid])?;
            let sql = include_str!("../migrations/0004_node_auth.sql");
            c.execute_batch(&sql[sql.find("UPDATE tokens").unwrap()..])?;
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(
        heartbeat(&app, &paired, json!([])).await.status,
        StatusCode::OK
    );
    let mid = machine_id.clone();
    let live: i64 = app
        .state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT COUNT(*) FROM tokens WHERE scope = 'node' AND machine_id = ?1 AND revoked_at IS NULL",
                [&mid],
                |r| r.get(0),
            )?)
        })
        .await
        .unwrap();
    assert_eq!(live, 1);
}

// ---------------------------------------------------------------- relay revoke (M1)

use orrery_cloud::crypto::sha256_hex;
use orrery_cloud::integrations::RevokeTarget;

fn relay_revokes(app: &TestApp) -> Vec<RevokeTarget> {
    std::mem::take(&mut *app.hint.revoked.lock().unwrap())
}

/// The token's id in `GET /tokens`, found by scope and label.
async fn token_id(app: &TestApp, web: &str, scope: &str, label: &str) -> String {
    let tokens = get(app, "/api/v1/tokens", Some(web)).await;
    tokens.body["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["scope"] == scope && t["label"] == label)
        .unwrap_or_else(|| panic!("no {scope} token `{label}` in {}", tokens.text))["id"]
        .as_str()
        .unwrap()
        .to_string()
}

/// M1: revoking a token and signing out tell the relay the token hashes, so it
/// closes their sockets now instead of at its next re-check.
#[tokio::test]
async fn relay_revoke_on_token_revoke_and_logout() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    let (_, machine_id, _) = pair_node(&app, &web, "studio-pc").await;
    let phone = pair_client(&app, &web).await;
    relay_revokes(&app);

    let id = token_id(&app, &web, "client", "phone").await;
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/tokens/{id}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.text);
    assert_eq!(
        relay_revokes(&app),
        vec![RevokeTarget::TokenHash(sha256_hex(&phone))]
    );
    // An unknown token changes nothing and tells the relay nothing.
    let r = call(
        &app,
        Method::DELETE,
        "/api/v1/tokens/nope",
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert!(relay_revokes(&app).is_empty());

    // Signing out of the browser: its own token and its live relay ticket.
    let t = post(
        &app,
        "/api/v1/relay/ticket",
        Some(&web),
        json!({ "machine_id": machine_id, "session_id": "s1" }),
    )
    .await;
    assert_eq!(t.status, StatusCode::OK, "{}", t.text);
    let ticket = t.body["ticket"].as_str().unwrap().to_string();
    let out = post(&app, "/api/v1/auth/logout", Some(&web), json!({})).await;
    assert_eq!(out.status, StatusCode::NO_CONTENT, "{}", out.text);
    let sent = relay_revokes(&app);
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert!(
        sent.contains(&RevokeTarget::TokenHash(sha256_hex(&web))),
        "{sent:?}"
    );
    assert!(
        sent.contains(&RevokeTarget::TokenHash(sha256_hex(&ticket))),
        "{sent:?}"
    );
}

/// M1: removing a machine and destroying an instance close the machine's
/// sockets on the relay (its node and the clients attached to it).
#[tokio::test]
async fn relay_revoke_on_machine_remove_and_instance_destroy() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    let (_, machine_id, _) = pair_node(&app, &web, "laptop").await;
    relay_revokes(&app);
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/machines/{machine_id}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.text);
    assert_eq!(
        relay_revokes(&app),
        vec![RevokeTarget::MachineId(machine_id)]
    );

    let (iid, _) = ready_instance(&app, &app.provider, &web, "cloud-ada").await;
    let iid2 = iid.clone();
    let imachine: String = app
        .state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT machine_id FROM instances WHERE id = ?1",
                [&iid2],
                |r| r.get(0),
            )?)
        })
        .await
        .unwrap();
    relay_revokes(&app);
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/instances/{iid}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(relay_revokes(&app), vec![RevokeTarget::MachineId(imachine)]);
}

/// M1: closing the account closes every socket it holds on the relay.
#[tokio::test]
async fn relay_revoke_on_account_close() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    pair_node(&app, &web, "laptop").await;
    let account = get(&app, "/api/v1/me", Some(&web)).await.body["account"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    relay_revokes(&app);
    let r = close_by_cookie(&app, &web, "ada@example.com", true).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(relay_revokes(&app), vec![RevokeTarget::AccountId(account)]);
}

/// The wire: `POST <relay>/revoke` with the relay token and one field; a relay
/// that refuses or is down never fails the request that revoked.
#[tokio::test]
async fn relay_revoke_wire_and_failure_is_swallowed() {
    use axum::routing::post as axum_post;
    use orrery_cloud::integrations::{HttpRelayHint, RelayHint, revoke_on_relay};
    type Seen = std::sync::Arc<std::sync::Mutex<Vec<(Option<String>, Value)>>>;
    let seen: Seen = Seen::default();
    let s2 = seen.clone();
    let relay = axum::Router::new().route(
        "/revoke",
        axum_post(
            move |headers: axum::http::HeaderMap, body: axum::Json<Value>| {
                let s2 = s2.clone();
                async move {
                    let auth = headers
                        .get(header::AUTHORIZATION)
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_string);
                    s2.lock().unwrap().push((auth, body.0));
                    axum::Json(json!({ "closed": 1 }))
                }
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, relay).await.unwrap() });

    let hint = HttpRelayHint::new(
        format!("http://{addr}/"),
        "relay-secret".into(),
        orrery_cloud::integrations::relay_http_client(None).unwrap(),
    );
    for t in [
        RevokeTarget::TokenHash("ab12".into()),
        RevokeTarget::MachineId("m-1".into()),
        RevokeTarget::AccountId("a-1".into()),
    ] {
        hint.revoke(&t).await.unwrap();
    }
    let got = seen.lock().unwrap().clone();
    let bearer = Some("Bearer relay-secret".to_string());
    assert_eq!(
        got,
        vec![
            (bearer.clone(), json!({ "token_hash": "ab12" })),
            (bearer.clone(), json!({ "machine_id": "m-1" })),
            (bearer, json!({ "account_id": "a-1" })),
        ]
    );

    // Nothing listens there: the call fails, the helper only logs.
    let dead = || {
        HttpRelayHint::new(
            "http://127.0.0.1:9".into(),
            "relay-secret".into(),
            orrery_cloud::integrations::relay_http_client(None).unwrap(),
        )
    };
    assert!(
        dead()
            .revoke(&RevokeTarget::MachineId("m-1".into()))
            .await
            .is_err()
    );
    revoke_on_relay(&dead(), &[RevokeTarget::MachineId("m-1".into())]).await;

    // A server whose relay is down still revokes the token and answers 204.
    let app = TestApp::with(|_| {}, |s| s.relay = std::sync::Arc::new(dead()));
    let web = sign_in(&app, "ada@example.com").await;
    let phone = pair_client(&app, &web).await;
    let id = token_id(&app, &web, "client", "phone").await;
    let r = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/tokens/{id}"),
        Some(&web),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.text);
    assert_eq!(
        get(&app, "/api/v1/me", Some(&phone)).await.status,
        StatusCode::UNAUTHORIZED
    );
}

// ---------------------------------------------------------------- pairing source (I1)

async fn pair_start_from(app: &TestApp, peer: Option<&str>, forwarded: Option<&str>) -> String {
    let mut req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/pair/start")
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(f) = forwarded {
        req = req.header("x-forwarded-for", f);
    }
    let mut req = req
        .body(Body::from(
            json!({ "kind": "client", "name": "phone" }).to_string(),
        ))
        .unwrap();
    if let Some(p) = peer {
        req.extensions_mut().insert(axum::extract::ConnectInfo(
            p.parse::<std::net::SocketAddr>().unwrap(),
        ));
    }
    let r = send(app, req).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    r.body["user_code"].as_str().unwrap().to_string()
}

async fn pair_shown(app: &TestApp, web: &str, code: &str) -> Value {
    let r = get(app, &format!("/api/v1/pair/code/{code}"), Some(web)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.body
}

/// I1: the approval page sees where the pairing request came from and when.
#[tokio::test]
async fn pair_source_ip_shown_on_approval() {
    let app = TestApp::new();
    let web = sign_in(&app, "ada@example.com").await;
    // The socket's peer; a forwarded header is not believed without a trusted proxy.
    let code = pair_start_from(&app, Some("198.51.100.7:50123"), Some("203.0.113.9")).await;
    let b = pair_shown(&app, &web, &code).await;
    assert_eq!(b["source_ip"], "198.51.100.7");
    assert!(b["started_at"].as_i64().unwrap() > 0, "{b}");
    // An IPv4-mapped peer reads as IPv4.
    let code = pair_start_from(&app, Some("[::ffff:198.51.100.8]:1"), None).await;
    assert_eq!(
        pair_shown(&app, &web, &code).await["source_ip"],
        "198.51.100.8"
    );
    // Unknown: null, never a guess.
    let code = pair_start_from(&app, None, None).await;
    assert_eq!(
        pair_shown(&app, &web, &code).await["source_ip"],
        Value::Null
    );

    // Behind a trusted proxy: the last `X-Forwarded-For` hop.
    let app = TestApp::with(|c| c.trust_proxy = true, |_| {});
    let web = sign_in(&app, "ada@example.com").await;
    let code = pair_start_from(&app, Some("10.0.0.2:1"), Some("192.0.2.1, 203.0.113.9")).await;
    assert_eq!(
        pair_shown(&app, &web, &code).await["source_ip"],
        "203.0.113.9"
    );
    // A junk header falls back to the peer.
    let code = pair_start_from(&app, Some("10.0.0.2:1"), Some("not-an-ip")).await;
    assert_eq!(pair_shown(&app, &web, &code).await["source_ip"], "10.0.0.2");
}
