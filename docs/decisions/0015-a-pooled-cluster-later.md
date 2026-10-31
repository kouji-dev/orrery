# 0015 · A pooled cluster tier, later: one fresh pod per session

**Status.** accepted, settled with the user on 2026-10-17. It takes effect when the pool ships;
until then 0005 and 0009 stand as written. §6 amended by [0019](0019-cloud-store-postgres-or-sqlite.md) (Postgres beside SQLite). Made the default tier by [0030](0030-pooled-tier-by-default-dedicated-machines-paid.md); priced by [0031](0031-billed-by-agent-time.md).
**Date.** 2026-10-17
**Amends.** from the day the pool ships: [0005](0005-instances-and-pricing.md) §1, §3 and §5 (own VPS,
the same one every time, users isolated by instance; "no scheduler across hosts"), and
[0009](0009-session-limits.md) §3 and §6 (hibernate on the instance; microVMs only if accounts share a
host). `vision.md` §4 invariant 4 is kept: a pod runs the same `orrery`.

## Context

A per-user VPS is simple, but it doesn't pack well and can't scale out. The owner wants a tier on
Kubernetes (k3s on Hetzner), deployable on any cluster, with pods managing sessions. That raises two
questions: are pods reused, and where does their state live?

## Decision

1. **Two runners, one runtime.** The node keeps its Docker runner (own machine, VPS). A k8s runner
   starts one pod per session. A `Runner` trait is extracted from today's bollard struct when the
   k8s runner is written, not before.
2. **A warm pool of generic pods, never reused across sessions.**
   - Pods with the universal image already pulled wait, unclaimed.
   - A pod is claimed by one session and destroyed when it ends.
   - Nothing of a tenant survives into the next pod.
3. **The profile is rendered before the harness starts.** A claim writes the session's profile
   (decision 0017) through the existing `render_session_config`. Secrets come in as a per-session
   Secret.
   - Extensions and MCP servers are cached by profile hash on a read-only volume, so a claim installs
     nothing.
4. **State outside the pod.**
   - The log is in Cloud (0013).
   - The workspace is on a per-session volume kept for `hibernate_hours`, then snapshotted to object
     storage as a handoff bundle (0014 §3).
   - Resume is a handoff into a fresh pod.
5. **Isolation.**
   - NetworkPolicy per session.
   - A gVisor `runtimeClass`.
   - Quotas from the size limits (0009 §1).
   - Sidecars as native sidecars in the session's pod.
6. **The control plane scales out with it.**
   - Postgres replaces SQLite, through a one-time export.
   - Provisioning and handoffs run as idempotent, labelled jobs with a reconcile loop.
   - The relay routes by machine id: a hash at the ingress, or a registry mapping machine to relay
     pod.

## Consequences

- Plan 13 (new) builds it after plan 12.
- The VPS tier is unchanged and stays the default until then.

## Open questions

- Pricing for the pooled tier.
- Whether the VPS tier keeps its own containers or becomes a one-node cluster.
