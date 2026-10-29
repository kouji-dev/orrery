import type { Injector } from "@angular/core";
import { session } from "@orrery/cells";
import { CONSENT_REQUEST, CONSENT_RESOLVED, type Frame, SESSION_CHANGES } from "@orrery/client";

import { HarnessChatService, type OpenedChat, message } from "../harness-chat/harness-chat.service";
import type { ChatTabTarget } from "../models";
import type { HarnessPrompt, WatchState } from "./harness-fleet.service";

type SessionChanges = NonNullable<Parameters<typeof session.changedFiles>[0]>;

/** What the fleet hands its watchers back. */
export interface FleetSink {
  patch(key: string, patch: Partial<WatchState>): void;
  forget(key: string): void;
}

interface Watch {
  target: ChatTabTarget;
  opened: OpenedChat | null;
  stopped: boolean;
  state: WatchState;
}

/** A watcher that failed waits this long before it is opened again. */
const RETRY_MS = 15_000;

/**
 * Fold one frame into a session's state: runs, the last tool, and the consent
 * prompts raised and settled. Exported for the specs.
 */
export function fold(state: WatchState, f: Frame, now = Date.now()): WatchState {
  const t = (f as { type?: string }).type;
  switch (t) {
    case "RUN_STARTED": {
      const next: WatchState = { ...state, running: true, finished: false, error: undefined };
      if (state.setup) next.setup = session.setupTurnStarted(state.setup);
      return next;
    }
    case "RUN_FINISHED":
      return { ...state, running: false, finished: true };
    case "RUN_ERROR":
      return { ...state, running: false, error: String((f as { message?: unknown }).message ?? "the run failed") };
    case "TOOL_CALL_START":
      return { ...state, lastTool: String((f as { toolCallName?: unknown }).toolCallName ?? "") || state.lastTool };
    case "CUSTOM": {
      const c = f as { name?: string; value?: { prompt?: { id?: string; reason?: string }; prompt_id?: string } };
      if (c.name === SESSION_CHANGES) {
        const v = c.value as unknown as Partial<SessionChanges> | undefined;
        if (!v || !Array.isArray(v.files)) return state;
        const files = session.changedFiles(v as SessionChanges).length;
        return { ...state, changes: { files, add: v.totals?.add ?? 0, del: v.totals?.del ?? 0 } };
      }
      if (c.name === session.SETUP_EVENT) {
        const next = session.applySetup(state.setup ?? session.emptySetup(), c.value);
        return next === state.setup ? state : { ...state, setup: next };
      }
      if (c.name === CONSENT_REQUEST && c.value?.prompt?.id) {
        const id = c.value.prompt.id;
        if (state.prompts.some((p) => p.id === id)) return state;
        const p: HarnessPrompt = { id, reason: c.value.prompt.reason ?? "", at: now };
        return { ...state, prompts: [...state.prompts, p] };
      }
      if (c.name === CONSENT_RESOLVED && c.value?.prompt_id) {
        const id = c.value.prompt_id;
        return { ...state, prompts: state.prompts.filter((p) => p.id !== id) };
      }
      return state;
    }
    default:
      return state;
  }
}

/**
 * One passive client per harness session the deck shows (loaded lazily by
 * `HarnessFleetService`). It replays the session from the start, so a prompt
 * raised before the ADE opened is seen, and keeps folding frames in: a prompt
 * settled on any other screen (the TUI, the phone) leaves Needs you as the
 * `orrery.consent.resolved` frame arrives — the first answer wins (harness
 * decision 0041).
 */
export class FleetWatchers {
  private readonly chat: HarnessChatService;
  private readonly watches = new Map<string, Watch>();
  private readonly failedAt = new Map<string, number>();

  constructor(
    injector: Injector,
    private readonly sink: FleetSink,
  ) {
    this.chat = injector.get(HarnessChatService);
  }

  /** Watch exactly these sessions: open the new ones, close the gone ones. */
  sync(wanted: { key: string; target: ChatTabTarget }[]): void {
    const keys = new Set(wanted.map((w) => w.key));
    for (const [key, w] of this.watches) {
      if (keys.has(key)) continue;
      this.stop(key, w);
    }
    const now = Date.now();
    for (const { key, target } of wanted) {
      if (this.watches.has(key)) continue;
      if (now - (this.failedAt.get(key) ?? 0) < RETRY_MS) continue;
      const w: Watch = { target, opened: null, stopped: false, state: { running: false, finished: false, prompts: [] } };
      this.watches.set(key, w);
      void this.run(key, w);
    }
  }

  async answer(key: string, prompt: string, answer: "allow-once" | "allow-always" | "deny"): Promise<void> {
    const w = this.watches.get(key);
    if (!w?.opened) throw new Error("that session is not reachable right now; open it and answer in the conversation");
    await w.opened.connection.answer(prompt, answer);
  }

  closeAll(): void {
    for (const [key, w] of this.watches) this.stop(key, w);
  }

  private stop(key: string, w: Watch): void {
    w.stopped = true;
    void w.opened?.close();
    this.watches.delete(key);
    this.sink.forget(key);
  }

  private async run(key: string, w: Watch): Promise<void> {
    try {
      if (w.target.via === "local" && !(await this.chat.localIfRunning())) throw new Error("no local node");
      w.opened = await this.chat.open(w.target, 0);
      if (w.stopped) {
        void w.opened.close();
        return;
      }
      for await (const f of w.opened.connection.frames()) {
        if (w.stopped) break;
        const next = fold(w.state, f);
        if (next !== w.state) {
          w.state = next;
          this.sink.patch(key, next);
        }
      }
    } catch (e) {
      if (!w.stopped) {
        this.failedAt.set(key, Date.now());
        this.sink.patch(key, { error: message(e) });
      }
    } finally {
      if (!w.stopped && this.watches.get(key) === w) {
        // the stream ended: forget it, so the next sync opens it again
        this.watches.delete(key);
        void w.opened?.close();
      }
    }
  }
}
