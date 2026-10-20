import {
  AGUI_PROTOCOL_VERSION,
  type CloseListener,
  type Frame,
  FrameHub,
  type FrameListener,
  type Hello,
  type HelloAck,
  type Request,
  type Transport,
  type Unsubscribe,
} from "@orrery/client";

import type { HarnessBackend } from "./harness-backend";

/**
 * `@orrery/client`'s `HttpSseTransport`, carried over the ADE's IPC: the same
 * `GET /events` and `POST /control`, made by the Rust side (the node sends no
 * CORS headers). The frames are the node's, unchanged.
 *
 * `kind` is not `http` on purpose: `AguiSession` then puts the session in the
 * `Hello` (`?session=`), which is how a node with many sessions picks one
 * (platform plan 01). Every request still carries its own `session`.
 */
export class NodeIpcTransport implements Transport {
  readonly kind = "node-ipc";
  private hub = new FrameHub();
  private stream: number | null = null;
  /** The node's connection for the open stream (harness decision 0058): every request goes as it. */
  private conn: number | null = null;
  private generation = 0;

  constructor(
    private readonly backend: HarnessBackend,
    readonly base: string,
    private readonly token: string | null,
  ) {}

  async connect(hello: Hello): Promise<HelloAck> {
    await this.stop();
    // A fresh stream for every connect: a re-attach must not see the old one's frames.
    if (this.hub.isEnded || this.generation > 0) this.hub = new FrameHub();
    const generation = ++this.generation;
    const hub = this.hub;
    const params = new URLSearchParams();
    if (hello.since !== undefined) params.set("since", String(hello.since));
    if (hello.session !== undefined) params.set("session", hello.session);
    if (hello.client !== undefined) {
      params.set("client", hello.client);
      params.set("draws", (hello.draws ?? []).join(","));
    }
    const opened = await this.backend.events(this.base, this.token, params.toString(), (m) => {
      if (generation !== this.generation) return;
      if (m.t === "frame") {
        try {
          hub.push(JSON.parse(m.data) as Frame);
        } catch (e) {
          hub.end(new Error(`a frame that is not JSON: ${String(e)}`));
        }
      } else {
        hub.end(m.error ? new Error(m.error) : undefined);
      }
    });
    this.stream = opened.id;
    this.conn = opened.conn;
    return { format: "json", protocol: AGUI_PROTOCOL_VERSION, ...(opened.conn !== null ? { conn: opened.conn } : {}) };
  }

  subscribe(onFrame: FrameListener, onClose?: CloseListener): Unsubscribe {
    return this.hub.subscribe(onFrame, onClose);
  }

  send(request: Request): Promise<unknown> {
    return this.backend.control(this.base, this.token, request, this.conn);
  }

  async close(): Promise<void> {
    await this.stop();
    this.generation += 1;
    this.hub.end();
  }

  private async stop(): Promise<void> {
    const id = this.stream;
    this.stream = null;
    this.conn = null;
    if (id !== null) await this.backend.closeEvents(id).catch(() => undefined);
  }
}
