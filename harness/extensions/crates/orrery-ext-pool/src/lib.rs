//! A flat pool of agents (decision 0014 §3): the proof that core offers
//! mechanisms, not one shape.
//!
//! Sub-agents (`orrery-ext-subagents`) are one shape: a tree, where each child
//! reports back to its creator's inbox. This is another, built on exactly the
//! same core API and nothing else:
//!
//! ```text
//! map { tasks: [a, b, c, d], max_parallel: 2 }
//!   ├─ pool-1 (a) ┐ at most two at once, each spawned under the caller
//!   ├─ pool-2 (b) ┘ and joined: its report comes back here, not to an inbox
//!   ├─ pool-3 (c) ┐
//!   └─ pool-4 (d) ┘ → [report a, report b, report c, report d], in order
//! ```
//!
//! It uses three calls of [`AgentsFacade`]: `spawn`, `join` and
//! `limit_exceeded`. Core still records the lineage (the caller created each
//! one), narrows each against it, bounds them by its own ceilings, and
//! cancels them with the run.
//!
//! # Configuration
//!
//! Offered only once declared. `max_parallel` is a cap (decision 0010 §6): a
//! call asking for more stops the run, naming the key.
//!
//! ```toml
//! [extensions.pool]
//! max_parallel = 4
//! ```
//!
//! [`AgentsFacade`]: orrery_ext_api::offer::AgentsFacade

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use orrery_ext_api::offer::{AgentsHandle, ExtCtx, SpawnRequest};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_proto::{ExtId, Outcome};
use parking_lot::RwLock;
use serde_json::{Value, json};

/// The extension's id.
pub const ID: &str = "pool";

const MANIFEST: &str = include_str!("../orrery.toml");

/// Agents one `map` runs at once when the config says nothing.
pub const DEFAULT_MAX_PARALLEL: u32 = 4;

/// Its parameters, from `[extensions.pool]`.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The cap on agents one `map` runs at once.
    pub max_parallel: Option<u32>,
}

/// The extension.
#[derive(Debug, Default)]
pub struct Pool {
    config: RwLock<Config>,
    agents: RwLock<Option<AgentsHandle>>,
    declared: AtomicBool,
}

impl Pool {
    /// An extension with no config yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

fn failed(code: &str, message: impl Into<String>) -> Outcome {
    Outcome::Failed {
        code: code.to_owned(),
        message: message.into(),
    }
}

#[async_trait]
impl NativeExtension for Pool {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-pool/orrery.toml"
    }

    fn tools(&self) -> Vec<ToolDef> {
        if !self.declared.load(Ordering::SeqCst) {
            return Vec::new();
        }
        vec![
            ToolDef::new("map")
                .described(
                    "Run the same kind of work over many inputs: one agent per task, at most \
                     max_parallel at once, and wait for all of them. Returns every agent's report, \
                     in the order of the tasks.",
                )
                .with_schema(json!({
                    "type": "object",
                    "properties": {
                        "tasks": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "One task per agent, each complete on its own."
                        },
                        "max_parallel": { "type": "integer", "minimum": 1, "description": "How many run at once." }
                    },
                    "required": ["tasks"]
                })),
        ]
    }

    async fn register(&self, ctx: &ExtCtx) -> Result<(), HostError> {
        if !ctx.declared() {
            return Ok(());
        }
        let config: Config = ctx.config().map_err(|e| HostError::Load {
            ext: ExtId::new(ID).expect("a literal ext id"),
            stage: orrery_proto::LoadStage::Activate,
            message: e.to_string(),
        })?;
        *self.config.write() = config;
        *self.agents.write() = Some(ctx.agents_handle());
        self.declared.store(true, Ordering::SeqCst);
        Ok(())
    }

    async fn call(&self, tool: &str, input: Value, ctx: &CallCtx) -> Result<Outcome, HostError> {
        if tool != "map" {
            return Err(HostError::NoSuchTool {
                ext: ExtId::new(ID).expect("a literal ext id"),
                tool: tool.to_owned(),
            });
        }
        let Some(agents) = self.agents.read().as_ref().and_then(AgentsHandle::get) else {
            return Ok(failed("no-tree", "a pool needs a run: none is going"));
        };
        let Some(caller) = ctx.agent.clone() else {
            return Ok(failed("no-caller", "map was called outside an agent's run"));
        };
        let tasks: Vec<String> = input
            .get("tasks")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        if tasks.is_empty() {
            return Ok(failed("bad-arguments", "`tasks` is required: one task per agent"));
        }
        let cap = self.config.read().max_parallel.unwrap_or(DEFAULT_MAX_PARALLEL);
        let asked = input
            .get("max_parallel")
            .and_then(Value::as_u64)
            .map_or(cap, |n| u32::try_from(n).unwrap_or(u32::MAX));
        if asked > cap {
            agents.limit_exceeded("extensions.pool.max_parallel", u64::from(asked), u64::from(cap));
            return Ok(failed(
                "limit-exceeded",
                format!("stopped: asked for {asked} at once, the limit is {cap} (extensions.pool.max_parallel)"),
            ));
        }
        let wave = asked.max(1) as usize;
        let mut results = Vec::with_capacity(tasks.len());
        // Waves of at most `wave`: each agent is spawned under the caller,
        // then joined, so no more than `wave` ever run at once.
        for chunk in tasks.chunks(wave) {
            let mut ids = Vec::with_capacity(chunk.len());
            for task in chunk {
                let request = SpawnRequest {
                    task: task.clone(),
                    name: Some(ID.to_owned()),
                    joined: true,
                    ..SpawnRequest::default()
                };
                match agents.spawn(&caller, request).await {
                    Ok(id) => ids.push((task.clone(), id)),
                    Err(why) => return Ok(failed("spawn", format!("{} of {} started: {why}", results.len() + ids.len(), tasks.len()))),
                }
            }
            for (task, id) in ids {
                match agents.join(&id).await {
                    Ok(report) => results.push(json!({ "task": task, "agent": id, "report": report })),
                    Err(why) => return Ok(failed("cancelled", format!("{id} did not finish: {why}"))),
                }
            }
        }
        Ok(Outcome::Ok {
            surface: None,
            value: Some(json!({ "results": results })),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_ext_api::offer::ExtRegistry;

    #[tokio::test]
    async fn undeclared_it_offers_nothing() {
        let pool = Pool::new();
        let reg = ExtRegistry::new();
        pool.register(&ExtCtx::undeclared(reg, ID)).await.unwrap();
        assert!(pool.tools().is_empty());
    }

    #[tokio::test]
    async fn declared_it_offers_map_and_a_bad_parameter_is_named() {
        let pool = Pool::new();
        let reg = ExtRegistry::new();
        pool.register(&ExtCtx::new(reg.clone(), ID, json!({ "max_parallel": 2 })))
            .await
            .unwrap();
        assert_eq!(pool.tools()[0].name, "map");
        let bad = Pool::new()
            .register(&ExtCtx::new(reg, ID, json!({ "parallel": 2 })))
            .await
            .unwrap_err();
        assert!(bad.to_string().contains("parallel"), "{bad}");
    }
}
