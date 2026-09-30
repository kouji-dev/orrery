# 0022 · The agents extension, as plan 31 built it

**Status.** settled by [0025](0025-agents-as-built-settled.md): §1, §2, §4 and the two smaller choices accepted (§4 with a surface id), §3 dropped
**Date.** 2026-09-27
**Amends.** decision [0021](0021-the-agents-extension.md) §2 (`Fork` is built, not refused); the session store trait (a branch that starts empty); plan 30's command runner (a bare command asks its tool's fields; a tool may return a surface)

## Context

Building plan 31 met four questions decision 0021 did not answer:

1. **Fresh was not fresh.** Core's spawn always forked the creator's branch
   where it stood, so every spawned agent — every sub-agent too — saw the
   whole conversation. That is 0021's `Fork`. A fresh start needs a branch
   with no parent's turns, and the store could not make one.
2. **A person's command has no run.** `/code-reviewer …` typed while
   nothing runs reaches the tool outside any run, and core's tree spawns
   only inside one.
3. **A guided `/agents create`** needs to ask in the dock, which only the
   host's flows can do; a tool cannot ask.
4. **The result block** is a surface, and a tool (decision 0020) returns a
   value only.

## Decision

1. **`fresh_branch`.** `SessionStore` gains `fresh_branch(session, label)`:
   a branch in the session with no parent and no fork point. It is a
   default method, so other stores refuse it as unsupported. The SQLite
   store implements it; its schema already allowed a parentless branch, and
   the session's root is recorded apart, so nothing mistakes it for the root.
   - A spawn with `SpawnContext::Fresh`, the default, runs on one.
   - `Fork` keeps the old behaviour and is therefore **built**. When the
     creator has said nothing yet, there is nothing to fork, and the child
     starts empty.
   - `Summary` is still refused, naming `fresh` and `fork`.
   - Sub-agents and every other spawn through core now start
     fresh, as in Claude Code. An extension that wants the conversation
     asks for `Fork`.
2. **An attached spawn opens a run when none is going.** When the main
   thread asks for an attached agent and no run is going, core's facade
   opens a run on the conversation in use. The main agent waits in it as in
   any run, and the run ends when the result is taken. The agent's result is
   also noted for the main agent's next message, so the conversation carries
   what it found.
3. **A bare command asks.** A tool command typed with nothing after it,
   whose tool takes named text fields besides `arg`, asks for them in one
   dock form. The form follows the schema: `description` is the label,
   `x-order` the order, `x-required` the required ones. A script answers it
   the same way down a pipe, or gives everything at once. This is generic,
   not agents-only.
4. **A tool may return a surface.** A tool returns
   `with_surface(value, surface)`, under the reserved key `$surface`:
   - the model reads `value`;
   - the host draws the surface as the call's result;
   - a person's command publishes it.

   The attached agent's result is the custom surface `orrery.agent-result`
   (`{ name, state, ms, text }`), drawn folded by both clients, with its
   text as the fallback.

Two smaller choices:

- **Command order in the `/` popup:** a command sorts before the longer
  ones it leads (`/agents` before `/agents create`), so typing it whole and
  pressing Enter runs it.
- **Clashing command names:** a clash with another tool's command leaves the
  agent's tool without a command. `/agents` flags it and `/agents run
  <name> <task>` reaches it. A clash with a built-in command is hidden by
  the host, as plan 30 does for any tool.

## Consequences

- Sub-agents' behaviour changes: they no longer see the creator's
  conversation unless their extension asks for `Fork`.
- `SpawnRequest.effort` rides the task, as `spawn_agents` already did.
- A new agent file is an agent from the next session: hot reload stays
  0021's open question.

## Open questions

1. **`Summary`**: who writes the handoff, and when.
2. **Esc on a person's attached agent**: the opened run is not yet
   cancelled by the flow's Esc; the agent finishes or hits the budget.
