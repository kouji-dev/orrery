/**
 * The session rail, as data (the prototype's `<aside aria-label="Session">`):
 * the plan, the live changes, the agents, the context meter and where else
 * the session is open. Everything comes from the store; `openIn` is the
 * embedding app's to say (the machine, "this browser").
 */

import type { StoreState } from "@getorrery/client";
import { from, session } from "@getorrery/cells";
import type { DiffLine, ReviewFile } from "@getorrery/ui";

import { diffOf, statusNode } from "./transcript";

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
  /** `added`, `modified`, `deleted` (from the live stream); `modified` for a diff surface. */
  kind: "added" | "modified" | "deleted";
  binary: boolean;
}

/** The right side of the live changes head: where it streams from, or what git did. */
export interface ChangesNote {
  text: string;
  /** `ok` once pushed; `live` while it streams. */
  tone: "ok" | "live";
  /** The note in full (`streaming from <machine>`) when `text` is short for it (the machine alone). */
  title?: string;
}

/** A container session coming up (decision 0046 §3), while it is shown. */
export interface SetupModel {
  phase: string;
  /** The head's words: `installing`, `ready · from cache`, `failed`. */
  label: string;
  /** `run`, `ok`, `err`, `wait`, `dim`. */
  state: string;
  /** The last install lines. */
  lines: string[];
  steps: Array<{ cmd: string; ok: boolean; exitCode: number }>;
  /** The self-heal brief's first line. */
  brief: string | null;
  error: string | null;
  /** No turn can run yet. */
  busy: boolean;
}

export interface RailOptions {
  /** The machine the session runs on, for `streaming from …`. */
  machine?: string | null;
  /** The folded `orrery.session.setup` events. */
  setup?: session.SetupView | null;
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
  /** Totals of `changes`. */
  changesTotal: { files: number; add: number; del: number };
  /** `streaming from <machine>`, `pushed`, `pushed · PR #n`; null when neither is known. */
  changesNote: ChangesNote | null;
  /** The PR a `git.pr` opened. */
  pr: { n: number; url: string | null } | null;
  /** Live changes come from the session's stream (`orrery.session.changes`), not the transcript's diffs. */
  streamed: boolean;
  setup: SetupModel | null;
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

/** The setup block's model, or null when it is not shown. */
export function setupModel(v: session.SetupView | null | undefined): SetupModel | null {
  if (!v || !v.visible || v.phase === "") return null;
  const [label, st] = session.setupHead(v);
  return {
    phase: v.phase,
    label,
    state: st,
    lines: v.steps.length === 0 && (v.phase === "install" || v.phase === "setup") ? [...v.lines] : [],
    steps: v.steps.map((x) => ({ cmd: x.cmd, ok: x.exitCode === 0, exitCode: x.exitCode })),
    brief: v.phase === "self-heal" && v.brief ? (v.brief.split(/\r?\n/)[0] ?? null) : null,
    error: v.phase === "failed" ? (v.error ?? "setup failed") : v.phase === "diagnosis" ? (v.error ?? null) : null,
    busy: session.setupBusy(v),
  };
}

export function rail(state: StoreState, opts: RailOptions = {}): RailModel {
  // The plan: the newest task surface in the session.
  let todos: TodoRow[] = [];
  const changes = new Map<string, ChangeRow>();
  for (const t of state.turns) {
    for (const s of t.surfaces) {
      const k = s.kind;
      if (k.t === "task") {
        todos = (k.items ?? []).map((i) => ({ label: i.label, status: i.status, glyph: GLYPH[i.status] ?? "○" }));
      } else if (k.t === "diff") {
        const row = changes.get(k.path) ?? { path: k.path, add: 0, del: 0, kind: "modified" as const, binary: false };
        for (const h of k.hunks ?? []) for (const l of h.lines ?? []) if (l.kind === "add") row.add += 1; else if (l.kind === "remove") row.del += 1;
        changes.set(k.path, row);
      }
    }
  }
  // The live stream, when the session has one, is the whole set: it wins over the transcript's diffs.
  const streamed = state.changes != null;
  const rows: ChangeRow[] = streamed
    ? session.changedFiles(state.changes).map((c) => ({
        path: c.path,
        add: c.add,
        del: c.del,
        kind: c.kind === "added" || c.kind === "deleted" ? c.kind : "modified",
        binary: c.binary === true,
      }))
    : [...changes.values()];
  const totals = streamed
    ? { files: rows.length, add: state.changes!.totals.add, del: state.changes!.totals.del }
    : { files: rows.length, add: rows.reduce((n, r) => n + r.add, 0), del: rows.reduce((n, r) => n + r.del, 0) };
  const git = session.gitOutcome(state.turns);
  // "streaming from" only once the session streams; before that the transcript's diffs are all there is.
  const note = session.changesNote({ changes: state.changes ?? null, machine: streamed ? (opts.machine ?? null) : null, git });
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
    changes: rows,
    changesTotal: totals,
    changesNote: note ? railNote(note[0], note[1] === "ok" ? "ok" : "live") : null,
    pr: git?.pr != null ? { n: git.pr, url: git.url } : null,
    streamed,
    setup: setupModel(opts.setup),
    agents,
    context: ctx,
    tokens: f?.tokens != null ? from.kilo(f.tokens) : null,
    cost: f?.micro_usd != null ? from.usd(f.micro_usd) : null,
    model: f?.model ?? null,
    live: state.live !== null,
  };
}

/**
 * The session's changed files with their diffs, for a changes view (`orr-changes-panel`, App-00 /
 * CloudApp-00 "open changes →"): the same set the rail lists (the live stream when the session has
 * one, else the transcript's diffs), each with every hunk the transcript holds for it, in order.
 * A file only the stream knows (changed by a command) has no lines: the view says so.
 */
export function changedFiles(state: StoreState): ReviewFile[] {
  const lines = new Map<string, DiffLine[]>();
  const added = new Set<string>();
  for (const t of state.turns) {
    for (const s of t.surfaces) {
      const k = s.kind;
      if (k.t !== "diff") continue;
      const hunks = k.hunks ?? [];
      if (!lines.has(k.path) && hunks.length > 0 && hunks.every((h) => h.old_start === 0 && h.old_lines === 0)) added.add(k.path);
      lines.set(k.path, [...(lines.get(k.path) ?? []), ...diffOf(k.path, hunks).file.lines]);
    }
  }
  const status = (kind: ChangeRow["kind"], path: string): string => (kind === "added" || added.has(path) ? "A" : kind === "deleted" ? "D" : "M");
  return rail(state).changes.map((c) => ({ path: c.path, status: status(c.kind, c.path), add: c.add, del: c.del, lines: lines.get(c.path) ?? [] }));
}

/** The rail names the machine alone (`VECTORGP66`), `streaming from …` in its title; other notes as they are. */
function railNote(text: string, tone: ChangesNote["tone"]): ChangesNote {
  const m = /^streaming from (.+)$/.exec(text);
  return m ? { text: m[1]!, tone, title: text } : { text, tone };
}
