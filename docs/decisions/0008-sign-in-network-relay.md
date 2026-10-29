# 0008 · Sign-in, the instance's network, and a TLS-only relay

**Status.** accepted, settled with the user on 2026-10-12
**Date.** 2026-10-12
**Amends.** `vision.md` §6.1 (end-to-end encryption) is answered "not for now".

## Context

Three small questions that block the first working version.

## Decision

1. **Sign-in:** GitHub first-class, and email magic link. Passkeys later. A phone, the ADE and a
   TUI are paired to the account with a device code (plan [03](../plans/03-cloud.md)).
2. **An instance's network:** it may reach the outside world freely. **Nothing may reach it** except
   Orrery Cloud and the relay; the node dials out, so no inbound port is needed. SSH for the owner is
   optional. The control plane's internal network is never reachable from an instance. Filtering what
   a session may reach is later governance.
3. **The relay speaks TLS and is trusted.** No end-to-end encryption between node and client for now.
   It carries only the session's AG-UI stream (decision [0007](0007-providers-configured-centrally.md) §3).
4. **Changes leave an instance by git, as on a personal computer.** The agent commits and pushes
   according to the permission configuration (ask, allow, deny per action), and the user asks it from
   any client. There is no separate push control in the UI. Live file changes stream from the
   instance to the web app and the ADE.

## Consequences

- Plan 03 drops "bring your own cloud account" and the relay's E2E work.
- The permission keys for commit and push are harness config, shown in the web app like any other.

## Open questions

- Passkeys; scheduling and automation (power down idle instances); per-session egress policy.
