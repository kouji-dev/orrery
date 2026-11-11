#!/usr/bin/env node
// design/design-system/tokens.css (the @getorrery/styles mirror) → design/design-system/tokens.json, the list the
// Design System artifact and a Claude Design canvas read for the Theme menu, colour pickers and text styles.
//   node scripts/design/tokens-json.mjs           write
//   node scripts/design/tokens-json.mjs --check   exit 1 when tokens.json is stale
// ui/styles/scripts/sync-design.mjs runs it after copying tokens.css.
//
// What goes in, and what stays out:
// - Colours: themes graphite (first: the default, also :root) and paper. Only literal values (#hex, rgb[a]()):
//   a token whose value is var() or color-mix() is left out, in either theme.
// - Spacing: --sp-1..11 at regular density (their @property initial-value); radius: --r-* with a literal length.
// - Type: the families (--font-ui, --font-mono, --font-brand, var() expanded) and the type roles and ramp, as styles.
// - tokens.css stays hand-written: ds-install.mjs only rewrites a tokens.css whose first line says "generated".
// - tokensRest(): tokens.css minus what tokens.json holds. A Design System card gets its tokens COMPILED from
//   tokens.json, never from tokens.css, so every token left out above (var(), color-mix(), sizes, weights, shadows,
//   density) is undefined there: the rest is a part of components/bundle.css, which a card does load.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const SRC = path.join(root, 'design/design-system/tokens.css');
const OUT = path.join(root, 'design/design-system/tokens.json');

const COLOUR = /^(#[0-9a-f]{3,8}|rgba?\([\d\s.,%]+\))$/i;
// What a token is for, where its group comment in tokens.css doesn't say it (the README's surface roles).
const USAGE = {
  bg: 'Main content ground.',
  panel: 'Topbar, sidebar, status bar, cards, dialogs and sheets.',
  'panel-2': 'Inputs, hovers and code in text.',
  'panel-3': 'Recessed rows and hovered rows.',
  elev: 'Popovers, menus, toasts and tooltips.',
  'elev-hover': 'Hover on an elev surface.',
  hair: 'Hairline borders and dividers.',
  'hair-2': 'Stronger borders: dialogs, inputs, table headers.',
  'bg-grid': 'The faint grid drawn on the ground.',
  ink: 'Body text on every surface.',
  'ink-2': 'Secondary text.',
  'ink-3': 'Captions, hints and idle states.',
  'ink-4': 'Non-text and disabled only: never body text.',
  well: 'Code wells: commands and tool output.',
  scrim: 'The scrim behind a dialog or sheet.',
  scan: 'Scan lines over a terminal or boot screen.',
  'desk-1': 'Desk behind a framed artboard, top.',
  'desk-2': 'Desk behind a framed artboard, bottom.',
  'code-add-ink': 'Added text in a diff.',
  'code-del-ink': 'Removed text in a diff.',
  'on-solid': 'Text on a solid semantic fill.',
  'term-bg': 'Terminal ground.',
  'term-body': 'Terminal body text.',
};
const sentence = (s) => { s = s.trim().replace(/\s+/g, ' '); return s ? s[0].toUpperCase() + s.slice(1) + (/[.!?]$/.test(s) ? '' : '.') : ''; };

export function tokensJson(css) {
  css = css.replace(/\r\n/g, '\n');
  const initial = {};
  for (const [, n, v] of css.matchAll(/@property --([\w-]+)\s*\{[^}]*initial-value:\s*([^;]+);/g)) initial[n] = v.trim();
  const tokens = new Map();   // name → { root, graphite, paper, group, note }
  const at = (n) => tokens.get(n) ?? tokens.set(n, {}).get(n);
  for (const [, sel, body] of css.replace(/@property[^}]*\}/g, '').matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const sels = sel.replace(/\/\*[\s\S]*?\*\//g, '').split(',').map((s) => s.trim());
    const theme = sels.includes('[data-theme="paper"]') ? 'paper'
      : sels.includes('[data-theme="graphite"]') ? 'graphite' : sels.includes(':root') ? 'root' : null;
    if (!theme) continue;
    let group = '';
    for (const m of body.matchAll(/\/\*([\s\S]*?)\*\/|--([\w-]+)\s*:\s*([^;]+);([ \t]*\/\*([\s\S]*?)\*\/)?/g)) {
      if (m[1] !== undefined) { group = m[1]; continue; }
      const t = at(m[2]);
      if (t[theme] === undefined) t[theme] = m[3].trim();
      if (theme === 'root' && t.root === m[3].trim()) { t.group ??= group; if (m[5]) t.note ??= m[5]; }
      if (theme !== 'root') t.group ??= group;
    }
  }
  const val = (n) => { const t = tokens.get(n); return t && (t.root ?? t.graphite); };
  const expand = (v) => v.replace(/var\(--([\w-]+)\)/g, (_, n) => expand(val(n) ?? ''));
  const usage = (n, t, fallback) => USAGE[n] ?? (sentence(t.note ?? '') || sentence(t.group ?? '') || fallback);

  const colour = [];
  for (const [n, t] of tokens) {
    const g = t.graphite ?? t.root, p = t.paper ?? g;
    if (!g || !COLOUR.test(g) || !COLOUR.test(p)) continue;
    colour.push({ name: n, value: g === p ? g : { graphite: g, paper: p }, usage: usage(n, t, 'Colour.') });
  }
  const px = (n) => initial[n] ?? /calc\(([\d.]+px)/.exec(val(n) ?? '')?.[1];
  const spacing = [...tokens.keys()].filter((n) => /^sp-\d+$/.test(n)).map((n) => ({ name: n, value: px(n),
    usage: `Spacing step ${n.slice(3)}: ${px(n)} at regular density, scaled by data-density.` }));
  const radius = [...tokens.keys()].filter((n) => /^r-/.test(n) && /^\d+px$/.test(val(n))).map((n) => ({ name: n, value: val(n),
    usage: usage(n, tokens.get(n), 'Corner radius.').replace(/^Radii \(fixed, not density-scaled\)\.$/, 'Corner radius, fixed at every density.') }));
  const families = Object.fromEntries(['ui', 'mono', 'brand'].filter((f) => val('font-' + f)).map((f) => [f, expand(val('font-' + f))]));
  const size = (n) => { const v = val(n); return v?.startsWith('var(') ? size(v.slice(6, -1)) : px(n); };
  // sizes only: tokens.css pairs no size with a weight or line height (the weights are --fw-*), except code
  const style = (n, use) => ({ name: n, fontSize: size(n), usage: use });
  const groups = [
    { name: 'Roles', family: 'ui', styles: [
      style('fs-body', 'Body copy and controls.'),
      style('fs-label', 'Labels and buttons.'),
      style('fs-meta', 'Meta lines: paths, times, counts.'),
      style('fs-badge', 'Badges and tags.'),
      style('fs-micro', 'The smallest text: keyboard hints, micro labels.'),
    ] },
    { name: 'Ramp', family: 'ui', styles: ['fs-sm', 'fs-md', 'fs-lg', 'fs-xl', 'fs-2xl', 'fs-display'].map((n) =>
      style(n, `Type ramp step ${n.slice(3)}: headings and titles.`)) },
    { name: 'Code', family: 'mono', styles: [{ ...style('fs-code', 'Code, commands and terminal text.'), lineHeight: '18px' }] },
  ].map((g) => ({ ...g, styles: g.styles.filter((s) => s.fontSize) }));

  // self-check: a parse that lost a theme or a list fails here, not on the canvas
  const bg = colour.find((t) => t.name === 'bg');
  if (!bg || typeof bg.value !== 'object' || !COLOUR.test(bg.value.paper) || !spacing.length || !radius.length || !families.ui)
    throw new Error('tokens-json: tokens.css did not parse as expected (bg in both themes, --sp-*, --r-*, --font-ui). Check its layout.');
  if (colour.some((t) => JSON.stringify(t.value).includes('var(') || JSON.stringify(t.value).includes('color-mix'))) throw new Error('tokens-json: a non-literal colour got through');
  return {
    name: 'Orrery',
    version: 1,
    // the names say dark and light: the Design System page reads a theme as dark only when its NAME has 'dark' or
    // 'night', then pairs it with the reader's mode and paints a ground when they differ. Unnamed, Graphite drew on a light page.
    color: { themes: [{ id: 'graphite', name: 'Graphite (dark)' }, { id: 'paper', name: 'Paper (light)' }], tokens: colour },
    type: { fonts: [], families, groups },
    spacing: { tokens: spacing },
    radius: { tokens: radius },
  };
}

// tokens.css without the declarations tokens.json holds as the same literal (the colours and the radii): one source
// for those, so a value edited on the Design System page wins. Spacing stays (density-scaled), and so do the fonts.
export function tokensRest(css, json = tokensJson(css)) {
  const held = new Set([...json.color.tokens, ...json.radius.tokens].map((t) => t.name));
  const rest = css.replace(/\r\n/g, '\n').replace(/--([\w-]+)\s*:[^;{}]+;[ \t]*/g, (m, n) => (held.has(n) ? '' : m))
    .replace(/^[ \t]+$/gm, '').replace(/\n{3,}/g, '\n\n');
  return'/* The tokens tokens.json cannot hold: generated from tokens.css (pnpm -C ui/styles sync-design), do not edit. */\n' + rest.replace(/^\/\*[\s\S]*?\*\/\n/, '');
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const want = JSON.stringify(tokensJson(fs.readFileSync(SRC, 'utf8')), null, 2) + '\n';
  if (process.argv.includes('--check')) {
    const have = fs.existsSync(OUT) ? fs.readFileSync(OUT, 'utf8').replace(/\r\n/g, '\n') : '';
    if (have !== want) { console.error('design/design-system/tokens.json is stale. Run: node scripts/design/tokens-json.mjs'); process.exit(1); }
    console.log('design/design-system/tokens.json matches tokens.css');
  } else {
    fs.writeFileSync(OUT, want);
    console.log('wrote design/design-system/tokens.json');
  }
}
