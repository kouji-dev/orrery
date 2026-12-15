# 0182 · The desktop app sends its own errors every 30 minutes, through the feedback service

**Status.** accepted · 2026-12-15 (the user, in session: "when having an error somewhere we batch those errors like
each 30min we send the batched errors from memory into …" (the maintainer's address); "this is only for now
automatically")
**Date.** 2026-12-15
**Amends.** decision [0174](0174-feedback-goes-by-the-mail-app.md), its consequence "Nothing about feedback leaves
the computer through Orrery": with a `[feedback] key`, error reports do. The key is shipped by [0183](0183-the-feedback-key-is-shipped.md).

## Context

- A failure on someone's computer reaches the maintainer only when the person sends the log file. Two Mac bugs this
  month were found that way, days late.
- Orrery has no server that sends mail. The feedback dialog already posts a JSON form to a form-to-mail service
  (`[feedback] url` and `key`, decisions 0170 and 0171), which mails it to the address the key was made for.
- The desktop's log (`logs/desktop.log`) already holds what went wrong, never terminal text, keys or file contents,
  with tokens masked.

## Decision

1. **One pipeline: the desktop's log** (`orrery_app::log`, `logs/desktop.log`). Everything already ends there: the
   host's own lines, the `log` crate of every library, panics, and the scripts of the window and of every
   extension's view (`console.warn`, `console.error` and an uncaught exception arrive as area `js`).
2. **What is reported:** every ERROR line (a panic, a library's, a script's uncaught one) and every WARN of Orrery's
   own. A library's WARN stays in the log only: they repeat at every start. INFO and TRACE never.
3. **Reported lines wait in a file,** `logs/desktop.report`, as `area: message` on one line, masked as the log
   masks. What a quit or a crash left goes a minute after the next start. The file stops growing at 256 KB.
4. **A report goes after 30 minutes, or sooner once 16 KB wait** (never sooner than 10 minutes after the one before),
   looked at once a minute. One post to the feedback service (`[feedback] url`, `key`) with Orrery's version and
   the system's name: the same line once with its count, 100 different lines and 32 KB at most, the rest counted.
   Nothing waits: nothing is posted.
5. **Sent, the file is emptied. Not sent, it stays** and goes with the next report.
6. **`[feedback] errors = false` turns it off** (Settings › About › Send error reports; writing the key does the
   same). Unset is on. It is read at each report.
7. **No service, no report:** while `[feedback]` names no service to post to (`url = ""` or `key = ""`), what waits
   is dropped when a report is due.
8. **Automatic, for now:** no question is asked before a report goes. Asking first, or an endpoint of Orrery's own,
   is a later decision.

## Consequences

- With a key set, text leaves the computer with no press: log lines can name folders, files' paths, branches and
  extensions. Never terminal text, keys, file contents or prompts; no email, no name, no machine's name.
- A key shipped as the default would send every person's errors with no question: that needs the consent decision
  of §8 first.
- **The service's plan is the ceiling.** Web3Forms' free plan takes 250 posts a month for the whole key: one app
  that fails all day can post 48 a day. Past it posts are refused and wait. It took a 48 KB message when tried
  (2026-12-15); it names no size limit. It blocks an address that posts too often (429) for an hour.
- A script's line says `js`, not which view wrote it: Native Shell gives every engine the same target.
- A failure a script catches and drops is in no log: 22 such catches in the window's code today.
- The node (`orrery node`) and the harness write `orrery.log`, a process of their own: not reported, except what
  the app itself says about them (area `node`).
- A line written while a report is being sent can miss it (it is in the log file).
- Cost: one thread that wakes each minute, one small file, one request when something went wrong.
- Only the desktop app (`orrery-desktop`): `orrery`, `orrery --ade` and the node send nothing.

## Open questions

- Asking the person first, and what the default is then.
- A view's name on its script's lines, and a `log` call in the SDK for views.
- The node's and the harness's errors.
