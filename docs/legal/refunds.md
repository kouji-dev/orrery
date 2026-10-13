> **DRAFT — not confirmed by the owner.** Plain-language draft written 2026-10-13, not legal advice.
> Assumption: EU-based operator billing in EUR. Every `[OWNER: …]` is a value the repo does not
> settle. It describes what the billing code does today (`docs/pricing.md` §4).

# Orrery Cloud — Refund policy

## The short version

- You pay **monthly, per instance**, in EUR, at the start of each month (the 1st, UTC).
- **Destroying an instance stops billing.** The unused days of that month are credited.
- **Powering an instance off does not stop billing** — the provider still charges for a stopped
  server, so we do too. Destroy it to stop paying.
- There is no free tier and no trial `[OWNER: confirm]`.

## When you create an instance

The first charge covers the rest of the current month, prorated to the day; from the 1st you pay
the full monthly price. If the instance fails to start, we delete it and stop billing; the unused
time is credited `[OWNER: confirm a full credit — the code cancels with proration]`.

## When you destroy an instance

Billing ends the moment you destroy it. A final invoice credits the unused part of the month. That
credit stays on your account and is used against your next invoices; it is **not** sent back to
your card automatically. If you have no other instances and want it paid out, write to
`[OWNER: support email]` `[OWNER: pay out on request, or never]`.

## When you power an instance off

Nothing changes on your bill. The instance and its disk still exist and still cost money.

## When a payment fails

Your account is marked past due and Stripe retries the payment `[OWNER: retry schedule]`. After
`[OWNER: N]` days unpaid we may power off, then destroy, your instances after a warning
`[OWNER: confirm; not built]`. Destroyed instances cannot be recovered — push your work.

## Model provider costs

Tokens go to your own model provider on your own keys. We do not bill them and cannot refund them.

## Your legal rights

EU consumers have a 14-day right of withdrawal for online services. By creating an instance you ask
us to start at once, and you pay for the days used if you withdraw `[OWNER: confirm wording with
counsel; the checkout must collect this request]`. Nothing here limits rights the law gives you.

## Exceptions

We refund in full a month in which the service was unavailable for `[OWNER: N hours, or none]`, or
when we charged you in error. Write to `[OWNER: support email]` within `[OWNER: 30]` days of the
invoice.
