# 0090 · Three new core kinds: chart, raster and image

**Status.** accepted · 2026-10-31 (the user, in session); names amendment proposed by [0123](0123-our-catalog-in-a2ui-format.md) (`Chart`, `Raster`, `Image`)
**Date.** 2026-10-31
**Amends.** decision [0002](0002-declarative-ui-tree.md) §2 (the core vocabulary grows only by
decision)

## Context

- The agent or an extension can show numbers only as a table or as text. Other terminal extension
  systems offer a cell raster and an inline image.
- `orrery-anim` already detects Kitty, iTerm2 and Sixel, encodes images for them, and draws
  pixel frames as half-blocks ([decision 0043](0043-animations-on-the-wire.md)).

## Decision

1. **`chart {kind, title?, unit?, series, labels?}`**: `series` is `[{label, values}]`, and
   `kind` is one of:

   | Kind | Shows |
   |---|---|
   | `bars` · `columns` | one value per label, across or upright (a histogram is `columns`) |
   | `stacked` | parts of a whole per label, absolute or 100% |
   | `line` · `area` | one or more series over the labels |
   | `scatter` | points, `values` read as x, y pairs |
   | `sparkline` | one series in one row, no axes |
   | `donut` | parts of one whole, with a legend |
   | `gauge` | one value against its maximum |

   A client draws each kind its own way: braille dots and block eighths in a terminal (a donut
   as a braille ring, or a 100% stacked bar where braille cannot show), vectors elsewhere.
2. **`raster {w, h, cells, labels?, legend?, alt}`**: a grid of packed colours with a size cap,
   drawn as half-blocks in a terminal (two pixels a cell) and as a grid elsewhere; `labels`
   names its rows and columns.
3. **`image {mime, data, alt, title?, w?, h?}`**: inline data only, never a path, under
   [decision 0050](0050-attachments-are-agui-content-parts.md)'s limits (5 MB an image). Drawn
   through `orrery-anim`'s encoders where the terminal shows images, and as `alt` elsewhere.
4. **Text forms** ([decision 0086](0086-tier-2-fallback-then-text.md)): a chart gives its
   values; a raster and an image give `alt`.
5. **Readable without colour:** bars, glyphs, patterns (`░▒▓█`) and labels carry the meaning,
   never colour alone. Values sit right-aligned in their own column.

## Consequences

- `orrery-proto` `SurfaceKind`, `render_text`, `orrery-cells`, `@orrery/cells`, `@orrery/chat`,
  the ADE, conformance fixtures, and the mockups `H1-Content-28-chart`, `-29-raster` and
  `-30-image`.
- Drawbacks:
  - An image does not show in a terminal with no graphics protocol (most over SSH, tmux without
    passthrough): the person sees `alt`.
  - A raster is coarse in a terminal.
  - Inline data costs a third more than the file, and stays in the session.

## Open questions

- The raster's size cap, in cells: settled by the design pass.
