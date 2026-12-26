//! The audit log (platform decision 0030 §5): who signed in, which runs
//! started and stopped where, which secrets a machine was given (names only),
//! read by its own account and never rewritten.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use orrery_cloud::auth::{Scope, account_for_email, issue_token};
use orrery_cloud::testing::TestApp;
use serde_json::{Value, json};
use tower::ServiceExt;

const SECRET: &str = "sk-test-0123456789-wxyz";

/// Answers with the status, the content type and the text.
async fn call(
    app: &TestApp,
    method: Method,
    uri: &str,
    token: &str,
    body: Option<Value>,
) -> (StatusCode, String, String) {
    let req = Request::builder()
        .method(method)
        .uri(format!("/api/v1{uri}"))
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let r = app.router().oneshot(req).await.unwrap();
    let status = r.status();
    let kind = r
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|v| v.to_str().unwrap().to_string())
        .unwrap_or_default();
    let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
    (status, kind, String::from_utf8(bytes.to_vec()).unwrap())
}

/// A person's client token and, on their machine `m-<name>`, its node token.
async fn person(app: &TestApp, name: &'static str) -> (String, String) {
    let now = app.state.now();
    app.state
        .db
        .call(move |c| {
            let acct = account_for_email(c, now, &format!("{name}@example.com"))?;
            let machine = format!("m-{name}");
            c.execute(
                "INSERT INTO machines (id, account_id, name, kind, created_at) VALUES (?1, ?2, 'studio', 'computer', 0)",
                [&machine, &acct],
            )?;
            let client = issue_token(c, now, &acct, Scope::Client, None, Some("phone"), None)?.1;
            let node = issue_token(c, now, &acct, Scope::Node, Some(&machine), Some("studio"), None)?.1;
            Ok((client, node))
        })
        .await
        .unwrap()
}

async fn entries(app: &TestApp, token: &str, query: &str) -> Value {
    let (status, _, text) = call(app, Method::GET, &format!("/audit{query}"), token, None).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    serde_json::from_str(&text).unwrap()
}

fn actions(v: &Value) -> Vec<&str> {
    v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn a_run_is_audited_from_start_to_stop_with_names_and_no_values() {
    let app = TestApp::new();
    let (ada, node) = person(&app, "ada").await;
    let (bob, _) = person(&app, "bob").await;
    let (st, _, t) = call(
        &app,
        Method::PUT,
        "/config",
        &ada,
        Some(json!({ "key": "providers.anthropic.apiKey", "value": SECRET })),
    )
    .await;
    assert!(st.is_success(), "{t}");
    let (st, _, t) = call(&app, Method::GET, "/node/config", &node, None).await;
    assert!(
        st.is_success() && t.contains(SECRET),
        "the node gets it: {t}"
    );

    let beat = |sessions: Value| {
        call(
            &app,
            Method::POST,
            "/node/heartbeat",
            &node,
            Some(json!({ "sessions": sessions })),
        )
    };
    let run = |state: &str| {
        json!([{ "id": "s-1", "state": state, "title": "a private title", "agent": "orrery",
                 "repo": "https://ada:ghp_token@git.test/a/b", "branch": "main" }])
    };
    // Reported twice, then done, then gone: one start and one stop.
    for sessions in [run("running"), run("waiting"), run("done"), json!([])] {
        let (st, _, t) = beat(sessions).await;
        assert_eq!(st, StatusCode::OK, "{t}");
    }

    let all = entries(&app, &ada, "").await;
    assert_eq!(
        actions(&all),
        [
            "run.stop",
            "run.start",
            "secrets.delivered",
            "sign_in",
            "sign_in"
        ],
        "newest first: {all}"
    );
    let start = &all["entries"][1];
    assert_eq!(
        (&start["machine_id"], &start["session_id"]),
        (&json!("m-ada"), &json!("s-1"))
    );
    assert_eq!(start["detail"]["repo"], "https://git.test/a/b");
    assert_eq!(start["detail"]["agent"], "orrery");
    assert_eq!(
        start["detail"]["secrets"],
        json!(["providers.anthropic.apiKey"])
    );
    assert_eq!(all["entries"][0]["detail"]["state"], "done");
    assert_eq!(all["entries"][4]["by_label"], "phone", "{all}");
    let text = all.to_string();
    for never in [SECRET, "wxyz", "ghp_token", "a private title"] {
        assert!(!text.contains(never), "`{never}` in {text}");
    }

    // Pages follow one another, and another account sees only its own.
    let first = entries(&app, &ada, "?limit=2").await;
    let next = first["next"].as_str().unwrap();
    let second = entries(&app, &ada, &format!("?limit=100&before={next}")).await;
    assert_eq!(
        actions(&second),
        ["secrets.delivered", "sign_in", "sign_in"]
    );
    assert_eq!(second["next"], Value::Null);
    assert_eq!(
        actions(&entries(&app, &bob, "").await),
        ["sign_in", "sign_in"]
    );

    // The export: every row, one per line.
    let (st, kind, lines) = call(&app, Method::GET, "/audit?format=jsonl", &ada, None).await;
    assert_eq!(
        (st, kind.as_str()),
        (StatusCode::OK, "application/x-ndjson")
    );
    let rows: Vec<Value> = lines
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(json!(rows), all["entries"]);
    let (st, _, t) = call(&app, Method::GET, "/audit?format=csv", &ada, None).await;
    assert!(st == StatusCode::BAD_REQUEST && t.contains("jsonl"), "{t}");
    // A node token does not read it.
    let (st, _, _) = call(&app, Method::GET, "/audit", &node, None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn audit_says_a_run_stopped_when_its_machine_is_removed() {
    let app = TestApp::new();
    let (ada, node) = person(&app, "ada").await;
    let sessions = json!({ "sessions": [{ "id": "s-1", "state": "running" }] });
    let (st, _, t) = call(&app, Method::POST, "/node/heartbeat", &node, Some(sessions)).await;
    assert_eq!(st, StatusCode::OK, "{t}");
    let (st, _, t) = call(&app, Method::DELETE, "/machines/m-ada", &ada, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT, "{t}");
    let all = entries(&app, &ada, "").await;
    assert_eq!(actions(&all)[..2], ["run.stop", "run.start"], "{all}");
}

#[tokio::test]
async fn audit_rows_are_never_changed_and_go_by_age_or_with_the_account() {
    let app = TestApp::new();
    let (ada, _) = person(&app, "ada").await;
    let changed = app
        .state
        .db
        .call(|c| Ok(c.execute("UPDATE audit_log SET action = 'nothing'", [])?))
        .await;
    assert!(changed.is_err(), "append-only");
    assert_eq!(
        entries(&app, &ada, "").await["entries"][0]["action"],
        "sign_in"
    );

    let now = app.state.now();
    let swept = |at: i64, days: u32| {
        app.state
            .db
            .call(move |c| Ok(orrery_cloud::routes::audit::sweep(c, at, days)?))
    };
    assert_eq!(swept(now + 400 * 86400, 0).await.unwrap(), 0, "0 keeps");
    assert_eq!(swept(now + 364 * 86400, 365).await.unwrap(), 0);
    assert_eq!(swept(now + 366 * 86400, 365).await.unwrap(), 2);

    person(&app, "bob").await;
    let left: i64 = app
        .state
        .db
        .call(|c| {
            c.execute("DELETE FROM accounts", [])?;
            Ok(c.query_row("SELECT COUNT(*) FROM audit_log", [], |r| r.get(0))?)
        })
        .await
        .unwrap();
    assert_eq!(left, 0, "closing the account takes its rows");
}
