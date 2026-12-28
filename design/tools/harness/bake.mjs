#!/usr/bin/env node
// Bake the open-UI boards (plans 41 and 42: designed, not built; plan 42 built kinds, drawn as orrery-cells draws them) from the design's TUI sheet.
//
//   node design/tools/harness/bake.mjs [--check] [File …]     (no argument: every board below)
//
// Loads design/harness/shared/tui-sheet.js and tui-sheet-next.js in a vm, as the conformance
// generator does, renders every state with the sheet's own renderer (TUI.html) and writes the
// board in the house layout: page head, state badges, node card, one block per state (80 cols in
// colour; the default also at 40 cols in colour and in mono). Screen boards are 1472 wide. No
// dependencies. Each board is one `<div data-theme="graphite" style="width: …">` inside a section
// of a condensed page: H1-* and H2-* in design/harness/harness-components.dc.html, HS-Screen-* in
// design/harness/harness.dc.html, in the section named by SECTION below. The bake replaces that
// board's div in place (found by its eyebrow, "List 1 · 31 · …", or as the section's only board)
// and adds any braille dot rule the page's helmet lacks; the rest of the page is left alone.
// --check writes nothing and exits 1 when a board on a page differs from what the sheet draws.
// Pages are static (kouji-design rules): no newline-only text between tags, since without the
// canvas runtime it would draw as a space.
//
// h is the board's min-height in px, measured from the baked board (its height in a screenshot
// with h = 0). Re-measure after changing a def.
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const design = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const ctx = { console, setInterval: () => 0, document: { querySelectorAll: () => [] } };
ctx.window = ctx;
vm.createContext(ctx);
for (const f of ['tui-sheet.js', 'tui-sheet-next.js']) vm.runInContext(fs.readFileSync(path.join(design, 'harness', 'shared', f), 'utf8'), ctx, { filename: f });
const T = ctx.TUI;

const badgeOf = (t) => '<span class="o-badge o-badge--attn">' + t + '</span>';
const P41 = badgeOf('designed · not built · plan 41'), P42 = badgeOf('designed · not built · plan 42'), P42S = badgeOf('plan 42 states · designed · not built');
const P43 = badgeOf('designed · not built · plan 43');
const B42 = '<span class="o-badge o-badge--add">built · plan 42</span>';
const B46 = '<span class="o-badge o-badge--add">built · plan 46</span>';
const B201 = '<span class="o-badge o-badge--add">built · decision 0201 (proposed)</span>';
const BOARDS = [
  ['H1-Chrome-31-pane', 'pane', 4113],
  ['H1-Chrome-32-band', 'band', 3038],
  ['H1-Content-28-chart', 'chart', 3773],
  ['H1-Content-29-raster', 'raster', 2186],
  ['H1-Content-30-image', 'image', 2478],
  ['H2-Feedback-37-placements', 'placements', 2957],
  ['HS-Screen-panes', 'panes', 867],
  ['HS-Screen-panes-narrow', 'panes-narrow', 867],
  // plan 42 (decisions 0091–0094): the catalog opened to extensions, built (W5.4); 22–26 keep their earlier states and gain plan 42 ones
  ['H1-Content-22-stack', 'stack', 2627, B42],
  ['H1-Content-23-list', 'list', 3244, B42],
  ['H1-Content-24-button', 'button', 2372, B42],
  ['H1-Content-25-command', 'command', 2221, B42],
  ['H1-Content-26-collapsible', 'collapsible', 2001, B42],
  ['H1-Content-33-box', 'box', 2986, B42],
  ['H1-Content-34-divider', 'divider', 1758, B42],
  ['H1-Content-35-tabs', 'tabs', 2075, B42],
  ['H1-Content-36-ci-watch', 'ci-watch', 6587, B42],
  ['H2-Input-38-keys', 'keys', 5980, B42],
  ['H2-Feedback-39-states', 'states', 4439, B42],
  // plan 42, built: each state is the kind's ratatui snapshot (orrery-cells draws it); rows 17–30 from the same code
  ['H1-Content-40-heading', 'heading', 2011, B42],
  ['H1-Content-41-text-spans', 'text-spans', 1212, B42],
  ['H1-Content-42-badge', 'badge', 1899, B42],
  ['H1-Content-43-callout', 'callout', 2042, B42],
  ['H1-Content-44-kv', 'kv', 1907, B42],
  ['H1-Content-45-link', 'link', 1315, B42],
  ['H1-Content-46-code', 'code', 1792, B42],
  ['H1-Content-47-table', 'table42', 1624, B42],
  ['H1-Content-48-tree', 'tree42', 1455, B42],
  ['H1-Content-49-stream', 'stream42', 1344, B42],
  ['H1-Content-50-stat', 'stat', 1963, B42],
  ['H1-Content-51-files', 'files', 1749, B42],
  ['H1-Content-52-form', 'form42', 1769, B42],
  ['H1-Content-53-textarea', 'textarea', 2545, B42],
  ['H1-Content-54-task-pipeline', 'task-pipeline', 1535, B42],
  ['H1-Content-55-own-client', 'own-client', 2173, B42],
  ['H1-Chrome-56-band-panels', 'band-panels', 3390, B42],
  // plan 43 (decisions 0098, 0100): one list, batches, updates; designed, not built. Board 41: the first start as built (0103, 0105, plan 46 step 10)
  ['H2-Sessions-40-extensions-manage', 'ext-manage', 27229, P43],
  ['H2-Feedback-38-ext-updates', 'ext-updates', 5460, P43],
  ['H2-Sessions-41-required-roles', 'required-roles', 4700, B46],
  ['H2-Sessions-42-run-until', 'run-until', 1979, B201],
];

const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
let MARK; // the board's not-built badge, set per board below
const STD = ['default', 'focused', 'loading', 'empty', 'error', 'disabled'];
const label = (s) => (s === 'loading' ? 'loading / streaming' : s);

// Box drawing, block elements and braille are drawn, not typed (Harness-00's .bx technique): web
// JetBrains Mono has none of them, and a fallback font's advance breaks the grid. Any other glyph
// is a 1ch .g cell already (TUI.html).
const BX = {
  '─': 'h', '━': 'h hv', '┄': 'h ds', '│': 'v', '┃': 'v hv', '┆': 'v ds', '┤': 'vl',
  '╭': 'tl rd', '╮': 'tr rd', '╰': 'bl rd', '╯': 'br rd', '┌': 'tl', '┐': 'tr', '└': 'bl', '┘': 'br',
  '┏': 'tl hv', '┓': 'tr hv', '┗': 'bl hv', '┛': 'br hv',
};
const BK = { '█': '', '▀': 'background-size:100% 50%;background-position:top', '▐': 'background-size:50% 100%;background-position:right', '░': 'background:radial-gradient(currentColor .8px,transparent 1px) 0 0/3px 3px', '▒': 'background:repeating-conic-gradient(currentColor 0 25%,transparent 0 50%) 0 0/2px 2px', '▓': 'background:radial-gradient(transparent .8px,currentColor 1px) 0 0/3px 3px' };
for (let i = 1; i < 8; i++) {
  BK[' ▏▎▍▌▋▊▉'[i]] = 'background-size:' + i * 12.5 + '% 100%';
  BK[' ▁▂▃▄▅▆▇'[i]] = 'background-size:100% ' + i * 12.5 + '%';
}
const TILE = new Set([...'─━┄█░▒▓']); // a run of one of these is one element, n cells wide
const DOT = [[1, 1], [1, 5], [1, 9], [5, 1], [5, 5], [5, 9], [1, 13], [5, 13]]; // braille bit → dot (px in its cell)
let dots = new Set(); // the braille patterns a board uses: one CSS rule each

function run(r) {
  const c = r[0], n = [...r].length, tile = TILE.has(c);
  if (BX[c]) return tile ? `<i class="bx ${BX[c]}" style="width:${n * 8}px">${r}</i>` : `<i class="bx ${BX[c]}">${c}</i>`.repeat(n);
  if (BK[c] != null) return tile ? `<i class="bk" style="width:${n * 8}px;${BK[c]}">${r}</i>` : `<i class="bk" style="${BK[c]}">${c}</i>`.repeat(n);
  return `<i class="g">${c}</i>`.repeat(n);
}
const cells = (html) => html
  .replace(/<i class="g">([⠀-⣿])<\/i>/g, (_, c) => {
    const b = c.charCodeAt(0) - 0x2800;
    dots.add(b);
    return `<i class="bd p${b.toString(16)}">${c}</i>`;
  })
  .replace(/>([^<]+)</g, (_, t) => '>' + t.replace(/([─-▟])\1*/g, run) + '<');
const dotCss = () => [...dots].sort((a, b) => a - b)
  .map((b) => `.t .bd.p${b.toString(16)}::before{box-shadow:${DOT.filter((_, i) => (b >> i) & 1).map(([x, y]) => x + 'px ' + y + 'px').join(',')}}`).join('\n');

// one terminal, drawn by the sheet: every row padded to W cells, its marks the design system's <ds-logo>
function term(lines, W, M) {
  const fill = (l) => (!l || l.skip ? l : l.blk ? { ...l, lines: (l.lines || []).map((x) => T.pad(x, W - l.blk.w)) } : T.pad(l, W));
  return cells(T.html(lines.map(fill), W, M))
    .replace(/width:1ch;/g, 'width:8px;') // the {html} cells the sheet sizes in ch
    .replace(/<orrery-mark size="(\d+)" state="([\w-]+)"><\/orrery-mark>/g, (_, s, st) => `<ds-logo state="${st}"${s > 16 ? ' type="pixel"' : ''} size="${s}"></ds-logo>`)
    .replace(/<orrery-pixel [^>]*state="([\w-]+)"[^>]*><\/orrery-pixel>/g, '<ds-logo state="$1" type="pixel" size="16"></ds-logo>');
}
const figure = (cap, lines, W, M) =>
  `<figure class="o-col" style="--gap: 5px; margin: 0; flex: none; width: calc(${W}ch + 26px); font-family: var(--font-mono); font-size: 13.333px">` +
  `<figcaption class="meta mono" style="font-size: var(--fs-micro)">${esc(cap)}</figcaption>` +
  `<div data-theme="graphite" style="box-sizing: border-box; background-color: var(--term-bg); border: 1px solid var(--hair); border-radius: 6px; padding: 10px 12px; overflow: hidden">${term(lines, W, M)}</div></figure>`;
const cap = (W, M, H) => `${W} cols · ${M ? 'mono' : 'colour'}${H ? ` · ${W}×${H}` : ''}`;

function keyRow(k) {
  if (!k) return '';
  if (k === '—') return '<span class="faint">no keys</span>';
  return k.split('|').map((p) => {
    if (p === 'TBD') return '<span class="o-badge o-badge--attn">keys TBD</span>';
    const i = p.indexOf(' ');
    return `<span class="o-row" style="--gap: 4px"><kbd class="o-kbd__key">${esc(i < 0 ? p : p.slice(0, i))}</kbd>${esc(i < 0 ? '' : p.slice(i))}</span>`;
  }).join('');
}

function section(d, [name, props, keys, note, o = {}]) {
  const tag = o.tag || (STD.includes(name) ? '' : 'variant');
  const badge = tag ? `<span class="o-badge${tag === 'open' || tag === 'plan 42' ? ' o-badge--attn' : ''} mono">${tag}</span>` : '';
  const figs = props === null
    ? `<div class="o-empty o-empty--line" style="max-width: 480px">${esc(note)}</div>`
    : (o.figs || (name === 'default' ? [[80, 0], [40, 0], [40, 1]] : [[80, 0]]))
      .map(([W, M]) => figure(cap(W, M), d.fn({ ...d.base, ...props }, W, M), W, M)).join('');
  return `<section style="display: grid; grid-template-columns: 200px 940px; gap: 16px; padding: 14px 0; border-top: 1px solid var(--hair)">` +
    `<div><div class="o-row" style="--gap: 6px; font-weight: 500">${esc(label(name))}${badge}</div>` +
    `<div class="o-row o-row--wrap meta" style="--gap: 4px 8px; margin-top: 8px">${keyRow(keys)}</div>` +
    (note ? `<p class="meta" style="margin-top: 8px">${esc(note)}</p>` : '') +
    `</div><div class="o-row o-row--wrap" style="--gap: 14px; align-items: flex-start">${figs}</div></section>`;
}

function elementBoard(d) {
  const has = (s) => d.st.some((x) => x[0] === s && x[1] !== null);
  return `<header class="o-page-head" style="max-width: 880px"><div class="o-page-head__eyebrow">List ${d.list} · ${d.no} · ${esc(d.grp)}</div>` +
    `<div class="o-page-head__row"><h2 class="o-page-head__title">${esc(d.name)}</h2>${MARK}</div>` +
    `<p class="o-page-head__sub" style="max-width: 880px">${esc(d.desc)}</p>` +
    `${d.vs ? `<p class="o-page-head__sub" style="max-width: 880px; display: grid; grid-template-columns: 120px 1fr; gap: 12px; border-top: 1px solid var(--hair); padding-top: 8px"><span class="meta mono" style="padding-top: 2px">vs other CLIs</span>${esc(d.vs)}</p>` : ''}</header>\n` +
    `<div class="o-row o-row--wrap" style="--gap: 4px; margin-bottom: 14px">${STD.map((s) => `<span class="o-badge${has(s) ? ' o-badge--add' : ''}">${label(s)}</span>`).join('')}</div>\n` +
    `<div class="o-card" style="max-width: 880px; margin-bottom: 18px"><div class="o-card__head meta"><span style="box-sizing: border-box">node</span><code>{ type: "${d.node[0]}", props }</code></div>` +
    `<table class="o-table" style="border-block: 0"><tbody>${Object.entries(d.node[1]).map(([k, v]) => `<tr><td class="o-table__key"><code>${esc(k)}</code></td><td>${esc(v)}</td></tr>`).join('')}</tbody></table></div>\n` +
    d.st.map((s) => section(d, s)).join('\n');
}

const screenBoard = ([, , , desc, figs, fn]) =>
  `<p class="ink2" style="max-width: 1400px; margin-bottom: 8px; line-height: 1.55; text-wrap: pretty">${MARK} ${esc(desc)}</p>\n` +
  `<div class="o-row o-row--wrap" style="--gap: 14px; align-items: flex-start">${figs.map(([W, H, M]) => figure(cap(W, M, H), fn(W, H, M), W, M)).join('')}</div>`;

// the cell classes the sheet writes, as the baked boards draw them, plus the drawn cells above.
// A one-cell element is 8px, JetBrains Mono's advance at 13.333px: 1ch would floor to 7.984px and drift.
const CSS = `.t{box-shadow:color-mix(in oklch,var(--ink),transparent 90%) 1px 0 0 0;line-height:16px;font-variant-ligatures:none}
.t .ln{height:16px;white-space:pre;overflow:hidden}
.t .lnb{display:flex}
.t .g{display:inline-block;width:8px;height:16px;vertical-align:top;overflow:visible;text-align:center;font-style:normal}
.t .px{display:inline-flex;width:16px;height:16px;vertical-align:top;align-items:center;justify-content:center}
.t ds-logo{display:block;line-height:0}
.t .d{color:var(--ink-3)}.t .d2{color:var(--ink-2)}.t .dd{color:var(--ink-4)}.t .b{font-weight:600}
.t .ac{color:var(--accent-ink)}.t .lv{color:var(--sem-live)}.t .ok{color:var(--sem-add)}.t .at{color:var(--sem-attn)}.t .er{color:var(--sem-del)}.t .ch{color:var(--sem-change)}
.t .it{font-style:italic}.t .u{text-decoration:underline}
.t .bgp{background:var(--panel-2)}.t .sel{background:var(--ui-sel)}.t .chip,.t .btn{background:var(--panel-3)}
.t .code{color:var(--accent-ink);background:var(--panel-3)}
.t .addb{background:var(--code-add-bg);color:var(--code-add-ink)}.t .delb{background:var(--code-del-bg);color:var(--code-del-ink)}
.t .cur{display:inline-block;width:8px;height:16px;vertical-align:top;background:var(--ink-2);animation:blink 1.06s steps(2) infinite}
.t .blink{animation:blink 1s steps(2) infinite}
.t .bx,.t .bk,.t .bd{display:inline-block;position:relative;width:8px;height:16px;vertical-align:top;font-style:normal;overflow:hidden;-webkit-text-fill-color:transparent}
.t .bx::before,.t .bx::after{content:"";position:absolute;border:0 solid currentColor;box-sizing:border-box}
.t .bx.h::before{left:0;right:0;top:7px;border-top-width:1px}
.t .bx.v::before,.t .bx.vl::before{top:0;bottom:0;left:calc(50% - .5px);border-left-width:1px}
.t .bx.vl::after{left:0;right:50%;top:7px;border-top-width:1px}
.t .bx.tl::before{left:calc(50% - .5px);right:0;top:7px;bottom:0;border-top-width:1px;border-left-width:1px}
.t .bx.tr::before{left:0;right:calc(50% - .5px);top:7px;bottom:0;border-top-width:1px;border-right-width:1px}
.t .bx.bl::before{left:calc(50% - .5px);right:0;top:0;bottom:8px;border-bottom-width:1px;border-left-width:1px}
.t .bx.br::before{left:0;right:calc(50% - .5px);top:0;bottom:8px;border-bottom-width:1px;border-right-width:1px}
.t .bx.rd.tl::before{border-top-left-radius:5px}.t .bx.rd.tr::before{border-top-right-radius:5px}.t .bx.rd.bl::before{border-bottom-left-radius:5px}.t .bx.rd.br::before{border-bottom-right-radius:5px}
.t .bx.hv.h::before,.t .bx.hv.tl::before,.t .bx.hv.tr::before{border-top-width:2px}
.t .bx.hv.v::before,.t .bx.hv.tl::before,.t .bx.hv.bl::before{border-left-width:2px;left:calc(50% - 1px)}
.t .bx.hv.tr::before,.t .bx.hv.br::before{border-right-width:2px;right:calc(50% - 1px)}
.t .bx.hv.bl::before,.t .bx.hv.br::before{border-bottom-width:2px;bottom:7px}
.t .bx.ds::before{border-style:dashed}
.t .bk{background:linear-gradient(currentColor,currentColor) left bottom/100% 100% no-repeat}
.t .bd::before{content:"";position:absolute;left:0;top:0;width:2px;height:2px;border-radius:1px}
.t.m *{color:var(--ink)!important;background-color:transparent!important;font-weight:400}
.t.m .b{font-weight:600}
.t.m .cur,.t.m .sel{background-color:var(--ink-4)!important}
@keyframes blink{50%{opacity:.25}}`;

// the section of the condensed page each board lives in (H1/H2 on the components page, HS on the app page)
const SECTION = {
  'H1-Chrome-31-pane': 'chrome-placements', 'H1-Chrome-32-band': 'chrome-placements', 'H1-Chrome-56-band-panels': 'chrome-placements',
  'H1-Content-34-divider': 'content-text', 'H1-Content-40-heading': 'content-text', 'H1-Content-41-text-spans': 'content-text', 'H1-Content-42-badge': 'content-text',
  'H1-Content-43-callout': 'content-text', 'H1-Content-44-kv': 'content-text', 'H1-Content-45-link': 'content-text', 'H1-Content-46-code': 'content-text',
  'H1-Content-28-chart': 'content-data', 'H1-Content-47-table': 'content-data', 'H1-Content-48-tree': 'content-data', 'H1-Content-50-stat': 'content-data', 'H1-Content-51-files': 'content-data',
  'H1-Content-49-stream': 'content-progress', 'H1-Content-54-task-pipeline': 'content-progress',
  'H1-Content-24-button': 'content-forms', 'H1-Content-25-command': 'content-forms', 'H1-Content-52-form': 'content-forms', 'H1-Content-53-textarea': 'content-forms',
  'H1-Content-22-stack': 'content-layout', 'H1-Content-23-list': 'content-layout', 'H1-Content-26-collapsible': 'content-layout', 'H1-Content-33-box': 'content-layout', 'H1-Content-35-tabs': 'content-layout',
  'H1-Content-29-raster': 'content-media', 'H1-Content-30-image': 'content-media',
  'H1-Content-36-ci-watch': 'content-custom', 'H1-Content-55-own-client': 'content-custom',
  'H2-Feedback-37-placements': 'feedback-states', 'H2-Feedback-38-ext-updates': 'feedback-states', 'H2-Feedback-39-states': 'feedback-states',
  'H2-Input-38-keys': 'input-keys', 'H2-Sessions-41-required-roles': 'extensions', 'H2-Sessions-42-run-until': 'extensions', 'H2-Sessions-40-extensions-manage': 'extensions-manage',
  'HS-Screen-panes': 'panes', 'HS-Screen-panes-narrow': 'panes-narrow',
};
const OPEN = '<div data-theme="graphite" style="width: ';
const board = (w, h, body) =>
  `${OPEN}${w}px; min-height: ${h}px; box-sizing: border-box; padding: 40px 0 40px; padding-left: 32px; padding-right: 32px; background-color: var(--bg); background-image: linear-gradient(var(--bg-grid) 1px, transparent 1px), linear-gradient(90deg, var(--bg-grid) 1px, transparent 1px); background-size: 34px 34px; color: var(--ink); font-family: var(--font-ui); font-size: 14px; letter-spacing: -0.14px; -webkit-font-smoothing: antialiased">` +
  `<div style="box-sizing: border-box; padding: 4px 4px 64px; color: var(--ink); font-family: var(--font-ui); font-size: 14px; line-height: normal; letter-spacing: normal">${body.replace(/>\n+</g, '><')}</div></div>`;

// [start, end) of the board's div in the page: the div that opens at `start`, closed by its own </div>
function slot(html, file, sec, eyebrow) {
  const a = html.indexOf(`<section id="${sec}"`);
  if (a < 0) throw new Error(`${file}: no section #${sec} on the page`);
  const n = html.indexOf('<section id="', a + 1), b = n < 0 ? html.indexOf('</ds-screens>', a) : n;
  let start;
  if (eyebrow) {
    const e = html.indexOf(eyebrow, a);
    if (e < 0 || e > b) throw new Error(`${file}: "${eyebrow}" not found in #${sec}`);
    start = html.lastIndexOf(OPEN, e);
  } else {
    start = html.indexOf(OPEN, a);
    if (html.indexOf(OPEN, start + 1) < b && html.indexOf(OPEN, start + 1) > 0) throw new Error(`${file}: #${sec} holds more than one board`);
  }
  if (start < a) throw new Error(`${file}: no board div in #${sec}`);
  const re = /<div\b|<\/div>/g; re.lastIndex = start; let depth = 0, m;
  while ((m = re.exec(html))) { depth += m[0] === '</div>' ? -1 : 1; if (!depth) return [start, re.lastIndex]; }
  throw new Error(`${file}: unclosed board div in #${sec}`);
}

const args = process.argv.slice(2), check = args.includes('--check');
const only = args.filter((a) => a !== '--check');
const pages = new Map(); // page file -> its html, written once at the end
const changed = [];
for (const [file, id, h, mark] of BOARDS) {
  MARK = mark || P41;
  if (only.length && !only.includes(file)) continue;
  dots = new Set();
  const sc = (T.NEXT_SCREENS || []).find((s) => s[0] === id);
  const d = sc ? null : T.get(id);
  if (!sc && !d) throw new Error(`${file}: no def or screen "${id}" in the sheet`);
  const body = sc ? screenBoard(sc) : elementBoard(d); // first: it collects the braille patterns the page must style
  const div = board(sc ? 1472 : 1228, h, body);
  const out = path.join(design, 'harness', sc ? 'harness.dc.html' : 'harness-components.dc.html');
  let html = pages.get(out) ?? fs.readFileSync(out, 'utf8');
  const [s, e] = slot(html, file, SECTION[file], d && `List ${d.list} · ${d.no} · ${esc(d.grp)}</div>`);
  const before = html;
  if (html.slice(s, e) !== div) html = html.slice(0, s) + div + html.slice(e);
  const missing = dotCss().split('\n').filter((r) => r && !html.includes(r));
  if (missing.length) { const at = html.indexOf('</style>', html.indexOf('<helmet>')); html = html.slice(0, at) + missing.join('\n') + '\n' + html.slice(at); }
  if (html !== before) changed.push(file);
  pages.set(out, html);
  console.log(`${path.relative(design, out)}#${SECTION[file]}  ${file}  ${html === before ? 'unchanged' : check ? 'DIFFERS' : 'baked'}`);
}
if (check) {
  console.log(changed.length ? `${changed.length} board(s) differ from the sheet` : 'every board matches the sheet');
  process.exit(changed.length ? 1 : 0);
}
// a board is one line, so the page keeps its own line endings; a page nothing changed on is not rewritten
for (const [out, html] of pages) if (html !== fs.readFileSync(out, 'utf8')) fs.writeFileSync(out, html);
