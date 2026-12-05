// What the Worktrees view knows, apart from drawing: list the repository's worktrees, make one for a new branch
// beside the main one, and hand a worktree to New agent (the shell command `agent.new <folder>`).

import { exec, run, type ExecResult, type Result } from "@getorrery/app";

// Read-only reads take no lock: a view's refresh never blocks the agent's own git.
export const LIST_ARGS = ["--no-optional-locks", "worktree", "list", "--porcelain"];

export interface Worktree {
  path: string;
  head: string;
  /** The branch checked out, without `refs/heads/`; empty when detached. */
  branch: string;
  bare: boolean;
  locked: boolean;
  /** git says its folder is gone (`git worktree prune` removes it). */
  prunable: boolean;
}

export type Problem = { why: string; fix: string };
export type Listed = { ok: true; worktrees: Worktree[] } | ({ ok: false } & Problem);

/** `git worktree list --porcelain`: blocks of `key value` lines, one per worktree, the main one first. */
export function parseWorktrees(out: string): Worktree[] {
  return out
    .replace(/\r/g, "")
    .split(/\n\n+/)
    .filter((b) => b.trim())
    .map((block) => {
      const wt: Worktree = { path: "", head: "", branch: "", bare: false, locked: false, prunable: false };
      for (const line of block.split("\n")) {
        const [key, ...rest] = line.split(" ");
        const value = rest.join(" ");
        if (key === "worktree") wt.path = value;
        else if (key === "HEAD") wt.head = value.slice(0, 7);
        else if (key === "branch") wt.branch = value.replace(/^refs\/heads\//, "");
        else if (key === "bare") wt.bare = true;
        else if (key === "locked") wt.locked = true;
        else if (key === "prunable") wt.prunable = true;
      }
      return wt;
    });
}

/** A worktree's line: `fix/x · a1b2c3d · locked`, the shapes saying its state without colour. */
export function worktreeText(w: Worktree): string {
  const tags = [w.bare && "bare", w.locked && "locked", w.prunable && "✗ folder gone"].filter(Boolean);
  return [w.branch || `detached at ${w.head}`, w.branch ? w.head : "", ...tags].filter(Boolean).join(" · ");
}

/** What git refuses as a branch name, said before it runs (check-ref-format's rules, the common ones). */
export function branchProblem(name: string): string | undefined {
  if (!name) return "Type a branch name.";
  if (/\s/.test(name)) return "A branch name has no spaces.";
  if (name.startsWith("-") || name.startsWith("/") || name.endsWith("/") || name.endsWith(".") || name.endsWith(".lock")) {
    return "A branch name does not start with - or /, nor end with /, . or .lock.";
  }
  if (/\.\.|[~^:?*[\\]|@\{/.test(name)) return "A branch name has none of .. ~ ^ : ? * [ \\ @{.";
  return undefined;
}

/** The new worktree's folder: beside the main one, named after it and the branch (`shop-fix-x`). */
export function newPath(main: string, branch: string): string {
  const i = Math.max(main.lastIndexOf("/"), main.lastIndexOf("\\"));
  const sep = main[i] ?? "/";
  return `${main.slice(0, i)}${sep}${main.slice(i + 1)}-${branch.replace(/[^A-Za-z0-9._-]+/g, "-")}`;
}

function failure(r: Result<ExecResult>): Problem {
  if (!r.ok) {
    if ("refused" in r) return r.refused;
    return { why: r.error, fix: "Check that the machine is connected, then press r." };
  }
  const stderr = r.value.stderr.trim();
  if (/not a git repository/i.test(stderr)) {
    return { why: "This folder is not a git repository.", fix: "Open an agent in a git repository, then press r." };
  }
  if (/already exists/i.test(stderr)) return { why: stderr.replace(/^fatal: /, ""), fix: "Pick another branch name (n)." };
  return { why: stderr || `git exited with code ${r.value.code}.`, fix: "Fix what git says, then press r." };
}

export async function loadWorktrees(cwd: string): Promise<Listed> {
  const r = await exec("git", LIST_ARGS, { cwd });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return { ok: true, worktrees: parseWorktrees(r.value.stdout) };
}

/**
 * Hand a folder to New agent: the shell command `agent.new <folder>` opens New agent with the folder filled in.
 * Starting the agent stays the person's act there (a view never opens a terminal).
 */
export async function newAgentIn(folder: string): Promise<{ ok: true } | ({ ok: false } & Problem)> {
  const r = await run("agent.new", [folder]);
  if (r.ok) return { ok: true };
  if ("refused" in r) return { ok: false, ...r.refused };
  return { ok: false, why: `New agent did not open: ${r.error}`, fix: `Open New agent (ctrl+space t) and type ${folder}.` };
}

/** `git worktree add -b <branch> -- <folder> [<base>]` beside the main worktree, then New agent in it. */
export async function createWorktree(cwd: string, main: string, branch: string, base?: string): Promise<{ ok: true; path: string } | ({ ok: false } & Problem)> {
  const bad = branchProblem(branch);
  if (bad) return { ok: false, why: bad, fix: "Type another name, then press enter." };
  const path = newPath(main, branch);
  const r = await exec("git", ["worktree", "add", "-b", branch, "--", path, ...(base ? [base] : [])], { cwd });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  const a = await newAgentIn(path);
  return a.ok ? { ok: true, path } : a;
}

// ── What each worktree is like (the desktop's list) ─────────────────────────

export const STATUS_ARGS = ["--no-optional-locks", "status", "--porcelain=v2", "--branch"];

export interface WtStatus {
  /** Commits ahead of and behind its upstream; undefined without an upstream. */
  ahead?: number;
  behind?: number;
  /** Changed and untracked files. */
  changed: number;
}

/** `git status --porcelain=v2 --branch`: `# branch.ab +1 -2` gives ahead/behind, every other line is a changed file. */
export function parseStatus(out: string): WtStatus {
  const s: WtStatus = { changed: 0 };
  for (const line of out.replace(/\r/g, "").split("\n")) {
    if (!line) continue;
    const ab = /^# branch\.ab \+(\d+) -(\d+)/.exec(line);
    if (ab) {
      s.ahead = Number(ab[1]);
      s.behind = Number(ab[2]);
    } else if (!line.startsWith("#")) s.changed++;
  }
  return s;
}

/** One worktree's state, read in its own folder; undefined when git cannot read it (a gone folder). */
export async function loadStatus(path: string): Promise<WtStatus | undefined> {
  const r = await exec("git", STATUS_ARGS, { cwd: path });
  return r.ok && r.value.code === 0 ? parseStatus(r.value.stdout) : undefined;
}

/** The same folder, whatever its slashes, its case or a trailing slash (Windows paths ignore case). */
export function samePath(a: string, b: string): boolean {
  const n = (p: string) => p.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
  return n(a) === n(b);
}

/** `git worktree remove -- <folder>`, never forced: git refuses a worktree with changes or locked, and says why. */
export async function removeWorktree(cwd: string, path: string): Promise<{ ok: true } | ({ ok: false } & Problem)> {
  const r = await exec("git", ["worktree", "remove", "--", path], { cwd });
  if (r.ok && r.value.code === 0) return { ok: true };
  const p = failure(r);
  if (r.ok && /modified or untracked|is dirty|locked/i.test(r.value.stderr)) return { ok: false, why: p.why, fix: "Commit or discard its changes (or unlock it), then delete it again." };
  return { ok: false, ...p };
}

// ── Bases, lock and prune ───────────────────────────────────────────────────

export const BRANCHES_ARGS = ["--no-optional-locks", "branch", "--format=%(refname:short)"];

/** The local branches a new one can start from; empty when git cannot read them (the form then offers HEAD). */
export async function loadBranches(cwd: string): Promise<string[]> {
  const r = await exec("git", BRANCHES_ARGS, { cwd });
  if (!r.ok || r.value.code !== 0) return [];
  return r.value.stdout.split(/\r?\n/).map((b) => b.trim()).filter(Boolean);
}

type Done = { ok: true } | ({ ok: false } & Problem);

async function git(cwd: string, args: string[], fix: string): Promise<Done> {
  const r = await exec("git", args, { cwd });
  if (r.ok && r.value.code === 0) return { ok: true };
  const p = failure(r);
  return { ok: false, why: p.why, fix: r.ok && !/not a git repository/i.test(r.value.stderr) ? fix : p.fix };
}

/** Lock keeps git from pruning or removing a worktree (one on a drive that comes and goes); unlock undoes it. */
export function setLocked(cwd: string, path: string, locked: boolean): Promise<Done> {
  return git(cwd, ["worktree", locked ? "lock" : "unlock", "--", path], "Fix what git says, then press r.");
}

/** `git worktree prune`: forgets the worktrees whose folder is gone; their branches stay. */
export function pruneWorktrees(cwd: string): Promise<Done> {
  return git(cwd, ["worktree", "prune"], "Fix what git says, then prune again.");
}
