// The client half of the SDK: `orrery-client/1` (decision 0038) and
// `defineClient` (plan 36 task 10).
//
// A client is an extension that draws. The host starts it, names the channel in
// `ORRERY_ENDPOINT` (`pipe:<name>` when the manifest grants `tty`, `stdio`
// otherwise; `tcp://host:port` is still read) and a one-time secret in `ORRERY_TOKEN`; the session is
// `ORRERY_SESSION`. Frames arrive as `client/frames` notifications, intents go
// back as `control/*` requests, and a method outside the grant is refused
// naming it. Nothing here draws: what a client does with a frame is its own.

import readline from "node:readline";

import { dial, pipePath } from "./pipe.mjs";
import { Peer } from "./rpc.mjs";

/** The protocol a client names in `client/attach`. */
export const PROTOCOL = "orrery-client/1";

/** The CUSTOM frame a watched key's change arrives as (decision 0016). */
export const STATE_CHANGED = "orrery.state.changed";

/** Where the host's channel is, from the environment the host set. */
function endpointOf(env) {
  const endpoint = env.ORRERY_ENDPOINT;
  if (!endpoint) {
    throw new Error(
      "no endpoint. The host names its channel in $ORRERY_ENDPOINT (`pipe:<name>` or `stdio`); " +
        "a client is started by `orrery --ui <id>`, not run by hand.",
    );
  }
  return endpoint;
}

/** Open the channel: a local socket for `pipe:`, a socket for `tcp://`, this process's own stdio for `stdio`. */
async function open(endpoint) {
  if (endpoint === "stdio") return { input: process.stdin, output: process.stdout };
  const pipe = pipePath(endpoint);
  if (pipe !== undefined) {
    const socket = await dial(pipe, endpoint);
    return { input: socket, output: socket };
  }
  if (!endpoint.startsWith("tcp://")) {
    throw new Error(
      `\`${endpoint}\` is not an endpoint: expected \`pipe:<name>\`, \`tcp://host:port\` or \`stdio\``,
    );
  }
  const rest = endpoint.slice("tcp://".length);
  const at = rest.lastIndexOf(":");
  const socket = await dial({ port: Number(rest.slice(at + 1)), host: rest.slice(0, at) }, endpoint);
  return { input: socket, output: socket };
}

/**
 * Attach to the host and return the channel.
 *
 * `input` / `output` are the two halves of a channel (a test's pipes); with
 * neither, the endpoint comes from `env` (default `process.env`). `token`,
 * `session` and the rest fall back to the environment the host set.
 *
 * @param {{input?: any, output?: any, env?: Record<string,string|undefined>,
 *          session?: string, token?: string, capabilities?: string[],

 *          cols?: number, rows?: number, since?: number}} [options]
 */
export async function connect(options = {}) {
  const env = options.env ?? process.env;
  const { input, output } =
    options.input && options.output ? options : await open(endpointOf(env));

  const queue = [];
  let wake = null;
  let ended = false;
  const watchers = new Map();
  const finish = () => {
    ended = true;
    wake?.();
    wake = null;
  };
  const push = (frames) => {
    for (const frame of frames) {
      if (
        frame?.type === "CUSTOM" &&
        frame.name === STATE_CHANGED &&
        typeof frame.value?.watch === "number"
      ) {
        watchers.get(frame.value.watch)?.(frame.value.value);
      }
      queue.push(frame);
    }
    wake?.();
    wake = null;
  };

  const peer = new Peer(input, output, {
    async request(method) {
      throw new Error(`a client answers no requests (${method})`);
    },
    notify(method, params) {
      if (method === "client/frames") push(params.frames ?? []);
      else if (method === "client/end") finish();
    },
  });
  peer.listen().then(finish, finish);

  const params = { protocol: PROTOCOL };
  const session = options.session ?? env.ORRERY_SESSION;
  if (session) params.session = session;
  if (options.capabilities?.length) params.capabilities = options.capabilities;
  if (options.cols !== undefined) params.cols = options.cols;
  if (options.rows !== undefined) params.rows = options.rows;
  if (options.since !== undefined) params.since = options.since;
  const token = options.token ?? env.ORRERY_TOKEN;
  if (token) params.token = token;

  const answer = await peer.request("client/attach", params);
  const call = (method, p = {}) => peer.request(method, p);

  return {
    /** What the host holds this client to (`[grants] client`). */
    grants: answer?.grants ?? [],
    protocol: answer?.protocol ?? PROTOCOL,

    /** Every AG-UI event, flat and in order, until the host says it is done. */
    async *frames() {
      for (;;) {
        while (queue.length > 0) yield queue.shift();
        if (ended) return;
        await new Promise((resolve) => {
          wake = resolve;
        });
      }
    },

    submit: (text) => call("control/submit", { text }),
    cancel: () => call("control/cancel", {}),
    consent: (prompt, answer) => call("control/consent", { prompt, answer }),
    intent: (surface, value) => call("control/intent", { surface, value }),
    uiIntent: (node, action, value = null) => call("control/ui_intent", { node, action, value }),
    command: (name, args) => call("control/command", args === undefined ? { name } : { name, args }),
    reattach: (since) => call("control/reattach", { since }),

    /**
     * Watch one state key of one extension (decision 0016): `onChange` gets its
     * value now, then every change. Resolves to `stop()`.
     */
    async watch(ext, key, onChange) {
      const r = await call("state/watch", { ext, key });
      watchers.set(r.watch, onChange);
      onChange(r.value);
      let stopped = false;
      return async () => {
        if (stopped) return;
        stopped = true;
        watchers.delete(r.watch);
        await call("state/unwatch", { watch: r.watch });
      };
    },

    /** Leave the channel politely. */
    async detach() {
      await call("client/detach", {}).catch(() => {});
    },

    /** Stop reading and end `frames()`. */
    close() {
      finish();
      if (input !== process.stdin) input.destroy?.();
    },
  };
}

/**
 * Probe mode: `orrery install` runs a client's fixtures (`fixtures` in its
 * manifest) by starting it with `ORRERY_CONFORMANCE=1`. Each line of input is
 * one case, `{ element, case, props }`; the client draws it (its `draw(element,
 * props)`; a throw means it cannot) and answers `{ element, case, ok, error? }`
 * on one line. It leaves when the input ends. A claim that fails counts as not
 * drawn (decisions 0039 §5, 0040 §5).
 */
async function probe(definition, io = {}) {
  const input = io.input ?? process.stdin;
  const output = io.output ?? process.stdout;
  const lines = readline.createInterface({ input });
  for await (const line of lines) {
    if (!line.trim()) continue;
    let c;
    try {
      c = JSON.parse(line);
    } catch {
      continue;
    }
    let reply;
    try {
      if (typeof definition.draw !== "function") {
        throw new Error(
          "this client has no draw(element, props): add one to defineClient so its `draws` can be proven against the fixtures",
        );
      }
      await definition.draw(c.element, c.props);
      reply = { element: c.element, case: c.case, ok: true };
    } catch (e) {
      reply = { element: c.element, case: c.case, ok: false, error: e?.message ?? String(e) };
    }
    output.write(`${JSON.stringify(reply)}\n`);
  }
  // The caller exits when this returns; a pipe may still hold the answers.
  await new Promise((resolve) => output.write("", resolve));
}

/**
 * Declare a client, and run it.
 *
 * ```js
 * export default defineClient({
 *   draws: ["toast"],                       // every element it draws (else the manifest's)
 *   async run(client) {
 *     for await (const frame of client.frames()) draw(frame);
 *   },
 * });
 * ```
 *
 * Calling this *is* running, as for `defineExtension`: the host started the
 * process, so it attaches, hands `run` the channel, and detaches when `run`
 * returns. `serve: false` returns the definition without starting, which is how
 * a test drives it (`def.serve({ input, output })`).
 */
export function defineClient(definition) {
  if (!definition || typeof definition !== "object") {
    throw new TypeError("defineClient takes an object");
  }
  if (typeof definition.run !== "function") {
    throw new TypeError("a client needs a `run(client)` that draws until the frames stop");
  }
  if (definition.draws !== undefined && !Array.isArray(definition.draws)) {
    throw new TypeError('`draws` is a list of element ids, like ["toast"]');
  }
  if (definition.draw !== undefined && typeof definition.draw !== "function") {
    throw new TypeError("`draw` is a function (element, props) that draws one element, or throws");
  }
  const def = {
    ...definition,
    async serve(io = {}) {
      if ((io.env ?? process.env).ORRERY_CONFORMANCE) return probe(definition, io);
      const client = await connect({
        ...io,
        capabilities: definition.draws ?? [],
        cols: process.stdout.columns,
        rows: process.stdout.rows,
      });
      try {
        await definition.run(client);
      } finally {
        await client.detach();
        client.close();
      }
    },
  };
  if (definition.serve !== false && !process.env.ORRERY_EXT_NO_SERVE) {
    queueMicrotask(() => {
      def.serve().then(
        () => process.exit(0),
        (e) => {
          process.stderr.write(`${e?.message ?? e}\n`);
          process.exit(1);
        },
      );
    });
  }
  return def;
}
