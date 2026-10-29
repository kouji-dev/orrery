/**
 * Plan 36 gap 3 (decision 0041 §2): an HTTP client has no manifest, so it
 * declares what it draws in its attach, `GET /events?client=..&draws=..`.
 */

import { afterEach, describe, expect, it, vi } from "vitest";

import { AguiSession } from "../src/session.js";

afterEach(() => vi.unstubAllGlobals());

function empty(): Response {
  return new Response(new ReadableStream({ start: (c) => c.close() }));
}

describe("declare", () => {
  it("names the client and its draws on the events request", async () => {
    const urls: string[] = [];
    vi.stubGlobal("fetch", async (url: string) => {
      urls.push(url);
      return empty();
    });
    const session = AguiSession.connect("http://127.0.0.1:1");
    session.declare("acme", ["layout", "consent"]);
    for await (const _ of session.events(0)) void _;
    expect(urls[0]).toBe("http://127.0.0.1:1/events?since=0&client=acme&draws=layout%2Cconsent");
  });

  it("says nothing when nothing was declared", async () => {
    const urls: string[] = [];
    vi.stubGlobal("fetch", async (url: string) => {
      urls.push(url);
      return empty();
    });
    const session = AguiSession.connect("http://127.0.0.1:1");
    for await (const _ of session.events()) void _;
    expect(urls[0]).toBe("http://127.0.0.1:1/events");
  });

  it("carries the host's refusal in the error", async () => {
    vi.stubGlobal("fetch", async () => new Response("client \"acme\" does not draw thread — implement it (see extensions/README.md, Writing a client)", { status: 403 }));
    const session = AguiSession.connect("http://127.0.0.1:1");
    session.declare("acme", ["layout"]);
    await expect(async () => {
      for await (const _ of session.events()) void _;
    }).rejects.toThrow("implement");
  });
});
