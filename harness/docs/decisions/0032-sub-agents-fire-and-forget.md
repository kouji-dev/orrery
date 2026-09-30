# 0032 · Sub-agents are fire-and-forget; a tool call waits 5 minutes

**Status.** accepted — settled with the user on 2026-09-28
**Date.** 2026-09-28
**Amends.** decision [0030](0030-agents-always-report.md) §3 (waiting); decision [0029](0029-budgets-main-free-children-capped.md) §2 (the brief's budget); the kernel's tool budget (30 s per call)

## Context

Session `01a0e919`: main spawned one sub-agent, then called `wait_for` and
sat in it; the person's "hello" was read only when the wait ended. Every
shell call was cut at 30 s, so the sub-agent moved its scan into background
processes and spent its turns polling a file. The brief writer set
`max_turns=10` on its own, below the 16 default. The sub-agent wrote no text,
so its report said "nothing yet" although its tool output held the answer,
and the process it started ran on after it with nobody reading it.

## Decision

### 1. Fire-and-forget by default

- A spawn returns at once; the producer carries on. Main's turn ends
  normally, and the person talks to main as usual.
- When a sub-agent finishes, its outcome (decision 0030 §1) goes to its
  producer: if the producer is idle, it **starts a new turn** of the
  producer with the report as its input; if it is busy, the report joins the
  current turn as input.
- `wait_for` is **optional**: a producer calls it only when it cannot go on
  without the result, and then it blocks as today. The spawn tools and the
  subagents extension's prompt say so.

### 2. The producer can always see its children

`agent_inspect` (decision 0030 §2) for the model; for extensions, the same
through the extension context (decision 0016): list children, inspect one,
message one, stop one. One core API, every runtime.

### 3. A tool call waits 5 minutes by default

- The per-call wall clock is **300 s** by default (was 30 s). The model may
  pass `timeout_ms` to shorten or lengthen it. Esc stops any call at once.
- Configurable: `[budget] toolTimeoutMs`.

### 4. The brief does not invent a budget

- A sub-agent gets 16 turns unless a level sets otherwise (0029 §2).
- The brief writer states `max_turns` / `max_usd` **only when the producer
  asked for one** (in the task or the spawn call); it never picks one on its
  own. The brief prompts of core, `subagents` and `agents` say so.

### 5. What a sub-agent leaves behind is reported

- A report whose agent wrote no text carries its **last tool outputs** as
  "found so far" (trimmed), not "nothing yet".
- A report lists the background processes the agent started that are still
  running, with their ids and log paths, so the producer can read or stop
  them. They keep running (decision 0027 §4).

## Consequences

- `KernelConfig` tool budget default: 300 000 ms.
- The harness routes a finished child's outcome to an idle producer as a new
  run; for main, the host shows it as a turn of its own.
- `spawn_agents`' result says the agents run in the background and will
  report back.

## Open questions

1. Whether a person's message should end a `wait_for` early.
