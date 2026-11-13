/**
 * The fullscreen screen, drawn from the design's elements (decision 0007) —
 * the port of the ratatui client's `app/screen.rs`, `app/keys.rs`,
 * `app/fullscreen.rs` and the fullscreen half of `app.rs`.
 *
 * `layout(fullscreen)` → banner (the thread's first item) → thread → overlay
 * → dock → consent → input → footer. Every region is an element of
 * `@getorrery/cells`, fed from the host's document, the store and this client's
 * own view state; this module only arranges them into rows and decides what a
 * key does. It draws nothing itself: `<Fullscreen>` paints the rows.
 *
 * Pure state, no React: every key is a method call that returns what to send,
 * so the screen is tested without a terminal as well as through one.
 */

import { DETACHED_TURN, choosingLine, type Notice, type PromptView, type SurfaceStore, type SurfaceView, type TurnView } from "@getorrery/client";
import {
  type Item,
  type Line,
  boxed,
  el,
  fit,
  flow,
  from,
  pad,
  plain,
  rule,
  open,
  session,
  sp,
  soft,
  t,
  thumb,
  dim,
  hfit,
  len,
  ps,
} from "@getorrery/cells";
import type { AgentState, ConsentAnswerKind, Surface, SurfaceKind, UiDoc } from "@getorrery/protocol";

import { parseLine } from "./composer.js";
import { edit, insert, onLastLine, placeCaret, vertical } from "./caret.js";
import { extStatusRow } from "./theme.js";
import { withSegments } from "./segments.js";
import { PIXEL, PREVIEW, type ThemeKind, themeNamed } from "./paint.js";
import * as catalog from "./catalog.js";
import { dataAt } from "./data.js";
import { componentLines } from "./registry.js";
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";

/** How many submitted lines the history file keeps, as ratatui's `HISTORY_CAP`. */
export const HISTORY_CAP = 500;

/**
 * Where the history files live, as ratatui's `composer::history_dir`:
 * `history/` under `$ORRERY_HOME`, else `~/.orrery`.
 */
export function historyDir(): string {
  const env = process.env;
  const home = env["ORRERY_HOME"] || join(env["HOME"] || env["USERPROFILE"] || homedir(), ".orrery");
  return join(home, "history");
}

/**
 * A workspace's history file in `dir`, as ratatui's `history_file_for`: one per
 * workspace, whatever folder this client process runs in (an installed client
 * runs in its own).
 */
export function historyFileFor(dir: string, workspace: string): string {
  return join(dir, `${historyKey(workspace)}.jsonl`);
}

/** A workspace path as a file name: lowercase, every other character `-`, its last 150. */
export function historyKey(workspace: string): string {
  const key = Array.from(workspace.toLowerCase(), (c) => (/[a-z0-9]/.test(c) ? c : "-"));
  return key.slice(-150).join("");
}

/** The folder each new screen keeps its history in; `null` (tests, a viewer) keeps it in memory only. */
let historyAt: string | null = null;

/**
 * Keep the history of screens made from now on under `dir` (the client's entry
 * calls it once). The file is named once the banner says the workspace.
 */
export function keepHistoryIn(dir: string | null): void {
  historyAt = dir;
}

/** The file's entries, the last `HISTORY_CAP`; the file is cut to them when longer. Unreadable: none. */
function loadHistory(file: string): string[] {
  let lines: string[];
  try {
    lines = readFileSync(file, "utf8").split("\n").filter((l) => l.trim() !== "");
  } catch {
    return [];
  }
  const kept: string[] = [];
  for (const l of lines) {
    try {
      const v: unknown = JSON.parse(l);
      if (typeof v === "string") kept.push(v);
    } catch {
      // A torn line from a crash: skipped.
    }
  }
  if (lines.length > HISTORY_CAP) {
    const tail = kept.slice(-HISTORY_CAP);
    try {
      writeFileSync(file, tail.map((h) => JSON.stringify(h) + "\n").join(""));
    } catch {
      // History is a convenience: a file that cannot be written is ignored.
    }
    return tail;
  }
  return kept.slice(-HISTORY_CAP);
}

/** The `custom` kind a placed `component` node is carried under to `open.paneLines`, which draws surfaces: never sent. */
const COMPONENT_KIND = "orrery.component";

/** A component's rows in its band row before `+N more` (plan 42 W0.2), as `cells`' `BAND_COMPONENT_ROWS`. */
export const BAND_COMPONENT_ROWS = 3;

/** A band row whose body may take several rows. */
interface BandRows {
  owner: string;
  body: (iw: number) => Line[];
}

/** `open.bandLines` with several-row bodies: the owner on a body's first row only (as `cells`' `placed::band_rows`). */
function bandLines(rows: BandRows[], w: number): Line[] {
  if (rows.length === 0) return [];
  const ow = Math.min(Math.max(...rows.map((r) => Array.from(r.owner).length)), 16);
  const iw = Math.max(w - ow - 2, 1);
  const out: Line[] = [];
  for (const r of rows.slice(0, open.BAND_MAX)) {
    r.body(iw).forEach((b, i) => out.push([t(ps(i === 0 ? r.owner : "", ow), "d"), sp(2), ...hfit(b, iw)]));
  }
  if (rows.length > open.BAND_MAX) out.push([t(`+${rows.length - open.BAND_MAX} more · `, "d"), t("/ui", "b"), t(" lists every placement", "d")]);
  return out.map((l) => hfit(l, w));
}

/** A component's band rows (as `cells`' `component_band`): its title, its first {@link BAND_COMPONENT_ROWS} rows with blank edges dropped, then `+N more`. */
export function componentBand(title: string | null | undefined, draw: (w: number) => Line[], w: number): Line[] {
  const head: Line = title != null ? [t(title, "i"), sp(2)] : [];
  const tw = len(head);
  const blank = (r: Line | undefined) => r !== undefined && plain(r).trim() === "";
  let rows = draw(Math.max(w - tw, 0));
  let a = 0;
  while (a < rows.length && blank(rows[a])) a++;
  rows = rows.slice(a);
  while (blank(rows[rows.length - 1])) rows.pop();
  const more = Math.max(rows.length - BAND_COMPONENT_ROWS, 0);
  rows = rows.slice(0, BAND_COMPONENT_ROWS);
  if (more > 0) rows.push([t(`+${more} more`, "d")]);
  if (rows.length === 0) return [head];
  return rows.map((r, i) => [...(i === 0 ? head : [t(" ".repeat(tw), "d")]), ...r]);
}

type Node = UiDoc["nodes"][string];

/** What a key or a frame asks the session to do. */
export type Out =
  | { t: "submit"; text: string }
  | { t: "command"; name: string; args?: string }
  | { t: "cancel" }
  | { t: "consent"; prompt: string; answer: ConsentAnswerKind }
  | { t: "intent"; surface: string; value: unknown }
  | { t: "ui"; node: string; action: string; value: unknown }
  | { t: "copy"; text: string }
  | { t: "exit" };

/** What stops a task: the command a person would type, `/tasks stop <id>` (decision 0027). */
export function stopTask(id: string): Out {
  return { t: "command", name: "tasks", args: `stop ${id}` };
}

/** How long a notice stays, on this client's clock (decision 0083 §2: expiry is the client's). */
export const NOTICE_MS = 8000;

/** Reserved for the host (decision 0083 §4): never a bound key. */
const RESERVED = new Set(["esc", "ctrl+c", "ctrl+d", "enter", "tab"]);

/** Whether `k` is the bound key `spec`. shortcut: only `ctrl+<char>` is matched (the Key has no alt or F-keys); add them when the Key does. */
export function keyMatches(spec: string, k: Key): boolean {
  const s = spec.toLowerCase().replace(/\s+/g, "");
  if (RESERVED.has(s)) return false;
  const m = /^ctrl\+(.)$/.exec(s);
  return m !== null && k.ctrl === true && k.code === "char" && (k.ch ?? "").toLowerCase() === m[1];
}

/** A key, as the screen reads it. */
export interface Key {
  code: "char" | "up" | "down" | "left" | "right" | "enter" | "esc" | "tab" | "backspace" | "delete" | "pgup" | "pgdn" | "home" | "end" | "f6" | "none";
  /** The character typed, for `char`. */
  ch?: string;
  ctrl?: boolean;
  shift?: boolean;
  /** Alt (meta), read only on `char` and `backspace`: Ink sets meta on every escape sequence. */
  alt?: boolean;
}

/** A client-side overlay: what this client opens over the thread itself. */
export type Overlay =
  | { t: "help"; filter: string }
  | { t: "theme"; at: number; was: ThemeKind }
  /** ctrl+k: every command and setting in one list (element L2·3). */
  | { t: "palette"; query: string; at: number }
  /** `/cost`: per turn, per model, the session (element L2·19). */
  | { t: "cost" }
  /** ctrl+r: prompt history, searched in the input (element L2·4). */
  | { t: "history"; query: string; back: number }
  /** ctrl+p: show or hide each pane for this session (plan 50). */
  | { t: "panes"; at: number };

/** An entry in the palette: what it says, its detail, what enter does. */
interface PaletteEntry {
  group: string;
  label: string;
  detail: string;
  /** The line the input gets; run at once when it takes no arguments. */
  line: string;
  runs: boolean;
}

/** The keys the help sheet lists (element L2·5). */
export const KEYS: [string, string][] = [
  ["enter", "send"],
  ["shift+enter", "newline"],
  ["↑ / ↓", "history"],
  ["← →", "move"],
  ["ctrl+r", "search history"],
  ["/", "commands"],
  ["!", "shell"],
  ["esc", "stop turn"],
  ["ctrl+o", "reasoning"],
  ["ctrl+k", "palette"],
  ["ctrl+p", "panes"],
  ["pgup/pgdn", "scroll"],
  ["ctrl+c", "interrupt · quit"],
];

/** The themes the picker offers (element L2·29). */
export const THEMES: [ThemeKind, string][] = [
  ["graphite", "dark · default"],
  ["paper", "light"],
  ["ansi-16", "your terminal palette"],
  ["mono", "no colour · words for marks"],
];

/** What the input box says when a message can be typed, as the host words it. */
const PROMPT = "Type a message, or / for commands";

/** One thing in the thread, top to bottom. */
type Thing = { k: "banner" } | { k: "turn"; at: number } | { k: "notice"; id: string } | { k: "pin" } | { k: "queue" } | { k: "view"; props: el.agent.AgentViewV };

function nodeOf<T extends Node["type"]>(doc: UiDoc, type: T): (Extract<Node, { type: T }> & { children?: string[] }) | null {
  const n = Object.values(doc.nodes).find((x) => x.type === type);
  return (n as (Extract<Node, { type: T }> & { children?: string[] }) | undefined) ?? null;
}

function linesOf(items: Item[]): Line[] {
  const o: Line[] = [];
  for (const i of items) if (i.k === "line") o.push(i.line);
  return o;
}

function capitalise(s: string): string {
  return s.length === 0 ? s : s[0]!.toUpperCase() + s.slice(1);
}

/** `~/northwind/payments` for a path under the home directory. */
export function tilde(path: string, home: string = process.env["HOME"] ?? process.env["USERPROFILE"] ?? ""): string {
  if (home !== "" && path.startsWith(home)) return `~${path.slice(home.length).replace(/\\/g, "/")}`;
  return path.replace(/\\/g, "/");
}

/** `Set up Gemini · 2/3` → the title and its step. */
export function splitStep(title: string): [string, string | null] {
  const at = title.lastIndexOf(" · ");
  if (at >= 0) {
    const s = title.slice(at + 3);
    if (s.includes("/") && /^[0-9/]+$/.test(s)) return [title.slice(0, at), s];
  }
  return [title, null];
}

/** A consent reason, `Bash: npm test -- webhooks`, as tool and command. */
export function splitReason(reason: string): [string, string] {
  const at = reason.indexOf(": ");
  if (at >= 0 && !reason.slice(0, at).includes(" ")) return [reason.slice(0, at), reason.slice(at + 2)];
  return ["this", reason];
}

/** The question or form a surface is asking, looking inside stacks. */
function askedIn(s: Surface): Surface | null {
  if (s.kind.t === "question" || s.kind.t === "form") return s;
  if (s.kind.t === "stack" && !s.kind.collapsed) {
    for (const c of s.kind.children ?? []) {
      const a = askedIn(c);
      if (a) return a;
    }
  }
  return null;
}

/** A node's props, or none: a picker's `requester` rides there (decision 0058). */
function propsOf(n: Node | undefined): Record<string, unknown> {
  return ((n as { props?: Record<string, unknown> } | undefined)?.props ?? {}) as Record<string, unknown>;
}

function asSurface(v: SurfaceView): Surface {
  return { id: v.id, status: v.status, kind: v.kind };
}


/** How far into a form the person is, and what they typed so far. */
interface FormState {
  id: string;
  at: number;
  values: Record<string, string>;
}

/** The screen's own state, and everything it derives from the store. */
export class Screen {
  /** The palette in use. */
  kind: ThemeKind;
  private typedText = "";
  /** Where typing goes in `text`: a UTF-16 index, never inside a surrogate pair. */
  caret = 0;
  /** What is typed. */
  get text(): string {
    return this.typedText;
  }
  /** Replacing what is typed puts the caret at its end, as ratatui's `set_text`. */
  set text(v: string) {
    this.typedText = v;
    this.caret = v.length;
  }
  private history: string[] = [];
  /** Where submitted lines are appended; `null` keeps them in memory only. */
  private historyFile: string | null = null;
  /** The history folder, waiting for the banner's workspace to name the file. */
  private readonly historyDir: string | null;
  private browsing: number | null = null;
  private stashed = "";
  overlay: Overlay | null = null;
  slashAt = 0;
  consentAt = 0;
  explain = false;
  armedAt: number | null = null;
  selectedTurn: number | null = null;
  /** Rows up from the bottom the thread is scrolled; 0 follows. */
  scroll = 0;
  /** The pane with the keys (F6 in, F6 past the last out; decision 0087, W0.2), or none. */
  paneFocus: "left" | "right" | null = null;
  /** Placed surfaces closed for this session (Esc or x on one; decision 0088 §1): this client's own. */
  readonly dismissed = new Set<string>();
  /** Panes hidden for this session (`ctrl+p`); their mods keep running. */
  readonly panesHidden = { left: false, right: false };
  /** Rows each pane is scrolled from its top: its own, never the thread's. */
  paneScroll = { left: 0, right: 0 };
  /** The panes drawn last, and their height: what F6 cycles through and a page. */
  private paneSides: ("left" | "right")[] = [];
  /** The surfaces each pane drew last: what closing it dismisses. */
  private paneIds: Record<"left" | "right", string[]> = { left: [], right: [] };
  /** Each pane's shown tab, when it holds several surfaces (decision 0124 §4). */
  private paneTab: Record<"left" | "right", number> = { left: 0, right: 0 };
  /** The last `prompt.stage` put in the composer, by its `seq` (decision 0124 §7). */
  private stagedSeq = 0;
  private paneRows = 1;
  threadFocus = false;
  /** Rows the thread had at the last draw: a page. */
  threadRows = 1;
  private openThoughts = new Set<string>();
  private expandedTools = new Set<string>();
  /** The thread's scrollbar as last drawn, for a click or a drag on it. */
  bar: { x: number; y: number; th: number; scrollable: boolean } | null = null;
  /** A row of the scrollbar to jump to, landed by the next draw, where the thread's height is known. */
  private barJump: number | null = null;
  /** Whether the left button went down on the scrollbar and is still held. */
  private barDrag = false;
  /** Where each foldable block's header landed — an attached agent's result — with the surface its fold is kept under. */
  private foldRows: [number, string][] = [];
  /** Where each running task's `✕` landed in the tasks list — row, column, task id — for a click on it (decision 0027). */
  private stopRows: [number, number, string][] = [];
  /** Where the task indicator landed in the footer — row, first column, width — for a click on it (decision 0031 §3). */
  private indicatorAt: [number, number, number] | null = null;
  /** The task indicator has focus (decision 0031 §2): ↓ from the input put it there, ↑ gives it back. */
  private indicatorFocus = false;
  /** The view switcher has focus, its cursor on this view (decision 0031 §4): reached like the indicator, ←→ move, Enter switches. */
  private switcherFocus: number | null = null;
  /** Where this client moved a node's cursor, by node id. */
  nodeCursor = new Map<string, string>();
  /** The `/extensions` search as typed here, sent whole on every key so fast typing loses nothing; null when no search is on. */
  private extQuery: string | null = null;
  /** Where `/extensions` has the keys (decision 0107 §3): `search`, `filters` or `list`. */
  private extFocus: "search" | "filters" | "list" = "list";
  /** The `/extensions` rows marked with Space, by id, in order. */
  private extMarked: string[] = [];
  /** Each catalog component's local state (the focused control, the selected tab, open, a list's cursor), by node id. Never sent (decision 0092 §6). */
  readonly catalogViews = new Map<string, catalog.View>();
  toasts: [string, string, number][] = [];
  /** When each host notice was first drawn, on this client's clock. */
  private noticeSeen = new Map<string, number>();
  /** The choices ticked on a `many` question (decision 0083 §1). */
  private picked = new Set<string>();
  /** When each consent prompt first showed, on the client's clock: its countdown runs from here. */
  private raised = new Map<string, number>();
  private lapsedSeen = new Set<string>();
  /** Lines typed while a turn ran, waiting their turn. */
  queued: [Out, string][] = [];
  /** What was queued behind a stopped turn, kept rather than sent. */
  kept: string | null = null;
  /** Lines sent that no turn has picked up yet. */
  private typed: string[] = [];
  /** The line a turn was started by, as typed here. */
  private prompts = new Map<string, string>();
  private started = new Set<string>();
  private settledSeen = new Set<string>();
  /** When the newest turn started, and when the last one ended, on this client's clock. */
  private startedMs = 0;
  private endedAt: number | null = null;
  /**
   * The theme extension's `current`, as this client's watch on it last heard
   * (decision 0016): `light` or `dark`, `null` when no theme extension is
   * declared.
   */
  private extThemeSeen: string | null = null;
  /**
   * Whether the person named the palette to start in (`ORRERY_THEME`): then
   * the theme extension's first value does not override it, only its later
   * changes do (decision 0017).
   */
  themeNamed = false;
  private form: FormState | null = null;
  private askAt = 0;
  private asked: string | null = null;
  private jump = "";
  inputError: string | null = null;
  private newCount = 0;
  private seenItems = 0;
  private lastTotal: number | null = null;
  private statusSeen = "";
  private statusAt = 0;
  private rowCache = new Map<string, Line[]>();
  /** When each tool call started and ended, on this client's clock. */
  private toolClock = new Map<string, [number, number | null]>();
  /** When the host's document first arrived: the session's start. */
  private uiAt: number | null = null;
  /** False once the person asked to leave. */
  running = true;
  /**
   * A container session's setup, folded from its `orrery.session.setup`
   * events (decision 0046 §3): the store does not keep them, so `<App>`
   * folds them (and hides the block when a turn starts) and sets this.
   */
  setup: session.SetupView = session.emptySetup();
  /** The machine the session runs on, when known: `streaming from …`. */
  machine: string | null = null;
  /**
   * This client's connection (decision 0058): a question or picker whose
   * `requester.conn` is another is drawn read-only, `<client> is choosing…`.
   */
  conn = 0;

  constructor(
    readonly store: SurfaceStore,
    kind: ThemeKind,
    readonly clock: () => number = Date.now,
  ) {
    this.kind = kind;
    this.statusAt = clock();
    this.historyDir = historyAt;
  }

  /**
   * The session's workspace, from the banner: load its history file, once.
   * Lines sent before it was known are appended to it too.
   */
  private historyReady(): void {
    if (this.historyDir === null || this.historyFile !== null) return;
    const doc = this.doc();
    const workspace = doc ? nodeOf(doc, "banner")?.workspace ?? "" : "";
    if (workspace === "") return;
    const before = this.history;
    this.historyFile = historyFileFor(this.historyDir, workspace);
    this.history = loadHistory(this.historyFile);
    for (const line of before) this.remember(line);
  }

  /**
   * Keep a submitted line, and append it to the history file. A line that
   * starts with a space is kept nowhere (a shell's `ignorespace`); a secret is
   * never passed here.
   */
  private remember(text: string): void {
    this.historyReady();
    if (text.startsWith(" ")) return;
    this.history.push(text);
    if (this.history.length > HISTORY_CAP) this.history.shift();
    if (this.historyFile === null) return;
    try {
      mkdirSync(dirname(this.historyFile), { recursive: true });
      appendFileSync(this.historyFile, JSON.stringify(text) + "\n");
    } catch {
      // History is a convenience: a file that cannot be written is ignored.
    }
  }

  private get now(): number {
    return this.clock();
  }

  /**
   * The session's own rows above the dock: its setup while it comes up, and
   * its live changes once the session streams them (a local session without
   * a watcher shows neither). At most a third of the screen.
   */
  sessionRows(w: number, h: number): Line[] {
    const m = this.mono();
    const st = this.store.state();
    const rows = session.setupLines(this.setup, w, m);
    if (st.changes) {
      const ch = session.changesLines({ changes: st.changes, machine: this.machine, git: session.gitOutcome(st.turns) }, w, m);
      rows.push(...ch);
    }
    const cap = Math.max(Math.floor(h / 3), 2);
    if (rows.length <= cap) return rows;
    return [...rows.slice(0, cap - 1), [sp(2), t(`… ${rows.length - cap + 1} more`, "d")]];
  }

  private doc(): UiDoc | undefined {
    return this.store.ui();
  }

  mono(): boolean {
    return this.kind === "mono";
  }

  // ── What the store says ────────────────────────────────────────────────────

  /** Whether any turn runs (the footer's `in_turn`). */
  inTurn(): boolean {
    return this.store.state().turns.some((t) => !t.settled && t.id !== DETACHED_TURN);
  }

  /**
   * Whether the run in flight is one input joins: the host says so on the run
   * (`TurnMeta.steerable`, decision 0008). A flow's run is not.
   */
  steerable(): boolean {
    const doc = this.store.ui();
    if (!doc) return false;
    return this.store
      .state()
      .turns.some((t) => !t.settled && t.id !== DETACHED_TURN && doc.turns?.[t.id]?.steerable === true);
  }

  /** Whether anything runs that Esc would stop, or a line sent has not started yet. */
  busy(): boolean {
    return this.inTurn() || this.typed.length > 0;
  }

  /** The consent prompt awaiting an answer. */
  prompt(): PromptView | null {
    for (const turn of this.store.state().turns) for (const p of turn.prompts) if (p.resolved === null) return p;
    return null;
  }

  /** The question or form the live run is waiting on: the id put up, and what asks. */
  asking(): [string, Surface] | null {
    const a = this.openQuestion();
    return a && choosingLine(a[0].requester, this.conn) === null ? [a[0].id, a[1]] : null;
  }

  /** The live run's open question or form, whoever asked it; else the newest
   * unsettled turn's: a host asks outside any run too (the `/extensions`
   * batch's consent, decision 0107 §4), and its keys must reach it. */
  private openQuestion(): [SurfaceView, Surface] | null {
    const live = this.askingTurn();
    if (!live) return null;
    for (const v of live.surfaces) {
      if (v.status === "done" || v.status === "failed" || v.status === "cancelled") continue;
      const a = askedIn(asSurface(v));
      if (a) return [v, a];
    }
    return null;
  }

  /** A node's rows, and under them who is choosing when another connection asked (decision 0058). */
  private nodeRows(doc: UiDoc, id: string, cursor: string | null, w: number, m: boolean, h?: number): Line[] {
    const rows = this.anyNode(doc, id, cursor, w, m, h);
    const line = choosingLine(propsOf(doc.nodes[id])["requester"], this.conn);
    if (line !== null && rows.length > 0) rows.push([sp(2), t(line, "d")]);
    return rows;
  }

  private askingView(): SurfaceView | null {
    const a = this.asking();
    if (!a) return null;
    return this.askingTurn()?.surfaces.find((s) => s.id === a[0]) ?? null;
  }

  /** Where a question waits: the live run, else the newest unsettled turn (as ratatui's `asking_turn`). */
  private askingTurn(): TurnView | null {
    return this.store.live() ?? [...this.store.state().turns].reverse().find((t) => !t.settled) ?? null;
  }

  private inputNode(): Extract<Node, { type: "input" }> | null {
    const doc = this.doc();
    return doc ? nodeOf(doc, "input") : null;
  }

  /** The line a turn was started by: the host's echo, else what was typed here. */
  echo(turn: TurnView): string | null {
    return this.doc()?.turns?.[turn.id]?.echo ?? this.prompts.get(turn.id) ?? null;
  }

  private hasDock(doc: UiDoc): boolean {
    return (doc.nodes[doc.root]?.children ?? []).some((id) => doc.nodes[id]?.type === "dock");
  }

  private dockChildren(doc: UiDoc): string[] {
    return nodeOf(doc, "dock")?.children ?? [];
  }

  /** Where a list's cursor is: moved here, else declared, else the first that can be chosen. */
  private listCursor(doc: UiDoc, id: string): string | null {
    const c = this.nodeCursor.get(id);
    if (c !== undefined) return c;
    const n = doc.nodes[id];
    if (n?.type === "list") return n.selected ?? n.items.find((i) => !i.disabled)?.value ?? null;
    // The tasks list starts on its first row (decision 0027).
    if (n?.type === "element" && n.el === "tasks") return "0";
    return null;
  }

  /** The tasks list `/tasks` put in the dock (decision 0027): its node and its rows' ids, states and agents. */
  tasksNode(): [string, [string, string, string | null][]] | null {
    const doc = this.doc();
    if (!doc) return null;
    for (const id of [...this.dockChildren(doc), ...(nodeOf(doc, "overlay")?.children ?? [])]) {
      const n = doc.nodes[id];
      if (n?.type !== "element" || n.el !== "tasks") continue;
      const items = (n.props ?? {})["items"];
      const rows = Array.isArray(items)
        ? items.map((r): [string, string, string | null] => {
            const o = (r ?? {}) as Record<string, unknown>;
            return [
              typeof o["id"] === "string" ? o["id"] : "",
              typeof o["state"] === "string" ? o["state"] : "",
              typeof o["agent"] === "string" && o["agent"] !== "" ? o["agent"] : null,
            ];
          })
        : [];
      return [id, rows];
    }
    return null;
  }

  /** Whether the footer shows the task indicator: anything running (decision 0031 §1). */
  indicatorShown(): boolean {
    const doc = this.doc();
    const f = doc ? nodeOf(doc, "footer") : null;
    const n = (k: string) => (typeof f?.[k] === "number" ? (f[k] as number) : 0);
    return n("tasks") + n("agents") > 0;
  }

  /** Whether the indicator has focus now: it was given it and is still there to hold it. */
  indicatorFocused(): boolean {
    return this.indicatorFocus && this.indicatorShown() && this.tasksNode() === null;
  }

  /** Open the tasks list from the indicator: Enter or a click (decision 0031 §3). The list takes the keys; Esc gives them to the input. */
  openTasksList(): Out[] {
    this.indicatorFocus = false;
    return [{ t: "ui", node: "tasks", action: "open", value: null }];
  }

  /**
   * The focus order's last stop (decision 0031 §2): ↓ from the input reaches
   * the indicator only with the caret on the input's last line and history at
   * its newest entry, and only while it shows; ↑ goes back. Focused, Enter
   * opens the list and Esc gives the keys back; anything else gives them back
   * and is typed as usual.
   */
  private indicatorKey(k: Key): Out[] | null {
    if (k.ctrl) {
      this.indicatorFocus = false;
      this.switcherFocus = null;
      return null;
    }
    if (this.switcherCursor() !== null) return this.switcherKey(k);
    this.switcherFocus = null;
    if (this.indicatorFocused()) {
      if (k.code === "enter") return this.openTasksList();
      if (k.code === "up" || k.code === "esc") {
        this.indicatorFocus = false;
        return [];
      }
      // On down the footer, to the view switcher (decision 0031 §4).
      if (k.code === "down") {
        this.focusSwitcher();
        return [];
      }
      this.indicatorFocus = false;
      return null;
    }
    this.indicatorFocus = false;
    // A process's log takes no typing, but ↓ still reaches the footer: the way back is there.
    if (k.code === "down" && !k.shift && this.browsing === null && onLastLine(this.typedAt()) && this.overlay === null && (this.takesTyping() || this.agentView() !== null)) {
      if (this.indicatorShown()) {
        this.indicatorFocus = true;
        return [];
      }
      if (this.focusSwitcher()) return [];
    }
    return null;
  }

  /** The view on screen when it is not main's (decision 0031 §4): the `agentview` element the host put over the thread. */
  agentView(): el.agent.AgentViewV | null {
    const doc = this.doc();
    if (!doc) return null;
    for (const id of nodeOf(doc, "overlay")?.children ?? []) {
      const n = doc.nodes[id];
      if (n?.type === "element" && n.el === "agentview") return (n.props ?? {}) as el.agent.AgentViewV;
    }
    return null;
  }

  /** The views the footer's switcher offers and the one on screen, as the host declared them (decision 0031 §4). */
  views(): [string[], string | null] {
    const doc = this.doc();
    const f = doc ? nodeOf(doc, "footer") : null;
    const views = Array.isArray(f?.["views"]) ? (f["views"] as string[]) : [];
    return [views, typeof f?.["view"] === "string" ? (f["view"] as string) : null];
  }

  /** How each view in the switcher is doing, by name, as the host declared it (decision 0033 §2): `running`, `done`, `failed`, `stopped`. */
  viewStates(): Record<string, string> {
    const doc = this.doc();
    const f = doc ? nodeOf(doc, "footer") : null;
    const st = f?.["view_states"];
    return st && typeof st === "object" && !Array.isArray(st) ? (st as Record<string, string>) : {};
  }

  /** Where the switcher's cursor is while it has focus: still shown, the list closed. */
  switcherCursor(): number | null {
    const n = this.views()[0].length;
    if (this.switcherFocus === null || n < 2 || this.tasksNode() !== null) return null;
    return Math.min(this.switcherFocus, n - 1);
  }

  /** Focus the switcher, its cursor on the view on screen. */
  private focusSwitcher(): boolean {
    const [views, view] = this.views();
    if (views.length < 2) return false;
    this.switcherFocus = Math.max(views.indexOf(view ?? "main"), 0);
    this.indicatorFocus = false;
    return true;
  }

  /**
   * Keys while the switcher has focus (decision 0031 §4): ←→ move along it,
   * Enter switches to the view under the cursor (`view.switch`), ↑ goes to the
   * indicator when it shows, else to the input, Esc to the input. Anything
   * else gives the keys back and is typed as usual.
   */
  private switcherKey(k: Key): Out[] | null {
    const at = this.switcherCursor();
    if (at === null) return null;
    const views = this.views()[0];
    const n = views.length;
    if (k.code === "left" || k.code === "right") {
      this.switcherFocus = k.code === "left" ? (at > 0 ? at - 1 : n - 1) : (at + 1) % n;
      return [];
    }
    if (k.code === "enter") {
      this.switcherFocus = null;
      // A new view starts at its newest line.
      this.scroll = 0;
      this.threadFocus = false;
      return [{ t: "ui", node: "tasks", action: "view.switch", value: { agent: views[at]! } }];
    }
    if (k.code === "up") {
      this.switcherFocus = null;
      this.indicatorFocus = this.indicatorShown();
      return [];
    }
    if (k.code === "esc") {
      this.switcherFocus = null;
      return [];
    }
    if (k.code === "down") return [];
    this.switcherFocus = null;
    return null;
  }

  /**
   * Keys while the tasks list is open: ↑↓ move, Enter asks for the row's view
   * (`view.switch`, decision 0031 §3), `x` stops the row under the cursor, Esc
   * closes it and the input has the keys again. Other typing is swallowed: the
   * list has the keys until it closes. Ctrl chords fall through.
   */
  private tasksKey(k: Key): Out[] | null {
    const open = this.tasksNode();
    if (!open || k.ctrl) return null;
    const [id, rows] = open;
    const n = rows.length;
    const cur = this.nodeCursor.get(id);
    const at = Math.min(cur !== undefined && /^\d+$/.test(cur) ? Number(cur) : 0, Math.max(n - 1, 0));
    if ((k.code === "up" || k.code === "down") && n > 0) {
      this.nodeCursor.set(id, String(k.code === "up" ? (at > 0 ? at - 1 : n - 1) : (at + 1) % n));
      return [];
    }
    if (k.code === "char" && k.ch === "x") {
      const row = rows[at];
      return row && row[1] === "running" ? [stopTask(row[0])] : [];
    }
    if (k.code === "enter" && n > 0) {
      this.nodeCursor.delete(id);
      const [task, , agent] = rows[at]!;
      return [{ t: "ui", node: id, action: "view.switch", value: agent !== null ? { agent, task } : { task } }];
    }
    if (k.code === "esc" || k.code === "enter") {
      this.nodeCursor.delete(id);
      return [{ t: "ui", node: id, action: "close", value: null }];
    }
    return [];
  }

  /** The `/extensions` element in the overlay, while the list is open (plan 39 T3.5): its id, whether it shows the list (not the processes or a detail), and the props the keys need. */
  private extensionsNode(): { id: string; onList: boolean; filter: string; rows: string[]; cursor: number | null } | null {
    const doc = this.doc();
    if (!doc) return null;
    for (const id of nodeOf(doc, "overlay")?.children ?? []) {
      const n = doc.nodes[id];
      if (n?.type === "element" && n.el === "extensions") {
        const p = (n.props ?? {}) as { view?: string; detail?: unknown; filter?: string; rows?: { id?: string }[]; cursor?: unknown; selected?: unknown };
        const at = p.cursor ?? p.selected;
        return {
          id,
          onList: p.detail == null && p.view !== "processes",
          filter: p.filter ? p.filter : "all",
          rows: (p.rows ?? []).map((r) => r.id ?? ""),
          cursor: typeof at === "number" ? at : null,
        };
      }
    }
    return null;
  }

  /**
   * Keys while `/extensions` is open (decisions 0100, 0107 §3): the focus moves
   * between the search box, the filters and the list. ←→ (and Tab) send
   * `filter` with the previous or next name; ↑ from the first row moves to
   * the search box, where every printable key types and sends the whole query (no `/`); Space marks the row under
   * the cursor; `i` `u` `x` `l` send `act` for the marked rows, else the row;
   * `r` retries the list, `p` the processes. Esc steps back: the search
   * empties then gives the list the keys, the filters give it back, the list
   * drops its marks, then asks to close (the host backs out of a detail
   * first). ↑↓ and Enter on the list are the element's own (`nodeKey`) — as
   * ratatui's `extensions_key`.
   */
  private extensionsKey(k: Key): Out[] | null {
    const open = this.extensionsNode();
    if (!open) {
      // Closed: a search, a focus and marks from an earlier list are gone with it.
      this.extQuery = null;
      this.extFocus = "list";
      this.extMarked = [];
      return null;
    }
    if (k.ctrl) return null;
    const { id, onList, filter, rows } = open;
    const send = (action: string, value: unknown): Out[] => [{ t: "ui", node: id, action, value }];
    const close = (): Out[] => {
      this.extQuery = null;
      this.extFocus = "list";
      this.extMarked = [];
      this.nodeCursor.delete(id);
      return send("close", null);
    };
    const char = k.code === "char" ? k.ch : undefined;
    if (!onList) {
      // The details and the processes: Esc backs out, `p` toggles, Tab is swallowed.
      if (k.code === "esc") return close();
      if (char === "p") {
        this.nodeCursor.delete(id);
        return send("view", null);
      }
      return k.code === "tab" || char === "/" ? [] : null;
    }
    const FILTERS = ["all", "installed", "updates"];
    const at = Math.max(FILTERS.indexOf(filter), 0);
    const toFilter = (step: number): Out[] => {
      this.nodeCursor.delete(id);
      return send("filter", FILTERS[(at + step) % FILTERS.length]);
    };
    const focus = (to: "search" | "filters" | "list"): Out[] => {
      this.extFocus = to;
      return [];
    };
    const typed = (q: string): Out[] => {
      this.extQuery = q;
      this.nodeCursor.delete(id);
      return send("search", q);
    };
    if (this.extFocus === "search") {
      const q = this.extQuery ?? "";
      if (char) return typed(q + char);
      switch (k.code) {
        case "backspace":
          return typed([...q].slice(0, -1).join(""));
        case "esc":
          return q !== "" ? typed("") : focus("list");
        case "enter":
        case "down":
          return focus("list");
        case "up":
          return focus("filters");
        case "tab":
          return toFilter(1);
        // shortcut: no caret inside the query, so ←→ do nothing (never the filter); a text caret when someone asks.
        default:
          return [];
      }
    }
    if (this.extFocus === "filters") {
      if (char === "r") return send("retry", null);
      if (char === "p") {
        this.nodeCursor.delete(id);
        return send("view", null);
      }
      switch (k.code) {
        case "down":
          return focus("search");
        case "esc":
        case "enter":
          return focus("list");
        case "left":
          return toFilter(FILTERS.length - 1);
        case "right":
        case "tab":
          return toFilter(1);
        default:
          return [];
      }
    }
    const moved = this.nodeCursor.get(id);
    const cur = Math.min(moved !== undefined && /^[0-9]+$/.test(moved) ? Number(moved) : (open.cursor ?? 0), Math.max(rows.length - 1, 0));
    if ((k.code === "up" || char === "k") && cur === 0) return focus("search");
    // j k move as ↓ ↑ do: the element's own keys.
    if (char === "k") return this.nodeKey({ code: "up" });
    if (char === "j") return this.nodeKey({ code: "down" });
    if (k.code === "left") return toFilter(FILTERS.length - 1);
    if (k.code === "right" || k.code === "tab") return toFilter(1);
    if (char === " ") {
      const row = rows[cur];
      if (row !== undefined) {
        const i = this.extMarked.indexOf(row);
        if (i >= 0) this.extMarked.splice(i, 1);
        else this.extMarked.push(row);
      }
      return [];
    }
    if (char === "i" || char === "u" || char === "x" || char === "l") {
      let ids: string[];
      if (this.extMarked.length === 0) {
        const row = rows[cur];
        if (row === undefined) return [];
        ids = [row];
      } else {
        // The batch's progress is the host's; the marks are spent.
        ids = this.extMarked;
        this.extMarked = [];
      }
      const what = { i: "install", u: "update", x: "remove", l: "load" }[char];
      return send("act", { do: what, ids });
    }
    if (char === "r") return send("retry", null);
    if (char === "p") {
      this.nodeCursor.delete(id);
      return send("view", null);
    }
    if (k.code === "esc") {
      if (this.extMarked.length > 0) {
        this.extMarked = [];
        return [];
      }
      return close();
    }
    // No key opens the search (0107 §3): `/` on the list is nothing, never the prompt.
    return char === "/" ? [] : null;
  }

  /**
   * The node that takes the keys: the newest list with an action, or button,
   * or element a person chooses in — in the overlay, the dock, else the
   * thread (there only while the host waits for an answer).
   */
  activeNode(): [string, Node] | null {
    const doc = this.doc();
    if (!doc) return null;
    const thread = nodeOf(doc, "thread")?.children ?? [];
    const overlay = nodeOf(doc, "overlay")?.children ?? [];
    const answering = this.inputNode()?.mode === "answer";
    const order: [string, boolean][] = [
      ...[...overlay].reverse().map((id): [string, boolean] => [id, true]),
      ...[...this.dockChildren(doc)].reverse().map((id): [string, boolean] => [id, true]),
      ...[...thread].reverse().map((id): [string, boolean] => [id, answering]),
    ];
    for (const [id, live] of order) {
      const n = doc.nodes[id];
      if (!n) continue;
      // Another connection's picker takes no keys here (decision 0058).
      if (choosingLine(propsOf(n)["requester"], this.conn) !== null) continue;
      if ((n.type === "list" && n.action) || n.type === "button") return [id, n];
      if (n.type === "element" && live && (from.options(n.el, n.props ?? {}) ?? 0) > 0) return [id, n];
    }
    return null;
  }

  /** Whether what is typed goes into the input box right now. */
  takesTyping(): boolean {
    if (this.prompt()) return false;
    const a = this.asking();
    if (a) return a[1].kind.t === "question" ? (a[1].kind.choices ?? []).length === 0 : true;
    return this.activeNode() === null && this.tasksNode() === null && this.inputNode()?.mode !== "disabled";
  }

  private hasThought(): boolean {
    return this.store.state().turns.some((t) => t.reasoning !== undefined);
  }

  // ── Frames ─────────────────────────────────────────────────────────────────

  /**
   * Take in what the store changed since the last call: echo lines for new
   * turns, the next queued line once a turn settles, the question's cursor.
   * Returns what to send.
   */
  sync(): Out[] {
    this.historyReady();
    const out: Out[] = [];
    const turns = this.store.state().turns;
    if (this.uiAt === null && this.doc()) this.uiAt = this.now;
    for (const turn of turns) {
      if (this.settledSeen.has(turn.id)) continue;
      for (const s of turn.surfaces) this.noteTool(s);
    }
    for (const turn of turns) {
      if (!this.started.has(turn.id)) {
        this.started.add(turn.id);
        if (turn.id !== DETACHED_TURN) {
          this.startedMs = this.now;
          this.endedAt = null;
        }
        const line = this.typed.shift();
        if (line !== undefined) this.prompts.set(turn.id, line);
      }
    }
    for (const turn of turns) {
      if (!turn.settled || this.settledSeen.has(turn.id)) continue;
      this.settledSeen.add(turn.id);
      if (turn.id !== DETACHED_TURN && !this.inTurn()) this.endedAt = this.now;
      if (turn.cancelled) this.keepQueued();
      else if (!this.inTurn()) {
        const next = this.queued.shift();
        if (next) {
          this.typed.push(next[1]);
          out.push(next[0]);
        }
      }
    }
    const status = this.doc() ? nodeOf(this.doc()!, "status") : null;
    const said = status ? `${status.state}|${status.title}` : "";
    if (said !== this.statusSeen) {
      this.statusSeen = said;
      this.statusAt = this.now;
    }
    for (const turn of turns) {
      for (const p of turn.prompts) {
        if (!this.raised.has(p.id)) this.raised.set(p.id, this.now);
        if (p.resolved !== null && !this.lapsedSeen.has(p.id)) {
          this.lapsedSeen.add(p.id);
          this.consentAt = 0;
          this.explain = false;
          // Nobody answered in time: say what happened, naming the wait.
          if (p.resolved.by === "fallback") this.toast(`denied — no answer in ${Math.ceil(p.deadline_ms / 1000)} s`, "warning");
        }
      }
    }
    this.syncAsking();
    return out;
  }

  /** The theme the theme extension says is in force, when one is declared. */
  extTheme(): string | null {
    return this.extThemeSeen;
  }

  /** The theme extension's `current` changed (decision 0016). */
  setExtTheme(theme: string | null): void {
    if (theme === this.extThemeSeen) return;
    const first = this.extThemeSeen === null;
    this.extThemeSeen = theme;
    // Decision 0017: `light` is paper, `dark` graphite. Only between the two
    // truecolor palettes: mono and ansi-16 are what this terminal can do, or
    // what the person picked, and stay. A start palette the person named
    // keeps the extension's first value from overriding it.
    const follows = this.kind === "graphite" || this.kind === "paper";
    if (!follows || (first && this.themeNamed)) return;
    if (theme === "light") this.kind = "paper";
    else if (theme === "dark") this.kind = "graphite";
  }

  /** Whether the host runs this command itself, so this client must not. */
  private hostRuns(name: string): boolean {
    return this.commands().some((c) => c.name === name);
  }

  /** A tool call's clock: started when first seen, stopped when it ends. */
  private noteTool(s: SurfaceView): void {
    if (s.kind.t !== "stack" || s.kind.title == null || !from.isToolCall(s.kind.children)) return;
    let clock = this.toolClock.get(s.id);
    if (!clock) {
      clock = [this.now, null];
      this.toolClock.set(s.id, clock);
    }
    const done = s.status === "done" || s.status === "failed" || s.status === "cancelled";
    if (done && clock[1] === null) clock[1] = this.now;
  }

  /** A tool call's duration so far, as its row shows it. */
  private toolDur(id: string): string | null {
    const c = this.toolClock.get(id);
    return c ? from.dur(Math.max((c[1] ?? this.now) - c[0], 0)) : null;
  }

  private keepQueued(): void {
    if (this.queued.length === 0) return;
    const lines = this.queued.map(([, l]) => l);
    this.queued = [];
    if (this.text.trim() === "") this.text = lines.join("\n");
    this.kept = lines.length > 1 ? `${lines[0]} (+${lines.length - 1} more)` : lines[0]!;
  }

  private syncAsking(): void {
    const a = this.asking();
    const id = a ? a[0] : null;
    if ((this.form?.id ?? null) !== id) this.form = null;
    if (this.asked === id) return;
    this.asked = id;
    this.jump = "";
    this.picked.clear();
    let at = 0;
    if (a && a[1].kind.t === "question") {
      const k = a[1].kind;
      const i = (k.choices ?? []).findIndex((c) => c.value === k.default);
      at = i >= 0 ? i : 0;
    }
    this.askAt = at;
  }

  // ── Keys ───────────────────────────────────────────────────────────────────

  /** One key: what it changes here, and what to send. */
  key(k: Key): Out[] {
    const early = this.screenKey(k);
    if (early) return early;
    if (k.code === "pgup") {
      this.scrollBy(Math.max(this.threadRows - 2, 1));
      this.threadFocus = true;
      return [];
    }
    if (k.code === "pgdn") {
      this.scrollBy(-Math.max(this.threadRows - 2, 1));
      return [];
    }
    if (k.code === "home" && k.ctrl) {
      this.scrollBy(0xffff);
      return [];
    }
    if (k.code === "end" && k.ctrl) {
      this.follow();
      return [];
    }
    // Ctrl+O opens or folds the last expandable item: a tool call's line, an
    // attached agent's result, or reasoning (decisions 0005, 0024).
    if (k.ctrl && k.ch === "o") {
      this.toggleNewestFold();
      return [];
    }
    const p = this.prompt();
    if (p) return this.consentKey(p, k);
    // The tasks list has the keys while it is open (decision 0027).
    const tasked = this.tasksKey(k);
    if (tasked) return tasked;
    // `/extensions` has its filter, search, `r`, `p` and Esc (decision 0100); its rows move as any element's.
    const listed = this.extensionsKey(k);
    if (listed) return listed;
    // The task indicator, focused or reached from the input (decision 0031 §2).
    const indicated = this.indicatorKey(k);
    if (indicated) return indicated;
    const answered = this.answerKey(k);
    if (answered) return answered;
    const chose = this.nodeKey(k);
    if (chose) return chose;
    // A key an extension bound runs its command (decision 0083 §4).
    const bound = this.store.keys().find((b) => keyMatches(b.key, k));
    if (bound) return [{ t: "command", name: bound.command }];
    // Esc on an empty, idle prompt dismisses the newest notice.
    if (k.code === "esc" && !this.busy() && this.text === "") {
      const n = this.visibleNotices()[0];
      if (n) return [{ t: "ui", node: "notices", action: "dismiss", value: n.id }];
    }
    // Tab completes the command being typed, to the first that fits.
    if (k.code === "tab") {
      if (this.text.startsWith("/") && !/\s/.test(this.text)) {
        const first = this.commands().find((c) => c.name.startsWith(this.text));
        if (first) this.text = `${first.name} `;
      }
      return [];
    }
    const busy = this.busy();
    if (k.code === "esc" && busy) return [{ t: "cancel" }];
    return this.composerKey(k, busy);
  }

  /**
   * F6 moves the keys into the next pane drawn, then back to the input; while
   * a pane has them, ↑↓, PgUp/PgDn, Home and End scroll it, and Esc or x
   * close it for this session (decision 0088 §1) and give the keys
   * back. Every other key goes where it always does: Enter, Tab, ^C and ^D
   * stay the host's (W0.2), and typing still reaches the prompt.
   */
  private paneKey(k: Key): Out[] | null {
    if (k.code === "f6") {
      const sides = this.paneSides;
      const at = this.paneFocus === null ? -1 : sides.indexOf(this.paneFocus);
      // Shift+F6 goes back: from the prompt to the last pane, from the first to the prompt.
      this.paneFocus = k.shift ? (at < 0 ? (sides[sides.length - 1] ?? null) : (sides[at - 1] ?? null)) : (sides[at + 1] ?? null);
      const c = this.focusedComponent();
      if (c) catalog.enter(c[1], this.viewOf(c[0]));
      return [];
    }
    const side = this.paneFocus;
    if (side === null) return null;
    if (!this.paneSides.includes(side)) {
      this.paneFocus = null;
      return null;
    }
    const took = this.componentKey(k);
    if (took) return took;
    // A pane of tabs: ← → switch, when its surface did not take them.
    const n = this.paneIds[side].length;
    if (n > 1 && (k.code === "left" || k.code === "right")) {
      this.paneTab[side] = (this.paneTab[side] + (k.code === "left" ? n - 1 : 1)) % n;
      const c = this.focusedComponent();
      if (c) catalog.enter(c[1], this.viewOf(c[0]));
      return [];
    }
    const page = Math.max(this.paneRows - 2, 1);
    const by = (n: number): Out[] => {
      this.paneScroll[side] = Math.max(this.paneScroll[side] + n, 0);
      return [];
    };
    if (k.code === "esc" || (k.code === "char" && k.ch === "x" && !k.ctrl)) {
      // The tab shown closes, as ratatui closes the focused surface: Esc gives
      // the keys back, x moves to the pane's next tab while one is left.
      const ids = this.paneIds[side];
      const at = Math.min(this.paneTab[side], ids.length - 1);
      const shown = ids[at];
      if (shown !== undefined) this.dismissed.add(shown);
      this.paneIds[side] = ids.filter((_, i) => i !== at);
      this.paneTab[side] = Math.max(Math.min(at, this.paneIds[side].length - 1), 0);
      if (k.code === "esc" || this.paneIds[side].length === 0) {
        this.paneFocus = null;
      } else {
        const c = this.focusedComponent();
        if (c) catalog.enter(c[1], this.viewOf(c[0]));
      }
      return [];
    }
    switch (k.code) {
      case "up":
        return by(-1);
      case "down":
        return by(1);
      case "pgup":
        return by(-page);
      case "pgdn":
        return by(page);
      case "home":
        return by(-0xffff);
      case "end":
        return by(0xffff);
      default:
        return null;
    }
  }

  /** A node's rows: a catalog component here, any other through `@getorrery/cells`. */
  private anyNode(doc: UiDoc, id: string, cursor: string | null, w: number, m: boolean, h?: number): Line[] {
    const n = doc.nodes[id];
    if (n?.type === "component") return this.componentRows(doc, id, w, m);
    // `h`: the rows an overlay has, for an element that windows its rows.
    const rest = () => (h === undefined ? from.node(doc, id, cursor, w, m) : from.overlayNode(doc, id, cursor, { focus: this.extFocus, marked: this.extMarked }, h, w, m));
    return (n?.type === "element" ? catalog.element(n.el, n.props, w, m) : null) ?? rest();
  }

  private viewOf(id: string): catalog.View {
    let v = this.catalogViews.get(id);
    if (!v) this.catalogViews.set(id, (v = {}));
    return v;
  }

  /**
   * The surfaces attached at `place` (decision 0124 §3), each bound with `site`
   * at `/site` and drawn under a `⎿` label naming its mod, as ratatui's
   * `attached_lines`; an `after.tool` one only under the tools its `match` names.
   */
  private attached(doc: UiDoc, place: "after.tool" | "after.message", site: Record<string, unknown>, w: number, m: boolean): Line[] {
    const tool = typeof site["tool"] === "string" ? (site["tool"] as string) : "";
    const out: Line[] = [];
    for (const [id, p] of Object.entries(doc.placed ?? {})) {
      if (p.placement !== place) continue;
      if (place === "after.tool" && p.match != null && !from.toolMatches(p.match, tool)) continue;
      const n = doc.nodes[id];
      if (n?.type !== "component") continue;
      const d = dataAt(this.store, n.data);
      const values = { ...(d !== null && typeof d === "object" && !Array.isArray(d) ? d : {}), site } as Parameters<typeof catalog.bound>[2];
      const b = catalog.bound(doc, n.component, values, this.now);
      if (b.k !== "node") continue;
      const label = p.title ?? n.component.replace(/^ext:/, "").split(/[.#]/)[0]!;
      catalog.draw(b.node, {}, false, Math.max(w - 4, 1), m).forEach((row, i) => {
        const line: Line = [t(i === 0 ? "  ⎿ " : "    ", "dd"), ...row];
        if (i === 0) line.push(t(`  ${label}`, "dd"));
        out.push(hfit(line, w));
      });
    }
    return out;
  }

  /** A component node, bound to its data (plan 42 W4.1). */
  private boundAt(doc: UiDoc, id: string): catalog.Bound | null {
    const n = doc.nodes[id];
    if (n?.type !== "component") return null;
    // What was typed into its inputs, laid over the model (decision 0122 §4).
    return catalog.bound(doc, n.component, catalog.overlay(dataAt(this.store, n.data), this.viewOf(id)), this.now);
  }

  /** A component node's rows; the one with the keys draws its focus. */
  private componentRows(doc: UiDoc, id: string, w: number, m: boolean): Line[] {
    const n = doc.nodes[id];
    const b = this.boundAt(doc, id);
    if (!b || n?.type !== "component") return [];
    return catalog.componentLines(b, n.component, this.viewOf(id), this.focusedComponent()?.[0] === id, w, m);
  }

  /** The component with the keys: the first one in the focused pane, bound. */
  private focusedComponent(): [string, catalog.Node] | null {
    const doc = this.doc();
    if (!doc || this.paneFocus === null) return null;
    const ids = this.paneIds[this.paneFocus];
    // A pane of tabs: the shown tab's surface has the keys.
    const shown = ids.length > 1 ? [ids[Math.min(this.paneTab[this.paneFocus], ids.length - 1)]!] : ids;
    for (const id of shown) {
      const b = this.boundAt(doc, id);
      if (b?.k === "node") return [id, b.node];
    }
    return null;
  }

  /**
   * A key for the focused component (board H2-38): Tab / Shift+Tab between its
   * controls, ↑↓ / j k move, ←→ / h l switch tabs, Enter activates, Space
   * presses or toggles. Only a committed action leaves, as `ui.intent`; what
   * it does not take falls through to the pane's own keys.
   */
  private componentKey(k: Key): Out[] | null {
    const c = this.focusedComponent();
    if (!c) return null;
    const plainKey = !k.ctrl;
    const ch = k.code === "char" && plainKey ? k.ch : undefined;
    // Typing (plan 42 audit): characters are text, Enter is the prompt's
    // submit chord, Shift+Enter a newline. Esc and Backspace go to the
    // component first: it passes them on when not typing, so Esc leaves
    // typing before it dismisses.
    const typing = catalog.typing(this.viewOf(c[0]));
    const ck: catalog.CKey | null =
      ch !== undefined && typing
        ? { ch }
        : k.code === "enter" && typing
          ? k.shift
            ? "enter"
            : "submit"
          : k.code === "esc"
            ? "esc"
            : k.code === "backspace"
              ? "backspace"
              : this.navKey(k, ch);
    if (ck === null) return null;
    const r = catalog.key(c[1], this.viewOf(c[0]), ck);
    if (r.k === "pass") return null;
    if (r.k === "moved") return [];
    // A press is resolved here, against the model with what was typed laid over it.
    const doc = this.doc();
    const n = doc?.nodes[c[0]];
    const p =
      doc && n?.type === "component"
        ? catalog.press(doc, n.component, catalog.overlay(dataAt(this.store, n.data), this.viewOf(c[0])), r.action, r.value, this.now)
        : { action: r.action, value: r.value };
    return [{ t: "ui", node: c[0], action: p.action, value: p.value }];
  }

  /** A component's moving keys; any other character may start typing into the focused input. */
  private navKey(k: Key, ch: string | undefined): catalog.CKey | null {
    const plainKey = !k.ctrl;
    return k.code === "up" || ch === "k"
        ? "up"
        : k.code === "down" || ch === "j"
          ? "down"
          : k.code === "left" || ch === "h"
            ? "left"
            : k.code === "right" || ch === "l"
              ? "right"
              : ch === " "
                ? "space"
                : k.code === "enter" && plainKey
                  ? "enter"
                  : k.code === "tab"
                    ? k.shift
                      ? "backtab"
                      : "tab"
                    : ch !== undefined
                      ? { ch }
                      : null;
  }

  /** The `ctrl+p` list: each pane that holds a mod, whether it shows, its mods' titles (as ratatui's `pane_toggles`). */
  paneToggles(doc: UiDoc): open.PaneToggle[] {
    const pl = this.placedViews(doc, false);
    return (["left", "right"] as const)
      .filter((side) => pl[side].length > 0)
      .map((side) => ({ side, shown: !this.panesHidden[side], names: pl[side].map((v) => v.placed.title ?? v.node).join(" · ") }));
  }

  /** What is placed in the panes and the band (decision 0087): `hidden` is not drawn, and neither is an empty placement. */
  placedViews(doc: UiDoc, hide = true): { left: open.PlacedView[]; right: open.PlacedView[]; band: open.PlacedView[] } {
    const view = (id: string): open.PlacedView | null => {
      const placed = doc.placed?.[id];
      const node = doc.nodes[id];
      if (!placed || placed.placement === "hidden" || this.dismissed.has(id)) return null;
      const surface =
        node?.type === "surface"
          ? (node.surface as Surface)
          : node?.type === "component"
            ? { id, kind: { t: "custom" as const, kind: COMPONENT_KIND, payload: { node: id } } }
            : null;
      return { node: id, placed, surface };
    };
    const ids = (xs: string[] | undefined) => (xs ?? []).map(view).filter((v): v is open.PlacedView => v !== null);
    const root = doc.nodes[doc.root];
    const layout = root?.type === "layout" ? root : null;
    // A pane hidden with ctrl+p gives its width to the thread.
    const pane = (side: "left" | "right") => (hide && this.panesHidden[side] ? [] : ids(layout?.[side]));
    return { left: pane("left"), right: pane("right"), band: ids(nodeOf(doc, "dock")?.band) };
  }

  /**
   * Open or fold the last expandable item in the thread: a tool call's line, an
   * agent's result, or reasoning — whichever comes last (decision 0024). In a
   * turn the calls and results follow its reasoning, so the newest turn's last
   * one of those wins, else its reasoning. `false` when there is none.
   */
  toggleNewestFold(): boolean {
    // A compaction marker no turn has come after: it is the newest thing.
    const doc = this.store.ui();
    const marker = doc ? from.newestMarker(doc, this.store.state().turns) : null;
    if (marker !== null) {
      this.toggleFold(marker);
      return true;
    }
    for (const turn of [...this.store.state().turns].reverse()) {
      const block = [...turn.surfaces].reverse().find((s) => foldable(s.kind));
      if (block) {
        this.toggleFold(block.id);
        return true;
      }
      if (turn.reasoning) {
        this.toggleThought(turn.id);
        return true;
      }
    }
    return false;
  }

  /** Open or fold one block, by the surface its fold is kept under. */
  toggleFold(id: string): void {
    if (!this.expandedTools.delete(id)) this.expandedTools.add(id);
    this.rowCache.clear();
  }

  /** Whether a block is open. */
  isOpen(id: string): boolean {
    return this.expandedTools.has(id);
  }

  /** A left click at a cell (0-based): the scrollbar jumps there and a held button drags; a block's header opens or folds it. `true` when taken. */
  click(col: number, row: number): boolean {
    const bar = this.bar;
    if (bar && bar.scrollable && col === bar.x && row >= bar.y && row < bar.y + bar.th) {
      this.barDrag = true;
      this.barTo(row - bar.y);
      return true;
    }
    const fold = this.foldRows.find(([y]) => y === row);
    if (fold) {
      this.toggleFold(fold[1]);
      return true;
    }
    return false;
  }

  /** A left click, and what it sends: on a running task's `✕` in the tasks list, the stop (decision 0027); anywhere else what `click` does. */
  clickAt(col: number, row: number): Out[] {
    const hit = this.stopRows.find(([y, x]) => y === row && col >= x - 1 && col <= x + 1);
    if (hit) return [stopTask(hit[2])];
    // A click on the task indicator opens the list (decision 0031 §3).
    const ind = this.indicatorAt;
    if (ind && ind[0] === row && col >= ind[1] && col < ind[1] + ind[2]) return this.openTasksList();
    this.click(col, row);
    return [];
  }

  /** The button moved while held: a drag that began on the scrollbar follows the pointer, clamped to the bar. */
  drag(_col: number, row: number): void {
    const bar = this.bar;
    if (!this.barDrag || !bar) return;
    this.barTo(Math.min(Math.max(row, bar.y), bar.y + bar.th - 1) - bar.y);
  }

  /** The button came up: a drag ends. */
  release(): void {
    this.barDrag = false;
  }

  /** Scroll so the thumb sits at `row` of the bar. Following the bottom, the height is not known yet: scroll one row to learn it, and the draw that learns it lands the jump. */
  private barTo(row: number): void {
    this.barJump = row;
    if (this.scroll === 0) this.scroll = 1;
  }

  /** Toggle one turn's reasoning open or folded. */
  toggleThought(id: string): void {
    if (!this.openThoughts.delete(id)) this.openThoughts.add(id);
    this.rowCache.clear();
  }

  scrollBy(rows: number): void {
    this.scroll = Math.max(0, this.scroll + rows);
  }

  follow(): void {
    this.scroll = 0;
    this.lastTotal = null;
  }

  private commands(): { name: string; args?: string; summary?: string }[] {
    return this.inputNode()?.commands ?? [];
  }

  /** The host's commands and this client's own (`/theme`, `/cost`). */
  private allCommands(): { name: string; args?: string; summary?: string }[] {
    const all = [...this.commands()];
    for (const [name, summary] of [
      ["/theme", "pick a theme · previews as you move"],
      ["/cost", "tokens and cost, per turn"],
    ] as const) {
      if (!all.some((c) => c.name === name)) all.push({ name, args: "", summary });
    }
    // Alphabetical. A command sorts before the longer ones it leads
    // (`/agents` before `/agents create`), so typing it whole and pressing
    // enter runs it.
    return all.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  }

  /** The palette's entries that match what is typed, grouped: commands, then settings. */
  private paletteEntries(query: string): PaletteEntry[] {
    const q = query.toLowerCase();
    const out: PaletteEntry[] = this.allCommands()
      .filter((c) => c.name.startsWith("/"))
      .map((c) => ({
        group: "commands",
        label: c.name,
        detail: c.summary ?? "",
        line: (c.args ?? "") === "" ? c.name : `${c.name} `,
        runs: (c.args ?? "") === "",
      }));
    out.push({ group: "settings", label: "ui.theme", detail: this.kind, line: "/theme", runs: true });
    out.push({ group: "settings", label: "keys", detail: "? on an empty input", line: "?", runs: true });
    return out.filter((e) => q === "" || e.label.toLowerCase().includes(q) || e.detail.toLowerCase().includes(q));
  }

  /** The history entry ctrl+r lands on: the `back`-th newest containing the query, and `k of n`. */
  private historyMatch(query: string, back: number): [string, string] {
    const q = query.toLowerCase();
    const hits = [...this.history].reverse().filter((h) => h.toLowerCase().includes(q));
    if (hits.length === 0) return ["", "0 of 0"];
    const k = Math.min(back, hits.length - 1);
    return [hits[k]!, `${k + 1} of ${hits.length}`];
  }

  private screenKey(k: Key): Out[] | null {
    const ctrlC = k.ctrl === true && k.ch === "c";
    // ctrl+c again within two seconds quits, whatever is going on (a run is
    // stopped first); the first press still stops, clears, denies or closes,
    // and arms (element L1·11).
    if (ctrlC) {
      if (this.armedAt !== null && this.now - this.armedAt < 2000) {
        this.running = false;
        return this.busy() ? [{ t: "cancel" }, { t: "exit" }] : [{ t: "exit" }];
      }
      this.armedAt = this.now;
      if (!this.busy() && this.text === "" && !this.prompt() && !this.overlay) return [];
    } else {
      this.armedAt = null;
    }
    if (this.overlay) return this.overlayKey(k);
    const paned = this.paneKey(k);
    if (paned) return paned;
    // ctrl+k: the palette; ctrl+r: history, searched in the input.
    if (k.ctrl && k.ch === "k" && this.takesTyping()) {
      this.overlay = { t: "palette", query: "", at: 0 };
      return [];
    }
    // ctrl+p: show or hide each pane for this session (plan 50).
    if (k.ctrl && k.ch === "p" && this.takesTyping()) {
      this.overlay = { t: "panes", at: 0 };
      return [];
    }
    if (k.ctrl && k.ch === "r" && this.takesTyping() && this.history.length > 0) {
      this.overlay = { t: "history", query: "", back: 0 };
      return [];
    }
    // shift+tab cycles the permission mode where the policy has modes; this
    // one has only its default, and says so rather than pretend.
    if (k.code === "tab" && k.shift && this.takesTyping()) {
      this.toast("permission modes: only default is wired in this harness", "info");
      return [];
    }
    // The thread has the keys while scrolled: esc gives them back.
    if (this.threadFocus || this.scroll > 0) {
      if (k.code === "esc") {
        this.threadFocus = false;
        this.follow();
        return [];
      }
      if (k.code === "end") {
        this.follow();
        return [];
      }
      if (k.code === "up" && !k.ctrl && this.scroll > 0) {
        this.scrollBy(1);
        return [];
      }
      if (k.code === "down" && !k.ctrl && this.scroll > 0) {
        this.scrollBy(-1);
        if (this.scroll === 0) this.threadFocus = false;
        return [];
      }
    }
    // A selected message: its actions.
    if (this.selectedTurn !== null) {
      const at = this.selectedTurn;
      const turn = this.store.state().turns[at];
      const out: Out[] = [];
      if (k.code === "esc") this.selectedTurn = null;
      else if (k.code === "up") this.selectedTurn = this.promptedBefore(at) ?? at;
      else if (k.code === "down") this.selectedTurn = this.promptedAfter(at);
      else if (k.code === "char" && k.ch === "c") {
        const text = this.turnText(at);
        out.push({ t: "copy", text });
        const n = text.split("\n").length;
        this.toast(`copied ${n} line${n === 1 ? "" : "s"}`, "success");
        this.selectedTurn = null;
      } else if (k.code === "char" && k.ch === "e") {
        const line = turn ? this.echo(turn) : null;
        if (line !== null) this.text = line;
        this.selectedTurn = null;
      } else if (k.code === "char" && k.ch === "r") {
        const line = turn ? this.echo(turn) : null;
        this.selectedTurn = null;
        if (line !== null && !this.busy()) {
          this.typed.push(line);
          out.push({ t: "submit", text: line });
        }
      } else return [];
      this.rowCache.clear();
      return out;
    }
    // shift+↑ from the input selects the newest prompt (element L1·3).
    if (k.code === "up" && k.shift) {
      this.selectedTurn = this.promptedBefore(this.store.state().turns.length);
      this.rowCache.clear();
      return [];
    }
    // The slash popup's cursor.
    const n = this.slashMatches();
    if (n !== null) {
      switch (k.code) {
        case "up":
          this.slashAt = this.slashAt > 0 ? this.slashAt - 1 : Math.max(n - 1, 0);
          return [];
        case "down":
          this.slashAt = n === 0 ? 0 : (this.slashAt + 1) % n;
          return [];
        case "tab": {
          const name = this.slashPick();
          if (name !== null) this.text = `${name} `;
          this.slashAt = 0;
          return [];
        }
        case "enter":
          if (!k.shift) {
            const name = this.slashPick();
            if (name !== null) this.text = name;
            this.slashAt = 0;
          }
          break;
        case "esc":
          this.text = "";
          this.slashAt = 0;
          return [];
        default:
          this.slashAt = 0;
      }
    }
    // 1-9 on an empty input put the welcome's suggestion in it.
    if (k.code === "char" && !k.ctrl && k.ch && /^[1-9]$/.test(k.ch) && this.text === "" && this.takesTyping()) {
      const s = this.suggestion(Number(k.ch) - 1);
      if (s !== null) {
        this.text = s;
        return [];
      }
    }
    // `?` on an empty input: the key sheet.
    if (k.code === "char" && k.ch === "?" && this.text === "" && this.takesTyping()) {
      this.overlay = { t: "help", filter: "" };
      return [];
    }
    return null;
  }

  /** The welcome's `n`-th suggestion, while the welcome is in the thread. */
  private suggestion(n: number): string | null {
    const doc = this.doc();
    if (!doc) return null;
    for (const node of Object.values(doc.nodes)) {
      if (node.type !== "element" || node.el !== "firstrun") continue;
      const s = (node.props ?? {})["suggestions"];
      const x = Array.isArray(s) ? s[n] : undefined;
      if (typeof x === "string") return x;
    }
    return null;
  }

  /** Open the theme picker on the theme in use. */
  openThemePicker(): void {
    const at = Math.max(
      THEMES.findIndex(([id]) => id === this.kind),
      0,
    );
    this.overlay = { t: "theme", at, was: this.kind };
  }

  private overlayKey(k: Key): Out[] {
    const o = this.overlay!;
    if (k.code === "esc") {
      if (o.t === "theme") {
        this.kind = o.was;
        this.rowCache.clear();
      }
      this.overlay = null;
      return [];
    }
    const typed = k.code === "char" && !k.ctrl && k.ch !== undefined && !/[\u0000-\u001f]/.test(k.ch) ? k.ch : null;
    if (o.t === "help") {
      if (k.code === "char" && k.ch === "?" && o.filter === "") {
        this.overlay = null;
        return [];
      }
      if (typed !== null) this.overlay = { t: "help", filter: o.filter + typed };
      else if (k.code === "backspace") this.overlay = { t: "help", filter: o.filter.slice(0, -1) };
      return [];
    }
    if (o.t === "cost") return [];
    if (o.t === "panes") {
      const doc = this.doc();
      const rows = doc ? this.paneToggles(doc) : [];
      const n = rows.length;
      let at = o.at;
      if (k.code === "up") at = at > 0 ? at - 1 : Math.max(n - 1, 0);
      else if (k.code === "down") at = n === 0 ? 0 : (at + 1) % n;
      else if ((k.code === "char" && k.ch === " " && !k.ctrl) || k.code === "enter") {
        const row = rows[at];
        if (row) this.panesHidden[row.side] = !this.panesHidden[row.side];
      } else return [];
      this.overlay = { t: "panes", at };
      return [];
    }
    if (o.t === "history") {
      let { query, back } = o;
      if (k.code === "char" && k.ctrl && k.ch === "r") back += 1;
      else if (typed !== null) {
        query += typed;
        back = 0;
      } else if (k.code === "backspace") {
        query = query.slice(0, -1);
        back = 0;
      } else if (k.code === "enter") {
        const [entry] = this.historyMatch(query, back);
        this.overlay = null;
        if (entry !== "") this.text = entry;
        return [];
      }
      this.overlay = { t: "history", query, back };
      return [];
    }
    if (o.t === "palette") {
      let { query, at } = o;
      const n = this.paletteEntries(query).length;
      if (k.code === "up") at = at > 0 ? at - 1 : Math.max(n - 1, 0);
      else if (k.code === "down") at = n === 0 ? 0 : (at + 1) % n;
      else if (typed !== null) {
        query += typed;
        at = 0;
      } else if (k.code === "backspace") {
        query = query.slice(0, -1);
        at = 0;
      } else if (k.code === "enter") {
        const e = this.paletteEntries(query)[at];
        this.overlay = null;
        if (!e) return [];
        if (e.line === "?") this.overlay = { t: "help", filter: "" };
        else if (e.line === "/theme" && (e.group === "settings" || !this.hostRuns("/theme"))) this.openThemePicker();
        else if (e.runs) {
          this.text = e.line;
          return this.key({ code: "enter" });
        } else this.text = e.line;
        return [];
      }
      this.overlay = { t: "palette", query, at };
      return [];
    }
    const n = THEMES.length;
    let at = o.at;
    if (k.code === "up") at = at > 0 ? at - 1 : n - 1;
    else if (k.code === "down") at = (at + 1) % n;
    else if (k.code === "enter") {
      this.overlay = null;
      this.toast(`theme set to ${THEMES[at]![0]}`, "info");
      return [];
    } else return [];
    // The screen behind redraws in the highlighted theme.
    this.kind = themeNamed(THEMES[at]![0]) ?? o.was;
    this.rowCache.clear();
    this.overlay = { t: "theme", at, was: o.was };
    return [];
  }

  private toast(text: string, kind: string): void {
    this.toasts.push([text, kind, this.now]);
  }

  private slashMatches(): number | null {
    const text = this.text;
    if (!text.startsWith("/") || /\s/.test(text) || !this.takesTyping()) return null;
    // Every match: the popup scrolls to follow the cursor.
    return this.allCommands().filter((c) => c.name.startsWith(text)).length;
  }

  private slashPick(): string | null {
    return this.allCommands().filter((c) => c.name.startsWith(this.text))[this.slashAt]?.name ?? null;
  }

  private promptedBefore(at: number): number | null {
    const turns = this.store.state().turns;
    for (let i = Math.min(at, turns.length) - 1; i >= 0; i -= 1) {
      const e = this.echo(turns[i]!);
      if (e !== null && !e.startsWith("/")) return i;
    }
    return null;
  }

  private promptedAfter(at: number): number | null {
    const turns = this.store.state().turns;
    for (let i = at + 1; i < turns.length; i += 1) {
      const e = this.echo(turns[i]!);
      if (e !== null && !e.startsWith("/")) return i;
    }
    return null;
  }

  /** A turn's answer as plain text: what `c` copies. */
  private turnText(at: number): string {
    const turn = this.store.state().turns[at];
    if (!turn) return "";
    return turn.surfaces
      .flatMap((s) => (s.kind.t === "markdown" || s.kind.t === "text" ? [s.kind.value] : []))
      .join("\n\n");
  }

  private consentKey(p: PromptView, k: Key): Out[] {
    const deny: Out = { t: "consent", prompt: p.id, answer: "deny" };
    if (k.code === "esc" || (k.ctrl && k.ch === "c")) return [deny, { t: "cancel" }];
    // ^D leaves without answering: the host closes the run (decision 0028).
    if (k.ctrl && k.ch === "d") {
      this.running = false;
      return [{ t: "exit" }];
    }
    const answer = (a: ConsentAnswerKind): Out[] => {
      this.consentAt = 0;
      this.explain = false;
      return [{ t: "consent", prompt: p.id, answer: a }];
    };
    if (k.code === "char" && !k.ctrl) {
      // The design's keys (element L1·7): y once, a always (scoped), n deny.
      if (k.ch === "y") return answer("allow-once");
      if (k.ch === "a") return answer("allow-always");
      if (k.ch === "n") return answer("deny");
      if (k.ch === "d") return answer("deny-always");
      if (k.ch === "e") {
        this.explain = !this.explain;
        return [];
      }
    }
    if (k.code === "left") this.consentAt = this.consentAt > 0 ? this.consentAt - 1 : 4;
    else if (k.code === "right" || k.code === "tab") this.consentAt = (this.consentAt + 1) % 5;
    else if (k.code === "enter") {
      if (this.consentAt === 4) {
        this.explain = !this.explain;
        return [];
      }
      return answer(
        this.consentAt === 0 ? "allow-once" : this.consentAt === 1 ? "allow-always" : this.consentAt === 3 ? "deny-always" : "deny",
      );
    }
    // Anything else is swallowed; the bar is modal by design.
    return [];
  }

  private answerKey(k: Key): Out[] | null {
    this.syncAsking();
    const a = this.asking();
    if (!a) return null;
    const [id, s] = a;
    if (k.code === "esc") {
      this.text = "";
      return [{ t: "cancel" }];
    }
    const plainEnter = k.code === "enter" && !k.shift;
    if (s.kind.t === "question" && (s.kind.choices ?? []).length > 0) {
      const choices = s.kind.choices ?? [];
      const multi = s.kind.multi;
      // Space ticks a choice on a `many` question; Enter sends the ticked ones.
      if (multi && k.code === "char" && k.ch === " " && !k.ctrl) {
        const v = choices[this.askAt]?.value;
        if (v !== undefined) {
          if (this.picked.has(v)) this.picked.delete(v);
          else this.picked.add(v);
        }
        return [];
      }
      switch (k.code) {
        case "up":
          this.askAt = Math.max(this.askAt - 1, 0);
          return [];
        case "down":
          this.askAt = Math.min(this.askAt + 1, choices.length - 1);
          return [];
        case "enter": {
          const c = choices[this.askAt];
          if (!c) return [];
          if (!multi) return [{ t: "intent", surface: id, value: { choice: c.value } }];
          const ticked = choices.filter((x) => this.picked.has(x.value)).map((x) => x.value);
          return [{ t: "intent", surface: id, value: { choices: ticked.length > 0 ? ticked : [c.value] } }];
        }
        case "char":
          if (k.ctrl || !k.ch) return null;
          this.jump += k.ch.toLowerCase();
          this.jumpTo(choices);
          return [];
        case "backspace":
          this.jump = this.jump.slice(0, -1);
          this.jumpTo(choices);
          return [];
        default:
          return null;
      }
    }
    // A multiline `text` ask (decision 0083 §1): like the composer, Enter
    // sends and Shift+Enter (or Alt+Enter) adds a line.
    if (s.kind.t === "question" && this.multiline() && k.code === "enter" && k.shift) {
      this.put(insert(this.typedAt(), "\n"));
      return [];
    }
    if (s.kind.t === "question" && plainEnter) {
      const text = this.text.trim();
      this.text = "";
      if (text === "") return [];
      return [{ t: "intent", surface: id, value: { text } }];
    }
    if (s.kind.t === "form" && plainEnter) {
      const fields = s.kind.fields ?? [];
      const st: FormState = this.form?.id === id ? this.form : { id, at: 0, values: {} };
      this.form = null;
      const field = fields[st.at];
      if (!field) return [];
      const typed = this.text.trim();
      this.text = "";
      const value = typed === "" ? (field.default ?? "") : typed;
      if (field.required && value === "") {
        this.form = st;
        return [];
      }
      st.values[field.name] = value;
      st.at += 1;
      if (st.at < fields.length) {
        this.form = st;
        return [];
      }
      return [{ t: "intent", surface: id, value: st.values }];
    }
    return null;
  }

  private jumpTo(choices: { label: string; value: string }[]): void {
    if (this.jump === "") return;
    const at = choices.findIndex(
      (c) => c.label.toLowerCase().startsWith(this.jump) || c.value.toLowerCase().startsWith(this.jump),
    );
    if (at >= 0) this.askAt = at;
  }

  private nodeKey(k: Key): Out[] | null {
    const active = this.activeNode();
    if (!active) return null;
    const [id, n] = active;
    if (k.code === "esc") return [{ t: "cancel" }];
    if (n.type === "list" && n.action) {
      const enabled = n.items.filter((i) => !i.disabled).map((i) => i.value);
      if (enabled.length === 0) return null;
      const cur = this.nodeCursor.get(id) ?? n.selected ?? undefined;
      const at = cur !== undefined && enabled.includes(cur) ? cur : enabled[0]!;
      const pos = Math.max(enabled.indexOf(at), 0);
      if (k.code === "up" || k.code === "down") {
        const next = k.code === "up" ? (pos > 0 ? pos - 1 : enabled.length - 1) : (pos + 1) % enabled.length;
        this.nodeCursor.set(id, enabled[next]!);
        return [];
      }
      if (k.code === "enter") {
        this.nodeCursor.delete(id);
        return [{ t: "ui", node: id, action: n.action, value: at }];
      }
      return null;
    }
    if (n.type === "element") {
      const count = from.options(n.el, n.props ?? {});
      if (count === null) return null;
      const props = n.props ?? {};
      const sel = props["cursor"] ?? props["selected"];
      const cur = this.nodeCursor.get(id);
      const at0 = cur !== undefined && /^\d+$/.test(cur) ? Number(cur) : typeof sel === "number" ? sel : 0;
      const at = Math.min(at0, Math.max(count - 1, 0));
      const choose = (i: number): Out => ({ t: "ui", node: id, action: "choose", value: i });
      if (k.code === "up" || k.code === "down") {
        const next = k.code === "up" ? (at > 0 ? at - 1 : count - 1) : (at + 1) % count;
        this.nodeCursor.set(id, String(next));
        return [];
      }
      if (k.code === "enter") {
        this.nodeCursor.delete(id);
        return [choose(at)];
      }
      if (k.code === "char" && !k.ctrl && k.ch && /^[1-9]$/.test(k.ch)) {
        const i = Number(k.ch) - 1;
        if (i < count) {
          this.nodeCursor.delete(id);
          return [choose(i)];
        }
        return [];
      }
      return null;
    }
    if (n.type === "button" && k.code === "enter") return [{ t: "ui", node: id, action: n.action, value: null }];
    return null;
  }

  private composerKey(k: Key, busy: boolean): Out[] {
    if (k.ctrl) {
      if (k.ch === "c") {
        if (busy) return [{ t: "cancel" }];
        this.text = "";
        return [];
      }
      // ^D leaves; it does not cancel (decision 0028).
      if (k.ch === "d") {
        this.running = false;
        return [{ t: "exit" }];
      }
      // Ctrl edits only on a letter, ←→ and backspace; any other ctrl chord does nothing.
      if (!["char", "left", "right", "backspace", "delete"].includes(k.code)) return [];
    }
    switch (k.code) {
      case "char": {
        if (k.ctrl || k.alt) {
          // A chord is never text: ctrl+a/e/w/u and alt+b/f edit, the rest do nothing.
          this.put(edit(this.typedAt(), k));
          return [];
        }
        // A control character is a key, never text.
        const ch = (k.ch ?? "").replace(/[\u0000-\u0009\u000b\u000c\u000e-\u001f]/g, "");
        // A terminal that delivers what was typed and the Enter in one read
        // (ConPTY, a slow reader) sends `hello\r`: the break is the Enter.
        const brk = ch.search(/[\r\n]/);
        if (brk >= 0) {
          this.put(insert(this.typedAt(), ch.slice(0, brk)));
          return this.key({ code: "enter" });
        }
        this.put(insert(this.typedAt(), ch));
        if (this.text.trim() === "") this.kept = null;
        return [];
      }
      case "backspace":
      case "delete":
        this.put(edit(this.typedAt(), k));
        if (this.text.trim() === "") this.kept = null;
        return [];
      case "up":
      case "down": {
        // Between lines while there is one to go to; else history.
        const at = vertical(this.typedAt(), k.code === "up");
        if (at !== null) this.caret = at;
        else this.walk(k.code === "up");
        return [];
      }
      case "left":
      case "right":
      case "home":
      case "end":
        this.put(edit(this.typedAt(), k));
        return [];
      case "enter": {
        if (k.shift) {
          this.put(insert(this.typedAt(), "\n"));
          return [];
        }
        const text = this.text;
        this.text = "";
        this.browsing = null;
        if (text.trim() === "") return [];
        const line = text.trim();
        const secret = this.inputNode()?.mode === "secret";
        if (!secret) this.remember(text);
        const parsed = secret ? ({ kind: "message", text: line } as const) : parseLine(line);
        let out: Out;
        if (parsed.kind === "command") {
          if (parsed.name === "quit" || parsed.name === "exit") {
            this.running = false;
            return [{ t: "exit" }];
          }
          // `/theme` is this client's: the palette is view state — unless an
          // extension registered it, and the host runs it (decision 0015).
          if (parsed.name === "theme" && !this.hostRuns("/theme")) {
            this.openThemePicker();
            return [];
          }
          if (parsed.name === "cost" && !this.hostRuns("/cost")) {
            this.overlay = { t: "cost" };
            return [];
          }
          out = parsed.args !== undefined ? { t: "command", name: parsed.name, args: parsed.args } : { t: "command", name: parsed.name };
        } else out = { t: "submit", text: line };
        this.kept = null;
        // A prompt typed while the run works steers it: the host folds it into
        // the agent's next step and draws `↳ steer: …` where it landed.
        // In an agent's view typing goes to that agent (decision 0031 §4): at
        // once, busy or not, and not echoed in main's thread — the host puts it
        // in the agent's inbox and its view shows it.
        if (out.t === "submit" && this.agentView() !== null) return [out];
        if (this.inTurn() && this.queued.length === 0 && out.t === "submit" && this.steerable()) return [out];
        // `/tasks` is host chrome, not a run (decision 0027): it goes at once,
        // busy or not, and echoes nothing.
        // `/ps` and bare `/extensions` are host screens too: kept as an echo, the
        // line waited for a run that never came, and the input said "Turn running".
        if (
          out.t === "command" &&
          (out.name === "tasks" ||
            out.name.startsWith("tasks ") ||
            out.name === "ps" ||
            (out.name === "extensions" && out.args == null))
        )
          return [out];
        // A command typed while something runs waits its turn.
        if (this.inTurn() || this.queued.length > 0) {
          this.queued.push([out, line]);
          return [];
        }
        this.typed.push(line);
        return [out];
      }
      default:
        return [];
    }
  }

  private typedAt(): { text: string; at: number } {
    return { text: this.typedText, at: this.caret };
  }

  private put(t: { text: string; at: number } | null): void {
    if (t === null) return;
    this.typedText = t.text;
    this.caret = t.at;
  }

  private walk(back: boolean): void {
    this.historyReady();
    if (this.history.length === 0) return;
    let next: number | null;
    if (this.browsing === null) {
      if (!back) return;
      this.stashed = this.text;
      next = this.history.length - 1;
    } else if (back) next = Math.max(this.browsing - 1, 0);
    else next = this.browsing + 1 < this.history.length ? this.browsing + 1 : null;
    this.browsing = next;
    this.text = next === null ? this.stashed : this.history[next]!;
  }

  // ── Views ──────────────────────────────────────────────────────────────────

  private bannerView(doc: UiDoc): el.chrome.BannerView | null {
    const b = nodeOf(doc, "banner");
    if (!b) return null;
    const model = b.model ?? null;
    const split = model?.indexOf(" · ") ?? -1;
    const bare = model === null ? null : split >= 0 ? model.slice(split + 3) : model;
    const prov = b.provider ?? (model !== null && split >= 0 ? model.slice(0, split) : null);
    return {
      harness: b.harness ?? b.name.toLowerCase(),
      version: b.version,
      path: tilde(b.workspace),
      branch: b.branch ?? null,
      trusted: b.trusted,
      model: bare,
      provider: prov,
      state: b.state ?? "idle",
      error: b.error ?? null,
      client: "ink",
    };
  }

  private statusView(doc: UiDoc): el.chrome.StatusView | null {
    if (this.store.state().turns.every((t) => t.id === DETACHED_TURN)) return null;
    const s = nodeOf(doc, "status");
    if (!s) return null;
    const state: AgentState = s.state;
    const age = Math.max(this.now - this.statusAt, 0);
    const running = state === "loading" || state === "thinking" || state === "executing" || state === "waiting";
    const elapsed = running
      ? from.took(age)
      : state === "idle"
        ? age < 60_000
          ? "just now"
          : `${from.took(age)} ago`
        : this.endedAt !== null
          ? from.took(Math.max(this.endedAt - this.startedMs, 0))
          : from.took(age);
    const title = state === "idle" ? "Ready" : capitalise(s.title);
    const detail = s.detail ?? (state === "idle" ? "type a prompt · / commands" : "");
    const tokens =
      running && s.tokens_in != null && s.tokens_out != null ? `↑ ${from.kilo(s.tokens_in)}  ↓ ${from.kilo(s.tokens_out)}` : null;
    return { state, title, elapsed, detail, tokens };
  }

  private thingRows(doc: UiDoc, thing: Thing, cw: number, hidden: string | null): Line[] {
    const m = this.mono();
    switch (thing.k) {
      case "banner": {
        const b = this.bannerView(doc);
        if (!b) return [];
        const rows: Line[] = [];
        for (const i of soft(() => el.chrome.banner(b, cw, m))) {
          if (i.k === "blk") {
            // The pixel logo beside the facts: a marker the painter fills
            // with the state's animated mark, row by row.
            const h = i.blk.h ?? 1;
            const fill = i.blk.fill.k === "pixel" ? i.blk.fill : { anim: "orrery", state: "idle" };
            for (let r = 0; r < h; r += 1) {
              rows.push([t(" ".repeat(i.blk.w), `${PIXEL}${fill.anim}:${fill.state}:${r}:${h}`), ...(i.blk.lines[r] ?? [])]);
            }
          } else if (i.k === "line") rows.push(...flow(i.line, cw));
          else rows.push([]);
        }
        rows.push([]);
        return rows;
      }
      case "turn": {
        const turn = withSegments(this.store.state().turns[thing.at]!, this.store);
        const open = this.openThoughts.has(turn.id);
        const selected = this.selectedTurn === thing.at;
        // A tool line cleared later changes a settled turn's rows.
        const cleared = turn.surfaces.reduce((n, s) => n + (s.note?.kind === "cleared" ? 1 : 0), 0);
        const key = `${turn.id}|${cw}|${open}|${selected}|${m}|${cleared}`;
        const stable = turn.settled && (hidden === null || !turn.surfaces.some((s) => s.id === hidden));
        const hit = stable ? this.rowCache.get(key) : undefined;
        if (hit) return hit;
        const echo = this.echo(turn);
        const expanded = this.expandedTools;
        const rows = soft(() =>
          from.turn(
            turn,
            {
              echo,
              foldOpen: open,
              nowMs: this.now,
              meta: doc.turns?.[turn.id] ?? null,
              hidden,
              local: (id) => ({ expanded: expanded.has(id), dur: this.toolDur(id) }),
              selected,
              outcome: echo !== null && !echo.startsWith("/"),
              attach: (place, site) => this.attached(doc, place, site, cw, m),
            },
            cw,
            m,
          ),
        );
        if (rows.length === 0) return rows;
        rows.push([]);
        if (stable) {
          if (this.rowCache.size > 4096) this.rowCache.clear();
          this.rowCache.set(key, rows);
        }
        return rows;
      }
      case "notice": {
        const n = doc.nodes[thing.id];
        const cursor = this.nodeCursor.get(thing.id) ?? null;
        const rows = n?.type === "element" && from.isMarker(n.el, n.props) ? from.notice(doc, thing.id, cursor, this.expandedTools.has(thing.id), cw, m) : this.anyNode(doc, thing.id, cursor, cw, m);
        if (rows.length > 0) rows.push([]);
        return rows;
      }
      case "view": {
        const rows = soft(() => el.agent.agentViewBody(thing.props, cw, m));
        rows.push([]);
        return rows;
      }
      case "pin": {
        const v = this.statusView(doc);
        return v ? linesOf(soft(() => el.chrome.status(v, cw, m))) : [];
      }
      case "queue": {
        const items: el.chrome.QueueItem[] =
          this.kept !== null
            ? [{ text: `${this.kept} · enter to send`, state: "kept" }]
            : this.queued.map(([, line]) => ({ text: line, state: "queued" }));
        if (items.length === 0) return [];
        return linesOf(soft(() => el.chrome.queue({ items, selected: null, note: null }, cw, m)));
      }
    }
  }

  private things(doc: UiDoc, docked: string | null): Thing[] {
    // An agent's view covers main's whole thread (decision 0031 §4).
    const props = this.agentView();
    if (props !== null) return [{ k: "view", props }];
    const out: Thing[] = [{ k: "banner" }];
    this.store.state().turns.forEach((turn, at) => {
      if (turn.id === DETACHED_TURN && turn.surfaces.length === 0) return;
      out.push({ k: "turn", at });
    });
    for (const id of nodeOf(doc, "thread")?.children ?? []) if (id !== docked) out.push({ k: "notice", id });
    out.push({ k: "pin" }, { k: "queue" });
    return out;
  }

  /** The dock's rows, the surface it took from the thread, and the node it took. */
  private dockRows(doc: UiDoc, w: number): [Line[], string | null, string | null] {
    const m = this.mono();
    if (!this.hasDock(doc)) return [[], null, null];
    const view = this.askingView();
    if (view) {
      const surface = asSurface(view);
      const title0 = surface.kind.t === "stack" ? (surface.kind.title ?? null) : null;
      const children = surface.kind.t === "stack" ? (surface.kind.children ?? []) : [surface];
      const asked = [...children].reverse().find((c) => c.kind.t === "question" || c.kind.t === "form");
      // Untitled, the question itself heads the dock.
      const untitled = title0 === null;
      const [title, step] = splitStep(title0 ?? "");
      const dv: el.chrome.DockView = { title, step, state: "asking", prompt: "", items: [], selected: 0, busy: null, note: null, error: null, summary: null, form: null };
      const k: SurfaceKind | undefined = asked?.kind;
      if (k?.t === "question") {
        // A confirm's detail rides on the prompt's second line (decision 0083 §1).
        const nl = k.prompt.indexOf("\n");
        if (untitled && nl >= 0) {
          dv.title = k.prompt.slice(0, nl);
          dv.prompt = k.prompt.slice(nl + 1);
        } else if (untitled) dv.title = k.prompt;
        else dv.prompt = k.prompt;
        const tick = (v: string) => (k.multi ? (this.picked.has(v) ? (m ? "[x] " : "◉ ") : m ? "[ ] " : "○ ") : "");
        dv.items = (k.choices ?? []).map((c) => ({ label: `${tick(c.value)}${c.label}`, detail: k.default === c.value ? "default" : "" }));
        dv.selected = this.askAt;
      } else if (k?.t === "form" && (k.fields ?? []).length > 1) {
        const fields = k.fields ?? [];
        const at = this.form?.at ?? 0;
        const fv = from.formView(fields, k.submit, { field: [at, this.text] });
        if (this.form) {
          fields.forEach((f, i) => {
            const v = this.form!.values[f.name];
            if (v !== undefined) fv.fields[i]!.value = v;
          });
        }
        dv.form = fv;
      }
      const rows = linesOf(soft(() => el.chrome.dock(dv, w, m)));
      // What the flow says before asking (the files a trust prompt is about)
      // goes under the rule, above the question.
      const extra = children
        .filter((c) => c.kind.t !== "question" && c.kind.t !== "form")
        .flatMap((c) => from.surfaceLines(c, {}, Math.max(w - 2, 0), m))
        .map((l): Line => [sp(2), ...l]);
      if (extra.length > 0 && rows.length > 0) rows.splice(1, 0, ...extra);
      return [rows, view.id, null];
    }
    // Asked on another connection: drawn, locked, with who is choosing (decision 0058).
    const theirs = this.openQuestion();
    const line = theirs ? choosingLine(theirs[0].requester, this.conn) : null;
    if (theirs && line !== null) {
      const [v, a] = theirs;
      const title = (v.kind.t === "stack" ? v.kind.title : null) ?? (a.kind.t === "question" ? a.kind.prompt : "");
      const prompt = a.kind.t === "question" && title !== a.kind.prompt ? a.kind.prompt : "";
      const dv: el.chrome.DockView = { title, state: "locked", prompt, note: line };
      return [linesOf(soft(() => el.chrome.dock(dv, w, m))), v.id, null];
    }
    const ids = [...this.dockChildren(doc)];
    const overlaid = nodeOf(doc, "overlay")?.children ?? [];
    // The node the host waits on comes into the dock, unless the overlay draws it.
    const act = this.activeNode();
    const active = act && !overlaid.includes(act[0]) ? act[0] : null;
    if (active !== null && !ids.includes(active)) ids.push(active);
    const rows: Line[] = [];
    for (const id of ids) {
      const body = this.nodeRows(doc, id, this.listCursor(doc, id), w, m);
      const isElement = doc.nodes[id]?.type === "element";
      if (!isElement && rows.length === 0) rows.push(rule(w, null, null, "ac", "─"));
      rows.push(...body);
    }
    return [rows, null, active];
  }

  private consentRows(w: number): Line[] {
    const p = this.prompt();
    if (!p) return [];
    // The tool the request is for is the call waiting on it: the newest
    // running one. The reason is the command, in the policy's words.
    const live = this.store.live();
    const runningCall = live
      ? [...live.surfaces]
          .reverse()
          .find((s) => (s.status == null || s.status === "running" || s.status === "pending") && s.kind.t === "stack" && s.kind.title != null)
      : undefined;
    const [tool, command] =
      runningCall && runningCall.kind.t === "stack" ? [runningCall.kind.title as string, p.reason] : splitReason(p.reason);
    const banner = this.doc() ? nodeOf(this.doc()!, "banner") : null;
    const queued = this.store
      .state()
      .turns.flatMap((x) => x.prompts)
      .filter((q) => q.resolved === null).length;
    const v: el.chrome.ConsentView = {
      tool,
      command,
      detail: this.explain ? p.reason : tilde(banner?.workspace ?? ""),
      choices: [
        { key: "y", label: "allow once" },
        { key: "a", label: "allow always" },
        { key: "n", label: "deny" },
        { key: "d", label: "deny always" },
        { key: "e", label: "explain" },
      ],
      state: "asking",
      selected: this.consentAt,
      seconds: Math.ceil(Math.max(p.deadline_ms - (this.now - (this.raised.get(p.id) ?? this.now)), 0) / 1000),
      queued: Math.max(queued - 1, 0),
    };
    return linesOf(soft(() => el.chrome.consent(v, w, this.mono())));
  }

  private answeringSecret(): boolean {
    const a = this.asking();
    if (!a || a[1].kind.t !== "form") return false;
    const f = (a[1].kind.fields ?? [])[this.form?.at ?? 0];
    return f?.kind.t === "secret";
  }

  private inputWords(): [string | null, string | null] {
    const n = this.inputNode();
    const a = this.asking();
    let field: string | null = null;
    if (a && a[1].kind.t === "form" && (a[1].kind.fields ?? []).length > 1) {
      field = (a[1].kind.fields ?? [])[this.form?.at ?? 0]?.label ?? null;
    }
    return [field ?? n?.label ?? null, n?.hint ?? null];
  }

  /** The input's view model: the host's label, hint and mode, and what is typed here. */
  inputView(consent: boolean): el.chrome.InputView {
    const node = this.inputNode();
    const [label, hint0] = this.inputWords();
    const secret = this.answeringSecret() || (this.asking() === null && node?.mode === "secret");
    const disabled = consent || node?.mode === "disabled";
    const lines = this.text.split("\n");
    const busy = this.busy();
    const p = node?.placeholder;
    const placeholder = consent
      ? "answer the consent bar above to continue"
      : p !== undefined && p !== PROMPT
        ? p
        : busy && this.asking() === null
          ? this.steerable()
            ? "Turn running · enter steers"
            : "Turn running · enter queues"
          : "Ask anything · / commands";
    const busyHint = this.steerable() ? "enter steer|esc stop" : "enter queue|esc stop";
    const hint = (hint0 ?? (busy && this.asking() === null ? busyHint : "enter send|shift+enter newline|↑ history")).replace(/ · /g, "|");
    return {
      focus: !this.threadFocus && this.overlay === null && !consent,
      disabled,
      label: consent ? null : label,
      text: lines.length <= 1 && this.text !== "" ? this.text : null,
      secret,
      lines: lines.length > 1 ? lines.slice(Math.max(lines.length - 6, 0)) : null,
      placeholder,
      hint,
      error: this.inputError,
      chip: null,
      vim: null,
    };
  }

  private slashView(): el.chrome.SlashView | null {
    const text = this.text;
    if (!text.startsWith("/") || /\s/.test(text) || this.overlay !== null || this.threadFocus) return null;
    const items: el.chrome.CmdItem[] = this.allCommands()
      .filter((c) => c.name.startsWith("/"))
      .map((c) => ({ name: c.name, usage: c.args ?? "", desc: c.summary ?? "", disabled: false, when: "", when_short: "" }));
    const n = items.filter((c) => c.name.startsWith(text)).length;
    return { query: text, items, selected: Math.min(this.slashAt, Math.max(n - 1, 0)), state: "ready", error: null, loading: null, shell: null };
  }

  /** The key hints of whatever has focus, for the footer. */
  private focusHints(consent: boolean, docked: boolean): string {
    switch (this.overlay?.t) {
      case "help":
        return "type filter|esc close";
      case "theme":
        return "↑↓ preview|enter keep|esc restore";
      case "palette":
        return "type filter|↑↓ move|enter run|esc close";
      case "cost":
        return "esc close";
      case "history":
        return "ctrl+r older|enter use|esc cancel";
      case "panes":
        return "↑↓ move|space show/hide|esc close";
      default:
    }
    if (consent) return "y allow|a always|n deny|d never|esc deny & stop";
    if (this.paneFocus !== null) return "esc close|F6 next|↑↓ scroll";
    if (this.threadFocus || this.scroll > 0) return "pgup/pgdn scroll|end follow|esc input";
    if (this.selectedTurn !== null) return "c copy|r retry|e edit|esc";
    const tasks = this.tasksNode();
    if (tasks) {
      if (tasks[1].length === 0) return "esc close";
      return tasks[1].some(([, st]) => st === "running") ? "↑↓ move|enter view|x stop|esc close" : "↑↓ move|enter view|esc close";
    }
    if (this.switcherCursor() !== null) return "←→ move|enter switch|↑ back|esc input";
    if (this.indicatorFocused()) return this.views()[0].length > 1 ? "enter tasks|↓ views|↑ input" : "enter tasks|↑ input";
    if (docked) {
      const a = this.asking();
      const k = a?.[1].kind;
      if (k?.t === "question" && (k.choices ?? []).length === 0) {
        return this.multiline() ? "enter send|shift+enter new line|esc cancel" : "enter answer|esc cancel";
      }
      if (k?.t === "question" && k.multi) return "↑↓ move|space tick|enter send|esc cancel";
      if (k?.t === "form" && (k.fields ?? []).length > 1) return "enter next|esc cancel";
      if (k?.t === "form") return "enter save|esc cancel";
      return "↑↓ move|enter choose|esc cancel";
    }
    if (this.busy()) return `esc stop|ctrl+c interrupt${this.hasThought() ? "|ctrl+o thinking" : ""}`;
    // A bound key (decision 0083 §4) follows the host's hint as `<key> <ext>: <rest>`, last so it drops first.
    const bound = this.store
      .keys()
      .filter((b) => !RESERVED.has(b.key.toLowerCase().replace(/\s+/g, "")))
      .map((b) => `${b.key} ${b.command.replace(".", ": ")}`);
    if (bound.length > 0) return ["? keys", ...bound].join("|");
    return "? keys|/ commands";
  }

  private footerView(doc: UiDoc, consent: boolean, docked: boolean): el.chrome.FooterView {
    const f = nodeOf(doc, "footer");
    const banner = nodeOf(doc, "banner");
    const bm = banner?.model ?? null;
    const at = bm?.indexOf(" · ") ?? -1;
    const model = f?.model ?? (bm !== null ? (at >= 0 ? bm.slice(at + 3) : bm) : null);
    const ctx = f?.context;
    return {
      mode: f?.mode ?? "default",
      hints: this.focusHints(consent, docked),
      tokens: f?.tokens != null && f.tokens > 0 ? from.kilo(f.tokens) : null,
      cost: f?.micro_usd != null ? from.usd(f.micro_usd) : "$ —",
      model,
      model_error: f?.model_error ?? false,
      ctx: ctx != null && ctx.limit > 0 ? Math.min(Math.floor((ctx.used * 100) / ctx.limit), 100) : null,
      armed: this.armedAt !== null && this.now - this.armedAt < 2000,
      tasks: typeof f?.["tasks"] === "number" ? (f["tasks"] as number) : null,
      agents: typeof f?.["agents"] === "number" ? (f["agents"] as number) : null,
      indicator: this.indicatorFocused(),
      views: this.views()[0],
      view: this.views()[1],
      view_states: this.viewStates(),
      switcher: this.switcherCursor(),
    };
  }

  private overlayRows(doc: UiDoc, w: number, h: number): Line[] {
    const m = this.mono();
    const o = this.overlay;
    if (o?.t === "help") {
      const v: el.input.HelpView = {
        keys: KEYS.map(([key, action]) => ({ key, action, disabled: false })),
        filter: o.filter !== "" ? o.filter : null,
        note: null,
        visible: 10,
      };
      return linesOf(soft(() => el.input.help(v, w, m)));
    }
    if (o?.t === "history") return [];
    if (o?.t === "palette") {
      const entries = this.paletteEntries(o.query);
      const groups: el.input.PaletteGroup[] = [];
      for (const e of entries) {
        if (groups[groups.length - 1]?.label !== e.group) groups.push({ label: e.group, items: [], loading: null, error: null });
        groups[groups.length - 1]!.items!.push({ label: e.label, detail: e.detail, disabled: false });
      }
      const v: el.input.PaletteView = { query: o.query, groups, selected: entries[o.at]?.label ?? null };
      return linesOf(soft(() => el.input.palette(v, w, m)));
    }
    if (o?.t === "panes") return open.panesList(this.paneToggles(doc), o.at, w, m);
    if (o?.t === "cost") {
      const inner = linesOf(soft(() => el.context.cost(this.costView(doc), Math.max(w - 4, 0), m)));
      return boxed(inner, w, { t: [t("cost", "b")], r: [t("esc", "d")], c: m ? "i" : "ac", k: m ? "heavy" : "round" });
    }
    if (o?.t === "theme") {
      const v: el.sessions.ThemeView = { themes: THEMES.map(([id, label]) => ({ id, label })), selected: o.at, error: null };
      const rows: Line[] = [];
      for (const i of soft(() => el.sessions.theme(v, w, m))) {
        if (i.k === "line") rows.push(i.line);
        else if (i.k === "blk" && i.blk.fill.k === "preview") {
          const theme = i.blk.fill.theme;
          for (const l of linesOf(i.blk.fill.lines)) rows.push([t(`${PREVIEW}${theme}`, "preview"), ...l]);
        }
      }
      return rows;
    }
    const ov = nodeOf(doc, "overlay");
    if (!ov) return [];
    // An agent's view is not drawn over the thread's foot: it is the thread (decision 0031 §4).
    return (ov.children ?? [])
      .filter((id) => {
        const n = doc.nodes[id];
        return !(n?.type === "element" && n.el === "agentview");
      })
      .flatMap((id) => this.nodeRows(doc, id, this.nodeCursor.get(id) ?? null, w, m, h));
  }

  /** `/cost` from what the host counted per turn. */
  private costView(doc: UiDoc): el.context.CostView {
    const model = nodeOf(doc, "footer")?.model ?? "";
    const turns: el.content.CellV[][] = [];
    let tok = 0;
    let micro = 0;
    let priced = true;
    this.store.state().turns.forEach((x, i) => {
      const meta = doc.turns?.[x.id];
      const echo = meta?.echo;
      if (!meta || echo == null || echo.startsWith("/")) return;
      const tk = meta.tokens ?? 0;
      tok += tk;
      let cost: el.content.CellV;
      if (meta.micro_usd != null) {
        micro += meta.micro_usd;
        cost = from.usd(meta.micro_usd);
      } else {
        priced = false;
        cost = ["—", "d"];
      }
      turns.push([`${i + 1} ${echo}`, model, from.kilo(tk), cost]);
    });
    const total = micro === 0 && !priced ? "$ —" : `${priced ? "" : "≥ "}${from.usd(micro)}`;
    return {
      state: turns.length === 0 ? "empty" : "ready",
      models: [[model, "", from.kilo(tok), total]],
      turns,
      session: `${from.took(Math.max(this.now - (this.uiAt ?? this.now), 0))} · ${from.kilo(tok)} tok`,
      total,
      selected: null,
      warn: priced ? null : "The provider reports no price for some turns; their cost is left out.",
    };
  }

  /** What is printed to the normal screen on the way out (element L2·35). */
  exitSummary(w: number): Line[] {
    const doc = this.doc();
    const banner = doc ? this.bannerView(doc) : null;
    if (!doc || !banner) return [];
    const turns = this.store.state().turns.filter((x) => x.id !== DETACHED_TURN).length;
    const f = nodeOf(doc, "footer");
    const tokens = f?.tokens ?? null;
    const micro = f?.micro_usd ?? null;
    const cost =
      micro !== null && tokens !== null
        ? `${from.usd(micro)} · ${from.kilo(tokens)} tokens`
        : tokens !== null
          ? `$ — · ${from.kilo(tokens)} tokens`
          : "$ — · — tokens";
    const rows: [string, string][] = [
      ["duration", from.took(Math.max(this.now - (this.uiAt ?? this.now), 0))],
      ["cost", cost],
      ["turns", String(turns)],
    ];
    // The exact command that comes back to this session (decision 0019).
    const session = nodeOf(doc, "banner")?.session ?? null;
    const resume = session !== null ? `orrery --resume ${session}` : null;
    return linesOf(soft(() => el.feedback.exit({ harness: turns > 0 ? banner.harness : null, rows, resume, error: null }, w, this.mono())));
  }

  /** The screen as `h` rows of `w` cells. */
  draw(w: number, h: number): Line[] {
    const doc = this.doc();
    if (!doc) return [];
    // Text an extension staged goes in the composer once; the person sends it.
    const staged = nodeOf(doc, "input")?.staged;
    if (staged && staged.seq > this.stagedSeq) {
      this.stagedSeq = staged.seq;
      this.text = staged.text;
      // As ratatui's `set_text`: ↓ no longer walks back into history over it.
      this.browsing = null;
    }
    const m = this.mono();
    // Panes (decision 0087, W0.2): a column at 25% beside everything but the
    // footer, folded into a band row when it or the thread would be too narrow.
    const pl = this.placedViews(doc);
    const sides = (["left", "right"] as const).filter((x) => pl[x].length > 0);
    const folded = sides.length > 0 && open.panesFold(w, sides.length);
    const pw = sides.length > 0 && !folded ? open.paneWidth(w) : 0;
    this.paneSides = pw > 0 ? [...sides] : [];
    this.paneIds = { left: pl.left.map((v) => v.node), right: pl.right.map((v) => v.node) };
    if (this.paneFocus !== null && !this.paneSides.includes(this.paneFocus)) this.paneFocus = null;
    const fw = w;
    // From here, `w` is the thread column's width.
    w = pw > 0 ? w - sides.length * (pw + 1) : w;
    const ox = pl.left.length > 0 && pw > 0 ? pw + 1 : 0;
    const drawSurface: open.Draw = (s, sw) =>
      s.kind.t === "custom" && s.kind.kind === COMPONENT_KIND
        ? this.componentRows(doc, String(s.kind.payload["node"]), sw, m)
        : // A registered component draws its kind (decision 0093); else the shared renderer's fallback order.
          ((s.kind.t === "custom" ? componentLines(s.kind.kind, s.kind.payload, sw)?.map((l) => hfit(l, sw)) : null) ?? from.surfaceLines(s, {}, sw, m));
    const now = this.now;
    this.toasts = this.toasts.filter(([, , at]) => now - at < 3100);
    if (this.armedAt !== null && now - this.armedAt >= 2000) this.armedAt = null;
    const consent = this.prompt() !== null;
    const [dock, hidden, dockedNode] = this.dockRows(doc, w);
    // Keys go to the dock only when it asks something: a question, or the node
    // the host waits on. The tasks list takes its own keys (decision 0027).
    // Another connection's question is in the dock, but the keys are not.
    const docked = (hidden !== null && this.asking() !== null) || dockedNode !== null;
    const consentRows = this.consentRows(w);
    // Toasts: right-aligned on the rows above the input, three seconds, two at most.
    for (const [text, kind] of this.toasts.filter(([, , at]) => now - at < 3000).slice(-2)) {
      consentRows.push(el.feedback.toastLine({ kind, text }, w, m));
    }
    consentRows.push(...this.noticeRows(w, m));
    const sv = this.slashView();
    let inputRows: Line[];
    if (this.overlay?.t === "history") {
      const [entry, count] = this.historyMatch(this.overlay.query, this.overlay.back);
      const v: el.input.SearchView = { scope: "history", query: this.overlay.query, count, state: "ready", entry, rows: [], note: null, error: null };
      inputRows = linesOf(soft(() => el.input.search(v, w, m)));
    } else if (sv) inputRows = placeCaret(linesOf(soft(() => el.chrome.slash(sv, w, m))), this.text, this.caret);
    else inputRows = placeCaret(el.chrome.inputLines(this.inputView(consent), w, m), this.text, this.caret);
    const footer = el.chrome.footerLines(this.footerView(doc, consent, docked), fw, m);
    // Extensions' status segments (decision 0083 §3): dim, labelled, after the
    // host's own row, dropped from the right so the host's mode and model stay.
    const ext = extStatusRow(this.store.extStatus(), fw);
    if (ext !== "") footer.push([t(ext, "d")]);
    // The band: under the dock, right above the input; a folded pane is one of its rows.
    // A component in the band takes its first rows, then `+N more` (W0.2).
    const one = (r: open.BandRow): BandRows => ({ owner: r.owner, body: (iw) => [r.body(iw)] });
    const bandOf = (v: open.PlacedView): BandRows => {
      const k = v.surface?.kind;
      const live = v.placed.state !== "loading" && v.placed.state !== "stopped";
      if (!live || k?.t !== "custom" || k.kind !== COMPONENT_KIND) return one(open.bandRow(v, m, drawSurface));
      return { owner: open.ownerName(v.placed.owner), body: (iw) => componentBand(v.placed.title, (cw) => this.componentRows(doc, v.node, cw, m), iw) };
    };
    const band = bandLines([...(folded ? sides.map((x) => one(open.foldedRow(pl[x], m))) : []), ...pl.band.map(bandOf)], w);
    const own = this.sessionRows(w, h);

    // An agent's view pins its header over the thread (decision 0031 §4): the thread's rows start under it.
    const av = this.agentView();
    const head = av !== null ? el.agent.agentViewHead(av, w, m).slice(0, Math.max(h - 1, 0)) : [];
    const below = own.length + dock.length + band.length + consentRows.length + inputRows.length + footer.length + head.length;
    const th = Math.min(Math.max(h - below, 1), h);
    this.threadRows = th;
    // The overlay draws over the thread's rows: a list taller windows itself.
    const overlay = this.overlayRows(doc, w, th);

    // The thread: rows from the bottom up until the view, plus the offset, is full.
    const cw = Math.max(w - 1, 1);
    const things = this.things(doc, dockedNode);
    const count = this.store.state().turns.length;
    if (this.scroll === 0) {
      this.seenItems = count;
      this.newCount = 0;
    } else if (count > this.seenItems) {
      this.newCount += count - this.seenItems;
      this.seenItems = count;
    }
    // Which thing each walked row belongs to, for a click on a block's header.
    let owners: number[] = [];
    const walk = (need: number): [Line[], boolean] => {
      const picked: Line[][] = [];
      const who: number[][] = [];
      let filled = 0;
      let top = true;
      for (let i = things.length - 1; i >= 0; i -= 1) {
        const r = this.thingRows(doc, things[i]!, cw, hidden);
        filled += r.length;
        picked.push(r);
        who.push(r.map(() => i));
        if (filled >= need && i > 0) {
          top = false;
          break;
        }
      }
      picked.reverse();
      who.reverse();
      owners = who.flat();
      return [picked.flat(), top];
    };
    let scroll = this.scroll;
    let [all, reachedTop] = walk(th + scroll);
    let total = all.length;
    if (scroll > 0) {
      total = things.reduce((n, x) => n + this.thingRows(doc, x, cw, hidden).length, 0);
      // Grown below while scrolled: hold the place.
      if (this.lastTotal !== null && total > this.lastTotal) {
        scroll += total - this.lastTotal;
        [all, reachedTop] = walk(th + scroll);
      }
      this.lastTotal = total;
      // A click or a drag on the scrollbar, landed now the height is known:
      // the bar's top row is the thread's top, its last row the bottom.
      if (this.barJump !== null) {
        const span = Math.max(total - th, 0);
        const row = Math.min(this.barJump, Math.max(th - 1, 0));
        scroll = span - Math.floor((span * row) / Math.max(th - 1, 1));
        [all, reachedTop] = walk(th + scroll);
      }
    } else this.lastTotal = null;
    this.barJump = null;
    if (reachedTop) scroll = Math.min(scroll, Math.max(all.length - th, 0));
    this.scroll = scroll;
    const end = Math.max(all.length - scroll, 0);
    const start = Math.max(end - th, 0);
    const view: Line[] = all.slice(start, end);
    const scrolled = scroll > 0;
    if (scrolled) {
      view.pop();
      while (view.length < th - 1) view.push([]);
      view.push(el.chrome.newPill(this.newCount, cw));
    }
    // Short of the view: bottom-aligned while there is more above, from the
    // top once the banner is in it.
    let lead = 0;
    if (reachedTop && !scrolled) while (view.length < th) view.push([]);
    else
      while (view.length < th) {
        view.unshift([]);
        lead += 1;
      }
    this.bar = { x: cw + ox, y: head.length, th, scrollable: scrolled || !reachedTop };
    // Where each foldable row landed — a tool call's line, an agent's result
    // header — by the mark that names its surface (decision 0024).
    this.foldRows = [];
    view.forEach((l, i) => {
      const id = from.foldMark(l);
      if (id !== null) this.foldRows.push([head.length + i, id]);
    });
    const trk = scrolled ? thumb(Math.max(total - (end - start) - scroll, 0), th, Math.max(total, 1)) : null;
    const dimmed = overlay.length > 0;
    const out: Line[] = view.map((l0, i) => {
      const marker = l0[0]?.k === "t" && l0[0].cls.startsWith(PIXEL);
      const l = dimmed && !marker ? dim(l0) : l0;
      const tk = trk !== null ? (i >= trk[0] && i < trk[0] + trk[1] ? t("┃", m ? "i" : "ac") : t("│", "dd")) : t(" ", "");
      return [...pad(l, cw), tk];
    });
    // The overlay, over the foot of the thread.
    if (overlay.length > 0) {
      const oh = Math.min(overlay.length, th);
      for (let i = 0; i < oh; i += 1) out[th - oh + i] = overlay[i]!;
    }
    out.unshift(...head);
    out.push(...own);
    // Where each running task's `✕` lands, for a click on it.
    this.stopRows = [];
    dock.forEach((l, i) => {
      const hit = el.agent.stopMark(l);
      if (hit) this.stopRows.push([out.length + i, hit[0] + ox, hit[1]]);
    });
    // Where the task indicator lands, for a click on it (decision 0031).
    this.indicatorAt = null;
    const footTop = out.length + dock.length + band.length + consentRows.length + inputRows.length;
    footer.forEach((l, i) => {
      const at = el.chrome.indicatorMark(l);
      if (at) this.indicatorAt = [footTop + i, at[0], at[1]];
    });
    out.push(...dock, ...band, ...consentRows, ...inputRows);
    if (pw === 0) return [...out, ...footer].slice(0, Math.max(h, 1));
    // Each pane from the top row down to the footer, scrolled on its own.
    const ph = Math.max(h - footer.length, 1);
    this.paneRows = ph;
    const iw = pw - 2;
    const pane = (side: "left" | "right"): Line[] => {
      if (pl[side].length === 0) return [];
      const rows = open.paneLines(pl[side], iw, m, drawSurface, this.paneTab[side]);
      const top = Math.min(this.paneScroll[side], Math.max(rows.length - ph, 0));
      this.paneScroll[side] = top;
      const lit = this.paneFocus === side;
      const bar = t(lit ? "┃" : "│", lit ? (m ? "i" : "ac") : "dd");
      return Array.from({ length: ph }, (_, i) => {
        const r = pad(rows[top + i] ?? [], iw);
        const l = side === "left" ? [...r, sp(1), bar] : [bar, sp(1), ...r];
        return dimmed ? dim(l) : l;
      });
    };
    const [left, right] = [pane("left"), pane("right")];
    const col = out.slice(0, ph);
    while (col.length < ph) col.push([]);
    const merged = col.map((l, i) => [...(left[i] ?? []), ...(left.length ? [sp(1)] : []), ...pad(l, w), ...(right.length ? [sp(1)] : []), ...(right[i] ?? [])]);
    return [...merged, ...footer].slice(0, Math.max(h, 1));
  }

  /** Whether the input takes several lines (a multiline `text` ask). */
  private multiline(): boolean {
    return (this.inputNode() as { multiline?: boolean } | null)?.multiline === true;
  }

  /** The host's notices this client has not let expire, newest first. */
  visibleNotices(): Notice[] {
    const now = this.now;
    const all = this.store.notices();
    for (const id of [...this.noticeSeen.keys()]) if (!all.some((n) => n.id === id)) this.noticeSeen.delete(id);
    return all.filter((n) => {
      if (!this.noticeSeen.has(n.id)) this.noticeSeen.set(n.id, now);
      return now - this.noticeSeen.get(n.id)! < NOTICE_MS;
    });
  }

  /** One row per notice, `<source> · <text>`, by level (decision 0083 §2). */
  private noticeRows(w: number, m: boolean): Line[] {
    return this.visibleNotices().map((n) => {
      const [glyph, cls] = n.level === "error" ? ["✗ ", "er"] : n.level === "warn" ? ["! ", "at"] : ["", ""];
      return fit([t(`${m ? glyph : ""}${n.source} · ${n.text}`, cls)], w);
    });
  }

  /** Whether anything on screen moves by itself: a spinner, a clock, a toast, an armed ctrl+c. */
  moving(): boolean {
    const s = this.doc() ? nodeOf(this.doc()!, "status") : null;
    const running = s?.state === "loading" || s?.state === "thinking" || s?.state === "executing" || s?.state === "waiting";
    return running || this.busy() || this.toasts.length > 0 || this.armedAt !== null || this.visibleNotices().length > 0;
  }

  /** The rows as plain text: for tests and logs. */
  static text(rows: Line[]): string {
    return rows.map((r) => plain(r).replace(/\s+$/, "")).join("\n");
  }
}

/** Whether a surface is, or holds, an attached agent's result block. */
/** Whether a surface opens and folds: a tool call, or one holding an agent's result (decision 0024). */
export function foldable(kind: SurfaceKind): boolean {
  return holdsAgentResult(kind) || (kind.t === "stack" && kind.title != null && from.isToolCall(kind.children));
}

export function holdsAgentResult(kind: SurfaceKind): boolean {
  if (kind.t === "custom") return kind.kind === from.AGENT_RESULT_KIND;
  if (kind.t === "stack") return (kind.children ?? []).some((c) => holdsAgentResult(c.kind));
  return false;
}
