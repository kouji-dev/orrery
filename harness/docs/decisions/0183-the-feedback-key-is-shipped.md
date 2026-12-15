# 0183 · The feedback key is shipped in the app

**Status.** accepted · 2026-12-15 (the user, asked in session whether the key lives in the bundled code or in each
person's config: "it should be part of the code... inside the bundled code"; asked first whether reports should
wait for the person to turn them on: "no")
**Date.** 2026-12-15
**Amends.** decision [0174](0174-feedback-goes-by-the-mail-app.md) (a key of the Orrery team's is the default again,
as [0171](0171-feedback-is-posted-to-web3forms.md) §2 had it) and decision
[0182](0182-the-desktop-sends-its-errors-every-30-minutes.md) §7 and §8 (reports go from every install).

## Context

- 0174 shipped no key because none existed and the free plan might refuse a desktop app's post. The key now exists,
  and Web3Forms took the app's posts when tried (2026-12-15), 48 KB included.
- With no default key, error reports (0182) reach the maintainer from no one but the maintainer.

## Decision

1. **`Feedback::DEFAULT_KEY` is the Orrery team's Web3Forms access key,** compiled into the app. `[feedback] key`
   overrides it.
2. **Send feedback sends from its dialog by default** (0170's dialog); the mail app is the way out it offers.
3. **Error reports (0182) are on by default,** with no question asked.
4. **Off:** `[feedback] errors = false` for reports only; `url = ""` or `key = ""` for feedback and reports both
   (Send feedback then opens the mail app).

## Consequences

- Every install sends its errors to the team without asking: log lines can name folders, files and branches. The
  docs and Settings › About say so, with the switch. A question at first launch is still an open decision.
- The key is readable in the binary, the repository and the docs: anyone can post to the team's inbox with it.
  Web3Forms' own limits are the only brake.
- **250 posts a month on the free plan, for every install together:** one app failing all day can post 48 a day.
  Past it posts are refused; reports wait on each computer (256 KB at most) and feedback offers the mail app. A cap
  per install, or the paid plan, is needed as installs grow.
- A third party carries the text: its terms and uptime apply.
- Changing the key needs a release; older apps keep posting to the old one.

## Open questions

- Asking the person first.
- A cap of reports per install a day.
