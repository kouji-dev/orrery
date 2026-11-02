# 0103 · The defaults install on first run, without asking

**Status.** accepted · 2026-11-02 (the user, in session); §1, §2 and §5 amended by
[0105](0105-the-first-run-installs-the-tools.md) (the tools are a default; `session-sqlite` stays linked).
**Date.** 2026-11-02
**Amends.** decision [0099](0099-everything-that-runs-is-an-extension.md) §2 (a new install asks
before installing the defaults; the person picks a provider).

## Context

- 0099 §2 makes a session store, a provider and a client required roles, and has a new install ask
  in plain text before installing `session-sqlite`, `ratatui` and a provider the person picks.
- In practice a bare `orrery` on a fresh machine does not open: nothing is installed, and the first
  thing a person meets is a question or a refusal, not the TUI.

## Decision

1. **A new install installs the defaults on first run, without asking:** `session-sqlite` (session
   store), `ratatui` (client) and `openai-compat` (provider), from their releases on
   `orrery-releases`, by the ordinary install flow (download, verify, consent rules of 0099 §6 for
   what they declare). It says, in one line, what it is installing.
2. **The first run sets up `~/.orrery/`.** It creates the folder and `~/.orrery/config.toml` (the user
   layer) when they do not exist, and writes the defaults there as the active session store, client
   and provider (decision 0003: the file alone reproduces it). An existing `config.toml` is never
   overwritten: only the missing keys are added. Changing, replacing or removing a default is the
   person's choice afterwards (`/extensions`, `orrery install`, or the file by hand); a missing role
   later still names its kind and its commands (0099 §2).
3. **The provider is chosen at runtime.** `openai-compat` is the only provider installed by default;
   the person sets its base URL and key, or picks another provider and model with `/model` or
   `--provider`. Other providers (anthropic, gemini, ollama, …) stay one `orrery install` away.
4. **Consent stays core** (0099 §1): the default client draws its prompt, so it works from the first
   run with nothing more installed.
5. `orrery run -p` and `--json` install the session store and provider the same way, never a client.

## Consequences

- A fresh `orrery` opens on the TUI after one download step.
- Drawbacks:
  - **First run needs the network**, as in 0099; offline it says what is missing and the commands.
  - Three extensions are installed nobody chose explicitly; each is listed in `/extensions` and
    removable.
- Limits:
  - Needs install by release zip (plan 43 W2.2) and the built-ins published as release zips with
    their list entries (plan 43 W3.1) — built in [plan 46](../plans/46-separate-releases-and-defaults.md).
  - `openai-compat` with no base URL and key cannot answer; the TUI says so and how to set them.

## Open questions

- None.
