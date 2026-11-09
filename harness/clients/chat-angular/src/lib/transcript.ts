/**
 * The transcript, as data: what the store holds, turned into the items the
 * design draws (`design/CloudApp-00-Prototype.dc.html`, the session view):
 * `user`, `asst`, `reason`, `tools`, `edits`, `event`, `consent`, `working`,
 * plus `surface` for every other core surface and `node` for what the host put
 * in the thread itself.
 *
 * Pure, so the specs check it without a DOM, and the mapping from protocol to
 * design lives in one place. Tool names, main arguments and outcome lines come
 * from `@getorrery/cells`' `from`, the same functions the terminal clients use,
 * so a tool call reads the same on every screen.
 */

import type { PromptView, StoreState, SurfaceView, TurnView } from "@getorrery/client";
import { from } from "@getorrery/cells";
import type { DiffLineKind, Hunk, Surface, TurnMeta, UiDoc } from "@getorrery/protocol";
import type { DiffLine } from "@getorrery/ui";

/** A tool row: `● test  pnpm vitest run api/  running`. */
export interface ToolRow {
  id: string;
  glyph: string;
  tone: "ok" | "live" | "err" | "muted";
  label: string;
  cmd: string;
  meta: string;
  running: boolean;
  /** The whole result, for an opened row. */
  result: string;
  /** What happened to the context, in full, for an opened row: `cut for the model · <path>`. */
  note: string | null;
  /** Once it finished: its `/site`, what an `after.tool` surface under it binds (decision 0124 §3). */
  site: Record<string, unknown> | null;
}

export interface FileChange {
  name: string;
  add: number;
  del: number;
  /** The edit as `orr-diff` lines: hunk heads, then add (new number), del (old number), ctx (both). */
  lines: DiffLine[];
}

export interface DiffRow {
  /** The line number on the side it belongs to; blank for a hunk head. */
  n: string;
  sign: "+" | "-" | " " | "@";
  kind: DiffLineKind | "hunk";
  text: string;
}

export type Tone = "ok" | "err" | "warn" | "muted" | "live";

export type TranscriptItem =
  | { kind: "meta"; key: string; text: string }
  | { kind: "user"; key: string; turn: string; text: string; via: string | null; steer: boolean; files?: readonly string[] }
  | { kind: "asst"; key: string; turn: string; markdown: string; streaming: boolean; cancelled: boolean; site?: Record<string, unknown> }
  | { kind: "reason"; key: string; label: string; text: string; open: boolean; streaming: boolean }
  | { kind: "tools"; key: string; title: string; meta: string; rows: ToolRow[]; open: boolean }
  | { kind: "edits"; key: string; title: string; add: number; del: number; files: FileChange[]; diff: DiffRow[]; open: boolean }
  | { kind: "event"; key: string; text: string; tone: Tone }
  | {
      kind: "consent";
      key: string;
      prompt: PromptView;
      title: string;
      cmd: string;
      detail: string;
      queued: number;
      answering: boolean;
    }
  | { kind: "working"; key: string; text: string; state: string }
  | { kind: "surface"; key: string; turn: string; surface: SurfaceView }
  | {
      kind: "segment";
      key: string;
      /** `<ext> · model` (or `· agent`). */
      label: string;
      /** The prompt, shortened by the host. */
      prompt: string;
      /** What it answered so far. */
      answer: string;
      /** Its calls, drawn as surfaces under the answer. */
      calls: SurfaceView[];
      /** `220 in · 7 out`, once finished. */
      usage: string;
      state: "running" | "done" | "error";
      error: string | null;
      open: boolean;
    }
  | { kind: "node"; key: string; id: string; open?: boolean };

/**
 * An extension's model call or agent (decision 0076 §3, §5), folded by the
 * chat from `SUBAGENT_*` frames: the store keeps only the segment's messages,
 * and grouping them by `subagentRunId` is the drawing client's.
 */
export interface Segment {
  id: string;
  /** `<ext>.model` or `<ext>.agent`. */
  name: string;
  description: string;
  /** The turn that was live when it started. */
  turn: string | null;
  /** The message and call ids its `*_START` frames carried. */
  members: ReadonlySet<string>;
  state: "running" | "done" | "error";
  usage: { input_tokens?: number; output_tokens?: number } | null;
  error: string | null;
}

/** `git.model` → `git · model`. */
export function segmentLabel(name: string): string {
  const at = name.lastIndexOf(".");
  return at > 0 ? `${name.slice(0, at)} · ${name.slice(at + 1)}` : name;
}

/** What the chat knows that the store does not. */
export interface TranscriptLocal {
  /** Keys of folds a person opened (or closed, when they start open). */
  toggled: ReadonlySet<string>;
  /** What this client typed, by the turn it started, for a host that sends no echo. */
  echoes: ReadonlyMap<string, string>;
  /** The names of the files a message this client sent carried, by turn. */
  echoFiles?: ReadonlyMap<string, readonly string[]>;
  /** Prompts this client has answered and is waiting to see settled. */
  answering: ReadonlySet<string>;
  /** The host's session clock now, for `thinking · 3s`. */
  nowMs?: number;
  /** Extension segments, by `subagentRunId`. */
  segments?: ReadonlyMap<string, Segment>;
  /** A tool call's duration as this client timed it (`1.2s`), for its `/site/took`. */
  took?: (id: string) => string | null;
}

const EMPTY_LOCAL: TranscriptLocal = { toggled: new Set(), echoes: new Map(), answering: new Set() };

/** The answer as a person reads it on the settled line. */
export function answerLabel(answer: string): string {
  switch (answer) {
    case "allow-once":
      return "Allowed once";
    case "allow-always":
      return "Always allowed";
    case "deny":
      return "Denied";
    case "deny-always":
      return "Always denied";
    default:
      return answer;
  }
}

/** The line a settled prompt leaves in the transcript. */
export function settledLine(p: PromptView): { text: string; tone: Tone } | null {
  const r = p.resolved;
  if (!r) return null;
  if (r.by === "fallback") {
    const s = Math.round(p.deadline_ms / 1000);
    const what = r.answer.startsWith("deny") ? "denied" : answerLabel(r.answer).toLowerCase();
    return { text: `${what} — no answer in ${s} s`, tone: r.answer.startsWith("deny") ? "err" : "warn" };
  }
  // The run was stopped while the prompt was open: nobody answered it.
  if (r.by === "cancelled") return { text: "denied — the run was stopped", tone: "warn" };
  const who = r.by === "user" ? "by you" : `by ${r.by}`;
  return { text: `${answerLabel(r.answer)} · ${who} · first answer wins`, tone: r.answer.startsWith("deny") ? "err" : "ok" };
}

function toolRow(s: SurfaceView, local?: TranscriptLocal): ToolRow {
  const k = s.kind as Extract<Surface["kind"], { t: "stack" }>;
  const children = k.children ?? [];
  const first = children[0]?.kind;
  const raw = first?.t === "text" ? first.value : "";
  const name = from.toolLabel(k.title ?? "");
  const result = children
    .slice(1)
    .map((c) => (c.kind.t === "text" ? c.kind.value : c.kind.t === "markdown" ? c.kind.value : ""))
    .join("\n")
    .trim();
  const st = s.status;
  const running = st == null || st === "running" || st === "pending";
  const [glyph, tone]: [string, ToolRow["tone"]] =
    st === "failed" ? ["✗", "err"] : st === "cancelled" ? ["■", "muted"] : running ? (st === "pending" ? ["○", "muted"] : ["●", "live"]) : ["✓", "ok"];
  const firstLine = result.split("\n")[0] ?? "";
  const meta = running ? (st === "pending" ? "queued" : "running") : st === "failed" ? firstLine || "failed" : st === "cancelled" ? "stopped" : s.note ? s.note.short : firstLine.length > 0 && firstLine.length <= 40 ? firstLine : "done";
  return { id: s.id, glyph, tone, label: name, cmd: from.mainArg(k.title ?? "", raw), meta, running, result, note: s.note ? s.note.text.replace(/ · ctrl\+o$/, "") : null, site: from.toolSite(s, local?.took?.(s.id) ?? null) };
}

export function diffOf(path: string, hunks: Hunk[]): { file: FileChange; rows: DiffRow[] } {
  let add = 0;
  let del = 0;
  const rows: DiffRow[] = [];
  const lines: DiffLine[] = [];
  for (const h of hunks) {
    const head = `@@ -${h.old_start},${h.old_lines} +${h.new_start},${h.new_lines} @@`;
    rows.push({ n: "", sign: "@", kind: "hunk", text: head });
    lines.push({ t: "hunk", text: head });
    let o = h.old_start;
    let n = h.new_start;
    for (const l of h.lines ?? []) {
      if (l.kind === "add") {
        add += 1;
        rows.push({ n: String(n), sign: "+", kind: "add", text: l.text });
        lines.push({ t: "add", b: n, text: l.text });
        n += 1;
      } else if (l.kind === "remove") {
        del += 1;
        rows.push({ n: String(o), sign: "-", kind: "remove", text: l.text });
        lines.push({ t: "del", a: o, text: l.text });
        o += 1;
      } else {
        rows.push({ n: String(n), sign: " ", kind: "context", text: l.text });
        lines.push({ t: "ctx", a: o, b: n, text: l.text });
        o += 1;
        n += 1;
      }
    }
  }
  return { file: { name: path, add, del, lines }, rows };
}

/** Whether a fold starts open: a running tool card does, everything else starts closed. */
function isOpen(key: string, startsOpen: boolean, local: TranscriptLocal): boolean {
  return local.toggled.has(key) ? !startsOpen : startsOpen;
}

/** The pending prompt the card shows, and how many wait behind it. */
export function pendingPrompts(state: StoreState): PromptView[] {
  return state.turns.flatMap((t) => t.prompts.filter((p) => p.resolved === null));
}

/** The host's status node, when the screen has one. */
export function statusNode(ui: UiDoc | undefined): { state: string; title: string; since_ms?: number; detail?: string | null } | null {
  if (!ui) return null;
  for (const n of Object.values(ui.nodes)) if (n.type === "status") return n as never;
  return null;
}

function workingText(state: StoreState, local: TranscriptLocal): { text: string; state: string } {
  const st = statusNode(state.ui);
  if (st && st.state !== "idle") {
    const secs = st.since_ms != null && local.nowMs != null ? Math.max(0, Math.floor((local.nowMs - st.since_ms) / 1000)) : null;
    return { text: secs != null ? `${st.title} · ${secs}s` : st.title, state: st.state };
  }
  return { text: "thinking", state: "thinking" };
}

function turnItems(tv: TurnView, meta: TurnMeta | undefined, state: StoreState, local: TranscriptLocal, pending: PromptView[], out: TranscriptItem[]): void {
  const echo = meta?.echo ?? local.echoes.get(tv.id) ?? null;
  const files = local.echoFiles?.get(tv.id);
  if (echo != null) out.push({ kind: "user", key: `${tv.id}:user`, turn: tv.id, text: echo, via: null, steer: false, ...(files && files.length > 0 ? { files } : {}) });
  else if (tv.id === "(detached)") out.push({ kind: "meta", key: `${tv.id}:meta`, text: "earlier in this session" });

  const r = tv.reasoning;
  if (r) {
    const thought = r.complete && r.started_ms !== null && r.ended_ms !== null ? Math.max(0, r.ended_ms - r.started_ms) : null;
    const label = r.complete ? (thought !== null ? `Thought for ${from.took(thought)}` : "Thought") : "Thinking…";
    const key = `${tv.id}:reason`;
    out.push({ kind: "reason", key, label, text: r.text.trim(), open: isOpen(key, false, local), streaming: !r.complete });
  }

  let tools: { item: Extract<TranscriptItem, { kind: "tools" }> } | null = null;
  let edits: { item: Extract<TranscriptItem, { kind: "edits" }> } | null = null;
  const segs = [...(local.segments?.values() ?? [])];
  const segItems = new Map<string, Extract<TranscriptItem, { kind: "segment" }>>();
  const segItem = (g: Segment) => {
    let it = segItems.get(g.id);
    if (!it) {
      const key = `${tv.id}:seg:${g.id}`;
      const usage = g.usage ? [g.usage.input_tokens != null ? `${g.usage.input_tokens} in` : null, g.usage.output_tokens != null ? `${g.usage.output_tokens} out` : null].filter(Boolean).join(" · ") : "";
      it = { kind: "segment", key, label: segmentLabel(g.name), prompt: g.description, answer: "", calls: [], usage, state: g.state, error: g.error, open: isOpen(key, g.state === "running", local) };
      segItems.set(g.id, it);
      out.push(it);
    }
    return it;
  };
  for (const s of tv.surfaces) {
    const k = s.kind;
    // A command's line (`/mods:create …`, `/skill:…`) as the host leads the run with it: the
    // bubble above already says it.
    if (echo != null && k.t === "text" && k.style === "muted" && k.value === echo) continue;
    // A segment's message or call: nested under its segment, never the turn's own answer.
    const g = segs.find((x) => x.members.has(s.id));
    if (g) {
      tools = null;
      edits = null;
      const it = segItem(g);
      if (k.t === "markdown" || (k.t === "text" && k.style == null)) it.answer += k.value;
      else it.calls.push(s);
      continue;
    }
    if (k.t === "stack" && k.title != null && from.isToolCall(k.children)) {
      edits = null;
      const row = toolRow(s, local);
      if (!tools) {
        const key = `${tv.id}:tools:${s.id}`;
        tools = { item: { kind: "tools", key, title: "", meta: "", rows: [], open: false } };
        out.push(tools.item);
      }
      tools.item.rows.push(row);
      continue;
    }
    tools = null;
    if (k.t === "diff") {
      const d = diffOf(k.path, k.hunks ?? []);
      if (!edits) {
        const key = `${tv.id}:edits:${s.id}`;
        edits = { item: { kind: "edits", key, title: "", add: 0, del: 0, files: [], diff: [], open: isOpen(key, false, local) } };
        out.push(edits.item);
      }
      const e = edits.item;
      e.files.push(d.file);
      e.add += d.file.add;
      e.del += d.file.del;
      e.diff.push({ n: "", sign: "@", kind: "hunk", text: k.path }, ...d.rows);
      e.title = `edited ${e.files.length} file${e.files.length === 1 ? "" : "s"}`;
      continue;
    }
    edits = null;
    if (k.t === "markdown" || (k.t === "text" && k.style == null)) {
      out.push({
        kind: "asst",
        key: `${tv.id}:${s.id}`,
        turn: tv.id,
        markdown: k.value,
        streaming: k.t === "markdown" ? !k.complete : s.status === "running",
        cancelled: s.status === "cancelled",
      });
      continue;
    }
    if (k.t === "custom" && k.kind === from.STEER_KIND) {
      const text = typeof (k.payload as { text?: unknown } | null)?.text === "string" ? (k.payload as { text: string }).text : String(k.fallback ?? "");
      out.push({ kind: "user", key: `${tv.id}:${s.id}`, turn: tv.id, text, via: "joined the run", steer: true });
      continue;
    }
    out.push({ kind: "surface", key: `${tv.id}:${s.id}`, turn: tv.id, surface: s });
  }
  // A segment that has said nothing yet still shows its header.
  for (const g of segs) if (g.turn === tv.id) segItem(g);
  // Every tool card's title and fold, now that its rows are known.
  for (const it of out) {
    if (it.kind !== "tools" || !it.key.startsWith(`${tv.id}:`)) continue;
    const running = it.rows.filter((x) => x.running);
    const failed = it.rows.filter((x) => x.tone === "err").length;
    it.title = running.length > 0 ? `running ${running[0]!.label}` : `ran ${it.rows.length} tool${it.rows.length === 1 ? "" : "s"}`;
    it.meta = failed > 0 ? `${failed} failed` : running.length > 0 ? `${it.rows.length - running.length}/${it.rows.length} done` : "";
    it.open = isOpen(it.key, running.length > 0, local);
  }

  // Under the turn's last answer, once it settled: its `/site`, for `after.message`.
  const site = from.messageSite(tv, countTools(tv));
  const last = site ? [...out].reverse().find((it) => it.kind === "asst" && it.turn === tv.id) : undefined;
  if (site && last?.kind === "asst") last.site = site;

  for (const p of tv.prompts) {
    const line = settledLine(p);
    if (line) out.push({ kind: "event", key: `${tv.id}:prompt:${p.id}`, text: line.text, tone: line.tone });
    else if (p === pending[0]) {
      // The card names the call it stops: the newest tool still running.
      const call = [...tv.surfaces].reverse().find((s) => s.kind.t === "stack" && s.kind.title != null && from.isToolCall(s.kind.children) && (s.status === "running" || s.status === "pending" || s.status == null));
      const row = call ? toolRow(call) : null;
      out.push({
        kind: "consent",
        key: `${tv.id}:prompt:${p.id}`,
        prompt: p,
        title: row ? `Allow ${row.label}?` : "Permission needed",
        cmd: row ? row.cmd : p.reason,
        detail: p.reason,
        queued: pending.length - 1,
        answering: local.answering.has(p.id),
      });
    }
  }

  if (tv.settled) {
    if (tv.cancelled) out.push({ kind: "event", key: `${tv.id}:outcome`, text: `interrupted · ${from.outcomeDetail(meta, countTools(tv))}`, tone: "warn" });
    else if (tv.error) out.push({ kind: "event", key: `${tv.id}:outcome`, text: tv.error.message, tone: "err" });
    else out.push({ kind: "event", key: `${tv.id}:outcome`, text: `done · ${from.outcomeDetail(meta, countTools(tv))}`, tone: "muted" });
  } else if (state.live === tv.id && pending.length === 0) {
    const w = workingText(state, local);
    out.push({ kind: "working", key: `${tv.id}:working`, text: w.text, state: w.state });
  }
}

function countTools(tv: TurnView): number {
  return tv.surfaces.filter((s) => s.kind.t === "stack" && s.kind.title != null && from.isToolCall(s.kind.children)).length;
}

/** The whole transcript, oldest first. */
export function transcript(state: StoreState, local: TranscriptLocal = EMPTY_LOCAL): TranscriptItem[] {
  const out: TranscriptItem[] = [];
  const pending = pendingPrompts(state);
  const metas = state.ui?.turns ?? {};
  for (const tv of state.turns) turnItems(tv, metas[tv.id], state, local, pending, out);
  // What the host put in the thread itself: notices, an element left there.
  const thread = state.ui ? Object.entries(state.ui.nodes).find(([, n]) => n.type === "thread") : undefined;
  for (const id of thread?.[1].children ?? []) {
    const key = `node:${id}`;
    out.push(isOpen(key, false, local) ? { kind: "node", key, id, open: true } : { kind: "node", key, id });
  }
  return out;
}

/** The turn the input's Stop button stops, when one is in flight. */
export function liveTurn(state: StoreState): string | null {
  return state.live;
}

/** Whether a run in flight takes input typed now (decision 0008); a flow (a picker) does not. */
export function steerable(state: StoreState): boolean {
  if (!state.live) return true;
  const meta = state.ui?.turns?.[state.live];
  return meta?.steerable === true;
}
