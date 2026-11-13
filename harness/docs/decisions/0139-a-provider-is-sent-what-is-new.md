# 0139 · A provider is sent what is new

**Status.** accepted · 2026-11-13 (the user, in session: asked for every item of the 2026-11-12 audit to be fixed and
its decision written; these are items 89 and 90)
**Date.** 2026-11-13
**Amends.** decision [0006](0006-session-event-thread.md) ("every pass re-reads the whole history": no longer, on
the common path); decision [0066](0066-every-extension-is-a-process.md) (one optional field in what a provider's
process answers at load, two in a request).

## Context

Measured on harness 0.4.0 ([the audit](../audits/2026-11-12/algorithms.md), item 89): a turn of 1,280 passes took
36 to 50 s where 160 took 1.4 s. Each pass read the whole branch from the store, built the whole request, serialised
it and sent it; the provider's process parsed all of it. After everything that could be removed on the host was
removed, the two processes still spent the same time each, on the same bytes: the request itself.

## Decision

1. **The kernel keeps what it knows of a conversation between passes.** When a pass only adds to the last one, it
   reads the rows written since and appends. It decides that from facts: the count and the last id it holds match
   the store's, every new row goes at the end, nothing is elided or cleared. Anything else (a summary, a late
   result, another model, an interceptor or a shaper in the chain) is one full read, as before.
2. **A provider's process may take a request in parts.** It says so with `"request_delta": true` in its entry of
   the `providers` list it answers `ext/load` with. Absent means no: it is sent whole requests, as before.
3. **A request in parts** carries `conversation` (an opaque key), `messages_base` (how many messages the provider
   already holds for that key) and, in `messages`, only what comes after. A request with `conversation` and no
   `messages_base` is whole, and starts that conversation again.
4. **A provider that does not hold the base answers with error `-32012`** (`need_full`). The host sends the same
   request whole, once. Nobody sees that error.
5. **The Rust SDK does this for the author.** A provider written with it receives the same request as before. It
   holds at most 8 conversations, least recently used out. The TypeScript SDK and a provider written without an SDK
   do not declare it.
6. **`orrery run -p` keeps no replay ring**: no client can join it later (decision 0131).

## Consequences

- Measured on a release build beside 0.4.0, one small tool call per pass: 1,280 passes in 4.7 to 5.2 s against
  35 s; a pass costs 3.7 to 4.8 ms from the 320th to the 4,334th, where the model's window ends the turn; the
  provider's process uses 0.4 to 0.7 s at 1,280 passes against 7.8 s.
- A provider's process now holds a conversation between passes: memory there grows with the conversation, bounded
  by the model's window and by 8 conversations.
- Drawbacks: two paths to keep right, the kept one and the full one, and a bug in "only adds" would send a provider
  a wrong prefix: the test compares both paths field for field. A pass that clears old results sends one whole
  request and starts a new chain; a pass above the clearing threshold with nothing it may clear stays an append.

## Open questions

- The same in the TypeScript SDK.
- Handing a provider's code its messages without a copy needs a change to the provider trait.
