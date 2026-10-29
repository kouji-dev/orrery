# 0077 · Limits on extensions are keys in `config.toml`

**Status.** accepted · 2026-10-25 (the user, in session)
**Date.** 2026-10-25
**Amends.** [decision 0067](0067-policy-and-router-hooks-out-of-process.md) open question 1 (a
deadline per hook: per phase, in config); nothing else — the limits are new

## Context

Decisions 0075, 0078, 0080 and 0081 let an extension do new things:
- start runs and hold them open;
- answer interceptors on every tool call;
- call models.

Each needs a bound. Invariant 6 asks every loop to terminate, and decision 0029 leaves main with
no budget of its own by default. Decision 0067 left a hook's deadline as one provisional constant.

## Decision

1. **Every bound is a key in `config.toml`** with a default. The new ones sit in a `[limits]`
   table; spend stays in `[budget]` and under `[extensions.<id>]`. Writing a key by hand does what
   any flow that sets it does (decision 0003). A managed layer can lower each one.

   | What | Key | Default |
   |---|---|---|
   | Runs an extension starts with no person's input in between | `limits.extensionRuns` | 3 |
   | How long an extension's hold may keep a run alive | `limits.holdMs` | 600000 |
   | Interceptors from processes on one phase | `limits.interceptorsPerPhase` | 8 |
   | One interceptor's answer | `limits.interceptorMs.<phase>` | `tool.before` 1000 · `tool.after` 2000 · `context.build` 2000 · `memory.recall` 2000 · `provider.before` 1000 |
   | All of a phase's interceptors together | `limits.phaseMs.<phase>` | 3 × the single deadline |
   | Requests one extension has in flight | `limits.inFlight` | 16 |
   | Model calls one extension makes in a turn | `limits.modelCalls` | 8 |
   | What an extension spends when no run pays | `extensions.<id>.maxUsd` | none: no limit unless set |

2. **Every refusal names its key** and says how to raise it, in words a person can act on
   (invariant 11).
3. **Decision 0067's `HOOK_DEADLINE`** stays the deadline of policy and router hooks.
   Interceptors take theirs from this table.

## Consequences

- `orrery-config` reads `[limits]` and checks the values at start.
- `docs-site/reference/config-keys.md` lists every key when the decision that uses it is built.

## Open questions

None. The values can move once real extensions are measured.
