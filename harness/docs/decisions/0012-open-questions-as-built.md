# 0012 · The open questions of 0008–0011, as plan 27 built them

**Status.** proposed — each answer below is the one the earlier decision proposed, taken as the default when plan 27 was implemented (2026-09-26); the user confirms or changes them
**Date.** 2026-09-26
**Amends.** the open questions of decisions [0008](0008-run-and-agents.md), [0009](0009-core-owns-the-boundary.md), [0010](0010-extensions-register-at-runtime.md), [0011](0011-agent-tree-bounded-and-resumable.md) — not their decisions; `architecture.md` translation #1 is untouched

## Context

Decisions 0008–0011 left questions open. Implementing plan 27 needed an
answer to most of them; each was built as the answer its decision proposed,
so nothing here reverses a decision. The questions still open are listed at
the end, with what exists meanwhile.

## Decision

| Question | Answer as built | Where |
| --- | --- | --- |
| 0008 q1 — across runs | Messages stay inside a run: the tree is the run's | `orrery-agents` (`begin_run`, `end_run`) |
| 0008 q2 — the main agent while busy | `open`: the person's input steers it; the person always gets through, whatever an agent's availability | `Availability::Open` by default; `send` treats `person` as privileged |
| 0008 q3 — siblings and invariant 7 | Allowed: a sibling message is input through the router, availability, the policy and the log, never a memory read | `DefaultRouter`; `SiblingsViaParent` shows the other choice |
| 0008 q4 — claims | In core: `claim`/`release` refuse a clash, naming the holder, and die with the claimer's run | `Agents::claim` |
| 0008 q5 — denials | A value the model sees, as before. `RunStop::Denied` exists for a policy that marks a denial fatal | `orrery-proto` `RunStop` |
| 0009 q1 — permissions | The *decision* is an extension's: a `PolicyHandler` registered at runtime, which can only narrow; the *enforcement* — token per call, broker, audit, managed clamp — stays core. Invariants 1 and 2 unchanged | `NarrowingGate` in the facade |
| 0009 q3 — the driver's contract | A driver runs when a task of the run ends and may queue the next input, or none (the run ends). The kernel keeps policy, budget and the log on every step | `orrery_kernel::Driver`, `driver = "<name>"` |
| 0010 q1 — what an extension may touch | `[requires]` stays static in the package manifest, for install-time review | unchanged |
| 0010 q2 — registering after `activate` | At load only (`register`); an RPC guest declares its offers in its `ext/load` answer | `NativeExtension::register`, `LoadReply.offers` |
| 0010 q5 — naming | "extension" | — |
| 0011 q1 — resume | Automatic: an interactive `--continue` whose last run was cut off carries on at once; `run -p … --continue` continues with the new prompt, the cut-off agents restored | `Harness::interrupted`, `interactive.rs` |
| 0011 q2 — idle timeout | Idle five minutes, a sub-agent is parked; stalled after ten, its parent is told | `Timing::default` |
| 0011 q3 — detached agents | Not allowed: a child ends with its parent | `Agents::spawn` (`child_token`) |
| 0011 q4 — default limits | The sub-agent extension caps one spawn at 4 children and depth 2; core's ceiling is depth 4, 8 children, 8 concurrent, 32 agents | `orrery-ext-subagents`, `AgentLimits::default` |

## Consequences

> **Amended by [decision 0014](0014-core-mechanisms-extensions-shapes.md) §7:** the "0011 q1" row — resume is automatic for the main agent only; extension agents are the extension's choice.

- A reader of 0008–0011 finds each answer here, with where it lives.
- Changing an answer is a new decision superseding this one's row.

## Open questions

Still open, with what exists meanwhile:

1. **0009 q2 — gates and I/O.** Interceptors stay synchronous with no I/O
   (translation #1). An extension policy is synchronous too. A consent prompt
   or a shell hook that needs I/O has no gate yet.
2. **0008 §5 — the run blackboard.** Claims exist; run-scoped shared keys do
   not. Extension state with `run` visibility covers part of it.
3. **0010 q3 — overriding a cap** through a permission prompt. Parked by the
   user.
4. **0010 q4 — actions, commands and tools as one primitive.** Not decided;
   an action can already be a command and an agent's `call_action`.
5. **Marking a denial fatal.** The stop exists; no policy sets it yet.
