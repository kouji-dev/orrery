# 0185 · The Projects panel and the Cost view are removed

**Status.** accepted · 2026-12-15 (the user, in session: "remove completely the project's plugin its useless",
"the same for cost one")
**Date.** 2026-12-15
**Amends.** decision [0159](0159-the-ade-brings-over-the-old-ades-projects-and-agents.md) §8 (no Projects panel
comes with Orrery) and decision [0162](0162-a-saved-agent-opens-from-a-view.md) (its commands stay; the panel that
used them is gone).

## Context

The desktop app is sessions in folders (decision 0164): the old ADE's projects come in as folders, and nobody opens
the Projects panel there. The Cost view never worked and was never released.

## Decision

1. **The `projects` extension is deleted.** Nothing ships it, stages it or offers it.
2. **The `cost` extension is deleted**, with its page and its `[extensions.cost]` setting.
3. **The import stays** (`orrery ade import`, the first run's question, `[[projects]]` and `[[agents]]` in
   `config-ade.toml`), and so do the commands a view may run: `agent.open saved:<name> [new]`,
   `new-agent saved:<name>` and `saved.remove`.

## Consequences

- **The terminal ADE has no list of saved agents.** After an import, a saved agent opens only by its command; no
  view lists them. Another extension may draw that list with the same commands and the `projects` and `savedAgents`
  state.
- **A copy already installed stays** in a person's `~/.orrery/extensions` until they remove it
  (`orrery ext remove projects`); the app's own copy goes with the next install, which replaces its shipped
  extensions whole.
- **No cost per session anywhere in the app.** The harness's `/cost` in the TUI is not touched.
- **The terminal E2E** (`tests/conpty/ade.py`) no longer drives the panel's filter, Resume, Run and Remove: those
  commands are covered by `harness/clients/app/tests/migration.rs` only.
