// Decision 0073: `@getorrery/ext` has every call `context-api.json` marks
// `extension: true`, under its own name on a tool's context.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

import { METHOD, callOutbox, eventsOver, makeCtx, watchOver } from "../src/ctx.mjs";
import { answerHook } from "../src/hooks.mjs";
import { METHOD as HOOK } from "../src/register.mjs";

/** Call name → where a tool's `ctx` has it. */
const BINDING = {
  "state.get": "state.get",
  "state.set": "state.set",
  "state.watch": "watch",
  "state.unwatch": "watch", // the `stop()` `watch` resolves to
  "events.subscribe": "events.subscribe",
  "events.unsubscribe": "events.subscribe", // the `stop()` `subscribe` resolves to
  "agents.spawn": "agents.spawn",
  "agents.join": "agents.join",
  "agents.children": "agents.children",
  "agents.inspect": "agents.inspect",
  "agents.message": "agents.message",
  "agents.stop": "agents.stop",
  "person.ask": "person.ask",
  "config.get": "config.get",
  "broker.list": "fs.list",
  "broker.read": "fs.read",
  "broker.write": "fs.write",
  "broker.spawn": "proc.run",
  "broker.fetch": "net.fetch",
  "broker.fetchStream": "net.fetchStream",
  "broker.credential": "creds.get",
  "ext.call": "callTool",
  "ext.register": "register",
  "ext.unregister": "register", // the disposer `register` resolves to
  "ui.surface": "ui.text",
  // Plan 40 W3.5 (decisions 0074–0083).
  "ui.notify": "ui.notify",
  "ui.status": "ui.status",
  "ui.show": "ui.show",
  "ui.hide": "ui.hide",
  // Plan 42 W2.6 (decision 0092 §3).
  "ui.a2ui": "ui.a2ui",
  "session.info": "session.info",
  "session.read": "session.read",
  "session.append": "session.append",
  "model.complete": "model.complete",
  "model.list": "model.list",
  "run.send": "run.send",
  "run.status": "run.status",
  "timer.set": "timer.set",
  "timer.cancel": "timer.cancel",
  "tools.hide": "tools.hide",
  "tools.show": "tools.show",
};

/**
 * Listed in context-api.json, not in `@getorrery/ext` yet: the gap, in the open.
 * Implement one → move it to BINDING, or this test fails.
 */
const expectedMissing = new Set([
  "agents.list", // Rust has it for the agent tree; Node lists only its own (`children`)
  "agents.limit",
  "broker.hasCredential",
  "broker.check", // asked by the ACP extension, Rust-only so far
  "judge.complete", // graders are Rust-only so far
  "provider.event", // providers are Rust-only so far
  "workflow.step", // workflow engines are Rust-only so far
]);

/**
 * Every `host: true` call `@getorrery/ext` answers, and where: a definition field
 * (a hook `answerHook` dispatches), or `sdk:` for what the SDK answers itself.
 */
const HOST = {
  "ext.load": "sdk:",
  "ext.shutdown": "sdk:",
  "config.changed": "sdk:onConfigChanged",
  "tool.call": "sdk:tools",
  "state.changed": "sdk:watch",
  "events.event": "sdk:events.subscribe",
  "net.chunk": "sdk:net.fetchStream",
  "net.end": "sdk:net.fetchStream",
  "model.event": "sdk:model.complete",
  "timer.fired": "sdk:onTimer",
  "ui.a2ui": "sdk:ui.onAction",
  "policy.check": "sdk:policies",
  "router.route": "sdk:routers",
  "driver.afterTask": "driver",
  "interceptor.run": "interceptors",
  "context.build": "contextBuilder",
  "context.top": "contextBuilder",
  "context.section": "contextSections",
  "memory.save": "memory",
  "memory.search": "memory",
  "memory.forget": "memory",
  "memory.recall": "memory",
  "compactor.compact": "compactor",
  "tools.select": "toolSelector",
  "mcp.connect": "mcpConnector",
  "mcp.tools": "mcpConnector",
  "mcp.call": "mcpConnector",
  "mcp.prompts": "mcpConnector",
  "mcp.resources": "mcpConnector",
  "mcp.disconnect": "mcpConnector",
};

/** Host calls a Node extension cannot answer yet. Implement one → move it to HOST. */
const hostMissing = new Set([
  "workflow.check", // workflow engines are Rust-only so far
  "workflow.run",
  "grader.grade", // graders are Rust-only so far
  "provider.stream", // providers are Rust-only so far
  "provider.models",
]);

/** A definition with every hook, each answering something. */
const EVERY_HOOK = {
  interceptors: { "tool.before": { name: "n", mode: "gate", run: () => null } },
  driver: { name: "n", afterTask: () => null },
  contextBuilder: { name: "n", build: () => [], top: () => null },
  contextSections: [{ name: "n", render: () => "x" }],
  memory: { name: "n", save: () => "id", search: () => [], forget: () => {} },
  compactor: { name: "n", compact: () => ({}) },
  toolSelector: { name: "n", select: () => ({}) },
  mcpConnector: { name: "n", connect: () => "l", tools: () => [], call: () => null },
};

function ctx() {
  const peer = { request: async () => ({}), notify() {} };
  return makeCtx(peer, {
    call: "c1",
    tool: "t",
    budget: { wall_clock_ms: 1, output_bytes: 1 },
    signal: new AbortController().signal,
    watch: watchOver(peer, new Map()),
    events: eventsOver(peer, new Map()),
    settings: { config: {}, dataDir: null },
    outbox: callOutbox(peer, "c1"),
    register: async () => () => {},
    extCall: async () => null,
  });
}

const at = (obj, path) => path.split(".").reduce((o, k) => o?.[k], obj);

test("every extension call of the context API is on a tool's ctx", () => {
  const doc = JSON.parse(readFileSync(new URL("../../../../protocol/context-api.json", import.meta.url), "utf8"));
  const c = ctx();
  const listed = doc.calls.filter((call) => call.extension).map((call) => call.name);
  for (const name of listed) {
    if (expectedMissing.has(name)) {
      assert.equal(typeof at(c, name), "undefined", `${name} is on ctx now: move it from expectedMissing to BINDING`);
      continue;
    }
    assert.ok(name in BINDING, `${name} is in context-api.json but not in @getorrery/ext (add it, then to BINDING)`);
    assert.equal(typeof at(c, BINDING[name]), "function", `${name}: ctx.${BINDING[name]} is not a function`);
  }
  for (const name of [...Object.keys(BINDING), ...expectedMissing]) {
    assert.ok(listed.includes(name), `${name} is bound but context-api.json does not list it for an extension`);
  }
});

test("every host call of the context API is answered, by a hook field or the SDK", async () => {
  const doc = JSON.parse(readFileSync(new URL("../../../../protocol/context-api.json", import.meta.url), "utf8"));
  const listed = doc.calls.filter((call) => call.host).map((call) => call.name);
  const wire = new Set([...Object.values(METHOD), ...Object.values(HOOK)]);
  for (const name of listed) {
    if (hostMissing.has(name)) {
      assert.ok(!(name in HOST), `${name} is both answered and missing`);
      continue;
    }
    assert.ok(name in HOST, `${name} is a host call in context-api.json that @getorrery/ext does not answer (add it, then to HOST)`);
    const method = name.replace(".", "/");
    if (HOST[name].startsWith("sdk:")) {
      assert.ok(wire.has(method), `${name}: \`${method}\` is not in the SDK's METHOD tables`);
      continue;
    }
    assert.ok(HOST[name] in EVERY_HOOK, `${name}: \`${HOST[name]}\` is not a hook field`);
    const params = { name: "n", phase: "tool.before", link: "l", at: null, payload: {}, visible: [] };
    const answered = answerHook(EVERY_HOOK, method, params, () => ({}));
    assert.notEqual(answered, undefined, `${name}: answerHook does not dispatch \`${method}\``);
    await answered;
  }
  for (const name of [...Object.keys(HOST), ...hostMissing]) {
    assert.ok(listed.includes(name), `${name} is answered but context-api.json does not list it as a host call`);
  }
});
