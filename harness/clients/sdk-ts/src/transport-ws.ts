/**
 * The WebSocket transport: the pipe listener's protocol, one frame per
 * message (platform plan 02, "WebSocket listener: one frame per message,
 * unchanged").
 *
 * The pipe frames each body with a `u32` length (`orrery-transport/src/frame.rs`);
 * a WebSocket message already has a length, so the body *is* the message:
 *
 * 1. client → server: the [`Hello`], JSON text;
 * 2. server → client: the [`HelloAck`], JSON text;
 * 3. server → client: one AG-UI frame per message, replay first;
 * 4. client → server: one `orrery_proto::Request` per message.
 *
 * Only JSON: CBOR is negotiable on the pipe, but a browser has no CBOR codec
 * and the relay forwards bytes it never decodes (platform invariant 5).
 *
 * Every request is answered by a reply message (harness decision 0045):
 * `{"t":"reply","reqId":"<request id>","ok":true,"value":…}` or
 * `{"t":"reply","reqId":"…","ok":false,"error":"what to do"}`. Replies carry
 * no `seq`; frames always have `seq` and never `t`. `send` resolves with the
 * `value` or rejects with the `error`, matched on `request.id` == `reqId`;
 * it rejects on close, and after 30 s with no reply.
 *
 * Browser-safe. In Node ≥ 22 the global `WebSocket` works; any other
 * implementation (the `ws` package) can be passed as `WebSocket`.
 */

import type { Frame } from "./events.js";
import {
  type CloseListener,
  ControlError,
  FrameHub,
  type FrameListener,
  type Hello,
  type HelloAck,
  type Request,
  type Transport,
  type Unsubscribe,
} from "./transport.js";

/** The part of the WHATWG `WebSocket` this transport uses. */
export interface WebSocketLike {
  readonly readyState: number;
  binaryType: string;
  send(data: string): void;
  close(code?: number, reason?: string): void;
  addEventListener(type: "open", listener: () => void): void;
  addEventListener(type: "message", listener: (event: { data: unknown }) => void): void;
  addEventListener(type: "close", listener: (event: { code: number; reason: string }) => void): void;
  addEventListener(type: "error", listener: (event: unknown) => void): void;
}

/** A `WebSocket` constructor: the global one, or `ws`'s. */
export type WebSocketCtor = new (url: string, protocols?: string | string[]) => WebSocketLike;

export interface WebSocketTransportOptions {
  /** `ws(s)://host:port/path`. */
  url: string;
  /** Sent in the [`Hello`]: a browser cannot put a header on a WebSocket. */
  token?: string;
  /** The implementation; the global `WebSocket` when absent. */
  WebSocket?: WebSocketCtor;
}

const OPEN = 1;
/** How long `send` waits for its reply. */
const REPLY_TIMEOUT_MS = 30_000;

interface Pending {
  resolve(value: unknown): void;
  reject(error: Error): void;
  timer: ReturnType<typeof setTimeout>;
}

function text(data: unknown): string | null {
  if (typeof data === "string") return data;
  if (data instanceof ArrayBuffer) return new TextDecoder().decode(data);
  if (ArrayBuffer.isView(data)) return new TextDecoder().decode(data as Uint8Array);
  // `ws` hands a Buffer[] for fragmented messages when asked for "nodebuffer".
  if (Array.isArray(data)) return data.map((d) => text(d) ?? "").join("");
  return null;
}

export class WebSocketTransport implements Transport {
  readonly kind = "ws";
  private readonly url: string;
  private readonly token: string | undefined;
  private readonly Ctor: WebSocketCtor;
  private socket: WebSocketLike | null = null;
  private hub = new FrameHub();
  private readonly pending = new Map<string, Pending>();

  constructor(options: WebSocketTransportOptions) {
    this.url = options.url;
    this.token = options.token;
    const ctor = options.WebSocket ?? (globalThis as { WebSocket?: WebSocketCtor }).WebSocket;
    if (!ctor) {
      throw new Error("no WebSocket here: pass one as `WebSocket` (in Node < 22, the `ws` package)");
    }
    this.Ctor = ctor;
  }

  connect(hello: Hello): Promise<HelloAck> {
    if (this.socket) this.socket.close(1000, "reconnect");
    if (this.hub.isEnded || this.socket) this.hub = new FrameHub();
    const hub = this.hub;
    const socket = new this.Ctor(this.url);
    socket.binaryType = "arraybuffer";
    this.socket = socket;
    const first: Hello = { ...hello, format: "json", ...(this.token && hello.token === undefined ? { token: this.token } : {}) };

    return new Promise<HelloAck>((resolve, reject) => {
      let acked = false;
      socket.addEventListener("open", () => socket.send(JSON.stringify(first)));
      socket.addEventListener("message", (event) => {
        const body = text(event.data);
        if (body === null) return;
        let value: unknown;
        try {
          value = JSON.parse(body);
        } catch {
          // Like the pipe's reader: a body that does not parse is skipped.
          if (!acked) {
            acked = true;
            reject(new Error(`ws ${this.url}: the first message is not a HelloAck: ${body.slice(0, 120)}`));
            socket.close(1002, "bad handshake");
          }
          return;
        }
        if (!acked) {
          acked = true;
          // A refusal is a `HelloAck` with `refused` (what the pipe, the
          // node's `/ws` and the relay send), or `{error}`.
          const ack = value as Partial<HelloAck> & { error?: string; refused?: string };
          const no = ack.refused ?? ack.error;
          if (typeof no === "string" || typeof ack.protocol !== "string") {
            reject(new Error(`ws ${this.url}: refused: ${no ?? body.slice(0, 200)}`));
            socket.close(1000, "refused");
            return;
          }
          resolve({ format: "json", ...ack } as HelloAck);
          return;
        }
        const reply = value as { t?: unknown; reqId?: unknown; ok?: unknown; value?: unknown; error?: unknown; code?: unknown };
        if (typeof reply === "object" && reply !== null && reply.t === "reply") {
          if (typeof reply.reqId !== "string") return;
          const waiting = this.pending.get(reply.reqId);
          if (!waiting) return;
          this.pending.delete(reply.reqId);
          clearTimeout(waiting.timer);
          if (reply.ok === true) waiting.resolve(reply.value ?? null);
          else
            waiting.reject(
              new ControlError(
                typeof reply.error === "string" ? reply.error : "the server refused the request",
                typeof reply.code === "string" ? reply.code : undefined,
              ),
            );
          return;
        }
        const frame = value as Frame;
        if (typeof frame !== "object" || frame === null || typeof frame.seq !== "number") return;
        hub.push(frame);
      });
      socket.addEventListener("error", () => {
        // The close event follows with the code, and is where it is reported,
        // except before the handshake: Node's global WebSocket (undici) fires
        // only `error` when the upgrade is refused (a 401 from the relay) or
        // the certificate is not trusted, and never `close`. Without this the
        // connect waits forever.
        if (acked) return;
        acked = true;
        const why = new Error(
          `ws ${this.url}: could not open the WebSocket (refused, unreachable, or a certificate this process does not trust)`,
        );
        reject(why);
        if (this.socket === socket) this.socket = null;
        this.failPending(why);
        hub.end(why);
        try {
          socket.close();
        } catch {
          // Already closed.
        }
      });
      socket.addEventListener("close", (event) => {
        if (this.socket === socket) this.socket = null;
        const clean = event.code === 1000 || event.code === 1005;
        const why = new Error(`ws ${this.url}: closed (${event.code}${event.reason ? ` ${event.reason}` : ""})`);
        if (!acked) {
          acked = true;
          reject(new Error(`ws ${this.url}: closed before the HelloAck (${event.code}${event.reason ? ` ${event.reason}` : ""})`));
        }
        if (this.socket === null) this.failPending(why);
        hub.end(clean ? undefined : why);
      });
    });
  }

  subscribe(onFrame: FrameListener, onClose?: CloseListener): Unsubscribe {
    return this.hub.subscribe(onFrame, onClose);
  }

  async send(request: Request): Promise<unknown> {
    const socket = this.socket;
    if (!socket || socket.readyState !== OPEN) {
      throw new Error(`ws ${this.url}: not connected; call connect() first`);
    }
    return new Promise<unknown>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(request.id);
        reject(new Error(`ws ${this.url}: no reply to \`${request.t}\` in ${REPLY_TIMEOUT_MS / 1000} s`));
      }, REPLY_TIMEOUT_MS);
      this.pending.set(request.id, { resolve, reject, timer });
      try {
        socket.send(JSON.stringify(request));
      } catch (error) {
        clearTimeout(timer);
        this.pending.delete(request.id);
        reject(error instanceof Error ? error : new Error(String(error)));
      }
    });
  }

  private failPending(why: Error): void {
    for (const [id, p] of [...this.pending]) {
      clearTimeout(p.timer);
      this.pending.delete(id);
      p.reject(new Error(`${why.message}; the request got no reply`));
    }
  }

  async close(): Promise<void> {
    const socket = this.socket;
    this.socket = null;
    this.failPending(new Error(`ws ${this.url}: closed`));
    socket?.close(1000, "bye");
    this.hub.end();
  }
}
