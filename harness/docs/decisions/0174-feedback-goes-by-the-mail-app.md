# 0174 · Feedback goes by the mail app; Orrery ships no sending service

**Status.** accepted · 2026-12-07, amended by [0182](0182-the-desktop-sends-its-errors-every-30-minutes.md) (with a key set, error reports are posted) and by [0183](0183-the-feedback-key-is-shipped.md) (the key is shipped) (the user, asked in session what Send feedback should do while there is no
Web3Forms access key: "Mail app only")
**Date.** 2026-12-07
**Amends.** decision [0171](0171-feedback-is-posted-to-web3forms.md) §2 (no key of the Orrery team's becomes the
default) and decision [0170](0170-feedback-goes-through-a-form-to-mail-service.md) §1 to §3 as the shipped behaviour
(the footer's entry stays; what it opens is the mail app).

## Context

- 0170 sent feedback through FormSubmit, which answered 521. 0171 moved it to Web3Forms, which needs an access key
  made by the maintainer, and whose documentation keeps use outside a web page for its paid plan.
- Without a key the app already opened the mail app: 0171 §3.

## Decision

1. **Send feedback opens the person's mail app** on a message to the Orrery team with the version line filled in,
   from the footer, Commands and Settings › About. This is the shipped behaviour, not a fallback.
2. **Orrery ships no key and no service.** `Feedback::DEFAULT_KEY` stays empty.
3. **The dialog and the post stay for someone's own service:** with `[feedback] key` (Web3Forms) or a `[feedback]
   url` of one's own, Send feedback opens the dialog and the host posts, as 0170 and 0171 say.

## Consequences

- Nothing about feedback leaves the computer through Orrery: the person's own mail does the sending.
- A person with no mail app set up gets nothing: the system decides what a mail link does, and Orrery cannot tell.
- The dialog, its states and `orrery.feedback` are kept and tested, and unused by default.
- The maintainer's address is in the mail link, as before 0170.

## Open questions

- Our own endpoint later (0170's, still open): it would make the dialog the default again, by a new decision.
