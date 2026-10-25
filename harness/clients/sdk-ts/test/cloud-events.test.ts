import { describe, expect, it } from "vitest";

import { CloudEventsError, SseParser, backoffMs, cloudEventOf, cloudEvents } from "../src/cloud-events.js";

describe("the text/event-stream parser (platform decision 0024)", () => {
  it("parses events split anywhere, skips pings, keeps the last id", () => {
    const p = new SseParser();
    const text = ': ping\n\nid: 7\nevent: session\ndata: {"session_id":"s","machine_id":"m","change":"started"}\n\nid: 8\r\nevent: reset\r\ndata: {}\r\n\r\n';
    const out = [];
    for (let i = 0; i < text.length; i += 5) out.push(...p.push(text.slice(i, i + 5)));
    expect(out).toEqual([
      { id: "7", event: "session", data: '{"session_id":"s","machine_id":"m","change":"started"}' },
      { id: "8", event: "reset", data: "{}" },
    ]);
    expect(p.lastEventId).toBe("8");
  });

  it("joins data lines, holds a half CRLF and an unfinished block", () => {
    const p = new SseParser();
    expect(p.push("data: a\rdata: b\r")).toEqual([]);
    expect(p.push("\n\r\n")).toEqual([{ event: "message", data: "a\nb" }]);
    expect(p.push("event: machine\ndata: {")).toEqual([]);
    expect(p.lastEventId).toBeUndefined();
  });
});

describe("Cloud events", () => {
  it("names what changed, and drops what it does not know", () => {
    expect(cloudEventOf({ event: "machine", data: '{"machine_id":"m1","host_id":"h1","version":3}' })).toEqual({ kind: "machine", machine_id: "m1", host_id: "h1", version: 3 });
    expect(cloudEventOf({ event: "lease", data: '{"session_id":"s","machine_id":"m","epoch":2}' })).toMatchObject({ kind: "lease", epoch: 2 });
    expect(cloudEventOf({ event: "config", data: '{"keys":["providers.default"]}' })).toMatchObject({ kind: "config", keys: ["providers.default"] });
    expect(cloudEventOf({ event: "reset", data: "" })).toEqual({ kind: "reset" });
    expect(cloudEventOf({ event: "session", data: '{"machine_id":"m"}' })).toBeNull();
    expect(cloudEventOf({ event: "future", data: "{}" })).toBeNull();
    expect(cloudEventOf({ event: "machine", data: "not json" })).toBeNull();
  });

  it("backs off 1 s doubling to 30 s", () => {
    expect([0, 1, 2, 3, 4, 5, 6, 50].map((a) => backoffMs(a))).toEqual([1000, 2000, 4000, 8000, 16000, 30000, 30000, 30000]);
  });

  it("streams with the token in the header and resumes from Last-Event-ID", async () => {
    let asked: { url: string; headers: Record<string, string> } | null = null;
    const body = new ReadableStream<Uint8Array>({
      start(c) {
        c.enqueue(new TextEncoder().encode("id: 4\nevent: host\ndata: {\"host_id\":\"h\"}\n\n"));
        c.close();
      },
    });
    const fake = (async (url: string, init: { headers: Record<string, string> }) => {
      asked = { url, headers: init.headers };
      return new Response(body, { status: 200 });
    }) as unknown as typeof fetch;
    const got = [];
    for await (const e of cloudEvents({ url: "https://c/api/v1/events", token: "occ_t", lastEventId: "3", fetch: fake })) got.push(e);
    expect(got).toEqual([{ id: "4", event: "host", data: '{"host_id":"h"}' }]);
    expect(asked!.url).toBe("https://c/api/v1/events");
    expect(asked!.headers["Authorization"]).toBe("Bearer occ_t");
    expect(asked!.headers["Last-Event-ID"]).toBe("3");
  });

  it("a refusal says its status", async () => {
    const fake = (async () => new Response("token expired", { status: 401 })) as unknown as typeof fetch;
    const it = cloudEvents({ url: "https://c/api/v1/events", token: "x", fetch: fake });
    await expect(it.next()).rejects.toBeInstanceOf(CloudEventsError);
  });
});
