# 0144 · Two kinds of extension, one list

**Status.** accepted · 2026-11-22 (the user, in session: "is it for the ADE or the harness's extensions? We should not confuse the users")
**Date.** 2026-11-22
**Amends.** decision [0100](0100-finding-installing-and-updating-from-the-harness.md) (one list: it now has two groups); the ADE's
"IDE add-ons and Extensions never mix" rule in `CLAUDE.md` (there are no IDE add-ons: a language server is an
extension)

## Context

- With one product (decision 0140), one extension may change the app (a changes panel for every agent) and another
  may change only Orrery's own agent (an MCP server, a model provider). Someone installing an MCP extension to use
  with Claude Code in a tab would be disappointed, silently.

## Decision

1. **One list, two groups, derived from `[provides]` and never declared:**
   - **Workspace**: the extension has a view (`[surface.<id>] entry`), app commands or app keys. It works with
     every agent.
   - **Orrery agent**: it provides tools, providers, agents, workflows, interceptors, memory, session, permissions,
     router, skills, mcp, graders or lifecycle. It changes only what Orrery's own agent can do.
   - An extension that does both is listed in both groups.
2. **The sentence is fixed and shown wherever an extension is:** "Works with every agent" for Workspace; "Only for
   Orrery's own agent. Does nothing for Claude Code or Codex." for Orrery agent. The list, the installed page, the
   consent and `orrery ext browse` show it.
3. **`extensions.json` entries carry the computed `kinds`** (`workspace`, `agent`), written by the release
   (`cargo xtask list-entries`), never by hand.

## Consequences

- `orrery_ext_api::manifest` gains `Manifest::kinds()`.
- The extensions screen of the app and `orrery ext browse` group by kind.

**Limits.**
- An extension whose JSON surface (decision 0124) shows inside Orrery's agent only is in the Orrery agent group,
  until the app draws JSON surfaces.

## Open questions

- None.
