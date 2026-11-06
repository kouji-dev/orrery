/**
 * List 2 · Context, cost & model: the context meter, `/context`, `/cost`, the
 * model picker, the compaction marker — port of `el/context.rs`.
 */

import { type Col, type Item, type Line, type TRow, chars, fit, flow, g, lr, para, pr, ps, rule, sel, sp, spin, t, table } from "../cells";
import { type FooterView, footerLines, roundHalfAway } from "./chrome";
import type { CellV } from "./content";
import { arrow, errLines, out, ov, warnLines } from "./helpers";

/** Rust's `format!("{:.1}", x)`: exact decimal value, ties to even. */
export function fixed1(x: number): string {
  const q = x * 4;
  if (Number.isInteger(q) && q % 2 !== 0) {
    // An exact tie at one decimal (x = k + 0.25 or k + 0.75): round half to even.
    const lo = Math.floor(x * 10);
    const n = lo % 2 === 0 ? lo : lo + 1;
    return (n / 10).toFixed(1);
  }
  return x.toFixed(1);
}

// ── L2·17 · Context-window meter ────────────────────────────────────────────

/** A row over the footer: a warning, work in progress, or a failure. */
export interface Notice {
  /** `warn`, `busy`, `error`. */
  kind: string;
  text: string;
}

/** Draw a notice row. */
export function noticeLines(n: Notice, w: number, m: boolean): Line[] {
  if (n.kind === "busy") return [fit([spin("ac"), t(` ${n.text}`, "d")], w)];
  if (n.kind === "error") return errLines(n.text, w, m);
  return warnLines(n.text, w, m, "warn");
}

/** The footer's meter, and the notice above it near the limit. */
export interface CtxMeterView {
  footer: FooterView;
  notice?: Notice | null;
}

/** 10 cells in the footer; a notice row at 90%, compaction at 95%. */
export function ctxmeter(p: CtxMeterView, w: number, m: boolean): Item[] {
  const o = p.notice != null ? noticeLines(p.notice, w, m) : [];
  o.push(...footerLines(p.footer, w, m));
  return out(o);
}

// ── L2·18 · Context breakdown ───────────────────────────────────────────────

/** A labelled row under an element: `focus  keep the webhook retry`. */
export interface Detail {
  /** `focus`, `loaded`, `compaction`. */
  label: string;
  text: string;
}

/** A share of the context window. */
export interface Part {
  label: string;
  letter: string;
  class: string;
  /** Thousands of tokens. */
  k: number;
}

/** `/context`. */
export interface ContextView {
  title: string;
  parts: Part[];
  total: string;
  /** The window, thousands of tokens; 200 when absent. */
  limit_k?: number;
  /** `ready`, `loading`, `error`; `ready` when absent. */
  state?: string;
  error?: string | null;
  filled?: number | null;
  /** What the grid cannot say: what is loaded, cleared, who answers the top. */
  details?: Detail[];
}

/** A grid of 100 cells, coloured (or lettered) by share, and its legend. */
export function context(p: ContextView, w: number, m: boolean): Item[] {
  const hd = fit([t("Context ", "b"), t(p.title, "d")], w);
  const state = p.state ?? "ready";
  if (state === "loading") return out([hd, [spin("d"), t(" counting tokens…", "d")]]);
  if (state === "error") return out([hd, ...errLines(p.error ?? "", w, m)]);
  const wide = w >= 64;
  const cols = wide ? 20 : 18;
  const cellW = wide ? 2 : 1;
  const n = 100;
  const per = (p.limit_k ?? 200) / n;
  let seq: [string, string][] = [];
  for (const x of p.parts) {
    const c = Math.max(roundHalfAway(x.k / per), 0);
    for (let i = 0; i < c; i++) seq.push([x.letter, x.class]);
  }
  seq = seq.slice(0, n);
  while (seq.length < n) seq.push(["·", "dd"]);
  if (p.filled != null) for (let i = p.filled; i < seq.length; i++) seq[i] = ["·", "dd"];
  const padC = cellW > 1 ? " " : "";
  const grid: Line[] = [];
  for (let i = 0; i < seq.length; i += cols) {
    grid.push(seq.slice(i, i + cols).map(([l, c]) => (m ? t(`${l}${padC}`, l === "·" ? "d" : "i") : t(`■${padC}`, c))));
  }
  // Longer names than the board's first five take their own width.
  const longest = Math.max(0, ...p.parts.map((x) => chars(x.label)));
  const lw = longest <= 9 ? 9 : wide ? longest : longest + 2;
  const leg: Line[] = p.parts.map((x) => [
    m ? t(x.letter, "b") : t("■", x.class),
    t(` ${ps(x.label, lw)}`, "i"),
    t(pr(`${fixed1(x.k)}k`, 7), "d"),
  ]);
  const details = p.details ?? [];
  // With details the title carries the total (board H2-Context-18, by part).
  if (details.length === 0) leg.push([t("  total  ", "d"), t(p.total, "i")]);
  const o: Line[] = [hd, []];
  if (wide) {
    grid.forEach((gr, i) => {
      const l = [...gr, sp(3)];
      if (leg[i] !== undefined) l.push(...leg[i]);
      o.push(l);
    });
    // Parts past the grid's rows stay in the legend's column.
    for (const x of leg.slice(grid.length, Math.max(p.parts.length, grid.length))) o.push([sp(cols * cellW + 3), ...x]);
  } else {
    o.push(...grid);
    o.push([]);
    o.push(...leg.map((l) => fit(l, w)));
  }
  if (details.length > 0) {
    o.push([]);
    const dw = Math.max(14, ...details.map((d) => chars(d.label) + 2));
    for (const d of details) o.push(...para([t(ps(d.label, dw), "d")], d.text, w, "i", null));
  }
  return out(o);
}

// ── L2·19 · Cost / usage ────────────────────────────────────────────────────

/** `/cost`. */
export interface CostView {
  turns?: CellV[][];
  models?: CellV[][];
  session?: string;
  total?: string;
  selected?: number | null;
  /** `ready`, `loading`, `empty`; `ready` when absent. */
  state?: string;
  warn?: string | null;
}

function costCols(): Col[] {
  return [
    { h: "turn", w: 22, flex: true },
    { h: "model", w: 10, p: 2 },
    { h: "tokens", w: 7, right: true },
    { h: "cost", w: 6, right: true },
  ];
}

function trows(rows: CellV[][]): TRow[] {
  return rows.map((r) => ({ c: r.map((c): [string, string | null] => (typeof c === "string" ? [c, null] : [c[0], c[1]])) }));
}

/** Per turn, per model, session total; unknown prices read `—`. */
export function cost(p: CostView, w: number, m: boolean): Item[] {
  const state = p.state ?? "ready";
  if (state === "empty") return out([fit([t("Usage", "b"), t("  this session", "d")], w), [sp(2), t("no turns yet · — tok · $ —", "d")]]);
  if (state === "loading") return out([fit([t("Usage", "b")], w), [spin("d"), t(" fetching prices…", "d")]]);
  const o: Line[] = [fit([t("Usage", "b"), t("  per turn", "d")], w)];
  o.push(...table(costCols(), trows(p.turns ?? []), w, { sel: p.selected ?? null }));
  o.push([]);
  o.push(fit([t("per model", "d")], w));
  o.push(...table(costCols(), trows(p.models ?? []), w, { noHead: true }));
  o.push([]);
  o.push(lr([t("session", "b"), t(`  ${p.session ?? ""}`, "d")], [t(p.total ?? "", "b")], w, true));
  if (p.warn != null) o.push(...warnLines(p.warn, w, m, "warn"));
  return out(o);
}

// ── L2·20 · Model picker ────────────────────────────────────────────────────

/** A model. */
export interface ModelRow {
  id: string;
  caps?: string;
  ctx?: string;
  price?: string;
  blocked?: string | null;
  /** A dim word after it: `in use`, `not on the server yet`. */
  note?: string | null;
}

/** A provider and its models. */
export interface ModelGroup {
  provider: string;
  status: string;
  attention?: boolean;
  models?: ModelRow[];
  loading?: string | null;
}

/** `/model`. */
export interface ModelsView {
  groups?: ModelGroup[];
  selected?: number;
  effort?: number | null;
  error?: string | null;
}

/** Grouped by provider, capabilities as letters, an effort row under it. */
export function models(p: ModelsView, w: number, m: boolean): Item[] {
  const groups = p.groups ?? [];
  if (groups.length === 0) {
    return out(ov([[t("no providers signed in", "i")], [t("/providers to sign in, or run Ollama locally", "d")]], w, m, "Models", null));
  }
  const wide = w >= 64;
  const selected = p.selected ?? 0;
  const rows: Line[] = [];
  let k = 0;
  for (const grp of groups) {
    rows.push(fit([t(grp.provider, "b"), t(`  ${grp.status}`, grp.attention ? "at" : "d")], w - 4));
    if (grp.loading != null) rows.push([spin("d"), t(` ${grp.loading}`, "d")]);
    for (const md of grp.models ?? []) {
      const on = k === selected;
      const dis = md.blocked != null;
      const l: Line = [arrow(on), t(ps(md.id, wide ? 20 : 17), dis ? "dd" : on ? "b" : "i")];
      if (wide) l.push(t(ps(md.caps ?? "", 5), "d"), t(pr(md.ctx ?? "", 5), "d"), t(pr(md.price ?? "", 9), "d"));
      else l.push(t(md.caps ?? "", "d"));
      if (md.blocked != null) l.push(t(`  ${md.blocked}`, "d"));
      if (md.note != null) l.push(t(`  ${md.note}`, md.note === "in use" ? "ok" : "d"));
      rows.push(on ? sel(l) : l);
      k += 1;
    }
  }
  if (p.error != null) {
    rows.push([]);
    rows.push(...errLines(p.error, w - 4, m));
  }
  if (p.effort != null) {
    const e = p.effort;
    const l: Line = [t("effort ", "d")];
    ["low", "medium", "high"].forEach((x, i) => {
      const on = i === e;
      l.push(t(on ? (m ? "(•) " : "● ") : m ? "( ) " : "○ ", on ? "ac" : "dd"));
      l.push(t(`${x}  `, on ? "b" : "d"));
    });
    rows.push([]);
    rows.push(l);
  }
  return out(ov(rows, w, m, "Models", "T tools · V vision · R reasoning"));
}

// ── L2·21 · Compaction marker ───────────────────────────────────────────────

/** Where history was summarized. */
export interface CompactView {
  /** `done`, `running`, `failed`; `done` when absent. */
  state?: string;
  stats?: string;
  busy?: string | null;
  summary?: string;
  open?: boolean;
  selected?: boolean;
  note?: string | null;
  /** Who did it (`by you`, `by the agent`, a compactor's name), or who failed (`my-summariser failed`). */
  who?: string | null;
  /** Rows under the marker: `focus  …`. */
  lines?: Detail[];
}

/** A full-width rule in the thread. */
export function compaction(p: CompactView, w: number, m: boolean): Item[] {
  const r = (l: Line, c: string) => rule(w, l, null, c, "─");
  const state = p.state ?? "done";
  const stats = p.stats ?? "";
  let o: Line[];
  if (state === "running") {
    o = [r([spin("ac"), t(` ${p.busy ?? ""}`, "d")], "dd")];
  } else if (state === "failed") {
    o = [r([g(m, "✗", "error", "er"), t(` ${p.who ?? "compaction failed"}`, "er")], "er"), ...para([sp(2)], p.note ?? "", w, "d", null)];
  } else {
    // Named, the marker keeps who and the key below 64 columns, and the stats drop to a row of their own (board H2-Context-21).
    const short = w < 64 && p.who != null;
    const words: string[] = p.who != null ? [p.who] : [];
    if (!short) words.push(stats);
    if (!p.open && (w >= 64 || short)) words.push("ctrl+o");
    const l = r([t(short ? "summarized " : "history summarized ", "i"), t(`· ${words.join(" · ")}`, "d")], "dd");
    o = [p.selected && !p.open ? sel(l) : l];
    if (short && stats !== "") o.push([sp(2), t(stats, "d")]);
    if (p.open) o.push(...para([t("  │ ", "dd")], p.summary ?? "", w, "it d", null));
    const rows = p.lines ?? [];
    const lw = rows.length > 0 ? Math.max(...rows.map((d) => chars(d.label) + 2)) : 0;
    for (const d of rows) o.push(...flow([sp(2), t(ps(d.label, lw), "d"), t(d.text.replace(/\n/g, " "), "i")], w));
  }
  return out(o);
}
