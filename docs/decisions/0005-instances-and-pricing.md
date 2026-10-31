# 0005 · Cloud instances: provisioned VPSes, priced monthly

**Status.** accepted, settled with the user on 2026-10-12; §1, §3 and §5 superseded by [0015](0015-a-pooled-cluster-later.md) for the pooled tier, once it ships; §1–§3 made the dedicated option by [0030](0030-pooled-tier-by-default-dedicated-machines-paid.md); §2 superseded by [0031](0031-billed-by-agent-time.md) (billed by agent time)
**Date.** 2026-10-12
**Amends.** [0003](0003-products-hosting-plans.md) §4 (plans limit counts) and the "bring your own cloud" default of `vision.md` §6.2; plan [03](../plans/03-cloud.md) (provisioner, plans).

## Context

The user wanted the feel of Anthropic's and Codex's cloud: "we provision a VPS for you, run it
seamlessly; all you need to know is there is an agent running, you get the changes and keep track of
what's happening." Earlier drafts had a shared multi-tenant pool, per-plan agent caps and
bring-your-own cloud accounts. Each adds machinery the first version does not need.

## Decision

1. **A cloud instance is a VPS we provision for the user**, on Hetzner or a cheaper provider with a
   good API. The user may have as many as they want.
2. **Each instance is priced monthly: the provider's price plus our margin.** That is the whole
   billing model for now. No free tier. Team members come later.
3. **The instance is the user's.** It is the same one every time, it stays on, and the user may
   reach it (SSH, optional). Reducing usage while nobody is connected is later automation.
4. **It runs `orrery node` like any other machine** (decision [0001](0001-one-runtime-many-machines.md)
   §1). Sessions, consent and the relay work exactly as on the user's PC.
5. **Users are isolated by instance.** Two accounts never share a VPS.

## Consequences

- The provisioner creates a VPS, installs `orrery`, and enrols it. No scheduler across hosts.
- The Machines screen shows the user's computers and their instances together, each instance with its
  monthly price.
- Rules out, for now: shared hosts, per-plan agent limits, bring-your-own cloud accounts, a hosted
  model service.

## Open questions

- Instance sizes offered, and their prices.
- Powering an idle instance down and back up without losing anything (later).
