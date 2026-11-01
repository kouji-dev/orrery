#!/usr/bin/env node
// Generates tokens.ts + tokens.json from tokens.css: every colour token, resolved to hex, for Graphite and Paper.
//   node scripts/gen-tokens.mjs           write both files
//   node scripts/gen-tokens.mjs --check   exit 1 when either file is stale (CI / pre-commit)
//
// Resolution follows the cascade on one element carrying data-theme="<theme>": every top-level rule whose selector
// list names :root, [data-theme] or that theme (either name) applies in source order; var() is then substituted
// with the final values and colour functions (hex, rgb[a], color-mix in oklch, transparent/black/white) are
// evaluated. Values that are not a single colour (sizes, shadows, rings, fonts, `--accent-rgb`) are left out.
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const THEMES = { graphite: ['graphite', 'orrery'], paper: ['paper', 'orrery-light'] };

// ── CSS: top-level rules ─────────────────────────────────────────────────────────────────────────────────────
function topLevelRules(css) {
  const src = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const rules = [];
  let i = 0;
  while (i < src.length) {
    const open = src.indexOf('{', i);
    if (open < 0) break;
    const prelude = src.slice(i, open).trim();
    let depth = 1, j = open + 1;
    while (j < src.length && depth) { if (src[j] === '{') depth++; else if (src[j] === '}') depth--; j++; }
    const body = src.slice(open + 1, j - 1);
    // a statement at-rule (@import …;) before the prelude would glue onto it; keep only the last statement
    const sel = prelude.slice(prelude.lastIndexOf(';') + 1).trim();
    if (!sel.startsWith('@')) rules.push({ selectors: sel.split(',').map((s) => s.trim()), body });
    i = j;
  }
  return rules;
}

function declarations(body) {
  const out = [];
  let depth = 0, start = 0;
  for (let k = 0; k <= body.length; k++) {
    const ch = body[k];
    if (ch === '(') depth++;
    else if (ch === ')') depth--;
    else if ((ch === ';' && depth === 0) || k === body.length) {
      const decl = body.slice(start, k).trim();
      start = k + 1;
      const colon = decl.indexOf(':');
      if (colon > 0 && decl.startsWith('--')) out.push([decl.slice(2, colon).trim(), decl.slice(colon + 1).trim()]);
    }
  }
  return out;
}

function matches(selector, names) {
  if (selector === ':root' || selector === '[data-theme]') return true;
  const m = /^\[data-theme="([^"]+)"\]$/.exec(selector);
  return !!m && names.includes(m[1]);
}

function declaredValues(rules, names) {
  const map = new Map();
  for (const r of rules) {
    if (!r.selectors.some((s) => matches(s, names))) continue;
    for (const [k, v] of declarations(r.body)) { map.delete(k); map.set(k, v); }
  }
  return map;
}

// ── var() substitution ───────────────────────────────────────────────────────────────────────────────────────
function splitTopLevel(s, sep = ',') {
  const parts = [];
  let depth = 0, start = 0;
  for (let k = 0; k < s.length; k++) {
    if (s[k] === '(') depth++;
    else if (s[k] === ')') depth--;
    else if (s[k] === sep && depth === 0) { parts.push(s.slice(start, k)); start = k + 1; }
  }
  parts.push(s.slice(start));
  return parts.map((p) => p.trim());
}

function substitute(value, map, stack = []) {
  let out = '';
  let k = 0;
  while (k < value.length) {
    const at = value.indexOf('var(', k);
    if (at < 0) { out += value.slice(k); break; }
    out += value.slice(k, at);
    let depth = 1, j = at + 4;
    while (j < value.length && depth) { if (value[j] === '(') depth++; else if (value[j] === ')') depth--; j++; }
    const [ref, ...fb] = splitTopLevel(value.slice(at + 4, j - 1));
    const name = ref.replace(/^--/, '');
    if (stack.includes(name)) throw new Error('var() cycle: ' + [...stack, name].join(' -> '));
    if (map.has(name)) out += substitute(map.get(name), map, [...stack, name]);
    else if (fb.length) out += substitute(fb.join(','), map, stack);
    else return null; // unresolvable
    k = j;
  }
  return out;
}

// ── colour ───────────────────────────────────────────────────────────────────────────────────────────────────
const NAMED = { transparent: [0, 0, 0, 0], black: [0, 0, 0, 1], white: [1, 1, 1, 1] };

function parseColor(raw) {
  const s = raw.trim().toLowerCase();
  if (s in NAMED) return NAMED[s];
  let m = /^#([0-9a-f]{3,8})$/.exec(s);
  if (m) {
    let h = m[1];
    if (h.length === 3 || h.length === 4) h = [...h].map((c) => c + c).join('');
    if (h.length !== 6 && h.length !== 8) return null;
    const n = (i) => parseInt(h.slice(i, i + 2), 16) / 255;
    return [n(0), n(2), n(4), h.length === 8 ? n(6) : 1];
  }
  m = /^rgba?\((.*)\)$/.exec(s);
  if (m) {
    const parts = m[1].includes(',') ? m[1].split(',') : m[1].replace('/', ' ').split(/\s+/);
    const nums = parts.map((p) => p.trim()).filter(Boolean);
    if (nums.length < 3) return null;
    const ch = (p) => (p.endsWith('%') ? parseFloat(p) / 100 : parseFloat(p) / 255);
    const a = nums[3] === undefined ? 1 : nums[3].endsWith('%') ? parseFloat(nums[3]) / 100 : parseFloat(nums[3]);
    const c = [ch(nums[0]), ch(nums[1]), ch(nums[2]), a];
    return c.some((x) => Number.isNaN(x)) ? null : c;
  }
  m = /^color-mix\((.*)\)$/.exec(s);
  if (m) return colorMix(m[1]);
  return null;
}

function colorMix(args) {
  const [space, a, b] = splitTopLevel(args);
  if (space !== 'in oklch' || !a || !b) return null;
  const part = (p) => {
    const pm = /\s(\d+(?:\.\d+)?)%$/.exec(p) || /^(\d+(?:\.\d+)?)%\s/.exec(p);
    const color = pm ? p.replace(pm[0], ' ').trim() : p;
    return { c: parseColor(color), p: pm ? parseFloat(pm[1]) / 100 : null };
  };
  const A = part(a), B = part(b);
  if (!A.c || !B.c) return null;
  let p1 = A.p, p2 = B.p;
  if (p1 === null && p2 === null) { p1 = 0.5; p2 = 0.5; }
  else if (p1 === null) p1 = 1 - p2;
  else if (p2 === null) p2 = 1 - p1;
  const sum = p1 + p2;
  if (sum <= 0) return null;
  const alphaMult = sum < 1 ? sum : 1;
  p1 /= sum; p2 /= sum;
  const x = toOklch(A.c), y = toOklch(B.c);
  let h1 = x.h, h2 = y.h;
  if (Number.isNaN(h1)) h1 = h2;
  if (Number.isNaN(h2)) h2 = h1;
  const alpha = x.a * p1 + y.a * p2;
  let L = 0, C = 0, H = 0;
  if (alpha > 0) {
    L = (x.l * x.a * p1 + y.l * y.a * p2) / alpha;
    C = (x.c * x.a * p1 + y.c * y.a * p2) / alpha;
  }
  if (!Number.isNaN(h1)) {
    let d = h2 - h1;
    if (d > 180) d -= 360; else if (d < -180) d += 360; // shorter hue
    H = (h1 + d * p2 + 360) % 360;
  }
  return fromOklch(L, C, H, alpha * alphaMult);
}

const toLin = (v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
const toGam = (v) => (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055);

function toOklch([r, g, b, a]) {
  const R = toLin(r), G = toLin(g), B = toLin(b);
  const l = Math.cbrt(0.4122214708 * R + 0.5363325363 * G + 0.0514459929 * B);
  const m = Math.cbrt(0.2119034982 * R + 0.6806995451 * G + 0.1073969566 * B);
  const s = Math.cbrt(0.0883024619 * R + 0.2817188376 * G + 0.6299787005 * B);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const Bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  const C = Math.hypot(A, Bb);
  // a transparent or achromatic colour has a powerless (missing) hue
  const h = a === 0 || C < 1e-4 ? NaN : (Math.atan2(Bb, A) * 180 / Math.PI + 360) % 360;
  return { l: a === 0 ? 0 : L, c: a === 0 ? 0 : C, h, a };
}

function fromOklch(L, C, H, alpha) {
  const hr = (H * Math.PI) / 180;
  const A = C * Math.cos(hr), B = C * Math.sin(hr);
  const l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3;
  const m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3;
  const s = (L - 0.0894841775 * A - 1.291485548 * B) ** 3;
  const R = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
  const G = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
  const Bl = -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s;
  const clamp = (v) => Math.min(1, Math.max(0, v));
  return [clamp(toGam(R)), clamp(toGam(G)), clamp(toGam(Bl)), clamp(alpha)];
}

function hex([r, g, b, a]) {
  const h = (v) => Math.round(v * 255).toString(16).padStart(2, '0');
  return '#' + h(r) + h(g) + h(b) + (a >= 0.9995 ? '' : h(a));
}

// ── generate ─────────────────────────────────────────────────────────────────────────────────────────────────
export function resolveThemes(css) {
  const rules = topLevelRules(css);
  const out = {};
  for (const [theme, names] of Object.entries(THEMES)) {
    const map = declaredValues(rules, names);
    const colors = {};
    for (const name of map.keys()) {
      const value = substitute(map.get(name), map);
      const c = value === null ? null : parseColor(value);
      if (c) colors[name] = hex(c);
    }
    out[theme] = colors;
  }
  // every theme exposes the same names
  const names = Object.keys(out.graphite);
  for (const [theme, colors] of Object.entries(out)) {
    const missing = names.filter((n) => !(n in colors)).concat(Object.keys(colors).filter((n) => !names.includes(n)));
    if (missing.length) throw new Error(`theme ${theme} differs from graphite in: ${missing.join(', ')}`);
  }
  return out;
}

function render(themes) {
  const json = JSON.stringify(themes, null, 2) + '\n';
  const obj = (o) => '{\n' + Object.entries(o).map(([k, v]) => `  ${JSON.stringify(k)}: ${JSON.stringify(v)},`).join('\n') + '\n}';
  const ts =
    '// GENERATED by scripts/gen-tokens.mjs from tokens.css. Do not edit: change tokens.css, then `pnpm -C ui/styles gen`.\n' +
    '// Every colour token resolved to hex (#rrggbb, or #rrggbbaa when translucent), per theme. For clients that\n' +
    '// cannot read CSS variables: Ink / ratatui, Monaco themes, canvas and SVG drawing.\n\n' +
    `export const graphite = ${obj(themes.graphite)} as const;\n\n` +
    `export const paper = ${obj(themes.paper)} as const satisfies Record<TokenName, string>;\n\n` +
    'export const tokens = { graphite, paper } as const;\n\n' +
    '/** A theme name as tokens.ts knows it (data-theme also accepts "orrery" / "orrery-light"). */\n' +
    'export type ThemeName = keyof typeof tokens;\n' +
    '/** A colour token, without the leading `--`. */\n' +
    'export type TokenName = keyof typeof graphite;\n\n' +
    '/** The resolved colour of `name` in `theme`. */\n' +
    'export function tokenColor(name: TokenName, theme: ThemeName = \'graphite\'): string {\n' +
    '  return tokens[theme][name];\n' +
    '}\n\n' +
    '/** Maps a data-theme value (either naming scheme) to its ThemeName; unknown values are Graphite. */\n' +
    'export function themeName(dataTheme: string | null | undefined): ThemeName {\n' +
    '  return dataTheme === \'paper\' || dataTheme === \'orrery-light\' ? \'paper\' : \'graphite\';\n' +
    '}\n';
  return { 'tokens.json': json, 'tokens.ts': ts };
}

const isMain = process.argv[1] && fileURLToPath(import.meta.url) === join(process.argv[1]);
if (isMain) {
  const check = process.argv.includes('--check');
  const files = render(resolveThemes(readFileSync(join(root, 'tokens.css'), 'utf8')));
  const norm = (s) => s.replace(/\r\n/g, '\n');
  let stale = [];
  for (const [file, content] of Object.entries(files)) {
    const path = join(root, file);
    if (check) {
      let cur = '';
      try { cur = readFileSync(path, 'utf8'); } catch { /* missing = stale */ }
      if (norm(cur) !== content) stale.push(file);
    } else writeFileSync(path, content);
  }
  if (check && stale.length) {
    console.error(`@getorrery/styles: ${stale.join(', ')} out of date with tokens.css. Run: pnpm -C ui/styles gen`);
    process.exit(1);
  }
  const n = Object.keys(JSON.parse(files['tokens.json']).graphite).length;
  console.log(check ? `tokens.ts / tokens.json up to date (${n} colour tokens per theme)` : `wrote tokens.ts + tokens.json (${n} colour tokens per theme)`);
}
