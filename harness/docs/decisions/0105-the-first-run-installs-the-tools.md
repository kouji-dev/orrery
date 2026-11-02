# 0105 · The first run installs the tools; what it does not install

**Status.** accepted · 2026-11-02 (the user, in session, before the harness-v0.2.2 release)
**Date.** 2026-11-02
**Amends.** decision [0103](0103-the-defaults-install-on-first-run.md) §1, §2 and §5.

## Context

- Building [plan 46](../plans/46-separate-releases-and-defaults.md), a fresh install with the new
  layout (the binary alone, 0104) had no tools: v0.2.1 shipped `builtin`, `git`, `agents` and the rest
  beside `orrery`, and 0103's three defaults did not include them. The agent could only talk.
- `session-sqlite` is still linked into `orrery`, so there is no zip of it to install.
- `openai-compat` with no base URL cannot open a session, so naming it as the active provider would
  stop the first session.

## Decision

1. **The first run installs `ratatui`, `openai-compat` and `builtin`** (read, write, edit, bash, grep,
   glob), by the flow of 0103 §1. Every other built-in (`git`, `lsp`, `agents`, `subagents`,
   `workflows`, `graders`, `views-default`, `theme`, the other providers) is one `orrery install
   <id>` away.
2. **The session store is not installed**: `session-sqlite` is linked into `orrery` until it ships as
   its own zip; then it joins the defaults.
3. **`providers.default` is not written.** `/providers` onboarding sets the provider; `--provider`
   names one for a run, and then no provider default is installed.
4. `run -p` and `--json` install the provider and the tools, never a client (0103 §5).

## Consequences

- A fresh `orrery` can read and edit files from its first session.
- Drawbacks: git, sub-agents and workflows are no longer there by default; someone used to v0.2.1
  installs them.
- Limits: only a first run installs; a default removed later is not put back.

## Open questions

- None.
