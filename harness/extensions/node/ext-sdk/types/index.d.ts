// Hand-written, because the package ships the JavaScript it was written in:
// there is no build step, and therefore nothing between the source a person
// reads and the code that runs.

/** The ceiling one call runs under. */
export interface ToolBudget {
  wall_clock_ms: number;
  output_bytes: number;
  memory_bytes?: number | null;
}

/** What a listing found. Never names what the call may not read. */
export interface Listing {
  entries: Array<{ path: string; is_dir: boolean; size?: number | null }>;
  truncated: boolean;
}

export interface ReadChunk {
  text: string;
  eof: boolean;
  total?: number | null;
}

export interface SpawnOutput {
  status: number | null;
  stdout: string;
  stderr: string;
  truncated: boolean;
}

export interface NetResponse {
  status: number;
  headers: Array<[string, string]>;
  body: string;
}

/** A described surface. Ratatui, Ink and `--json` each render it their own way. */
export interface Surface {
  kind: Record<string, unknown>;
}

export interface Ui {
  table(spec: { columns: string[]; rows: Array<Array<string | number>> }): Surface;
  text(value: string): Surface;
  markdown(value: string, complete?: boolean): Surface;
  readonly last: Surface | null;
}

/** Everything a tool call gets that is not its input. */
export interface Ctx {
  call: string;
  tool: string;
  budget: ToolBudget;
  /** Who called: `agent:<id>`, `person`, `client`, `ext:<id>` (decision 0020). */
  caller: string | null;
  /** The extension's own state (decision 0010). */
  state: {
    get(key: string): Promise<unknown>;
    set(key: string, value: unknown): Promise<void>;
  };
  /** Fires on `$/cancel`. One call, not the connection. */
  signal: AbortSignal;
  ui: Ui;
  /** Watch one key of one extension (decision 0016). */
  watch: Watch;
  /** The run's event bus, by kind (decision 0014 §5). */
  events: Events;
  /** The agents this extension spawned (decision 0032 §2). */
  agents: Agents;
  fs: {
    list(path: string, opts?: { recursive?: boolean; limit?: number }): Promise<Listing>;
    read(path: string, opts?: { limit?: number; offset?: number }): Promise<ReadChunk>;
    write(path: string, text: string, opts?: { atomic?: boolean }): Promise<void>;
  };
  proc: {
    run(
      program: string,
      args?: string[],
      opts?: { cwd?: string; timeoutMs?: number },
    ): Promise<SpawnOutput>;
  };
  net: {
    fetch(
      url: string,
      opts?: { method?: string; headers?: Array<[string, string]>; body?: string },
    ): Promise<NetResponse>;
  };
  creds: { get(name: string): Promise<string> };
}

/** The aspects a tool cannot work without; an ungranted one disables it. */
export type Aspect =
  | "read"
  | "write"
  | "spawn"
  | "net"
  | "creds"
  | "ui"
  | "mem.read"
  | "mem.write";

export type Outcome =
  | { t: "ok"; value?: unknown; surface?: Surface }
  | { t: "denied"; rule: string; reason: string }
  | { t: "failed"; code: string; message: string }
  | { t: "cancelled"; reason: string }
  | { t: "truncated"; surface?: Surface; bytes_emitted: number; limit: number };

export interface ToolDefinition<I = Record<string, unknown>> {
  description?: string;
  /** JSON Schema. The registry validates the input against it before `run`. */
  input?: Record<string, unknown>;
  /** All-or-nothing: the broker reverts its effects if the call is cancelled. */
  atomic?: boolean;
  requires?: Aspect[];
  ceiling?: ToolBudget | null;
  /**
   * What a person types to call it, without the slash: `theme`,
   * `theme toggle` (decision 0020). Typed text goes to the input's `arg`
   * field, else its one string field.
   */
  command?: string;
  run(input: I, ctx: Ctx): Promise<Outcome | Surface | unknown>;
}

/** What happens in a run, by kind. */
export type EventKind = "run" | "agent" | "message" | "wait" | "lock" | "state";

/** One event of the run's bus. */
export interface BusEvent {
  kind: EventKind;
  /** `spawned`, `changed`, `sent`, `waiting`, `locked`, `written`, `started`, `ended`, … */
  what: string;
  agent?: string;
  detail: unknown;
}

/**
 * The run's event bus (decision 0014 §5): observe, never block. `onEvent` gets
 * each event of the kinds asked (none: all), or `{ t: "lagged", missed }` when
 * it fell behind. Resolves to `stop()`.
 */
export interface Events {
  subscribe(
    kinds: EventKind[],
    onEvent: (received: { t: "event"; event: BusEvent } | { t: "lagged"; missed: number }) => void,
  ): Promise<() => Promise<void>>;
}

/** One agent of the run, as `agents.children()` lists it. */
export interface AgentInfo {
  id: string;
  /** Its creator; absent for main. */
  parent?: string;
  depth: number;
  status: { t: "busy"; task: string } | { t: "waiting"; on: string[]; why: string } | { t: string; [k: string]: unknown };
  availability: "open" | "focused" | "closed";
}

/** What `agents.inspect` answers (decision 0030 §2). */
export interface Inspection {
  agent: string;
  parent?: string;
  /** busy, waiting, idle, parked, stopped. */
  state: string;
  /** Where it is, or how it ended: its report, why it failed, what it found so far. */
  outcome: Record<string, unknown>;
  current?: string;
  last_steps: string[];
  turns: number;
  cost?: string;
  thread?: string;
}

/**
 * The agents this extension spawned (decision 0032 §2), through core's checks:
 * an extension reaches only its own; any other id is refused, naming the ones
 * it has.
 */
export interface Agents {
  children(): Promise<AgentInfo[]>;
  inspect(id: string, opts?: { thread?: boolean }): Promise<Inspection>;
  /** Steers a working agent; wakes an idle one. */
  message(id: string, text: string): Promise<{ to: string; mode: string; asAsked: boolean }>;
  /** Stops it and everything under it. */
  stop(id: string): Promise<{ stopped: true }>;
}

/**
 * The context API's `watch` (decision 0016), the same call in every runtime:
 * `onChange` gets the key's value now, then every change. Resolves to
 * `stop()`. Rejects, naming the key, when it does not exist or is private.
 */
export type Watch = (
  ext: string,
  key: string,
  onChange: (value: unknown) => void,
) => Promise<() => Promise<void>>;

/** A state key; the extension is its only writer. */
export interface StateDefinition {
  initial?: unknown;
  visibility?: "private" | "run" | "public";
}

/** A persona (decision 0013): an agent others spawn by name. It only narrows. */
export interface AgentDefinition {
  /** When to use it; shown to the model that delegates. Required. */
  description: string;
  /** Its instructions, added after the harness's own system prompt. */
  prompt?: string;
  /** The tools it may see: a subset of its spawner's. */
  tools?: string[];
  /** The model it runs on, when the spawn names none. */
  model?: string;
  /** The effort it is asked for, when the spawn names none. */
  effort?: string;
  /** Capabilities it asks for, narrowed against its spawner's. */
  grant?: { capabilities?: unknown[]; consent?: string };
}

export interface ExtensionDefinition {
  tools?: Record<string, ToolDefinition<never>>;
  /** Registered at load, beside tools (decision 0010). */
  state?: Record<string, StateDefinition>;
  /** Personas, by name (decision 0013). */
  agents?: Record<string, AgentDefinition>;
  /** Anything that did not come up. A guest that says so degrades, not fails. */
  problems?: string[];
  /** `false` declares without serving — for a test that calls a tool directly. */
  serve?: boolean;
}

/** Declare an extension and serve it over stdio. */
export function defineExtension(definition: ExtensionDefinition): ExtensionDefinition;

/** Serve a definition on a pair of streams. Resolves when the host goes away. */
export function serve(
  definition: ExtensionDefinition,
  streams?: { input?: NodeJS.ReadableStream; output?: NodeJS.WritableStream },
): Promise<void>;

/** Build an outcome by hand when "it worked" is not the whole story. */
export const outcome: {
  ok(value?: unknown, surface?: Surface): Outcome;
  failed(code: string, message: unknown): Outcome;
  denied(rule: string, reason: string): Outcome;
  cancelled(reason?: string): Outcome;
  truncated(surface: Surface | undefined, bytesEmitted: number, limit: number): Outcome;
};

/** A refusal from the broker, as distinct from a bug. */
export class BrokerDenied extends Error {
  rule?: string;
  denied: true;
}

export class Cancelled extends Error {}

// ---- Clients (plan 36 task 10, decision 0038) ----

/** The protocol a client names in `client/attach`. */
export const CLIENT_PROTOCOL: "orrery-client/1";

/** One AG-UI event, as the host sends it. Each carries its `seq`. */
export interface ClientFrame {
  type: string;
  seq: number;
  [key: string]: unknown;
}

/** The channel to the host: frames in, intents out. */
export interface Client {
  /** What `[grants] client` holds this client to. */
  readonly grants: string[];
  readonly protocol: string;
  /** Every event, flat and in order, until the host is done. */
  frames(): AsyncIterable<ClientFrame>;
  submit(text: string): Promise<unknown>;
  cancel(): Promise<unknown>;
  /** Needs the `consent` grant; refused with the grant named otherwise. */
  consent(prompt: string, answer: string): Promise<unknown>;
  intent(surface: string, value: unknown): Promise<unknown>;
  uiIntent(node: string, action: string, value?: unknown): Promise<unknown>;
  command(name: string, args?: unknown): Promise<unknown>;
  reattach(since: number): Promise<unknown>;
  /** The value now, then every change. Resolves to `stop()`. */
  watch(ext: string, key: string, onChange: (value: unknown) => void): Promise<() => Promise<void>>;
  detach(): Promise<void>;
  close(): void;
}

export interface ConnectOptions {
  input?: NodeJS.ReadableStream;
  output?: NodeJS.WritableStream;
  env?: Record<string, string | undefined>;
  session?: string;
  token?: string;
  /** Every element id this client draws; the manifest's `draws` when omitted. */
  capabilities?: string[];
  cols?: number;
  rows?: number;
  since?: number;
}

/** Attach over `ORRERY_ENDPOINT` + `ORRERY_TOKEN` (or the streams given). */
export function connect(options?: ConnectOptions): Promise<Client>;

export interface ClientDefinition {
  /** Every element id drawn, the required-to-run set included. */
  draws?: string[];
  /**
   * Draw one element from its view model, or throw if you cannot. `orrery
   * install` calls it for every fixture the manifest's `fixtures` directory
   * holds (probe mode); a claim that throws counts as not drawn.
   */
  draw?(element: string, props: unknown): void | Promise<void>;
  /** Draw until the frames stop. The host detaches when it returns. */
  run(client: Client): Promise<void> | void;
  /** `false` declares without serving — for a test. */
  serve?: boolean;
}

/** Declare a client and run it. */
export function defineClient(
  definition: ClientDefinition,
): ClientDefinition & { serve(streams?: { input?: NodeJS.ReadableStream; output?: NodeJS.WritableStream; env?: Record<string, string | undefined> }): Promise<void> };
