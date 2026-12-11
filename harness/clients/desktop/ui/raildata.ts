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

/** Throws on the first wrong answer: `raildata.test.ts` runs it under node. */
export function selfCheck(): void {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  eq([short(undefined, "C:/Users/me"), short("C:\\Users\\me", "C:/Users/me"), short("c:/users/me/code/pay", "C:\\Users\\me\\"), short("D:/x/", "C:/Users/me"), short("C:/Users/mex", "C:/Users/me")], ["~", "~", "~/code/pay", "D:/x", "C:/Users/mex"], "short");
  eq([matches("", "a"), matches("API", "fix", "api-svc"), matches("zz", "a", undefined)], [true, true, false], "matches");
  eq([step(["a", "b", "c"], "a", 1), step(["a", "b", "c"], "c", 1), step(["a", "b"], "a", -1), step(["a", "b"], null, 1), step(["a", "b"], "x", -1), step([], "a", 1)], ["b", "c", "a", "a", "b", null], "step");

  const F = [{ name: "pay" }, { name: "infra" }, { name: "empty" }];
  const S: Row[] = [{ name: "api", folder: "pay" }, { name: "lost", folder: "gone" }, { name: "tf", folder: "infra" }];
  eq([keep(F, S, ""), keep(F, S, "tf"), keep(F, S, "lost"), keep(F, S, "emp"), keep(F, S, "zz")], [["pay", "infra", "empty"], ["infra"], ["pay"], ["empty"], []], "keep: a session's name, a gone folder's session in the first");

  const spots: Spot[] = [{ name: "pay", y: 0, h: 20 }, { name: "infra", y: 20, h: 20 }, { name: "empty", y: 40, h: 20 }];
  eq([dropFolder(spots, 45, "pay"), dropFolder(spots, 55, "pay"), dropFolder(spots, 5, "empty"), dropFolder(spots, 5, "pay"), dropFolder(spots, 500, "pay"), dropFolder(spots, 25, "empty")], ["empty", null, "pay", undefined, undefined, "infra"], "dropFolder");
}
