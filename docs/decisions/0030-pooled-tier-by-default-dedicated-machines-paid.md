# 0030 · The pooled tier is Cloud's default; a dedicated machine is a separate, paid option

**Status.** accepted, settled with the user on 2026-10-31
**Date.** 2026-10-31
**Amends.** [0015](0015-a-pooled-cluster-later.md) (the pooled tier is no longer "later": it is the
default, and its open question "whether the VPS tier keeps its own containers" is answered by §4);
[0005](0005-instances-and-pricing.md) §1–§3 (an instance per user is now the dedicated option, not the
default); `vision.md` §6 question 6 (governance) in part, by §5.

## Context

- A VPS per user (0005) is billed while idle and packs badly: most agents run a few hours a month.
- Plan 13 built the pooled tier: a warm pool, one fresh pod per session, gVisor, a NetworkPolicy and a
  Secret per session, state outside the pod, a Helm chart.
- The owner wants people to see agents, not machines, and to pay for the time their agents run, while
  security and governance stay the first concern. Some customers still want a machine of their own.

## Decision

1. **People see agents, never machines.** A Cloud agent runs "in the cloud"; where it runs is ours to
   choose. The Machines screen lists the person's own computers and any dedicated machine they bought.
2. **Hosts are shared, sandboxes never are.**
   - Every session runs in its own fresh sandbox (decision 0015 §2, §5): a pod with gVisor, its own
     volume, its own Secret, its own NetworkPolicy.
   - Sessions of different accounts may run on the same host. Nothing of one account is readable by
     another: no shared filesystem, process, network path or cache that holds account data.
   - Shared, read-only caches (the universal image, extensions and MCP by profile hash) hold no account
     data.
3. **Scheduled work uses the same sandbox.** A workflow, a scheduled task or any later Cloud feature
   that runs an agent starts a session through the same runner, with the same isolation and the same
   meter (decision 0031).
4. **A dedicated machine is a separate option at its own price.**
   - It is the VPS of decision 0005, still running `orrery node` with the Docker runner (0006).
   - It belongs to one account, stays on, and is priced monthly (decision 0031 §5).
   - A dedicated node pool inside the cluster (servers reserved for one account) is the Teams form of
     it, later.
5. **Before Cloud sells to anyone, these guards ship** (plan 17):
   - an outbound allowlist per session, open only on request;
   - a budget per account: a monthly cap on agent time, a warning at 80 %, a stop at 100 %;
   - an audit log: who started what, where, with which secrets (names, never values), and which
     outbound hosts it reached;
   - abuse detection: sustained full CPU with no model call pauses the session and flags the account;
   - the universal image and the Cloud image scanned in CI and rebuilt monthly.

## Consequences

- Plan 16 deploys the pooled tier (k3s on Hetzner, or the same Helm chart on a managed Kubernetes)
  next to the control plane. The VPS tier stays, as the dedicated option.
- Plan 17 builds the meter and the guards of §5.
- `cloud/server/src/routes/instances.rs` keeps creating VPSes, now only for dedicated machines.
- Rules out: two accounts in one sandbox, a reused pod, account data in a shared cache.

## Open questions

- Run the cluster ourselves (k3s on Hetzner) or on a managed Kubernetes service with the same chart?
- Regions: EU only at launch, or a US pool from day one?
