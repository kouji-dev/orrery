# 0030 · An agent always reports, and its producer can look at it

**Status.** accepted — settled with the user on 2026-09-28
**Date.** 2026-09-28
**Amends.** decision [0011](0011-agent-tree-bounded-and-resumable.md) §2 (guards); decision [0014](0014-core-mechanisms-extensions-shapes.md) §3 (`join` and the report)

## Context

In the same session, `wait_for` answered `dir-finder-1 idle` — not what it
found, and not that it had stopped on its budget. The report went to main's
inbox queue and was read only when the run ended. A budget stop reported
`out of budget (Turns)` and nothing it had found. Main concluded the child
had done nothing and spawned two more.

## Decision

### 1. Every agent API ends in an outcome

Spawn, `wait_for`, `ask`, a message, a lock or hold, a failure, a budget
stop, being blocked or stalled: each ends in a value the producer receives
**in the call that waits for it**, never only in a queue it reads later.

| The child | The producer gets |
| --- | --- |
| `agent_done` | its report |
| `agent_fail` | why, and what it found |
| a budget stop | which budget, and what it found so far (its last message and its steps) |
| cancelled / killed | who stopped it, and what it found so far |
| blocked or stalled | on what, since when |

`wait_for` returns one outcome per child it waited for. A report already
delivered by `wait_for` is not delivered again from the queue.

### 2. The producer can look at a child at any time

A tool, `agent_inspect { id, detail? }`: state, current step or tool call,
last steps, turns and cost so far, its report if any; `detail: "thread"`
adds its thread. The person sees the same thing by opening the agent's view
(decision 0031).

### 3. The producer does not wait blind

> Amended by [0032](0032-sub-agents-fire-and-forget.md): waiting is optional; by default a producer carries on and a report starts or joins its turn.

`wait_for` wakes the producer at a **check-in**: every 5 minutes by default
(`checkIn` on the spawn or `[extensions.subagents] checkInSecs`), with a
digest of each child still running. The producer decides: keep waiting,
message a child, or stop it. 0011's stall escalation still fires on its own.

## Consequences

- `wait_for`'s result is structured, not a word per child.
- The main agent is told (in `wait_for`'s description) to inspect before
  re-spawning.
- `tasks.list` names where an agent's thread and a process's log are.

## Open questions

None.
