# 0026 · A sub-agent starts from a brief its creator writes

**Status.** accepted — settled with the user on 2026-09-27
**Date.** 2026-09-27
**Amends.** decision [0021](0021-the-agents-extension.md) §2 and open question 1 (`Summary`); decision [0022](0022-agents-as-built.md) §1 and open question 1

## Context

A fresh agent (0022 §1) starts with its system prompt and its task, and
nothing else. A `Fork` sees the whole conversation. Neither is what a
producer wants when it splits work: the agent adding a todo item needs its
task and the two files it owns, not the conversation, and not that another
agent is restyling the CSS. What goes in is a strategy, and the strategy
belongs to whoever creates the agent, not to core.

## Decision

### 1. Core takes a context-creator prompt; the extension writes it

- A spawn carries a **brief prompt**: the system prompt for writing the new
  agent's context. The extension that creates the agent (subagents, agents,
  any other) supplies it, because only it knows what its agents need.
- Core runs it: one model call on the **producer's** conversation, with the
  brief prompt as its instruction. Its answer is the **brief**.
- The child starts **fresh, seeded with the brief** as its first input,
  after its own system prompt.
- This is `SpawnContext::Summary`, now built. `Fresh` (no brief) and `Fork`
  (the whole conversation) stay for an extension that wants them.
- A spawn that asks for `Summary` without a brief prompt gets core's
  default one.

> Amended by [0034](0034-briefs-never-block-a-spawn.md): briefs are written in the background, retried once, and fall back to the plain task; a brief failure never stops a spawn.

### 2. What a brief holds

Core's default brief prompt, and the built-in extensions' ones, ask for the
bare minimum: the task, the files or areas it owns, what not to touch, and
how to report. Not the other agents' work: the producer reconciles results
when they come back.

### 3. Permissions only narrow

A child's grant is its creator's, narrowed by the spawn (0011 §1, invariant
1). The brief never widens it.

## Consequences

- `SpawnRequest` gains `brief_prompt: Option<String>`; `Summary` is no
  longer refused.
- A `Summary` spawn costs one extra model call on the producer's context. It
  counts against the producer's budget share.
- `orrery-ext-subagents` and `orrery-ext-agents` each ship a brief prompt
  and spawn with `Summary` by default. An agent file's `context:` header
  still overrides it.
- Resume records the brief with `agent.spawned`, so a restored agent keeps
  it.

## Open questions

> Amended by [0029](0029-budgets-main-free-children-capped.md) §2: the brief may state the child's `max_turns` and `max_usd`.

1. **A context-builder mechanism** (hooks that add files, memory, rules to
   a brief) is later work; context building is decision 0020 §3.
2. Whether the brief call may use a cheaper model than the producer's.
