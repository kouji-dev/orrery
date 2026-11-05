# 0043 · Animations travel as a definition; every client draws them with one component

**Status.** accepted — settled with the user on 2026-10-10; §4 (which picture each box shows) and §6 (the source: the Monogram) amended by [0113](0113-the-monogram-is-the-mark.md)
**Date.** 2026-10-10
**Amends.** decision [0007](0007-design-elements-are-the-contract.md) §2 (the mark is no longer drawn from frames each client carries) and §6 (a fact the host adds: the animation definitions); the design's banner and status (`design/harness/comp-chrome.js`, synced 2026-10-10: the vector mark, `mark: "image" | "pixel" | "none"`)

## Context

The design now draws the Orrery mark as a vector (`design/ADE/orrery-mark.js`:
an SVG with seven animated states) on terminals that can show images, the
13 px pixel mark on truecolor terminals without images, and a spinner glyph
elsewhere — in the banner (15 × 8 cells) and the status line (2 cells).

Today each client carries its own copy of the pixel mark: ratatui's
`widgets/pixel_frames.rs` (generated from the design), Ink's `pixel.ts` over
`@orrery/cells`' `pixelFrames`. A third client would need a third copy, and a
vector mark would need a port of the animation into each language. The UI is
declared by the host over AG-UI; the mark should be too.

## Decision

1. **An animation is a definition the host sends.** One `CUSTOM` AG-UI event,
   `orrery.ui.anim`, carries it: an id, a view box, its states (each with fps,
   loop and frame count), the SVG as a template plus the values that change per
   frame, per theme (graphite, paper), and its fallbacks — pixel frames (palette
   and rows) and glyphs per state. Nothing in it is specific to the mark: any
   animated vector fits the same shape.
2. **Sent to clients that draw, once.** At attach (both the in-process link and
   `orrery-client/1`), and again if a definition changes. Never on the kernel's
   json output (`run -p`, `--json`): a definition is for drawing, not a turn
   event.
3. **Nodes refer to it.** The banner and the status say which animation and
   which state (`{ anim: "orrery", state }`). The cell box it fills is fixed by
   the element — 15 × 8 in the banner, 2 × 1 in the status — and never changes
   with what the client picks.
4. **One component per language draws any definition.** `orrery-anim` (Rust)
   and `@orrery/anim` (TS). The component picks, once at startup:
   1. **image** — the terminal answers for an inline-image protocol: Kitty,
      iTerm2 or **Sixel** (Windows Terminal ≥ 1.22, which the design's list
      does not name). The SVG frame is rasterised (`resvg` /
      `@resvg/resvg-js`) to the box at the terminal's cell size;
   2. **pixel** — truecolor without images: the definition's pixel frames,
      `▀` half-blocks;
   3. **glyphs** — no truecolor, or mono: the definition's glyphs.
   A client author calls the component; it has no mark logic of its own.
5. **Only the host's own definitions, for now.** The host sends `orrery` (the
   mark). An extension or a harness may not send one yet; the definition is
   shaped so that a later decision can open it without changing it.
6. **The design stays the source.** The definition is generated from
   `design/ADE/orrery-mark.js` (sampled headless) and `orrery-pixel.js`, checked
   in, and embedded by the host. A test fails when the design and the checked-in
   definition differ.
7. **Not an element fallback.** Image, pixel and glyphs are three renderings of
   one required element, chosen by what the terminal can show. Decision
   [0042](0042-required-elements-no-fallback.md) is unchanged: a client must
   draw the banner and the status, and draws the mark through the component.

## Consequences

- `orrery-proto::ui` gains the definition type, `orrery-agui` the
  `orrery.ui.anim` mapping; typegen and `@orrery/protocol` follow.
- `orrery-cells` / `@orrery/cells`: the 2-cell `px` seg and the banner's pixel
  fill name an animation and a state; the goldens keep the box as classed cells.
- ratatui's `pixel_frames.rs` / `pixel.rs` and Ink's `pixel.ts` frames go; both
  clients draw through the component.
- Plan [38](../plans/38-animations-on-the-wire.md) builds it.

## Open questions

- When an extension or a harness may send its own definitions, and which
  elements may refer to them.
- The design's other palettes (`sweep`, `violet`) as a config key.
- Kitty's own animation frames (send once, play locally) instead of sending
  every frame.
