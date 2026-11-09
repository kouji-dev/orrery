> **DRAFT — not confirmed by the owner.** Plain-language draft written 2026-10-13, not legal advice
> and not reviewed by a lawyer. Assumption: the operator is based in the EU (GDPR applies), bills in
> EUR and hosts on Hetzner. Every `[OWNER: …]` is a value the repo does not settle.

# Orrery Cloud — Privacy notice

**Controller:** `[OWNER: legal entity, address]`. **Privacy contact:** `[OWNER: email]`.
`[OWNER: DPO, if one is required]`. **Effective:** `[OWNER: date]`.

## 1 · Where your data lives

The design keeps your code off our servers (`docs/architecture.md` "Where things live"). Session
history is the exception once a machine joins Orrery Cloud (decision 0013): it is then kept on our
control plane too, so you can read and continue a session while that machine is off.

| Data | Lives on | Never on |
|---|---|---|
| Your code | Your machines and your cloud instances | Our relay, our control plane |
| Session history (prompts, model output, tool calls and results) of a machine **not** joined to Cloud | That machine only | Our relay, our control plane |
| Session history of a machine joined to Cloud | That machine, and our control plane, **encrypted at rest** with a key per account | The relay |
| Model provider keys entered in the web app | Our control plane, **encrypted** per account; delivered only to your own machines | The relay |
| Provider keys typed on a machine | That machine only | Relay, control plane |
| Account, machine list, presence, instance list, billing lines | Our control plane | — |
| Live session frames (the stream you watch) | Passed through the relay over TLS | Disk: never written |

Stored secrets: each account has its own data key, wrapped with AES-GCM under a key derived from a
master key kept outside the database (`docs/security.md` §2.6, decision 0007).

Session history kept in Cloud is encrypted with a second, separate key per account, wrapped the
same way. This is **server-side encryption**: our control plane holds the keys and can decrypt your
sessions, which is what lets the web app and your phone show them. It is not end-to-end encryption.
Titles and session metadata (ids, machine, times) are stored unencrypted so they can be listed.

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

Not stored on our servers: your prompts, model output, file contents and diffs, **unless** a machine
is joined to Cloud, whose session history (which contains them) is kept encrypted as §1 says. We do not sell data,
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
| Session history kept in Cloud | Until you delete the session or close the account, or past the number of days you set (`[cloud.retention] days`) since it was last used |
| Control-plane database backups | Daily, **14 days** kept (`docs/operations.md` §5) |
| Device tokens | Expire 30 days after their last use |
| Invoices and billing records | `[OWNER: as tax law requires, e.g. 10 years]` |
| Server logs | `[OWNER: N days — no log retention is set in the repo yet]` |
| Everything else | While your account is open |

## 5 · Closing your account

Close your account in the web app: **Settings → Account → Close account**, typing your email to
confirm. It destroys your instances (the provider deletes the server and its disk), ends billing,
revokes your tokens, and deletes your account data, your kept sessions, your vaulted keys and your
session key from the control plane at once. Deleting one session in the app deletes its history the
same way. If an instance or a subscription cannot be removed at that moment, your account and its data stay:
the dialog says what is left, and closing again finishes it.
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
