// What the Changes view knows, apart from drawing: parse git's output, load a folder's changes and branch, stage a
// file, open one (the shell's `open-file`, which the Files extension answers), and each row's props for
// `@getorrery/app/ui`'s Row: the Rust view (`../../changes-rs`) sends the same props, so both draw alike.

import { exec, run, type ExecResult, type Result } from "@getorrery/app";
import type { Span, Token } from "@getorrery/app/ui";

export type Kind = "modified" | "added" | "deleted" | "renamed" | "copied" | "type" | "untracked" | "conflict";

export interface StatusEntry {
  path: string;
  /** The path before a rename or copy. */
  from?: string;
  kind: Kind;
}

export interface Counts {
  /** `null` for a binary file. */
  added: number | null;
  deleted: number | null;
}

export interface FileChange extends StatusEntry, Partial<Counts> {}

export interface Changes {
  staged: FileChange[];
  unstaged: FileChange[];
  /** The branch checked out, or the short sha of a detached HEAD; "" until read. */
  branch: string;
}

export type Load = { ok: true; changes: Changes } | { ok: false; why: string; fix: string };

const KINDS: Record<string, Kind> = {
  M: "modified",
  A: "added",
  D: "deleted",
  R: "renamed",
  C: "copied",
  T: "type",
};
const CONFLICTS = new Set(["DD", "AU", "UD", "UA", "DU", "AA", "UU"]);

/** `git status --porcelain=v1 -z`: `XY path\0`, and for a rename or copy `XY to\0from\0`. */
export function parseStatus(z: string): { staged: StatusEntry[]; unstaged: StatusEntry[] } {
  const staged: StatusEntry[] = [];
  const unstaged: StatusEntry[] = [];
  const fields = z.split("\0");
  for (let i = 0; i < fields.length; i++) {
    const f = fields[i];
    if (f.length < 4) continue; // the empty tail after the last \0
    const xy = f.slice(0, 2);
    const path = f.slice(3);
    const [x, y] = xy;
    if (xy === "??") {
      unstaged.push({ path, kind: "untracked" });
      continue;
    }
    if (xy === "!!") continue;
    if (CONFLICTS.has(xy)) {
      unstaged.push({ path, kind: "conflict" });
      continue;
    }
    let from: string | undefined;
    if (x === "R" || x === "C") from = fields[++i];
    if (x !== " " && KINDS[x]) staged.push(from === undefined ? { path, kind: KINDS[x] } : { path, from, kind: KINDS[x] });
    if (y !== " " && KINDS[y]) unstaged.push({ path, kind: KINDS[y] });
  }
  return { staged, unstaged };
}

/** `git diff [--cached] --numstat -z`: `A\tD\tpath\0`, a rename `A\tD\t\0from\0to\0`, a binary `-\t-\t…`. Keyed by the new path. */
export function parseNumstat(z: string): Map<string, Counts> {
  const out = new Map<string, Counts>();
  const fields = z.split("\0");
  for (let i = 0; i < fields.length; i++) {
    const m = /^(\d+|-)\t(\d+|-)\t(.*)$/s.exec(fields[i]);
    if (!m) continue;
    let path = m[3];
    if (path === "") {
      i += 2; // from, then to
      path = fields[i] ?? "";
    }
    const n = (s: string) => (s === "-" ? null : Number(s));
    out.set(path, { added: n(m[1]), deleted: n(m[2]) });
  }
  return out;
}

export function combine(
  status: { staged: StatusEntry[]; unstaged: StatusEntry[] },
  unstagedCounts: Map<string, Counts>,
  stagedCounts: Map<string, Counts>,
): Changes {
  const withCounts = (e: StatusEntry, counts: Map<string, Counts>): FileChange => ({ ...e, ...counts.get(e.path) });
  return {
    staged: status.staged.map((e) => withCounts(e, stagedCounts)),
    unstaged: status.unstaged.map((e) => withCounts(e, unstagedCounts)),
    branch: "",
  };
}

/** A row's end, as Row's `trailing` spans: `+8` added, ` -3` deleted, `new` untracked, `bin` binary; none for 0/0. */
export function trailing(c: FileChange): Span[] | undefined {
  if (c.added === undefined) return c.kind === "untracked" ? [["new", "d"]] : undefined;
  if (c.added === null) return [["bin", "d"]];
  const out: Span[] = [];
  if (c.added > 0) out.push([`+${c.added}`, "ok"]);
  if ((c.deleted ?? 0) > 0) out.push([` -${c.deleted}`, "er"]);
  return out.length ? out : undefined;
}

/** The header's right end: `main · 5 files `. */
export function headText(branch: string, files: number): string {
  return `${branch} · ${files} file${files === 1 ? "" : "s"} `;
}

/** What to show for a git run that failed, or a call the node did not run. */
export function failure(r: Result<ExecResult>): { why: string; fix: string } {
  if (!r.ok) {
    if ("refused" in r) return r.refused;
    return { why: r.error, fix: "Check that the machine is connected, then press r to try again." };
  }
  const stderr = r.value.stderr.trim();
  if (/not a git repository/i.test(stderr)) {
    return { why: "This folder is not a git repository.", fix: "Open an agent in a git repository, or run `git init` here." };
  }
  return { why: stderr || `git exited with code ${r.value.code}.`, fix: "Fix what git says, then press r." };
}

/** git reads that leave `.git/index` as it is: a rewrite would wake the panel's own watch of the folder, without end. */
const QUIET = "--no-optional-locks";

/** Run the three git reads in the folder and put them together. */
export async function loadChanges(cwd: string): Promise<Load> {
  const status = await exec("git", [QUIET, "status", "--porcelain=v1", "-z"], { cwd });
  if (!status.ok || status.value.code !== 0) return { ok: false, ...failure(status) };
  const unstaged = await exec("git", [QUIET, "diff", "--numstat", "-z"], { cwd });
  if (!unstaged.ok || unstaged.value.code !== 0) return { ok: false, ...failure(unstaged) };
  const staged = await exec("git", [QUIET, "diff", "--cached", "--numstat", "-z"], { cwd });
  if (!staged.ok || staged.value.code !== 0) return { ok: false, ...failure(staged) };
  // `symbolic-ref` names an unborn branch too; it exits 1 on a detached HEAD, which shows its short sha.
  let head = await exec("git", [QUIET, "symbolic-ref", "--short", "-q", "HEAD"], { cwd });
  if (head.ok && head.value.code === 1) head = await exec("git", [QUIET, "rev-parse", "--short", "HEAD"], { cwd });
  if (!head.ok || head.value.code !== 0) return { ok: false, ...failure(head) };
  const changes = combine(parseStatus(status.value.stdout), parseNumstat(unstaged.value.stdout), parseNumstat(staged.value.stdout));
  return { ok: true, changes: { ...changes, branch: head.value.stdout.trim() } };
}

const roots = new Map<string, string>();
/**
 * The repository's root (`git rev-parse --show-toplevel`): git's paths are relative to it, not to an agent's folder
 * in a subfolder. Read once per folder; when the read fails, the folder itself, and it is read again next time.
 */
export async function repoRoot(cwd: string): Promise<string> {
  const known = roots.get(cwd);
  if (known !== undefined) return known;
  const r = await exec("git", [QUIET, "rev-parse", "--show-toplevel"], { cwd });
  const root = r.ok && r.value.code === 0 ? r.value.stdout.trim() : "";
  if (!root) return cwd;
  roots.set(cwd, root);
  return root;
}

/** `git add -- <path>` at the repository's root: `--` so a path that starts with `-` is never read as a flag. */
export async function stage(cwd: string, path: string): Promise<{ ok: true } | { ok: false; why: string; fix: string }> {
  const r = await exec("git", ["add", "--", path], { cwd: await repoRoot(cwd) });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return { ok: true };
}

/** A git path under the repository's root as an absolute path. */
export const absolute = (cwd: string, path: string) => `${cwd.replace(/[\\/]+$/, "")}/${path}`;

/**
 * Open a file in the Files extension (the shell's `open-file <path> <cwd>`: the path from the repository's root, the
 * agent's folder as `cwd`); the words to notify when it cannot.
 */
export async function openFile(cwd: string, c: FileChange): Promise<string | undefined> {
  if (c.kind === "deleted") return `${c.path} is deleted: nothing to open`;
  const r = await run("open-file", [absolute(await repoRoot(cwd), c.path), cwd]);
  if (r.ok) return undefined;
  return "refused" in r ? `${r.refused.why} ${r.refused.fix}` : r.error;
}

/** One line of a section: a folder (`▾ src/`) or a file. `name` is what the line shows after its indent. */
export type Row =
  | { dir: true; key: string; name: string; depth: number; open: boolean }
  | { dir: false; change: FileChange; name: string; depth: number };

/** A rename or copy reads `old → new`: file names in the tree, whole paths flat. */
const named = (c: FileChange, name: string, from = c.from) => (from ? `${from} → ${name}` : name);

function bySegments(a: string[], b: string[]): number {
  for (let i = 0; i < Math.min(a.length, b.length); i++) if (a[i] !== b[i]) return a[i] < b[i] ? -1 : 1;
  return a.length - b.length;
}

/**
 * Flat: one row per file, its whole path. Tree: a row per folder, its files under it by name, one depth per
 * folder; a folder whose key (`src/`, `src/ui/`) is in `folded` hides everything under it.
 */
export function rows(files: FileChange[], tree: boolean, folded: ReadonlySet<string>): Row[] {
  if (!tree) return files.map((change) => ({ dir: false, change, name: named(change, change.path), depth: 0 }));
  const out: Row[] = [];
  let shown: string[] = []; // the folders the previous file sat in
  // An untracked folder is one entry whose path ends in `/`: a leaf named `folder/`, not a folder with a nameless file.
  const sorted = files.map((c) => ({ c, parts: c.path.replace(/\/$/, "").split("/") })).sort((a, b) => bySegments(a.parts, b.parts));
  for (const { c, parts } of sorted) {
    const dirs = parts.slice(0, -1);
    let same = 0;
    while (same < dirs.length && dirs[same] === shown[same]) same++;
    let hidden = false;
    for (let d = 0; d < dirs.length; d++) {
      const key = `${dirs.slice(0, d + 1).join("/")}/`;
      const open = !folded.has(key);
      if (d >= same) out.push({ dir: true, key, name: `${dirs[d]}/`, depth: d, open });
      if (!open) {
        hidden = true;
        break;
      }
    }
    shown = dirs;
    const leaf = parts[parts.length - 1] + (c.path.endsWith("/") ? "/" : "");
    if (!hidden) out.push({ dir: false, change: c, name: named(c, leaf, c.from?.split("/").pop()), depth: dirs.length });
  }
  return out;
}

/** Each kind's tone (`@getorrery/app/ui`'s tokens): a copy reads as added, a type change as modified. */
export const TONE: Record<Kind, Token> = {
  modified: "at",
  type: "at",
  added: "ok",
  copied: "ok",
  untracked: "ok",
  deleted: "er",
  conflict: "er",
  renamed: "ch",
};

/**
 * A row's props for `@getorrery/app/ui`'s Row, in the order the Rust view sends them: a folder is a muted ▾/▸ and
 * its name bold; a file its letter in its tone, its name, and its counts at the end. `quiet`: a selected row keeps
 * the letter's colour and the name's weight.
 */
export function rowProps(r: Row, selected: boolean) {
  const indent = 1 + 2 * r.depth;
  if (r.dir) return { indent, glyph: r.open ? "▾" : "▸", text: r.name, bold: true, quiet: true, selected };
  const t = trailing(r.change);
  return {
    indent,
    glyph: MARK[r.change.kind],
    glyphTone: TONE[r.change.kind],
    text: r.name,
    quiet: true,
    selected,
    ...(t ? { trailing: t } : {}),
  };
}

/** The status letter git uses for each kind. */
export const MARK: Record<Kind, string> = {
  modified: "M",
  added: "A",
  deleted: "D",
  renamed: "R",
  copied: "C",
  type: "T",
  untracked: "?",
  conflict: "U",
};

/** The two key lines under the list. */
export const HINTS = ["s stage · ↑↓ move · r refresh", "t tree/flat · enter open"];
