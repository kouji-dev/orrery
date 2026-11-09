/**
 * The HTTP + SSE transport: what `orrery serve`'s HTTP listener speaks
 * (`orrery-transport/src/listener/http.rs`).
 *
 * - The [`Hello`] becomes `GET /events?since=…&client=…&draws=…`, parsed as
 *   SSE. HTTP has no first frame, so the [`HelloAck`] is the response status:
 *   a 200 is an ack, anything else is the host's refusal, in its own words.
 * - A [`Request`] is `POST /control`, and its JSON body is the answer.
 *
 * Browser-safe: `fetch`, `ReadableStream` and `TextDecoder` only.
 */

import { type Frame, frameOf } from "./events.js";
import {
  AGUI_PROTOCOL_VERSION,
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

/** `http(s)://host:port`, plus an optional bearer token. */
export interface HttpTransportOptions {
  url: string;
  token?: string;
}

export class HttpSseTransport implements Transport {
  readonly kind = "http";
  readonly url: string;
  private readonly token: string | undefined;
  private hub = new FrameHub();
  private abort: AbortController | null = null;
  /** The subscription's number from `GET /events` (decision 0058), sent back on every `POST /control`. */
  private conn: string | null = null;

  constructor(options: HttpTransportOptions) {
    this.url = options.url.replace(/\/+$/, "");
    this.token = options.token;
  }

  /** The headers every request carries. */
  headers(): Record<string, string> {
    return {
      "content-type": "application/json",
      ...(this.token ? { Authorization: `Bearer ${this.token}` } : {}),
      // Without it a request is anonymous: it answers no question and no consent.
      ...(this.conn !== null ? { "x-orrery-conn": this.conn } : {}),
    };
  }

  async connect(hello: Hello): Promise<HelloAck> {
    this.abort?.abort();
    // A fresh stream for every connect: a re-attach must not see the old one's frames.
    if (this.hub.isEnded || this.abort) this.hub = new FrameHub();
    const abort = new AbortController();
    this.abort = abort;
    this.conn = null;
    const params = new URLSearchParams();
    if (hello.since !== undefined) params.set("since", String(hello.since));
    if (hello.session !== undefined) params.set("session", hello.session);
    if (hello.machine !== undefined) params.set("machine", hello.machine);
    if (hello.client !== undefined) {
      params.set("client", hello.client);
      params.set("draws", (hello.draws ?? []).join(","));
    }
    const query = params.size > 0 ? `?${params.toString()}` : "";
    const response = await fetch(`${this.url}/events${query}`, {
      headers: this.headers(),
      signal: abort.signal,
    });
    if (!response.ok || !response.body) {
      // A refusal says why in its body (a required element missing).
      const why = response.ok ? "" : await response.text().catch(() => "");
      throw new Error(`GET /events: ${response.status}${why ? ` ${why}` : ""}`);
    }
    this.conn = response.headers.get("x-orrery-conn");
    const hub = this.hub;
    void this.pump(response.body, hub, abort.signal);
    // `<n>.<mark>`: the number is the connection; the whole value goes back.
    const conn = Number((this.conn ?? "").split(".")[0] || NaN);
    return { format: "json", protocol: AGUI_PROTOCOL_VERSION, ...(Number.isInteger(conn) ? { conn } : {}) };
  }

  subscribe(onFrame: FrameListener, onClose?: CloseListener): Unsubscribe {
    return this.hub.subscribe(onFrame, onClose);
  }

  async send(request: Request): Promise<unknown> {
    const response = await fetch(`${this.url}/control`, {
      method: "POST",
      headers: this.headers(),
      body: JSON.stringify(request),
    });
    // The host's refusal says what was wrong ("no state `theme.history`
    // visible here"): keep it, rather than a bare status.
    if (!response.ok) {
      throw new ControlError(
        `POST /control: ${response.status} ${await response.text().catch(() => "")}`.trim(),
        response.headers.get("x-orrery-code") ?? undefined,
      );
    }
    return response.json();
  }

  async close(): Promise<void> {
    this.abort?.abort();
    this.abort = null;
    this.hub.end();
  }

  private async pump(body: ReadableStream<Uint8Array>, hub: FrameHub, signal: AbortSignal): Promise<void> {
    try {
      for await (const frame of sse(body)) {
        if (signal.aborted) break;
        hub.push(frame);
      }
      hub.end();
    } catch (e) {
      hub.end(signal.aborted ? undefined : e instanceof Error ? e : new Error(String(e)));
    }
  }
}

/** An SSE body, as frames: every `data: ` line of every event block. */
export async function* sse(body: ReadableStream<Uint8Array>): AsyncGenerator<Frame> {
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let buffer = "";
  for (;;) {
    const { done, value } = await reader.read();
    if (done) return;
    buffer += decoder.decode(value, { stream: true }).replace(/\r\n/g, "\n");
    let at = buffer.indexOf("\n\n");
    while (at >= 0) {
      const block = buffer.slice(0, at);
      buffer = buffer.slice(at + 2);
      for (const line of block.split("\n")) {
        if (!line.startsWith("data: ")) continue;
        const frame = frameOf(JSON.parse(line.slice("data: ".length)));
        if (frame) yield frame;
      }
      at = buffer.indexOf("\n\n");
    }
  }
}
