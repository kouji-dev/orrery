# 0017 · The theme extension's light and dark are paper and graphite

**Status.** accepted — settled with the user on 2026-09-26 (the design export carrying the light theme)
**Date.** 2026-09-26
**Amends.** decision [0015](0015-watching-extension-state.md) open question 3 (the light palette); decision [0007](0007-design-elements-are-the-contract.md) (the paper palette's values)

## Context

Decisions 0015 and 0016 made the clients watch the theme extension's
`current` (`light` / `dark`) and left a `TODO(design)` where it would pick a
palette: the light theme had no design. The design export of 2026-09-26
(`design/harness/Orrery Harness.html`, `sheet.js` "Light theme · paper",
`design/ADE/orrery-pixel.js` `THEMES.light`) now gives it: the 20 terminal
roles for paper, and light frames for the pixel mark and wordmark.

## Decision

1. **The palettes are the design's.** Graphite is unchanged. Paper takes the
   design's 20 roles; twelve moved (ink3, ink4, ok, er, at, lv, ch, ac,
   accent, add/del bg and ink) so every text role clears AA on bg, panel2,
   panel3 and the selection band.
2. **The pixel mark and wordmark have light frames**, generated from the
   design's engine beside the dark ones (`LIGHT_*`). A client draws them
   whenever its palette is paper.
3. **`light` is paper, `dark` is graphite.** Both clients switch when the
   extension's value changes.
4. **Paper owns the terminal's background.** The clients paint cells, not
   the screen, so on paper they also set the terminal's default background
   and foreground (OSC 11 `#f2f2f2` / OSC 10 `#3b3b3b`) and give the
   terminal's own back (OSC 111 / 110) on graphite and on exit. Only to a
   real terminal. Graphite keeps drawing on the terminal's own background,
   as before.
5. **Precedence:**

| Source | Applies |
| --- | --- |
| `NO_COLOR` / `TERM=dumb` (mono), a terminal without truecolor (ansi-16) | Always wins: the extension never moves a client off mono or ansi-16 |
| `ORRERY_THEME` | Sets the start palette; the extension's **first** value does not override it, its later changes do |
| The theme extension | Its first value sets the start palette when `ORRERY_THEME` is unset; every change applies |
| The picker (ctrl+k → `ui.theme`) | Applies at once; picking mono or ansi-16 stops the extension moving it, until a truecolor palette is picked again |

## Consequences

- `pixel_frames.mjs` reads `design/ADE/orrery-pixel.js` (it moved) and emits
  both themes; `cells-ts`'s frames are regenerated from it.
- Paper snapshots, where they exist, change colour, not layout.

## Open questions

1. **Terminals without OSC 11.** One that ignores it keeps its own
   background under paper's colours; nothing detects that yet.
2. **Inline mode.** The inline (non-fullscreen) renderer draws the dark mark
   whatever the palette: it has no palette of its own.
