//! Plan 27 go/no-go, invariant 8 on the path that runs: a workflow step's
//! agent with a narrower declaration gets the parent's scope **bound** to it.
//! Before plan 27 this path cloned the parent's scope whatever was declared.

use std::path::Path;

use orrery_harness::{Harness, ResolvedConfig};
use orrery_proto::{Aspect, Capability, GrantSpec, RoleAgentDef};
use tokio_util::sync::CancellationToken;

#[test]
fn a_declared_agent_is_clamped_to_its_declaration() {
    let dir = tempfile::tempdir().unwrap();
    let stream = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams/text-turn.jsonl");
    let harness = Harness::build(ResolvedConfig::fixture(dir.path(), vec![stream])).unwrap();
    let steps = harness
        .steps(CancellationToken::new())
        .with_definitions(vec![
            RoleAgentDef::named("reviewer")
                .seeing(["builtin.read"])
                .asking(GrantSpec {
                    capabilities: Some(vec![Capability::all(Aspect::Read)]),
                    consent: None,
                }),
        ]);

    let bound = steps.scope_for("reviewer");
    assert_eq!(bound.tools, vec!["builtin.read".to_owned()]);
    assert!(
        bound
            .grant
            .capabilities
            .iter()
            .all(|c| c.aspect == Aspect::Read),
        "only what it asked for, out of what the parent had: {:?}",
        bound.grant
    );
    assert!(!bound.grant.capabilities.is_empty(), "read survives");

    // Undeclared: exactly the parent's.
    let plain = steps.scope_for("executor");
    assert_eq!(plain.tools, harness.scope().tools);
    assert_eq!(plain.grant, harness.scope().grant);
}
