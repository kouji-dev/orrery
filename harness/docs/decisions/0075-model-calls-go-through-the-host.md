# 0075 · Model calls go through the host

**Status.** accepted · 2026-10-25 (the user, in session)
**Date.** 2026-10-25
**Amends.** [decision 0066](0066-every-extension-is-a-process.md) open question 1, for an
extension's own model calls (option (b): the host makes the request); `judge/complete`, which
stays for graders and becomes a case of this call

## Context

- **Other harnesses lend keys.** Pi's extensions borrow a provider's API key from the model
  registry and call the model themselves. Invariant 2 forbids that here: extensions never hold a
  secret.
- **What exists is narrow.** `judge/complete` makes a model call through the host, but only while
  a grader grades. `agents/spawn` starts an agent with tools, from Rust only.
- **Settings already arrive.** An extension's settings (`[extensions.<id>]`) reach it as
  `ctx.config`.

Extensions need a model for a summary, a page's answer, a check: by default the one already at
work, sometimes a cheaper one, chosen by the user
([`research/extension-api-additions.md`](../research/extension-api-additions.md) §D).

## Decision

1. **`model.complete` is one completion**: no tools, no turn of its own. An agent with tools is
   `agents.spawn`, which takes the same model reference.
2. **Which model** — `model`, resolved by the host:

   | Reference | The model |
   |---|---|
   | `caller` (default) | the one of the agent whose turn or tool call led here. A sub-agent's call uses the sub-agent's model. |
   | `session` | main's |
   | `{ config: "<key>" }` | the extension's own setting, `[extensions.<id>].<key>`, which the user sets |
   | `{ role: "<role>" }` | whatever the role is bound to, `summariser` for instance |
   | `{ named: "<provider>:<model>" }` | one the manifest asked for under `[requires] model` |

3. **When that model cannot be called** — unset, not granted, its provider down — the call falls
   back to the caller's model, unless it asked `fallback: "fail"`. The reply names the model that
   answered (`model`) and why it is not the one asked for (`fellBack`). The audit records both.
4. **Options:** `system`, `effort` (as agent definitions spell it), `maxOutputTokens`, `stream`.
   A streamed call's events arrive as `model/event` notifications.
5. **The host signs and sends it**, and the key never reaches the extension.
   - **Token:** one per call, under the new aspect `model` (invariant 1), shown at install.
   - **Who pays:** the run that caused the call. With no run going it is charged to the extension:
     `[extensions.<id>] maxUsd` caps that when set, and with no key there is no limit, as main's
     budget has none by default (decision 0029).
   - **Records:** every call is audited and counted in the session's cost.
6. **`config.get`** reads one of the extension's own settings — what `ctx.config` holds today —
   under one name in every runtime.
7. **`model.list`** answers the models the extension may name.
8. **The call is recorded and drawn** as the extension's own segment, under the call that caused
   it (decision 0076).

## Consequences

- `wire.rs`: `model/complete`, `model/event`, `model/list`; `ModelRef`, `Fallback`.
- `context-api.json` (decision 0073): `model.complete`, `model.list`, `config.get`, and
  `agents.spawn` / `agents.join` in `@orrery/ext`.
- `judge/complete` keeps working for graders: it is `model.complete` with the judge the host
  binds.
- Calls per turn are capped by `limits.modelCalls` (decision 0077).

## Open questions

- Whether a streamed call can be cancelled by the extension mid-stream with `$/cancel`, as
  `provider/stream` can. Assumed yes.
