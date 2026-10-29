# 0018 · A client replays from the session's writer, and from Cloud only when the writer can't be reached

**Status.** accepted, 2026-10-18 (found building plan 12 step 2)
**Date.** 2026-10-18
**Amends.** [0013](0013-cloud-keeps-every-session.md) §6 (an epoch change replays "from `entry_seq` out
of Cloud") and §7 (the web view merges Cloud's log with the live stream entry by entry).

## Context

Decision 0013 has a client that sees a new epoch replay from Cloud's log, then dedupe that log
against the live stream on `(epoch, entry_seq)`. Live frames don't carry their entry `seq`, though:
an entry is written only once something is finished, and frames include streaming deltas. A merge
entry by entry would need every frame tagged, and both sources would hold the same data anyway. The
writer node already holds the whole log, since every append is local first (0013 §4).

## Decision

1. **A node the client can reach is the source.** On attach, and when the epoch changes, the client
   re-attaches to the session's current writer and replays from the writer's own store, as today
   (its ring, then its store's history).
2. **Cloud's log is the source when no writer can be reached.** That covers a machine that is
   offline, or a session whose lease has expired with no holder. The session is shown read-only
   from `GET /sessions/:id/log`, paged by `(epoch, entry_seq)`, with "Node offline since \<time\> ·
   n not synced".
3. **Switching back.** When the writer comes back, or a handoff gives the session a new writer, the
   client drops what it drew from Cloud and attaches to the writer.
4. **No entry-level merge.** The two sources never feed one view at the same time.

## Consequences

- Live frames don't gain an entry `seq`.
- The shared client code (`harness/clients/sdk-ts/src/kept.ts`) and Cloud web, the ADE and
  `orrery attach` follow §1–§3.

## Open questions

None.
