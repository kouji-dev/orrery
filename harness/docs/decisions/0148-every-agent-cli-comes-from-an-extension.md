# 0148 · Every agent CLI comes from an extension

**Status.** accepted · 2026-11-22 (the user, in session: "make sure claude/codex/pi etc are each integrated with an extension, always think extension")
**Date.** 2026-11-22
**Amends.** decision [0140](0140-one-product-the-agent-workspace.md) §2 (an agent is any CLI: a known one comes from
an extension); decision [0099](0099-everything-that-runs-is-an-extension.md) (applies it to agent CLIs)

> **Amended by decision [0162](0162-a-saved-agent-opens-from-a-view.md):** a launcher may name its icon, `glyph`
> (one character) and `color` (`#rrggbb`).

## Context

- The old ADE knew Claude Code, Codex, Gemini, Cursor, Copilot and pi in its own Rust code (`agents/adapters/`), plus
  file-defined adapters. Adding one meant a release of the ADE.
- Decision 0099: everything that runs is an extension; the core is the boundary.

## Decision

1. **An agent the ADE knows comes from an extension** that declares a launcher:

   ```toml
   [[provides.launchers]]
   id      = "claude"
   title   = "Claude Code"
   command = "claude"
   args    = []
   detect  = ["claude", "--version"]       # run to tell whether it is installed
   install = "https://docs.claude.com/en/docs/claude-code/setup"

   [requires]
   spawn = ["claude"]
   ```
2. **Orrery ships one launcher extension per agent it knows:** `claude-code`, `codex`, `pi`, `gemini` and `orrery`
   (the harness itself, decision 0140 §1). They come with Orrery and can be removed like any extension; anyone can
   publish another.
3. **The ADE knows no agent by itself.** New agent lists the installed launchers whose `detect` succeeds, then those
   whose `detect` fails with their `install` link, then "Other command…", which runs any command without an
   extension.
4. **A launcher never opens a terminal on its own.** The person picks it in New agent; that is the consent
   (decision 0145 §3).
5. **What a launcher may add later** (per-CLI state from the CLI's hooks, resume, a session list) is more fields on
   the same extension, never ADE code.
6. **A launcher is in the Workspace group** (decision 0144): it works in the ADE, for every agent.

## Consequences

- `orrery_ext_api::manifest` gains `[[provides.launchers]]` and `Manifest::launchers()`.
- `harness/extensions/launchers/<id>/orrery.toml`, one per first-party launcher, data only (`runtime = "none"`).

**Limits.**
- `detect` runs a process on each New agent; it is run once per opening of the dialog and given 2 s.
- A launcher with a wrong `command` shows as not installed, with its `install` link.

## Open questions

- None.
