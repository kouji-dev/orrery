#!/usr/bin/env node
// Generate the `orrery` animation definition (decision 0043, plan 38 task 1)
// from the design's own scripts:
//
//   harness/clients/conformance/anim/source/orrery-mark.js   the vector mark: run headless, each layer's
//                               attribute and style writes captured per frame
//   harness/clients/conformance/anim/source/orrery-pixel.js  the 13 px pixel mark: its frames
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
//   sizes     the design draws thicker strokes and no glow on small marks; the
//             first entry whose `below` (CSS px) exceeds the drawn size applies
//             (the last has no `below`) and supplies the `sw` and `filter` slots
//   themes    graphite | paper: `statics` (`defs`, `glow`, `glowOpacity`) and,
//             per state, `frames`: rows of values in `slots` order. Every colour
//             is resolved to #rrggbb; no CSS variable or color-mix is left.
//   states    per state: fps, frames (count), loop (repeat, or hold the last
//             frame), loopFrom (first frame of the repeat, default 0)
//   pixel     the fallback: per theme, per state, fps + palette + frames of rows
//             of palette keys (`.` transparent, `a`.. index the palette); the
//             13 px sprite with its 1 px margin, 15 x 15
//   glyphs    the last fallback: per state, a frame every `ms`
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../../..');
const target = path.join(root, 'harness/core/crates/orrery-client-host/assets/orrery.anim.json');
const read = (p) => fs.readFileSync(path.join(root, p), 'utf8');

// ---- a browser just big enough to build the mark and tick it -----------------

// Numbers the design computed, to three decimals: no frame needs more.
const tidy = (v) => String(v).replace(/-?\d+\.\d{4,}/g, (n) => String(+Number(n).toFixed(3)));

class El {
  constructor() {
    this.props = {};
    this.innerHTML = '';
    this.style = new Proxy({}, { set: (_, k, v) => ((this.props[k] = tidy(v)), true), get: (_, k) => this.props[k] });
  }
  setAttribute(k, v) {
    this.props[k] = tidy(v);
  }
  getAttribute(k) {
    return this.props[k] ?? null;
  }
  hasAttribute(k) {
    return k in this.props;
  }
  closest() {
    return null;
  }
  querySelector(sel) {
    this.kids ??= {};
    return (this.kids[sel] ??= new El());
  }
}

function load(file) {
  const window = {};
  let Class;
  const sandbox = {
    window,
    HTMLElement: El,
    customElements: { define: (_, c) => (Class = c) },
    matchMedia: () => ({ matches: false }),
    requestAnimationFrame: () => 0,
    performance: { now: () => 0 },
    document: { documentElement: {}, getElementById: () => null, createElement: () => new El(), head: { appendChild() {} } },
    MutationObserver: class {
      observe() {}
    },
  };
  vm.createContext(sandbox);
  vm.runInContext(read(file), sandbox, { filename: file });
  return { window, Class };
}

// ---- colours -----------------------------------------------------------------

const markSrc = read('harness/clients/conformance/anim/source/orrery-mark.js');
function themeVars(selector) {
  const at = markSrc.indexOf(selector + '{');
  const end = markSrc.indexOf('}', at);
  if (at < 0) throw new Error(`orrery-mark.js: no ${selector} block of --om-* variables`);
  const block = markSrc.slice(at, end);
  return Object.fromEntries([...block.matchAll(/--om-(\w+):([^;}]+)/g)].map((m) => [m[1], m[2].trim()]));
}
const VARS = { graphite: themeVars(':root,[data-theme=dark]'), paper: themeVars('[data-theme=light]') };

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
// color-mix(in oklch, a, b p%): b weighs p, a the rest; the hue takes the short way.
function mixOklch(a, b, p) {
  const [La, Aa, Ba] = toOklab(parseHex(a));
  const [Lb, Ab, Bb] = toOklab(parseHex(b));
  const [Ca, Cb] = [Math.hypot(Aa, Ba), Math.hypot(Ab, Bb)];
  let [ha, hb] = [Math.atan2(Ba, Aa), Math.atan2(Bb, Ab)];
  if (Ca < 2e-4) ha = hb;
  if (Cb < 2e-4) hb = ha;
  let d = hb - ha;
  if (d > Math.PI) d -= 2 * Math.PI;
  if (d < -Math.PI) d += 2 * Math.PI;
  const t = p / 100;
  const [L, C, h] = [La + (Lb - La) * t, Ca + (Cb - Ca) * t, ha + d * t];
  return fromOklab([L, C * Math.cos(h), C * Math.sin(h)]);
}

// A value the mark wrote, with every CSS variable and color-mix resolved.
function resolve(v, theme) {
  const vars = VARS[theme];
  const one = (s) => {
    const m = /^var\(--om-(\w+)\)$/.exec(s.trim());
    if (!m || !(m[1] in vars)) throw new Error(`orrery-mark.js: unresolved colour ${s}`);
    return vars[m[1]];
  };
  const mix = /^color-mix\(in oklch,\s*(var\([^)]*\)),\s*(var\([^)]*\))\s+(\d+)%\)$/.exec(v);
  if (mix) return mixOklch(one(mix[1]), one(mix[2]), +mix[3]);
  v = v.replace(/var\(--om-(\w+)\)/g, (_, k) => vars[k]);
  if (/color-mix|var\(/.test(v)) throw new Error(`orrery-mark.js: unresolved value ${v}`);
  return v.replace(/url\(#g\d+\)/g, 'url(#g)');
}

// ---- the vector mark ---------------------------------------------------------

const { Class: Mark, window: markWindow } = load('harness/clients/conformance/anim/source/orrery-mark.js');
// The mark draws its dashes in `pathLength="1000"` units, which resvg ignores:
// it reads them in user units. So every dash value is written in user units
// here, scaled by the path's real length, and `pathLength` is dropped.
const PATH_LEN = (() => {
  const pts = [...markWindow.OrreryMark.path.matchAll(/[ML]([\d.-]+) ([\d.-]+)/g)].map((m) => [+m[1], +m[2]]);
  let len = 0;
  for (let i = 1; i < pts.length; i++) len += Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]);
  return len + Math.hypot(pts[0][0] - pts.at(-1)[0], pts[0][1] - pts.at(-1)[1]);
})();
const DASH_KEYS = new Set(['stroke-dasharray', 'stroke-dashoffset']);
const toUserUnits = (v) =>
  v === 'none' ? v : String(v).split(/[\s,]+/).filter(Boolean).map((n) => +((+n * PATH_LEN) / 1000).toFixed(3)).join(' ');
const LAYERS = ['g', 'r', 's', 's2', 'c', 'h', 'n'];
// What an SVG attribute is when the design never set it.
const SVG_DEFAULT = { 'stroke-dasharray': 'none', 'stroke-dashoffset': '0', opacity: '1', transform: '', fill: 'none', stroke: 'none', cx: '0', cy: '0' };
const num = (v) => (typeof v === 'string' ? v : String(+Number(v).toFixed(3)));

function newMark(state, size) {
  const el = new Mark();
  el.setAttribute('state', state);
  el.setAttribute('size', size);
  el._build();
  el._apply();
  el._t0 = 0;
  return el;
}
const snap = (el) => Object.fromEntries(LAYERS.map((k) => [k, { ...el._E[k].props }]));

// The design's states: speed, how long one pass is, and whether it repeats.
// Frames are spread evenly over `duration`, so a loop is seamless to the frame.
// `error` shakes once, then blinks every 1.4 s: its repeat starts at 1.4 s.
// `thinking`'s core pulses every 1.3 s against a 2.4 s comet, which never
// meet: the pulse jumps at the seam.
const STATES = {
  idle: { fps: 8, duration: 3, loop: true },
  loading: { fps: 12, duration: 2.9, loop: true },
  thinking: { fps: 12, duration: 2.4, loop: true },
  executing: { fps: 12, duration: 1.1, loop: true },
  waiting: { fps: 8, duration: 8, loop: true },
  done: { fps: 12, duration: 2, loop: false },
  error: { fps: 10, duration: 2.8, loop: true, loopAt: 1.4 },
};
const names = Object.keys(STATES);

// Sample every state: per frame, every layer's properties as the design left them.
const sampled = {};
for (const [state, spec] of Object.entries(STATES)) {
  const el = newMark(state, 112);
  const n = Math.round(spec.duration * spec.fps);
  sampled[state] = { n, init: snap(el), frames: [] };
  for (let i = 0; i < n; i++) {
    el._tick((i * spec.duration * 1000) / n);
    sampled[state].frames.push(snap(el));
  }
}

// What _build wrote into the markup itself (`<circle class="n" r="3.4" …>`).
const written = {};
for (const m of newMark('idle', 112).innerHTML.matchAll(/<(?:g|circle|path) class="(\w+)"([^>]*?)\/?>/g)) {
  written[m[1]] = new Map([...m[2].matchAll(/([\w-]+)="([^"]*)"/g)].map((a) => [a[1], a[2]]));
}

// What varies is a slot; what does not is written into the template.
const valueOf = (state, f, layer, k) => {
  const v = sampled[state].frames[f][layer][k] ?? sampled[state].init[layer][k] ?? written[layer]?.get(k) ?? SVG_DEFAULT[k];
  if (v === undefined) throw new Error(`no default for ${layer}.${k}`);
  return DASH_KEYS.has(k) ? toUserUnits(v) : v;
};
const keys = Object.fromEntries(LAYERS.map((l) => [l, new Set()]));
for (const s of names) for (const fr of sampled[s].frames) for (const l of LAYERS) for (const k of Object.keys(fr[l])) keys[l].add(k);
const slots = [];
const staticValue = {};
for (const l of LAYERS) {
  for (const k of keys[l]) {
    if (k === 'stroke-width') continue;
    const seen = new Set();
    for (const s of names) for (let f = 0; f < sampled[s].n; f++) for (const th of Object.keys(VARS)) seen.add(resolve(valueOf(s, f, l, k), th));
    if (seen.size > 1) slots.push(`${l}.${k}`);
    else staticValue[`${l}.${k}`] = [...seen][0];
  }
}

// The template: the mark's own markup, its changing attributes as slots.
const built = newMark('idle', 112);
const markup = built.innerHTML;
const svgOpen = /^<svg viewBox="([^"]+)"/.exec(markup);
if (!svgOpen) throw new Error('orrery-mark.js: _build no longer writes <svg viewBox=…>');
const viewBox = svgOpen[1].split(' ').map(Number);
const inner = /<g class="g">[\s\S]*<\/g>(?=<\/svg>)/.exec(markup)?.[0];
if (!inner) throw new Error('orrery-mark.js: _build no longer writes <g class="g">…</g>');
const STROKED = new Set(['r', 's', 's2']);
const body = inner.replace(/<(g|circle|path) class="(\w+)"([^>]*?)(\/?)>/g, (_, tag, cls, rest, close) => {
  const attrs = new Map([...rest.matchAll(/([\w-]+)="([^"]*)"/g)].map((m) => [m[1], m[2]]));
  attrs.delete('pathLength');
  for (const k of keys[cls]) {
    if (k === 'stroke-width') continue;
    const full = `${cls}.${k}`;
    attrs.set(k, slots.includes(full) ? `{{${full}}}` : staticValue[full]);
  }
  if (STROKED.has(cls)) attrs.set('stroke-width', '{{sw}}');
  const out = [...attrs].filter(([, v]) => v !== '').map(([k, v]) => ` ${k}="${v}"`).join('');
  return `<${tag}${out}${close}>`;
});
const template =
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${viewBox.join(' ')}" fill="none">` +
  `<defs>{{defs}}<filter id="glow" x="-40%" y="-40%" width="180%" height="180%">` +
  `<feDropShadow dx="0" dy="0" stdDeviation="2.7" flood-color="{{glow}}" flood-opacity="{{glowOpacity}}"/></filter></defs>` +
  `<g {{filter}}>${body}</g></svg>`;

// Strokes are thicker and the glow is off on small marks (_apply, by size).
const probes = [16, 32, 64, 112].map((px) => {
  const el = newMark('idle', px);
  const glow = el._E.svg.props.filter;
  return { sw: el._E.r.props['stroke-width'], glow: !!glow && glow !== 'none' };
});
const BELOW = [24, 40, 80];
const sizes = probes.map((p, i) => ({
  ...(i < BELOW.length ? { below: BELOW[i] } : {}),
  statics: { sw: String(p.sw), filter: p.glow ? 'filter="url(#glow)"' : '' },
}));

// The gradient and glow, per theme.
const gradSource = built._E.defs.innerHTML;
const themes = {};
for (const th of Object.keys(VARS)) {
  const glow = /rgba\((\d+),\s*(\d+),\s*(\d+),\s*([\d.]+)\)/.exec(VARS[th].glow);
  themes[th] = {
    statics: {
      defs: resolve(gradSource, th).replace(/id="g\d+"/, 'id="g"'),
      glow: '#' + [1, 2, 3].map((i) => hex2(+glow[i])).join(''),
      glowOpacity: glow[4],
    },
    frames: {},
  };
  for (const s of names) {
    themes[th].frames[s] = Array.from({ length: sampled[s].n }, (_, f) =>
      slots.map((slot) => {
        const [l, ...k] = slot.split('.');
        return num(resolve(valueOf(s, f, l, k.join('.')), th));
      }),
    );
  }
}
const states = Object.fromEntries(
  names.map((s) => {
    const sp = STATES[s];
    const o = { fps: sp.fps, frames: sampled[s].n, loop: sp.loop };
    if (sp.loopAt) o.loopFrom = Math.round((sp.loopAt * sampled[s].n) / sp.duration);
    return [s, o];
  }),
);
if (!/id="g"/.test(themes.graphite.statics.defs)) throw new Error('orrery-mark.js: the gradient no longer has an id');

// ---- the pixel fallback ------------------------------------------------------

const { window: pw } = load('harness/clients/conformance/anim/source/orrery-pixel.js');
const OP = pw.OrreryPixel;
const SIZE = 13;
const pixel = { size: SIZE + 2, themes: {} };
for (const [th, key] of [['graphite', 'dark'], ['paper', 'light']]) {
  pixel.themes[th] = {};
  for (const st of OP.states) {
    const palette = [];
    const frames = [];
    for (let i = 0; i < st.n; i++) {
      frames.push(
        OP.frame(st.k, SIZE, i, key).map((row) =>
          row
            .map((c) => {
              if (!c) return '.';
              let j = palette.indexOf(c);
              if (j < 0) j = palette.push(c) - 1;
              return String.fromCharCode(97 + j);
            })
            .join(''),
        ),
      );
    }
    pixel.themes[th][st.k] = { fps: st.fps, palette, frames };
  }
}
for (const s of names) if (!pixel.themes.graphite[s]) throw new Error(`orrery-pixel.js has no ${s} state`);

// ---- glyphs ------------------------------------------------------------------
// The design's spinner (`·✢✳∗✻✽` at 140 ms) for the states that work; a still
// glyph for the states that rest (the thread's own ✻ and ✗).
const SPIN = ['·', '✢', '✳', '∗', '✻', '✽'];
const glyphs = {
  idle: { ms: 1000, frames: ['✻'] },
  loading: { ms: 140, frames: SPIN },
  thinking: { ms: 140, frames: SPIN },
  executing: { ms: 140, frames: SPIN },
  waiting: { ms: 800, frames: ['✢', '·'] },
  done: { ms: 1000, frames: ['✻'] },
  error: { ms: 1000, frames: ['✗'] },
};

const def = { id: 'orrery', viewBox, template, slots, sizes, themes, states, pixel, glyphs };
const text = JSON.stringify(def) + '\n';

if (process.argv.includes('--check')) {
  const have = fs.existsSync(target) ? fs.readFileSync(target, 'utf8') : '';
  if (have.replace(/\r\n/g, '\n') !== text) {
    console.error(`${path.relative(root, target)} is out of date with harness/clients/conformance/anim/source/orrery-mark.js and orrery-pixel.js. Run: node harness/clients/conformance/anim/generate.mjs`);
    process.exit(1);
  }
  console.log('orrery.anim.json matches the design');
} else {
  fs.mkdirSync(path.dirname(target), { recursive: true });
  fs.writeFileSync(target, text);
  console.log(`wrote ${path.relative(root, target)}: ${slots.length} slots, ${names.map((s) => `${s}x${sampled[s].n}`).join(' ')}, ${(text.length / 1024).toFixed(0)} KiB`);
}
