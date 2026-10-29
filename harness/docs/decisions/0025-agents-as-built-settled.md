# 0025 · Decision 0022, settled

**Status.** accepted — settled with the user on 2026-09-27
**Date.** 2026-09-27
**Amends.** decision [0022](0022-agents-as-built.md) (proposed until now) §1–§4 and its two smaller choices

## Context

Decision 0022 recorded six choices plan 31's build made on its own. The
user went through them one by one.

## Decision

| 0022 | Verdict |
| --- | --- |
| §1 · fresh branch, `Fork` built | **Accepted as a mechanism.** What goes into a fresh agent is decision [0026](0026-context-creator-brief.md). |
| §2 · an attached spawn opens a run | **Accepted, reframed** by decision [0027](0027-attached-and-background-tasks.md): the agent is a task inside the main thread. |
| §3 · a bare command asks its tool's fields | **Dropped.** Its only use was the guided `/agents create`, which decision 0023 replaced. A bare command with required fields is refused with its usage line. |
| §4 · a tool may return a surface | **Accepted, with an id.** See below. |
| Command order in the `/` popup | Accepted as built. |
| Clashing command names | Accepted as built. `/agents run <name> <task>` stays the way in; no `/agent:<name>` namespace. It reads like the CLI, so a person learns one form for both. |

### A surface carries an id

A tool's `$surface` carries a stable `id`. The first publish of an id
draws it; a later publish of the same id **replaces it in place** in the
thread. That is how a running agent's block updates as it works and ends as
its result, without a second block. A surface without an id is drawn once,
as today.

## Consequences

- The dock form for bare commands (`form_fields`, `x-order`, `x-required`
  as a form) is removed; the `x-seed` pre-fill stays.
- `with_surface(value, surface)` gains an id; `orrery.agent-result` uses
  the agent's id, so the call's block is the agent's block from spawn to end.
- Both clients honour replace-by-id (decision 0007: every client draws it,
  with a conformance fixture).

## Open questions

None of its own.
