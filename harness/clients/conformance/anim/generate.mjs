#!/usr/bin/env node
// Generate the `orrery` animation definition (decisions 0043, 0113) from the
// design's Monogram, as the app's own logo draws it:
//
//   ui/angular/src/lib/logo/logo-art.ts   the generator (from design/design-system/components/bundle.js):
//                                         its vector markup and CSS keyframes, its pixel shapes
//   ui/styles/tokens.css                  what its colour tokens are, per theme
//
//   node harness/clients/conformance/anim/generate.mjs           write
//   node harness/clients/conformance/anim/generate.mjs --check   fail on drift
//
// Output: harness/core/crates/orrery-client-host/assets/orrery.anim.json, which
// the host embeds (include_str!) and sends as `orrery.ui.anim`.
//
// The definition (all keys camelCase):
//   id, viewBox [x y w h]
//   template  the SVG, with `{{slot}}` where a value comes in. No width/height:
//             the drawer scales it to its box.
//   slots     the per-frame slot names, in the order a frame lists its values
//   themes    graphite | paper: per state, `frames`: rows of values in `slots`
//             order. Every colour is resolved to #rrggbb; no CSS variable or
//             color-mix is left.
//   states    per state: fps, frames (count), loop (repeat, or hold the last frame)
//   pixel     the fallback: per theme, per state, fps + palette + frames of rows
//             of palette keys (`.` transparent, `a`.. index the palette); the
//             design's own 20 px raster, cropped to the 16 x 16 its motion stays in
//   pixelFine the same shape, finer, for the banner on an image terminal: its 40 px
//             raster, cropped to 32 x 32, for the states the banner shows
//   glyphs    the last fallback: per state, a frame every `ms`
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../../..');
const target = path.join(root, 'harness/core/crates/orrery-client-host/assets/orrery.anim.json');
const read = (p) => fs.readFileSync(path.join(root, p), 'utf8');

// The generator's shapes and timings stay private to it: expose them here, so
// the ui/ file stays a verbatim copy of the design's.
const LOGO = 'ui/angular/src/lib/logo/logo-art.ts';
function loadLogo() {
  const tail = 'return api;\n  })();';
  const src = read(LOGO).replace(/\r/g, '');
  if (!src.includes(tail)) throw new Error(`${LOGO}: no "${tail}" to hook; update loadLogo in generate.mjs`);
  const box = { console };
  vm.createContext(box);
  vm.runInContext(src.replace(/^export const OrrLogo/m, 'const OrrLogo').replace(tail, `api.S = S; api.TIMING = TIMING; api.TIMING_O = TIMING_O; api.M2 = M2; api.M2_TRAIL = M2_TRAIL; api.m2at = m2at; ${tail}\nglobalThis.OrrLogo = OrrLogo;`), box, { filename: LOGO });
  return box.OrrLogo;
}
const logo = loadLogo();
const { S: shapes, TIMING, TIMING_O, M2, M2_TRAIL, m2at } = logo;

// ---- colours -----------------------------------------------------------------

function themeTokens(theme) {
  const css = read('ui/styles/tokens.css').replace(/\/\*[\s\S]*?\*\//g, '');
  const selectors = new Set([':root', '[data-theme]', `[data-theme="${theme}"]`]);
  const vars = {};
  for (const [, sel, body] of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (!sel.split(',').some((s) => selectors.has(s.trim()))) continue;
    for (const [, k, v] of body.matchAll(/--([\w-]+)\s*:\s*([^;]+);/g)) vars[k] = v.trim();
  }
  return vars;
}
const TOKENS = { graphite: themeTokens('graphite'), paper: themeTokens('paper') };
// The terminal's background per theme (decision 0017): what a translucent pixel
// is blended onto, since a palette is plain hex.
const BG = { graphite: '#121315', paper: '#f2f2f2' };

const hex2 = (n) => Math.round(Math.max(0, Math.min(255, n))).toString(16).padStart(2, '0');
const parseHex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
const lin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const gam = (c) => (c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055);
function toOklab(rgb) {
  const [r, g, b] = rgb.map(lin);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s];
}
function fromOklab([L, a, b]) {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const rgb = [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s];
  return '#' + rgb.map((c) => hex2(gam(Math.max(0, Math.min(1, c))) * 255)).join('');
}
const NAMED = { white: '#ffffff', black: '#000000' };

// A colour the generator wrote, with every token and color-mix resolved.
function colour(c, theme) {
  const deref = (name) => {
    const v = TOKENS[theme][name];
    if (v === undefined) throw new Error(`ui/styles/tokens.css: no --${name} for ${theme}`);
    const inner = /^var\(--([\w-]+)\)$/.exec(v);
    return inner ? deref(inner[1]) : v;
  };
  const s = c.replace(/var\(--([\w-]+), [^)]*\)/g, (_, k) => deref(k));
  const mix = /^color-mix\(in oklab, (#[0-9a-fA-F]{6}) (\d+)%, (white|black)\)$/.exec(s);
  if (mix) {
    const [A, B] = [toOklab(parseHex(mix[1])), toOklab(parseHex(NAMED[mix[3]]))];
    return fromOklab(A.map((v, i) => v * (+mix[2] / 100) + B[i] * (1 - +mix[2] / 100)));
  }
  if (/^#[0-9a-fA-F]{3}$/.test(s)) return '#' + [...s.slice(1)].map((h) => h + h).join('').toLowerCase();
  if (/^#[0-9a-fA-F]{6}$/.test(s)) return s.toLowerCase();
  throw new Error(`${LOGO}: unresolved colour ${c}`);
}
const blend = (hex, alpha, onto) => {
  const [a, b] = [parseHex(hex), parseHex(onto)];
  return '#' + a.map((v, i) => hex2((v * alpha + b[i] * (1 - alpha)) * 255)).join('');
};

// ---- the states --------------------------------------------------------------

// Harness state to the design's. `fps` is the vector's: the design's own CSS is
// continuous, the definition samples it. `static` is the banner at rest.
const STATES = {
  static: { design: 'static', fps: 1, loop: false },
  idle: { design: 'idle', fps: 8, loop: true },
  loading: { design: 'boot', fps: 12, loop: true },
  thinking: { design: 'thinking', fps: 12, loop: true },
  executing: { design: 'running', fps: 12, loop: true },
  waiting: { design: 'waiting', fps: 8, loop: true },
  done: { design: 'done', fps: 12, loop: false },
  error: { design: 'error', fps: 12, loop: true },
};
const names = Object.keys(STATES);
const THEMES = { graphite: false, paper: true }; // theme: is it light?

// ---- the vector: the generator's markup, its CSS keyframes sampled -----------

// The whole box, as <orr-logo size="16"> in the status line's 2-cell slot: the mark about 11.5 px.
const VIEW = [0, 0, 200, 200];
const num = (v) => String(+v.toFixed(3));

// The template: `done` has every layer the harness's states use (trail, glint, ring, planet).
const full = logo.draw('monogram', 'done', 'vector', false);
const [, CX, CY] = /class="pl self" cx="([\d.]+)" cy="([\d.]+)"/.exec(full.body) ?? [];
if (!CX) throw new Error(`${LOGO}: the Monogram's planet moved; update generate.mjs`);
let stopAt = 0;
const slotted = `<defs>${full.defs}</defs>${full.body}`
  .replace(/style="stop-color:[^"]*"/g, () => `stop-color="{{stop${++stopAt}}}"`)
  .replace('<g class="tr" opacity="0">', '<g opacity="{{tr.opacity}}">')
  .replace('<g class="mark">', '<g transform="{{mark.transform}}" opacity="{{mark.opacity}}">')
  .replace('<g class="orb rot">', '<g transform="{{orb.transform}}">')
  .replace('<g class="un rot">', '<g transform="{{un.transform}}">')
  .replace(/<circle class="b0"([^>]*?) opacity="[^"]*"\/>/, '<circle$1 stroke-dashoffset="{{b0.offset}}" opacity="{{b0.opacity}}"/>')
  .replace('<g class="hl rot" opacity="0">', '<g transform="{{hl.transform}}" opacity="{{hl.opacity}}">')
  .replace(/<circle class="r0 self"([^>]*?) stroke="[^"]*"([^>]*?) opacity="0"\/>/, '<circle$1 stroke="{{rip.stroke}}"$2 opacity="{{rip.opacity}}" transform="{{rip.transform}}"/>')
  .replace('<g class="bob">', '<g transform="{{bob.transform}}">')
  .replace(/<circle class="pl self"([^>]*?) fill="[^"]*"\/>/, '<circle$1 fill="{{pl.fill}}" opacity="{{pl.opacity}}" transform="{{pl.transform}}"/>');
if (/class=|style=|var\(/.test(slotted)) throw new Error(`${LOGO}: the Monogram's markup moved: ${slotted}`);
const template = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${VIEW.join(' ')}" fill="none">${slotted}</svg>`;
const slots = [...new Set([...template.matchAll(/\{\{([^}]+)\}\}/g)].map((m) => m[1]))];

// About the planet's own centre, as the CSS's transform-box: fill-box.
const self = (s) => `translate(${CX} ${CY}) scale(${num(s)}) translate(-${CX} -${CY})`;

// The design's motion is the generator's own table (M2): each part sampled where the CSS would be.
function vectorFrames(state, theme) {
  const { design, fps } = STATES[state];
  const v = logo.draw('monogram', design, 'vector', THEMES[theme]);
  const paint = (c) => (c === undefined ? 'none' : c.startsWith('url(') ? c : colour(c, theme));
  const stops = [...v.defs.matchAll(/stop-color:([^"]+)"/g)].map((m) => paint(m[1]));
  const ripStroke = paint(/class="r0 self"[^>]*? stroke="([^"]+)"/.exec(v.body)?.[1]);
  const plFill = paint(/class="pl self"[^>]*? fill="([^"]+)"/.exec(v.body)?.[1]);
  const at = (part, k, t, d) => m2at(design, part, k, t, d);
  const n = design === 'static' ? 1 : Math.max(1, Math.round(M2[design][0] * fps));
  return Array.from({ length: n }, (_, i) => {
    const t = i / n;
    const value = {
      'tr.opacity': num(M2_TRAIL.includes(design) ? at('tr', 'o', t, 0) : 0),
      'mark.transform': `translate(${num(at('mark', 'tx', t, 0))} 0)`,
      'mark.opacity': num(at('mark', 'o', t, 1)),
      'orb.transform': `rotate(${num(at('orb', 'rot', t, 0))} 100 100)`,
      'un.transform': `rotate(${num(at('un', 'rot', t, 0))} 100 100)`,
      'b0.offset': num(at('b0', 'off', t, 0)),
      'b0.opacity': num(at('b0', 'o', t, 1)),
      'hl.transform': `rotate(${num(at('hl', 'rot', t, 0))} 100 100)`,
      'hl.opacity': num(at('hl', 'o', t, 0)),
      'rip.stroke': ripStroke,
      'rip.opacity': num(at('r0', 'o', t, 0)),
      'rip.transform': self(at('r0', 'sc', t, 1)),
      'bob.transform': `translate(${num(at('bob', 'tx', t, 0))} ${num(at('bob', 'ty', t, 0))})`,
      'pl.fill': plFill,
      'pl.opacity': num(at('pl', 'o', t, 1)),
      'pl.transform': self(at('pl', 'sc', t, 1)),
    };
    return slots.map((s) => (s.startsWith('stop') ? stops[+s.slice(4) - 1] : value[s]));
  });
}

const themes = Object.fromEntries(
  Object.keys(THEMES).map((theme) => [
    theme,
    { statics: {}, frames: Object.fromEntries(names.map((s) => [s, vectorFrames(s, theme)])) },
  ]),
);
const states = Object.fromEntries(names.map((s) => [s, { fps: STATES[s].fps, frames: themes.graphite.frames[s].length, loop: STATES[s].loop }]));

// ---- the pixel fallback: the generator's shapes on the terminal's grid --------

// The design's raster, unchanged, so every pixel sits where <orr-logo type="pixel"> puts it: a
// 20 x 20 grid over the 200 box, a pixel being what most of its subsamples show, or transparent
// under 40 %. Only the crop is ours: the mark is 14 x 14 and its motion stays in these 16 x 16.
// The fine frames are the same at twice the grid, as <orr-logo type="pixel" grid="40">.
const SUB = 4;
function raster(layers, dx, theme, grid, crop) {
  const cell = 200 / grid;
  const rows = [];
  for (let gy = 0; gy < grid; gy++) {
    const row = [];
    for (let gx = 0; gx < grid; gx++) {
      const votes = new Map();
      const [cx, cy] = [(gx + 0.5) * cell, (gy + 0.5) * cell];
      for (let j = 0; j < SUB; j++) {
        for (let i = 0; i < SUB; i++) {
          const x = (gx + (i + 0.5) / SUB) * cell - dx;
          const y = (gy + (j + 0.5) / SUB) * cell;
          let key = null;
          for (const [shape, col, al] of layers) {
            if (shape(x, y)) key = blend(colour(typeof col === 'function' ? col(cx, cy) : col, theme), Math.round(al * 100) / 100, BG[theme]);
          }
          votes.set(key, (votes.get(key) ?? 0) + 1);
        }
      }
      let [best, most] = [null, 0];
      for (const [k, v] of votes) if (k !== null && v > most) [best, most] = [k, v];
      row.push(most >= SUB * SUB * 0.4 ? best : null);
    }
    rows.push(row.slice(...crop));
  }
  return rows.slice(...crop);
}

const pixelSet = (stateNames, grid, crop) => {
  const set = { size: crop[1] - crop[0], themes: {} };
  for (const [theme, light] of Object.entries(THEMES)) {
    set.themes[theme] = {};
    for (const state of stateNames) {
      const { design } = STATES[state];
      const [N, D] = TIMING_O[`monogram/${design}`] ?? TIMING[design];
      const palette = [];
      const frames = [];
      for (let i = 0; i < N; i++) {
        const [layers, dx] = shapes.monogram(design, i / N, light);
        frames.push(
          raster(layers.filter(Boolean), dx, theme, grid, crop).map((row) =>
            row
              .map((c) => {
                if (c === null) return '.';
                let j = palette.indexOf(c);
                if (j < 0) j = palette.push(c) - 1;
                return String.fromCharCode(97 + j);
              })
              .join(''),
          ),
        );
      }
      set.themes[theme][state] = { fps: +(N / D).toFixed(3), palette, frames };
    }
  }
  return set;
};
const pixel = pixelSet(names, 20, [2, 18]);
const pixelFine = pixelSet(['static', 'loading', 'error'], 40, [4, 36]);

// ---- glyphs ------------------------------------------------------------------
// One round dot, growing and shrinking like a signal, for the states that work;
// the same dot held still for the states that rest (decision 0121). The client
// colours it by state.
const SIGNAL = ['·', '•', '●', '◉', '●', '•'];
const glyphs = {
  static: { ms: 1000, frames: ['◉'] },
  idle: { ms: 1000, frames: ['◉'] },
  loading: { ms: 140, frames: SIGNAL },
  thinking: { ms: 140, frames: SIGNAL },
  executing: { ms: 140, frames: SIGNAL },
  waiting: { ms: 280, frames: SIGNAL },
  done: { ms: 1000, frames: ['◉'] },
  error: { ms: 1000, frames: ['◉'] },
};

const def = { id: 'orrery', viewBox: VIEW, template, slots, themes, states, pixel, pixelFine, glyphs };
const text = JSON.stringify(def) + '\n';

if (process.argv.includes('--check')) {
  const have = fs.existsSync(target) ? fs.readFileSync(target, 'utf8') : '';
  if (have.replace(/\r\n/g, '\n') !== text) {
    console.error(`${path.relative(root, target)} is out of date with ${LOGO} and ui/styles/tokens.css. Run: node harness/clients/conformance/anim/generate.mjs`);
    process.exit(1);
  }
  console.log('orrery.anim.json matches the design');
} else {
  fs.mkdirSync(path.dirname(target), { recursive: true });
  fs.writeFileSync(target, text);
  console.log(`wrote ${path.relative(root, target)}: ${slots.length} slots, ${names.map((s) => `${s}x${states[s].frames}`).join(' ')}, ${(text.length / 1024).toFixed(0)} KiB`);
}
