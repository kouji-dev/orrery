/**
 * The `Transport` contract (platform plan 04): the same suite against both
 * implementations, each over a real loopback socket — HTTP + SSE against a
 * fake `orrery serve`, WebSocket against a fake node speaking the pipe's
 * protocol one frame per message (`listener/pipe.rs`: Hello → HelloAck →
 * replay → live frames; Requests in).
 */

import { createServer, type IncomingMessage, type Server, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";

import { afterEach, describe, expect, it } from "vitest";
import { WebSocket as WsWebSocket, WebSocketServer } from "ws";

import {
  AguiSession,
  filePart,
  type Frame,
  HttpSseTransport,
  type Transport,
  WebSocketTransport,
  type WebSocketCtor,
  framesOf,
} from "../src/index.js";

const frame = (seq: number): Frame => ({ seq, type: "TEXT_MESSAGE_CONTENT", messageId: "m", delta: `d${seq}` }) as Frame;

/** What a fake server saw, and how to drive it. */
interface Fake {
  url: string;
  hellos: Record<string, unknown>[];
  requests: Record<string, unknown>[];
  /** Send live frames to every connected client. */
  push(...frames: Frame[]): void;
  /** Hang up on every client. */
  hangUp(): void;
  stop(): Promise<void>;
}

/** Frames the fake replays on connect: everything after `since`. */
const RING = [frame(1), frame(2), frame(3)];

/** The `x-orrery-conn` each `POST /control` carried, in order (decision 0058). */
const controlConns: Array<string | undefined> = [];

async function fakeHttp(refuse?: string): Promise<Fake> {
  const hellos: Record<string, unknown>[] = [];
  const requests: Record<string, unknown>[] = [];
  controlConns.length = 0;
  const streams = new Set<ServerResponse>();
  const server: Server = createServer((req: IncomingMessage, res: ServerResponse) => {
    const url = new URL(req.url ?? "/", "http://x");
    if (url.pathname === "/events") {
      if (refuse) {
        res.writeHead(403).end(refuse);
        return;
      }
      hellos.push(Object.fromEntries(url.searchParams));
      res.writeHead(200, { "content-type": "text/event-stream", "x-orrery-conn": "7.5eed" });
      res.flushHeaders();
      const since = Number(url.searchParams.get("since") ?? 0);
      for (const f of RING.filter((f) => f.seq > since)) res.write(`data: ${JSON.stringify(f)}\n\n`);
      streams.add(res);
      res.on("close", () => streams.delete(res));
      return;
    }
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", () => {
      const r = JSON.parse(body) as Record<string, unknown>;
      requests.push(r);
      controlConns.push(req.headers["x-orrery-conn"] as string | undefined);
      res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(r["t"] === "turn.submit" ? { turn: "turn-1" } : {}));
    });
  });
  await new Promise<void>((r) => server.listen(0, "127.0.0.1", r));
  const { port } = server.address() as AddressInfo;
  return {
    url: `http://127.0.0.1:${port}`,
    hellos,
    requests,
    push: (...fs) => {
      for (const s of streams) for (const f of fs) s.write(`data: ${JSON.stringify(f)}\n\n`);
    },
    hangUp: () => {
      for (const s of streams) s.end();
    },
    stop: () => {
      server.closeAllConnections();
      return new Promise<void>((r) => server.close(() => r()));
    },
  };
}

async function fakeWs(refuse?: string): Promise<Fake> {
  const hellos: Record<string, unknown>[] = [];
  const requests: Record<string, unknown>[] = [];
  const wss = new WebSocketServer({ host: "127.0.0.1", port: 0 });
  await new Promise<void>((r) => wss.on("listening", () => r()));
  wss.on("connection", (socket) => {
    let helloed = false;
    socket.on("message", (data) => {
      const value = JSON.parse(String(data)) as Record<string, unknown>;
      if (!helloed) {
        helloed = true;
        hellos.push(value);
        if (refuse) {
          socket.send(JSON.stringify({ error: refuse }));
          socket.close(1000);
          return;
        }
        socket.send(JSON.stringify({ format: "json", protocol: "1.0", last_seq: 3, conn: 7 }));
        const since = typeof value["since"] === "number" ? value["since"] : 0;
        for (const f of RING.filter((f) => f.seq > since)) socket.send(JSON.stringify(f));
        return;
      }
      requests.push(value);
      // Decision 0045: every request is answered; `t` picks the reply.
      const reqId = value["id"];
      const t = value["t"];
      if (t === "test.silent") return;
      const reply =
        t === "test.fail"
          ? { t: "reply", reqId, ok: false, error: "nope: run `orrery login`" }
          : t === "test.echo"
            ? { t: "reply", reqId, ok: true, value: { echoed: value["n"] } }
            : { t: "reply", reqId, ok: true, value: t === "turn.submit" ? { turn: "turn-9" } : null };
      socket.send(JSON.stringify(reply));
    });
  });
  const { port } = wss.address() as AddressInfo;
  return {
    url: `ws://127.0.0.1:${port}/session`,
    hellos,
    requests,
    push: (...fs) => {
      for (const c of wss.clients) for (const f of fs) c.send(JSON.stringify(f));
    },
    hangUp: () => {
      for (const c of wss.clients) c.close(1000);
    },
    stop: () => new Promise<void>((r) => wss.close(() => r())),
  };
}

const live: Array<{ fake: Fake; transport: Transport }> = [];
afterEach(async () => {
  for (const { fake, transport } of live.splice(0)) {
    await transport.close();
    await fake.stop();
  }
});

/** Wait until `n` frames arrived, or fail after a second. */
async function take(transport: Transport, n: number): Promise<Frame[]> {
  const got: Frame[] = [];
  for await (const f of framesOf(transport)) {
    got.push(f);
    if (got.length === n) break;
  }
  return got;
}

async function until(ok: () => boolean): Promise<void> {
  for (let i = 0; i < 100 && !ok(); i += 1) await new Promise((r) => setTimeout(r, 10));
}

const kinds: Array<{
  name: string;
  fake: (refuse?: string) => Promise<Fake>;
  make: (url: string) => Transport;
}> = [
  { name: "http+sse", fake: fakeHttp, make: (url) => new HttpSseTransport({ url }) },
  { name: "websocket (global WebSocket)", fake: fakeWs, make: (url) => new WebSocketTransport({ url }) },
  {
    name: "websocket (the ws package)",
    fake: fakeWs,
    make: (url) => new WebSocketTransport({ url, WebSocket: WsWebSocket as unknown as WebSocketCtor }),
  },
];

describe.each(kinds)("Transport contract: $name", ({ fake: start, make }) => {
  async function open(refuse?: string) {
    const fake = await start(refuse);
    const transport = make(fake.url);
    live.push({ fake, transport });
    return { fake, transport };
  }

  it("acks the hello and replays from `since`, then the live frames, in order", async () => {
    const { fake, transport } = await open();
    const ack = await transport.connect({ format: "json", protocol: "1.0", since: 1 });
    expect(ack.format).toBe("json");
    expect(ack.protocol).toBe("1.0");
    // Subscribed after the ack: the replay was buffered, not lost.
    const first = await take(transport, 2);
    expect(first.map((f) => f.seq)).toEqual([2, 3]);
    fake.push(frame(4), frame(5));
    const rest = await take(transport, 2);
    expect(rest.map((f) => f.seq)).toEqual([4, 5]);
  });

  it("acks with this connection's number (decision 0058)", async () => {
    const { transport } = await open();
    expect((await transport.connect({ format: "json", protocol: "1.0" })).conn).toBe(7);
  });

  it("carries the client's declaration in the hello", async () => {
    const { fake, transport } = await open();
    await transport.connect({ format: "json", protocol: "1.0", client: "acme", draws: ["layout", "consent"] });
    await until(() => fake.hellos.length > 0);
    const h = fake.hellos[0]!;
    expect(h["client"]).toBe("acme");
    expect(String(h["draws"])).toBe("layout,consent");
  });

  it("delivers a request", async () => {
    const { fake, transport } = await open();
    await transport.connect({ format: "json", protocol: "1.0" });
    await transport.send({ t: "consent.answer", id: "r1", prompt: "p1", answer: "allow-once" });
    await until(() => fake.requests.length > 0);
    expect(fake.requests[0]).toEqual({ t: "consent.answer", id: "r1", prompt: "p1", answer: "allow-once" });
  });

  it("tells every close listener once when the server hangs up, and the iterator ends", async () => {
    const { fake, transport } = await open();
    await transport.connect({ format: "json", protocol: "1.0", since: 3 });
    let closes = 0;
    transport.subscribe(
      () => {},
      () => (closes += 1),
    );
    const drained = (async () => {
      const got: Frame[] = [];
      for await (const f of framesOf(transport)) got.push(f);
      return got;
    })();
    fake.push(frame(4));
    await new Promise((r) => setTimeout(r, 30));
    fake.hangUp();
    expect((await drained).map((f) => f.seq)).toEqual([4]);
    expect(closes).toBe(1);
  });

  it("rejects connect with the server's refusal, in its words", async () => {
    const { transport } = await open('client "acme" does not draw consent — implement it');
    await expect(transport.connect({ format: "json", protocol: "1.0" })).rejects.toThrow("implement it");
  });
});

describe("AguiSession over a WebSocket", () => {
  it("puts `[machine/]session` and `since` in the hello, and sends requests as messages", async () => {
    const fake = await fakeWs();
    const session = AguiSession.connect(fake.url);
    live.push({ fake, transport: session.transport });
    await session.attach("box-1/api-refactor");
    expect(session.address()).toBe("box-1/api-refactor");
    session.declare("orrery-chat", ["layout", "consent"]);
    const seen: number[] = [];
    for await (const f of session.events(1)) {
      seen.push(f.seq);
      if (f.seq === 3) break;
    }
    expect(seen).toEqual([2, 3]);
    expect(session.seq()).toBe(3);
    expect(fake.hellos[0]).toMatchObject({ format: "json", session: "api-refactor", machine: "box-1", since: 1, client: "orrery-chat" });
    await session.close();
    await expect(session.submit("hi")).rejects.toThrow("not connected; call connect() first");
  });

  it("submits over an open socket, resolving the reply's turn id", async () => {
    const fake = await fakeWs();
    const session = AguiSession.connect(fake.url);
    live.push({ fake, transport: session.transport });
    await session.attach("s1");
    const it = session.events()[Symbol.asyncIterator]();
    await it.next();
    expect(await session.submit("hello")).toBe("turn-9");
    await until(() => fake.requests.length > 0);
    expect(fake.requests[0]).toMatchObject({ t: "turn.submit", session: "s1", input: { text: "hello" } });
    expect((fake.requests[0]!["input"] as Record<string, unknown>)["parts"]).toBeUndefined();

    // Files ride as AG-UI content parts (decision 0050).
    await session.submit("look", [filePart("notes.md", "text/markdown", "IyBoaQ=="), filePart("a.png", "image/png", "AAAA")]);
    await until(() => fake.requests.length > 1);
    expect(fake.requests[1]).toMatchObject({
      t: "turn.submit",
      input: {
        text: "look",
        parts: [
          { type: "document", source: { type: "data", value: "IyBoaQ==", mimeType: "text/markdown" }, metadata: { filename: "notes.md" } },
          { type: "image", source: { type: "data", value: "AAAA", mimeType: "image/png" }, metadata: { filename: "a.png" } },
        ],
      },
    });
    await it.return?.(undefined);
  });

  it("send resolves with the reply value, rejects on ok:false, rejects pending on close", async () => {
    const fake = await fakeWs();
    const transport = new WebSocketTransport({ url: fake.url, WebSocket: WsWebSocket as unknown as WebSocketCtor });
    live.push({ fake, transport });
    await transport.connect({ format: "json", protocol: "1.0" });
    await expect(transport.send({ t: "test.echo", id: "r1", n: 7 })).resolves.toEqual({ echoed: 7 });
    await expect(transport.send({ t: "test.fail", id: "r2" })).rejects.toThrow("nope: run `orrery login`");
    const waiting = transport.send({ t: "test.silent", id: "r3" });
    const settled = expect(waiting).rejects.toThrow(/closed/);
    await until(() => fake.requests.some((r) => r["id"] === "r3"));
    fake.hangUp();
    await settled;
  });

  it("over HTTP sends the subscription's x-orrery-conn on every control, and knows its own conn", async () => {
    const fake = await fakeHttp();
    const session = AguiSession.connect(fake.url);
    live.push({ fake, transport: session.transport });
    expect(session.conn).toBe(0);
    await session.attach("s1"); // before any GET /events: anonymous
    const stream = session.events();
    await stream.next();
    expect(session.conn).toBe(7);
    await session.submit("hello");
    await session.intent("q-1", "a");
    expect(controlConns).toEqual([undefined, "7.5eed", "7.5eed"]);
  });

  it("over HTTP keeps the turn id the control answer carries", async () => {
    const fake = await fakeHttp();
    const session = AguiSession.connect(fake.url);
    live.push({ fake, transport: session.transport });
    await session.attach("s1");
    expect(await session.submit("hello")).toBe("turn-1");
    expect(fake.requests.map((r) => r["t"])).toEqual(["session.attach", "turn.submit"]);
  });
});

// Found attaching Ink through a live relay (platform plan 04): Node's global
// WebSocket (undici) fires `error` and never `close` when the upgrade is
// refused, so `connect` waited forever and Ink sat on an empty screen.
describe("a refused WebSocket upgrade, on Node's global WebSocket", () => {
  it("rejects connect at once instead of waiting for a close that never comes", async () => {
    const server = createServer((_q, r) => {
      r.writeHead(404);
      r.end();
    });
    server.on("upgrade", (_q, socket) => socket.end("HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\n\r\n"));
    await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
    try {
      const { port } = server.address() as AddressInfo;
      const transport = new WebSocketTransport({ url: `ws://127.0.0.1:${port}/client/m/s`, token: "occ_wrong" });
      await expect(transport.connect({ format: "json", protocol: "1.0" })).rejects.toThrow(
        /could not open the WebSocket \(refused, unreachable, or a certificate/,
      );
      await expect(transport.send({ t: "turn.cancel", id: "r1" })).rejects.toThrow(/not connected/);
    } finally {
      server.closeAllConnections();
      await new Promise<void>((resolve) => server.close(() => resolve()));
    }
  });
});

// The relay, the node's `/ws` and the pipe refuse with a `HelloAck` carrying
// `refused` (`orrery-transport` `channel::refusal`), not `{error}`: it was
// taken for a welcome, and the client sat on a stream that had already ended.
describe("a HelloAck that says `refused`", () => {
  it("rejects connect with the server's words", async () => {
    const wss = new WebSocketServer({ host: "127.0.0.1", port: 0 });
    await new Promise<void>((resolve) => wss.once("listening", () => resolve()));
    wss.on("connection", (socket) => {
      socket.once("message", () => {
        socket.send(
          JSON.stringify({
            format: "json",
            protocol: "1.0",
            refused: "your client token was not accepted (revoked or expired): sign in again with `orrery login <relay>`",
          }),
        );
        socket.close();
      });
    });
    try {
      const { port } = wss.address() as AddressInfo;
      const transport = new WebSocketTransport({ url: `ws://127.0.0.1:${port}/client/m/s`, token: "occ_wrong", WebSocket: WsWebSocket as unknown as WebSocketCtor });
      await expect(transport.connect({ format: "json", protocol: "1.0" })).rejects.toThrow(
        /refused: your client token was not accepted .*orrery login/,
      );
    } finally {
      await new Promise<void>((resolve) => wss.close(() => resolve()));
    }
  });
});
