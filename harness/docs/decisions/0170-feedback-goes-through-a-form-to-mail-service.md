# 0170 · Feedback goes through a form-to-mail service, from the footer

**Status.** accepted · 2026-12-06, amended by [0171](0171-feedback-is-posted-to-web3forms.md) (the service is
Web3Forms, with an access key) (the user, in session: "it should be triggered from the footer"; "for now it
should send an email to: …" (the maintainer's address, in config); on the route: "use second one, form-to-mail";
on the board `design/desktop/desktop.dc.html#feedback`: "perfect")
**Date.** 2026-12-06

## Context

- The old ADE had a feedback popup in its footer whose button opened the mail app. The desktop app had only
  Send feedback… in Commands and Settings › About, which opened the mail app too: nothing is sent when the person
  has no mail app set up.
- Orrery has no server of its own that can send mail. A form-to-mail service takes a JSON post and mails it on,
  with no account; the first message to an address asks that address to confirm once.

## Decision

1. **Send feedback sits in the desktop's footer** (the send arrow, then its words; the arrow alone in a narrow
   window). Commands and Settings › About open the same dialog.
2. **The dialog** (board `#feedback`): a kind (Bug report, Feature request, Other; one required), the message (plain
   text, 5,000 characters at most), an optional email for an answer, and one line that says what goes with it.
   Ctrl+Enter sends, Esc cancels. Sent closes it and the footer says so; failed and offline keep the text and offer
   Try again, Copy the message and Open your mail app instead.
3. **The host sends, never the view:** `orrery.feedback` posts JSON to `[feedback] url` of `config-ade.toml`
   (FormSubmit's endpoint for the maintainer's address by default) and answers sent, or why and what to do.
4. **What is sent:** the kind, the message, the email when given (as the reply-to), Orrery's version and the
   system's name, and the service's own switches (subject, layout, no captcha). Nothing else: no path, no session or
   folder name, no machine name, no log.
5. **`[feedback] url = ""` turns sending off:** the footer, Commands and Settings open the mail app, as before.
6. **The draft lives for the run:** closing the dialog keeps it; sending clears it; a restart loses it.

## Consequences

- A third party carries the text: FormSubmit receives and mails it; its terms and uptime apply.
- The first message to the address needs one activation: until the maintainer confirms the mail FormSubmit sends,
  messages are held, not delivered.
- The address, or the alias FormSubmit gives after activation, is readable in the shipped default (the binary and
  the docs).
- No delivery guarantee: "sent" means the service took it; spam filtering and the mail on its way can still lose it.
- A send cancelled in the dialog may still arrive: the request runs to its end.
- One more outgoing request, only when the person presses Send; nothing at start.

## Open questions

- Our own endpoint later, so no third party carries the text.
- Whether FormSubmit accepts posts with no browser `Origin`/`Referer` (a desktop app sends none): not yet tried
  against the real service.
- Attachments (a screenshot, a log), asked for each time: none for now.
