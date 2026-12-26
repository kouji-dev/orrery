import { Injectable, InjectionToken, inject } from "@angular/core";
import { type ChatConnection, type ConsentAnswer, sessionConnection } from "@getorrery/chat";
import {
  AguiSession,
  type CloseListener,
  type ContentPart,
  type Frame,
  type FrameListener,
  type Hello,
  type HelloAck,
  type Request,
  type Transport,
  type Unsubscribe,
  WebSocketTransport,
  movedOf,
  workspaceErrorCode,
  workspaceRead,
} from "@getorrery/client";

import { ApiError, errorText } from "../api/cloud-api";
import { CloudStore } from "./cloud.store";
import { RelayToken } from "./relay-token";

export { RelayToken } from "./relay-token";

/**
 * The relay's client endpoint for a session, as a `ws(s)://` URL.
 *
 * The control plane names it: each session carries `attach_url`
 * (`/relay/attach/<machine>/<session>`, on this origin; Caddy and the dev
 * proxy forward it to the relay's `/client/<machine>/<session>`), and `/me`
 * carries `relay.attach_base`. A deployment can still point elsewhere with
 * `<meta name="orrery-relay" content="wss://relay.example.dev/attach">`.
 */
export const RELAY_ORIGIN = new InjectionToken<() => string>("RELAY_ORIGIN", {
  providedIn: "root",
  factory: () => () => {
    const meta = typeof document === "undefined" ? null : document.querySelector('meta[name="orrery-relay"]');
    const fromMeta = meta?.getAttribute("content");
    if (fromMeta) return fromMeta.replace(/\/+$/, "");
    if (typeof location === "undefined") return "ws://127.0.0.1:8787";
    return `${location.protocol === "https:" ? "wss" : "ws"}://${location.host}`;
  },
});

/** `/relay/attach/m/s` on `ws://host` → `ws://host/relay/attach/m/s`; a full `ws(s)://` URL as is. */
/**
 * One side of a changed file, as the diff compares it (LF line ends). A node older than decision
 * 0056 ignores `base` and answers with the working file: both sides would match and the diff would
 * show no change at all, so that refuses with what to do instead (decision 0057).
 */
export function sideText(f: { text: string; base?: boolean }, base: boolean): string {
  if (base && !f.base) throw new Error("the orrery node on this machine is too old to read a file's staged side; update orrery there and restart its node");
  return f.text.replace(/\r\n/g, "\n");
}

export function wsUrl(origin: string, attach: string): string {
  if (/^wss?:\/\//.test(attach)) return attach;
  if (/^https?:\/\//.test(attach)) return attach.replace(/^http/, "ws");
  return `${origin}${attach.startsWith("/") ? "" : "/"}${attach}`;
}

/** Opens a session's stream for the chat. Swapped for a fixture in specs. */
export interface SessionStreams {
  /** `onStatus`: a line to show while it waits (starting, reconnecting), `null` once attached; `stuck` when only the person can go on. */
  open(machine: string, session: string, onStatus?: OnStatus): ChatConnection;
}

export type OnStatus = (status: string | null, stuck?: boolean) => void;

export const SESSION_STREAMS = new InjectionToken<SessionStreams>("SESSION_STREAMS", {
  providedIn: "root",
  factory: () => inject(RelayStreams),
});


const STARTING = "The session is starting on the machine…";
/** The node's words while it prepares a session (it holds each attach 45 s, then says so). */
const CREATING = /still being created/;

/** The relay's words, turned into what to do (relay down, machine offline, no token, no session yet). Only a refusal is `never` retried. */
export function explainRelayError(raw: string, relay: string): { message: string; retry: "now" | "soon" | "never"; badToken: boolean } {
  const m = raw.replace(/^ws [^:]+:\/\/\S+: /, "");
  // A clone still running, or a control plane restarting under the relay: refusals that pass on their own.
  if (CREATING.test(m) || /could not check your token/.test(m)) return { message: m.replace(/^refused: /, ""), retry: "soon", badToken: false };
  if (/has no session|holds no session/.test(m)) {
    return { message: STARTING, retry: "soon", badToken: false };
  }
  if (/offline/i.test(m)) {
    const why = m.replace(/^refused: /, "");
    return { message: `The machine is offline. ${why}`, retry: "soon", badToken: false };
  }
  if (/revoked or expired|token expired|unauthori[sz]ed|401/i.test(m)) {
    return { message: "The relay refused this browser's token (revoked or expired).", retry: "now", badToken: true };
  }
  if (/refused: /.test(m)) return { message: m.replace(/^refused: /, ""), retry: "never", badToken: false };
  // A browser reports a WebSocket it could not open as an error, before any close code.
  if (/closed before the HelloAck|could not open the WebSocket/.test(m)) {
    return {
      message: `The relay is unreachable (${relay}). Check your connection; if you run the server, check that orrery-relay is running and that /relay/attach is forwarded to it.`,
      retry: "soon",
      badToken: false,
    };
  }
  if (/closed \(\d+/.test(m)) return { message: `Lost the relay (${relay}).`, retry: "soon", badToken: false };
  return { message: m, retry: "soon", badToken: false };
}

/**
 * The SDK's WebSocket transport, checking the node's `HelloAck`: a refusal
 * (`refused`) fails the attach, and an ack for **another** session does too.
 * A node holding one session answers an unknown id with that one (it is
 * lenient for a lone local session), so a session just started from the web,
 * not yet on its node, would otherwise attach to the node's default session.
 */
export class CheckedTransport implements Transport {
  readonly kind = "ws";
  private readonly inner: WebSocketTransport;

  constructor(
    private readonly url: string,
    token: string,
    private readonly onAttached: () => void = () => undefined,
  ) {
    this.inner = new WebSocketTransport({ url, token });
  }

  async connect(hello: Hello): Promise<HelloAck> {
    const ack = (await this.inner.connect(hello)) as HelloAck & { session?: string | null; refused?: string | null };
    if (typeof ack.refused === "string" && ack.refused) {
      await this.inner.close();
      throw new Error(`ws ${this.url}: refused: ${ack.refused}`);
    }
    const want = hello.session;
    if (want && ack.session && ack.session !== want) {
      await this.inner.close();
      throw new Error(`ws ${this.url}: refused: this node has no session \`${want}\` yet`);
    }
    this.onAttached();
    return ack;
  }
  send(request: Request): Promise<unknown> {
    return this.inner.send(request);
  }
  subscribe(onFrame: FrameListener, onClose?: CloseListener): Unsubscribe {
    return this.inner.subscribe(onFrame, onClose);
  }
  close(): Promise<void> {
    return this.inner.close();
  }
}

/** How long the chat retries on its own: from the opening for a fresh session to appear on its node, and again from each drop. */
export const START_WAIT_MS = 90_000;
/** An attach shorter than this keeps the backoff growing, so a flapping relay is not dialled every second. */
const STEADY_MS = 10_000;
const LEFT = "this connection to the session was closed before it could be sent: open the session and send it again";

/**
 * A session through the relay, over WebSocket (`WebSocketTransport`): the
 * relay carries the session's AG-UI stream and the person's workspace
 * requests (harness decision 0051). The first frames are the late-join snapshot. A session
 * just started through `POST /sessions` is not on its node until the node
 * picks up the command, so "no such session" is waited out; a drop is retried
 * the same way. What a retry cannot fix waits, with a sentence that says what
 * to do, for the person (`RelayConnection.reconnect`).
 */
@Injectable({ providedIn: "root" })
export class RelayStreams implements SessionStreams {
  private readonly store = inject(CloudStore);
  private readonly token = inject(RelayToken);
  private readonly origin = inject(RELAY_ORIGIN);

  /** Where `machine/session` attaches: the session's `attach_url`, else `/me`'s `attach_base`. */
  url(machine: string, session: string): string {
    const s = this.store.sessionsRaw().find((x) => x.machine_id === machine && x.id === session);
    const base = this.store.me()?.relay?.attach_base ?? "/relay/attach";
    const attach = s?.attach_url ?? `${base}/${encodeURIComponent(machine)}/${encodeURIComponent(session)}`;
    return wsUrl(this.origin(), attach);
  }

  open(machine: string, session: string, onStatus?: OnStatus): ChatConnection {
    return new RelayConnection(() => this.url(machine, session), this.token, machine, session, onStatus ?? (() => undefined));
  }
}

/**
 * One live attach, re-dialled while the session is starting and after every
 * drop. It gives up after {@link START_WAIT_MS}, or at once on a refusal: the
 * transcript stays and `onStatus` says so (`stuck`), until `reconnect()`, or
 * the network or the page coming back (not after a refusal).
 */
export class RelayConnection implements ChatConnection {
  /** The attach that is up now, `null` between two. */
  private live: ChatConnection | null = null;
  private transport: Transport | null = null;
  /** What was asked between two attaches (a message, an answer): it goes with the next one. */
  private askers: { resolve: (c: ChatConnection) => void; reject: (e: Error) => void }[] = [];

  private readonly address: string;
  private closed = false;
  private deadline = 0;
  private delay = 1000;
  /** Ends the wait between two dials; `auto` when the network or the page coming back may do it. */
  private waiting: { go: () => void; auto: boolean } | null = null;

  constructor(
    private readonly url: () => string,
    private readonly token: RelayToken,
    private readonly machine: string,
    private readonly session: string,
    private readonly onStatus: OnStatus,
  ) {
    this.address = `${machine}/${session}`;
  }

  frames(): AsyncIterable<Frame> {
    return { [Symbol.asyncIterator]: () => this.run() };
  }

  /** Try again now, with a full window: the person asked, or the network or the page came back. */
  reconnect(): void {
    this.deadline = Date.now() + START_WAIT_MS;
    this.delay = 1000;
    this.waiting?.go();
  }

  /** Hang up for good (the page left, or opened another session). */
  async close(): Promise<void> {
    this.closed = true;
    this.live = null;
    for (const a of this.askers.splice(0)) a.reject(new Error(LEFT));
    this.waiting?.go();
    await this.transport?.close();
  }

  /** Until `ms` pass (`null`: no end), or `reconnect` or `close`. */
  private wait(ms: number | null, auto: boolean): Promise<void> {
    if (this.closed) return Promise.resolve();
    return new Promise((resolve) => {
      const go = () => {
        clearTimeout(timer);
        this.waiting = null;
        resolve();
      };
      const timer = ms === null ? undefined : setTimeout(go, ms);
      this.waiting = { go, auto };
    });
  }

  private async *run(): AsyncGenerator<Frame> {
    this.deadline = Date.now() + START_WAIT_MS;
    let since: number | undefined;
    let tokenRetried = false;
    let everAttached = false;
    const back = () => {
      if (this.waiting?.auto !== false && document.visibilityState !== "hidden") this.reconnect();
    };
    window.addEventListener("online", back);
    document.addEventListener("visibilitychange", back);
    try {
      while (!this.closed) {
        const url = this.url();
        const relay = url.replace(/\/relay\/attach\/.*$/, "");
        let attachedAt = 0;
        let why: ReturnType<typeof explainRelayError>;
        try {
          const token = await this.token.get(this.machine, this.session);
          // The relay takes a ticket once, even for an attach the node then refuses.
          this.token.forget(this.machine, this.session);
          if (this.closed) return;
          this.transport = new CheckedTransport(url, token, () => {
            attachedAt = Date.now();
            everAttached = true;
            tokenRetried = false;
            this.onStatus(null);
            this.live = conn;
            for (const a of this.askers.splice(0)) a.resolve(conn);
          });
          const conn = sessionConnection(AguiSession.over(this.transport), this.address, since);
          for await (const f of conn.frames()) {
            since = f.seq;
            yield f;
            if (movedOf(f)) return; // the page follows it to the other machine
          }
          // A close with no code: the node restarted or went away.
          why = { message: "The machine closed the connection.", retry: "soon", badToken: false };
        } catch (e) {
          const ticket = e instanceof Error && e.cause instanceof ApiError ? e.cause : null;
          if (ticket) {
            const passing = ticket.status === 0 || ticket.status === 429 || ticket.status >= 500;
            why = { message: errorText(e), retry: passing ? "soon" : "never", badToken: false };
          } else why = explainRelayError(errorText(e), relay);
        }
        this.live = null;
        if (this.closed) return;
        // A machine still creating the session is at work: a long clone is waited out.
        if (attachedAt > 0 || CREATING.test(why.message)) this.deadline = Date.now() + START_WAIT_MS;
        if (attachedAt > 0) {
          if (Date.now() - attachedAt > STEADY_MS) this.delay = 1000;
        }
        if (why.badToken && !tokenRetried) {
          tokenRetried = true;
          continue;
        }
        const refused = why.retry === "never";
        const stuck = refused || Date.now() > this.deadline;
        const text = why.message === STARTING && (stuck || everAttached) ? "The machine does not hold this session: it is still starting, or it was ended there." : why.message;
        this.onStatus(stuck ? `Not connected. ${text}` : everAttached ? `Reconnecting… ${text}` : text, stuck);
        const delay = this.delay;
        this.delay = Math.min(delay * 2, 8000);
        await this.wait(stuck ? null : delay, !refused);
        if (stuck && !this.closed) this.onStatus("Reconnecting…");
      }
    } finally {
      window.removeEventListener("online", back);
      document.removeEventListener("visibilitychange", back);
    }
  }

  /** The attach that is up, or the next one: nothing typed during a drop is lost while the page stays. */
  private attached(): Promise<ChatConnection> {
    if (this.live) return Promise.resolve(this.live);
    if (this.closed) return Promise.reject(new Error(LEFT));
    return new Promise((resolve, reject) => this.askers.push({ resolve, reject }));
  }

  /** This client's connection id on the live attach (harness decision 0058). */
  conn(): number {
    return this.live?.conn?.() ?? 0;
  }

  async submit(text: string, parts?: readonly ContentPart[]): Promise<unknown> {
    const conn = await this.attached();
    return parts && parts.length > 0 ? conn.submit(text, parts) : conn.submit(text);
  }
  async cancel(turn: string): Promise<void> {
    return (await this.attached()).cancel(turn);
  }
  async answer(prompt: string, answer: ConsentAnswer): Promise<void> {
    return (await this.attached()).answer(prompt, answer);
  }
  async intent(surface: string, value: unknown): Promise<void> {
    return (await this.attached()).intent(surface, value);
  }
  async uiIntent(node: string, action: string, value: unknown): Promise<void> {
    return (await this.attached()).uiIntent(node, action, value);
  }

  /** A changed file, both sides, read on its node (`workspace.read`, harness decisions 0051, 0056); a side git or the disk lacks is empty. */
  async readDiff(path: string): Promise<{ old: string; new: string }> {
    await this.attached();
    const side = (base: boolean) =>
      workspaceRead(this.transport!, { session: this.session, path, base }).then(
        (f) => sideText(f, base),
        (e: unknown) => {
          if (workspaceErrorCode(e) === "not_found") return "";
          throw e;
        },
      );
    const [old, now] = await Promise.all([side(true), side(false)]);
    return { old, new: now };
  }
}
