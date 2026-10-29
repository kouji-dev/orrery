# 0011 · The agent tree is bounded, costs nothing while it waits, and resumes whole

**Status.** accepted — settled with the user on 2026-09-26; depends on decision [0006](0006-session-event-thread.md) (proposed) for persistence; the open questions below are not settled
**Date.** 2026-09-26
**Amends.** decision [0006](0006-session-event-thread.md) (adds entry kinds); `plans/25-session-thread-resume.md` (resume covers every agent of a run)

## Context

Sub-agents may spawn sub-agents (decision [0008](0008-run-and-agents.md)), and
whoever writes an orchestrator — us or a user — must not be able to write one
that runs away, deadlocks or leaves agents idling at a cost. Today:

- The only loop caps are the kernel's per-turn budget (`max_turns`, which
  counts passes, default 16 — `orrery-kernel/src/turn.rs:430`) and the
  workflow's `max_iterations` (`orrery-orchestrator/src/workflow.rs:408`).
  Nothing bounds depth or fan-out.
- A busy branch is refused, never waited on (`BranchBusy`,
  `orrery-session/src/lease.rs:206-219`).
- **Nothing resumes.** `Harness::build` always creates a new session
  (`orrery-harness/src/build.rs:441`); an unfinished turn looks the same in
  storage as a finished one; a tool call with no result is not repaired.
  Decision 0006 and plan 25 propose the log that resume needs; plan 25 is not
  started.

## Decision

### 1. Limits, narrowing down the tree

> Amended by [0029](0029-budgets-main-free-children-capped.md): main has no budget by default; a sub-agent is capped at 16 turns unless a level sets otherwise.

| Limit | Meaning |
| --- | --- |
| `max_depth` | How deep the tree may grow |
| `max_children` | Children per agent; `0` means it cannot spawn |
| `max_concurrent` | Agents busy at once in a run; extra spawns wait |
| `max_agents` | Agents in a run, in total |
| budget share | A child's spend counts against its parent's share |

- Set in three places, each only **narrowing** the one above: core's ceiling
  (the managed layer can lower it), the sub-agent extension's config
  (`[extensions.subagents]`, a cap — decision [0010](0010-extensions-register-at-runtime.md) §6),
  and the spawn request.
- A spawn above a limit is refused with `LimitExceeded`, naming the key.
  Core enforces this on every spawn (invariant 13), whichever extension asks.

### 2. Guards: nothing blocks, nothing idles at a cost

> Amended by [0030](0030-agents-always-report.md): every wait ends in an outcome carrying the report; a check-in wakes a waiting producer.

| Risk | Guard, in core |
| --- | --- |
| A parent polls its children and pays for it | `wait_for` and `ask` **suspend** the waiting agent: no model call until an event wakes it |
| Idle agents keep context and resources | After an idle timeout an agent is **parked**: its state stays in the log, its resources are released, a message wakes it. `agent_done` ends it |
| Orphans | A child is cancelled with its parent |
| Deadlock | One wait-for graph per run; a cycle fails every wait in it, naming the cycle |
| Waiting forever | Every lock, `ask` and hold has a timeout; expiry is a value the agent sees |
| A stalled agent | No progress for a configured number of steps or minutes: escalated to its parent, then to the person |
| Fan-out | `max_children`, `max_concurrent`, the subtree budget |

### 3. Everything needed to resume is in the session log

On top of decision 0006's entries, a run writes:

| Entry | Holds |
| --- | --- |
| `run.start` / `run.stop` | The run's boundaries and its stop reason |
| `agent.spawned` | Parent, definition, resolved settings (with where each came from), grant, limits |
| Each agent's conversation | On its own branch of the session tree |
| `agent.message` | Sender, target, mode, result |
| `inbox.spliced` | Every change to an inbox, so pending input survives a close |
| `agent.status` | Availability, parked, done, failed |
| `lock`, `hold`, `claim` | Taken and released |
| `ext.state` | Extension state writes (already in 0006) |
| `step.start` / `step.end` | A start with no end marks a step cut off by a close or a crash |

### 4. Resume continues the whole tree

> **Amended by [decision 0014](0014-core-mechanisms-extensions-shapes.md) §7:** core restores the lineage record and calls each extension's `on_resume`; it no longer respawns extension agents on its own.

`orrery --continue` (plan 25) rebuilds the run from the log: its agents, their
inboxes, locks, claims and extension state. Then, per agent:

| State at close | On resume |
| --- | --- |
| Idle or parked | Stays so |
| Mid-step | The cut step is closed with an `interrupted` marker, the agent is told what was cut, and it continues |
| Mid tool call | The call is **never re-run** (it may have had side effects); the model sees "interrupted, result unknown" |
| Holding something an extension owns (a process, a timer) | The extension's resume hook reattaches it or reports it lost |

The main agent and every unfinished sub-agent then continue their work.

## Consequences

- Plan 25 must land first (at least its entry model, writer lease and kernel
  writes); plan 27 builds the run entries on it.
- The kernel writes `step.start`/`step.end` and repairs a cut step on resume,
  as dsh does with `interruptedTurnClosers`.
- Every client shows parked, waiting and stalled agents, with a fixture.
- A test kills a run with three agents mid-step and mid-call, resumes it, and
  checks each row of §4.

## Open questions

1. **Resume: automatic or chosen?** Do interrupted agents continue on their
   own, or does the person see the tree and pick what continues?
2. **Idle timeout.** How long before an idle sub-agent is parked, or should a
   sub-agent end as soon as it reports?
3. **Detached agents.** May an extension spawn an agent that outlives its
   parent or its run (a long-lived reviewer)?
4. **Default limits** for the built-in sub-agent extension. Proposed:
   `max_depth = 2`, `max_children = 4`, `max_concurrent = 4`.
