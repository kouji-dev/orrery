# 0023 · An agent creates agents, not a form

**Status.** accepted — settled with the user on 2026-09-27
**Date.** 2026-09-27
**Amends.** decision [0021](0021-the-agents-extension.md) §3 (`/agents create` is a guided flow); `plans/31-the-agents-extension.md` step 6

> **Amended by decision [0083](0083-asking-and-telling-the-person.md):** `person.ask` takes kinds — choose, confirm, text, form.

## Context

Plan 31 built `/agents create` as a form in the dock: name, description,
tools, system prompt, one step at a time. The user tried it and wants the
opposite. A model knows how to write an agent. Asking a person to fill in a
header field by field is the harness doing the model's job, and it produces
a header with no real instructions in it.

## Decision

### 1. `/agents create <text>` runs an agent-creator

`/agents create mycode-reviewer`, or a description such as `/agents create a
reviewer that checks for security issues`, spawns a built-in agent of the
`agents` extension: the **agent-creator**. It runs attached to the current
run, like any agent (decision 0021 §2), with a system prompt written for
creating agents. That prompt holds:

- **The agent file format:** each header key (`name`, `description`,
  `tools`, `model`, `effort`, `grant`, `context`) and what it does.
- **The tools that exist in this harness**, so it names only real ones and
  narrows sensibly, e.g. `builtin.bash(readonly)` for a reviewer.
- **Where agent files live:** `~/.orrery/agents/` (global) or
  `<project>/.orrery/agents/` (local).
- **The body is the agent's real system prompt:** its role, how it works
  step by step, what it takes in, what it returns, its limits, and examples.
  Not just a header.

What the creator does:

1. **Infers** what it can (name, description, tools) and may read the
   project for context.
2. **Asks the person** only what it cannot decide, e.g. "global or
   local?", as a question in the dock.
3. **Writes the file.** The extension parses it with the same parser that
   loads agents; an error goes back to the creator to fix before it reports.
4. **Reports** what it created, where, and how to run it (`/<name> …`).

The creator's scope is narrowed: it may read files, list the tools and ask
the person. Its write access is limited to the two agent folders.

### 2. `agents.create` with explicit fields stays

The tool still takes `{ name, description, tools, …, system_prompt, where }`
and writes the file directly, with no model call. The main agent can call it
when a person asks for an agent without using the command, and a script can
create an exact agent. The command runs the creator; the tool is the direct
path.

### 3. `/agent create` is an alias

`/agent` (singular) is accepted wherever `/agents` is, for `create`, `run`
and the list.

### 4. Non-interactive

No special path. The creator runs as any agent. A question it asks with no
person to answer (`run -p`, `--json`) is refused as any unanswerable
question is, with the message saying to run interactively or call
`agents.create` with explicit fields.

### 5. Using the new agent

The agent is available from the next session. Registering it at once is
hot reload, which is deferred to context building (decision 0020 §3).

## Consequences

- The guided dock form of plan 31 step 6 is removed. The field pre-fill
  from the `x-seed` fix stays for tools that want a form.
- The `agents` extension ships the agent-creator's system prompt as a file
  in its crate, so it can be read and changed like any agent's.

## Open questions

None.
