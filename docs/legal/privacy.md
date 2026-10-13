> **DRAFT — not confirmed by the owner.** Plain-language draft written 2026-10-13, not legal advice
> and not reviewed by a lawyer. Assumption: the operator is based in the EU (GDPR applies), bills in
> EUR and hosts on Hetzner. Every `[OWNER: …]` is a value the repo does not settle.

# Orrery Cloud — Privacy notice

**Controller:** `[OWNER: legal entity, address]`. **Privacy contact:** `[OWNER: email]`.
`[OWNER: DPO, if one is required]`. **Effective:** `[OWNER: date]`.

## 1 · Where your data lives

The design keeps your work off our servers (`docs/architecture.md` "Where things live"):

| Data | Lives on | Never on |
|---|---|---|
| Your code and session history | Your machines and your cloud instances | Our relay, our control plane |
| Model provider keys entered in the web app | Our control plane, **encrypted** per account; delivered only to your own machines | The relay |
| Provider keys typed on a machine | That machine only | Relay, control plane |
| Account, machine list, presence, instance list, billing lines | Our control plane | — |
| Live session frames (the stream you watch) | Passed through the relay over TLS | Disk: never written |

Stored secrets: each account has its own data key, wrapped with AES-GCM under a key derived from a
master key kept outside the database (`docs/security.md` §2.6, decision 0007).

## 2 · What we collect and why

| Data | Why | Legal basis |
|---|---|---|
| Email, GitHub user id and login (scopes `read:user user:email`) | Sign-in, account | Contract |
| Device and machine names, tokens, last use | Pairing, security, token expiry after 30 idle days | Contract; legitimate interest (security) |
| Instance name, size, region, status, SSH public keys | Run your instances | Contract |
| Stripe customer id, subscription ids, payment status | Billing (card details stay with Stripe) | Contract; legal obligation (accounting) |
| Per-session metrics: turns, tokens, cost, times, last error, CPU/memory | Show you your usage; diagnose problems | Contract |
| Session logs you ask a node for (shown in the web app) | Debugging, at your request | Contract |
| Push subscription endpoints | "Needs you" notifications | Consent (you turn them on) |
| Server logs: route templates, request ids, IP address | Security, rate limits, debugging | Legitimate interest |
| Display currency and settings | Your preferences | Contract |

Not stored on our servers: your prompts, model output, file contents and diffs. We do not sell data,
show ads, or train models on your data.

## 3 · Sub-processors

| Who | What for | Where |
|---|---|---|
| Hetzner Online GmbH | Our servers and your instances | Germany / Finland (EU) |
| Stripe | Payments and invoices | `[OWNER: Stripe entity and transfer basis]` |
| GitHub (Microsoft) | Sign-in with GitHub, if you choose it | US — `[OWNER: transfer basis, e.g. EU-US DPF]` |
| `[OWNER: SMTP provider]` | Sign-in emails | `[OWNER: location]` |
| Apple, Google, Mozilla push services | Delivering notifications; payloads are encrypted and carry only `{kind, machine_id, session_id}` — no prompt, file name or model output | `[OWNER: location]` |
| Your model provider (Anthropic, OpenAI, …) | Not ours: your agents call it with **your** keys under **your** contract | — |

## 4 · How long we keep it

| Data | Kept |
|---|---|
| Hibernated sessions on an instance | Removed after **14 days** without a message, notified 2 days before; never one with unpushed commits (decision 0009) |
| Control-plane database backups | Daily, **14 days** kept (`docs/operations.md` §5) |
| Device tokens | Expire 30 days after their last use |
| Invoices and billing records | `[OWNER: as tax law requires, e.g. 10 years]` |
| Server logs | `[OWNER: N days — no log retention is set in the repo yet]` |
| Everything else | While your account is open |

## 5 · Closing your account

Close your account in the web app: **Settings → Account → Close account**, typing your email to
confirm. It destroys your instances (the provider deletes the server and its disk), ends billing,
revokes your tokens, and deletes your account data and vaulted keys from the control plane at once.
Copies in backups age out within 14 days. Billing records are kept as the law requires. Code on
your own computers is untouched. If a server cannot be deleted at that moment, the app says which
one and we delete it by hand.

## 6 · Your rights

You may ask for access to, a copy of, correction or deletion of your data, restriction of or
objection to processing, and portability. Write to `[OWNER: email]`; we answer within one month.
You may complain to your data protection authority, or ours: `[OWNER: lead authority]`.

## 7 · Security

TLS everywhere; secrets encrypted at rest; instances never shared between accounts; sessions run in
separate containers on your instance. The relay can read frames in transit (no end-to-end encryption
yet, decision 0008). Open items are tracked in `docs/security.md`. We tell you of a breach affecting
your data as the law requires.

## 8 · Changes

We announce material changes by email before they apply.
