/**
 * The open UI (plan 41, decisions 0086, 0087, 0090): `chart`, `raster` and
 * `image` drawn in cells, the text form every client shares, and placed
 * surfaces as pane columns and band rows. Drawn from the boards
 * (`design/harness/shared/tui-sheet-next.js`: H1-Chrome-31/32, H1-Content-28…30).
 *
 * Colour never carries meaning alone (decision 0090 §5): bars and glyphs do,
 * mono swaps colours for the patterns `░▒▓█`, and every value is printed,
 * right-aligned in its own column.
 *
 * A raster's pixels are classes `fg#rrggbb` and `bg#rrggbb`: the painter
 * reads them as truecolour, and mono never gets them.
 */

import type { Placed, Surface, SurfaceKind } from "@getorrery/protocol";

import { type Line, type Seg, boxed, chars, dim, g, hfit, len, lr, para, pr, ps, sel, sp, spin, t, tr } from "./cells";

type Chart = Extract<SurfaceKind, { t: "chart" }>;
type Raster = Extract<SurfaceKind, { t: "raster" }>;
type Image = Extract<SurfaceKind, { t: "image" }>;

/** A pane's share of the width (W0.2). */
export const PANE_SHARE = 0.25;
/** Under this many columns a pane folds into a band row (W0.2). */
export const PANE_MIN = 18;
/** A pane folds when it would leave the thread fewer columns than this (W0.2). */
export const THREAD_MIN = 40;
/** Band rows shown; the rest say `+N more` (W0.2). */
export const BAND_MAX = 3;
/** A raster's cap, in pixels (W0.2; the host refuses larger). */
export const RASTER_MAX_W = 64;
export const RASTER_MAX_H = 32;

const E8 = " ▏▎▍▌▋▊▉";
const V8 = " ▁▂▃▄▅▆▇";
const SPK = "▁▂▃▄▅▆▇█";
/** One pattern per part, for mono. */
const PAT = "█▓▒░";
/** One colour per part or series, in order. */
const HUE = ["ac", "lv", "ch", "at", "ok", "er"];
/** Mono raster steps: a legend's index, or a pixel's brightness. */
const STEP = "·░▒▓█";

const hue = (i: number, d: boolean): string => (d ? "dd" : HUE[i % HUE.length]!);
const pat = (i: number): string => PAT[i % PAT.length]!;

/** A number as a value column prints it: whole, or to two places. */
export function num(v: number): string {
  return Number.isInteger(v) ? String(v) : String(Math.round(v * 100) / 100);
}

// ── The text form (decision 0086) ───────────────────────────────────────────

/** A payload's props as `[key, value]` pairs, keys sorted, strings unquoted: as `orrery_proto::surface::props_text`. */
export function propsEntries(payload: unknown): [string, string][] {
  if (payload === null || typeof payload !== "object" || Array.isArray(payload)) return [];
  return Object.keys(payload)
    .sort()
    .map((k) => {
      const v = (payload as Record<string, unknown>)[k];
      return [k, typeof v === "string" ? v : JSON.stringify(v)];
    });
}

/** {@link propsEntries} as text, one `key value` line each. */
export function propsText(payload: unknown): string {
  if (payload === null || payload === undefined) return "";
  if (typeof payload !== "object" || Array.isArray(payload)) return JSON.stringify(payload);
  return propsEntries(payload)
    .map(([k, v]) => `${k} ${v}`)
    .join("\n");
}

const STATUS: Record<string, string> = { pending: "Pending", running: "Running", done: "Done", failed: "Failed", cancelled: "Cancelled" };

/**
 * The text form of a surface: line for line `orrery_proto::surface::text_form`,
 * what every client shows where nothing else draws.
 * shortcut: a non-string prop is `JSON.stringify`'d, so a float like `1.0` reads `1` where serde writes `1.0`; fine until a fixture carries one.
 */
export function textForm(s: Surface): string {
  const k = s.kind;
  switch (k.t) {
    case "text":
    case "markdown":
      return k.value;
    case "table":
      return [k.columns.join(" | "), ...(k.rows ?? []).map((r) => r.map((c) => c.text).join(" | "))].join("\n");
    case "tree":
      return (k.nodes ?? []).map((n) => n.label).join("\n");
    case "diff":
      return `${k.path} (${(k.hunks ?? []).length} hunks)`;
    case "progress":
      return k.done != null && k.total != null ? `${k.label} ${k.done}/${k.total}` : k.label;
    case "stream":
      return `<stream ${k.id}>`;
    case "task":
      return (k.items ?? []).map((i) => `[${STATUS[i.status] ?? i.status}] ${i.label}`).join("\n");
    case "question":
      return `${k.prompt} [${(k.choices ?? []).map((c) => c.label).join(", ")}]`;
    case "form":
      return `${(k.fields ?? []).length} fields, submit \`${k.submit}\``;
    case "stack": {
      let out = k.title ?? "";
      for (const c of k.children ?? []) {
        if (out !== "") out += "\n";
        out += textForm(c);
      }
      return out;
    }
    case "custom":
      return k.fallback ? textForm(k.fallback) : propsText(k.payload);
    case "chart": {
      const unit = k.unit ?? "";
      const labels = k.labels ?? [];
      const out = k.title != null ? [k.title] : [];
      for (const s2 of k.series ?? []) {
        const values = (s2.values ?? []).map((v, i) => (labels[i] !== undefined ? `${labels[i]} ${v}${unit}` : `${v}${unit}`));
        out.push(`${s2.label}: ${values.join(", ")}`);
      }
      return out.join("\n");
    }
    case "raster":
    case "image":
      return k.alt;
    default:
      return propsText(k);
  }
}

// ── chart ───────────────────────────────────────────────────────────────────

/** Labelled values: one series over the labels, or one value per series. */
function pairs(k: Chart): [string, number][] {
  const s = k.series ?? [];
  if (s.length > 1 && s.every((x) => (x.values ?? []).length === 1)) return s.map((x) => [x.label, x.values![0]!]);
  const labels = k.labels ?? [];
  return (s[0]?.values ?? []).map((v, i) => [labels[i] ?? String(i + 1), v]);
}

function hbar(v: number, max: number, w: number): string {
  if (max <= 0 || v <= 0 || w <= 0) return "";
  const e = Math.min(Math.round((v / max) * w * 8), w * 8);
  return "█".repeat(e >> 3) + (e & 7 ? E8[e & 7] : "");
}

function vcell(v: number, max: number, h: number, r: number): string {
  if (max <= 0 || v <= 0) return " ";
  const e = Math.round((v / max) * h * 8) - (h - 1 - r) * 8;
  return e >= 8 ? "█" : e > 0 ? V8[e]! : " ";
}

function spark(a: number[]): string {
  const lo = Math.min(...a);
  const hi = Math.max(...a);
  return a.map((v) => SPK[Math.round(((v - lo) / (hi - lo || 1)) * 7)]).join("");
}

interface ChartOpts {
  /** Dim: rewound, or its owner stopped. */
  dim?: boolean;
  /** No title row: a band row draws the body alone. */
  bare?: boolean;
}

// bars: label · bar · value in its own right-aligned column; narrower than label + 14, the label sits over its bar.
function bars(d: [string, number][], w: number, unit: string, dm: boolean): Line[] {
  const max = Math.max(0, ...d.map((x) => x[1]));
  const vals = d.map(([, v]) => num(v) + unit);
  const vw = Math.max(2, ...vals.map(chars));
  const lw = Math.max(0, ...d.map((x) => chars(x[0])));
  const c = dm ? "dd" : "ac";
  const vc = dm ? "dd" : "i";
  if (w < lw + 14) {
    const bw = Math.max(w - vw - 1, 1);
    return d.flatMap(([l, v], i): Line[] => [[t(tr(l, w), vc)], [t(ps(hbar(v, max, bw), bw), c), sp(1), t(pr(vals[i]!, vw), vc)]]);
  }
  const bw = Math.max(Math.min(40, w - 2 - lw - 2 - 2 - vw), 1);
  return d.map(([l, v], i): Line => [sp(2), t(ps(l, lw), vc), sp(2), t(ps(hbar(v, max, bw), bw), c), sp(2), t(pr(vals[i]!, vw), vc)]);
}

// columns: upright, 6 rows of eighths; label and value under each, right-aligned in its column.
function columns(d0: [string, number][], w: number, unit: string, dm: boolean): Line[] {
  const H = 6;
  const cw = Math.max(3, ...d0.map((x) => chars(x[0])), ...d0.map(([, v]) => chars(num(v) + unit)));
  const fits = (n: number, gap: number) => 2 + n * cw + (n - 1) * gap <= w;
  const gap = fits(d0.length, 2) ? 2 : 1;
  let n = d0.length;
  // Too many to fit: the newest that do.
  while (n > 1 && !fits(n, gap)) n -= 1;
  const d = d0.slice(d0.length - n);
  const max = Math.max(0, ...d.map((x) => x[1]));
  const row = (f: (x: [string, number]) => Seg): Line => [sp(2), ...d.flatMap((x, i) => [...(i ? [sp(gap)] : []), f(x)])];
  const out: Line[] = [];
  for (let r = 0; r < H; r++) out.push(row(([, v]) => t(vcell(v, max, H, r).repeat(cw), dm ? "dd" : "ac")));
  out.push(row(([l]) => t(pr(l, cw), "d")), row(([, v]) => t(pr(num(v) + unit, cw), dm ? "dd" : "i")));
  return out;
}

// stacked: parts of a whole per label (the series are the parts); a colour per part, a pattern per part in mono.
function stacked(k: Chart, w: number, m: boolean, dm: boolean): Line[] {
  const parts = k.series ?? [];
  const labels = k.labels ?? [];
  const n = Math.max(labels.length, ...parts.map((p) => (p.values ?? []).length));
  const rows = Array.from({ length: n }, (_, i): [string, number[]] => [labels[i] ?? String(i + 1), parts.map((p) => p.values?.[i] ?? 0)]);
  const lw = Math.max(0, ...rows.map((r) => chars(r[0])));
  const vw = Math.max(4, ...rows.flatMap((r) => r[1].map((v) => chars(num(v)))), ...parts.map((p) => Math.min(chars(p.label), 8)));
  const vals = parts.length * (vw + 1) - 1;
  let bw = Math.min(40, w - 2 - lw - 2 - 2 - vals);
  // Too narrow for the value columns: the bars and the legend carry it.
  const cols = bw >= 8;
  if (!cols) bw = Math.max(w - 2 - lw - 2, 4);
  const tot = rows.map((r) => r[1].reduce((a, b) => a + Math.max(b, 0), 0));
  const max = Math.max(0, ...tot);
  const vc = dm ? "dd" : "i";
  const out: Line[] = [];
  if (cols) out.push([sp(2 + lw + 2 + bw + 2), ...parts.flatMap((p, i) => [...(i ? [sp(1)] : []), t(pr(p.label, vw), "d")])]);
  rows.forEach(([l, vs]) => {
    const sc = max > 0 ? bw / max : 0;
    let cum = 0;
    let prev = 0;
    const bar: Seg[] = [];
    vs.forEach((v, i) => {
      cum += Math.max(v, 0);
      const e = Math.round(cum * sc);
      if (e > prev) bar.push(t((m ? pat(i) : "█").repeat(e - prev), hue(i, dm)));
      prev = Math.max(prev, e);
    });
    const tail: Seg[] = cols ? [sp(bw - prev + 2), ...vs.flatMap((v, i) => [...(i ? [sp(1)] : []), t(pr(num(v), vw), vc)])] : [];
    out.push([sp(2), t(ps(l, lw), "d"), sp(2), ...bar, ...tail]);
  });
  out.push([sp(2 + lw + 2), ...parts.flatMap((p, i) => [t(m ? pat(i) : "■", hue(i, dm)), t(` ${p.label}${i < parts.length - 1 ? "   " : ""}`, "d")])]);
  return out;
}

/** A braille field, 2 × 4 dots a cell. */
const BB = [
  [0x01, 0x08],
  [0x02, 0x10],
  [0x04, 0x20],
  [0x40, 0x80],
];
function canvas(cw: number, ch: number) {
  const b = Array.from({ length: ch }, () => Array<number>(cw).fill(0));
  const k = Array.from({ length: ch }, () => Array<string>(cw).fill(""));
  return {
    set(x0: number, y0: number, c?: string) {
      const x = Math.round(x0);
      const y = Math.round(y0);
      if (x < 0 || y < 0 || x >= cw * 2 || y >= ch * 4) return;
      b[y >> 2]![x >> 1]! |= BB[y & 3]![x & 1]!;
      if (c) k[y >> 2]![x >> 1] = c;
    },
    row(r: number, c: string): Line {
      const out: Seg[] = [];
      b[r]!.forEach((v, i) => {
        const ch2 = v ? String.fromCharCode(0x2800 + v) : " ";
        const cls = v ? k[r]![i] || c : "";
        const last = out[out.length - 1];
        if (last && last.k === "t" && last.cls === cls) last.text += ch2;
        else out.push(t(ch2, cls));
      });
      return out;
    },
  };
}
type Canvas = ReturnType<typeof canvas>;

function resample(a: number[], n: number): number[] {
  if (a.length === 0) return [];
  if (a.length === 1 || n < 2) return Array(n).fill(a[0]);
  return Array.from({ length: n }, (_, i) => {
    const x = (i * (a.length - 1)) / (n - 1);
    const j = Math.floor(x);
    const b = a[j + 1] ?? a[j]!;
    return a[j]! + (b - a[j]!) * (x - j);
  });
}

// An axis plot: values right-aligned in their own column, ┤ ticks, the braille field, └ axis, x labels at both ends.
function plot(w: number, H: number, lo: number, hi: number, draw: (cv: Canvas, wd: number, hd: number) => void, o: { title: string | null; right: string | null; x: [string, string] | null; dm: boolean }): Line[] {
  const pw = Math.max(Math.min(60, w - 7), 4);
  const cv = canvas(pw, H);
  draw(cv, pw * 2, H * 4);
  const out: Line[] = [];
  if (o.title !== null || o.right !== null) out.push(lr([t(o.title ?? "", o.dm ? "d" : "b")], o.right !== null ? [t(o.right, "d")] : [], 7 + pw, true));
  for (let r = 0; r < H; r++) {
    const tick = r === 0 || r === H - 1 || r === H >> 1;
    out.push([t(`${pr(tick ? num(Math.round(hi - ((hi - lo) * r) / (H - 1))) : "", 5)} `, "d"), t(tick ? "┤" : "│", "dd"), ...cv.row(r, o.dm ? "dd" : "ac")]);
  }
  out.push([sp(6), t(`└${"─".repeat(pw)}`, "dd")]);
  if (o.x) out.push([sp(7), t(o.x[0], "d"), sp(Math.max(pw - chars(o.x[0]) - chars(o.x[1]), 1)), t(o.x[1], "d")]);
  return out;
}

function lineChart(k: Chart, w: number, fill: boolean, title: string | null, dm: boolean, m: boolean): Line[] {
  const series = (k.series ?? []).filter((s) => (s.values ?? []).length > 0);
  const all = series.flatMap((s) => s.values ?? []);
  let lo = Math.min(...all);
  let hi = Math.max(...all);
  if (fill) lo = Math.min(lo, 0);
  if (hi === lo) hi = lo + 1;
  const labels = k.labels ?? [];
  const last = series[0]?.values?.at(-1);
  const out = plot(
    w,
    fill ? 5 : 6,
    lo,
    hi,
    (cv, wd, hd) => {
      const Y = (v: number) => Math.round(((hi - v) / (hi - lo)) * (hd - 1));
      series.forEach((s, si) => {
        const c = series.length > 1 ? hue(si, dm) : undefined;
        let py: number | null = null;
        resample(s.values ?? [], wd).forEach((v, x) => {
          const y = Y(v);
          const a = fill ? y : Math.min(py ?? y, y);
          const b = fill ? hd - 1 : Math.max(py ?? y, y);
          for (let j = a; j <= b; j++) cv.set(x, j, c);
          py = y;
        });
      });
    },
    { title, right: last !== undefined ? num(last) + (k.unit ?? "") : null, x: labels.length >= 2 ? [labels[0]!, labels[labels.length - 1]!] : null, dm },
  );
  if (series.length > 1) out.push([sp(7), ...series.flatMap((s, i) => [t(m ? `${i + 1}` : "■", hue(i, dm)), t(` ${s.label}  `, "d")])]);
  return out;
}

function scatter(k: Chart, w: number, title: string | null, dm: boolean): Line[] {
  const pts = (k.series ?? []).map((s) => {
    const v = s.values ?? [];
    const p: [number, number][] = [];
    for (let i = 0; i + 1 < v.length; i += 2) p.push([v[i]!, v[i + 1]!]);
    return p;
  });
  const flat = pts.flat();
  const xs = flat.map((p) => p[0]);
  const ys = flat.map((p) => p[1]);
  const [xlo, xhi] = [Math.min(...xs), Math.max(...xs)];
  let [lo, hi] = [Math.min(...ys), Math.max(...ys)];
  if (hi === lo) hi = lo + 1;
  const unit = k.unit ?? "";
  return plot(
    w,
    6,
    lo,
    hi,
    (cv, wd, hd) =>
      pts.forEach((p, si) =>
        p.forEach(([x, y]) => {
          const px = ((x - xlo) / (xhi - xlo || 1)) * (wd - 2);
          const py = ((hi - y) / (hi - lo)) * (hd - 2);
          for (const [a, b] of [[0, 0], [1, 0], [0, 1], [1, 1]] as const) cv.set(px + a, py + b, pts.length > 1 ? hue(si, dm) : undefined);
        }),
      ),
    { title, right: null, x: [num(xlo) + unit, num(xhi) + unit], dm },
  );
}

function sparks(k: Chart, w: number, dm: boolean): Line[] {
  const series = k.series ?? [];
  const unit = k.unit ?? "";
  const lw = Math.min(14, Math.max(0, ...series.map((s) => chars(s.label))) + 2);
  const vw = Math.max(4, ...series.map((s) => chars(num(s.values?.at(-1) ?? 0))));
  const uw = unit ? chars(unit) + 1 : 0;
  const sw = Math.max(w - 2 - lw - 2 - vw - uw, 1);
  return series.map((s) => {
    const v = (s.values ?? []).slice(-sw);
    const last = v.at(-1);
    return [sp(2), t(ps(s.label, lw), "i"), t(v.length ? spark(v) : "", dm ? "dd" : "ac"), t(" ".repeat(sw - v.length + 2), ""), t(pr(last !== undefined ? num(last) : "", vw), dm ? "dd" : "b"), ...(unit ? [t(` ${unit}`, "d")] : [])];
  });
}

// donut: a braille ring, an arc per part, the legend beside it; in mono (or too narrow) a 100% stacked bar.
function donut(k: Chart, w: number, m: boolean, dm: boolean): Line[] {
  const d = pairs(k).map(([l, v]): [string, number] => [l, Math.max(v, 0)]);
  const tot = d.reduce((a, [, v]) => a + v, 0) || 1;
  const lw = Math.min(12, Math.max(0, ...d.map((x) => chars(x[0]))));
  const leg = (i: number): Seg[] => [t(m ? pat(i) : "■", hue(i, dm)), t(` ${ps(d[i]![0], lw)} `, "d"), t(pr(`${Math.round((d[i]![1] / tot) * 100)}%`, 4), dm ? "dd" : "i")];
  if (m || w < 2 + 12 + 3 + 2 + lw + 5) {
    const bw = Math.max(Math.min(40, w - 4), 1);
    let cum = 0;
    let prev = 0;
    const bar = d.map(([, v], i) => {
      cum += v;
      const e = Math.round((cum / tot) * bw);
      const s = t((m ? pat(i) : "█").repeat(Math.max(e - prev, 0)), m ? (dm ? "dd" : "i") : hue(i, dm));
      prev = Math.max(prev, e);
      return s;
    });
    return [[sp(2), ...bar], [], ...d.map((_, i): Line => [sp(2), ...leg(i)])];
  }
  const cv = canvas(12, 6);
  const c = 11.5;
  let cum = 0;
  const edge = d.map(([, v]) => (cum += v) / tot);
  for (let y = 0; y < 24; y++)
    for (let x = 0; x < 24; x++) {
      const r = Math.hypot(x - c, y - c);
      if (r > 11.9 || r < 7.4) continue;
      const a = (Math.atan2(x - c, c - y) / (2 * Math.PI) + 1) % 1;
      const i = edge.findIndex((e) => a < e);
      cv.set(x, y, hue(i < 0 ? d.length - 1 : i, dm));
    }
  const out = Array.from({ length: 6 }, (_, r): Line => [sp(2), ...cv.row(r, "dd"), ...(r > 0 && r - 1 < d.length ? [sp(3), ...leg(r - 1)] : [])]);
  for (let i = 5; i < d.length; i++) out.push([sp(2 + 12 + 3), ...leg(i)]);
  return out;
}

// gauge: one value against its maximum (`values: [value, max]`, max 100 when absent), eighths over a ░ track.
function gauges(k: Chart, w: number, dm: boolean): Line[] {
  const unit = k.unit ?? "";
  const out: Line[] = [];
  (k.series ?? []).forEach((s, i) => {
    const v = s.values?.[0] ?? 0;
    const max = s.values?.[1] ?? 100;
    const vt = `${num(v)} / ${num(max)}${unit}`;
    const bw = Math.max(Math.min(40, w - 2 - 2 - chars(vt) - 2 - 4), 4);
    const f = Math.min(Math.max(max > 0 ? v / max : 0, 0), 1) * bw;
    let full = Math.floor(f);
    let e = Math.round((f - full) * 8);
    if (e === 8) {
      full += 1;
      e = 0;
    }
    if (i > 0) out.push([]);
    out.push([sp(2), t(s.label, "i")]);
    out.push([sp(2), t("█".repeat(full) + (e ? E8[e] : ""), dm ? "dd" : "ac"), t("░".repeat(Math.max(bw - full - (e ? 1 : 0), 0)), "dd"), sp(2), t(vt, "i"), sp(2), t(pr(`${max > 0 ? Math.round((v / max) * 100) : 0}%`, 4), dm ? "dd" : "b")]);
  });
  return out;
}

/** A chart, in `w` cells. */
export function chart(k: Chart, w: number, m: boolean, o: ChartOpts = {}): Line[] {
  const dm = o.dim === true;
  const title = o.bare ? null : (k.title ?? null);
  const head: Line[] = title !== null ? [[t(title, dm ? "d" : "b")]] : [];
  const unit = k.unit ?? "";
  if (!(k.series ?? []).some((s) => (s.values ?? []).length > 0)) return [...head, [sp(2), t("no values", "d")]].map((l) => hfit(l, w));
  let body: Line[];
  switch (k.kind) {
    case "columns":
      body = [...head, ...columns(pairs(k), w, unit, dm)];
      break;
    case "stacked":
      body = [...head, ...stacked(k, w, m, dm)];
      break;
    case "line":
    case "area":
      body = lineChart(k, w, k.kind === "area", title, dm, m);
      break;
    case "scatter":
      body = scatter(k, w, title, dm);
      break;
    case "sparkline":
      body = [...head, ...sparks(k, w, dm)];
      break;
    case "donut":
      body = [...head, ...donut(k, w, m, dm)];
      break;
    case "gauge":
      body = [...head, ...gauges(k, w, dm)];
      break;
    default:
      body = [...head, ...bars(pairs(k), w, unit, dm)];
  }
  return body.map((l) => hfit(l, w));
}

// ── raster ──────────────────────────────────────────────────────────────────

const hex = (c: number): string => (c & 0xffffff).toString(16).padStart(6, "0");

function luma(c: number): number {
  return (0.2126 * ((c >> 16) & 0xff) + 0.7152 * ((c >> 8) & 0xff) + 0.0722 * (c & 0xff)) / 255;
}

/**
 * A raster: half-blocks, two pixels a cell (`▀`, top in front, bottom behind).
 * With row labels, two rows share a cell row: the top one labelled left, the
 * bottom one right. Mono: one pixel a cell, its legend step (or brightness)
 * as `·░▒▓█`. Larger than 64 × 32 (refused by the host) is cut, never scaled.
 */
export function raster(k: Raster, w: number, m: boolean, o: { dim?: boolean } = {}): Line[] {
  const dm = o.dim === true;
  const W = Math.min(k.w, RASTER_MAX_W);
  const H = Math.min(k.h, RASTER_MAX_H);
  const px = (r: number, c: number): number => k.cells[r * k.w + c] ?? 0;
  const rows = k.labels?.rows ?? null;
  const cols = k.labels?.cols ?? [];
  const legend = k.legend ?? [];
  const lc = dm ? "dd" : "d";
  const out: Line[] = [];
  const colHead = (lead: number, span: number): void => {
    if (cols.length === 0) return;
    const a = cols[0]!;
    const b = cols.length > 1 ? cols[cols.length - 1]! : "";
    out.push([sp(lead), t(a, "d"), ...(b ? [sp(Math.max(span - chars(a) - chars(b), 1)), t(b, "d")] : [])]);
  };
  if (m) {
    const lw = rows ? 10 : 2;
    const per = lw + W * 2 <= w ? 2 : 1;
    const cw = Math.max(Math.min(W, Math.floor((w - lw) / per)), 1);
    const step = (v: number): string => {
      const i = legend.findIndex((l) => l.colour === v);
      return STEP[i >= 0 ? Math.min(i, 4) : Math.round(luma(v) * 4)]!;
    };
    colHead(lw, cw * per);
    for (let r = 0; r < H; r++) {
      let s = "";
      for (let c = 0; c < cw; c++) s += step(px(r, c)) + (per === 2 ? " " : "");
      out.push([t(rows ? ps(rows[r] ?? "", lw) : " ".repeat(lw), lc), t(s, dm ? "dd" : "i")]);
    }
    if (legend.length > 0) out.push([sp(lw), t(legend.map((l, i) => `${STEP[Math.min(i, 4)]} ${l.label}`).join("  "), "d")]);
    return out.map((l) => hfit(l, w));
  }
  const L = rows ? 12 : 2;
  const cw = Math.max(Math.min(W, w - L), 1);
  colHead(L, cw);
  for (let r = 0; r < H; r += 2) {
    const cells: Seg[] = [];
    for (let c = 0; c < cw; c++) {
      const top = px(r, c);
      const bot = r + 1 < H ? ` bg#${hex(px(r + 1, c))}` : "";
      cells.push(t("▀", dm ? "dd" : `fg#${hex(top)}${bot}`));
    }
    out.push(
      rows
        ? [t("▀ ", "dd"), t(ps(rows[r] ?? "", 8), lc), sp(2), ...cells, ...(rows[r + 1] !== undefined && r + 1 < H ? [sp(2), t("▄ ", "dd"), t(rows[r + 1]!, lc)] : [])]
        : [sp(L), ...cells],
    );
  }
  if (legend.length > 0) out.push([sp(L), ...legend.flatMap((l, i) => [t("■", dm ? "dd" : `fg#${hex(l.colour)}`), t(` ${l.label}${i < legend.length - 1 ? "  " : ""}`, "d")])]);
  return out.map((l) => hfit(l, w));
}

// ── image ───────────────────────────────────────────────────────────────────

/** Bytes a base64 string decodes to. */
function b64Bytes(data: string): number {
  const body = data.replace(/=+$/, "");
  return Math.floor((body.length * 3) / 4);
}

function size(bytes: number): string {
  return bytes >= 1024 * 1024 ? `${(bytes / (1024 * 1024)).toFixed(1)} MB` : `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

/**
 * An image, as its `alt`: what this client shows on every terminal.
 * shortcut: no picture, even where Kitty, iTerm2 or Sixel would show one — `@getorrery/anim` encodes RGBA but decodes no PNG or JPEG; draw it once a decoder is in.
 */
export function image(k: Image, w: number, m: boolean, o: { dim?: boolean } = {}): Line[] {
  const dims = k.w && k.h ? `${k.w}×${k.h}` : null;
  const words = [k.title ?? k.mime, w < 60 ? null : dims, size(b64Bytes(k.data))].filter((x): x is string => x !== null);
  return [hfit([g(m, "▧", "image", "d"), t(` ${words.join(" · ")}`, "d")], w), ...para([sp(2)], k.alt, w, o.dim ? "dd" : "i")];
}

// ── Placed surfaces: panes and the band (decision 0087) ─────────────────────

/** A placed surface as a client holds it: its node, what the host knows of it, and the surface (absent while it loads). */
export interface PlacedView {
  node: string;
  placed: Placed;
  surface: Surface | null;
}

/** How a placed surface's body is drawn: `from.surfaceLines`, by the caller. */
export type Draw = (s: Surface, w: number) => Line[];

/** Who placed it, as drawn: an extension by its id. */
export function ownerName(owner: string): string {
  return owner.startsWith("ext:") ? owner.slice(4) : owner;
}

/** Its title: the owner's, else the surface's own heading, else its id. */
export function titleOf(v: PlacedView): string {
  const k = v.surface?.kind;
  const own = k && (k.t === "chart" || k.t === "stack" || k.t === "image") ? (k.title ?? null) : null;
  return v.placed.title ?? own ?? v.placed.id;
}

/**
 * The fallback order (decision 0086): a `custom` this client has no renderer
 * for takes the fallback its sender stored with the placement when it carries
 * none itself; with neither, `from` draws its text form. Every core kind is
 * drawn natively.
 */
export function resolved(v: PlacedView): Surface | null {
  const s = v.surface;
  if (!s || s.kind.t !== "custom" || s.kind.fallback || !v.placed.fallback) return s;
  return { ...s, kind: { ...s.kind, fallback: v.placed.fallback } };
}

/** The pane's width at `w` columns. */
export function paneWidth(w: number): number {
  return Math.round(w * PANE_SHARE);
}

/** Whether panes fold into band rows at `w` columns, with `sides` of them open. */
export function panesFold(w: number, sides: number): boolean {
  const p = paneWidth(w);
  return p < PANE_MIN || w - sides * p < THREAD_MIN;
}

function body(v: PlacedView, w: number, m: boolean, draw: Draw, bare: boolean): Line[] {
  const owner = ownerName(v.placed.owner);
  if (v.placed.state === "loading" || !v.surface) return [[spin("lv"), t(` ${owner} starting`, "d")]];
  const s = resolved(v)!;
  const dm = v.placed.state === "stopped";
  const k = s.kind;
  if (k.t === "chart") return chart(k, w, m, { dim: dm, bare });
  const out = draw(s, w);
  return dm ? out.map(dim) : out;
}

/**
 * A pane's rows, `iw` cells wide: each placed surface stacked in arrival
 * order under its head (title and `✕`, then its owner), a stopped one dimmed
 * with the fix.
 */
export function paneLines(vs: PlacedView[], iw: number, m: boolean, draw: Draw, shown?: number): Line[] {
  const out: Line[] = [];
  // Several surfaces in one pane are tabs (decision 0124 §4): their titles, the shown one marked, then only it.
  if (vs.length > 1) {
    const at = Math.min(Math.max(shown ?? 0, 0), vs.length - 1);
    const strip: Line = [];
    vs.forEach((v, i) => {
      if (strip.length > 0) strip.push(t(" ", "dd"));
      strip.push(i === at ? t(`[${titleOf(v)}]`, m ? "b" : "b ac") : t(` ${titleOf(v)} `, "d"));
    });
    out.push(hfit(strip, iw));
    vs = [vs[at]!];
  }
  vs.forEach((v, i) => {
    const owner = ownerName(v.placed.owner);
    const stopped = v.placed.state === "stopped";
    if (i > 0) out.push([]);
    out.push(lr([t(tr(titleOf(v), Math.max(iw - 2, 1)), stopped ? "d" : "b")], [t("✕", "dd")], iw, true));
    out.push([t(owner, "d")]);
    if (stopped) out.push(...para([g(m, "✗", "error", "er"), sp(1)], `${owner} stopped`, iw, "er"), ...para([sp(2)], `/ext restart ${owner}`, iw, "d"));
    else out.push([]);
    out.push(...body(v, iw, m, draw, false));
  });
  return out.map((l) => hfit(l, iw));
}

/** One row of the band: whose it is, and a one-row body `iw` cells wide. */
export interface BandRow {
  owner: string;
  body: (iw: number) => Line;
}

/** A placed surface as a band row: the first row of its body, or loading, or stopped with the fix. */
export function bandRow(v: PlacedView, m: boolean, draw: Draw): BandRow {
  const owner = ownerName(v.placed.owner);
  return {
    owner,
    body: (iw) => {
      const first = body(v, iw, m, draw, true).find((l) => l.length > 0) ?? [t(titleOf(v), "i")];
      if (v.placed.state !== "stopped") return first;
      const mark = [g(m, "✗", "error", "er"), t(` stopped · /ext restart ${owner}`, "er")];
      // Narrow: the state and its fix, never the dimmed content alone (no colour reads dim).
      if (iw < len(mark) + STOPPED_MIN_CONTENT) return mark;
      return lr(dim(first), mark, iw, true);
    },
  };
}

/** A pane folded into one band row (narrow): its first surface's owner, `▸`, its title, and how many more it holds. */
export function foldedRow(vs: PlacedView[], m = false): BandRow {
  const v = vs[0]!;
  const stopped = v.placed.state === "stopped" ? [sp(1), g(m, "✗", "error", "er"), t(" stopped", "er")] : [];
  return {
    owner: ownerName(v.placed.owner),
    body: () => [t("▸ ", "d"), t(titleOf(v), "i"), ...(vs.length > 1 ? [t(` · +${vs.length - 1}`, "d")] : []), ...stopped],
  };
}

/** Below this many columns of content beside it, a stopped row shows only its mark and fix. */
const STOPPED_MIN_CONTENT = 12;

/** The band: owner in a fixed column, one row each, at most {@link BAND_MAX}, then `+N more`. Empty draws nothing. */
export function bandLines(rows: BandRow[], w: number): Line[] {
  if (rows.length === 0) return [];
  const ow = Math.min(Math.max(...rows.map((r) => chars(r.owner))), 16);
  const iw = Math.max(w - ow - 2, 1);
  const out = rows.slice(0, BAND_MAX).map((r): Line => [t(ps(r.owner, ow), "d"), sp(2), ...hfit(r.body(iw), iw)]);
  if (rows.length > BAND_MAX) out.push([t(`+${rows.length - BAND_MAX} more · `, "d"), t("/ui", "b"), t(" lists every placement", "d")]);
  return out.map((l) => hfit(l, w));
}

/** One row of the `ctrl+p` panes list: a side, whether it shows, its mods' titles. */
export interface PaneToggle {
  side: "left" | "right";
  shown: boolean;
  names: string;
}

/** `ctrl+p` (plan 50, "show and hide each pane"): each pane that holds a mod, the cursor on `at`, in a box. Matches orrery-cells `panes_list`. */
export function panesList(rows: readonly PaneToggle[], at: number, w: number, m: boolean): Line[] {
  const inner: Line[] =
    rows.length === 0
      ? [[t("no pane holds a mod", "d")]]
      : rows.map((r, i) => {
          const l: Line = [t(r.shown ? "◉ " : "○ ", r.shown ? "ac" : "d"), t(`pane.${r.side.padEnd(6)}`, "b"), sp(1), t(r.names, r.shown ? "i" : "d")];
          return i === at ? sel(l) : l;
        });
  return boxed(inner, w, { t: [t("panes", "b")], r: [t("ctrl+p", "d")], c: m ? "i" : "ac", k: m ? "heavy" : "round" });
}
