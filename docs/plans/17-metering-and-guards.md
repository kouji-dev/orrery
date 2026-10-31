# 17 · Agent-time metering and the guards

Decisions [0030](../decisions/0030-pooled-tier-by-default-dedicated-machines-paid.md) §5 and
[0031](../decisions/0031-billed-by-agent-time.md), settled with the owner on 2026-10-31.

## Target

- Every Cloud agent run (a session, a workflow, a scheduled task) is metered by the minute and billed
  through the account's plan: included hours first, then usage.
- Every account has a budget; Cloud warns at 80 % and stops new runs at 100 %.
- A session reaches only the outbound hosts it is allowed; every run is in the audit log; abuse is
  caught; the images are scanned.

## Today

- Billing is one Stripe subscription per instance (`cloud/server/src/stripe.rs`,
  `routes/billing.rs`, `routes/instances.rs`).
- The k8s runner starts and stops one pod per session (`orrery_runner::SessionRunner`,
  `k8s::K8sRunner`); a NetworkPolicy per session applies `session.network`
  (`deploy/helm/orrery/values.yaml`).
- Events stream to clients over SSE (`cloud/server/src/events.rs`); there is no usage table, no budget
  and no audit log of runs.

## New

- A usage record per run: account, session, kind (`session`, `workflow`, `scheduled`), sandbox size,
  start, stop, minutes.
- A plan per account and a usage meter in Stripe.
- An audit log, a budget per account, an outbound allowlist, an abuse check.

## Work

### Meter (decision 0031)
- [ ] The runner reports sandbox start and stop to Cloud; Cloud writes one usage record per run,
      idempotent on the session id (a lost stop is closed by the reconcile loop).
- [ ] Plans in the store (Free, Pro) with included hours and storage; `docs/pricing.md` rewritten
      around agent time.
- [ ] Stripe: one subscription per account (the plan) plus a usage meter reported hourly; included
      hours deducted before reporting; the per-instance subscription kept for dedicated machines only.
- [ ] Workspace storage metered by GB-month from the volumes and bundles.
- [ ] Settings shows this month's agent time, storage, budget and rate; mockups first (Cloud web and
      phone).

### Budgets
- [ ] A monthly cap per account, set by default, raisable in Settings (a config key, harness decision
      0003).
- [ ] At 80 %: a push and an email. At 100 %: new runs refused with the fix ("raise your budget in
      Settings"); running sessions finish their turn and hibernate.
- [ ] A per-workflow time limit and budget.

### Outbound allowlist
- [ ] A default allowlist per session: package registries, git hosts, the configured model providers;
      everything else refused.
- [ ] Per-account and per-repo additions (`.orrery/environment.toml`), shown in the session's details.
- [ ] Refused connections logged with the host, so the fix is one line.

### Audit log
- [ ] One append-only record per event: run started/stopped, by whom, where (pool or dedicated), the
      secret names delivered (never values), outbound hosts reached, budget changes, sign-ins.
- [ ] Shown per account in Settings; exportable as JSON Lines; kept [12] months.

### Abuse
- [ ] A session at full CPU for [30] minutes with no model call is paused and the account flagged;
      the person sees why and how to resume.
- [ ] Sign-up limits: a card before the first Cloud run beyond the free plan; rate limits stay
      (`CLOUD_RATE_LIMIT`).

### Images and dedicated pools
- [ ] The universal image and the Cloud image scanned in CI (critical findings fail the build) and
      rebuilt monthly.
- [ ] Dedicated node pool (Teams, later): servers reserved for one account by taints and tolerations.

## Depends on

[13 · Pooled cluster](13-pooled-cluster.md), [03 · Orrery Cloud](03-cloud.md).

## Done when

- A fixture session in the pool produces one usage record with the right minutes; the Stripe test
  meter shows the same total; included hours are used first.
- An account at 100 % of its budget cannot start a run, and the message says how to raise it.
- A session's `curl` to a host outside its allowlist fails and appears in the audit log.
- A pod pinned at full CPU without model calls is paused and flagged.
- All of it on the fixture provider, against Stripe test mode.
