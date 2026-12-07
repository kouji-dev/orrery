// The tree's filter, apart from drawing: every file of the agent's folder (git's list: what .gitignore names is left
// out), the ones whose path holds the typed letters in order, and those as a tree with their folders opened.

import { exec } from "@getorrery/app";
import { gitPath, join, type Item, type Listing } from "./files";

/** The most matches drawn; past it the tree says how many more. */
export const FILTER_CAP = 500;

/** The indices in `text` of `query`'s letters, in order, any case, spaces ignored (the old ADE's match); null: none. */
export function subsequence(text: string, query: string): number[] | null {
  const t = text.toLowerCase();
  const q = query.toLowerCase().replace(/\s+/g, "");
  const idx: number[] = [];
  let from = 0;
  for (const c of q) {
    const i = t.indexOf(c, from);
    if (i < 0) return null;
    idx.push(i);
    from = i + 1;
  }
  return idx;
}

export interface Match {
  /** Inside the agent's folder, with `/`. */
  rel: string;
  /** Where the letters matched in `rel`. */
  idx: number[];
}

/** The paths that match `query`, at most `cap`, and how many more matched. */
export function filterPaths(paths: readonly string[], query: string, cap = FILTER_CAP): { matches: Match[]; more: number } {
  const matches: Match[] = [];
  let more = 0;
  if (!query.trim()) return { matches, more };
  for (const rel of paths) {
    const idx = subsequence(rel, query);
    if (!idx) continue;
    if (matches.length < cap) matches.push({ rel, idx });
    else more++;
  }
  return { matches, more };
}

/** `name` in runs, each marked or not by `idx` (the matched letters): what the row draws, the marked ones in the accent. */
export function segments(name: string, idx: readonly number[] = []): { text: string; on: boolean }[] {
  const out: { text: string; on: boolean }[] = [];
  for (let i = 0; i < name.length; i++) {
    const on = idx.includes(i);
    const last = out[out.length - 1];
    if (last && last.on === on) last.text += name[i];
    else out.push({ text: name[i], on });
  }
  return out;
}

/**
 * The matches as the Tree's items under `root`: each with every folder above it, folders first, then by name; the
 * folders' ids (all opened); and, by id, where the letters matched in the row's own name.
 */
export function matchTree(root: string, matches: readonly Match[]): { items: Item[]; folders: string[]; marks: Map<string, number[]> } {
  type Node = { item: Item; dirs: Map<string, Node>; files: Item[] };
  const top: Node = { item: { id: root, label: "", children: [] }, dirs: new Map(), files: [] };
  const folders: string[] = [];
  const marks = new Map<string, number[]>();
  for (const m of matches) {
    const parts = m.rel.split("/");
    let at = top;
    let path = root;
    parts.slice(0, -1).forEach((name) => {
      path = join(path, name);
      let next = at.dirs.get(name);
      if (!next) {
        next = { item: { id: path, label: `${name}/`, children: [] }, dirs: new Map(), files: [] };
        at.dirs.set(name, next);
        folders.push(path);
      }
      at = next;
    });
    const name = parts[parts.length - 1];
    const id = join(path, name);
    at.files.push({ id, label: name, children: [] });
    const offset = m.rel.length - name.length;
    marks.set(id, m.idx.filter((i) => i >= offset).map((i) => i - offset));
  }
  const build = (n: Node): Item[] => [
    ...[...n.dirs.entries()].sort(([a], [b]) => a.localeCompare(b)).map(([, d]) => ({ ...d.item, children: build(d) })),
    ...n.files.sort((a, b) => a.label.localeCompare(b.label)),
  ];
  return { items: build(top), folders, marks };
}

/** The files of the folders read so far, inside `root` with `/`: what the filter searches when git cannot list. */
export function listedPaths(root: string, listings: ReadonlyMap<string, Listing>): string[] {
  const out: string[] = [];
  for (const [dir, l] of listings) if (l.ok) for (const e of l.entries) if (e.kind !== "dir") out.push(gitPath(root, join(dir, e.name)));
  return out.filter((p) => !/^[A-Za-z]:|^\//.test(p)).sort();
}

export type FileList = { ok: true; paths: string[]; capped: boolean } | { ok: false; why: string };

/**
 * Every file under `cwd` that git lists (tracked, and untracked not ignored), with `/`. The exec's output cap (4 MiB)
 * is the walk's cap: `capped` says the list was cut. Not a repository, or no git: why, so the filter says so.
 */
export async function listAll(cwd: string): Promise<FileList> {
  const r = await exec("git", ["--no-optional-locks", "ls-files", "--cached", "--others", "--exclude-standard", "-z"], { cwd });
  if (!r.ok) return { ok: false, why: "refused" in r ? `${r.refused.why} ${r.refused.fix}` : r.error };
  if (r.value.code !== 0) return { ok: false, why: "This folder is not a git repository: the filter searches the opened folders only." };
  const paths = r.value.stdout.split("\0").filter(Boolean);
  // A cut list's last path may be half a path.
  if (r.value.truncated) paths.pop();
  return { ok: true, paths: [...new Set(paths)], capped: r.value.truncated };
}
