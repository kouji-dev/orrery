// What the Files views know, apart from drawing: read a folder, turn what was read into the Tree's items, read a
// file as text, and run one read per folder at a time.

import { listDir, readTextFile, type DirEntry, type Result } from "@getorrery/app";

export type Problem = { why: string; fix: string };
export type Listing = { ok: true; entries: DirEntry[] } | ({ ok: false } & Problem);
export type Doc = { ok: true; text: string } | ({ ok: false } & Problem);

/** One row of nsh's `Tree`: a folder has children, a file none. */
export interface Item {
  id: string;
  label: string;
  children: Item[];
  disabled?: boolean;
}

/** What the person is shown in the file tab, shared by the tree and the tab (`setShared("open", …)`). */
export interface Open {
  path: string;
  /** The agent's folder, to show the path inside it. */
  root: string;
}

const HIDDEN = new Set([".git"]);

/** `dir` + `name`, with the separator `dir` already uses. */
export function join(dir: string, name: string): string {
  if (/[\\/]$/.test(dir)) return dir + name;
  return dir + (dir.includes("\\") && !dir.includes("/") ? "\\" : "/") + name;
}

export function parentOf(path: string): string {
  const i = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return i <= 0 ? path : path.slice(0, i);
}

export function baseName(path: string): string {
  return path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1);
}

/** `path` inside `root`, as `src/a.ts`; the whole path when it is not inside. */
export function relative(root: string, path: string): string {
  const r = root.replace(/[\\/]+$/, "");
  return path.startsWith(r) && /[\\/]/.test(path[r.length] ?? "") ? path.slice(r.length + 1) : path;
}

/** Folders first, then files, each by name; `.git` left out. */
export function sortEntries(entries: DirEntry[]): DirEntry[] {
  return entries
    .filter((e) => !HIDDEN.has(e.name))
    .sort((a, b) => Number(b.kind === "dir") - Number(a.kind === "dir") || a.name.localeCompare(b.name));
}

function problem(r: Result<unknown>): Problem {
  if (r.ok) return { why: "", fix: "" };
  if ("refused" in r) return r.refused;
  return { why: r.error, fix: "Check that the machine is connected, then press r." };
}

export async function loadDir(path: string): Promise<Listing> {
  const r = await listDir(path);
  return r.ok ? { ok: true, entries: sortEntries(r.value) } : { ok: false, ...problem(r) };
}

/**
 * The Tree's items under `dir`. A folder not read yet holds one disabled `…` row, so it can be expanded (and is
 * read then); an empty folder holds `(empty)`. Ids are paths; a placeholder's id has a NUL, which no path has.
 */
export function toItems(dir: string, listings: ReadonlyMap<string, Listing>, expanded: ReadonlySet<string> = new Set()): Item[] {
  const l = listings.get(dir);
  if (!l) return [{ id: `${dir}\0…`, label: "…", children: [], disabled: true }];
  if (!l.ok) return [{ id: `${dir}\0✗`, label: `✗ ${l.why}`, children: [], disabled: true }];
  if (l.entries.length === 0) return [{ id: `${dir}\0empty`, label: "(empty)", children: [], disabled: true }];
  return l.entries.map((e) => {
    const path = join(dir, e.name);
    // ▸ and ▾ say folder, closed or open, without colour.
    return e.kind === "dir"
      ? { id: path, label: `${expanded.has(path) ? "▾" : "▸"} ${e.name}/`, children: toItems(path, listings, expanded) }
      : { id: path, label: `  ${e.name}`, children: [] };
  });
}

/** Whether `path` was listed as a folder by its parent's read. */
export function isDir(path: string, listings: ReadonlyMap<string, Listing>): boolean {
  const l = listings.get(parentOf(path));
  return !!l?.ok && l.entries.some((e) => e.kind === "dir" && e.name === baseName(path));
}

/** A file's text; a file with a NUL in its first 8000 characters is binary and not shown. */
export async function loadFile(path: string): Promise<Doc> {
  const r = await readTextFile(path);
  if (!r.ok) return { ok: false, ...problem(r) };
  if (r.value.slice(0, 8000).includes("\0")) {
    return { ok: false, why: "This looks like a binary file.", fix: "Files shows text only; open it with another program." };
  }
  return { ok: true, text: r.value };
}

/**
 * One run per key at a time: a call for a key already running asks for one more run after it, not one each
 * (a watch may report many changes at once).
 */
export function serialByKey(work: (key: string) => Promise<void>): (key: string) => Promise<void> {
  const running = new Set<string>();
  const again = new Set<string>();
  return async (key) => {
    if (running.has(key)) {
      again.add(key);
      return;
    }
    running.add(key);
    try {
      do {
        again.delete(key);
        await work(key);
      } while (again.has(key));
    } finally {
      running.delete(key);
    }
  };
}
