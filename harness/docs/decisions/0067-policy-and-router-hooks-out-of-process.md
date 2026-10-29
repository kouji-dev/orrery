# 0067 · Policy and router hooks out of process: data first, else an async call with a deadline

**Status.** accepted provisionally — to confirm with the user. Chosen while building plan 39 P8
(2026-10-22) because it changes no invariant.
**Date.** 2026-10-22
**Amends.** answers [decision 0066](0066-every-extension-is-a-process.md) open question 3 (0066
itself is not edited; [plan 39](../plans/39-every-extension-a-process.md) P8 carries the note).

> **Amended by decisions [0078](0078-extensions-drive-the-run.md) (a `driver` hook), [0080](0080-context-compaction-and-memory-defaults-and-overrides.md) (context, section, memory and compactor hooks), [0081](0081-interceptors-from-a-process.md) (interceptors, composed by mode) and [0077](0077-limits-on-extensions-are-config-keys.md) (deadlines per phase in config: open question 1).**

## Context

A policy hook runs on every tool call and a router hook on every message between agents. In
process they were synchronous calls (`PolicyHandler`, `RouterHandler`). Once every extension is a
process (decision 0066), each would be a round trip to a process that may be parked, slow, crashed
or broken. 0066 left open whether they become data the host evaluates or an asynchronous call.

The command allowlist was already answered as data: `CommandAllowlist`, reported in
`OffersWire.policies` and evaluated by the host in process.

## Decision

1. **Data where it can be data.** A hook that can be written as data (today: the command
   allowlist) is reported in `ext/load` and evaluated by the host; no call waits on the guest.
   This stays the preferred form.
2. **Otherwise a call, with a deadline.** A policy handler or router a process extension registers
   as code is listed in `OffersWire.hooks` (`{kind: "policy" | "router", name}`) and asked as
   `policy/check` / `router/route` through its supervisor, which starts it if it is parked. The
   host waits at most `HOOK_DEADLINE` (5 s, provisional).
3. **A policy fails closed.** No answer in time, a crash, a broken extension or an answer that does
   not parse is a **denial** whose reason names the extension and the policy. The gate awaits it
   (`PolicyHandler::deny_async`); a synchronous caller waits on a multi-thread runtime and denies
   where it cannot wait.
4. **A router falls back.** The same failures route as the default router does: deliver as asked,
   with a warning in the log.
5. Order is unchanged: an extension's policy runs only after the policy engine allowed the call and
   can only narrow it (decision 0009).

## Consequences

- Wire: `policy/check {name, agent, subject, tool, input}` → `{deny?}`; `router/route {name, from,
  to, mode, text, agents}` → `{route: deliver | queue | redirect {to} | reject {reason}}`.
- `orrery-host-rpc::runtime::{RpcPolicy, RpcRouter}`; the Rust SDK answers both from the
  extension's own registry.
- A process extension with a code policy costs a round trip per tool call, and starts a parked
  extension; one that must be fast writes its rule as data.
- A hung policy hook delays a call by at most the deadline, never forever.

## Open questions

1. The deadline: one constant today; per hook, or a config key, once there is a reason.
2. More hooks as data (a router expressed as rules) as the need shows.
