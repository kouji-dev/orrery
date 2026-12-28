// The SDK against a fake host: no harness, no model, no network.
//
// The host half is tested in Rust (`orrery-host-rpc`); this is the guest half
// on its own, which is what an extension author is actually running.

import assert from "node:assert/strict";
import { PassThrough } from "node:stream";
import test from "node:test";

import { Decoder, encode } from "../src/framing.mjs";
import { ExtCallError, a2ui, channel, defineExtension, outcome, pipePath, serve } from "../src/index.mjs";
import { STRIPPED, resolve } from "../src/loader.mjs";

/** A host on a pair of pipes: sends requests, collects replies. */
function host(definition) {
  const toGuest = new PassThrough();
  const fromGuest = new PassThrough();
  const decoder = new Decoder();
  const pending = new Map();
  const requests = [];
  let handleGuestRequest = async () => ({});

  fromGuest.on("data", (chunk) => {
    for (const message of decoder.push(chunk)) {
      if (message.method !== undefined) {
        requests.push(message);
        if (message.id !== undefined) {
          Promise.resolve(handleGuestRequest(message.method, message.params)).then(
            (result) => toGuest.write(encode({ jsonrpc: "2.0", id: message.id, result })),
            (error) =>
              toGuest.write(
                encode({
                  jsonrpc: "2.0",
                  id: message.id,
                  error: { code: error.code ?? -32001, message: error.message, data: error.data },
                }),
              ),
          );
        }
        continue;
      }
      const waiting = pending.get(message.id);
      pending.delete(message.id);
      waiting?.(message);
    }
  });

  const served = serve(definition, { input: toGuest, output: fromGuest });
  let nextId = 1;

  return {
    served,
    requests,
    onGuestRequest(fn) {
      handleGuestRequest = fn;
    },
    ask(method, params) {
      const id = nextId++;
      const answer = new Promise((resolve) => pending.set(id, resolve));
      toGuest.write(encode({ jsonrpc: "2.0", id, method, params }));
      return answer;
    },
    tell(method, params) {
      toGuest.write(encode({ jsonrpc: "2.0", method, params }));
    },
    close() {
      toGuest.end();
    },
  };
}

const BUDGET = { wall_clock_ms: 30_000, output_bytes: 1 << 20 };

test("ext/load reports what the extension contributes", async () => {
  const ext = defineExtension({
    serve: false,
    tools: {
      say: {
        description: "Say it back",
        input: { type: "object", properties: { text: { type: "string" } } },
        requires: ["read"],
        async run({ text }) {
          return { said: text };
        },
      },
    },
  });
  const h = host(ext);

  const reply = await h.ask("ext/load", {});
  assert.equal(reply.result.tools.length, 1);
  assert.deepEqual(reply.result.tools[0].name, "say");
  assert.deepEqual(reply.result.tools[0].requires, ["read"]);
  assert.equal(reply.result.tools[0].input_schema.type, "object");
  h.close();
  await h.served;
});

test("a tool's value comes back as an ok outcome", async () => {
  const ext = defineExtension({
    serve: false,
    tools: { say: { async run({ text }) { return { said: text }; } } },
  });
  const h = host(ext);

  const reply = await h.ask("tool/call", {
    call: "c1",
    tool: "say",
    input: { text: "hello" },
    budget: BUDGET,
  });
  assert.equal(reply.result.outcome.t, "ok");
  assert.deepEqual(reply.result.outcome.value, { said: "hello" });
  h.close();
  await h.served;
});

test("ctx.budget says what one result may be, when the host does", async () => {
  const ext = defineExtension({
    serve: false,
    tools: { size: { async run(_input, ctx) { return { bytes: ctx.budget.result_bytes ?? "older host" }; } } },
  });
  const h = host(ext);

  const ask = async (call, budget) =>
    (await h.ask("tool/call", { call, tool: "size", input: {}, budget })).result.outcome.value.bytes;
  assert.equal(await ask("c1", { ...BUDGET, result_bytes: 6400 }), 6400);
  assert.equal(await ask("c2", BUDGET), "older host");
  h.close();
  await h.served;
});

test("a surface from ctx.ui is the outcome's surface", async () => {
  const ext = defineExtension({
    serve: false,
    tools: {
      rows: {
        async run(_input, ctx) {
          return ctx.ui.table({ columns: ["module"], rows: [["core"]] });
        },
      },
    },
  });
  const h = host(ext);

  const reply = await h.ask("tool/call", {
    call: "c1",
    tool: "rows",
    input: {},
    budget: BUDGET,
  });
  assert.equal(reply.result.outcome.t, "ok");
  assert.equal(reply.result.outcome.surface.kind.t, "table");
  assert.deepEqual(reply.result.outcome.surface.kind.rows, [[{ text: "core" }]]);
  h.close();
  await h.served;
});

test("ctx.proc.run travels up the same connection as a broker request", async () => {
  const ext = defineExtension({
    serve: false,
    tools: {
      build: {
        async run(_input, ctx) {
          const out = await ctx.proc.run("java", ["-version"], { timeoutMs: 1000 });
          return { stdout: out.stdout };
        },
      },
    },
  });
  const h = host(ext);
  h.onGuestRequest(async (method, params) => {
    assert.equal(method, "broker/spawn");
    assert.equal(params.program, "java");
    assert.deepEqual(params.args, ["-version"]);
    return { status: 0, stdout: "17.0.1", stderr: "", truncated: false };
  });

  const reply = await h.ask("tool/call", {
    call: "c1",
    tool: "build",
    input: {},
    budget: BUDGET,
  });
  assert.deepEqual(reply.result.outcome.value, { stdout: "17.0.1" });
  h.close();
  await h.served;
});

test("a denial is an outcome, not a crash", async () => {
  const ext = defineExtension({
    serve: false,
    tools: {
      build: {
        async run(_input, ctx) {
          await ctx.proc.run("java", []);
          return { unreachable: true };
        },
      },
    },
  });
  const h = host(ext);
  h.onGuestRequest(async () => {
    throw Object.assign(new Error("no `spawn` grant covers `java`"), {
      code: -32001,
      data: { denied: true, rule: "11111111-1111-1111-1111-111111111111" },
    });
  });

  const reply = await h.ask("tool/call", {
    call: "c1",
    tool: "build",
    input: {},
    budget: BUDGET,
  });
  assert.equal(reply.result.outcome.t, "denied");
  assert.match(reply.result.outcome.reason, /spawn/);
  h.close();
  await h.served;
});

test("$/cancel reaches one call and leaves the other alone", async () => {
  let release;
  const held = new Promise((r) => {
    release = r;
  });
  const ext = defineExtension({
    serve: false,
    tools: {
      wait: {
        async run(_input, ctx) {
          await new Promise((resolve, reject) => {
            ctx.signal.addEventListener("abort", () => reject(new DOMException("x", "AbortError")));
            held.then(resolve);
          });
          return { finished: true };
        },
      },
    },
  });
  const h = host(ext);

  const doomed = h.ask("tool/call", { call: "c1", tool: "wait", input: {}, budget: BUDGET });
  const spared = h.ask("tool/call", { call: "c2", tool: "wait", input: {}, budget: BUDGET });
  await new Promise((r) => setTimeout(r, 10));
  h.tell("$/cancel", { call: "c1" });

  const first = await doomed;
  assert.equal(first.result.outcome.t, "cancelled");

  release();
  const second = await spared;
  assert.equal(second.result.outcome.t, "ok", "the other call is untouched");
  h.close();
  await h.served;
});

test("a tool that throws fails, and says what threw", async () => {
  const ext = defineExtension({
    serve: false,
    tools: { boom: { async run() { throw new Error("it broke"); } } },
  });
  const h = host(ext);
  const reply = await h.ask("tool/call", { call: "c1", tool: "boom", input: {}, budget: BUDGET });
  assert.equal(reply.result.outcome.t, "failed");
  assert.match(reply.result.outcome.message, /it broke/);
  h.close();
  await h.served;
});

test("an unknown method is an error, not a silent success", async () => {
  const ext = defineExtension({ serve: false, tools: { say: { async run() { return {}; } } } });
  const h = host(ext);
  const reply = await h.ask("ext/nonsense", {});
  assert.ok(reply.error, "the guest refuses a method it does not implement");
  h.close();
  await h.served;
});

test("defineExtension refuses a tool with no run", () => {
  assert.throws(
    () => defineExtension({ serve: false, tools: { broken: { description: "no run" } } }),
    /has no `run`/,
  );
});

test("the loader hook refuses fs and names what to use instead", async () => {
  for (const specifier of STRIPPED.keys()) {
    await assert.rejects(
      () => resolve(specifier, {}, async () => ({ url: "file:///anything" })),
      (e) => e.code === "ERR_MODULE_NOT_FOUND" && /ctx\./.test(e.message),
      `\`${specifier}\` is stripped`,
    );
  }
  // And it is a *convenience*: anything else still resolves.
  const passed = await resolve("node:path", {}, async () => ({ url: "file:///path" }));
  assert.equal(passed.url, "file:///path");
});

test("outcome builders produce the shapes the host deserialises", () => {
  assert.deepEqual(outcome.failed("x", "y"), { t: "failed", code: "x", message: "y" });
  assert.equal(outcome.cancelled().reason, "user");
  assert.equal(outcome.truncated(undefined, 10, 4).bytes_emitted, 10);
});

test("framing survives a split read", () => {
  const bytes = Buffer.concat([
    encode({ jsonrpc: "2.0", id: 1, method: "a" }),
    encode({ jsonrpc: "2.0", id: 2, method: "b" }),
  ]);
  const decoder = new Decoder();
  const first = decoder.push(bytes.subarray(0, 20));
  assert.equal(first.length, 0, "half a header is not a message");
  const rest = decoder.push(bytes.subarray(20));
  assert.deepEqual(rest.map((m) => m.method), ["a", "b"]);
});

test("decision 0020: a tool carries its command, and its ctx has the caller and the state", async () => {
  const state = new Map([["current", "light"]]);
  const ext = defineExtension({
    serve: false,
    state: { current: { initial: "light", visibility: "public" } },
    tools: {
      toggle: {
        description: "Switch between light and dark",
        command: "theme toggle",
        async run(_input, ctx) {
          const now = await ctx.state.get("current");
          const next = now === "light" ? "dark" : "light";
          await ctx.state.set("current", next);
          return `theme is now ${next} (asked by ${ctx.caller})`;
        },
      },
    },
  });
  const h = host(ext);
  h.onGuestRequest(async (method, params) => {
    if (method === "state/get") return state.get(params.key);
    if (method === "state/set") {
      state.set(params.key, params.value);
      return null;
    }
    throw new Error(method);
  });
  const load = await h.ask("ext/load", {});
  assert.equal(load.result.tools[0].name, "toggle");
  assert.equal(load.result.tools[0].command, "theme toggle");
  assert.deepEqual(load.result.offers.state, [{ key: "current", initial: "light", visibility: "public" }]);
  assert.equal(load.result.offers.actions, undefined, "no actions on the wire");
  const called = await h.ask("tool/call", {
    call: "c1",
    tool: "toggle",
    input: {},
    budget: { wall_clock_ms: 1000, output_bytes: 1000 },
    caller: "person",
  });
  assert.equal(called.result.outcome.value, "theme is now dark (asked by person)");
  assert.equal(state.get("current"), "dark");
  h.close();
  await h.served;
});

test("actions and commands are refused with what to write instead, and a bad command is named", () => {
  assert.throws(
    () => defineExtension({ serve: false, actions: { go: { run() {} } } }),
    /`actions` is gone: everything callable is a tool now \(decision 0020\)/,
  );
  assert.throws(
    () => defineExtension({ serve: false, commands: { gogo: { action: "went" } } }),
    /`commands` is gone/,
  );
  assert.throws(
    () => defineExtension({ serve: false, tools: { go: { command: "Go Now", run() {} } } }),
    /tool `go`: command `Go Now` is lowercase words/,
  );
});

// Decision 0073: spawn, join, ask and config.get send what the Rust SDK sends.
test("ctx.agents.spawn / join, ctx.person.ask and ctx.config.get", async () => {
  const ext = defineExtension({
    serve: false,
    tools: {
      delegate: {
        async run(_input, ctx) {
          const id = await ctx.agents.spawn({ task: "scan src/", name: "scout", maxTurns: 4, attached: true });
          const report = await ctx.agents.join(id);
          const answer = await ctx.person.ask("Ship it?", ["yes", "no"]);
          return { id, report, answer, model: ctx.config.get("model"), plain: ctx.config.model, keys: Object.keys(ctx.config) };
        },
      },
    },
  });
  const h = host(ext);
  h.onGuestRequest(async (method) => {
    switch (method) {
      case "agents/spawn":
        return { id: "scout-1" };
      case "agents/join":
        return { report: "found 3" };
      case "person/ask":
        return "yes";
      default:
        return {};
    }
  });
  await h.ask("ext/load", { config: { model: "small" } });
  const reply = await h.ask("tool/call", { call: "c1", tool: "delegate", input: {}, budget: BUDGET, caller: "agent:main" });
  assert.deepEqual(reply.result.outcome.value, {
    id: "scout-1",
    report: "found 3",
    answer: "yes",
    model: "small",
    plain: "small",
    keys: ["model"],
  });
  const asked = h.requests.filter((r) => /^(agents|person)\//.test(r.method)).map((r) => [r.method, r.params]);
  assert.deepEqual(asked, [
    ["agents/spawn", { parent: "main", task: "scan src/", name: "scout", max_turns: 4, attached: true }],
    ["agents/join", { id: "scout-1" }],
    ["person/ask", { question: "Ship it?", choices: ["yes", "no"] }],
  ]);
  h.close();
  await h.served;
});

// A call cut at its limit stops waiting for the agent it started, so the host can hand the report over.
test("ctx.agents.join: a cancelled call sends $/cancel for its wait", async () => {
  const ext = defineExtension({
    serve: false,
    tools: { review: { run: (_input, ctx) => ctx.agents.join("sub-1") } },
  });
  const h = host(ext);
  let refuse;
  h.onGuestRequest(() => new Promise((_, reject) => (refuse = reject)));
  const answer = h.ask("tool/call", { call: "c1", tool: "review", input: {}, budget: BUDGET });
  while (!refuse) await new Promise((r) => setImmediate(r));
  h.tell("$/cancel", { call: "c1" });
  const cancel = () => h.requests.find((m) => m.method === "$/cancel");
  while (!cancel()) await new Promise((r) => setImmediate(r));
  assert.deepEqual(cancel().params, { id: h.requests.find((m) => m.method === "agents/join").id });
  refuse(Object.assign(new Error("cancelled"), { code: -32800 }));
  assert.equal((await answer).result.outcome.t, "cancelled");
  h.close();
  await h.served;
});

// Decision 0032 §2: `ctx.agents` reaches the host's `agents/*` calls, and a
// refusal (not one of its agents) reaches the tool as an error it can read.
test("ctx.agents lists, inspects, messages and stops the extension's agents", async () => {
  const ext = defineExtension({
    serve: false,
    tools: {
      manage: {
        async run(_input, ctx) {
          const kids = await ctx.agents.children();
          const look = await ctx.agents.inspect(kids[0].id, { thread: true });
          const sent = await ctx.agents.message(kids[0].id, "narrow it to src/");
          const stopped = await ctx.agents.stop(kids[0].id);
          let refused = null;
          try {
            await ctx.agents.inspect("sub-9");
          } catch (e) {
            refused = e.message;
          }
          return { kids: kids.map((k) => k.id), state: look.state, to: sent.to, stopped: stopped.stopped, refused };
        },
      },
    },
  });
  const h = host(ext);
  h.onGuestRequest(async (method, params) => {
    switch (method) {
      case "agents/children":
        return [{ id: "sub-1", parent: "main", depth: 1, status: { t: "busy", task: "scan" }, availability: "open" }];
      case "agents/inspect":
        if (params.id !== "sub-1") {
          throw Object.assign(new Error("`sub-9` is not an agent `x` spawned; its agents are: sub-1"), { code: -32602 });
        }
        return { agent: params.id, state: "busy", thread: params.thread ? "…" : undefined, last_steps: [], turns: 2, outcome: {} };
      case "agents/message":
        return { to: params.id, mode: "steer", asAsked: true };
      case "agents/stop":
        return { stopped: true };
      default:
        return null;
    }
  });
  const reply = await h.ask("tool/call", { call: "c1", tool: "manage", input: {}, budget: BUDGET });
  assert.deepEqual(reply.result.outcome.value, {
    kids: ["sub-1"],
    state: "busy",
    to: "sub-1",
    stopped: true,
    refused: "`sub-9` is not an agent `x` spawned; its agents are: sub-1",
  });
  const asked = h.requests.filter((r) => r.method.startsWith("agents/")).map((r) => [r.method, r.params]);
  assert.deepEqual(asked, [
    ["agents/children", {}],
    ["agents/inspect", { id: "sub-1", thread: true }],
    ["agents/message", { id: "sub-1", text: "narrow it to src/" }],
    ["agents/stop", { id: "sub-1" }],
    ["agents/inspect", { id: "sub-9", thread: false }],
  ]);
  h.close();
  await h.served;
});

test("ext/load carries config and dataDir; config/changed updates both and calls onConfigChanged", async () => {
  const seen = [];
  const ext = defineExtension({
    serve: false,
    onConfigChanged(config) {
      seen.push(config);
    },
    tools: {
      look: {
        description: "Read the live config",
        async run(_input, ctx) {
          return { config: ctx.config, dataDir: ctx.dataDir };
        },
      },
    },
  });
  const h = host(ext);

  await h.ask("ext/load", { config: { model: "small" }, data_dir: "/home/u/.orrery/data/x" });
  const first = await h.ask("tool/call", { call: "c1", tool: "look", input: {}, budget: BUDGET });
  assert.deepEqual(first.result.outcome.value, {
    config: { model: "small" },
    dataDir: "/home/u/.orrery/data/x",
  });

  h.tell("config/changed", { config: { model: "large" } });
  const second = await h.ask("tool/call", { call: "c2", tool: "look", input: {}, budget: BUDGET });
  assert.deepEqual(second.result.outcome.value.config, { model: "large" });
  assert.deepEqual(seen, [{ model: "large" }]);

  h.close();
  await h.served;
});

test("an old host that sends {} to ext/load gives an empty config and no dataDir", async () => {
  const ext = defineExtension({
    serve: false,
    tools: {
      look: {
        description: "Read the live config",
        async run(_input, ctx) {
          return { config: ctx.config, dataDir: ctx.dataDir };
        },
      },
    },
  });
  const h = host(ext);
  await h.ask("ext/load", {});
  const reply = await h.ask("tool/call", { call: "c1", tool: "look", input: {}, budget: BUDGET });
  assert.deepEqual(reply.result.outcome.value, { config: {}, dataDir: null });
  h.close();
  await h.served;
});

test("decision 0013: ext/load offers personas, and one with no description is refused", async () => {
  const ext = defineExtension({
    serve: false,
    agents: {
      "code-reviewer": {
        description: "Reviews a change",
        prompt: "You are a code reviewer.",
        tools: ["builtin.read"],
        model: "small",
      },
    },
  });
  const h = host(ext);
  const load = await h.ask("ext/load", {});
  assert.deepEqual(load.result.offers.agents, [
    {
      name: "code-reviewer",
      description: "Reviews a change",
      prompt: "You are a code reviewer.",
      tools: ["builtin.read"],
      model: "small",
    },
  ]);
  h.close();
  await h.served;
  assert.throws(
    () => defineExtension({ serve: false, agents: { x: { prompt: "hi" } } }),
    /agent `x` has no `description`/,
  );
});

test("a pipe: endpoint names a named pipe on Windows and a socket path elsewhere", async () => {
  assert.equal(pipePath("pipe:orrery-ext-1-ab", "win32"), "\\\\.\\pipe\\orrery-ext-1-ab");
  assert.equal(pipePath("pipe:/tmp/orrery-ext-1/e.sock", "linux"), "/tmp/orrery-ext-1/e.sock");
  assert.equal(pipePath("stdio"), undefined);
  assert.deepEqual(await channel({}), {}, "no endpoint is stdio, as before");
  await assert.rejects(channel({ ORRERY_EXT_ENDPOINT: "tcp://127.0.0.1:1" }), /pipe:<name>/);
});

test("on a pipe channel the first frame is ext/hello with the token, and $/ping answers {}", async () => {
  const toGuest = new PassThrough();
  const fromGuest = new PassThrough();
  const decoder = new Decoder();
  const first = new Promise((resolve) => fromGuest.once("data", (c) => resolve(decoder.push(c)[0])));
  const served = serve(
    defineExtension({ serve: false, tools: { t: { run: () => 1 } } }),
    { input: toGuest, output: fromGuest, token: "s3cret" },
  );
  const hello = await first;
  assert.equal(hello.method, "ext/hello");
  assert.deepEqual(hello.params, { token: "s3cret" });
  const pong = new Promise((resolve) => fromGuest.once("data", (c) => resolve(decoder.push(c)[0])));
  toGuest.write(encode({ jsonrpc: "2.0", id: hello.id, result: {} }));
  toGuest.write(encode({ jsonrpc: "2.0", id: 7, method: "$/ping", params: {} }));
  assert.deepEqual((await pong).result, {});
  toGuest.end();
  await served;
});

test("a surface drawn mid-call is a ui/surface request, and the result waits for its reply", async () => {
  const ext = defineExtension({
    serve: false,
    tools: {
      read: {
        async run(_input, ctx) {
          ctx.ui.text("reading");
          await ctx.fs.read("a.txt");
          ctx.ui.markdown("done");
          return "ok";
        },
      },
    },
  });
  const h = host(ext);
  const order = [];
  h.onGuestRequest(async (method, params) => {
    if (method === "ui/surface") {
      // A slow host: the call must not answer before this reply.
      await new Promise((resolve) => setTimeout(resolve, 20));
      assert.equal(params.call, "c1");
      order.push(`ui/surface:${params.surface.kind.t}`);
    }
    return {};
  });

  const reply = await h.ask("tool/call", { call: "c1", tool: "read", input: {}, budget: BUDGET });
  order.push("result");
  assert.equal(reply.result.outcome.t, "ok");
  assert.deepEqual(order, ["ui/surface:text", "ui/surface:markdown", "result"]);
  h.close();
  await h.served;
});

test("every broker and state request names its call", async () => {
  const ext = defineExtension({
    serve: false,
    state: { k: { initial: 0, visibility: "private" } },
    tools: {
      touch: {
        async run(_input, ctx) {
          await ctx.fs.read("a.txt");
          await ctx.state.get("k");
          await ctx.state.set("k", 1);
          return "done";
        },
      },
    },
  });
  const h = host(ext);
  const named = [];
  h.onGuestRequest(async (method, params) => {
    named.push([method, params.call]);
    return {};
  });

  await h.ask("tool/call", { call: "c7", tool: "touch", input: {}, budget: BUDGET });
  assert.deepEqual(named, [
    ["broker/read", "c7"],
    ["state/get", "c7"],
    ["state/set", "c7"],
  ]);
  h.close();
  await h.served;
});

test("ext/load with declared: false offers no state or agents; declared or absent offers them", async () => {
  const ext = defineExtension({
    serve: false,
    state: { k: { initial: 0 } },
    tools: { say: { description: "Say", async run() { return "hi"; } } },
  });
  const h = host(ext);

  const undeclared = await h.ask("ext/load", { declared: false });
  assert.deepEqual(undeclared.result.offers.state, []);
  assert.equal(undeclared.result.tools.length, 1, "its tools are still listed, as guest.rs does");

  const declared = await h.ask("ext/load", { declared: true });
  assert.equal(declared.result.offers.state.length, 1);
  const absent = await h.ask("ext/load", {});
  assert.equal(absent.result.offers.state.length, 1);
  h.close();
  await h.served;
});

test("ctx.net.fetchStream: status and headers, then the body as net/chunks until net/end", async () => {
  const ext = defineExtension({
    serve: false,
    tools: {
      stream: {
        async run(_input, ctx) {
          const res = await ctx.net.fetchStream(
            { method: "POST", url: "https://api.example.com/v1", headers: [["accept", "text/event-stream"]], body: "hi" },
            { cred: { kind: "header", name: "example", header: "x-api-key" } },
          );
          let text = "";
          for await (const chunk of res.body) text += Buffer.from(chunk).toString();
          return { status: res.status, headers: res.headers, text };
        },
      },
    },
  });
  const h = host(ext);
  h.onGuestRequest(async (method, params) => {
    assert.equal(method, "broker/fetchStream");
    assert.equal(params.call, "c1");
    assert.deepEqual(params.cred, { kind: "header", name: "example", header: "x-api-key" });
    assert.deepEqual(params.request, {
      method: "POST",
      url: "https://api.example.com/v1",
      headers: [["accept", "text/event-stream"]],
      body_b64: Buffer.from("hi").toString("base64"),
    });
    const { stream } = params;
    // A chunk that overtakes the answer still lands in the body.
    h.tell("net/chunk", { stream, bytes: Buffer.from("he").toString("base64") });
    setTimeout(() => {
      h.tell("net/chunk", { stream, bytes: Buffer.from("llo").toString("base64") });
      h.tell("net/end", { stream });
    }, 5);
    return { stream, status: 200, headers: [["content-type", "text/event-stream"]] };
  });

  const reply = await h.ask("tool/call", { call: "c1", tool: "stream", input: {}, budget: BUDGET });
  assert.deepEqual(reply.result.outcome.value, {
    status: 200,
    headers: [["content-type", "text/event-stream"]],
    text: "hello",
  });
  h.close();
  await h.served;
});

test("ctx.net.fetchStream: net/end with an error rejects the body, and an abort sends $/cancel net/<stream>", async () => {
  const ext = defineExtension({
    serve: false,
    tools: {
      broken: {
        async run(_input, ctx) {
          const res = await ctx.net.fetchStream({ url: "https://a.example/broken" });
          try {
            for await (const _ of res.body);
          } catch (e) {
            return { error: e.message };
          }
          return { error: null };
        },
      },
      stopped: {
        async run(_input, ctx) {
          const stop = new AbortController();
          const res = await ctx.net.fetchStream({ url: "https://a.example/slow" }, { signal: stop.signal });
          stop.abort();
          try {
            for await (const _ of res.body);
          } catch (e) {
            return { name: e.name };
          }
          return { name: null };
        },
      },
    },
  });
  const h = host(ext);
  const streams = {};
  h.onGuestRequest(async (_method, params) => {
    streams[params.request.url] = params.stream;
    if (params.request.url.endsWith("/broken")) {
      setTimeout(() => h.tell("net/end", { stream: params.stream, error: "connection reset" }), 5);
    }
    return { stream: params.stream, status: 200, headers: [] };
  });

  const broken = await h.ask("tool/call", { call: "c1", tool: "broken", input: {}, budget: BUDGET });
  assert.deepEqual(broken.result.outcome.value, { error: "connection reset" });

  const stopped = await h.ask("tool/call", { call: "c2", tool: "stopped", input: {}, budget: BUDGET });
  assert.deepEqual(stopped.result.outcome.value, { name: "AbortError" });
  const cancel = h.requests.find((m) => m.method === "$/cancel");
  assert.deepEqual(cancel.params, { id: `net/${streams["https://a.example/slow"]}` });
  assert.equal(
    h.requests.filter((m) => m.method === "$/cancel").length,
    1,
    "the stream that ended is not cancelled",
  );
  h.close();
  await h.served;
});

test("decision 0067: ext/load offers hooks and data policies, and the guest answers policy/check and router/route", async () => {
  const ext = defineExtension({
    serve: false,
    promptSections: { style: "Answer briefly." },
    policies: {
      "no-rm": ({ tool, input }) => (tool === "builtin.bash" && /rm -rf/.test(input?.command) ? "no rm -rf" : undefined),
      readonly: { agent: "reviewer", tool: "builtin.bash", patterns: ["git diff*"], written: "readonly" },
    },
    routers: {
      quiet: async ({ to, text }) => (text === "spam" ? { reject: "spam" } : to === "old" ? { redirect: "new" } : "deliver"),
    },
  });
  const h = host(ext);
  const load = await h.ask("ext/load", {});
  assert.deepEqual(load.result.offers.prompt_sections, [{ name: "style", text: "Answer briefly." }]);
  assert.deepEqual(load.result.offers.policies, [
    { agent: "reviewer", tool: "builtin.bash", patterns: ["git diff*"], written: "readonly", name: "readonly" },
  ]);
  assert.deepEqual(load.result.offers.hooks, [
    { kind: "policy", name: "no-rm" },
    { kind: "router", name: "quiet" },
  ]);

  const check = (input) =>
    h.ask("policy/check", { name: "no-rm", agent: "main", subject: "agent", tool: "builtin.bash", input });
  assert.deepEqual((await check({ command: "rm -rf /" })).result, { deny: "no rm -rf" });
  assert.deepEqual((await check({ command: "ls" })).result, {});
  const unknown = await h.ask("policy/check", { name: "nope", agent: "main", subject: "agent", tool: "x", input: {} });
  assert.match(unknown.error.message, /no policy `nope`/);

  const routeOf = async (to, text) =>
    (await h.ask("router/route", { name: "quiet", from: "main", to, mode: "steer", text, agents: [] })).result;
  assert.deepEqual(await routeOf("a", "hi"), { route: "deliver" });
  assert.deepEqual(await routeOf("old", "hi"), { route: "redirect", to: "new" });
  assert.deepEqual(await routeOf("a", "spam"), { route: "reject", reason: "spam" });
  h.close();
  await h.served;
});

test("ctx.register sends ext/register, serves what it registered, and its disposer sends ext/unregister", async () => {
  let dispose;
  const ext = defineExtension({
    serve: false,
    tools: {
      setup: {
        async run(_input, ctx) {
          dispose = await ctx.register({
            tools: { late: { description: "Registered late", command: "late", run: async () => "late ran" } },
            state: { count: { initial: 0 } },
            policies: { guard: () => "guarded" },
          });
          return "registered";
        },
      },
      teardown: {
        async run() {
          await dispose();
          return "disposed";
        },
      },
    },
  });
  const h = host(ext);
  h.onGuestRequest(async () => ({}));

  await h.ask("tool/call", { call: "c1", tool: "setup", input: {}, budget: BUDGET });
  const registered = h.requests.find((m) => m.method === "ext/register");
  assert.deepEqual(registered.params.tools, [
    {
      name: "late",
      description: "Registered late",
      input_schema: { type: "object" },
      atomic: false,
      requires: [],
      ceiling: null,
      command: "late",
    },
  ]);
  assert.deepEqual(registered.params.offers.state, [{ key: "count", initial: 0, visibility: "private" }]);
  assert.deepEqual(registered.params.offers.hooks, [{ kind: "policy", name: "guard" }]);

  const late = await h.ask("tool/call", { call: "c2", tool: "late", input: {}, budget: BUDGET });
  assert.equal(late.result.outcome.value, "late ran");
  const guard = await h.ask("policy/check", { name: "guard", agent: "main", subject: "agent", tool: "x", input: {} });
  assert.deepEqual(guard.result, { deny: "guarded" });

  await h.ask("tool/call", { call: "c3", tool: "teardown", input: {}, budget: BUDGET });
  assert.deepEqual(
    h.requests.filter((m) => m.method === "ext/unregister").map((m) => m.params),
    [
      { kind: "tool", name: "late" },
      { kind: "state", name: "count" },
      { kind: "policy", name: "guard" },
    ],
  );
  const gone = await h.ask("tool/call", { call: "c4", tool: "late", input: {}, budget: BUDGET });
  assert.equal(gone.result.outcome.t, "failed");
  h.close();
  await h.served;
});

test("ctx.callTool is an ext/call: a value, a denial, and a no-such error with its hint", async () => {
  const ext = defineExtension({
    serve: false,
    tools: {
      relay: {
        async run({ tool }, ctx) {
          try {
            return { value: await ctx.callTool(tool, { q: 1 }) };
          } catch (e) {
            // Not `kind`: a returned object with `kind` is a surface.
            if (e instanceof ExtCallError) return { error: e.kind, hint: e.hint };
            throw e;
          }
        },
      },
    },
  });
  const h = host(ext);
  h.onGuestRequest(async (method, params) => {
    assert.equal(method, "ext/call");
    assert.deepEqual(params.input, { q: 1 });
    if (params.tool === "other.ok") return { value: { answer: 42 } };
    if (params.tool === "other.secret") {
      throw Object.assign(new Error("policy refused it"), { code: -32011, data: { kind: "denied" } });
    }
    throw Object.assign(new Error("no tool"), {
      code: -32011,
      data: { kind: "no-such", tool: params.tool, hint: "other.ok" },
    });
  });

  const ask = (tool, call) => h.ask("tool/call", { call, tool: "relay", input: { tool }, budget: BUDGET });
  assert.deepEqual((await ask("other.ok", "c1")).result.outcome.value, { value: { answer: 42 } });
  const denied = (await ask("other.secret", "c2")).result.outcome;
  assert.deepEqual([denied.t, denied.code, denied.message], ["failed", "denied", "policy refused it"]);
  assert.deepEqual((await ask("other.typo", "c3")).result.outcome.value, { error: "no-such", hint: "other.ok" });
  h.close();
  await h.served;
});

// Plan 40 W3.5 (decisions 0074–0083): the host services on a tool's ctx send
// what the Rust SDK sends, in snake_case on the wire.
test("ctx.model, session, run, timer, tools, ui and person.ask kinds reach the host", async () => {
  const ext = defineExtension({
    serve: false,
    tools: {
      all: {
        async run(_input, ctx) {
          const streamed = [];
          const live = await ctx.model.complete(
            { prompt: "hi", maxOutputTokens: 64, model: { config: "model" } },
            { onEvent: (e) => streamed.push(e.t) },
          );
          const once = await ctx.model.complete({ system: "s", messages: [{ role: "user", content: [] }], fallback: "fail" });
          const models = await ctx.model.list();
          const info = await ctx.session.info();
          const page = await ctx.session.read({ limit: 5 });
          const entry = await ctx.session.append("note", { shown: "hidden" });
          await ctx.run.send("go on", { target: "queue" });
          const status = await ctx.run.status();
          const timer = await ctx.timer.set(1000, "tick", { hold: true });
          const cancelled = await ctx.timer.cancel(timer);
          const hidden = await ctx.tools.hide("builtin.web*");
          const shown = await ctx.tools.show(["builtin.web*"]);
          await ctx.ui.notify("careful", "warn");
          await ctx.ui.status("build", "green");
          await ctx.ui.status("build");
          const yes = await ctx.person.ask("Ship?", { kind: "confirm", detail: "to main" });
          return {
            live: live.text,
            streamed,
            once: once.text,
            models,
            branch: info.branch,
            page: page.messages.length,
            entry,
            status,
            timer,
            cancelled,
            hidden,
            shown,
            yes,
          };
        },
      },
    },
  });
  const h = host(ext);
  h.onGuestRequest(async (method, params) => {
    switch (method) {
      case "model/complete":
        if (params.stream !== undefined) {
          h.tell("model/event", { stream: params.stream, event: { t: "text-delta", text: "hel" } });
          h.tell("model/event", { stream: params.stream, event: { t: "text-delta", text: "lo" } });
          return { events: [], usage: {}, model: "fixture:m" };
        }
        return { events: [{ t: "text-delta", text: "once" }, { t: "done" }], usage: {}, model: "fixture:m" };
      case "model/list":
        return { models: ["fixture:m"] };
      case "session/info":
        return { session: "s1", branch: "b1", workspace: "w", profile: "p", model: "fixture:m", window: 1000 };
      case "session/read":
        return { messages: [{ role: "user", content: [] }] };
      case "session/append":
        return { entry: "e9" };
      case "run/status":
        return { state: "running", pending: 1 };
      case "timer/set":
        return { timer: 7 };
      case "timer/cancel":
        return { cancelled: true };
      case "tools/hide":
        return { visible: ["a"] };
      case "tools/show":
        return { visible: ["a", "b"] };
      case "person/ask":
        return "yes";
      default:
        return {};
    }
  });
  await h.ask("ext/load", {});
  const at = { session: "s1", branch: "b1", agent: "main" };
  const reply = await h.ask("tool/call", { call: "c1", tool: "all", input: {}, budget: BUDGET, at });
  assert.deepEqual(reply.result.outcome.value, {
    live: "hello",
    streamed: ["text-delta", "text-delta"],
    once: "once",
    models: ["fixture:m"],
    branch: "b1",
    page: 1,
    entry: "e9",
    status: { state: "running", pending: 1 },
    timer: 7,
    cancelled: true,
    hidden: ["a"],
    shown: ["a", "b"],
    yes: "yes",
  });
  const sent = h.requests.filter((r) => r.id !== undefined).map((r) => [r.method, r.params]);
  const msg = [{ role: "user", content: [{ t: "text", text: "hi" }] }];
  assert.deepEqual(sent, [
    ["model/complete", { messages: msg, model: { config: "model" }, max_output_tokens: 64, stream: sent[0][1].stream, call: "c1" }],
    ["model/complete", { messages: [{ role: "user", content: [] }], system: "s", fallback: "fail", call: "c1" }],
    ["model/list", { call: "c1" }],
    ["session/info", { call: "c1" }],
    // The branch is the call's own, from `at`: no extra round trip.
    ["session/read", { branch: "b1", limit: 5, call: "c1" }],
    ["session/append", { text: "note", shown: "hidden", call: "c1" }],
    ["run/send", { input: { text: "go on" }, target: "queue", call: "c1" }],
    ["run/status", { call: "c1" }],
    ["timer/set", { after_ms: 1000, tag: "tick", hold: true, call: "c1" }],
    ["timer/cancel", { timer: 7, call: "c1" }],
    ["tools/hide", { tools: ["builtin.web*"], call: "c1" }],
    ["tools/show", { tools: ["builtin.web*"], call: "c1" }],
    ["ui/notify", { level: "warn", text: "careful", call: "c1" }],
    ["ui/status", { key: "build", text: "green", call: "c1" }],
    ["ui/status", { key: "build", call: "c1" }],
    ["person/ask", { question: "Ship?", choices: [], kind: { t: "confirm", detail: "to main" } }],
  ]);
  h.close();
  await h.served;
});

// Decisions 0074, 0080, 0081: what the host is told at load for the new hooks.
test("ext/load offers interceptors, single hooks, rules, context sections and subscribes", async () => {
  const ext = defineExtension({
    serve: false,
    state: { mood: { initial: "calm" } },
    interceptors: {
      "tool.before": { name: "no-web", mode: "gate", tools: ["builtin.web*"], run: () => ({ deny: "offline" }) },
      "tool.after": [{ name: "redact", mode: "rewrite", agents: ["main"], run: (p) => ({ rewrite: p }) }],
    },
    rules: [{ t: "refuse", tools: ["builtin.rm"], reason: "never" }],
    driver: { name: "loop", afterTask: () => null },
    contextBuilder: { name: "trim", build: () => [] },
    contextSections: [{ name: "mood", fromState: "mood" }, { name: "clock", render: () => "noon" }],
    memory: { name: "notes", save: () => "1", search: () => [], forget: () => {} },
    compactor: { name: "short", compact: () => ({}) },
    toolSelector: { name: "few", select: () => ({}) },
    mcpConnector: { name: "mcp", connect: () => "l", tools: () => [], call: () => null },
    subscribes: ["turn", "tool"],
  });
  const h = host(ext);
  const { offers } = (await h.ask("ext/load", {})).result;
  assert.deepEqual(offers.hooks, [
    { kind: "interceptor", name: "no-web", phase: "tool.before", mode: "gate", filter: { tools: ["builtin.web*"] } },
    { kind: "interceptor", name: "redact", phase: "tool.after", mode: "rewrite", filter: { agents: ["main"] } },
    { kind: "driver", name: "loop" },
    { kind: "context", name: "trim" },
    { kind: "memory", name: "notes" },
    { kind: "compactor", name: "short" },
    { kind: "selector", name: "few" },
    { kind: "connector", name: "mcp" },
  ]);
  assert.deepEqual(offers.rules, [{ t: "refuse", tools: ["builtin.rm"], reason: "never" }]);
  assert.deepEqual(offers.context_sections, [{ name: "mood", from_state: "mood" }, { name: "clock" }]);
  assert.deepEqual(offers.subscribes, ["turn", "tool"]);
  h.close();
  await h.served;
});

// Decisions 0078–0084: each hook the host asks is answered by its definition field.
test("the guest answers interceptor, driver, context, memory, compactor, selector and mcp requests", async () => {
  const seen = [];
  const ext = defineExtension({
    serve: false,
    interceptors: {
      "tool.before": {
        name: "gate",
        mode: "gate",
        run: ({ tool, input }, host) => {
          seen.push(host.at?.agent);
          if (tool === "builtin.bash" && /rm/.test(input.command)) return { deny: "no rm" };
          if (tool === "x.cached") return { handled: { cached: true } };
          return undefined;
        },
      },
      "provider.before": { name: "cheap", mode: "rewrite", run: (o) => ({ rewrite: { ...o, effort: "low" } }) },
    },
    driver: { name: "loop", afterTask: ({ last, tasks }) => (tasks < 2 ? `again after ${last}` : null) },
    contextBuilder: { name: "trim", build: (view) => [{ t: "omit", entries: [view.entries[0].id] }] },
    contextSections: [{ name: "mood", fromState: "mood" }, { name: "clock", render: () => "noon" }],
    memory: {
      name: "notes",
      save: ({ text, scope }) => `${scope}:${text}`,
      search: ({ query, scope }) => [{ query, scope }],
      forget: ({ id }) => void seen.push(`forgot ${id}`),
    },
    compactor: { name: "short", compact: ({ plan, focus }) => ({ plan, focus }) },
    toolSelector: {
      name: "few",
      select: (visible) => ({ declared: [visible[0].name], searchable: visible.slice(1).map((t) => t.name) }),
    },
    mcpConnector: {
      name: "mcp",
      connect: (server) => `link:${server.command}`,
      tools: () => [{ name: "echo" }],
      call: ({ tool, input }) => {
        if (tool === "boom") throw new Error("server gone");
        return { echoed: input };
      },
    },
  });
  const h = host(ext);
  await h.ask("ext/load", {});
  const at = { session: "s", branch: "b", agent: "main" };
  const ask = async (method, params) => {
    const r = await h.ask(method, { at, ...params });
    return r.result ?? r.error;
  };
  const run = (name, phase, payload) => ask("interceptor/run", { name, phase, payload });

  assert.deepEqual(await run("gate", "tool.before", { tool: "builtin.bash", input: { command: "rm -rf" } }), {
    verdict: { t: "deny", reason: "no rm" },
  });
  assert.deepEqual(await run("gate", "tool.before", { tool: "a.b", input: {} }), { verdict: { t: "continue" } });
  assert.deepEqual(await run("gate", "tool.before", { tool: "x.cached", input: {} }), {
    verdict: { t: "handled", result: { t: "ok", value: { cached: true } } },
  });
  assert.deepEqual(await run("cheap", "provider.before", { max_output_tokens: 9 }), {
    verdict: { t: "rewrite", payload: { max_output_tokens: 9, effort: "low" } },
  });
  assert.match((await run("gate", "tool.after", {})).message, /no interceptor `gate` at `tool.after`/);
  assert.equal(seen[0], "main");

  assert.deepEqual(await ask("driver/afterTask", { name: "loop", last: "done", tasks: 1 }), {
    next: { text: "again after done" },
  });
  assert.deepEqual(await ask("driver/afterTask", { name: "loop", last: "done", tasks: 2 }), {});
  assert.match((await ask("driver/afterTask", { name: "other", last: "", tasks: 1 })).message, /no driver `other`/);

  const view = { entries: [{ id: "e1", kind: "user", tokens: 3, preview: "hi" }], budget: {} };
  assert.deepEqual(await ask("context/build", { name: "trim", view }), { edits: [{ t: "omit", entries: ["e1"] }] });
  assert.deepEqual(await ask("context/section", { name: "clock" }), { text: "noon" });
  assert.deepEqual(await ask("context/section", { name: "mood" }), {});

  assert.deepEqual(await ask("memory/save", { name: "notes", text: "t", scope: "project" }), { id: "project:t" });
  assert.deepEqual(await ask("memory/search", { name: "notes", query: "q" }), { entries: [{ query: "q", scope: null }] });
  assert.deepEqual(await ask("memory/recall", { name: "notes", query: "q" }), { entries: [] });
  assert.deepEqual(await ask("memory/forget", { name: "notes", id: "project:t" }), {});
  assert.ok(seen.includes("forgot project:t"));

  assert.deepEqual(await ask("compactor/compact", { name: "short", plan: { upto: 3 }, focus: "tests" }), {
    compacted: { plan: { upto: 3 }, focus: "tests" },
  });
  assert.deepEqual(await ask("tools/select", { name: "few", visible: [{ name: "a" }, { name: "b" }, { name: "c" }] }), {
    declared: ["a"],
    searchable: ["b", "c"],
  });

  assert.deepEqual(await ask("mcp/connect", { name: "mcp", server: { command: "srv" } }), { link: "link:srv" });
  assert.deepEqual(await ask("mcp/tools", { name: "mcp", link: "link:srv" }), { tools: [{ name: "echo" }] });
  assert.deepEqual(await ask("mcp/call", { name: "mcp", link: "link:srv", tool: "echo", input: { x: 1 } }), {
    outcome: { t: "ok", value: { echoed: { x: 1 } } },
  });
  assert.equal((await ask("mcp/call", { name: "mcp", link: "link:srv", tool: "boom", input: {} })).outcome.t, "failed");
  assert.deepEqual(await ask("mcp/prompts", { name: "mcp", link: "link:srv" }), { prompts: [] });
  assert.deepEqual(await ask("mcp/disconnect", { name: "mcp", link: "link:srv" }), {});
  h.close();
  await h.served;
});

// Decision 0078: a fired timer reaches `onTimer` with its tag and the host services.
test("timer/fired calls onTimer(tag), which may use the host", async () => {
  let fired;
  const done = new Promise((resolve) => {
    fired = resolve;
  });
  const ext = defineExtension({
    serve: false,
    onTimer: async (tag, h) => {
      await h.run.send(`timer ${tag} (#${h.timer})`, { shown: { lead: "timer" } });
      fired();
    },
  });
  const h = host(ext);
  await h.ask("ext/load", {});
  h.tell("timer/fired", { timer: 3, tag: "nudge" });
  await done;
  const send = h.requests.find((r) => r.method === "run/send");
  assert.deepEqual(send.params, { input: { text: "timer nudge (#3)" }, shown: { lead: "timer" } });
  h.close();
  await h.served;
});

test("a hook that would fail when first asked is refused at definition, saying what to write", () => {
  assert.throws(
    () => defineExtension({ serve: false, interceptors: { "tool.before": { name: "g", run: () => null } } }),
    /`mode` is "rewrite" .* or "gate"/,
  );
  assert.throws(
    () => defineExtension({ serve: false, interceptors: { "turn.start": { name: "g", mode: "gate", run() {} } } }),
    /not a point/,
  );
  assert.throws(() => defineExtension({ serve: false, memory: { name: "m", save() {} } }), /`memory` `m` has no `search` function/);
  assert.throws(() => defineExtension({ serve: false, contextSections: [{ name: "s" }] }), /`fromState` .* or `render`/);
  assert.throws(() => defineExtension({ serve: false, onEvent() {} }), /`onEvent` needs `subscribes`/);
});

// Decision 0122: a surface in code. Create it, update its data model, hear
// its presses through `ui.onAction`.
test("ui.a2ui creates and updates a surface, ui.onAction hears its presses", async () => {
  let heard;
  const pressed = new Promise((resolve) => {
    heard = resolve;
  });
  const others = [];
  let loaded;
  const ready = new Promise((resolve) => {
    loaded = resolve;
  });
  const { c, path, surface, set } = a2ui;
  const ext = defineExtension({
    serve: false,
    onLoad: async (h) => {
      h.ui.onAction("ci", heard);
      const stop = h.ui.onAction("other", (e) => others.push(e));
      stop();
      await h.ui.a2ui(surface({ id: "ci", place: "pane.right", data: { failed: 0 }, components: [c("root", "Text", { text: path("/failed") })] }));
      await h.ui.a2ui(set("ci", "/failed", 2));
      loaded();
    },
  });
  const h = host(ext);
  await h.ask("ext/load", {});
  await ready;
  const ui = h.requests.filter((r) => r.method.startsWith("ui/")).map((r) => [r.method, r.params]);
  assert.deepEqual(ui, [
    ["ui/a2ui", { version: "1.0", createSurface: { surfaceId: "ci", catalogId: a2ui.CATALOG_ID,
      components: [{ id: "root", component: "Text", text: { "@path": "/failed" } }], dataModel: { failed: 0 },
      metadata: { extensions: { dev_getorrery: { place: "pane.right" } } } } }],
    ["ui/a2ui", { version: "1.0", updateDataModel: { surfaceId: "ci", path: "/failed", value: 2 } }],
  ]);
  const action = (surfaceId) => ({ version: "1.0", action: { name: "rerun", surfaceId, sourceComponentId: "go", context: { run: 7 } } });
  h.tell("ui/a2ui", action("other"));
  h.tell("ui/a2ui", action("ci"));
  assert.deepEqual(await pressed, action("ci").action);
  assert.deepEqual(others, [], "a stopped handler hears nothing");
  assert.throws(() => c("x", "Form"), /not in our catalog/);
  h.close();
  await h.served;
});
