/**
 * The Ctrl K palette's rows and its filter (design/CloudApp-00 `pal`):
 * machines, sessions, then commands; a row matches when its group, label and
 * sub contain the query; eight at most. Pure.
 */

import type { MachineView, SessionView } from "./views";

export type PaletteAction =
  | { kind: "machine"; id: string }
  | { kind: "session"; machine: string; id: string }
  | { kind: "new-session" }
  | { kind: "add" };

export interface PaletteItem {
  /** Unique within one list. */
  value: string;
  group: "Computer" | "Instance" | "Session" | "Command";
  label: string;
  sub: string;
  action: PaletteAction;
}

export const PALETTE_LIMIT = 8;

export function paletteItems(machines: readonly MachineView[], sessions: readonly SessionView[]): PaletteItem[] {
  return [
    ...machines.map(
      (m): PaletteItem => ({
        value: `machine:${m.id}`,
        group: m.isInstance ? "Instance" : "Computer",
        label: m.name,
        sub: `${m.os} · ${m.where}`,
        action: { kind: "machine", id: m.id },
      }),
    ),
    ...sessions.map(
      (s): PaletteItem => ({
        value: `session:${s.key}`,
        group: "Session",
        label: s.id,
        sub: `${s.repo} · ${s.label}`,
        action: { kind: "session", machine: s.machine, id: s.id },
      }),
    ),
    { value: "cmd:new", group: "Command", label: "New session…", sub: "Ctrl N", action: { kind: "new-session" } },
    { value: "cmd:instance", group: "Command", label: "Create an instance", sub: "Machines", action: { kind: "add" } },
    { value: "cmd:connect", group: "Command", label: "Connect a computer", sub: "Machines", action: { kind: "add" } },
  ];
}

/** Case-insensitive substring over `group label sub`; the first [`PALETTE_LIMIT`]. */
export function filterPalette(items: readonly PaletteItem[], query: string, limit = PALETTE_LIMIT): PaletteItem[] {
  const q = query.trim().toLowerCase();
  const hits = q ? items.filter((x) => `${x.group} ${x.label} ${x.sub}`.toLowerCase().includes(q)) : [...items];
  return hits.slice(0, limit);
}

/** Arrow-key movement over the visible rows, wrapping at both ends. */
export function moveActive(index: number, delta: number, count: number): number {
  if (count <= 0) return -1;
  return (((index + delta) % count) + count) % count;
}
