# 0145 · The node hosts terminals

**Status.** accepted · 2026-11-22 (the user, in session: "use whatever CLI you want", "control it from remote")
**Date.** 2026-11-22
**Amends.** platform plan [01](../../../docs/plans/01-node.md) (what a node hosts); decision
[0066](0066-every-extension-is-a-process.md) (nothing: a terminal is not an extension)

## Context

- The node (`orrery node`) hosts Orrery sessions only. The ADE ran other CLIs in pseudo-terminals inside its own
  process, so they died with the window and could not run on another machine.

## Decision

1. **The node runs any command in a pseudo-terminal as a terminal**, with node requests:

   | Request | Fields | Answer |
   |---|---|---|
   | `terminal.open` | `command`, `args`, `cwd`, `cols`, `rows`, `name?` | `{ terminal }` (an id) |
   | `terminal.input` | `terminal`, `data` (base64) | `{}` |
   | `terminal.resize` | `terminal`, `cols`, `rows` | `{}` |
   | `terminal.close` | `terminal` | `{ closed }` (stops the process) |
   | `terminal.list` | none | `[{ terminal, name, command, cwd, started, state, exit? }]` |
   | `terminal.attach` | `terminal` | the kept output, then live frames on the same connection |

   Frames: `{"t":"terminal.output","terminal":…,"seq":…,"data":"<base64>"}` and
   `{"t":"terminal.exit","terminal":…,"code":…}`.
2. **A terminal outlives its client.** Closing the app leaves it running; `terminal.attach` replays the last
   256 KiB of output, then streams.
3. **Opening a terminal is the person's act.** The app's New agent dialog is the consent; an extension cannot open
   one.
4. **Terminal bytes travel outside AG-UI**, as their own frames on the same connection.
5. **State:** `running` or `exited`; a bell (`\x07`) sets `needs-you` until the next input. Richer per-CLI states
   (Claude Code's hooks, Codex's) come from extensions later.

## Consequences

- `orrery-node` gains a terminal table next to its sessions, on `portable-pty` (ConPTY on Windows).
- `terminal.*` reaches a remote node the same way, over SSH or the relay (decision 0146 §5).

**Limits.**
- The kept output is bounded (256 KiB per terminal); older output is gone after a reattach.
- A node restart ends every terminal; the app shows them as exited.
- `needs-you` from a bell is a guess; a CLI that never rings shows `running`.

## Open questions

- Whether terminal output is kept on disk across node restarts.
