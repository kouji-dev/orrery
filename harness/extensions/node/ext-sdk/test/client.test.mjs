// `defineClient` and the orrery-client/1 channel against a fake host (plan 36
// task 10): no harness, no terminal, no model. The host half is tested in Rust
// (`orrery-client-host/tests/wire.rs`); this is what a client author runs.

import assert from "node:assert/strict";
import net from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { PassThrough } from "node:stream";
import test from "node:test";

import { Decoder, encode } from "../src/framing.mjs";
import { connect, defineClient } from "../src/index.mjs";

/** A host on a pair of pipes: records what the client sends, answers by rule. */
function host(answer = {}) {
  const toClient = new PassThrough();
  const fromClient = new PassThrough();
  const decoder = new Decoder();
  const seen = [];
  fromClient.on("data", (chunk) => {
    for (const message of decoder.push(chunk)) {
      seen.push(message);
      if (message.id === undefined) continue;
      const rule = answer[message.method];
      const reply =
        typeof rule === "function"
          ? rule(message.params)
          : { result: rule ?? {} };
      toClient.write(encode({ jsonrpc: "2.0", id: message.id, ...reply }));
    }
  });
  return {
    io: { input: toClient, output: fromClient },
    seen,
    frames: (...frames) =>
      toClient.write(encode({ jsonrpc: "2.0", method: "client/frames", params: { frames } })),
    end: () => toClient.write(encode({ jsonrpc: "2.0", method: "client/end", params: {} })),
  };
}

const attached = { "client/attach": { protocol: "orrery-client/1", grants: ["draw", "tty"] } };

test("attach names the protocol, the session, the token and what it draws", async () => {
  const h = host(attached);
  const client = await connect({
    ...h.io,
    session: "s-1",
    token: "tok",
    capabilities: ["toast"],
    cols: 40,
    rows: 12,
  });
  const attach = h.seen.find((m) => m.method === "client/attach");
  assert.deepEqual(attach.params, {
    protocol: "orrery-client/1",
    session: "s-1",
    capabilities: ["toast"],
    cols: 40,
    rows: 12,
    token: "tok",
  });
  assert.deepEqual(client.grants, ["draw", "tty"]);
  client.close();
});

test("frames arrive flat, in order, and end with the host's client/end", async () => {
  const h = host(attached);
  const client = await connect(h.io);
  h.frames({ type: "RUN_STARTED", seq: 1 }, { type: "TEXT_MESSAGE_CONTENT", seq: 2, delta: "hi" });
  h.frames({ type: "RUN_FINISHED", seq: 3 });
  h.end();
  const seen = [];
  for await (const frame of client.frames()) seen.push(frame.seq);
  assert.deepEqual(seen, [1, 2, 3]);
});

test("each control call is its own request with the params 0038 names", async () => {
  const h = host({ ...attached, "state/watch": { watch: 7, value: "light" } });
  const client = await connect(h.io);
  await client.submit("hello");
  await client.cancel();
  await client.consent("p1", "allow-once");
  await client.intent("q", { choice: 1 });
  await client.uiIntent("list", "select", 3);
  await client.command("model", { id: "x" });
  await client.reattach(9);
  const sent = h.seen.filter((m) => m.method.startsWith("control/"));
  assert.deepEqual(
    sent.map((m) => [m.method, m.params]),
    [
      ["control/submit", { text: "hello" }],
      ["control/cancel", {}],
      ["control/consent", { prompt: "p1", answer: "allow-once" }],
      ["control/intent", { surface: "q", value: { choice: 1 } }],
      ["control/ui_intent", { node: "list", action: "select", value: 3 }],
      ["control/command", { name: "model", args: { id: "x" } }],
      ["control/reattach", { since: 9 }],
    ],
  );
  client.close();
});

test("a refused method rejects with the host's sentence", async () => {
  const h = host({
    ...attached,
    "control/consent": () => ({
      error: { code: -32001, message: "`control/consent` needs the `consent` grant" },
    }),
  });
  const client = await connect(h.io);
  await assert.rejects(client.consent("p", "deny"), (e) => {
    assert.match(e.message, /needs the `consent` grant/);
    assert.equal(e.denied, true);
    return true;
  });
  client.close();
});

test("watch answers now, then on every state change, and stops", async () => {
  const h = host({ ...attached, "state/watch": { watch: 7, value: "light" } });
  const client = await connect(h.io);
  const values = [];
  const stop = await client.watch("theme", "current", (v) => values.push(v));
  h.frames({ type: "CUSTOM", seq: 1, name: "orrery.state.changed", value: { watch: 7, value: "dark" } });
  h.frames({ type: "CUSTOM", seq: 2, name: "orrery.state.changed", value: { watch: 8, value: "other" } });
  await new Promise((r) => setTimeout(r, 20));
  assert.deepEqual(values, ["light", "dark"]);
  await stop();
  assert.ok(h.seen.some((m) => m.method === "state/unwatch" && m.params.watch === 7));
  client.close();
});

test("a refused attach names what the host said", async () => {
  const h = host({
    "client/attach": () => ({ error: { code: -32001, message: "bad token" } }),
  });
  await assert.rejects(connect(h.io), /bad token/);
});

test("connect reads ORRERY_ENDPOINT, ORRERY_TOKEN and ORRERY_SESSION over a socket", async () => {
  let got;
  const server = net.createServer((socket) => {
    const decoder = new Decoder();
    socket.on("data", (chunk) => {
      for (const m of decoder.push(chunk)) {
        got = m;
        socket.write(encode({ jsonrpc: "2.0", id: m.id, result: { protocol: "orrery-client/1", grants: ["draw"] } }));
      }
    });
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const { port } = server.address();
  const client = await connect({
    env: { ORRERY_ENDPOINT: `tcp://127.0.0.1:${port}`, ORRERY_TOKEN: "t0", ORRERY_SESSION: "s-9" },
  });
  assert.equal(got.params.token, "t0");
  assert.equal(got.params.session, "s-9");
  client.close();
  server.close();
});

test("connect reaches a pipe:<name> endpoint over a local socket", async () => {
  const name = `orrery-ext-sdk-test-${process.pid}-${Date.now()}`;
  const path = process.platform === "win32" ? `\\\\.\\pipe\\${name}` : join(tmpdir(), `${name}.sock`);
  let got;
  const server = net.createServer((socket) => {
    const decoder = new Decoder();
    socket.on("data", (chunk) => {
      for (const m of decoder.push(chunk)) {
        got = m;
        socket.write(encode({ jsonrpc: "2.0", id: m.id, result: { protocol: "orrery-client/1", grants: ["draw"] } }));
      }
    });
  });
  await new Promise((r) => server.listen(path, r));
  const endpoint = process.platform === "win32" ? `pipe:${name}` : `pipe:${path}`;
  const client = await connect({ env: { ORRERY_ENDPOINT: endpoint, ORRERY_TOKEN: "t1" } });
  assert.equal(got.params.token, "t1");
  client.close();
  server.close();
});

test("no endpoint says what to set", async () => {
  await assert.rejects(connect({ env: {} }), /ORRERY_ENDPOINT/);
});

test("defineClient checks its definition and hands back what it was given", () => {
  assert.throws(() => defineClient({ serve: false }), /needs a `run/);
  assert.throws(() => defineClient({ serve: false, run() {}, draws: "toast" }), /`draws` is a list/);
  const def = defineClient({ serve: false, draws: ["toast"], async run() {} });
  assert.deepEqual(def.draws, ["toast"]);
});

test("a served client attaches with its draws, runs, and detaches", async () => {
  const h = host(attached);
  let ran = false;
  const def = defineClient({
    serve: false,
    draws: ["toast"],
    async run(client) {
      ran = true;
      await client.submit("go");
    },
  });
  await def.serve(h.io);
  assert.ok(ran);
  const methods = h.seen.map((m) => m.method);
  assert.deepEqual(methods, ["client/attach", "control/submit", "client/detach"]);
  assert.deepEqual(h.seen[0].params.capabilities, ["toast"]);
});

test("in probe mode a client answers each fixture case by drawing it, and leaves at end of input", async () => {
  const input = new PassThrough();
  const output = new PassThrough();
  const lines = [];
  output.on("data", (c) => lines.push(...String(c).split("\n").filter(Boolean).map((l) => JSON.parse(l))));
  const drawn = [];
  const def = defineClient({
    serve: false,
    draws: ["thread", "consent"],
    draw(element, props) {
      drawn.push(element);
      if (element === "consent") throw new Error("no choices in the props");
    },
    run() {
      throw new Error("a probe never runs the client");
    },
  });
  const done = def.serve({ input, output, env: { ORRERY_CONFORMANCE: "1" } });
  input.write(JSON.stringify({ element: "thread", case: "base", props: { rows: [] } }) + "\n");
  input.write(JSON.stringify({ element: "consent", case: "base", props: {} }) + "\n");
  input.end();
  await done;
  assert.deepEqual(drawn, ["thread", "consent"]);
  assert.deepEqual(lines[0], { element: "thread", case: "base", ok: true });
  assert.deepEqual(lines[1], { element: "consent", case: "base", ok: false, error: "no choices in the props" });
});

test("a client with no draw() in probe mode fails every case with the fix", async () => {
  const input = new PassThrough();
  const output = new PassThrough();
  const lines = [];
  output.on("data", (c) => lines.push(...String(c).split("\n").filter(Boolean).map((l) => JSON.parse(l))));
  const def = defineClient({ serve: false, draws: ["thread"], run() {} });
  const done = def.serve({ input, output, env: { ORRERY_CONFORMANCE: "1" } });
  input.write(JSON.stringify({ element: "thread", case: "base", props: {} }) + "\n");
  input.end();
  await done;
  assert.equal(lines[0].ok, false);
  assert.match(lines[0].error, /draw\(element, props\)/);
});
