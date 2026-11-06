//! Hooks the host asks a process extension to answer (plan 40 W3.4):
//! interceptors (decision 0081), drivers (0078), a context builder and
//! sections (0080), memory and compactors (0080), a tool selector (0082) and
//! an MCP connector (0084). Each is answered from the guest's own registry,
//! by the name its `HookWire` gave; [`wire_of`] is what the host is told.

use std::collections::BTreeSet;

use orrery_ext_api::intercept::PHASES;
use orrery_ext_api::offer::{Caller, ExtRegistry, OfferEvent};
use orrery_ext_api::wire::{self, HookWire};
use orrery_jsonrpc::RpcError;
use serde_json::Value;

use crate::guest::params;

fn none(ext: &str, what: &str, name: &str) -> RpcError {
    RpcError::invalid_params(format!("`{ext}` has no {what} `{name}`"))
}

fn reply(value: impl serde::Serialize) -> Result<Value, RpcError> {
    serde_json::to_value(value).map_err(|e| RpcError::internal(e.to_string()))
}

/// `<ext>.<name>`: the guest's registry holds this extension only, and a
/// qualified name never matches another's.
fn qualified(ext: &str, name: &str) -> String {
    format!("{ext}.{name}")
}

/// Answer `method` if it is one of these hooks; `None` when it is not.
pub(crate) async fn answer(
    registry: &ExtRegistry,
    ext: &str,
    method: &str,
    p: Value,
) -> Option<Result<Value, RpcError>> {
    Some(match method {
        wire::INTERCEPTOR_RUN => interceptor(registry, ext, p).await,
        wire::DRIVER_AFTER_TASK => driver(registry, ext, p).await,
        wire::CONTEXT_BUILD => build(registry, ext, p).await,
        wire::CONTEXT_TOP => top(registry, ext, p).await,
        wire::CONTEXT_SECTION => section(registry, ext, p).await,
        wire::MEMORY_SAVE | wire::MEMORY_SEARCH | wire::MEMORY_FORGET | wire::MEMORY_RECALL => {
            memory(registry, ext, method, p).await
        }
        wire::COMPACTOR_COMPACT => compact(registry, ext, p).await,
        wire::TOOLS_SELECT => select(registry, ext, p).await,
        wire::MCP_CONNECT
        | wire::MCP_TOOLS
        | wire::MCP_CALL
        | wire::MCP_PROMPTS
        | wire::MCP_RESOURCES
        | wire::MCP_DISCONNECT => mcp(registry, ext, method, p).await,
        _ => return None,
    })
}

async fn interceptor(registry: &ExtRegistry, ext: &str, p: Value) -> Result<Value, RpcError> {
    let p: wire::InterceptorRunParams = params(p)?;
    let found = registry
        .interceptors_at(&p.phase)
        .into_iter()
        .find(|i| i.ext == ext && i.name == p.name)
        .ok_or_else(|| none(ext, &format!("interceptor at `{}`", p.phase), &p.name))?;
    let verdict = found.handler.run(&p.at, p.payload).await;
    reply(wire::InterceptorRunReply { verdict })
}

async fn driver(registry: &ExtRegistry, ext: &str, p: Value) -> Result<Value, RpcError> {
    let p: wire::DriverAfterTaskParams = params(p)?;
    let driver = registry
        .driver(&qualified(ext, &p.name))
        .map_err(|_| none(ext, "driver", &p.name))?;
    let next = driver
        .after_task_at(&p.at, &p.last, p.tasks)
        .await
        .map(orrery_proto::UserInput::text);
    reply(wire::DriverAfterTaskReply { next })
}

async fn build(registry: &ExtRegistry, ext: &str, p: Value) -> Result<Value, RpcError> {
    let p: wire::ContextBuildParams = params(p)?;
    let builder = registry
        .context_builder(&qualified(ext, &p.name))
        .map_err(|_| none(ext, "context builder", &p.name))?;
    reply(wire::ContextBuildReply {
        edits: builder.build(&p.at, p.view).await,
    })
}

async fn top(registry: &ExtRegistry, ext: &str, p: Value) -> Result<Value, RpcError> {
    let p: wire::ContextTopParams = params(p)?;
    let builder = registry
        .context_builder(&qualified(ext, &p.name))
        .map_err(|_| none(ext, "context builder", &p.name))?;
    let at = p.at.clone();
    reply(wire::ContextTopReply {
        sections: builder.top(&at, p).await,
    })
}

async fn section(registry: &ExtRegistry, ext: &str, p: Value) -> Result<Value, RpcError> {
    let p: wire::ContextSectionParams = params(p)?;
    let (_, decl, handler) = registry
        .sections()
        .into_iter()
        .find(|(e, d, _)| e == ext && d.name == p.name)
        .ok_or_else(|| none(ext, "context section", &p.name))?;
    let text = match (handler, decl.from_state) {
        (Some(handler), _) => handler.render(&p.at).await,
        // Read from state: the host reads its own copy, but answers the same if asked.
        (None, Some(key)) => registry
            .state_read(&Caller::Own(ext.to_owned()), ext, &key)
            .ok()
            .filter(|v| !v.is_null())
            .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned)),
        (None, None) => None,
    };
    reply(wire::ContextSectionReply { text })
}

async fn memory(
    registry: &ExtRegistry,
    ext: &str,
    method: &str,
    p: Value,
) -> Result<Value, RpcError> {
    let name = p
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let memory = registry
        .memory(&qualified(ext, &name))
        .map_err(|_| none(ext, "memory", &name))?;
    let failed = |e: String| RpcError::internal(e);
    match method {
        wire::MEMORY_SAVE => {
            let p: wire::MemorySaveParams = params(p)?;
            let id = memory
                .save(&p.at, &p.text, &p.scope)
                .await
                .map_err(failed)?;
            reply(wire::MemorySaveReply { id })
        }
        wire::MEMORY_FORGET => {
            let p: wire::MemoryForgetParams = params(p)?;
            memory.forget(&p.at, &p.id).await.map_err(failed)?;
            Ok(Value::Object(Default::default()))
        }
        _ => {
            let p: wire::MemorySearchParams = params(p)?;
            let entries = if method == wire::MEMORY_RECALL {
                memory.recall(&p.at, &p.query).await
            } else {
                memory.search(&p.at, &p.query, p.scope.as_deref()).await
            }
            .map_err(failed)?;
            reply(wire::MemoryEntriesReply { entries })
        }
    }
}

async fn compact(registry: &ExtRegistry, ext: &str, p: Value) -> Result<Value, RpcError> {
    let p: wire::CompactorCompactParams = params(p)?;
    let compactor = registry
        .compactor(&qualified(ext, &p.name))
        .map_err(|_| none(ext, "compactor", &p.name))?;
    let compacted = compactor
        .compact(&p.at, p.plan, p.upto, p.focus, p.instructions)
        .await
        .map_err(RpcError::internal)?;
    reply(wire::CompactorCompactReply { compacted })
}

async fn select(registry: &ExtRegistry, ext: &str, p: Value) -> Result<Value, RpcError> {
    let p: wire::ToolsSelectParams = params(p)?;
    let selector = registry
        .tool_selector(&qualified(ext, &p.name))
        .map_err(|_| none(ext, "tool selector", &p.name))?;
    reply(selector.select(&p.at, &p.visible).await)
}

async fn mcp(registry: &ExtRegistry, ext: &str, method: &str, p: Value) -> Result<Value, RpcError> {
    let name = p
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let connector = registry
        .mcp_connector(&qualified(ext, &name))
        .map_err(|_| none(ext, "MCP connector", &name))?;
    let failed = |e: String| RpcError::internal(e);
    match method {
        wire::MCP_CONNECT => {
            let p: wire::McpConnectParams = params(p)?;
            reply(wire::McpLinkReply {
                link: connector.connect(&p.server).await.map_err(failed)?,
            })
        }
        wire::MCP_CALL => {
            let p: wire::McpCallParams = params(p)?;
            reply(wire::CallReply {
                outcome: connector.call(&p.link, &p.tool, p.input, &p.at).await,
            })
        }
        _ => {
            let p: wire::McpLinkParams = params(p)?;
            match method {
                wire::MCP_TOOLS => reply(wire::McpToolsReply {
                    tools: connector.tools(&p.link).await.map_err(failed)?,
                }),
                wire::MCP_PROMPTS => reply(wire::McpPromptsReply {
                    prompts: connector.prompts(&p.link).await.map_err(failed)?,
                }),
                wire::MCP_RESOURCES => reply(wire::McpResourcesReply {
                    resources: connector.resources(&p.link).await.map_err(failed)?,
                }),
                _ => {
                    connector.disconnect(&p.link).await;
                    Ok(Value::Object(Default::default()))
                }
            }
        }
    }
}

/// The `HookWire` the host is told for one registration of `kind` named
/// `name`, while it is still there; `None` for anything else (a policy and a
/// router are listed by `ExtRegistry::hooks`, a lifecycle cannot cross).
pub(crate) fn wire_of(
    registry: &ExtRegistry,
    ext: &str,
    kind: &str,
    name: &str,
) -> Option<HookWire> {
    let q = qualified(ext, name);
    let (word, present) = match kind {
        "interceptor" => {
            let i = PHASES
                .iter()
                .flat_map(|phase| registry.interceptors_at(phase))
                .find(|i| i.ext == ext && i.name == name)?;
            return Some(HookWire {
                phase: Some(i.phase.to_owned()),
                mode: Some(i.mode),
                filter: (i.filter != Default::default()).then_some(i.filter),
                ..HookWire::new("interceptor", name)
            });
        }
        "driver" => ("driver", registry.driver(&q).is_ok()),
        "context-builder" => {
            let builder = registry.context_builder(&q).ok()?;
            return Some(HookWire {
                top: builder.answers_top(),
                every_turn: builder.every_turn(),
                top_only: !builder.builds(),
                ..HookWire::new("context", name)
            });
        }
        "memory" => ("memory", registry.memory(&q).is_ok()),
        "compactor" => ("compactor", registry.compactor(&q).is_ok()),
        "tool-selector" => ("selector", registry.tool_selector(&q).is_ok()),
        "mcp-connector" => ("connector", registry.mcp_connector(&q).is_ok()),
        _ => return None,
    };
    present.then(|| HookWire::new(word, name))
}

/// Every hook `ext` registered that is still there, in registration order.
pub(crate) fn all(registry: &ExtRegistry, ext: &str) -> Vec<HookWire> {
    let mut seen = BTreeSet::new();
    registry
        .events()
        .into_iter()
        .filter_map(|e| match e {
            OfferEvent::Registered {
                ext: x,
                kind,
                name,
                present: true,
            } if x == ext => Some((kind, name)),
            _ => None,
        })
        .filter(|k| seen.insert(k.clone()))
        .filter_map(|(kind, name)| wire_of(registry, ext, &kind, &name))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use async_trait::async_trait;
    use orrery_ext_api::context::ContextSectionDecl;
    use orrery_ext_api::hooks::{ContextSectionHandler, InterceptorHandler, MemoryHandler};
    use orrery_ext_api::intercept::{InterceptFilter, InterceptMode};
    use orrery_ext_api::offer::{DriverHandler, ExtCtx};
    use orrery_ext_api::wire::{CallAt, VerdictWire};
    use serde_json::json;

    use super::*;

    struct Deny;
    #[async_trait]
    impl InterceptorHandler for Deny {
        async fn run(&self, _: &CallAt, payload: Value) -> VerdictWire {
            VerdictWire::Deny {
                reason: format!("no {}", payload["tool"].as_str().unwrap_or("?")),
            }
        }
    }

    struct Next;
    #[async_trait]
    impl DriverHandler for Next {
        async fn after_task(&self, last: &str, tasks: u32) -> Option<String> {
            (tasks < 2).then(|| format!("again after {last}"))
        }
    }

    struct Clock;
    #[async_trait]
    impl ContextSectionHandler for Clock {
        async fn render(&self, _: &CallAt) -> Option<String> {
            Some("noon".to_owned())
        }
    }

    struct Notes;
    #[async_trait]
    impl MemoryHandler for Notes {
        async fn save(&self, _: &CallAt, text: &str, scope: &str) -> Result<String, String> {
            Ok(format!("{scope}:{text}"))
        }
        async fn search(
            &self,
            _: &CallAt,
            query: &str,
            _: Option<&str>,
        ) -> Result<Vec<Value>, String> {
            Ok(vec![json!(query)])
        }
        async fn forget(&self, _: &CallAt, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    fn at() -> Value {
        json!(CallAt::new(
            orrery_proto::SessionId::new(),
            orrery_proto::BranchId::new(),
            "main"
        ))
    }

    fn registry() -> Arc<ExtRegistry> {
        let registry = ExtRegistry::new();
        let ctx = ExtCtx::new(registry.clone(), "demo", json!({}));
        let filter = InterceptFilter {
            tools: vec!["builtin.bash".into()],
            ..Default::default()
        };
        ctx.interceptor(
            "guard",
            "tool.before",
            InterceptMode::Gate,
            filter,
            Arc::new(Deny),
        )
        .unwrap()
        .keep();
        ctx.driver("loop", Arc::new(Next)).unwrap().keep();
        ctx.context_section(ContextSectionDecl::new("clock"), Some(Arc::new(Clock)))
            .unwrap()
            .keep();
        ctx.memory("notes", Arc::new(Notes)).unwrap().keep();
        registry
    }

    async fn ask(registry: &ExtRegistry, method: &str, p: Value) -> Value {
        answer(registry, "demo", method, p)
            .await
            .expect("a hook")
            .expect("an answer")
    }

    #[tokio::test]
    async fn an_interceptor_is_answered_by_name_and_point() {
        let r = registry();
        let p = json!({ "name": "guard", "phase": "tool.before", "at": at(), "payload": { "tool": "builtin.bash" } });
        let answer = ask(&r, wire::INTERCEPTOR_RUN, p).await;
        assert_eq!(
            answer["verdict"],
            json!({ "t": "deny", "reason": "no builtin.bash" })
        );
        let wrong = json!({ "name": "guard", "phase": "tool.after", "at": at(), "payload": {} });
        assert!(
            answer_err(&r, wire::INTERCEPTOR_RUN, wrong)
                .await
                .contains("no interceptor at `tool.after`")
        );
    }

    async fn answer_err(registry: &ExtRegistry, method: &str, p: Value) -> String {
        answer(registry, "demo", method, p)
            .await
            .expect("a hook")
            .expect_err("refused")
            .to_string()
    }

    #[tokio::test]
    async fn a_driver_answers_the_next_input_or_none() {
        let r = registry();
        let first = ask(
            &r,
            wire::DRIVER_AFTER_TASK,
            json!({ "name": "loop", "at": at(), "last": "done", "tasks": 1 }),
        )
        .await;
        assert_eq!(first["next"]["text"], "again after done");
        let last = ask(
            &r,
            wire::DRIVER_AFTER_TASK,
            json!({ "name": "loop", "at": at(), "last": "done", "tasks": 2 }),
        )
        .await;
        assert!(last.get("next").is_none());
    }

    #[tokio::test]
    async fn a_section_and_a_memory_answer() {
        let r = registry();
        let text = ask(
            &r,
            wire::CONTEXT_SECTION,
            json!({ "name": "clock", "at": at() }),
        )
        .await;
        assert_eq!(text["text"], "noon");
        let saved = ask(
            &r,
            wire::MEMORY_SAVE,
            json!({ "name": "notes", "at": at(), "text": "hi", "scope": "user" }),
        )
        .await;
        assert_eq!(saved["id"], "user:hi");
        let found = ask(
            &r,
            wire::MEMORY_SEARCH,
            json!({ "name": "notes", "at": at(), "query": "hi" }),
        )
        .await;
        assert_eq!(found["entries"], json!(["hi"]));
        let recalled = ask(
            &r,
            wire::MEMORY_RECALL,
            json!({ "name": "notes", "at": at(), "query": "hi" }),
        )
        .await;
        assert_eq!(recalled["entries"], json!([]));
    }

    #[tokio::test]
    async fn another_method_is_not_a_hook() {
        assert!(
            answer(&registry(), "demo", wire::CALL, json!({}))
                .await
                .is_none()
        );
    }

    #[test]
    fn the_host_is_told_each_hook_with_its_point() {
        let hooks = all(&registry(), "demo");
        let kinds: Vec<&str> = hooks.iter().map(|h| h.kind.as_str()).collect();
        // A section crosses as `context_sections`, not as a hook.
        assert_eq!(kinds, ["interceptor", "driver", "memory"]);
        assert_eq!(hooks[0].phase.as_deref(), Some("tool.before"));
        assert_eq!(hooks[0].mode, Some(InterceptMode::Gate));
        assert_eq!(
            hooks[0].filter.as_ref().map(|f| f.tools.clone()),
            Some(vec!["builtin.bash".to_owned()])
        );
    }
}
