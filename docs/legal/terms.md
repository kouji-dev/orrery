> **DRAFT — not confirmed by the owner.** Plain-language draft written 2026-10-13, not legal advice
> and not reviewed by a lawyer. Assumption: the operator is based in the EU, bills in EUR and hosts
> on Hetzner (Germany/Finland). Every `[OWNER: …]` is a value the repo does not settle.

# Orrery Cloud — Terms of Service

**Operator:** `[OWNER: legal entity name, registered address, company number, VAT number]`
("we"). **Contact:** `[OWNER: support and legal email]`. **Effective:** `[OWNER: date]`.

## 1 · What the service is

Orrery Cloud lets you sign in, connect your own computers, and rent **cloud instances**: virtual
servers we create for you on a hosting provider, each running the `orrery node` that runs your
agents. The web app, the phone app and the relay let you watch and steer those agents. The
`orrery` CLI and the desktop app are separate software under their own licence
`[OWNER: licence of the CLI/ADE]`.

## 2 · Your account

- You sign in with GitHub or an emailed link. You must be at least `[OWNER: 18 or 16]` and able
  to enter a contract. One person per account; teams come later.
- You keep your sign-in, your device tokens and your SSH keys safe. Revoke a lost device from the
  Machines screen. Tokens you do not use for 30 days expire.
- The information you give us (email, billing details) must be accurate.

## 3 · Your instances and your agents

- **An instance is yours alone.** It is never shared with another account. You may reach it over
  SSH and install what you like on it.
- **The agent runs your code at your instruction.** It acts on the repositories, commands and
  permissions you give it, with the model provider and keys you choose. You are responsible for
  what it does on your behalf, for reviewing what it changes and pushes, and for the consent
  prompts you approve.
- **Your model provider keys are yours.** You pay the provider directly under its terms. Keys you
  enter in the web app are stored encrypted and delivered only to your own machines (see the
  [Privacy notice](privacy.md)). Model usage is not included in our price.
- Default limits per session (memory, time, cost per run) are settings you may change, not a
  promise of capacity.
- Idle sessions hibernate after 15 minutes and are removed after 14 days without a message
  (never one with unpushed commits). Push your work: an instance is not a backup.

## 4 · Acceptable use

You may not use the service, an instance, or an agent to:

- break the law, or store or distribute illegal content (including child sexual abuse material,
  content infringing others' rights, or malware meant for use against others);
- attack, scan, or gain unauthorised access to systems you do not own or have permission to test;
- send spam, run phishing, or flood any network or service (including ours and the relay);
- mine cryptocurrency, run open proxies, or resell instances as a hosting service
  `[OWNER: confirm each]`;
- break the hosting provider's acceptable use policy (Hetzner's applies to every instance);
- get around limits, rate limits, billing, or another account's isolation.

We may suspend an instance or account that does this, or that the provider or a court requires us
to act on. We tell you why unless the law forbids it, and give you a chance to fix it when the risk
allows.

## 5 · Prices and payment

Each instance is billed monthly in EUR at the price shown when you create it — the provider's price
plus our fee ([pricing](../pricing.md)). There is no free tier. Invoices fall on the 1st of each
month; the first month is prorated. **Powering an instance off does not stop billing**; destroying
it does. Refunds: see the [Refund policy](refunds.md). We announce price changes `[OWNER: 30]` days
ahead; they apply from the next month. Prices `[OWNER: include / exclude]` VAT.

## 6 · Our part

- We run the service with care and fix what breaks, but we do not promise it is never down or
  free of errors. `[OWNER: any uptime commitment, or none]`.
- We back up the control plane daily. Instances, and your code on them, are **not** backed up by
  us.
- We may change or end features. If we end the cloud service, we give `[OWNER: 60]` days' notice
  so you can move your work, and stop billing.

## 7 · Your content

Your code, session history and configuration stay yours. You give us only the rights needed to run
the service for you (store, deliver, display to you). We do not use your code or sessions to train
models. Code and session history live on your machines and instances, not on our servers.

## 8 · Ending

- You may destroy instances at any time and close your account `[OWNER: how — no account-close
  action exists in the app yet]`. Closing destroys your instances and stops billing; what we delete
  and when is in the [Privacy notice](privacy.md).
- We may close an account for a serious or repeated breach of §4, or for unpaid invoices after
  `[OWNER: N]` days and a warning.

## 9 · Liability

- Nothing here limits liability that cannot be limited by law (for example for intent, gross
  negligence, or injury), or your rights as a consumer where they apply.
- Otherwise our total liability in any 12 months is capped at **the amount you paid us in those
  12 months** `[OWNER: confirm cap]`. We are not liable for lost profits, lost work you did not
  push, or what an agent did with permissions you granted.
- You are responsible for claims arising from your content or your breach of §4.

## 10 · Changes and law

We may update these terms; material changes are announced by email `[OWNER: 30]` days ahead.
These terms are governed by the law of `[OWNER: country]`; the courts of `[OWNER: city]` have
jurisdiction, without removing a consumer's right to sue at home.
