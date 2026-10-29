# 0024 · Cloud pushes machine, session and config changes to clients

**Status.** accepted, settled with the user on 2026-10-24
**Date.** 2026-10-24
**Amends.** nothing. Invariant 5 holds: the relay still carries only a session's live stream.

## Context

A session's live stream already reaches every client through the relay, in both directions. Every
change around a session is polled, though: machines going on- or offline, a session started, ended,
renamed or moved, a lease or epoch change, a config write. Cloud web polls every 10 s, and the ADE
every 4 s (local) and 15 s (Cloud). The node heartbeats every 30 s. A change made on one screen can
take half a minute to show on another, and the ADE watches only the newest 8 relayed sessions.

## Decision

1. **One event stream per signed-in client:** `GET /api/v1/events` (Server-Sent Events) from the
   control plane, scoped to the account. Event kinds: `machine` (presence, name, provider),
   `session` (started, state, title, ended, deleted), `lease` (machine, epoch, handoff step) and
   `config` (keys changed, names only). Each event carries ids and a version, never content or
   values.
2. **A client re-reads what an event names** through the routes it uses today. An event is a hint,
   so a missed one costs only a delay.
3. **Reconnect with `Last-Event-ID`.** Too old, or after a Cloud restart, the client gets `reset`
   and refreshes everything. Polling stays as the fallback while the stream is down, at today's
   intervals.
4. **The node reports at once.** A session started, ended or changed state, or a config change seen
   locally, sends a heartbeat right away (debounced to 1 s) instead of waiting for the 30 s tick.
5. **Many replicas** (decision 0019): events go through the store, so every replica's stream sees
   every write (a `LISTEN/NOTIFY` on Postgres, an in-process bus on SQLite).

## Consequences

- Cloud web's store and the ADE's fleet service subscribe, and keep their polling as the fallback.
- The ADE has one Cloud connection whose state it can show (plan 14).
- Plan [14](../plans/14-machines-sessions-live.md) builds it.

## Open questions

- The phone's push notifications (plan 06) could use the same events. Left to plan 06.
