// The catalog's look, as orrery-cells draws it (harness/clients/cells): the
// same glyphs, the same tones; a glyph always carries the meaning, so the
// look survives no colour.
import { signal, type Signal } from "nsh";
import { params } from "../orrery.js";

export const mono = params.mono === true;

const C = {
  d: "#8b949e", // muted
  dd: "#484f58", // rules, frames
  ac: "#58a6ff", // accent
  ok: "#3fb950",
  er: "#f85149",
  at: "#d29922",
  lv: "#58a6ff",
};
/** A cell class's colour; none without colour. */
export function color(c: keyof typeof C | undefined): string | undefined {
  return mono || c === undefined ? undefined : C[c];
}
export const muted = color("d");
export const frame = color("dd");
export const accent = color("ac");

/** A tone's glyph, colour class and word (cells `tone`). */
export function tone(t: string | null | undefined): [string, keyof typeof C, string] {
  switch (t) {
    case "success":
      return ["✓", "ok", "ok"];
    case "error":
      return ["✗", "er", "error"];
    case "warning":
      return ["!", "at", "warn"];
    case "info":
      return ["●", "lv", "info"];
    default:
      return ["·", "d", "note"];
  }
}

/** A status's glyph and colour: running, done, failed, pending, cancelled. */
export function status(s: string | null | undefined): [string, keyof typeof C | undefined] {
  switch (s) {
    case "running":
      return ["●", "lv"];
    case "done":
      return ["✓", "ok"];
    case "failed":
      return ["✗", "er"];
    case "cancelled":
      return ["■", "d"];
    case "pending":
      return ["○", "d"];
    default:
      return [" ", undefined];
  }
}

/**
 * Local view state (open, the selected tab), by node key: the client's own,
 * kept across redraws (decision 0092 §6), never sent.
 */
const local = new Map<string, Signal<any>>();
export function view<T>(key: string, start: T): Signal<T> {
  let s = local.get(key);
  if (!s) {
    s = signal<any>(start);
    local.set(key, s);
  }
  return s as Signal<T>;
}

/** Plain text of anything: a cell `{text}`, a string, a number. */
export function text(v: unknown): string {
  if (v == null) return "";
  if (typeof v === "string") return v;
  if (typeof v === "object" && "text" in (v as any)) return String((v as any).text ?? "");
  if (typeof v === "object" && "label" in (v as any)) return String((v as any).label ?? "");
  return typeof v === "object" ? JSON.stringify(v) : String(v);
}
