# 0009 · Session limits, automatic diagnosis and isolation on an instance

**Status.** accepted; §3 and §6 superseded by [0015](0015-a-pooled-cluster-later.md) for the pooled tier, once it ships
**Date.** 2026-10-13
**Amends.** answers the open question of [0006](0006-sessions-in-containers.md) (limits, diagnosis,
isolation level) and §6.6 of `vision.md` except governance; replaces the placeholder limits of
release-readiness entry 15.

## Context

Decision 0006 §6 left the per-session defaults, what is diagnosed automatically and the isolation
level to research. The node runs placeholders (4 GiB no swap, 2 CPUs, 1024 PIDs, 20 GiB disk); the
server's size labels promise 2 / 5 / 10 agents on 4 / 8 / 16 GB machines. Public cloud agents give a
session a VM of their own (Claude Code: 4 vCPU, 16 GB, 30 GB) and publish few other limits. The
research is [`docs/limits.md`](../limits.md).

## Decision

1. **Memory is never overcommitted; CPU is.** No swap, so the running sessions' memory limits sum to
   at most `RAM − reserve`. CPU limits overlap, with equal shares.
2. **Defaults per size:**

   | Size | Reserve | `node.max_sessions` | Memory | CPUs | PIDs | Disk (layer + workspace) |
   |---|---|---|---|---|---|---|
   | Small `cx22` | 1 GiB | 2 | 1.25 GiB | 2 | 4096 | 6 GiB |
   | Medium `cx32` | 1.5 GiB | 3 | 2 GiB | 2 | 4096 | 10 GiB |
   | Large `cx42` | 2 GiB | 5 | 2.5 GiB | 3 | 4096 | 15 GiB |

   Unset `session.memory` is `(RAM − reserve) / node.max_sessions`, so one key trades sessions for
   memory. A repo's `[resources]` may ask up to `RAM − reserve`; the session then waits for room and
   says why. Nothing is killed to make room. Sidecars: 512 MiB, 0.5 CPU, 256 PIDs each, counted in
   the session's admission.
3. **Time:** hibernate after `node.idle_minutes = 15`; remove a hibernated session after
   `node.retain_days = 14` (never one with unpushed commits — it is flagged instead); a run ends at
   `[budget] wallClockMs = 3600000`, a tool at `toolTimeoutMs = 600000`; a run with no frame for
   `session.stall_minutes = 10` is cancelled.
4. **Cost:** the instance is flat-priced; the guard on tokens is `[budget] maxUsd = 10` per run.
   Cloud-init writes the `[budget]` and `[node]` values into the instance's `config.toml`; each is a
   key, and writing it by hand does the same (harness decision 0003).
5. **Diagnosis is counters and timers, never a model.** OOM (`memory.events`), PIDs
   (`pids.events`), disk (layer `SizeRw` + workspace size every 5 min; instance free space at 15 / 10
   / 5 %), stall, budget, provider 401/403 and three failed runs, three expired consents, a crash
   loop (two exits in 5 min), setup failing twice. Each is one line in the session naming the cause,
   the limit and the key; the ones that need the person also push "needs you". Rules and actions as
   in `limits.md` §4. A diagnosis never deletes work.
6. **Isolation stays a hardened container per session.** Before the first paid instance: drop
   capabilities, `no-new-privileges`, non-root, sidecar limits, block the metadata address and the
   host from session bridges. Later, each when its trigger arrives: a hard disk quota (XFS `pquota`)
   when measuring proves too slow; an egress allow-list `session.network` (default `open`, decision
   0008 §2) on request, with teams, or for sessions started by outsiders; gVisor (`node.runtime =
   "runsc"`) when an instance runs code its owner did not choose; microVMs only if accounts ever
   share a host.

## Consequences

- `orrery-runner` `Limits::default` and the node's admission follow §2; new keys `node.max_sessions`,
  `node.reserve_memory`, `node.retain_days`, `[session]` (`memory`, `cpus`, `pids`, `disk`,
  `stall_minutes`, `network`) are added to `orrery-config` with errors that name the fix.
- `cloud/server`'s size labels ("up to 2 / 5 / 10 agents at once") change to 2 / 3 / 5.
- Cloud-init writes the `[budget]` defaults.
- The node gains a diagnosis loop and the session lines it emits; clients draw them.
- `security.md` item 5 (container hardening) becomes a blocker for a paid instance.

## Open questions

- Hetzner's current server types and prices (CX23/CX33/CX43); decision 0005's price question.
- A slimmer image for Small (10–15 GB on 40 GB).
- Repos that need Docker itself (0006) and whether gVisor then becomes the default.
- Governance: who sets limits on a team's instance.
