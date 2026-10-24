/**
 * `/extensions` (plan 39 T3.5, decision 0066 §9): the extensions and their
 * processes, live in the overlay — port of `el/extensions.rs`. The host formats
 * every cell; this draws them. Rows are states in words, so mono reads the same.
 */

import { type Item, type Line, fit, ps, sp, t } from "../cells";
import { arrow, out, panelHead } from "./helpers";

/** Under this many columns only the narrow columns show (decision 0066 §9). */
const WIDE = 60;
/** From this many columns every extension column shows; 60 to 89 drops CPU and UP. */
const FULL = 90;

export interface ExtRowV {
  id: string;
  /** Where the copy comes from: `user`, `workspace`, `built-in` or `shipped`. */
  from?: string;
  runtime: string;
  state: string;
  pid: string;
  mem: string;
  cpu: string;
  up: string;
  restarts: string;
  /** It crashed, broke or was skipped: the row names `orrery ext show`. */
  failed?: boolean;
  /** A copy a closer one hides: drawn dim, its state `shadowed`. Absent is false. */
  shadowed?: boolean;
}

export interface ProcRowV {
  pid: string;
  runtime: string;
  mem: string;
  cpu: string;
  up: string;
  hosts: string;
}

/** One row's details, as `orrery ext show` lists them. A third item is the value's style class (`d` is dim). */
export interface DetailV {
  title: string;
  lines: [string, string, string?][];
  failed?: boolean;
}

/** The overlay's props. `detail` set means the details view; otherwise `view` names the table. */
export interface ExtensionsView {
  view?: string;
  rows?: ExtRowV[];
  procs?: ProcRowV[];
  totals?: string;
  detail?: DetailV | null;
  /** The row under the cursor (the client's). */
  cursor?: number | null;
  selected?: number | null;
}

/** The totals in `room` cells: whole ` · ` parts from the left, as many as fit. */
function fitTotals(totals: string, room: number): string {
  let kept = "";
  for (const part of totals.split(" · ")) {
    const next = kept === "" ? part : `${kept} · ${part}`;
    if ([...next].length > room) break;
    kept = next;
  }
  return kept;
}

/** Draw the overlay at `w` cells: the table, its totals, the failed rows' fix, or one row's details. */
export function extensions(p: ExtensionsView, w: number, m: boolean): Item[] {
  if (p.detail) return out(detail(p.detail, w, m));
  const procs = p.view === "processes";
  const rows = p.rows ?? [];
  const procRows = p.procs ?? [];
  const title = procs ? "Processes" : "Extensions";
  // Copies in use: a hidden copy is a row, not another extension.
  const n = procs ? procRows.length : rows.filter((r) => r.shadowed !== true).length;
  const lines: Line[] = [panelHead(w, title, [t(String(n), "d")], "esc close", true, m)];
  const wide = w >= WIDE;
  const cursor = p.cursor ?? p.selected ?? null;
  if (procs) {
    const cells = procRows.map((r) => [r.pid, r.runtime, r.mem, r.cpu, r.up, r.hosts]);
    const keep = wide ? [0, 1, 2, 3, 4, 5] : [0, 2];
    lines.push(...grid(["PID", "RUNTIME", "MEM", "CPU", "UP", "EXTENSIONS"], cells, keep, cursor, [], w));
    if (procRows.length === 0) lines.push([sp(2), t("no processes", "d")]);
  } else {
    if (rows.length === 0) {
      // cells-ts also runs in browsers, where `process` is absent.
      const platform = (globalThis as { process?: { platform?: string } }).process?.platform;
      const sep = platform === "win32" ? "\\" : "/";
      lines.push([sp(2), t(`No extensions in ~${sep}.orrery${sep}extensions or .orrery${sep}extensions`, "d")]);
      lines.push([sp(2), t("orrery install <source>", "d")]);
      return out(lines);
    }
    const cells = rows.map((r) => {
      const state = r.shadowed === true ? "shadowed" : r.state;
      return [r.id, r.from ?? "", r.runtime, state, r.pid, r.mem, r.cpu, r.up, r.restarts];
    });
    // ID FROM RUNTIME STATE PID MEM CPU UP RESTARTS; 60–89 drops CPU and UP, under 60 only ID STATE MEM.
    const keep = w >= FULL ? [0, 1, 2, 3, 4, 5, 6, 7, 8] : wide ? [0, 1, 2, 3, 4, 5, 8] : [0, 3, 5];
    const flags = rows.map((r) => ({ failed: r.failed === true, dim: r.shadowed === true }));
    const head = ["ID", "FROM", "RUNTIME", "STATE", "PID", "MEM", "CPU", "UP", "RESTARTS"];
    lines.push(...grid(head, cells, keep, cursor, flags, w));
    lines.push([sp(2), t(fitTotals(p.totals ?? "", w - 2), "d")]);
  }
  lines.push([sp(2), t(wide ? "p processes · enter details · esc close" : "p processes · enter · esc", "d")]);
  return out(lines);
}

/**
 * Header and rows as plain columns, two spaces apart, the cursor's row marked.
 * Each column is as wide as its widest cell; `keep` picks columns. A failed row
 * is followed by the fix, named by its id (the first cell); a dim row's cells
 * are drawn in the quiet style.
 */
function grid(
  head: string[],
  rows: string[][],
  keep: number[],
  cursor: number | null,
  flags: { failed: boolean; dim: boolean }[],
  w: number,
): Line[] {
  const widths = keep.map((c) => Math.max(head[c]!.length, ...rows.map((r) => [...r[c]!].length)));
  const line = (cells: string[], cls: string, on: boolean | null): Line => {
    const l: Line = [on === null ? sp(2) : arrow(on)];
    cells.forEach((cell, k) => {
      if (k > 0) l.push(sp(2));
      l.push(t(ps(cell, widths[k]!), cls));
    });
    return fit(l, w);
  };
  const lines: Line[] = [line(keep.map((c) => head[c]!), "d", null)];
  rows.forEach((r, i) => {
    const f = flags[i];
    lines.push(line(keep.map((c) => r[c]!), f?.dim ? "d" : "", cursor === i));
    if (f?.failed) lines.push(fit([sp(4), t(`orrery ext show ${r[0]}`, "er")], w));
  });
  return lines;
}

/** One row's details: each fact on its own line, and the fix when the row failed. */
function detail(d: DetailV, w: number, m: boolean): Line[] {
  const lines: Line[] = [panelHead(w, d.title, [], "esc close", true, m)];
  for (const [k, v, cls] of d.lines) lines.push([sp(2), t(ps(k, 10), "d"), t(v, cls ?? "")]);
  if (d.failed) lines.push([sp(2), t(`orrery ext show ${d.title}`, "er")]);
  return lines.map((l) => fit(l, w));
}
