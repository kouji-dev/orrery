// What the Changes view knows, apart from drawing: parse git's output, load a folder's changes, stage a file.
// Pure parsing first (tested on its own), then the two calls that go through `exec`.

import { exec, type ExecResult, type Result } from "@getorrery/app";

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
  };
}

/** `+3 −1`, `binary`, or `new` for an untracked file git has not counted. */
export function countsText(c: FileChange): string {
  if (c.added === undefined) return c.kind === "untracked" ? "new" : "";
  if (c.added === null) return "binary";
  return `+${c.added} −${c.deleted}`;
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

/** Run the three git reads in the folder and put them together. */
export async function loadChanges(cwd: string): Promise<Load> {
  const status = await exec("git", ["status", "--porcelain=v1", "-z"], { cwd });
  if (!status.ok || status.value.code !== 0) return { ok: false, ...failure(status) };
  const unstaged = await exec("git", ["diff", "--numstat", "-z"], { cwd });
  if (!unstaged.ok || unstaged.value.code !== 0) return { ok: false, ...failure(unstaged) };
  const staged = await exec("git", ["diff", "--cached", "--numstat", "-z"], { cwd });
  if (!staged.ok || staged.value.code !== 0) return { ok: false, ...failure(staged) };
  return {
    ok: true,
    changes: combine(parseStatus(status.value.stdout), parseNumstat(unstaged.value.stdout), parseNumstat(staged.value.stdout)),
  };
}

/** `git add -- <path>`: `--` so a path that starts with `-` is never read as a flag. */
export async function stage(cwd: string, path: string): Promise<{ ok: true } | { ok: false; why: string; fix: string }> {
  const r = await exec("git", ["add", "--", path], { cwd });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return { ok: true };
}
