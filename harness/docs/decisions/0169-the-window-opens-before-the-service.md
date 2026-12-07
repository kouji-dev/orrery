# 0169 · The desktop's window opens before the service, on a loading screen

**Status.** accepted · 2026-12-06 (the user, in session: "the bootstrap loading page, when the app first opens …
it's missing now"; on the first mockup: "the loader is in terminal style while we are in a desktop app";
"simplify like old ade"; "add a background shade or pattern like we had"; then "okey you can implement that
loading screen now")
**Date.** 2026-12-06
**Amends.** decision [0163](0163-the-desktop-client.md) (the desktop's start: it reached the node before it opened
the window)

## Context

- The old ADE opened its window at once on a loading page: the mark, a line of status, a moving bar, over a soft
  light and a grid. The desktop app reached the node first and opened the window only after: a slow or failed
  start showed nothing, or a fatal dialog.
- The first mockup drew the loader in the terminal's style (cells, bracket buttons); the user asked for the old
  ADE's page instead, simplified, with its background.

## Decision

1. **The window opens first,** on the boot screen (board `design/desktop/desktop.dc.html#boot`). The host reaches
   the node in the background and tells the shell each step as it begins; the views wait until the node is there.
2. **Real steps only:** finding the service, starting it, connecting; then the shell's own: reading the sessions,
   attaching the running ones again, listing the views. Nothing moves on a timer but the give-up of a terminal that
   never attaches (20 s).
3. **Slow:** after 5 s on one step the line says what it waits for, with the seconds, and offers Open the log file.
4. **Failed:** what happened and what to do, in the node's own words (its fix command, or `orrery node status`),
   with Retry, Open the log file and Quit.
5. **Retry runs the start again without restarting the app.**
6. **The terminal ADE (`orrery --ade`) is unchanged.**

## Consequences

- The window has a frame from the first moment, and a start that fails says why in the window, not in a dialog.
- "Loading the views…" ends when the views are listed, not drawn: a view can still be building under the shell.
- A terminal that never attaches holds the start 20 s at most; its pane says why afterwards.
- A broken shell bundle still shows the old fatal dialog: the boot screen is part of the shell it cannot load.
- Closing the window before the service connects quits at once: no session is known to keep running.
- A host with no boot (an older one, a test's fake) gets no boot screen: the shell at once.

## Open questions

- The light theme: the board draws the dark one only.
- macOS: written, not yet run.
- Whether "Loading the views…" should wait for the views to be drawn.
