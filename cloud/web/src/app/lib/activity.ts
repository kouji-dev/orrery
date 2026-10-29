/**
 * A session's activity: the metrics strip and the log tail the session view
 * shows (platform plan 07, "Per-session logs and metrics"), and the one-line
 * summary on the machine detail's session rows. Pure.
 */

import type { SessionLogLine, SessionMetrics } from "../api/types";
import { duration } from "./format";

/** One cell of the metrics strip. */
export interface MetricCell {
  label: string;
  value: string;
  /** The full figure, for the cell's tooltip. */
  title?: string;
}

function thousands(n: number): string {
  return n >= 1000 ? `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k` : String(n);
}

/** `512 MB`, `1.5 GB` (binary units, as Docker counts them). */
export function bytes(n: number | null | undefined): string {
  if (n == null) return "—";
  const mb = n / (1024 * 1024);
  if (mb < 1024) return `${Math.round(mb)} MB`;
  return `${(mb / 1024).toFixed(1).replace(/\.0$/, "")} GB`;
}

/** `37%`; one decimal under 10. */
export function percent(n: number | null | undefined): string {
  if (n == null) return "—";
  return n < 10 ? `${n.toFixed(1).replace(/\.0$/, "")}%` : `${Math.round(n)}%`;
}

/**
 * The strip: turns, tokens, cost, how long it has run, idle, CPU and memory.
 * CPU and memory only when the node measured them (container sessions).
 */
export function metricCells(m: SessionMetrics | null | undefined): MetricCell[] {
  if (!m) return [];
  const cells: MetricCell[] = [
    { label: "Turns", value: m.turns != null ? String(m.turns) : "—" },
    {
      label: "Tokens",
      value: m.tokens.input != null || m.tokens.output != null ? `${thousands(m.tokens.input ?? 0)} in · ${thousands(m.tokens.output ?? 0)} out` : "—",
      title: m.tokens.input != null ? `${m.tokens.input} in, ${m.tokens.output ?? 0} out` : undefined,
    },
    { label: "Cost", value: m.cost_usd != null ? `$${m.cost_usd.toFixed(m.cost_usd < 0.01 && m.cost_usd > 0 ? 4 : 2)}` : "—" },
    { label: "Running for", value: duration(m.duration_s) },
  ];
  if (m.idle_s != null) cells.push({ label: "Idle", value: duration(m.idle_s) });
  if (m.cpu_pct != null) cells.push({ label: "CPU", value: percent(m.cpu_pct) });
  if (m.mem_bytes != null) {
    cells.push({ label: "Memory", value: m.mem_limit_bytes ? `${bytes(m.mem_bytes)} / ${bytes(m.mem_limit_bytes)}` : bytes(m.mem_bytes) });
  }
  return cells;
}

/** `3 turns · 12m · 37% cpu · 512 MB`: a session row's summary, or `""`. */
export function metricsLine(m: SessionMetrics | null | undefined): string {
  if (!m) return "";
  const parts: string[] = [];
  if (m.turns != null) parts.push(`${m.turns} ${m.turns === 1 ? "turn" : "turns"}`);
  if (m.duration_s != null) parts.push(duration(m.duration_s));
  if (m.cpu_pct != null) parts.push(`${percent(m.cpu_pct)} cpu`);
  if (m.mem_bytes != null) parts.push(bytes(m.mem_bytes));
  if (m.last_error) parts.push("error");
  return parts.join(" · ");
}

/** `14:03:27`, local time. */
export function logTime(at: number): string {
  const d = new Date(at * 1000);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${two(d.getHours())}:${two(d.getMinutes())}:${two(d.getSeconds())}`;
}

/** The tail so far plus what came after it: each `seq` once, in order, the last `cap`. */
export function mergeLines(have: readonly SessionLogLine[], more: readonly SessionLogLine[], cap = 500): SessionLogLine[] {
  if (more.length === 0) return have as SessionLogLine[];
  const seen = new Set(have.map((l) => l.seq));
  const out = [...have];
  for (const l of more) {
    if (!seen.has(l.seq)) {
      seen.add(l.seq);
      out.push(l);
    }
  }
  out.sort((a, b) => a.seq - b.seq);
  return out.length > cap ? out.slice(out.length - cap) : out;
}
