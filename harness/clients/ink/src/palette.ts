// The terminal palette, read from the shared design tokens in `ui/styles`
// (`@getorrery/styles`, decision 0010 §4). No committed copy: edit the tokens.

import { tokens } from "@getorrery/styles/tokens";

/** A truecolor palette: 0xRRGGBB per role. */
export interface Palette {
  bg: number;
  ink: number;
  ink2: number;
  ink3: number;
  ink4: number;
  ok: number;
  er: number;
  at: number;
  lv: number;
  ch: number;
  ac: number;
  panel2: number;
  panel3: number;
  accent: number;
  fill: number;
  on: number;
  addBg: number;
  addInk: number;
  delBg: number;
  delInk: number;
  stRunning: number;
  stBlocked: number;
  stWaiting: number;
  stDone: number;
  stIdle: number;
  stOffline: number;
  vcsAdded: number;
  vcsModified: number;
  vcsDeleted: number;
  vcsConflicted: number;
  vcsUntracked: number;
  vcsIgnored: number;
  synKw: number;
  synStr: number;
  synNum: number;
  synCom: number;
  synType: number;
  synFn: number;
  synPunc: number;
  termBody: number;
}

type Theme = Record<string, string>;

const hex = (t: Theme, name: string): number => {
  const v = t[name];
  if (!/^#[0-9a-f]{6}$/i.test(v ?? "")) throw new Error(`token ${name} is not #rrggbb: ${v}`);
  return parseInt(v.slice(1), 16);
};

/** Blend `c` over `bg` at alpha `a` (per channel). */
const mix = (c: number, bg: number, a: number): number => {
  let out = 0;
  for (const s of [16, 8, 0]) {
    const x = (c >> s) & 255;
    const y = (bg >> s) & 255;
    out |= (Math.round(y + (x - y) * a) & 255) << s;
  }
  return out;
};

function build(t: Theme, tintedDiff: boolean): Palette {
  const h = (n: string) => hex(t, n);
  const bg = h("term-bg");
  const ok = h("sem-add");
  const er = h("sem-del");
  return {
    bg,
    ink: h("ink"),
    ink2: h("ink-2"),
    ink3: h("ink-3"),
    ink4: h("ink-4"),
    ok,
    er,
    at: h("sem-attn"),
    lv: h("sem-live"),
    ch: h("sem-change"),
    ac: h("accent-ink"),
    panel2: h("panel-2"),
    panel3: h("panel-3"),
    accent: h("accent"),
    fill: h("accent-fill"),
    on: h("accent-on"),
    // graphite draws diffs as ink only; paper tints the row
    addBg: tintedDiff ? mix(ok, bg, 0.1) : 0,
    addInk: h("code-add-ink"),
    delBg: tintedDiff ? mix(er, bg, 0.18) : 0,
    delInk: h("code-del-ink"),
    stRunning: h("st-running"),
    stBlocked: h("st-blocked"),
    stWaiting: h("st-waiting"),
    stDone: h("st-done"),
    stIdle: h("st-idle"),
    stOffline: h("st-offline"),
    vcsAdded: h("vcs-added"),
    vcsModified: h("vcs-modified"),
    vcsDeleted: h("vcs-deleted"),
    vcsConflicted: h("vcs-conflicted"),
    vcsUntracked: h("vcs-untracked"),
    vcsIgnored: h("vcs-ignored"),
    synKw: h("syn-kw"),
    synStr: h("syn-str"),
    synNum: h("syn-num"),
    synCom: h("syn-com"),
    synType: h("syn-type"),
    synFn: h("ink"),
    synPunc: h("ink-2"),
    termBody: h("term-body"),
  };
}

export const GRAPHITE: Palette = build(tokens.graphite, false);
export const PAPER: Palette = build(tokens.paper, true);
