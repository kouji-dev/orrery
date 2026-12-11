# 0165 · The desktop is compact, and its rail has an icons-only mode

**Status.** accepted · 2026-12-05 (the user, in session: "make the design more compact, the most compact
possible"; on the three levels proposed: "okey B but, also C in compact sidebar mode"; on the compact rail: "the
folder, when hovered, should display a popover to the right … there will be only root items"; on the board:
"go ahead, you can implement the new design")
**Date.** 2026-12-05
**Amended by.** decision [0179](0179-folders-are-the-top-tabs-sessions-are-tabs-under-them.md) (the rail lists folders only).
**Amends.** decision [0164](0164-the-desktop-is-sessions-in-folders.md) (how the rail and the panes are drawn);
[0146](0146-the-app-shell-tabs-layout-keys-machines.md) (`[layout] rail`). The terminal ADE is unchanged.

## Decision

1. **One density, the compact one** (board `design/desktop/desktop.dc.html`, tokens `--desk-*`): top bar 32, rail
   header 28, a session row one line of 24, pane header 28, terminal lines 17, one bottom strip of 22; dialogs,
   menus and toasts tightened. Text is never under 11 points; an icon button's press area is at least 24 by 24.
2. **A session row is one line:** its mark and name; its branch, ports and badges on the right. Its directory and
   a notification's text are in its tooltip and in the pane's header.
3. **The rail's header holds what the foot held:** `+` opens New session, the caret beside it has "Shell in ~"
   and "New folder". Typing in the rail, or `/`, filters. The hint line and the counts under the name are gone.
4. **The rail has an icons-only mode** (48 wide; the top bar's rail button, or `ctrl+b`): only root items show,
   the sessions in no folder and the folders. A folder does not open in the rail: hovering, focusing or pressing
   it opens a popover on its right with its sessions (a press selects one) and "New session here". It is
   `[layout] rail = "icons"` in `config-ade.toml` (`"full"` when unset).
5. New session keeps its cards for **Run**, three a row, 32 high.

## Consequences

- A row no longer shows its directory at a glance: it takes a hover, or selecting the session.
- The bottom strip's items are under 24 points high (the strip is 22).
- A narrow window keeps its own rule (the rail hides); icons-only is the person's choice, not the window's.
- Views and tests that placed things by the old sizes move with the constants (`shell.ts`).
