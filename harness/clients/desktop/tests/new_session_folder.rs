//! Audit A27: New session opened by a key or Commands lands in the folder in front now, not the one in front at the
//! last save (`shown` in config-ade.toml), over the host's own store (`common/sessions.rs` `HostFile`).

use crate::common;
use crate::common::sessions as store;

use common::*;
use nsh_testing::Headless;
use serde_json::json;
use store::*;

/// alpha (a1) was in front at the last save; beta (b1) is open too. Both sessions run.
const FILE: &str = r#"
[[folders]]
name = "alpha"
open = true
shown = true
[[folders]]
name = "beta"
open = true
[[sessions]]
name = "a1"
folder = "alpha"
[[sessions]]
name = "b1"
folder = "beta"
[[tabs]]
panes = ["a1"]
shown = true
[[tabs]]
panes = ["b1"]
shown = true
"#;

fn open() -> (Node, HostFile, Headless) {
    let node = Node::new();
    let kept = |id: &str, name: &str, dir: &str| {
        let mut t = agent(id, name, dir, "running");
        t["started"] = json!(-1);
        t
    };
    node.terminals(json!([
        kept("t-01", "a1", "C:/p/a"),
        kept("t-02", "b1", "C:/p/b")
    ]));
    let host = HostFile::new(&node, FILE);
    let app = start(&node);
    (node, host, app)
}

/// beta brought in front, then the leader's `t`: Create saves the session in beta.
#[test]
fn the_leader_key_opens_new_session_in_the_folder_in_front_now() {
    let (node, _host, mut app) = open();
    app.wait_for("label:Pane a1").unwrap();
    app.press("id:folder-tab:beta").unwrap();
    app.wait_for("label:Pane b1").unwrap();
    app.send_host_event("leader", json!({ "key": null }))
        .unwrap();
    app.send_host_event("leader", json!({ "key": "t" }))
        .unwrap();
    app.wait_for("text:Create").unwrap();
    app.press("text:Create").unwrap();
    assert_eq!(
        node.wait_call(&mut app, "sessionSave", |_| true)["session"]["folder"],
        "beta"
    );
}
