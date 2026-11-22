// What the Worktrees view knows, apart from drawing: list the repository's worktrees, make one for a new branch
// beside the main one, and hand a worktree to New agent (the shell command `agent.new <folder>`).

import { exec, run, type ExecResult, type Result } from "@getorrery/app";

export const LIST_ARGS = ["worktree", "list", "--porcelain"];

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

/** `git worktree add -b <branch> -- <folder>` beside the main worktree, then New agent in it. */
export async function createWorktree(cwd: string, main: string, branch: string): Promise<{ ok: true; path: string } | ({ ok: false } & Problem)> {
  const bad = branchProblem(branch);
  if (bad) return { ok: false, why: bad, fix: "Type another name, then press enter." };
  const path = newPath(main, branch);
  const r = await exec("git", ["worktree", "add", "-b", branch, "--", path], { cwd });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  const a = await newAgentIn(path);
  return a.ok ? { ok: true, path } : a;
}
