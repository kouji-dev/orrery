# 0029 · Budgets: main is free by default, a sub-agent is always capped

**Status.** accepted — settled with the user on 2026-09-28
**Date.** 2026-09-28
**Amends.** invariant 6 (`vision.md` §4); decision [0011](0011-agent-tree-bounded-and-resumable.md) §1 (budget share); decision [0026](0026-context-creator-brief.md) §1 (the brief carries a budget); the kernel's default budget (16 turns for every run)

## Context

A session asked one sub-agent to find the three largest folders. Main ran
out of its **16 turns** — the kernel's default for every run — and stopped
`budget-exhausted`. Each child also got 16 turns of its own, not taken out
of anything, and no cost limit applied: the token cap was 0 (unlimited), and
the "budget share" of 0011 only divides tokens. Main was capped when it
should not have been; the children were capped without the cap meaning
anything.

## Decision

### 1. Main has no limit by default

- No turn, token, wall-clock or cost cap on the main agent unless one is set.
- Both routes (decision 0003):
  - config `[budget] maxTurns`, `maxUsd` (dollars, decimal; `maxMicroUsd`
    stays as the exact form), `maxTokens`, `wallClockMs`;
  - CLI `--max-turns <n>` and `--budget <usd>` on bare `orrery` and `run`.
- Prices are USD (decision 0019); `--budget 3.5` is $3.50.
- **Provider limits** end a run cleanly: a rate-limit or quota answer (429,
  `RESOURCE_EXHAUSTED`, …) is retried with back-off a bounded number of
  times, then the run stops with a stop that says which limit and when to
  try again.

### 2. A sub-agent is always capped

- Default: **16 turns**, no cost cap.
- Set at any level; the most specific wins:
  1. the spawn call (the producer's `spawn_agents` / `agents.spawn`
     arguments: `max_turns`, `max_usd`);
  2. the brief (decision 0026): the brief writer may state `max_turns` and
     `max_usd` for the child;
  3. the creating extension's config (`[extensions.subagents] maxTurns`,
     `maxUsd`; the same for `agents`);
  4. core's default, 16 turns.
- A child's cap never exceeds a capped parent's remaining budget (0011 §1
  narrowing still holds when the parent has one).

> Amended by [0032](0032-sub-agents-fire-and-forget.md) §4: the brief states a budget only when the producer asked for one.

### 3. Every sub-agent has an exit condition

- The extension's brief prompt must ask for one: when the task is done, and
  when to give up.
- Core **always appends** a closing section to every sub-agent's system
  prompt, after whatever the extension gave: finish when the task is done or
  cannot be done; report with `agent_done` or `agent_fail`; say what was
  found so far. An extension cannot remove it.

### 4. Invariant 6, restated

> **Every loop terminates.** Every loop declares a termination predicate.
> Every **sub-agent** and every user-defined flow has a hard cap the kernel
> enforces rather than trusting to the model. The **main agent** is bounded
> by the person (Esc), the provider's limits, or a configured budget; it has
> no cap by default.

## Consequences

- `KernelConfig::default().budget` has no turn cap; the 16 moves to the
  spawn path.
- `SpawnRequest` gains `max_turns` / `max_usd` (additive); the brief call
  may return them.
- The stop names the budget that ran out and at which level it was set.

## Open questions

1. A sub-agent asking its parent for more budget ("verify budget"). Later.
2. A default cap for `run -p` in CI. Not now: main is free in both modes.
