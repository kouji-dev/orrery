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
  list: "broker/list",
  read: "broker/read",
  write: "broker/write",
  spawn: "broker/spawn",
  fetch: "broker/fetch",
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
};

/**
 * `ctx.agents` (decision 0032 §2): the agents this extension spawned — list
 * them, look at one, message one, stop one. Core checks each call: an
 * extension reaches only its own agents, and a refusal names the ones it has.
 */
export function agentsOver(peer) {
  return {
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

/** Describes a surface; never draws one. */
class Ui {
  #surfaces = [];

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
    return surface;
  }
}

/**
 * The context for one call.
 *
 * `signal` is an `AbortSignal` that fires on `$/cancel` — `turn.cancel` reaches
 * one call, not the connection.
 */
export function makeCtx(peer, { call, tool, budget, caller = null, signal, watch, events }) {
  const guard = () => {
    if (signal.aborted) throw new DOMException("cancelled", "AbortError");
  };

  return {
    call,
    tool,
    budget,
    // Who called: `agent:<id>`, `person`, `client`, `ext:<id>` (decision 0020).
    caller,
    signal,
    ui: new Ui(),
    // The extension's own state (decision 0010).
    state: {
      get: (key) => peer.request(METHOD.stateGet, { key }),
      set: (key, value) => peer.request(METHOD.stateSet, { key, value }),
    },
    watch,
    events,
    agents: agentsOver(peer),
    fs: {
      /** What is under a directory. What this call may not read is not named. */
      async list(path, { recursive = false, limit = 20000 } = {}) {
        guard();
        return peer.request(METHOD.list, { path, recursive, limit });
      },
      /** At most `limit` bytes. There is no "read the whole file". */
      async read(path, { limit = budget.output_bytes, offset = 0 } = {}) {
        guard();
        return peer.request(METHOD.read, { path, offset, limit });
      },
      /** Replace a file's contents, all-or-nothing unless told otherwise. */
      async write(path, text, { atomic = true } = {}) {
        guard();
        await peer.request(METHOD.write, { path, text, atomic });
      },
    },
    proc: {
      /** Run a program under the call's ceiling and containment. */
      async run(program, args = [], { cwd, timeoutMs } = {}) {
        guard();
        return peer.request(METHOD.spawn, {
          program,
          args,
          cwd: cwd ?? null,
          timeout_ms: timeoutMs ?? null,
        });
      },
    },
    net: {
      /** One HTTP request, policy-checked like everything else. */
      async fetch(url, { method = "GET", headers = [], body } = {}) {
        guard();
        return peer.request(METHOD.fetch, { method, url, headers, body: body ?? null });
      },
    },
    creds: {
      /** A named credential. The value never reaches the transcript. */
      async get(name) {
        guard();
        const reply = await peer.request(METHOD.credential, { name });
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
