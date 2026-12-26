> **DRAFT — not confirmed by the owner.** Written 2026-10-13 from the code and the decisions so the
> owner can confirm or edit it. Every `[OWNER: …]` is a value the repo does not settle.

# Orrery Cloud pricing

> **Superseded in part:** Cloud is now billed by agent time ([decision 0031](decisions/0031-billed-by-agent-time.md)); the per-instance table below applies to dedicated machines ([0030](decisions/0030-pooled-tier-by-default-dedicated-machines-paid.md) §4). Rewrite tracked in [plan 17](plans/17-metering-and-guards.md).

The model is [decision 0005](decisions/0005-instances-and-pricing.md) §2: **each cloud instance is
priced monthly — the provider's price plus our fee.** Nothing else is billed today.

## 1 · Sizes and prices

Taken from the code, not invented: `cloud/server/src/sizes.rs` `builtin()` and the identical
`cloud/sizes.toml` (a test keeps them equal). The price the person pays is
`total_cents = provider_cents + fee_cents` (`sizes.rs` `validate`). The provider column is
Hetzner CX Gen3, Germany/Finland, 15 June 2026 prices with a primary IPv4 (+€0.50), VAT excluded,
verified 2026-10-13. Regions offered: `fsn1`, `nbg1`, `hel1` (`provider.rs` `REGIONS`).

| Size | Server type | vCPU | RAM | Disk | Hetzner €/mo | Our fee €/mo | **Price €/mo** | Agents at once | Memory / agent |
|---|---|---|---|---|---|---|---|---|---|
| Small | `cx23` | 2 | 4 GB | 40 GB | 5.99 | 4.00 | **9.99** | 2 | 1.25 GiB |
| Medium | `cx33` | 4 | 8 GB | 80 GB | 8.99 | 6.00 | **14.99** | 3 | 2 GiB |
| Large | `cx43` | 8 | 16 GB | 160 GB | 16.49 | 9.00 | **25.49** | 5 | 2.5 GiB |

- **The fee is a flat amount per size**, not a percentage: €4 / €6 / €9 (67 % / 67 % / 55 % over
  the provider's price at today's numbers). A provider price change moves our price by the same
  amount unless `fee_cents` is edited too.
- **"Agents at once"** is `node.max_sessions` ([decision 0009](decisions/0009-session-limits.md)
  §2). It is a default, not a cap we sell: the person may set it to 1 for one larger session, and
  hibernated sessions do not count. Per running slot: €5.00 / €5.00 / €5.10.
- **Prices are configuration**, not a release: `CLOUD_SIZES` points at a file in the
  `cloud/sizes.toml` format. An instance stores the provider price and fee it was created at.
- **Stale numbers elsewhere:** `docs/limits.md` §1 and §2 "Cost" still show the old `cx22/32/42`
  prices (8.35 / 14.09 / 25.19). The code above is current; those tables need the same update.

## 2 · What is included

| Included | Notes |
|---|---|
| The instance (a VPS that is the user's alone) | decision 0005 §1, §5: never shared between accounts |
| As many instances as the person wants | each is its own monthly line |
| Agents (sessions) on it, up to its memory | decision 0009; no per-agent price |
| Relay, web app, phone app, pairing own computers | own computers are not billed |
| Model tokens | **not included**: the person's own provider keys (decision 0007); default guard `[budget] maxUsd = 10` per run |
| Team members | later (decision 0005 §2) `[OWNER: priced per seat, or included?]` |

**No free tier** (decision 0005 §2). A card is required before the first instance when Stripe is
the billing provider (`routes/instances.rs`: `card_required`).

## 3 · Currency

Billed and stored in **EUR cents** (readiness log entry 2; `currency.rs` `BILLING = "EUR"`). A
person may choose a display currency — USD, GBP, CHF, CAD, JPY — at a fixed, hand-reviewed rate
(`currency.rs` `RATES`, e.g. 1 EUR = 1.08 USD), always marked approximate. The invoice is in EUR.

## 4 · When money moves

From `cloud/server/src/routes/billing.rs`, `routes/instances.rs` and `cloud/server/src/stripe.rs`.

| Event | What the code does | What the person sees on the invoice |
|---|---|---|
| Create an instance | One Stripe subscription per instance, created **before** the server (`start_billing`: "no server is created without its line item"), `billing_cycle_anchor` = 1st of next month 00:00 UTC, `proration_behavior = create_prorations`, `payment_behavior = error_if_incomplete` | A prorated charge for the rest of the current month, then the full price on the 1st (Stripe's behaviour for a future anchor; not yet seen on a live account) |
| Each month | Invoices fall on the **1st of the month (UTC)**; the subscription bills monthly in advance | The full monthly price per instance |
| Provisioning fails | The server is deleted and billing stopped before the person sees `failed` (`fail`) | The same cancellation as destroy (`end_billing` → `end_item`): the prorated charge is credited back to the Stripe balance |
| **Power off** | Server stopped; **billing continues** (readiness log entry 3: Hetzner bills stopped servers). The UI says so | Unchanged |
| **Destroy** | Server deleted; the subscription is cancelled with `prorate=true&invoice_now=true` (`end_item`) | A final invoice that credits the unused part of the month. A net credit stays on the Stripe customer balance for later invoices; it is **not** refunded to the card automatically |
| Payment fails | Stripe webhook `invoice.payment_failed` marks the account `past_due`: no new instance, a mail at once, power-off 7 days after that mail. `invoice.paid` clears it and powers on what we powered off (`unpaid.rs`) | Stripe's own retries and emails `[OWNER: dunning settings]` |
| Cancelled in Stripe's dashboard | `customer.subscription.deleted` ends the billing line; the instance gets the same mail and the same 7 days, then stays off: it cannot be subscribed again | — |
| Still unpaid 30 days after power-off | Nothing, unless `CLOUD_PAST_DUE_DESTROY=1`: then a mail at least 7 days before, and the instance is destroyed | As for Destroy |

The periods are `CLOUD_PAST_DUE_OFF_DAYS` and `CLOUD_PAST_DUE_DESTROY_DAYS`; how it runs and its limits:
[`cloud/README.md`](../cloud/README.md#unpaid-machines).

Not built: a refund flow, tax.

## 5 · Questions only the owner can answer

1. Confirm the three sizes and the fees (€4 / €6 / €9) — or set a margin rule (e.g. a percentage).
2. Are prices shown **excluding or including VAT**? Will Stripe Tax (or another tool) handle EU VAT
   / reverse charge for businesses? Nothing in the code computes tax today.
3. Destroy credits unused days to the Stripe balance: keep that, refund to the card, or no proration?
4. A `past_due` account: confirm 7 days to power-off and 30 more to deletion, and whether we delete at all
   (off until you say so; a stopped server still costs us its full price).
5. Keep billing through power-off (entry 3), or absorb the stopped-server cost?
6. Team members: price per seat, included, or a separate plan?
7. Display currency: keep fixed rates, or charge in the person's currency with Stripe prices per
   currency?
8. A trial, credit or refund window despite "no free tier"?
9. The legal entity, address and VAT number that appear on the invoice.
