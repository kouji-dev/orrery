// `@getorrery/app/testing`: a double of the app's bridge, for testing a view's logic without the app or a node.
// It records every call, answers machine and extension calls from a table, simulates refusals, errors and
// watches, and holds the state a test sets.
//
//   const app = createDouble({ answers: { "exec git status --porcelain=v1 -z": execOk("") } }).install();
//   ...the code under test calls exec("git", [...]) from "@getorrery/app"...
//   expect(app.calls).toContainEqual({ fn: "exec", args: ["git", ["status", "--porcelain=v1", "-z"], {}] });

import {
  installBridge,
  LOCAL_MACHINE,
  type Action,
  type ActionField,
  type Agent,
  type Caller,
  type AppBridge,
  type DeskState,
  type DirEntry,
  type ExecResult,
  type Machine,
  type Mark,
  type MenuItem,
  type Processes,
  type Project,
  type SavedAgent,
  type NoticeAction,
  type NotifyOptions,
  type PaneStatus,
  type Place,
  type Result,
  type SelfPane,
  type Tab,
  type TabsAsk,
  type TextPart,
  type Theme,
  type Unwatch,
} from "./index";

/** One answer in the table: a value, or `refuse(...)` / `fail(...)`. */
export type Answer = unknown;

const REFUSED = Symbol("refused");
const FAILED = Symbol("failed");
type Marked = { [REFUSED]?: { why: string; fix: string }; [FAILED]?: { error: string; code?: string } };

/** Answer a call with a refusal, as the node does for anything `[requires]` does not declare. */
export function refuse(why: string, fix: string): Answer {
  return { [REFUSED]: { why, fix } };
}
/** Answer a call with an error: it ran and failed, or the machine is not connected. */
export function fail(error: string, code?: string): Answer {
  return { [FAILED]: { error, code } };
}
/** An `exec` answer. */
export function execOk(stdout: string, code = 0, stderr = ""): ExecResult {
  return { code, stdout, stderr, truncated: false };
}

export interface RecordedCall {
  fn: keyof AppBridge;
  args: unknown[];
}

export interface DoubleState {
  agents: Agent[];
  tabs: Tab[];
  focused: Agent | undefined;
  machines: Machine[];
  projects: Project[];
  savedAgents: SavedAgent[];
  theme: Theme;
  settings: Record<string, unknown>;
  props: Record<string, unknown>;
  /** The desk; absent, as in the terminal app, unless a test sets it. */
  desk?: DeskState;
  /** What `threads.of` lists, by the session's `sessionId`. A `threads.write` adds one. */
  threads: Record<string, Mark[]>;
}

export interface DoubleOptions {
  /**
   * Answers by the call spelled out: `exec <cmd> <args joined by spaces>`, `read <path>`, `part <path> <from>`, `write <path>`,
   * `list <path>`, `watch <path>`, `call <method>`, `run <name>`, `openTab <surface>`, `openUrl <url>`. A machine or
   * extension call with no entry answers an error naming the missing key. `write`, `watch`, `run`,
   * `openTab` and `openUrl` answer ok when absent; `run processes` (what `processes()` reads) answers `noProcesses()`.
   * Desk asks: `openPane <kind>` and `openItem <kind>` answer `{ pane: "pane-<kind>" }` when absent, `openFolder <kind>`
   * `{ folder: "folder-<kind>", pane: "pane-<kind>" }`; `closePane <pane>`,
   * `focusPane <pane>`, `movePane <pane>`, `closeItem <pane> <item>`, `showItem <pane> <item>`, `setPane <pane>` and
   * `updateItem <pane> <item>` answer ok when absent. `menu <name>`: the items `publishMenu(name)` lists (none when
   * absent); running one runs its described action when the double holds it, else answers `run <action>`.
   * `setStored <key>` and `closeSelf` answer ok when absent; `worktreePath <top> <branch>` answers an error.
   * `threads.write`: `null` when the person closes the box; absent, a comment "Comment" by the person is added to the
   * session's threads. `threads.open` answers ok when absent. Both need a session in `state.desk`, as in the app.
   * `threads.picture <path>` answers an error when absent.
   */
  answers?: Record<string, Answer>;
  state?: Partial<DoubleState>;
  /** What `stored(key)` reads at the start, as a previous run left it. */
  stored?: Record<string, unknown>;
}

export interface Double {
  /** The bridge, if a test wants to call it directly. */
  readonly bridge: AppBridge;
  /** Every call, in order. */
  readonly calls: RecordedCall[];
  /** Every `notify` text, in order. */
  readonly notices: string[];
  /** Every `desk.self.status` the view set, in order. */
  readonly statuses: PaneStatus[];
  /**
   * Press the last notice's action, as the footer does: its `run` is called once and what it returns is answered.
   * False when the last notice has none, or it was pressed already.
   */
  pressAction(): Promise<false | { value: unknown }>;
  /** Every `writeTextFile`, in order. */
  readonly writes: { path: string; text: string }[];
  /** The table; change it between steps of a test. */
  readonly answers: Record<string, Answer>;
  /** Make this the bridge `@getorrery/app` forwards to. */
  install(): Double;
  /** Remove it again. */
  uninstall(): void;
  setState(state: Partial<DoubleState>): void;
  /** Fire every live watch whose path is `path` or a folder above it, as the node's `view.changed` does. */
  change(path: string): void;
  /** Run a command a view added with `command(...)`. False when none has that name. */
  runCommand(name: string, args?: string[]): Promise<boolean>;
  /**
   * Run a described command a view added with `command(action, handler)`, as the app does: the input checked against
   * `action.input` (a refusal names the field), the handler given the input and `caller`, its result answered.
   */
  runAction(name: string, input?: Record<string, unknown>, caller?: Caller): Promise<Result<unknown>>;
  /** The live watches' paths. */
  watching(): string[];
  /** What `processes()` answers from now on: a value, or `refuse(...)` / `fail(...)`. */
  setProcesses(answer: Processes | Answer): void;
  /** Stand in for `props().__pane`: the pane this view is, or `undefined` for a view that is not a pane. */
  setSelf(pane: SelfPane | undefined): void;
  /** Stand in for the host saying whether this view is shown (`props().__shown`, what `desk.self.shown()` reads). */
  setShown(shown: boolean): void;
}

/** An empty `processes()` answer: the app alone, nothing else running. */
export function noProcesses(): Processes {
  return { app: { pid: 0, cpu: 0, memory: 0, frame: 0 }, views: [], agents: [], extensions: [], remote: [] };
}

const LOCAL: Machine = { name: LOCAL_MACHINE, local: true, connected: true };

export function createDouble(options: DoubleOptions = {}): Double {
  const answers: Record<string, Answer> = { ...options.answers };
  const state: DoubleState = {
    agents: [],
    tabs: [],
    focused: undefined,
    machines: [LOCAL],
    projects: [],
    savedAgents: [],
    theme: { name: "graphite", dark: true, colour: true },
    settings: {},
    props: {},
    threads: {},
    ...options.state,
  };
  const calls: RecordedCall[] = [];
  const notices: string[] = [];
  const statuses: PaneStatus[] = [];
  let lastAction: NoticeAction | undefined;
  const writes: { path: string; text: string }[] = [];
  const sharedValues = new Map<string, unknown>();
  const storedValues = new Map<string, unknown>(Object.entries(options.stored ?? {}));
  const commands = new Map<string, (args: string[]) => void | Promise<void>>();
  const actions = new Map<string, { action: Action; handler: (input: any, caller: Caller) => unknown }>();

  async function runAction(name: string, input: unknown, caller: Caller): Promise<Result<unknown>> {
    const found = actions.get(name);
    if (!found) return { ok: false, refused: { why: `no action \`${name}\``, fix: "add it with command(action, handler) first" } };
    const wrong = misfit(found.action.input ?? {}, input);
    if (wrong) {
      const [field, wants] = wrong;
      return { ok: false, refused: { why: `\`${name}\`: its input \`${field}\` wants ${wants}`, fix: `pass the input as \`${name}\` describes it` } };
    }
    try {
      return { ok: true, value: (await found.handler(input ?? {}, caller)) ?? null };
    } catch (e) {
      return { ok: false, error: e instanceof Error ? e.message : String(e) };
    }
  }
  const watches = new Set<{ path: string; onChange: (path: string) => void }>();

  const record = (fn: keyof AppBridge, ...args: unknown[]) => void calls.push({ fn, args });

  function answer<T>(key: string, absent?: () => T): Result<T> {
    if (!(key in answers)) {
      if (absent) return { ok: true, value: absent() };
      return { ok: false, error: `the test double has no answer for \`${key}\`: add it to \`answers\`` };
    }
    const a = answers[key] as Marked;
    if (a && typeof a === "object" && a[REFUSED]) return { ok: false, refused: a[REFUSED] };
    if (a && typeof a === "object" && a[FAILED]) {
      const { error, code } = a[FAILED];
      return code === undefined ? { ok: false, error } : { ok: false, error, code };
    }
    return { ok: true, value: a as T };
  }

  const bridge: AppBridge = {
    agents: () => state.agents,
    tabs: () => state.tabs,
    focused: () => state.focused,
    machines: () => state.machines,
    projects: () => state.projects,
    savedAgents: () => state.savedAgents,
    theme: () => state.theme,
    settings: () => state.settings,
    props: () => state.props,
    desk: () => state.desk,
    async tabsAsk(ask, args) {
      record("tabsAsk", ask, args);
      const opens = ask === "openPane" || ask === "openItem" || ask === "openFolder";
      const key = opens ? `${ask} ${args.kind}` : [ask, args.pane, args.item].filter((x) => x !== undefined).join(" ");
      return answer(key, () => (opens ? { ...(ask === "openFolder" ? { folder: `folder-${args.kind}` } : {}), pane: `pane-${args.kind}` } : {}));
    },

    async run(name, args) {
      record("run", name, args);
      // A described command this double holds answers as the app would; `run <name>` in the table still wins.
      if (!(`run ${name}` in answers) && actions.has(name)) return runAction(name, Array.isArray(args) ? {} : args, { kind: "extension" });
      return answer(`run ${name}`, () => (name === "processes" ? noProcesses() : null));
    },
    command(what, handler) {
      const name = typeof what === "string" ? what : what.id;
      if (typeof what === "string") {
        record("command", name);
        commands.set(name, handler as (args: string[]) => void | Promise<void>);
      } else {
        record("command", name, what);
        actions.set(name, { action: what, handler });
      }
      return () => void (commands.delete(name), actions.delete(name));
    },
    publishMenu(name, subject) {
      record("publishMenu", name, subject);
      const listed = answer<MenuItem[]>(`menu ${name}`, () => []);
      const holds = (w: string | null | undefined, s: Record<string, unknown>) =>
        !w || Object.values(s).some((v) => typeof v === "string" && (v === w || v.toLowerCase().endsWith(`.${w.toLowerCase()}`)));
      return {
        items: (s = {}) => (listed.ok ? listed.value : []).filter((i) => holds(i.when, s)),
        async run(item, s) {
          const input = Object.fromEntries(item.input.filter((k) => s[k] !== undefined).map((k) => [k, s[k]]));
          record("publishMenu", name, "run", item.action, input);
          if (item.stopped) return { ok: false, refused: { why: `${item.extTitle} is turned off`, fix: "turn it on in Extensions, then try again" } };
          return actions.has(item.action) ? runAction(item.action, input, { kind: "menu" }) : answer(`run ${item.action}`, () => null);
        },
      };
    },
    async openTab(surface, props) {
      record("openTab", surface, props);
      return answer(`openTab ${surface}`, () => ({ tab: `tab-${surface}` }));
    },
    async openUrl(url) {
      record("openUrl", url);
      return answer<void>(`openUrl ${url}`, () => undefined);
    },

    async exec(cmd, args, opts) {
      record("exec", cmd, args, opts);
      return answer<ExecResult>(["exec", cmd, ...args].join(" "));
    },
    async readTextFile(path) {
      record("readTextFile", path);
      return answer<string>(`read ${path}`);
    },
    async readTextPart(path, from) {
      record("readTextPart", path, from);
      return answer<TextPart>(`part ${path} ${from}`);
    },
    async readImage(path) {
      record("readImage", path);
      return answer<string>(`image ${path}`);
    },
    async writeTextFile(path, text) {
      record("writeTextFile", path, text);
      const r = answer<null>(`write ${path}`, () => null);
      if (r.ok) writes.push({ path, text });
      return r;
    },
    async listDir(path) {
      record("listDir", path);
      return answer<DirEntry[]>(`list ${path}`);
    },
    async watch(path, onChange) {
      record("watch", path);
      const r = answer<null>(`watch ${path}`, () => null);
      if (!r.ok) return r;
      const w = { path, onChange };
      watches.add(w);
      const unwatch: Unwatch = () => void watches.delete(w);
      return { ok: true, value: unwatch };
    },

    async call(method, params) {
      record("call", method, params);
      return answer(`call ${method}`);
    },
    shared: (key) => sharedValues.get(key),
    setShared(key, value) {
      record("setShared", key, value);
      sharedValues.set(key, value);
    },
    stored: (key) => storedValues.get(key),
    async setStored(key, value) {
      record("setStored", key, value);
      const r = answer<void>(`setStored ${key}`, () => undefined);
      if (r.ok) value === null ? storedValues.delete(key) : storedValues.set(key, value);
      return r;
    },
    notify(text: string, options?: NotifyOptions) {
      if (options?.action) record("notify", text, { action: options.action.label });
      else record("notify", text);
      notices.push(text);
      lastAction = options?.action;
    },
    async status(st: PaneStatus) {
      record("status", st);
      const r = answer<void>("status", () => undefined);
      if (r.ok) statuses.push(st);
      return r;
    },
    async closeSelf() {
      record("closeSelf");
      return answer<void>("closeSelf", () => undefined);
    },
    async worktreePath(top, branch) {
      record("worktreePath", top, branch);
      return answer<string>(`worktreePath ${top} ${branch}`);
    },
    threadsOf: (session) => state.threads[session] ?? [],
    async threadsAsk(ask, args) {
      record("threadsAsk", ask, args);
      if (ask === "open") return answer<void>("threads.open", () => undefined);
      if (ask === "picture") return answer(`threads.picture ${args.path}`);
      return answer("threads.write", () => {
        const session = String(args.session);
        const had = state.threads[session] ?? [];
        const thread = `thread-${had.length + 1}`;
        const by = { kind: "person", label: "You", face: "YO", tone: 0 } as const;
        state.threads = { ...state.threads, [session]: [...had, { thread, place: args.place as Place, state: "open", comments: 1, toSend: 1, by, words: [{ by, at: Date.now(), text: "Comment", sent: false }] }] };
        return { thread };
      });
    },
  };

  const under = (parent: string, path: string) => {
    const p = parent.replace(/[\\/]+$/, "");
    return path === p || path.startsWith(`${p}/`) || path.startsWith(`${p}\\`);
  };

  const double: Double = {
    bridge,
    calls,
    notices,
    statuses,
    async pressAction() {
      const a = lastAction;
      lastAction = undefined;
      return a ? { value: await a.run() } : false;
    },
    writes,
    answers,
    install() {
      installBridge(bridge);
      return double;
    },
    uninstall() {
      installBridge(undefined);
    },
    setState(next) {
      Object.assign(state, next);
    },
    change(path) {
      for (const w of [...watches]) if (under(w.path, path)) w.onChange(path);
    },
    async runCommand(name, args = []) {
      const h = commands.get(name);
      if (!h) return false;
      await h(args);
      return true;
    },
    runAction: (name, input = {}, caller = { kind: "extension" }) => runAction(name, input, caller),
    watching: () => [...watches].map((w) => w.path),
    setProcesses(a) {
      answers["run processes"] = a;
    },
    setSelf(pane) {
      state.props = { ...state.props, __pane: pane };
    },
    setShown(shown) {
      state.props = { ...state.props, __shown: shown };
    },
  };
  return double;
}

/** The first field of `input` that does not fit `fields` and what it wants, as the app checks it; none when it fits. */
function misfit(fields: Record<string, ActionField>, input: unknown): [string, string] | undefined {
  if (input !== undefined && input !== null && (typeof input !== "object" || Array.isArray(input))) return ["", "an object of fields"];
  const o = (input ?? {}) as Record<string, unknown>;
  const kind = (v: unknown) => (Array.isArray(v) ? "array" : typeof v);
  for (const [name, f] of Object.entries(fields)) {
    const { type, optional } = typeof f === "string" ? { type: f, optional: false } : { type: f.type, optional: !!f.optional };
    const v = o[name];
    if (v === undefined || v === null) {
      if (!optional) return [name, `a ${type}, and it is missing`];
    } else if (kind(v) !== type) return [name, `a ${type}, not ${kind(v)}`];
  }
  const extra = Object.keys(o).find((k) => !(k in fields));
  return extra === undefined ? undefined : [extra, "no such field"];
}
