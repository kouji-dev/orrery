---
title: Orrery as an agent
section: ADE
order: 4
---

# Orrery as an agent

> **This ADE is frozen at its last release.** Its successor is `orrery --ade`: see [Moving to orrery --ade](move-to-orrery.md).

Orrery is a card in the ADE's spawn dialog, next to Claude Code and the other agents.

## Spawn one

1. Open the spawn dialog and pick **Orrery**.
2. **Model:** the list comes from the installed `orrery` (`orrery --json models`).
3. **Reasoning:** off, low, medium or high. It is passed as [`--reasoning`](../reference/cli.md).
4. **Task prompt:** optional. It is passed as [`orrery -i "<prompt>"`](../reference/cli.md), so the session starts with it.

The session runs on this machine, in its own worktree, and shows with Agent mode's local sessions in the [rail](agent-mode.md#the-rail).

**Not installed.** The card shows **Install** instead of the pickers (the same install as [first open](agent-mode.md#first-open)). Nothing else can be picked until it is done.

## Settings → Agents

Orrery is listed like the other agents: **default agent**, **model**, **effort** (reasoning) and **executable path** (`orrery`, or where it lives).

## Limits

- **Effort only where the harness supports it.** `--reasoning` changes nothing for the fixture provider or a provider with no reasoning control.
- **Lost on `/model`.** Switching model inside the session rebuilds the provider from configuration and drops the effort. Set `reasoning` under `[providers.<name>]` to keep it ([config keys](../reference/config-keys.md)).
- **`serve` and node sessions ignore `--reasoning`:** they read the key from configuration.
- The model list needs a signed-in provider: an empty list usually means "signed out", not a bug.
- Local only: this card does not start a session on another machine.
