// Hooks the host asks a Node extension to answer (plan 40, decisions
// 0078–0084) — the Rust SDK's `hooks.rs`, in Node: interceptors, a driver, a
// context builder and sections, memory, a compactor, a tool selector and an
// MCP connector. Each is a definition field; `hookOffers` is what `ext/load`
// tells the host, `answerHook` answers the host's request by the name given.
//
// Arguments the SDK names are camelCase (`fromState`, `afterTask`); a
// payload the host hands through (an interceptor's payload, a compaction
// plan, a context view, an MCP server table) is the wire's JSON as it came,
// so a rewrite answers the very shape it was given.

import { outcome } from "./ctx.mjs";

/** The five points an interceptor may take (decision 0081 §1). */
export const PHASES = ["tool.before", "tool.after", "context.build", "memory.recall", "provider.before"];

export const METHOD = {
  interceptorRun: "interceptor/run",
  driverAfterTask: "driver/afterTask",
  contextBuild: "context/build",
  contextTop: "context/top",
  contextSection: "context/section",
  memorySave: "memory/save",
  memorySearch: "memory/search",
  memoryForget: "memory/forget",
  memoryRecall: "memory/recall",
  compactorCompact: "compactor/compact",
  toolsSelect: "tools/select",
  mcpConnect: "mcp/connect",
  mcpTools: "mcp/tools",
  mcpCall: "mcp/call",
  mcpPrompts: "mcp/prompts",
  mcpResources: "mcp/resources",
  mcpDisconnect: "mcp/disconnect",
};

/** Single hooks: definition field → the `HookWire` kind and the functions it must have. */
const SINGLE = {
  driver: ["driver", ["afterTask"]],
  contextBuilder: ["context", []],
  memory: ["memory", ["save", "search", "forget"]],
  compactor: ["compactor", ["compact"]],
  toolSelector: ["selector", ["select"]],
  mcpConnector: ["connector", ["connect", "tools", "call"]],
};

/** Every interceptor of a definition: `{ phase, name, mode, tools?, agents?, run }`. */
export function interceptorsOf(definition) {
  return Object.entries(definition.interceptors ?? {}).flatMap(([phase, v]) =>
    [].concat(v).map((i) => ({ ...i, phase })),
  );
}

/** Refuse a hook that would fail confusingly when the host first asks it. */
export function checkHooks(definition) {
  for (const i of interceptorsOf(definition)) {
    const where = `interceptor \`${i.name ?? "?"}\` at \`${i.phase}\``;
    if (!PHASES.includes(i.phase)) {
      throw new TypeError(`interceptors: \`${i.phase}\` is not a point; one of ${PHASES.join(", ")}`);
    }
    if (typeof i.name !== "string" || i.name === "") throw new TypeError(`an interceptor at \`${i.phase}\` has no \`name\``);
    if (i.mode !== "rewrite" && i.mode !== "gate") {
      throw new TypeError(`${where}: \`mode\` is "rewrite" (may change the payload) or "gate" (only allows or denies)`);
    }
    if (typeof i.run !== "function") throw new TypeError(`${where} has no \`run\``);
  }
  for (const [field, [, fns]] of Object.entries(SINGLE)) {
    const hook = definition[field];
    if (hook === undefined) continue;
    if (typeof hook?.name !== "string" || hook.name === "") throw new TypeError(`\`${field}\` has no \`name\``);
    for (const f of fns) {
      if (typeof hook[f] !== "function") throw new TypeError(`\`${field}\` \`${hook.name}\` has no \`${f}\` function`);
    }
  }
  const builder = definition.contextBuilder;
  if (builder !== undefined && typeof builder.build !== "function" && typeof builder.top !== "function") {
    throw new TypeError(`\`contextBuilder\` \`${builder.name}\` has neither a \`build\` nor a \`top\` function`);
  }
  for (const s of definition.contextSections ?? []) {
    if (typeof s?.name !== "string" || s.name === "") throw new TypeError("a context section has no `name`");
    if ((s.fromState === undefined) === (s.render === undefined)) {
      throw new TypeError(`context section \`${s.name}\`: give \`fromState\` (a state key, no call) or \`render\`, one of them`);
    }
  }
  if (definition.onTimer !== undefined && typeof definition.onTimer !== "function") {
    throw new TypeError("`onTimer` is a function that takes the timer's tag");
  }
  if (definition.onEvent !== undefined && !definition.subscribes?.length) {
    throw new TypeError("`onEvent` needs `subscribes`: the bus kinds it gets");
  }
}

/** What `ext/load`'s offers carry for these hooks: `hooks`, `rules`, `context_sections`, `subscribes`. */
export function hookOffers(definition) {
  const hooks = interceptorsOf(definition).map(({ phase, name, mode, tools, agents }) => ({
    kind: "interceptor",
    name,
    phase,
    mode,
    ...(tools?.length || agents?.length
      ? { filter: { ...(tools?.length ? { tools } : {}), ...(agents?.length ? { agents } : {}) } }
      : {}),
  }));
  for (const [field, [kind]] of Object.entries(SINGLE)) {
    if (!definition[field]) continue;
    const hook = { kind, name: definition[field].name };
    // The host asks only what is here, so a builder with no `top` costs nothing.
    if (field === "contextBuilder") {
      if (typeof definition[field].top === "function") hook.top = true;
      if (definition[field].everyTurn) hook.every_turn = true;
      if (typeof definition[field].build !== "function") hook.top_only = true;
    }
    hooks.push(hook);
  }
  const out = { hooks };
  if (definition.rules?.length) out.rules = definition.rules;
  if (definition.contextSections?.length) {
    out.context_sections = definition.contextSections.map(({ name, fromState }) =>
      fromState === undefined ? { name } : { name, from_state: fromState },
    );
  }
  if (definition.subscribes?.length) out.subscribes = definition.subscribes;
  return out;
}

/** An interceptor's answer as the wire's `VerdictWire`. */
export function verdictOf(answer) {
  if (answer == null || answer === "continue") return { t: "continue" };
  if (typeof answer.t === "string") return answer;
  if ("deny" in answer) return { t: "deny", reason: String(answer.deny) };
  if ("rewrite" in answer) return { t: "rewrite", payload: answer.rewrite };
  if ("handled" in answer) return { t: "handled", result: outcomeOf(answer.handled) };
  throw new Error(
    `an interceptor answered ${JSON.stringify(answer)}: expected nothing, { deny }, { rewrite } or { handled }`,
  );
}

/** A value, or an outcome the hook built itself. */
const outcomeOf = (v) => (v && typeof v === "object" && typeof v.t === "string" ? v : outcome.ok(v ?? null));

const single = (definition, field, what, name) => {
  const hook = definition[field];
  if (!hook || hook.name !== name) throw new Error(`no ${what} \`${name}\``);
  return hook;
};

/**
 * Answer the host's hook request `method`, or `undefined` when it is not one
 * of these. `hostAt(at)` is the host services for a hook running at `at`.
 */
export function answerHook(definition, method, p, hostAt) {
  const host = () => hostAt(p.at ?? null);
  switch (method) {
    case METHOD.interceptorRun:
      return (async () => {
        const i = interceptorsOf(definition).find((x) => x.phase === p.phase && x.name === p.name);
        if (!i) throw new Error(`no interceptor \`${p.name}\` at \`${p.phase}\``);
        return { verdict: verdictOf(await i.run(p.payload, host())) };
      })();
    case METHOD.driverAfterTask:
      return (async () => {
        const next = await single(definition, "driver", "driver", p.name).afterTask({ last: p.last, tasks: p.tasks }, host());
        if (next == null) return {};
        return { next: typeof next === "string" ? { text: next } : next };
      })();
    case METHOD.contextBuild:
      return (async () => ({
        edits: (await single(definition, "contextBuilder", "context builder", p.name).build(p.view, host())) ?? [],
      }))();
    case METHOD.contextTop:
      return (async () => {
        const b = single(definition, "contextBuilder", "context builder", p.name);
        const { reason, agent, sections = [], focus = null, summary = null } = p;
        const answer = await b.top({ reason, agent, sections, focus, summary }, host());
        return answer == null ? {} : { sections: answer };
      })();
    case METHOD.contextSection:
      return (async () => {
        const s = (definition.contextSections ?? []).find((x) => x.name === p.name);
        if (!s) throw new Error(`no context section \`${p.name}\``);
        // From state: the host reads its own copy and does not ask.
        if (!s.render) return {};
        const text = await s.render(host());
        return text == null ? {} : { text: String(text) };
      })();
    case METHOD.memorySave:
    case METHOD.memorySearch:
    case METHOD.memoryForget:
    case METHOD.memoryRecall:
      return (async () => {
        const m = single(definition, "memory", "memory", p.name);
        if (method === METHOD.memorySave) return { id: String(await m.save({ text: p.text, scope: p.scope }, host())) };
        if (method === METHOD.memoryForget) {
          await m.forget({ id: p.id }, host());
          return {};
        }
        if (method === METHOD.memoryRecall) return { entries: m.recall ? ((await m.recall({ query: p.query }, host())) ?? []) : [] };
        return { entries: (await m.search({ query: p.query, scope: p.scope ?? null }, host())) ?? [] };
      })();
    case METHOD.compactorCompact:
      return (async () => {
        const c = single(definition, "compactor", "compactor", p.name);
        const { plan, upto = null, focus = null, instructions = null } = p;
        return { compacted: await c.compact({ plan, upto, focus, instructions }, host()) };
      })();
    case METHOD.toolsSelect:
      return (async () => {
        const answer = await single(definition, "toolSelector", "tool selector", p.name).select(p.visible ?? [], host());
        return { declared: answer?.declared ?? [], searchable: answer?.searchable ?? [] };
      })();
    case METHOD.mcpConnect:
    case METHOD.mcpTools:
    case METHOD.mcpCall:
    case METHOD.mcpPrompts:
    case METHOD.mcpResources:
    case METHOD.mcpDisconnect:
      return (async () => {
        const c = single(definition, "mcpConnector", "MCP connector", p.name);
        switch (method) {
          case METHOD.mcpConnect:
            return { link: String(await c.connect(p.server, host())) };
          case METHOD.mcpTools:
            return { tools: (await c.tools(p.link)) ?? [] };
          case METHOD.mcpCall:
            try {
              return { outcome: outcomeOf(await c.call({ link: p.link, tool: p.tool, input: p.input ?? null }, host())) };
            } catch (e) {
              return { outcome: outcome.failed("mcp-call-threw", e?.message ?? e) };
            }
          case METHOD.mcpPrompts:
            return { prompts: c.prompts ? ((await c.prompts(p.link)) ?? []) : [] };
          case METHOD.mcpResources:
            return { resources: c.resources ? ((await c.resources(p.link)) ?? []) : [] };
          default:
            await c.disconnect?.(p.link);
            return {};
        }
      })();
    default:
      return undefined;
  }
}
