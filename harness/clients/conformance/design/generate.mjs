#!/usr/bin/env node
// Dump the design's TUI sheet (source/*.js, frozen from the old design/harness/) as cell goldens.
//
// The design is the spec: every element, every state, at 80 and 40 columns,
// in colour and in mono. This runs the design's own renderer headless and
// writes what each row holds, cell by cell, so a client can be checked
// against the design itself rather than against somebody's reading of it.
//
//   node harness/clients/conformance/design/generate.mjs
//
// Output: golden/<element>.json and golden/screens.json. A row is
//   { t: "text", c: [[cells, "classes"], …] }
// with the 2-cell pixel mark written as "" (class "px:<state>")
// and the spinner as "" (class "spin <cls>"). A banner row that places
// the mark beside lines is { blk: { w, h, state, kind: "pixel", anim: "orrery" }, lines: [row, …] }.
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../../..');
const src = path.join(here, 'source');
const out = path.join(here, 'golden');

// A document just big enough for the sheet's scripts to load.
const el = () => ({ innerHTML: '', textContent: '', style: {}, dataset: {}, scrollTop: 0, setAttribute() {}, appendChild() {}, querySelector: () => el(), onclick: null, classList: { toggle() {} } });
const ctx = {
  console,
  setInterval: () => 0,
  clearInterval() {},
  setTimeout: () => 0,
  document: { querySelectorAll: () => [], querySelector: () => el(), addEventListener() {}, body: { dataset: {} } },
  localStorage: { getItem: () => null, setItem() {} },
};
ctx.window = ctx;
vm.createContext(ctx);
for (const f of ['tui.js', 'comp-chrome.js', 'comp-content.js', 'comp-new-a.js', 'comp-new-b.js', 'screens.js']) {
  vm.runInContext(fs.readFileSync(path.join(src, f), 'utf8'), ctx, { filename: f });
}
const T = ctx.TUI;

// One cell of a segment: what the terminal shows and the classes on it.
function cells(seg) {
  if (Array.isArray(seg)) return [...seg[0]].map((ch) => [ch, seg[1] || '']);
  if (seg.px) return [['', 'px:' + seg.px], ['', 'px:' + seg.px]];
  if (seg.spin) return [['', ('spin ' + seg.spin).trim()]];
  if (seg.html != null) return Array.from({ length: seg.w || 0 }, () => [' ', 'html']);
  return [];
}

function row(line, W) {
  if (!line || line.skip) return { t: '', c: [] };
  if (line.blk) {
    const m = /state="([a-z]+)"/.exec(line.blk.html || '');
    // The banner's mark is `<orrery-mark>` (vector, on terminals that show an
    // image) or `<orrery-pixel>` (the truecolor fallback): one block that names
    // an animation and a state; which drawing is the client's, by the terminal
    // (decision 0043 §3-§4).
    const mark = /<orrery-(mark|pixel)[\s>]/.test(line.blk.html || '');
    return {
      blk: { w: line.blk.w, h: line.blk.h || null, state: m ? m[1] : null, kind: mark ? 'pixel' : 'html', ...(mark ? { anim: 'orrery' } : {}) },
      lines: (line.lines || []).map((l) => row(l, W - line.blk.w)),
    };
  }
  const fitted = T.hfit(line, W);
  let t = '';
  const c = [];
  for (const seg of fitted) {
    for (const [ch, k] of cells(seg)) {
      t += ch;
      const last = c[c.length - 1];
      if (last && last[1] === k) last[0] += 1;
      else c.push([1, k]);
    }
  }
  return { t, c };
}

const render = (lines, W) => lines.map((l) => row(l, W));

// The design's Subagents panel (element and screen `agents`) is on the sheet but
// no element of `orrery-cells` draws it yet, so it is not part of the contract:
// the goldens leave it out until one does (remove it from here then).
const NOT_YET = new Set(['agents']);

fs.mkdirSync(out, { recursive: true });
const index = [];
for (const r of T.REG) {
  if (NOT_YET.has(r.id)) continue;
  const states = r.st.map(([name, props, keys, note]) => {
    const s = { name, keys: keys || '', note: note || '', props };
    if (props === null) {
      s.na = true;
      return s;
    }
    s.renders = {};
    for (const W of [80, 40]) {
      for (const M of [0, 1]) {
        s.renders[W + (M ? 'm' : '')] = render(r.fn({ ...r.base, ...props }, W, M), W);
      }
    }
    return s;
  });
  const doc = { id: r.id, list: r.list, no: r.no, name: r.name, group: r.grp, desc: r.desc, node: { type: r.node[0], props: r.node[1] }, base: r.base, states };
  fs.writeFileSync(path.join(out, r.id + '.json'), JSON.stringify(doc, null, 1) + '\n');
  index.push({ id: r.id, list: r.list, no: r.no, name: r.name, states: r.st.length });
}

const SH = { 80: 32, 40: 40 };
const screens = T.SCREENS.filter(([id]) => !NOT_YET.has(id)).map(([id, name, fn]) => {
  const renders = {};
  for (const W of [80, 40]) for (const M of [0, 1]) renders[W + (M ? 'm' : '')] = render(fn(W, SH[W], M), W);
  return { id, name, height: SH, renders };
});
fs.writeFileSync(path.join(out, 'screens.json'), JSON.stringify(screens, null, 1) + '\n');
fs.writeFileSync(path.join(out, 'index.json'), JSON.stringify(index, null, 1) + '\n');
console.log(`${index.length} elements, ${index.reduce((a, b) => a + b.states, 0)} states, ${screens.length} screens → ${path.relative(root, out)}`);
