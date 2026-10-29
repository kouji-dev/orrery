// Registering after `ext/load`, calling other extensions, and answering the
// host's policy and router hooks (decision 0010 §2 and §4, decision 0067,
// plan 39 P8) — the Rust SDK's `calls.rs` and `guest.rs`, in Node.
//
// What a guest offers has one shape wherever it is written: the definition
// `ext/load` answers with, or a `register(spec)` later. Each kind is the
// wire's: tools, state, agents, prompt sections, views, policies (a function
// is a hook the host asks as `policy/check`; an object is a command allowlist
// the host evaluates itself) and routers (asked as `router/route`).

import { BrokerDenied } from "./rpc.mjs";

export const METHOD = {
  register: "ext/register",
  unregister: "ext/unregister",
  call: "ext/call",
  policyCheck: "policy/check",
  routerRoute: "router/route",
};

/** The JSON-RPC error code an `ext/call` refusal or failure carries. */
const EXT_CALL_FAILED = -32011;

/** An `ext/call` that did not succeed: `kind` is `no-such`, `bad-argument` or `failed`. */
export class ExtCallError extends Error {
  constructor(message, data = {}) {
    super(message);
    this.name = "ExtCallError";
    this.kind = data.kind ?? "failed";
    /** `no-such`: the tool asked for, and what exists instead. */
    this.tool = data.tool;
    this.hint = data.hint;
    /** `bad-argument`: which field. */
    this.field = data.field;
  }
}

/** Refuse a tool with no `run`, or a command that is not lowercase words. */
export function checkTools(tools) {
  for (const [name, tool] of Object.entries(tools ?? {})) {
    if (typeof tool?.run !== "function") {
      throw new TypeError(`tool \`${name}\` has no \`run\``);
    }
    if (tool.command !== undefined && !/^[a-z0-9-]+( [a-z0-9-]+)*$/.test(tool.command)) {
      throw new TypeError(
        `tool \`${name}\`: command \`${tool.command}\` is lowercase words of a-z, 0-9 and \`-\`, one space apart`,
      );
    }
  }
}

/** One tool in the wire's shape (`ToolWire`). */
export function toolWire(name, tool) {
  return {
    name,
    description: tool.description ?? "",
    input_schema: tool.input ?? { type: "object" },
    atomic: tool.atomic === true,
    requires: tool.requires ?? [],
    ceiling: tool.ceiling ?? null,
    command: tool.command ?? null,
  };
}

/** Everything but tools, in the wire's shape (`OffersWire`). */
export function offersWire(spec) {
  const policies = Object.entries(spec.policies ?? {});
  return {
    state: Object.entries(spec.state ?? {}).map(([key, s]) => ({
      key,
      initial: s?.initial ?? null,
      visibility: s?.visibility ?? "private",
    })),
    // Personas (decision 0013): each only narrows what its spawner has.
    agents: Object.entries(spec.agents ?? {}).map(([name, a]) => ({ ...a, name })),
    prompt_sections: Object.entries(spec.promptSections ?? {}).map(([name, text]) => ({ name, text: String(text) })),
    views: spec.views ?? [],
    policies: policies.filter(([, p]) => typeof p !== "function").map(([name, p]) => ({ ...p, name })),
    hooks: [
      ...policies.filter(([, p]) => typeof p === "function").map(([name]) => ({ kind: "policy", name })),
      ...Object.keys(spec.routers ?? {}).map((name) => ({ kind: "router", name })),
    ],
  };
}

/** Every `(kind, name)` a spec registers: what `ext/unregister` names. */
function names(spec) {
  const of = (kind, record) => Object.keys(record ?? {}).map((name) => [kind, name]);
  return [
    ...of("tool", spec.tools),
    ...of("state", spec.state),
    ...of("agent", spec.agents),
    ...of("prompt-section", spec.promptSections),
    ...(spec.views ?? []).map((v) => ["view", String(v.event)]),
    ...of("policy", spec.policies),
    ...of("router", spec.routers),
  ];
}

/**
 * The code a guest answers itself: its tools, policy hooks and routers by
 * name, from the definition and from every `register` since.
 */
export function liveOf(definition) {
  const fns = (record) => new Map(Object.entries(record ?? {}).filter(([, f]) => typeof f === "function"));
  return {
    tools: new Map(Object.entries(definition.tools ?? {})),
    policies: fns(definition.policies),
    routers: fns(definition.routers),
  };
}

/**
 * `register(spec)`: send `spec` up as `ext/register`; resolves to a disposer
 * that sends an `ext/unregister` for each thing it registered. What it
 * registers lives as long as this process (decision 0066 §8).
 */
export function registerOver(peer, live) {
  return async (spec) => {
    checkTools(spec.tools);
    const local = [
      [live.tools, Object.entries(spec.tools ?? {})],
      [live.policies, Object.entries(spec.policies ?? {}).filter(([, f]) => typeof f === "function")],
      [live.routers, Object.entries(spec.routers ?? {})],
    ];
    // Answerable before the host's reply: it may ask a hook the moment it has it.
    for (const [map, entries] of local) for (const [name, v] of entries) map.set(name, v);
    const forget = () => {
      for (const [map, entries] of local) for (const [name, v] of entries) if (map.get(name) === v) map.delete(name);
    };
    try {
      await peer.request(METHOD.register, {
        tools: Object.entries(spec.tools ?? {}).map(([name, tool]) => toolWire(name, tool)),
        offers: offersWire(spec),
      });
    } catch (e) {
      forget();
      throw e;
    }
    let disposed = false;
    return async () => {
      if (disposed) return;
      disposed = true;
      forget();
      for (const [kind, name] of names(spec)) await peer.request(METHOD.unregister, { kind, name });
    };
  };
}

/**
 * `call("<ext>.<tool>", input)`: another extension's tool (or its own),
 * through the host, checked as any call by `ext:<id>`. Resolves to what the
 * tool returned; a refusal throws `BrokerDenied`, anything else `ExtCallError`.
 */
export function callOver(peer) {
  return async (tool, input = {}) => {
    try {
      const reply = await peer.request(METHOD.call, { tool, input });
      return reply?.value ?? null;
    } catch (e) {
      if (e?.code !== EXT_CALL_FAILED) throw e;
      if (e.data?.kind === "denied") throw new BrokerDenied(e.message);
      throw new ExtCallError(e.message, e.data);
    }
  };
}

/** `policy/check`: one policy hook, by name. Returns `{ deny }` or `{}`. */
export async function checkPolicy(live, { name, agent, subject, tool, input }) {
  const policy = live.policies.get(name);
  if (!policy) throw new Error(`no policy \`${name}\``);
  const deny = await policy({ agent, subject, tool, input: input ?? null });
  return deny ? { deny: String(deny) } : {};
}

/**
 * `router/route`: one router hook, by name. It returns `"deliver"`,
 * `"queue"`, `{ redirect: to }` or `{ reject: reason }`; nothing is deliver.
 */
export async function route(live, { name, from, to, mode, text, agents }) {
  const router = live.routers.get(name);
  if (!router) throw new Error(`no router \`${name}\``);
  const answer = (await router({ from, to, mode, text, agents: agents ?? [] })) ?? "deliver";
  if (answer === "deliver" || answer === "queue") return { route: answer };
  if (typeof answer?.redirect === "string") return { route: "redirect", to: answer.redirect };
  if (answer?.reject !== undefined) return { route: "reject", reason: String(answer.reject) };
  throw new Error(`router \`${name}\` answered ${JSON.stringify(answer)}: expected "deliver", "queue", { redirect } or { reject }`);
}
