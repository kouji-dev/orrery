/** Plan 14 step 5: the `text/event-stream` parser and the reconnecting reader behind the store. */
import { describe, expect, it, vi } from "vitest";

import { SseParser, backoff, openEventStream } from "../src/app/lib/sse";

describe("SseParser", () => {
  it("parses id, event and JSON data; a ping comment is dropped", () => {
    const p = new SseParser();
    const out = p.push(': ping\n\nid: 4\nevent: session\ndata: {"session_id":"s1","change":"started"}\n\n');
    expect(out).toEqual([{ id: "4", kind: "session", data: { session_id: "s1", change: "started" } }]);
    expect(p.lastId).toBe("4");
  });

  it("joins an event split across chunks, mid-line and mid-CRLF", () => {
    const p = new SseParser();
    expect(p.push("id: 5\r\nevent: con")).toEqual([]);
    expect(p.push('fig\r\ndata: {"keys":["a"]}\r')).toEqual([]);
    expect(p.push("\n\r\n")).toEqual([{ id: "5", kind: "config", data: { keys: ["a"] } }]);
  });

  it("emits several events from one chunk, and multi-line data joins with a newline", () => {
    const p = new SseParser();
    const out = p.push('event: reset\ndata: {}\n\nid: 6\nevent: machine\ndata: {"machine_id":\ndata: "m1"}\n\n');
    expect(out.map((e) => e.kind)).toEqual(["reset", "machine"]);
    expect(out[1]).toEqual({ id: "6", kind: "machine", data: { machine_id: "m1" } });
  });

  it("keeps the event kind when its data is not JSON", () => {
    const out = new SseParser().push("event: lease\ndata: not json\n\n");
    expect(out).toEqual([{ id: null, kind: "lease", data: {} }]);
  });
});

describe("backoff", () => {
  it("1 s doubling to 30 s", () => {
    expect([0, 1, 2, 3, 4, 5, 9].map(backoff)).toEqual([1000, 2000, 4000, 8000, 16000, 30000, 30000]);
  });
});

describe("openEventStream", () => {
  const sse = (text: string) => new Response(new ReadableStream({ start: (c) => (c.enqueue(new TextEncoder().encode(text)), c.close()) }), { status: 200 });

  it("delivers events, reports up and down, and reconnects with Last-Event-ID", async () => {
    vi.useFakeTimers();
    const seen: string[] = [];
    const state: boolean[] = [];
    const heads: (string | undefined)[] = [];
    const fetchFn = vi.fn(async (_url: unknown, init?: RequestInit) => {
      heads.push((init?.headers as Record<string, string>)["Last-Event-ID"]);
      return sse(`id: ${heads.length}\nevent: session\ndata: {}\n\n`);
    }) as unknown as typeof fetch;
    const stop = openEventStream({ fetchFn, url: "/api/v1/events", onEvent: (e) => seen.push(`${e.id}:${e.kind}`), onState: (u) => state.push(u) });
    await vi.advanceTimersByTimeAsync(1100);
    stop();
    vi.useRealTimers();
    expect(seen.slice(0, 2)).toEqual(["1:session", "2:session"]);
    expect(heads.slice(0, 2)).toEqual([undefined, "1"]);
    expect(state.slice(0, 3)).toEqual([true, false, true]);
  });

  it("a refusal is a drop: down, then a retry after the backoff", async () => {
    vi.useFakeTimers();
    const state: boolean[] = [];
    const fetchFn = vi.fn(async () => new Response("no", { status: 503 })) as unknown as typeof fetch;
    const stop = openEventStream({ fetchFn, url: "/e", onEvent: () => undefined, onState: (u) => state.push(u) });
    await vi.advanceTimersByTimeAsync(3100);
    stop();
    vi.useRealTimers();
    expect(state.every((u) => !u)).toBe(true);
    expect((fetchFn as unknown as { mock: { calls: unknown[] } }).mock.calls.length).toBeGreaterThanOrEqual(2);
  });
});
