//! Decision 0021: agents are Markdown files — a header, then the agent's
//! system prompt — and this extension manages them: it reads them, and runs
//! one through core's spawn when asked.
//!
//! - **Where:** `~/.orrery/agents/*.md` and `<workspace>/.orrery/agents/*.md`
//!   (found by discovery, closest layer's per name — the workspace's only in
//!   a trusted workspace), plus the folders `dirs` names.
//! - **Registers:** each agent as an agent definition (`ctx.agent`); a
//!   prompt section naming them for the model that delegates; a narrowing
//!   policy per tool allowlist (`builtin.bash(readonly)`); `/agents`, and
//!   `/agent` as its alias.
//! - **Creates** agents with an agent (decision 0023): `/agents create <what
//!   it is for>` runs the agent-creator, whose system prompt is
//!   `prompts/agent-creator.md`. It infers the file, asks the person only
//!   what it must (`agents.ask-person`), and saves it with `agents.write`, which
//!   writes nowhere but the two agent folders and checks the file first.
//!   `agents.create` with explicit fields stays, for a caller that has them.
//! - **Never widens:** a agent's tools and grant narrow at spawn; an
//!   allowlist can refuse a call, never allow one the engine refused.
//! - **Starts from a brief** (decision 0026): an agent runs as core's
//!   `Summary` spawn — its creator's model writes a brief from its
//!   conversation with [`BRIEF_PROMPT`], or `briefPrompt` from
//!   `[extensions.agents]` — unless its file's `context:` header, or the
//!   `agents.spawn` call, says otherwise.
//!
//! Core reads no agent file.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod parse;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::offer::{
    AgentsHandle, CallError, Caller, ExtCtx, PolicyHandler, SpawnCap, SpawnContext, SpawnRequest,
    ToolCtx, ToolHandler, usd_to_micro,
};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_proto::{ExtId, Outcome};
use serde_json::Value;

pub use parse::{AgentFile, ParseError, parse};

/// The extension's id.
pub const ID: &str = "agents";

const MANIFEST: &str = include_str!("../orrery.toml");

/// The agent-creator's system prompt (decision 0023), a file anyone can read
/// and change like any agent's.
pub const CREATOR_PROMPT: &str = include_str!("../prompts/agent-creator.md");

/// What an agent's brief is written with when `briefPrompt` is unset
/// (decision 0026): a file anyone can read, and replace through config.
pub const BRIEF_PROMPT: &str = include_str!("../prompts/brief.md");

/// What the agent-creator runs as: `agent-creator-1`.
pub const CREATOR: &str = "agent-creator";

/// All the agent-creator is given: it reads the project, asks the person,
/// and saves an agent file — it writes nothing else.
pub const CREATOR_TOOLS: [&str; 5] = [
    "builtin.read",
    "builtin.grep",
    "builtin.glob",
    "agents.ask-person",
    "agents.write",
];

/// The commands `readonly` allows: ones that only read. Anything chained,
/// piped or redirected is refused whatever the pattern.
pub const READONLY: [&str; 22] = [
    "ls",
    "ls *",
    "dir",
    "dir *",
    "pwd",
    "cat *",
    "head *",
    "tail *",
    "wc *",
    "grep *",
    "rg *",
    "find *",
    "tree",
    "tree *",
    "git status",
    "git status *",
    "git diff",
    "git diff *",
    "git log *",
    "git show *",
    "git blame *",
    "Get-Content *",
];

/// Its parameters, from `[extensions.agents]`, plus what the harness
/// adds: the files discovery found and the workspace.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// More folders of `*.md` agents. A relative one starts at the
    /// workspace. A name the layers already define is not replaced.
    #[serde(default)]
    pub dirs: Vec<String>,
    /// What an agent's brief is written with (decision 0026), in place of
    /// [`BRIEF_PROMPT`]: `briefPrompt = "…"`.
    #[serde(default, rename = "briefPrompt")]
    pub brief_prompt: Option<String>,
    /// An agent's turns when neither the call nor the brief says (decision
    /// 0029 §2): `maxTurns = 10`. Unset: core's 16.
    #[serde(default, rename = "maxTurns")]
    pub max_turns: Option<u32>,
    /// An agent's cost cap in dollars when neither the call nor the brief
    /// says (decision 0029 §2): `maxUsd = 0.5`. Unset: none.
    #[serde(default, rename = "maxUsd")]
    pub max_usd: Option<f64>,
    /// Found by discovery (added by the harness).
    #[serde(default, rename = "$found")]
    pub found: Vec<Found>,
    /// The workspace (added by the harness).
    #[serde(default, rename = "$workspace")]
    pub workspace: Option<String>,
    /// The user layer's directory, `~/.orrery` (added by the harness):
    /// where `/agents create` writes unless asked for the workspace.
    #[serde(default, rename = "$user")]
    pub user: Option<String>,
}

/// One agent file discovery found.
#[derive(Debug, serde::Deserialize)]
pub struct Found {
    /// Its path.
    pub path: String,
    /// The layer it came from: `user`, `workspace`, …
    #[serde(default)]
    pub layer: String,
}

/// The extension.
#[derive(Debug, Default, Clone, Copy)]
pub struct Agents;

/// One agent as `/agents` lists it.
#[derive(Clone, Debug)]
struct Listed {
    name: String,
    from: String,
    description: String,
    tools: Vec<String>,
    /// Why it has no command of its own, when it has none.
    clash: Option<String>,
}

/// Every agent file to read, in order, each with where it came from.
fn files(config: &Config) -> Vec<(PathBuf, String)> {
    let mut out: Vec<(PathBuf, String)> = config
        .found
        .iter()
        .map(|f| (PathBuf::from(&f.path), f.layer.clone()))
        .collect();
    let base = config.workspace.as_deref().map(PathBuf::from);
    for dir in &config.dirs {
        let dir = PathBuf::from(dir);
        let dir = match (&base, dir.is_relative()) {
            (Some(b), true) => b.join(dir),
            _ => dir,
        };
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut extra: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "md"))
            .collect();
        extra.sort();
        let label = dir.display().to_string();
        for p in extra {
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned());
            let taken = out
                .iter()
                .any(|(q, _)| q.file_stem().map(|s| s.to_string_lossy().into_owned()) == stem);
            if !taken {
                out.push((p, label.clone()));
            }
        }
    }
    out
}

/// A command matches a pattern: `*` is anything, the rest is literal.
fn matches(pattern: &str, command: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == command;
    }
    let mut rest = command;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(part) else {
                return false;
            };
            rest = r;
        } else if i + 1 == parts.len() {
            return rest.ends_with(part);
        } else {
            let Some(at) = rest.find(part) else {
                return false;
            };
            rest = &rest[at + part.len()..];
        }
    }
    true
}

/// What chains, pipes or redirects: never under an allowlist, since `ls; rm`
/// would otherwise pass as `ls *`.
fn chains(command: &str) -> bool {
    ["&&", "||", ";", "|", ">", "<", "`", "$(", "\n"]
        .iter()
        .any(|m| command.contains(m))
}

/// A agent's tool allowlists, as a policy on the agents spawned as it.
struct Allowlist {
    agent: String,
    /// Per tool, the expanded patterns and how they were written.
    tools: BTreeMap<String, (Vec<String>, String)>,
}

impl Allowlist {
    /// Whether `agent` was spawned as this agent: `code-reviewer-2`.
    fn is_mine(&self, agent: &str) -> bool {
        agent
            .strip_prefix(&self.agent)
            .and_then(|r| r.strip_prefix('-'))
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    }
}

impl PolicyHandler for Allowlist {
    fn deny(&self, _subject: &str, _tool: &str, _input: &Value) -> Option<String> {
        None
    }

    fn deny_for(&self, agent: &str, _subject: &str, tool: &str, input: &Value) -> Option<String> {
        if !self.is_mine(agent) {
            return None;
        }
        let (patterns, written) = self.tools.get(tool)?;
        let command = input
            .get("command")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        let refuse = || {
            Some(format!(
                "`{}` may run `{tool}` only for: {written}",
                self.agent
            ))
        };
        if chains(command) {
            return refuse();
        }
        if command.starts_with("find ")
            && (command.contains("-delete") || command.contains("-exec"))
        {
            return refuse();
        }
        if patterns.iter().any(|p| matches(p, command)) {
            None
        } else {
            refuse()
        }
    }
}

/// What every spawn of this extension shares: the brief prompt and the
/// configured cap (decisions 0026, 0029 §2).
#[derive(Debug)]
struct Brief {
    prompt: String,
    cap: SpawnCap,
}

/// The agent core's spawn runs for one file (decision 0021): its system
/// prompt, tools, grant, model and effort, attached — the caller waits — and
/// its result back as the folded block every client draws.
async fn run_one(
    handle: &AgentsHandle,
    caller: &Caller,
    file: &AgentFile,
    task: &str,
    context: Option<SpawnContext>,
    brief: &Brief,
    asked: SpawnCap,
) -> Result<Value, CallError> {
    if task.trim().is_empty() {
        return Err(CallError::BadArgument {
            field: "task".into(),
            message: format!("say what `{}` should do", file.def.name),
        });
    }
    let def = &file.def;
    // The call's, else the file's header, else a brief (decision 0026).
    let context = context.or(file.context).unwrap_or(SpawnContext::Summary);
    let request = SpawnRequest {
        task: task.to_owned(),
        name: Some(def.name.clone()),
        tools: (!def.tools.is_empty()).then(|| def.tools.clone()),
        model: def.model.clone(),
        system_prompt: def.prompt.clone(),
        grant: (def.grant != orrery_proto::GrantSpec::default()).then(|| def.grant.clone()),
        effort: def.effort.clone(),
        context,
        attached: true,
        brief_prompt: (context == SpawnContext::Summary).then(|| brief.prompt.clone()),
        max_turns: asked.max_turns,
        max_micro_usd: asked.max_micro_usd,
        config_cap: brief.cap,
        ..SpawnRequest::default()
    };
    run_spawn(handle, caller, &def.name, request).await
}

/// Spawn `request` through core, attached, under the one who asked, and
/// return what it said with the block to draw, labelled `label`.
async fn run_spawn(
    handle: &AgentsHandle,
    caller: &Caller,
    label: &str,
    request: SpawnRequest,
) -> Result<Value, CallError> {
    let Some(agents) = handle.get() else {
        return Err(CallError::Failed(
            "core's agent tree is not reachable".into(),
        ));
    };
    // The one who asked is its creator: an agent calling this tool, or the
    // main thread for a person's command.
    let creator = match caller {
        Caller::Agent(id) => id.clone(),
        _ => "main".to_owned(),
    };
    let started = std::time::Instant::now();
    let id = agents
        .spawn_as(ID, &creator, request)
        .await
        .map_err(CallError::Failed)?;
    let (state, text) = match agents.join(&id).await {
        Ok(report) => ("done", own_words(&report)),
        Err(why) => ("failed", why),
    };
    let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    // The person's block is the agent's words; the `steps:` line is for
    // the model, which gets the whole of it below (decision 0030).
    let surface = orrery_ext_api::offer::agent_result_surface(label, state, ms, &without_steps(&text));
    // Under the agent's id (decision 0025): the block the host drew while it
    // ran is replaced by its result, one block from spawn to end.
    Ok(orrery_ext_api::offer::with_surface_id(
        Value::String(format!("[{id} {state}]\n{text}")),
        &id,
        &surface,
    ))
}

/// What the agent said, without the tree's `[id finished · …]` label: the
/// block already names it and how it ended.
fn own_words(report: &str) -> String {
    match report.strip_prefix('[').and_then(|r| r.split_once("] ")) {
        Some((label, rest)) if label.contains(" finished") => rest.to_owned(),
        _ => report.to_owned(),
    }
}

/// `text` without the report's `steps: …` line, which tells the producer
/// what the agent did; the person's block has no use for it.
fn without_steps(text: &str) -> String {
    text.lines()
        .filter(|l| !l.starts_with("steps: "))
        .collect::<Vec<_>>()
        .join("
")
}

/// `agents.spawn`: the tool the model calls — "review my code" — naming the
/// agent whose description fits.
struct Spawn {
    agents: AgentsHandle,
    brief: Arc<Brief>,
    files: Arc<Vec<AgentFile>>,
}

#[async_trait]
impl ToolHandler for Spawn {
    async fn call(&self, input: Value, ctx: &ToolCtx) -> Result<Value, CallError> {
        let name = input
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let Some(file) = self.files.iter().find(|f| f.def.name == name) else {
            return Err(CallError::BadArgument {
                field: "name".into(),
                message: format!(
                    "no agent `{name}`; these exist: {}",
                    self.files
                        .iter()
                        .map(|f| f.def.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            });
        };
        let context = match input.get("context").and_then(Value::as_str) {
            Some(c) => Some(
                SpawnContext::parse(c).map_err(|message| CallError::BadArgument {
                    field: "context".into(),
                    message,
                })?,
            ),
            None => None,
        };
        let task = input
            .get("task")
            .and_then(Value::as_str)
            .unwrap_or_default();
        // Its cap, when the call gives one (decision 0029 §2, level 1).
        let asked = SpawnCap {
            max_turns: input
                .get("max_turns")
                .and_then(Value::as_u64)
                .and_then(|t| u32::try_from(t).ok()),
            max_micro_usd: input.get("max_usd").and_then(Value::as_f64).and_then(usd_to_micro),
        };
        run_one(&self.agents, &ctx.caller, file, task, context, &self.brief, asked).await
    }
}

/// `agents.<name>`, whose command is `/<name> <task>`: the same spawn, for
/// one agent.
struct One {
    agents: AgentsHandle,
    brief: Arc<Brief>,
    file: AgentFile,
}

#[async_trait]
impl ToolHandler for One {
    async fn call(&self, input: Value, ctx: &ToolCtx) -> Result<Value, CallError> {
        let task = input
            .get("task")
            .and_then(Value::as_str)
            .unwrap_or_default();
        run_one(&self.agents, &ctx.caller, &self.file, task, None, &self.brief, SpawnCap::default()).await
    }
}

/// `/agents run <name> <task>`: any agent, whatever its own command.
struct Run {
    agents: AgentsHandle,
    brief: Arc<Brief>,
    files: Arc<Vec<AgentFile>>,
}

#[async_trait]
impl ToolHandler for Run {
    async fn call(&self, input: Value, ctx: &ToolCtx) -> Result<Value, CallError> {
        let arg = input
            .get("arg")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let (name, task) = arg.split_once(char::is_whitespace).unwrap_or((arg, ""));
        let Some(file) = self.files.iter().find(|f| f.def.name == name) else {
            return Err(CallError::BadArgument {
                field: "arg".into(),
                message: format!(
                    "`/agents run <name> <task>`: no agent `{name}`; these exist: {}",
                    self.files
                        .iter()
                        .map(|f| f.def.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            });
        };
        run_one(&self.agents, &ctx.caller, file, task.trim(), None, &self.brief, SpawnCap::default()).await
    }
}

/// `/agents`: the agents this harness has.
struct List(Arc<Vec<Listed>>);

#[async_trait]
impl ToolHandler for List {
    async fn call(&self, _input: Value, _ctx: &ToolCtx) -> Result<Value, CallError> {
        Ok(Value::String(listing(&self.0)))
    }
}

/// The two places an agent file goes: the user layer's, and the
/// workspace's.
#[derive(Clone, Debug)]
struct Folders {
    user: Option<PathBuf>,
    workspace: Option<PathBuf>,
}

impl Folders {
    /// The folder `where` names: `user` (the default) or `workspace`.
    fn dir(&self, r#where: &str) -> Result<PathBuf, CallError> {
        match r#where {
            "workspace" => self
                .workspace
                .as_ref()
                .map(|w| w.join(".orrery").join("agents")),
            "" | "user" => self.user.as_ref().map(|u| u.join("agents")),
            other => {
                return Err(CallError::BadArgument {
                    field: "where".into(),
                    message: format!("`{other}`: user (global) or workspace (local)"),
                });
            }
        }
        .ok_or_else(|| CallError::Failed("no folder to write the agent to".into()))
    }

    /// What the agent-creator is told about them.
    fn describe(&self) -> String {
        let show = |p: &Option<PathBuf>| {
            p.as_ref()
                .map_or_else(|| "(none here)".to_owned(), |p| p.display().to_string())
        };
        format!(
            "- Global (`where: user`): {}\n- Local (`where: workspace`): {}",
            show(&self.user.as_ref().map(|u| u.join("agents"))),
            show(
                &self
                    .workspace
                    .as_ref()
                    .map(|w| w.join(".orrery").join("agents"))
            ),
        )
    }
}

/// A name an agent file can have: it becomes `/<name>`.
fn check_name(name: &str) -> Result<(), CallError> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(CallError::BadArgument {
            field: "name".into(),
            message: format!(
                "`{name}`: lowercase letters, digits and `-`, e.g. `{}`",
                orrery_proto::tool::command::slug(if name.is_empty() {
                    "code reviewer"
                } else {
                    name
                })
            ),
        });
    }
    Ok(())
}

/// `agents.create`: write an agent file from explicit fields, no model — the
/// direct path, for a caller that has them all (decision 0023 §2).
struct Create {
    folders: Folders,
}

#[async_trait]
impl ToolHandler for Create {
    async fn call(&self, input: Value, _ctx: &ToolCtx) -> Result<Value, CallError> {
        // `arg` is the whole input at once as a JSON object (a script's
        // `/agents create {…}`); anything else has no name in it.
        let typed = input
            .get("arg")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_owned();
        let input = if orrery_proto::tool::command::is_object(&typed) {
            serde_json::from_str(&typed).map_err(|e| CallError::BadArgument {
                field: "arg".into(),
                message: format!(
                    "not a JSON object of name, description, tools, system_prompt, where: {e}"
                ),
            })?
        } else {
            input
        };
        let get = |k: &str| {
            input
                .get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default()
                .to_owned()
        };
        let name = get("name");
        if name.is_empty() {
            return Err(CallError::BadArgument {
                field: "name".into(),
                message: if typed.is_empty() {
                    "is missing: give the agent a name, e.g. code-reviewer".to_owned()
                } else {
                    format!(
                        "is missing: got only `{typed}`. Give name and description, or type `/agents create {typed}` and an agent writes it"
                    )
                },
            });
        }
        check_name(&name)?;
        let description = get("description");
        if description.is_empty() {
            return Err(CallError::BadArgument {
                field: "description".into(),
                message: "say when to use it: the model reads it to choose this agent".into(),
            });
        }
        let dir = self.folders.dir(&get("where"))?;
        let path = dir.join(format!("{name}.md"));
        if path.exists() {
            return Err(CallError::Failed(format!(
                "{} exists already: edit it instead",
                path.display()
            )));
        }
        let mut text = format!("---\nname: {name}\ndescription: {description}\n");
        let tools = get("tools");
        if !tools.is_empty() {
            text.push_str(&format!("tools: [{tools}]\n"));
        }
        text.push_str("---\n");
        text.push_str(&get("system_prompt"));
        text.push('\n');
        // What is written must read back as an agent: refuse it otherwise.
        parse(&path, &text).map_err(|e| CallError::BadArgument {
            field: "tools".into(),
            message: e.message,
        })?;
        std::fs::create_dir_all(&dir)
            .map_err(|e| CallError::Failed(format!("{}: {e}", dir.display())))?;
        std::fs::write(&path, &text)
            .map_err(|e| CallError::Failed(format!("{}: {e}", path.display())))?;
        Ok(Value::String(format!(
            "created {} — it is an agent from the next session (`/{name} <task>`)",
            path.display()
        )))
    }
}

/// `/agents create <what it is for>` (and `/agent create`): runs the
/// agent-creator (decision 0023). A JSON object instead is a script's whole
/// input, written directly by `agents.create`.
struct Author {
    agents: AgentsHandle,
    create: Arc<Create>,
    folders: Folders,
}

#[async_trait]
impl ToolHandler for Author {
    async fn call(&self, input: Value, ctx: &ToolCtx) -> Result<Value, CallError> {
        let text = input
            .get("arg")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_owned();
        if orrery_proto::tool::command::is_object(&text) {
            return self
                .create
                .call(serde_json::json!({ "arg": text }), ctx)
                .await;
        }
        let mut prompt = CREATOR_PROMPT.trim_end().to_owned();
        prompt.push_str("\n\n## This harness\n\nThe tools an agent can be given here:\n");
        let mut tools = self.agents.get().map(|t| t.tools()).unwrap_or_default();
        tools.sort();
        if tools.is_empty() {
            prompt.push_str("- (this harness did not say; leave `tools` out)\n");
        }
        for (name, description) in tools {
            let line = description.lines().next().unwrap_or_default();
            let line: String = line.chars().take(110).collect();
            prompt.push_str(&format!("- `{name}`: {line}\n"));
        }
        prompt.push_str("\nWhere agent files go:\n");
        prompt.push_str(&self.folders.describe());
        prompt.push('\n');
        let task = if text.is_empty() {
            "The person asked for a new agent without saying what it is for. Ask them what it should do \
             (one free-text question), then create it."
                .to_owned()
        } else {
            format!("Create this agent: {text}")
        };
        let request = SpawnRequest {
            task,
            name: Some(CREATOR.to_owned()),
            system_prompt: Some(prompt),
            tools: Some(CREATOR_TOOLS.iter().map(|t| (*t).to_owned()).collect()),
            context: SpawnContext::Fresh,
            attached: true,
            ..SpawnRequest::default()
        };
        run_spawn(&self.agents, &ctx.caller, CREATOR, request).await
    }
}

/// `agents.ask-person`: a question to the person, answered in the dock — a choice
/// when `choices` are given, free text otherwise (decision 0023).
struct Ask;

#[async_trait]
impl ToolHandler for Ask {
    async fn call(&self, input: Value, ctx: &ToolCtx) -> Result<Value, CallError> {
        let question = input
            .get("question")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        if question.is_empty() {
            return Err(CallError::BadArgument {
                field: "question".into(),
                message: "say what to ask the person".into(),
            });
        }
        let choices: Vec<String> = input
            .get("choices")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|c| c.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        ctx.ask_person(question, &choices)
            .await
            .map(Value::String)
            .map_err(|e| match e {
                CallError::Failed(why) => CallError::Failed(format!(
                    "{why}. Nothing was written: run `orrery` and type `/agents create …` there, \
                 or call agents.create with name, description, tools, system_prompt and where"
                )),
                other => other,
            })
    }
}

/// `agents.write`: save a whole agent file — the agent-creator's only way to
/// write. Only into the two agent folders, only a new file, and only once it
/// reads back as an agent: a refusal says what to fix (decision 0023).
struct Write {
    folders: Folders,
}

#[async_trait]
impl ToolHandler for Write {
    async fn call(&self, input: Value, _ctx: &ToolCtx) -> Result<Value, CallError> {
        let get = |k: &str| {
            input
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let name = get("name").trim().to_owned();
        check_name(&name)?;
        let dir = self.folders.dir(get("where").trim())?;
        let path = dir.join(format!("{name}.md"));
        if path.exists() {
            return Err(CallError::Failed(format!(
                "{} exists already: pick another name, or ask the person",
                path.display()
            )));
        }
        let content = get("content");
        let fix = |message: String| CallError::BadArgument {
            field: "content".into(),
            message: format!("{message} — fix the file and call agents.write again"),
        };
        let file = parse(&path, &content).map_err(|e| fix(e.to_string()))?;
        if file.def.name != name {
            return Err(fix(format!(
                "its header names `{}`, not `{name}`",
                file.def.name
            )));
        }
        if file
            .def
            .prompt
            .as_deref()
            .is_none_or(|p| p.trim().is_empty())
        {
            return Err(fix(
                "the body is empty: under the header, write the agent's system prompt — its role, how it works, \
                 its input, its output, its limits, examples"
                    .to_owned(),
            ));
        }
        std::fs::create_dir_all(&dir)
            .map_err(|e| CallError::Failed(format!("{}: {e}", dir.display())))?;
        std::fs::write(&path, &content)
            .map_err(|e| CallError::Failed(format!("{}: {e}", path.display())))?;
        Ok(Value::String(format!(
            "saved {} — `{name}` is an agent from the next session: /{name} <task>",
            path.display()
        )))
    }
}

fn listing(listed: &[Listed]) -> String {
    if listed.is_empty() {
        return concat!(
            "No agents yet. `/agents create <what it is for>` has an agent write one, or put one in ~/.orrery/agents/<name>.md or .orrery/agents/<name>.md:\n",
            "  ---\n",
            "  name: code-reviewer\n",
            "  description: Reviews a change for bugs. Use after code changes.\n",
            "  tools: [builtin.read, builtin.grep, builtin.bash(readonly)]\n",
            "  ---\n",
            "  You are a code reviewer…"
        )
        .to_owned();
    }
    let rows: Vec<[String; 5]> = std::iter::once([
        "AGENT".into(),
        "COMMAND".into(),
        "FROM".into(),
        "TOOLS".into(),
        "WHAT IT DOES".into(),
    ])
    .chain(listed.iter().map(|l| {
        let tools = if l.tools.is_empty() {
            "(the spawner's)".to_owned()
        } else {
            l.tools.join(", ")
        };
        let command = match &l.clash {
            None => format!("/{}", l.name),
            Some(_) => format!("/agents run {}", l.name),
        };
        [
            l.name.clone(),
            command,
            l.from.clone(),
            tools,
            l.description.clone(),
        ]
    }))
    .collect();
    let width = |c: usize| rows.iter().map(|r| r[c].chars().count()).max().unwrap_or(0);
    let (a, b, c, d) = (width(0), width(1), width(2), width(3));
    let mut out: Vec<String> = rows
        .iter()
        .map(|r| {
            format!(
                "{:<a$}  {:<b$}  {:<c$}  {:<d$}  {}",
                r[0], r[1], r[2], r[3], r[4]
            )
            .trim_end()
            .to_owned()
        })
        .collect();
    for l in listed {
        if let Some(why) = &l.clash {
            out.push(format!("! {}: no /{} — {why}", l.name, l.name));
        }
    }
    out.join("\n")
}

fn activation(message: String) -> HostError {
    HostError::Load {
        ext: ExtId::new(ID).expect("a literal ext id"),
        stage: orrery_proto::LoadStage::Activate,
        message,
    }
}

/// Read every agent file, in order: the first of a name wins.
///
/// # Errors
///
/// The first file that is not a agent, naming it.
pub fn read_all(config: &Config) -> Result<Vec<(AgentFile, String, PathBuf)>, String> {
    let mut out: Vec<(AgentFile, String, PathBuf)> = Vec::new();
    for (path, from) in files(config) {
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let agent = parse(Path::new(&path), &text).map_err(|e| e.to_string())?;
        if out.iter().any(|(p, _, _)| p.def.name == agent.def.name) {
            continue;
        }
        out.push((agent, from, path));
    }
    Ok(out)
}

#[async_trait]
impl NativeExtension for Agents {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-agents/orrery.toml"
    }

    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    async fn register(&self, ctx: &ExtCtx) -> Result<(), HostError> {
        // Declared in config.toml, or it offers nothing (decision 0010).
        if !ctx.declared() {
            return Ok(());
        }
        let config: Config = ctx.config().map_err(|e| activation(e.to_string()))?;
        let found = read_all(&config).map_err(activation)?;
        let bad = |e: orrery_ext_api::offer::RegisterError| activation(e.to_string());
        let handle = ctx.agents_handle();
        let brief = Arc::new(Brief {
            prompt: config
                .brief_prompt
                .clone()
                .unwrap_or_else(|| BRIEF_PROMPT.to_owned()),
            cap: SpawnCap {
                max_turns: config.max_turns,
                max_micro_usd: config.max_usd.and_then(usd_to_micro),
            },
        });
        let mut listed = Vec::new();
        let mut files = Vec::new();
        for (file, from, _) in found {
            let def = file.def.clone();
            if !file.allow.is_empty() {
                let tools = file
                    .allow
                    .iter()
                    .map(|(tool, written)| {
                        let expanded: Vec<String> = written
                            .iter()
                            .flat_map(|p| {
                                if p == "readonly" {
                                    READONLY.iter().map(|s| (*s).to_owned()).collect()
                                } else {
                                    vec![p.clone()]
                                }
                            })
                            .collect();
                        (tool.clone(), (expanded, written.join(", ")))
                    })
                    .collect();
                ctx.policy(
                    &format!("allowlist:{}", def.name),
                    Arc::new(Allowlist {
                        agent: def.name.clone(),
                        tools,
                    }),
                )
                .map_err(bad)?
                .keep();
            }
            // One tool per agent, whose command is its name (decision 0021).
            // A command another tool holds, or one a name cannot be, leaves it
            // reachable through `/agents run`, and `/agents` says why.
            let tool = ToolDef::new(def.name.clone())
                .described(format!(
                    "Run the `{}` agent on a task and wait for its result. {}",
                    def.name,
                    def.description.clone().unwrap_or_default()
                ))
                .with_schema(serde_json::json!({
                    "type": "object",
                    "properties": { "task": { "type": "string", "description": "What it should do", "x-required": true } },
                    "required": ["task"]
                }));
            let one = Arc::new(One {
                agents: handle.clone(),
                brief: Arc::clone(&brief),
                file: file.clone(),
            });
            let clash = match ctx.tool(tool.clone().with_command(def.name.clone()), one.clone()) {
                Ok(d) => {
                    d.keep();
                    None
                }
                Err(e) => {
                    ctx.tool(tool, one).map_err(bad)?.keep();
                    Some(e.to_string())
                }
            };
            listed.push(Listed {
                name: def.name.clone(),
                from,
                description: def.description.clone().unwrap_or_default(),
                tools: file.allow.keys().fold(def.tools.clone(), |mut t, k| {
                    if let Some(slot) = t.iter_mut().find(|x| *x == k) {
                        slot.push_str(&format!("({})", file.allow[k].join(", ")));
                    }
                    t
                }),
                clash,
            });
            ctx.agent(def).map_err(bad)?.keep();
            files.push(file);
        }
        let files = Arc::new(files);
        if !listed.is_empty() {
            let mut section = String::from(
                "Agents you can delegate to — call agents.spawn(name, task) when a request fits one's description:",
            );
            for l in &listed {
                section.push_str(&format!("\n- {}: {}", l.name, l.description));
            }
            ctx.prompt_section("agents", section).map_err(bad)?.keep();
            let names: Vec<&str> = listed.iter().map(|l| l.name.as_str()).collect();
            ctx.tool(
                ToolDef::new("spawn")
                    .described(
                        "Delegate a task to one of the agents listed in your instructions. It runs attached: \
                         you wait until it is done and this call returns its result, so use it when your next \
                         step needs that result; there is nothing to wait_for afterwards. Pick the agent whose \
                         description fits the request.",
                    )
                    .with_schema(serde_json::json!({
                        "type": "object",
                        "properties": {
                            "name": { "type": "string", "enum": names, "description": "Which agent" },
                            "task": { "type": "string", "description": "What it should do, complete on its own" },
                            "context": { "type": "string", "enum": ["fresh", "fork", "summary"], "description": "What it starts from: summary (a brief written from this conversation) unless its file or the person says fresh (its task alone) or fork (the whole conversation)" },
                            "max_turns": { "type": "integer", "minimum": 1, "description": "Turns it may take, when the person or the task calls for other than the default (16)" },
                            "max_usd": { "type": "number", "minimum": 0, "description": "Dollars it may spend, when the person set a cost limit" }
                        },
                        "required": ["name", "task"]
                    })),
                Arc::new(Spawn { agents: handle.clone(), brief: Arc::clone(&brief), files: Arc::clone(&files) }),
            )
            .map_err(bad)?
            .keep();
        }
        let folders = Folders {
            user: config.user.as_deref().map(PathBuf::from),
            workspace: config.workspace.as_deref().map(PathBuf::from),
        };
        let arg = |what: &str| {
            serde_json::json!({
                "type": "object",
                "properties": { "arg": { "type": "string", "description": what } }
            })
        };
        let run = Arc::new(Run {
            agents: handle.clone(),
            brief,
            files,
        });
        let list = Arc::new(List(Arc::new(listed)));
        let create = Arc::new(Create {
            folders: folders.clone(),
        });
        let author = Arc::new(Author {
            agents: handle.clone(),
            create: Arc::clone(&create),
            folders: folders.clone(),
        });
        ctx.tool(
            ToolDef::new("run")
                .described("Run any agent by name: `/agents run <name> <task>`.")
                .with_command("agents run")
                .with_schema(arg("<name> <task>")),
            run.clone(),
        )
        .map_err(bad)?
        .keep();
        ctx.tool(
            ToolDef::new("list")
                .described(
                    "The agents this harness has: name, command, where, tools, what each does.",
                )
                .with_command("agents")
                .with_schema(serde_json::json!({ "type": "object", "properties": {} })),
            list.clone(),
        )
        .map_err(bad)?
        .keep();
        ctx.tool(
            ToolDef::new("author")
                .described(
                    "Create a new agent: an agent-creator writes its whole file from what the person wants — \
                     `/agents create <what it is for, or its name>`.",
                )
                .with_command("agents create")
                .with_schema(arg("What the agent is for, or its name")),
            author.clone(),
        )
        .map_err(bad)?
        .keep();
        ctx.tool(
            ToolDef::new("create")
                .described(
                    "Write a new agent file from explicit fields, no model: name, description, tools, \
                     system_prompt; where is user (global, the default) or workspace (local).",
                )
                .with_schema(serde_json::json!({
                    "type": "object",
                    "properties": {
                        "arg": { "type": "string", "description": "All of it at once, as a JSON object" },
                        "name": { "type": "string", "description": "Its name: lowercase, digits and -" },
                        "description": { "type": "string", "description": "When to use it" },
                        "tools": { "type": "string", "description": "The tools it may use, comma-separated" },
                        "system_prompt": { "type": "string", "description": "Its system prompt" },
                        "where": { "type": "string", "enum": ["user", "workspace"], "description": "user (global) or workspace (local)" }
                    }
                })),
            create,
        )
        .map_err(bad)?
        .keep();
        ctx.tool(
            ToolDef::new("ask-person")
                .described("Ask the person a question and wait for the answer: a choice when choices are given, free text otherwise.")
                .with_schema(serde_json::json!({
                    "type": "object",
                    "properties": {
                        "question": { "type": "string", "description": "What to ask" },
                        "choices": { "type": "array", "items": { "type": "string" }, "description": "The answers to offer, if it is a choice" }
                    },
                    "required": ["question"]
                })),
            Arc::new(Ask),
        )
        .map_err(bad)?
        .keep();
        ctx.tool(
            ToolDef::new("write")
                .described(
                    "Save a whole agent file (header and system prompt) as `<name>.md` in the global (where: user) \
                     or local (where: workspace) agents folder. It is checked as the harness loads agents; a \
                     refusal says what to fix.",
                )
                .with_schema(serde_json::json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "The agent's name, as in its header" },
                        "where": { "type": "string", "enum": ["user", "workspace"], "description": "user (global) or workspace (local)" },
                        "content": { "type": "string", "description": "The whole file: header, then the system prompt" }
                    },
                    "required": ["name", "where", "content"]
                })),
            Arc::new(Write { folders }),
        )
        .map_err(bad)?
        .keep();
        // `/agent`, singular, reaches the same (decision 0023 §3). An agent
        // file that took one of these names keeps it: the alias steps aside.
        for (name, command, handler) in [
            ("agent", "agent", list as Arc<dyn ToolHandler>),
            ("agent-run", "agent run", run as Arc<dyn ToolHandler>),
            (
                "agent-create",
                "agent create",
                author as Arc<dyn ToolHandler>,
            ),
        ] {
            let def = ToolDef::new(name)
                .described(format!(
                    "The same as /agents{}.",
                    command.strip_prefix("agent").unwrap_or_default()
                ))
                .with_command(command)
                .with_schema(arg("As its /agents form takes"));
            if let Ok(d) = ctx.tool(def, handler) {
                d.keep();
            }
        }
        Ok(())
    }

    async fn call(&self, tool: &str, _input: Value, _ctx: &CallCtx) -> Result<Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: ExtId::new(ID).expect("a literal ext id"),
            tool: tool.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_ext_api::offer::{Caller, ExtRegistry};
    use serde_json::json;

    const REVIEWER: &str = "---\nname: code-reviewer\ndescription: Reviews a change\ntools: [builtin.read, builtin.bash(readonly)]\n---\nYou are a code reviewer.\n";

    fn home(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        dir
    }

    async fn loaded(params: Value) -> (Arc<ExtRegistry>, Result<(), HostError>) {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), ID, params);
        let r = Agents.register(&ctx).await;
        (reg, r)
    }

    #[tokio::test]
    async fn it_registers_each_agent_its_section_command_and_allowlist() {
        let dir = home(&[("code-reviewer.md", REVIEWER), ("notes.txt", "no")]);
        let found = json!([{ "path": dir.path().join("code-reviewer.md").display().to_string(), "layer": "user" }]);
        let (reg, r) = loaded(json!({ "$found": found })).await;
        r.unwrap();
        let def = reg.agent_definition("code-reviewer").unwrap();
        assert_eq!(def.prompt.as_deref(), Some("You are a code reviewer."));
        assert_eq!(def.tools, vec!["builtin.read", "builtin.bash"]);
        let sections = reg.prompt_sections();
        assert!(
            sections
                .iter()
                .any(|(_, _, t)| t.contains("- code-reviewer: Reviews a change")),
            "{sections:?}"
        );
        let (tools, _, commands) = reg.show(ID).unwrap();
        for t in [
            "code-reviewer",
            "spawn",
            "run",
            "list",
            "create",
            "author",
            "ask-person",
            "write",
        ] {
            assert!(tools.iter().any(|x| x == t), "tool `{t}` in {tools:?}");
        }
        let typed: Vec<&str> = commands.iter().map(|c| c.name.as_str()).collect();
        for c in [
            "code-reviewer",
            "agents",
            "agents run",
            "agents create",
            "agent",
            "agent run",
            "agent create",
        ] {
            assert!(typed.contains(&c), "command `/{c}` in {typed:?}");
        }
        let said = reg
            .call(&Caller::Person, ID, "list", json!({}))
            .await
            .unwrap();
        let said = said.as_str().unwrap();
        assert!(
            said.contains("builtin.bash(readonly)") && said.contains("/code-reviewer"),
            "{said}"
        );

        let policy = reg.policies().into_iter().find(|(e, _)| e == ID).unwrap().1;
        let bash = |cmd: &str, agent: &str| {
            policy.deny_for(agent, "agent", "builtin.bash", &json!({ "command": cmd }))
        };
        assert_eq!(bash("git diff HEAD~1", "code-reviewer-1"), None);
        let no = bash("rm -rf target", "code-reviewer-1").unwrap();
        assert!(
            no.contains("`code-reviewer` may run `builtin.bash` only for: readonly"),
            "{no}"
        );
        assert!(
            bash("ls; rm -rf .", "code-reviewer-1").is_some(),
            "a chain is refused"
        );
        assert!(bash("find . -delete", "code-reviewer-1").is_some());
        assert_eq!(
            bash("rm -rf target", "main"),
            None,
            "only agents spawned as the agent"
        );
        assert_eq!(bash("rm -rf target", "code-reviewer-x"), None);

        reg.unload(ID);
        assert!(
            reg.agent_definitions().is_empty(),
            "unloading removes every agent"
        );
        assert!(reg.policies().is_empty(), "…and its allowlists");
    }

    /// Decision 0034 §5: `agents.spawn` runs attached and says so — the call
    /// returns the result, so it is for when the next step needs it, and
    /// there is nothing to `wait_for` afterwards.
    #[tokio::test]
    async fn the_spawn_says_it_runs_attached_and_returns_the_result() {
        let dir = home(&[("code-reviewer.md", REVIEWER)]);
        let found = json!([{ "path": dir.path().join("code-reviewer.md").display().to_string(), "layer": "user" }]);
        let (reg, r) = loaded(json!({ "$found": found })).await;
        r.unwrap();
        let tools = reg.tools();
        let spawn = &tools
            .iter()
            .find(|(e, t)| e == ID && t.name == "spawn")
            .expect("agents.spawn is offered")
            .1
            .description;
        assert!(spawn.contains("It runs attached"), "{spawn}");
        assert!(spawn.contains("this call returns its result"), "{spawn}");
        assert!(spawn.contains("use it when your next step needs that result"), "{spawn}");
        assert!(spawn.contains("nothing to wait_for afterwards"), "{spawn}");
        let one = &tools
            .iter()
            .find(|(e, t)| e == ID && t.name == "code-reviewer")
            .expect("the agent's own tool")
            .1
            .description;
        assert!(one.contains("wait for its result"), "{one}");
    }

    #[tokio::test]
    async fn dirs_add_folders_without_replacing_a_layers_agent() {
        let layer = home(&[("code-reviewer.md", REVIEWER)]);
        let extra = home(&[
            ("code-reviewer.md", "---\ndescription: shadow\n---\n"),
            (
                "writer.md",
                "---\ndescription: Writes docs\n---\nYou write.",
            ),
        ]);
        let found = json!([{ "path": layer.path().join("code-reviewer.md").display().to_string(), "layer": "workspace" }]);
        let (reg, r) =
            loaded(json!({ "$found": found, "dirs": [extra.path().display().to_string()] })).await;
        r.unwrap();
        assert_eq!(
            reg.agent_definition("code-reviewer")
                .unwrap()
                .description
                .as_deref(),
            Some("Reviews a change")
        );
        assert_eq!(
            reg.agent_definition("writer").unwrap().prompt.as_deref(),
            Some("You write.")
        );
    }

    #[tokio::test]
    async fn a_bad_file_fails_the_load_naming_it_and_nothing_stays() {
        let dir = home(&[("bad.md", "---\ncolor: red\n---\n")]);
        let found =
            json!([{ "path": dir.path().join("bad.md").display().to_string(), "layer": "user" }]);
        let (_, r) = loaded(json!({ "$found": found })).await;
        let e = r.unwrap_err().to_string();
        assert!(
            e.contains("bad.md:2") && e.contains("unknown key `color`"),
            "{e}"
        );
    }

    #[tokio::test]
    async fn with_no_agent_files_agents_says_where_to_put_one() {
        let (reg, r) = loaded(json!({})).await;
        r.unwrap();
        let said = reg
            .call(&Caller::Person, ID, "list", json!({}))
            .await
            .unwrap();
        assert!(
            said.as_str()
                .unwrap()
                .contains("~/.orrery/agents/<name>.md"),
            "{said}"
        );
        assert!(
            reg.prompt_sections().is_empty(),
            "no section to say nothing"
        );
    }

    #[tokio::test]
    async fn undeclared_it_offers_nothing() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::undeclared(reg.clone(), ID);
        Agents.register(&ctx).await.unwrap();
        assert!(reg.show(ID).is_none());
    }

    #[test]
    fn the_shipped_example_is_a_agent() {
        let text = include_str!("../examples/code-reviewer.md");
        let p = parse(Path::new("examples/code-reviewer.md"), text).unwrap();
        assert_eq!(p.def.name, "code-reviewer");
        assert_eq!(p.allow["builtin.bash"], vec!["readonly"]);
    }

    #[test]
    fn patterns_match_as_globs() {
        assert!(matches("git diff *", "git diff HEAD"));
        assert!(!matches("git diff *", "git push"));
        assert!(matches("ls", "ls"));
        assert!(!matches("ls", "ls -la"));
        assert!(matches("a*c*e", "abcde"));
    }

    #[test]
    fn the_persons_block_has_no_steps_line() {
        assert_eq!(
            without_steps("Two findings.
found so far: x
steps: 2 turns · read ×1"),
            "Two findings.
found so far: x"
        );
        assert_eq!(without_steps("plain"), "plain");
    }

    #[test]
    fn a_result_is_the_agents_own_words() {
        assert_eq!(
            own_words("[code-reviewer-1 finished · completed] Two findings."),
            "Two findings."
        );
        assert_eq!(own_words("[not a label] kept"), "[not a label] kept");
        assert_eq!(own_words("plain"), "plain");
    }
    /// Core's tree, as far as the extension reaches it: records what was
    /// spawned, and answers a join with a canned report.
    #[derive(Default)]
    struct FakeTree {
        spawned: parking_lot::Mutex<Vec<(String, String, SpawnRequest)>>,
    }

    /// The person, answering every question with `answer` and noting it.
    struct FakePerson {
        answer: String,
        asked: parking_lot::Mutex<Vec<(String, Vec<String>)>>,
    }

    #[async_trait]
    impl orrery_ext_api::offer::PersonAsker for FakePerson {
        async fn ask(&self, question: &str, choices: &[String]) -> Result<String, String> {
            self.asked
                .lock()
                .push((question.to_owned(), choices.to_vec()));
            Ok(self.answer.clone())
        }
    }

    #[async_trait]
    impl orrery_ext_api::offer::AgentsFacade for FakeTree {
        async fn spawn(&self, parent: &str, request: SpawnRequest) -> Result<String, String> {
            self.spawn_as("?", parent, request).await
        }
        async fn spawn_as(
            &self,
            ext: &str,
            parent: &str,
            request: SpawnRequest,
        ) -> Result<String, String> {
            let mut s = self.spawned.lock();
            let id = format!(
                "{}-{}",
                request.name.clone().unwrap_or_default(),
                s.len() + 1
            );
            s.push((ext.to_owned(), parent.to_owned(), request));
            Ok(id)
        }
        async fn join(&self, id: &str) -> Result<String, String> {
            Ok(format!("{id}: two findings\nsecond line"))
        }
        fn list(&self) -> Vec<orrery_proto::AgentInfo> {
            Vec::new()
        }
        fn limit_exceeded(&self, _key: &str, _asked: u64, _limit: u64) {}
        fn tools(&self) -> Vec<(String, String)> {
            vec![
                ("builtin.read".into(), "Read a file.\nMore.".into()),
                ("builtin.bash".into(), "Run a command.".into()),
            ]
        }
    }

    async fn with_tree(
        files: &[(&str, &str)],
    ) -> (Arc<ExtRegistry>, Arc<FakeTree>, tempfile::TempDir) {
        let dir = home(files);
        let found: Vec<Value> = files
            .iter()
            .map(|(n, _)| json!({ "path": dir.path().join(n).display().to_string(), "layer": "user" }))
            .collect();
        let reg = ExtRegistry::new();
        let tree = Arc::new(FakeTree::default());
        reg.set_agents(tree.clone());
        let ctx = ExtCtx::new(
            reg.clone(),
            ID,
            json!({ "$found": found, "$user": dir.path().display().to_string(), "$workspace": dir.path().display().to_string() }),
        );
        Agents.register(&ctx).await.unwrap();
        (reg, tree, dir)
    }

    /// Decision 0021: `agents.spawn` runs the named agent through core, with
    /// its system prompt, tools and model, attached, under the one who asked;
    /// the result comes back with the folded block to draw.
    #[tokio::test]
    async fn spawn_runs_the_agent_through_core_attached_and_returns_its_block() {
        let reviewer = "---\nname: code-reviewer\ndescription: Reviews\ntools: [builtin.read]\nmodel: small\neffort: low\n---\nYou review.";
        let (reg, tree, _dir) = with_tree(&[("code-reviewer.md", reviewer)]).await;
        let out = reg
            .call(
                &Caller::Agent("main".into()),
                ID,
                "spawn",
                json!({ "name": "code-reviewer", "task": "look at it" }),
            )
            .await
            .unwrap();
        let (value, surface) = orrery_ext_api::offer::split_surface(out);
        assert!(
            value.as_str().unwrap().contains("[code-reviewer-1 done]"),
            "{value}"
        );
        let surface = surface.expect("a block to draw");
        assert_eq!(
            surface.id,
            Some(orrery_ext_api::offer::surface_id("code-reviewer-1")),
            "the block is the agent's, by its id (decision 0025)"
        );
        match &surface.kind {
            orrery_proto::SurfaceKind::Custom { kind, payload, .. } => {
                assert_eq!(kind, orrery_ext_api::offer::AGENT_RESULT_KIND);
                assert_eq!(payload["name"], "code-reviewer");
                assert_eq!(payload["state"], "done");
            }
            other => panic!("{other:?}"),
        }
        let spawned = tree.spawned.lock();
        let (ext, parent, r) = &spawned[0];
        assert_eq!((ext.as_str(), parent.as_str()), (ID, "main"));
        assert!(r.attached, "the caller waits");
        assert_eq!(r.system_prompt.as_deref(), Some("You review."));
        assert_eq!(r.tools.as_deref(), Some(&["builtin.read".to_owned()][..]));
        assert_eq!(r.model.as_deref(), Some("small"));
        assert_eq!(r.effort.as_deref(), Some("low"));
        assert_eq!(r.context, SpawnContext::Summary, "a brief by default (decision 0026)");
        assert_eq!(r.brief_prompt.as_deref(), Some(BRIEF_PROMPT));
    }

    /// Decision 0029 §2: `agents.spawn` passes the call's `max_turns` /
    /// `max_usd` as level 1 and `[extensions.agents] maxTurns` / `maxUsd` as
    /// level 3; core resolves them with the brief's.
    #[tokio::test]
    async fn spawn_passes_the_calls_cap_and_the_configs() {
        let reviewer = "---
name: code-reviewer
description: Reviews
---
You review.";
        let dir = home(&[("code-reviewer.md", reviewer)]);
        let found = json!([{ "path": dir.path().join("code-reviewer.md").display().to_string(), "layer": "user" }]);
        let reg = ExtRegistry::new();
        let tree = Arc::new(FakeTree::default());
        reg.set_agents(tree.clone());
        let ctx = ExtCtx::new(reg.clone(), ID, json!({ "$found": found, "maxTurns": 10, "maxUsd": 0.5 }));
        Agents.register(&ctx).await.unwrap();
        let main = Caller::Agent("main".into());
        reg.call(&main, ID, "spawn", json!({ "name": "code-reviewer", "task": "x", "max_turns": 4, "max_usd": 1.25 }))
            .await
            .unwrap();
        reg.call(&main, ID, "code-reviewer", json!({ "task": "y" })).await.unwrap();
        let spawned = tree.spawned.lock();
        let (_, _, called) = &spawned[0];
        assert_eq!((called.max_turns, called.max_micro_usd), (Some(4), Some(1_250_000)));
        let (_, _, plain) = &spawned[1];
        assert_eq!((plain.max_turns, plain.max_micro_usd), (None, None));
        for (_, _, r) in spawned.iter() {
            assert_eq!(r.config_cap, SpawnCap { max_turns: Some(10), max_micro_usd: Some(500_000) });
        }
    }

    /// Decision 0026: an agent starts from a brief written with the shipped
    /// prompt, or `briefPrompt` from the config (the file alone reproduces
    /// it, decision 0003); the file's `context:` header wins, and so does the
    /// call's `context`.
    #[tokio::test]
    async fn an_agent_starts_from_a_brief_unless_its_file_or_the_call_says() {
        let reviewer = "---\nname: code-reviewer\ndescription: Reviews\n---\nYou review.";
        let fresh = "---\nname: fresh-one\ndescription: Starts fresh\ncontext: fresh\n---\nYou start fresh.";
        let dir = home(&[("code-reviewer.md", reviewer), ("fresh-one.md", fresh)]);
        let found: Vec<Value> = ["code-reviewer.md", "fresh-one.md"]
            .iter()
            .map(|n| json!({ "path": dir.path().join(n).display().to_string(), "layer": "user" }))
            .collect();
        let reg = ExtRegistry::new();
        let tree = Arc::new(FakeTree::default());
        reg.set_agents(tree.clone());
        let ctx = ExtCtx::new(reg.clone(), ID, json!({ "$found": found, "briefPrompt": "Brief the reviewer tersely." }));
        Agents.register(&ctx).await.unwrap();
        let person = Caller::Agent("main".into());
        reg.call(&person, ID, "code-reviewer", json!({ "task": "look" })).await.unwrap();
        reg.call(&person, ID, "fresh-one", json!({ "task": "go" })).await.unwrap();
        reg.call(&person, ID, "spawn", json!({ "name": "code-reviewer", "task": "x", "context": "fork" }))
            .await
            .unwrap();
        let spawned = tree.spawned.lock();
        let (_, _, configured) = &spawned[0];
        assert_eq!(configured.context, SpawnContext::Summary);
        assert_eq!(configured.brief_prompt.as_deref(), Some("Brief the reviewer tersely."), "the config's prompt");
        let (_, _, header) = &spawned[1];
        assert_eq!(header.context, SpawnContext::Fresh, "the file's `context:` wins");
        assert_eq!(header.brief_prompt, None, "no brief for a fresh start");
        let (_, _, asked) = &spawned[2];
        assert_eq!(asked.context, SpawnContext::Fork, "the call's `context` wins");
        assert!(BRIEF_PROMPT.contains("What not to touch"), "{BRIEF_PROMPT}");
    }

    /// A person's `/code-reviewer <task>` is the same spawn, under the main
    /// thread; `/agents run <name> <task>` reaches any agent; an unknown
    /// name lists the ones there are.
    #[tokio::test]
    async fn commands_and_run_reach_the_same_spawn_and_unknown_names_are_listed() {
        let (reg, tree, _dir) = with_tree(&[("code-reviewer.md", REVIEWER)]).await;
        reg.call(
            &Caller::Person,
            ID,
            "code-reviewer",
            json!({ "task": "the diff" }),
        )
        .await
        .unwrap();
        reg.call(
            &Caller::Person,
            ID,
            "run",
            json!({ "arg": "code-reviewer the tests" }),
        )
        .await
        .unwrap();
        {
            let spawned = tree.spawned.lock();
            assert_eq!(spawned.len(), 2);
            assert_eq!(
                spawned[0].1, "main",
                "a person's command is the main thread's"
            );
            assert_eq!(spawned[1].2.task, "the tests");
        }
        let e = reg
            .call(&Caller::Person, ID, "run", json!({ "arg": "writer x" }))
            .await
            .unwrap_err();
        assert!(
            e.to_string()
                .contains("no agent `writer`; these exist: code-reviewer"),
            "{e}"
        );
        let e = reg
            .call(
                &Caller::Person,
                ID,
                "code-reviewer",
                json!({ "task": "  " }),
            )
            .await
            .unwrap_err();
        assert!(
            e.to_string().contains("say what `code-reviewer` should do"),
            "{e}"
        );
    }

    /// An agent whose name is another tool's command keeps a tool, loses the
    /// command, and `/agents` says so.
    #[tokio::test]
    async fn a_command_clash_leaves_the_agent_reachable_and_flagged() {
        let reg = ExtRegistry::new();
        let other = ExtCtx::new(reg.clone(), "other", json!({}));
        struct Nop;
        #[async_trait]
        impl ToolHandler for Nop {
            async fn call(&self, _input: Value, _ctx: &ToolCtx) -> Result<Value, CallError> {
                Ok(Value::Null)
            }
        }
        other
            .tool(
                ToolDef::new("x").with_command("code-reviewer"),
                Arc::new(Nop),
            )
            .unwrap()
            .keep();
        let dir = home(&[("code-reviewer.md", REVIEWER)]);
        let found = json!([{ "path": dir.path().join("code-reviewer.md").display().to_string(), "layer": "user" }]);
        Agents
            .register(&ExtCtx::new(reg.clone(), ID, json!({ "$found": found })))
            .await
            .unwrap();
        let (tools, _, commands) = reg.show(ID).unwrap();
        assert!(tools.iter().any(|t| t == "code-reviewer"), "still a tool");
        assert!(
            !commands.iter().any(|c| c.name == "code-reviewer"),
            "without the command"
        );
        let said = reg
            .call(&Caller::Person, ID, "list", json!({}))
            .await
            .unwrap();
        let said = said.as_str().unwrap().to_owned();
        assert!(
            said.contains("/agents run code-reviewer")
                && said.contains("! code-reviewer: no /code-reviewer"),
            "{said}"
        );
    }

    /// `/agents create` writes a file that reads back as an agent — the file
    /// alone reproduces it (decision 0003) — and refuses what would not.
    #[tokio::test]
    async fn create_writes_an_agent_file_that_reads_back() {
        let (reg, _tree, dir) = with_tree(&[]).await;
        let said = reg
            .call(
                &Caller::Person,
                ID,
                "create",
                json!({ "name": "doc-writer", "description": "Writes docs", "tools": "builtin.read, builtin.write", "system_prompt": "You write docs." }),
            )
            .await
            .unwrap();
        let path = dir.path().join("agents").join("doc-writer.md");
        assert!(said.as_str().unwrap().contains("doc-writer.md"), "{said}");
        let back = parse(&path, &std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(back.def.description.as_deref(), Some("Writes docs"));
        assert_eq!(back.def.tools, vec!["builtin.read", "builtin.write"]);
        assert_eq!(back.def.prompt.as_deref(), Some("You write docs."));
        let script = reg
            .call(&Caller::Person, ID, "create", json!({ "arg": r#"{"name":"tester","description":"Runs tests","where":"workspace"}"# }))
            .await
            .unwrap();
        assert!(script.as_str().unwrap().contains("tester.md"), "{script}");
        assert!(
            dir.path()
                .join(".orrery")
                .join("agents")
                .join("tester.md")
                .exists()
        );
        let e = reg
            .call(
                &Caller::Person,
                ID,
                "create",
                json!({ "name": "Bad Name", "description": "x" }),
            )
            .await
            .unwrap_err();
        assert!(e.to_string().contains("lowercase"), "{e}");
        let e = reg
            .call(
                &Caller::Person,
                ID,
                "create",
                json!({ "name": "doc-writer", "description": "again" }),
            )
            .await
            .unwrap_err();
        assert!(e.to_string().contains("exists already"), "{e}");
        let e = reg
            .call(
                &Caller::Person,
                ID,
                "create",
                json!({ "name": "t2", "description": "d", "tools": "Read" }),
            )
            .await
            .unwrap_err();
        assert!(
            e.to_string().contains("builtin.read"),
            "a Claude Code name is named: {e}"
        );
    }

    /// The user's report: text with no name never yields an empty ``; it
    /// says what was received and what to type.
    #[tokio::test]
    async fn create_says_what_it_got_when_the_name_is_missing() {
        let (reg, _tree, dir) = with_tree(&[]).await;
        let e = reg
            .call(
                &Caller::Person,
                ID,
                "create",
                json!({ "arg": "personal trainer, a coach" }),
            )
            .await
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("personal trainer, a coach") && !e.contains("``"),
            "{e}"
        );
        let e = reg
            .call(
                &Caller::Person,
                ID,
                "create",
                json!({ "name": "Personal Trainer", "description": "x" }),
            )
            .await
            .unwrap_err()
            .to_string();
        assert!(e.contains("personal-trainer"), "suggests the slug: {e}");
        reg.call(
            &Caller::Person,
            ID,
            "create",
            json!({ "name": "personal-trainer", "description": "A coach who picks nutrients" }),
        )
        .await
        .unwrap();
        assert!(
            dir.path()
                .join("agents")
                .join("personal-trainer.md")
                .exists()
        );
    }

    /// Decision 0023: `/agents create <text>` runs the agent-creator through
    /// core, attached, with its shipped system prompt told this harness's
    /// real tools and the two folders, and nothing but read, ask and
    /// `agents.write` to work with.
    #[tokio::test]
    async fn create_by_command_runs_the_agent_creator() {
        let (reg, tree, dir) = with_tree(&[]).await;
        let out = reg
            .call(
                &Caller::Person,
                ID,
                "author",
                json!({ "arg": "mycode-reviewer" }),
            )
            .await
            .unwrap();
        let (value, surface) = orrery_ext_api::offer::split_surface(out);
        assert!(
            value.as_str().unwrap().contains("[agent-creator-1 done]"),
            "{value}"
        );
        assert!(surface.is_some(), "its result is drawn as a block");
        {
            let spawned = tree.spawned.lock();
            let (ext, parent, r) = &spawned[0];
            assert_eq!((ext.as_str(), parent.as_str()), (ID, "main"));
            assert_eq!(r.name.as_deref(), Some(CREATOR));
            assert!(r.attached);
            assert_eq!(r.context, SpawnContext::Fresh);
            assert!(r.task.contains("mycode-reviewer"), "{}", r.task);
            assert_eq!(
                r.tools.clone().unwrap(),
                CREATOR_TOOLS.map(str::to_owned).to_vec()
            );
            let prompt = r.system_prompt.clone().unwrap();
            assert!(
                prompt.starts_with("You are the agent-creator"),
                "the shipped prompt"
            );
            assert!(
                prompt.contains("The body is the point"),
                "it asks for a real system prompt"
            );
            assert!(
                prompt.contains("- `builtin.bash`: Run a command.")
                    && prompt.contains("- `builtin.read`: Read a file."),
                "{prompt}"
            );
            assert!(!prompt.contains("More."), "one line per tool");
            let global = dir.path().join("agents").display().to_string();
            assert!(prompt.contains(&global), "the global folder: {prompt}");
        }

        // Bare, it is told to ask what the agent is for.
        reg.call(&Caller::Person, ID, "author", json!({}))
            .await
            .unwrap();
        assert!(
            tree.spawned.lock()[1]
                .2
                .task
                .contains("Ask them what it should do")
        );

        // `/agent create` is the same.
        reg.call(
            &Caller::Person,
            ID,
            "agent-create",
            json!({ "arg": "a tester" }),
        )
        .await
        .unwrap();
        assert_eq!(tree.spawned.lock()[2].2.name.as_deref(), Some(CREATOR));
    }

    /// A script's `/agents create {…}` is written directly: no model.
    #[tokio::test]
    async fn create_by_command_with_json_writes_directly() {
        let (reg, tree, dir) = with_tree(&[]).await;
        let said = reg
            .call(
                &Caller::Person,
                ID,
                "author",
                json!({ "arg": r#"{"name":"tester","description":"Runs tests","system_prompt":"You test."}"# }),
            )
            .await
            .unwrap();
        assert!(said.as_str().unwrap().contains("tester.md"), "{said}");
        assert!(dir.path().join("agents").join("tester.md").exists());
        assert!(tree.spawned.lock().is_empty(), "no agent was run");
    }

    /// `agents.write` saves a whole agent file into an agent folder only,
    /// only once it reads back as an agent with a real body, and says what
    /// to fix otherwise.
    #[tokio::test]
    async fn write_saves_only_a_valid_agent_into_an_agent_folder() {
        let (reg, _tree, dir) = with_tree(&[]).await;
        let creator = Caller::Agent("agent-creator-1".into());
        let good = "---\nname: sql-tuner\ndescription: Tunes SQL. Use when a query is slow.\ntools: [builtin.read]\n---\nYou tune SQL.\n\n## How you work\n1. Read the query.\n";
        let said = reg
            .call(
                &creator,
                ID,
                "write",
                json!({ "name": "sql-tuner", "where": "workspace", "content": good }),
            )
            .await
            .unwrap();
        let path = dir
            .path()
            .join(".orrery")
            .join("agents")
            .join("sql-tuner.md");
        assert!(
            said.as_str().unwrap().contains("/sql-tuner <task>"),
            "{said}"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            good,
            "written as given"
        );

        let refused = |input: Value| {
            let reg = reg.clone();
            let creator = creator.clone();
            async move {
                reg.call(&creator, ID, "write", input)
                    .await
                    .unwrap_err()
                    .to_string()
            }
        };
        let e =
            refused(json!({ "name": "sql-tuner", "where": "workspace", "content": good })).await;
        assert!(e.contains("exists already"), "{e}");
        let e =
            refused(json!({ "name": "x", "where": "user", "content": "---\ncolor: red\n---\nhi" }))
                .await;
        assert!(
            e.contains("unknown key `color`") && e.contains("fix the file"),
            "the parser's own words: {e}"
        );
        let e = refused(json!({ "name": "x", "where": "user", "content": "---\nname: y\ndescription: d\n---\nhi" })).await;
        assert!(e.contains("names `y`, not `x`"), "{e}");
        let e = refused(json!({ "name": "x", "where": "user", "content": "---\nname: x\ndescription: d\n---\n" })).await;
        assert!(e.contains("the body is empty"), "{e}");
        let e = refused(json!({ "name": "../evil", "where": "user", "content": good })).await;
        assert!(e.contains("lowercase letters"), "no path in a name: {e}");
        let e = refused(json!({ "name": "x", "where": "/etc", "content": good })).await;
        assert!(
            e.contains("`where`") && e.contains("user") && e.contains("workspace"),
            "no folder but the two: {e}"
        );
        assert!(!dir.path().join("agents").join("x.md").exists());
    }

    /// `agents.ask` puts the question to the person and returns the answer;
    /// with nobody to answer it is refused, saying what to do instead.
    #[tokio::test]
    async fn ask_puts_the_question_to_the_person_or_says_there_is_none() {
        let (reg, _tree, _dir) = with_tree(&[]).await;
        let creator = Caller::Agent("agent-creator-1".into());
        let e = reg
            .call(
                &creator,
                ID,
                "ask-person",
                json!({ "question": "Global or local?", "choices": ["global", "local"] }),
            )
            .await
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("non-interactive") && e.contains("agents.create"),
            "{e}"
        );

        let person = Arc::new(FakePerson {
            answer: "local".into(),
            asked: parking_lot::Mutex::new(Vec::new()),
        });
        reg.set_asker(person.clone());
        let said = reg
            .call(
                &creator,
                ID,
                "ask-person",
                json!({ "question": "Global or local?", "choices": ["global", "local"] }),
            )
            .await
            .unwrap();
        assert_eq!(said, json!("local"));
        assert_eq!(
            person.asked.lock()[0],
            (
                "Global or local?".to_owned(),
                vec!["global".to_owned(), "local".to_owned()]
            )
        );
    }
}
