# 0009 · Core owns the boundary; everything else is an extension, sub-agents included

**Status.** accepted — settled with the user on 2026-09-26. Moving `orrery-orchestrator` out of core is gated on the risk review in plan [27](../plans/27-runs-agents-extensions.md); the open questions below are not settled
**Date.** 2026-09-26
**Amends.** `architecture.md` §4.7 (what is replaceable), §4.10 (sub-agents and workflows are an extension's); `plans/11-router-roles-orchestrator.md`; [`../vision.md`](../vision.md) §2 (Orchestration, Loop), §4 (adds invariant 13)

## Context

Decision 0001 made every level the user's, and the product rule is already
that the built-in harness has no shortcut a third party lacks
([`plans/19`](../plans/19-extension-seams.md), "The rule"). Two things in core
contradict that today:

- **Sub-agents and workflows are core.** `orrery-orchestrator` (1,964 lines)
  is a core crate. Its own `subagent::spawn` is never called at runtime; the
  real sub-agent path is `KernelSteps::agent` in the facade
  (`orrery-harness/src/steps.rs:179-270`).
- **That real path skips the role clamp.** Invariant 8's "binding ∩ grant" is
  `bind_scope` (`orrery-router/src/roles.rs:291`), called only from the unused
  `spawn`. `KernelSteps::agent` clones the parent's scope instead
  (`steps.rs:229-231`). The invariant holds only because nothing narrower is
  asked for yet.

The loop's flow, the permission logic and hooks are also meant to be the
user's (decision 0001, Q1), and the conversation that settled decision
[0008](0008-run-and-agents.md) put the line where it belongs: **core owns what
must be true; extensions own what it does.**

## Decision

### 1. The split

| Core — the same for every harness | Extension — the built-in harness is the default set |
| --- | --- |
| Run lifecycle, stop rule, holds, budget and its split across agents (0008) | **Loop driver**: how an agent's step goes |
| **The agent tree**: parent and child links, grant and limit narrowing, cascade on cancel, status, availability, inboxes, locks, deadlock detection (0008, 0011) | **Agent definitions**: driver, prompt, tools, grant of a kind of agent |
| Messaging: delivery, modes, default routing, reply correlation, logging | **Routers**: the delegation algorithm |
| Internal agent tools (0008 §4) | **Sub-agents, teams, workflows, goal loops** and their UI |
| Extension state and actions: the mechanism (0010) | What the state and actions mean |
| **Enforcement**: token per call, broker, audit, managed clamp | **Permission logic** and consent UI (open question 1) |
| Session log (0006, 0011), event bus and phases, registries, extension host, UI chrome (invariant 12), config layers (0003) | System prompt and context sections, memory, compaction, **hooks**, providers, tools, commands, Tier 2 elements |

### 2. Sub-agents are an extension

Orrery's core ships no sub-agent feature. A sub-agent extension registers its
own tool (e.g. `spawn_agents`), its UI and its orchestration, on the APIs of
decision 0008. Core still owns the tree it spawns into, so a sub-agent
extension — ours or anyone's — cannot give a child more than its parent has.

### 3. `orrery-orchestrator` leaves core

The crate becomes an extension (sub-agents and workflows), after the risk
review and its go/no-go criteria in plan 27 pass. Until then it stays where it
is and nothing depends on it newly.

### 4. Invariant 13 — core owns the agent tree

Added to [`../vision.md`](../vision.md) §4, because sub-agents leaving core
must not take invariants 6, 7 and 8 with them:

> **13. Core owns the agent tree.** Whoever spawns an agent, core records its
> parent, and the child's grant, limits and budget are each a subset of its
> parent's; cancelling an agent cancels its subtree; every message between
> agents passes the policy and is logged.

## Consequences

- Core gains one spawn path that applies the role clamp, so invariant 8 holds
  on every spawn, not only on the unused one.
- The facade's `KernelSteps::agent` and the orchestrator's `spawn` and
  `TurnRunner` are replaced by that path.
- Hooks (a `hooks.json` bridge, like dsh's `packages/hooks`) are an extension
  listening to events and adding input, not a kernel feature.
- `orrery workflow check|run` becomes a command the workflow extension
  registers (decision 0010), with the same behaviour and exit codes.
- The list in `plans/19` of what the facade still wires by hand gains
  "sub-agents, workflows" until plan 27 moves them.

## Open questions

1. **Permissions.** The user's direction: the permission logic is an
   extension. Proposed: the *decision* is an extension (a `policy`
   contribution; a narrowing `PermissionHandler` already exists,
   `orrery-policy/src/handler.rs:37`, unused in production), the
   *enforcement* stays core. Making enforcement replaceable would change
   invariants 1 and 2 and needs its own decision.
2. **Gates and I/O.** Interceptors cannot do I/O by type (translation #1;
   compaction is the one named exception, #8). A consent prompt or a shell
   `PreToolUse` hook is I/O that needs a verdict. Proposed: async gates with a
   kernel deadline and a typed verdict, as a second named exception.
3. **The loop driver's contract.** What a driver may decide (order of steps,
   which agent runs, when a task ends) and what the kernel keeps per step
   (policy, budget, the log) — settled in plan 27, step 2.
