import type { KeptPage } from "@orrery/client";
import type { Frame, WebSocketCtor, WebSocketLike } from "@orrery/client";

import type {
  CloudAccount,
  CloudContinue,
  CloudEventMsg,
  CloudHandoff,
  CloudMachine,
  CloudSession,
  CloudStatus,
  EventsOpened,
  HarnessBackend,
  LoginPoll,
  LoginStart,
  NewSession,
  NewSessionAsk,
  NodeEndpoint,
  NodeSessionRow,
  ProviderAsk,
  ProviderKind,
  ProviderSaved,
  ProvidersState,
  RelayTicket,
  StreamMsg,
} from "./harness-backend";

/**
 * A local node, Orrery Cloud and a relay, played from a script: no `orrery`,
 * no network, no model. The ADE's specs drive it, and a dev build picks it up
 * from `window.__ORRERY_HARNESS_FIXTURE__` (what the e2e sets before boot).
 *
 * A `turn.submit` plays `script` (the frames of a conformance scenario, say)
 * up to its first consent request, then waits; `consent.answer` settles the
 * prompt with the answer given, as the node would, and plays the rest. The
 * first answer wins: a second answer to a settled prompt is refused, as the
 * host's consent board does (harness decision 0041).
 */
export interface HarnessFixture {
  /** The node's sessions at start. */
  sessions?: NodeSessionRow[];
  /** The turn every submit plays. */
  script?: Frame[];
  /** Make `ensureNode` fail with this, as `orrery node up` would. */
  startFails?: string;
  /** Whether a node is already running at boot (the deck lists its sessions without starting one). */
  running?: boolean;
  /** Frames a session holds at boot (a prompt already waiting, say), by session id. */
  history?: Record<string, Frame[]>;
  /** Local workspaces' files as `harness_file_diff` reads them: `"<workspace>|<path>"` → old and new text. */
  files?: Record<string, { old: string; new: string }>;
  /** A node without `sessions.new` (the list-diff fallback). */
  noSessionsNew?: boolean;
  /** Orrery Cloud and the relay. */
  cloud?: CloudFixture;
  /** The OS user (`os_user_name`); default `fixture-user`, null for unknown. */
  osUser?: string | null;
  /** This machine's harness providers (`orrery providers`); the default list when absent. */
  providers?: ProvidersFixture;
  /** No harness `orrery` on this machine: the node and the provider calls fail with `harness_missing: …`. */
  noHarness?: boolean;
}

export interface ProvidersFixture {
  /** The kinds the harness build has (default: anthropic, openai, gemini, ollama, openai-compat). */
  kinds?: ProviderKind[];
  /** `[providers] default` at boot. */
  default?: string | null;
  /** `providers add` (checked) fails with this, saving nothing: a refused key, say. */
  refuse?: string;
}

function kind(id: string, label: string, reads: string[], key = "none"): ProviderKind {
  return { id, kind: id, label, key, setUp: false, inUse: false, reads };
}

/** What `orrery --json providers` lists on a build with the usual providers. */
export const FIXTURE_PROVIDER_KINDS: ProviderKind[] = [
  kind("anthropic", "Anthropic", ["ANTHROPIC_API_KEY"]),
  kind("gemini", "Google Gemini", ["GEMINI_API_KEY"]),
  kind("ollama", "Ollama, on its own machine", [], "none needed"),
  kind("openai", "OpenAI", ["OPENAI_API_KEY"]),
  kind("openai-compat", "Any OpenAI-compatible endpoint", [], "none needed"),
];

const NO_HARNESS = "harness_missing: no harness `orrery` found: install the Orrery Harness CLI, or set ORRERY_HARNESS_BIN to its path";

export interface CloudFixture {
  /** Signed in at boot. */
  signedIn?: boolean;
  relayUrl?: string;
  /** How many polls answer `pending` before the code is approved (default 1). */
  approveAfter?: number;
  /** Seconds between polls (default 1; 0 in the specs). */
  interval?: number;
  /** Every call answers `unauthorized` (a revoked token). */
  unauthorized?: boolean;
  /** Every call answers `unreachable`. */
  offline?: boolean;
  machines?: CloudMachine[];
  /** The signed-in account (`GET /me`). */
  account?: CloudAccount;
  /** The ADE's node home is joined to this Cloud at boot. */
  joined?: boolean;
  /** A dev build: the join happens without the prompt. */
  devBuild?: boolean;
  /** Cloud's event stream (`GET /events`) is there; without it the ADE polls, as with an older cloud. */
  events?: boolean;
  /** `cloud_join_this_computer` fails with this. */
  joinFails?: string;
  /** What `POST /sessions/:id/continue` answers, by session id (default `attach` on its machine). */
  continue?: Record<string, CloudContinue>;
  /** Each machine's node: its sessions, and the turn a submit plays. */
  nodes?: Record<string, { sessions?: NodeSessionRow[]; script?: Frame[]; history?: Record<string, Frame[]>; noSessionsNew?: boolean }>;
}

/** What a scripted `workspace.commit` answers. */
export const FIXTURE_COMMIT_SHA = "abc1234def5678";

const CONSENT_REQUEST = "orrery.consent.request";
const CONSENT_RESOLVED = "orrery.consent.resolved";

type Listener = (frame: Frame) => void;

/** One scripted node: sessions, their frames, consent held until answered. */
export class FixtureNode {
  readonly rows: NodeSessionRow[];
  /** Every control request, in order. */
  readonly sent: Record<string, unknown>[] = [];
  private readonly history = new Map<string, Frame[]>();
  private readonly seqs = new Map<string, number>();
  private readonly listeners = new Map<number, { session: string; on: Listener }>();
  private readonly held = new Map<string, Frame[]>();
  private nextListener = 1;
  private turns = 0;
  private made = 0;

  constructor(
    sessions: NodeSessionRow[] = [],
    private readonly script: Frame[] = [],
    history: Record<string, Frame[]> = {},
    private readonly machine: string | null = null,
    private readonly noSessionsNew = false,
  ) {
    this.rows = [...sessions];
    for (const [session, frames] of Object.entries(history)) {
      for (const f of frames) this.emit(session, f);
      // a prompt left open at boot keeps the rest of the script waiting for its answer
      const open = this.openPrompts(session);
      if (open.length) this.held.set(session, []);
    }
  }

  control(req: Record<string, unknown>): unknown {
    this.sent.push(req);
    switch (req["t"]) {
      case "sessions.list":
        return { sessions: this.rows.map((r) => ({ ...r, clients: this.clients(r.id) })) };
      case "sessions.new": {
        if (this.noSessionsNew) throw new Error("unknown request `sessions.new`");
        const made = this.newSession({
          repo: (req["repo"] as string) ?? null,
          branch: (req["branch"] as string) ?? null,
          prompt: (req["prompt"] as string) ?? null,
        });
        return made;
      }
      case "turn.submit": {
        const session = String(req["session"] ?? this.rows[0]?.id ?? "");
        this.turns += 1;
        this.play(session, this.script);
        return { turn: `turn-${this.turns}` };
      }
      case "consent.answer": {
        const prompt = String(req["prompt"]);
        for (const session of this.history.keys()) {
          if (!this.openPrompts(session).includes(prompt)) continue;
          const rest = this.held.get(session) ?? [];
          this.held.delete(session);
          this.emit(session, { type: "CUSTOM", name: CONSENT_RESOLVED, value: { prompt_id: prompt, answer: req["answer"], by: "user" } } as unknown as Frame);
          this.play(session, rest.filter((f) => !(f.type === "CUSTOM" && (f as { name?: string }).name === CONSENT_RESOLVED)));
          return null;
        }
        throw new Error(`prompt \`${prompt}\` is already answered (the first answer wins)`);
      }
      case "workspace.commit": {
        // The person's own commit on the session's workspace (decision 0051): answers a sha.
        if (!String(req["message"] ?? "").trim()) throw new Error("bad_request: a commit needs a message");
        return { sha: FIXTURE_COMMIT_SHA };
      }
      default:
        return null;
    }
  }

  /** Attach: replay from `since`, then live frames. */
  attach(session: string, since: number, on: Listener): number {
    const id = this.nextListener++;
    this.listeners.set(id, { session, on });
    for (const f of this.history.get(session) ?? []) if (f.seq > since) on(f);
    return id;
  }

  detach(id: number): void {
    this.listeners.delete(id);
  }

  has(session: string): boolean {
    return this.rows.some((r) => r.id === session);
  }

  newSession(ask: NewSessionAsk = {}): NewSession {
    this.made += 1;
    const id = `${this.machine ? `${this.machine}-` : "fixture-"}${this.made}`;
    this.rows.push({ id, label: ask.repo ?? "new", clients: 0, started_ms: Date.now() });
    // `sessions.new` with a prompt starts the first turn, as the node does.
    if (ask.prompt) {
      this.turns += 1;
      this.play(id, this.script);
    }
    return { id, machine: this.machine, repo: ask.repo ?? null, branch: ask.branch ?? (ask.repo ? "main" : null), prompted: !!ask.prompt };
  }

  /** Hand the session frames, as if another client's turn ran on it. */
  push(session: string, frames: readonly Frame[]): void {
    for (const f of frames) this.emit(session, f);
  }

  /** Settle a prompt as another client would (first answer wins). */
  answerElsewhere(prompt: string, answer = "allow-once"): void {
    this.control({ t: "consent.answer", id: "elsewhere", prompt, answer });
  }

  clients(session: string): number {
    return [...this.listeners.values()].filter((l) => l.session === session).length;
  }

  /** The prompts raised and not yet resolved on a session. */
  openPrompts(session: string): string[] {
    const open = new Set<string>();
    for (const f of this.history.get(session) ?? []) {
      if (f.type !== "CUSTOM") continue;
      const c = f as { name?: string; value?: { prompt?: { id?: string }; prompt_id?: string } };
      if (c.name === CONSENT_REQUEST && c.value?.prompt?.id) open.add(c.value.prompt.id);
      if (c.name === CONSENT_RESOLVED && c.value?.prompt_id) open.delete(c.value.prompt_id);
    }
    return [...open];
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

  private emit(session: string, frame: Omit<Frame, "seq"> | Frame): void {
    const seq = (this.seqs.get(session) ?? 0) + 1;
    this.seqs.set(session, seq);
    const f = { ...frame, seq } as Frame;
    const list = this.history.get(session) ?? [];
    list.push(f);
    this.history.set(session, list);
    for (const l of this.listeners.values()) if (l.session === session) l.on(f);
  }
}

export class FixtureHarnessBackend implements HarnessBackend {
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
  readonly node: FixtureNode;
  /** The machines' nodes behind the relay, by machine id. */
  readonly remote = new Map<string, FixtureNode>();
  /** Relay sockets opened, by URL (what the specs check). */
  readonly relayOpened: string[] = [];
  readonly WebSocket: WebSocketCtor;

  /** Every `harness_provider_set` asked, in order (what the specs check). */
  readonly providerWrites: ProviderAsk[] = [];
  /** `[providers] default` as the user config holds it. */
  providerDefault: string | null;

  private readonly streams = new Map<number, number>();
  /** Cloud event streams open, by id; and the `Last-Event-ID` each was opened with (what the specs check). */
  private readonly cloudStreams = new Map<number, (m: CloudEventMsg) => void>();
  readonly cloudEventsAsked: (string | null)[] = [];
  /** How many times "Use this computer" joined (what the specs check). */
  joins = 0;
  private joined: boolean;
  /** Set only when the fixture's Cloud has the stream (`cloud.events`): without it the ADE polls. */
  cloudEvents?: (lastEventId: string | null, onMsg: (m: CloudEventMsg) => void) => Promise<number>;
  private nextStream = 1;
  private signedIn: boolean;
  private polls = 0;

  constructor(private readonly fixture: HarnessFixture = {}) {
    this.node = new FixtureNode(fixture.sessions ?? [], fixture.script ?? [], fixture.history ?? {}, null, !!fixture.noSessionsNew);
    if (fixture.running) this.ensured = 1;
    this.signedIn = !!fixture.cloud?.signedIn;
    this.joined = !!fixture.cloud?.joined;
    if (fixture.cloud?.events) {
      this.cloudEvents = async (lastEventId, onMsg) => {
        this.cloudGate();
        this.cloudEventsAsked.push(lastEventId);
        const id = this.nextStream++;
        this.cloudStreams.set(id, onMsg);
        return id;
      };
    }
    this.providerDefault = fixture.providers?.default ?? null;
    for (const [machine, n] of Object.entries(fixture.cloud?.nodes ?? {})) {
      this.remote.set(machine, new FixtureNode(n.sessions ?? [], n.script ?? fixture.script ?? [], n.history ?? {}, machine, !!n.noSessionsNew));
    }
    const backend = this;
    this.WebSocket = class extends FixtureRelaySocket {
      constructor(url: string) {
        super(url, backend);
      }
    } as unknown as WebSocketCtor;
  }

  /** Every control request the local node got (the specs read it). */
  get sent(): Record<string, unknown>[] {
    return this.node.sent;
  }

  async ensureNode(): Promise<NodeEndpoint> {
    if (this.fixture.noHarness) throw new Error(NO_HARNESS);
    this.ensured += 1;
    if (this.fixture.startFails) throw new Error(this.fixture.startFails);
    return this.endpoint;
  }

  async nodeStatus(): Promise<NodeEndpoint | null> {
    return this.ensured > 0 && !this.fixture.startFails ? { ...this.endpoint, started: false } : null;
  }

  async control(_base: string, _token: string | null, body: unknown): Promise<unknown> {
    return this.node.control(body as Record<string, unknown>);
  }

  async events(_base: string, _token: string | null, query: string, onMsg: (m: StreamMsg) => void): Promise<EventsOpened> {
    const q = new URLSearchParams(query);
    const wanted = q.get("session");
    const session = wanted ?? this.node.rows[0]?.id;
    if (!session || !this.node.has(session)) {
      throw new Error(`GET /events: 404 this node has no session \`${wanted}\`; \`sessions.list\` names them, and \`new\` starts one`);
    }
    const id = this.nextStream++;
    this.streams.set(id, this.node.attach(session, Number(q.get("since") ?? "0"), (f) => onMsg({ t: "frame", data: JSON.stringify(f) })));
    // The stream's id stands in for the node's connection id.
    return { id, conn: id };
  }

  async closeEvents(id: number): Promise<void> {
    const l = this.streams.get(id);
    if (l !== undefined) this.node.detach(l);
    this.streams.delete(id);
  }

  async newSession(_base: string, _token: string | null, ask: NewSessionAsk = {}): Promise<NewSession> {
    if (this.fixture.noSessionsNew) return { id: this.node.newSession({}).id };
    return this.node.newSession(ask);
  }

  /** Hand a local session frames, as if another client's turn ran on it. */
  push(session: string, frames: readonly Frame[]): void {
    this.node.push(session, frames);
  }

  // ---- this machine's providers ----

  async providers(): Promise<ProvidersState> {
    if (this.fixture.noHarness) throw new Error(NO_HARNESS);
    const kinds = (this.fixture.providers?.kinds ?? FIXTURE_PROVIDER_KINDS).map((k) => ({ ...k, inUse: k.id === this.providerDefault, setUp: k.setUp || k.id === this.providerDefault }));
    return { kinds, default: this.providerDefault };
  }

  async setProvider(ask: ProviderAsk): Promise<ProviderSaved> {
    if (this.fixture.noHarness) throw new Error(NO_HARNESS);
    this.providerWrites.push({ ...ask });
    const refuse = this.fixture.providers?.refuse;
    if (refuse && ask.verify !== false) throw new Error(refuse);
    this.providerDefault = ask.kind;
    return {
      default: ask.kind,
      model: ask.model?.trim() || null,
      reasoning: ask.reasoning?.trim() || null,
      hasKey: !!ask.apiKey?.trim(),
      file: "/home/fixture/.orrery/config.toml",
    };
  }

  clients(session: string): number {
    return this.node.clients(session);
  }

  // ---- Orrery Cloud ----

  private cloudGate(): void {
    const c = this.fixture.cloud;
    if (c?.offline) throw new Error("unreachable: https://cloud.fixture did not answer; check the address and your connection");
    if (!this.signedIn) throw new Error("not_signed_in: sign in to Orrery Cloud from Settings → Cloud");
    if (c?.unauthorized) throw new Error("unauthorized: Orrery Cloud refused this ADE's sign-in (revoked or expired); sign in again from Settings → Cloud");
  }

  async cloudStatus(): Promise<CloudStatus> {
    const devBuild = !!this.fixture.cloud?.devBuild;
    return this.signedIn
      ? { signedIn: true, relayUrl: this.fixture.cloud?.relayUrl ?? "https://relay.fixture", cloudUrl: "https://cloud.fixture", accountId: "acc-fixture", joined: this.joined, devBuild }
      : { signedIn: false, joined: false, devBuild };
  }

  async cloudEventsClose(id: number): Promise<void> {
    this.cloudStreams.delete(id);
  }

  /** How many Cloud event streams are open (what the specs check). */
  get cloudStreamsOpen(): number {
    return this.cloudStreams.size;
  }

  /** Send one Cloud event to every open stream, as `text/event-stream` (a spec or the e2e plays Cloud). */
  emitCloud(event: string, data: unknown = {}, id?: string): void {
    const text = `${id ? `id: ${id}\n` : ""}event: ${event}\ndata: ${JSON.stringify(data)}\n\n`;
    for (const on of this.cloudStreams.values()) on({ t: "chunk", data: text });
  }

  /** End every Cloud stream, as a dropped connection would (`error`) or a clean close. */
  dropCloud(error: string | null = "unreachable: the event stream broke"): void {
    const all = [...this.cloudStreams.values()];
    this.cloudStreams.clear();
    for (const on of all) on({ t: "end", error });
  }

  async cloudJoinThisComputer(): Promise<boolean> {
    this.cloudGate();
    if (this.fixture.cloud?.joinFails) throw new Error(this.fixture.cloud.joinFails);
    if (this.joined) return false;
    this.joins += 1;
    this.joined = true;
    return true;
  }

  async cloudSessionContinue(session: string): Promise<CloudContinue> {
    this.cloudGate();
    const set = this.fixture.cloud?.continue?.[session];
    if (set) return set;
    for (const [machine, node] of this.remote) if (node.has(session)) return { action: "attach", machine_id: machine };
    throw new Error(`refused: not_found: no session ${session} on this account`);
  }

  async cloudLoginStart(relay: string): Promise<LoginStart> {
    if (this.fixture.cloud?.offline) throw new Error(`unreachable: ${relay}/info did not answer; check the address and your connection`);
    if (!relay.trim()) throw new Error("refused: enter the relay's address, e.g. https://relay.example");
    this.polls = 0;
    return {
      userCode: "ABCD-EFGH",
      verificationUri: "https://cloud.fixture/pair",
      verificationUriComplete: "https://cloud.fixture/pair?code=ABCD-EFGH",
      expiresIn: 600,
      interval: this.fixture.cloud?.interval ?? 1,
      deviceCode: "dev-code",
      cloudUrl: "https://cloud.fixture",
    };
  }

  async cloudLoginPoll(): Promise<LoginPoll> {
    this.polls += 1;
    if (this.polls <= (this.fixture.cloud?.approveAfter ?? 1)) return { state: "pending" };
    this.signedIn = true;
    return { state: "signed_in" };
  }

  async cloudMe(): Promise<{ account?: CloudAccount | null }> {
    this.cloudGate();
    return { account: this.fixture.cloud?.account ?? { id: "acc-fixture", name: null, github_login: null, email: null } };
  }

  async osUserName(): Promise<string | null> {
    return this.fixture.osUser === undefined ? "fixture-user" : this.fixture.osUser;
  }

  async cloudLogout(): Promise<void> {
    this.signedIn = false;
  }

  async cloudMachines(): Promise<{ machines: CloudMachine[] }> {
    this.cloudGate();
    return { machines: this.fixture.cloud?.machines ?? [] };
  }

  /** The kept logs a spec serves, by session id (`cloud_session_log`). */
  keptLogs: Record<string, KeptPage["entries"]> = {};
  async cloudSessionLog(session: string, after?: string): Promise<KeptPage> {
    const all = this.keptLogs[session];
    if (!all) throw new Error(`no session \`${session}\` is kept in Orrery Cloud`);
    const seq = Number(after?.split(",")[1] ?? 0);
    return { session_id: session, machine_id: "m", epoch: 1, lease: "expired", entries: all.filter((e) => e.seq > seq), next: null };
  }
  /** The moves a spec asked for (`cloud_session_handoff`), and the job states it plays back, last one repeating. */
  handoffsAsked: { session: string; to: string }[] = [];
  handoffSteps: CloudHandoff[] = [];
  async cloudHandoff(session: string, to: string): Promise<CloudHandoff> {
    this.handoffsAsked.push({ session, to });
    return this.cloudHandoffStatus(session);
  }
  async cloudHandoffStatus(session: string): Promise<CloudHandoff> {
    const next = this.handoffSteps.length > 1 ? this.handoffSteps.shift() : this.handoffSteps[0];
    if (!next) throw new Error(`no move of \`${session}\` was asked`);
    return next;
  }
  async cloudSessions(): Promise<{ sessions: CloudSession[] }> {
    this.cloudGate();
    const sessions: CloudSession[] = [];
    for (const [machine, node] of this.remote) {
      for (const r of node.rows) {
        const open = node.openPrompts(r.id).length > 0;
        sessions.push({ machine_id: machine, id: r.id, title: null, repo: r.label ?? null, agent: "orrery", state: open ? "waiting" : "idle", needs_you: open });
      }
    }
    return { sessions };
  }

  async fileDiff(workspace: string, path: string): Promise<{ old: string; new: string }> {
    const f = this.fixture.files?.[`${workspace}|${path}`];
    if (!f) throw new Error(`\`${path}\` is not in ${workspace}`);
    return f;
  }

  async relayTicket(machine: string, session?: string | null): Promise<RelayTicket> {
    this.cloudGate();
    const enc = encodeURIComponent;
    return { url: `ws://relay.fixture/client/${enc(machine)}${session ? `/${enc(session)}` : ""}`, token: "occ_fixture" };
  }
}

/**
 * The relay's client socket, played in the page: `ws://relay.fixture/client/<machine>[/<session>]`.
 * A `Hello` (with the client token) gets a `HelloAck`, or a refusal saying the
 * machine is offline, as `orrery-relay` answers (harness decision 0045 §5);
 * then frames, and a reply to every request.
 */
class FixtureRelaySocket implements WebSocketLike {
  readyState = 0;
  binaryType = "arraybuffer";
  private readonly handlers: Record<string, ((e: never) => void)[]> = {};
  private node: FixtureNode | null = null;
  private listener: number | null = null;

  constructor(
    private readonly url: string,
    private readonly backend: FixtureHarnessBackend,
  ) {
    backend.relayOpened.push(url);
    setTimeout(() => {
      this.readyState = 1;
      this.fire("open", undefined as never);
    }, 0);
  }

  addEventListener(type: string, listener: (e: never) => void): void {
    (this.handlers[type] ??= []).push(listener);
  }

  send(data: string): void {
    const msg = JSON.parse(data) as Record<string, unknown>;
    if (this.node === null && this.listener === null && "protocol" in msg) return this.hello(msg);
    const node = this.node;
    if (!node) return;
    const reqId = String(msg["id"] ?? "");
    try {
      const value = node.control(msg);
      this.reply({ t: "reply", reqId, ok: true, value: value ?? null });
    } catch (e) {
      this.reply({ t: "reply", reqId, ok: false, error: (e as Error).message });
    }
  }

  close(code = 1000, reason = ""): void {
    if (this.readyState === 3) return;
    this.readyState = 3;
    if (this.node && this.listener !== null) this.node.detach(this.listener);
    setTimeout(() => this.fire("close", { code, reason } as never), 0);
  }

  private hello(hello: Record<string, unknown>): void {
    const m = /^wss?:\/\/[^/]+\/client\/([^/]+)(?:\/([^/]+))?$/.exec(this.url);
    if (!m) return this.refuse(`not a relay client address: ${this.url}`);
    if (hello["token"] !== "occ_fixture") return this.refuse("the relay needs your client token: sign in with `orrery login <relay>`");
    const machine = decodeURIComponent(m[1]!);
    const node = this.backend.remote.get(machine);
    const presence = (this.backend as unknown as { fixture: HarnessFixture }).fixture.cloud?.machines?.find((x) => x.id === machine)?.presence;
    if (!node || presence === "offline") {
      return this.refuse(`machine \`${machine}\` is offline (no node of yours is connected to this relay as it): start it there with \`orrery node up\`; \`orrery machines\` lists yours`);
    }
    this.node = node;
    let session = m[2] ? decodeURIComponent(m[2]) : ((hello["session"] as string | undefined) ?? undefined);
    if (session === "new") session = node.newSession({}).id;
    this.message({ format: "json", protocol: "1.0" });
    if (session && node.has(session)) {
      this.listener = node.attach(session, Number(hello["since"] ?? 0), (f) => this.message(f));
    }
  }

  private refuse(error: string): void {
    this.message({ error });
    this.close(1000, "refused");
  }

  private reply(v: unknown): void {
    this.message(v);
  }

  private message(v: unknown): void {
    if (this.readyState !== 1) return;
    const data = JSON.stringify(v);
    setTimeout(() => this.fire("message", { data } as never), 0);
  }

  private fire(type: string, e: never): void {
    for (const h of this.handlers[type] ?? []) h(e);
  }
}
