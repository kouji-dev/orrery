//! Plan 40 W2.1: hooks register with a disposer, are found by name, and
//! interceptors come back in registration order.

use std::sync::Arc;

use orrery_ext_api::context::{ContextEdit, ContextSectionDecl, ContextView};
use orrery_ext_api::hooks::{
    CompactorHandler, ContextBuilderHandler, ContextSectionHandler, InterceptorHandler,
    McpConnectorHandler, MemoryHandler, ToolSelectorHandler,
};
use orrery_ext_api::intercept::{InterceptFilter, InterceptMode, InterceptRule};
use orrery_ext_api::offer::{ExtCtx, ExtRegistry};
use orrery_ext_api::wire::{CallAt, ToolSelection, VerdictWire};
use orrery_proto::{BranchId, Outcome, SessionId, ToolDescriptor};
use serde_json::{Value, json};

struct Pass;
#[async_trait::async_trait]
impl InterceptorHandler for Pass {
    async fn run(&self, _at: &CallAt, _payload: Value) -> VerdictWire {
        VerdictWire::Continue
    }
}
#[async_trait::async_trait]
impl ContextBuilderHandler for Pass {
    async fn build(&self, _at: &CallAt, _view: ContextView) -> Vec<ContextEdit> {
        Vec::new()
    }
}
#[async_trait::async_trait]
impl ContextSectionHandler for Pass {
    async fn render(&self, _at: &CallAt) -> Option<String> {
        Some("now".into())
    }
}
#[async_trait::async_trait]
impl MemoryHandler for Pass {
    async fn save(&self, _at: &CallAt, _text: &str, _scope: &str) -> Result<String, String> {
        Ok("m1".into())
    }
    async fn search(
        &self,
        _at: &CallAt,
        _query: &str,
        _scope: Option<&str>,
    ) -> Result<Vec<Value>, String> {
        Ok(vec![json!("hit")])
    }
    async fn forget(&self, _at: &CallAt, _id: &str) -> Result<(), String> {
        Ok(())
    }
}
#[async_trait::async_trait]
impl CompactorHandler for Pass {
    async fn compact(
        &self,
        _at: &CallAt,
        plan: Value,
        _upto: Option<String>,
        _focus: Option<String>,
        _instructions: Option<String>,
    ) -> Result<Value, String> {
        Ok(plan)
    }
}
#[async_trait::async_trait]
impl ToolSelectorHandler for Pass {
    async fn select(&self, _at: &CallAt, _visible: &[ToolDescriptor]) -> ToolSelection {
        ToolSelection::default()
    }
}
#[async_trait::async_trait]
impl McpConnectorHandler for Pass {
    async fn connect(&self, _server: &Value) -> Result<String, String> {
        Ok("link".into())
    }
    async fn tools(&self, _link: &str) -> Result<Vec<ToolDescriptor>, String> {
        Ok(Vec::new())
    }
    async fn call(&self, _link: &str, _tool: &str, _input: Value, _at: &CallAt) -> Outcome {
        Outcome::Failed {
            code: "offline".into(),
            message: "no server".into(),
        }
    }
}

fn at() -> CallAt {
    CallAt::new(SessionId::new(), BranchId::new(), "main")
}

fn rewrite(ctx: &ExtCtx, name: &str, phase: &str) -> orrery_ext_api::offer::Disposer {
    ctx.interceptor(
        name,
        phase,
        InterceptMode::Rewrite,
        InterceptFilter::default(),
        Arc::new(Pass),
    )
    .unwrap()
}

#[test]
fn interceptors_come_back_in_registration_order_across_extensions() {
    let reg = ExtRegistry::new();
    let a = ExtCtx::new(reg.clone(), "a", json!({}));
    let b = ExtCtx::new(reg.clone(), "b", json!({}));
    // `b` registers first: order is registration, not extension name.
    rewrite(&b, "first", "tool.before").keep();
    rewrite(&a, "second", "tool.before").keep();
    let third = rewrite(&b, "third", "tool.before");
    rewrite(&a, "elsewhere", "tool.after").keep();
    let order: Vec<(String, String)> = reg
        .interceptors_at("tool.before")
        .into_iter()
        .map(|i| (i.ext, i.name))
        .collect();
    assert_eq!(
        order,
        [
            ("b".into(), "first".into()),
            ("a".into(), "second".into()),
            ("b".into(), "third".into())
        ]
    );
    third.dispose();
    assert_eq!(reg.interceptors_at("tool.before").len(), 2);
    assert_eq!(reg.interceptors_at("tool.after")[0].name, "elsewhere");
    reg.unload("a");
    assert_eq!(reg.interceptors_at("tool.before")[0].name, "first");
    assert!(reg.interceptors_at("tool.after").is_empty());
}

#[test]
fn a_bad_point_a_misplaced_gate_and_a_taken_name_are_refused() {
    let reg = ExtRegistry::new();
    let ctx = ExtCtx::new(reg.clone(), "guard", json!({}));
    let bad = ctx
        .interceptor(
            "x",
            "turn.start",
            InterceptMode::Rewrite,
            InterceptFilter::default(),
            Arc::new(Pass),
        )
        .unwrap_err()
        .to_string();
    assert!(
        bad.contains("turn.start") && bad.contains("tool.before"),
        "{bad}"
    );
    let gate = ctx
        .interceptor(
            "x",
            "tool.after",
            InterceptMode::Gate,
            InterceptFilter::default(),
            Arc::new(Pass),
        )
        .unwrap_err()
        .to_string();
    assert!(gate.contains("rewrite"), "{gate}");
    ctx.interceptor(
        "x",
        "tool.before",
        InterceptMode::Gate,
        InterceptFilter::default(),
        Arc::new(Pass),
    )
    .unwrap()
    .keep();
    assert!(
        ctx.interceptor(
            "x",
            "tool.after",
            InterceptMode::Rewrite,
            InterceptFilter::default(),
            Arc::new(Pass)
        )
        .is_err()
    );
}

#[test]
fn rules_register_in_order_and_dispose() {
    let reg = ExtRegistry::new();
    let ctx = ExtCtx::new(reg.clone(), "guard", json!({}));
    let off = ctx
        .intercept_rule(InterceptRule::Refuse {
            tools: vec!["builtin.web*".into()],
            reason: "offline".into(),
        })
        .unwrap();
    ctx.intercept_rule(InterceptRule::Default {
        tool: "builtin.bash".into(),
        pointer: "/timeout".into(),
        value: json!(30),
    })
    .unwrap()
    .keep();
    let rules = reg.intercept_rules();
    assert_eq!(rules.len(), 2);
    assert!(matches!(rules[0].1, InterceptRule::Refuse { .. }));
    off.dispose();
    assert!(matches!(
        reg.intercept_rules()[..],
        [(_, InterceptRule::Default { .. })]
    ));
}

#[tokio::test]
async fn every_hook_is_found_by_name_and_a_miss_names_what_exists() {
    let reg = ExtRegistry::new();
    let ctx = ExtCtx::new(reg.clone(), "kit", json!({}));
    ctx.context_builder("lean", Arc::new(Pass)).unwrap().keep();
    ctx.memory("notes", Arc::new(Pass)).unwrap().keep();
    ctx.compactor("brief", Arc::new(Pass)).unwrap().keep();
    ctx.tool_selector("few", Arc::new(Pass)).unwrap().keep();
    ctx.mcp_connector("remote", Arc::new(Pass)).unwrap().keep();
    assert!(ctx.memory("notes", Arc::new(Pass)).is_err(), "taken");

    assert!(reg.context_builder("lean").is_ok() && reg.context_builder("kit.lean").is_ok());
    assert_eq!(reg.context_builder("fat").err().unwrap(), ["kit.lean"]);
    let memory = reg.memory("notes").ok().unwrap();
    assert_eq!(memory.save(&at(), "x", "project").await.unwrap(), "m1");
    assert!(
        memory.recall(&at(), "x").await.unwrap().is_empty(),
        "recall defaults to nothing"
    );
    assert_eq!(reg.memory("other.notes").err().unwrap(), ["kit.notes"]);
    assert_eq!(
        reg.compactor("brief")
            .ok()
            .unwrap()
            .compact(&at(), json!(1), None, None, None)
            .await
            .unwrap(),
        json!(1)
    );
    assert_eq!(reg.compactor("long").err().unwrap(), ["kit.brief"]);
    assert!(reg.tool_selector("few").is_ok());
    assert_eq!(reg.tool_selector("all").err().unwrap(), ["kit.few"]);
    let mcp = reg.mcp_connector("remote").ok().unwrap();
    assert!(mcp.prompts("link").await.unwrap().is_empty());
    assert_eq!(reg.mcp_connector("local").err().unwrap(), ["kit.remote"]);

    // Two extensions with the same name: the short name is ambiguous.
    let other = ExtCtx::new(reg.clone(), "zed", json!({}));
    other.memory("notes", Arc::new(Pass)).unwrap().keep();
    assert_eq!(
        reg.memory("notes").err().unwrap(),
        ["kit.notes", "zed.notes"]
    );
    assert!(reg.memory("zed.notes").is_ok());
}

#[tokio::test]
async fn a_section_needs_a_state_key_or_a_handler() {
    let reg = ExtRegistry::new();
    let ctx = ExtCtx::new(reg.clone(), "todo", json!({}));
    let none = ctx
        .context_section(ContextSectionDecl::new("clock"), None)
        .unwrap_err()
        .to_string();
    assert!(none.contains("clock") && none.contains("handler"), "{none}");
    ctx.context_section(ContextSectionDecl::from_state("items", "items"), None)
        .unwrap()
        .keep();
    let clock = ctx
        .context_section(ContextSectionDecl::new("clock"), Some(Arc::new(Pass)))
        .unwrap();
    assert!(
        ctx.context_section(ContextSectionDecl::new("clock"), Some(Arc::new(Pass)))
            .is_err(),
        "taken"
    );
    let sections = reg.sections();
    assert_eq!(sections.len(), 2);
    let (_, _, handler) = sections.iter().find(|s| s.1.name == "clock").unwrap();
    assert_eq!(
        handler.as_ref().unwrap().render(&at()).await.as_deref(),
        Some("now")
    );
    clock.dispose();
    assert_eq!(reg.sections()[0].1.from_state.as_deref(), Some("items"));
}
