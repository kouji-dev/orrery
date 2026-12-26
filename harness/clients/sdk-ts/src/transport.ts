/**
 * How a client reaches a session: a pluggable transport (platform plan 04).
 *
 * Every transport carries the same three things the pipe listener carries
 * (`orrery-transport/src/listener/pipe.rs` + `frame.rs`):
 *
 * 1. a [`Hello`] out and a [`HelloAck`] back — always JSON, always first;
 * 2. AG-UI [`Frame`]s in, each with its `seq`;
 * 3. control [`Request`]s out.
 *
 * Two implementations ship: [`HttpSseTransport`] (`/events` as SSE, `/control`
 * as JSON, what `orrery serve` speaks today) and [`WebSocketTransport`] (one
 * frame per message, what the relay and the node's WebSocket listener speak).
 * Neither imports anything from `node:`; this file is browser-safe.
 */

import { type Frame, frameOf } from "./events.js";

/** The AG-UI protocol version this client was built against (`orrery_agui::AGUI_PROTOCOL_VERSION`). */
export const AGUI_PROTOCOL_VERSION = "1.0";

/** A control request, as `orrery-proto` spells it. */
export type Request = Record<string, unknown> & { t: string; id: string };

/**
 * The first message on a connection. Always JSON.
 *
 * `format`, `protocol`, `session` and `since` are `orrery_transport::frame::Hello`
 * verbatim. `machine`, `token`, `client` and `draws` are this SDK's additions
 * for the relay and for a browser (which cannot set an `Authorization` header
 * on a WebSocket); a server that does not know them ignores them, as serde
 * does for any unknown field.
 */
export interface Hello {
  format: "json";
  protocol: string;
  /** The session to attach to. */
  session?: string;
  /** The machine the session runs on, when it goes through the relay (`[machine/]session`). */
  machine?: string;
  /** Replay from just after this. Absent means from the start. */
  since?: number;
  /** A bearer token, for transports that cannot carry a header. */
  token?: string;
  /** What this client is, and what it draws (decision 0041 §2, 0042). */
  client?: string;
  draws?: string[];
}

/** What a server says back to a [`Hello`] (`orrery_transport::listener::pipe::HelloAck`). */
export interface HelloAck {
  format: "json";
  protocol: string;
  /** The last `seq` the session has reached. */
  last_seq?: number;
  /** Set when `since` was older than the replay ring: ask the session store. */
  replay_too_old?: number;
  /**
   * This connection's number (harness decision 0058): a flow's question whose
   * `requester.conn` is another is somebody else's. HTTP reads it from the
   * `x-orrery-conn` header of `GET /events`.
   */
  conn?: number;
}

/**
 * A control request the server refused. `message` is the server's words (what
 * to do); `code` is the stable reason when the request has one
 * (`workspace.*`, harness decision 0051): the reply's `code` on a WebSocket,
 * the `x-orrery-code` header over HTTP.
 */
export class ControlError extends Error {
  readonly code: string | undefined;
  constructor(message: string, code?: string) {
    super(message);
    this.name = "ControlError";
    this.code = code;
  }
}

/** Called with every frame, in order. */
export type FrameListener = (frame: Frame) => void;

/** Called once when the stream ends: `undefined` for a clean close, the error otherwise. */
export type CloseListener = (error?: Error) => void;

/** Stops a subscription. */
export type Unsubscribe = () => void;

/**
 * One way to reach a session. Every client draws through one of these; none
 * knows which.
 *
 * The contract, checked by `test/transport.test.ts` against both
 * implementations:
 *
 * - `connect` sends the [`Hello`] and resolves with the [`HelloAck`]. Frames
 *   replayed from `since` arrive after it, through `subscribe`.
 * - `subscribe` may be called before or after `connect`; frames that arrive
 *   with no subscriber are buffered and handed to the first one, so none is
 *   lost between the two calls.
 * - `send` delivers one [`Request`]. It resolves with the server's answer
 *   (HTTP: the `/control` body; WebSocket: the `value` of the `reply` message
 *   whose `reqId` is `request.id`, harness decision 0045) and rejects with the
 *   server's error text when it refuses.
 * - `close` ends the stream; every close listener is told once.
 */
export interface Transport {
  /** What this transport is called in messages: `http`, `ws`. */
  readonly kind: string;
  connect(hello: Hello): Promise<HelloAck>;
  send(request: Request): Promise<unknown>;
  subscribe(onFrame: FrameListener, onClose?: CloseListener): Unsubscribe;
  close(): Promise<void>;
}

/**
 * The frames of a transport as an async iterable: ends when the transport
 * closes, throws when it fails.
 */
export function framesOf(transport: Transport): AsyncIterable<Frame> {
  return {
    [Symbol.asyncIterator](): AsyncIterator<Frame> {
      const queue: Frame[] = [];
      let done = false;
      let failure: Error | undefined;
      let wake: (() => void) | undefined;
      const stop = transport.subscribe(
        (raw) => {
          // Any transport, ours or a host's own (the desktop app's), reads the wire.
          const frame = frameOf(raw);
          if (!frame) return;
          queue.push(frame);
          wake?.();
        },
        (error) => {
          done = true;
          failure = error;
          wake?.();
        },
      );
      return {
        async next(): Promise<IteratorResult<Frame>> {
          for (;;) {
            const frame = queue.shift();
            if (frame !== undefined) return { value: frame, done: false };
            if (failure) throw failure;
            if (done) return { value: undefined, done: true };
            await new Promise<void>((r) => (wake = r));
            wake = undefined;
          }
        },
        async return(): Promise<IteratorResult<Frame>> {
          stop();
          done = true;
          return { value: undefined, done: true };
        },
      };
    },
  };
}

/**
 * Fan-out with a buffer: frames that arrive before anyone subscribes are kept
 * for the first subscriber. Shared by both transports.
 */
export class FrameHub {
  private readonly frames = new Set<FrameListener>();
  private readonly closes = new Set<CloseListener>();
  private pending: Frame[] = [];
  private ended: { error?: Error } | null = null;

  subscribe(onFrame: FrameListener, onClose?: CloseListener): Unsubscribe {
    this.frames.add(onFrame);
    if (onClose) this.closes.add(onClose);
    if (this.pending.length > 0) {
      const held = this.pending;
      this.pending = [];
      for (const f of held) onFrame(f);
    }
    if (this.ended && onClose) onClose(this.ended.error);
    return () => {
      this.frames.delete(onFrame);
      if (onClose) this.closes.delete(onClose);
    };
  }

  push(frame: Frame): void {
    if (this.frames.size === 0) {
      this.pending.push(frame);
      return;
    }
    for (const f of [...this.frames]) f(frame);
  }

  end(error?: Error): void {
    if (this.ended) return;
    this.ended = error ? { error } : {};
    for (const c of [...this.closes]) c(error);
  }

  get isEnded(): boolean {
    return this.ended !== null;
  }
}

/**
 * Where a session lives: `[machine/]session`.
 *
 * A bare `session` is on the machine the transport reaches directly (the local
 * node, or the node a URL names). `machine/session` goes through the relay,
 * which routes by the pair (platform architecture, "A client attaches").
 */
export interface SessionAddress {
  machine: string | null;
  session: string;
}

/** Parse `[machine/]session`. Throws, saying the form, on anything else. */
export function parseAddress(raw: string): SessionAddress {
  const text = raw.trim();
  const parts = text.split("/");
  const ok = (s: string | undefined): s is string => s !== undefined && s !== "" && !/\s/.test(s);
  if (parts.length === 1 && ok(parts[0])) return { machine: null, session: parts[0] };
  if (parts.length === 2 && ok(parts[0]) && ok(parts[1])) return { machine: parts[0], session: parts[1] };
  throw new Error(`\`${raw}\` is not a session address: expected \`session\` or \`machine/session\``);
}

/** The address as text: `machine/session`, or `session`. */
export function formatAddress(a: SessionAddress): string {
  return a.machine ? `${a.machine}/${a.session}` : a.session;
}
