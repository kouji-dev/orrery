// @orrery/ext — write an Orrery extension in Node.
//
// ```js
// import { defineExtension } from "@orrery/ext";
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
// **Read `README.md` before trusting the loader hook.** Stripping `fs` and
// `child_process` is an SDK convenience, not a boundary the host enforces.

import { METHOD, eventsOver, makeCtx, outcome, watchOver } from "./ctx.mjs";
import { BrokerDenied, Cancelled, Peer } from "./rpc.mjs";

export { BrokerDenied, Cancelled, outcome };
export { connect, defineClient, PROTOCOL as CLIENT_PROTOCOL } from "./client.mjs";

/**
 * Declare an extension, and serve it over stdio.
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
      serve(checked).catch((e) => {
        process.stderr.write(`${e?.stack ?? e}\n`);
        process.exit(1);
      });
    });
  }
  return checked;
}

/** Serve a definition on a pair of streams. Returns when the host goes away. */
export async function serve(definition, { input = process.stdin, output = process.stdout } = {}) {
  const inFlight = new Map();
  // Watch id → callback, for `state/changed` (decision 0016).
  const watchers = new Map();
  let watch = () => Promise.reject(new Error("not connected"));
  // Subscription id → callback, for `events/event` (decision 0014 §5).
  const subscribers = new Map();
  let events = { subscribe: () => Promise.reject(new Error("not connected")) };

  const peer = new Peer(input, output, {
    async request(method, params) {
      switch (method) {
        case METHOD.load:
          return {
            tools: Object.entries(definition.tools).map(([name, tool]) => ({
              name,
              description: tool.description ?? "",
              input_schema: tool.input ?? { type: "object" },
              atomic: tool.atomic === true,
              requires: tool.requires ?? [],
              ceiling: tool.ceiling ?? null,
              command: tool.command ?? null,
            })),
            problems: definition.problems ?? [],
            offers: offersOf(definition),
          };

        case METHOD.call: {
          const tool = definition.tools[params.tool];
          if (!tool) {
            return { outcome: outcome.failed("no-such-tool", `no tool \`${params.tool}\``) };
          }
          const controller = new AbortController();
          inFlight.set(params.call, controller);
          try {
            return { outcome: await run(peer, tool, params, controller.signal, watch, events) };
          } finally {
            inFlight.delete(params.call);
          }
        }

        case METHOD.shutdown:
          // Answer first: an unanswered shutdown looks like a guest that hung.
          queueMicrotask(() => process.exit(0));
          return null;

        default:
          throw new Error(`no such method: ${method}`);
      }
    },

    notify(method, params) {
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

  watch = watchOver(peer, watchers);
  events = eventsOver(peer, subscribers);
  await peer.listen();
}

/** What `ext/load` says the extension offers besides tools. */
function offersOf(definition) {
  return {
    state: Object.entries(definition.state ?? {}).map(([key, s]) => ({
      key,
      initial: s?.initial ?? null,
      visibility: s?.visibility ?? "private",
    })),
    // Personas (decision 0013): each only narrows what its spawner has.
    agents: Object.entries(definition.agents ?? {}).map(([name, a]) => ({ ...a, name })),
  };
}

/** Run one tool and turn whatever it did into an `Outcome`. */
async function run(peer, tool, params, signal, watch, events) {
  const ctx = makeCtx(peer, {
    call: params.call,
    tool: params.tool,
    budget: params.budget,
    caller: params.caller ?? null,
    signal,
    watch,
    events,
  });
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
  const offers = definition.state || definition.agents;
  if (!offers && (!definition.tools || typeof definition.tools !== "object")) {
    throw new TypeError("an extension declares `tools`, `state` or `agents`");
  }
  for (const [name, agent] of Object.entries(definition.agents ?? {})) {
    if (typeof agent?.description !== "string" || agent.description === "") {
      throw new TypeError(`agent \`${name}\` has no \`description\`: the model that delegates could not choose it`);
    }
  }
  definition.tools ??= {};
  for (const [name, tool] of Object.entries(definition.tools)) {
    if (typeof tool?.run !== "function") {
      throw new TypeError(`tool \`${name}\` has no \`run\``);
    }
    if (tool.command !== undefined && !/^[a-z0-9-]+( [a-z0-9-]+)*$/.test(tool.command)) {
      throw new TypeError(
        `tool \`${name}\`: command \`${tool.command}\` is lowercase words of a-z, 0-9 and \`-\`, one space apart`,
      );
    }
  }
  return definition;
}
