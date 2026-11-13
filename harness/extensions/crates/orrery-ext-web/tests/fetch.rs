//! `web.fetch` through the mock broker: what it asks for, what it returns, and
//! what it refuses. No network: every response is declared by the test.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::testing::{BrokerCall, TestHarness, load_for_test};
use orrery_ext_api::{
    BrokerError, BrokerFacade, BrokerResult, NativeExtension, NetRequest, NetResponse,
};
use orrery_ext_web::{MANIFEST, WebTools};
use orrery_proto::{LoadOutcome, Outcome};
use serde_json::{Value, json};

fn page(content_type: &str, body: &[u8]) -> NetResponse {
    NetResponse {
        status: 200,
        headers: vec![("Content-Type".to_owned(), content_type.to_owned())],
        body: body.to_vec(),
    }
}

async fn call(harness: &TestHarness, input: Value) -> Outcome {
    WebTools::new()
        .call("fetch", input, &harness.ctx("fetch"))
        .await
        .expect("carried")
}

fn value(out: &Outcome) -> &Value {
    match out {
        Outcome::Ok { value: Some(v), .. } => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_manifest_loads_with_its_net_grant() {
    let harness = load_for_test(MANIFEST, &["net"]).expect("loads");
    assert!(
        matches!(harness.load_outcome(), LoadOutcome::Ok { .. }),
        "{:?}",
        harness.load_outcome()
    );
}

#[tokio::test]
async fn an_html_page_comes_back_as_text_with_its_links() {
    let harness = load_for_test(MANIFEST, &["net"]).expect("loads");
    harness.broker.add_fetch_response(
        "https://docs.test/guide/",
        page(
            "text/html; charset=utf-8",
            b"<html><script>steal()</script><h1>Guide</h1>\
              <p>Read <a href=\"intro\">the intro</a> &amp; more.</p></html>",
        ),
    );
    let out = call(&harness, json!({ "url": "https://docs.test/guide/" })).await;
    let v = value(&out);
    assert_eq!(
        v["text"],
        "Guide\nRead the intro (https://docs.test/guide/intro) & more."
    );
    assert_eq!(v["truncated"], false);
    assert!(matches!(
        harness.recorded().as_slice(),
        [BrokerCall::Fetch { method, allowed: true, .. }] if method == "GET"
    ));
}

#[tokio::test]
async fn json_comes_back_as_is() {
    let harness = load_for_test(MANIFEST, &["net"]).expect("loads");
    harness
        .broker
        .add_fetch_response("https://api.test/x", page("application/json", b"{\"a\":1}"));
    let out = call(&harness, json!({ "url": "https://api.test/x" })).await;
    assert_eq!(value(&out)["text"], "{\"a\":1}");
}

#[tokio::test]
async fn the_cap_cuts_the_body_and_says_so() {
    let harness = load_for_test(MANIFEST, &["net"]).expect("loads");
    harness
        .broker
        .add_fetch_response("https://a.test/big", page("text/plain", &[b'x'; 100]));
    let out = call(
        &harness,
        json!({ "url": "https://a.test/big", "max_bytes": 10 }),
    )
    .await;
    let v = value(&out);
    assert_eq!(v["truncated"], true);
    let text = v["text"].as_str().unwrap();
    assert!(text.starts_with("xxxxxxxxxx\n\n[cut:"), "{text}");
    assert!(text.contains("first 10 bytes"), "{text}");
}

#[tokio::test]
async fn a_binary_type_gives_its_type_and_size_only() {
    let harness = load_for_test(MANIFEST, &["net"]).expect("loads");
    harness
        .broker
        .add_fetch_response("https://a.test/logo.png", page("image/png", &[0, 1, 2, 3]));
    let out = call(&harness, json!({ "url": "https://a.test/logo.png" })).await;
    let v = value(&out);
    assert_eq!(v["content_type"], "image/png");
    assert_eq!(v["bytes"], 4);
    assert!(v.get("text").is_none());
}

#[tokio::test]
async fn a_redirect_to_another_origin_names_where_it_goes() {
    let harness = load_for_test(MANIFEST, &["net"]).expect("loads");
    harness.broker.add_fetch_response(
        "http://a.test/old",
        NetResponse {
            status: 301,
            headers: vec![("location".to_owned(), "https://b.test/new".to_owned())],
            body: Vec::new(),
        },
    );
    let out = call(&harness, json!({ "url": "http://a.test/old" })).await;
    assert_eq!(value(&out)["location"], "https://b.test/new");
}

#[tokio::test]
async fn other_schemes_are_refused_before_the_broker_is_asked() {
    let harness = load_for_test(MANIFEST, &["net"]).expect("loads");
    for url in ["file:///etc/passwd", "ftp://a.test/", "data:text/plain,hi"] {
        let out = call(&harness, json!({ "url": url })).await;
        assert!(
            matches!(&out, Outcome::Failed { code, .. } if code == "unsupported_scheme"),
            "{out:?}"
        );
    }
    assert!(harness.recorded().is_empty());
}

/// The session's broker with no `net` rule: the closed default.
struct NoNetRule;

#[async_trait]
impl BrokerFacade for NoNetRule {
    async fn fetch(&self, _req: NetRequest) -> BrokerResult<NetResponse> {
        Err(BrokerError::denied(
            "no rule allows `net(domain: a.test)` for `agent`",
        ))
    }
}

#[tokio::test]
async fn with_no_net_rule_the_denial_names_the_rule_that_allows_it() {
    let harness = load_for_test(MANIFEST, &["net"]).expect("loads");
    let mut ctx = harness.ctx("fetch");
    ctx.broker = Arc::new(NoNetRule);
    let out = WebTools::new()
        .call("fetch", json!({ "url": "https://a.test:8443/x" }), &ctx)
        .await
        .expect("carried");
    match out {
        Outcome::Denied { reason, .. } => {
            assert!(
                reason.contains("allow = [\"net(domain: a.test)\"]"),
                "{reason}"
            );
            assert!(reason.contains("ask = [\"net(domain: *)\"]"), "{reason}");
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn without_a_net_grant_the_fetch_is_denied() {
    let harness = load_for_test(MANIFEST, &[]).expect("loads");
    let out = call(&harness, json!({ "url": "https://a.test/" })).await;
    assert!(matches!(out, Outcome::Denied { .. }), "{out:?}");
    assert!(matches!(
        harness.recorded().as_slice(),
        [BrokerCall::Fetch { allowed: false, .. }]
    ));
}
