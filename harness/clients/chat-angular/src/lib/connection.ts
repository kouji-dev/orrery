/**
 * What the chat needs from a session, and the two ways to have it.
 *
 * - [`sessionConnection`]: a live session through `@getorrery/client`'s
 *   `AguiSession`, over whatever transport it was built on (HTTP + SSE to a
 *   local node, WebSocket through the relay).
 * - [`FixtureConnection`]: frames from a script, no network: the specs
 *   and the conformance run.
 *
 * The chat draws from frames and writes only through these calls: a client
 * never mutates shared state (harness decision 0016, `@getorrery/client`).
 */

import { type AguiSession, CONSENT_RESOLVED, type ContentPart, type Frame, type HandoffOptions, type Moved, movedOf } from "@getorrery/client";
import { backoffMs } from "@getorrery/client/cloud-events";

import { TIER1 } from "./tier1";

/** The four answers a consent prompt takes (`ConsentAnswerKind`). */
export type ConsentAnswer = "allow-once" | "allow-always" | "deny" | "deny-always";

/** Everything the chat can ask a session to do. `AguiSession` satisfies it through [`sessionConnection`]. */
export interface ChatConnection {
  /** The event stream. Ends when the session hangs up. */
  frames(): AsyncIterable<Frame>;
  /**
   * Start a turn, or join the one running (decision 0008). `parts` are the
   * files sent with it, as AG-UI content parts (decision 0050).
   */
  submit(text: string, parts?: readonly ContentPart[]): Promise<unknown>;
  /** Stop a turn. */
  cancel(turn: string): Promise<void>;
  /** Answer a consent prompt. The first answer from any screen wins. */
  answer(prompt: string, answer: ConsentAnswer): Promise<void>;
  /** Send what a surface produced (a question's choice, a form). */
  intent(surface: string, value: unknown): Promise<void>;
  /** An action on a node of the UI document (decision 0002). */
  uiIntent(node: string, action: string, value: unknown): Promise<void>;
  /**
   * This client's connection id (harness decision 0058: the `HelloAck`'s
   * `conn`, HTTP's `x-orrery-conn`), known once the stream is up. A flow's
   * question whose `requester.conn` is another is someone else's: drawn
   * read-only. Absent, or `0`, before the ack and for a host too old to say.
   */
  conn?(): number;
  /**
   * Move the session to another machine of the account (platform decision
   * 0014), by its name or id. Absent where the connection cannot ask.
   */
  handoff?(to: string, options?: HandoffOptions): Promise<unknown>;
  /** Hang up for good: no reattach after this. Absent: close the session given. */
  close?(): Promise<void>;
}

/**
 * Where a moved session is attached next (platform decision 0014 §8): a new
 * session on `moved.machine` (a relay ticket for it, say). `null` stops the
 * stream there, the move's line on screen.
 */
export type FollowMove = (moved: Moved) => Promise<AguiSession | null>;

/**
 * The stream dropped without a move (a relay hiccup, the node restarted): a
 * fresh session for the same address, to attach again from `since` (the last
 * frame seen, decisions 0013 §6 and 0018 §1). `null` stops for good (the
 * session is gone, or the epoch moved and the host redraws from scratch); a
 * throw is retried after the backoff (1 s doubling to 30 s).
 */
export type Reattach = (since: number | undefined) => Promise<AguiSession | null>;

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

/** The name this client declares at attach (decision 0041 §2). */
export const CLIENT_NAME = "orrery-chat";

/**
 * A live session. Declares the chat and every Tier 1 element it draws
 * (decision 0042), attaches to `address` (`[machine/]session`), and replays
 * from `since` when given.
 */
export function sessionConnection(session: AguiSession, address: string, since?: number, follow?: FollowMove, reattach?: Reattach): ChatConnection {
  let current = session;
  current.declare(CLIENT_NAME, TIER1);
  let attached: Promise<void> | null = null;
  let at = address;
  let closed = false;
  const attach = (): Promise<void> => (attached ??= current.attach(address, since));
  /** Attach again after a drop, with the backoff; `false` when it stops. */
  const again = async (from: number | undefined): Promise<boolean> => {
    for (let attempt = 0; !closed; attempt += 1) {
      await sleep(backoffMs(attempt));
      if (closed) return false;
      let next: AguiSession | null;
      try {
        next = await reattach!(from);
      } catch {
        continue;
      }
      if (!next || closed) {
        await next?.close().catch(() => undefined);
        return false;
      }
      next.declare(CLIENT_NAME, TIER1);
      try {
        await next.attach(at, from);
      } catch {
        await next.close().catch(() => undefined);
        continue;
      }
      await current.close().catch(() => undefined);
      current = next;
      attached = Promise.resolve();
      return true;
    }
    return false;
  };
  return {
    frames: () => ({
      async *[Symbol.asyncIterator]() {
        await attach();
        let from = since;
        for (;;) {
          let moved: Moved | null = null;
          try {
            for await (const frame of current.events(from)) {
              yield frame;
              moved = movedOf(frame);
              if (moved) break;
            }
          } catch (e) {
            if (!reattach || closed) throw e;
          }
          if (moved) {
            // The session moved: the same id, on the other machine, from its start.
            const next = follow ? await follow(moved).catch(() => null) : null;
            if (!next) return;
            await current.close().catch(() => undefined);
            current = next;
            current.declare(CLIENT_NAME, TIER1);
            at = `${moved.machine}/${moved.session}`;
            attached = current.attach(at);
            await attached;
            from = undefined;
            continue;
          }
          // Dropped: pick up from the last frame seen, on a fresh attach.
          if (!reattach || closed) return;
          from = current.seq() ?? from;
          if (!(await again(from))) return;
        }
      },
    }),
    close: async () => {
      closed = true;
      await current.close();
    },
    submit: async (text, parts) => {
      await attach();
      return current.submit(text, parts ?? []);
    },
    cancel: (turn) => current.cancel(turn),
    answer: (prompt, answer) => current.answer(prompt, answer),
    intent: (surface, value) => current.intent(surface, value),
    uiIntent: (node, action, value) => current.uiIntent(node, action, value),
    conn: () => current.conn,
    handoff: async (to, options) => {
      await attach();
      return current.handoff(to, options);
    },
  };
}

/**
 * The reason a host gave for not letting this client in, when `error` is a
 * refused handshake (a `HelloAck` with `refused`, which `@getorrery/client`'s
 * transports report as `…: refused: <reason>`), else `null`.
 */
export function refusalOf(error: unknown): string | null {
  const text = error instanceof Error ? error.message : typeof error === "string" ? error : null;
  if (text === null) return null;
  const at = text.indexOf("refused: ");
  if (at < 0) return null;
  const reason = text.slice(at + "refused: ".length).trim();
  return reason === "" ? null : reason;
}

/**
 * What to do about a refusal, by what it says. The host's reason usually
 * names its own fix (decision 0045: refusals say what to do); this is the
 * line the chat adds under it, never a replacement for it.
 */
export function refusalFix(reason: string): string {
  const r = reason.toLowerCase();
  if (/still being created|still starting|is starting|being set up/.test(r)) {
    return "The session is still starting. Wait a moment, then reload to attach again.";
  }
  if (/max_sessions|limit|disk|no room|waiting for room/.test(r)) {
    return "The machine is at its limit. End a session there, or raise the limit the reason names, then start again.";
  }
  if (/token|sign in|signed in|login|expired|unauthori[sz]ed/.test(r)) {
    return "Sign in again (or get a new token as the reason says), then reload to attach.";
  }
  if (/did not start|failed/.test(r)) {
    return "Start the session again; the machine's session list says why it failed.";
  }
  if (/no session|unknown session|sessions\.list|not creating/.test(r)) {
    return "This machine does not hold that session. Pick one from the session list, or start a new one.";
  }
  return "Fix what the reason names, then reload to attach again.";
}

/** One request a [`FixtureConnection`] was asked to send. */
export type SentRequest =
  | { t: "submit"; text: string; parts?: readonly ContentPart[] }
  | { t: "cancel"; turn: string }
  | { t: "answer"; prompt: string; answer: ConsentAnswer }
  | { t: "intent"; surface: string; value: unknown }
  | { t: "ui"; node: string; action: string; value: unknown };

export interface FixtureOptions {
  /** Milliseconds between frames; 0 plays them all at once. */
  pace?: number;
  /**
   * Play the host's side of a consent answer: an `orrery.consent.resolved`
   * frame, `by: "user"`, so a script settles as a real session would.
   */
  settleConsent?: boolean;
  /** This client's connection id (decision 0058); `0` when not given, as in-process. */
  conn?: number;
}

/**
 * A scripted session. Plays its frames, records what the chat sends, and can
 * be fed more frames — the specs drive it; nothing touches a
 * network.
 */
export class FixtureConnection implements ChatConnection {
  readonly sent: SentRequest[] = [];
  private readonly queue: Frame[] = [];
  private wake: (() => void) | null = null;
  private ended = false;
  private seq: number;

  constructor(
    frames: readonly Frame[],
    private readonly options: FixtureOptions = {},
  ) {
    this.queue.push(...frames);
    this.seq = frames.reduce((m, f) => Math.max(m, f.seq), 0);
  }

  /** Hand the chat more frames, as if the session sent them. */
  push(...frames: Frame[]): void {
    for (const f of frames) this.seq = Math.max(this.seq, f.seq);
    this.queue.push(...frames);
    this.wake?.();
  }

  /** The next free `seq`, for a frame a test makes up. */
  nextSeq(): number {
    this.seq += 1;
    return this.seq;
  }

  /** End the stream. */
  end(): void {
    this.ended = true;
    this.wake?.();
  }

  frames(): AsyncIterable<Frame> {
    const self = this;
    return {
      async *[Symbol.asyncIterator]() {
        for (;;) {
          const f = self.queue.shift();
          if (f !== undefined) {
            if (self.options.pace) await new Promise((r) => setTimeout(r, self.options.pace));
            yield f;
            continue;
          }
          if (self.ended) return;
          await new Promise<void>((r) => (self.wake = r));
          self.wake = null;
        }
      },
    };
  }

  async submit(text: string, parts?: readonly ContentPart[]): Promise<unknown> {
    this.sent.push(parts && parts.length > 0 ? { t: "submit", text, parts } : { t: "submit", text });
    return null;
  }

  async cancel(turn: string): Promise<void> {
    this.sent.push({ t: "cancel", turn });
  }

  async answer(prompt: string, answer: ConsentAnswer): Promise<void> {
    this.sent.push({ t: "answer", prompt, answer });
    if (this.options.settleConsent) {
      this.push({
        seq: this.nextSeq(),
        type: "CUSTOM",
        name: CONSENT_RESOLVED,
        value: { prompt_id: prompt, answer, by: "user" },
      } as Frame);
    }
  }

  async intent(surface: string, value: unknown): Promise<void> {
    this.sent.push({ t: "intent", surface, value });
  }

  async uiIntent(node: string, action: string, value: unknown): Promise<void> {
    this.sent.push({ t: "ui", node, action, value });
  }

  conn(): number {
    return this.options.conn ?? 0;
  }
}
