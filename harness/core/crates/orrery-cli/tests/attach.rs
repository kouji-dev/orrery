//! `orrery attach` against a mock node that holds no session: the
//! connection is let in on none (`orrery-transport`
//! `channel::serve_node_only`), so where nobody can be asked which session
//! (`--json`, `-p`, a pipe) `attach` refuses naming the forms that work, and
//! exits 2, instead of streaming nothing and saying nothing.

mod common;

use std::sync::Arc;
use std::time::Duration;

use orrery_transport::listener::ws;
use orrery_transport::node::Sessions;

/// A node that holds no session and cannot start one: what `attach` sees on
/// a fresh container node before its first `sessions.new`.
fn empty_node() -> (tokio::runtime::Runtime, ws::WsServer) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a runtime");
    let server = runtime
        .block_on(ws::serve_node(
            "127.0.0.1:0".parse().expect("an address"),
            Arc::new(Sessions::new()),
            Duration::from_millis(10),
        ))
        .expect("the mock node listens");
    (runtime, server)
}

#[test]
fn attach_on_no_session_json_refuses_naming_the_forms_and_exits_2() {
    let (_runtime, server) = empty_node();
    let url = format!("http://{}", server.addr());
    let out = common::orrery(&["--json".into(), "attach".into(), url.clone()]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let lines = common::jsonl(&out.stdout);
    assert_eq!(lines.len(), 1, "one JSON refusal on stdout: {lines:?}");
    let body = &lines[0];
    assert_eq!(body["reason"], "no_session", "{body}");
    assert!(
        body["refused"]
            .as_str()
            .is_some_and(|r| r.contains("holds no session")),
        "{body}"
    );
    let hows: Vec<&str> = body["accepted"]
        .as_array()
        .expect("accepted forms")
        .iter()
        .filter_map(|f| f["how"].as_str())
        .collect();
    assert!(
        hows.iter()
            .any(|h| h.contains(&url) && h.contains("session=new")),
        "{hows:?}"
    );
    assert!(
        hows.iter()
            .any(|h| h.contains("orrery attach <machine>/<session>")),
        "{hows:?}"
    );
}

#[test]
fn attach_on_no_session_with_a_prompt_refuses_in_words_and_exits_2() {
    let (_runtime, server) = empty_node();
    let url = format!("http://{}", server.addr());
    let out = common::orrery(&["attach".into(), url, "-p".into(), "hello".into()]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("holds no session"), "{err}");
    assert!(err.contains("session=new"), "{err}");
    assert!(err.contains("orrery attach <session> | new"), "{err}");
}
