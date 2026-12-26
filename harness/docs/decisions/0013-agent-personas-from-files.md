# 0013 · Agent personas are Markdown files, read by an extension

**Status.** accepted — settled with the user on 2026-09-26; the open questions below are not
**Date.** 2026-09-26
**Amends.** decision [0010](0010-extensions-register-at-runtime.md) §2 (an agent definition grows a persona); `plans/10-config-layers.md` (discovery gains an `agents/` directory); `plans/27-runs-agents-extensions.md` (the spawn request names a persona)

> **Amended by decision [0080](0080-context-compaction-and-memory-defaults-and-overrides.md):** for the `summariser` and `compactor` roles, the agent's prompt replaces the harness's base prompt.

## Context

Some harnesses keep sub-agent personas in `.claude/agents/*.md`: a front matter
header (name, description, tools, model) and a Markdown body that is the
agent's instructions. A person writes `code-reviewer.md` once and the main
agent delegates to it by name.

What Orrery has after plan 27:

- An extension can register an agent definition at runtime:
  `ctx.agent(RoleAgentDef)`, undone on unload (decision 0010).
- A `RoleAgentDef` carries only `name`, `grant` and `tools`
  (`orrery-proto/src/roles.rs`), and binding it can only narrow (invariants
  1, 8, 13).
- Only workflow steps look definitions up (`KernelSteps::scope_for`);
  `spawn_agents` ignores them.
- There is no place for the persona's text, a description, a model or an
  effort, and no way to say "bash, but read-only".

The user's direction: nearly everything exists; what is missing is an
**adapter** that sources personas from files and hands them to the agent API.
That adapter is an extension, not core.

## Decision

### 1. A persona is one Markdown file

```markdown
---
name: code-reviewer
description: Reviews a change for bugs and risky edits. Use after code changes.
tools: [builtin.read, builtin.grep, builtin.bash(readonly)]
model: small
effort: low
---
You are a code reviewer. Read the diff, then the files it touches...
```

| Key | Meaning | Missing |
| --- | --- | --- |
| `name` | The name it is spawned by | The file's stem |
| `description` | When to use it; shown to the model that delegates | Refused: the model could not choose it |
| `tools` | What it may see, as a list or a comma-separated string; each entry can only narrow what the spawner has | Whatever the spawner sees |
| `model`, `effort` | What it runs on | The spawner's resolution (decision 0010 §6) |
| `grant` | Capabilities, as a `GrantSpec`; narrows only | Inherits |

The body is the persona's instructions. An unknown key, a bad value or a
missing description fails the load, naming the file, the line and the key.

### 2. The extension `agent-personas` is the adapter

- Declared like any extension: `[extensions.agent-personas]`, with an optional
  `dirs = ["…"]` for extra folders.
- It reads `agents/*.md` from every layer's `.orrery` directory —
  `~/.orrery/agents/` and `<workspace>/.orrery/agents/` — plus `dirs`.
- It parses each file and registers it with `ctx.agent(...)`. Every
  registration has a disposer, so unloading the extension removes every
  persona.
- It registers a prompt section listing each persona's name and description,
  so the delegating model knows what exists.
- Same name in two layers: the narrower layer (workspace) wins, as config
  does. Either way a persona can only narrow at spawn.
- Core parses no persona file. The files are found in plan 10's one discovery
  pass (a new `agents/` directory), not by a second walk.

### 3. What the agent API gains

The adapter can only feed what the API accepts, so core's side grows —
additively, on `#[non_exhaustive]` types (invariant 10):

- **`RoleAgentDef`**: `description`, `prompt` (the body), `model`, `effort`.
- **A spawn names a persona.** `SpawnRequest.agent = "code-reviewer"` and
  `spawn_agents { agent: "code-reviewer", tasks: [...] }`. Each setting
  resolves: the call's argument, then the persona, then the extension's
  config, then its default. A config cap still stops the run (decision 0010
  §6). An unknown name is refused, listing the names that exist.
- **The persona's text reaches the child**: the child's system prompt is the
  harness's own, then a `## <name>` section with the persona's body. It never
  replaces the harness prompt, so the internal agent tools and the boundary
  stay described.
- **Tool restrictions by argument.** A `tools` entry may carry an allowlist in
  parentheses: `builtin.bash(git diff *, git log *, ls *)`. `readonly` is a
  named allowlist the extension ships (commands that only read). It is
  enforced as a **narrowing policy** the extension registers (decision 0012,
  0009 q1). The policy sees the calling agent and refuses a call outside the
  allowlist, naming the persona and the pattern. The engine's own decision
  still comes first: an allowlist can refuse, never allow.

### 4. Nothing here depends on where the tree lives

The adapter uses `ctx.agent(...)` and a spawn request's `agent` field, and
nothing else of the tree. Whether the tree stays in core or moves into the
sub-agent extension (under discussion) does not change this decision.

## Consequences

- `RoleAgentDef`, `SpawnRequest` and `SpawnSpec` gain fields; the RPC offers
  and the Node SDK carry them.
- `PolicyHandler` gains a way to see the calling agent (a new method with a
  default, so existing handlers compile).
- Discovery (`orrery-config`) gains `ItemKind::Agent` with the `agents/`
  directory; it reports paths and layers, it does not parse.
- New crate `extensions/crates/orrery-ext-agent-personas`.
- A workspace persona is repository content: it is loaded only in a trusted
  workspace, like skills, and its body is instructions to a sub-agent, never a
  grant.
- Ruled out: a persona that widens anything; core reading persona files;
  a persona replacing the harness's system prompt.

## Open questions

1. **The main agent as a persona.** A config key such as `agent = "reviewer"`
   to run the main agent with a persona. Not decided.
2. **Hot reload.** Picking up an edited file mid-session without restarting.
   The disposers make it possible; the trigger is not decided.
3. **Other allowlist presets** besides `readonly`, and whether allowlists apply
   to tools other than bash.
4. **Creating a persona from a flow** (`/agents new`), as `/skills add` does.
