//! A network or device path is refused before it is resolved: resolving
//! `\\host\share` connects to `host`, and Windows may send the login hash.

#![cfg(windows)]

mod common;

use common::Workspace;
use orrery_policy::{PendingCall, PolicyBuilder, PolicyEngine, Verdict};
use orrery_proto::{Layer, Subject};

#[test]
fn a_network_or_device_path_is_refused_whatever_the_rules() {
    let ws = Workspace::new();
    let engine = PolicyEngine::new(
        PolicyBuilder::new(ws.root())
            .layer_toml(
                "[permissions]\nallow = [\"read(*)\", \"write(*)\"]\n",
                "project.toml",
                Layer::Project,
                false,
            )
            .unwrap()
            .build()
            .unwrap(),
    );
    for path in [
        r"\\evil.example\s\a",
        "//evil.example/s/a",
        r"\\?\UNC\evil.example\s\a",
        r"\\.\pipe\x",
        "//?//UNC/evil.example/s/a",
        "//?/C:/../UNC/evil.example/s/a",
        r"\\?\C:\..\UNC\evil.example\s\a",
    ] {
        let explained = engine.explain(&PendingCall::read(path), &Subject::Agent);
        assert_eq!(explained.verdict, Verdict::Deny, "{path}");
        assert!(
            explained.reason.contains("network or device path"),
            "{}",
            explained.reason
        );
    }
    assert_eq!(
        engine
            .explain(&PendingCall::read("a.txt"), &Subject::Agent)
            .verdict,
        Verdict::Allow
    );
    // A path that starts with `./` is below the workspace, whatever follows.
    let below = orrery_policy::r#match::normalise_path(".///evil.example/s/a", ws.root());
    let wanted = orrery_policy::r#match::normalise_path("evil.example/s/a", ws.root());
    assert_eq!(below, wanted);
    assert!(!orrery_policy::r#match::is_network_or_device(
        r"\\?\C:\work\a.txt"
    ));
}
