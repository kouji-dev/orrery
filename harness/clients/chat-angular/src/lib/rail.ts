/**
 * The session rail, as data (the prototype's `<aside aria-label="Session">`):
 * the plan, the live changes, the agents, the context meter and where else
 * the session is open. Everything comes from the store; `openIn` is the
 * embedding app's to say (the machine, "this browser").
 */

import type { StoreState } from "@orrery/client";
import { from } from "@orrery/cells";

import { statusNode } from "./transcript";

export interface TodoRow {
  label: string;
  /** `pending`, `running`, `done`, `failed`, `cancelled`. */
  status: string;
  glyph: string;
}

export interface ChangeRow {
  path: string;
  add: number;
  del: number;
}

export interface AgentRow {
  name: string;
  state: string;
  /** A sub-agent, drawn under main. */
  child: boolean;
}

export interface RailModel {
  todos: TodoRow[];
  done: number;
  changes: ChangeRow[];
  agents: AgentRow[];
  context: { used: number; limit: number; pct: number } | null;
  tokens: string | null;
  cost: string | null;
  model: string | null;
  live: boolean;
}

const GLYPH: Record<string, string> = { done: "✓", running: "●", failed: "✗", cancelled: "■", pending: "○" };

interface FooterLike {
  type: "footer";
  model?: string | null;
  tokens?: number | null;
  micro_usd?: number | null;
  context?: { used: number; limit: number } | null;
  views?: string[];
  view_states?: Record<string, string>;
}

/** The footer node, when the host declared one. */
export function footerNode(state: StoreState): FooterLike | null {
  for (const n of Object.values(state.ui?.nodes ?? {})) if (n.type === "footer") return n as unknown as FooterLike;
  return null;
}

export function rail(state: StoreState): RailModel {
  // The plan: the newest task surface in the session.
  let todos: TodoRow[] = [];
  const changes = new Map<string, ChangeRow>();
  for (const t of state.turns) {
    for (const s of t.surfaces) {
      const k = s.kind;
      if (k.t === "task") {
        todos = (k.items ?? []).map((i) => ({ label: i.label, status: i.status, glyph: GLYPH[i.status] ?? "○" }));
      } else if (k.t === "diff") {
        const row = changes.get(k.path) ?? { path: k.path, add: 0, del: 0 };
        for (const h of k.hunks ?? []) for (const l of h.lines ?? []) if (l.kind === "add") row.add += 1; else if (l.kind === "remove") row.del += 1;
        changes.set(k.path, row);
      }
    }
  }
  const f = footerNode(state);
  const st = statusNode(state.ui);
  const agents: AgentRow[] = [{ name: "main", state: state.live ? (st?.state ?? "running") : (st?.state ?? "idle"), child: false }];
  for (const v of f?.views ?? []) {
    if (v === "main") continue;
    agents.push({ name: v, state: f?.view_states?.[v] ?? "running", child: true });
  }
  const ctx = f?.context && f.context.limit > 0 ? { used: f.context.used, limit: f.context.limit, pct: Math.min(100, Math.round((f.context.used / f.context.limit) * 100)) } : null;
  return {
    todos,
    done: todos.filter((t) => t.status === "done").length,
    changes: [...changes.values()],
    agents,
    context: ctx,
    tokens: f?.tokens != null ? from.kilo(f.tokens) : null,
    cost: f?.micro_usd != null ? from.usd(f.micro_usd) : null,
    model: f?.model ?? null,
    live: state.live !== null,
  };
}
