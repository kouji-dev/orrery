// The rail's data with no drawing and no imports (node runs it as it is, `raildata.test.ts`): a session's directory
// as the rail writes it, the folders the filter keeps, the j / k walk, and where a folder drag lands.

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

/** The search holds: empty, or any of the texts has it (case aside). */
export const matches = (query: string, ...names: (string | undefined)[]) => {
  const q = query.trim().toLowerCase();
  return !q || names.some((n) => n?.toLowerCase().includes(q));
};

/**
 * The folders the rail lists, by name and in the file's order. A filter keeps a folder whose name has it or one of
 * whose sessions' name has it; a session naming no folder that exists counts in the first one (`folderOf`).
 */
export function keep(folders: { name: string }[], sessions: Row[], query: string): string[] {
  const known = new Set(folders.map((f) => f.name));
  const of = (s: Row) => (s.folder && known.has(s.folder) ? s.folder : folders[0]?.name);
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
