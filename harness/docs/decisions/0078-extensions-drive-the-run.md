# 0078 · Extensions drive the run: input, the driver and timers over the wire

**Status.** accepted · 2026-10-25 (the user, in session)
**Date.** 2026-10-25
**Amends.** [decision 0067](0067-policy-and-router-hooks-out-of-process.md) (a `driver` hook
kind beside `policy` and `router`); [decision 0066](0066-every-extension-is-a-process.md) (what
crosses the wire: input, the driver, timers)

## Context

The kernel already has every piece:
- **The inbox.** A run has an inbox with three targets, `SendTarget` steer, queue and inject, and
  knows input from an extension (`InputSource::Extension`).
- **Holds.** A hold keeps a run alive, and decision 0008 names "a timer" as one.
- **Led turns.** A turn nobody typed is shown by its lead, not as an echo.
- **The driver.** `DriverHandler::after_task` answers what comes next after every completed turn.

But a driver is "code the host cannot call over the wire yet" (`orrery-ext-sdk/src/calls.rs`), so
since plan 39 no extension can supply one. A client can send input to a run (`run.send`); an
extension can only message the agents it spawned. Goal loops, background fetches that report back
and retries all need more.

## Decision

1. **`run.send`** is the client's `run.send`, for an extension.
   - **Input:** the same `UserInput` and `SendTarget` (steer, queue, inject).
   - **Source:** `InputSource::Extension`.
   - **Answer:** the existing `SendResult` (started, delivered, queued, rejected).
   - **`to`:** `main` (the default), or an agent the extension spawned (decision 0032 §2).
   - **Grant:** sending to main needs the new aspect `run.send`, shown at install.
2. **`shown`** says how the thread draws it — never as the person's (decisions 0053, 0076):
   - `message` (the default): drawn as the extension's, named;
   - `{ lead: "<text>" }`: a one-line lead in its place, as a turn nobody typed;
   - `hidden`: not drawn; still in the session log and the audit.
3. **`run.status`** answers the run's state and how much input is waiting.
4. **The driver crosses the wire unchanged.** `after_task` is the hook `driver.afterTask`, kind
   `driver`. `driver = "<name>"` selects it as today. No answer in time is no input: the run ends
   as it would have, and the log and a notice say why.
5. **Timers are the host's.**
   - `timer.set {afterMs, tag, hold}` answers an id; `timer.cancel` drops one; the host notifies
     `timer/fired` with the tag, starting a parked extension.
   - With `hold`, the timer holds the current run (decision 0008) until it fires or is
     cancelled, for at most `limits.holdMs` (decision 0077).
6. **Nothing returns "continue"** (decision 0008). An extension keeps a run going by sending input
   or by holding it.
7. **It stays bounded.**
   - Everything an extension sends counts against the run's budget (invariant 6).
   - `limits.extensionRuns` caps the runs one extension starts with no person's input in between.

## Consequences

- `wire.rs`: `run/send`, `run/status`, `driver/afterTask`, `timer/set`, `timer/cancel`,
  `timer/fired`; `Shown`. `RunState` moves to `orrery-proto`.
- The supervisor keeps timers, so a parked extension costs nothing while it waits.
- `context-api.json` (decision 0073): `run.send`, `run.status`, `timer.set`, `timer.cancel`,
  `driver.afterTask` (host).

## Open questions

None.
