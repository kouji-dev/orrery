// `@getorrery/app`: what a view (harness decision 0142) calls, in the four groups of decision 0143.
// The bridge itself is built into Orrery Desktop; this package forwards to it, so a view
// imports the same names in the app and in a test (where `@getorrery/app/testing` installs a double).
// The names are the extension API: invariant 10 (stable by rule) applies from their first release.

import { findPlace, placeIn, type FilePlace, type Found, type Place } from "./places";
export type { FilePlace, Found, OwnPlace, PicturePlace, Place } from "./places";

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
  /** The node checked that the call comes from `session`. Without it `session` is the caller's own word. */
  proved?: boolean;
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

/** The local machine's name in `Agent.machine` and `Machine.name`; another machine goes by its `[machines.<name>]`. */
export const LOCAL_MACHINE = "local";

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
  /** Where the command runs, on the machine. Default: the folder of `focused()`. */
  cwd?: string;
}

export interface ExecResult {
  code: number;
  stdout: string;
  stderr: string;
  /** True when the output passed 4 MiB and was cut. */
  truncated: boolean;
}

/** A part of a text file, as `readTextPart` answers it. */
export interface TextPart {
  text: string;
  /** The bytes it holds, from `from` up to, not with, `to`: the next part starts at `to`, none when `to` is `size`. */
  from: number;
  to: number;
  /** The file's size in bytes and when it was written (ms since 1970), as this part was read: another one in the next part means the file changed. */
  size: number;
  modified: number;
  /** Not UTF-8: its bad bytes read as U+FFFD. */
  lossy?: boolean;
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
  /** The pane kind (`<extension>:<pane>`) that fills it, for an extension's folder (decision 0215): it holds no session. */
  view?: string;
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

/** A sub-tab of a pane (decision 0184 §3): the app draws its strip, the view draws the item shown (a file of the
 *  Files pane may be drawn by a viewer instead: `SelfPane.drawnBy`). */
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
  /** The session's name today: it changes with a rename. Use `sessionId` to keep hold of a session. */
  id: string;
  /** The id that stays through a rename and a restart; what the `orrery.session.*` actions take. */
  sessionId?: string;
  name: string;
  dir: string;
  machine: string;
  folder?: string;
  running: boolean;
  /** The launcher's id, when the session runs an agent. */
  agent?: string;
}

/**
 * The button of this view's pane as its view sets it (`desk.self.status`), one at a time: `{ count }` (a whole
 * number; 0 shows nothing, over 99 reads 99+), `{ loading: true }` (a ring after 300 ms; the last count comes back
 * with the next count), `{ failed: "why" }` (the count in the error colour, `why` its tooltip; up to 200
 * characters), or `null` (nothing). Anything else is refused.
 */
export type PaneStatus = { count: number } | { loading: true } | { failed: string } | null;

/** A notice's one action (`notify(text, { action })`): its label on the footer's button (1 to 24 characters), and
 *  what a press runs in this view. A string it returns (or resolves to) is said in the footer in place of the line. */
export interface NoticeAction {
  label: string;
  run: () => unknown;
}

/** Options of `notify`. */
export interface NotifyOptions {
  action?: NoticeAction;
}

/**
 * This view's own pane (`desk.pane()`): `state` is what it last saved, `shown` is false while the pane is not drawn.
 * `drawnBy` is the viewer (`<extension>:<pane>`) that draws the item shown in this view's place: do no work for it.
 */
export type SelfPane = DeskPane & { state?: string; shown: boolean; drawnBy?: string };

/** The file a viewer shows (`[opens]` in its `orrery.toml`), as `props().file`: another file, or `at`, is a new ask. */
export interface ViewedFile {
  path: string;
  /** The folder its name is shown inside. */
  root?: string;
  /** The line to bring into view, from 1. */
  line?: number;
  /** When it was asked: the same file and line asked again are shown again. */
  at?: number;
}

/** The desk as the shell posts it. `folder` and `tab` are the ids in front (null: none). Absent in the terminal app. */
export interface DeskState {
  folders: DeskFolder[];
  tabs: DeskTab[];
  panes: DeskPane[];
  sessions: DeskSession[];
  folder?: string | null;
  tab?: string | null;
}

/** The asks of the one `tabs` op (decision 0184 §5). Each answers `{ pane }` for `openPane` and `openItem`, `{ folder, pane }` for `openFolder`, `{}` for the rest. */
export type TabsAsk = "openPane" | "openItem" | "openFolder" | "closePane" | "focusPane" | "movePane" | "closeItem" | "showItem" | "setPane" | "updateItem";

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

/** Options of `desk.openFolder`. */
export interface OpenFolderOptions {
  /** The folder's name: cut at 64 characters, a number added when it is taken. Default: the pane kind's title. */
  title?: string;
  /** The saved state its pane starts with (its `save`). */
  state?: string;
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
  /**
   * False while this view is not drawn: stop the work, and read again when it is true. Every view has it, a pane's
   * and a `[surface.*]`'s (tab, sidebar, footer): not shown while its place is not on screen or the window is
   * minimized or hidden. Reactive. Outside a pane it is the one `desk.self` call that is not refused.
   */
  shown(): boolean;
  /**
   * Sets the state of this view's button in the pane strip and the pane switcher (`PaneStatus`): a pane's and a
   * `[surface.*]`'s alike, never another's. Hidden while the view is shown, except loading; `loading` left on 30 s
   * reads as failed, "no answer". A bad value is refused and nothing changes.
   */
  status(state: PaneStatus): Promise<Result<void>>;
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
  /**
   * Makes a folder this extension's `[app.folder]` pane fills (decision 0215), behind what is in front; the footer says
   * so with Open and Undo. Without `many = true` it answers the folder there is. Limits: 12 for one extension; the
   * person alone closes, renames or deletes one. An app before decision 0215 has no `openFolder`: look before you call.
   */
  openFolder(kind: string, opts?: OpenFolderOptions): Promise<Result<{ folder: string; pane: string }>>;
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

// ── Threads (decision 0217): comments that stay with a session until the person resolves them ──

/** Who wrote a comment, as the app draws it: `face` two letters or a glyph, `tone` 0 (you: the accent) to 4. */
export interface MarkBy {
  kind: "person" | "agent" | "extension";
  label: string;
  face: string;
  tone: 0 | 1 | 2 | 3 | 4;
}
/** One comment's words. `at`: milliseconds since 1970; `text` is Markdown, an agent's is plain text. */
export interface MarkWords {
  by: MarkBy;
  at: number;
  text: string;
  sent: boolean;
  /** An agent says it did what was asked. Its word: the thread stays open until the person resolves it. */
  done?: true;
}
/**
 * A thread as a view sees it. `words` is there when the view's extension may read the workspace, or when the place is
 * its own `at`; any other view gets the places and the counts.
 */
export interface Mark {
  thread: string;
  place: Place;
  state: "open" | "resolved";
  comments: number;
  /** How many of them the session's agent has not been sent. */
  toSend: number;
  /** Who began it: the circle's colour. */
  by: MarkBy;
  words?: MarkWords[];
}
/** Where a press was, in the view's points: the event of an `onPress` as it is, or a point of your own. */
export interface PressAt {
  x?: number;
  y?: number;
  pagePosition?: { x: number; y: number };
}
/** A picture to comment on, as the person sees it: a photo whose EXIF turns it comes upright, and percents are of that. */
export interface Picture {
  /** What a place names (`PicturePlace.picture.id`): another one as soon as the file changes. */
  id: string;
  /** A `data:` URL. */
  src: string;
  /** In pixels. */
  width: number;
  height: number;
  /** What the places on it name it by (`PicturePlace.file`), from the top of the session's repository; none for a `kept` one. */
  file?: string;
  /** The app's own copy of a picture that was commented on, not the file: it never changes, and `watch` refuses it. */
  kept: boolean;
  /** The `sessionId` its comments go to. */
  session: string;
}

/**
 * The comments of a session, from any view. The app draws the box, the list, Resolve and Send, and keeps the words; a
 * view says where a comment is and draws the circle there (`ThreadMark`, `ThreadNote` of the kit). Nothing here writes
 * words, resolves or sends: only the person does, in the app's card.
 *
 * `session` is a `DeskSession.sessionId` or an `Agent.id`; left out, the session `followed()` names.
 * An app before decision 0217 has no `threads`: `import * as app from "@getorrery/app"` and look before you call.
 */
export interface Threads {
  /** The session's threads, resolved ones too. Reactive; asked once, then the app says what changed. Empty with no session. */
  of(session?: string): Mark[];
  /** Opens the app's box at the press, for the person to write in. `null`: closed with nothing written. */
  write(place: Place, at?: PressAt, session?: string): Promise<Result<{ thread: string } | null>>;
  /** Shows a thread's card at the press, where it is read, answered and resolved; with no thread, the session's list. */
  open(thread?: string, at?: PressAt, session?: string): Promise<Result<void>>;
  /**
   * The png or jpg at `path`, to comment on a spot of it: `write({ file, picture: { id, x, y } })`. `path` is absolute, in
   * the session's folder, or the one the app handed to `open-picture`. Needs `[requires] read`. Refused for any other
   * kind, over 5 MB or 40 million pixels, and for a session of another computer. An app before decision 0227 has none:
   * look before you call.
   */
  picture(path: string, session?: string): Promise<Result<Picture>>;
  /** Where a place stands in `text` now, or null when it cannot be told: gone, or there twice. Pure. */
  find(place: Place, text: string): Found | null;
  /** The place of `lines` (from 1, both ends in) of `file`, whose text is `text`, with what `find` needs later. Pure. */
  place(file: string, text: string, lines: [number, number], side?: "new" | "old"): FilePlace;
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
  readTextPart(path: string, from: number): Promise<Result<TextPart>>;
  readImage(path: string): Promise<Result<string>>;
  writeTextFile(path: string, text: string): Promise<Result<null>>;
  listDir(path: string): Promise<Result<DirEntry[]>>;
  watch(path: string, onChange: (path: string) => void): Promise<Result<Unwatch>>;

  call(method: string, params: unknown): Promise<Result<unknown>>;
  shared(key: string): unknown;
  setShared(key: string, value: unknown): void;
  stored(key: string): unknown;
  setStored(key: string, value: unknown): Promise<Result<void>>;
  notify(text: string, options?: NotifyOptions): void;
  /** `desk.self.status`: the host keys it by the calling view. */
  status(state: PaneStatus): Promise<Result<void>>;
  closeSelf(): Promise<Result<void>>;
  worktreePath(top: string, branch: string): Promise<Result<string>>;
  /** The threads of the session with this lasting id. Reactive. */
  threadsOf(session: string): Mark[];
  /** One ask of the `threads` op; `args.session` is always there, but for a `picture` asked with no session open. */
  threadsAsk(ask: "write" | "open" | "picture", args: Record<string, unknown>): Promise<Result<unknown>>;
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
      "@getorrery/app runs inside Orrery Desktop. In a test, install the double first: " +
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
/**
 * The agent this view is on, or `undefined`: a pane's, a tab's and a dialog's own (none once its session is gone), else the
 * focused tab's. Machine calls run on its machine.
 */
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
/** What `openTab(surface, props)` gave the tab that shows this view; `{}` for a view in its place. A viewer's file is
 *  `props().file` (`ViewedFile`). Reactive. */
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

// ── Machine (on the node of the machine of `focused()`, checked against `[requires]`) ──

/** Run a program to its end (needs `[requires] spawn`). Not a terminal: output comes when it exits, capped at 4 MiB. */
export const exec = (cmd: string, args: string[] = [], options: ExecOptions = {}): Promise<Result<ExecResult>> =>
  bridge().exec(cmd, args, options);
/** Needs `[requires] read`. Up to 4 MiB: over it, `readTextPart`. */
export const readTextFile = (path: string): Promise<Result<string>> => bridge().readTextFile(path);
/**
 * The part of a text file of any size that starts at byte `from`: at most 4 MiB, ended after its last line end (at a
 * whole character when it holds none), so the parts read one after the other, each from the last one's `to`, join to
 * the file. Past the end the text is empty. Needs `[requires] read`. A machine whose Orrery is older answers
 * `code: "unsupported"`; an app older than it has no `readTextPart`.
 */
export const readTextPart = (path: string, from: number): Promise<Result<TextPart>> => bridge().readTextPart(path, from);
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
/**
 * A value this extension kept with `setStored`, across restarts (reactive; every view of the extension sees it).
 * Limits: 64 KB per extension in all; never another extension's.
 */
export const stored = <T = unknown>(key: string): T | undefined => bridge().stored(key) as T | undefined;
/** Keep `value` (JSON) under `key` across restarts; `null` removes it. Refused, nothing kept, past 64 KB. */
export const setStored = (key: string, value: unknown): Promise<Result<void>> => bridge().setStored(key, value);
/**
 * A short notice in the footer (the key bar in the terminal). With `action`, its one button, as the app's own Undo:
 * gone after 8 s or a dismiss; pressed, `run` is called here. Limits: one action, text only; a label past 24
 * characters is dropped (the text still shows); the terminal app shows the text alone.
 */
export const notify = (text: string, options?: NotifyOptions): void => bridge().notify(text, options);
/** Close this view's popup, as Esc does. Refused unless this view is the popup open now (`place = "popup"`). */
export const closeSelf = (): Promise<Result<void>> => bridge().closeSelf();
/**
 * The folder New session makes a worktree of `branch` in, for the repository at `top`: `[new-session] worktrees`
 * when set, else `<repo>-worktrees/<branch>` beside it. A path only: nothing is made.
 */
export const worktreePath = (top: string, branch: string): Promise<Result<string>> => bridge().worktreePath(top, branch);

/** Where an image's `src` is: a file (`path`, absolute) or a URL nsh's Image loads; `null` for any other scheme. */
export type ImageAt = { path: string } | { url: string } | null;

const decoded = (s: string) => {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
};

/**
 * Where `src`, written in Markdown file `file`, is: https/http and `data:image/` as URLs; a `file:` URL, an absolute
 * path, or a path relative to the file's folder (`./`, `..`; query and fragment dropped) as a file path, with the
 * file's own separator.
 */
export function imageAt(src: string, file: string): ImageAt {
  const s = src.trim();
  if (!s) return null;
  if (/^(https?:|data:image\/)/i.test(s)) return { url: s };
  if (/^file:/i.test(s)) {
    const p = decoded(s.replace(/^file:(\/\/(localhost)?)?/i, "").replace(/[?#].*$/, ""));
    return { path: /^\/[a-z]:/i.test(p) ? p.slice(1) : p };
  }
  if (/^[a-z][a-z0-9+.-]*:/i.test(s) && !/^[a-z]:[\\/]/i.test(s)) return null;
  const rel = decoded(s.replace(/[?#].*$/, ""));
  if (/^([a-z]:)?[\\/]/i.test(rel)) return { path: rel };
  const sep = file.includes("\\") ? "\\" : "/";
  const parts = file.split(/[\\/]/).slice(0, -1);
  // The root (`C:`, or the empty part before a leading `/`) is never gone above.
  const floor = parts.length > 0 && (parts[0] === "" || /^[a-z]:$/i.test(parts[0])) ? 1 : 0;
  for (const part of rel.split(/[\\/]/)) {
    if (part === "" || part === ".") continue;
    if (part === "..") {
      if (parts.length > floor) parts.pop();
    } else parts.push(part);
  }
  return { path: parts.join(sep) || sep };
}

/**
 * The kit `Markdown`'s `loadImage` for Markdown file `file`: a web or `data:` URL as it is, a file (relative to
 * `file`'s folder) through `readImage` (so under the view's `[requires] read`), else undefined: nothing shown.
 */
export function mdImages(file: string): (src: string) => Promise<string | undefined> {
  return async (src) => {
    const at = imageAt(src, file);
    if (!at) return undefined;
    if ("url" in at) return at.url;
    const r = await readImage(at.path);
    return r.ok ? r.value : undefined;
  };
}

/** How long `follower`'s `changed()` waits: a burst of folder switches reads once. */
export const FOLLOW_DELAY = 150;

/**
 * Reads for the folder a view follows (the focused agent's): `changed()` on each change of it reads once, `ms` after
 * the last one; `now()` reads at once (a refresh key, after a write). An answer for a folder no longer followed is
 * dropped: a slow read never draws over a newer folder's. `stop()` when the view goes. Call `changed()` only while
 * `desk.self.shown()`, so a hidden view reads nothing and reads once when it is shown again.
 */
export function follower<T>(
  folder: () => string | undefined,
  read: (dir: string) => Promise<T>,
  apply: (value: T, dir: string) => void,
  ms = FOLLOW_DELAY,
) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const stop = () => {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
  };
  const now = async () => {
    stop();
    const dir = folder();
    if (!dir) return;
    const value = await read(dir);
    if (folder() === dir) apply(value, dir);
  };
  return {
    changed: () => {
      stop();
      timer = setTimeout(() => void now(), ms);
    },
    now,
    stop,
  };
}

let lastFollowed: Agent | undefined;
/**
 * The agent a view follows: the focused one, else the one focused last, else the first. Reactive. What `followed()`
 * names is what a view of "the session's repository" reads and acts on.
 */
export const followed = (): Agent | undefined => (lastFollowed = focused() ?? lastFollowed ?? agents()[0]);

/**
 * Which session a view shows, in the words of its header: `fix-login · C:/p/shop` (the agent's name, then its
 * folder), or "" with none. With two repositories open, it says which one the view reads and acts on. Reactive.
 */
export function sessionLabel(a: Agent | undefined = followed()): string {
  return a ? `${a.name} · ${a.cwd}` : "";
}

/** How long `live` gathers a watch's changes before one read: a save shows within about this, a build is one read. */
export const SETTLE_MS = 1000;

/** What `live` watches for a folder, and which of the changes wake a read. */
export interface LiveOptions {
  /** The path to watch for `dir` (default `dir` itself); undefined watches nothing (reads still follow the folder). */
  watchOf?: (dir: string) => Promise<string | undefined>;
  /** Whether a changed path (forward slashes) wakes a read; default every one. The watched path itself always does. */
  wakes?: (path: string) => boolean;
  /** Override `SETTLE_MS`. */
  settle?: number;
  /** Override `FOLLOW_DELAY`. */
  ms?: number;
}

/**
 * A `follower` kept live: call `sync(folder, desk.self.shown())` from an effect. Shown with a folder, it reads once
 * and watches it (`opts.watchOf`), reading again `SETTLE_MS` after a burst of changes; hidden or with no folder, it
 * reads nothing and unwatches, and reads once when shown again. `now()` reads at once (a refresh key, after a write);
 * `stop()` when the view goes. Needs `[requires] read` for the watched path: refused, the view still reads on `now()`.
 */
export function live<T>(folder: () => string | undefined, read: (dir: string) => Promise<T>, apply: (value: T, dir: string) => void, opts: LiveOptions = {}) {
  const f = follower(folder, read, apply, opts.ms);
  let on: string | undefined;
  let gen = 0;
  let unwatch: Unwatch | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const off = () => {
    gen++;
    on = undefined;
    unwatch?.();
    unwatch = undefined;
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
    f.stop();
  };
  const sync = (dir: string | undefined, shown: boolean) => {
    if (!shown || !dir) return off();
    if (dir === on) return;
    off();
    on = dir;
    const g = gen;
    f.changed();
    void (async () => {
      const at = opts.watchOf ? await opts.watchOf(dir) : dir;
      if (!at || g !== gen) return;
      const root = at.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
      const r = await watch(at, (p) => {
        const path = p.replace(/\\/g, "/");
        if (g !== gen || (opts.wakes && path.replace(/\/+$/, "").toLowerCase() !== root && !opts.wakes(path))) return;
        timer ??= setTimeout(() => {
          timer = undefined;
          void f.now();
        }, opts.settle ?? SETTLE_MS);
      });
      if (!r.ok) return;
      if (g !== gen) r.value();
      else unwatch = r.value;
    })();
  };
  return { sync, now: f.now, stop: off };
}

/**
 * `live`'s options for a view of a repository's branches and commits (Git graph, Worktrees, Pull requests): it watches
 * the repository's git folder (`git rev-parse --git-common-dir`, shared by every worktree) and reads again when a
 * branch, HEAD, a tag or a worktree changes; an edited file or git's objects wake nothing. Needs `[requires] spawn`
 * for git. A git folder outside every session's folder (a worktree's main checkout with no session) is refused:
 * no watch then, `r` still reads.
 */
export const GIT_REFS: LiveOptions = {
  watchOf: async (dir) => {
    const r = await exec("git", ["rev-parse", "--path-format=absolute", "--git-common-dir"], { cwd: dir });
    return r.ok && r.value.code === 0 ? r.value.stdout.trim() || undefined : undefined;
  },
  wakes: (p) => /\/(HEAD|packed-refs|refs\/.+|worktrees(\/[^/]+(\/HEAD)?)?)$/.test(p),
};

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
  shown: () => isShown(bridge().props(), ownPane()),
  status: (state) => bridge().status(state),
};

/**
 * Whether a view is shown: the host's `__shown` (its place drawn, the window seen; every view gets it), and a pane's
 * own `shown` too. A host that says nothing leaves a pane's `shown` alone, and a view that is not a pane shown (an older app: it must still load).
 */
function isShown(props: Readonly<Record<string, unknown>>, pane: { shown?: boolean } | undefined): boolean {
  return props.__shown === undefined ? (pane?.shown ?? true) : props.__shown === true && (pane?.shown ?? true);
}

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
  openFolder: (kind, opts = {}) => ask<{ folder: string; pane: string }>("openFolder", { kind, ...opts }),
  closePane: (id) => ask("closePane", { pane: id }),
  focusPane: (id) => ask("focusPane", { pane: id }),
  movePane: (id, to = {}) => ask("movePane", { pane: id, tab: to.tab }),
  closeItem: (id, item) => ask("closeItem", { pane: id, item }),
  showItem: (id, item) => ask("showItem", { pane: id, item }),
  self,
};

// ── Threads ─────────────────────────────────────────────────────────────────

const NO_SESSION: Refusal = { why: "no session is open to keep the comment in", fix: "open a session in this folder, then try again" };
/** The lasting id of `session` (its id or its terminal's), or of the one the view follows. A tab bears its session's name. */
function lasting(session?: string): string | undefined {
  // `followed()` too: a stopped session in front is not among the agents.
  const at = followed();
  const name = (session === undefined || at?.id === session ? at : agents().find((a) => a.id === session))?.name;
  return desktop().sessions.find((s) => (session !== undefined && s.sessionId === session) || s.name === name)?.sessionId;
}
const pointOf = (at?: PressAt) => ({ x: at?.pagePosition?.x ?? at?.x ?? 0, y: at?.pagePosition?.y ?? at?.y ?? 0 });

export const threads: Threads = {
  of: (session) => {
    const id = lasting(session);
    return id ? bridge().threadsOf(id) : [];
  },
  write: (place, at, session) => {
    const id = lasting(session);
    if (!id) return Promise.resolve({ ok: false, refused: NO_SESSION });
    // The app writes `view` itself: a mark's own place, given back, is taken.
    const { view: _, ...own } = place as Record<string, unknown>;
    return bridge().threadsAsk("write", { place: own, at: pointOf(at), session: id }) as Promise<Result<{ thread: string } | null>>;
  },
  open: (thread, at, session) => {
    const id = lasting(session);
    if (!id) return Promise.resolve({ ok: false, refused: NO_SESSION });
    return bridge().threadsAsk("open", { ...(thread ? { thread } : {}), ...(at ? { at: pointOf(at) } : {}), session: id }) as Promise<Result<void>>;
  },
  picture: (path, session) => {
    const id = lasting(session);
    // With no session the app still answers its own copies, whose path says theirs.
    return bridge().threadsAsk("picture", { path, ...(id ? { session: id } : {}) }) as Promise<Result<Picture>>;
  },
  find: findPlace,
  place: placeIn,
};
