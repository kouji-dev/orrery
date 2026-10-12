import type { Frame } from "@orrery/client";

import type { HarnessBackend, NodeEndpoint, NodeSessionRow, StreamMsg } from "./harness-backend";

/**
 * A local node, played from a script: no `orrery`, no network, no model. The
 * ADE's specs drive it, and a dev build picks it up from
 * `window.__ORRERY_HARNESS_FIXTURE__` (what the e2e sets before boot).
 *
 * A `turn.submit` plays `script` (the frames of a conformance scenario, say)
 * up to its first consent request, then waits; `consent.answer` settles the
 * prompt with the answer given, as the node would, and plays the rest.
 */
export interface HarnessFixture {
  /** The node's sessions at start. */
  sessions?: NodeSessionRow[];
  /** The turn every submit plays. */
  script?: Frame[];
  /** Make `ensureNode` fail with this, as `orrery node up` would. */
  startFails?: string;
}

interface Listener {
  session: string;
  onMsg: (m: StreamMsg) => void;
}

const CONSENT_REQUEST = "orrery.consent.request";
const CONSENT_RESOLVED = "orrery.consent.resolved";

export class FixtureHarnessBackend implements HarnessBackend {
  /** Every control request, in order. */
  readonly sent: Record<string, unknown>[] = [];
  readonly endpoint: NodeEndpoint = {
    http: "http://127.0.0.1:7420",
    token: null,
    fingerprint: "f1x7ure0",
    pid: 4242,
    version: "0.0.0-fixture",
    workspace: "/fixture",
    started: true,
  };
  ensured = 0;

  private readonly rows: NodeSessionRow[];
  private readonly history = new Map<string, Frame[]>();
  private readonly seqs = new Map<string, number>();
  private readonly listeners = new Map<number, Listener>();
  private readonly held = new Map<string, Frame[]>();
  private nextStream = 1;
  private turns = 0;
  private made = 0;

  constructor(private readonly fixture: HarnessFixture = {}) {
    this.rows = [...(fixture.sessions ?? [])];
  }

  async ensureNode(): Promise<NodeEndpoint> {
    this.ensured += 1;
    if (this.fixture.startFails) throw new Error(this.fixture.startFails);
    return this.endpoint;
  }

  async nodeStatus(): Promise<NodeEndpoint | null> {
    return this.ensured > 0 && !this.fixture.startFails ? this.endpoint : null;
  }

  async control(_base: string, _token: string | null, body: unknown): Promise<unknown> {
    const req = body as Record<string, unknown>;
    this.sent.push(req);
    switch (req["t"]) {
      case "sessions.list":
        return { sessions: this.rows.map((r) => ({ ...r, clients: this.clients(r.id) })) };
      case "turn.submit": {
        const session = String(req["session"] ?? this.rows[0]?.id ?? "");
        this.turns += 1;
        this.play(session, this.fixture.script ?? []);
        return { turn: `turn-${this.turns}` };
      }
      case "consent.answer": {
        const prompt = String(req["prompt"]);
        for (const [session, rest] of this.held) {
          if (!this.hasPrompt(session, prompt)) continue;
          this.held.delete(session);
          this.emit(session, { type: "CUSTOM", name: CONSENT_RESOLVED, value: { prompt_id: prompt, answer: req["answer"], by: "user" } } as unknown as Frame);
          this.play(session, rest.filter((f) => !(f.type === "CUSTOM" && (f as { name?: string }).name === CONSENT_RESOLVED)));
        }
        return null;
      }
      default:
        return null;
    }
  }

  async events(_base: string, _token: string | null, query: string, onMsg: (m: StreamMsg) => void): Promise<number> {
    const q = new URLSearchParams(query);
    const wanted = q.get("session");
    const session = wanted ?? this.rows[0]?.id;
    if (!session || !this.rows.some((r) => r.id === session)) {
      throw new Error(`GET /events: 404 this node has no session \`${wanted}\`; \`sessions.list\` names them, and \`new\` starts one`);
    }
    const id = this.nextStream++;
    this.listeners.set(id, { session, onMsg });
    const since = Number(q.get("since") ?? "0");
    for (const f of this.history.get(session) ?? []) if (f.seq > since) onMsg({ t: "frame", data: JSON.stringify(f) });
    return id;
  }

  async closeEvents(id: number): Promise<void> {
    this.listeners.delete(id);
  }

  async newSession(): Promise<string> {
    this.made += 1;
    const id = `fixture-${this.made}`;
    this.rows.push({ id, label: "new", clients: 0, started_ms: Date.now() });
    return id;
  }

  /** Hand the session frames, as if another client's turn ran on it. */
  push(session: string, frames: readonly Frame[]): void {
    for (const f of frames) this.emit(session, f);
  }

  /** How many clients are attached to a session. */
  clients(session: string): number {
    return [...this.listeners.values()].filter((l) => l.session === session).length;
  }

  private play(session: string, frames: readonly Frame[]): void {
    for (let i = 0; i < frames.length; i += 1) {
      const f = frames[i]!;
      this.emit(session, f);
      if (f.type === "CUSTOM" && (f as { name?: string }).name === CONSENT_REQUEST) {
        this.held.set(session, frames.slice(i + 1));
        return;
      }
    }
  }

  private hasPrompt(session: string, prompt: string): boolean {
    return (this.history.get(session) ?? []).some(
      (f) => f.type === "CUSTOM" && (f as { name?: string }).name === CONSENT_REQUEST && JSON.stringify((f as { value?: unknown }).value).includes(`"id":${JSON.stringify(prompt)}`),
    );
  }

  private emit(session: string, frame: Omit<Frame, "seq"> | Frame): void {
    const seq = (this.seqs.get(session) ?? 0) + 1;
    this.seqs.set(session, seq);
    const f = { ...frame, seq } as Frame;
    const list = this.history.get(session) ?? [];
    list.push(f);
    this.history.set(session, list);
    for (const l of this.listeners.values()) if (l.session === session) l.onMsg({ t: "frame", data: JSON.stringify(f) });
  }
}
