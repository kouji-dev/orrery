# 0040 · The ADE is the orrery app

**Status.** accepted · 2026-11-22 (the user, in session: "we will not be reusing the other repository"); amended by harness decision [0195](../../harness/docs/decisions/0195-the-desktop-app-replaces-orrery-ade.md): the ADE is Orrery Desktop
**Date.** 2026-11-22
**Amends.** decision [0027](0027-repositories-and-builds.md) (repositories: the ADE's stops growing); decision
[0011](0011-agent-mode-is-the-harness.md) and [0035](0035-agent-mode-draws-acp-agents.md) (agent mode: the app
replaces it); plan [15](../plans/15-ade-in-its-own-repository.md)

## Context

- Harness decision [0140](../../harness/docs/decisions/0140-one-product-the-agent-workspace.md) makes `orrery` one
  product, and [0141](../../harness/docs/decisions/0141-one-client-on-native-shell.md) draws it with one client.

## Decision

1. **`kouji-dev/orrery-ade` freezes at its last release.** Fixes for a broken install or a security issue only.
2. **The ADE's features are rebuilt in this repository** as extensions (harness plan 53). Its code is not copied.
3. **When the app ships its window** (harness plan 53, step F4), the ADE's last update tells people to install the
   orrery app, and the ADE's download page says the same.

## Consequences

- `docs-site/ade/` describes the frozen ADE until step F4, then points to the app.
- Plans and decisions that build the ADE's own features stop; their open items move to plan 53 or are dropped.

**Limits.**
- People on the ADE keep its features until the app has the matching extensions.

## Open questions

- None.
