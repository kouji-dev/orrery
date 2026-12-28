//! A session that ended starts nothing again.

use std::path::Path;

use orrery_harness::{Harness, Installed, ResolvedConfig};
use orrery_mcp::{ServerSpec, transport::StdioSpec};

/// An install still running when its session ends reads the tools again once
/// it is done, which would start the MCP servers.
#[test]
fn an_ended_session_does_not_start_its_mcp_servers_again() {
    let dir = tempfile::tempdir().expect("a workspace");
    let stream = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams/text-turn.jsonl");
    let config = ResolvedConfig::fixture(dir.path(), vec![stream]);
    let harness = Harness::build(config).expect("a harness");
    let reload = |name: &str| {
        let server = ServerSpec::stdio(
            name,
            StdioSpec::new("no-such-program"),
            orrery_proto::Layer::User,
        );
        harness.block_on(harness.reload_tools(Installed::default(), vec![server], false))
    };
    assert!(
        reload("one").is_some(),
        "while it lives, a change is applied"
    );
    harness.block_on(harness.stop_processes());
    assert!(reload("two").is_none(), "once it ended, none is");
}
