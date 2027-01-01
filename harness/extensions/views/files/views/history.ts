// What the File tab's side panels know, apart from drawing: who last changed each line (`git blame`), the commits
// that changed the file (`git log --follow`) and the file as each one left it, and its local history: a copy at
// each save, kept in the agent's folder under `.orrery/history/<path hash>/`. Every git read is read only
// (`--no-optional-locks`); local history is written with the view's own write and the app's `fs.*` commands.

import { exec, listDir, notify, run, writeTextFile, type DirEntry, type ExecResult, type Result } from "@getorrery/app";
import { baseName, checkDisk, gitPath, inside, join, lf, loadFile, parentOf, problem, type Check, type Doc, type Done, type Problem } from "./files";
import { LARGE } from "./session";

/** What was read, or why not: `repo` the folder is in no git repository, `tracked` git does not hold the file. */
export type Failed = { ok: false; kind: "repo" | "tracked" | "error" } & Problem;
export type Got<T> = { ok: true; value: T } | Failed;

const here = (path: string) => ({ cwd: parentOf(path) });
const git = (path: string, args: string[]) => exec("git", ["--no-optional-locks", ...args], here(path));

/** Why a git read failed, in words, with the fix. */
export function gitFailure(r: Result<ExecResult>, path: string): Failed {
  const name = baseName(path);
  if (!r.ok) {
    const p = problem(r, "Check that git is installed on the session's machine and on its PATH, then press Try again.");
    return { ok: false, kind: "error", ...p };
  }
  const err = r.value.stderr;
  if (/not a git repository/i.test(err))
    return { ok: false, kind: "repo", why: "This folder is not in a git repository.", fix: "Run git init in the session's terminal to keep its history." };
  if (/no such path|does not exist in|bad revision 'HEAD'|no such ref|ambiguous argument 'HEAD'/i.test(err))
    return { ok: false, kind: "tracked", why: `${name} is not in git yet.`, fix: "Commit it, and its history shows here." };
  return { ok: false, kind: "error", why: err.trim() || `git stopped with code ${r.value.code}.`, fix: "Check the repository in the session's terminal, then press Try again." };
}

/** `when` (seconds since 1970) as people say an age: `now`, `5m`, `3h`, `2d`, `4mo`, `1y`. */
export function age(when: number, now = Date.now()): string {
  const s = Math.floor(now / 1000) - when;
  if (s < 60) return "now";
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  if (h < 24) return `${h}h`;
  const d = Math.floor(h / 24);
  if (d < 30) return `${d}d`;
  return d < 365 ? `${Math.floor(d / 30)}mo` : `${Math.floor(d / 365)}y`;
}

export const short = (sha: string) => sha.slice(0, 7);

// ── Blame ───────────────────────────────────────────────────────────────────

/** Lines `from` to `to` (from 1) that one commit last changed; an uncommitted group has a sha of zeros. */
export interface BlameGroup {
  sha: string;
  author: string;
  /** Seconds since 1970. */
  time: number;
  summary: string;
  from: number;
  to: number;
}

export const committed = (g: { sha: string }) => !/^0+$/.test(g.sha);

/** `git blame --porcelain`: each line's commit, its details told once per commit; lines in a row by one commit grouped. */
export function parseBlame(out: string): BlameGroup[] {
  const info = new Map<string, { author: string; time: number; summary: string }>();
  const groups: BlameGroup[] = [];
  let sha = "";
  let line = 0;
  for (const l of out.split("\n")) {
    const head = l.match(/^([0-9a-f]{40}) \d+ (\d+)(?: \d+)?$/);
    if (head) {
      [sha, line] = [head[1], Number(head[2])];
      if (!info.has(sha)) info.set(sha, { author: "", time: 0, summary: "" });
      continue;
    }
    const i = info.get(sha);
    if (!i) continue;
    if (l.startsWith("author ")) i.author = l.slice(7);
    else if (l.startsWith("author-time ")) i.time = Number(l.slice(12));
    else if (l.startsWith("summary ")) i.summary = l.slice(8);
    else if (l.startsWith("\t")) {
      const last = groups.at(-1);
      if (last && last.sha === sha && last.to === line - 1) last.to = line;
      else groups.push({ sha, author: "", time: 0, summary: "", from: line, to: line });
    }
  }
  // The details come after a commit's first line: filled in once all is read.
  return groups.map((g) => ({ ...g, ...info.get(g.sha)! }));
}

/** Who last changed each line of the file as it is saved. */
export async function loadBlame(path: string): Promise<Got<BlameGroup[]>> {
  const r = await git(path, ["blame", "--porcelain", "--", `./${baseName(path)}`]);
  if (!r.ok || r.value.code !== 0) return gitFailure(r, path);
  return { ok: true, value: parseBlame(r.value.stdout) };
}

/** The group holding line `line` (from 1). */
export function groupAt(groups: readonly BlameGroup[], line: number): BlameGroup | undefined {
  return groups.find((g) => g.from <= line && line <= g.to);
}

// ── File history ────────────────────────────────────────────────────────────

export interface Commit {
  sha: string;
  author: string;
  time: number;
  subject: string;
  /** The file's path at that commit, from the repository's top (a rename followed). */
  path: string;
}

/** The newest commits shown; shortcut: older ones are not listed, page with `--skip` when someone needs them. */
export const LOG_MAX = 200;

export function parseLog(out: string): Commit[] {
  return out
    .split("\x1e")
    .slice(1)
    .map((rec) => {
      const [head, ...rest] = rec.split("\n");
      const [sha, author, time, ...subject] = head.split("\x1f");
      return { sha, author, time: Number(time), subject: subject.join("\x1f"), path: rest.find((l) => l.trim())?.trim() ?? "" };
    })
    .filter((c) => /^[0-9a-f]{40}$/.test(c.sha) && c.path);
}

/** The commits that changed the file, newest first, through its renames. */
export async function loadLog(path: string): Promise<Got<Commit[]>> {
  const r = await git(path, ["log", "--follow", "-n", String(LOG_MAX), "--name-only", "--format=%x1e%H%x1f%an%x1f%at%x1f%s", "--", `./${baseName(path)}`]);
  if (!r.ok || r.value.code !== 0) return gitFailure(r, path);
  const commits = parseLog(r.value.stdout);
  if (!commits.length) return { ok: false, kind: "tracked", why: `${baseName(path)} is not in git yet.`, fix: "Commit it, and its history shows here." };
  return { ok: true, value: commits };
}

/** A version's text as the File tab shows it (`\n` line ends), or why not: binary, or over 2 MB. */
export function asVersion(text: string): Doc {
  if (text.slice(0, 8000).includes("\0")) return { ok: false, why: "This version is binary.", fix: "Files shows text only." };
  if (text.length > LARGE) return { ok: false, why: "This version is over 2 MB.", fix: "Look at it with git in the session's terminal." };
  return { ok: true, text: lf(text) };
}

/** The file as commit `c` left it. */
export async function loadAt(path: string, c: Commit): Promise<Doc> {
  const r = await git(path, ["show", `${c.sha}:${c.path}`]);
  if (!r.ok || r.value.code !== 0) {
    const { why, fix } = gitFailure(r, path);
    return { ok: false, why, fix };
  }
  return asVersion(r.value.stdout);
}

// ── Local history ───────────────────────────────────────────────────────────

/** The newest copies kept per file, and the most they hold together. */
export const LOCAL_MAX = 30;
export const LOCAL_CAP = 5 * 1024 * 1024;

/** A kept copy: `<ms>-<bytes>.txt`. */
export interface Snap {
  name: string;
  /** When it was saved, in ms since 1970. */
  at: number;
  bytes: number;
}

/** The size of `s` in UTF-8. */
export function utf8(s: string): number {
  let n = 0;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c < 0x80) n += 1;
    else if (c < 0x800) n += 2;
    else if (c >= 0xd800 && c < 0xdc00) {
      n += 4;
      i++;
    } else n += 3;
  }
  return n;
}

/** Two FNV-1a hashes of `s`, 16 hex digits: a folder name per file that no path's characters can break. */
export function pathHash(s: string): string {
  const fnv = (seed: number) => {
    let h = seed >>> 0;
    for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193) >>> 0;
    return h.toString(16).padStart(8, "0");
  };
  return fnv(0x811c9dc5) + fnv(0x2166136b);
}

/** Where `path`'s copies are kept. */
export function historyDir(root: string, path: string): string {
  return join(join(join(root, ".orrery"), "history"), pathHash(gitPath(root, path)));
}

/** The copies in a listing, newest first; anything else in the folder left out. */
export function parseSnaps(entries: readonly DirEntry[]): Snap[] {
  return entries
    .flatMap((e) => {
      const m = e.kind === "file" ? e.name.match(/^(\d+)-(\d+)\.txt$/) : null;
      return m ? [{ name: e.name, at: Number(m[1]), bytes: Number(m[2]) }] : [];
    })
    .sort((a, b) => b.at - a.at);
}

/**
 * The copies to delete: past the newest `LOCAL_MAX`, or past `LOCAL_CAP` together. Never the three newest: a restore
 * makes three at once (the tab's text, the disk's version, what it wrote), and none may push another out.
 */
export function toPrune(snaps: readonly Snap[]): Snap[] {
  let sum = 0;
  return snaps.filter((s, i) => {
    sum += s.bytes;
    return i >= 3 && (i >= LOCAL_MAX || sum > LOCAL_CAP);
  });
}

const outside: Problem = { why: "Local history keeps files inside the session's folder only.", fix: "Open the file from Files, beside its session." };

/** When the last copy was made: two in one millisecond, of one size, would be one file. */
let last = 0;

/** Keep `text` as `path`'s newest copy, then drop what is past the limits. A text over the cap is not kept. */
export async function snapshot(root: string, path: string, text: string, now = Date.now()): Promise<Done> {
  if (!inside(root, path)) return { ok: false, ...outside };
  const size = utf8(text);
  if (size > LOCAL_CAP) return { ok: true };
  const dir = historyDir(root, path);
  last = Math.max(now, last + 1);
  const file = join(dir, `${last}-${size}.txt`);
  let w = await writeTextFile(file, text);
  if (!w.ok && !("refused" in w)) {
    // The first copy: its folders are made one by one (`fs.mkdir` makes one); one already there fails, harmlessly.
    const all = join(join(root, ".orrery"), "history");
    for (const d of [join(root, ".orrery"), all, dir]) await run("fs.mkdir", [d]);
    // Git leaves the copies out by itself: no commit of the agent's takes them.
    await writeTextFile(join(all, ".gitignore"), "*\n");
    w = await writeTextFile(file, text);
  }
  if (!w.ok) return { ok: false, ...problem(w, "Check that the session's folder can be written, then save again.") };
  const l = await listDir(dir);
  if (l.ok) for (const s of toPrune(parseSnaps(l.value))) await run("fs.remove", [join(dir, s.name)]);
  return { ok: true };
}

/**
 * Before `disk` is written over `path`, which holds `there`: a copy of `there`, then the disk is read again. The copy
 * takes several calls, and what an agent writes meanwhile has no copy.
 */
export async function keepFirst(root: string, path: string, there: string, disk: string, again?: string): Promise<Check> {
  const copy = await snapshot(root, path, there);
  if (!copy.ok) return { do: "refuse", why: `Nothing was written: the disk's version could not be kept in local history first. ${copy.why}`, fix: copy.fix };
  return checkDisk(path, there, disk, again);
}

/**
 * Write `text` over `path` for another view (`files.write`), as a save does: only while the file holds `base`, what that
 * view read, and only once a copy of it is in local history.
 */
export async function writeOver(root: string, path: string, base: string, text: string): Promise<Done> {
  // Shown read only here for its size, or its copy would not be kept (`snapshot`).
  if (base.length > LARGE || utf8(base) > LOCAL_CAP) return { ok: false, why: "It is over 2 MB, more than Files writes.", fix: "Edit it in the session's terminal." };
  const again = "Check that the machine is connected, then try again.";
  let c = await checkDisk(path, base, text, again);
  if (c.do === "write") c = await keepFirst(root, path, base, text, again);
  if (c.do === "refuse") return { ok: false, why: c.why, fix: c.fix };
  if (c.do === "ask") return { ok: false, why: c.there === undefined ? "It is gone from the disk." : "It changed on disk since it was read.", fix: "Look at it again first." };
  if (c.do === "saved") return { ok: true };
  const w = await writeTextFile(path, text);
  if (!w.ok) return { ok: false, ...problem(w, again) };
  const copy = await snapshot(root, path, text);
  if (!copy.ok) notify(`${baseName(path)} is written, but no copy went to local history: ${copy.why} ${copy.fix}`);
  return { ok: true };
}

/** `path`'s copies, newest first; none when none was kept yet. */
export async function loadSnaps(root: string, path: string): Promise<Got<Snap[]>> {
  if (!inside(root, path)) return { ok: false, kind: "error", ...outside };
  const l = await listDir(historyDir(root, path));
  if (l.ok) return { ok: true, value: parseSnaps(l.value) };
  // No folder yet is no copy yet; a refusal says why.
  return "refused" in l ? { ok: false, kind: "error", ...l.refused } : { ok: true, value: [] };
}

export async function readSnap(root: string, path: string, s: Snap): Promise<Doc> {
  const d = await loadFile(join(historyDir(root, path), s.name));
  return d.ok ? asVersion(d.text) : d;
}

/** When a copy was saved, as the list shows it: `2026-12-03 14:05`. */
export function when(ms: number): string {
  const d = new Date(ms);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}:${two(d.getMinutes())}:${two(d.getSeconds())}`;
}

/** A size as the list shows it: `812 B`, `14 KB`, `1.2 MB`. */
export function size(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}
