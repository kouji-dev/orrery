# 38 · Animations on the wire

**Goal.** The banner and the status line show the design's vector mark,
animated per agent state, as an inline image on terminals that can show one
(Kitty, iTerm2, WezTerm, Ghostty, Windows Terminal through Sixel), the pixel
mark on truecolor terminals without images, glyphs elsewhere. The host sends the
mark as an animation definition over AG-UI; ratatui and Ink draw it with one
component per language, which works for any definition. Decision
[0043](../decisions/0043-animations-on-the-wire.md).

> Amended by decision [0113](../decisions/0113-the-monogram-is-the-mark.md): the
> mark is now the Monogram, generated from `ui/angular/src/lib/logo/logo-art.ts`
> and `ui/styles/tokens.css` (no `orrery-mark.js`, `orrery-pixel.js`, `sizes` or
> `loopFrom` in the definition), with eight states (`static`, the banner at rest),
> on image terminals the banner's picture plays the pixel frames and the status
> line's is the vector's whole 200 box, at 4x on Kitty and iTerm2. The banner uses
> the new `pixelFine` (grid 40, 32 x 32) for `static`, `loading`, `error`; Sixel
> blends edges onto the theme's background. The tasks and state below
> describe the first build and stay as history.

**Covers.** Decision 0007 §2, §6 (amended); the design's banner and status
(`design/harness/comp-chrome.js`, synced 2026-10-10).

**Crates and packages.** `orrery-proto` (definition type), `orrery-agui`
(`orrery.ui.anim`), `orrery-client-host` / `orrery-harness` (send at attach),
`orrery-cells` / `@getorrery/cells` (the seg and fill name an animation),
new `clients/anim` (`orrery-anim`) and `clients/anim-ts` (`@getorrery/anim`),
ratatui, Ink, `clients/conformance`.

## Impact check

| | |
|---|---|
| Levels | UI |
| Invariants | 10 (props optional and additive: a client that ignores the definition still draws), 12 (only the host sends a definition) — kept |
| Decisions | Amends 0007 §2, §6. 0042 unchanged (the banner and status stay required; image / pixel / glyphs are renderings, not element fallbacks) |
| Breaks one? | No |

**UX check.**
- First seen: the banner's mark at ≥ 64 columns, animated (`loading` while the
  session starts, then `idle`: the core pulses every 3 s). Under 64 columns the
  6-row box, no mark, as today.
- The status line's 2-cell mark follows the agent state, never shifting the row.
- Waiting / loading: the mark is the loading state itself.
- Failure: a terminal that answers no protocol, or a rasteriser error, draws the
  pixel mark; nothing blanks, nothing prints an error into the thread (logged).
- 80 and 40 columns: the box is the element's; at 40 the banner box drops as it
  does today.
- Mono / no colour: glyphs.
- Flicker: frames are drawn in place, at the state's fps (≤ 12), only while the
  mark is on screen; scrolling the banner away stops its frames; a resize
  re-rasterises once.
- Against the best CLIs: Claude Code and Gemini CLI print a static ASCII logo;
  we animate the agent state in 2 cells and keep the prompt above the fold.

**DX check.**
- A client author calls one function: `draw(def, state, box)` (Rust and TS);
  protocol detection, rasterising, encoding and fallbacks are inside.
- Names: `anim` for the definition and the component, `orrery.ui.anim` on the
  wire.
- A malformed definition is a loud error in debug naming the field, the glyph
  fallback in release.
- Example and fixture: the conformance stream `ui-anim.jsonl` and the mark's
  checked-in definition.

**Both modes.**
- Interactive: ratatui and Ink in Windows Terminal (Sixel) and WezTerm (Kitty)
  by hand; ConPTY drive for the pixel and glyph paths (ConPTY answers no image
  protocol).
- Non-interactive: `run -p` / `--json` print no definition (a test says so);
  `serve` + `attach`: the attached client receives the definition and draws the
  mark.

## Tasks

Each begins with a failing test.

1. **The definition, generated.** A generator samples `design/ADE/orrery-mark.js`
   headless (stubbed DOM: each state's attribute writes per frame) and
   `orrery-pixel.js` into one definition: view box, 7 states, SVG template +
   per-frame values for graphite and paper, pixel frames, glyphs. Checked in;
   a drift test regenerates and compares.
2. **On the wire.** `orrery-proto` type, `orrery-agui` `orrery.ui.anim`, sent at
   attach on the in-process link and `orrery-client/1`; not on the json output.
   sdk-ts types; conformance stream fixture.
3. **Cells name the animation.** The `px` seg and the banner's pixel fill carry
   `{ anim, state }` in `orrery-cells` and `@getorrery/cells`; goldens and
   `generate.mjs` follow the design's `orrery-mark`.
4. **`orrery-anim` (Rust).** Detect (Kitty query, iTerm2, DA1 Sixel bit, cell
   pixel size), rasterise (`resvg`), encode (Kitty, iTerm2, Sixel), frame cache
   per state × size × theme, the pixel and glyph fallbacks from the definition.
5. **ratatui draws through it.** Banner and status; `pixel_frames.rs` and the
   frame copies go.
6. **Ink spike, then `@getorrery/anim` (TS).** First prove an image can be written
   beside Ink's output (after Ink paints, at the mark's box) without breaking
   its layout or flickering; then the same component as task 4, and Ink draws
   through it; `pixel.ts`' frames go.
7. **Verify and record.** Windows Terminal (Sixel) and WezTerm (Kitty) by hand
   for both clients, ConPTY for pixel and glyphs, the manual-testing
   checklists, `vision.md`, 0007's status note.

## Done when

- Both clients show the animated vector mark in Windows Terminal and WezTerm,
  the pixel mark in a truecolor terminal without images, glyphs in mono.
- No client carries frames of its own; the definition comes over AG-UI.
- `run -p --json` output has no definition in it.
- The drift test, the conformance stream and every touched spec pass.

## State

Tasks 1-3 done (2026-10-10); task 6 (Ink) done bar the by-hand check in Windows
Terminal / WezTerm. Tasks 4, 5, 7 per their own notes below.

1. **Definition.** `clients/conformance/anim/generate.mjs` runs `orrery-mark.js`
   headless (stub DOM, the mark's own `_build` / `_apply` / `_tick`) and
   `orrery-pixel.js`, resolves `var(--om-*)` and `color-mix(in oklch)` to hex per
   theme, turns the CSS `drop-shadow` into an SVG `feDropShadow`, and writes
   `core/crates/orrery-client-host/assets/orrery.anim.json` (166 KiB; embedded by
   `orrery_client_host::anim`). `--check` fails on drift; the Rust test
   `orrery-client-host/tests/anim.rs` runs it. Seven states, 23 slots; `done`
   holds its last frame (`loop: false`), `error` repeats from frame 14
   (`loopFrom`). `thinking`'s core pulse (1.3 s) and comet (2.4 s) never meet:
   the pulse jumps once per loop (the design's own timing).
2. **Wire.** `orrery_proto::AnimDef` (+ `validate()`), `orrery_agui::ANIM` /
   `anim_frame` (a `CUSTOM` frame at `seq` 0 = outside the session's order, which
   starts at 1; stores and sessions take no gap and no `last_seq` from it).
   `ServeOpts::with_anims` sends it first at attach; the in-process link and
   `orrery-client/1` go through `serve`, so one path. The CLI gives it to drawing
   clients only (declared clients, the human built-in), never to the machine role
   or `run -p` (tests in `orrery-cli/tests/anim.rs`). `orrery-client` store keeps
   `anims` by id; `@getorrery/client` has `AnimDef`, `ANIM`, `parseAnim`, the same
   store field; `@getorrery/protocol` regenerated. Fixture `ui-anim.jsonl`
   (`SCENARIO_COUNT` 33).
3. **Cells.** `Seg::Px(AnimRef)` / `Fill::Pixel(AnimRef)` (`{ anim, state }`),
   cells-ts `{ k: "px" | "pixel", anim, state }`. `design/generate.mjs` maps
   `<orrery-mark>` and `<orrery-pixel>` to `kind: "pixel"` plus `anim: "orrery"`;
   goldens regenerated; props for the design's new banner `pixel fallback` and
   status `pixel` states. ratatui and Ink still draw the pixel frames.

6. **Ink (6a spike, 6b `@getorrery/anim`), 2026-10-10.** The spike proved the
   hook: Ink reserves the box as blank cells, an out-of-band write after each
   Ink paint (inside `?2026`, cursor saved / restored) draws the image, Ink's
   erase-and-repaint is why it redraws after every write. `@getorrery/anim`
   (`clients/anim-ts`, workspace package) is generic: `svgFor(def, theme, state,
   frame, px)` (size entry by the smaller side in px), `rasterize`
   (`@resvg/resvg-js`, loaded lazily, no system fonts: loading them cost ~1 s per
   frame; straight alpha; letterboxed), `sixel` (median-cut palette of at most
   256, transparent background), `kitty` (PNG chunks, image + placement id,
   `kittyDelete`), `iterm2`, `probe` (raw stdin, <= 200 ms, `CSI 16 t`, DA1,
   Kitty query, XTVERSION; `ORRERY_GRAPHICS=kitty|iterm2|sixel|none`), `choose`
   (image / pixel / glyphs), `frameIndex` (with `loopFrom`), `pixelCells` and
   `glyphAt` from the definition, and `ImageLayer` (boxes, a clock only while a
   box is on screen and only when its frame changed, redraw after the host's
   writes, skips a box not wholly on screen, deletes a Kitty placement whose box
   left, nothing after uninstall, an error once per frame). Ink: `src/mark.ts`
   (graphics from the probe in `index.tsx`, marker `pixel:<anim>:<state>:<row>:<rows>`,
   `findBoxes`, `markCells`), `pixel.ts` and `image-spike.ts` deleted, no
   dependence on `pixelFrames`; a banner block the viewport cuts has no image;
   a rasteriser error flips to the pixel mark. `scripts/package.mjs` copies
   `@resvg/resvg-js` and this platform's build into `pkg/node_modules/@resvg/`
   (esbuild leaves it external); a package built here carries this platform
   only. Third-party proof now names `@getorrery/anim` and `@getorrery/cells` besides
   the SDK and protocol. Open: the banner's image box is 15 columns (the
   sprite's width) of the block's 17; the image-vs-pixel size choice and the
   `px` rule (smaller side, in px) are mine, ratatui should match.
   Verified by ConPTY (`manual-testing/scripts/mark.py`: pixel at 100 and 40
   columns, mono glyph, forced Sixel and Kitty bytes, none); the picture itself
   in Windows Terminal (Sixel) and WezTerm (Kitty) is the user's check
   (`clients-ink.md` §E).

Left out on purpose: the design's `agents` panel (element and screen) is not in
the goldens (`NOT_YET` in `design/generate.mjs`) until a cells element draws it.

4. **`orrery-anim`.** `glue.rs` turns a definition into what to draw with no
   mark-specific code: `svg_for` (template + frame values + theme/size statics),
   `pixel_for` / `sprite_of`, `glyph_for`, `frame_at` (honours `loopFrom`, holds
   one-shots) and `Player` (picks image / pixel / glyph, caches encoded frames).
   `stdin.rs`: `StdinReplies`, the real `ReplySource` (Windows: console input
   with VT input on, Unix: `poll` + `read`). Sixel: median-cut palette (255, 6-bit
   bins), transparent background. Kitty: zlib (`o=z`). A pixel key is `a` plus the
   palette index **in code points**, so palettes over 26 colours run into C1
   control characters in the JSON (works, ugly; the generator could use a
   wider alphabet).
5. **ratatui.** `src/marks.rs` (global, one terminal): `configure` after the
   probe, `draw` per box, `emit` after each ratatui draw. Probe runs in
   `Factory::open` right after raw mode and before the key reader
   (`terminal::probe_graphics`, 200 ms ceiling, `ORRERY_GRAPHICS`). Image mode
   marks the box cells `skip` (blank, never overwritten; when the box leaves, the
   cells differ and ratatui rewrites them, which erases a Sixel), writes the
   escape inside the synchronized update before the cursor is shown, wrapped in
   DECSC/DECRC. Sixel is not in DECSDM (?80h): that draws at the screen's top
   left, not at the box, and no mark sits on the last row, where a Sixel would
   scroll. Kitty: fixed ids, deleted when the box goes and on exit. The image is
   the sprite size (16 x 8 of the banner's 17-column block, same rule as Ink),
   fit to the smaller side, centred. Ticks: `App::advance` is dirty only when
   `marks::due` (the frame changed at the state's fps, box visible). Ansi-16 draws
   the glyph; mono draws nothing (the element says the word). `pixel_frames.rs`
   and `tools/pixel_frames.mjs` are deleted; `pixel.rs` reads the definition
   (host built-in until the wire one arrives) and pools the 7 x 7 pin from it;
   the wordmark (not an animation) is a small still in `pixel.rs`. Snapshots of
   the small mark changed: the design moved since the old frames were
   generated. Tests: `tests/marks.rs` (pixel 100/40, glyph, image, tick, wire
   definition, mono), `marks.rs` unit tests (fake writer), `orrery-anim` unit
   tests. ConPTY: `scripts/anim_marks.py` (none/auto/kitty/sixel/glyph at 100
   and 40 columns, all pass; ConPTY answers no image protocol, so auto draws
   the pixel mark). Not done: Sixel/Kitty in real GUI terminals (steps in the
   ratatui checklist).
