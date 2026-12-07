# 0172 · What the desktop app leaves out of the old ADE

**Status.** accepted · 2026-12-07 (the user, asked in session which of the old ADE's larger areas belong in the
desktop app, with the three below named: "None of these")
**Date.** 2026-12-07
**Amends.** nothing. It answers decision [0163](0163-the-desktop-client.md)'s open question on the old ADE's
language servers and symbols for the desktop app: they are not brought over.

## Context

- The goal for the desktop app is the old ADE's design and features. An audit of the old ADE against the desktop
  app (plan 61, sixth round: 96 rows) left three areas that are product calls, not missing work.
- The desktop app is a terminal multiplexer: sessions in folders, with views plugged into a session
  ([0164](0164-the-desktop-is-sessions-in-folders.md)). Its agents are other people's CLIs.

## Decision

The desktop app does not have, and the parity audit no longer lists:

1. **A language server in the editor, and Go to symbol:** no hover, go to definition, references or symbol search in
   a file tab. The `lsp` extension keeps serving Orrery's own agent.
2. **The Agent mode grid:** Agent mode shows one agent; there is no deck of cards for every agent.
3. **Permissions and safety, tool trust per agent, a budget cap:** an agent's CLI asks and limits in its own way;
   the desktop app sets none of it.

## Consequences

- Someone coming from the old ADE finds no definition jump, no agent grid and no auto-approve or budget setting.
  The docs say so where they compare the two.
- Each can come back only by a new decision.
- Nothing is removed: none of the three was built in the desktop app.

## Open questions

- None of the three. Still open elsewhere, each waiting for its own call: an answer to a permission from Needs you
  or a notification, an agent's activity line, a file opened in the system's app
  ([0168](0168-views-open-links-files-on-repositories-ctrl-w.md) refuses `file:`), sessions started again after a
  restart ([0167](0167-tabs-hold-panes-and-a-session-runs-open-or-not.md)).
