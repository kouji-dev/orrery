// `@getorrery/app` inside the app (decision 0143): what a view imports, the
// contract of `harness/clients/app-sdk-ts/src/index.ts`. Handed to every
// view's VM as the module of that name. Every machine call answers a
// `Result` (invariant 11: a denial is a value, never a throw).
//
// Every machine call is `orrery.view` on the view's own host channel; the host
// fills in `ext` and `surface`, so a view cannot speak for another.
import { host, signal } from "nsh";

type Result<T> =
  | { ok: true; value: T }
  | { ok: false; refused: { why: string; fix: string } }
  | { ok: false; error: string; code?: string };

/** A tab as the shell posts it. */
type ShellTab = { terminal: string; name: string; command?: string; cwd: string; machine: string; state: string; kind?: string; view?: string; run?: string | null; branch?: string | null };
type Project = { name: string; path: string };
/** `icon`: its CLI's, from its launcher (one character, and its brand's colour); none when the launcher is not installed. */
type SavedAgent = { name: string; project?: string; launcher: string; folder: string; branch?: string; session: boolean; missing: boolean; icon?: { glyph: string; color?: string } };
type Machine = { name: string; local: boolean; connected: boolean; ssh?: string };
// The desk (decision 0184): mirrors `desk` in app-sdk-ts/src/index.ts.
type DeskFolder = { id: string; name: string; dir: string; machine: string; tabs: string[] };
type DeskTab = { id: string; folder?: string; title: string; layout: "one" | "row" | "column"; panes: string[]; active: boolean };
type PaneItem = { id: string; title: string; icon?: string; dirty?: boolean; props?: Record<string, unknown> };
type DeskPane = { id: string; tab: string; kind: string; title: string; icon?: string; badge?: string; session?: string; items: PaneItem[]; item?: string; focused: boolean };
type DeskSession = { id: string; name: string; dir: string; machine: string; folder?: string; running: boolean; agent?: string };
type SelfPane = DeskPane & { state?: string; shown: boolean };
type DeskState = { folders: DeskFolder[]; tabs: DeskTab[]; panes: DeskPane[]; sessions: DeskSession[]; folder?: string | null; tab?: string | null };
type TabsAsk = "openPane" | "openItem" | "closePane" | "focusPane" | "movePane" | "closeItem" | "showItem" | "setPane" | "updateItem";

type State = { focused: ShellTab | null; tabs: ShellTab[]; theme?: { colour: boolean }; projects?: Project[]; savedAgents?: SavedAgent[]; machines?: Machine[]; desk?: DeskState };

const state = signal<State>({ focused: null, tabs: [] });
const own = signal<Record<string, unknown>>({});
const store = signal<Record<string, unknown>>({});
host.call("orrery.app", { op: "state" }).then((s: any) => {
  state.set(s as State);
  // The extension's settings and stored values come in this first answer only, not in `app.state`.
  own.set(s?.settings ?? {});
  store.update((m) => ({ ...s?.shared, ...m }));
}, () => {});
host.on("app.state", (s) => state.set(s as State));

// What `openTab(surface, props)` gave this view: read when it starts, then live.
const given = signal<Record<string, unknown>>({});
host.call("orrery.app", { op: "props" }).then((p) => p && given.set(p as Record<string, unknown>), () => {});
host.on("tab.props", (p: any) => given.set(p ?? {}));

host.on("shared", (s: any) => store.update((m) => ({ ...m, [s.key]: s.value })));

/** A rejection from the host, read back into a `Result`. */
function failed(e: unknown): Result<never> {
  const message = e instanceof Error ? e.message : String(e);
  try {
    const reply = JSON.parse(message);
    if (reply?.refused) return { ok: false, refused: reply.refused };
    if (reply?.error) return { ok: false, error: reply.error, code: reply.code };
  } catch {
    // The host's own words.
  }
  return { ok: false, error: message };
}

function view<T>(request: Record<string, unknown>, map: (v: any) => T = (v) => v): Promise<Result<T>> {
  return (host.call("orrery.view", request) as Promise<unknown>).then((v) => ({ ok: true as const, value: map(v) }), failed);
}

function app<T>(op: string, args: Record<string, unknown> = {}): Promise<Result<T>> {
  return (host.call("orrery.app", { op, ...args }) as Promise<T>).then((value) => ({ ok: true as const, value }), failed);
}

function agent(t: ShellTab) {
  // The SDK's three states (decision 0143); `working` and `done` still run.
  const s = t.state === "exited" ? "exited" : t.state === "needs-you" ? "needs-you" : "running";
  return {
    id: t.terminal,
    name: t.name,
    command: t.command ?? "",
    args: [] as string[],
    cwd: t.cwd,
    machine: t.machine === "this computer" ? "local" : t.machine,
    state: s as "running" | "exited" | "needs-you",
    run: t.run ?? null,
    branch: t.branch ?? null,
  };
}

// State (reactive).
// `tabs` is null until the shell's first focus: read it as [].
export const agents = () => (state().tabs ?? []).filter((t) => t.kind !== "view").map(agent);
export const tabs = () =>
  (state().tabs ?? []).map((t) =>
    t.kind === "view"
      ? { id: t.terminal, title: t.name, kind: "view" as const, view: t.view }
      : { id: t.terminal, title: t.name, kind: "agent" as const, agent: t.terminal },
  );
export const focused = () => {
  const f = state().focused;
  return f && f.kind !== "view" ? agent(f) : undefined;
};
export const machines = (): Machine[] => state().machines ?? [{ name: "local", local: true, connected: true }];
/** `[[projects]]` and `[[agents]]` of `config-ade.toml` (decision 0159 §7), read again after an import. */
export const projects = (): Project[] => state().projects ?? [];
export const savedAgents = (): SavedAgent[] => state().savedAgents ?? [];
export const theme = () => ({ name: "terminal", dark: true, colour: state().theme?.colour ?? true });
export const settings = (): Readonly<Record<string, unknown>> => own();

// Commands: the shell's own (`new-agent`, `agent.send <agent> <text>`, `agent.new <folder>`,
// `agent.open saved:<name> [new]`, `saved.remove agent|project <name>`, …), answered with what happened.
// A described command (decision 0186) takes an input object and answers its handler's result.
export function run(name: string, args: string[] | Record<string, unknown> = []): Promise<Result<unknown>> {
  return app("run", Array.isArray(args) ? { name, args } : { name, input: args });
}
/** A process Orrery runs (decision 0160 §8): `cpu` a percentage of one core since the last call, `memory` bytes. */
type Proc = { name: string; pid: number; cpu: number; memory: number };
export type Processes = {
  app: { pid: number; cpu: number; memory: number; frame: number };
  views: { key: string; ext: string; title: string; frame: number }[];
  agents: (Proc & { terminal: string; children: Proc[] })[];
  extensions: Proc[];
  remote: { name: string; machine: string }[];
};
/** What Orrery runs on this computer, read now; refused without `[requires] read = ["processes"]`. */
export function processes(): Promise<Result<Processes>> {
  return run("processes") as Promise<Result<Processes>>;
}
/** Open an http, https or mailto link in the person's browser or mail app; refused without `[requires] ui = ["links"]`. */
export function openUrl(url: string): Promise<Result<void>> {
  return app<void>("openUrl", { url });
}
/** The props the tab that shows this view was opened with (`openTab`). */
export const props = (): Readonly<Record<string, unknown>> => given();
/** A described command (decision 0186): mirrors `Action` in app-sdk-ts/src/index.ts. */
type Action = { id: string; title: string; description: string; input?: Record<string, unknown>; returns?: Record<string, unknown>; exposed?: boolean };
type Caller = { kind: string; ext?: string; session?: string; node?: string };
const handlers = new Map<string, (...a: any[]) => unknown>();
// A call with an id is a described command's (the host checked its input): the handler gets the input and the
// caller, and what it returns goes back to the caller (`answer`). Without one: the args, nothing returned.
host.on("command", (c: any) => {
  const h = handlers.get(c?.name);
  if (c?.call === undefined) return void h?.(c?.args ?? []);
  const call = c.call;
  if (!h) return void app("answer", { call, ok: false, error: `${c.name} has no handler in this view` });
  Promise.resolve()
    .then(() => h(c.input ?? {}, (c.caller ?? { kind: "extension" }) as Caller))
    .then(
      (value) => app("answer", { call, ok: true, value: value ?? null }),
      (e: unknown) => app("answer", { call, ok: false, error: e instanceof Error ? e.message : String(e) }),
    );
});
export function command(what: string | Action, handler: (...a: any[]) => unknown): () => void {
  const name = typeof what === "string" ? what : what.id;
  handlers.set(name, handler);
  // A descriptor the host refuses (a mistake, or one the manifest says otherwise) is said in the view's block.
  app("command", typeof what === "string" ? { name } : { name, action: what });
  return () => handlers.delete(name);
}
/** An item added to a published menu: mirrors `MenuItem` in app-sdk-ts/src/index.ts. */
type MenuItem = { ext: string; extTitle: string; title: string; icon: string; action: string; input: string[]; when?: string | null; stopped: boolean };
/**
 * Publishes this view's menu `name` as `<extension>.<name>` with its subject's fields (decision 0190 §5): the host
 * answers the items extensions add to it (`items`, reactive) and runs one for a `menu` caller (`run`). Mirrors
 * `publishMenu` in app-sdk-ts/src/index.ts.
 */
export function publishMenu(name: string, subject: Record<string, unknown>) {
  const list = signal<MenuItem[]>([]);
  app<{ items?: MenuItem[] }>("menu", { name, subject }).then((r) => r.ok && list.set(r.value?.items ?? []));
  const holds = (w: string | null | undefined, s: Record<string, unknown>) =>
    !w || Object.values(s).some((v) => typeof v === "string" && (v === w || v.toLowerCase().endsWith(`.${w.toLowerCase()}`)));
  return {
    items: (s: Record<string, unknown> = {}) => list().filter((i) => holds(i.when, s)),
    run: (item: MenuItem, s: Record<string, unknown>): Promise<Result<unknown>> =>
      app("menu", { name, subject, run: item.action, input: Object.fromEntries(item.input.filter((k) => s[k] !== undefined).map((k) => [k, s[k]])) }),
  };
}
export function openTab(surface: string, props: Record<string, unknown> = {}): Promise<Result<{ tab: string }>> {
  return app<{ tab?: string }>("openTab", { surface, props }).then((r) =>
    r.ok ? { ok: true as const, value: { tab: r.value?.tab ?? surface } } : r,
  );
}

// Machine: the node of the machine the focused agent runs on.
export function exec(cmd: string, args: string[] = [], options: { cwd?: string } = {}) {
  return view<{ code: number; stdout: string; stderr: string; truncated: boolean }>({ t: "view.exec", cmd, args, ...options });
}
export function readTextFile(path: string): Promise<Result<string>> {
  // `lossy`: the file is not UTF-8 and its bad bytes read as U+FFFD (a view keeps it read-only).
  let lossy = false;
  return view({ t: "view.read", path }, (v) => ((lossy = !!v.lossy), v.text)).then((r) => (r.ok && lossy ? { ...r, lossy } : r));
}
/** An image file as a `data:` URL (png, jpg, jpeg, gif, webp, svg; up to 5 MiB), under the same grant as `readTextFile`. */
export function readImage(path: string): Promise<Result<string>> {
  return view({ t: "view.image", path }, (v) => `data:${v.mime};base64,${v.base64}`);
}
export function writeTextFile(path: string, text: string): Promise<Result<null>> {
  return view({ t: "view.write", path, text }, () => null);
}
export function listDir(path: string): Promise<Result<{ name: string; kind: "file" | "dir" | "link" }[]>> {
  return view({ t: "view.list", path }, (v) =>
    (v.entries ?? []).map((e: any) => ({ name: e.name, kind: e.dir ? ("dir" as const) : ("file" as const) })),
  );
}
export async function watch(path: string, onChange: (path: string) => void): Promise<Result<() => void>> {
  // Listen before asking: frames sent before the answer would otherwise be dropped.
  let id: string | undefined;
  const stop = host.on("view.changed", (f: any) => {
    if (id !== undefined && f?.watch === id) onChange(f.path);
  });
  const r = await view<{ watch: string }>({ t: "view.watch", path });
  if (!r.ok) {
    stop();
    return r;
  }
  id = r.value.watch;
  return {
    ok: true,
    value: () => {
      stop();
      view({ t: "view.unwatch", watch: id });
    },
  };
}

// Extension: its own process, through the node (`view.call`); the host fills in
// `ext` and `surface`. Answers `{ ok: true, value }`, or the refusal or error.
export function call(method: string, params: unknown = {}): Promise<Result<unknown>> {
  return view({ t: "view.call", method, params });
}
export function shared<T = unknown>(key: string): T | undefined {
  return store()[key] as T | undefined;
}
export function setShared(key: string, value: unknown): void {
  store.update((m) => ({ ...m, [key]: value }));
  app("setShared", { key, value });
}
export function notify(text: string): void {
  app("notify", { text });
}

// The desk (decision 0184): read from `state` (reactive), changed through the one `tabs` op. Same names and
// rules as `desk` in app-sdk-ts/src/index.ts; a change to one lands in the other.
const EMPTY_DESK: DeskState = { folders: [], tabs: [], panes: [], sessions: [], folder: null, tab: null };
const desktop = (): DeskState => state().desk ?? EMPTY_DESK;
/** This view's own pane, from the `__pane` the shell puts in its props. */
const ownPane = (): SelfPane | undefined => props().__pane as SelfPane | undefined;
const NOT_A_PANE = { why: "this view is not a pane", fix: "declare it under [pane.<id>] in its orrery.toml" };
const tabsAsk = <T = void>(ask: TabsAsk, args: Record<string, unknown>): Promise<Result<T>> => app<T>("tabs", { ask, args });
/** Runs `call` with this view's pane id; refused outside a pane. */
function ownCall<T>(call: (pane: string) => Promise<Result<T>>): Promise<Result<T>> {
  const id = ownPane()?.id;
  return id === undefined ? Promise.resolve<Result<T>>({ ok: false, refused: NOT_A_PANE }) : call(id);
}
function pane(): SelfPane | undefined;
function pane(id: string): DeskPane | undefined;
function pane(id?: string): DeskPane | SelfPane | undefined {
  return id === undefined ? ownPane() : desktop().panes.find((p) => p.id === id);
}

export const desk = {
  /** Every folder, in order. Empty in the terminal app. */
  folders: (): DeskFolder[] => desktop().folders,
  /** Every tab, or the tabs of one folder. */
  tabs: (folder?: string): DeskTab[] => desktop().tabs.filter((t) => folder === undefined || t.folder === folder),
  /** Every pane, or the panes of one tab. */
  panes: (tab?: string): DeskPane[] => desktop().panes.filter((p) => tab === undefined || p.tab === tab),
  /** Every session, or the sessions of one folder. */
  sessions: (folder?: string): DeskSession[] => desktop().sessions.filter((s) => folder === undefined || s.folder === folder),
  /** The folder with this id, or the one in front when no id is given. */
  folder: (id?: string): DeskFolder | undefined => desktop().folders.find((f) => f.id === (id ?? desktop().folder)),
  /** The tab with this id, or the one in front when no id is given. */
  tab: (id?: string): DeskTab | undefined => desktop().tabs.find((t) => t.id === (id ?? desktop().tab)),
  /** This view's own pane when no id is given (`SelfPane`); any pane by id otherwise. Undefined outside a pane. */
  pane,
  /** The panes matching every field of `q`. */
  findPanes: (q: { kind?: string; tab?: string; folder?: string; session?: string }): DeskPane[] => {
    const d = desktop();
    return d.panes.filter(
      (p) =>
        (q.kind === undefined || p.kind === q.kind) &&
        (q.tab === undefined || p.tab === q.tab) &&
        (q.session === undefined || p.session === q.session) &&
        (q.folder === undefined || d.tabs.find((t) => t.id === p.tab)?.folder === q.folder),
    );
  },
  /** The tab a pane is in. */
  tabOf: (id: string): DeskTab | undefined => {
    const d = desktop();
    const tab = d.panes.find((p) => p.id === id)?.tab;
    return d.tabs.find((t) => t.id === tab);
  },
  /** The folder of a tab, a pane or a session id. Undefined when it has none. */
  folderOf: (id: string): DeskFolder | undefined => {
    const d = desktop();
    const tab = d.tabs.some((t) => t.id === id) ? id : d.panes.find((p) => p.id === id)?.tab;
    const folder = d.tabs.find((t) => t.id === tab)?.folder ?? d.sessions.find((s) => s.id === id)?.folder;
    return d.folders.find((f) => f.id === folder);
  },
  /** The session a pane shows, when it is a session's terminal. */
  sessionOf: (id: string): DeskSession | undefined => {
    const d = desktop();
    const session = d.panes.find((p) => p.id === id)?.session;
    return d.sessions.find((s) => s.id === session);
  },
  /** Opens a pane of one of this extension's own kinds. Limit: another extension's kind is refused; open it through its command. */
  openPane: (kind: string, opts: Record<string, unknown> = {}): Promise<Result<{ pane: string }>> =>
    tabsAsk<{ pane: string }>("openPane", { kind, ...opts }),
  /** Finds the pane (by `once`) or opens it, then shows the item. */
  openItem: (kind: string, item: PaneItem, opts: Record<string, unknown> = {}): Promise<Result<{ pane: string }>> =>
    tabsAsk<{ pane: string }>("openItem", { kind, item, ...opts }),
  /** Closes a pane and its items; a dirty item asks the person first. */
  closePane: (id: string): Promise<Result<void>> => tabsAsk("closePane", { pane: id }),
  /** Puts a pane in front, and its tab. */
  focusPane: (id: string): Promise<Result<void>> => tabsAsk("focusPane", { pane: id }),
  /** Moves a pane to another tab; without `tab`, to a tab of its own. */
  movePane: (id: string, to: { tab?: string } = {}): Promise<Result<void>> => tabsAsk("movePane", { pane: id, tab: to.tab }),
  /** Closes one item of a pane; a dirty item asks the person first, and a view cannot veto it. */
  closeItem: (id: string, item: string): Promise<Result<void>> => tabsAsk("closeItem", { pane: id, item }),
  /** Shows one item of a pane. */
  showItem: (id: string, item: string): Promise<Result<void>> => tabsAsk("showItem", { pane: id, item }),
  /** This view's own pane. */
  self: {
    /** Sets the pane's title. */
    setTitle: (title: string): Promise<Result<void>> => ownCall((pane) => tabsAsk("setPane", { pane, title })),
    /** Sets the pane's icon (a kit icon name). */
    setIcon: (icon: string): Promise<Result<void>> => ownCall((pane) => tabsAsk("setPane", { pane, icon })),
    /** Sets the header's badge; `undefined` clears it. */
    setBadge: (badge: string | undefined): Promise<Result<void>> => ownCall((pane) => tabsAsk("setPane", { pane, badge: badge ?? null })),
    /** Saves the pane's state, kept in `[[tabs]]` and handed back on restore. Limit: one string, as given; no structure is read. */
    save: (state: string): Promise<Result<void>> => ownCall((pane) => tabsAsk("setPane", { pane, state })),
    /** The state last saved, or `undefined`. Reactive. */
    saved: (): string | undefined => ownPane()?.state,
    /** Changes one of the pane's items: its title, icon, or `dirty` (unsaved changes). A change, not a read. */
    updateItem: (item: string, patch: { title?: string; icon?: string; dirty?: boolean }): Promise<Result<void>> =>
      ownCall((pane) => tabsAsk("updateItem", { pane, item, ...patch })),
    /** False while the pane is not drawn: stop the work. Reactive. */
    shown: (): boolean => ownPane()?.shown ?? false,
  },
};
