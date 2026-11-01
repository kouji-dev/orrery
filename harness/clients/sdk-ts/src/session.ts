/**
 * `AguiSession`, the TypeScript half.
 *
 * The subscribe half is stock `@ag-ui/client`: `HttpAgent` runs the agent and
 * emits AG-UI events, exactly as it would against any AG-UI server. That *is*
 * the "existing AG-UI clients work unmodified" proof — if this file had to patch
 * the agent, the claim would be false.
 *
 * The control half is a small `fetch` client, because AG-UI's input path is a
 * run invocation and has no vocabulary for `session.attach(since)`,
 * `turn.cancel`, `intent` or `query`.
 */

import { HttpAgent } from "@ag-ui/client";

import { OUT_OF_ORDER } from "./anim.js";
import type { ContentPart } from "@getorrery/protocol";

import type { Frame } from "./events.js";
import { AGUI_PROTOCOL_VERSION, type Hello, type Request, type Transport, framesOf, parseAddress } from "./transport.js";
import { HttpSseTransport, sse } from "./transport-http.js";
import { WebSocketTransport, type WebSocketCtor } from "./transport-ws.js";

export type { Request } from "./transport.js";
export type { ContentPart } from "@getorrery/protocol";

/**
 * A file as an AG-UI content part (harness decision 0050): an `image` part
 * for `image/*`, a `document` otherwise, its bytes inline as base64 and its
 * name in `metadata.filename`.
 */
export function filePart(name: string, mimeType: string, base64: string): ContentPart {
  const source = { type: "data" as const, value: base64, mimeType };
  const metadata = { filename: name };
  return mimeType.startsWith("image/") ? { type: "image", source, metadata } : { type: "document", source, metadata };
}

/** The most one file may be, decoded (the kernel's `attach::MAX_FILE_BYTES`). */
export const MAX_FILE_BYTES = 5 * 1024 * 1024;
/** The most one message's files may be together, decoded. */
export const MAX_MESSAGE_BYTES = 10 * 1024 * 1024;

/** One of the four ways to reach a kernel. */
export type Endpoint =
  | { kind: "inproc" }
  | { kind: "pipe"; name: string }
  | { kind: "http"; url: string; token?: string }
  | { kind: "ws"; url: string; token?: string };

/**
 * Parse an endpoint string.
 *
 * The token rides the authority rather than a query parameter because a query
 * string ends up in logs, in shell history and in `ps` output, and a bearer
 * token is the whole of phase 1's auth story.
 */
export function parseEndpoint(raw: string): Endpoint {
  if (raw === "inproc:" || raw === "inproc") return { kind: "inproc" };
  if (raw.startsWith("pipe:")) {
    const name = raw.slice("pipe:".length);
    if (!name) throw new Error(`\`${raw}\` is not an endpoint`);
    return { kind: "pipe", name };
  }
  for (const scheme of ["http://", "https://", "ws://", "wss://"]) {
    if (!raw.startsWith(scheme)) continue;
    const rest = raw.slice(scheme.length);
    const at = rest.indexOf("@");
    const token = at > 0 ? rest.slice(0, at) : undefined;
    const host = (at >= 0 ? rest.slice(at + 1) : rest).replace(/\/+$/, "");
    if (!host) throw new Error(`\`${raw}\` is not an endpoint`);
    const kind = scheme.startsWith("ws") ? "ws" : "http";
    return token === undefined ? { kind, url: `${scheme}${host}` } : { kind, url: `${scheme}${host}`, token };
  }
  throw new Error(
    `\`${raw}\` is not an endpoint: expected \`inproc:\`, \`pipe:<name>\`, \`http://[token@]host:port\` or \`ws://[token@]host:port/path\``,
  );
}

function reqId(): string {
  return crypto.randomUUID();
}


/** The CUSTOM frame a watched key's change arrives as (decision 0016). */
export const STATE_CHANGED = "orrery.state.changed";

/**
 * The CUSTOM frame a node closes its clients with when their session moved
 * to another machine (platform decision 0014 §8). Re-attach to `session` on
 * `machine`; the epoch is the new one (decision 0013 §6).
 */
export const MOVED = "orrery.moved";

/** What an `orrery.moved` frame says. */
export interface Moved {
  session: string;
  /** The machine it moved to: its id on the account. */
  machine: string;
  /** Its name, for a line. */
  machine_name?: string;
  epoch?: number;
  /** The client that asked. */
  by?: string;
  /** Unix seconds. */
  at?: number;
}

/** The move a frame announces, or `null` when it is not `orrery.moved`. */
export function movedOf(frame: Frame): Moved | null {
  const f = frame as { type?: string; name?: string; value?: Partial<Moved> };
  if (f.type !== "CUSTOM" || f.name !== MOVED || typeof f.value?.machine !== "string" || typeof f.value?.session !== "string") return null;
  return f.value as Moved;
}

/** `session.handoff`'s options: the untracked files, and a running turn. */
export interface HandoffOptions {
  untracked?: "include" | "skip";
  turn?: "wait" | "cancel";
}

/** Options for [`AguiSession.connect`] beyond the endpoint. */
export interface SessionConnectOptions {
  /** The `WebSocket` implementation for a `ws://` endpoint (the global one when absent). */
  WebSocket?: WebSocketCtor;
  /** Bearer token for a `ws://` endpoint with none in its authority (sent in the Hello). */
  token?: string;
}

/**
 * A connected session, over any [`Transport`].
 *
 * `AguiSession.connect("http://…")` is the HTTP + SSE transport it always was;
 * `ws://…` is the WebSocket transport; [`AguiSession.over`] takes any other.
 * Drawing code holds an `AguiSession` and never learns which.
 */
export class AguiSession {
  private agent: HttpAgent | null = null;
  private lastSeq: number | null = null;
  private declared: { client: string; draws: string[] } | null = null;
  private machine: string | null = null;
  private ownConn = 0;
  /** Watch id → callback, for `orrery.state.changed` frames (decision 0016). */
  private readonly watchers = new Map<number, (value: unknown) => void>();

  private constructor(
    readonly transport: Transport,
    private session: string | null,
  ) {}

  /** Connect to an endpoint: `http(s)://` or `ws(s)://`. */
  static connect(endpoint: Endpoint | string, options: SessionConnectOptions = {}): AguiSession {
    const parsed = typeof endpoint === "string" ? parseEndpoint(endpoint) : endpoint;
    if (parsed.kind === "http") {
      return new AguiSession(new HttpSseTransport({ url: parsed.url, ...(parsed.token ? { token: parsed.token } : {}) }), null);
    }
    if (parsed.kind === "ws") {
      return new AguiSession(
        new WebSocketTransport({
          url: parsed.url,
          ...(parsed.token || options.token ? { token: (parsed.token ?? options.token) as string } : {}),
          ...(options.WebSocket ? { WebSocket: options.WebSocket } : {}),
        }),
        null,
      );
    }
    throw new Error(
      `${parsed.kind} is not reachable from this entry; use the HTTP or WebSocket listener (or \`@getorrery/client/node\` for the client channel)`,
    );
  }

  /** A session over a transport this SDK did not build. */
  static over(transport: Transport): AguiSession {
    return new AguiSession(transport, null);
  }

  /** The stock `@ag-ui/client` agent, unmodified, for anyone who wants it. HTTP only. */
  httpAgent(): HttpAgent {
    const t = this.http("httpAgent()");
    const auth = t.headers()["Authorization"];
    this.agent ??= new HttpAgent({ url: `${t.url}/run`, headers: auth ? { Authorization: auth } : {} });
    return this.agent;
  }

  /**
   * This client's connection (harness decision 0058), from the last `events()`
   * ack: a surface whose `requester.conn` is another is somebody else's
   * question ([`choosingLine`]). `0` until then, and for a server too old to say.
   */
  get conn(): number {
    return this.ownConn;
  }

  /** The last `seq` this session has seen. */
  seq(): number | null {
    return this.lastSeq;
  }

  /** The session attached to, as `[machine/]session`. */
  address(): string | null {
    if (!this.session) return null;
    return this.machine ? `${this.machine}/${this.session}` : this.session;
  }

  /**
   * Say what this client is and what it draws, so the host knows whether it
   * can answer consent (decision 0041 §2). An HTTP client has no manifest;
   * this is its `client/attach`, sent with `events()`. Without it the host
   * counts the client as unable to answer.
   */
  declare(client: string, draws: readonly string[]): void {
    this.declared = { client, draws: [...draws] };
  }

  /**
   * Attach to a session, `[machine/]session`, optionally replaying from where
   * this client left off.
   *
   * Over HTTP this is the `session.attach` request it always was. Over a
   * transport whose `Hello` names the session (the WebSocket), the address is
   * remembered and travels in the next `events()`'s `Hello`, as on the pipe.
   */
  async attach(address: string, since?: number): Promise<void> {
    const a = parseAddress(address);
    this.session = a.session;
    this.machine = a.machine;
    if (this.transport.kind !== "http") return;
    await this.control({
      t: "session.attach",
      id: reqId(),
      session: a.session,
      ...(since === undefined ? {} : { since }),
    });
  }

  /**
   * Submit a turn. Resolves with the turn's id from the server's answer
   * (the HTTP body, or the WebSocket `reply` value), and `null` when the
   * answer carries none.
   *
   * `parts` are files, as AG-UI 1.0 content parts (harness decision 0050):
   * the kernel puts each into the turn's context, or the turn says why not.
   * [`filePart`] makes one from a file's bytes.
   */
  async submit(text: string, parts: readonly ContentPart[] = []): Promise<string | null> {
    const answer = await this.control({
      t: "turn.submit",
      id: reqId(),
      session: this.requireSession(),
      input: parts.length > 0 ? { text, parts: [...parts] } : { text },
    });
    if (answer === null || answer === undefined) return null;
    const turn = (answer as { turn?: string }).turn;
    if (!turn) throw new Error(`no turn id in ${JSON.stringify(answer)}`);
    return turn;
  }

  /** Cancel a turn in flight. */
  async cancel(turn: string): Promise<void> {
    await this.control({
      t: "turn.cancel",
      id: reqId(),
      session: this.requireSession(),
      turn,
    });
  }

  /** Answer a consent prompt. */
  async answer(prompt: string, answer: string): Promise<void> {
    await this.control({ t: "consent.answer", id: reqId(), prompt, answer });
  }

  /**
   * Send what a surface produced.
   *
   * The whole of a client's write path. A client edit arrives here, as an intent
   * the kernel validates, never as a state mutation.
   */
  async intent(surface: string, value: unknown): Promise<void> {
    await this.control({
      t: "intent",
      id: reqId(),
      session: this.requireSession(),
      surface,
      value,
    });
  }

  /**
   * An action on a node of the UI document: a list item chosen, a button
   * pressed (decision 0002).
   */
  async uiIntent(node: string, action: string, value: unknown): Promise<void> {
    await this.control({
      t: "ui.intent",
      id: reqId(),
      session: this.requireSession(),
      node,
      action,
      value: value ?? null,
    });
  }

  /**
   * The context API's `watch(ext, key, onChange)` (decision 0016), the same
   * call an extension makes in any runtime: `onChange` gets the key's value
   * now, then every change, picked out of the `events()` stream. Resolves to
   * `stop()`. Rejects, naming the key, when it does not exist or is private.
   * Works over HTTP and WebSocket: both answer requests, and changes arrive
   * as `orrery.state.changed` frames.
   */
  async watch(ext: string, key: string, onChange: (value: unknown) => void): Promise<() => Promise<void>> {
    const answer = (await this.control({
      t: "state.watch",
      id: reqId(),
      session: this.requireSession(),
      ext,
      key,
    })) as { watch: number; value: unknown } | null;
    if (answer === null) {
      throw new Error(`the ${this.transport.kind} server returned no answer to state.watch`);
    }
    this.watchers.set(answer.watch, onChange);
    onChange(answer.value);
    let stopped = false;
    return async () => {
      if (stopped) return;
      stopped = true;
      this.watchers.delete(answer.watch);
      await this.control({ t: "state.unwatch", id: reqId(), session: this.requireSession(), watch: answer.watch });
    };
  }

  /** Hand a frame's `orrery.state.changed` to the watch it names. */
  private dispatch(frame: Frame): void {
    const f = frame as { type?: string; name?: string; value?: { watch?: number; value?: unknown } };
    if (f.type !== "CUSTOM" || f.name !== STATE_CHANGED || typeof f.value?.watch !== "number") return;
    this.watchers.get(f.value.watch)?.(f.value.value);
  }

  /**
   * Move this session to another machine of the account (platform decision
   * 0014): `to` is its name or id. The move runs as the session's `/handoff`
   * flow, so its steps arrive as frames; the node then sends `orrery.moved`
   * ([`movedOf`]). Needs the `handoff` client grant.
   */
  async handoff(to: string, options: HandoffOptions = {}): Promise<unknown> {
    return this.control({
      t: "session.handoff",
      id: reqId(),
      session: this.requireSession(),
      to,
      ...(options.untracked ? { untracked: options.untracked } : {}),
      ...(options.turn ? { turn: options.turn } : {}),
    });
  }

  /** Run a command the host owns: `/model`, `/providers`, `/help`. */
  async command(name: string, args?: unknown): Promise<void> {
    await this.control({
      t: "command",
      id: reqId(),
      session: this.requireSession(),
      name,
      ...(args === undefined ? {} : { args }),
    });
  }

  /**
   * Every frame of the session, from now (or from `since`) on: the transport's
   * `Hello`, then its frames.
   *
   * The passive half: a client that subscribes here sees every run — its own
   * and anybody else's — and the screen the host declares, which the kernel
   * re-sends on every subscription. `run` only ever sees the run it started.
   */
  async *events(since?: number): AsyncGenerator<Frame> {
    const hello: Hello = { format: "json", protocol: AGUI_PROTOCOL_VERSION };
    if (since !== undefined) hello.since = since;
    // Over HTTP the session travels in `session.attach`, as it always has.
    if (this.transport.kind !== "http") {
      if (this.session) hello.session = this.session;
      if (this.machine) hello.machine = this.machine;
    }
    if (this.declared) {
      hello.client = this.declared.client;
      hello.draws = this.declared.draws;
    }
    this.ownConn = (await this.transport.connect(hello)).conn ?? 0;
    for await (const frame of framesOf(this.transport)) {
      this.seen(frame);
      yield frame;
    }
  }

  /** `events()` from where this session left off: what a renderer's `frames()` wants. */
  frames(): AsyncIterable<Frame> {
    return this.events(this.lastSeq ?? undefined);
  }

  /**
   * Start a run and yield its frames. HTTP only.
   *
   * `POST /run` with a `RunAgentInput`, parsed as SSE. `@ag-ui/client` would
   * give the same events with its own subscriber API; this form exists because
   * ours carry a `seq` the stock agent drops, and `seq` is the whole of the
   * resumption story.
   */
  async *run(text: string): AsyncGenerator<Frame> {
    const t = this.http("run()");
    const response = await fetch(`${t.url}/run`, {
      method: "POST",
      headers: t.headers(),
      body: JSON.stringify({
        threadId: this.requireSession(),
        messages: [{ role: "user", content: text }],
      }),
    });
    if (!response.ok || !response.body) {
      throw new Error(`POST /run: ${response.status}`);
    }
    for await (const frame of sse(response.body)) {
      this.seen(frame);
      yield frame;
    }
  }

  /** Stop the stream. */
  async close(): Promise<void> {
    await this.transport.close();
  }

  private seen(frame: Frame): void {
    if (frame.seq !== OUT_OF_ORDER) this.lastSeq = frame.seq;
    this.dispatch(frame);
  }

  private http(what: string): HttpSseTransport {
    if (this.transport instanceof HttpSseTransport) return this.transport;
    throw new Error(`${what} is HTTP-only; over ${this.transport.kind}, use submit() and events()`);
  }

  private requireSession(): string {
    if (!this.session) throw new Error("not attached to a session");
    return this.session;
  }

  private async control(request: Request): Promise<unknown> {
    return this.transport.send(request);
  }
}
