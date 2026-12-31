// The rail's data with no drawing and no imports (node runs it as it is, `raildata.test.ts`): a session's directory
// as the rail writes it, the line each folder shows, the folders the filter keeps, the j / k walk, and where a folder
// drag lands.

/** What the rail reads of a session (`sessions.ts` `Session`). */
export interface Row {
  name: string;
  folder?: string;
}

/** `dir` against the home folder: unset or home itself is `~`, inside it `~/code/x`; forward slashes. */
export function short(dir: string | undefined, home: string): string {
  if (!dir) return "~";
  const d = dir.replace(/\\/g, "/").replace(/\/+$/, "");
  const h = home.replace(/\\/g, "/").replace(/\/+$/, "");
  if (!h) return d;
  if (d.toLowerCase() === h.toLowerCase()) return "~";
  return d.toLowerCase().startsWith(h.toLowerCase() + "/") ? "~" + d.slice(h.length) : d;
}

/** What a folder's line reads of a session. */
export interface Place {
  dir?: string;
  machine?: string;
  worktree?: boolean;
}

/** Windows' paths are the same whatever their case; `~` is one when the home folder is. */
const windowsPath = (p: string, home: string) => /^(?:[a-z]:|\/\/)/i.test(p.startsWith("~") ? home : p);
/** The parts of a path that say nothing by themselves: the home folder, a drive, `/`, a network share. */
const rootOf = (parts: string[]) => (parts[0] === "" && parts[1] === "" ? 4 : 1);

/**
 * The folder `places` share, as the rail writes it (`mac-mini · /home/me/code` on another machine), or how many there
 * are when they share nothing below the home folder or a drive. From the text alone: no disk is asked. A session in a
 * worktree of its own does not count while another one does: worktrees sit beside the repository, not in it.
 */
function shared(places: readonly Place[], home: string): string {
  const own = places.filter((p) => !p.worktree);
  const all = new Map<string, { machine: string; parts: string[]; fold: boolean }>();
  for (const { dir, machine = "" } of own.length ? own : places) {
    const path = short(dir, machine ? "" : home) || "/";
    const fold = windowsPath(path, home);
    const key = `${machine}\n${fold ? path.toLowerCase() : path}`;
    if (!all.has(key)) all.set(key, { machine, parts: path === "/" ? [""] : path.split("/"), fold });
  }
  const [first, ...rest] = all.values();
  let n = first.parts.length;
  for (const p of rest) {
    if (p.machine !== first.machine) n = 0;
    const same = (a: string, b: string | undefined) => a === b || (first.fold && a.toLowerCase() === b?.toLowerCase());
    n = Math.min(n, p.parts.length);
    for (let i = 0; i < n; i++) if (!same(first.parts[i], p.parts[i])) n = i;
  }
  if (rest.length && n <= rootOf(first.parts)) return `In ${all.size} folders`;
  const path = first.parts.slice(0, n).join("/");
  // A drive or `/` alone keeps its slash: `D:` is no folder's name.
  return `${first.machine ? `${first.machine} · ` : ""}${/^(?:[a-z]:)?$/i.test(path) ? `${path}/` : path}`;
}

/** Each folder's line: its description, else the one the person's agent wrote, else `extension` for one an extension fills (`view`), else the folder its sessions share, else `No sessions yet`. One pass over them. */
export function folderLines(folders: readonly { name: string; description?: string; written?: string; view?: string }[], rows: ReadonlyMap<string, readonly Place[]>, home: string): Map<string, string> {
  return new Map(folders.map((f) => [f.name, f.description || f.written || (f.view ? "extension" : rows.get(f.name)?.length ? shared(rows.get(f.name)!, home) : "No sessions yet")]));
}

/** The search holds: empty, or any of the texts has it (case aside). */
export const matches = (query: string, ...names: (string | undefined)[]) => {
  const q = query.trim().toLowerCase();
  return !q || names.some((n) => n?.toLowerCase().includes(q));
};

/**
 * The folders the rail lists, by name and in the file's order. A filter keeps a folder whose name has it or one of
 * whose sessions' name has it; a session naming no folder that exists counts in the first one (`folderOf`), never in
 * one an extension fills (`view`).
 */
export function keep(folders: { name: string; view?: string }[], sessions: Row[], query: string): string[] {
  const own = folders.filter((f) => !f.view);
  const known = new Set(own.map((f) => f.name));
  const of = (s: Row) => (s.folder && known.has(s.folder) ? s.folder : own[0]?.name);
  return folders.filter((f) => matches(query, f.name) || sessions.some((s) => of(s) === f.name && matches(query, s.name))).map((f) => f.name);
}

/** The row after (`by` 1) or before (-1) `at` among `keys`, staying at the ends; the first when `at` is not there. */
export function step(keys: string[], at: string | null, by: 1 | -1): string | null {
  if (!keys.length) return null;
  const i = at === null ? -1 : keys.indexOf(at);
  if (i < 0) return keys[by === 1 ? 0 : keys.length - 1];
  return keys[Math.max(0, Math.min(keys.length - 1, i + by))];
}

/** A folder row measured in the window's points. */
export interface Spot {
  name: string;
  y: number;
  h: number;
}

/**
 * What a release at `y` does with the folder `dragged`: it lands above the folder it is over (its lower half: above
 * the next one). Returns that folder's name, or null for last; undefined: nothing there, or the place it is already.
 */
export function dropFolder(spots: Spot[], y: number, dragged: string): string | null | undefined {
  const rows = [...spots].sort((a, b) => a.y - b.y);
  const i = rows.findIndex((s) => y >= s.y && y < s.y + s.h);
  if (i < 0 || rows[i].name === dragged) return undefined;
  const rest = rows.filter((r) => r.name !== dragged);
  return rest[rest.indexOf(rows[i]) + (y >= rows[i].y + rows[i].h / 2 ? 1 : 0)]?.name ?? null;
}

/**
 * One timer for every working mark (the rail's, the strip's): `step` runs every `ms` while one of them (`who`) shows
 * work and `live` holds (motion on, the window seen), and the timer stops otherwise: none runs while the window is
 * minimized or hidden. Returns the function each caller tells its state to.
 */
export function ticker(step: () => void, ms = 100): (who: string, working: boolean, live: boolean) => void {
  const on = new Set<string>();
  let timer: number | undefined;
  const tick = () => {
    step();
    timer = setTimeout(tick, ms);
  };
  return (who, working, live) => {
    if (working) on.add(who);
    else on.delete(who);
    const run = live && on.size > 0;
    if (run && timer === undefined) timer = setTimeout(tick, ms);
    if (!run && timer !== undefined) {
      clearTimeout(timer);
      timer = undefined;
    }
  };
}
