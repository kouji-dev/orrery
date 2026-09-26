# 0018 · The caret is steady, not blinking

**Status.** accepted — settled with the user on 2026-09-26
**Date.** 2026-09-26
**Amends.** decision [0004](0004-prompt-dock-and-caret.md) §3 ("a blinking bar"); `running-locally.md` §6

## Context

Decision 0004 gave every client a caret where typing goes, blinking. Both
clients blinked it on their redraw clock:

- ratatui asked the terminal for a blinking cursor and painted a caret cell
  that flipped every 530 ms;
- Ink painted its caret on and off every 530 ms, and redrew the frame to do it.

The user found the input flashing every second distracting.

## Decision

The caret is **steady** in every client. It stays where typing goes, and is
hidden while the keys answer a list or a consent prompt (unchanged).

- ratatui sets the terminal's cursor to a steady block, and paints its caret
  cell without a clock.
- Ink paints its caret without a clock. Its idle clock redraws only when the
  frame it would draw differs from the one on screen (`frameKey`): Ink writes
  a fullscreen frame whole, so an unchanged frame written again still flashed
  the whole terminal twice a second. Measured through ConPTY, idle output
  went from ~25 KB per 2.4 s to nothing, the same as ratatui.

Other things that blink — a running tool's `●`, the pixel mark's core — are
state, not the caret, and keep blinking.

## Consequences

- A conformance-level rule: no client animates the caret.
- The caret tests assert it is the same at any time.

## Open questions

None.
