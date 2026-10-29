import type { CloudEvent } from "../api/types";

/** Incremental `text/event-stream` parser: feed chunks, get whole events. Comments (`: ping`) are dropped. */
export class SseParser {
  private buf = "";
  private id: string | null = null;
  private kind = "message";
  private data: string[] = [];
  /** The last `id:` seen, for `Last-Event-ID` on reconnect. */
  lastId: string | null = null;

  push(chunk: string): CloudEvent[] {
    this.buf += chunk;
    const out: CloudEvent[] = [];
    let at: number;
    while ((at = this.buf.search(/\r\n|\n|\r/)) >= 0) {
      const line = this.buf.slice(0, at);
      const eol = this.buf.slice(at).startsWith("\r\n") ? 2 : 1;
      // A lone trailing \r may be half of \r\n: wait for the next chunk.
      if (this.buf[at] === "\r" && eol === 1 && at + 1 === this.buf.length) break;
      this.buf = this.buf.slice(at + eol);
      const ev = this.line(line);
      if (ev) out.push(ev);
    }
    return out;
  }

  private line(line: string): CloudEvent | null {
    if (line === "") {
      if (this.data.length === 0 && this.kind === "message") return null;
      const raw = this.data.join("\n");
      let data: Record<string, unknown> = {};
      try {
        const j: unknown = raw ? JSON.parse(raw) : {};
        if (j && typeof j === "object") data = j as Record<string, unknown>;
      } catch {
        /* a non-JSON payload: the kind alone still says what to refresh */
      }
      const ev: CloudEvent = { id: this.id, kind: this.kind, data };
      this.kind = "message";
      this.data = [];
      return ev;
    }
    if (line.startsWith(":")) return null;
    const i = line.indexOf(":");
    const field = i < 0 ? line : line.slice(0, i);
    let value = i < 0 ? "" : line.slice(i + 1);
    if (value.startsWith(" ")) value = value.slice(1);
    if (field === "event") this.kind = value;
    else if (field === "data") this.data.push(value);
    else if (field === "id" && !value.includes("\0")) {
      this.id = value;
      this.lastId = value;
    }
    return null;
  }
}

export interface EventStreamOptions {
  fetchFn: typeof fetch;
  url: string;
  onEvent: (e: CloudEvent) => void;
  /** True once the stream answered 200, false when it dropped (the store polls meanwhile). */
  onState: (up: boolean) => void;
  /** Extra headers (a bearer token for a non-cookie client). The web session rides on its cookie. */
  headers?: Record<string, string>;
  /** Silence longer than this (the server pings every 20 s) counts as a dead stream. */
  idleMs?: number;
}

/** Backoff after a drop: 1 s doubling to 30 s. */
export const backoff = (attempt: number): number => Math.min(30_000, 1000 * 2 ** attempt);

/**
 * Read `GET /events` with `fetch` streaming (not `EventSource`, so headers work), resuming with
 * `Last-Event-ID` and reconnecting on its own. Returns a stop function.
 */
export function openEventStream(o: EventStreamOptions): () => void {
  const ctl = new AbortController();
  const parser = new SseParser();
  const idleMs = o.idleMs ?? 45_000;
  void (async () => {
    let attempt = 0;
    while (!ctl.signal.aborted) {
      const attemptCtl = new AbortController();
      const stopAttempt = () => attemptCtl.abort();
      ctl.signal.addEventListener("abort", stopAttempt, { once: true });
      let idle: ReturnType<typeof setTimeout> | undefined;
      const bump = () => {
        clearTimeout(idle);
        idle = setTimeout(stopAttempt, idleMs);
      };
      try {
        const headers: Record<string, string> = { Accept: "text/event-stream", ...o.headers };
        if (parser.lastId) headers["Last-Event-ID"] = parser.lastId;
        bump();
        const res = await o.fetchFn(o.url, { credentials: "include", headers, signal: attemptCtl.signal });
        if (!res.ok || !res.body) throw new Error(`events ${res.status}`);
        attempt = 0;
        o.onState(true);
        const reader = res.body.getReader();
        const dec = new TextDecoder();
        for (;;) {
          const { done, value } = await reader.read();
          if (done) break;
          bump();
          for (const e of parser.push(dec.decode(value, { stream: true }))) o.onEvent(e);
        }
      } catch {
        /* dropped or refused: back off below */
      } finally {
        clearTimeout(idle);
        ctl.signal.removeEventListener("abort", stopAttempt);
      }
      if (ctl.signal.aborted) break;
      o.onState(false);
      await new Promise((r) => setTimeout(r, backoff(attempt++)));
    }
  })();
  return () => ctl.abort();
}
