# 0081 · Interceptors from a process: async with a timeout, composed by mode

**Status.** accepted · 2026-10-25 (the user, in session)
**Date.** 2026-10-25
**Amends.** [decision 0067](0067-policy-and-router-hooks-out-of-process.md) (an `interceptor`
hook kind, with its own composition); translation #1 in
[`plans/00-overview.md`](../plans/00-overview.md) (the async adapter at the host boundary is
built)

## Context

- **The phases exist, unused.** The kernel has ten typed phases, and its interceptor chain is
  synchronous by type: no handle, no I/O (translation #1, `orrery-kernel/src/intercept.rs`).
  Production registers none.
- **Translation #1 already names the way out:** remote interceptors are "the one async adapter,
  at the host boundary".
- **Over the wire, only a deny.** A process extension reaches a tool call through `policy/check`
  alone, which can deny and nothing else (decision 0067).

Extensions need to refuse a call, fill or rewrite an input, redact a result, shape the context
and set request options. The references compose several hooks differently:
- **Claude Code** runs matching hooks in parallel and folds their decisions — deny over defer over
  ask over allow — and has no rule for two rewrites.
- **Pi** runs handlers one after another in load order, each seeing the previous result, and stops
  at the first block.

## Decision

1. **Five points** an extension may intercept from its own process:

   | Point | May | Payload |
   |---|---|---|
   | `tool.before` | deny, rewrite, answer (handled) | the call's input |
   | `tool.after` | rewrite | the settled call: tool, input, outcome |
   | `context.build` | add edits (decision 0080) | the branch view and the edits so far |
   | `memory.recall` | filter, redact | what recall returned |
   | `provider.before` | rewrite the request's **options only** | output ceiling, effort, cache hints, attachments to leave out — never messages or tools |

   `turn.start` comes later. What the model is sent changes only through the builder, where it is
   recorded.
2. **In-process interceptors stay sync** (translation #1). One from a process is **async with a
   timeout**, awaited as a stage after the in-process chain at the same point. That is before:
   - the policy check (`tool.before`);
   - the append (`tool.after`);
   - the request (`context.build`, `provider.before`);
   - the `Recalled` row (`memory.recall`).
3. **Declared, so the host calls only what matches.** In `ext/load`'s offers each interceptor
   gives:
   - its point;
   - its mode, `rewrite` or `gate`;
   - a filter: tool globs, agents.

   Rules that can be data are data, evaluated in process with no call — `refuse` tools, a
   `default` for an input field (decision 0067 §1).
4. **Several on one point compose by mode:**
   1. **Rewrites chain** in layer order, closest first, each seeing the payload the previous
      returned. A Deny anywhere in the chain stops it at once: the call will not run, so nothing
      after it needs to see it.
   2. **Gates run in parallel** after the chain, on the payload it left. Any Deny wins, and the
      first by layer order gives the reason.
   3. **Core's policy check comes after** (`tool.before`), as today: a rewritten input is checked
      like any other, and no interceptor can rewrite its way past policy.
   4. **Watchers are the bus** (decision 0074): never awaited, unable to change anything.
5. **Failure.**
   - **Closed** for a gate, and for a rewrite that can deny: no answer in time, a crash or an
     answer that does not parse is a denial naming the extension.
   - **Open** for a rewrite-only interceptor: it is skipped, and the log names it.
   - **Bounded:** each interceptor and each point has a deadline, each point a cap on how many
     interceptors, and each extension a cap on requests in flight (decision 0077).
6. **Everything is audited:** every Deny, Rewrite and Handled.
7. **Seeing or changing calls is a privilege**: the aspect `intercept`, scoped by point and tool
   (`[requires] intercept = ["tool.before:builtin.bash"]`), shown at install (invariant 1).

## Consequences

- `orrery-ext-api`: `WirePhase`, `InterceptorHandler<P>`, `InterceptMode`, `InterceptFilter`,
  `InterceptRule`; the hook `interceptor/run`; `HookWire` gains `phase`, `mode`, `filter`.
- `orrery-kernel`: the remote stage at each of the five points, and production registers
  interceptors.
- `context-api.json` (decision 0073): `interceptor.run` (host).
- **Cost:** none by default. One round trip per matching interceptor, gates concurrently.

## Open questions

None.
