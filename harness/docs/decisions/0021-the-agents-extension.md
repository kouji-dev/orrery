# 0021 · Core runs an agent; the `agents` extension manages agents

**Status.** accepted — settled with the user on 2026-09-27; the open questions below are not
**Date.** 2026-09-27
**Amends.** decision [0013](0013-agent-personas-from-files.md) §1 (no separate "persona" concept), §2 (the extension is `agents`, not `agent-personas`) and §3 (an agent file is run by the `agents` extension through core, not by naming it on `spawn_agents`); `plans/28-agent-personas.md` (as built)

> **Amended by decision [0080](0080-context-compaction-and-memory-defaults-and-overrides.md):** for the `summariser` and `compactor` roles, the agent's prompt replaces the harness's base prompt.

## Context

Plan 28 built "personas" as the `agent-personas` extension. You ran one by
naming it on the `subagents` extension's `spawn_agents { agent: … }`. So a
harness without `subagents` could not run one at all, although running one
agent needs no tree, no fan-out and no children caps.

The user's direction, over the discussion:

- **There is no "persona".** There is an agent. What the agent file's body
  holds is a system prompt, like any other system prompt. No separate concept
  or type.
- **Core** only provides the abstraction: run an agent, attached to the
  current run, and wait for it.
- **An extension called `agents`** does the rest:
  - defines agents in `.orrery/agents/*.md` (written like `SKILL.md`, but
    agents stay their own concept, managed by this extension);
  - gives each agent a command;
  - adds `/agents` and `/agents create`;
  - offers the tool that spawns one, attached, waiting for it like a running
    task.
- **An agent starts with a fresh context**, as in Claude Code. Fork and
  other strategies are an enum, for later or per agent.
- **An agent has whatever its permissions give it**, including other
  extensions such as `subagents`, so it can fan out itself.
- **Nothing is simplified away:** agents are not merged into skills.
- Following decision [0020](0020-everything-is-a-tool.md), everything
  callable is a tool, and a tool may carry a command.

## Decision

### 1. Naming

- **Agent:** the only concept.
  - An **agent definition** is one Markdown file. Its header holds `name`,
    `description`, `tools`, `model`, `effort`, `grant` and `context`; its
    body is the agent's **system prompt**.
  - An **agent instance** is one running in a run, named after its
    definition: `code-reviewer-1`.
- **`agents`:** the extension that manages agent definitions. It replaces
  `agent-personas`.
- The word "persona" leaves the code and the docs going forward:
  `Persona`, `run_persona`, the `PERSONA` task-local and `agent-personas`
  are renamed.

### 2. Core: run an agent

One call on core's agent API (the `AgentsFacade` extensions reach through
`ExtCtx`):

```
spawn(creator, SpawnRequest {
    task,
    name,                      // the instance prefix: code-reviewer → code-reviewer-1
    system_prompt,             // the agent's own system prompt
    tools, grant,              // narrowed against the creator's
    model, effort,
    context: Context,          // Fresh (default) | Fork | Summary
    attached: true,            // the caller waits for the result
})  →  the agent's result, when attached
```

- **Only narrows** (invariant 13): tools and grant are intersected with the
  creator's.
- **The system prompt** is composed like any agent's: the harness's own
  prompt (what every agent gets, including the internal agent tools'
  reference), then the agent's `system_prompt`. Nothing marks it as
  anything else.
- **`Context` is an enum**, stored on the spawn:
  - `Fresh` (default): the system prompt and the task. Nothing else from the
    creator.
  - `Fork`: a branch of the creator's conversation, so it sees everything
    said before, with the agent's system prompt on that branch only.
  - `Summary`: fresh, plus a short handoff written by the creator.

  The enum is the contract. Only `Fresh` is built first; the others are
  refused, naming what exists, until they are built.
- **Attached** means the creator waits, suspended at no cost, as with
  `wait_for` (decision 0011). It is cancelled with its creator and appears in
  the agents panel. Only its result returns to the creator's thread. Its own
  conversation stays on its branch in the log, for audit and resume, and
  never re-enters the creator's context.
- **Resume** follows decision 0014 §7: an attached agent cut off mid-task is
  reported to its creator as interrupted, not respawned. The spawn records
  its system prompt, so an extension that restores it gets it back.

Core has no tool, command or file reading for agents.

### 3. The `agents` extension

Declared with `[extensions.agents]`, like any extension. It registers only
tools (decision 0020):

| Tool | Command | What it does |
| --- | --- | --- |
| `agents.spawn` | — | `{ name, task, context? }`: runs the named agent through core's spawn, attached, and returns its result. The main agent calls this for "review my code" |
| one per agent file, e.g. `agents.code-reviewer` | `/code-reviewer <task>` | The same spawn, for that agent |
| `agents.list` | `/agents` | Lists the agents: name, where the file is, description, tools |
| `agents.create` | `/agents create` | A guided flow: name, description, tools, system prompt. Writes `.orrery/agents/<name>.md` (the user layer, or the workspace when asked). The file alone reproduces it (decision 0003) |

- **Finding the files:** plan 28's discovery (`agents/*.md` in each layer's
  `.orrery` directory, closest layer per name, workspace only when trusted).
  `dirs = [...]` adds folders.
- **Telling the model:** a prompt section listing each agent's name and
  description, plus the `agents.spawn` tool. The model matches a request to
  a description. What the model is shown, and when it updates, belongs to
  the deferred context-building decision (0020 §3).
- **Command clashes:** a built-in command wins. The agent is still reachable
  as `/agents run <name> <task>`, and `/agents` flags the clash.
- **Tool allowlists** (`builtin.bash(readonly)`) stay the extension's
  narrowing policy from plan 28, scoped to that agent's instances.

### 4. Agents may use other extensions

A spawned agent sees the tools its narrowed scope allows, including other
extensions' tools. With `subagents` loaded and allowed, an agent can call
`spawn_agents` and fan out. Its children hang under it in the lineage, and
every ceiling and the one run budget still apply.

## Consequences

- `agent-personas` is renamed `agents` and gains `agents.spawn`, the
  per-agent tools with commands, `agents.list` and `agents.create`.
- Core's `SpawnRequest` holds the agent's fields directly: `name`,
  `system_prompt`, `tools`, `grant`, `model`, `effort`, `context`,
  `attached`. Plan 28's `agent` and `prompt` fields become `name` and
  `system_prompt`; plan 29's `joined` becomes `attached`.
- `RoleAgentDef` stays the agent definition core binds; its `prompt` field
  is the system prompt.
- `spawn_agents { agent: … }` in `subagents` is removed: running an agent
  file is the `agents` extension's job. A harness without `agents` has no
  agent files, by choice.
- A harness with `agents` and without `subagents` can run agents.
- Ruled out:
  - a "persona" type or concept beside the agent;
  - core reading agent files;
  - running an agent file only through `subagents`;
  - merging agents into skills.

## Open questions

> Amended by [0026](0026-context-creator-brief.md) (`Summary` is the brief) and [0027](0027-attached-and-background-tasks.md) (background tasks).

1. **`Fork` and `Summary`:** built when needed; the enum is in place.
2. **Background agents:** an unattached spawn whose result arrives later.
   Not decided.
3. **Hot reload:** `agents.create` writes a file mid-session. Registering it
   at once is part of context building (0020 §3).
