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

// ── Described actions (decision 0186) ───────────────────────────────────────

/** A field of an action's input or result: its JSON type, or that with a description and `optional`. */
export type ActionFieldType = "string" | "number" | "boolean" | "object" | "array";
export type ActionField = ActionFieldType | { type: ActionFieldType; description?: string; optional?: boolean };

/**
 * A command's descriptor, the shape of a tool's description. The same keys as `[action.<id>]` in `orrery.toml`; when
 * both describe one id they must agree, or the view's `command` is refused naming both lines.
 */
export interface Action {
  /** The command's name, as `run` names it: `review.comment` (`[action.comment]` of extension `review`). */
  id: string;
  title: string;
  /** One sentence on what it does, for a person and an agent. */
  description: string;
  /** Its input's fields; the app checks a call against them before the handler runs. */
  input?: Record<string, ActionField>;
  /** The result's fields; checked when given. */
  returns?: Record<string, ActionField>;
  /** `orrery command` lists, shows and runs it (decision 0188). Default false. */
  exposed?: boolean;
}

/** Who runs a described command: told to its handler. */
export interface Caller {
  kind: "extension" | "menu" | "palette" | "key" | "agent";
  /** The calling extension, for `extension`. */
  ext?: string;
  /** The session and the node, when there is one (an agent's call). */
  session?: string;
  node?: string;
}

// ── Named menus (decision 0190) ─────────────────────────────────────────────

/** An item another extension added (`[[menu]] on = "<extension>.<name>"`) to a menu this view published. */
export interface MenuItem {
  ext: string;
  /** Its extension's title, for "start it in Extensions". */
  extTitle: string;
  title: string;
  /** Draw it before the title: every item leads with an icon. */
  icon: string;
  /** The described action it runs, `<extension>.<id>`. */
  action: string;
  /** The input fields its action takes: the ones `run` fills from the subject. */
  input: string[];
  /** A fixed condition: a text field of the subject equal to it, or a path ending in `.<when>`. */
  when?: string | null;
  /** Its extension is turned off: draw it greyed with "stopped"; `run` is refused, saying how to start it. */
  stopped: boolean;
}

/** A menu this view published with `publishMenu`. */
export interface PublishedMenu {
  /** The items added to it whose `when` holds for `subject`, in the extensions' order; none until the app answers. Reactive. */
  items(subject?: Record<string, unknown>): MenuItem[];
  /** Runs `item` with the fields of `subject` its action takes, for a `menu` caller: its result, or why not. */
  run(item: MenuItem, subject: Record<string, unknown>): Promise<Result<unknown>>;
}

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

// ── Desk (decision 0184): the desktop app's folders, tabs and panes ─────────

/** A folder: a group of tabs, one of the top bar's tabs (decision 0167). */
export interface DeskFolder {
  id: string;
  name: string;
  /** The folder on its machine. */
  dir: string;
  machine: string;
  /** Its tabs' ids, in order. */
  tabs: string[];
}

/** A tab: one pane, or up to three in a row or a column. Outside a folder when `folder` is absent. */
export interface DeskTab {
  id: string;
  folder?: string;
  title: string;
  layout: "one" | "row" | "column";
  /** Its panes' ids, in order. */
  panes: string[];
  /** Shown in front. */
  active: boolean;
}

/** A pane of a tab: an extension's pane kind, or a session's terminal. Ids, kinds and titles only, never another pane's content. */
export interface DeskPane {
  id: string;
  tab: string;
  kind: string;
  title: string;
  icon?: string;
  /** A short mark on the pane's header, set by its view (`setBadge`). */
  badge?: string;
  /** The session the pane belongs to, when it is a session's terminal. */
  session?: string;
  items: PaneItem[];
  /** The item shown, when the pane holds items. */
  item?: string;
  focused: boolean;
}

/** A sub-tab of a pane (decision 0184 §3): the app draws its strip, the view draws the item shown. */
export interface PaneItem {
  id: string;
  title: string;
  icon?: string;
  /** Unsaved changes: the app asks before it closes the item. An extension cannot veto the close. */
  dirty?: boolean;
  props?: Record<string, unknown>;
}

/** A session: an agent's terminal, saved in a folder. */
export interface DeskSession {
  id: string;
  name: string;
  dir: string;
  machine: string;
  folder?: string;
  running: boolean;
  /** The launcher's id, when the session runs an agent. */
  agent?: string;
}

/** This view's own pane (`desk.pane()`): `state` is what it last saved, `shown` is false while the pane is not drawn. */
export type SelfPane = DeskPane & { state?: string; shown: boolean };

/** The desk as the shell posts it. `folder` and `tab` are the ids in front (null: none). Absent in the terminal app. */
export interface DeskState {
  folders: DeskFolder[];
  tabs: DeskTab[];
  panes: DeskPane[];
  sessions: DeskSession[];
  folder?: string | null;
  tab?: string | null;
}

/** The asks of the one `tabs` op (decision 0184 §5). Each answers `{ pane }` for the two opens, `{}` for the rest. */
export type TabsAsk = "openPane" | "openItem" | "closePane" | "focusPane" | "movePane" | "closeItem" | "showItem" | "setPane" | "updateItem";

/** Options of `desk.openPane`. */
export interface OpenPaneOptions {
  /** The props the pane's view starts with (its `props()`). */
  props?: Record<string, unknown>;
  /** `beside` adds the pane to the tab; `tab` gives it a tab of its own (a full tab or a column group does too). */
  where?: "beside" | "tab";
  /** The pane to sit beside, for `beside`. */
  of?: string;
  side?: "right" | "down";
  /** At most one pane of this kind in the tab, or in the folder. */
  once?: "tab" | "folder";
  /** The saved state the pane starts with (its `save`). */
  state?: string;
}

/** Options of `desk.openItem`. */
export interface OpenItemOptions {
  /** Where the pane is looked for: one per tab, or one per folder. */
  once?: "tab" | "folder";
  where?: "beside" | "tab";
  /** The pane to sit beside, when a new pane is opened. */
  of?: string;
}

/** What `desk.findPanes` filters by; every field given must match. */
export interface PaneQuery {
  kind?: string;
  tab?: string;
  folder?: string;
  session?: string;
}

/** What a view changes in its own pane (`desk.self`). Outside a pane every call is refused with the fix. */
export interface DeskSelf {
  /** Sets the pane's title. */
  setTitle(title: string): Promise<Result<void>>;
  /** Sets the pane's icon (a kit icon name). */
  setIcon(icon: string): Promise<Result<void>>;
  /** Sets the header's badge; `undefined` clears it. */
  setBadge(badge: string | undefined): Promise<Result<void>>;
  /** Saves the pane's state, kept in `[[tabs]]` and handed back on restore. Limit: one string, as given; no structure is read. */
  save(state: string): Promise<Result<void>>;
  /** The state last saved, or `undefined`. Reactive. */
  saved(): string | undefined;
  /** Changes one of the pane's items: its title, icon, or `dirty` (unsaved changes). A change, not a read. */
  updateItem(id: string, patch: { title?: string; icon?: string; dirty?: boolean }): Promise<Result<void>>;
  /** False while the pane is not drawn: stop the work. Reactive. */
  shown(): boolean;
}

/** The desk: folders, tabs, panes and sessions (reactive), and the calls that change them (each answers a `Result`). */
export interface Desk {
  /** Every folder, in order. Empty in the terminal app. */
  folders(): DeskFolder[];
  /** Every tab, or the tabs of one folder. */
  tabs(folder?: string): DeskTab[];
  /** Every pane, or the panes of one tab. */
  panes(tab?: string): DeskPane[];
  /** Every session, or the sessions of one folder. */
  sessions(folder?: string): DeskSession[];
  /** The folder with this id, or the one in front when no id is given. */
  folder(id?: string): DeskFolder | undefined;
  /** The tab with this id, or the one in front when no id is given. */
  tab(id?: string): DeskTab | undefined;
  /** This view's own pane when no id is given (`SelfPane`); any pane by id otherwise. Undefined outside a pane. */
  pane(): SelfPane | undefined;
  pane(id: string): DeskPane | undefined;
  /** The panes matching every field of `q`. */
  findPanes(q: PaneQuery): DeskPane[];
  /** The tab a pane is in. */
  tabOf(pane: string): DeskTab | undefined;
  /** The folder of a tab, a pane or a session id. Undefined when it has none. */
  folderOf(id: string): DeskFolder | undefined;
  /** The session a pane shows, when it is a session's terminal. */
  sessionOf(pane: string): DeskSession | undefined;
  /** Opens a pane of one of this extension's own kinds. Limit: another extension's kind is refused; open it through its command. */
  openPane(kind: string, opts?: OpenPaneOptions): Promise<Result<{ pane: string }>>;
  /** Finds the pane (by `once`) or opens it, then shows the item. */
  openItem(kind: string, item: PaneItem, opts?: OpenItemOptions): Promise<Result<{ pane: string }>>;
  /** Closes a pane and its items; a dirty item asks the person first. */
  closePane(pane: string): Promise<Result<void>>;
  /** Puts a pane in front, and its tab. */
  focusPane(pane: string): Promise<Result<void>>;
  /** Moves a pane to another tab; without `tab`, to a tab of its own. */
  movePane(pane: string, to?: { tab?: string }): Promise<Result<void>>;
  /** Closes one item of a pane; a dirty item asks the person first, and a view cannot veto it. */
  closeItem(pane: string, item: string): Promise<Result<void>>;
  /** Shows one item of a pane. */
  showItem(pane: string, item: string): Promise<Result<void>>;
  /** This view's own pane. */
  readonly self: DeskSelf;
}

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
  /** The desk as the shell last posted it; undefined in the terminal app. */
  desk(): DeskState | undefined;
  /** One ask of the `tabs` op. */
  tabsAsk(ask: TabsAsk, args: Record<string, unknown>): Promise<Result<unknown>>;

  /** `args` for a command with no descriptor, the input object for a described one. */
  run(name: string, args: string[] | Record<string, unknown>): Promise<Result<unknown>>;
  /** A name (no descriptor, the handler gets the args) or an `Action` (the handler gets the input and the caller). */
  command(what: string | Action, handler: (...a: any[]) => unknown): () => void;
  publishMenu(name: string, subject: Record<string, ActionField>): PublishedMenu;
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

/**
 * Run an app command by name, as the command list (`ctrl+space :`) does. A described command takes its input as an
 * object and resolves to its handler's result; a refused input names the field.
 */
export const run = (name: string, args: string[] | Record<string, unknown> = []): Promise<Result<unknown>> =>
  bridge().run(name, args);
/** Add a command to the command list. Returns a function that removes it. */
export function command(name: string, handler: (args: string[]) => void | Promise<void>): () => void;
/**
 * Add a described command (decision 0186): the app checks each call's input against `action.input`, passes it and
 * the caller to `handler`, and hands what it returns back to the caller. Returns a function that removes it.
 */
export function command<I extends Record<string, unknown> = Record<string, any>, R = unknown>(
  action: Action,
  handler: (input: I, caller: Caller) => R | Promise<R>,
): () => void;
export function command(what: string | Action, handler: (...a: any[]) => unknown): () => void {
  return bridge().command(what, handler);
}
/**
 * Publish this view's menu `name` as `<extension>.<name>` (decision 0190 §5), with its subject's fields (the typed
 * thing pressed, as `Action.input` types them), so other extensions add items to it with `[[menu]] on`. Draw what
 * `items(subject)` gives at the bottom of the menu, under one rule, icon then text; call `run(item, subject)` when
 * one is chosen. A menu not published cannot be added to. Limits: items come from the installed manifests when it
 * is published (publish again after an install to see new ones); an item whose action does not fit the subject is
 * left out and logged.
 */
export const publishMenu = (name: string, subject: Record<string, ActionField>): PublishedMenu =>
  bridge().publishMenu(name, subject);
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

// ── Desk ────────────────────────────────────────────────────────────────────

const EMPTY_DESK: DeskState = { folders: [], tabs: [], panes: [], sessions: [], folder: null, tab: null };
const desktop = (): DeskState => bridge().desk() ?? EMPTY_DESK;
/** This view's own pane, from the `__pane` the shell puts in its props. */
const ownPane = (): SelfPane | undefined => bridge().props().__pane as SelfPane | undefined;
const NOT_A_PANE: Refusal = { why: "this view is not a pane", fix: "declare it under [pane.<id>] in its orrery.toml" };
const ask = <T = void>(a: TabsAsk, args: Record<string, unknown>): Promise<Result<T>> =>
  bridge().tabsAsk(a, args) as Promise<Result<T>>;
/** Runs `call` with this view's pane id; refused outside a pane. */
function own<T>(call: (pane: string) => Promise<Result<T>>): Promise<Result<T>> {
  const id = ownPane()?.id;
  return id === undefined ? Promise.resolve<Result<T>>({ ok: false, refused: NOT_A_PANE }) : call(id);
}
function pane(): SelfPane | undefined;
function pane(id: string): DeskPane | undefined;
function pane(id?: string): DeskPane | SelfPane | undefined {
  return id === undefined ? ownPane() : desktop().panes.find((p) => p.id === id);
}

const self: DeskSelf = {
  setTitle: (title) => own((pane) => ask("setPane", { pane, title })),
  setIcon: (icon) => own((pane) => ask("setPane", { pane, icon })),
  setBadge: (badge) => own((pane) => ask("setPane", { pane, badge: badge ?? null })),
  save: (state) => own((pane) => ask("setPane", { pane, state })),
  saved: () => ownPane()?.state,
  updateItem: (item, patch) => own((pane) => ask("updateItem", { pane, item, ...patch })),
  shown: () => ownPane()?.shown ?? false,
};

export const desk: Desk = {
  folders: () => desktop().folders,
  tabs: (folder) => desktop().tabs.filter((t) => folder === undefined || t.folder === folder),
  panes: (tab) => desktop().panes.filter((p) => tab === undefined || p.tab === tab),
  sessions: (folder) => desktop().sessions.filter((s) => folder === undefined || s.folder === folder),
  folder: (id) => desktop().folders.find((f) => f.id === (id ?? desktop().folder)),
  tab: (id) => desktop().tabs.find((t) => t.id === (id ?? desktop().tab)),
  pane,
  findPanes: (q) => {
    const d = desktop();
    return d.panes.filter(
      (p) =>
        (q.kind === undefined || p.kind === q.kind) &&
        (q.tab === undefined || p.tab === q.tab) &&
        (q.session === undefined || p.session === q.session) &&
        (q.folder === undefined || d.tabs.find((t) => t.id === p.tab)?.folder === q.folder),
    );
  },
  tabOf: (id) => {
    const d = desktop();
    const tab = d.panes.find((p) => p.id === id)?.tab;
    return d.tabs.find((t) => t.id === tab);
  },
  folderOf: (id) => {
    const d = desktop();
    const tab = d.tabs.some((t) => t.id === id) ? id : d.panes.find((p) => p.id === id)?.tab;
    const folder = d.tabs.find((t) => t.id === tab)?.folder ?? d.sessions.find((s) => s.id === id)?.folder;
    return d.folders.find((f) => f.id === folder);
  },
  sessionOf: (id) => {
    const d = desktop();
    const session = d.panes.find((p) => p.id === id)?.session;
    return d.sessions.find((s) => s.id === session);
  },
  openPane: (kind, opts = {}) => ask<{ pane: string }>("openPane", { kind, ...opts }),
  openItem: (kind, item, opts = {}) => ask<{ pane: string }>("openItem", { kind, item, ...opts }),
  closePane: (id) => ask("closePane", { pane: id }),
  focusPane: (id) => ask("focusPane", { pane: id }),
  movePane: (id, to = {}) => ask("movePane", { pane: id, tab: to.tab }),
  closeItem: (id, item) => ask("closeItem", { pane: id, item }),
  showItem: (id, item) => ask("showItem", { pane: id, item }),
  self,
};
