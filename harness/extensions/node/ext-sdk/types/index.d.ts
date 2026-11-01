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
  /** Whether the wall clock stopped it. */
  timed_out?: boolean;
}

/** How the host signs a streamed request: a credential's name, never its value. */
export type CredUse =
  /** Set `header` to the credential, after `scheme` (`Bearer`) when there is one. */
  | { kind: "header"; name: string; header: string; scheme?: string }
  /** `Authorization: Bearer <access>` from a stored OAuth record the host renews. */
  | { kind: "oAuth"; name: string };

export interface FetchStreamRequest {
  method?: string;
  url: string;
  headers?: Array<[string, string]>;
  /** Sent as its exact bytes. */
  body?: string | Uint8Array;
}

export interface FetchStream {
  status: number;
  headers: Array<[string, string]>;
  /** The body as it arrives. A break-off errors it; cancelling it stops the host. */
  body: ReadableStream<Uint8Array> & AsyncIterable<Uint8Array>;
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

export interface Ui extends UiNotices {
  table(spec: { columns: string[]; rows: Array<Array<string | number>> }): Surface;
  text(value: string): Surface;
  markdown(value: string, complete?: boolean): Surface;
  readonly last: Surface | null;
}

/** Where a placed surface goes (decision 0088). */
export type Placement = "inline" | "footer" | "band" | "pane.left" | "pane.right" | "hidden";

/** What `ui.show` is given (decisions 0088, 0092): exactly one of `surface`, `component` or `structure`. The same `id` replaces in place. */
export type UiShowParams = {
  id: string;
  placement: Placement;
  /** What a client that cannot draw `surface` draws instead. */
  fallback?: Surface;
  /** The label drawn above it. */
  title?: string;
} & (
  | { surface: Surface; component?: never; structure?: never; data?: never }
  /** A component it declared (`[[provides.components]]`) and its first data. */
  | { component: string; data?: Record<string, unknown>; surface?: never; structure?: never }
  /** An inline structure over the catalog (`orrery/1`, checked by the host) and its first data. */
  | { structure: Structure | Record<string, unknown>; data?: Record<string, unknown>; surface?: never; component?: never }
);

/** One RFC 6902 operation, as `ui.data(id).patch` takes it. */
export type PatchOp =
  | { op: "add" | "replace" | "test"; path: string; value: unknown }
  | { op: "remove"; path: string }
  | { op: "move" | "copy"; from: string; path: string };

/** What `ui.onEvent` hears: an action a person took in a component it showed (decision 0092). */
export interface UiEvent {
  id: string;
  /** The action id the structure named (`button.action`, `list.action`…). */
  action: string;
  /** What came with it: a form's values, the chosen item, a row's key. */
  value: unknown;
}

/** The host's own notices (decision 0083), labelled with the extension. */
export interface UiNotices {
  /** A toast. With no screen it goes to stderr and the json stream. */
  notify(text: string, level?: "info" | "warn" | "error"): Promise<unknown>;
  /** One segment of the status line, latest only; no `text` clears it. */
  status(key: string, text?: string | null): Promise<unknown>;
  /** Place a surface, or replace the one it placed under `id` (decision 0088). Refused naming the rule or the path. */
  show(params: UiShowParams): Promise<unknown>;
  /** Remove what it placed under `id`; a missing id is not an error (decision 0088). */
  hide(params: { id: string }): Promise<unknown>;
  /** The data of a component it showed: `set` the whole object (the host diffs it) or `patch` it. A refused update keeps the last good data. */
  data(id: string): {
    set(value: Record<string, unknown>): Promise<unknown>;
    patch(ops: PatchOp[]): Promise<unknown>;
  };
  /** `handler` on each action in a component it showed, or only in `id`'s; answers `stop()`. */
  onEvent(handler: (event: UiEvent) => void | Promise<void>): () => void;
  onEvent(id: string, handler: (event: UiEvent) => void | Promise<void>): () => void;
}

/** Where a call or a hook runs (decision 0074). */
export interface CallAt {
  session: string;
  branch: string;
  /** While a turn runs. */
  turn?: string;
  /** `main`, or a spawned agent's id. */
  agent: string;
}

/** One message as the wire carries it: `{ role: "user", content: [{ t: "text", text }] }`. */
export interface Message {
  role: "system" | "user" | "assistant" | string;
  content: Array<{ t: string; [k: string]: unknown }>;
}

/** One event of a completion: `{ t: "text-delta", text }`, `{ t: "usage", usage }`, … */
export interface ModelEvent {
  t: string;
  [k: string]: unknown;
}

/**
 * Which model a completion asks for (decision 0075): the caller's (default),
 * the session's, one of its settings (`{ config: "model" }`), a role's
 * (`{ role: "summariser" }`) or a named `provider:model` (`{ named: "…" }`).
 */
export type ModelRef = "caller" | "session" | { config: string } | { role: string } | { named: string };

export interface ModelCallParams {
  /** One user message; or give `messages`. */
  prompt?: string;
  messages?: Message[];
  system?: string;
  model?: ModelRef;
  /** `low`, `medium`, `high`. */
  effort?: string;
  maxOutputTokens?: number;
  /** When the model cannot be called: use the caller's (default), or fail. */
  fallback?: "caller" | "fail";
}

export interface ModelCallReply {
  /** Every event, in order; empty when they were streamed. */
  events: ModelEvent[];
  usage: Record<string, unknown>;
  /** The model that answered, as `provider:model`. */
  model: string;
  /** Why it is not the one asked for, when it is not. */
  fell_back?: string;
  /** The completion's prose: its `text-delta`s, joined. */
  text: string;
}

/** How input or an entry the extension adds is shown: never as the person's (decision 0076). */
export type Shown = "message" | "hidden" | { lead: string };

/** What a session read answers: the branch as a model would see it. */
export interface SessionPage {
  messages: Message[];
  /** Where the next page starts, when there is one. */
  next?: string;
}

/** The host services every runtime has (decisions 0074–0083). On `ctx`, and handed to hooks. */
export interface HostServices {
  session: {
    info(): Promise<{
      session: string;
      branch: string;
      workspace: string;
      profile: string;
      model: string;
      window: number;
      used?: number;
    }>;
    /** Its branch (default: the one it runs on) from the last compaction, paged. */
    read(opts?: { branch?: string; after?: string; limit?: number }): Promise<SessionPage>;
    /** An `ext.message` the model sees from the next pass; answers its entry id. */
    append(text: string, opts?: { shown?: Shown }): Promise<string>;
  };
  model: {
    /** One completion through the host, no tools. `onEvent` streams it. */
    complete(params: ModelCallParams, opts?: { onEvent?: (event: ModelEvent) => void }): Promise<ModelCallReply>;
    /** The models it may name, as `provider:model`. */
    list(): Promise<string[]>;
  };
  run: {
    /** Input to the run, as a client sends it (decision 0078). `to`: one of its agents. */
    send(
      input: string | { text: string; [k: string]: unknown },
      opts?: { target?: "steer" | "queue" | "inject"; shown?: Shown; to?: string },
    ): Promise<unknown>;
    status(): Promise<{ state: "idle" | "running" | "waiting" | "done" | "failed" | string; pending: number }>;
  };
  timer: {
    /** `onTimer(tag)` runs after `afterMs`; `hold` holds the run till then. Answers its id. */
    set(afterMs: number, tag: string, opts?: { hold?: boolean }): Promise<number>;
    /** Whether it was still pending. */
    cancel(timer: number): Promise<boolean>;
  };
  tools: {
    /** Hide tools (globs) from this session (decision 0082); answers the visible set. */
    hide(tools: string | string[]): Promise<string[]>;
    /** Lift its own hides; never shows what the visible set excludes. */
    show(tools: string | string[]): Promise<string[]>;
  };
  ui: UiNotices;
  person: Person;
}

/** What kind of answer `person.ask` asks for (decision 0083). */
export type AskKind =
  | { kind: "choose"; choices: string[]; many?: boolean }
  | { kind: "confirm"; detail?: string }
  | { kind: "text"; placeholder?: string; multiline?: boolean }
  | { kind: "form"; fields: unknown[] };

export interface Person {
  /**
   * Put a question to the person; answers their answer. With `choices`, one
   * of them; free text with none; or a kind. The answer is a string, or JSON
   * for `choose { many }` and `form`. Rejects when the run cannot ask, or the
   * person cancels.
   */
  ask(question: string, choices?: string[]): Promise<string>;
  ask(question: string, kind: AskKind): Promise<unknown>;
}

/** Everything a tool call gets that is not its input. */
export interface Ctx {
  call: string;
  tool: string;
  budget: ToolBudget;
  /** Who called: `agent:<id>`, `person`, `client`, `ext:<id>` (decision 0020). */
  caller: string | null;
  /** Where it runs (decision 0074); null from an older host. */
  at: CallAt | null;
  session: HostServices["session"];
  model: HostServices["model"];
  run: HostServices["run"];
  timer: HostServices["timer"];
  tools: HostServices["tools"];
  /**
   * The extension's `[extensions.<id>]` table, live (plan 39 T1.5). Read keys
   * directly, or with `ctx.config.get(key)` (decision 0075 §6).
   */
  config: Config;
  /** Its own folder for bigger files, or null when the host made none. */
  dataDir: string | null;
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
  /** The person at the session (decisions 0073, 0083). */
  person: Person;
  /** Another extension's tool through the host (`ctx.call` is this call's id). */
  callTool: CallTool;
  register: Register;
  fs: {
    list(path: string, opts?: { recursive?: boolean; limit?: number }): Promise<Listing>;
    read(path: string, opts?: { limit?: number; offset?: number }): Promise<ReadChunk>;
    write(path: string, text: string, opts?: { atomic?: boolean }): Promise<void>;
  };
  proc: {
    run(
      program: string,
      args?: string[],
      opts?: {
        cwd?: string;
        timeoutMs?: number;
        /** Cap on captured output, in bytes. */
        outputBytes?: number;
        /** `args` are a shell's flag and one line the shell parses itself, passed unquoted. */
        shellLine?: boolean;
      },
    ): Promise<SpawnOutput>;
  };
  net: {
    fetch(
      url: string,
      opts?: { method?: string; headers?: Array<[string, string]>; body?: string },
    ): Promise<NetResponse>;
    /** One HTTP request whose body streams. Aborting `signal` (or `ctx.signal`) stops it. */
    fetchStream(
      request: FetchStreamRequest,
      opts?: { cred?: CredUse; signal?: AbortSignal },
    ): Promise<FetchStream>;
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

/** What happens in a run, by kind (decisions 0014, 0074). */
export type EventKind =
  | "run"
  | "agent"
  | "message"
  | "wait"
  | "lock"
  | "state"
  | "session"
  | "turn"
  | "tool"
  | "context";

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

/** `ctx.config`: the table, plus `get(key)`, the same call in every runtime. */
export type Config = Record<string, unknown> & {
  /** One key of `[extensions.<id>]`; undefined when it is not set. */
  get(key: string): unknown;
};

/**
 * What `agents.spawn` is given: the Rust SDK's `AgentSpawnParams` in
 * camelCase. Only `task` is required; an unset field is "not asked".
 */
export interface AgentSpawnParams {
  /** The agent it is spawned under. Default: the calling agent, else `main`. */
  parent?: string;
  /** The task, as its first input. */
  task: string;
  /** A name for its id: `reviewer` makes `reviewer-3`. */
  name?: string;
  /** The tools it may see, a subset of its parent's. */
  tools?: string[];
  model?: string;
  /** Levels it may still grow below itself. */
  maxDepth?: number;
  maxChildren?: number;
  /** Tokens out of its parent's share. */
  budgetTokens?: number;
  /** Its own system prompt, after the harness's. */
  systemPrompt?: string;
  /** Capabilities it asks for, narrowed against its parent's. */
  grant?: Record<string, unknown>;
  effort?: string;
  /** What it starts from; `fresh` when left out. */
  context?: "fresh" | "fork" | "summary";
  /** Its creator waits for it with `agents.join`. */
  attached?: boolean;
  /** The system prompt its brief is written with (`context: "summary"`). */
  briefPrompt?: string;
  maxTurns?: number;
  /** Cost cap in micro-USD. */
  maxMicroUsd?: number;
  /** How often, in seconds, a producer waiting on it is woken. */
  checkInSecs?: number;
}

/**
 * The agents this extension spawned (decision 0032 §2), through core's checks:
 * an extension reaches only its own; any other id is refused, naming the ones
 * it has.
 */
export interface Agents {
  /** Start an agent (decision 0073); answers its id. */
  spawn(params: AgentSpawnParams): Promise<string>;
  /** Wait for one of its agents to end; answers its report. */
  join(id: string): Promise<string>;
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

/** A command allowlist, as data the host evaluates on every call: no round trip (decision 0067 §1). */
export interface CommandAllowlist {
  /** The persona it applies to: `<agent>-<n>`. */
  agent: string;
  /** The tool it narrows: `builtin.bash`. */
  tool: string;
  /** `*` is anything, the rest literal. */
  patterns: string[];
  /** How they were written, for the refusal: `readonly`. */
  written: string;
}

/**
 * A policy hook the host asks as `policy/check` within 5 s (decision 0067).
 * Returns why it refuses, or nothing to allow. No answer in time is a denial.
 */
export type PolicyHook = (check: {
  agent: string;
  subject: string;
  tool: string;
  input: unknown;
}) => string | null | undefined | void | Promise<string | null | undefined | void>;

export type Route = "deliver" | "queue" | { redirect: string } | { reject: string };

/** A router hook the host asks as `router/route` within 5 s; no answer in time delivers as asked. */
export type RouterHook = (message: {
  from: string;
  to: string;
  mode: string;
  text: string;
  agents: AgentInfo[];
}) => Route | void | Promise<Route | void>;

/** What an extension offers: in its definition at load, or `register`ed later. */
export interface Offers {
  tools?: Record<string, ToolDefinition<never>>;
  /** Registered at load, beside tools (decision 0010). */
  state?: Record<string, StateDefinition>;
  /** Personas, by name (decision 0013). */
  agents?: Record<string, AgentDefinition>;
  /** System-prompt sections: static text, by name. */
  promptSections?: Record<string, string>;
  /** Views, as data the host renders (`ViewDecl`); one is named by its `event`. */
  views?: Array<{ event: string; placement?: unknown; when?: string; render: unknown }>;
  /** By name: a function is a hook, an object a command allowlist. */
  policies?: Record<string, PolicyHook | CommandAllowlist>;
  routers?: Record<string, RouterHook>;
}

/** Register more while loaded (decision 0010 §2); resolves to a disposer that unregisters all of it. */
export type Register = (offers: Offers) => Promise<() => Promise<void>>;

/** Another extension's tool, or its own, through the host: `"<ext>.<tool>"`. Rejects with `BrokerDenied` or `ExtCallError`. */
export type CallTool = (tool: string, input?: unknown) => Promise<unknown>;

/** What a hook is handed beside its arguments: the host services, where it runs, and the bus. */
export interface HookHost extends HostServices {
  at: CallAt | null;
  agents: Agents;
  events: Events;
  watch: Watch;
  readonly config: Record<string, unknown>;
}

/** The five points an interceptor may take (decision 0081). */
export type InterceptPoint = "tool.before" | "tool.after" | "context.build" | "memory.recall" | "provider.before";

/**
 * An interceptor's answer: nothing (carry on), `{ deny: reason }`,
 * `{ rewrite: payload }` (the same shape it was given), or `{ handled: value
 * or outcome }` (`tool.before` only: this is what the call did).
 */
export type Verdict = void | null | "continue" | { deny: string } | { rewrite: unknown } | { handled: unknown };

/**
 * One interceptor (decision 0081). The host asks it as `interceptor/run`,
 * only for calls its filter matches. `payload` is the point's, as the wire
 * carries it: `tool.before` `{ tool, input }`; `tool.after` `{ tool, input,
 * outcome }`; `context.build` `{ view, edits }`; `memory.recall` the entries;
 * `provider.before` `{ max_output_tokens?, effort?, cache?, omit_attachments? }`.
 */
export interface InterceptorDefinition {
  name: string;
  /** `rewrite` chains and may change the payload; `gate` only allows or denies, and fails closed. */
  mode: "rewrite" | "gate";
  /** Tool globs it sees; none: every tool. */
  tools?: string[];
  /** Agents it sees (`main`, a persona glob); none: every agent. */
  agents?: string[];
  run(payload: any, host: HookHost): Verdict | Promise<Verdict>;
}

/** A rule the host applies with no call (decision 0081 §3). */
export type InterceptRule =
  | { t: "refuse"; tools: string[]; reason: string }
  | { t: "default"; tool: string; pointer: string; value: unknown };

/** A per-pass context section (decision 0080): from a state key with no call, or rendered. */
export type ContextSectionDefinition =
  | { name: string; fromState: string; render?: never }
  | { name: string; fromState?: never; render(host: HookHost): string | null | undefined | Promise<string | null | undefined> };

/** One change to what a pass sends (decision 0080). */
export type ContextEdit =
  | { t: "omit"; entries: string[] }
  | { t: "replace"; entries: string[]; text: string }
  | { t: "insert"; after: string; text: string };

/** The branch since the last compaction, as previews. */
export interface ContextView {
  entries: Array<{ id: string; kind: string; tokens: number; preview: string }>;
  since?: string;
  budget: unknown;
}

/** A tool as the host describes it to a selector or lists it from an MCP server. */
export interface ToolDescriptor {
  name: string;
  description?: string;
  [k: string]: unknown;
}

/** The hooks a definition answers (decisions 0078–0084), each by its `name`. */
export interface Hooks {
  /** By point; one interceptor or several. */
  interceptors?: Partial<Record<InterceptPoint, InterceptorDefinition | InterceptorDefinition[]>>;
  rules?: InterceptRule[];
  /** After each completed task: the next input, or nothing and the run ends (decision 0078). */
  driver?: {
    name: string;
    afterTask(
      task: { last: string; tasks: number },
      host: HookHost,
    ): string | { text: string } | null | undefined | Promise<string | { text: string } | null | undefined>;
  };
  /** Selected with `context = "<name>"`: edits to each pass, by entry id (decision 0080). */
  contextBuilder?: { name: string; build(view: ContextView, host: HookHost): ContextEdit[] | Promise<ContextEdit[]> };
  contextSections?: ContextSectionDefinition[];
  /** Selected with `memory = "<name>"`: answers core's `memory.*` tools. */
  memory?: {
    name: string;
    save(m: { text: string; scope: string }, host: HookHost): string | Promise<string>;
    search(q: { query: string; scope: string | null }, host: HookHost): unknown[] | Promise<unknown[]>;
    forget(f: { id: string }, host: HookHost): void | Promise<void>;
    /** Automatic recall at turn start; none recalls nothing. */
    recall?(q: { query: string }, host: HookHost): unknown[] | Promise<unknown[]>;
  };
  /** Selected with `compactor = "<name>"`: answers the kernel's `Compacted`. */
  compactor?: {
    name: string;
    compact(
      c: { plan: unknown; upto: string | null; focus: string | null; instructions: string | null },
      host: HookHost,
    ): unknown | Promise<unknown>;
  };
  /** Selected with `[tools] selector = "<name>"`: which visible tools are declared, which only searchable. */
  toolSelector?: {
    name: string;
    select(
      visible: ToolDescriptor[],
      host: HookHost,
    ): { declared?: string[]; searchable?: string[] } | Promise<{ declared?: string[]; searchable?: string[] }>;
  };
  /** How MCP servers are reached, in place of core's (decision 0084). */
  mcpConnector?: {
    name: string;
    /** The server's `[mcp_servers.<name>]` table; answers a link naming the connection. */
    connect(server: Record<string, unknown>, host: HookHost): string | Promise<string>;
    tools(link: string): ToolDescriptor[] | Promise<ToolDescriptor[]>;
    /** Already policy-checked. A value or an outcome; a throw is a failed outcome. */
    call(c: { link: string; tool: string; input: unknown }, host: HookHost): unknown | Promise<unknown>;
    prompts?(link: string): unknown[] | Promise<unknown[]>;
    resources?(link: string): unknown[] | Promise<unknown[]>;
    disconnect?(link: string): void | Promise<void>;
  };
  /** Bus kinds: the host starts the process when a session opens (decision 0074). */
  subscribes?: EventKind[];
  /** Each event of `subscribes`, subscribed once loaded. */
  onEvent?: (received: { t: "event"; event: BusEvent } | { t: "lagged"; missed: number }, host: HookHost) => void;
  /** A timer it set fired, with its tag; may be what started the process. */
  onTimer?: (tag: string, host: HookHost & { timer: number }) => void | Promise<void>;
}

export interface ExtensionDefinition extends Offers, Hooks {
  /** Anything that did not come up. A guest that says so degrades, not fails. */
  problems?: string[];
  /** `false` declares without serving — for a test that calls a tool directly. */
  serve?: boolean;
  /** Runs when `[extensions.<id>]` changes; `ctx.config` already holds the new one. */
  onConfigChanged?: (config: Record<string, unknown>) => void | Promise<void>;
  /** Runs once `ext/load` is answered: what it registers lives as long as the process. */
  onLoad?: (ext: HookHost & { register: Register; call: CallTool }) => void | Promise<void>;
}

/** Declare an extension and serve it on `ORRERY_EXT_ENDPOINT`'s pipe, or stdio when unset. */
export function defineExtension(definition: ExtensionDefinition): ExtensionDefinition;

/**
 * Serve a definition on a pair of streams. Resolves when the host goes away.
 * With `token`, the first frame is `ext/hello { token }` (decision 0066 §4).
 */
export function serve(
  definition: ExtensionDefinition,
  streams?: { input?: NodeJS.ReadableStream; output?: NodeJS.WritableStream; token?: string },
): Promise<void>;

/** The channel the host named in `ORRERY_EXT_ENDPOINT` / `ORRERY_EXT_TOKEN`; `{}` (stdio) when unset. */
export function channel(
  env?: Record<string, string | undefined>,
): Promise<{ input?: NodeJS.ReadableStream; output?: NodeJS.WritableStream; token?: string }>;

/** The socket a `pipe:<name>` endpoint names: `\\.\pipe\<name>` on Windows, the path elsewhere. */
export function pipePath(endpoint: string, platform?: string): string | undefined;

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

/** An `ext/call` that did not succeed, other than a refusal. */
export class ExtCallError extends Error {
  kind: "no-such" | "bad-argument" | "failed";
  tool?: string;
  hint?: string;
  field?: string;
}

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

// ---- Structures in code (decisions 0092, 0094) ----
// Hand-written from harness/protocol/protocol.d.ts (`CatalogNode`): this package
// ships alone, without @getorrery/protocol. Every value may be a `Binding`.

/** A JSON Pointer (RFC 6901) into the data; inside `each`, into the item. */
export type Pointer = "" | `/${string}`;
/** How a bound value is shown. */
export type Format = "duration" | "bytes" | "number" | "percent" | "relative" | "date";
type Json = string | number | boolean | null | Json[] | { [k: string]: Json };

/** The comparisons a binding may carry; several must all hold. */
export interface Ops {
  eq?: Json;
  ne?: Json;
  gt?: number | string;
  ge?: number | string;
  lt?: number | string;
  le?: number | string;
  in?: Json[];
  empty?: boolean;
}
interface Branches {
  then?: unknown;
  else?: unknown;
}
/** `{"$data": pointer}`, with a format, ops, and `then`/`else`. */
export type DataBinding = { $data: Pointer; format?: Format; each?: never } & Ops & Branches;
/** A condition: a literal, a binding (bare is truthiness), or `all` / `any` of conditions. */
export type Condition = boolean | DataBinding | ({ all: Condition[] } & Branches) | ({ any: Condition[] } & Branches);
/** Any binding form that stands for one value. */
export type Binding = Exclude<Condition, boolean>;
/** One copy of `each` per item of the array at `$data`. */
export interface Each<T> {
  $data: Pointer;
  each: T;
}
/** A value, or a binding giving it. */
export type B<T> = T | Binding;
/** An array: literal, one per item of the data (`each`), or bound whole. */
export type Many<T> = T[] | Each<T> | Binding;

type TextStyle = "plain" | "muted" | "emphasis" | "code" | "error" | "success" | "warning";
type Tone = "neutral" | "info" | "success" | "warning" | "error";
type Labelled = { value: B<string>; label: B<string> };

/** Every catalog id's props (catalog `orrery/1`, docs-site/extend/catalog.md). */
export interface CatalogProps {
  row: { children?: Children; gap?: B<number>; wrap?: B<boolean>; maxRows?: B<number> };
  column: { children?: Children; gap?: B<number>; wrap?: B<boolean>; maxRows?: B<number> };
  box: { title?: B<string>; children?: Children };
  tabs: { tabs: Many<{ key: B<string>; label: B<string>; children?: Children }>; selected?: B<string> };
  collapsible: { title: B<string>; open?: B<boolean>; children?: Children };
  divider: { label?: B<string> };
  text: { value: B<string>; style?: B<TextStyle>; spans?: Many<{ text: B<string>; style?: B<"bold" | "dim" | "code" | "kbd" | "file" | "elapsed"> }> };
  heading: { text: B<string>; level?: B<1 | 2 | 3> };
  link: { label: B<string>; href: B<string> };
  badge: { text: B<string>; tone?: B<Tone> };
  callout: { tone: B<Exclude<Tone, "neutral">>; text: B<string>; title?: B<string> };
  kv: { items: Many<{ label: B<string>; value: B<string> }>; empty?: B<string>; loading?: B<boolean> };
  code: { code: B<string>; language?: B<string>; lineNumbers?: B<boolean>; start?: B<number>; highlight?: Many<B<number>> };
  markdown: { value: B<string>; complete?: B<boolean> };
  table: {
    columns: Many<B<string> | { title: B<string>; align?: B<"left" | "right" | "center">; priority?: B<number> }>;
    rows?: Many<TableRow>;
    rowAction?: B<string>;
    empty?: B<string>;
    loading?: B<boolean>;
  };
  list: {
    items: Many<Labelled & { detail?: B<string>; disabled?: B<boolean> }>;
    style?: B<"bullet" | "number" | "select">;
    action?: B<string>;
    selected?: B<string>;
    empty?: B<string>;
    loading?: B<boolean>;
  };
  tree: { nodes: Many<TreeNode>; action?: B<string>; empty?: B<string>; loading?: B<boolean> };
  stream: {
    id: B<string>;
    lines?: Many<{ text: B<string>; level?: B<"debug" | "info" | "warn" | "error">; ts?: B<number> }>;
    empty?: B<string>;
    loading?: B<boolean>;
  };
  chart: {
    kind: B<"bars" | "columns" | "stacked" | "line" | "area" | "scatter" | "sparkline" | "donut" | "gauge">;
    series: Many<{ label: B<string>; values: Many<B<number>> }>;
    labels?: Many<B<string>>;
    title?: B<string>;
    unit?: B<string>;
    empty?: B<string>;
    loading?: B<boolean>;
  };
  stat: { label: B<string>; value: B<string>; change?: B<string>; tone?: B<Tone>; empty?: B<string>; loading?: B<boolean> };
  task: {
    items: Many<{ id: B<string>; label: B<string>; status: B<"pending" | "running" | "done" | "failed" | "cancelled"> }>;
    style?: B<"list" | "pipeline">;
    empty?: B<string>;
    loading?: B<boolean>;
  };
  button: { label: B<string>; action: B<string>; tone?: B<"default" | "primary" | "danger">; disabled?: B<boolean> };
  form: { fields: Many<FormField>; submit: B<string>; action?: B<string> };
  textarea: { name: B<string>; action: B<string>; label?: B<string>; placeholder?: B<string>; rows?: B<number>; value?: B<string> };
  question: { prompt: B<string>; choices?: Many<Labelled>; multi?: B<boolean>; free?: B<boolean>; default?: B<string>; deadline_ms?: B<number> };
  progress: { label: B<string>; done?: B<number>; total?: B<number> };
  image: { mime: B<string>; data: B<string>; alt: B<string>; title?: B<string>; w?: B<number>; h?: B<number> };
  raster: {
    w: B<number>;
    h: B<number>;
    cells: Many<B<number>>;
    alt: B<string>;
    labels?: B<{ rows?: string[]; cols?: string[] }>;
    legend?: Many<{ colour: B<number>; label: B<string> }>;
  };
  files: {
    files: Many<{ path: B<string>; status: B<"added" | "modified" | "deleted" | "renamed">; add?: B<number>; del?: B<number> }>;
    action?: B<string>;
    empty?: B<string>;
    loading?: B<boolean>;
  };
  diff: {
    path: B<string>;
    hunks?: Many<{
      old_start: B<number>;
      old_lines: B<number>;
      new_start: B<number>;
      new_lines: B<number>;
      lines: Many<{ kind: B<"context" | "add" | "remove">; text: B<string> }>;
    }>;
  };
  command: { line: B<string>; output?: B<string>; exit?: B<number>; status?: B<string> };
  custom: { kind: B<`${string}.${string}`>; props?: Record<string, unknown>; fallback?: Structure };
}

export type CatalogId = keyof CatalogProps;
/** What every node may carry. */
export interface CommonProps {
  key?: B<string>;
  weight?: B<number>;
  visible?: Condition;
}
/** One node of catalog id `K`. */
export type CatalogNodeOf<K extends CatalogId> = { type: K } & CatalogProps[K] & CommonProps;
/** Any node: what `ui.show({structure})` takes. */
export type Structure = { [K in CatalogId]: CatalogNodeOf<K> }[CatalogId];
/** Nodes: an array, or one per item of the data. */
export type Children = Structure[] | Each<Structure>;
type TableCell = B<string> | { text: B<string>; style?: B<TextStyle> };
type TableRow = Many<TableCell> | { key?: B<string>; cells: Many<TableCell> };
interface TreeNode {
  label: B<string>;
  id?: B<string>;
  expanded?: B<boolean>;
  children?: Many<TreeNode>;
}
interface FormField {
  name: B<string>;
  label?: B<string>;
  kind: B<{ t: "text" | "secret" | "number" | "bool" } | { t: "choice"; choices: { value: string; label: string }[] }>;
  required: B<boolean>;
  default?: unknown;
  placeholder?: B<string>;
  pattern?: B<string>;
  error?: B<string>;
  min?: B<number>;
  max?: B<number>;
  step?: B<number>;
  multi?: B<boolean>;
  style?: B<"select" | "radio" | "check" | "toggle">;
}

type Props<K extends CatalogId> = CatalogProps[K] & CommonProps;
type Build<K extends CatalogId> = (props: Props<K>) => CatalogNodeOf<K>;
type HoldsNodes<K extends "row" | "column" | "box" | "collapsible"> = (props: Omit<Props<K>, "children">, children?: Children) => CatalogNodeOf<K>;
interface PrimaryOf {
  text: "value";
  heading: "text";
  badge: "text";
  markdown: "value";
  divider: "label";
  code: "code";
}
type Primary<K extends keyof PrimaryOf> = {
  (value: CatalogProps[K][PrimaryOf[K] & keyof CatalogProps[K]], props?: Omit<Props<K>, PrimaryOf[K]>): CatalogNodeOf<K>;
  (props: Props<K>): CatalogNodeOf<K>;
};

/**
 * One builder per catalog id: `catalog.<id>(props)` is `{type: "<id>", ...props}`.
 * `row`, `column` and `box` also take `(children)` or `(props, children)`;
 * `collapsible` takes `(props, children)`. `text`, `heading`, `badge`,
 * `markdown`, `divider` and `code` take their main value first.
 */
export type Catalog = { [K in Exclude<CatalogId, "row" | "column" | "box" | "collapsible" | keyof PrimaryOf>]: Build<K> } & {
  [K in "row" | "column" | "box"]: ((children?: Children) => CatalogNodeOf<K>) & HoldsNodes<K>;
} & { collapsible: HoldsNodes<"collapsible"> } & { [K in keyof PrimaryOf]: Primary<K> } & { divider: () => CatalogNodeOf<"divider"> };
export const catalog: Catalog;

/** Bindings (decision 0092 §2): a value read from the data. No code runs. */
export const bind: {
  /** `{"$data": pointer, ...options}`; bare, it is also a truthiness condition. */
  data(pointer: Pointer, options?: { format?: Format } & Ops): DataBinding;
  /** `"${/ptr} text"` is already bound in any string; this names the intent and returns it. */
  fmt(template: string): string;
  /** One copy of `template` per item; pointers inside are relative to the item. */
  each<T>(pointer: Pointer, template: T | ((b: typeof bind) => T)): Each<T>;
  /** `then` while `condition` holds, else `otherwise` (absent: `null`). */
  when(condition: Condition, then: unknown, otherwise?: unknown): Binding;
  eq(pointer: Pointer, value: Json): DataBinding;
  ne(pointer: Pointer, value: Json): DataBinding;
  gt(pointer: Pointer, value: number | string): DataBinding;
  ge(pointer: Pointer, value: number | string): DataBinding;
  lt(pointer: Pointer, value: number | string): DataBinding;
  le(pointer: Pointer, value: number | string): DataBinding;
  in(pointer: Pointer, values: Json[]): DataBinding;
  /** Holds when the value is (`true`, the default) or is not empty. */
  empty(pointer: Pointer, is?: boolean): DataBinding;
  all(...conditions: Condition[]): Binding;
  any(...conditions: Condition[]): Binding;
};
