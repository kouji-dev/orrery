// Folders, sessions and shells (decision 0164, plan 59): what `config-ade.toml` holds, read and changed through the
// host (`orrery.sessions` and its calls, `app/src/sessions.rs`). Every call answers the whole list again.
import { batch, computed, signal, untracked } from "nsh";
import { call } from "app/orrery.js";
import { drawnOf, groupByFolder, inOrder, ofSessions, pinnedStays, rankOf } from "./pins.js";
import { folderLines } from "./raildata.js";
import type { Account } from "./spawn.js";
import { saveRefusal } from "./trouble.js";

/** `[[sessions]]`: a terminal the person keeps. Unset `dir` is the home folder; unset `run` is a shell. */
export interface Session {
  /**
   * What stays through a rename, an edit and a move: the host sends it on every row it lists (stored in the file, or
   * made from the name while the file cannot be written). Absent only on a row the shell builds to save: the host
   * gives a new session its id, and keeps the old row's on a change.
   */
  id?: string;
  name: string;
  folder?: string;
  dir?: string;
  branch?: string;
  /** A launcher's id: an agent runs in it. */
  run?: string;
  /** The person's account its agent runs on, by its name; unset is the usual one. */
  account?: string;
  /** A `[[shells]]` name; unset is the default shell. */
  shell?: string;
  /** The agent CLI's own session id, resumed through its launcher. */
  session?: string;
  machine?: string;
  /** New session made its folder with `git worktree add` (audit A18): Delete offers to remove it. Never written false. */
  worktree?: boolean;
  /**
   * The host's mark on a row read from a repository's own config-ade.toml, not the person's: `orrery.session.open`
   * never starts it (`session-acts.ts` `workspaceRefusal`). Read only: never written to the file.
   */
  workspace?: boolean;
  /**
   * The line the person wrote for it (`[layout.lines]`, by its id; the host cleans it). `saveLine` alone changes it: a
   * save of a new row (an Undo) writes it back, any other save leaves the one there is.
   */
  line?: string;
  /** The line the person's agent wrote (decision 0213), that agent's title, and the id on its node of the terminal it is about: over any other, it is not shown. Read only. */
  written?: string;
  writtenBy?: string;
  writtenAt?: string;
}
/** `[[shells]]`. */
export interface Shell {
  name: string;
  command: string;
  args: string[];
}
/** `[new-session]`: what New session starts on; a key unset is the dialog's own default. */
export interface Defaults {
  /** A launcher's id or a `[[shells]]` name. */
  run?: string;
  /** A new branch's proposal; `{name}` is the session's name, slugged. */
  branch?: string;
  /** Where a new worktree goes: `<this>/<branch>`; `{repo}` is the repository's folder. */
  worktrees?: string;
  /** The model and effort picked when Run is `run`'s launcher and it lists them. */
  model?: string;
  effort?: string;
}
/** The person's own, and their accounts (`[[new-session.accounts]]`): a repository's file names none. */
type Own = Defaults & { accounts?: Account[] };
interface All {
  defaults?: Defaults;
  /** The person's own `[new-session]`, before a workspace's file is put over it. */
  ownDefaults?: Own;
  folders: Folder[];
  sessions: Session[];
  shells: Shell[];
  shell: string | null;
  home: string;
  found: Shell[];
  odd?: { sessions?: Record<string, string[]>; shells?: Record<string, string[]> };
  /** The folders this call made, one for each extension that came with one. */
  added?: string[];
  /** The person's own places, by name, while a repository's list of folders is the one shown. */
  places?: string[];
  /** The folders that became an extension's (`view` written by hand) and the sessions this call moved out of them. */
  moved?: MovedOut[];
}
/** `sessions` of them went from `folder` to `to`. */
export interface MovedOut {
  folder: string;
  sessions: number;
  to: string;
}

/**
 * `[[folders]]` (decision 0179): `open` is a folder with its tab in the top bar; `shown` the one in front at the last
 * save; `pinned` one that stays open and first in the top bar (the host answers it `open` too). `pinned` is read
 * only from the host's answer, never set here. `workspace`: the host's mark on a folder a repository's own
 * config-ade.toml sets, not the person's (as on a session's row): the window cannot change it, so it is never pinned.
 * `description`: what the folder is, one line the host cleans; `saveLine` alone changes it.
 * `written`, `writtenBy`: the line the person's agent wrote, and that agent's title; `ask` false: it writes none here (decision 0213).
 * `view`: a place, a folder an extension fills: the pane kind (`<ext>:<pane>`) it shows, whole; it holds no session.
 */
export interface Folder {
  name: string;
  open?: boolean;
  shown?: boolean;
  pinned?: boolean;
  workspace?: boolean;
  description?: string;
  written?: string;
  writtenBy?: string;
  ask?: false;
  /** The account its last session used, for each agent (by its launcher's id): what New session picks there. */
  account?: Record<string, string>;
  view?: string;
}
/** Every row, a place whose extension does not run too. To draw folders take `shownFolders`; for where a session goes, `sessionFolders`. */
export const folders = signal<Folder[]>([]);
/** The pane kinds that may fill a folder now (`tabs.ts` sets it from the host's `paneKinds`); null: not known yet. */
export const placeKinds = signal<ReadonlySet<string> | null>(null);
/** The person's own places the list does not have: a repository's is shown. */
export const placesAway = signal<ReadonlySet<string>>(new Set());
/** The folders to count, and what views read: those of sessions, and each place whose extension runs, in the file's order (another one would tell a view what is pinned). */
export const drawnFolders = computed(() => drawnOf(folders(), placeKinds()));
/** The same in the one order they are drawn and walked in: pinned, places, others (decision 0223). */
export const shownFolders = computed(() => inOrder(drawnFolders()));
/** Something is pinned or a place: the sidebar's groups have a name. */
export const foldersGrouped = computed(() => drawnFolders().some((f) => rankOf(f) < 3));
/** The folders a session can be in: every row that is no place. */
export const sessionFolders = computed(() => ofSessions(folders()));
/** What the last answer did unasked, for the footer to say. Never set while a repository's list is the one shown: they are not in it. */
export const unasked = signal<Pick<All, "added" | "moved">>({});
export const sessions = signal<Session[]>([]);
export const shells = signal<Shell[]>([]);
/** `[terminal] shell`: the default shell's name; null is the system's. */
export const defaultShell = signal<string | null>(null);
export const home = signal("");
/** Shells seen on this computer that are not configured yet. */
export const foundShells = signal<Shell[]>([]);
/** The sessions and shells whose row has a key Orrery does not know, by name, with the keys: they do not start. */
export const odd = signal<NonNullable<All["odd"]>>({});
/** False until the first answer. */
export const loaded = signal(false);
export const defaults = signal<Defaults>({});
/**
 * The person's own `[new-session]`: what a session made for a caller (`orrery.session.create`) starts on, so a
 * repository's file never chooses for it. Empty from a host that does not answer it.
 */
export const ownDefaults = signal<Own>({});
const NO_ACCOUNTS: Account[] = [];
export const accounts = computed(() => ownDefaults().accounts ?? NO_ACCOUNTS);

function take(a: All): All {
  // In one move: between a list and the places it lacks, a place's page would run as any tab's.
  batch(() => {
    placesAway.set(new Set(a.places ?? []));
    folders.set(a.folders ?? []);
    sessions.set(a.sessions ?? []);
    shells.set(a.shells ?? []);
    defaultShell.set(a.shell ?? null);
    home.set(a.home ?? "");
    foundShells.set(a.found ?? []);
    odd.set(a.odd ?? {});
    defaults.set(a.defaults ?? {});
    ownDefaults.set(a.ownDefaults ?? {});
    loaded.set(true);
    if ((a.added?.length || a.moved?.length) && !a.folders?.some((f) => f.workspace)) unasked.set({ added: a.added, moved: a.moved });
  });
  return a;
}
const ask = (name: string, data?: unknown) => call<All>(name, data).then(take);

export const load = () => ask("sessions");
/** The session with this id. Whatever points at a session from outside the shell holds its id, never its name. */
export const sessionOfId = (id: string): Session | undefined => sessions().find((s) => s.id === id);
/**
 * Adds a session, or changes the one named `was` (a rename too). `also` runs in the batch that takes the answer: what
 * must change with the list in one frame (a renamed session's tab takes the name, so it never reads as stopped).
 */
export const saveSession = (session: Session, was?: string, also?: () => void) =>
  call<All>("sessionSave", { was, session }).then((a) => {
    batch(() => {
      take(a);
      also?.();
    });
    return a;
  });
export const removeSession = (name: string) => ask("sessionRemove", { name });
/** Into `folder` (null: no folder), above the session `before` (null: last). */
export const moveSession = (name: string, folder: string | null, before: string | null) => ask("sessionMove", { name, folder, before });
/** `description` and `lines` (its `ask`): a new folder's only (the Undo of a delete), the first as long as the one listed; `saveLine` changes one. `account`: these agents' only (null: the usual one), the others stay. */
export const saveFolder = (name: string, was?: string, description?: string, lines?: false, account?: Record<string, string | null>): Promise<All> => {
  const kept = name !== was && untracked(folders).find((f) => f.name === name && !untracked(drawnFolders).includes(f));
  // The host would say the name is taken, by a folder nobody sees.
  if (kept) return Promise.reject(new Error(`a folder \`${name}\` is kept for the extension ${kept.view!.split(":")[0]}, which is off or not installed: turn it on or install it, or pick another name`));
  return ask("folderSave", { was, name, description, ask: lines, account });
};
/** A place, open: a folder the pane kind `view` fills. Only the person's press pins one (0208). The host refuses a kind that may not fill a folder. */
export const savePlace = (name: string, view: string, pinned: boolean, description?: string) => ask("folderSave", { name, view, pinned, description });
/** Its sessions stay, in no folder. */
export const removeFolder = (name: string) => ask("folderRemove", { name });
/** Above the folder `before` (null: last); `pinned`: pinned or unpinned in the same save. */
export const moveFolder = (name: string, before: string | null, pinned?: boolean) => ask("folderMove", { name, before, pinned });
/**
 * Its tab in the top bar, there or not; the folder and its sessions stay. Shown and not written while config-ade.toml
 * does not read. A pinned folder is not closed: rejected with the host's words before anything is hidden. A refusal of
 * the host reads the list again (the tab hidden here comes back, with a pin written by hand since the start), then rejects.
 */
export const setFolderOpen = (name: string, open: boolean): Promise<unknown> => {
  if (!open && untracked(folders).some((f) => f.name === name && f.pinned)) return Promise.reject(new Error(pinnedStays(name)));
  folders.update((l) => l.map((f) => (f.name === name ? { ...f, open } : f)));
  if (saveRefusal()) return Promise.resolve();
  const again = (e: unknown) => load().then(() => Promise.reject(e), () => Promise.reject(e));
  return ask("folderOpen", { name, open }).catch(again);
};
/** Pinned or not (`orrery.folderPin`): nothing changes here before the host's answer, so a refusal has nothing to take back. */
export const setFolderPinned = (name: string, pinned: boolean) => ask("folderPin", { name, pinned });
/** The person's line for a folder (by name) or a session (by id), `""` to clear it. The host refuses one over 120 characters. */
export const saveLine = (at: { folder: string } | { session: string | undefined }, text: string) => ask("lineSave", { ...at, text });
/** One pass over the lists each time one changes: every reader below looks up, none filters every session. */
const grouped = computed(() => groupByFolder(folders(), sessions()));
/** The folder a session is in: its own, or the first one when it names none that exists (a session of a workspace's file). */
export const folderOf = (session: string): string => grouped().of.get(session) ?? grouped().first;
const NO_SESSIONS: readonly Session[] = [];
/** The sessions `folderOf` puts in `folder`, in the list's order. Not to be changed: it is the kept list. */
export const sessionsIn = (folder: string): readonly Session[] => grouped().rows.get(folder) ?? NO_SESSIONS;
const lines = computed(() => folderLines(folders(), grouped().rows, home()));
/** What a folder says of itself: its description, else where its sessions are (`folderLines`). */
export const folderLine = (folder: string): string => lines().get(folder) ?? "";
export const saveShell = (shell: Shell, was?: string) => ask("shellSave", { was, shell });
export const removeShell = (name: string) => ask("shellRemove", { name });
export const setDefaultShell = (name: string | null) => ask("shellDefault", { name });
/** Writes the `[new-session]` keys given (null or blank clears one); the host refuses a value the file does not take. */
export const saveDefaults = (d: { [K in keyof Defaults]?: string | null }) => ask("newSessionDefaults", d);

/**
 * Adds an account of `agent`: the host tries that the two stay apart, makes the folder and writes the row (seconds,
 * since it runs the agent's own command). `usual` names the usual one too; with no `folder`, `name` is the usual one's.
 * Answers whether it is signed in; null: this agent does not say. One that is there already gets its folder again.
 * `back`: its row as it was, taken away a moment ago: the agent is not asked again.
 * `key`: where its key comes from, as its row has it or as the person typed it. The host gets it once to try it.
 */
export const addAccount = (a: { agent: string; name: string; folder?: string; key?: string | string[]; usual?: string; back?: true }): Promise<boolean | null> =>
  call<{ signedIn?: boolean | null } | null>("accountAdd", a).then(async (r) => {
    await load().catch(() => undefined);
    return r?.signedIn ?? null;
  });
/** Whether `agent` says it is signed in on the account `name` (none: the usual one); null: it does not say. */
export const signedIn = (agent: string, name?: string): Promise<boolean | null> => call<{ signedIn?: boolean | null } | null>("accountState", { agent, name }).then((r) => r?.signedIn ?? null);
/** Its row goes; its folder and its sign-in stay on disk. */
export const removeAccount = (agent: string, name: string) => call("accountRemove", { agent, name }).then(load);

/** A session the old ADE's import would write (`migrationPreview`): `id` picks it; `tool` is the old ADE's agent. */
export interface PlannedSession extends Session {
  id: string;
  tool: string;
  /** Its agent's launcher is not installed here: it imports as that agent all the same, and says to install it. */
  note?: string;
  /** Set to continue its agent's last conversation; unset: read from `session`. */
  resumes?: boolean;
  /** A plain shell (no `run`) because the app recorded no agent for it (cmux before `cmux hooks setup`). */
  unrecorded?: boolean;
}
/** A project as a folder (`name` null: the sessions in no folder); `exists`: a folder of that name is there already. */
export interface PlannedFolder {
  name: string | null;
  exists: boolean;
  sessions: PlannedSession[];
  /** cmux: the workspace's group, drawn as a muted prefix. */
  group?: string;
  /** cmux: the workspace's splits; more than one opens as a group of panes. */
  panes?: number;
  /** cmux: the `[[tabs]]` row its split becomes. */
  tab?: string;
}
/** What the old ADE holds and what it would become (`sessions.rs` `plan`). */
export interface MigrationPlan {
  found: boolean;
  file?: string | null;
  projects: number;
  worktrees: number;
  /** The old ADE's agents, by launcher id. */
  agents: string[];
  folders: PlannedFolder[];
  skipped: { name: string; why: string }[];
  source?: MigrationSourceId;
  /** When the app last saved what is read (RFC 3339). */
  savedAt?: string;
  /** What does not come, in the person's words. */
  behind?: string[];
  /** The source's state, and when it cannot be read (not found, os, format, unreadable) what to do. */
  state?: MigrationSource["state"];
  problem?: string;
}
/** The apps Orrery can bring folders and sessions from (`[migration] <id>`). */
export type MigrationSourceId = "old-ade" | "cmux";
/** One app as `migrationSources` lists it: what was found, whether Import… works (`why` says why not) and whether the first start asks. */
export interface MigrationSource {
  id: MigrationSourceId;
  name: string;
  state: "found" | "none" | "imported" | "skipped" | "unreadable" | "format" | "os";
  hint: string;
  canImport: boolean;
  why?: string;
  ask: boolean;
}
export const migrationSources = () => call<MigrationSource[]>("migrationSources");
export const migrationPreview = (source: MigrationSourceId) => call<MigrationPlan>("migrationPreview", { source });
/**
 * Writes the picked sessions (by id) and folders, and a workspace's split as `[[tabs]]`; nothing starts. Answers the
 * list and what was added. `skip`: Don't ask again (`[migration] <id> = "skipped"`), nothing written besides.
 */
export const migrationImport = (source: MigrationSourceId, pick: string[], folderNames: string[], skip?: boolean) =>
  call<All & { imported?: { folders: number; sessions: number; tabs?: number } }>("migrationImport", { source, pick, folders: folderNames, ...(skip ? { skip } : {}) }).then((a) => {
    take(a);
    return a;
  });

/** What the New session dialog opens on: a folder picked ("New session here"), or a session to edit. */
export const draft = signal<{ folder?: string; edit?: string }>({});
/**
 * Hooks for the parts that cannot import the shell's modules (`screens/new-agent.tsx` sets them): `open` is
 * `tabs.openSession` (its tab, starting a stopped session); `close` is `lifecycle.remove` (asks, stops, deletes; kept
 * only for the `close-session` command: call `lifecycle.stop` / `remove` instead); `quick` is the caret's "Shell in ~".
 */
export const act: { open?: (name: string) => void; quick?: () => void } = {};
