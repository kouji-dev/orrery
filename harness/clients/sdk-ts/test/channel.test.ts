/**
 * `@orrery/client` on `orrery-client/1` (plan 36 task 10): attach over
 * `ORRERY_ENDPOINT` + `ORRERY_TOKEN`, frames in, `control/*` out, against a
 * fake host on a real loopback socket.
 */

import net from "node:net";

import { afterEach, describe, expect, it } from "vitest";

import { CLIENT_PROTOCOL, connectClient, type Frame } from "../src/index.js";

interface Msg {
  id?: number;
  method?: string;
  params?: Record<string, unknown>;
}

const body = (message: unknown): Buffer => {
  const json = Buffer.from(JSON.stringify({ jsonrpc: "2.0", ...(message as object) }));
  return Buffer.concat([Buffer.from(`Content-Length: ${json.length}\r\n\r\n`), json]);
};

/** A host that grants `draw` + `tty`, records requests, and can push frames. */
async function fakeHost() {
  const seen: Msg[] = [];
  let socket: net.Socket | undefined;
  const server = net.createServer((s) => {
    socket = s;
    let buf = Buffer.alloc(0);
    s.on("data", (chunk) => {
      buf = Buffer.concat([buf, chunk]);
      for (;;) {
        const at = buf.indexOf("\r\n\r\n");
        if (at < 0) return;
        const length = Number(/Content-Length: (\d+)/i.exec(buf.subarray(0, at).toString())![1]);
        if (buf.length < at + 4 + length) return;
        const m = JSON.parse(buf.subarray(at + 4, at + 4 + length).toString()) as Msg;
        buf = buf.subarray(at + 4 + length);
        seen.push(m);
        if (m.id !== undefined) {
          s.write(
            body({
              id: m.id,
              result:
                m.method === "client/attach"
                  ? { protocol: CLIENT_PROTOCOL, grants: ["draw", "tty"] }
                  : {},
            }),
          );
        }
      }
    });
  });
  await new Promise<void>((r) => server.listen(0, "127.0.0.1", r));
  const { port } = server.address() as net.AddressInfo;
  return {
    endpoint: `tcp://127.0.0.1:${port}`,
    seen,
    frames: (...frames: unknown[]) => socket!.write(body({ method: "client/frames", params: { frames } })),
    end: () => socket!.write(body({ method: "client/end", params: {} })),
    close: () => server.close(),
  };
}

let host: Awaited<ReturnType<typeof fakeHost>> | undefined;
afterEach(() => host?.close());

describe("@orrery/client speaks orrery-client/1", () => {
  it("attaches with the token and session the host set", async () => {
    host = await fakeHost();
    const client = await connectClient({
      env: { ORRERY_ENDPOINT: host.endpoint, ORRERY_TOKEN: "t0", ORRERY_SESSION: "s-1" },
      capabilities: ["toast"],
    });
    const attach = host.seen.find((m) => m.method === "client/attach")!;
    expect(attach.params).toMatchObject({
      protocol: "orrery-client/1",
      token: "t0",
      session: "s-1",
      capabilities: ["toast"],
    });
    expect(client.grants).toEqual(["draw", "tty"]);
    client.close();
  });

  it("yields typed frames in order and stops when the host ends", async () => {
    host = await fakeHost();
    const client = await connectClient({ env: { ORRERY_ENDPOINT: host.endpoint } });
    host.frames({ type: "RUN_STARTED", seq: 1 }, { type: "RUN_FINISHED", seq: 2 });
    host.end();
    const seqs: number[] = [];
    for await (const frame of client.frames() as AsyncIterable<Frame>) seqs.push(frame.seq);
    expect(seqs).toEqual([1, 2]);
    client.close();
  });

  it("sends intents as control/* requests", async () => {
    host = await fakeHost();
    const client = await connectClient({ env: { ORRERY_ENDPOINT: host.endpoint } });
    await client.submit("hi");
    await client.command("model", "fast");
    await client.uiIntent("n", "press", null);
    const sent = host.seen.filter((m) => m.method?.startsWith("control/"));
    expect(sent.map((m) => m.method)).toEqual([
      "control/submit",
      "control/command",
      "control/ui_intent",
    ]);
    expect(sent[0]!.params).toEqual({ text: "hi" });
    client.close();
  });

  it("says what to set when there is no endpoint", async () => {
    await expect(connectClient({ env: {} })).rejects.toThrow(/ORRERY_ENDPOINT/);
  });
});
