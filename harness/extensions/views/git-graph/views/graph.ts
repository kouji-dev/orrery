// What the Git graph view knows, apart from drawing: read the branches and the history with git's own graph, and
// parse them; on the desktop also a commit's details, files and diffs, a range between two commits, and the
// commit menu's git commands. Fields are split on the unit separator (0x1f), which no ref name or subject holds.

import { exec, type ExecResult, type Result } from "@getorrery/app";

/** Reads never take git's optional locks: an agent committing in the same repository is never blocked by them. */
export const QUIET = "--no-optional-locks";
/** Commits read at a time: the first read and each "Load more". */
export const PAGE = 200;
export const logArgs = (n: number) => [QUIET, "log", "--graph", "--all", "--date-order", "-n", String(n), "--no-color", "--format=%x1f%h%x1f%D%x1f%s%x1f%an%x1f%cr%x1f%H"];
export const LOG_ARGS = logArgs(PAGE);
export const BRANCH_ARGS = [QUIET, "for-each-ref", "refs/heads", "--format=%(HEAD)%1f%(refname:short)%1f%(upstream:short)%1f%(upstream:track)"];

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
  commit?: { hash: string; refs: string; subject: string; author: string; age: string; full?: string };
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
      const [hash, refs, subject, author, age, full] = line.slice(at + 1).split("\x1f");
      const commit = { hash, refs, subject, author, age };
      return { graph: line.slice(0, at), commit: full?.trim() ? { ...commit, full: full.trim() } : commit };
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

/** The branches and the last `n` commits (`PAGE` at first; "Load more" asks for more). */
export async function loadGraph(cwd: string, n = PAGE): Promise<Graph> {
  const b = await exec("git", BRANCH_ARGS, { cwd });
  if (!b.ok || b.value.code !== 0) return { ok: false, ...failure(b) };
  const l = await exec("git", logArgs(n), { cwd });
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


/** The commits whose subject or author holds `q` (any case), or whose hash starts with it; every row when `q` is blank. */
export function filterRows(rows: Row[], q: string): Row[] {
  const t = q.trim().toLowerCase();
  if (!t) return rows;
  return rows.filter((r) => {
    const c = r.commit;
    return !!c && (c.subject.toLowerCase().includes(t) || c.author.toLowerCase().includes(t) || (c.full ?? c.hash).toLowerCase().startsWith(t));
  });
}

// ── A commit's details ─────────────────────────────────────────────────────────

export interface Detail {
  hash: string;
  parents: string[];
  author: string;
  email: string;
  date: string;
  /** The whole message: the subject, then its body. */
  message: string;
}
export type Details = { ok: true; detail: Detail } | { ok: false; why: string; fix: string };

export const detailArgs = (hash: string) => [QUIET, "show", "-s", "--no-color", "--date=format:%Y-%m-%d %H:%M", "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%ad%x1f%B", hash];

export function parseDetail(out: string): Detail {
  const [hash = "", parents = "", author = "", email = "", date = "", ...rest] = out.replace(/\r/g, "").split("\x1f");
  return { hash: hash.trim(), parents: parents.split(" ").filter(Boolean), author, email, date, message: rest.join("\x1f").trimEnd() };
}

export async function loadDetail(cwd: string, hash: string): Promise<Details> {
  const r = await exec("git", detailArgs(hash), { cwd });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return { ok: true, detail: parseDetail(r.value.stdout) };
}

// ── What changed: in one commit, or between two ───────────────────────────────

/** One commit (against its first parent: a merge shows what it brought in), or the range from `base` to `tip`. */
export type Span = { hash: string } | { base: string; tip: string };

/** `git show` of the commit, or `git diff base tip`, as `--name-status` or `--numstat`, NUL-separated (any path). */
export function changeArgs(span: Span, form: "--name-status" | "--numstat"): string[] {
  if ("hash" in span) return [QUIET, "show", "--format=", "--no-color", "-M", "--diff-merges=first-parent", form, "-z", span.hash];
  return [QUIET, "diff", "--no-color", "-M", form, "-z", span.base, span.tip];
}

export interface CommitFile {
  /** git's letter: M, A, D, R (renamed), C (copied), T (type changed). */
  status: string;
  path: string;
  /** A rename's or a copy's old path. */
  from?: string;
  /** Lines added and removed; null for a binary file. */
  add?: number | null;
  del?: number | null;
}
export type Files = { ok: true; files: CommitFile[] } | { ok: false; why: string; fix: string };

/** `--name-status -z`: `M\0path\0`, a rename or a copy `R100\0old\0new\0`. */
export function parseNameStatus(z: string): CommitFile[] {
  const f = z.split("\0");
  const out: CommitFile[] = [];
  for (let i = 0; i < f.length; i++) {
    const s = f[i].trim();
    if (!/^[A-Z]\d*$/.test(s)) continue;
    if (s[0] === "R" || s[0] === "C") {
      out.push({ status: s[0], from: f[i + 1], path: f[i + 2] ?? "" });
      i += 2;
    } else out.push({ status: s[0], path: f[++i] ?? "" });
  }
  return out.filter((x) => x.path);
}

/** `--numstat -z`: `A\tD\tpath\0`, a rename `A\tD\t\0old\0new\0`, a binary `-\t-\t…`. Keyed by the new path. */
export function parseNumstat(z: string): Map<string, { add: number | null; del: number | null }> {
  const out = new Map<string, { add: number | null; del: number | null }>();
  const f = z.split("\0");
  for (let i = 0; i < f.length; i++) {
    const m = /^(\d+|-)\t(\d+|-)\t(.*)$/s.exec(f[i].replace(/^\n/, ""));
    if (!m) continue;
    let path = m[3];
    if (path === "") path = f[(i += 2)] ?? "";
    const n = (v: string) => (v === "-" ? null : Number(v));
    out.set(path, { add: n(m[1]), del: n(m[2]) });
  }
  return out;
}

/** The files changed in `span`, each with its lines added and removed. */
export async function loadFiles(cwd: string, span: Span): Promise<Files> {
  const s = await exec("git", changeArgs(span, "--name-status"), { cwd });
  if (!s.ok || s.value.code !== 0) return { ok: false, ...failure(s) };
  const n = await exec("git", changeArgs(span, "--numstat"), { cwd });
  const counts = n.ok && n.value.code === 0 ? parseNumstat(n.value.stdout) : new Map();
  return { ok: true, files: parseNameStatus(s.value.stdout).map((f) => ({ ...f, ...(counts.get(f.path) ?? {}) })) };
}

export type Sides = { ok: true; old: string; new: string } | { ok: false; why: string; fix: string };

const binary = (t: string) => t.slice(0, 8000).includes("\0");

/** A file's text before and after `span` (`git show rev:path`): an added file has no before, a deleted one no after. */
export async function loadSides(cwd: string, span: Span, f: CommitFile): Promise<Sides> {
  const base = "hash" in span ? `${span.hash}^` : span.base;
  const tip = "hash" in span ? span.hash : span.tip;
  const show = async (spec: string): Promise<string | Sides> => {
    const r = await exec("git", [QUIET, "show", "--no-color", spec], { cwd });
    if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
    if (r.value.truncated) return { ok: false, why: "This file is over 4 MB: its change is not drawn.", fix: `Run git diff ${base} ${tip} -- ${f.path} in a terminal.` };
    return r.value.stdout.replace(/\r\n/g, "\n");
  };
  const old = f.status === "A" ? "" : await show(`${base}:${f.from ?? f.path}`);
  if (typeof old !== "string") return old;
  const now = f.status === "D" ? "" : await show(`${tip}:${f.path}`);
  if (typeof now !== "string") return now;
  if (f.add === null || binary(old) || binary(now)) return { ok: false, why: "This is a binary file.", fix: "Open it with another program to see what changed." };
  return { ok: true, old, new: now };
}

// ── The commit menu's git commands (they write: the graph is read again after each) ──

export type ResetMode = "soft" | "mixed" | "hard";
export type Write = { kind: "checkout" } | { kind: "branch"; name: string } | { kind: "cherry-pick" } | { kind: "revert" } | { kind: "reset"; mode: ResetMode };

export function writeArgs(w: Write, hash: string): string[] {
  switch (w.kind) {
    case "checkout":
      return ["checkout", "--detach", hash];
    case "branch":
      return ["branch", w.name, hash];
    case "cherry-pick":
      return ["cherry-pick", hash];
    case "revert":
      return ["revert", "--no-edit", hash];
    case "reset":
      return ["reset", `--${w.mode}`, hash];
  }
}

/** Why `name` cannot be a new branch (git's rules, `git check-ref-format`), or undefined when it can. */
export function branchProblem(name: string, existing: readonly string[]): string | undefined {
  const n = name.trim();
  if (!n) return "Name the branch.";
  if (existing.includes(n)) return `${n} exists already: pick another name.`;
  if (/[\s~^:?*[\\]|\.\.|@\{|\/\/|^[-/.]|[/.]$|\.lock$|^@$/.test(n)) return "A branch name has no spaces or ~ ^ : ? * [ \\ .., and does not start with - or end with / or .lock.";
  return undefined;
}

/** How many confirmations a reset takes: one, and a second for a hard reset over uncommitted changes (they are deleted). */
export const resetSteps = (mode: ResetMode, dirty: number) => (mode === "hard" && dirty > 0 ? 2 : 1);

/** What a reset to `short` does to `branch`, `after` commits being after it and `dirty` files changed and not committed. */
export function resetText(mode: ResetMode, branch: string, short: string, after: number, dirty: number): string {
  const n = after === 1 ? "the commit" : `the ${after} commits`;
  const moves = after ? `${branch} moves back to ${short}: ${n} after it leave${after === 1 ? "s" : ""} the branch` : `${branch} stays at ${short}`;
  if (mode === "soft") return `${moves}; ${after ? "their" : "your"} changes stay, staged.`;
  if (mode === "mixed") return `${moves}; ${after ? "their" : "your"} changes stay in your files, unstaged.`;
  const lost = [after ? `the changes of ${n} after it` : "", dirty ? `${dirty} uncommitted file change${dirty === 1 ? "" : "s"}` : ""].filter(Boolean).join(" and ");
  return `${moves}. Lost from your files: ${lost || "nothing"}. Commits stay in git reflog for a while; uncommitted changes do not.`;
}

/** Uncommitted changes to tracked files (a hard reset deletes them; untracked files stay). */
export async function dirtyCount(cwd: string): Promise<number> {
  const r = await exec("git", [QUIET, "status", "--porcelain=v1", "--untracked-files=no"], { cwd });
  return r.ok && r.value.code === 0 ? r.value.stdout.split("\n").filter((l) => l.trim()).length : 0;
}

/** Commits on HEAD after `hash` (what a reset takes off the branch). */
export async function commitsAfter(cwd: string, hash: string): Promise<number> {
  const r = await exec("git", [QUIET, "rev-list", "--count", `${hash}..HEAD`], { cwd });
  return r.ok && r.value.code === 0 ? Number(r.value.stdout.trim()) || 0 : 0;
}

/** git's own message, and what to do about it. */
export function writeFailure(kind: Write["kind"], stderr: string, code: number): { why: string; fix: string } {
  const why = stderr.trim() || `git exited with code ${code}.`;
  if ((kind === "cherry-pick" || kind === "revert") && /conflict|could not (apply|revert)/i.test(why))
    return { why, fix: `Resolve the conflicts in Changes and commit, or run git ${kind} --abort in a terminal.` };
  if (/in progress/i.test(why)) return { why, fix: "Finish or abort what is in progress (git status says what), then try again." };
  if (/would be overwritten|local changes|uncommitted changes/i.test(why)) return { why, fix: "Commit or stash your changes in Changes, then try again." };
  if (/already exists/i.test(why)) return { why, fix: "Pick another name." };
  return { why, fix: "Fix what git says, then try again." };
}

export async function runWrite(cwd: string, w: Write, hash: string): Promise<{ ok: true } | { ok: false; why: string; fix: string }> {
  const r = await exec("git", writeArgs(w, hash), { cwd });
  if (!r.ok) return { ok: false, ...failure(r) };
  if (r.value.code !== 0) return { ok: false, ...writeFailure(w.kind, r.value.stderr, r.value.code) };
  return { ok: true };
}

// ── The commit menu, by mouse or by key (shift+F10, the arrows, enter) ──

export type MenuId = "copy-hash" | "copy-message" | "compare" | "branch" | "checkout" | "cherry-pick" | "revert" | "reset";
export interface MenuItem {
  id: MenuId;
  text: string;
  icon: string;
  disabled?: boolean;
  danger?: boolean;
}

/** A commit's menu, rules as "rule": `pressed` is the selected commit (compare needs another), `busy` a write running. */
export function commitMenu(hash: string, pressed: string | undefined, busy: boolean): (MenuItem | "rule")[] {
  const s = (h: string) => h.slice(0, 7);
  return [
    { id: "copy-hash", text: "Copy hash", icon: "copy" },
    { id: "copy-message", text: "Copy message", icon: "copy" },
    "rule",
    { id: "compare", text: pressed && pressed !== hash ? `Compare with ${s(pressed)}` : "Compare with selected", icon: "diff", disabled: !pressed || pressed === hash },
    "rule",
    { id: "branch", text: "Create branch here…", icon: "branch", disabled: busy },
    { id: "checkout", text: "Checkout (detached HEAD)…", icon: "commit", disabled: busy },
    { id: "cherry-pick", text: "Cherry-pick…", icon: "merge", disabled: busy },
    { id: "revert", text: "Revert…", icon: "discard", disabled: busy },
    "rule",
    { id: "reset", text: "Reset to here…", icon: "history", disabled: busy, danger: true },
  ];
}

/** Where the arrows land from item `at` going `by`: the next enabled item past rules; `at` when there is none (as Changes'). */
export function nextItem(items: (MenuItem | "rule")[], at: number, by: 1 | -1): number {
  for (let i = at + by; i >= 0 && i < items.length; i += by) {
    const it = items[i];
    if (it !== "rule" && !it.disabled) return i;
  }
  return at;
}
