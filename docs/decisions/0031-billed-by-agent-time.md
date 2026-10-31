# 0031 · Cloud is billed by agent time, by the minute, on top of a small plan

**Status.** accepted, settled with the user on 2026-10-31; the prices in §3 are proposed defaults, to be
confirmed in `docs/pricing.md`
**Date.** 2026-10-31
**Amends.** [0005](0005-instances-and-pricing.md) §2 (each instance priced monthly; no free tier);
[0015](0015-a-pooled-cluster-later.md) open question "pricing for the pooled tier";
[`docs/pricing.md`](../pricing.md) (still a draft). [0003](0003-products-hosting-plans.md) §4 stands:
plans limit counts, never features.

## Context

- With the pooled tier as the default (decision 0030), a running session costs us about
  $0.035–0.17 an hour (2 vCPU / 4 GB, depending on where it runs), and nothing while stopped but its
  workspace's disk.
- Comparable products charge a small subscription plus usage: Devin, $20 a month with compute units;
  GitHub Codespaces, $0.18 an hour for 2 cores and $0.07 per GB-month of storage.
- People bring their own model keys (decision 0007): tokens are never on our invoice.
- The owner wants a fair bill: only the minutes an agent runs.

## Decision

1. **The meter is agent time.** A session is billed from the moment its sandbox starts to the moment it
   stops or hibernates, rounded up to the minute. Waiting for a person's answer is billed only while the
   sandbox is kept running; a hibernated session costs nothing but storage.
2. **The size of the sandbox sets the rate.** The default is 2 vCPU / 4 GB; a larger one costs more per
   minute. "Agents at once" is a capacity of the plan, never a price.
3. **Plans** (proposed, EUR, VAT excluded):

   | Plan | Price | Includes |
   |---|---|---|
   | Free | €0 | Own machines through the relay (up to 2), the web app and the phone; no Cloud agent time |
   | Pro | [€9 / month] | Unlimited own machines, [20] hours of Cloud agent time, [10 GB] of workspace storage |
   | Beyond the plan | [€0.10] per hour of 2 vCPU / 4 GB, billed per minute; [€0.10] per GB-month of storage | Billed monthly in arrears |
   | Teams | later | Seats, SSO, policies, shared machines |

4. **Every agent run is metered the same way:** interactive sessions, workflows, scheduled tasks. The
   invoice tags each line with its kind.
5. **A dedicated machine** (decision 0030 §4) is priced monthly: the provider's price plus our fee, as in
   `cloud/sizes.toml`. Its own sessions are not metered.
6. **Budgets are on by default:** every account has a monthly cap on agent time it can raise; Cloud
   warns at 80 % and stops new runs at 100 % (plan 17).
7. **A person's own computers are free.** Pairing and using one's own machines through the relay is
   never billed.

## Consequences

- Plan 17 replaces one Stripe subscription per instance with a plan subscription plus a usage meter
  (Stripe usage-based billing), included hours deducted first.
- `docs/pricing.md` is rewritten around agent time; its per-instance table moves under "Dedicated
  machine".
- The Machines and Settings screens show agent time used this month, the budget and the rate.

## Open questions

- Confirm the prices in §3 and whether VAT is handled by Stripe Tax or a merchant of record.
- Carry unused included hours over to the next month, or not?
- Rate for a larger sandbox (4 vCPU / 8 GB): double, or less?
