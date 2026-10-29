/**
 * Rows as the design's goldens write them, and a comparison that says where
 * two renderings part — a port of `harness/clients/cells/src/golden.rs`.
 *
 * A row is `{ t: text, c: [[cells, classes], …] }`. The 2-cell pixel mark is
 * `` with class `px:<state>`, the spinner `` with
 * `spin <cls>`. A block beside rows is `{ blk: {…}, lines: [row, …] }`.
 */

import { type Item, type Line, hfit } from "./cells";

/** A golden row, as JSON. */
export type Row = { t: string; c: [number, string][] } | { blk: unknown; lines: Row[] };


function norm(c: string): string {
  const v = c.split(/\s+/).filter((x) => x !== "");
  v.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
  return v.filter((x, i) => i === 0 || v[i - 1] !== x).join(" ");
}

/** One line as a golden row, cut to `w` the way the design's page does. */
export function row(l: Line, w: number): Row {
  let text = "";
  const runs: [number, string][] = [];
  const push = (ch: string, c: string) => {
    text += ch;
    const last = runs[runs.length - 1];
    if (last && last[1] === c) last[0] += 1;
    else runs.push([1, c]);
  };
  for (const s of hfit(l, w)) {
    switch (s.k) {
      case "t": {
        const c = norm(s.cls);
        for (const ch of s.text) push(ch, c);
        break;
      }
      case "px":
        push("", `px:${s.state}`);
        push("", `px:${s.state}`);
        break;
      case "spin":
        push("", norm(`spin ${s.cls}`));
        break;
      case "blank":
        for (let i = 0; i < s.w; i++) push(" ", "html");
        break;
    }
  }
  return { t: text, c: runs };
}

/** An element's rows as golden rows. */
export function rows(items: Item[], w: number): Row[] {
  return items.map((i): Row => {
    switch (i.k) {
      case "line":
        return row(i.line, w);
      case "skip":
        return { t: "", c: [] };
      case "blk": {
        const b = i.blk;
        const blk =
          b.fill.k === "pixel"
            ? { w: b.w, h: b.h, state: b.fill.state, kind: "pixel", anim: b.fill.anim }
            : { w: b.w, h: b.h, state: null, kind: "html" };
        return {
          blk,
          lines: b.lines.map((l) => row(l, w - b.w)),
        };
      }
    }
  });
}

/** Normalise a golden row: classes sorted and runs merged, so order is not a difference. */
export function normalise(v: any): any {
  if (v != null && typeof v === "object" && "lines" in v) {
    return { ...v, lines: (Array.isArray(v.lines) ? v.lines : []).map(normalise) };
  }
  const runs: any[] = Array.isArray(v?.c) ? v.c : [];
  const merged: [number, string][] = [];
  for (const r of runs) {
    const n = typeof r[0] === "number" ? r[0] : 0;
    const c = norm(typeof r[1] === "string" ? r[1] : "");
    const last = merged[merged.length - 1];
    if (last && last[1] === c) last[0] += n;
    else merged.push([n, c]);
  }
  return { t: v?.t ?? null, c: merged };
}

function cellClasses(v: any): string[] {
  const o: string[] = [];
  for (const r of Array.isArray(v?.c) ? v.c : []) {
    const n = typeof r[0] === "number" ? r[0] : 0;
    for (let i = 0; i < n; i++) o.push(typeof r[1] === "string" ? r[1] : "");
  }
  return o;
}

/** What a set of classes paints in mono, where hue is gone. */
export function monoPaint(c: string): string {
  let ink = "ink";
  let o: string[] = [];
  for (const k of c.split(/\s+/).filter((x) => x !== "")) {
    switch (k) {
      case "d":
      case "dd":
        ink = "ink-3";
        break;
      case "b":
        o.push("bold");
        break;
      case "it":
        o.push("italic");
        break;
      case "u":
      case "hl2":
        o.push("underline");
        break;
      case "sel":
      case "inv":
      case "btn":
      case "hl":
      case "sel2":
        o.push("reverse");
        break;
      case "cur":
        o.push("caret");
        break;
      default:
        if (k.startsWith("px:") || k === "spin" || k === "html") o.push(k);
    }
  }
  if (o.includes("reverse")) {
    ink = "reverse";
    o = o.filter((x) => x !== "reverse");
  }
  o.push(ink);
  o.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
  return o.filter((x, i) => i === 0 || o[i - 1] !== x).join(" ");
}

function monoRow(v: any): any {
  if (v != null && typeof v === "object" && "lines" in v) {
    return { ...v, lines: (Array.isArray(v.lines) ? v.lines : []).map(monoRow) };
  }
  const runs = (Array.isArray(v?.c) ? v.c : []).map((r: any) => [r[0], monoPaint(typeof r[1] === "string" ? r[1] : "")]);
  return normalise({ t: v?.t, c: runs });
}

/** Deep JSON equality, as `serde_json::Value` compares: key order ignored, a missing key is not `null`. */
export function jsonEq(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (a === null || b === null || typeof a !== "object" || typeof b !== "object") return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a)) {
    const bb = b as unknown[];
    return a.length === bb.length && a.every((x, i) => jsonEq(x, bb[i]));
  }
  const ka = Object.keys(a as object).filter((k) => (a as any)[k] !== undefined);
  const kb = Object.keys(b as object).filter((k) => (b as any)[k] !== undefined);
  if (ka.length !== kb.length) return false;
  return ka.every((k) => Object.prototype.hasOwnProperty.call(b, k) && jsonEq((a as any)[k], (b as any)[k]));
}

/** {@link diff}, comparing what mono paints rather than class names. */
export function diffMono(want: unknown[], got: unknown[]): string | null {
  return diff(want.map(monoRow), got.map(monoRow));
}

function charAt(s: string, j: number): string {
  return Array.from(s)[j] ?? " ";
}

/** Where two renderings first differ, as a sentence and both renderings in plain text; `null` when the same. */
export function diff(want0: unknown[], got0: unknown[]): string | null {
  const want = want0.map(normalise);
  const got = got0.map(normalise);
  if (jsonEq(want, got)) return null;
  const text = (rs: any[]) =>
    rs
      .map((r) => {
        if (r.blk !== undefined) {
          const inner = (r.lines ?? []).map((l: any) => l.t ?? "");
          return `[blk ${JSON.stringify(r.blk)}] ${inner.join(" ⏎ ")}`;
        }
        return `|${r.t ?? ""}|`;
      })
      .join("\n");
  let first = "";
  for (let i = 0; i < Math.max(want.length, got.length); i++) {
    const a = want[i];
    const b = got[i];
    if (jsonEq(a, b)) continue;
    if (a !== undefined && b !== undefined && a.blk === undefined && b.blk === undefined) {
      const at = a.t ?? "";
      const bt = b.t ?? "";
      if (at !== bt) {
        first = `row ${i}: text differs\n  want |${at}|\n  got  |${bt}|`;
      } else {
        const ac = cellClasses(a);
        const bc = cellClasses(b);
        let j = ac.findIndex((x, q) => q < bc.length && x !== bc[q]);
        if (j < 0) j = Math.min(ac.length, bc.length);
        first = `row ${i}: classes differ at cell ${j} (${JSON.stringify(charAt(at, j))}): want ${JSON.stringify(ac[j])}, got ${JSON.stringify(bc[j])}`;
      }
    } else {
      first = `row ${i}: want ${JSON.stringify(a)}\n  got ${JSON.stringify(b)}`;
    }
    break;
  }
  return `${first}\n--- want\n${text(want)}\n--- got\n${text(got)}`;
}

