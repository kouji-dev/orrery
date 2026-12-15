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
type State = { focused: ShellTab | null; tabs: ShellTab[]; theme?: { colour: boolean }; projects?: Project[]; savedAgents?: SavedAgent[]; machines?: Machine[] };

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
export function run(name: string, args: string[] = []): Promise<Result<unknown>> {
  return app("run", { name, args });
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
const handlers = new Map<string, (args: string[]) => void | Promise<void>>();
host.on("command", (c: any) => handlers.get(c?.name)?.(c?.args ?? []));
export function command(name: string, handler: (args: string[]) => void | Promise<void>): () => void {
  handlers.set(name, handler);
  app("command", { name });
  return () => handlers.delete(name);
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
