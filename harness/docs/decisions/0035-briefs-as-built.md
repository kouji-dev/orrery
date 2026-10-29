# 0035 · Briefs as plan 35 built them

**Status.** accepted — confirmed by the user on 2026-09-30
**Date.** 2026-09-30
**Amends.** decision [0034](0034-briefs-never-block-a-spawn.md) (its context and §3); decision [0026](0026-context-creator-brief.md) Consequences (recording); plan 32 part B2 (who pays for a brief)

## Context

Plan 35 part A met two choices decision 0034 did not make, and found one of
0034's premises wrong.

## Decision

### 1. A brief is paid from the agent's own share

The spawn call returns before the brief is written (0034 §1), so the brief
can no longer be charged to the turn that spawned it. It is charged to the
new agent's own share, which is carved from its producer's: 0026's "counts
against the producer's budget share" still holds.

### 2. The brief is its own entry

`agent.spawned` is written when the agent enters the tree, before its brief
exists. The brief, its budget line and any `no brief: <why>` note are a
separate session entry, `agent.briefed`. Resume reads the brief from it; an
agent left before its first run starts from its plain task.

### 3. The producer's conversation did reach the brief

0034's context and §3 read the brief calls' 330–970 input tokens as the
conversation missing. It was not: main's ~4 300 input tokens were almost all
system prompt and tool schemas, and the conversation itself was ~40 and ~385
tokens at the two spawns — exactly what the brief calls carried. §3 stands as
a guarantee, now tested (`briefs.rs`); no fix was needed.

## Consequences

- `orrery-session` gains `agent.briefed`; `AgentEvent::Briefed`.

## Open questions

None.
