# 0034 · A brief never blocks a spawn; waiting is the model's explicit choice

**Status.** accepted — settled with the user on 2026-09-28
**Date.** 2026-09-28
**Amends.** decision [0026](0026-context-creator-brief.md) §1 (the brief call); plan 32 part B's choice "a failed brief spawns nothing"; decision [0032](0032-sub-agents-fire-and-forget.md) §1 (`wait_for`'s description)

## Context

Session `01a0e974`: one `spawn_agents` call with three tasks. The briefs were
written one after another inside the call (13 s, main blocked); the third
brief came back with no text (1292 output tokens, no visible text — Gemini
returned only its thinking), and the whole call failed as `spawned 2 of 3`.
The model re-spawned the third task, which then worked. Each brief call's
input was 330–970 tokens while main's conversation was ~4 600: the briefs
were not written from the producer's conversation at all. And main called
`wait_for` on its own to present the three results together.

## Decision

### 1. Spawning returns at once; briefs are written in the background

- `spawn_agents` checks each task (limits, grant) and returns immediately:
  one entry per task, `started <id>` or `refused: <why>`.
- Each agent writes its brief in the background, all at once. Until it is
  written the agent's state is `writing its brief`.
- An id is taken only by an agent that starts.

### 2. A brief is retried, then falls back

- An empty brief or a failed brief call is retried **once**.
- If it fails again, the agent starts with its plain task (as `Fresh`) and a
  note in its report: `no brief: <why>`. A brief failure never stops a spawn.
- Every empty or failed brief is recorded (the provider's stop reason, the
  output and thinking token counts) in the audit log, so the cause can be
  read afterwards.

### 3. The brief sees the producer's conversation

> Corrected by [0035](0035-briefs-as-built.md) §3: the conversation did reach the brief; the token counts above were misread. This section stands as a tested guarantee.

The brief call reads the producer's branch as decision 0026 §1 says. A test
proves the conversation reaches it.

### 4. A partial result is a result

A spawn where some tasks start and others are refused is `ok`, listing each.
The model never has to guess which ones ran.

### 5. Waiting stays the model's choice, described plainly

`wait_for` and the spawn tools say: reports reach you on their own, as your
next turn or inside this one; do not wait to gather results for the person;
wait only when your next step needs a result. No switch removes the tool.

## Consequences

- A scenario suite covers every sub-agent use case with the fixture
  provider, in the harness and in both modes of the binary; a table in
  `docs/reference/sub-agent-scenarios.md` maps each case to its test.

## Open questions

1. Why Gemini sometimes returns only thinking for a brief. The audit record
   of §2 is how it gets answered.
