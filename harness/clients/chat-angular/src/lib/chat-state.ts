/**
 * One attached session, as signals: the store's state, what this client
 * knows on top of it (folds, echoes, answers in flight, the queue), and the
 * calls that write back. A chat and a rail can share one; each component
 * reads, none mutates the store.
 */

import { type Signal, computed, signal } from "@angular/core";
import { type ContentPart, type Frame, type StoreState, SurfaceStore, USER_MESSAGE } from "@getorrery/client";
import { from, session } from "@getorrery/cells";
import type { AnimDef, UiDoc } from "@getorrery/protocol";
import type { ReviewFile } from "@getorrery/ui";

import { type ChatConnection, type ConsentAnswer, refusalOf } from "./connection";
import { type DataRoot, foldData } from "./data";
import { type RailModel, changedFiles, rail } from "./rail";
import { sameData, share, shareByKey } from "./share";
import { type Segment, type TranscriptItem, pendingPrompts, statusNode, steerable, transcript } from "./transcript";

/** A message typed while a run that does not take input is in flight. */
export interface QueuedMessage {
  text: string;
  /** Files sent with it, as AG-UI content parts (harness decision 0050). */
  parts?: readonly ContentPart[];
  /** `queued` until the run ends, then `sending`. */
  state: "queued" | "sending";
}

export class ChatState {
  private readonly store = new SurfaceStore();
  // A copy, never the store's own object: the store mutates it in place.
  private readonly _state = signal<StoreState>(share(undefined, this.store.state()));
  private readonly _toggled = signal<ReadonlySet<string>>(new Set());
  private readonly _echoes = signal<ReadonlyMap<string, string>>(new Map());
  /** The names of the files each echoed message carried, by turn. */
  private readonly _echoFiles = signal<ReadonlyMap<string, readonly string[]>>(new Map());
  private readonly _answering = signal<ReadonlySet<string>>(new Set());
  private readonly _queue = signal<readonly QueuedMessage[]>([]);
  private readonly _now = signal<number | null>(null);
  private readonly _error = signal<string | null>(null);
  private readonly _refused = signal<string | null>(null);
  private readonly _ended = signal(false);
  private readonly _connected = signal(false);
  private readonly _setup = signal<session.SetupView>(session.emptySetup());
  private readonly _focus = signal<{ key: string; n: number } | null>(null);
  private readonly _conn = signal(0);
  /** Extension segments (decision 0076 §3), folded here from `SUBAGENT_*` frames. */
  private readonly _segments = signal<ReadonlyMap<string, Segment>>(new Map());
  /** `/data` as folded so far; published with the store's state. */
  private dataRoot: DataRoot = {};
  private readonly _data = signal<DataRoot>({});
  /** Texts (and their files' names) sent with no turn yet to show them under. */
  private unclaimed: { text: string; files: readonly string[] }[] = [];
  private clock: { host: number; local: number } | null = null;
  private timer: ReturnType<typeof setInterval> | null = null;
  private stopped = false;
  /** A publish is waiting for the next animation frame. */
  private scheduled: { cancel: () => void } | null = null;
  private lastItems: TranscriptItem[] = [];

  /** The store's state, as of the last frame. */
  readonly state: Signal<StoreState> = this._state.asReadonly();
  readonly ui: Signal<UiDoc | undefined> = computed(() => this._state().ui);
  /**
   * The components' data (decision 0092 §4), AG-UI's `/data`: by owner, then
   * id. The store keeps `/ui` only; this is folded beside it, copy on write.
   */
  readonly data: Signal<DataRoot> = this._data.asReadonly();
  readonly queue: Signal<readonly QueuedMessage[]> = this._queue.asReadonly();
  /** Why the stream failed, in its words, when it did. */
  readonly error: Signal<string | null> = this._error.asReadonly();
  /**
   * The host's reason when it refused this client at the handshake (unknown
   * session, token expired, limit reached, still starting…). Set with
   * `error`; it stays once set, so a later "not connected" from a send on
   * the closed socket never hides why.
   */
  readonly refused: Signal<string | null> = this._refused.asReadonly();
  readonly ended: Signal<boolean> = this._ended.asReadonly();
  /** The first frame arrived. */
  readonly connected: Signal<boolean> = this._connected.asReadonly();
  /**
   * This client's connection (harness decision 0058), as the connection last
   * said: a question whose `requester.conn` is another is drawn read-only.
   */
  readonly conn: Signal<number> = this._conn.asReadonly();

  /**
   * The transcript. An item that did not change keeps its identity (matched
   * by key), so the chat redraws only the items that did.
   */
  readonly items: Signal<TranscriptItem[]> = computed(() => {
    const st = this._state();
    this.timeTools(st);
    const next = transcript(st, {
      took: (id) => this.took(id),
      toggled: this._toggled(),
      echoes: this._echoes(),
      echoFiles: this._echoFiles(),
      answering: this._answering(),
      segments: this._segments(),
      ...(this._now() !== null ? { nowMs: this._now()! } : {}),
    });
    this.lastItems = shareByKey(this.lastItems, next);
    return this.lastItems;
  });
  readonly rail: Signal<RailModel> = computed(() => rail(this._state(), { setup: this._setup() }), { equal: sameData });
  /** The changed files with their diffs, for a changes view (`orr-changes-panel`). */
  readonly changes: Signal<ReviewFile[]> = computed(() => changedFiles(this._state()), { equal: sameData });
  private readonly _touched = signal<ReadonlyMap<string, number>>(new Map());
  /**
   * How many times the live stream reported each file as written: it moves even when a write
   * leaves the +/- counts as they were, so a view holding the file's text knows to read it again.
   */
  readonly touched: Signal<ReadonlyMap<string, number>> = this._touched.asReadonly();
  /** Fold keys a person toggled (an App-00 tool row's is `<card key>#<row id>`). */
  readonly toggled: Signal<ReadonlySet<string>> = this._toggled.asReadonly();
  /**
   * A container session's setup (decision 0046 §3), folded from its
   * `orrery.session.setup` events: the store does not keep them. Visible from
   * the first event until the first turn starts; a failure stays.
   */
  readonly setup: Signal<session.SetupView> = this._setup.asReadonly();
  /** The transcript item [`revealFile`] opened (its key; `n` counts asks), for the chat to scroll to. */
  readonly focus: Signal<{ key: string; n: number } | null> = this._focus.asReadonly();
  readonly live: Signal<string | null> = computed(() => this._state().live);
  readonly pending = computed(() => pendingPrompts(this._state()));
  readonly status = computed(() => statusNode(this._state().ui));
  /** The animation definitions the host sent (decision 0043), by id. */
  readonly anims: Signal<Record<string, AnimDef>> = computed(() => this._state().anims ?? {});

  constructor(readonly connection: ChatConnection) {}

  /** Each tool call's clock, as Ink keeps it: started when first seen, stopped when it ends. */
  private readonly toolClock = new Map<string, [number, number | null]>();

  private timeTools(st: StoreState): void {
    const now = Date.now();
    for (const tv of st.turns) {
      for (const s of tv.surfaces) {
        if (s.kind.t !== "stack" || s.kind.title == null || !from.isToolCall(s.kind.children)) continue;
        let c = this.toolClock.get(s.id);
        if (!c) this.toolClock.set(s.id, (c = [now, null]));
        if (c[1] === null && (s.status === "done" || s.status === "failed" || s.status === "cancelled")) c[1] = now;
      }
    }
  }

  /** A tool call's duration, as its `/site/took` says it: `1.2s`. A call already finished when first seen says `0ms`. */
  private took(id: string): string | null {
    const c = this.toolClock.get(id);
    return c && c[1] !== null ? from.dur(c[1] - c[0]) : null;
  }

  /**
   * Read frames until the stream ends or [`stop`] is called. The frames that
   * arrive within one animation frame are drawn together: a streaming answer
   * sends a frame per few characters, and drawing each one is what made the
   * main thread stall.
   */
  async run(): Promise<void> {
    try {
      for await (const frame of this.connection.frames()) {
        if (this.stopped) return;
        this.ingest(frame);
        this.schedule();
      }
      this.publish();
      this._ended.set(true);
    } catch (e) {
      this.publish();
      this.fail(e);
    } finally {
      this.stopTimer();
    }
  }

  /** Apply one frame and draw it at once. Public for a host that feeds frames itself. */
  apply(frame: Frame): void {
    this.ingest(frame);
    this.publish();
  }

  /** Draw what the store holds now: unchanged parts keep their identity. */
  private publish(): void {
    this.scheduled?.cancel();
    this.scheduled = null;
    this._state.set(share(this._state(), this.store.state()));
    this._data.set(this.dataRoot);
    this.syncClock();
  }

  /** Publish on the next animation frame (or soon, when the page is hidden and frames stop). */
  private schedule(): void {
    if (this.scheduled !== null) return;
    const go = () => {
      if (this.scheduled === null) return;
      this.scheduled = null;
      if (!this.stopped) this.publish();
    };
    const raf = typeof requestAnimationFrame === "function" ? requestAnimationFrame(go) : null;
    // A hidden page gets no animation frames; without any, a frame's length.
    const t = setTimeout(go, raf === null ? 16 : 100);
    this.scheduled = {
      cancel: () => {
        if (raf !== null) cancelAnimationFrame(raf);
        clearTimeout(t);
      },
    };
  }

  /** Fold one frame into the store and this client's bookkeeping, without drawing it. */
  private ingest(frame: Frame): void {
    this._conn.set(this.connection.conn?.() ?? 0);
    if (frame.type === "CUSTOM" && (frame as { name?: string }).name === session.SETUP_EVENT) {
      const next = session.applySetup(this._setup(), (frame as { value?: unknown }).value);
      if (next !== this._setup()) this._setup.set(next);
    }
    if (frame.type === "CUSTOM" && (frame as { name?: string }).name === USER_MESSAGE) {
      this.userMessage((frame as { value?: unknown }).value);
    }
    this.segment(frame);
    this.dataRoot = foldData(this.dataRoot, frame);
    const changes = this.store.apply(frame);
    this._connected.set(true);
    for (const c of changes) {
      if (c.kind === "changes-updated") {
        const written = this.store.state().changes?.changed ?? [];
        if (written.length > 0) {
          const m = new Map(this._touched());
          for (const f of written) m.set(f.path, (m.get(f.path) ?? 0) + 1);
          this._touched.set(m);
        }
      }
      if (c.kind === "turn-started") {
        const shown = session.setupTurnStarted(this._setup());
        if (shown !== this._setup()) this._setup.set(shown);
        // Already named by the person's message (decision 0053): this
        // client's own echo was matched to it there.
        const sent = this._echoes().has(c.turn) ? undefined : this.unclaimed.shift();
        if (sent !== undefined) {
          const m = new Map(this._echoes());
          m.set(c.turn, sent.text);
          this._echoes.set(m);
          if (sent.files.length > 0) {
            const f = new Map(this._echoFiles());
            f.set(c.turn, sent.files);
            this._echoFiles.set(f);
          }
        }
      } else if (c.kind === "prompt-resolved" && this._answering().has(c.prompt)) {
        const s = new Set(this._answering());
        s.delete(c.prompt);
        this._answering.set(s);
      } else if (c.kind === "turn-settled") {
        this.flushQueue();
      }
    }
  }

  /**
   * The person's message as the session sends it to every client (decision
   * 0053): typed here, elsewhere, or before this client attached. The run it
   * opened shows it once — this client's own echo, matched by its text, is
   * the same message and is not drawn again. A steer is drawn from its own
   * `orrery.steer` surface.
   */
  private userMessage(value: unknown): void {
    const v = (value ?? {}) as { run_id?: unknown; content?: unknown; steer?: unknown; attachments?: unknown };
    if (v.steer === true || typeof v.run_id !== "string") return;
    const run = v.run_id;
    const text = typeof v.content === "string" ? v.content : "";
    const mine = this.unclaimed.findIndex((u) => u.text === text);
    const local = mine >= 0 ? this.unclaimed.splice(mine, 1)[0] : undefined;
    if (!this._echoes().has(run)) {
      const m = new Map(this._echoes());
      m.set(run, text);
      this._echoes.set(m);
    }
    const named = Array.isArray(v.attachments)
      ? v.attachments.map((a, i) => {
          const f = (a ?? {}) as { filename?: unknown; type?: unknown };
          return typeof f.filename === "string" ? f.filename : `${typeof f.type === "string" ? f.type : "attachment"} ${i + 1}`;
        })
      : [];
    const files = local && local.files.length > 0 ? local.files : named;
    if (files.length > 0 && !this._echoFiles().has(run)) {
      const f = new Map(this._echoFiles());
      f.set(run, files);
      this._echoFiles.set(f);
    }
  }

  /** Fold a frame into the extension segments: opened, joined by a message or call, closed. */
  private segment(frame: Frame): void {
    const f = frame as unknown as Record<string, unknown>;
    const id = typeof f["subagentRunId"] === "string" ? (f["subagentRunId"] as string) : null;
    if (!id) return;
    const was = this._segments().get(id);
    let next: Segment | null = null;
    if (frame.type === ("SUBAGENT_STARTED" as Frame["type"])) {
      next = { id, name: String(f["name"] ?? ""), description: String(f["description"] ?? ""), turn: this.store.state().live, members: new Set(), state: "running", usage: null, error: null };
    } else if (!was) {
      return;
    } else if (frame.type === ("SUBAGENT_FINISHED" as Frame["type"])) {
      next = { ...was, state: "done", usage: (f["result"] as Segment["usage"]) ?? null };
    } else if (frame.type === ("SUBAGENT_ERROR" as Frame["type"])) {
      next = { ...was, state: "error", error: String(f["message"] ?? "failed") };
    } else {
      const member = f["messageId"] ?? f["toolCallId"];
      if (typeof member !== "string" || was.members.has(member)) return;
      next = { ...was, members: new Set([...was.members, member]) };
    }
    const m = new Map(this._segments());
    m.set(id, next);
    this._segments.set(m);
  }

  /** A frame this build cannot parse: it still consumes its `seq` (the conformance rule). */
  applyUnknown(seq: number, what: string): void {
    this.store.applyUnknown(seq, what);
    this.publish();
  }

  /**
   * Send what was typed. To a run that takes input (or none running) it goes
   * at once; behind any other run it waits in the queue and goes when that
   * run ends (decision 0008).
   */
  async send(text: string, parts: readonly ContentPart[] = []): Promise<void> {
    const t = text.trim();
    if (t === "" && parts.length === 0) return;
    if (!steerable(this.store.state())) {
      this._queue.set([...this._queue(), parts.length > 0 ? { text: t, parts, state: "queued" } : { text: t, state: "queued" }]);
      return;
    }
    await this.deliver(t, parts);
  }

  /** Drop a queued message before it is sent. */
  dropQueued(index: number): void {
    this._queue.set(this._queue().filter((_, i) => i !== index));
  }

  async answer(prompt: string, answer: ConsentAnswer): Promise<void> {
    if (this._answering().has(prompt)) return;
    this._answering.set(new Set([...this._answering(), prompt]));
    try {
      await this.connection.answer(prompt, answer);
    } catch (e) {
      const s = new Set(this._answering());
      s.delete(prompt);
      this._answering.set(s);
      this.fail(e);
    }
  }

  /** Stop the run in flight. */
  async cancel(): Promise<void> {
    const live = this.store.state().live;
    if (live) await this.connection.cancel(live);
  }

  intent(surface: string, value: unknown): Promise<void> {
    return this.connection.intent(surface, value);
  }

  uiIntent(node: string, action: string, value: unknown): Promise<void> {
    return this.connection.uiIntent(node, action, value);
  }

  /** `ctrl+o`: open or fold the newest compaction marker, when no turn has come after it. */
  toggleMarker(): boolean {
    const st = this._state();
    const id = st.ui ? from.newestMarker(st.ui, st.turns) : null;
    if (id === null) return false;
    this.toggle(`node:${id}`);
    return true;
  }

  /** Open a closed fold, or close an open one. */
  toggle(key: string): void {
    const s = new Set(this._toggled());
    if (s.has(key)) s.delete(key);
    else s.add(key);
    this._toggled.set(s);
  }

  /**
   * Open the newest edit of `path` in the transcript (the `edits` item, its
   * diff unfolded) and ask the chat to scroll to it. False when the
   * transcript holds no diff of it (a change made by a command, say).
   */
  revealFile(path: string): boolean {
    const hit = [...this.items()].reverse().find((i) => i.kind === "edits" && i.files.some((f) => f.name === path));
    if (!hit || hit.kind !== "edits") return false;
    if (!hit.open) this.toggle(hit.key);
    this._focus.set({ key: hit.key, n: (this._focus()?.n ?? 0) + 1 });
    return true;
  }

  /** Stop reading and stop the clock. */
  stop(): void {
    this.stopped = true;
    this.scheduled?.cancel();
    this.scheduled = null;
    this.stopTimer();
  }

  private async deliver(text: string, parts: readonly ContentPart[] = []): Promise<void> {
    // Refused at the handshake: there is no socket to send on.
    if (this._refused() !== null) return;
    const sent = { text, files: parts.map(partName) };
    this.unclaimed.push(sent);
    try {
      await (parts.length > 0 ? this.connection.submit(text, parts) : this.connection.submit(text));
    } catch (e) {
      this.unclaimed = this.unclaimed.filter((x) => x !== sent);
      this.fail(e);
    }
  }

  /** Record a failure; a refusal's reason is kept over anything after it. */
  private fail(e: unknown): void {
    if (this._refused() !== null) return;
    const refused = refusalOf(e);
    if (refused !== null) this._refused.set(refused);
    this._error.set(refused ?? (e instanceof Error ? e.message : String(e)));
  }

  private flushQueue(): void {
    const q = this._queue();
    if (q.length === 0 || !steerable(this.store.state())) return;
    const [head, ...rest] = q;
    this._queue.set(rest);
    void this.deliver(head!.text, head!.parts ?? []);
  }

  /** Keep a host-clock estimate while something counts seconds. */
  private syncClock(): void {
    const st = statusNode(this._state().ui);
    const local = typeof performance !== "undefined" ? performance.now() : Date.now();
    if (st?.since_ms != null && (this.clock === null || this.clock.host !== st.since_ms)) {
      this.clock = { host: st.since_ms, local };
    }
    const counting = st !== null && st.state !== "idle" && this._state().live !== null;
    if (counting && this.timer === null && typeof setInterval !== "undefined") {
      this.timer = setInterval(() => this.tick(), 1000);
    } else if (!counting) {
      this.stopTimer();
    }
    this.tick();
  }

  private tick(): void {
    if (!this.clock) return;
    const local = typeof performance !== "undefined" ? performance.now() : Date.now();
    this._now.set(this.clock.host + (local - this.clock.local));
  }

  private stopTimer(): void {
    if (this.timer !== null) clearInterval(this.timer);
    this.timer = null;
  }
}

/** A part's file name (`metadata.filename`), or what it is. */
export function partName(p: ContentPart): string {
  const name = (p as { metadata?: { filename?: unknown } }).metadata?.filename;
  return typeof name === "string" && name !== "" ? name : p.type;
}
