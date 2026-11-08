//! Decision 0073: the Rust SDK has every call `harness/protocol/context-api.json`
//! marks `extension: true`. A process guest's `ExtCtx` is `orrery-ext-api`'s;
//! what crosses the wire is this crate's, so each call is checked against
//! the source that sends it.

use serde_json::Value;

/// This crate's source, where each call is sent or answered.
const SOURCE: &[&str] = &[
    include_str!("../src/lib.rs"),
    include_str!("../src/agents.rs"),
    include_str!("../src/broker.rs"),
    include_str!("../src/calls.rs"),
    include_str!("../src/grader.rs"),
    include_str!("../src/guest.rs"),
    include_str!("../src/hooks.rs"),
    include_str!("../src/host.rs"),
    include_str!("../src/workflow.rs"),
];

/// Call name → what in the source proves it is bound.
const BINDING: &[(&str, &str)] = &[
    // The guest's own keys live in its local registry; writes are mirrored up.
    ("state.get", "state_read"),
    ("state.set", "wire::STATE_SET"),
    ("agents.spawn", "wire::AGENTS_SPAWN"),
    ("agents.join", "wire::AGENTS_JOIN"),
    ("agents.list", "wire::AGENTS_LIST"),
    ("agents.limit", "wire::AGENTS_LIMIT"),
    ("agents.children", "wire::AGENTS_CHILDREN"),
    ("agents.inspect", "wire::AGENTS_INSPECT"),
    ("agents.message", "wire::AGENTS_MESSAGE"),
    ("agents.stop", "wire::AGENTS_STOP"),
    ("person.ask", "wire::PERSON_ASK"),
    ("config.get", "pub fn config_get"),
    ("broker.list", "wire::BROKER_LIST"),
    ("broker.read", "wire::BROKER_READ"),
    ("broker.write", "wire::BROKER_WRITE"),
    ("broker.spawn", "wire::BROKER_SPAWN"),
    ("broker.check", "wire::BROKER_CHECK"),
    ("broker.fetch", "wire::BROKER_FETCH"),
    ("broker.fetchStream", "wire::BROKER_FETCH_STREAM"),
    ("broker.credential", "wire::BROKER_CREDENTIAL"),
    ("broker.hasCredential", "wire::BROKER_HAS_CREDENTIAL"),
    ("session.read", "wire::SESSION_READ"),
    ("judge.complete", "wire::JUDGE_COMPLETE"),
    ("ext.call", "wire::EXT_CALL"),
    ("ext.register", "wire::EXT_REGISTER"),
    ("ext.unregister", "wire::EXT_UNREGISTER"),
    ("ui.surface", "wire::UI_SURFACE"),
    ("provider.event", "wire::PROVIDER_EVENT"),
    ("workflow.step", "wire::WORKFLOW_STEP"),
    // Plan 40: the host's facades on the guest's registry, each a request.
    ("ui.notify", "wire::UI_NOTIFY"),
    ("ui.status", "wire::UI_STATUS"),
    ("ui.show", "wire::UI_SHOW"),
    ("ui.hide", "wire::UI_HIDE"),
    // Plan 42 W2.6: code mode (decision 0092 §3).
    ("ui.data", "wire::UI_DATA"),
    ("session.info", "wire::SESSION_INFO"),
    ("session.append", "wire::SESSION_APPEND"),
    ("model.complete", "wire::MODEL_COMPLETE"),
    ("model.list", "wire::MODEL_LIST"),
    ("run.send", "wire::RUN_SEND"),
    ("run.status", "wire::RUN_STATUS"),
    ("timer.set", "wire::TIMER_SET"),
    ("timer.cancel", "wire::TIMER_CANCEL"),
    ("tools.hide", "wire::TOOLS_HIDE"),
    ("tools.show", "wire::TOOLS_SHOW"),
];

/// Host → guest hooks this crate answers: each method's constant is in the
/// source that dispatches it.
const HOOKS: &[&str] = &[
    "wire::INTERCEPTOR_RUN",
    "wire::DRIVER_AFTER_TASK",
    "wire::CONTEXT_BUILD",
    "wire::CONTEXT_SECTION",
    "wire::MEMORY_SAVE",
    "wire::MEMORY_SEARCH",
    "wire::MEMORY_FORGET",
    "wire::MEMORY_RECALL",
    "wire::COMPACTOR_COMPACT",
    "wire::CONTEXT_TOP",
    "wire::TOOLS_SELECT",
    "wire::MCP_CONNECT",
    "wire::MCP_TOOLS",
    "wire::MCP_CALL",
    "wire::MCP_PROMPTS",
    "wire::MCP_RESOURCES",
    "wire::MCP_DISCONNECT",
    "wire::MODEL_EVENT",
    "wire::TIMER_FIRED",
    "wire::UI_EVENT",
];

/// Listed, not in the Rust SDK yet: the gap, in the open. Implement one
/// (its `wire::AREA_VERB` appears in the source) → move it to `BINDING`.
const EXPECTED_MISSING: &[&str] = &[
    // A guest's watch and bus reach its local registry only, not the run's.
    "state.watch",
    "state.unwatch",
    "events.subscribe",
    "events.unsubscribe",
];

/// `broker.fetchStream` → `wire::BROKER_FETCH_STREAM`.
fn wire_const(name: &str) -> String {
    let mut out = String::from("wire::");
    for c in name.chars() {
        match c {
            '.' => out.push('_'),
            c if c.is_ascii_uppercase() => {
                out.push('_');
                out.push(c);
            }
            c => out.push(c.to_ascii_uppercase()),
        }
    }
    out
}

fn in_source(needle: &str) -> bool {
    SOURCE.iter().any(|s| s.contains(needle))
}

fn extension_calls() -> Vec<String> {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../protocol/context-api.json"
    ))
    .expect("the file is in the tree");
    let doc: Value = serde_json::from_str(&text).expect("it is JSON");
    doc["calls"]
        .as_array()
        .expect("a list of calls")
        .iter()
        .filter(|c| c["extension"] == Value::Bool(true))
        .map(|c| c["name"].as_str().expect("a name").to_owned())
        .collect()
}

#[test]
fn the_rust_sdk_binds_every_extension_call() {
    let listed = extension_calls();
    for name in &listed {
        if EXPECTED_MISSING.contains(&name.as_str()) {
            let wire = wire_const(name);
            assert!(
                !in_source(&wire),
                "`{name}` is bound now ({wire}): move it from EXPECTED_MISSING to BINDING"
            );
            continue;
        }
        let Some((_, proof)) = BINDING.iter().find(|(n, _)| n == name) else {
            panic!(
                "`{name}` is in context-api.json but not in orrery-ext-sdk (add it, then to BINDING)"
            );
        };
        assert!(
            in_source(proof),
            "`{name}`: `{proof}` is not in orrery-ext-sdk's source"
        );
    }
    for name in BINDING
        .iter()
        .map(|(n, _)| *n)
        .chain(EXPECTED_MISSING.iter().copied())
    {
        assert!(
            listed.iter().any(|l| l == name),
            "`{name}` is bound but context-api.json does not list it for an extension"
        );
    }
}

#[test]
fn the_rust_sdk_answers_every_hook() {
    for hook in HOOKS {
        assert!(
            in_source(hook),
            "`{hook}` is not answered in orrery-ext-sdk's source"
        );
    }
}

#[test]
fn wire_const_follows_the_naming_rule() {
    assert_eq!(
        wire_const("broker.fetchStream"),
        "wire::BROKER_FETCH_STREAM"
    );
    assert_eq!(wire_const("agents.spawn"), "wire::AGENTS_SPAWN");
}
