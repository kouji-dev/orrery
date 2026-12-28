//! The internal agent tools (decision 0008 §4).
//!
//! Core gives every agent the same tools to act on its run. A harness cannot
//! replace or redefine them — they are the agent interface — but they pass the
//! policy like any tool (invariant 2), and a tool that cannot apply is not
//! offered: an agent alone in its run sees none of them, the main agent has no
//! `report`, and only a sub-agent can `escalate`.
//!
//! Spawning is not here. Sub-agents are an extension (decision 0009), which
//! registers its own tool and spawns through [`Agents::spawn`].

use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use async_trait::async_trait;
use orrery_proto::{AgentScope, Availability, MessageMode, Outcome, ToolRef};
use orrery_tools::{CallCtx, ToolError, ToolHost, ToolSpec};
use serde_json::{Value, json};

use crate::{Agents, MAIN, SpawnError};

/// The extension id the internal tools are registered under.
pub const EXT: &str = "agent";

/// The internal tools, as a tool host. Holds the tree weakly and is wired to
/// it after both exist: the registry is built before the kernel, and the tree
/// runs agents on the kernel.
#[derive(Default)]
pub struct AgentTools {
    agents: OnceLock<Weak<Agents>>,
    offers: OnceLock<Arc<orrery_ext_api::offer::ExtRegistry>>,
}

impl std::fmt::Debug for AgentTools {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentTools").finish_non_exhaustive()
    }
}

/// One internal tool: its name, what it tells the model, and its arguments.
struct Def {
    name: &'static str,
    description: &'static str,
    schema: fn() -> Value,
    applies: fn(&AgentState) -> bool,
}

/// What decides whether a tool applies to an agent right now.
struct AgentState {
    is_main: bool,
    others: bool,
    /// Some extension exposes an action or shared state.
    offers: bool,
}

const DEFS: &[Def] = &[
    Def {
        name: "agent_done",
        description: "Finish your task. `summary` is what your creator (the agent that started you) is told. End your turn after calling it.",
        schema: || {
            obj(
                &[("summary", "string", "What you did, for your creator.")],
                &["summary"],
            )
        },
        applies: |s| !s.is_main,
    },
    Def {
        name: "agent_fail",
        description: "Give up on your task, saying why. Your creator is told.",
        schema: || {
            obj(
                &[("reason", "string", "Why you cannot finish.")],
                &["reason"],
            )
        },
        applies: |s| !s.is_main,
    },
    Def {
        name: "report",
        description: "Send your creator a message; it reads it after its current step.",
        schema: || {
            obj(
                &[("message", "string", "What to tell your creator.")],
                &["message"],
            )
        },
        applies: |s| !s.is_main,
    },
    Def {
        name: "send_message",
        description: "Send another agent in this run a message. mode: steer (its next step), queue (after its current task) or inject (context, no wake).",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "to": { "type": "string", "description": "The agent's id, from list_agents." },
                    "message": { "type": "string" },
                    "mode": { "type": "string", "enum": ["steer", "queue", "inject"], "default": "queue" }
                },
                "required": ["to", "message"]
            })
        },
        applies: |s| s.others,
    },
    Def {
        name: "ask",
        description: "Ask another agent a question and wait for its reply. You are suspended meanwhile; it costs nothing.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "to": { "type": "string" },
                    "question": { "type": "string" },
                    "timeout_s": { "type": "integer", "minimum": 1 }
                },
                "required": ["to", "question"]
            })
        },
        applies: |s| s.others,
    },
    Def {
        name: "reply",
        description: "Answer a question another agent asked you (its id is in the question).",
        schema: || {
            json!({
                "type": "object",
                "properties": { "id": { "type": "integer" }, "answer": { "type": "string" } },
                "required": ["id", "answer"]
            })
        },
        applies: |s| s.others,
    },
    Def {
        name: "list_agents",
        description: "The agents of this run: id, creator (`parent`), status, availability.",
        schema: || json!({ "type": "object", "properties": {} }),
        applies: |s| s.others,
    },
    Def {
        name: "wait_for",
        description: "Usually not needed. Reports reach you on their own: each agent you spawn reports back when it is done, as your next turn or inside this one. Do not wait to gather results for the person: tell them what you started and carry on or end your turn. Wait only when your next step needs a result. Waits until the given agents finish (all, or any one); you are suspended meanwhile, and the person's messages wait too. Returns one outcome per agent: its report, its failure, a budget stop or cancellation with what it found so far, or — at a check-in (every 5 min by default) — where each still-working one is. Before spawning an agent again for the same task, read its outcome or agent_inspect it: a stopped agent's findings are in its outcome.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "agents": { "type": "array", "items": { "type": "string" } },
                    "all": { "type": "boolean", "default": true },
                    "timeout_s": { "type": "integer", "minimum": 1 },
                    "check_in_s": { "type": "integer", "minimum": 1, "description": "Wake me with a digest after this many seconds if they are still working." }
                },
                "required": ["agents"]
            })
        },
        applies: |s| s.others,
    },
    Def {
        name: "agent_inspect",
        description: "Look at an agent of this run without disturbing it: its state, the tool call it is on, its last steps, turns and cost so far, and its report if it has one. detail \"thread\" adds its whole thread.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "The agent's id, from list_agents or spawn_agents." },
                    "detail": { "type": "string", "enum": ["summary", "thread"], "default": "summary" }
                },
                "required": ["id"]
            })
        },
        applies: |s| s.others,
    },
    Def {
        name: "set_availability",
        description: "open: messages may steer you. focused: steers become queued messages. closed: only your creator or the person reach you.",
        schema: || {
            json!({
                "type": "object",
                "properties": { "availability": { "type": "string", "enum": ["open", "focused", "closed"] } },
                "required": ["availability"]
            })
        },
        applies: |s| s.others,
    },
    Def {
        name: "escalate",
        description: "Raise a question for the person. It goes to the main agent, which asks them.",
        schema: || {
            obj(
                &[("question", "string", "What you need the person to decide.")],
                &["question"],
            )
        },
        applies: |s| !s.is_main,
    },
    Def {
        name: "read_state",
        description: "Read a value an extension shares, e.g. read_state(extension=\"theme\", key=\"current\"). An extension's operations are tools of their own: call them directly.",
        schema: || {
            json!({
                "type": "object",
                "properties": { "extension": { "type": "string" }, "key": { "type": "string" } },
                "required": ["extension", "key"]
            })
        },
        applies: |s| s.offers,
    },
    Def {
        name: "claim",
        description: "Claim a file or area before you change it. Refused, naming who holds it, if another agent has it.",
        schema: || {
            obj(
                &[("resource", "string", "e.g. file:src/auth.rs")],
                &["resource"],
            )
        },
        applies: |s| s.others,
    },
    Def {
        name: "release",
        description: "Release a claim you hold.",
        schema: || {
            obj(
                &[("resource", "string", "What you claimed.")],
                &["resource"],
            )
        },
        applies: |s| s.others,
    },
];

fn obj(fields: &[(&str, &str, &str)], required: &[&str]) -> Value {
    let mut props = serde_json::Map::new();
    for (name, ty, description) in fields {
        props.insert(
            (*name).to_owned(),
            json!({ "type": ty, "description": description }),
        );
    }
    json!({ "type": "object", "properties": props, "required": required })
}

impl AgentTools {
    /// A host with no tree yet.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Wire it to the tree. Once.
    pub fn attach(&self, agents: &Arc<Agents>) {
        let _ = self.agents.set(Arc::downgrade(agents));
    }

    /// Wire it to what extensions registered (decision 0010). Once.
    pub fn set_offers(&self, offers: Arc<orrery_ext_api::offer::ExtRegistry>) {
        let _ = self.offers.set(offers);
    }

    /// Every internal tool, to register under [`EXT`].
    #[must_use]
    pub fn specs() -> Vec<ToolSpec> {
        DEFS.iter()
            .map(|d| {
                let mut spec = ToolSpec::new(d.name);
                spec.description = d.description.to_owned();
                spec.input_schema = (d.schema)();
                spec
            })
            .collect()
    }

    /// The names, for a generated reference and the `agent_tools` prompt
    /// section.
    #[must_use]
    pub fn reference() -> Vec<(&'static str, &'static str)> {
        DEFS.iter().map(|d| (d.name, d.description)).collect()
    }

    /// The `agent_tools` prompt section: what `{{agent_tools}}` in a system
    /// prompt expands to (decision 0008 §4). Documents every internal tool, so
    /// a harness's prompt can say when to use which.
    #[must_use]
    pub fn prompt_section() -> String {
        let mut out = String::from(
            "You may be one of several agents in this run. These tools act on the run; each is offered only when it applies to you:
",
        );
        for d in DEFS {
            out.push_str(&format!(
                "- {}: {}
",
                d.name, d.description
            ));
        }
        out
    }

    /// The generated reference, `harness/docs/reference/agent-tools.md`.
    #[must_use]
    pub fn reference_markdown() -> String {
        let mut out = String::from(concat!(
            "# Internal agent tools

",
            "Generated from `orrery-agents/src/tools.rs` by `AgentTools::reference_markdown`; ",
            "a test fails when this file and the code disagree. Decision ",
            "[0008](../decisions/0008-run-and-agents.md) §4.

",
            "Every agent gets these tools. A harness cannot replace or redefine them, but ",
            "they pass the policy like any tool, and one that cannot apply is not offered: ",
            "an agent alone in its run sees none of them.

",
            "Put `{{agent_tools}}` in a `systemPrompt` to include this list in the prompt.\n\n",
            "An agent is in the run from the moment its spawn returns `started <id>`, its brief still ",
            "being written in the background (decision [0034](../decisions/0034-briefs-never-block-a-spawn.md)): ",
            "`list_agents` and `agent_inspect` show it busy `writing its brief`, `wait_for` waits for it as ",
            "for any agent, and a message to it waits for its first run. A brief that comes back empty ",
            "twice does not cost the agent: it starts from its task, and its outcome says `no brief: <why>`.\n\n",
            "| Tool | Offered to | Does | Arguments |
| --- | --- | --- | --- |
",
        ));
        for d in DEFS {
            let who = match d.name {
                "agent_done" | "agent_fail" | "report" | "escalate" => "sub-agents",
                "read_state" => "any agent, once an extension shares state",
                _ => "any agent, once the run has more than one",
            };
            let schema = (d.schema)();
            let args: Vec<String> = schema["properties"]
                .as_object()
                .map(|p| p.keys().map(|k| format!("`{k}`")).collect())
                .unwrap_or_default();
            out.push_str(&format!(
                "| `{}` | {who} | {} | {} |
",
                d.name,
                d.description.replace('|', r"\|"),
                if args.is_empty() {
                    "—".to_owned()
                } else {
                    args.join(", ")
                }
            ));
        }
        out.push('\n');
        out.push_str(&crate::tasks::reference_markdown());
        out
    }

    fn tree(&self) -> Option<Arc<Agents>> {
        self.agents.get().and_then(Weak::upgrade)
    }

    /// Whether this tool is offered to this agent right now.
    #[must_use]
    pub fn offered(&self, scope: &AgentScope, r#ref: &ToolRef) -> bool {
        if r#ref.ext.as_str() != EXT {
            return true;
        }
        let offers = self
            .offers
            .get()
            .is_some_and(|o| !o.extensions().is_empty());
        let others = self.tree().is_some_and(|a| a.count() > 1);
        if self.tree().is_none() && !offers {
            return false;
        }
        let state = AgentState {
            is_main: scope.agent == MAIN,
            others,
            offers,
        };
        DEFS.iter()
            .find(|d| d.name == r#ref.name)
            .is_some_and(|d| (d.applies)(&state))
    }
}

impl orrery_tools::OfferFilter for AgentTools {
    fn offered(&self, scope: &AgentScope, r#ref: &ToolRef) -> bool {
        AgentTools::offered(self, scope, r#ref)
    }
}

fn text(s: impl Into<String>) -> Outcome {
    Outcome::Ok {
        surface: None,
        value: Some(Value::String(s.into())),
    }
}

fn failed(code: &str, message: impl Into<String>) -> Outcome {
    Outcome::Failed {
        code: code.to_owned(),
        message: message.into(),
    }
}

// The error *is* the tool's answer, so it is an `Outcome` by value: boxing it
// would only be unboxed again one line later.
#[allow(clippy::result_large_err)]
fn arg<'a>(input: &'a Value, key: &str) -> Result<&'a str, Outcome> {
    input
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            failed(
                "bad-arguments",
                format!("`{key}` is required: a non-empty string"),
            )
        })
}

fn timeout(input: &Value) -> Option<Duration> {
    input
        .get("timeout_s")
        .and_then(Value::as_u64)
        .map(Duration::from_secs)
}

#[async_trait]
impl ToolHost for AgentTools {
    async fn call(
        &self,
        r#ref: &ToolRef,
        input: Value,
        ctx: &CallCtx,
    ) -> Result<Outcome, ToolError> {
        let me = ctx.scope.agent.clone();
        if let Some(offers) = self.offers.get()
            && let Some(done) = offered_call(offers, &me, &r#ref.name, &input).await
        {
            return Ok(match done {
                Ok(o) | Err(o) => o,
            });
        }
        let Some(agents) = self.tree() else {
            return Ok(failed("no-run", "no run is going"));
        };
        Ok(match dispatch(&agents, &me, &r#ref.name, &input).await {
            Ok(o) | Err(o) => o,
        })
    }
}

/// `read_state`, over what extensions share; `None` for any other tool.
async fn offered_call(
    offers: &Arc<orrery_ext_api::offer::ExtRegistry>,
    me: &str,
    name: &str,
    input: &Value,
) -> Option<Result<Outcome, Outcome>> {
    use orrery_ext_api::offer::Caller;
    let caller = Caller::Agent(me.to_owned());
    Some(match name {
        "read_state" => {
            let (ext, key) = match (arg(input, "extension"), arg(input, "key")) {
                (Ok(e), Ok(k)) => (e, k),
                (Err(o), _) | (_, Err(o)) => return Some(Err(o)),
            };
            offers
                .state_read(&caller, ext, key)
                .map(|v| Outcome::Ok {
                    surface: None,
                    value: Some(v),
                })
                .map_err(|e| failed("state", e.to_string()))
        }
        _ => return None,
    })
}

async fn dispatch(
    agents: &Arc<Agents>,
    me: &str,
    name: &str,
    input: &Value,
) -> Result<Outcome, Outcome> {
    match name {
        "agent_done" => {
            let summary = arg(input, "summary")?;
            agents.report_result(me, summary);
            Ok(text("recorded; end your turn now"))
        }
        "agent_fail" => {
            let reason = arg(input, "reason")?;
            agents.report_failure(me, reason);
            Ok(text("recorded; end your turn now"))
        }
        "report" => {
            let message = arg(input, "message")?;
            let parent = agents
                .get(me)
                .and_then(|a| a.parent)
                .ok_or_else(|| failed("no-parent", "you have no creator to report to"))?;
            deliver(agents, me, &parent, message, MessageMode::Queue)
        }
        "send_message" => {
            let to = arg(input, "to")?;
            let message = arg(input, "message")?;
            let mode = match input.get("mode").and_then(Value::as_str).unwrap_or("queue") {
                "steer" => MessageMode::Steer,
                "inject" => MessageMode::Inject,
                "queue" => MessageMode::Queue,
                other => {
                    return Err(failed(
                        "bad-arguments",
                        format!("mode `{other}`: use steer, queue or inject"),
                    ));
                }
            };
            deliver(agents, me, to, message, mode)
        }
        "ask" => {
            let to = arg(input, "to")?;
            let question = arg(input, "question")?;
            agents
                .ask(me, to, question, timeout(input))
                .await
                .map(text)
                .map_err(|e| failed("wait", e.to_string()))
        }
        "reply" => {
            let id = input.get("id").and_then(Value::as_u64).ok_or_else(|| {
                failed("bad-arguments", "`id` is required: the question's number")
            })?;
            let answer = arg(input, "answer")?;
            agents
                .reply(me, id, answer)
                .map(|asker| text(format!("answered {asker}")))
                .map_err(|e| failed("reply", e.to_string()))
        }
        "list_agents" => Ok(Outcome::Ok {
            surface: None,
            value: Some(serde_json::to_value(agents.list()).unwrap_or(Value::Null)),
        }),
        "wait_for" => {
            let targets: Vec<String> = input
                .get("agents")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .filter(|v: &Vec<String>| !v.is_empty())
                .ok_or_else(|| failed("bad-arguments", "`agents` is required: a list of ids"))?;
            let all = input.get("all").and_then(Value::as_bool).unwrap_or(true);
            let check_in = input
                .get("check_in_s")
                .and_then(Value::as_u64)
                .map(Duration::from_secs);
            agents
                .wait_for(me, &targets, all, timeout(input), check_in)
                .await
                .map(|report| Outcome::Ok {
                    surface: None,
                    value: Some(report.to_value()),
                })
                .map_err(|e| failed("wait", e.to_string()))
        }
        "agent_inspect" => {
            let id = arg(input, "id")?;
            let thread = match input
                .get("detail")
                .and_then(Value::as_str)
                .unwrap_or("summary")
            {
                "summary" => false,
                "thread" => true,
                other => {
                    return Err(failed(
                        "bad-arguments",
                        format!("detail `{other}`: use summary or thread"),
                    ));
                }
            };
            agents
                .inspect(id, thread)
                .await
                .map(|i| Outcome::Ok {
                    surface: None,
                    value: Some(serde_json::to_value(i).unwrap_or(Value::Null)),
                })
                .map_err(|e| failed("inspect", e))
        }
        "set_availability" => {
            let a = match arg(input, "availability")? {
                "open" => Availability::Open,
                "focused" => Availability::Focused,
                "closed" => Availability::Closed,
                other => {
                    return Err(failed(
                        "bad-arguments",
                        format!("`{other}`: use open, focused or closed"),
                    ));
                }
            };
            agents.set_availability(me, a);
            Ok(text("ok"))
        }
        "escalate" => {
            let question = arg(input, "question")?;
            deliver(
                agents,
                me,
                MAIN,
                &format!("needs the person: {question}"),
                MessageMode::Queue,
            )
        }
        "claim" => {
            let resource = arg(input, "resource")?;
            agents
                .claim(me, resource)
                .map(|()| text(format!("{resource} is yours")))
                .map_err(|holder| failed("claimed", format!("{resource} is claimed by {holder}")))
        }
        "release" => {
            let resource = arg(input, "resource")?;
            if agents.release(me, resource) {
                Ok(text("released"))
            } else {
                Err(failed("not-claimed", format!("you do not hold {resource}")))
            }
        }
        other => Err(failed(
            "no-such-tool",
            format!("no internal tool `{other}`"),
        )),
    }
}

#[allow(clippy::result_large_err)]
fn deliver(
    agents: &Arc<Agents>,
    me: &str,
    to: &str,
    message: &str,
    mode: MessageMode,
) -> Result<Outcome, Outcome> {
    agents
        .send(me, to, message, mode)
        .map(|d| {
            text(if let Some(why) = d.resumed {
                format!(
                    "{} had stopped ({why}): your message started it again",
                    d.to
                )
            } else if d.as_asked {
                format!("delivered to {}", d.to)
            } else {
                format!("{} is focused: queued for after its current task", d.to)
            })
        })
        .map_err(|e| failed("message", e.to_string()))
}

/// The registry's one host, with the internal tools in front of it: a call to
/// `agent.*` goes to them, everything else to the host underneath.
pub struct WithAgentTools {
    tools: Arc<AgentTools>,
    rest: Arc<dyn ToolHost>,
}

impl WithAgentTools {
    /// Put the internal tools in front of `rest`.
    #[must_use]
    pub fn new(tools: Arc<AgentTools>, rest: Arc<dyn ToolHost>) -> Arc<Self> {
        Arc::new(Self { tools, rest })
    }
}

impl std::fmt::Debug for WithAgentTools {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WithAgentTools").finish_non_exhaustive()
    }
}

#[async_trait]
impl ToolHost for WithAgentTools {
    async fn call(
        &self,
        r#ref: &ToolRef,
        input: Value,
        ctx: &CallCtx,
    ) -> Result<Outcome, ToolError> {
        if r#ref.ext.as_str() == EXT {
            self.tools.call(r#ref, input, ctx).await
        } else {
            self.rest.call(r#ref, input, ctx).await
        }
    }
}

impl From<SpawnError> for Outcome {
    fn from(e: SpawnError) -> Self {
        failed("spawn", e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The committed reference is what the code generates.
    #[test]
    fn the_reference_doc_matches_the_code() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../docs/reference/agent-tools.md");
        let want = AgentTools::reference_markdown();
        let got = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        if std::env::var_os("ORRERY_WRITE_REFERENCE").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &want).unwrap();
            return;
        }
        assert_eq!(
            got, want,
            "docs/reference/agent-tools.md is stale: rerun with ORRERY_WRITE_REFERENCE=1"
        );
    }

    #[test]
    fn the_prompt_section_names_every_tool() {
        let section = AgentTools::prompt_section();
        for (name, _) in AgentTools::reference() {
            assert!(section.contains(name), "{name} missing");
        }
    }
}
