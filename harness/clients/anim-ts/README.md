# @getorrery/anim

Draws an animated vector in a terminal from an `orrery.ui.anim` definition
(decision 0043, plan 38). The TS twin of the `orrery-anim` crate; it has no
mark-specific code, so any definition draws.

```ts
import { ImageLayer, choose, glyphAt, pixelCells, probe } from "@getorrery/anim";

const caps = await probe({ input: process.stdin, write: (s) => process.stdout.write(s) });
const mode = choose(caps.protocol, truecolor, mono);   // image | pixel | glyphs

// image: reserve the cell box in your UI, tell the layer where it is
const layer = new ImageLayer({ write, protocol: caps.protocol!, cellPx: { w, h }, screen });
layer.install(process.stdout);
layer.boxes = [{ def, theme: "graphite", state: "thinking", col, row, w: 15, h: 8 }];

// pixel / glyphs: cells from the definition
pixelCells(def, "graphite", "thinking", Date.now(), 15, 8);   // rows of { ch, fg?, bg? }
glyphAt(def, "thinking", Date.now());
```

`ORRERY_GRAPHICS=kitty|iterm2|sixel|none` overrides the probe. The rasteriser,
`@resvg/resvg-js`, is a native addon loaded on first use: a host that cannot
load it sees the throw and draws the pixel mark. `pnpm -C harness/clients/anim-ts test`.
