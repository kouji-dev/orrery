// What a tool is given: `ctx.fs`, `ctx.proc`, `ctx.net`, `ctx.creds`, `ctx.ui`.
//
// Every one of them is a request travelling up the connection the `tool/call`
// came down. Nothing here is a handle: there is no `open`, no `Child`, no
// socket, because a handle once given cannot be budgeted, cancelled or
// audited afterwards.

/** Host→guest and guest→host method names. Kept in one place on purpose. */
export const METHOD = {
  load: "ext/load",
  call: "tool/call",
  shutdown: "ext/shutdown",
  cancel: "$/cancel",
  // Decision 0066 §4: the guest's first frame on a pipe channel, proving its token.
  hello: "ext/hello",
  // Plan 39: a surface a call drew, sent up as it is drawn.
  uiSurface: "ui/surface",
  // Plan 39 T2.4: the host's heartbeat, answered `{}`.
  ping: "$/ping",
  // Host→guest notification: its `[extensions.<id>]` table changed.
  configChanged: "config/changed",
  list: "broker/list",
  read: "broker/read",
  write: "broker/write",
  spawn: "broker/spawn",
  fetch: "broker/fetch",
  // Plan 39 P7: a response whose body follows as `net/chunk`s, then one `net/end`.
  fetchStream: "broker/fetchStream",
  netChunk: "net/chunk",
  netEnd: "net/end",
  credential: "broker/credential",
  // Decision 0010: an extension's own state.
  stateSet: "state/set",
  stateGet: "state/get",
  // Decision 0016: the context API's `watch`, as in every runtime.
  stateWatch: "state/watch",
  stateUnwatch: "state/unwatch",
  stateChanged: "state/changed",
  // Decision 0014 §5: the run's event bus, by kind.
  eventsSubscribe: "events/subscribe",
  eventsUnsubscribe: "events/unsubscribe",
  eventsEvent: "events/event",
  // Decision 0032 §2: the agents this extension spawned.
  agentsChildren: "agents/children",
  agentsInspect: "agents/inspect",
  agentsMessage: "agents/message",
  agentsStop: "agents/stop",
  // Decision 0073 §4: spawn and join, as the Rust SDK has them.
  agentsSpawn: "agents/spawn",
  agentsJoin: "agents/join",
  personAsk: "person/ask",
  // Plan 40 (decisions 0074–0083): the session, models, the run, timers, tools, the UI.
  sessionInfo: "session/info",
  sessionRead: "session/read",
  sessionAppend: "session/append",
  modelComplete: "model/complete",
  modelEvent: "model/event",
  modelList: "model/list",
  runSend: "run/send",
  runStatus: "run/status",
  timerSet: "timer/set",
  timerCancel: "timer/cancel",
  timerFired: "timer/fired",
  toolsHide: "tools/hide",
  toolsShow: "tools/show",
  uiNotify: "ui/notify",
  uiStatus: "ui/status",
  uiShow: "ui/show",
  uiHide: "ui/hide",
  // Plan 50 (decision 0122): A2UI messages, both ways.
  uiA2ui: "ui/a2ui",
};

/** The `broker/fetchStream` bodies being read, by the stream id this process picked. */
const bodies = new Map();
let nextStream = 1;

/**
 * Hand a host notification to the body it belongs to. `true` when it was a
 * `net/chunk` or `net/end`; the connection's notify handler calls this first.
 */
export function netNotification(method, params) {
  if (method === METHOD.netChunk) {
    bodies.get(params?.stream)?.chunk(Buffer.from(params?.bytes ?? "", "base64"));
    return true;
  }
  if (method === METHOD.netEnd) {
    const body = bodies.get(params?.stream);
    bodies.delete(params?.stream);
    body?.end(params?.error);
    return true;
  }
  return false;
}

/**
 * `ctx.net.fetchStream` (the Rust SDK's `RpcBroker::fetch_stream`): the host
 * dials and signs with `cred` — `{ kind: "header", name, header, scheme? }` or
 * `{ kind: "oAuth", name }`, a name, never a value — and answers status and
 * headers; the body is a `ReadableStream` (async-iterable) of the chunks that
 * follow. Aborting `signals` or cancelling the body sends `$/cancel {id: "net/<stream>"}`.
 */
async function fetchStreamOver(peer, req, request, cred, signals) {
  const stream = nextStream++;
  let controller;
  // Listening before asking: a chunk that overtakes the answer waits in the stream.
  const stop = () => {
    // Still listed means `net/end` has not come: the host is still sending.
    if (bodies.delete(stream)) peer.notify(METHOD.cancel, { id: `net/${stream}` });
  };
  const body = new ReadableStream({
    start: (c) => {
      controller = c;
    },
    cancel: stop,
  });
  bodies.set(stream, {
    chunk: (bytes) => controller.enqueue(new Uint8Array(bytes)),
    end: (error) =>
      error == null ? controller.close() : controller.error(new Error(String(error))),
  });
  const abort = () => {
    if (!bodies.has(stream)) return;
    stop();
    controller.error(new DOMException("cancelled", "AbortError"));
  };
  for (const s of signals) s.addEventListener("abort", abort, { once: true });

  const { body: sent, method = "GET", url, headers = [] } = request;
  const bodyB64 = sent == null ? undefined : Buffer.from(sent).toString("base64");
  let reply;
  try {
    reply = await req(METHOD.fetchStream, {
      stream,
      request: { method, url, headers, ...(bodyB64 === undefined ? {} : { body_b64: bodyB64 }) },
      ...(cred ? { cred } : {}),
    });
  } catch (e) {
    stop(); // refused or failed: stop listening
    throw e;
  }
  if (signals.some((s) => s.aborted)) {
    abort(); // aborted while waiting for the answer
    throw new DOMException("cancelled", "AbortError");
  }
  return { status: reply.status, headers: reply.headers ?? [], body };
}

/** Streamed `model/complete`s in flight, by the stream id this process picked. */
const modelStreams = new Map();
let nextModelStream = 1;

/** Hand a `model/event` to its stream's `onEvent`. `true` when it was one. */
export function modelNotification(method, params) {
  if (method !== METHOD.modelEvent) return false;
  modelStreams.get(params?.stream)?.(params?.event);
  return true;
}

/** `ui.onAction` handlers: `{ id, handler }`, `id` null for every surface. */
const uiHandlers = new Set();

/** Hand a `ui/a2ui` action to the `ui.onAction` handlers for its surface. `true` when it was one. */
export function uiNotification(method, params) {
  if (method !== METHOD.uiA2ui || !params?.action) return false;
  const action = params.action;
  for (const h of [...uiHandlers]) {
    if (h.id !== null && h.id !== action.surfaceId) continue;
    // A throw or a rejection is the extension's to handle; it must not kill the guest.
    Promise.resolve()
      .then(() => h.handler(action))
      .catch((e) => process.stderr.write(`${e?.stack ?? e}
`));
  }
  return true;
}

/** `prompt` is one user message; `messages` is the wire's `Message[]` as is. */
const messagesOf = (messages, prompt) =>
  messages ?? [{ role: "user", content: [{ t: "text", text: String(prompt ?? "") }] }];

/** The prose of a completion: its `text-delta` events, joined. */
const textOf = (events) => events.filter((e) => e?.t === "text-delta").map((e) => e.text).join("");

/** Plain text, or the wire's `UserInput` as is. */
const inputOf = (input) => (typeof input === "string" ? { text: input } : input);

/**
 * The host services every runtime has (decisions 0074–0083): the session,
 * models, the run, timers, tool visibility, notices and the status line, and
 * asking the person. On a tool's `ctx`, and handed to every hook and to
 * `onTimer`. `call` names the call in flight, when there is one, so the host
 * resolves "the caller's model" and charges it; `at` is where it runs.
 */
export function hostOver(peer, { call = null, at = null } = {}) {
  const req = (method, params = {}) => peer.request(method, call ? { ...params, call } : params);
  const info = () => req(METHOD.sessionInfo);
  return {
    session: {
      /** `{ session, branch, workspace, profile, model, window, used? }`. */
      info,
      /** This session's branch from the last compaction, paged: `{ messages, next? }`. */
      async read({ branch, after, limit } = {}) {
        const b = branch ?? at?.branch ?? (await info()).branch;
        return req(METHOD.sessionRead, { branch: b, ...(after ? { after } : {}), ...(limit ? { limit } : {}) });
      },
      /** An `ext.message` the model sees from the next pass; answers its entry id. */
      append: async (text, { shown } = {}) =>
        (await req(METHOD.sessionAppend, { text: String(text), ...(shown ? { shown } : {}) })).entry,
    },
    model: {
      /**
       * One completion through the host (decision 0075). `prompt` is one user
       * message, `messages` the wire's; `onEvent` gets each event as it streams.
       * Answers the host's reply plus `text`, the completion's prose.
       */
      async complete({ prompt, messages, system, model, effort, maxOutputTokens, fallback } = {}, { onEvent } = {}) {
        const params = { messages: messagesOf(messages, prompt) };
        if (model !== undefined) params.model = model;
        if (system !== undefined) params.system = system;
        if (effort !== undefined) params.effort = effort;
        if (maxOutputTokens !== undefined) params.max_output_tokens = maxOutputTokens;
        if (fallback !== undefined) params.fallback = fallback;
        const seen = [];
        let stream;
        if (onEvent) {
          stream = nextModelStream++;
          params.stream = stream;
          // Listening before asking: an event that overtakes the answer is not lost.
          modelStreams.set(stream, (event) => {
            seen.push(event);
            onEvent(event);
          });
        }
        try {
          const reply = await req(METHOD.modelComplete, params);
          return { ...reply, text: textOf(onEvent ? seen : (reply.events ?? [])) };
        } finally {
          if (stream !== undefined) modelStreams.delete(stream);
        }
      },
      /** The models it may name, as `provider:model`. */
      list: async () => (await req(METHOD.modelList)).models,
    },
    run: {
      /** Input to the session's run, shown as the extension's (decision 0078). */
      send: (input, { target, shown, to } = {}) =>
        req(METHOD.runSend, {
          input: inputOf(input),
          ...(target ? { target } : {}),
          ...(shown ? { shown } : {}),
          ...(to ? { to } : {}),
        }),
      /** `{ state, pending }`. */
      status: () => req(METHOD.runStatus),
    },
    timer: {
      /** `onTimer(tag)` runs after `afterMs`; `hold` holds the run till then. Answers its id. */
      set: async (afterMs, tag, { hold = false } = {}) =>
        (await req(METHOD.timerSet, { after_ms: afterMs, tag: String(tag), hold })).timer,
      /** Whether it was still pending. */
      cancel: async (timer) => (await req(METHOD.timerCancel, { timer })).cancelled,
    },
    tools: {
      /** Hide tools (globs) from this session (decision 0082); answers the visible set. */
      hide: async (tools) => (await req(METHOD.toolsHide, { tools: [].concat(tools) })).visible,
      /** Lift its own hides; answers the visible set. */
      show: async (tools) => (await req(METHOD.toolsShow, { tools: [].concat(tools) })).visible,
    },
    ui: {
      /** The host's own toast, labelled with the extension: `info`, `warn`, `error` (decision 0083). */
      notify: (text, level = "info") => req(METHOD.uiNotify, { level, text: String(text) }),
      /** One segment of the host's status line, latest only; no text clears it. */
      status: (key, text) => req(METHOD.uiStatus, text == null ? { key } : { key, text: String(text) }),
      /**
       * Place a fixed surface, a whole A2UI surface (`a2ui`) or a declared one
       * (`declared` with `data`), exactly one; the same `id` replaces it, a new
       * placement moves it (decisions 0088, 0122).
       */
      show: (params) => req(METHOD.uiShow, params),
      /** One A2UI message for a surface it owns: `createSurface`, `updateComponents`, `updateDataModel` or `deleteSurface` (decision 0122). */
      a2ui: (message) => req(METHOD.uiA2ui, message),
      /** `handler({ name, surfaceId, sourceComponentId, context })` on each press in a surface it owns (`id` narrows it); answers `stop()`. */
      onAction(id, handler) {
        const h = typeof id === "function" ? { id: null, handler: id } : { id: String(id), handler };
        if (typeof h.handler !== "function") throw new TypeError("ui.onAction takes ([surfaceId], handler)");
        uiHandlers.add(h);
        return () => uiHandlers.delete(h);
      },
      /** Remove what it placed under `id` (decision 0088). */
      hide: ({ id }) => req(METHOD.uiHide, { id: String(id) }),
    },
    person: {
      /**
       * Ask the person (decisions 0023, 0083). `(question, ["a", "b"])` picks
       * one, `(question)` is free text; `(question, { kind: "confirm", detail })`,
       * `choose {choices, many}`, `text {placeholder, multiline}` or
       * `form {fields}` asks for that kind.
       */
      ask(question, choices = []) {
        if (Array.isArray(choices)) return peer.request(METHOD.personAsk, { question, choices });
        const { kind, ...rest } = choices;
        return peer.request(METHOD.personAsk, { question, choices: [], kind: { t: kind, ...rest } });
      },
    },
  };
}

/**
 * `ctx.agents` (decision 0032 §2): the agents this extension spawned — list
 * them, look at one, message one, stop one. Core checks each call: an
 * extension reaches only its own agents, and a refusal names the ones it has.
 */
export function agentsOver(peer, caller = null, signal = undefined) {
  return {
    /**
     * Start an agent; answers its id. `params` is the Rust SDK's
     * `AgentSpawnParams` in camelCase (`task`, `name`, `tools`, `model`,
     * `maxDepth`, `attached`, …). `parent` defaults to the calling agent, else `main`.
     */
    spawn: async ({ parent, ...rest }) => {
      const wire = { parent: parent ?? (caller?.startsWith("agent:") ? caller.slice(6) : "main") };
      for (const [k, v] of Object.entries(rest)) {
        if (v !== undefined) wire[k.replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`)] = v;
      }
      return (await peer.request(METHOD.agentsSpawn, wire)).id;
    },
    /**
     * Wait for one of its agents to end; answers its report. When the call is
     * cancelled the wait ends, and the report goes to whoever the agent works for.
     */
    join: async (id) => (await peer.request(METHOD.agentsJoin, { id }, signal)).report,
    /** Its agents: `{ id, parent, depth, status, availability }` each. */
    children: () => peer.request(METHOD.agentsChildren, {}),
    /** State, current call, last steps, turns, cost, outcome; `thread` adds its thread. */
    inspect: (id, { thread = false } = {}) => peer.request(METHOD.agentsInspect, { id, thread }),
    /** Steers a working agent, wakes an idle one. Answers where it landed. */
    message: (id, text) => peer.request(METHOD.agentsMessage, { id, text }),
    /** Stops it and everything under it; its producer is told who stopped it. */
    stop: (id) => peer.request(METHOD.agentsStop, { id }),
  };
}

/**
 * `events.subscribe(kinds, onEvent)` over this connection (decision 0014 §5):
 * `onEvent` gets each `{ t: "event", event }` of those kinds — `run`,
 * `agent`, `message`, `wait`, `lock`, `state`; none means all — or
 * `{ t: "lagged", missed }` when it fell behind. Resolves to `stop()`.
 * `subscribers` is the connection's map of subscription id → callback.
 */
export function eventsOver(peer, subscribers) {
  return {
    async subscribe(kinds, onEvent) {
      const { subscription } = await peer.request(METHOD.eventsSubscribe, { kinds: kinds ?? [] });
      subscribers.set(subscription, onEvent);
      let stopped = false;
      return async () => {
        if (stopped) return;
        stopped = true;
        subscribers.delete(subscription);
        await peer.request(METHOD.eventsUnsubscribe, { subscription });
      };
    },
  };
}

/**
 * The context API's `watch(ext, key, onChange)` over this connection
 * (decision 0016): `onChange` gets the value now, then every value the host
 * sends as `state/changed`. Resolves to `stop()`, which ends the watch.
 * `watchers` is the connection's map of watch id → callback.
 */
export function watchOver(peer, watchers) {
  return async (ext, key, onChange) => {
    const { watch, value } = await peer.request(METHOD.stateWatch, { ext, key });
    watchers.set(watch, onChange);
    onChange(value);
    let stopped = false;
    return async () => {
      if (stopped) return;
      stopped = true;
      watchers.delete(watch);
      await peer.request(METHOD.stateUnwatch, { watch });
    };
  };
}

/**
 * What one call sends up while it runs, in order (guest.rs's `Outbox`): each
 * request goes after the one before it has been answered. `flush()` resolves
 * once all of them have, so a call's result follows what it drew and wrote.
 */
export function callOutbox(peer, call) {
  let tail = Promise.resolve();
  return {
    send(method, params) {
      const sent = tail.then(() => peer.request(method, { ...params, call }));
      tail = sent.catch((e) =>
        process.stderr.write(`orrery-ext-sdk: \`${method}\` did not reach the host: ${e?.message ?? e}\n`),
      );
      return sent;
    },
    flush: () => tail,
  };
}

/** Describes a surface, and sends each one up as it is drawn. */
class Ui {
  #surfaces = [];
  #send;

  constructor(send, host) {
    this.#send = send;
    /** The host's own toast (decision 0083). */
    this.notify = host.notify;
    /** One segment of the host's status line. */
    this.status = host.status;
    /** Placements (decision 0088). */
    this.show = host.show;
    this.hide = host.hide;
    /** A2UI surfaces and their presses (decision 0122). */
    this.a2ui = host.a2ui;
    this.onAction = host.onAction;
  }

  /** Rows under headers. */
  table({ columns, rows }) {
    return this.#push({
      t: "table",
      columns,
      rows: rows.map((row) => row.map((cell) => ({ text: String(cell) }))),
    });
  }

  /** A run of text. */
  text(value) {
    return this.#push({ t: "text", value: String(value) });
  }

  /** Markdown. `complete` is false while it is still streaming. */
  markdown(value, complete = true) {
    return this.#push({ t: "markdown", value: String(value), complete });
  }

  /** The last surface described, which is what the outcome carries. */
  get last() {
    return this.#surfaces.at(-1) ?? null;
  }

  #push(kind) {
    const surface = { kind };
    this.#surfaces.push(surface);
    // A failed send is logged by the outbox; the surface still returns as the outcome.
    this.#send(surface).catch(() => {});
    return surface;
  }
}

/**
 * The context for one call.
 *
 * `signal` is an `AbortSignal` that fires on `$/cancel` — `turn.cancel` reaches
 * one call, not the connection.
 */
export function makeCtx(peer, { call, tool, budget, caller = null, at = null, signal, watch, events, settings, outbox, register, extCall }) {
  const guard = () => {
    if (signal.aborted) throw new DOMException("cancelled", "AbortError");
  };
  // Every broker and state request names its call, so the host answers with that call's broker.
  const req = (method, params) => peer.request(method, { ...params, call });
  const host = hostOver(peer, { call, at });

  return {
    call,
    tool,
    budget,
    // Where it runs (decision 0074): `{ session, branch, turn?, agent }`; null from an older host.
    at,
    // What `ext/load` said, live: a `config/changed` during a call shows here.
    // `ctx.config.get(key)` (decision 0075 §6) beside plain reads; `get` is not enumerable.
    get config() {
      const now = settings.config;
      return Object.defineProperty({ ...now }, "get", { value: (key) => now[key] });
    },
    get dataDir() {
      return settings.dataDir;
    },
    // Who called: `agent:<id>`, `person`, `client`, `ext:<id>` (decision 0020).
    caller,
    signal,
    ui: new Ui((surface) => outbox.send(METHOD.uiSurface, { surface }), host.ui),
    session: host.session,
    model: host.model,
    run: host.run,
    timer: host.timer,
    tools: host.tools,
    // The extension's own state (decision 0010).
    state: {
      get: (key) => req(METHOD.stateGet, { key }),
      set: (key, value) => outbox.send(METHOD.stateSet, { key, value }),
    },
    watch,
    events,
    agents: agentsOver(peer, caller, signal),
    // Decisions 0073, 0083: put a question to the person; answers their answer.
    person: host.person,
    // Another extension's tool, through the host (decision 0010 §4): `ctx.call("<ext>.<tool>", input)`.
    callTool: extCall,
    // Register more while loaded (decision 0010 §2); resolves to a disposer.
    register,
    fs: {
      /** What is under a directory. What this call may not read is not named. */
      async list(path, { recursive = false, limit = 20000 } = {}) {
        guard();
        return req(METHOD.list, { path, recursive, limit });
      },
      /** At most `limit` bytes. There is no "read the whole file". */
      async read(path, { limit = budget.output_bytes, offset = 0 } = {}) {
        guard();
        return req(METHOD.read, { path, offset, limit });
      },
      /** Replace a file's contents, all-or-nothing unless told otherwise. */
      async write(path, text, { atomic = true } = {}) {
        guard();
        await req(METHOD.write, { path, text, atomic });
      },
    },
    proc: {
      /** Run a program under the call's ceiling and containment. */
      async run(program, args = [], { cwd, timeoutMs, outputBytes, shellLine = false, own = false } = {}) {
        guard();
        return req(METHOD.spawn, {
          program,
          args,
          cwd: cwd ?? null,
          timeout_ms: timeoutMs ?? null,
          output_bytes: outputBytes ?? null,
          shell_line: shellLine,
          // Left out when false, so the message is the one an older host knows.
          ...(own ? { own: true } : {}),
        });
      },
    },
    net: {
      /** One HTTP request, policy-checked like everything else. */
      async fetch(url, { method = "GET", headers = [], body } = {}) {
        guard();
        return req(METHOD.fetch, { method, url, headers, body: body ?? null });
      },
      /** One HTTP request whose body streams; signed by the host with `cred`. */
      async fetchStream(request, { cred, signal: own } = {}) {
        guard();
        if (own?.aborted) throw new DOMException("cancelled", "AbortError");
        return fetchStreamOver(peer, req, request, cred, own ? [signal, own] : [signal]);
      },
    },
    creds: {
      /** A named credential. The value never reaches the transcript. */
      async get(name) {
        guard();
        const reply = await req(METHOD.credential, { name });
        return reply.value;
      },
    },
  };
}

/** The outcomes a tool may return, in the one shape every client renders. */
export const outcome = {
  ok: (value, surface) => ({ t: "ok", value: value ?? null, surface: surface ?? undefined }),
  failed: (code, message) => ({ t: "failed", code, message: String(message) }),
  denied: (rule, reason) => ({ t: "denied", rule, reason }),
  cancelled: (reason = "user") => ({ t: "cancelled", reason }),
  truncated: (surface, bytesEmitted, limit) => ({
    t: "truncated",
    surface,
    bytes_emitted: bytesEmitted,
    limit,
  }),
};
