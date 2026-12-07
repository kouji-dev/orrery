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
  /** The desktop's session: the launcher id of the agent made in Run, or null for a shell (a CLI typed in a shell is not seen). */
  run?: string | null;
  /** The desktop's session: its branch as configured, or null. */
  branch?: string | null;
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

/** A `[[projects]]` of `config-ade.toml` (decision 0159 §7). */
export interface Project {
  name: string;
  path: string;
}

/** An `[[agents]]` of `config-ade.toml`: a saved agent. Its session id stays the app's; `session` says it has one. */
export interface SavedAgent {
  name: string;
  /** A `[[projects]]` name. */
  project?: string;
  /** A launcher's id: `claude`. */
  launcher: string;
  folder: string;
  /** Shown, not used. */
  branch?: string;
  /** It has a session its launcher's `resume` reopens. */
  session: boolean;
  /** Its folder is not there now. */
  missing: boolean;
  /** Its CLI's icon, from its launcher: one character and its brand's colour (`#rrggbb`); none when the launcher is not installed. */
  icon?: { glyph: string; color?: string };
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

/** Where a view goes: `[surface.<id>] place` in its `orrery.toml` (decisions 0142 §4, 0160 §6-§7). */
export type ViewPlace = "pane.left" | "pane.right" | "below" | "tab" | "footer" | "popup";

/** What `processes()` answers (decision 0160 §8). `cpu` is percent of one core since the last call, `memory` bytes. */
export interface Processes {
  /** The app and the node that hosts its terminals, added up; `frame` the ms the last frame took. */
  app: { pid: number; cpu: number; memory: number; frame: number };
  /** Each view the app draws, with the ms it last took. */
  views: { key: string; ext: string; title: string; frame: number }[];
  /** The node's terminals, each with every process it started, at any depth, flat. */
  agents: AgentProcess[];
  /** The processes the node started for extensions, by extension name. */
  extensions: ProcessRow[];
  /** Agents on another machine: named, not read. */
  remote: { name: string; machine: string }[];
}

export interface ProcessRow {
  name: string;
  pid: number;
  cpu: number;
  memory: number;
}

export interface AgentProcess extends ProcessRow {
  /** The node's terminal id. */
  terminal: string;
  children: ProcessRow[];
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
  projects(): Project[];
  savedAgents(): SavedAgent[];
  theme(): Theme;
  settings(): Readonly<Record<string, unknown>>;
  props(): Readonly<Record<string, unknown>>;

  run(name: string, args: string[]): Promise<Result<unknown>>;
  command(name: string, handler: (args: string[]) => void | Promise<void>): () => void;
  openTab(surface: string, props: Record<string, unknown>): Promise<Result<{ tab: string }>>;
  openUrl(url: string): Promise<Result<void>>;

  exec(cmd: string, args: string[], options: ExecOptions): Promise<Result<ExecResult>>;
  readTextFile(path: string): Promise<Result<string>>;
  readImage(path: string): Promise<Result<string>>;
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
/** The saved projects (`[[projects]]` of `config-ade.toml`), read again after an import. */
export const projects = (): Project[] => bridge().projects();
/**
 * The saved agents (`[[agents]]`). `run("agent.open", ["saved:<name>"])` opens one's tab at once, going on with its
 * session (add `"new"` for a new session in its folder); `run("new-agent", ["saved:<name>"])` opens New agent
 * filled in with it; `run("saved.remove", ["agent", name])` takes it out of the list (`"project"` for a project).
 */
export const savedAgents = (): SavedAgent[] => bridge().savedAgents();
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
/**
 * What Orrery runs on this computer (decision 0160 §8), read when asked. Needs `[requires] read = ["processes"]`;
 * without it the answer is refused with the line to add. Limits: `cpu` is since the previous call (0 on the first),
 * so read every few seconds, not every frame; a remote agent is named, its numbers are not read.
 */
export const processes = (): Promise<Result<Processes>> => run("processes") as Promise<Result<Processes>>;
/** Open one of this extension's surfaces as its own tab (a `popup` surface opens as the popup). */
export const openTab = (surface: string, props: Record<string, unknown> = {}): Promise<Result<{ tab: string }>> =>
  bridge().openTab(surface, props);
/**
 * Open a web or mail link in the person's browser or mail app. Needs `[requires] ui = ["links"]`; only `http`,
 * `https` and `mailto` open, anything else is refused. The terminal ADE (no window) refuses: copy the address instead.
 */
export const openUrl = (url: string): Promise<Result<void>> => bridge().openUrl(url);

// ── Machine (on the node of the focused agent's machine, checked against `[requires]`) ──

/** Run a program to its end (needs `[requires] spawn`). Not a terminal: output comes when it exits, capped at 4 MiB. */
export const exec = (cmd: string, args: string[] = [], options: ExecOptions = {}): Promise<Result<ExecResult>> =>
  bridge().exec(cmd, args, options);
/** Needs `[requires] read`. */
export const readTextFile = (path: string): Promise<Result<string>> => bridge().readTextFile(path);
/**
 * An image file as a `data:` URL, for nsh's `Image` (needs `[requires] read`, as `readTextFile`). Only png, jpg, jpeg,
 * gif, webp and svg (its name and first bytes must agree), up to 5 MiB: anything else fails with why.
 */
export const readImage = (path: string): Promise<Result<string>> => bridge().readImage(path);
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
