# 0074 · Every call says where it runs; the bus reports sessions, turns, tools and context

**Status.** accepted · 2026-10-25 (the user, in session)
**Date.** 2026-10-25
**Amends.** [decision 0014](0014-core-mechanisms-extensions-shapes.md) §5 (four more bus kinds);
[decision 0066](0066-every-extension-is-a-process.md) §2 (an extension that declares
subscriptions starts with the session, not on first use) and §8 (the offers carry them)

## Context

- **Calls carry no ids.** A call from the host to an extension names no session, turn or agent:
  `tool/call` carries the call, the tool, the input, the budget and the caller (`wire.rs`).
- **The bus is narrow.** It carries six kinds — run, agent, message, wait, lock, state — and
  `EventKind` is not `#[non_exhaustive]`.
- **An observer cannot start itself.** An extension starts only on first use (0066 §2). It is
  never parked while it holds a subscription open (`holds_open`), but nothing starts it so it can
  subscribe.

What extensions need to know — when a session opens and closes, a turn starts and settles and
what it cost, a tool call starts and ends, the context was compacted — has no event
([`research/pi-extension-api-comparison.md`](../research/pi-extension-api-comparison.md) §4 A).

## Decision

1. **Every call from the host to an extension says where it runs:**
   `at: { session, branch, turn?, agent }`, where `agent` is `main` or a spawned agent's id.
   `tool/call`, `policy/check`, `router/route` and every hook added later carry it. It is
   optional on the wire: an older host sends none.
2. **`session.info`** answers what the session is: session, branch, workspace, profile, model,
   the model's window (decision 0070), and what the last pass used of it.
3. **The bus grows four kinds**, published by core:

   | Kind | What | Carries |
   |---|---|---|
   | `session` | opened, resumed, closed | ids |
   | `turn` | started, settled | its usage, how it ended |
   | `tool` | started, settled | the tool, the outcome's kind, the duration, the parent call — never the output |
   | `context` | compacted, turns left out | counts, the compaction's cost |

   - They observe and lag, as every kind does (0014 §5): publishing never waits for a subscriber.
   - `EventKind` becomes `#[non_exhaustive]` in the same change.
   - A body is read on demand through `session.read` (decision 0079), never carried on the bus.
4. **An extension may declare** in `ext/load`'s offers the kinds it subscribes to
   (`subscribes`). The host then starts it when a session opens — after the client's first draw
   (decision 0071), four at a time — instead of on first use. Declaring nothing keeps first use.

## Consequences

- `wire.rs`: `CallAt`, and `at` on every host call; `session/info`; `OffersWire.subscribes`.
- `events.rs`: four kinds, `#[non_exhaustive]`. The harness publishes them where its recorder
  already sees them.
- The supervisor starts declared subscribers when a session opens.
- **Cost:** nothing on the loop. One process start per declaring extension per session, after
  the first draw.
- `context-api.json` gains `session.info` (decision 0073).

## Open questions

- Whether a node runs one process per extension per session or shares one. `at` on every call
  makes it explicit either way.
