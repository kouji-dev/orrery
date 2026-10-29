import { from } from "@orrery/cells";
import type { DiffComment, ReviewFile } from "@orrery/ui";

import type { ReviewComment } from "../agents/review.store";
import type { AgentFile, AgentStatus, ChatTabTarget } from "../models";

/**
 * The deck's model (design App-01): one card per agent, whatever runs it — an
 * external agent in a PTY (Claude Code, Codex, …) or a harness session on this
 * machine's node or on another machine through the relay. Pure: the specs
 * drive these functions directly.
 */
export interface DeckCard {
  /** `agent:<id>` or `harness:<local|relay>:<address>`. */
  id: string;
  source: "agent" | "harness";
  /** An external agent's id. */
  agentId?: string;
  /** A harness session's address. */
  chat?: ChatTabTarget;
  name: string;
  /** The group heading: the project (or the repository a session works in, or its machine). */
  group: string;
  groupKey: string;
  status: AgentStatus;
  /** The tool badge: `claude`, `codex`, … or `orrery` for a harness session. */
  tool: string;
  model: string;
  /** `local`, or the machine's name. */
  machine: string;
  /** Prompts waiting on the person. */
  needs: number;
  /** The tooltip: the agent's task, or the session's label. */
  title?: string;
  branch?: string;
  projectId?: string;
  /** A harness session: when it started (ms), for the elapsed clock. */
  startedMs?: number;
  /** A harness session's live changes (platform plan 07), once it streams them. */
  changes?: { files: number; add: number; del: number };
  /** A harness session's container setup (decision 0046 §3): shown while it comes up, and when it failed. */
  setup?: "setting up" | "setup failed";
  /** What the session has cost, when its row carries it (Orrery Cloud's heartbeat): `$0.42`. */
  cost?: string;
}

export interface DeckGroup {
  key: string;
  name: string;
  cards: DeckCard[];
}

/** The order the spec draws: blocked, running, waiting, done, then the quiet ones. */
export const STATUS_RANK: Record<AgentStatus, number> = {
  blocked: 0,
  running: 1,
  waiting: 2,
  done: 3,
  queued: 4,
  idle: 5,
};

/** What a status says, in the detail header and the cards' titles. */
export const STATUS_LABEL: Record<AgentStatus, string> = {
  blocked: "needs you",
  running: "running",
  waiting: "waiting",
  done: "done",
  queued: "queued",
  idle: "idle",
};

function byStatusThenName(a: DeckCard, b: DeckCard): number {
  return STATUS_RANK[a.status] - STATUS_RANK[b.status] || a.name.localeCompare(b.name) || a.id.localeCompare(b.id);
}

/**
 * Cards grouped (groups keep the order they first appear in: projects as the
 * sidebar lists them, then repositories and machines), each group ordered
 * blocked → running → waiting → done → queued → idle. `flat` is the walk order:
 * exactly what the rail draws, top to bottom.
 */
export function orderDeck(cards: readonly DeckCard[]): { groups: DeckGroup[]; flat: DeckCard[] } {
  const groups = new Map<string, DeckGroup>();
  for (const c of cards) {
    let g = groups.get(c.groupKey);
    if (!g) {
      g = { key: c.groupKey, name: c.group, cards: [] };
      groups.set(c.groupKey, g);
    }
    g.cards.push(c);
  }
  const out = [...groups.values()].map((g) => ({ ...g, cards: [...g.cards].sort(byStatusThenName) }));
  return { groups: out, flat: out.flatMap((g) => g.cards) };
}

/** `j` / `k`: the next or previous card, stopping at the ends. No selection: the first (or last). */
export function walk(flat: readonly DeckCard[], current: string | null, dir: 1 | -1): string | null {
  if (!flat.length) return null;
  const i = current ? flat.findIndex((c) => c.id === current) : -1;
  if (i < 0) return (dir === 1 ? flat[0] : flat[flat.length - 1])!.id;
  const j = Math.min(flat.length - 1, Math.max(0, i + dir));
  return flat[j]!.id;
}

/** ⌥N: the next blocked card after the current one, wrapping round; `null` when none needs you. */
export function nextBlocked(flat: readonly DeckCard[], current: string | null): string | null {
  const blocked = (c: DeckCard) => c.status === "blocked" || c.needs > 0;
  if (!flat.some(blocked)) return null;
  const start = current ? flat.findIndex((c) => c.id === current) : -1;
  for (let step = 1; step <= flat.length; step += 1) {
    const c = flat[(start + step + flat.length) % flat.length]!;
    if (blocked(c)) return c.id;
  }
  return null;
}

/** What a card says of a session's setup: nothing once it is up (or never had one). */
export function setupLabel(v: { visible: boolean; phase: string; ok: boolean | null } | undefined, busy: boolean): DeckCard["setup"] | undefined {
  if (!v || !v.visible) return undefined;
  if (v.phase === "failed" || (v.phase === "setup" && v.ok === false)) return "setup failed";
  return busy ? "setting up" : undefined;
}

/** What a rail row says after machine · state: the cost and the context its session's row carries. */
export interface RowUsage {
  /** `$0.42`, or null when unpriced. */
  cost: string | null;
  /** 0–100, or null when the limit is unknown. */
  ctxPct: number | null;
}

/** A session row's cost (USD) and context (%) as the rail draws them; `null` when it carries neither. */
export function rowUsage(s: { costUsd?: number; ctxPct?: number } | undefined): RowUsage | null {
  if (!s || (s.costUsd === undefined && s.ctxPct === undefined)) return null;
  return {
    cost: s.costUsd !== undefined ? from.usd(Math.round(s.costUsd * 1_000_000)) : null,
    ctxPct: s.ctxPct !== undefined ? Math.min(100, Math.max(0, Math.round(s.ctxPct))) : null,
  };
}

/**
 * A harness session's state → the deck's status. A prompt waiting outranks everything; a session
 * whose machine is offline is idle whatever it last reported: it is read from Cloud, not live
 * (platform decision 0013 §7).
 */
export function harnessStatus(s: { prompts: number; running: boolean; finished: boolean; cloudState?: string; needsYou?: boolean; offline?: boolean }): AgentStatus {
  if (s.offline) return "idle";
  if (s.prompts > 0 || s.needsYou) return "blocked";
  if (s.running) return "running";
  switch (s.cloudState) {
    case "running":
      return "running";
    case "waiting":
      return "waiting";
    case "done":
      return "done";
  }
  return s.finished ? "done" : "idle";
}

/**
 * An external agent's worktree changes (git status, `agent_changes`) as the
 * changes column's files: the VCS letter, the counts, a rename's old path.
 * Their lines come once the column reads each file's worktree diff.
 */
export function agentReviewFiles(files: readonly AgentFile[]): ReviewFile[] {
  return files.map((f) => ({ path: f.path, status: f.state, add: f.add, del: f.del, ...(f.oldPath ? { from: f.oldPath } : {}), lines: [] }));
}

/** A review queue's comments as the line numbers each file carries ("in review"). */
export function notesByPath(comments: readonly Pick<ReviewComment, "file" | "fromLine" | "toLine">[]): Record<string, number[]> {
  const out: Record<string, number[]> = {};
  for (const c of comments) {
    const lines = (out[c.file] ??= []);
    for (let n = c.fromLine; n <= c.toLine; n += 1) lines.push(n);
  }
  return out;
}

/** A comment written on a diff line, as the review queue holds it (the same queue as IDE mode). */
export function reviewComment(c: DiffComment): Omit<ReviewComment, "id"> {
  return {
    file: c.path,
    view: "diff",
    lang: c.path.slice(c.path.lastIndexOf(".") + 1),
    fromLine: c.line,
    toLine: c.to ?? c.line,
    side: "new",
    snippet: c.quote,
    lines: c.lines ?? [c.quote],
    note: c.text,
  };
}
