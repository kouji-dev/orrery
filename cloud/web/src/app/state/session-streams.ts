import { Injectable, InjectionToken, inject } from "@angular/core";
import { type ChatConnection, type ConsentAnswer, sessionConnection } from "@orrery/chat";
import {
  AguiSession,
  type CloseListener,
  type Frame,
  type FrameListener,
  type Hello,
  type HelloAck,
  type Request,
  type Transport,
  type Unsubscribe,
  WebSocketTransport,
} from "@orrery/client";

import { CloudApi, errorText } from "../api/cloud-api";
import { CloudStore } from "./cloud.store";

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

const TOKEN_KEY = "orrery.cloud.relay-token";

/**
 * This browser's client token for the relay.
 *
 * The web session is an HttpOnly cookie the page cannot read, and a browser
 * cannot put a header on a WebSocket, so the chat presents a **client** token
 * in its `Hello` (harness decision 0045 §5). The browser gets one the way
 * every other screen does: a device code (`POST /pair/start {kind: "client"}`)
 * that the signed-in person approves at once (`/pair/approve`) and that is
 * traded for the token (`/pair/poll`). It shows up under Settings → paired
 * screens and can be revoked there. Kept per account in `localStorage`.
 */
@Injectable({ providedIn: "root" })
export class RelayToken {
  private readonly api = inject(CloudApi);
  private readonly store = inject(CloudStore);
  private pending: Promise<string> | null = null;

  private key(): string {
    return `${TOKEN_KEY}.${this.store.me()?.account.id ?? "anon"}`;
  }

  /** The stored token, or a fresh one. */
  get(): Promise<string> {
    const held = this.read();
    if (held) return Promise.resolve(held);
    this.pending ??= this.mint().finally(() => (this.pending = null));
    return this.pending;
  }

  /** The relay refused it (revoked, expired): forget it so the next `get` mints one. */
  forget(): void {
    try {
      localStorage.removeItem(this.key());
    } catch {
      /* no storage */
    }
  }

  private read(): string | null {
    try {
      return localStorage.getItem(this.key());
    } catch {
      return null;
    }
  }

  private async mint(): Promise<string> {
    try {
      const start = await this.api.pairStart("client", `Web chat · ${browserLabel()}`);
      await this.api.pairApprove(start.user_code);
      const got = await this.api.pairPoll(start.device_code);
      try {
        localStorage.setItem(this.key(), got.access_token);
      } catch {
        /* no storage: minted again next time */
      }
      return got.access_token;
    } catch (e) {
      throw new Error(`No relay token for this browser: ${errorText(e)} Sign out and in again, then reopen the session.`);
    }
  }
}

function browserLabel(): string {
  if (typeof navigator === "undefined") return "browser";
  const ua = navigator.userAgent;
  const b = /Edg\//.test(ua) ? "Edge" : /Firefox\//.test(ua) ? "Firefox" : /Chrome\//.test(ua) ? "Chrome" : /Safari\//.test(ua) ? "Safari" : "browser";
  return /Android|iPhone|iPad/.test(ua) ? `${b} (phone)` : b;
}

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
  if (/unknown, revoked or expired token|unauthori[sz]ed|401/i.test(m)) {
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
 * relay carries the session's AG-UI stream and nothing else (platform
 * decision 0007 §3). The first frames are the late-join snapshot. A session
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
    return new RelayConnection(() => this.url(machine, session), this.token, `${machine}/${session}`, onStatus ?? (() => undefined));
  }
}

/** One live attach, re-dialled while the session is starting or the relay is briefly away. */
class RelayConnection implements ChatConnection {
  private current: ChatConnection | null = null;
  private ready: Promise<ChatConnection> | null = null;
  private resolveReady: ((c: ChatConnection) => void) | null = null;

  constructor(
    private readonly url: () => string,
    private readonly token: RelayToken,
    private readonly address: string,
    private readonly onStatus: (status: string | null) => void,
  ) {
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
        token = await this.token.get();
      } catch (e) {
        throw new Error(errorText(e));
      }
      const agui = AguiSession.over(new CheckedTransport(url, token));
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
          this.token.forget();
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

  private async conn(): Promise<ChatConnection> {
    return this.current ?? (await this.ready!);
  }

  async submit(text: string): Promise<unknown> {
    return (await this.conn()).submit(text);
  }
  async cancel(turn: string): Promise<void> {
    return (await this.conn()).cancel(turn);
  }
  async answer(prompt: string, answer: ConsentAnswer): Promise<void> {
    return (await this.conn()).answer(prompt, answer);
  }
  async intent(surface: string, value: unknown): Promise<void> {
    return (await this.conn()).intent(surface, value);
  }
  async uiIntent(node: string, action: string, value: unknown): Promise<void> {
    return (await this.conn()).uiIntent(node, action, value);
  }
}
