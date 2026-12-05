// What the Git graph view knows, apart from drawing: read the branches and the history with git's own graph, and
// parse them. Fields are split on the unit separator (0x1f), which no ref name or subject holds.

import { exec, type ExecResult, type Result } from "@getorrery/app";

export const LOG_ARGS = ["log", "--graph", "--all", "--date-order", "-n", "200", "--no-color", "--format=%x1f%h%x1f%D%x1f%s%x1f%an%x1f%cr"];
export const BRANCH_ARGS = ["for-each-ref", "refs/heads", "--format=%(HEAD)%1f%(refname:short)%1f%(upstream:short)%1f%(upstream:track)"];

export interface Branch {
  name: string;
  current: boolean;
  upstream: string;
  /** `ahead 1, behind 2`, `gone`, or empty when even or without an upstream. */
  track: string;
}

/** A row of the graph: a commit, or only the lines between commits (`|\`, `|/`). */
export interface Row {
  graph: string;
  commit?: { hash: string; refs: string; subject: string; author: string; age: string };
}

export type Graph = { ok: true; branches: Branch[]; rows: Row[] } | { ok: false; why: string; fix: string };

export function parseBranches(out: string): Branch[] {
  return out
    .split("\n")
    .filter(Boolean)
    .map((line) => {
      const [head, name, upstream = "", track = ""] = line.split("\x1f");
      return { name, current: head === "*", upstream, track: track.replace(/^\[|\]$/g, "") };
    });
}

export function parseLog(out: string): Row[] {
  return out
    .split("\n")
    .filter((l) => l.trim() !== "")
    .map((line) => {
      const at = line.indexOf("\x1f");
      if (at < 0) return { graph: line.trimEnd() };
      const [hash, refs, subject, author, age] = line.slice(at + 1).split("\x1f");
      return { graph: line.slice(0, at), commit: { hash, refs, subject, author, age } };
    });
}

/** A branch's line: `* main → origin/main (ahead 1)`; `*` marks the one checked out. */
export function branchText(b: Branch): string {
  const up = b.upstream ? ` → ${b.upstream}` : "";
  const track = b.track ? ` (${b.track})` : "";
  return `${b.current ? "*" : " "} ${b.name}${up}${track}`;
}

/** A row's line: the graph, then `a1b2c3d (HEAD -> main) Subject`. */
export function rowText(r: Row): string {
  if (!r.commit) return r.graph;
  const refs = r.commit.refs ? ` (${r.commit.refs})` : "";
  return `${r.graph}${r.commit.hash}${refs} ${r.commit.subject}`; // git pads the graph with its own space
}

function failure(r: Result<ExecResult>): { why: string; fix: string } {
  if (!r.ok) {
    if ("refused" in r) return r.refused;
    return { why: r.error, fix: "Check that the machine is connected, then press r." };
  }
  const stderr = r.value.stderr.trim();
  if (/not a git repository/i.test(stderr)) {
    return { why: "This folder is not a git repository.", fix: "Open an agent in a git repository, then press r." };
  }
  if (/does not have any commits/i.test(stderr)) return { why: "No commits yet.", fix: "Make a first commit, then press r." };
  return { why: stderr || `git exited with code ${r.value.code}.`, fix: "Fix what git says, then press r." };
}

export async function loadGraph(cwd: string): Promise<Graph> {
  const b = await exec("git", BRANCH_ARGS, { cwd });
  if (!b.ok || b.value.code !== 0) return { ok: false, ...failure(b) };
  const l = await exec("git", LOG_ARGS, { cwd });
  if (!l.ok || l.value.code !== 0) return { ok: false, ...failure(l) };
  return { ok: true, branches: parseBranches(b.value.stdout), rows: parseLog(l.value.stdout) };
}

// ── The desktop's extras: refs one by one, and a commit's files ─────────────

export type RefKind = "head" | "local" | "remote" | "tag";
/**
 * `HEAD -> main, origin/main, tag: v1` as refs with their kind: `HEAD -> main` is the checked-out branch; a name
 * among `local` (the branches) is local, any other with a slash a remote one.
 */
export function parseRefs(refs: string, local: ReadonlySet<string>): { name: string; kind: RefKind }[] {
  return refs
    .split(", ")
    .filter(Boolean)
    .map((r) => {
      if (r.startsWith("HEAD -> ")) return { name: r.slice(8), kind: "head" as const };
      if (r === "HEAD") return { name: "HEAD", kind: "head" as const };
      if (r.startsWith("tag: ")) return { name: r.slice(5), kind: "tag" as const };
      return { name: r, kind: !local.has(r) && r.includes("/") ? ("remote" as const) : ("local" as const) };
    });
}

export const filesArgs = (hash: string) => ["show", "--no-color", "--name-status", "--format=", hash];

export interface CommitFile {
  /** git's letter: M, A, D, R (renamed), C (copied), T (type changed). */
  status: string;
  path: string;
}
export type Files = { ok: true; files: CommitFile[] } | { ok: false; why: string; fix: string };

/** `git show --name-status --format=`: `M\tpath`, `R100\told\tnew` (the new path kept). */
export function parseFiles(out: string): CommitFile[] {
  return out
    .replace(/\r/g, "")
    .split("\n")
    .filter((l) => l.includes("\t"))
    .map((l) => {
      const parts = l.split("\t");
      return { status: parts[0][0] ?? "M", path: parts[parts.length - 1] };
    });
}

export async function loadFiles(cwd: string, hash: string): Promise<Files> {
  const r = await exec("git", filesArgs(hash), { cwd });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return { ok: true, files: parseFiles(r.value.stdout) };
}
