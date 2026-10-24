/** Helpers shared by the elements — `el/mod.rs`'s crate-private functions. */

import { type Item, type Line, type Seg, boxed, g, items, para, rule, sp, t } from "../cells";

/** Lines as an element's rows. */
export function out(lines: Line[]): Item[] {
  return items(lines);
}

/** A selection flag that reads `true`, `1` or a string (serde `de_flag`). */
export function flag(v: unknown): boolean {
  if (typeof v === "boolean") return v;
  if (typeof v === "number") return v !== 0;
  if (typeof v === "string") return v !== "";
  return false;
}

/** An overlay: a titled box, accent (heavy in mono), an optional label on the right of its top edge. */
export function ov(rows: Line[], w: number, m: boolean, title: string, right: string | null = null): Line[] {
  return boxed(rows, w, {
    t: [t(title, "b")],
    r: right != null ? [t(right, "d")] : null,
    c: m ? "i" : "ac",
    k: m ? "heavy" : "round",
  });
}

/** `✗ text`, wrapped, in the error class. */
export function errLines(text: string, w: number, m: boolean): Line[] {
  return para([g(m, "✗", "error", "er"), sp(1)], text, w, "er", null);
}

/** `▲ text`, wrapped, in the attention class. */
export function warnLines(text: string, w: number, m: boolean, word: string): Line[] {
  return para([g(m, "▲", word, "at"), sp(1)], text, w, "at", null);
}

/** `s` with the first match of `q` (case-insensitive) marked. */
export function hl(s: string, q: string, m: boolean): Line {
  const lower = s.toLowerCase();
  const ql = q.toLowerCase();
  const b = q === "" ? -1 : lower.indexOf(ql);
  if (b < 0) return [t(s, "i")];
  const i = Array.from(lower.slice(0, b)).length;
  const n = Array.from(ql).length;
  const c = Array.from(s);
  return [t(c.slice(0, i).join(""), "i"), t(c.slice(i, i + n).join(""), m ? "b u" : "b ac"), t(c.slice(i + n).join(""), "i")];
}

/** `❯ ` on the cursor's row, two spaces elsewhere. */
export function arrow(on: boolean): Seg {
  return t(on ? "❯ " : "  ", on ? "ac" : "");
}

/** A dock panel's head: a rule with the title and count, the key on the right. */
export function panelHead(w: number, title: string, count: Line, key: string | null, focused: boolean, m: boolean): Line {
  const l: Line = [t(count.length ? `${title} ` : title, "b"), ...count];
  const c = focused ? (m ? "i" : "ac") : "dd";
  return rule(w, l, key != null ? [t(key, "d")] : null, c, "─");
}
