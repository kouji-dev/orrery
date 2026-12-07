// The rail's data with no drawing and no imports (node runs it as it is, `raildata.test.ts`): a session's directory
// as the rail writes it, the folders and sessions the filter keeps, the j / k walk, and where a drag lands.

/** What the rail reads of a session (`sessions.ts` `Session`). */
export interface Row {
  name: string;
  folder?: string;
  dir?: string;
  branch?: string;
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

/** A row's tooltip: its name, its directory and branch, and the last notification when there is one. */
export const tip = (s: Row, home: string, note?: string) => [s.name, `${short(s.dir, home)}${s.branch ? ` · ${s.branch}` : ""}`, note].filter(Boolean).join("\n");

/** The search holds: empty, or any of the texts has it (case aside). */
export const matches = (query: string, ...names: (string | undefined)[]) => {
  const q = query.trim().toLowerCase();
  return !q || names.some((n) => n?.toLowerCase().includes(q));
};

export interface Groups<T> {
  /** In no folder, or in one that is gone: listed first. */
  loose: T[];
  folders: { name: string; rows: T[] }[];
}

/**
 * The rail's lists, in the file's order. A filter keeps a session whose name, folder or directory has it, and a
 * folder whose name has it whole; a folder with nothing kept goes.
 */
export function group<T extends Row>(folders: { name: string }[], sessions: T[], query: string, home: string): Groups<T> {
  const known = new Set(folders.map((f) => f.name));
  const hit = (s: T) => matches(query, s.name, s.folder, short(s.dir, home));
  const loose = sessions.filter((s) => !(s.folder && known.has(s.folder)) && hit(s));
  const out = folders
    .map((f) => ({ name: f.name, whole: !!query.trim() && matches(query, f.name), rows: sessions.filter((s) => s.folder === f.name) }))
    .map((f) => ({ name: f.name, rows: f.whole ? f.rows : f.rows.filter(hit), keep: !query.trim() || f.whole }))
    .filter((f) => f.keep || f.rows.length)
    .map(({ name, rows }) => ({ name, rows }));
  return { loose, folders: out };
}

/** The row after (`by` 1) or before (-1) `at` among `keys`, staying at the ends; the first when `at` is not there. */
export function step(keys: string[], at: string | null, by: 1 | -1): string | null {
  if (!keys.length) return null;
  const i = at === null ? -1 : keys.indexOf(at);
  if (i < 0) return keys[by === 1 ? 0 : keys.length - 1];
  return keys[Math.max(0, Math.min(keys.length - 1, i + by))];
}

/**
 * A part of the rail a drag can land on, measured in the window's points: a session's `row` (its `folder`), a
 * folder's `head`, its whole `group` (head and rows), its `empty` line, or the `top` area of the sessions in no folder.
 */
export interface Spot {
  kind: "row" | "head" | "group" | "empty" | "top";
  /** The session's or the folder's name; empty for `top`. */
  name: string;
  /** A row's folder; null in none. */
  folder: string | null;
  y: number;
  h: number;
}

/** Where a session lands (`sessionMove`'s `folder` and `before`), or a folder (`folderMove`'s `before`). */
export type Drop = { kind: "session"; folder: string | null; before: string | null; into?: boolean } | { kind: "folder"; before: string | null };

const inside = (s: Spot, y: number) => y >= s.y && y < s.y + s.h;

/**
 * What a release at `y` does with the session or folder `dragged`: over a row, above it (its lower half: above the
 * next row of its folder, else last there); over a folder's head or its empty line, last in it; over the top area,
 * last in no folder. A folder lands above the folder it is over (its lower half: above the next one). Null: nothing
 * there, or the place it is already.
 */
export function dropAt(spots: Spot[], y: number, dragged: { kind: "session" | "folder"; name: string }): Drop | null {
  if (dragged.kind === "folder") {
    const groups = spots.filter((s) => s.kind === "group").sort((a, b) => a.y - b.y);
    const i = groups.findIndex((g) => inside(g, y));
    if (i < 0 || groups[i].name === dragged.name) return null;
    const lower = y >= groups[i].y + groups[i].h / 2;
    const rest = groups.filter((g) => g.name !== dragged.name);
    const at = rest.indexOf(groups[i]) + (lower ? 1 : 0);
    return { kind: "folder", before: rest[at]?.name ?? null };
  }
  const rows = spots.filter((s) => s.kind === "row").sort((a, b) => a.y - b.y);
  const row = rows.find((r) => inside(r, y));
  if (row) {
    if (row.name === dragged.name) return null;
    if (y < row.y + row.h / 2) return { kind: "session", folder: row.folder, before: row.name };
    const same = rows.filter((r) => r.folder === row.folder && r.name !== dragged.name);
    return { kind: "session", folder: row.folder, before: same[same.indexOf(row) + 1]?.name ?? null };
  }
  const head = spots.find((s) => (s.kind === "head" || s.kind === "empty") && inside(s, y));
  if (head) return { kind: "session", folder: head.name, before: null, into: true };
  if (spots.some((s) => s.kind === "top" && inside(s, y))) return { kind: "session", folder: null, before: null };
  return null;
}

/** Throws on the first wrong answer: `raildata.test.ts` runs it under node. */
export function selfCheck(): void {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  eq([short(undefined, "C:/Users/me"), short("C:\\Users\\me", "C:/Users/me"), short("c:/users/me/code/pay", "C:\\Users\\me\\"), short("D:/x/", "C:/Users/me"), short("C:/Users/mex", "C:/Users/me")], ["~", "~", "~/code/pay", "D:/x", "C:/Users/mex"], "short");
  eq([tip({ name: "api", dir: "C:/Users/me/code/pay", branch: "main" }, "C:/Users/me"), tip({ name: "sh" }, "C:/Users/me", "Build done")], ["api\n~/code/pay · main", "sh\n~\nBuild done"], "tip");
  eq([matches("", "a"), matches("API", "fix", "api-svc"), matches("zz", "a", undefined)], [true, true, false], "matches");
  eq([step(["a", "b", "c"], "a", 1), step(["a", "b", "c"], "c", 1), step(["a", "b"], "a", -1), step(["a", "b"], null, 1), step(["a", "b"], "x", -1), step([], "a", 1)], ["b", "c", "a", "a", "b", null], "step");

  const F = [{ name: "pay" }, { name: "infra" }, { name: "empty" }];
  const S: Row[] = [{ name: "shell" }, { name: "api", folder: "pay", dir: "C:/u/code/payments" }, { name: "lost", folder: "gone" }, { name: "tf", folder: "infra", dir: "C:/u/code/infra" }];
  const names = (g: Groups<Row>) => [g.loose.map((s) => s.name), g.folders.map((f) => `${f.name}:${f.rows.map((r) => r.name).join(",")}`)];
  eq(names(group(F, S, "", "C:/u")), [["shell", "lost"], ["pay:api", "infra:tf", "empty:"]], "no filter: every folder, a gone folder's session loose");
  eq(names(group(F, S, "payments", "C:/u")), [[], ["pay:api"]], "by directory");
  eq(names(group(F, S, "infra", "C:/u")), [[], ["infra:tf"]], "a folder's name keeps it whole");
  eq(names(group(F, S, "emp", "C:/u")), [[], ["empty:"]], "an empty folder found by name");

  // Two loose rows, then pay's head and one row, then infra's head, empty line; the top area round the loose rows.
  const spots: Spot[] = [
    { kind: "top", name: "", folder: null, y: 0, h: 100 },
    { kind: "row", name: "a", folder: null, y: 0, h: 50 },
    { kind: "row", name: "b", folder: null, y: 50, h: 50 },
    { kind: "group", name: "pay", folder: null, y: 100, h: 80 },
    { kind: "head", name: "pay", folder: null, y: 100, h: 30 },
    { kind: "row", name: "c", folder: "pay", y: 130, h: 50 },
    { kind: "group", name: "infra", folder: null, y: 180, h: 60 },
    { kind: "head", name: "infra", folder: null, y: 180, h: 30 },
    { kind: "empty", name: "infra", folder: null, y: 210, h: 30 },
  ];
  const s = (name: string) => ({ kind: "session" as const, name });
  eq(dropAt(spots, 55, s("c")), { kind: "session", folder: null, before: "b" }, "upper half: above the row");
  eq(dropAt(spots, 90, s("c")), { kind: "session", folder: null, before: null }, "lower half of the last: last of its folder");
  eq(dropAt(spots, 30, s("c")), { kind: "session", folder: null, before: "b" }, "lower half: above the next");
  eq(dropAt(spots, 30, s("b")), { kind: "session", folder: null, before: null }, "the next is itself: last");
  eq(dropAt(spots, 60, s("b")), null, "onto itself");
  eq(dropAt(spots, 110, s("a")), { kind: "session", folder: "pay", before: null, into: true }, "a head: into");
  eq(dropAt(spots, 220, s("a")), { kind: "session", folder: "infra", before: null, into: true }, "an empty folder's line: into");
  eq(dropAt(spots, 500, s("a")), null, "nothing there");
  const f = (name: string) => ({ kind: "folder" as const, name });
  eq(dropAt(spots, 110, f("infra")), { kind: "folder", before: "pay" }, "a folder above another");
  eq(dropAt(spots, 230, f("pay")), { kind: "folder", before: null }, "lower half of the last: last");
  eq(dropAt(spots, 120, f("pay")), null, "a folder onto itself");
  eq(dropAt(spots, 20, f("pay")), null, "a folder over the loose rows");
}
