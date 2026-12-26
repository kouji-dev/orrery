/**
 * Orrery Cloud's event stream (platform decision 0024, plan 14 "Events"):
 * `GET /api/v1/events` as Server-Sent Events, account-scoped. Each event names
 * what changed (ids and a version, never content); a client re-reads it
 * through the routes it already uses. `reset` means refresh everything.
 *
 * - [`SseParser`]: `text/event-stream` text in, events out, chunk by chunk
 *   (the desktop app feeds it what its Rust side reads; a browser feeds it `fetch`'s body).
 * - [`cloudEvents`]: the `fetch`-streaming client (headers, so not `EventSource`):
 *   the token in `Authorization`, never the query, and `Last-Event-ID` to resume.
 * - [`backoffMs`]: the reconnect delay, 1 s doubling to 30 s.
 *
 * Browser-safe: `fetch`, `ReadableStream` and `TextDecoder` only.
 */

/** One server-sent event. `event` is `message` when the block named none. */
export interface SseEvent {
  id?: string;
  event: string;
  data: string;
}

/**
 * An incremental `text/event-stream` parser (the WHATWG rules that matter
 * here): `\n`, `\r\n` or `\r` end a line, a blank line ends an event, `:` lines
 * are comments (Cloud's `: ping`), `data:` lines join with `\n`, `id:` is kept
 * as [`lastEventId`] for the reconnect.
 */
export class SseParser {
  /** The last `id:` seen: what `Last-Event-ID` sends back. */
  lastEventId: string | undefined;
  private buffer = "";
  private event = "";
  private data: string[] = [];
  private id: string | undefined;

  /** Feed text; get the events it completed. */
  push(text: string): SseEvent[] {
    this.buffer += text;
    const out: SseEvent[] = [];
    let start = 0;
    for (let i = 0; i < this.buffer.length; i += 1) {
      const c = this.buffer[i];
      if (c !== "\n" && c !== "\r") continue;
      // A `\r` last in the buffer may be half of a `\r\n`: wait for the next chunk.
      if (c === "\r" && i === this.buffer.length - 1) break;
      this.line(this.buffer.slice(start, i), out);
      if (c === "\r" && this.buffer[i + 1] === "\n") i += 1;
      start = i + 1;
    }
    this.buffer = this.buffer.slice(start);
    return out;
  }

  private line(line: string, out: SseEvent[]): void {
    if (line === "") {
      if (this.data.length > 0 || this.event) {
        out.push({ ...(this.id !== undefined ? { id: this.id } : {}), event: this.event || "message", data: this.data.join("\n") });
      }
      this.event = "";
      this.data = [];
      this.id = undefined;
      return;
    }
    if (line.startsWith(":")) return;
    const at = line.indexOf(":");
    const field = at < 0 ? line : line.slice(0, at);
    let value = at < 0 ? "" : line.slice(at + 1);
    if (value.startsWith(" ")) value = value.slice(1);
    switch (field) {
      case "event":
        this.event = value;
        break;
      case "data":
        this.data.push(value);
        break;
      case "id":
        if (!value.includes("\0")) {
          this.id = value;
          this.lastEventId = value;
        }
        break;
      default:
        break; // `retry` and unknown fields: the client keeps its own backoff
    }
  }
}

/** What a Cloud event names (plan 14 "Events"). Unknown kinds are dropped by [`cloudEventOf`]. */
export type CloudEvent =
  | { kind: "machine"; machine_id: string; host_id?: string; version?: number }
  | { kind: "host"; host_id: string; version?: number }
  | {
      kind: "session";
      session_id: string;
      machine_id: string;
      change: "started" | "state" | "title" | "ended" | "deleted" | string;
      version?: number;
    }
  | { kind: "lease"; session_id: string; machine_id: string; epoch: number; handoff_id?: string; version?: number }
  | { kind: "config"; keys: string[]; machine_id?: string; version?: number }
  | { kind: "reset" };

/** An SSE event as a [`CloudEvent`], or `null` for a kind or body this client does not know. */
export function cloudEventOf(e: SseEvent): CloudEvent | null {
  let v: Record<string, unknown> = {};
  try {
    const parsed: unknown = e.data ? JSON.parse(e.data) : {};
    if (parsed && typeof parsed === "object") v = parsed as Record<string, unknown>;
  } catch {
    if (e.event !== "reset") return null;
  }
  const str = (k: string) => (typeof v[k] === "string" ? (v[k] as string) : undefined);
  switch (e.event) {
    case "reset":
      return { kind: "reset" };
    case "machine":
      return str("machine_id") ? ({ ...v, kind: "machine" } as CloudEvent) : null;
    case "host":
      return str("host_id") ? ({ ...v, kind: "host" } as CloudEvent) : null;
    case "session":
      return str("session_id") && str("machine_id") ? ({ ...v, kind: "session" } as CloudEvent) : null;
    case "lease":
      return str("session_id") && typeof v["epoch"] === "number" ? ({ ...v, kind: "lease" } as CloudEvent) : null;
    case "config":
      return Array.isArray(v["keys"]) ? ({ ...v, kind: "config" } as CloudEvent) : null;
    default:
      return null;
  }
}

/** The wait before reconnect attempt `attempt` (0-based): 1 s, 2 s, 4 s … at most 30 s. */
export function backoffMs(attempt: number, firstMs = 1_000, maxMs = 30_000): number {
  return Math.min(maxMs, firstMs * 2 ** Math.max(0, Math.min(attempt, 30)));
}

/** `GET /events` refused: `status` 401 means sign in again. */
export class CloudEventsError extends Error {
  constructor(
    message: string,
    readonly status: number,
  ) {
    super(message);
    this.name = "CloudEventsError";
  }
}

export interface CloudEventsOptions {
  /** `https://cloud/api/v1/events`. */
  url: string;
  /** A person or client token: sent as `Authorization: Bearer`. */
  token: string;
  /** Resume after this event (`Last-Event-ID`). */
  lastEventId?: string;
  signal?: AbortSignal;
  /** `fetch` (the global one when absent). */
  fetch?: typeof fetch;
}

/**
 * Read Cloud's event stream until it ends, the signal aborts, or it breaks
 * (thrown). Every event carries the `id` to resume from. A refusal throws a
 * [`CloudEventsError`] with the status.
 */
export async function* cloudEvents(options: CloudEventsOptions): AsyncGenerator<SseEvent> {
  const f = options.fetch ?? fetch;
  const response = await f(options.url, {
    headers: {
      accept: "text/event-stream",
      Authorization: `Bearer ${options.token}`,
      ...(options.lastEventId ? { "Last-Event-ID": options.lastEventId } : {}),
    },
    ...(options.signal ? { signal: options.signal } : {}),
  });
  if (!response.ok || !response.body) {
    const why = await response.text().catch(() => "");
    throw new CloudEventsError(`GET /events: ${response.status}${why ? ` ${why}` : ""}`, response.status);
  }
  const reader = response.body.getReader();
  const decoder = new TextDecoder();
  const parser = new SseParser();
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) return;
      for (const e of parser.push(decoder.decode(value, { stream: true }))) yield e;
    }
  } finally {
    reader.releaseLock();
  }
}
