// `@getorrery/app`: what a view (harness decision 0142) calls, in the four groups of decision 0143.
// The bridge itself is built into the app (`orrery --ade`); this package forwards to it, so a view
// imports the same names in the app and in a test (where `@getorrery/app/testing` installs a double).
// The names are the extension API: invariant 10 (stable by rule) applies from their first release.

/** Why a machine call did not run, and what to do (invariant 11: a denial is a value, never a throw). */
export interface Refusal {
  why: string;
  fix: string;
}

/**
 * Every call that reaches a node answers with this, as the node's reply does on the wire:
 * `ok` with a value, `refused` by the extension's `[requires]` or the person's grant (nothing ran),
 * or `error` when it ran and failed, or the machine is not connected.
 */
export type Result<T> =
  | { ok: true; value: T }
  | { ok: false; refused: Refusal }
  | { ok: false; error: string; code?: string };

// ── State ───────────────────────────────────────────────────────────────────

export type AgentState = "running" | "exited" | "needs-you";

/** One agent tab's terminal (decision 0145). */
export interface Agent {
  /** The node's terminal id. */
  id: string;
  /** What the tab shows, as `claude · shop`. */
  name: string;
  command: string;
  args: string[];
  /** The folder it runs in, on its machine. */
  cwd: string;
  /** The machine it runs on: `local`, or a `[machines.<name>]` of `config-ade.toml`. */
  machine: string;
  state: AgentState;
  /** The exit code, once `exited`. */
  exit?: number;
}

/** One tab of the shell. */
export interface Tab {
  id: string;
  title: string;
  /** An agent's terminal, or a view placed as `tab`. */
  kind: "agent" | "view";
  /** The agent's id, when `kind` is `agent`. */
  agent?: string;
  /** `<extension>:<surface>`, when `kind` is `view`. */
  view?: string;
}

export interface Machine {
  /** `local`, or the name under `[machines.<name>]`. */
  name: string;
  local: boolean;
  connected: boolean;
  /** `user@host`, for a machine reached over SSH. */
  ssh?: string;
}

export interface Theme {
  name: string;
  dark: boolean;
  /** False with `NO_COLOR` or a terminal without colour: draw state with words and glyphs too. */
  colour: boolean;
}

// ── Machine ─────────────────────────────────────────────────────────────────

export interface ExecOptions {
  /** Where the command runs, on the machine. Default: the focused agent's folder. */
  cwd?: string;
}

export interface ExecResult {
  code: number;
  stdout: string;
  stderr: string;
  /** True when the output passed 4 MiB and was cut. */
  truncated: boolean;
}

export interface DirEntry {
  name: string;
  kind: "file" | "dir" | "link";
  size?: number;
}

/** Stops a watch. */
export type Unwatch = () => void;

// ── The bridge ──────────────────────────────────────────────────────────────

/** What the app (or the test double) provides. A view never implements it; it calls the functions below. */
export interface AppBridge {
  agents(): Agent[];
  tabs(): Tab[];
  focused(): Agent | undefined;
  machines(): Machine[];
  theme(): Theme;
  settings(): Readonly<Record<string, unknown>>;
  props(): Readonly<Record<string, unknown>>;

  run(name: string, args: string[]): Promise<Result<unknown>>;
  command(name: string, handler: (args: string[]) => void | Promise<void>): () => void;
  openTab(surface: string, props: Record<string, unknown>): Promise<Result<{ tab: string }>>;

  exec(cmd: string, args: string[], options: ExecOptions): Promise<Result<ExecResult>>;
  readTextFile(path: string): Promise<Result<string>>;
  writeTextFile(path: string, text: string): Promise<Result<null>>;
  listDir(path: string): Promise<Result<DirEntry[]>>;
  watch(path: string, onChange: (path: string) => void): Promise<Result<Unwatch>>;

  call(method: string, params: unknown): Promise<Result<unknown>>;
  shared(key: string): unknown;
  setShared(key: string, value: unknown): void;
  notify(text: string): void;
}

const KEY = Symbol.for("orrery.app.bridge");
type Holder = { [KEY]?: AppBridge };

/** The app installs its bridge here before it runs a view; the test double does the same. A view never calls it. */
export function installBridge(bridge: AppBridge | undefined): void {
  (globalThis as Holder)[KEY] = bridge;
}

function bridge(): AppBridge {
  const b = (globalThis as Holder)[KEY];
  if (!b) {
    throw new Error(
      "@getorrery/app runs inside the Orrery ADE (`orrery --ade`). In a test, install the double first: " +
        "`createDouble().install()` from @getorrery/app/testing.",
    );
  }
  return b;
}

// ── State (reactive: read inside a component or an effect, and it redraws when it changes) ──

/** Every agent tab's terminal, in tab order. */
export const agents = (): Agent[] => bridge().agents();
/** Every tab, in order. */
export const tabs = (): Tab[] => bridge().tabs();
/** The agent of the focused tab, or `undefined` when the focused tab is not an agent's. */
export const focused = (): Agent | undefined => bridge().focused();
/** This computer and every machine in `config-ade.toml`. */
export const machines = (): Machine[] => bridge().machines();
export const theme = (): Theme => bridge().theme();
/** This extension's settings, `[extensions.<id>]` in `config.toml`. */
export const settings = (): Readonly<Record<string, unknown>> => bridge().settings();
/** What `openTab(surface, props)` gave the tab that shows this view; `{}` for a view in its place. Reactive. */
export const props = (): Readonly<Record<string, unknown>> => bridge().props();

// ── Commands ────────────────────────────────────────────────────────────────

/** Run an app command by name, as the command list (`ctrl+space :`) does. */
export const run = (name: string, args: string[] = []): Promise<Result<unknown>> => bridge().run(name, args);
/** Add a command to the command list. Returns a function that removes it. */
export const command = (name: string, handler: (args: string[]) => void | Promise<void>): (() => void) =>
  bridge().command(name, handler);
/** Open one of this extension's surfaces as its own tab. */
export const openTab = (surface: string, props: Record<string, unknown> = {}): Promise<Result<{ tab: string }>> =>
  bridge().openTab(surface, props);

// ── Machine (on the node of the focused agent's machine, checked against `[requires]`) ──

/** Run a program to its end (needs `[requires] spawn`). Not a terminal: output comes when it exits, capped at 4 MiB. */
export const exec = (cmd: string, args: string[] = [], options: ExecOptions = {}): Promise<Result<ExecResult>> =>
  bridge().exec(cmd, args, options);
/** Needs `[requires] read`. */
export const readTextFile = (path: string): Promise<Result<string>> => bridge().readTextFile(path);
/** Needs `[requires] write`. */
export const writeTextFile = (path: string, text: string): Promise<Result<null>> => bridge().writeTextFile(path, text);
/** Needs `[requires] read`. */
export const listDir = (path: string): Promise<Result<DirEntry[]>> => bridge().listDir(path);
/** Tell when something under `path` changes (needs `[requires] read`). Says that, not what: read again. */
export const watch = (path: string, onChange: (path: string) => void): Promise<Result<Unwatch>> =>
  bridge().watch(path, onChange);

// ── Extension ───────────────────────────────────────────────────────────────

/** Call this extension's own process (when it has one), over the host's JSON-RPC. */
export const call = (method: string, params: unknown = {}): Promise<Result<unknown>> => bridge().call(method, params);
/** A value every view of this extension sees (reactive). */
export const shared = <T = unknown>(key: string): T | undefined => bridge().shared(key) as T | undefined;
export const setShared = (key: string, value: unknown): void => bridge().setShared(key, value);
/** A short notice in the key bar. */
export const notify = (text: string): void => bridge().notify(text);
