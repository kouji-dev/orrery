# 0027 · Attached tasks and background tasks

**Status.** accepted — settled with the user on 2026-09-27
**Date.** 2026-09-27
**Amends.** decision [0021](0021-the-agents-extension.md) open question 2 (background agents); decision [0022](0022-agents-as-built.md) §2 and open question 2; decision [0008](0008-run-and-agents.md) (a background process as a hold); the subagents panel (L2·14, plan 27 step 8)

## Context

Two things were drawn the same way: `/code-reviewer …`, which the person
waits on, and sub-agents a producer spawns and keeps working beside. The
subagents panel pinned both at the bottom of the screen. Background work is
also wider than agents: a dev server started for the app under work
(`pnpm dev` on a port) runs for as long as the person needs it.

## Decision

### 1. Two kinds of task

| | Attached task | Background task |
| --- | --- | --- |
| Examples | `/code-reviewer …`, `agents.spawn` attached | sub-agents, a dev server, a watcher |
| The main thread | waits for it | stays free |
| Drawn | **inline in the thread**, one block holding the agent (0025's surface id) | a count in the status line; `/tasks` lists them |
| Stopped by | Esc, like any turn | the main thread (a tool), or the person with ✕ on its row in `/tasks` |
| Result | lands in the thread; the main model sees it next turn | reported to whoever started it |

### 2. An attached command is a task in the main thread

`/<agent> …` is sent as input to the main thread and starts a task there; it
is not a command that runs on its own. The harness starts the agent directly
(no main-model turn first), the task holds the agent's reference, Esc
cancels it, and its result stays in the conversation.

### 3. Sub-agents die with their producer

Stopping the main thread (Esc, a cancel, quit) stops every sub-agent under
it. They are kept in the session with their conversation and footprint, and
marked `stopped`, `killed` or `failed`, never erased. A finished sub-agent
reports back to its producer (0011 §3, `agent_done`), and the producer is
woken by it.

### 4. Background processes live until asked

A process task belongs to the **session**, not to a run: cancelling a run
does not stop it, and it is not a hold. It stops only when the main thread
stops it, the person closes it in `/tasks`, or the session exits. Core owns
it (decision 0009): the broker checks the command, and core tracks its pid,
port, log and exit.

### 5. The subagents panel goes

The dock's subagents panel (L2·14) is removed. An attached task is in the
thread; background tasks are behind the status-line count and `/tasks`.

> Amended by [0031](0031-task-indicator-and-agent-views.md): the indicator shows agents and background tasks by kind, is reached by keys, and Enter on an agent opens its own view.

## Consequences

- Core gains a task registry per session: `{id, kind: agent|process,
  label, state, started, port?, log}`; the wire carries `task.*` events;
  both clients draw the count and the `/tasks` list (conformance fixture).
- `/tasks` is a command and `tasks.list` / `tasks.stop` are tools (decision
  0020), so the model and the person reach the same thing.
- Tasks are recorded in the session log, so resume lists them: agents per
  0011 §4; a process that was running is reported `lost` (its pid is gone),
  never silently restarted.

## Open questions

1. Restarting a lost dev server on resume, on request.
2. Where a sub-agent's tool lines go (decision 0024 open question 1).
