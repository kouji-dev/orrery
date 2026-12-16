// `@getorrery/app/testing`: a double of the app's bridge, for testing a view's logic without the app or a node.
// It records every call, answers machine and extension calls from a table, simulates refusals, errors and
// watches, and holds the state a test sets.
//
//   const app = createDouble({ answers: { "exec git status --porcelain=v1 -z": execOk("") } }).install();
//   ...the code under test calls exec("git", [...]) from "@getorrery/app"...
//   expect(app.calls).toContainEqual({ fn: "exec", args: ["git", ["status", "--porcelain=v1", "-z"], {}] });

import {
  installBridge,
  type Agent,
  type AppBridge,
  type DeskState,
  type DirEntry,
  type ExecResult,
  type Machine,
  type Processes,
  type Project,
  type SavedAgent,
  type Result,
  type SelfPane,
  type Tab,
  type TabsAsk,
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
}

export interface DoubleOptions {
  /**
   * Answers by the call spelled out: `exec <cmd> <args joined by spaces>`, `read <path>`, `write <path>`,
   * `list <path>`, `watch <path>`, `call <method>`, `run <name>`, `openTab <surface>`, `openUrl <url>`. A machine or
   * extension call with no entry answers an error naming the missing key. `write`, `watch`, `run`,
   * `openTab` and `openUrl` answer ok when absent; `run processes` (what `processes()` reads) answers `noProcesses()`.
   * Desk asks: `openPane <kind>` and `openItem <kind>` answer `{ pane: "pane-<kind>" }` when absent; `closePane <pane>`,
   * `focusPane <pane>`, `movePane <pane>`, `closeItem <pane> <item>`, `showItem <pane> <item>`, `setPane <pane>` and
   * `updateItem <pane> <item>` answer ok when absent.
   */
  answers?: Record<string, Answer>;
  state?: Partial<DoubleState>;
}

export interface Double {
  /** The bridge, if a test wants to call it directly. */
  readonly bridge: AppBridge;
  /** Every call, in order. */
  readonly calls: RecordedCall[];
  /** Every `notify` text, in order. */
  readonly notices: string[];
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
  /** The live watches' paths. */
  watching(): string[];
  /** What `processes()` answers from now on: a value, or `refuse(...)` / `fail(...)`. */
  setProcesses(answer: Processes | Answer): void;
  /** Stand in for `props().__pane`: the pane this view is, or `undefined` for a view that is not a pane. */
  setSelf(pane: SelfPane | undefined): void;
}

/** An empty `processes()` answer: the app alone, nothing else running. */
export function noProcesses(): Processes {
  return { app: { pid: 0, cpu: 0, memory: 0, frame: 0 }, views: [], agents: [], extensions: [], remote: [] };
}

const LOCAL: Machine = { name: "local", local: true, connected: true };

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
    ...options.state,
  };
  const calls: RecordedCall[] = [];
  const notices: string[] = [];
  const writes: { path: string; text: string }[] = [];
  const sharedValues = new Map<string, unknown>();
  const commands = new Map<string, (args: string[]) => void | Promise<void>>();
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
      const opens = ask === "openPane" || ask === "openItem";
      const key = opens ? `${ask} ${args.kind}` : [ask, args.pane, args.item].filter((x) => x !== undefined).join(" ");
      return answer(key, () => (opens ? { pane: `pane-${args.kind}` } : {}));
    },

    async run(name, args) {
      record("run", name, args);
      return answer(`run ${name}`, () => (name === "processes" ? noProcesses() : null));
    },
    command(name, handler) {
      record("command", name);
      commands.set(name, handler);
      return () => void commands.delete(name);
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
    notify(text) {
      record("notify", text);
      notices.push(text);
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
    watching: () => [...watches].map((w) => w.path),
    setProcesses(a) {
      answers["run processes"] = a;
    },
    setSelf(pane) {
      state.props = { ...state.props, __pane: pane };
    },
  };
  return double;
}
