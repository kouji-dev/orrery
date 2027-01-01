// What the Files views know, apart from drawing: read a folder, turn what was read into the Tree's items, read and
// write a file as text, open a file in the tab's Files pane, and run one read per folder at a time.

import {
  agents,
  command,
  desk,
  exec,
  listDir,
  notify,
  readImage,
  readTextFile,
  run,
  writeTextFile,
  type DirEntry,
  type Picture,
  type Result,
} from "@getorrery/app";
import { PICTURE } from "./picture";

export type Problem = { why: string; fix: string };
export type Listing = { ok: true; entries: DirEntry[] } | ({ ok: false } & Problem);
/** `lossy`: not UTF-8, its bad bytes shown as U+FFFD; kept read-only, as a save would re-encode it. */
/** `image`: shown as a picture, never edited (its text is empty). */
export interface Shown {
  src: string;
  bytes: number;
  /** What its comments name it by; none: it takes no comment, and `why` is what the app said. */
  id?: string;
  why?: string;
  /** The name its comments have for its file, from the session's top: not the one `threadFile` gives in a repository inside the session's folder. */
  file?: string;
  size?: { width: number; height: number };
  /** The app's own copy of it (a pasted picture, or one that changed since its comment), not the file. */
  kept?: boolean;
  /** The session its comments go to; while it has no `id`, the one that was asked. */
  session?: string;
}
/** `big`: more than one call reads, so it was read in parts (`parts.ts`); kept read-only. */
/** `edited`: its unsaved text came back after a reload of the view; it stays editable whatever its size. */
export type Doc = { ok: true; text: string; lossy?: true; image?: Shown; big?: Big; edited?: true } | ({ ok: false } & Problem);

/** What reading a file in parts told of it. */
export interface Big {
  /** Its size in bytes and when it was written (ms), as it was read. */
  size: number;
  modified: number;
  /** The lines of the text shown, and whether one is longer than `LONG_LINE`. */
  lines: number;
  long: boolean;
  /** The bytes shown, when the file is too large to be shown whole. */
  part?: { from: number; to: number };
}

/** One row of nsh's `Tree`: a folder has children, a file none. */
export interface Item {
  id: string;
  label: string;
  children: Item[];
  disabled?: boolean;
}

/** A file the Files pane shows: an item's props (`openOf`). */
export interface Open {
  path: string;
  /** The agent's folder, to show the path inside it. */
  root: string;
  /** The line to put the caret on, from 1. */
  line?: number;
  /** When it was asked: the same file asked again is shown again. */
  at?: number;
  /** How it is shown: its changes since the last commit, the Markdown preview, the blame or history panel, or a picture to comment on. */
  form?: Form;
}

/** What `files.show-*` and `open-picture` ask the pane to show beside a file (`openInPane`'s `form`). */
export type Form = "changes" | "preview" | "blame" | "history" | "comment";
export const isForm = (v: unknown): v is Form => v === "changes" || v === "preview" || v === "blame" || v === "history" || v === "comment";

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

/** One path however it is written: the node reports `C:/x/a`, a listing says `c:\x\A`. Case counts without a drive (`/`, UNC). */
export function samePath(a: string, b: string): boolean {
  const norm = (p: string) => {
    const s = p.replace(/\\/g, "/").replace(/(.)\/+$/, "$1");
    return /^[A-Za-z]:/.test(s) ? s.toLowerCase() : s;
  };
  return norm(a) === norm(b);
}

/** The key `listings` holds the folder of a watched `path` under, whatever its separators; none when it is not open. */
export function listedFolder(path: string, listings: ReadonlyMap<string, unknown>): string | undefined {
  const dir = parentOf(path);
  if (listings.has(dir)) return dir;
  for (const k of listings.keys()) if (samePath(k, dir)) return k;
  return undefined;
}

/**
 * The folders a refresh keeps: the root and each folder a listing reached from it names. A folder no listing names
 * any more (deleted, moved) is left out, so a refresh never lists it again.
 */
export function reachable(root: string, listings: ReadonlyMap<string, Listing>): Set<string> {
  const seen = new Set([root]);
  const queue = [root];
  for (const dir of queue) {
    const l = listings.get(dir);
    if (!l?.ok) continue;
    for (const e of l.entries) {
      const child = join(dir, e.name);
      if (e.kind === "dir" && !seen.has(child)) {
        seen.add(child);
        queue.push(child);
      }
    }
  }
  return seen;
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

/** The file is not there (deleted, moved, another branch). The node's code first; the words only for a node from before the code (it sends none). */
export const isMissing = (r: Result<unknown>) => !r.ok && !("refused" in r) && (r.code === "missing" || (r.code === undefined && GONE.test(r.error)));

const RECONNECT = "Check that the machine is connected, then press r.";
export function problem(r: Result<unknown>, fix = RECONNECT): Problem {
  if (r.ok) return { why: "", fix: "" };
  if ("refused" in r) return r.refused;
  if (DENIED.test(r.error)) return { why: r.error, fix: "Your user may not open this: give it access in the system, or work in another folder." };
  // Gone since it was listed: the machine is not the trouble.
  if (fix === RECONNECT && isMissing(r)) return { why: r.error, fix: "It is no longer there: press r in Files to read the folder again, then pick another." };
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
export function toItems(dir: string, listings: ReadonlyMap<string, Listing>, skeleton = false): Item[] {
  const l = listings.get(dir);
  // The desktop draws a folder being read as a note and three bars (the board's skeleton), each a row of its own.
  const reading = (k: string, label: string): Item => ({ id: `${dir}\0${k}`, label, children: [], disabled: true });
  if (!l) return skeleton ? [reading("…", "Loading…"), reading("skel1", ""), reading("skel2", ""), reading("skel3", "")] : [reading("…", "…")];
  if (!l.ok) return [{ id: `${dir}\0✗`, label: `✗ ${l.why}`, children: [], disabled: true }];
  if (l.entries.length === 0) return [{ id: `${dir}\0empty`, label: "(empty)", children: [], disabled: true }];
  return l.entries.map((e) => {
    const path = join(dir, e.name);
    // The label is the name only: the Tree's row draws the ▸/▾, and typeahead matches the name.
    return e.kind === "dir"
      ? { id: path, label: `${e.name}/`, children: toItems(path, listings, skeleton) }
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
  return docOf(await readTextFile(path));
}

/** More than one call reads: `loadLarge` (`parts.ts`) reads it in parts. */
export const tooLarge = (d: Doc) => !d.ok && /more than a view reads/.test(d.why);

/** The title of a file that cannot be shown (binary, or more than the node reads); none for another failure. */
export function cannotShow(d: Doc): string | undefined {
  if (d.ok) return undefined;
  if (d.why === "This looks like a binary file.") return "Binary file: no preview";
  if (tooLarge(d)) return "Too large to show";
  if (/more than the preview shows/.test(d.why)) return "Too large to preview";
  return undefined;
}

/** A file the File tab shows as a picture: png, jpg, jpeg, gif, webp, svg (what `readImage` reads). */
export const isImage = (path: string) => /\.(png|jpe?g|gif|webp|svg)$/i.test(path);

/** The bytes a `data:` URL holds, from its base64. */
export function dataBytes(src: string): number {
  const b64 = src.slice(src.indexOf(",") + 1);
  return Math.max(0, Math.floor((b64.length * 3) / 4) - (b64.endsWith("==") ? 2 : b64.endsWith("=") ? 1 : 0));
}

/** A size for people: `512 B`, `12.3 KB`, `4.1 MB`. */
export function sizeText(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

/** An image as a Doc: its `data:` URL and size; over 5 MiB or not an image, why (the node's words say its size). */
export async function loadImage(path: string): Promise<Doc> {
  const r = await readImage(path);
  return r.ok ? { ok: true, text: "", image: { src: r.value, bytes: dataBytes(r.value) } } : { ok: false, ...problem(r, "Open it in the system's app.") };
}

/** Whether `path` is the app's own copy of a picture that was commented on: it never changes, and it is in no project. */
export const isKept = (path: string) => /[\\/]threads[\\/]pictures[\\/][^\\/]+[\\/][a-z2-7]{16}[\\/][^\\/]+$/.test(path);

/** A png or a jpg as the app gives it to comment on (`ask`), for `session`; else as any image, with why it takes no comment. */
export async function loadPicture(path: string, session: string | undefined, ask?: (path: string, session?: string) => Promise<Result<Picture>>): Promise<Doc> {
  if (!ask || !PICTURE.test(path)) return loadImage(path);
  const r = await ask(path, session);
  const v = r.ok ? r.value : undefined;
  if (v?.id && v.src) return { ok: true, text: "", image: { src: v.src, bytes: dataBytes(v.src), id: v.id, file: v.file, size: { width: v.width, height: v.height }, kept: v.kept, session: v.session } };
  const d = await loadImage(path);
  // The node reads no copy of the app's: what the app said of it is what to act on.
  if (!d.ok) return !r.ok && isKept(path) ? { ok: false, ...problem(r) } : d;
  const why = r.ok ? undefined : "refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error;
  return { ...d, image: { ...d.image!, session, why } };
}

/** A read as a Doc: binary (a NUL in its first 8000 characters) is not shown; `lossy` (not UTF-8) is kept. */
export function docOf(r: Result<string> & { lossy?: boolean }): Doc {
  if (!r.ok) return { ok: false, ...problem(r) };
  if (r.value.slice(0, 8000).includes("\0")) {
    return { ok: false, why: "This looks like a binary file.", fix: "Open it in the system's app." };
  }
  return r.lossy ? { ok: true, text: r.value, lossy: true } : { ok: true, text: r.value };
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

const SAVE_AGAIN = "Check that the machine is connected, then press ctrl+s again.";

/** Write what `toDisk` gave; a refusal or error says why and the fix. */
export async function saveText(path: string, disk: string): Promise<{ ok: true } | ({ ok: false } & Problem)> {
  const r = await writeTextFile(path, disk);
  return r.ok ? { ok: true } : { ok: false, ...problem(r, SAVE_AGAIN) };
}

/**
 * What a save of `disk` over a file last read as `base` may do. `saved`: the file already holds it. `ask`: it changed
 * (`there`, what it holds now) or is gone (no `there`).
 */
export type Check = { do: "write" } | { do: "saved" } | { do: "ask"; there?: string } | ({ do: "refuse" } & Problem);

/** Read the file before it is written. One that cannot be read is never written over. `again`: how the asker tries again. */
export async function checkDisk(path: string, base: string, disk: string, again = SAVE_AGAIN): Promise<Check> {
  const r = await readTextFile(path);
  const d = docOf(r);
  if (d.ok && !d.lossy) return d.text === disk ? { do: "saved" } : d.text === base ? { do: "write" } : { do: "ask", there: d.text };
  if (isMissing(r)) return { do: "ask" };
  if (r.ok || cannotShow(d))
    return { do: "refuse", why: `${baseName(path)} on disk is no longer text Files can keep a copy of.`, fix: "Move that file aside, then save again." };
  return { do: "refuse", ...problem(r, again) };
}

/**
 * What a change on disk means for the open file: nothing (`same`), nothing any more (`base`: it holds what was read),
 * unsaved edits it must not replace (`stale`), or the file to show.
 */
export type DiskChange = "same" | "base" | "stale" | Doc;

/** Whether showing `d`, as the disk has the file, would lose unsaved edits. */
export const losesEdits = (d: Doc, text: string, base: string) => isModified(text, base) && !(d.ok && d.text === toDisk(text, base));

/**
 * Read the file again after its watch fired. `now` is read after the read: the buffer, what was read or saved
 * last (`base`), and what a save in flight is writing, so the change a save of our own makes is `same`. So is a read
 * that failed under edits, for another reason than a file that is gone: nothing is known of the disk, and a save asks it.
 */
export async function readChange(
  path: string,
  now: () => { base: string; text: string; writing?: string },
): Promise<DiskChange> {
  const r = await readTextFile(path);
  const d = docOf(r);
  const n = now();
  if (d.ok && d.text === n.base) return "base";
  if (d.ok && d.text === n.writing) return "same";
  if (!losesEdits(d, n.text, n.base)) return d;
  return r.ok || isMissing(r) || cannotShow(d) ? "stale" : "same";
}

// ── Changes since the last commit ───────────────────────────────────────────

/** Text with `\n` line ends, as the Editor holds it: what two versions of a file are compared as. */
export const lf = (text: string) => text.replace(/\r\n?/g, "\n");

const here = (path: string) => ({ cwd: parentOf(path) });

/**
 * The file as the last commit has it, with `\n` line ends; `undefined` when there is nothing to compare with: a
 * file not committed yet, a folder that is no repository, `git` missing or not allowed, a binary file, or one over the
 * 4 MB `exec` answers with.
 */
export async function loadCommitted(path: string): Promise<string | undefined> {
  const r = await exec("git", ["--no-optional-locks", "show", `HEAD:./${baseName(path)}`], here(path));
  if (!r.ok || r.value.code !== 0 || r.value.truncated || r.value.stdout.slice(0, 8000).includes("\0")) return undefined;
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

/** The lines `diff` (`-U0`) removes and adds, together. */
export function changedCount(diff: string): number {
  return [...diff.matchAll(/^@@ -\d+(?:,(\d+))? \+\d+(?:,(\d+))? @@/gm)].reduce((n, m) => n + Number(m[1] ?? 1) + Number(m[2] ?? 1), 0);
}

/** Where the file as it is saved differs from the last commit, and by how many lines (none known: git's answer was cut, or it had none). */
export interface Changed {
  at: number[];
  count?: number;
}
export async function loadChangedLines(path: string): Promise<Changed> {
  const r = await exec("git", ["--no-optional-locks", "diff", "-U0", "--no-color", "HEAD", "--", `./${baseName(path)}`], here(path));
  if (!r.ok || r.value.code !== 0) return { at: [] };
  return { at: changedLines(r.value.stdout), ...(r.value.truncated ? {} : { count: changedCount(r.value.stdout) }) };
}

/**
 * Changed lines times the file's lines, over which two texts are not compared: nsh's diff has no time limit and runs on
 * the view's thread. About a second here; 1 MB of short repeated lines, many of them changed, took a minute. As `HEAVY`
 * in the Changes extension, where it was measured.
 */
export const HEAVY = 4e8;

const rows = (t: string) => t.split("\n").length;

/** What two texts hold from their first difference to their last. */
function middle(a: string, b: string): [string, string] {
  const most = Math.min(a.length, b.length);
  // By blocks, then by character in the block that differs: a loop over megabytes is slow in a view.
  const step = 4096;
  let from = 0;
  while (from + step <= most && a.slice(from, from + step) === b.slice(from, from + step)) from += step;
  while (from < most && a[from] === b[from]) from++;
  let end = 0;
  const left = most - from;
  while (end + step <= left && a.slice(a.length - end - step, a.length - end) === b.slice(b.length - end - step, b.length - end)) end += step;
  while (end < left && a[a.length - 1 - end] === b[b.length - 1 - end]) end++;
  return [a.slice(from, a.length - end), b.slice(from, b.length - end)];
}

/**
 * About how many lines two texts differ by: those one side has and the other has not, and those that moved. Without the
 * moved ones, a JSON file sorted anew would count as unchanged, and its comparison would hold the view.
 * shortcut: the order of lines found more than once is not seen; ask git (`diff --no-index`) if such a file holds the view.
 */
export function apart(was: string, now: string): number {
  if (was === now) return 0;
  const [a, b] = middle(was, now).map((t) => t.split("\n"));
  const all = a.length + b.length;
  if (all > 400_000) return all; // near the 2 s nsh gives one call
  /** Where a line is in `a` (from 1) when it is there once, else minus the times it is; 0: all found in `b`. */
  const left = new Map<string, number>();
  a.forEach((l, i) => {
    const n = left.get(l);
    left.set(l, n === undefined ? i + 1 : n > 0 ? -2 : n - 1);
  });
  let same = 0;
  let single = 0;
  /** The longest run of single lines in one order: the lowest place a run of each length ends at. */
  const run: number[] = [];
  for (const l of b) {
    const n = left.get(l);
    if (!n) continue;
    left.set(l, n > 0 ? 0 : n + 1);
    same++;
    if (n < 0) continue;
    single++;
    let lo = run.length && run[run.length - 1] < n ? run.length : 0;
    for (let hi = run.length; lo < hi; ) {
      const mid = (lo + hi) >> 1;
      if (run[mid] < n) lo = mid + 1;
      else hi = mid;
    }
    run[lo] = n;
  }
  return all - 2 * (same - (single - run.length));
}

/** Comparing the two would hold the view (`HEAVY`). `count`: the lines git says they differ by, when known. */
export function tooMany(was: string, now: string, count?: number): boolean {
  if (!was || !now || was === now) return false;
  const lines = Math.max(rows(was), rows(now));
  if (2 * lines * lines <= HEAVY) return false;
  const [a, b] = middle(was, now);
  const most = rows(a) + rows(b);
  if (Math.min(count ?? most, most) * lines <= HEAVY) return false;
  return count !== undefined || apart(a, b) * lines > HEAVY;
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

/** The line (from 0) a typed line number means in `what`, a text of `count` lines, or why it is none. */
export function lineAt(typed: string, count: number, what = "file"): { line: number } | { why: string } {
  const n = Number(typed.trim());
  if (!typed.trim() || !Number.isInteger(n) || n < 1) return { why: "type a line number" };
  return n > count ? { why: `the ${what} has ${count} ${count === 1 ? "line" : "lines"}` } : { line: n - 1 };
}

/** The longest line the editor shows with its syntax colours: it colours a row at a time, the wrapped part of a line. */
export const LONG_LINE = 10_000;
/** The longest one nsh's diff does (the Changes form, a version's changes): as in Changes, whose test holds the two equal.
 * It looks through all of a line's words for each word: a screen of JSON lines of 5,000 characters held the view for more
 * than 8 s, and a changed line of 40,000 for good. */
export const LONG_DIFF_LINE = 2_000;

/** A line of `text` is longer than `most`. */
export function hasLongLine(text: string, most = LONG_LINE): boolean {
  for (let from = 0; ; ) {
    const end = text.indexOf("\n", from);
    if ((end < 0 ? text.length : end) - from > most) return true;
    if (end < 0) return false;
    from = end + 1;
  }
}

// ── Opening a file ──────────────────────────────────────────────────────────

/** The command another view runs to open a file here: `run("open-file", [path, root])`. */
export const OPEN_FILE = "open-file";
/** The Files pane (decision 0184): one a tab, each open file an item of it, its id the file's path. */
export const EDITOR = "files:editor";
/** What an app from before the tabs API says to opening a file (it has no `desk.openItem`). */
export const OLD_APP = "Opening a file needs a newer Orrery, one with panes from extensions: update the app, then open the file again.";

/**
 * The file an item of the Files pane shows: its props' `path`, else its id. An item restored from `[[tabs]]` has no
 * props: its `root` is empty, and the view takes the folder of the running session that holds the file.
 */
export function openOf(item: { id: string; props?: Record<string, unknown> }): Open {
  const p = item.props ?? {};
  const path = typeof p.path === "string" && p.path ? p.path : item.id;
  const root = typeof p.root === "string" ? p.root : "";
  return {
    path,
    root,
    ...(typeof p.line === "number" && p.line > 0 ? { line: p.line } : {}),
    ...(typeof p.at === "number" ? { at: p.at } : {}),
    ...(isForm(p.form) ? { form: p.form } : {}),
  };
}

/**
 * Show `path` in the tab's Files pane (opened right of the session when the tab has none), at `line` (from 1); `root`
 * is the folder its name is shown inside (default the file's own folder). `form` shows it as its changes, preview,
 * blame or history. A file the pane holds already under another spelling of its path is that item: one file, one text.
 * What went wrong is notified, and returned as text (none when it opened).
 */
export async function openInPane(path: string | undefined, root: string | undefined, line?: number, form?: Form): Promise<string | undefined> {
  if (!path || path.includes("\0")) return "No path to open.";
  let r: Result<{ pane: string }>;
  try {
    // The pane `once: "tab"` finds: the front tab's.
    const there = desk.findPanes({ kind: EDITOR, tab: desk.tab()?.id }).flatMap((p) => p.items).find((i) => samePath(openOf(i).path, path));
    const held = there ? openOf(there).path : path;
    const props = { path: held, root: root || parentOf(held), at: Date.now(), ...(line && line > 0 ? { line } : {}), ...(form ? { form } : {}) } satisfies Open;
    r = await desk.openItem(EDITOR, { id: there?.id ?? path, title: baseName(held), props: { ...props } }, { once: "tab" });
  } catch {
    // An app from before decision 0184: `desk` or its bridge call is not there.
    notify(OLD_APP);
    return OLD_APP;
  }
  if (r.ok) return undefined;
  const why = "refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error;
  notify(why);
  return why;
}

/** The running session whose folder holds `path`, the deepest folder when several do; exited ones never. */
export function ownerOf<T extends { cwd: string; state: string }>(path: string, sessions: readonly T[]): T | undefined {
  let best: T | undefined;
  for (const s of sessions) if (s.state !== "exited" && inside(s.cwd, path) && (!best || s.cwd.length > best.cwd.length)) best = s;
  return best;
}

/** The session a comment on `path`, shown inside `root`, goes to: the focused one when it runs there, else one that does. */
export function sessionAt<T extends { id: string; cwd: string; state: string }>(root: string, path: string, sessions: readonly T[], focused?: T): string | undefined {
  if (!inside(root, path)) return undefined;
  if (focused && samePath(focused.cwd, root)) return focused.id;
  return sessions.find((s) => s.state !== "exited" && samePath(s.cwd, root))?.id;
}

/**
 * Serve `open-file [path, root, line]`. A root that does not hold the file (none, as a `[[tabs]]` tab restored after a
 * restart sends) is the folder of the running session that does, else `root`, else `fallbackRoot()` (the focused agent's).
 */
export function serveOpenFile(fallbackRoot: () => string | undefined): () => void {
  return command(OPEN_FILE, async ([path, root, line]) => {
    const own = path && !(root && inside(root, path)) ? ownerOf(path, agents())?.cwd : undefined;
    await openInPane(path, own || root || fallbackRoot(), Number(line) || undefined);
  });
}

/** The command the app runs to show a picture with its comments. */
export const OPEN_PICTURE = "open-picture";
/** Serve `open-picture [path, folder, "comment"?]`: the picture in its session's folder; `"comment"` has the next press comment on it. */
export function serveOpenPicture(fallbackRoot: () => string | undefined): () => void {
  return command(OPEN_PICTURE, async ([path, root, how]) => {
    await openInPane(path, root || fallbackRoot(), undefined, how === "comment" ? "comment" : undefined);
  });
}

// ── Changing the tree ───────────────────────────────────────────────────────
// Files and folders change only inside the agent's folder: a path outside it is refused here, before any call.
// A new file is a write (checked by the node against `[requires] write`); a new folder, a rename, a delete, a copy
// and a reveal are app commands (`fs.mkdir`, `fs.rename`, `fs.trash` then `fs.remove`, `clipboard`, `reveal`).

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

const outside = (root: string): Done => ({ ok: false, why: "That is outside the session's folder.", fix: `Files changes only what is inside ${root}.` });

/** An app command's answer; a command this Orrery does not serve says to update. */
async function app(name: string, args: string[], what: string): Promise<Done> {
  const r = await run(name, args);
  if (r.ok) return { ok: true };
  if ("refused" in r) return { ok: false, ...r.refused };
  if (/is not a command/.test(r.error)) return { ok: false, why: `This Orrery cannot ${what} yet.`, fix: "Update Orrery, or do it in the session's terminal." };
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

/**
 * Where `from` goes when dropped on the folder `into`: its new path, `null` when it is already there (nothing to
 * do), or why not (outside the agent's folder, into itself, or a name the folder already holds: the node never
 * writes over an entry, so that drop is refused rather than asked about).
 */
export function moveTarget(root: string, from: string, into: string, listings: ReadonlyMap<string, Listing>): { to: string } | null | { why: string } {
  if (!inside(root, from) || !(samePath(into, root) || inside(root, into))) return { why: `Files moves only what is inside ${root}.` };
  if (samePath(from, into) || inside(from, into)) return { why: "A folder cannot go into itself." };
  if (samePath(parentOf(from), into)) return null;
  const name = baseName(from);
  if (namesIn(into, listings).some((n) => n.toLowerCase() === name.toLowerCase()))
    return { why: `${name} is already in ${baseName(into)}: rename one of them first.` };
  return { to: join(into, name) };
}

/** A row of the tree where it is drawn (from its `measure`). */
export interface Spot {
  id: string;
  folder: boolean;
  y: number;
  h: number;
}

/** The folder a drag at `y` lands in: the folder row under it, a file row's folder, else (no row) the root. */
export function dropFolder(spots: readonly Spot[], y: number, root: string): string {
  const s = spots.find((r) => y >= r.y && y < r.y + r.h);
  if (!s) return root;
  return s.folder ? s.id : parentOf(s.id);
}

/** `from` moved to `to` (another folder, the same name): the app's rename. */
export async function movePath(root: string, from: string, to: string): Promise<Done> {
  return inside(root, from) && inside(root, to) ? app("fs.rename", [from, to], "move") : outside(root);
}

/**
 * Delete's question: first to the Recycle Bin or Trash (`fs.trash`); once the trash failed (`trashFailed`: another
 * machine, a drive with no trash, an Orrery without the command), to delete for good, saying why and "permanently".
 */
export function deleteQuestion(name: string, folder: boolean, trashFailed?: Problem): { title: string; text: string; go: string } {
  if (!trashFailed)
    return {
      title: `Move ${name} to the trash?`,
      text: `${folder ? "The folder and everything in it go" : "The file goes"} to the Recycle Bin or Trash, where it can be restored.`,
      go: "Move to trash",
    };
  return {
    title: `Delete ${name} permanently?`,
    text: `${trashFailed.why} ${folder ? "The folder and everything in it are" : "The file is"} deleted for good instead. This cannot be undone.`,
    go: "Delete permanently",
  };
}

/** `path` deleted, a folder with all it holds. */
export async function removePath(root: string, path: string): Promise<Done> {
  return inside(root, path) ? app("fs.remove", [path], "delete") : outside(root);
}

/**
 * Delete's act: `path` to the trash, or for good (`permanently`, asked after the trash failed). A trash that failed is
 * `retry`: nothing was deleted, and the question asks again, to delete for good.
 */
export async function deletePath(root: string, path: string, permanently: boolean): Promise<Done | ({ ok: false; retry: true } & Problem)> {
  if (permanently) return removePath(root, path);
  if (!inside(root, path)) return outside(root);
  const r = await app("fs.trash", [path], "move to the trash");
  return r.ok ? r : { ...r, retry: true };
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

/**
 * Watch events gathered for `ms`: `flush` gets the keys once a window, not once an event. A folder something writes
 * to all the time (the home folder: Windows' own logs) was a listing, a `git` run and a tree drawn again an event.
 */
export function gather(ms: number, flush: (keys: string[]) => void) {
  let keys = new Set<string>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  return {
    add(key: string) {
      keys.add(key);
      timer ??= setTimeout(() => {
        const k = [...keys];
        keys = new Set();
        timer = undefined;
        flush(k);
      }, ms);
    },
    stop() {
      if (timer) clearTimeout(timer);
      timer = undefined;
    },
  };
}

// ── Git status ──────────────────────────────────────────────────────────────

/** A file's git status, as one letter: M modified, A added, ? untracked, D deleted, R renamed, U conflict. */
export type Mark = "M" | "A" | "?" | "D" | "R" | "U";

/** What git said, keyed by the path inside the agent's folder with `/` (`src/a.ts`); a folder ends without `/`. */
export interface GitStatus {
  files: ReadonlyMap<string, Mark>;
  /** Every folder that holds a change, at any depth: the strongest change inside it and how many there are. */
  dirs: ReadonlyMap<string, { state: Mark; count: number }>;
  /** What git ignores (`!!`): a file, or a folder and all it holds. */
  ignored: ReadonlySet<string>;
  /** Lines added and removed since HEAD (`git diff --numstat`); none for an untracked or binary file. */
  counts: ReadonlyMap<string, { add: number; del: number }>;
}

export const NO_STATUS: GitStatus = { files: new Map(), dirs: new Map(), ignored: new Set(), counts: new Map() };

/** Which change a folder shows when it holds several: conflicted, modified, added, deleted, renamed, untracked. */
const RANK: Record<Mark, number> = { U: 6, M: 5, A: 4, D: 3, R: 2, "?": 1 };
/** The stronger of two states; `undefined` loses to any. */
export function strongest(a: Mark | undefined, b: Mark | undefined): Mark | undefined {
  return !a ? b : !b ? a : RANK[b] > RANK[a] ? b : a;
}

const CONFLICTS = new Set(["DD", "AU", "UD", "UA", "DU", "AA", "UU"]);
const LETTER: Record<string, Mark> = { M: "M", T: "M", A: "A", C: "A", D: "D", R: "R" };

/**
 * `git status --porcelain=v1 -z` (`XY path\0`, a rename `XY to\0from\0`), paths from the repository's top.
 * `prefix` is the agent's folder inside it (`git rev-parse --show-prefix`, `sub/`): paths outside it are dropped.
 * The worktree's letter wins over the index's; an untracked folder (`?? dir/`) is marked as the folder. `numstat`
 * is `git diff --numstat -z HEAD`, for the +/− counts.
 */
export function parsePorcelain(z: string, prefix = "", numstat = ""): GitStatus {
  const files = new Map<string, Mark>();
  const dirs = new Map<string, { state: Mark; count: number }>();
  const ignored = new Set<string>();
  const inside = (full: string) => (full.startsWith(prefix) ? full.slice(prefix.length) : "");
  const fields = z.split("\0");
  for (let i = 0; i < fields.length; i++) {
    const f = fields[i];
    if (f.length < 4) continue; // the empty tail after the last \0
    const xy = f.slice(0, 2);
    if (/[RC]/.test(xy)) i++; // the old path follows
    const path = inside(f.slice(3).replace(/\/$/, ""));
    if (!path) continue;
    if (xy === "!!") {
      ignored.add(path);
      continue;
    }
    const mark: Mark | undefined =
      xy === "??" ? "?" : CONFLICTS.has(xy) ? "U" : (LETTER[xy[1]] ?? LETTER[xy[0]]);
    if (!mark) continue;
    files.set(path, mark);
    for (let j = path.lastIndexOf("/"); j > 0; j = path.lastIndexOf("/", j - 1)) {
      const d = path.slice(0, j);
      const was = dirs.get(d);
      dirs.set(d, { state: strongest(was?.state, mark)!, count: (was?.count ?? 0) + 1 });
    }
  }
  return { files, dirs, ignored, counts: parseNumstat(numstat, inside) };
}

/** `add\tdel\tpath\0` (a rename `add\tdel\t\0from\0to\0`); a binary file's `-` counts are left out. */
function parseNumstat(z: string, inside: (full: string) => string): Map<string, { add: number; del: number }> {
  const counts = new Map<string, { add: number; del: number }>();
  const fields = z.split("\0");
  for (let i = 0; i < fields.length; i++) {
    const m = /^(\d+|-)\t(\d+|-)\t(.*)$/s.exec(fields[i]);
    if (!m) continue;
    let full = m[3];
    if (!full) {
      full = fields[i + 2] ?? ""; // a rename: from, then to
      i += 2;
    }
    const path = inside(full);
    if (path && m[1] !== "-") counts.set(path, { add: Number(m[1]), del: Number(m[2]) });
  }
  return counts;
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

/** A row's git state: its letter (`!` ignored), its +/− counts, and a folder's count of the changes inside it. */
export interface RowGit {
  state: Mark | "!" | "";
  add?: number;
  del?: number;
  count?: number;
}

/**
 * What a row shows of git: a file its own state and counts; a folder the strongest state of what it holds and how
 * many changed (folded or not, at any depth), else its own (an untracked folder); what git ignores is `!`.
 */
export function rowGit(rel: string, folder: boolean, s: GitStatus): RowGit {
  const inner = folder ? s.dirs.get(rel) : undefined;
  if (inner) return { state: inner.state, count: inner.count };
  const own = statusOf(rel, s);
  if (own) return { state: own, ...s.counts.get(rel) };
  for (let j = rel.length; j > 0; j = rel.lastIndexOf("/", j - 1)) if (s.ignored.has(rel.slice(0, j))) return { state: "!" };
  return { state: "" };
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
 * folder's watch would see and read again. `--untracked-files` is said: git refuses `matching` when the person's config hides them.
 */
export async function loadStatus(cwd: string): Promise<GitStatus> {
  const top = await exec("git", ["rev-parse", "--show-prefix"], { cwd });
  if (!top.ok || top.value.code !== 0) return NO_STATUS;
  const [r, n] = await Promise.all([
    exec("git", ["--no-optional-locks", "status", "--untracked-files=normal", "--ignored=matching", "--porcelain=v1", "-z"], { cwd }),
    exec("git", ["--no-optional-locks", "diff", "--numstat", "-z", "HEAD"], { cwd }),
  ]);
  if (!r.ok || r.value.code !== 0) return NO_STATUS;
  // No counts without a first commit, or when the diff fails: the marks still show.
  const s = parsePorcelain(r.value.stdout, top.value.stdout.trim(), n.ok && n.value.code === 0 ? n.value.stdout : "");
  // A folder that ignores itself (`.venv` with a `*` of its own): git names what is in it, not the folder. It counts
  // as ignored only when git tracks nothing in it: a rule may name `.gitignore` files alone.
  const own = [...s.ignored].filter((p) => p.endsWith("/.gitignore")).map((p) => p.slice(0, -"/.gitignore".length)).filter((d) => !s.dirs.has(d)).slice(0, 200);
  if (own.length) {
    const t = await exec("git", ["ls-files", "-z", "--", ...own], { cwd });
    const tracked = t.ok && t.value.code === 0 ? t.value.stdout.split("\0") : null;
    if (tracked) return { ...s, ignored: new Set([...s.ignored, ...own.filter((d) => !tracked.some((f) => f.startsWith(`${d}/`)))]) };
  }
  return s;
}

/** A row's mark at its end: its git letter, ● for a folder holding a change, nothing for a …, (empty) or ✗ row. */
export function markOf(e: { id: string; folder: boolean }, root: string, s: GitStatus): Mark | "●" | "" {
  if (e.id.includes("\0")) return "";
  const rel = gitPath(root, e.id);
  return statusOf(rel, s) ?? (e.folder && hasChanges(rel, s) ? "●" : "");
}
