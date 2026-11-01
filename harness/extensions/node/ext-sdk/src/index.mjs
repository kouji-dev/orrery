// @getorrery/ext — write an Orrery extension in Node.
//
// ```js
// import { defineExtension } from "@getorrery/ext";
//
// export default defineExtension({
//   tools: {
//     impacted: {
//       description: "Modules impacted by the current diff",
//       input: { type: "object", properties: { since: { type: "string" } } },
//       async run({ since = "HEAD~1" }, ctx) {
//         const out = await ctx.proc.run("java", ["-jar", "bg.jar", "--since", since]);
//         return ctx.ui.table({ columns: ["module", "reason"], rows: parse(out.stdout) });
//       },
//     },
//   },
// });
// ```
//
// Everything callable is a tool (decision 0020). A tool may carry a
// **command** a person types, and an extension may keep **state** (decision
// 0010), registered with the host when it loads:
//
// ```js
// export default defineExtension({
//   state: { current: { initial: "light", visibility: "public" } },
//   tools: {
//     toggle: {
//       description: "Switch between light and dark",
//       command: "theme toggle",           // `/theme toggle`
//       async run(_input, ctx) {
//         const now = await ctx.state.get("current");
//         const next = now === "light" ? "dark" : "light";
//         await ctx.state.set("current", next);
//         return `theme is now ${next} (asked by ${ctx.caller})`;
//       },
//     },
//   },
// });
// ```
//
// Its configuration (`[extensions.<id>]`) is `ctx.config`, its data folder is
// `ctx.dataDir`, and `onConfigChanged(config)` runs when the config changes.
//
// It may also answer the host's hooks (decisions 0078–0084) — `interceptors`,
// `driver`, `contextBuilder`, `contextSections`, `memory`, `compactor`,
// `toolSelector`, `mcpConnector` — and `onTimer(tag)` for its timers.
//
// **Read `README.md` before trusting the loader hook.** Stripping `fs` and
// `child_process` is an SDK convenience, not a boundary the host enforces.

import {
  METHOD,
  agentsOver,
  callOutbox,
  eventsOver,
  hostOver,
  makeCtx,
  modelNotification,
  netNotification,
  outcome,
  uiNotification,
  watchOver,
} from "./ctx.mjs";
import { answerHook, checkHooks, hookOffers } from "./hooks.mjs";
import { dial, pipePath } from "./pipe.mjs";
import {
  ExtCallError,
  METHOD as HOOK,
  callOver,
  checkPolicy,
  checkTools,
  liveOf,
  offersWire,
  registerOver,
  route,
  toolWire,
} from "./register.mjs";
import { BrokerDenied, Cancelled, Peer } from "./rpc.mjs";

export { BrokerDenied, Cancelled, ExtCallError, outcome, pipePath };
export { connect, defineClient, PROTOCOL as CLIENT_PROTOCOL } from "./client.mjs";
export { bind, catalog } from "./catalog.mjs";

/**
 * Declare an extension, and serve it on the channel the host named: the
 * `ORRERY_EXT_ENDPOINT` pipe when set (decision 0066 §4), stdio otherwise.
 *
 * The host starts `node index.mjs` and speaks JSON-RPC to it, so there is
 * nothing else for a guest's entry point to do — calling this *is* running.
 * `serve: false` returns the definition without starting, which is how a test
 * calls a tool directly.
 */
export function defineExtension(definition) {
  const checked = validate(definition);
  if (definition.serve !== false && !process.env.ORRERY_EXT_NO_SERVE) {
    // On the next tick, so a module that defines and then exports is finished
    // before the first `ext/load` arrives.
    queueMicrotask(() => {
      channel()
        .then((streams) => serve(checked, streams))
        .catch((e) => {
        process.stderr.write(`${e?.stack ?? e}\n`);
        process.exit(1);
      });
    });
  }
  return checked;
}

/**
 * The channel the host started this guest with: the `pipe:<name>` in
 * `ORRERY_EXT_ENDPOINT` with its `ORRERY_EXT_TOKEN`, or `{}` (stdio) when unset.
 */
export async function channel(env = process.env) {
  const endpoint = env.ORRERY_EXT_ENDPOINT;
  if (!endpoint) return {};
  const path = pipePath(endpoint);
  if (path === undefined) {
    throw new Error(`ORRERY_EXT_ENDPOINT \`${endpoint}\` is not an endpoint: expected \`pipe:<name>\``);
  }
  const socket = await dial(path, endpoint);
  return { input: socket, output: socket, token: env.ORRERY_EXT_TOKEN ?? "" };
}

/**
 * Serve a definition on a pair of streams. Returns when the host goes away.
 *
 * With a `token` (a pipe channel), the first frame is `ext/hello {token}`: a
 * host that refuses it ends the guest with the host's reason.
 */
export async function serve(
  definition,
  { input = process.stdin, output = process.stdout, token } = {},
) {
  const inFlight = new Map();
  // Watch id → callback, for `state/changed` (decision 0016).
  const watchers = new Map();
  let watch = () => Promise.reject(new Error("not connected"));
  // Subscription id → callback, for `events/event` (decision 0014 §5).
  const subscribers = new Map();
  let events = { subscribe: () => Promise.reject(new Error("not connected")) };
  // `ctx.config` and `ctx.dataDir`: set by `ext/load`, changed by `config/changed`.
  const settings = { config: {}, dataDir: null };
  // Tools, policy hooks and routers by name: the definition's, then each `register`'s.
  const live = liveOf(definition);
  let register;
  let call;
  // What a hook, `onTimer`, `onEvent` and `onLoad` are handed: the host services, at `at`.
  const hostAt = (at) => ({
    ...hostOver(peer, { at }),
    at,
    agents: agentsOver(peer),
    events,
    watch,
    get config() {
      return settings.config;
    },
  });

  const peer = new Peer(input, output, {
    async request(method, params) {
      switch (method) {
        case METHOD.load: {
          settings.config = params?.config ?? {};
          settings.dataDir = params?.data_dir ?? null;
          // Undeclared (decision 0010): it offers nothing, as guest.rs's undeclared ctx does.
          const declared = params?.declared !== false;
          if (definition.onLoad || definition.onEvent) {
            // After the load answer is on the wire, so what it registers is not sent twice.
            setImmediate(() => {
              const host = hostAt(null);
              const subscribed = definition.onEvent
                ? events.subscribe(definition.subscribes, (received) => definition.onEvent(received, host))
                : null;
              Promise.all([subscribed, definition.onLoad?.({ register, call, ...host })]).catch((e) =>
                process.stderr.write(`${e?.stack ?? e}
`),
              );
            });
          }
          let offers = { state: [], agents: [] };
          if (declared) {
            const base = offersWire(definition);
            const { hooks, ...more } = hookOffers(definition);
            offers = { ...base, ...more, hooks: [...base.hooks, ...hooks] };
          }
          return {
            tools: Object.entries(definition.tools).map(([name, tool]) => toolWire(name, tool)),
            problems: definition.problems ?? [],
            offers,
          };
        }

        case METHOD.call: {
          const tool = live.tools.get(params.tool);
          if (!tool) {
            return { outcome: outcome.failed("no-such-tool", `no tool \`${params.tool}\``) };
          }
          const controller = new AbortController();
          inFlight.set(params.call, controller);
          try {
            return {
              outcome: await run(peer, tool, params, controller.signal, {
                watch,
                events,
                settings,
                register,
                call,
              }),
            };
          } finally {
            inFlight.delete(params.call);
          }
        }

        // Decision 0067: the host waits a deadline; a throw is a denial (policy) or the default route.
        case HOOK.policyCheck:
          return checkPolicy(live, params);

        case HOOK.routerRoute:
          return route(live, params);

        case METHOD.ping:
          return {};

        case METHOD.shutdown:
          // Answer first: an unanswered shutdown looks like a guest that hung.
          queueMicrotask(() => process.exit(0));
          return null;

        default: {
          // Decisions 0078–0084: interceptors, driver, context, memory, compactor, selector, MCP.
          const answered = answerHook(definition, method, params, hostAt);
          if (answered === undefined) throw new Error(`no such method: ${method}`);
          return answered;
        }
      }
    },

    notify(method, params) {
      if (netNotification(method, params) || modelNotification(method, params) || uiNotification(method, params)) return;
      if (method === METHOD.timerFired) {
        // Decision 0078: a timer it set fired; this may be what started the process.
        Promise.resolve(definition.onTimer?.(params?.tag, { ...hostAt(null), timer: params?.timer })).catch((e) =>
          process.stderr.write(`${e?.stack ?? e}
`),
        );
        return;
      }
      if (method === METHOD.configChanged) {
        settings.config = params?.config ?? {};
        // A rejection is the extension's to handle; it must not kill the guest.
        Promise.resolve(definition.onConfigChanged?.(settings.config)).catch((e) =>
          process.stderr.write(`${e?.stack ?? e}
`),
        );
        return;
      }
      if (method === METHOD.stateChanged) {
        watchers.get(params?.watch)?.(params?.value);
        return;
      }
      if (method === METHOD.eventsEvent) {
        subscribers.get(params?.subscription)?.(params?.received);
        return;
      }
      if (method !== METHOD.cancel) return;
      // One call, not the connection.
      const controller = inFlight.get(params?.call ?? params?.id);
      if (controller) controller.abort();
      else for (const c of inFlight.values()) c.abort();
    },
  });

  register = registerOver(peer, live);
  call = callOver(peer);
  watch = watchOver(peer, watchers);
  events = eventsOver(peer, subscribers);
  const listening = peer.listen();
  if (token !== undefined) await peer.request(METHOD.hello, { token });
  await listening;
}

/** Run one tool and turn whatever it did into an `Outcome`. */
async function run(peer, tool, params, signal, { watch, events, settings, register, call }) {
  const outbox = callOutbox(peer, params.call);
  const ctx = makeCtx(peer, {
    call: params.call,
    tool: params.tool,
    budget: params.budget,
    caller: params.caller ?? null,
    at: params.at ?? null,
    signal,
    watch,
    events,
    settings,
    outbox,
    register,
    extCall: call,
  });
  try {
    return await settle(tool, params, ctx, signal);
  } finally {
    // What the call drew or wrote is on the host before its result is sent.
    await outbox.flush();
  }
}

/** The outcome of a tool's run: its value, or whatever it threw as one. */
async function settle(tool, params, ctx, signal) {
  try {
    const answer = await tool.run(params.input ?? {}, ctx);
    if (answer && typeof answer === "object" && typeof answer.t === "string") {
      return answer; // the tool built its own outcome
    }
    if (answer && typeof answer === "object" && answer.kind) {
      return outcome.ok(null, answer); // a surface from `ctx.ui`
    }
    return outcome.ok(answer ?? null, ctx.ui.last ?? undefined);
  } catch (e) {
    if (signal.aborted || e?.name === "AbortError" || e instanceof Cancelled) {
      return outcome.cancelled();
    }
    // A denial is a value everywhere else in the system; it must not arrive at
    // the model dressed up as a crash.
    if (e instanceof BrokerDenied) {
      return e.rule
        ? outcome.denied(e.rule, e.message)
        : outcome.failed("denied", e.message);
    }
    return outcome.failed("tool-threw", e?.stack ?? e);
  }
}

/** Refuse a definition that would fail confusingly at load. */
function validate(definition) {
  if (!definition || typeof definition !== "object") {
    throw new TypeError("defineExtension takes an object");
  }
  // Decision 0020: actions and commands became tools, and a tool's command.
  for (const old of ["actions", "commands"]) {
    if (definition[old]) {
      throw new TypeError(
        `\`${old}\` is gone: everything callable is a tool now (decision 0020). ` +
          "Move each action under `tools` (its `args` become `input`), and give the tool a `command`.",
      );
    }
  }
  if (definition.onConfigChanged !== undefined && typeof definition.onConfigChanged !== "function") {
    throw new TypeError("`onConfigChanged` is a function that takes the new config");
  }
  if (definition.onLoad !== undefined && typeof definition.onLoad !== "function") {
    throw new TypeError("`onLoad` is a function that takes `{ register, call }`");
  }
  for (const [kind, record] of [["router", definition.routers], ["policy", definition.policies]]) {
    for (const [name, v] of Object.entries(record ?? {})) {
      if (typeof v !== "function" && (kind === "router" || typeof v !== "object")) {
        throw new TypeError(`${kind} \`${name}\` is a function${kind === "policy" ? " or a command allowlist" : ""}`);
      }
    }
  }
  const offers = [
    "state", "agents", "promptSections", "views", "policies", "routers", "onLoad",
    "interceptors", "rules", "driver", "contextBuilder", "contextSections", "memory",
    "compactor", "toolSelector", "mcpConnector", "subscribes", "onTimer", "onEvent",
  ].some((k) => definition[k]);
  if (!offers && (!definition.tools || typeof definition.tools !== "object")) {
    throw new TypeError("an extension declares `tools`, `state`, `agents` or a hook");
  }
  for (const [name, agent] of Object.entries(definition.agents ?? {})) {
    if (typeof agent?.description !== "string" || agent.description === "") {
      throw new TypeError(`agent \`${name}\` has no \`description\`: the model that delegates could not choose it`);
    }
  }
  definition.tools ??= {};
  checkTools(definition.tools);
  checkHooks(definition);
  return definition;
}
