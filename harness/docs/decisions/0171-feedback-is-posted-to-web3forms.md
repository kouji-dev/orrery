# 0171 · Feedback is posted to Web3Forms, with an access key in config

**Status.** accepted · 2026-12-07, amended by [0174](0174-feedback-goes-by-the-mail-app.md) (no key is shipped:
the mail app is the way) (the user, asked in session how Send feedback should send after FormSubmit
answered 521: "Web3Forms")
**Date.** 2026-12-07
**Amends.** decision [0170](0170-feedback-goes-through-a-form-to-mail-service.md) §3 and §4 (the service, its
endpoint and its switches). The footer entry, the dialog, what is sent about the person and `url = ""` stand.

## Context

- 0170 posted the form to FormSubmit. Tried against the real service, it answered 521 (its server down), so no
  message was ever delivered.
- Web3Forms takes the same kind of post but names the receiver by an access key made for an address, not by the
  address in the URL.

## Decision

1. **The default endpoint is Web3Forms** (`[feedback] url`, unset: `https://api.web3forms.com/submit`).
2. **`[feedback] key` is the access key.** It is posted as `access_key`. The Orrery team's key is the shipped default
   once it exists; until then there is none.
3. **No key for the default endpoint means sending is off:** Send feedback opens the mail app, as with `url = ""`.
4. **Another endpoint needs no key:** a `url` of one's own gets the same fields, and `access_key` only when a key is
   set.
5. **The form:** `access_key`, `subject`, `from_name`, the kind, the message, the version, the system's name, and
   with an email: `email` and `replyto`. FormSubmit's switches are gone. Nothing else is sent, as in 0170 §4.
6. **The key is never shown:** not in a refusal, not in the log, not in what the dialog is told.

## Consequences

- Until the maintainer makes the key and it is set, nothing is posted: the dialog's Send opens the mail app.
- A third party still carries the text: Web3Forms receives and mails it; its terms, limits and uptime apply.
- Web3Forms' documentation says use from a server needs its paid plan. A desktop app is not a browser: its free
  plan may refuse the post. Then Send says the service refused this app and offers Copy and the mail app.
- The key is readable in `config-ade.toml`, and in the binary and the docs once it is the default: anyone can post
  to the team's inbox with it. Web3Forms' own rate limit is the only brake.
- The first real send, with the real key, is the proof; tests post to a local stand-in only.

## Open questions

- Whether the free plan takes a desktop app's post: answered by the first send with the real key.
- Our own endpoint later, so no third party carries the text (0170's, still open).
