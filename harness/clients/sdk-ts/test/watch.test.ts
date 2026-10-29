/**
 * Decision 0016: `AguiSession.watch` is the context API's `watch(ext, key,
 * onChange)` — the value now from `state.watch`, each change from the
 * `orrery.state.changed` frames on `events()`, and `stop()` sends
 * `state.unwatch`. Driven against a fetch that plays the host.
 */

import { readFileSync } from "node:fs";

import { afterEach, describe, expect, it, vi } from "vitest";

import { AguiSession } from "../src/session.js";

function sse(frames: object[]): Response {
  const body = frames.map((f) => `data: ${JSON.stringify(f)}\n\n`).join("");
  return new Response(new ReadableStream({ start(c) { c.enqueue(new TextEncoder().encode(body)); c.close(); } }));
}

afterEach(() => vi.unstubAllGlobals());

describe("watch", () => {
  it("is told the value now, then its changes, until stopped", async () => {
    const sent: Record<string, unknown>[] = [];
    vi.stubGlobal("fetch", async (url: string, init?: RequestInit) => {
      if (url.endsWith("/events")) {
        return sse([
          { seq: 1, type: "CUSTOM", name: "orrery.state.changed", value: { watch: 7, ext: "theme", key: "current", value: "light" } },
          { seq: 2, type: "CUSTOM", name: "orrery.state.changed", value: { watch: 8, ext: "other", key: "k", value: 1 } },
        ]);
      }
      const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
      sent.push(body);
      if (body.t === "state.watch" && body.key === "history") {
        return new Response("no state `theme.history` visible here", { status: 400 });
      }
      const answer = body.t === "state.watch" ? { watch: 7, value: "dark" } : body.t === "state.unwatch" ? { stopped: true } : {};
      return new Response(JSON.stringify(answer));
    });
    const session = AguiSession.connect("http://127.0.0.1:1");
    await session.attach("s");
    const heard: unknown[] = [];
    const stop = await session.watch("theme", "current", (v) => heard.push(v));
    for await (const _ of session.events()) void _;
    expect(heard).toEqual(["dark", "light"]);
    await stop();
    expect(sent.at(-1)).toMatchObject({ t: "state.unwatch", watch: 7 });
    await expect(session.watch("theme", "history", () => {})).rejects.toThrow("theme.history");
    // Every client call of the context API (context-api.json) went on the wire.
    const doc = JSON.parse(readFileSync(new URL("../../../protocol/context-api.json", import.meta.url), "utf8")) as {
      calls: { name: string; client: boolean }[];
    };
    const onWire = new Set(sent.map((b) => b.t));
    for (const call of doc.calls.filter((c) => c.client)) expect(onWire, call.name).toContain(call.name);
  });
});
