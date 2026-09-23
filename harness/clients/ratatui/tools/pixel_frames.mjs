// Generate `src/widgets/pixel_frames.rs` from the design's own pixel engine.
//
// `design/orrery-pixel.js` is the source of truth for the pixel mark, its seven
// agent states and the pixel wordmark (see `design/Orrery Marks.html`, sections
// 02–05). This runs that file — not a copy of its logic — and exports its
// frames, so the TUI draws exactly what the design sheet shows. Rerun it when
// the design changes, and commit the result:
//
//     node harness/clients/ratatui/tools/pixel_frames.mjs

import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..", "..", "..");
const source = join(root, "design", "orrery-pixel.js");
const target = join(here, "..", "src", "widgets", "pixel_frames.rs");

// Just enough of a browser for the script to define its components and
// publish `window.OrreryPixel`; nothing is ever rendered.
const window = {};
const sandbox = {
  window,
  HTMLElement: class {},
  customElements: { define() {} },
  matchMedia: () => ({ matches: false }),
  requestAnimationFrame: () => 0,
  performance: { now: () => 0 },
};
vm.createContext(sandbox);
vm.runInContext(readFileSync(source, "utf8"), sandbox, { filename: "orrery-pixel.js" });
const OP = window.OrreryPixel;

const SIZE = 13;
const rgb = (hex) => `0x${hex.slice(1).toLowerCase()}`;

// How bright a colour reads, 0..1.
const luma = (hex) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  return (0.3 * r + 0.6 * g + 0.1 * b) / 255;
};

// The bands a frame is pooled by for a text line: the centre pixel alone, then
// pairs outward from it, the motion margin folded into the outermost pair. The
// mark stays symmetric about its core, and a 15 px frame becomes 7 dots.
function bands(m) {
  const c = (m - 1) / 2;
  const out = [[c]];
  let lo = c - 2;
  for (; lo >= 1; lo -= 2) {
    out.unshift([lo, lo + 1]);
    out.push([m - 2 - lo, m - 1 - lo]);
  }
  for (let x = lo + 1; x >= 0; x--) {
    out[0].unshift(x);
    out[out.length - 1].push(m - 1 - x);
  }
  return out;
}

// A frame pooled by `bands`. A dot is lit when any pixel under it is, so the
// 1 px strokes survive; it takes the colour that covers it most, weighted by
// how bright it is, so a comet, a lit petal or the core wins over the dimmed
// curve around it.
function pool(grid) {
  const b = bands(grid.length);
  return b.map((ys) =>
    b.map((xs) => {
      const score = new Map();
      for (const y of ys)
        for (const x of xs) {
          const c = grid[y][x];
          if (c) score.set(c, (score.get(c) || 0) + 0.25 + luma(c) ** 2);
        }
      let best = null;
      for (const [c, s] of score) if (!best || s > score.get(best)) best = c;
      return best;
    }),
  );
}

// Grids as rows of keys into a palette the frames share.
function keyed(grids) {
  const colours = [];
  const frames = grids.map((grid) =>
    grid.map((row) =>
      row
        .map((c) => {
          if (!c) return ".";
          let j = colours.indexOf(c);
          if (j < 0) {
            colours.push(c);
            j = colours.length - 1;
          }
          return String.fromCharCode(97 + j);
        })
        .join(""),
    ),
  );
  return { frames, colours };
}

// One grid as rows of palette keys, plus the palette.
function sheet(grid) {
  const colours = [];
  const rows = grid.map((row) =>
    row
      .map((c) => {
        if (!c) return ".";
        let i = colours.indexOf(c);
        if (i < 0) {
          colours.push(c);
          i = colours.length - 1;
        }
        return String.fromCharCode(97 + i);
      })
      .join(""),
  );
  return { rows, colours };
}

let out = `//! The design's pixel mark, agent states and wordmark, as frames. **Generated**
//! by \`harness/clients/ratatui/tools/pixel_frames.mjs\` from
//! \`design/orrery-pixel.js\`; do not edit by hand.
//!
//! A frame is rows of palette keys: \`.\` is transparent, \`a\`.. index the
//! frame's state palette. Two rows make one terminal line (\`▀\`). The
//! \`SMALL_*\` frames are the same states pooled for a text line, four rows
//! to a line (braille).

/// One animation: its speed, its palette and its frames.
pub struct Anim {
    /// The state's name in the design: \`idle\`, \`thinking\`, …
    pub name: &'static str,
    /// Frames per second.
    pub fps: u32,
    /// \`0xRRGGBB\` per palette key, \`a\` first.
    pub palette: &'static [u32],
    /// Every frame, top row first.
    pub frames: &'static [&'static [&'static str]],
}

/// A still image: the wordmark.
pub struct Still {
    /// \`0xRRGGBB\` per palette key, \`a\` first.
    pub palette: &'static [u32],
    /// Top row first.
    pub rows: &'static [&'static str],
}

/// The sprite size the states are drawn at, before the 1px motion margin.
pub const SIZE: usize = ${SIZE};

`;

const anim = (doc, id, state, { frames, colours }) => {
  let s = `/// ${doc}\npub const ${id}: Anim = Anim {\n    name: "${state.k}",\n    fps: ${state.fps},\n`;
  s += `    palette: &[${colours.map(rgb).join(", ")}],\n    frames: &[\n`;
  for (const f of frames) s += `        &[${f.map((r) => JSON.stringify(r)).join(", ")}],\n`;
  return s + `    ],\n};\n\n`;
};

const names = [];
for (const state of OP.states) {
  // A palette shared by the state's frames, so frames stay small.
  const grids = [];
  for (let i = 0; i < state.n; i++) grids.push(OP.frame(state.k, SIZE, i));
  const id = state.k.toUpperCase();
  names.push(id);
  out += anim(state.desc, id, state, keyed(grids));
}
out += `/// Every state, in the design's order.\npub const STATES: &[&Anim] = &[${names.map((n) => `&${n}`).join(", ")}];\n\n`;

const small = bands(SIZE + 2).length;
out += `/// Dots across and down a small frame: the ${SIZE} px frames pooled for a text\n`;
out += `/// line, the centre pixel alone and pairs outward from it.\npub const SMALL: usize = ${small};\n\n`;
for (const state of OP.states) {
  const grids = [];
  for (let i = 0; i < state.n; i++) grids.push(pool(OP.frame(state.k, SIZE, i)));
  const id = state.k.toUpperCase();
  out += anim(`[\`${id}\`], pooled to [\`SMALL\`] dots a side.`, `SMALL_${id}`, state, keyed(grids));
}
out += `/// Every small state, in the design's order.\npub const SMALL_STATES: &[&Anim] = &[${names.map((n) => `&SMALL_${n}`).join(", ")}];\n\n`;

for (const size of ["sm", "lg"]) {
  const { rows, colours } = sheet(OP.wordmark(size));
  out += `/// The pixel wordmark "Orrery", ${size === "sm" ? "small (cap 5px)" : "large (cap 9px)"}.\n`;
  out += `pub const WORDMARK_${size.toUpperCase()}: Still = Still {\n    palette: &[${colours.map(rgb).join(", ")}],\n`;
  out += `    rows: &[${rows.map((r) => JSON.stringify(r)).join(", ")}],\n};\n\n`;
}

writeFileSync(target, out.trimEnd() + "\n");
console.log(`wrote ${target}: ${OP.states.map((s) => `${s.k}×${s.n}`).join(" ")}`);
