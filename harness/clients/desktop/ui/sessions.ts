// Folders, sessions and shells (decision 0164, plan 59): what `config-ade.toml` holds, read and changed through the
// host (`orrery.sessions` and its calls, `app/src/sessions.rs`). Every call answers the whole list again.
import { signal } from "nsh";
import { call } from "app/orrery.js";

/** `[[sessions]]`: a terminal the person keeps. Unset `dir` is the home folder; unset `run` is a shell. */
export interface Session {
  name: string;
  folder?: string;
  dir?: string;
  branch?: string;
  /** A launcher's id: an agent runs in it. */
  run?: string;
  /** A `[[shells]]` name; unset is the default shell. */
  shell?: string;
  /** The agent CLI's own session id, resumed through its launcher. */
  session?: string;
  machine?: string;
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
interface All {
  defaults?: Defaults;
  folders: { name: string }[];
  sessions: Session[];
  shells: Shell[];
  shell: string | null;
  home: string;
  found: Shell[];
}

export const folders = signal<{ name: string }[]>([]);
export const sessions = signal<Session[]>([]);
export const shells = signal<Shell[]>([]);
/** `[terminal] shell`: the default shell's name; null is the system's. */
export const defaultShell = signal<string | null>(null);
export const home = signal("");
/** Shells seen on this computer that are not configured yet. */
export const foundShells = signal<Shell[]>([]);
/** False until the first answer. */
export const loaded = signal(false);
export const defaults = signal<Defaults>({});

function take(a: All): All {
  folders.set(a.folders ?? []);
  sessions.set(a.sessions ?? []);
  shells.set(a.shells ?? []);
  defaultShell.set(a.shell ?? null);
  home.set(a.home ?? "");
  foundShells.set(a.found ?? []);
  defaults.set(a.defaults ?? {});
  loaded.set(true);
  return a;
}
const ask = (name: string, data?: unknown) => call<All>(name, data).then(take);

export const load = () => ask("sessions");
/** Adds a session, or changes the one named `was` (a rename too). */
export const saveSession = (session: Session, was?: string) => ask("sessionSave", { was, session });
export const removeSession = (name: string) => ask("sessionRemove", { name });
/** Into `folder` (null: no folder), above the session `before` (null: last). */
export const moveSession = (name: string, folder: string | null, before: string | null) => ask("sessionMove", { name, folder, before });
export const saveFolder = (name: string, was?: string) => ask("folderSave", { was, name });
/** Its sessions stay, in no folder. */
export const removeFolder = (name: string) => ask("folderRemove", { name });
export const moveFolder = (name: string, before: string | null) => ask("folderMove", { name, before });
export const saveShell = (shell: Shell, was?: string) => ask("shellSave", { was, shell });
export const removeShell = (name: string) => ask("shellRemove", { name });
export const setDefaultShell = (name: string | null) => ask("shellDefault", { name });
/** Writes the `[new-session]` keys given (null or blank clears one); the host refuses a value the file does not take. */
export const saveDefaults = (d: { [K in keyof Defaults]?: string | null }) => ask("newSessionDefaults", d);

/** A session the old ADE's import would write (`migrationPreview`): `id` picks it; `tool` is the old ADE's agent. */
export interface PlannedSession extends Session {
  id: string;
  tool: string;
  /** Its agent's launcher is not installed here: it imports as that agent all the same, and says to install it. */
  note?: string;
}
/** A project as a folder (`name` null: the sessions in no folder); `exists`: a folder of that name is there already. */
export interface PlannedFolder {
  name: string | null;
  exists: boolean;
  sessions: PlannedSession[];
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
}
export const migrationPreview = () => call<MigrationPlan>("migrationPreview");
/** Writes the picked sessions (by id) and folders; nothing starts. Answers the list and what was added. */
export const migrationImport = (pick: string[], folderNames: string[]) =>
  call<All & { imported?: { folders: number; sessions: number } }>("migrationImport", { pick, folders: folderNames }).then((a) => {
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
