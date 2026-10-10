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
import type { Frame } from "./events.js";

/** One of the three ways to reach a kernel. */
export type Endpoint =
  | { kind: "inproc" }
  | { kind: "pipe"; name: string }
  | { kind: "http"; url: string; token?: string };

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
  for (const scheme of ["http://", "https://"]) {
    if (!raw.startsWith(scheme)) continue;
    const rest = raw.slice(scheme.length);
    const at = rest.indexOf("@");
    const token = at > 0 ? rest.slice(0, at) : undefined;
    const host = (at >= 0 ? rest.slice(at + 1) : rest).replace(/\/+$/, "");
    if (!host) throw new Error(`\`${raw}\` is not an endpoint`);
    return { kind: "http", url: `${scheme}${host}`, token };
  }
  throw new Error(
    `\`${raw}\` is not an endpoint: expected \`inproc:\`, \`pipe:<name>\` or \`http://[token@]host:port\``,
  );
}

/** A control request, as `orrery-proto` spells it. */
export type Request = Record<string, unknown> & { t: string; id: string };

function reqId(): string {
  return crypto.randomUUID();
}

/** A connected session over HTTP + SSE. */
/** The CUSTOM frame a watched key's change arrives as (decision 0016). */
export const STATE_CHANGED = "orrery.state.changed";

export class AguiSession {
  private readonly agent: HttpAgent;
  private lastSeq: number | null = null;
  private declared: { client: string; draws: string[] } | null = null;
  /** Watch id → callback, for `orrery.state.changed` frames (decision 0016). */
  private readonly watchers = new Map<number, (value: unknown) => void>();

  private constructor(
    private readonly url: string,
    private readonly token: string | undefined,
    private session: string | null,
  ) {
    this.agent = new HttpAgent({
      url: `${url}/run`,
      headers: token ? { Authorization: `Bearer ${token}` } : {},
    });
  }

  /** Connect to an endpoint. Only `http://` is reachable from TypeScript. */
  static connect(endpoint: Endpoint | string): AguiSession {
    const parsed = typeof endpoint === "string" ? parseEndpoint(endpoint) : endpoint;
    if (parsed.kind !== "http") {
      throw new Error(
        `${parsed.kind} is not reachable from TypeScript; use the HTTP listener`,
      );
    }
    return new AguiSession(parsed.url, parsed.token, null);
  }

  /** The stock `@ag-ui/client` agent, unmodified, for anyone who wants it. */
  httpAgent(): HttpAgent {
    return this.agent;
  }

  /** The last `seq` this session has seen. */
  seq(): number | null {
    return this.lastSeq;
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

  /** Attach to a session, optionally replaying from where this client left off. */
  async attach(session: string, since?: number): Promise<void> {
    this.session = session;
    await this.control({
      t: "session.attach",
      id: reqId(),
      session,
      ...(since === undefined ? {} : { since }),
    });
  }

  /** Submit a turn. */
  async submit(text: string): Promise<string> {
    const answer = await this.control({
      t: "turn.submit",
      id: reqId(),
      session: this.requireSession(),
      input: { text },
    });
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
   */
  async watch(ext: string, key: string, onChange: (value: unknown) => void): Promise<() => Promise<void>> {
    const answer = (await this.control({
      t: "state.watch",
      id: reqId(),
      session: this.requireSession(),
      ext,
      key,
    })) as { watch: number; value: unknown };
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
   * Every frame of the session, from now (or from `since`) on: `GET /events`,
   * parsed as SSE.
   *
   * The passive half: a client that subscribes here sees every run — its own
   * and anybody else's — and the screen the host declares, which the kernel
   * re-sends on every subscription. `run` only ever sees the run it started.
   */
  async *events(since?: number): AsyncGenerator<Frame> {
    const params = new URLSearchParams();
    if (since !== undefined) params.set("since", String(since));
    if (this.declared) {
      params.set("client", this.declared.client);
      params.set("draws", this.declared.draws.join(","));
    }
    const query = params.size > 0 ? `?${params.toString()}` : "";
    const response = await fetch(`${this.url}/events${query}`, {
      headers: this.headers(),
    });
    if (!response.ok || !response.body) {
      // A refusal says why in its body (a required element missing).
      const why = response.ok ? "" : await response.text().catch(() => "");
      throw new Error(`GET /events: ${response.status}${why ? ` ${why}` : ""}`);
    }
    yield* this.sse(response.body);
  }

  /**
   * Start a run and yield its frames.
   *
   * `POST /run` with a `RunAgentInput`, parsed as SSE. `@ag-ui/client` would
   * give the same events with its own subscriber API; this form exists because
   * ours carry a `seq` the stock agent drops, and `seq` is the whole of the
   * resumption story.
   */
  async *run(text: string): AsyncGenerator<Frame> {
    const response = await fetch(`${this.url}/run`, {
      method: "POST",
      headers: this.headers(),
      body: JSON.stringify({
        threadId: this.requireSession(),
        messages: [{ role: "user", content: text }],
      }),
    });
    if (!response.ok || !response.body) {
      throw new Error(`POST /run: ${response.status}`);
    }
    yield* this.sse(response.body);
  }

  /** An SSE body, as frames. */
  private async *sse(body: ReadableStream<Uint8Array>): AsyncGenerator<Frame> {
    const reader = body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";
    for (;;) {
      const { done, value } = await reader.read();
      if (done) return;
      buffer += decoder.decode(value, { stream: true });
      let at = buffer.indexOf("\n\n");
      while (at >= 0) {
        const block = buffer.slice(0, at);
        buffer = buffer.slice(at + 2);
        for (const line of block.split("\n")) {
          if (!line.startsWith("data: ")) continue;
          const frame = JSON.parse(line.slice("data: ".length)) as Frame;
          if (frame.seq !== OUT_OF_ORDER) this.lastSeq = frame.seq;
          this.dispatch(frame);
          yield frame;
        }
        at = buffer.indexOf("\n\n");
      }
    }
  }

  private headers(): Record<string, string> {
    return {
      "content-type": "application/json",
      ...(this.token ? { Authorization: `Bearer ${this.token}` } : {}),
    };
  }

  private requireSession(): string {
    if (!this.session) throw new Error("not attached to a session");
    return this.session;
  }

  private async control(request: Request): Promise<unknown> {
    const response = await fetch(`${this.url}/control`, {
      method: "POST",
      headers: this.headers(),
      body: JSON.stringify(request),
    });
    // The host's refusal says what was wrong ("no state `theme.history`
    // visible here"): keep it, rather than a bare status.
    if (!response.ok) throw new Error(`POST /control: ${response.status} ${await response.text().catch(() => "")}`.trim());
    return response.json();
  }
}
