# 0079 · Sessions through the host: read and append

**Status.** accepted · 2026-10-25 (the user, in session)
**Date.** 2026-10-25
**Amends.** [decision 0066](0066-every-extension-is-a-process.md) §10 and
[plan 39](../plans/39-every-extension-a-process.md) "Later" (the session API for extensions
starts here, before the store moves into core); [decision 0006](0006-session-event-thread.md)
(`ext.message` is built)

## Context

- **No session access outside grading.** An extension reads a session only while a grader
  grades (`session/read`, one branch).
- **The model-visible entry was designed, not built.** Decision 0006 designed two entries an
  extension writes: `ext.state` (never to the model, recorded today through `state.set`) and
  `ext.message` (to the model, behind a `session.write` aspect). `ext.message` is not built.
- **A host API was planned.** Decision 0066 §10 keeps extensions out of sessions except through
  the host, and plan 39 deferred that host API to "Later".

Extensions that keep results in the session, rebuild state from the branch, or add something the
model should see next all need both.

## Decision

1. **`session.read` outside grading** reads this session's current branch, read-only:
   - paged: `after`, `limit`, and `next` in the reply;
   - from the last compaction, unless `after` says otherwise;
   - large bodies as previews with their blob hash.

   `grade` stays for graders. The aspect `session.read` is shown at install.
2. **`session.append {text, shown}`** writes 0006's `ext.message`: text the model sees from the
   next pass. The kernel writes it on the extension's behalf, under the aspect `session.write`
   (decision 0006). `ext.state` stays `state.set`.
3. **An agent reads only its own branch and its chain**, never a sibling's (invariant 7).
4. **Search over the session's past messages is deferred.** Nothing needs it yet. When it comes it
   is 0006's index, scoped as reads are.

## Consequences

- `wire.rs`: `session/read` with `grade` optional, `after`, `limit`, `next`; `session/append`.
- `orrery-session`: `ext.message` as an entry the model context projection includes.
- `context-api.json` (decision 0073): `session.read`, `session.append`.
- The store stays linked (0066 §10). These calls go through the host, so moving the store later
  changes nothing for an extension.

## Open questions

None.
