# 0133 · Orrery's own providers install when they are picked or added

**Status.** accepted · 2026-11-13 (the user, in session: asked for every item of the 2026-11-12 audit to be fixed and
its decision written; these are items 71 and 72)
**Date.** 2026-11-13
**Amends.** decision [0103](0103-the-defaults-install-on-first-run.md) §3 ("Other providers stay one `orrery
install` away").

## Context

Decision 0103 installs `openai-compat` alone and leaves every other provider to `orrery install`. Measured on harness
0.4.0 ([the audit](../audits/2026-11-12/dx.md), items 71 and 72):

- the quickstart's two commands, `orrery providers add ollama …` and `orrery providers add gemini …`, exited 2 with
  "this build has no `ollama` provider";
- the first run's `/providers` offered one choice, `openai-compat · not set up`, and asked for an endpoint URL.

A person with a hosted key or a local Ollama had no path on screen.

## Decision

1. **0103 §3 stands for what is installed:** `openai-compat` is the only provider installed by default.
2. **`orrery providers add <kind>` installs `<kind>` when it is one of Orrery's own providers and is not installed**,
   by the flow `orrery install <id>` uses (fetch, verify, consent), says so in one line, then carries on.
3. **`/providers` lists Orrery's own providers that are not installed**, each marked `not installed`. Picking one asks
   to install it, installs it, attaches it without a restart, and continues its setup.
4. **Which providers are Orrery's own comes from the extension list**, not from a second list in the code.
5. **Without a terminal nothing is asked:** an own provider installs with what it declares granted, as the first run
   does; `claude-code` is refused with the command to run.
6. A kind that is neither installed nor Orrery's own fails as before, and the error lists every own kind.

## Consequences

- The quickstart is true as written.
- The first `providers add` of a kind needs the network once; offline it fails with the command to retry.
- With no cached list and no network, a kind is not known to be Orrery's own, and the error lists what is installed.
- Drawbacks: `/providers` may wait for the list on a slow network; a stale cached list hides a provider added since.

## Open questions

- Whether a third party's provider from the list is offered the same way.
