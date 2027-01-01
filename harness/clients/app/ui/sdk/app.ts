// `@getorrery/app` inside the app (decision 0143): what a view imports, the
// contract of `harness/clients/app-sdk-ts/src/index.ts`. Handed to every
// view's VM as the module of that name. Every machine call answers a
// `Result` (invariant 11: a denial is a value, never a throw).
//
// Every machine call is `orrery.view` on the view's own host channel; the host
// fills in `ext` and `surface`, so a view cannot speak for another.
import { host, signal } from "nsh";
import { findPlace, placeIn } from "./places.js";
// The SDK's own types (audit 2026-12-17 A8), not copies: type-only, so the compiler drops the import and the VM
// never loads that file. A path, not `@getorrery/app`: in the VM that name is this module.
import type {
  Action,
  Caller,
  DeskFolder,
  DeskPane,
  DeskSession,
  DeskState,
  DeskTab,
  Machine,
  Mark,
  MenuItem,
  NotifyOptions,
  OpenFolderOptions,
  PaneItem,
  PaneStatus,
  Picture,
  Place,
  PressAt,
  Processes,
  Project,
  Result,
  SavedAgent,
  SelfPane,
  TabsAsk,
  TextPart,
} from "../../../app-sdk-ts/src/index";
export type { Processes };

/** As `LOCAL_MACHINE` in app-sdk-ts/src/index.ts. */
export const LOCAL_MACHINE = "local";
// The shell's id for it (`ui/machine.ts` `LOCAL`): a view's VM loads this module alone, so it cannot import that one;
// `machine.test.ts` holds the two equal.
const SHELL_LOCAL = "this computer";

/** A tab as the shell posts it. */
type ShellTab = { terminal: string; name: string; command?: string; cwd: string; machine: string; state: string; kind?: string; view?: string; run?: string | null; branch?: string | null };

type State = { focused: ShellTab | null; tabs: ShellTab[]; theme?: { colour: boolean }; projects?: Project[]; savedAgents?: SavedAgent[]; machines?: Machine[]; desk?: DeskState };

const state = signal<State>({ focused: null, tabs: [] });
const own = signal<Record<string, unknown>>({});
const store = signal<Record<string, unknown>>({});
// `stored(key)`: kept by the host across restarts (`setStored`).
const kept = signal<Record<string, unknown>>({});
host.call("orrery.app", { op: "state" }).then((s: any) => {
  state.set(s as State);
  // The extension's settings and stored values come in this first answer only, not in `app.state`.
  own.set(s?.settings ?? {});
  store.update((m) => ({ ...s?.shared, ...m }));
  kept.update((m) => ({ ...s?.stored, ...m }));
}, () => {});
host.on("app.state", (s) => state.set(s as State));

// What `openTab(surface, props)` gave this view: read when it starts, then live.
const given = signal<Record<string, unknown>>({});
host.call("orrery.app", { op: "props" }).then((p) => p && given.set(p as Record<string, unknown>), () => {});
host.on("tab.props", (p: any) => given.set(p ?? {}));

host.on("shared", (s: any) => store.update((m) => ({ ...m, [s.key]: s.value })));
host.on("stored", (s: any) => kept.update((m) => ({ ...m, [s.key]: s.value })));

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

/** `asks`: the person may be asked, and takes the time they need (nsh gives up after 30 s otherwise). */
function app<T>(op: string, args: Record<string, unknown> = {}, asks = false): Promise<Result<T>> {
  return (host.call("orrery.app", { op, ...args }, asks ? { timeout: 0 } : undefined) as Promise<T>).then((value) => ({ ok: true as const, value }), failed);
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
    machine: t.machine === SHELL_LOCAL ? LOCAL_MACHINE : t.machine,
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
export const machines = (): Machine[] => state().machines ?? [{ name: LOCAL_MACHINE, local: true, connected: true }];
/** `[[projects]]` and `[[agents]]` of `config-ade.toml` (decision 0159 §7), read again after an import. */
export const projects = (): Project[] => state().projects ?? [];
export const savedAgents = (): SavedAgent[] => state().savedAgents ?? [];
export const theme = () => ({ name: "terminal", dark: true, colour: state().theme?.colour ?? true });
export const settings = (): Readonly<Record<string, unknown>> => own();

// Commands: the shell's own (`new-agent`, `agent.send <agent> <text>`, `agent.new <folder>`,
// `agent.open saved:<name> [new]`, `saved.remove agent|project <name>`, …), answered with what happened.
// A described command (decision 0186) takes an input object and answers its handler's result.
export function run(name: string, args: string[] | Record<string, unknown> = []): Promise<Result<unknown>> {
  // Sending to an agent may ask the person first.
  return app("run", Array.isArray(args) ? { name, args } : { name, input: args }, name === "agent.send");
}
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
/** A part of a file of any size, from byte `from`; the contract is `readTextPart` in app-sdk-ts/src/index.ts. */
export async function readTextPart(path: string, from: number): Promise<Result<TextPart>> {
  const r = await view<TextPart>({ t: "view.read", path, from });
  // A node from before `from` ignores it: a small file whole, and its own words for a larger one.
  const old = r.ok ? typeof r.value?.to !== "number" : "error" in r && /more than a view reads/.test(r.error);
  return old ? { ok: false, error: "the Orrery on this machine reads no file over 4 MiB: update it there", code: "unsupported" } : r;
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
  // Out of the caller's effect first: a listener made inside one is dropped when it runs again, and the watch with it goes deaf.
  await undefined;
  // Listen before asking: frames sent before the answer would otherwise be dropped.
  let id: string | undefined;
  const stop = host.on("view.changed", (f: any) => {
    // A node that batches names every changed path (`paths`); an older one names one (`path`).
    if (id !== undefined && f?.watch === id) for (const p of Array.isArray(f.paths) && f.paths.length ? f.paths : [f.path]) onChange(p);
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
/** Kept across restarts; as `stored` in app-sdk-ts/src/index.ts. */
export function stored<T = unknown>(key: string): T | undefined {
  return (kept()[key] ?? undefined) as T | undefined;
}
/** Refused, nothing kept, past 64 KB per extension; `null` removes. */
export function setStored(key: string, value: unknown): Promise<Result<void>> {
  return app<void>("setStored", { key, value });
}
// A notice's action stays here: the host and the shell hold only its label and an id, never the code. The last few
// are kept (the footer shows one at a time); a press the host routes back (`notice.action`) runs one once.
const noticeRuns = new Map<string, () => unknown>();
const NOTICE_RUNS = 8;
let noticeN = 0;
host.on("notice.action", (a: any) => {
  const id = String(a?.id ?? "");
  const run = noticeRuns.get(id);
  noticeRuns.delete(id);
  if (run)
    Promise.resolve()
      .then(run)
      .then((said) => typeof said === "string" && said && notify(said), (e: unknown) => notify(`✗ ${e instanceof Error ? e.message : String(e)}`));
});
/** As `notify` in app-sdk-ts/src/index.ts: with `action`, its one button in the footer. */
export function notify(text: string, options?: NotifyOptions): void {
  const action = options?.action;
  if (!action) return void app("notify", { text });
  const id = String(++noticeN);
  noticeRuns.set(id, action.run);
  for (const old of noticeRuns.keys()) if (noticeRuns.size > NOTICE_RUNS) noticeRuns.delete(old);
  app("notify", { text, action: { label: action.label, id } });
}
/** Closes this view's popup; refused unless it is the popup open now. */
export function closeSelf(): Promise<Result<void>> {
  return app<void>("closeSelf");
}
/** The folder New session makes a worktree of `branch` in (`[new-session] worktrees`). */
export function worktreePath(top: string, branch: string): Promise<Result<string>> {
  return app<string>("worktreePath", { top, branch });
}

// The desk (decision 0184): read from `state` (reactive), changed through the one `tabs` op. Same names and
// rules as `desk` in app-sdk-ts/src/index.ts; a change to one lands in the other.
const EMPTY_DESK: DeskState = { folders: [], tabs: [], panes: [], sessions: [], folder: null, tab: null };
const desktop = (): DeskState => state().desk ?? EMPTY_DESK;
/** This view's own pane, from the `__pane` the shell puts in its props. */
const ownPane = (): SelfPane | undefined => props().__pane as SelfPane | undefined;
const NOT_A_PANE = { why: "this view is not a pane", fix: "declare it under [pane.<id>] in its orrery.toml" };
const tabsAsk = <T = void>(ask: TabsAsk, args: Record<string, unknown>): Promise<Result<T>> => app<T>("tabs", { ask, args }, true);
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
  /** Makes a folder this extension's `[app.folder]` pane fills, behind what is in front (`OpenFolderOptions`). */
  openFolder: (kind: string, opts: OpenFolderOptions = {}): Promise<Result<{ folder: string; pane: string }>> =>
    tabsAsk<{ folder: string; pane: string }>("openFolder", { kind, ...opts }),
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
    /** False while this view (a pane's or a surface's) is not drawn, or the window is minimized: stop the work. Reactive. */
    shown: (): boolean => isShown(props(), ownPane()),
    /** This view's button state (count, loading, failed, none): the host keys it by this view, checked by type. */
    status: (state: PaneStatus): Promise<Result<void>> => app<void>("status", { status: state }),
  },
};

// The threads (decision 0217): the host answers a session's marks once, then says what changed (`app.threads`), so
// nothing asks again. Same names and rules as `threads` in app-sdk-ts/src/index.ts.
type Threaded = { session: string; marks: Mark[]; gone?: string[] };
const held = signal<Record<string, Mark[]>>({});
/** The sessions asked and not answered yet, with what changed meanwhile. */
const waiting = new Map<string, Threaded[]>();
const changed = (l: Mark[], e: Threaded): Mark[] => {
  const now = new Map(l.map((m) => [m.thread, m]));
  for (const m of e.marks ?? []) now.set(m.thread, m);
  for (const id of e.gone ?? []) now.delete(id);
  return [...now.values()];
};
host.on("app.threads", (e: any) => {
  const early = waiting.get(e?.session);
  if (early) return void early.push(e);
  if (held()[e?.session]) held.update((h) => ({ ...h, [e.session]: changed(h[e.session], e) }));
});
function marksOf(session: string): Mark[] {
  const l = held()[session];
  if (l) return l;
  if (!waiting.has(session)) {
    waiting.set(session, []);
    app<Threaded>("threads", { ask: "of", session }).then((r) => {
      const early = waiting.get(session) ?? [];
      waiting.delete(session);
      // Not answered: the next time the view draws asks again.
      if (r.ok) held.update((h) => ({ ...h, [session]: early.reduce(changed, r.value?.marks ?? []) }));
    });
  }
  return [];
}
const NO_SESSION = { why: "no session is open to keep the comment in", fix: "open a session in this folder, then try again" };
/** The lasting id of `session` (its id or its terminal's), or of the one the view follows. A tab bears its session's name. */
function lasting(session?: string): string | undefined {
  // `followed()` too: a stopped session in front is not among the agents.
  const at = followed();
  const name = (session === undefined || at?.id === session ? at : agents().find((a) => a.id === session))?.name;
  return desktop().sessions.find((s) => (session !== undefined && s.sessionId === session) || s.name === name)?.sessionId;
}
const pointOf = (at?: PressAt) => ({ x: at?.pagePosition?.x ?? at?.x ?? 0, y: at?.pagePosition?.y ?? at?.y ?? 0 });

export const threads = {
  /** The session's threads, resolved ones too. Reactive. Empty with no session. */
  of: (session?: string): Mark[] => {
    const id = lasting(session);
    return id ? marksOf(id) : [];
  },
  /** Opens the app's box at the press; the person writes there. `null`: closed with nothing written. */
  write: (place: Place, at?: PressAt, session?: string): Promise<Result<{ thread: string } | null>> => {
    const id = lasting(session);
    if (!id) return Promise.resolve({ ok: false, refused: NO_SESSION });
    // The app writes `view` itself: a mark's own place, given back, is taken.
    const { view: _, ...own } = place as Record<string, unknown>;
    return app("threads", { ask: "write", place: own, at: pointOf(at), session: id }, true);
  },
  /** Shows a thread's card at the press; with no thread, the session's list. */
  open: (thread?: string, at?: PressAt, session?: string): Promise<Result<void>> => {
    const id = lasting(session);
    if (!id) return Promise.resolve({ ok: false, refused: NO_SESSION });
    return app("threads", { ask: "open", ...(thread ? { thread } : {}), ...(at ? { at: pointOf(at) } : {}), session: id });
  },
  /** A png or jpg to comment on, upright, with the id its places name. */
  picture: (path: string, session?: string): Promise<Result<Picture>> => {
    const id = lasting(session);
    // With no session the app still answers its own copies, whose path says theirs.
    return app("threads", { ask: "picture", path, ...(id ? { session: id } : {}) });
  },
  /** Where a place stands in a text now, or null. */
  find: findPlace,
  /** The place of some lines of a file, with what `find` needs later. */
  place: placeIn,
};

/** As `ImageAt` in app-sdk-ts/src/index.ts. */
type ImageAt = { path: string } | { url: string } | null;
const decoded = (s: string) => {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
};
/** Where `src`, written in Markdown file `file`, is. As `imageAt` in app-sdk-ts/src/index.ts. */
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
  const floor = parts.length > 0 && (parts[0] === "" || /^[a-z]:$/i.test(parts[0])) ? 1 : 0;
  for (const part of rel.split(/[\\/]/)) {
    if (part === "" || part === ".") continue;
    if (part === "..") {
      if (parts.length > floor) parts.pop();
    } else parts.push(part);
  }
  return { path: parts.join(sep) || sep };
}
/** The kit `Markdown`'s `loadImage` for file `file`, under the view's read grant. As `mdImages` in app-sdk-ts/src/index.ts. */
export function mdImages(file: string): (src: string) => Promise<string | undefined> {
  return async (src) => {
    const at = imageAt(src, file);
    if (!at) return undefined;
    if ("url" in at) return at.url;
    const r = await readImage(at.path);
    return r.ok ? r.value : undefined;
  };
}

/** The host's `__shown` (every view gets it) and a pane's own `shown`; as `isShown` in app-sdk-ts/src/index.ts. */
function isShown(p: Readonly<Record<string, unknown>>, pane: SelfPane | undefined): boolean {
  return p.__shown === undefined ? (pane?.shown ?? true) : p.__shown === true && (pane?.shown ?? true);
}

/** How long `follower`'s `changed()` waits: a burst of folder switches reads once. */
export const FOLLOW_DELAY = 150;

/**
 * Reads for the folder a view follows: `changed()` reads once, `ms` after the last call; `now()` at once; an answer
 * for a folder left meanwhile is dropped; `stop()` when the view goes. Call `changed()` only while `desk.self.shown()`.
 * As `follower` in app-sdk-ts/src/index.ts.
 */
export function follower<T>(folder: () => string | undefined, read: (dir: string) => Promise<T>, apply: (value: T, dir: string) => void, ms = FOLLOW_DELAY) {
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

type Followed = ReturnType<typeof agent>;
let lastFollowed: Followed | undefined;
/** The agent a view follows: the focused one, else the one focused last, else the first. As `followed` in app-sdk-ts/src/index.ts. */
export const followed = (): Followed | undefined => (lastFollowed = focused() ?? lastFollowed ?? agents()[0]);
/** `name · folder` of the session a view shows, or "". As `sessionLabel` in app-sdk-ts/src/index.ts. */
export function sessionLabel(a: Followed | undefined = followed()): string {
  return a ? `${a.name} · ${a.cwd}` : "";
}

/** How long `live` gathers a watch's changes before one read. */
export const SETTLE_MS = 1000;
type LiveOptions = { watchOf?: (dir: string) => Promise<string | undefined>; wakes?: (path: string) => boolean; settle?: number; ms?: number };

/**
 * A `follower` kept live: `sync(folder, shown)` from an effect reads and watches while shown, unwatches while hidden,
 * and reads again `SETTLE_MS` after a burst of changes. As `live` in app-sdk-ts/src/index.ts.
 */
export function live<T>(folder: () => string | undefined, read: (dir: string) => Promise<T>, apply: (value: T, dir: string) => void, opts: LiveOptions = {}) {
  const f = follower(folder, read, apply, opts.ms);
  let on: string | undefined;
  let gen = 0;
  let unwatch: (() => void) | undefined;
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

/** `live`'s options for a view of a repository's refs. As `GIT_REFS` in app-sdk-ts/src/index.ts. */
export const GIT_REFS: LiveOptions = {
  watchOf: async (dir) => {
    const r = await exec("git", ["rev-parse", "--path-format=absolute", "--git-common-dir"], { cwd: dir });
    return r.ok && r.value.code === 0 ? r.value.stdout.trim() || undefined : undefined;
  },
  wakes: (p) => /\/(HEAD|packed-refs|refs\/.+|worktrees(\/[^/]+(\/HEAD)?)?)$/.test(p),
};
