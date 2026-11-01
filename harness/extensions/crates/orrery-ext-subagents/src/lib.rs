//! Sub-agents, as an extension (decision 0009 §2).
//!
//! Core ships no sub-agent feature: it owns the tree a child spawns into
//! (invariant 13). This extension is the feature — one tool, `spawn_agents`,
//! that the main agent (or a sub-agent) calls with the tasks it wants done in
//! parallel. The children run on their own branches, in the background
//! (decision 0032): the call returns at once, and each child's report starts
//! the caller's next turn or joins the one in flight. The internal `wait_for`
//! tool waits for them only when the caller cannot go on without them.
//!
//! # How each setting resolves (decision 0010 §6)
//!
//! 1. the tool call's argument — what the model took from the person's words;
//! 2. else the extension's config, `[extensions.subagents]`;
//! 3. else this extension's own choice (by task, or inherited).
//!
//! A config value is a **cap**: a call above it stops the run with
//! `LimitExceeded`, naming the key, rather than being quietly reduced.
//!
//! # What a sub-agent starts from (decision 0026)
//!
//! A brief: core's `Summary` spawn has the caller's model write one from its
//! conversation with [`BRIEF_PROMPT`] — the task, what it owns, what not to
//! touch, how to report — or with `briefPrompt` from `[extensions.subagents]`
//! when that is set. The sub-agent starts fresh from it.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use async_trait::async_trait;
use orrery_ext_api::offer::{
    AgentsHandle, ExtCtx, SpawnCap, SpawnContext, SpawnRequest, usd_to_micro,
};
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

/// What every `spawn_agents` result ends with (decision 0034 §5): reports
/// come back on their own, so the caller does not wait for them.
pub const REPORTS_REACH_YOU: &str = "They run in the background. Reports reach you on their own: \
each one starts your next turn, or arrives inside this one. Tell the person what you started, then carry \
on or end your turn; do not wait to gather their results for the person. Call wait_for only when your \
next step needs a result.";

/// What a sub-agent's brief is written with when `briefPrompt` is unset
/// (decision 0026): a file anyone can read, and replace through config.
pub const BRIEF_PROMPT: &str = include_str!("../prompts/brief.md");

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
    /// What a sub-agent's brief is written with (decision 0026), in place of
    /// [`BRIEF_PROMPT`]: `briefPrompt = "…"`.
    #[serde(rename = "briefPrompt")]
    pub brief_prompt: Option<String>,
    /// A sub-agent's turns when neither the call nor the brief says
    /// (decision 0029 §2): `maxTurns = 10`. Unset: core's 16.
    #[serde(rename = "maxTurns")]
    pub max_turns: Option<u32>,
    /// A sub-agent's cost cap in dollars when neither the call nor the brief
    /// says (decision 0029 §2): `maxUsd = 0.5`. Unset: none.
    #[serde(rename = "maxUsd")]
    pub max_usd: Option<f64>,
    /// How often, in seconds, a producer waiting on its sub-agents is woken
    /// with a digest when the call says none (decision 0030 §3):
    /// `checkInSecs = 120`. Unset: core's 300.
    #[serde(rename = "checkInSecs")]
    pub check_in_secs: Option<u64>,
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
                    "Split work across sub-agents that run in parallel, each on one task, in the background. \
                     Give max_agents, model, effort, max_turns or max_usd when the person asked for them. \
                     It returns at once, one entry per task. Tell the person what you started, then carry on \
                     or end your turn. Reports reach you on their own: each sub-agent's report starts your \
                     next turn, or arrives inside this one. Do not call wait_for to gather results for the \
                     person; wait only when your next step needs a result.",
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
                        "max_turns": { "type": "integer", "minimum": 1, "description": "Turns each sub-agent may take, when the person or the task calls for other than the default (16)." },
                        "max_usd": { "type": "number", "minimum": 0, "description": "Dollars each sub-agent may spend, when the person set a cost limit." },
                        "check_in_s": { "type": "integer", "minimum": 1, "description": "How often, in seconds, wait_for wakes you with where they are while they work (default 300)." }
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
            return Ok(failed(
                "no-caller",
                "spawn_agents was called outside an agent's run",
            ));
        };
        let tasks: Vec<String> = input
            .get("tasks")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|t| t.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        if tasks.is_empty() {
            return Ok(failed(
                "bad-arguments",
                "`tasks` is required: one task per sub-agent",
            ));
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
        let asked = asked_max
            .unwrap_or(tasks.len() as u64)
            .max(tasks.len() as u64);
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

        let arg_model = input
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let model = arg_model.clone().or_else(|| config.model.clone());
        let arg_effort = input
            .get("effort")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let effort = arg_effort.clone().or_else(|| config.effort.clone());
        let name = input.get("name").and_then(Value::as_str).map(str::to_owned);
        // Its cap (decision 0029 §2): the call's, else the brief's, else this
        // config's, else core's 16 — core resolves and narrows it.
        let max_turns = input
            .get("max_turns")
            .and_then(Value::as_u64)
            .and_then(|t| u32::try_from(t).ok());
        let max_micro_usd = input
            .get("max_usd")
            .and_then(Value::as_f64)
            .and_then(usd_to_micro);
        let config_cap = SpawnCap {
            max_turns: config.max_turns,
            max_micro_usd: config.max_usd.and_then(usd_to_micro),
        };
        let brief_prompt = config
            .brief_prompt
            .clone()
            .unwrap_or_else(|| BRIEF_PROMPT.to_owned());
        // Its check-in (decision 0030 §3): the call's, else this config's,
        // else core's 300 s.
        let check_in_secs = input
            .get("check_in_s")
            .and_then(Value::as_u64)
            .or(config.check_in_secs);

        // Each task is checked and started on its own, and the call answers
        // at once with one entry per task (decision 0034 §1, §4): the briefs
        // are written in the background, and a refused task takes no id.
        let mut spawned = Vec::new();
        let mut entries = Vec::new();
        for (n, task) in tasks.iter().enumerate() {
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
                        context: SpawnContext::Summary,
                        brief_prompt: Some(brief_prompt.clone()),
                        max_turns,
                        max_micro_usd,
                        config_cap,
                        check_in_secs,
                        ..SpawnRequest::default()
                    },
                )
                .await
            {
                Ok(id) => {
                    entries.push(format!("{}. started {id}", n + 1));
                    spawned.push(id);
                }
                Err(why) => entries.push(format!("{}. refused: {why}", n + 1)),
            }
        }
        if spawned.is_empty() {
            return Ok(failed(
                "spawn",
                format!("none started:\n{}", entries.join("\n")),
            ));
        }
        let model_line = match &model {
            Some(m) => format!(
                "model {m} ({})",
                from(arg_model.is_some(), config.model.is_some())
            ),
            None => "the session's model (inherited)".to_owned(),
        };
        let effort_line = match &effort {
            Some(e) => format!(
                "effort {e} ({})",
                from(arg_effort.is_some(), config.effort.is_some())
            ),
            None => "no effort named".to_owned(),
        };
        Ok(Outcome::Ok {
            surface: None,
            value: Some(Value::String(format!(
                "spawned {} · {model_line} · {effort_line} · at most {cap} ({}).\n{}\n{REPORTS_REACH_YOU}",
                spawned.join(", "),
                from(asked_max.is_some(), config.max_children.is_some()),
                entries.join("\n")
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
        /// Tasks core refuses, by text.
        refuse: parking_lot::Mutex<Vec<String>>,
    }

    #[async_trait]
    impl AgentsFacade for FakeTree {
        async fn spawn(&self, parent: &str, request: SpawnRequest) -> Result<String, String> {
            if self.refuse.lock().contains(&request.task) {
                return Err("asked for 3, the limit is 2 (set by tree.maxChildren)".to_owned());
            }
            let mut s = self.spawned.lock();
            s.push((parent.to_owned(), request));
            Ok(format!("sub-{}", s.len()))
        }
        fn list(&self) -> Vec<orrery_proto::AgentInfo> {
            vec![orrery_proto::AgentInfo {
                id: "main".into(),
                parent: None,
                depth: 0,
                status: orrery_proto::AgentStatus::Busy {
                    task: String::new(),
                },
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
        assert!(
            text.contains("effort medium (from [extensions.subagents])"),
            "{text}"
        );
        let spawned = tree.spawned.lock();
        assert_eq!(spawned.len(), 2);
        assert_eq!(spawned[0].0, "main");
        assert_eq!(spawned[0].1.model.as_deref(), Some("small"));
        assert!(spawned[0].1.task.contains("medium effort"));
    }

    /// Decision 0021: running an agent file is the `agents` extension's
    /// job, so `spawn_agents` takes no `agent` any more.
    #[test]
    fn spawn_agents_names_no_agent_file() {
        let tools = Subagents::new().tools();
        let schema = &tools[0].input_schema;
        assert!(schema["properties"].get("agent").is_none(), "{schema}");
        assert!(
            !tools[0].description.contains("persona"),
            "{}",
            tools[0].description
        );
    }

    /// Decision 0026: each sub-agent starts from a brief written with the
    /// shipped prompt, or with `briefPrompt` when the config sets it — the
    /// file alone reproduces it (decision 0003).
    #[tokio::test]
    async fn sub_agents_start_from_a_brief_with_the_shipped_or_configured_prompt() {
        let (ext, tree) = loaded(None).await;
        ext.call("spawn_agents", json!({ "tasks": ["a"] }), &call_ctx())
            .await
            .unwrap();
        let (_, shipped) = tree.spawned.lock()[0].clone();
        assert_eq!(shipped.context, SpawnContext::Summary);
        assert_eq!(shipped.brief_prompt.as_deref(), Some(BRIEF_PROMPT));
        assert!(BRIEF_PROMPT.contains("What not to touch"), "{BRIEF_PROMPT}");
        assert!(!BRIEF_PROMPT.is_empty());

        let (ext, tree) = loaded(Some(json!({ "briefPrompt": "Brief it in one line." }))).await;
        ext.call("spawn_agents", json!({ "tasks": ["a", "b"] }), &call_ctx())
            .await
            .unwrap();
        for (_, r) in tree.spawned.lock().iter() {
            assert_eq!(r.context, SpawnContext::Summary);
            assert_eq!(r.brief_prompt.as_deref(), Some("Brief it in one line."));
        }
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
        assert!(
            said(&out).contains("extensions.subagents.max_children"),
            "{}",
            said(&out)
        );
        assert_eq!(
            *tree.stopped.lock(),
            Some(("extensions.subagents.max_children".to_owned(), 5, 3))
        );
        assert!(tree.spawned.lock().is_empty(), "nothing was spawned");
    }

    /// Decision 0030 §3: the check-in is the call's, else `checkInSecs`,
    /// else left to core — the file alone sets it (decision 0003).
    #[tokio::test]
    async fn the_check_in_is_the_calls_then_the_configs_then_cores() {
        let (ext, tree) = loaded(Some(json!({ "checkInSecs": 120 }))).await;
        ext.call("spawn_agents", json!({ "tasks": ["a"] }), &call_ctx())
            .await
            .unwrap();
        ext.call(
            "spawn_agents",
            json!({ "tasks": ["b"], "check_in_s": 30 }),
            &call_ctx(),
        )
        .await
        .unwrap();
        let asked: Vec<Option<u64>> = tree
            .spawned
            .lock()
            .iter()
            .map(|(_, r)| r.check_in_secs)
            .collect();
        assert_eq!(
            asked,
            [Some(120), Some(30)],
            "from [extensions.subagents], then the call wins"
        );
        let (ext, tree) = loaded(None).await;
        ext.call("spawn_agents", json!({ "tasks": ["a"] }), &call_ctx())
            .await
            .unwrap();
        assert_eq!(
            tree.spawned.lock()[0].1.check_in_secs,
            None,
            "core's default"
        );
    }

    /// Decision 0029 §2: the call's `max_turns` / `max_usd` are level 1,
    /// `maxTurns` / `maxUsd` in `[extensions.subagents]` level 3; the brief
    /// prompt asks for an exit condition and the `budget:` line.
    #[tokio::test]
    async fn the_calls_cap_and_the_configs_reach_core() {
        let (ext, tree) = loaded(Some(json!({ "maxTurns": 10, "maxUsd": 0.5 }))).await;
        ext.call(
            "spawn_agents",
            json!({ "tasks": ["a"], "max_turns": 6, "max_usd": 2 }),
            &call_ctx(),
        )
        .await
        .unwrap();
        ext.call("spawn_agents", json!({ "tasks": ["b"] }), &call_ctx())
            .await
            .unwrap();
        let spawned = tree.spawned.lock();
        assert_eq!(
            (spawned[0].1.max_turns, spawned[0].1.max_micro_usd),
            (Some(6), Some(2_000_000))
        );
        assert_eq!(
            (spawned[1].1.max_turns, spawned[1].1.max_micro_usd),
            (None, None)
        );
        for (_, r) in spawned.iter() {
            assert_eq!(
                r.config_cap,
                SpawnCap {
                    max_turns: Some(10),
                    max_micro_usd: Some(500_000)
                }
            );
        }
        assert!(
            BRIEF_PROMPT.contains("When to stop") && BRIEF_PROMPT.contains("budget: max_turns="),
            "{BRIEF_PROMPT}"
        );
        let schema = &Subagents::new().tools()[0].input_schema;
        assert!(
            schema["properties"]["max_turns"].is_object()
                && schema["properties"]["max_usd"].is_object()
        );
    }

    /// Decision 0032 §1: the spawn returns at once and says the sub-agents
    /// run in the background and report back; waiting is optional. The
    /// tool's description says the same, and nothing is spawned attached.
    #[tokio::test]
    async fn the_spawn_returns_at_once_and_says_they_report_back() {
        let (ext, tree) = loaded(None).await;
        let out = ext
            .call("spawn_agents", json!({ "tasks": ["a"] }), &call_ctx())
            .await
            .unwrap();
        let text = said(&out);
        assert!(text.contains(REPORTS_REACH_YOU), "{text}");
        assert!(
            text.contains("in the background") && text.contains("Reports reach you on their own"),
            "{text}"
        );
        assert!(
            text.contains("do not wait to gather their results"),
            "{text}"
        );
        assert!(
            text.contains("Call wait_for only when your next step needs a result"),
            "{text}"
        );
        assert!(!tree.spawned.lock()[0].1.attached, "nobody waits on it");
        let description = &Subagents::new().tools()[0].description;
        assert!(description.contains("in the background"), "{description}");
        assert!(
            description.contains("Reports reach you on their own"),
            "{description}"
        );
        assert!(
            description.contains("Do not call wait_for to gather results"),
            "{description}"
        );
        assert!(
            description.contains("wait only when your next step needs a result"),
            "{description}"
        );
    }

    #[tokio::test]
    async fn fewer_than_the_cap_runs_with_what_was_asked() {
        let (ext, tree) = loaded(Some(json!({ "max_children": 3 }))).await;
        ext.call(
            "spawn_agents",
            json!({ "tasks": ["a", "b"], "max_agents": 2 }),
            &call_ctx(),
        )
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
            &ext.call(
                "spawn_agents",
                json!({ "tasks": ["a", "b", "c", "d", "e"] }),
                &call_ctx(),
            )
            .await
            .unwrap(),
        );
        assert!(
            text.contains("limit is 4"),
            "the extension's default cap: {text}"
        );
    }

    #[tokio::test]
    async fn more_tasks_than_max_agents_asks_to_merge() {
        let (ext, _) = loaded(None).await;
        let out = ext
            .call(
                "spawn_agents",
                json!({ "tasks": ["a", "b", "c"], "max_agents": 2 }),
                &call_ctx(),
            )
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

    /// Decision 0034 §1, §4: every task is tried and answered on its own —
    /// `started <id>` or `refused: <why>` — and a partial spawn is `ok`; a
    /// refused task takes no id. Only when none starts does the call fail.
    #[tokio::test]
    async fn each_task_is_answered_and_a_partial_spawn_is_ok() {
        let (ext, tree) = loaded(None).await;
        tree.refuse.lock().push("b".to_owned());
        let out = ext
            .call(
                "spawn_agents",
                json!({ "tasks": ["a", "b", "c"] }),
                &call_ctx(),
            )
            .await
            .unwrap();
        assert!(matches!(out, Outcome::Ok { .. }), "{out:?}");
        let text = said(&out);
        assert!(text.contains("1. started sub-1"), "{text}");
        assert!(
            text.contains("2. refused: asked for 3, the limit is 2 (set by tree.maxChildren)"),
            "{text}"
        );
        assert!(
            text.contains("3. started sub-2"),
            "the refused task took no id: {text}"
        );
        assert_eq!(tree.spawned.lock().len(), 2);

        let (ext, tree) = loaded(None).await;
        tree.refuse.lock().push("a".to_owned());
        let out = ext
            .call("spawn_agents", json!({ "tasks": ["a"] }), &call_ctx())
            .await
            .unwrap();
        assert!(
            matches!(&out, Outcome::Failed { message, .. } if message.contains("none started") && message.contains("1. refused: ")),
            "{out:?}"
        );
    }
}
