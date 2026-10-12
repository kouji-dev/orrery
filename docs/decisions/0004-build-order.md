# 0004 · Build order: relay and Cloud first, with the TUI and ADE ready

**Status.** accepted, settled with the user on 2026-10-11
**Date.** 2026-10-11
**Amends.** the first sketch's order, which started with a web client on one PC.

## Context

The pieces depend on each other: clients need the relay, and the relay needs nodes. The order decides
what can be shown first.

## Decision

1. **Node first.** `serve` becomes `orrery node`: many sessions, auth, daemon. Everything stands on it.
2. **Then the relay and Orrery Cloud's management side:** pairing, the machine list, extensions and
   agents, the provisioner.
3. **The TUI and the ADE are ready as clients before the web chat.** `orrery attach` works on any
   machine through the relay, and the ADE gets its chat on the SDK.
4. **Then the web chat and the phone.** The chat component the ADE uses goes into the web app, and the
   web app becomes a PWA with push.

## Consequences

The plans are numbered in this order: [`01-node`](../plans/01-node.md),
[`02-relay`](../plans/02-relay.md), [`03-cloud`](../plans/03-cloud.md), [`04-tui`](../plans/04-tui.md),
[`05-ade`](../plans/05-ade.md), [`06-phone`](../plans/06-phone.md). Plans 04 and 05 can run in
parallel with plan 03 once plan 02 works.

## Open questions

None.
