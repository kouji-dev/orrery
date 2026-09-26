//! Sub-agents, as an extension (decision 0009 §2).
//!
//! Core ships no sub-agent feature: it owns the tree a child spawns into
//! (invariant 13). This extension is the feature — one tool, `spawn_agents`,
//! that the main agent (or a sub-agent) calls with the tasks it wants done in
//! parallel. The children run on their own branches, report back to the
//! caller when they finish, and can be waited for with the internal
//! `wait_for` tool.
//!
//! # How each setting resolves (decision 0010 §6)
//!
//! 1. the tool call's argument — what the model took from the person's words;
//! 2. else the extension's config, `[extensions.subagents]`;
//! 3. else this extension's own choice (by task, or inherited).
//!
//! A config value is a **cap**: a call above it stops the run with
//! `LimitExceeded`, naming the key, rather than being quietly reduced.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use async_trait::async_trait;
use orrery_ext_api::offer::{AgentsHandle, ExtCtx, SpawnRequest};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_proto::{ExtId, Outcome};
use parking_lot::RwLock;
use serde_json::{Value, json};

/// The extension's id.
pub const ID: &str = "subagents";

const MANIFEST: &str = include_str!("../orrery.toml");

/// Sub-agents one spawn may start when the config says nothing.
pub const DEFAULT_MAX_CHILDREN: u32 = 4;
/// How deep sub-agents may nest when the config says nothing.
pub const DEFAULT_MAX_DEPTH: u32 = 2;

/// Its parameters, from `[extensions.subagents]`. Every one is optional.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The cap on sub-agents one spawn may start.
    pub max_children: Option<u32>,
    /// The cap on how deep sub-agents nest.
    pub max_depth: Option<u32>,
    /// The model a sub-agent asks when the call names none.
    pub model: Option<String>,
    /// The effort a sub-agent is asked for when the call names none.
    pub effort: Option<String>,
}

/// The extension.
#[derive(Debug, Default)]
pub struct Subagents {
    config: RwLock<Config>,
    agents: RwLock<Option<AgentsHandle>>,
}

impl Subagents {
    /// An extension with no config yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

fn load_error(message: String) -> HostError {
    HostError::Load {
        ext: ExtId::new(ID).expect("a literal ext id"),
        stage: orrery_proto::LoadStage::Activate,
        message,
    }
}

fn failed(code: &str, message: impl Into<String>) -> Outcome {
    Outcome::Failed {
        code: code.to_owned(),
        message: message.into(),
    }
}

/// Where a resolved value came from, for the tool's answer.
fn from(arg: bool, config: bool) -> &'static str {
    if arg {
        "from the request"
    } else if config {
        "from [extensions.subagents]"
    } else {
        "the extension's default"
    }
}

/// As [`from`], with a persona between the request and the config
/// (decision 0013).
fn from_persona(arg: bool, persona: Option<&str>, config: bool) -> String {
    match persona {
        Some(name) if !arg => format!("from agent `{name}`"),
        _ => from(arg, config).to_owned(),
    }
}

#[async_trait]
impl NativeExtension for Subagents {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-subagents/orrery.toml"
    }

    fn tools(&self) -> Vec<ToolDef> {
        vec![
            ToolDef::new("spawn_agents")
                .described(
                    "Split work across sub-agents that run in parallel, each on one task. \
                     Give max_agents, model or effort when the person asked for them, and \
                     agent to spawn a named persona (see the agents listed in your instructions). \
                     Each sub-agent reports back when done; call wait_for to wait for them.",
                )
                .with_schema(json!({
                    "type": "object",
                    "properties": {
                        "tasks": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "One task per sub-agent, each complete on its own."
                        },
                        "max_agents": { "type": "integer", "minimum": 1, "description": "The most sub-agents the person asked for." },
                        "model": { "type": "string", "description": "The model the person asked the sub-agents to use." },
                        "effort": { "type": "string", "description": "The effort the person asked for: low, medium, high." },
                        "name": { "type": "string", "description": "A name for their ids, e.g. reviewer." },
                        "agent": { "type": "string", "description": "A persona to spawn as, by name: its instructions, tools and model (decision 0013)." }
                    },
                    "required": ["tasks"]
                })),
        ]
    }

    async fn register(&self, ctx: &ExtCtx) -> Result<(), HostError> {
        let config: Config = if ctx.declared() {
            ctx.config().map_err(|e| load_error(e.to_string()))?
        } else {
            Config::default()
        };
        *self.config.write() = config;
        *self.agents.write() = Some(ctx.agents_handle());
        Ok(())
    }

    async fn call(&self, tool: &str, input: Value, ctx: &CallCtx) -> Result<Outcome, HostError> {
        if tool != "spawn_agents" {
            return Err(HostError::NoSuchTool {
                ext: ExtId::new(ID).expect("a literal ext id"),
                tool: tool.to_owned(),
            });
        }
        let Some(agents) = self.agents.read().as_ref().and_then(AgentsHandle::get) else {
            return Ok(failed("no-tree", "sub-agents need a run: none is going"));
        };
        let Some(parent) = ctx.agent.clone() else {
            return Ok(failed("no-caller", "spawn_agents was called outside an agent's run"));
        };
        let tasks: Vec<String> = input
            .get("tasks")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        if tasks.is_empty() {
            return Ok(failed("bad-arguments", "`tasks` is required: one task per sub-agent"));
        }
        let config = self.config.read().clone();
        let asked_max = input.get("max_agents").and_then(Value::as_u64);
        if let Some(max) = asked_max
            && tasks.len() as u64 > max
        {
            return Ok(failed(
                "bad-arguments",
                format!(
                    "{} tasks for at most {max} agents: merge them into {max} or fewer",
                    tasks.len()
                ),
            ));
        }

        // The cap: config, else this extension's default. Above it, the run
        // stops (decision 0010 section 6).
        let cap = config.max_children.unwrap_or(DEFAULT_MAX_CHILDREN);
        let asked = asked_max.unwrap_or(tasks.len() as u64).max(tasks.len() as u64);
        if asked > u64::from(cap) {
            agents.limit_exceeded("extensions.subagents.max_children", asked, u64::from(cap));
            return Ok(failed(
                "limit-exceeded",
                format!(
                    "stopped: asked for {asked} sub-agents, the limit is {cap} (extensions.subagents.max_children)"
                ),
            ));
        }
        let depth_cap = config.max_depth.unwrap_or(DEFAULT_MAX_DEPTH);
        let depth = agents
            .list()
            .iter()
            .find(|a| a.id == parent)
            .map_or(0, |a| a.depth);
        if depth + 1 > depth_cap {
            agents.limit_exceeded(
                "extensions.subagents.max_depth",
                u64::from(depth + 1),
                u64::from(depth_cap),
            );
            return Ok(failed(
                "limit-exceeded",
                format!(
                    "stopped: a sub-agent at depth {} is past the limit of {depth_cap} (extensions.subagents.max_depth)",
                    depth + 1
                ),
            ));
        }

        // A persona, by name (decision 0013): its settings sit between the
        // call's and this extension's config.
        let persona_name = input.get("agent").and_then(Value::as_str).map(str::to_owned);
        let persona = match &persona_name {
            None => None,
            Some(n) => {
                let handle = self.agents.read().clone();
                match handle.as_ref().map(|h| h.definition(n)) {
                    Some(Ok(def)) => Some(def),
                    Some(Err(known)) if !known.is_empty() => {
                        return Ok(failed(
                            "no-such-agent",
                            format!("no agent `{n}`; these exist: {}", known.join(", ")),
                        ));
                    }
                    _ => {
                        return Ok(failed(
                            "no-such-agent",
                            format!(
                                "no agent `{n}`: no personas are registered — declare [extensions.agent-personas] and add ~/.orrery/agents/{n}.md"
                            ),
                        ));
                    }
                }
            }
        };
        let arg_model = input.get("model").and_then(Value::as_str).map(str::to_owned);
        let model = arg_model
            .clone()
            .or_else(|| persona.as_ref().and_then(|p| p.model.clone()))
            .or_else(|| config.model.clone());
        let arg_effort = input.get("effort").and_then(Value::as_str).map(str::to_owned);
        let effort = arg_effort
            .clone()
            .or_else(|| persona.as_ref().and_then(|p| p.effort.clone()))
            .or_else(|| config.effort.clone());
        let name = input.get("name").and_then(Value::as_str).map(str::to_owned);

        let mut spawned = Vec::new();
        for task in &tasks {
            let task = match &effort {
                Some(e) => format!("{task}\n\n(Work with {e} effort.)"),
                None => task.clone(),
            };
            match agents
                .spawn(
                    &parent,
                    SpawnRequest {
                        task,
                        name: name.clone(),
                        model: model.clone(),
                        max_depth: Some(depth_cap.saturating_sub(depth + 1)),
                        agent: persona_name.clone(),
                        ..SpawnRequest::default()
                    },
                )
                .await
            {
                Ok(id) => spawned.push(id),
                Err(why) => {
                    return Ok(failed(
                        "spawn",
                        format!(
                            "spawned {} of {}: {why}",
                            spawned.len(),
                            tasks.len()
                        ),
                    ));
                }
            }
        }
        let model_line = match &model {
            Some(m) => format!("model {m} ({})", from_persona(
                arg_model.is_some(),
                persona.as_ref().filter(|p| p.model.is_some()).map(|p| p.name.as_str()),
                config.model.is_some(),
            )),
            None => "the session's model (inherited)".to_owned(),
        };
        let effort_line = match &effort {
            Some(e) => format!("effort {e} ({})", from_persona(
                arg_effort.is_some(),
                persona.as_ref().filter(|p| p.effort.is_some()).map(|p| p.name.as_str()),
                config.effort.is_some(),
            )),
            None => "no effort named".to_owned(),
        };
        Ok(Outcome::Ok {
            surface: None,
            value: Some(Value::String(format!(
                "spawned {} · {model_line} · {effort_line} · at most {cap} ({}). Each reports back when done; wait_for waits for them.",
                spawned.join(", "),
                from(asked_max.is_some(), config.max_children.is_some())
            ))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_ext_api::offer::{AgentsFacade, ExtRegistry};
    use std::sync::Arc;

    #[derive(Default)]
    struct FakeTree {
        spawned: parking_lot::Mutex<Vec<(String, SpawnRequest)>>,
        stopped: parking_lot::Mutex<Option<(String, u64, u64)>>,
    }

    #[async_trait]
    impl AgentsFacade for FakeTree {
        async fn spawn(&self, parent: &str, request: SpawnRequest) -> Result<String, String> {
            let mut s = self.spawned.lock();
            s.push((parent.to_owned(), request));
            Ok(format!("sub-{}", s.len()))
        }
        fn list(&self) -> Vec<orrery_proto::AgentInfo> {
            vec![orrery_proto::AgentInfo {
                id: "main".into(),
                parent: None,
                depth: 0,
                status: orrery_proto::AgentStatus::Busy { task: String::new() },
                availability: orrery_proto::Availability::Open,
                locked_by: None,
            }]
        }
        fn limit_exceeded(&self, key: &str, asked: u64, limit: u64) {
            *self.stopped.lock() = Some((key.to_owned(), asked, limit));
        }
    }

    async fn loaded(params: Option<Value>) -> (Subagents, Arc<FakeTree>) {
        let reg = ExtRegistry::new();
        let tree = Arc::new(FakeTree::default());
        reg.set_agents(tree.clone());
        let ctx = match params {
            Some(p) => ExtCtx::new(reg.clone(), ID, p),
            None => ExtCtx::undeclared(reg.clone(), ID),
        };
        let ext = Subagents::new();
        ext.register(&ctx).await.unwrap();
        (ext, tree)
    }

    fn call_ctx() -> CallCtx {
        CallCtx::inert(ExtId::new(ID).unwrap(), "spawn_agents").with_agent("main")
    }

    fn said(o: &Outcome) -> String {
        match o {
            Outcome::Ok { value, .. } => value.clone().map(|v| v.to_string()).unwrap_or_default(),
            other => format!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn the_request_wins_then_the_config_then_the_default() {
        let (ext, tree) = loaded(Some(json!({ "max_children": 3, "effort": "medium" }))).await;
        let out = ext
            .call(
                "spawn_agents",
                json!({ "tasks": ["a", "b"], "max_agents": 2, "model": "small" }),
                &call_ctx(),
            )
            .await
            .unwrap();
        let text = said(&out);
        assert!(text.contains("model small (from the request)"), "{text}");
        assert!(text.contains("effort medium (from [extensions.subagents])"), "{text}");
        let spawned = tree.spawned.lock();
        assert_eq!(spawned.len(), 2);
        assert_eq!(spawned[0].0, "main");
        assert_eq!(spawned[0].1.model.as_deref(), Some("small"));
        assert!(spawned[0].1.task.contains("medium effort"));
    }

    /// Decision 0013: a persona's settings sit between the call's and the
    /// config's; an unknown name is refused, listing the ones that exist.
    #[tokio::test]
    async fn a_persona_sits_between_the_request_and_the_config() {
        let reg = ExtRegistry::new();
        let tree = Arc::new(FakeTree::default());
        reg.set_agents(tree.clone());
        ExtCtx::new(reg.clone(), "agent-personas", json!({}))
            .agent(
                orrery_proto::RoleAgentDef::named("code-reviewer")
                    .described("Reviews")
                    .on_model("persona-model")
                    .with_effort("low"),
            )
            .unwrap()
            .keep();
        let ext = Subagents::new();
        ext.register(&ExtCtx::new(reg.clone(), ID, json!({ "model": "config-model", "effort": "high" })))
            .await
            .unwrap();
        let text = said(
            &ext.call("spawn_agents", json!({ "tasks": ["a"], "agent": "code-reviewer" }), &call_ctx())
                .await
                .unwrap(),
        );
        assert!(text.contains("model persona-model (from agent `code-reviewer`)"), "{text}");
        assert!(text.contains("effort low (from agent `code-reviewer`)"), "{text}");
        {
            let spawned = tree.spawned.lock();
            assert_eq!(spawned[0].1.agent.as_deref(), Some("code-reviewer"));
            assert_eq!(spawned[0].1.model.as_deref(), Some("persona-model"));
        }
        let text = said(
            &ext.call(
                "spawn_agents",
                json!({ "tasks": ["a"], "agent": "code-reviewer", "model": "asked" }),
                &call_ctx(),
            )
            .await
            .unwrap(),
        );
        assert!(text.contains("model asked (from the request)"), "the call's beats the persona's: {text}");
        let text = said(
            &ext.call("spawn_agents", json!({ "tasks": ["a"], "agent": "writer" }), &call_ctx())
                .await
                .unwrap(),
        );
        assert!(text.contains("no agent `writer`; these exist: code-reviewer"), "{text}");
    }

    #[tokio::test]
    async fn a_request_above_the_configured_cap_stops_the_run_naming_the_key() {
        let (ext, tree) = loaded(Some(json!({ "max_children": 3 }))).await;
        let out = ext
            .call(
                "spawn_agents",
                json!({ "tasks": ["a", "b", "c", "d", "e"], "max_agents": 5 }),
                &call_ctx(),
            )
            .await
            .unwrap();
        assert!(said(&out).contains("extensions.subagents.max_children"), "{}", said(&out));
        assert_eq!(
            *tree.stopped.lock(),
            Some(("extensions.subagents.max_children".to_owned(), 5, 3))
        );
        assert!(tree.spawned.lock().is_empty(), "nothing was spawned");
    }

    #[tokio::test]
    async fn fewer_than_the_cap_runs_with_what_was_asked() {
        let (ext, tree) = loaded(Some(json!({ "max_children": 3 }))).await;
        ext.call("spawn_agents", json!({ "tasks": ["a", "b"], "max_agents": 2 }), &call_ctx())
            .await
            .unwrap();
        assert_eq!(tree.spawned.lock().len(), 2);
        assert!(tree.stopped.lock().is_none());
    }

    #[tokio::test]
    async fn undeclared_it_still_works_under_its_own_defaults() {
        let (ext, tree) = loaded(None).await;
        ext.call("spawn_agents", json!({ "tasks": ["a"] }), &call_ctx())
            .await
            .unwrap();
        assert_eq!(tree.spawned.lock().len(), 1);
        let text = said(
            &ext.call("spawn_agents", json!({ "tasks": ["a", "b", "c", "d", "e"] }), &call_ctx())
                .await
                .unwrap(),
        );
        assert!(text.contains("limit is 4"), "the extension's default cap: {text}");
    }

    #[tokio::test]
    async fn more_tasks_than_max_agents_asks_to_merge() {
        let (ext, _) = loaded(None).await;
        let out = ext
            .call("spawn_agents", json!({ "tasks": ["a", "b", "c"], "max_agents": 2 }), &call_ctx())
            .await
            .unwrap();
        assert!(said(&out).contains("merge them"), "{}", said(&out));
    }

    #[tokio::test]
    async fn a_bad_parameter_fails_at_load_naming_it() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg, ID, json!({ "max_kids": 3 }));
        let e = Subagents::new().register(&ctx).await.unwrap_err();
        assert!(e.to_string().contains("max_kids"), "{e}");
    }
}
