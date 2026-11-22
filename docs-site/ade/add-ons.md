---
title: Add-ons
section: ADE
order: 3
---

# Add-ons

> **This ADE is frozen at its last release.** Its successor is `orrery --ade`: see [Moving to orrery --ade](move-to-orrery.md).

The ADE's **Add-ons** page (formerly "Extensions") has two parts that never mix.

| Part | What it is | Managed by |
|---|---|---|
| **IDE add-ons** | LSP servers, grammars, code servers: the ADE's own. | The ADE. |
| **Extensions** | The harness's extensions (tools, clients, providers…). | The harness only. |

The page opens on **Extensions**. In the command menu (Ctrl+K) it is **Add-ons (extensions)**: typing "add-ons" or "extensions" finds it. Ctrl+Shift+X opens it too.

## Extensions

The list is what `orrery ext browse` returns: the same one list the TUI's `/extensions` shows. The ADE only reads it.

To install, update or remove an extension, use the harness:

- `/extensions` in a session (Agent mode chat or the TUI);
- `orrery ext …` ([CLI reference](../reference/cli.md)).

The ADE shows the change once the harness has made it.

**No harness.** If `orrery` is not installed, the Extensions part says so and offers **Install** (the same install as [first open](agent-mode.md#first-open)). IDE add-ons keep working without it.

## Limits

- **Read-only for now.** Install, update, remove and load are disabled in the ADE until the harness gives it a request for them (plan 43, W3.5). The buttons say where to go instead.
- Extensions need the harness: with none installed, or offline, the list is empty or comes from the last answer, and says so.
- IDE add-ons are not extensions: an extension never appears in IDE add-ons, and an IDE add-on never installs through `orrery ext`.
