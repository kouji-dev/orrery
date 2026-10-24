# 0026 · Hosts, machines, sessions: a host runs one or more machines

**Status.** accepted, settled with the user on 2026-10-24
**Date.** 2026-10-24
**Amends.** [0025](0025-a-machine-has-one-identity.md) §1 (the host fingerprint is split into a host
part and a home part, below); [0005](0005-instances-and-pricing.md) (an instance is a host and may
run more than one machine; pricing per instance is unchanged); [0009](0009-session-limits.md) (an
instance's limits are shared by its machines).

## Context

Decision 0025 makes each node home a machine. The owner wants this from the start, cloud instances
included: one booked VPS can run two homes, two separate machines, just as one computer can run the
installed app's node and the dev build's.

## Decision

1. **Three levels.**
   - A **host** is the physical computer or the VPS. Its identity is the OS machine id, hashed and
     salted per account (0025). There are two kinds: an **instance** (booked, billed per 0005) and a
     **computer** (one's own).
   - A **machine** is one node home on a host, with the identity of 0025. It has its own
     configuration layer, extensions, session store, leases and relay connection.
   - A **session** runs on one machine (in a container on an instance, 0006), and moves between
     machines (0014).
2. **Cloud groups machines under their host.** The Machines page lists hosts, each with its machines.
   A computer's host is created by its first machine's join.
3. **An instance starts with one machine, `default`.** **Add a machine** on an instance creates
   another home with its own node service (`orrery-node@<name>`) and one-time join token. **Remove**
   stops the service and deletes the home after a confirm that names its sessions.
4. **Power and billing act on the host.** Power on, power off and reboot affect every machine on it,
   and the control says so ("stops 2 machines"). Each instance is billed once, whatever its number of
   machines.
5. **An instance's limits are shared.** Every machine draws from the instance's pool (0009). A
   machine may be given a cap, and by default it has none.
6. **Machines on one host are still separate.** Nothing is shared between them: config, keys,
   sessions and leases. A handoff between them uses 0014's path unchanged.
7. **The word is "host"** in the UI and the docs: Host → Machines → Sessions.

## Consequences

- Cloud: a `hosts` table (`kind`, fingerprint, and `instance_id` for an instance), and `machines.host_id`.
  `machines.instance_id` (0025 §4) becomes the host's instead.
- Provisioning: the user data installs the node as a templated service. Adding a machine writes a
  join file for a new home and starts `orrery-node@<name>`.
- The node sends the host part and the home part of its fingerprint separately.
- Docs say when to use a second machine (full separation: providers, keys, extensions, sessions)
  and when a profile is enough (0017: different settings per session).
- Plan [14](../plans/14-machines-sessions-live.md) step 1 builds it.

## Open questions

- Moving a machine (its home) from one host to another: later, if asked for.
