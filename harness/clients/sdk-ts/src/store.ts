/**
 * `SurfaceStore`, the TypeScript half.
 *
 * The same projection as `clients/sdk-rs`, asserted against the same fixtures.
 * Text deltas become a markdown surface and tool calls become a tool stack
 * **here**, so no Ink component and no ratatui widget reimplements that — and
 * if these two files ever disagree, the conformance suite says so before a user
 * does.
 *
 * The store is a projection, never an authority. AG-UI's shared state is
 * bidirectional by design and ours is not: an edit a person makes travels back
 * as an `intent` the kernel validates.
 */

import { EventType } from "@ag-ui/core";
import type { AnimDef, SessionChanges, Status, Surface, SurfaceKind, UiDoc } from "@getorrery/protocol";

import {
  CONSENT_REQUEST,
  CONSENT_RESOLVED,
  TURN_CANCELLED,
  type Frame,
  type PatchOp,
  firstSeq,
} from "./events.js";
import { ANIM, OUT_OF_ORDER, parseAnim } from "./anim.js";

/** The `Custom` name live file changes ride under (platform plan 07). */
export const SESSION_CHANGES = "orrery.session.changes";

/**
 * The `Custom` name the person's message rides under (harness decision 0053):
 * `{ id, role: "user", content, run_id, attachments, steer }`, one per prompt
 * or steer any client sent, in history and on resume too.
 */
export const USER_MESSAGE = "orrery.user.message";

/** The turn surfaces land in when replay picks up mid-turn. */
export const DETACHED_TURN = "(detached)";

/** What separates two blocks of one turn's reasoning. */
const BLOCK_GAP = "\n\n";

/** A hole in the sequence. */
export interface Gap {
  expected: number;
  got: number;
}

/**
 * Who a flow's question belongs to (harness decision 0058 §5): the connection
 * that sent the `command`, and what that client calls itself.
 */
export interface Requester {
  conn: number;
  client?: string;
}

/** One surface, as a client holds it. */
export interface SurfaceView {
  id: string;
  status: Status | null;
  kind: SurfaceKind;
  /** Set on a flow's Question / Form: another connection's draws read-only. */
  requester?: Requester;
  /** What a tool call's line says about the context (plan 49): drawn under its head row, folded or not. */
  note?: ToolNote;
  /** A tool call that failed: its outcome's code (`exit-2` for a command that exited 2), what `/site/exit` reads. */
  code?: string;
}

/** A line under a tool call's head (board H2-Agent-13): the words carry the state, in every client and with no colour. */
export interface ToolNote {
  /** `cut`, `loaded`, `found` or `cleared`. */
  kind: string;
  /** The words at 64 columns and over. */
  text: string;
  /** The words below 64 columns. */
  short: string;
}

/**
 * The read-only line for a question another connection asked (decision 0058
 * §5): `"<client> is choosing…"`, or `null` when it is this client's own (or
 * nobody's). Takes a surface's `requester` or an overlay node's
 * `props.requester` as it came off the wire.
 */
export function choosingLine(requester: unknown, ownConn: number): string | null {
  const r = requester as Partial<Requester> | null | undefined;
  if (!r || typeof r.conn !== "number" || r.conn === ownConn) return null;
  return `${typeof r.client === "string" && r.client ? r.client : "another client"} is choosing…`;
}

/** How a consent prompt was settled. */
export interface Resolution {
  answer: string;
  by: string;
}

/** A consent prompt, and how it stands. */
export interface PromptView {
  id: string;
  reason: string;
  deadline_ms: number;
  resolved: Resolution | null;
}

/** What went wrong in a turn. */
export interface TurnError {
  message: string;
  code: string | null;
}

/**
 * A turn's reasoning (decision 0005): drawn folded, as one line, until a
 * person opens it. `ended_ms - started_ms` is the time spent thinking: the
 * start moves forward past any gap between blocks, so a tool's time between
 * two blocks is not counted.
 */
export interface ReasoningView {
  text: string;
  started_ms: number | null;
  ended_ms: number | null;
  /** `false` while it streams. */
  complete: boolean;
}

/** How long it thought for, when the host said. */
export function thoughtMs(r: ReasoningView): number | null {
  if (r.started_ms === null || r.ended_ms === null) return null;
  return Math.max(0, r.ended_ms - r.started_ms);
}

/** One turn: everything the kernel did about one input. */
export interface TurnView {
  id: string;
  settled: boolean;
  cancelled: boolean;
  error: TurnError | null;
  /** In insertion order, not sorted. */
  surfaces: SurfaceView[];
  prompts: PromptView[];
  /** What the model thought before answering, when it said. */
  reasoning?: ReasoningView;
}

/** The whole store, in the shape the conformance fixtures assert. */
export interface StoreState {
  last_seq: number | null;
  live: string | null;
  gaps: Gap[];
  turns: TurnView[];
  /** The UI document the host declared (decision 0002), once it has. */
  ui?: UiDoc;
  /** The animation definitions the host sent, by id (decision 0043). */
  anims?: Record<string, AnimDef>;
  /** The latest live-changes set (platform plan 07): `files` replaced, `clean` dropped. */
  changes?: SessionChanges;
}

/**
 * An extension's model call or agent, as its own segment (decision 0076 §3):
 * opened by `SUBAGENT_STARTED`, closed by `SUBAGENT_FINISHED` / `_ERROR`. Its
 * messages stay among the turn's surfaces; `surfaces` names them, so a drawing
 * client groups them under `<ext> · <what>`.
 */
export interface SegmentView {
  id: string;
  /** The extension: `git` of `git.model`. */
  ext: string;
  /** `model` or `agent`: the rest of the name. */
  what: string;
  /** The prompt, shortened by the host. */
  description: string;
  /** The tool call that caused it, when one did. */
  parentToolCallId: string | null;
  /** The turn it ran in. */
  turn: string;
  /** Its messages' and calls' surface ids, in order. */
  surfaces: string[];
  status: "running" | "done" | "failed";
  /** What `SUBAGENT_FINISHED` reported: the segment's usage. */
  usage: unknown;
  error: TurnError | null;
}

/** One extension notice (decision 0083 §2), as the `notices` toast node holds it. */
export interface Notice {
  id: string;
  level: "info" | "warn" | "error";
  text: string;
  source: string;
}

/** One extension's status-line segment (decision 0083 §3). */
export interface ExtStatus {
  ext: string;
  key: string;
  text: string;
}

/** A key an extension bound to a command (decision 0083 §4): `ctrl+g` → `git.status`. */
export interface KeyBinding {
  key: string;
  command: string;
}

/** The node the host's notices live in. */
export const NOTICES = "notices";

/** What changed, so a renderer can redraw a part rather than everything. */
export type StoreChange =
  | { kind: "turn-started"; turn: string }
  | { kind: "turn-settled"; turn: string }
  | { kind: "surface-changed"; turn: string; surface: string }
  | { kind: "surface-removed"; turn: string; surface: string }
  /** The turn's reasoning started, grew or ended. */
  | { kind: "reasoning-changed"; turn: string }
  | { kind: "prompt-raised"; prompt: string }
  | { kind: "prompt-resolved"; prompt: string }
  /** The UI document changed; `path` is relative to `/ui`, `""` for all of it. */
  | { kind: "ui-changed"; path: string }
  /** An animation definition arrived (or was replaced): draw by its id. */
  | { kind: "anim-changed"; id: string }
  /** An extension segment opened, grew or closed. */
  | { kind: "segment-changed"; segment: string }
  /** The session's live changes arrived: redraw the change list. */
  | { kind: "changes-updated" }
  /** A renderer's cue to re-attach with `since = <the last seq it saw>`. */
  | { kind: "gap-detected"; expected: number; got: number }
  /** An event this client has no handler for. Ignored, not rejected. */
  | { kind: "ignored"; what: string };

function emptyState(): StoreState {
  return { last_seq: null, live: null, gaps: [], turns: [] };
}

function newTurn(id: string): TurnView {
  return {
    id,
    settled: false,
    cancelled: false,
    error: null,
    surfaces: [],
    prompts: [],
  };
}

/** RFC 6901 §4, in reverse. */
function unescape(token: string): string {
  return token.replace(/~1/g, "/").replace(/~0/g, "~");
}

/** Split `/surfaces/<id>/rest` into the id and the pointer below it. */
function splitPointer(path: string): { id: string; rest: string[] } | null {
  if (!path.startsWith("/surfaces/")) return null;
  const rest = path.slice("/surfaces/".length);
  const parts = rest.split("/");
  const id = unescape(parts[0] ?? "");
  if (!id) return null;
  return { id, rest: parts.slice(1).map(unescape) };
}

function outcomeStatus(outcome: unknown): Status {
  const t = (outcome as { t?: string } | undefined)?.t;
  if (t === "ok" || t === "truncated") return "done";
  if (t === "cancelled") return "cancelled";
  if (t === undefined) return "done";
  return "failed";
}

function outcomeSurface(outcome: unknown): Surface | undefined {
  const o = outcome as { surface?: Surface } | undefined;
  return o?.surface;
}

/** `2.2k`, `340`: about four characters a token, in whole tenths so both stores round alike. */
function tokens(text: string): string {
  const n = Math.floor([...text].length / 4);
  if (n < 1000) return String(n);
  const tenths = Math.floor((n + 50) / 100);
  return `${Math.floor(tenths / 10)}.${tenths % 10}k`;
}

/** What a settled call's value says past its output, as the line under it. `orrery-client`'s store holds the same words. */
function toolNote(name: string, value: Record<string, unknown>): ToolNote | undefined {
  if (value["capped"] != null) {
    const path = (value["capped"] as { path?: unknown }).path;
    return typeof path === "string"
      ? { kind: "cut", text: `cut for the model · ${path} · ctrl+o`, short: "cut · in a file" }
      : { kind: "cut", text: "cut for the model · ctrl+o", short: "cut" };
  }
  if (name === "skill.load") {
    if (value["note"] !== undefined) return { kind: "loaded", text: "already loaded", short: "already loaded" };
    if (typeof value["text"] !== "string") return undefined;
    const size = tokens(value["text"]);
    return { kind: "loaded", text: `loaded · ${size} tok · ctrl+o`, short: `loaded · ${size} tok` };
  }
  if (name === "tools.search") {
    if (!Array.isArray(value["tools"])) return undefined;
    const names = value["tools"].map((x) => (x as { name?: unknown } | null)?.name).filter((x): x is string => typeof x === "string");
    if (names.length === 0) return { kind: "found", text: "nothing found", short: "nothing found" };
    const count = `${names.length} tool${names.length === 1 ? "" : "s"} loaded`;
    return { kind: "found", text: `${count} · ${names.join(" · ")}`, short: count };
  }
  return undefined;
}

/** What an opened call shows when its value holds the person's text under JSON: a skill's body, or what a capped tool with no surface of its own said. */
function bodyText(name: string, value: Record<string, unknown>): string | undefined {
  if (name !== "skill.load" && value["capped"] == null) return undefined;
  return typeof value["text"] === "string" ? value["text"] : undefined;
}

/** The projection itself. */
export class SurfaceStore {
  private data: StoreState = emptyState();
  /** Kept beside the state, not in it: the fixtures assert the surfaces alone. */
  private segs = new Map<string, SegmentView>();

  /** The whole state, as the conformance fixtures spell it. */
  state(): StoreState {
    return this.data;
  }

  /** One turn by run id. */
  turn(id: string): TurnView | undefined {
    return this.data.turns.find((t) => t.id === id);
  }

  /** Every settled turn, oldest first. What scrollback shows. */
  settled(): TurnView[] {
    return this.data.turns.filter((t) => t.settled);
  }

  /** The turn in flight. What the live region shows. */
  live(): TurnView | undefined {
    const id = this.data.live;
    return id === null ? undefined : this.turn(id);
  }

  /** The UI document, as the host last declared it. */
  ui(): UiDoc | undefined {
    return this.data.ui;
  }

  /** Every extension segment, oldest first. */
  segments(): SegmentView[] {
    return [...this.segs.values()];
  }

  /** The segment surface `id` belongs to, if any. */
  segmentOf(id: string): SegmentView | undefined {
    for (const seg of this.segs.values()) if (seg.surfaces.includes(id)) return seg;
    return undefined;
  }

  /** The host's notices, newest first (decision 0083 §2). */
  notices(): Notice[] {
    const n = this.data.ui?.nodes[NOTICES] as { props?: { toasts?: unknown } } | undefined;
    return Array.isArray(n?.props?.toasts) ? (n.props.toasts as Notice[]) : [];
  }

  /** The footer's extension segments, in the order first set (decision 0083 §3). */
  extStatus(): ExtStatus[] {
    const f = Object.values(this.data.ui?.nodes ?? {}).find((n) => n.type === "footer") as { ext_status?: unknown } | undefined;
    return Array.isArray(f?.ext_status) ? (f.ext_status as ExtStatus[]) : [];
  }

  /** The keys bound on the input (decision 0083 §4). */
  keys(): KeyBinding[] {
    const i = Object.values(this.data.ui?.nodes ?? {}).find((n) => n.type === "input") as { keys?: unknown } | undefined;
    return Array.isArray(i?.keys) ? (i.keys as KeyBinding[]) : [];
  }

  /** Every gap detected so far. */
  gaps(): Gap[] {
    return this.data.gaps;
  }

  /**
   * Apply one frame. Never rejects: an unknown event is reported as `ignored`
   * and still consumes its sequence number.
   */
  apply(frame: Frame): StoreChange[] {
    // A frame outside the session's order (the animation definition, at
    // attach) takes no sequence number and can open no gap.
    const changes = frame.seq === OUT_OF_ORDER ? [] : this.note(firstSeq(frame), frame.seq);
    return changes.concat(this.applyEvent(frame));
  }

  /**
   * Account for a frame this build could not even parse.
   *
   * An event type from a newer kernel still occupies a sequence number, so
   * skipping it silently would turn every forward-compatible addition into a
   * phantom gap.
   */
  applyUnknown(seq: number, what: string): StoreChange[] {
    const changes = this.note(seq, seq);
    changes.push({ kind: "ignored", what });
    return changes;
  }

  private note(first: number, seq: number): StoreChange[] {
    const changes: StoreChange[] = [];
    const prev = this.data.last_seq;
    if (prev !== null && first !== prev + 1) {
      const gap = { expected: prev + 1, got: first };
      this.data.gaps.push(gap);
      changes.push({ kind: "gap-detected", ...gap });
    }
    this.data.last_seq = seq;
    return changes;
  }

  private applyEvent(event: Frame): StoreChange[] {
    switch (event.type) {
      case EventType.RUN_STARTED: {
        this.data.turns.push(newTurn(event.runId));
        this.data.live = event.runId;
        return [{ kind: "turn-started", turn: event.runId }];
      }
      case EventType.RUN_FINISHED:
        return this.settle(null);
      case EventType.RUN_ERROR:
        return this.settle({
          message: event.message,
          code: event.code ?? null,
        });
      case EventType.TEXT_MESSAGE_START:
        this.join(event.subagentRunId, event.messageId);
        return this.upsert(event.messageId, (s) => {
          s.status = "running";
          s.kind = { t: "markdown", value: "", complete: false };
        });
      case EventType.TEXT_MESSAGE_CONTENT:
        return this.upsert(event.messageId, (s) => {
          if (s.kind.t === "markdown") {
            s.kind.value += event.delta;
          } else {
            s.kind = { t: "markdown", value: event.delta, complete: false };
            s.status = "running";
          }
        });
      case EventType.TEXT_MESSAGE_END:
        return this.upsert(event.messageId, (s) => {
          if (s.kind.t === "markdown") s.kind.complete = true;
          s.status = "done";
        });
      case EventType.TOOL_CALL_START:
        this.join(event.subagentRunId, event.toolCallId);
        return this.upsert(event.toolCallId, (s) => {
          s.status = "running";
          s.kind = {
            t: "stack",
            dir: "column",
            title: event.toolCallName,
            collapsed: false,
            children: [{ kind: { t: "text", value: "", style: "code" } }],
          };
        });
      case EventType.TOOL_CALL_ARGS:
        return this.upsert(event.toolCallId, (s) => {
          if (s.kind.t !== "stack") return;
          const first = s.kind.children?.[0];
          if (first && first.kind.t === "text") first.kind.value += event.delta;
        });
      // The arguments are complete; the call is not. Nothing to draw yet.
      case EventType.TOOL_CALL_END:
        return [{ kind: "ignored", what: `TOOL_CALL_END:${event.toolCallId}` }];
      case EventType.TOOL_CALL_RESULT: {
        const status = outcomeStatus(event.outcome);
        const own = outcomeSurface(event.outcome);
        const result: Surface = own ?? {
          kind: { t: "text", value: event.content },
        };
        // A tool that showed its output while it ran and returned the same
        // surface as its result is drawn once, inside its call: the live copy
        // is folded in rather than left beside it.
        if (result.id !== undefined && result.id !== null) {
          const turn = this.holding(result.id);
          turn.surfaces = turn.surfaces.filter((s) => s.id !== result.id);
        }
        const o = event.outcome as { t?: string; value?: unknown } | undefined;
        const value = o?.t === "ok" && o.value !== null && typeof o.value === "object" ? (o.value as Record<string, unknown>) : null;
        const code = o?.t === "failed" && typeof (o as { code?: unknown }).code === "string" ? ((o as { code: string }).code) : undefined;
        return this.upsert(event.toolCallId, (s) => {
          s.status = status;
          if (code !== undefined) s.code = code;
          else delete s.code;
          if (s.kind.t === "stack") {
            const name = s.kind.title ?? "";
            const note = value !== null ? toolNote(name, value) : undefined;
            if (note !== undefined) s.note = note;
            const body = value !== null && own === undefined ? bodyText(name, value) : undefined;
            s.kind.children = [...(s.kind.children ?? []), body !== undefined ? { kind: { t: "text", value: body } } : result];
          }
        });
      }
      case EventType.REASONING_START:
        return this.reasoning((r) => {
          const at = event.timestamp ?? null;
          if (at !== null && r.started_ms !== null && r.ended_ms !== null) {
            // A second block after a gap: move the start forward by the gap.
            r.started_ms = Math.max(0, at - Math.max(0, r.ended_ms - r.started_ms));
          } else if (r.started_ms === null) {
            r.started_ms = at;
          }
          if (r.text !== "" && !r.text.endsWith(BLOCK_GAP)) r.text += BLOCK_GAP;
          r.complete = false;
        });
      case EventType.REASONING_MESSAGE_START:
      case EventType.REASONING_MESSAGE_END:
        return [{ kind: "ignored", what: event.type }];
      case EventType.REASONING_MESSAGE_CONTENT:
        return this.reasoning((r) => {
          r.text += event.delta;
        });
      case EventType.REASONING_END:
        return this.reasoning((r) => {
          r.ended_ms = event.timestamp ?? r.ended_ms ?? r.started_ms;
          r.complete = true;
        });
      case EventType.STATE_SNAPSHOT: {
        const changes = this.uiSnapshot(event.snapshot);
        const hasSurfaces =
          (event.snapshot as { surfaces?: unknown } | null)?.surfaces !== undefined;
        return hasSurfaces || changes.length === 0
          ? [...changes, ...this.snapshot(event.snapshot)]
          : changes;
      }
      case EventType.STATE_DELTA:
        return event.delta.flatMap((op) =>
          uiRelative(op.path) !== undefined ? this.uiPatch(op) : this.patch(op),
        );
      case EventType.CUSTOM:
        return this.custom(event.name, event.value);
      case EventType.SUBAGENT_STARTED: {
        const dot = event.name.indexOf(".");
        this.segs.set(event.subagentRunId, {
          id: event.subagentRunId,
          ext: dot >= 0 ? event.name.slice(0, dot) : event.name,
          what: dot >= 0 ? event.name.slice(dot + 1) : "model",
          description: event.description ?? "",
          parentToolCallId: event.parentToolCallId ?? null,
          turn: this.target().id,
          surfaces: [],
          status: "running",
          usage: null,
          error: null,
        });
        return [{ kind: "segment-changed", segment: event.subagentRunId }];
      }
      case EventType.SUBAGENT_FINISHED:
      case EventType.SUBAGENT_ERROR: {
        const seg = this.segs.get(event.subagentRunId);
        if (!seg) return [{ kind: "ignored", what: `${event.type}:${event.subagentRunId}` }];
        if (event.type === EventType.SUBAGENT_ERROR) {
          seg.status = "failed";
          seg.error = { message: event.message, code: event.code ?? null };
        } else {
          seg.status = "done";
          seg.usage = event.result ?? null;
        }
        return [{ kind: "segment-changed", segment: seg.id }];
      }
      default:
        return [{ kind: "ignored", what: (event as { type: string }).type }];
    }
  }

  /** Note that surface `id` is part of segment `seg`. */
  private join(seg: string | undefined, id: string): void {
    const s = seg === undefined ? undefined : this.segs.get(seg);
    if (s && !s.surfaces.includes(id)) s.surfaces.push(id);
  }

  /** The turn new surfaces land in. */
  private target(): TurnView {
    if (this.data.live !== null) {
      const live = this.turn(this.data.live);
      if (live) return live;
    }
    for (let i = this.data.turns.length - 1; i >= 0; i -= 1) {
      const turn = this.data.turns[i]!;
      if (!turn.settled) return turn;
    }
    const detached = newTurn(DETACHED_TURN);
    this.data.turns.push(detached);
    return detached;
  }

  /**
   * The turn holding surface `id`: the one new surfaces land in when it is
   * there, else the newest that has it, else the one it would land in. A
   * surface id names one block in the thread (decision 0025): a later publish
   * of it changes that block where it was drawn, whichever turn.
   */
  private holding(id: string): TurnView {
    const target = this.target();
    if (target.surfaces.some((s) => s.id === id)) return target;
    for (let i = this.data.turns.length - 1; i >= 0; i -= 1) {
      const turn = this.data.turns[i]!;
      if (turn.surfaces.some((s) => s.id === id)) return turn;
    }
    return target;
  }

  private upsert(id: string, edit: (s: SurfaceView) => void): StoreChange[] {
    const turn = this.target();
    let surface = turn.surfaces.find((s) => s.id === id);
    if (!surface) {
      surface = { id, status: null, kind: { t: "text", value: "" } };
      turn.surfaces.push(surface);
    }
    edit(surface);
    return [{ kind: "surface-changed", turn: turn.id, surface: id }];
  }

  /** Change the live turn's reasoning, opening it if this is the first. */
  private reasoning(edit: (r: ReasoningView) => void): StoreChange[] {
    const turn = this.target();
    turn.reasoning ??= { text: "", started_ms: null, ended_ms: null, complete: false };
    edit(turn.reasoning);
    return [{ kind: "reasoning-changed", turn: turn.id }];
  }

  private settle(error: TurnError | null): StoreChange[] {
    const turn = this.target();
    turn.settled = true;
    turn.error = error;
    // Reasoning a turn never closed is closed by its end.
    if (turn.reasoning && !turn.reasoning.complete) {
      turn.reasoning.complete = true;
      turn.reasoning.ended_ms ??= turn.reasoning.started_ms;
    }
    // A turn that stopped closes its message as cancelled, never as done: a
    // half-answer must not read as an answer.
    const closing: Status = turn.cancelled ? "cancelled" : "done";
    for (const surface of turn.surfaces) {
      if (surface.status === "running") {
        if (surface.kind.t === "markdown") surface.kind.complete = true;
        surface.status = closing;
      }
    }
    this.data.live = null;
    return [{ kind: "turn-settled", turn: turn.id }];
  }

  /** A snapshot's `ui` replaces the document whole. It touches no turn. */
  private uiSnapshot(snapshot: unknown): StoreChange[] {
    const ui = (snapshot as { ui?: unknown } | null)?.ui;
    if (ui === undefined) return [];
    if (ui === null || typeof ui !== "object") {
      return [{ kind: "ignored", what: "unreadable ui snapshot" }];
    }
    this.data.ui = structuredClone(ui) as UiDoc;
    return [{ kind: "ui-changed", path: "" }];
  }

  /** One op under `/ui`, with the RFC 6902 rules. Session-wide. */
  private uiPatch(op: PatchOp): StoreChange[] {
    const rel = uiRelative(op.path)!;
    if (!this.data.ui) {
      return [{ kind: "ignored", what: `ui patch before any ui snapshot: ${op.path}` }];
    }
    const why = jsonPatch(this.data.ui as unknown as Record<string, unknown>, op, rel);
    if (why) return [{ kind: "ignored", what: `ui patch ${op.path}: ${why}` }];
    return [{ kind: "ui-changed", path: rel }];
  }

  private snapshot(snapshot: unknown): StoreChange[] {
    const surfaces = (snapshot as { surfaces?: Record<string, unknown> } | null)
      ?.surfaces;
    if (!surfaces) return [{ kind: "ignored", what: "STATE_SNAPSHOT" }];
    const turn = this.target();
    turn.surfaces = [];
    const changes: StoreChange[] = [];
    for (const [id, value] of Object.entries(surfaces)) {
      turn.surfaces.push(surfaceFromJson(id, value));
      changes.push({ kind: "surface-changed", turn: turn.id, surface: id });
    }
    return changes;
  }

  private patch(op: PatchOp): StoreChange[] {
    const split = splitPointer(op.path);
    if (!split) {
      return [{ kind: "ignored", what: `patch outside /surfaces: ${op.path}` }];
    }
    const { id, rest } = split;
    const turn = this.holding(id);

    if (rest.length === 0) {
      if (op.op === "remove") {
        turn.surfaces = turn.surfaces.filter((s) => s.id !== id);
        return [{ kind: "surface-removed", turn: turn.id, surface: id }];
      }
      // A `replace` at the surface root creates as well as swaps: the kernel
      // sends one op whether or not this client has seen the surface before,
      // because it does not track what each client knows.
      const view = surfaceFromJson(id, op.value);
      const at = turn.surfaces.findIndex((s) => s.id === id);
      if (at >= 0) turn.surfaces[at] = view;
      else turn.surfaces.push(view);
      return [{ kind: "surface-changed", turn: turn.id, surface: id }];
    }

    const surface = turn.surfaces.find((s) => s.id === id);
    if (!surface) {
      return [{ kind: "ignored", what: `patch to an unknown surface ${id}` }];
    }
    // Streamed text (harness decision 0072): `kind/chunks` on the wire is
    // more of `kind.value` here. Removing the chunks is the kernel making
    // room for a new value, which the `replace` that follows sets.
    const field = rest.join("/");
    // A tool call's line, changed where it is drawn: a field that may not exist yet.
    if (field === "note") {
      if (op.op === "remove") delete surface.note;
      else surface.note = op.value as ToolNote;
      return [{ kind: "surface-changed", turn: turn.id, surface: id }];
    }
    if (field === "kind/chunks" || field === "kind/chunks/-") {
      if (op.op === "remove") return [];
      if (op.op !== "add") return [{ kind: "ignored", what: `${op.op} on ${op.path}` }];
      const text = Array.isArray(op.value)
        ? op.value.filter((v): v is string => typeof v === "string").join("")
        : typeof op.value === "string"
          ? op.value
          : "";
      const kind = surface.kind as { value?: unknown };
      kind.value = (typeof kind.value === "string" ? kind.value : "") + text;
      return [{ kind: "surface-changed", turn: turn.id, surface: id }];
    }
    let slot: Record<string, unknown> = surface as unknown as Record<string, unknown>;
    for (const segment of rest.slice(0, -1)) {
      const next = slot[segment];
      if (next === null || typeof next !== "object") {
        return [{ kind: "ignored", what: `no such field ${op.path}` }];
      }
      slot = next as Record<string, unknown>;
    }
    const leaf = rest[rest.length - 1]!;
    if (!(leaf in slot)) {
      return [{ kind: "ignored", what: `no such field ${op.path}` }];
    }
    if (op.op === "remove") {
      slot[leaf] = null;
    } else {
      slot[leaf] = op.value;
    }
    return [{ kind: "surface-changed", turn: turn.id, surface: id }];
  }

  private custom(name: string, value: Record<string, unknown>): StoreChange[] {
    if (name === CONSENT_REQUEST) {
      const prompt = promptFromJson(value);
      if (!prompt) return [{ kind: "ignored", what: name }];
      this.target().prompts.push(prompt);
      return [{ kind: "prompt-raised", prompt: prompt.id }];
    }
    if (name === CONSENT_RESOLVED) {
      const id = String(value["prompt_id"] ?? "");
      const resolution: Resolution = {
        answer: String(value["answer"] ?? "deny"),
        by: String(value["by"] ?? "fallback"),
      };
      const existing = this.data.turns
        .flatMap((t) => t.prompts)
        .find((p) => p.id === id);
      if (existing) {
        existing.resolved = resolution;
      } else {
        // Replayed as already-resolved: this client never saw the question,
        // only the answer.
        const prompt = promptFromJson(value) ?? {
          id,
          reason: "",
          deadline_ms: 0,
          resolved: null,
        };
        prompt.resolved = resolution;
        this.target().prompts.push(prompt);
      }
      return [{ kind: "prompt-resolved", prompt: id }];
    }
    if (name === ANIM) {
      try {
        const def = parseAnim(value);
        (this.data.anims ??= {})[def.id] = structuredClone(def);
        return [{ kind: "anim-changed", id: def.id }];
      } catch (e) {
        return [{ kind: "ignored", what: `${name}: ${(e as Error).message}` }];
      }
    }
    if (name === SESSION_CHANGES) {
      const v = value as Partial<SessionChanges> | null;
      if (v === null || typeof v !== "object" || !Array.isArray(v.files) || !Array.isArray(v.changed) || v.totals == null) {
        return [{ kind: "ignored", what: `${name}: not a change set` }];
      }
      const set = structuredClone(v) as SessionChanges;
      set.files = set.files.filter((f) => f.kind !== "clean");
      this.data.changes = set;
      return [{ kind: "changes-updated" }];
    }
    if (name === TURN_CANCELLED) {
      const turn = this.target();
      turn.cancelled = true;
      return [{ kind: "turn-settled", turn: turn.id }];
    }
    return [{ kind: "ignored", what: name }];
  }
}

function surfaceFromJson(id: string, value: unknown): SurfaceView {
  const raw = (value ?? {}) as { status?: Status | null; kind?: SurfaceKind; requester?: Requester | null };
  return {
    id,
    status: raw.status ?? null,
    kind: structuredClone(raw.kind ?? { t: "text", value: "" }),
    ...(raw.requester ? { requester: structuredClone(raw.requester) } : {}),
  };
}

function promptFromJson(value: Record<string, unknown>): PromptView | null {
  const prompt = value["prompt"] as Record<string, unknown> | undefined;
  const id = prompt?.["id"];
  if (typeof id !== "string") return null;
  return {
    id,
    reason: typeof prompt?.["reason"] === "string" ? (prompt["reason"] as string) : "",
    deadline_ms:
      typeof value["deadline_ms"] === "number" ? (value["deadline_ms"] as number) : 0,
    resolved: null,
  };
}

/** The part of a pointer under `/ui`, or `undefined` for any other root. */
function uiRelative(path: string): string | undefined {
  if (!path.startsWith("/ui")) return undefined;
  const rest = path.slice(3);
  return rest === "" || rest.startsWith("/") ? rest : undefined;
}

/** Apply one op at `rel` with the RFC 6902 rules; a reason when it cannot. */
function jsonPatch(doc: Record<string, unknown>, op: PatchOp, rel: string): string | undefined {
  const tokens = rel.split("/").slice(1).map(unescape);
  const last = tokens.pop();
  if (last === undefined) return "cannot replace the whole document with a patch";
  let parent: unknown = doc;
  for (const token of tokens) {
    if (Array.isArray(parent)) parent = parent[Number(token)];
    else if (parent !== null && typeof parent === "object") {
      parent = (parent as Record<string, unknown>)[token];
    } else parent = undefined;
    if (parent === undefined) return `no parent at ${tokens.join("/")}`;
  }
  if (Array.isArray(parent)) {
    const at = last === "-" ? parent.length : Number(last);
    if (!Number.isInteger(at)) return `bad index ${last}`;
    if (op.op === "add") {
      if (at > parent.length) return `index ${at} past the end`;
      parent.splice(at, 0, structuredClone(op.value));
    } else if (op.op === "replace") {
      if (at >= parent.length) return `no element ${at}`;
      parent[at] = structuredClone(op.value);
    } else if (op.op === "remove") {
      if (at >= parent.length) return `no element ${at}`;
      parent.splice(at, 1);
    }
    return undefined;
  }
  if (parent === null || typeof parent !== "object") return "parent is not an object or an array";
  const map = parent as Record<string, unknown>;
  if (op.op === "add" || op.op === "replace") map[last] = structuredClone(op.value);
  else {
    if (!(last in map)) return `no key ${last}`;
    delete map[last];
  }
  return undefined;
}
