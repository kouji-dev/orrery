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
  workspaceErrorCode,
  workspaceRead,
} from "@getorrery/client";

import { errorText } from "../api/cloud-api";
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
  /** `onStatus`: a line to show while it waits (starting, reconnecting), `null` once frames flow. */
  open(machine: string, session: string, onStatus?: (status: string | null) => void): ChatConnection;
}

export const SESSION_STREAMS = new InjectionToken<SessionStreams>("SESSION_STREAMS", {
  providedIn: "root",
  factory: () => inject(RelayStreams),
});


/** The relay's words, turned into what to do (relay down, machine offline, no token, no session yet). */
export function explainRelayError(raw: string, relay: string): { message: string; retry: "now" | "soon" | "never"; badToken: boolean } {
  const m = raw.replace(/^ws [^:]+:\/\/\S+: /, "");
  if (/has no session|holds no session/.test(m)) {
    return { message: "The session is starting on the machine…", retry: "soon", badToken: false };
  }
  if (/offline/i.test(m)) {
    const why = m.replace(/^refused: /, "");
    return { message: `The machine is offline. ${why}`, retry: "soon", badToken: false };
  }
  if (/revoked or expired|token expired|unauthori[sz]ed|401/i.test(m)) {
    return { message: "The relay refused this browser's token (revoked or expired). Getting a new one…", retry: "now", badToken: true };
  }
  if (/closed before the HelloAck \((1006|1015)/.test(m) || /closed before the HelloAck \(\d+\)$/.test(m)) {
    return {
      message: `The relay is unreachable (${relay}). Check that orrery-relay is running and that this server forwards /relay/attach to it; retrying.`,
      retry: "soon",
      badToken: false,
    };
  }
  if (/refused: /.test(m)) return { message: m.replace(/^refused: /, ""), retry: "never", badToken: false };
  if (/closed \(1006/.test(m)) return { message: `Lost the relay (${relay}). Reconnecting…`, retry: "soon", badToken: false };
  return { message: m, retry: "never", badToken: false };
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

/** How long a fresh session may take to appear on its node before the chat stops waiting. */
export const START_WAIT_MS = 90_000;

/**
 * A session through the relay, over WebSocket (`WebSocketTransport`): the
 * relay carries the session's AG-UI stream and the person's workspace
 * requests (harness decision 0051). The first frames are the late-join snapshot. A session
 * just started through `POST /sessions` is not on its node until the node
 * picks up the command, so "no such session" is waited out; every other
 * failure ends the stream with a sentence that says what to do.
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

  open(machine: string, session: string, onStatus?: (status: string | null) => void): ChatConnection {
    return new RelayConnection(() => this.url(machine, session), this.token, machine, session, onStatus ?? (() => undefined));
  }
}

/** One live attach, re-dialled while the session is starting or the relay is briefly away. */
export class RelayConnection implements ChatConnection {
  private current: ChatConnection | null = null;
  private transport: Transport | null = null;
  private ready: Promise<ChatConnection> | null = null;
  private resolveReady: ((c: ChatConnection) => void) | null = null;

  private readonly address: string;

  constructor(
    private readonly url: () => string,
    private readonly token: RelayToken,
    private readonly machine: string,
    private readonly session: string,
    private readonly onStatus: (status: string | null) => void,
  ) {
    this.address = `${machine}/${session}`;
    this.ready = new Promise((r) => (this.resolveReady = r));
  }

  frames(): AsyncIterable<Frame> {
    return { [Symbol.asyncIterator]: () => this.run() };
  }

  private async *run(): AsyncGenerator<Frame> {
    let started = Date.now();
    let since: number | undefined;
    let tokenRetried = false;
    let delay = 1000;
    for (;;) {
      const url = this.url();
      let token: string;
      try {
        token = await this.token.get(this.machine, this.session);
      } catch (e) {
        throw new Error(errorText(e));
      }
      this.transport = new CheckedTransport(url, token);
      const agui = AguiSession.over(this.transport);
      const conn = sessionConnection(agui, this.address, since);
      this.current = conn;
      let got = false;
      try {
        for await (const f of conn.frames()) {
          if (!got) {
            got = true;
            delay = 1000;
            started = Date.now();
            this.onStatus(null);
            this.resolveReady?.(conn);
          }
          since = f.seq;
          yield f;
        }
        return; // the session hung up
      } catch (e) {
        const why = explainRelayError(errorText(e), url.replace(/\/relay\/attach\/.*$/, ""));
        if (why.badToken && !tokenRetried) {
          tokenRetried = true;
          this.token.forget(this.machine, this.session);
          continue;
        }
        if (why.retry === "never" || Date.now() - started > START_WAIT_MS) {
          this.onStatus(null);
          throw new Error(why.message);
        }
        this.onStatus(why.message);
        await new Promise((r) => setTimeout(r, delay));
        delay = Math.min(delay * 2, 8000);
      }
    }
  }

  private async attached(): Promise<ChatConnection> {
    return this.current ?? (await this.ready!);
  }

  /** This client's connection id on the live attach (harness decision 0058). */
  conn(): number {
    return this.current?.conn?.() ?? 0;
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
