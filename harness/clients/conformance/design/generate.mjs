#!/usr/bin/env node
// Dump the design's TUI sheet (design/harness/*.js) as cell goldens.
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
// the pixel logo beside lines is { blk: { w, h, state }, lines: [row, …] }.
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../../..');
const src = path.join(root, 'design/harness');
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
    return {
      blk: { w: line.blk.w, h: line.blk.h || null, state: m ? m[1] : null, kind: /orrery-pixel/.test(line.blk.html) ? 'pixel' : 'html' },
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

fs.mkdirSync(out, { recursive: true });
const index = [];
for (const r of T.REG) {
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
const screens = T.SCREENS.map(([id, name, fn]) => {
  const renders = {};
  for (const W of [80, 40]) for (const M of [0, 1]) renders[W + (M ? 'm' : '')] = render(fn(W, SH[W], M), W);
  return { id, name, height: SH, renders };
});
fs.writeFileSync(path.join(out, 'screens.json'), JSON.stringify(screens, null, 1) + '\n');
fs.writeFileSync(path.join(out, 'index.json'), JSON.stringify(index, null, 1) + '\n');
console.log(`${index.length} elements, ${index.reduce((a, b) => a + b.states, 0)} states, ${screens.length} screens → ${path.relative(root, out)}`);
