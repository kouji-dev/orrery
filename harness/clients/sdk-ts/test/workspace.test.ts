/**
 * `workspace.read` / `workspace.commit` / `workspace.push` (harness decision
 * 0051) over both transports: the request on the wire, the answer typed, and
 * a refusal's stable `code` kept (the reply's `code` on a WebSocket, the
 * `x-orrery-code` header over HTTP).
 */

import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";

import { afterEach, describe, expect, it } from "vitest";
import { WebSocket as WsWebSocket, WebSocketServer } from "ws";

import {
  ControlError,
  HttpSseTransport,
  type Transport,
  type WebSocketCtor,
  WebSocketTransport,
  workspaceCommit,
  workspaceErrorCode,
  workspacePush,
  workspaceRead,
  workspaceRequest,
} from "../src/index.js";

type Body = Record<string, unknown>;

/** What a node answers: a file for `ok.txt`, a refusal for anything else. */
function answer(req: Body): { ok: true; value: unknown } | { ok: false; error: string; code: string } {
  switch (req["t"]) {
    case "workspace.read":
      return req["path"] === "ok.txt"
        ? { ok: true, value: { path: "ok.txt", text: "hi\n", bytes: 3 } }
        : { ok: false, error: "`big.bin` is 2000000 bytes; open it on the machine", code: "too_large" };
    case "workspace.commit":
      return { ok: true, value: { sha: "a".repeat(40) } };
    case "workspace.push":
      return { ok: true, value: { ok: false, output: "! [rejected] (fetch first)" } };
    default:
      return { ok: false, error: "unknown", code: "bad_request" };
  }
}

interface Fake {
  url: string;
  seen: Body[];
  stop(): Promise<void>;
}

async function fakeHttp(): Promise<Fake> {
  const seen: Body[] = [];
  const server: Server = createServer((req, res) => {
    let raw = "";
    req.on("data", (c) => (raw += String(c)));
    req.on("end", () => {
      const body = JSON.parse(raw) as Body;
      seen.push(body);
      const a = answer(body);
      if (a.ok) res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(a.value));
      else res.writeHead(422, { "x-orrery-code": a.code }).end(a.error);
    });
  });
  await new Promise<void>((r) => server.listen(0, "127.0.0.1", () => r()));
  const { port } = server.address() as AddressInfo;
  return { url: `http://127.0.0.1:${port}`, seen, stop: () => new Promise<void>((r) => server.close(() => r())) };
}

async function fakeWs(): Promise<Fake> {
  const seen: Body[] = [];
  const wss = new WebSocketServer({ host: "127.0.0.1", port: 0 });
  await new Promise<void>((r) => wss.on("listening", () => r()));
  wss.on("connection", (socket) => {
    let helloed = false;
    socket.on("message", (data) => {
      const value = JSON.parse(String(data)) as Body;
      if (!helloed) {
        helloed = true;
        socket.send(JSON.stringify({ format: "json", protocol: "1.0" }));
        return;
      }
      seen.push(value);
      const a = answer(value);
      socket.send(
        JSON.stringify(
          a.ok
            ? { t: "reply", reqId: value["id"], ok: true, value: a.value }
            : { t: "reply", reqId: value["id"], ok: false, error: a.error, code: a.code },
        ),
      );
    });
  });
  const { port } = wss.address() as AddressInfo;
  return { url: `ws://127.0.0.1:${port}/ws`, seen, stop: () => new Promise<void>((r) => wss.close(() => r())) };
}

const cases: { name: string; fake: () => Promise<Fake>; make: (url: string) => Transport }[] = [
  { name: "http", fake: fakeHttp, make: (url) => new HttpSseTransport({ url }) },
  {
    name: "websocket",
    fake: fakeWs,
    make: (url) => new WebSocketTransport({ url, WebSocket: WsWebSocket as unknown as WebSocketCtor }),
  },
];

describe.each(cases)("workspace requests over $name", ({ fake, make }) => {
  let stops: (() => Promise<void>)[] = [];
  afterEach(async () => {
    for (const s of stops) await s();
    stops = [];
  });

  async function connected(): Promise<{ t: Transport; f: Fake }> {
    const f = await fake();
    const t = make(f.url);
    stops.push(() => t.close(), () => f.stop());
    if (t.kind === "ws") await t.connect({ format: "json", protocol: "1.0" });
    return { t, f };
  }

  it("reads, commits and pushes, sending the wire form", async () => {
    const { t, f } = await connected();
    const file = await workspaceRead(t, { session: "s1", path: "ok.txt" });
    expect(file).toEqual({ path: "ok.txt", text: "hi\n", bytes: 3 });
    const made = await workspaceCommit(t, { session: "s1", message: "m", paths: ["ok.txt"] });
    expect(made.sha).toHaveLength(40);
    const pushed = await workspacePush(t, { session: "s1" });
    expect(pushed.ok).toBe(false);
    expect(pushed.output).toContain("rejected");
    expect(f.seen.map((r) => r["t"])).toEqual(["workspace.read", "workspace.commit", "workspace.push"]);
    expect(f.seen[0]).toMatchObject({ session: "s1", path: "ok.txt" });
    expect(f.seen[1]).toMatchObject({ session: "s1", message: "m", paths: ["ok.txt"] });
    for (const r of f.seen) expect(typeof r["id"]).toBe("string");
  });

  it("rejects a refusal with its code and the fix", async () => {
    const { t } = await connected();
    const error = await workspaceRead(t, { session: "s1", path: "big.bin" }).catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ControlError);
    expect(workspaceErrorCode(error)).toBe("too_large");
    expect((error as Error).message).toContain("open it on the machine");
  });
});

describe("workspaceRequest", () => {
  it("leaves `paths` out to commit every change", () => {
    const req = workspaceRequest.commit({ session: "s", message: "all" });
    expect(req).toMatchObject({ t: "workspace.commit", session: "s", message: "all" });
    expect("paths" in req).toBe(false);
    expect(workspaceErrorCode(new Error("plain"))).toBeUndefined();
  });

  it("asks for the index's side with `base`, and leaves it out otherwise (decision 0056)", () => {
    expect(workspaceRequest.read({ session: "s", path: "a.rs", base: true })).toMatchObject({ t: "workspace.read", path: "a.rs", base: true });
    expect("base" in workspaceRequest.read({ session: "s", path: "a.rs" })).toBe(false);
  });
});
