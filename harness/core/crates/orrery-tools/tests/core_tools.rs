//! Decision 0080 §7-8: core's memory tools and `context.compact`, dispatched
//! through the seam the harness binds.

mod common;

use std::sync::Arc;

use async_trait::async_trait;
use common::wide_scope;
use orrery_proto::{CallId, Outcome, Subject, ToolRef};
use orrery_tools::{
    CallCtx, CompactRequest, CompactTool, CoreTools, MemoryHit, MemoryTools, Registry, ToolBudget,
    UnavailableHost,
};
use serde_json::json;

struct Mem;

#[async_trait]
impl MemoryTools for Mem {
    async fn save(&self, _: &CallCtx, text: String, scope: String) -> Result<String, String> {
        Ok(format!("{scope}:{text}"))
    }
    async fn search(&self, _: &CallCtx, query: String, _: Option<String>) -> Result<Vec<MemoryHit>, String> {
        Ok(vec![MemoryHit { id: "1".into(), text: query, scope: "project".into() }])
    }
    async fn forget(&self, _: &CallCtx, _: String) -> Result<(), String> {
        Err("no such memory".into())
    }
}

struct Compact;

#[async_trait]
impl CompactTool for Compact {
    async fn compact(&self, _: &CallCtx, r: CompactRequest) -> Result<String, String> {
        Ok(format!("kept {}", r.focus.unwrap_or_default()))
    }
}

fn setup() -> (Registry, Arc<CoreTools>) {
    let core = Arc::new(CoreTools::new());
    let mut reg = Registry::with_host(core.host(Arc::new(UnavailableHost))).with_offer(core.clone());
    CoreTools::register(&mut reg);
    (reg, core)
}

fn ctx() -> CallCtx {
    CallCtx::new(CallId::new(), Subject::Agent, wide_scope(), ToolBudget::new(1_000, 1 << 16))
}

async fn call(reg: &Registry, tool: &str, input: serde_json::Value) -> Outcome {
    let r#ref: ToolRef = tool.parse().expect("valid");
    reg.dispatch(&r#ref, input, ctx()).await.expect("dispatches")
}

#[tokio::test]
async fn bound_memory_answers_and_is_offered() {
    let (reg, core) = setup();
    core.bind_memory(Some(Arc::new(Mem)));
    let names: Vec<String> = reg.visible(&wide_scope()).into_iter().map(|d| d.name).collect();
    assert!(names.contains(&"save".to_owned()) && names.contains(&"forget".to_owned()), "{names:?}");

    let saved = call(&reg, "memory.save", json!({ "text": "t", "scope": "project" })).await;
    assert_eq!(saved, Outcome::Ok { surface: None, value: Some(json!({ "id": "project:t" })) });

    let forgot = call(&reg, "memory.forget", json!({ "id": "9" })).await;
    assert!(matches!(forgot, Outcome::Failed { ref code, .. } if code == "memory"), "{forgot:?}");
}

#[tokio::test]
async fn unbound_memory_fails_with_the_fix() {
    let (reg, _) = setup();
    let out = call(&reg, "memory.search", json!({ "query": "q" })).await;
    assert!(
        matches!(&out, Outcome::Failed { code, message } if code == "unbound" && message.contains("memory =")),
        "{out:?}"
    );
}

#[tokio::test]
async fn bad_scope_is_refused_at_the_boundary() {
    let (reg, core) = setup();
    core.bind_memory(Some(Arc::new(Mem)));
    let out = call(&reg, "memory.save", json!({ "text": "t", "scope": "galaxy" })).await;
    assert!(matches!(&out, Outcome::Failed { code, .. } if code == "invalid-input"), "{out:?}");
}

#[tokio::test]
async fn compact_passes_its_request() {
    let (reg, core) = setup();
    core.bind_compact(Some(Arc::new(Compact)));
    let out = call(&reg, "context.compact", json!({ "focus": "paths" })).await;
    assert_eq!(out, Outcome::Ok { surface: None, value: Some(json!("kept paths")) });
}

#[tokio::test]
async fn search_tool_answers_names_and_descriptions() {
    let (reg, core) = setup();
    // Nothing searchable this turn: an empty answer, never an error.
    core.begin_turn("test", &orrery_tools::Offer::default());
    let out = call(&reg, "tools.search", json!({ "query": "anything" })).await;
    assert_eq!(out, Outcome::Ok { surface: None, value: Some(json!({ "tools": [] })) });
}
