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
 * As on the pipe, a request has no reply on the wire: what it did shows up as
 * frames. `send` resolves with `null`.
 *
 * Browser-safe. In Node ≥ 22 the global `WebSocket` works; any other
 * implementation (the `ws` package) can be passed as `WebSocket`.
 */

import type { Frame } from "./events.js";
import {
  type CloseListener,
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
          const ack = value as Partial<HelloAck> & { error?: string };
          if (typeof ack.error === "string" || typeof ack.protocol !== "string") {
            reject(new Error(`ws ${this.url}: refused: ${ack.error ?? body.slice(0, 200)}`));
            socket.close(1000, "refused");
            return;
          }
          resolve({ format: "json", ...ack } as HelloAck);
          return;
        }
        const frame = value as Frame;
        if (typeof frame !== "object" || frame === null || typeof frame.seq !== "number") return;
        hub.push(frame);
      });
      socket.addEventListener("error", () => {
        // The close event follows with the code; that is where it is reported.
      });
      socket.addEventListener("close", (event) => {
        if (this.socket === socket) this.socket = null;
        const clean = event.code === 1000 || event.code === 1005;
        const why = new Error(`ws ${this.url}: closed (${event.code}${event.reason ? ` ${event.reason}` : ""})`);
        if (!acked) {
          acked = true;
          reject(new Error(`ws ${this.url}: closed before the HelloAck (${event.code}${event.reason ? ` ${event.reason}` : ""})`));
        }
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
    socket.send(JSON.stringify(request));
    return null;
  }

  async close(): Promise<void> {
    const socket = this.socket;
    this.socket = null;
    socket?.close(1000, "bye");
    this.hub.end();
  }
}
