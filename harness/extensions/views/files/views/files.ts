// What the Files views know, apart from drawing: read a folder, turn what was read into the Tree's items, read and
// write a file as text, open a file in the File tab, and run one read per folder at a time.

import {
  command,
  exec,
  listDir,
  openTab,
  readTextFile,
  run,
  setShared,
  writeTextFile,
  type DirEntry,
  type Result,
} from "@getorrery/app";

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
  /** The line to put the caret on, from 1. */
  line?: number;
  /** When it was asked: the same file asked again is shown again. */
  at?: number;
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
  // Either slash, and a Windows drive in either case: git says `C:/x`, the agent's folder may say `c:\x`.
  const norm = (p: string) => p.replace(/\\/g, "/");
  const r = norm(root).replace(/\/+$/, "");
  const p = norm(path);
  const inside = /^[A-Za-z]:/.test(r) ? p.toLowerCase().startsWith(r.toLowerCase()) : p.startsWith(r);
  return inside && p[r.length] === "/" ? path.slice(r.length + 1) : path;
}

/** Folders first, then files, each by name; `.git` left out. */
export function sortEntries(entries: DirEntry[]): DirEntry[] {
  return entries
    .filter((e) => !HIDDEN.has(e.name))
    .sort((a, b) => Number(b.kind === "dir") - Number(a.kind === "dir") || a.name.localeCompare(b.name));
}

const DENIED = /permission denied|access is denied|os error 5\b|EACCES|EPERM/i;
const GONE = /no such file|not found|cannot find the (file|path)|os error [23]\b|ENOENT/i;

const RECONNECT = "Check that the machine is connected, then press r.";
export function problem(r: Result<unknown>, fix = RECONNECT): Problem {
  if (r.ok) return { why: "", fix: "" };
  if ("refused" in r) return r.refused;
  if (DENIED.test(r.error)) return { why: r.error, fix: "Your user may not open this: give it access in the system, or work in another folder." };
  // Gone since it was listed (deleted, moved, another branch): the machine is not the trouble.
  if (fix === RECONNECT && GONE.test(r.error)) return { why: r.error, fix: "It is no longer there: press r in Files to read the folder again, then pick another." };
  return { why: r.error, fix };
}

export async function loadDir(path: string): Promise<Listing> {
  const r = await listDir(path);
  return r.ok ? { ok: true, entries: sortEntries(r.value) } : { ok: false, ...problem(r) };
}

/**
 * The Tree's items under `dir`. A folder not read yet holds one disabled `…` row, so it can be expanded (and is
 * read then); an empty folder holds `(empty)`. Ids are paths; a placeholder's id has a NUL, which no path has.
 */
export function toItems(dir: string, listings: ReadonlyMap<string, Listing>): Item[] {
  const l = listings.get(dir);
  if (!l) return [{ id: `${dir}\0…`, label: "…", children: [], disabled: true }];
  if (!l.ok) return [{ id: `${dir}\0✗`, label: `✗ ${l.why}`, children: [], disabled: true }];
  if (l.entries.length === 0) return [{ id: `${dir}\0empty`, label: "(empty)", children: [], disabled: true }];
  return l.entries.map((e) => {
    const path = join(dir, e.name);
    // The label is the name only: the Tree's row draws the ▸/▾, and typeahead matches the name.
    return e.kind === "dir"
      ? { id: path, label: `${e.name}/`, children: toItems(path, listings) }
      : { id: path, label: e.name, children: [] };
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

// ── Editing ─────────────────────────────────────────────────────────────────

/**
 * The Editor's text as the file is written: with the line endings of `base` (what was read: CRLF when it had
 * any) and its final newline when it had one. The Editor hands back `\n` only (nsh-base `editor/buffer.rs`).
 */
export function toDisk(text: string, base: string): string {
  let t = text.replace(/\r\n?/g, "\n");
  if (base.endsWith("\n") && !t.endsWith("\n")) t += "\n";
  return base.includes("\r\n") ? t.replace(/\n/g, "\r\n") : t;
}

/** Whether saving `text` would change the file that held `base`. */
export function isModified(text: string, base: string): boolean {
  return text !== base && toDisk(text, base) !== base;
}

/** Write what `toDisk` gave; a refusal or error says why and the fix. */
export async function saveText(path: string, disk: string): Promise<{ ok: true } | ({ ok: false } & Problem)> {
  const r = await writeTextFile(path, disk);
  return r.ok ? { ok: true } : { ok: false, ...problem(r, "Check that the machine is connected, then press ctrl+s again.") };
}

/** What a change on disk means for the open file: nothing (`same`), unsaved edits it must not replace, or the file to show. */
export type DiskChange = "same" | "stale" | Doc;

/**
 * Read the file again after its watch fired. `now` is read after the read: the buffer, what was read or saved
 * last (`base`), and what a save in flight is writing, so the change a save of our own makes is `same`.
 */
export async function readChange(
  path: string,
  now: () => { base: string; text: string; writing?: string },
): Promise<DiskChange> {
  const d = await loadFile(path);
  const n = now();
  if (d.ok && (d.text === n.base || d.text === n.writing)) return "same";
  return isModified(n.text, n.base) ? "stale" : d;
}

// ── Changes since the last commit ───────────────────────────────────────────

/** Text with `\n` line ends, as the Editor holds it: what two versions of a file are compared as. */
export const lf = (text: string) => text.replace(/\r\n?/g, "\n");

const here = (path: string) => ({ cwd: parentOf(path) });

/**
 * The file as the last commit has it, with `\n` line ends; `undefined` when there is nothing to compare with: a
 * file not committed yet, a folder that is no repository, `git` missing or not allowed, or a binary file.
 */
export async function loadCommitted(path: string): Promise<string | undefined> {
  const r = await exec("git", ["--no-optional-locks", "show", `HEAD:./${baseName(path)}`], here(path));
  if (!r.ok || r.value.code !== 0 || r.value.stdout.slice(0, 8000).includes("\0")) return undefined;
  return lf(r.value.stdout);
}

/** Whether git says the file is deleted, in the folder or in the index. */
export async function isDeleted(path: string): Promise<boolean> {
  const r = await exec("git", ["--no-optional-locks", "status", "--porcelain=v1", "--", `./${baseName(path)}`], here(path));
  return r.ok && r.value.code === 0 && /^(D.|.D) /.test(r.value.stdout);
}

/**
 * Where each change starts in the file, as lines from 0, from `git diff -U0`: `@@ -4,2 +5,2 @@` is line 4. Lines
 * removed with none put there (`+5,0`) count as the line after them.
 */
export function changedLines(diff: string): number[] {
  return [...diff.matchAll(/^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@/gm)].map((m) => Math.max(0, Number(m[1]) - (m[2] === "0" ? 0 : 1)));
}

/** The changed lines of the file as it is saved, against the last commit; none when git has nothing to say. */
export async function loadChangedLines(path: string): Promise<number[]> {
  const r = await exec("git", ["--no-optional-locks", "diff", "-U0", "--no-color", "HEAD", "--", `./${baseName(path)}`], here(path));
  return r.ok && r.value.code === 0 ? changedLines(r.value.stdout) : [];
}

/** The change to go to from line `caret`: the next one down (`by` 1) or up (-1), around the ends; none without changes. */
export function nextChange(lines: readonly number[], caret: number, by: 1 | -1): number | undefined {
  if (!lines.length) return undefined;
  if (by > 0) return lines.find((l) => l > caret) ?? lines[0];
  return [...lines].reverse().find((l) => l < caret) ?? lines[lines.length - 1];
}

/** What a search found, as nsh's Editor reports it (`onSearchChange`). */
export interface Found {
  count: number;
  current?: number | null;
  error?: string | null;
}

/** What the find row says of a search: `3 of 6`, `6 matches` before a match is picked, `no results`, or why not. */
export function foundText(query: string, r: Found): { text: string; bad: boolean } {
  if (r.error) return { text: `not a regular expression: ${r.error}`, bad: true };
  if (!query) return { text: "", bad: false };
  if (!r.count) return { text: "no results", bad: true };
  // nsh counts 10 000 matches at most.
  const count = r.count >= 10000 ? "10 000+" : String(r.count);
  return { text: typeof r.current === "number" ? `${r.current + 1} of ${count}` : `${count} ${r.count === 1 ? "match" : "matches"}`, bad: false };
}

/** The line (from 0) a typed line number means in a text of `count` lines, or why it is none. */
export function lineAt(typed: string, count: number): { line: number } | { why: string } {
  const n = Number(typed.trim());
  if (!typed.trim() || !Number.isInteger(n) || n < 1) return { why: "type a line number" };
  return n > count ? { why: `the file has ${count} ${count === 1 ? "line" : "lines"}` } : { line: n - 1 };
}

/** The longest line shown with its syntax colours. With a changed line past it (40,000 characters, a generated
 * page), nsh's highlighter did not come back, and every file opened after it drew no row: such a file is shown plain. */
export const LONG_LINE = 10_000;

/** A line of `text` is longer than `LONG_LINE`. */
export function hasLongLine(text: string): boolean {
  for (let from = 0; ; ) {
    const end = text.indexOf("\n", from);
    if ((end < 0 ? text.length : end) - from > LONG_LINE) return true;
    if (end < 0) return false;
    from = end + 1;
  }
}

// ── Opening a file ──────────────────────────────────────────────────────────

/** The command another view runs to open a file here: `run("open-file", [path, root])`. */
export const OPEN_FILE = "open-file";

/** Show `path` in the File tab, at `line` (from 1); `root` is the folder its name is shown inside (default the file's own folder). */
export function openInTab(path: string | undefined, root: string | undefined, line?: number): void {
  if (!path || path.includes("\0")) return;
  setShared("open", { path, root: root || parentOf(path), at: Date.now(), ...(line && line > 0 ? { line } : {}) } satisfies Open);
  void openTab("file", { title: baseName(path) });
}

/** Serve `open-file [path, root, line]`; a missing root is `fallbackRoot()` (the focused agent's folder). */
export function serveOpenFile(fallbackRoot: () => string | undefined): () => void {
  return command(OPEN_FILE, ([path, root, line]) => openInTab(path, root || fallbackRoot(), Number(line) || undefined));
}

// ── Changing the tree ───────────────────────────────────────────────────────
// Files and folders change only inside the agent's folder: a path outside it is refused here, before any call.
// A new file is a write (checked by the node against `[requires] write`); a new folder, a rename, a delete, a copy
// and a reveal are app commands (`fs.mkdir`, `fs.rename`, `fs.remove`, `clipboard`, `reveal`).

export type Done = { ok: true } | ({ ok: false } & Problem);

/** Whether `path` is under `root`, and not `root` itself; a `..` step never is. */
export function inside(root: string, path: string): boolean {
  const rel = relative(root, path);
  return rel !== path && rel !== "" && !rel.split(/[\\/]/).includes("..");
}

/** Why `name` cannot be made in a folder holding `taken`; "" when it can. */
export function badName(name: string, taken: readonly string[] = []): string {
  const n = name.trim();
  if (!n) return "Type a name.";
  if (n === "." || n === "..") return "Pick another name.";
  if (/[\\/]/.test(n)) return "A name has no / or \\: make the folder first.";
  if (/[<>:"|?*\0]/.test(n)) return 'A name cannot hold < > : " | ? *.';
  if (taken.some((t) => t.toLowerCase() === n.toLowerCase())) return `${n} is already there: pick another name.`;
  return "";
}

/** The names a folder holds, as last read. */
export function namesIn(dir: string, listings: ReadonlyMap<string, Listing>): string[] {
  const l = listings.get(dir);
  return l?.ok ? l.entries.map((e) => e.name) : [];
}

const outside = (root: string): Done => ({ ok: false, why: "That is outside the agent's folder.", fix: `Files changes only what is inside ${root}.` });

/** An app command's answer; a command this Orrery does not serve says to update. */
async function app(name: string, args: string[], what: string): Promise<Done> {
  const r = await run(name, args);
  if (r.ok) return { ok: true };
  if ("refused" in r) return { ok: false, ...r.refused };
  if (/is not a command/.test(r.error)) return { ok: false, why: `This Orrery cannot ${what} yet.`, fix: "Update Orrery, or do it in the agent's terminal." };
  return { ok: false, ...problem(r) };
}

/** A new empty file `name` in `dir`. */
export async function createFile(root: string, dir: string, name: string): Promise<Done> {
  const path = join(dir, name.trim());
  if (!inside(root, path)) return outside(root);
  const r = await writeTextFile(path, "");
  return r.ok ? { ok: true } : { ok: false, ...problem(r) };
}

export async function createFolder(root: string, dir: string, name: string): Promise<Done> {
  const path = join(dir, name.trim());
  return inside(root, path) ? app("fs.mkdir", [path], "make a folder") : outside(root);
}

/** `path` renamed to `name`, in the same folder. */
export async function renamePath(root: string, path: string, name: string): Promise<Done> {
  const to = join(parentOf(path), name.trim());
  return inside(root, path) && inside(root, to) ? app("fs.rename", [path, to], "rename") : outside(root);
}

/** `path` deleted, a folder with all it holds. */
export async function removePath(root: string, path: string): Promise<Done> {
  return inside(root, path) ? app("fs.remove", [path], "delete") : outside(root);
}

/** `text` on the system clipboard. */
export const copyText = (text: string) => app("clipboard", [text], "copy");

/** `path` shown in the system's file manager (this computer only). */
export const revealPath = (path: string) => app("reveal", [path], "show a file in the file manager");

/** Where a new file or folder goes: the selected folder, the selected file's folder, else the root. */
export function targetDir(root: string, selected: string | null | undefined, listings: ReadonlyMap<string, Listing>): string {
  if (!selected || selected.includes("\0")) return root;
  return isDir(selected, listings) ? selected : parentOf(selected);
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

// ── Git status ──────────────────────────────────────────────────────────────

/** A file's git status, as one letter: M modified, A added, ? untracked, D deleted, R renamed, U conflict. */
export type Mark = "M" | "A" | "?" | "D" | "R" | "U";

/** What git said, keyed by the path inside the agent's folder with `/` (`src/a.ts`); a folder ends without `/`. */
export interface GitStatus {
  files: ReadonlyMap<string, Mark>;
  /** Every folder that holds a change, at any depth. */
  dirs: ReadonlySet<string>;
}

export const NO_STATUS: GitStatus = { files: new Map(), dirs: new Set() };

const CONFLICTS = new Set(["DD", "AU", "UD", "UA", "DU", "AA", "UU"]);
const LETTER: Record<string, Mark> = { M: "M", T: "M", A: "A", C: "A", D: "D", R: "R" };

/**
 * `git status --porcelain=v1 -z` (`XY path\0`, a rename `XY to\0from\0`), paths from the repository's top.
 * `prefix` is the agent's folder inside it (`git rev-parse --show-prefix`, `sub/`): paths outside it are dropped.
 * The worktree's letter wins over the index's; an untracked folder (`?? dir/`) is marked as the folder.
 */
export function parsePorcelain(z: string, prefix = ""): GitStatus {
  const files = new Map<string, Mark>();
  const dirs = new Set<string>();
  const fields = z.split("\0");
  for (let i = 0; i < fields.length; i++) {
    const f = fields[i];
    if (f.length < 4) continue; // the empty tail after the last \0
    const xy = f.slice(0, 2);
    if (/[RC]/.test(xy)) i++; // the old path follows
    if (xy === "!!") continue;
    const mark: Mark | undefined =
      xy === "??" ? "?" : CONFLICTS.has(xy) ? "U" : (LETTER[xy[1]] ?? LETTER[xy[0]]);
    const full = f.slice(3).replace(/\/$/, "");
    if (!mark || !full.startsWith(prefix)) continue;
    const path = full.slice(prefix.length);
    if (!path) continue;
    files.set(path, mark);
    for (let j = path.lastIndexOf("/"); j > 0; j = path.lastIndexOf("/", j - 1)) dirs.add(path.slice(0, j));
  }
  return { files, dirs };
}

/** `rel`'s own mark; a path inside an untracked folder is untracked too. */
export function statusOf(rel: string, s: GitStatus): Mark | undefined {
  const own = s.files.get(rel);
  if (own) return own;
  for (let j = rel.lastIndexOf("/"); j > 0; j = rel.lastIndexOf("/", j - 1)) {
    if (s.files.get(rel.slice(0, j)) === "?") return "?";
  }
  return undefined;
}

export function hasChanges(rel: string, s: GitStatus): boolean {
  return s.dirs.has(rel);
}

/** `path` inside `root` with `/`, as git writes it. */
export function gitPath(root: string, path: string): string {
  return relative(root, path).replace(/\\/g, "/");
}

/**
 * The folder's git status. Not a git repository, `git` missing or not allowed: no marks, no error (the tree is
 * the point; Changes says why git failed). `--no-optional-locks` so the read never writes the index, which the
 * folder's watch would see and read again.
 */
export async function loadStatus(cwd: string): Promise<GitStatus> {
  const top = await exec("git", ["rev-parse", "--show-prefix"], { cwd });
  if (!top.ok || top.value.code !== 0) return NO_STATUS;
  const r = await exec("git", ["--no-optional-locks", "status", "--porcelain=v1", "-z"], { cwd });
  if (!r.ok || r.value.code !== 0) return NO_STATUS;
  return parsePorcelain(r.value.stdout, top.value.stdout.trim());
}

/** A row's mark at its end: its git letter, ● for a folder holding a change, nothing for a …, (empty) or ✗ row. */
export function markOf(e: { id: string; folder: boolean }, root: string, s: GitStatus): Mark | "●" | "" {
  if (e.id.includes("\0")) return "";
  const rel = gitPath(root, e.id);
  return statusOf(rel, s) ?? (e.folder && hasChanges(rel, s) ? "●" : "");
}
