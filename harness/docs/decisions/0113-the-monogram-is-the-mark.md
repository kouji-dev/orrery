# 0113 · The Monogram is the mark, generated from the design

**Status.** accepted — mockups validated by the user on 2026-11-05; §4's braille in the status line amended by [0121](0121-own-extensions-follow-orrery-and-the-status-dot.md)
**Date.** 2026-11-05
**Amends.** decision [0043](0043-animations-on-the-wire.md) §4 (which picture each box shows) and §6 (what the definition is generated from); plan [38](../plans/38-animations-on-the-wire.md)

## Context

The `orrery` definition was sampled from the old rosette (`orrery-mark.js`,
`orrery-pixel.js`, frozen copies of a design that has moved on). The design, the
ADE and the site draw the Monogram: a ring with a gap, and a planet in the gap.
The harness banner and the status line were the last places showing the old mark.

## Decision

1. **The Monogram is the mark.** `generate.mjs` derives the definition from the
   generator the app's logo uses (`ui/angular/src/lib/logo/logo-art.ts`, from
   `design/system/components.js`) and the colours from `ui/styles/tokens.css`.
   The frozen rosette sources are gone. The wire format does not change.
2. **States.** `idle`=idle, `loading`=boot, `thinking`=thinking,
   `executing`=running, `waiting`=waiting, `done`=done (plays once, holds),
   `error`=error, in graphite and paper, each colour resolved to `#rrggbb`. The
   view box is the whole `0 0 200 200`, as `<orr-logo size="16">` in the status
   line's 2-cell slot: the mark about 11.5 px. The pixel frames are the design's
   own raster, each pixel where `<orr-logo type="pixel">` puts it: its 20 x 20 grid,
   cropped to the 16 x 16 the mark and its motion stay in, 8 rows of half blocks,
   a whole number of screen pixels each. Translucent pixels are blended onto the terminal's
   background for the theme (decision [0017](0017-light-and-dark-palettes.md)).
3. **`static` is the banner at rest.** One still frame in brand colours, as the
   design's own `static`. An `idle` banner draws it, in `orrery-cells` and
   `@getorrery/cells`; `loading` and `error` banners keep their state. Grey,
   breathing `idle` stays the status line's.
4. **On image terminals the banner is pixel art and the status line the vector.**
   On Kitty, iTerm2 and Sixel the banner's box plays fine frames: 4 x 4 squares
   as `<orr-logo grid="40" size="160">` draws in a 128 px box, from a new optional
   `pixelFine`, the design's raster at grid 40 cropped to 32 x 32, for `static`,
   `loading` and `error`, at the same fps. Any other state, or a host that sends
   none, plays the 16 x 16 `pixel` frames. Scale is a whole number, centred: an
   8 px cell gives 4 px squares, a 13 px cell 6 px. The text path keeps `pixel`.
   The status line's 2 x 1 mark is the
   vector at its own fps, high definition: Kitty and iTerm2 get four times the
   box and scale it down by cells; Sixel cannot scale, so native pixels. The size
   entry goes by the displayed size. On Sixel, partly transparent pixels are
   blended onto the theme's background before encoding, for smooth edges; fully
   transparent ones stay transparent; Kitty and iTerm2 keep real alpha. Non-image truecolor keeps half blocks in the
   banner and 4 x 4 braille in the status line; glyphs and mono's `[state]` do
   not change.
5. **Pixel frames respect `loop`.** A state whose `loop` is off holds its last
   pixel frame, as its vector does.

## Consequences

- Goldens: the banner's block and two-cell mark name `static`
  (`conformance/design/source/comp-chrome.js` follows, and the goldens with it).
  Snapshots holding the mark change.
- `AnimDef` gains an optional `pixelFine`, the shape of `pixel`; a client that does
  not know it ignores it. `static` is one more state, `sizes` goes unused
  (the Monogram does not change with size), `loopFrom` goes unused.
- The definition costs about 90 KB more for the fine frames, sent once at attach.

### Limits

- **Status line without images.** At 4 x 4 braille `thinking`'s planet pulse is
  under one dot, so the two cells do not change; `waiting`, `done` and `error`
  barely do. The status text and its timer still move. Only image terminals show
  the planet pulse there.
- **An old host sends the old mark.** The definition comes from the host: a new
  client on an old host draws the rosette, and a banner naming `static` plays
  that definition's `idle` (ratatui and Ink both fall back).
- **Colours are blended for the theme's background.** A terminal with another
  background shows a slightly wrong halo on `idle`, `waiting` and `done`'s
  translucent pixels.
- **Reduced motion (`@getorrery/chat`)** holds each state's last frame, because
  `loading`'s first is empty. It shows the state's colour, not its motion.
- **Pixel frames clip, the vector does not.** The vector draws the whole 200 box,
  so `waiting`'s ripple and `error`'s shake stay in it. The pixel frames' crops
  (16 x 16, 32 x 32) hold the mark and its motion except the ripple's far edge.
- **The whole box costs size.** The status mark is about 11.5 px in its 16 px
  slot, and `@getorrery/chat`, whose sizes did not change, shows a mark about
  three quarters of what it was.
- **Only three fine states.** On an image terminal a banner in another state plays
  the coarser 16 x 16 frames; the banner only shows those three in practice.
- **Sixel edges assume the theme's background.** Nothing asks the terminal for its
  own (paper sets it, graphite does not): a graphite terminal with another
  background shows a faint fringe on the status mark.
- **Paper's `idle` planet is faint.** The design paints it `#d4d4d8` on every
  theme, close to paper's background.
- **No vector in one row without images.** A terminal without an image protocol
  cannot show a vector in the status line: it gets braille dots.
- **Sixel's status mark is coarser.** Native pixels, about 16 x 16 for a common
  cell size, where Kitty and iTerm2 hold four times that.
- **Cost.** A status frame at 4x has 16 times the pixels: more bytes per frame
  written, and more memory for the encoded frames kept per session.
- **Small cells.** A box under 32 px, or 16 px without fine frames, drops rows of
  the sprite. Otherwise the scale is a whole number, so a box that is not a multiple
  leaves a margin: a 13 px cell (208 px box) draws 192 px, centred.
- **`--check` needs the hook.** `generate.mjs` reads the generator's private
  shapes by hooking its `return api;`; it fails with the fix if that line moves.

## Open questions

- Whether the braille status mark should show `thinking` another way.
