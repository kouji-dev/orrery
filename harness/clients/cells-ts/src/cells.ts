/**
 * The terminal design, as cells — a port of the `orrery-cells` crate
 * (`harness/clients/cells/src/lib.rs`), line for line.
 *
 * Every element is a pure function from a view model and a width to
 * {@link Item}s — rows of {@link Seg}ments, each a run of text and the classes
 * that say how it is meant. Widths are counted in terminal cells ({@link cw}),
 * as the Rust counts them with `unicode-width`.
 *
 * Soft and hard fitting: an element is drawn in *soft* mode, where {@link fit}
 * keeps an overflowing line whole for {@link flow} to wrap. Outside an element
 * {@link fit} cuts with an ellipsis. {@link hfit} always cuts.
 */

/** One run of cells. */
export type Seg =
  /** Text, and the classes on it (space separated, possibly empty). */
  | { k: "t"; text: string; cls: string }
  /**
   * The 2-cell mark: an animation in one of its states (decision 0043). How it
   * is drawn (an image, pixels, a glyph) is the client's choice by what the
   * terminal can show.
   */
  | { k: "px"; anim: string; state: string }
  /** The 1-cell spinner, with its class. */
  | { k: "spin"; cls: string }
  /** `w` cells the renderer fills itself (the theme preview). */
  | { k: "blank"; w: number };

/** A row of runs. */
export type Line = Seg[];

/** What fills a {@link Blk}. */
export type Fill =
  /** The mark, large (16 × 8 cells): an animation and a state. */
  | { k: "pixel"; anim: string; state: string }
  | { k: "preview"; lines: Item[]; theme: string };

/** A fixed-width block, and the rows beside it. */
export interface Blk {
  w: number;
  h: number | null;
  fill: Fill;
  lines: Line[];
}

/** What an element draws on one row. */
export type Item = { k: "line"; line: Line } | { k: "blk"; blk: Blk } | { k: "skip" };

/** Code points of a string. */
export function cps(s: string): string[] {
  return Array.from(s);
}

// The Rust crate's `unicode-width`, in ranges: combining marks take none, East Asian wide and emoji two.
const ZERO = /[\p{Mn}\p{Me}\p{Default_Ignorable_Code_Point}\u1160-\u11FF]/u;
const WIDE =
  /[\p{Emoji_Presentation}\u1100-\u115F\u2329\u232A\u2E80-\u303E\u3041-\u33FF\u3400-\u4DBF\u4E00-\u9FFF\uA000-\uA4CF\uA960-\uA97F\uAC00-\uD7A3\uF900-\uFAFF\uFE10-\uFE19\uFE30-\uFE6F\uFF00-\uFF60\uFFE0-\uFFE6\u{16FE0}-\u{16FE4}\u{17000}-\u{18CFF}\u{1B000}-\u{1B2FF}\u{1F200}-\u{1F2FF}\u{20000}-\u{3FFFD}]/u;

/** Cells one code point takes on a terminal: 2 for CJK and emoji, 0 for a combining mark, else 1. */
export function cw(ch: string): number {
  const c = ch.codePointAt(0) ?? 0;
  // ASCII, Latin-1 and a control (drawn as `�`) are one cell.
  if (c < 0x300) return 1;
  if (ZERO.test(ch)) return 0;
  return WIDE.test(ch) ? 2 : 1;
}

/** Cells in a string: the sum of {@link cw}. */
export function chars(s: string): number {
  let n = 0;
  for (const ch of s) n += cw(ch);
  return n;
}

/** The longest start of `s` that fits in `n` cells. */
function takeW(s: string, n: number): string {
  let used = 0;
  let i = 0;
  for (const ch of s) {
    used += cw(ch);
    if (used > n) break;
    i += ch.length;
  }
  return s.slice(0, i);
}

function rep(s: string, n: number): string {
  return n > 0 ? s.repeat(n) : "";
}

/** How many cells a run takes. */
export function segWidth(s: Seg): number {
  switch (s.k) {
    case "t":
      return chars(s.text);
    case "px":
      return 2;
    case "spin":
      return 1;
    case "blank":
      return s.w;
  }
}

/** A line as an item. */
export function lineItem(line: Line): Item {
  return { k: "line", line };
}

// ── Building runs ───────────────────────────────────────────────────────────

/** A run of text with classes. */
export function t(text: string, cls: string): Seg {
  return { k: "t", text, cls };
}

/** `n` spaces, unstyled. */
export function sp(n: number): Seg {
  return { k: "t", text: rep(" ", n), cls: "" };
}

/** The Orrery mark in `state`: the one animation the host sends today (decision 0043). */
export function px(state: string, anim = "orrery"): Seg {
  return { k: "px", anim, state };
}

/** The spinner, in a class (`ac` when none). */
export function spin(cls: string): Seg {
  return { k: "spin", cls: cls === "" ? "ac" : cls };
}

/** The glyph in colour, the `[word]` in mono (bold when an error or a warning). */
export function g(m: boolean, glyph: string, word: string, cls: string): Seg {
  if (m) return t(`[${word}]`, cls === "er" || cls === "at" ? "b" : "i");
  return t(glyph, cls);
}

/** The agent-state mark: the pixel mark in colour, `[state]` in mono. */
export function mark(m: boolean, state: string): Seg {
  return m ? t(`[${state}]`, "b") : px(state);
}

/** Cells in a line. */
export function len(l: Line): number {
  let n = 0;
  for (const s of l) n += segWidth(s);
  return n;
}

// ── Fitting ─────────────────────────────────────────────────────────────────

let SOFT = 0;

/** Run `f` in soft mode, where {@link fit} keeps a line whole for {@link flow}. */
export function soft<R>(f: () => R): R {
  const prev = SOFT;
  SOFT = 1;
  try {
    return f();
  } finally {
    SOFT = prev;
  }
}

function isSoft(): boolean {
  return SOFT !== 0;
}

/**
 * What a terminal may be handed of `s` (audit #5), as ratatui's `printable`: every control
 * character (ESC, BEL, CR, the C1 range…) is drawn as `�`, so text from a model, a tool or a
 * feed can never send the terminal an order.
 */
export function printable(s: string): string {
  // A tab has no width of its own in a cell: a space, never a mark.
  return s.replace(/\t/g, " ").replace(/[\u0000-\u001f\u007f-\u009f]/g, "�");
}

/** Cut a line to `w` cells, ending in `…`. */
export function hfit(l: Line, w: number): Line {
  if (len(l) <= w) return l;
  const o: Line = [];
  let n = 0;
  for (const s of l) {
    const k = segWidth(s);
    if (n + k + 1 <= w) {
      o.push(s);
      n += k;
      continue;
    }
    let cls: string;
    if (s.k === "t") {
      const r = w - 1 - n;
      if (r > 0) o.push(t(takeW(s.text, r), s.cls));
      cls = s.cls;
    } else {
      cls = "d";
    }
    o.push(t("…", cls));
    break;
  }
  return o;
}

/** {@link hfit}, except in soft mode, where the line is kept for {@link flow}. */
export function fit(l: Line, w: number): Line {
  return isSoft() ? l : hfit(l, w);
}

/** Pad a line to `w` cells, or fit it. */
export function pad(l: Line, w: number): Line {
  const n = len(l);
  if (n < w) return [...l, sp(w - n)];
  return fit(l, w);
}

/** `a` on the left, `b` on the right. With `keep`, `a` is cut before `b` is dropped. */
export function lr(a: Line, b: Line, w: number, keep: boolean): Line {
  const n = len(a);
  const m = len(b);
  if (n + m < w) return [...a, sp(w - n - m), ...b];
  if (keep && m + 4 < w) {
    const fa = hfit(a, w - m - 1);
    const gap = Math.max(w - len(fa) - m, 1);
    return [...fa, sp(gap), ...b];
  }
  return fit(a, w);
}

/** A line centred in `w` cells. */
export function center(l: Line, w: number): Line {
  const lead = Math.floor((w - len(l)) / 2);
  return [sp(lead), ...l];
}

/** Cut text to `n` cells from the right, ending in `…`. */
export function tr(s: string, n: number): string {
  if (chars(s) <= n) return s;
  return takeW(s, Math.max(n - 1, 0)) + "…";
}

/** Cut text to `n` cells from the left, starting with `…`. */
export function trL(s: string, n: number): string {
  if (chars(s) <= n) return s;
  const c = cps(s);
  const room = Math.max(n - 1, 0);
  let used = 0;
  let from = c.length;
  while (from > 0 && used + cw(c[from - 1]) <= room) used += cw(c[--from]);
  return "…" + c.slice(from).join("");
}

/** Text cut and padded to exactly `n` cells, left-aligned. */
export function ps(s: string, n: number): string {
  const x = tr(s, n);
  return x + rep(" ", n - chars(x));
}

/** Text cut and padded to exactly `n` cells, right-aligned. */
export function pr(s: string, n: number): string {
  const x = tr(s, n);
  return rep(" ", n - chars(x)) + x;
}

/** Word-wrap text to `n` cells (at least 4), hard-breaking long words. */
export function wrap(text: string, n0: number): string[] {
  const n = Math.max(n0, 4);
  const out: string[] = [];
  for (const para of text.split("\n")) {
    let line = "";
    let lw = 0;
    for (const w of para.split(" ")) {
      const ww = chars(w);
      if (line === "") {
        line = w;
        lw = ww;
      } else if (lw + 1 + ww <= n) {
        line += " " + w;
        lw += 1 + ww;
      } else {
        out.push(line);
        line = w;
        lw = ww;
      }
      if (lw > n) {
        // One pass: re-splitting the rest per chunk was quadratic in a long word.
        let row = "";
        let rw = 0;
        for (const ch of line) {
          const k = cw(ch);
          if (rw + k > n && rw > 0) {
            out.push(row);
            row = "";
            rw = 0;
          }
          row += ch;
          rw += k;
        }
        line = row;
        lw = rw;
      }
    }
    out.push(line);
  }
  return out;
}

// ── Boxes and rules ─────────────────────────────────────────────────────────

/**
 * The rows a request's text takes, `w` cells wide: the twin of the Rust `request_rows` (run9 §11).
 * A line break starts a row, a tab is a space, a character that would not show is written out as
 * `\u{hex}`, and a row breaks after the last space that fits, else at the cell limit.
 */
export function requestRows(text: string, w: number): string[] {
  const n = Math.max(w, 1);
  const rows: string[] = [];
  const parts = text.split("\n");
  parts.forEach((part, i) => {
    const line = i < parts.length - 1 && part.endsWith("\r") ? part.slice(0, -1) : part;
    requestLine(line, n, rows);
  });
  return rows;
}

/** A character as drawn (or its escape), its cells, and whether a row may break after it. */
interface RequestUnit {
  text: string;
  w: number;
  space: boolean;
}

/** Characters that do not show as themselves: written out, never sent to the terminal. */
function written(ch: string): boolean {
  const c = ch.codePointAt(0) ?? 0;
  return (
    c < 0x20 ||
    (c >= 0x7f && c <= 0x9f) ||
    c === 0xad ||
    c === 0xa0 ||
    c === 0x34f ||
    c === 0x115f ||
    c === 0x1160 ||
    c === 0x1680 ||
    c === 0x205f ||
    c === 0x202f ||
    c === 0x2800 ||
    c === 0x3000 ||
    c === 0x3164 ||
    c === 0xffa0 ||
    (c >= 0x2000 && c <= 0x200a) ||
    (c >= 0xfe00 && c <= 0xfe0f) ||
    (c >= 0xe0100 && c <= 0xe01ef) ||
    c === 0x61c ||
    c === 0x180e ||
    c === 0xfeff ||
    (c >= 0x200b && c <= 0x200f) ||
    (c >= 0x2028 && c <= 0x202e) ||
    (c >= 0x2060 && c <= 0x206f) ||
    (c >= 0xfff9 && c <= 0xfffb) ||
    (c >= 0xe0000 && c <= 0xe007f)
  );
}

function requestLine(line: string, w: number, rows: string[]): void {
  const cs = Array.from(line);
  if (cs.length === 0) {
    rows.push("");
    return;
  }
  const units: RequestUnit[] = [];
  cs.forEach((ch) => {
    let text: string;
    let cells: number;
    if (ch === "\t") {
      text = " ";
      cells = 1;
    } else if (written(ch)) {
      text = `\\u{${(ch.codePointAt(0) ?? 0).toString(16)}}`;
      cells = text.length;
    } else {
      text = ch;
      cells = cw(ch);
    }
    // A zero-width mark (a combining one, a joiner) stays with the character before it.
    if (cells === 0 && units.length > 0) {
      units[units.length - 1].text += text;
      return;
    }
    units.push({ text, w: cells, space: text === " " });
  });
  let start = 0;
  while (start < units.length) {
    let end = start;
    let used = 0;
    let brk = -1;
    while (end < units.length && used + units[end].w <= w) {
      used += units[end].w;
      end++;
      if (units[end - 1].space) brk = end;
    }
    const cut = end === units.length ? end : brk > 0 ? brk : Math.max(end, start + 1);
    rows.push(units.slice(start, cut).map((u) => u.text).join(""));
    start = cut;
  }
}

/** Which box-drawing set. */
export type BoxKind = "round" | "square" | "heavy" | "double" | "dashed";

function boxChars(k: BoxKind): string[] {
  switch (k) {
    case "round":
      return cps("╭╮╰╯─│");
    case "square":
      return cps("┌┐└┘─│");
    case "heavy":
      return cps("┏┓┗┛━┃");
    case "double":
      return cps("╔╗╚╝═║");
    case "dashed":
      return cps("┌┐└┘┄┆");
  }
}

/** How a box is drawn: its set, its colour class, and what its borders say. */
export interface BoxOpts {
  /** The set; round when absent. */
  k?: BoxKind;
  /** The border's class; `dd` when empty. */
  c?: string;
  /** Top-left label. */
  t?: Line | null;
  /** Top-right label. */
  r?: Line | null;
  /** Bottom-left label. */
  bl?: Line | null;
  /** Bottom-right label. */
  b?: Line | null;
}

function edge(k: string[], lCh: string, rCh: string, l: Line | null | undefined, r: Line | null | undefined, w: number, c: string): Line {
  const h = k[4];
  let ls: Line = l != null ? [t(`${lCh}${h} `, c), ...l, t(" ", c)] : [t(`${lCh}${h}`, c)];
  let rs: Line = r != null ? [t(" ", c), ...r, t(` ${h}${rCh}`, c)] : [t(`${h}${rCh}`, c)];
  if (len(ls) + len(rs) > w) rs = [t(`${h}${rCh}`, c)];
  if (len(ls) + len(rs) > w) ls = hfit(ls, Math.max(w - len(rs), 0));
  const fill = Math.max(w - (len(ls) + len(rs)), 0);
  return [...ls, t(rep(h, fill), c), ...rs];
}

/** Rows in a box `w` wide; the rows are flowed to `w - 4` first. */
export function boxed(inner: Line[], w: number, o: BoxOpts = {}): Line[] {
  const k = boxChars(o.k ?? "round");
  const c = o.c == null || o.c === "" ? "dd" : o.c;
  const iw = Math.max(w - 4, 0);
  const out: Line[] = [edge(k, k[0], k[1], o.t, o.r, w, c)];
  for (const l0 of inner) {
    for (const l of flow(l0, iw)) {
      out.push([t(`${k[5]} `, c), ...pad(l, iw), t(` ${k[5]}`, c)]);
    }
  }
  out.push(edge(k, k[2], k[3], o.bl, o.b, w, c));
  return out;
}

/** A rule `w` wide, carrying a label on the left and one on the right. */
export function rule(w: number, l: Line | null | undefined, r: Line | null | undefined, c: string, ch: string): Line {
  let left: Line = l != null && l.length > 0 ? [t(`${ch}${ch} `, c), ...l, t(" ", c)] : [];
  let right: Line = r != null && r.length > 0 ? [t(" ", c), ...r, t(` ${ch}${ch}`, c)] : [];
  if (len(left) + len(right) + 2 > w) right = [];
  if (len(left) + 2 > w) left = hfit(left, Math.max(w - 2, 0));
  const fill = Math.max(w - (len(left) + len(right)), 0);
  return [...left, t(rep(ch, fill), c), ...right];
}

/** {@link rule} with `─`. */
export function ruleD(w: number, l: Line, r: Line | null | undefined, c: string): Line {
  return rule(w, l, r, c, "─");
}

// ── Classes ─────────────────────────────────────────────────────────────────

function addCls(c: string, extra: string): string {
  return `${c} ${extra}`.trim();
}

/** Mark a line selected: every text run gains `sel`. */
export function sel(l: Line): Line {
  return l.map((s) => (s.k === "t" ? t(s.text, addCls(s.cls, "sel")) : s));
}

/** Dim a line: every text run becomes `dd`. */
export function dim(l: Line): Line {
  return cls(l, "dd");
}

/** Every text run of a line in one class. */
export function cls(l: Line, c: string): Line {
  return l.map((s) => (s.k === "t" ? t(s.text, c) : s));
}

// ── Shared blocks ───────────────────────────────────────────────────────────

/** Key hints — `enter send|esc stop` — dropping whatever does not fit in `w`. */
export function keys(spec: string, w: number, lead: number): Line {
  const o: Line = lead > 0 ? [sp(lead)] : [];
  const base = lead > 0 ? 1 : 0;
  let n = lead;
  for (const p of spec.split("|")) {
    const j = p.indexOf(" ");
    const k = j >= 0 ? p.slice(0, j) : p;
    const lb = j >= 0 ? p.slice(j) : "";
    const add = (o.length > base ? 3 : 0) + chars(k) + chars(lb);
    if (n + add > w) break;
    if (o.length > base) o.push(t(" · ", "dd"));
    o.push(t(k, "d2"));
    o.push(t(lb, "d"));
    n += add;
  }
  return o;
}

/** Text wrapped after a lead-in; continuation rows are indented by its width, or start with `cont`. */
export function para(first: Line, text: string, w: number, c: string, cont: Seg | null = null): Line[] {
  const k = len(first);
  return wrap(text, w - k).map((x, i) => {
    const l: Line = i === 0 ? [...first] : [cont ?? sp(k)];
    l.push(t(x, c));
    return l;
  });
}

/** The user's prompt echoed: `> …` on a tinted band. */
export function user(text: string, w: number): Line[] {
  return wrap(text, w - 2).map((x, i) => {
    const fill = Math.max(w - 2 - chars(x), 0);
    return [t(i === 0 ? "> " : "  ", "bgp d"), t(x, "bgp i"), sp(0), t(rep(" ", fill), "bgp")];
  });
}

/** Model prose under a `●` gutter; with `caret`, the caret after the last character. */
export function prose(text: string, w: number, dimmed: boolean, caret: boolean): Line[] {
  const c = dimmed ? "dd" : "i";
  const ls = para([t("● ", c)], text, w, c, null);
  if (caret) {
    const last = ls[ls.length - 1];
    if (len(last) < w) last.push(t(" ", "cur"));
    else ls.push([sp(2), t(" ", "cur")]);
  }
  return ls;
}

/** A tool call's state. */
export type ToolState = "ok" | "run" | "err" | "wait" | "deny" | "dim";

function toolLook(s: ToolState): [string, string, string] {
  switch (s) {
    case "ok":
      return ["●", "ok", "ok"];
    case "run":
      return ["●", "lv blink", "running"];
    case "err":
      return ["●", "er", "error"];
    case "wait":
      return ["●", "at", "waiting"];
    case "deny":
      return ["●", "dd", "denied"];
    case "dim":
      return ["●", "dd", ""];
  }
}

/** A tool call's head row: `● Name args      dur`. */
export function tool(name: string, args: string, w: number, m: boolean, st: ToolState, dur: string | null | undefined, selected: boolean): Line[] {
  const [glyph, c, word] = toolLook(st);
  const right: Line = [];
  if (m && word !== "") {
    right.push(t(`[${word}]`, st === "err" || st === "wait" ? "b" : "i"));
    right.push(sp(dur != null ? 1 : 0));
  }
  if (dur != null) right.push(t(dur, st === "run" ? "lv" : "d"));
  const left: Line = [t(`${glyph} `, m ? "i" : c), t(name, st === "deny" ? "dd" : "b"), t(` ${args}`, "d")];
  const l = lr(left, right, w, true);
  return [selected ? sel(l) : l];
}

/** A tool result under `⎿` (or aligned under one, when not `first`). */
export function res(text: string, w: number, c: string, first: boolean): Line[] {
  return para([t(first ? "  ⎿ " : "    ", "dd")], text, w, c, null);
}

/** How a turn ended. */
export type Outcome = "done" | "interrupted" | "error";

/** The line that closes a turn. */
export function outcome(k: Outcome, detail: string, w: number, m: boolean): Line {
  const [glyph, c, word] =
    k === "done" ? ["✓ done", "ok", "done"] : k === "interrupted" ? ["× interrupted", "at", "interrupted"] : ["✗ error", "er", "error"];
  return fit([m ? t(`[${word}]`, "b") : t(glyph, c), t(` · ${detail}`, "d")], w);
}

// ── Tables ──────────────────────────────────────────────────────────────────

/** A table column. */
export interface Col {
  /** Header. */
  h: string;
  /** Width in cells. */
  w: number;
  /** Right-aligned. */
  right?: boolean;
  /** Drop priority: the highest goes first; `0` never drops. */
  p?: number;
  /** Takes the slack. */
  flex?: boolean;
  /** Cuts from the left. */
  trl?: boolean;
}

/** A table row: cells, each with an optional class. */
export interface TRow {
  c: [string, string | null][];
  dis?: boolean;
  cls?: string | null;
}

/** How a table is drawn. */
export interface TableOpts {
  /** Cells before the first column; `2` when absent. */
  lead?: number | null;
  noHead?: boolean;
  /** The sorted column, and whether descending. */
  sort?: [number, boolean] | null;
  hfocus?: number | null;
  sel?: number | null;
}

/** A table that drops columns by priority rather than wrap. */
export function table(cols: Col[], rows: TRow[], w: number, o: TableOpts = {}): Line[] {
  const lead = o.lead ?? 2;
  let vis: [number, Col][] = cols.map((c, i) => [i, { ...c }]);
  const tot = (v: [number, Col][]) => v.reduce((a, c) => a + c[1].w, 0) + Math.max(v.length - 1, 0) * 2 + lead;
  while (tot(vis) > w) {
    let best = -1;
    let bp = 0;
    vis.forEach((c, i) => {
      const p = c[1].p ?? 0;
      if (p > 0 && (best < 0 || p > bp)) {
        best = i;
        bp = p;
      }
    });
    if (best < 0) break;
    vis = vis.filter((_, i) => i !== best);
  }
  const slack = w - tot(vis);
  const fx = vis.find((c) => c[1].flex);
  if (fx) fx[1].w = Math.max(fx[1].w + slack, 4);
  const cell = (v: [string, string | null], c: Col, k: string): Seg => {
    const s = c.trl ? trL(v[0], c.w) : v[0];
    const text = c.right ? pr(s, c.w) : ps(s, c.w);
    return t(text, v[1] ?? k);
  };
  const out: Line[] = [];
  if (!o.noHead) {
    const h: Line = [sp(lead)];
    vis.forEach(([i, c], j) => {
      if (j > 0) h.push(sp(2));
      let lab = c.h;
      if (o.sort != null && o.sort[0] === i) lab += o.sort[1] ? " ▾" : " ▴";
      const text = c.right ? pr(lab, c.w) : ps(lab, c.w);
      h.push(t(text, o.hfocus === i ? "b u" : "b"));
    });
    out.push(h);
  }
  rows.forEach((r, ri) => {
    const isSel = o.sel === ri;
    let l: Line = [isSel ? t("❯ ", "ac") : sp(lead)];
    const k = r.dis ? "dd" : r.cls ?? "i";
    vis.forEach(([i, c], j) => {
      if (j > 0) l.push(sp(2));
      const v = r.c[i] ?? ["", null];
      l.push(cell(v, c, k));
    });
    if (r.dis) l = dim(l);
    out.push(isSel ? sel(l) : l);
  });
  return out;
}

// ── Flow ────────────────────────────────────────────────────────────────────

type Unit = { ch: string; cls: string } | { obj: Seg };

function uw(u: Unit): number {
  return "ch" in u ? cw(u.ch) : segWidth(u.obj);
}

function isSpace(u: Unit | undefined): boolean {
  return u !== undefined && "ch" in u && u.ch === " ";
}

function build(units: Unit[]): Line {
  const o: Line = [];
  for (const u of units) {
    if ("obj" in u) {
      o.push(u.obj);
      continue;
    }
    const last = o[o.length - 1];
    if (last && last.k === "t" && last.cls === u.cls) {
      o[o.length - 1] = t(last.text + u.ch, last.cls);
      continue;
    }
    o.push(t(u.ch, u.cls));
  }
  return o;
}

/** Wrap a line that overflows `w` at word boundaries; the continuation is indented under the text. */
export function flow(l: Line, w: number): Line[] {
  if (len(l) <= w) return [l];
  const it: Unit[] = [];
  for (const s of l) {
    if (s.k === "t") for (const ch of s.text) it.push({ ch, cls: s.cls });
    else it.push({ obj: s });
  }
  let ind = 0;
  while (ind < it.length && isSpace(it[ind])) ind++;
  let k = ind;
  while (k < it.length && k < ind + 4 && !isSpace(it[k])) k++;
  if (k < it.length && k - ind <= 3 && isSpace(it[k])) ind = k + 1;
  ind = Math.min(ind, 12);
  const out: Line[] = [];
  let rest = it;
  let first = true;
  while (rest.length > 0) {
    const lead = first ? 0 : ind;
    const room = Math.max(w - lead, 0);
    let n = 0;
    let used = 0;
    let br: number | null = null;
    while (n < rest.length && used + uw(rest[n]) <= room) {
      if (isSpace(rest[n])) br = n;
      used += uw(rest[n]);
      n++;
    }
    const row: Line = lead > 0 ? [sp(lead)] : [];
    if (n >= rest.length) {
      row.push(...build(rest));
      out.push(row);
      break;
    }
    const cut = br != null && br > 0 ? br : Math.max(n, 1);
    row.push(...build(rest.slice(0, cut)));
    out.push(row);
    rest = rest.slice(cut);
    let s = 0;
    while (s < rest.length && isSpace(rest[s])) s++;
    rest = rest.slice(s);
    first = false;
  }
  return out;
}

/** Flow every line of an element's rows to `w`; blocks pass through. */
export function flowItems(items: Item[], w: number): Item[] {
  const o: Item[] = [];
  for (const i of items) {
    if (i.k === "line") for (const l of flow(i.line, w)) o.push(lineItem(l));
    else o.push(i);
  }
  return o;
}

/** Lines as items. */
export function items(lines: Line[]): Item[] {
  return lines.map(lineItem);
}

/** The text runs of a line, joined — for tests and plain output. */
export function plain(l: Line): string {
  return l
    .map((s) => {
      switch (s.k) {
        case "t":
          return s.text;
        case "px":
          return "  ";
        case "spin":
          return "✻";
        case "blank":
          return " ".repeat(s.w);
      }
    })
    .join("");
}
