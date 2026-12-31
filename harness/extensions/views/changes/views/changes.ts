// What the Changes view knows, apart from drawing: parse git's output, load a folder's changes and branch, stage a
// file, open one (the shell's `open-file`, which the Files extension answers), and each row's props for
// `@getorrery/app/ui`'s Row.

import { exec, focused, listDir, readTextFile, run, writeTextFile, type ExecResult, type Found, type Mark, type Result, type Threads } from "@getorrery/app";
// By namespace: an older app has no `readTextPart`, and naming it would stop Changes from loading there.
import * as app from "@getorrery/app";
import type { CheckState, GitState, Span, Token } from "@getorrery/app/ui";

export type Kind = "modified" | "added" | "deleted" | "renamed" | "copied" | "type" | "untracked" | "conflict";

export interface StatusEntry {
  path: string;
  /** The path before a rename or copy. */
  from?: string;
  kind: Kind;
  /** A conflict's two sides, from git's `XY`: `both-modified` (UU), `deleted-by-us` (DU)… */
  conflict?: ConflictKind;
}

export type ConflictKind = "both-modified" | "added-by-both" | "deleted-by-us" | "deleted-by-them" | "added-by-us" | "added-by-them" | "both-deleted";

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
  /** HEAD is a commit, not a branch: `branch` is its short sha. */
  detached?: boolean;
}

export type Load = { ok: true; changes: Changes } | { ok: false; why: string; fix: string };

/**
 * What the desktop panel draws as a whole: `none` (no agent), `loading` until the folder's first answer (the kit's
 * Loading at the full size, so the header and the commit box do not pop in around a small list), then `ready`.
 */
export const phase = (cwd: string | undefined, state: Load | undefined): "none" | "loading" | "ready" =>
  !cwd ? "none" : state ? "ready" : "loading";

const KINDS: Record<string, Kind> = {
  M: "modified",
  A: "added",
  D: "deleted",
  R: "renamed",
  C: "copied",
  T: "type",
};
const CONFLICTS: Record<string, ConflictKind> = { UU: "both-modified", AA: "added-by-both", DU: "deleted-by-us", UD: "deleted-by-them", AU: "added-by-us", UA: "added-by-them", DD: "both-deleted" };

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
    if (CONFLICTS[xy]) {
      unstaged.push({ path, kind: "conflict", conflict: CONFLICTS[xy] });
      continue;
    }
    let from: string | undefined;
    if ("RC".includes(x) || "RC".includes(y)) from = fields[++i];
    if (x !== " " && KINDS[x]) staged.push(from === undefined ? { path, kind: KINDS[x] } : { path, from, kind: KINDS[x] });
    if (y !== " " && KINDS[y]) unstaged.push("RC".includes(y) ? { path, from, kind: KINDS[y] } : { path, kind: KINDS[y] });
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

/** git's words that have a known way out: the first that matches gives the fix. */
const FIXES: [RegExp, string][] = [
  [/has no upstream branch/i, "Push it with Set upstream: it goes to the remote under the same name and is tracked from then on."],
  [/could not resolve host|unable to access|failed to connect|could not read from remote|connection (timed out|refused)|network is unreachable/i, "You look offline, or the remote is down: check the connection, then try again."],
  [/authentication failed|permission denied \(publickey\)|could not read username/i, "Sign in to the remote (your credential manager or SSH key), then try again."],
  [/\[rejected\]|non-fast-forward|fetch first/i, "The remote has commits you do not have: pull first, then push."],
  [/not possible to fast-forward|divergent branches/i, "Your branch and the remote both have new commits: merge or rebase them in a terminal, then push."],
  [/would be overwritten by (checkout|merge|switch)/i, "Commit or stash your changes to those files first, then try again."],
  [/no configured push destination|does not appear to be a git repository|no such remote/i, "Add a remote first: git remote add origin <url>."],
  [/please tell me who you are|empty ident/i, "Tell git who you are: git config --global user.name \"Your Name\" and user.email you@example.com."],
  [/is not a valid branch name/i, "Use letters, digits, -, _, / and . for a branch name, without spaces."],
  [/already exists/i, "Pick another name, or switch to the one that exists."],
  [/CONFLICT|unmerged/i, "Fix the files marked U, stage them, then commit."],
  [/patch does not apply|corrupt patch/i, "The file changed since it was read: press r, then try again."],
];

/** What to show for a git run that failed, or a call the node did not run. */
export function failure(r: Result<ExecResult>): { why: string; fix: string } {
  if (!r.ok) {
    if ("refused" in r) return r.refused;
    return { why: r.error, fix: "Check that the machine is connected, then press r to try again." };
  }
  const stderr = (r.value.stderr.trim() || r.value.stdout.trim()).split("\n").slice(0, 4).join("\n");
  if (/not a git repository/i.test(stderr)) {
    return { why: "This folder is not a git repository.", fix: "Open an agent in a git repository, or run `git init` here." };
  }
  const fix = FIXES.find(([re]) => re.test(stderr))?.[1];
  return { why: stderr || `git exited with code ${r.value.code}.`, fix: fix ?? "Fix what git says, then press r." };
}

/** git reads that leave `.git/index` as it is: a rewrite would wake the panel's own watch of the folder, without end. */
export const QUIET = "--no-optional-locks";
/** git reads a path as a pattern: `[Id].tsx` is `I.tsx` too. Not on a commit or a merge: their hooks would inherit it. */
export const LITERAL = "--literal-pathspecs";

/** Run the three git reads in the folder and put them together. */
export async function loadChanges(cwd: string): Promise<Load> {
  // `--untracked-files=all`: git names a new folder once (`dir/`) otherwise, and the list showed it as one file.
  const status = await exec("git", [QUIET, "status", "--porcelain=v1", "-z", "--untracked-files=all"], { cwd });
  if (!status.ok || status.value.code !== 0) return { ok: false, ...failure(status) };
  const unstaged = await exec("git", [QUIET, "diff", "--numstat", "-z"], { cwd });
  if (!unstaged.ok || unstaged.value.code !== 0) return { ok: false, ...failure(unstaged) };
  const staged = await exec("git", [QUIET, "diff", "--cached", "--numstat", "-z"], { cwd });
  if (!staged.ok || staged.value.code !== 0) return { ok: false, ...failure(staged) };
  // `symbolic-ref` names an unborn branch too; it exits 1 on a detached HEAD, which shows its short sha.
  let head = await exec("git", [QUIET, "symbolic-ref", "--short", "-q", "HEAD"], { cwd });
  const detached = head.ok && head.value.code === 1;
  if (detached) head = await exec("git", [QUIET, "rev-parse", "--short", "HEAD"], { cwd });
  if (!head.ok || head.value.code !== 0) return { ok: false, ...failure(head) };
  const changes = combine(parseStatus(status.value.stdout), parseNumstat(unstaged.value.stdout), parseNumstat(staged.value.stdout));
  return { ok: true, changes: { ...changes, branch: head.value.stdout.trim(), ...(detached ? { detached } : {}) } };
}

// ── The branch against its remote, and what is half done ──────────────────────────────────────────────────────

export type Pending = "" | "merge" | "rebase" | "cherry-pick";

export interface Sync {
  /** `origin/main`, or "" when the branch tracks nothing. */
  upstream: string;
  ahead: number;
  behind: number;
  /** The upstream was deleted on the remote. */
  gone: boolean;
  /** A merge, rebase or cherry-pick stopped half way: nothing destructive is offered until it ends. */
  pending: Pending;
}

/** `%(upstream:short)\0%(upstream:track,nobracket)`: `origin/main\0ahead 1, behind 2`, `…\0gone`, `\0`. */
export function parseTrack(line: string): Omit<Sync, "pending"> {
  const [upstream = "", track = ""] = line.replace(/\n$/, "").split("\0");
  const n = (word: string) => Number(new RegExp(`${word} (\\d+)`).exec(track)?.[1] ?? 0);
  return { upstream, ahead: n("ahead"), behind: n("behind"), gone: track === "gone" };
}

/** `git rev-parse --revs-only --symbolic` names only the refs that exist: which operation stopped half way. */
export function parsePending(out: string): Pending {
  if (/REBASE_HEAD/.test(out)) return "rebase";
  if (/MERGE_HEAD/.test(out)) return "merge";
  if (/CHERRY_PICK_HEAD/.test(out)) return "cherry-pick";
  return "";
}

/** The upstream and ahead/behind of `branch` (none for a detached HEAD), and any operation half done. */
export async function loadSync(cwd: string, branch: string, detached = false): Promise<Sync> {
  let track = { upstream: "", ahead: 0, behind: 0, gone: false };
  if (!detached && branch) {
    const r = await exec("git", [QUIET, "for-each-ref", "--format=%(upstream:short)%00%(upstream:track,nobracket)", `refs/heads/${branch}`], { cwd });
    if (r.ok && r.value.code === 0) track = parseTrack(r.value.stdout);
  }
  const p = await exec("git", [QUIET, "rev-parse", "--revs-only", "--symbolic", "MERGE_HEAD", "REBASE_HEAD", "CHERRY_PICK_HEAD"], { cwd });
  return { ...track, pending: p.ok && p.value.code === 0 ? parsePending(p.value.stdout) : "" };
}

/** What a half-done operation means for the person: why nothing destructive is offered, and how to end it. */
export function pendingText(p: Pending): { why: string; fix: string } | undefined {
  if (!p) return undefined;
  const verb = p === "cherry-pick" ? "cherry-pick" : p;
  return {
    why: `A ${verb} is in progress: discard, stash and switching are off until it ends.`,
    fix: p === "merge" ? "Fix the files marked U, stage them and commit, or run git merge --abort in a terminal." : `Fix the files marked U, stage them and run git ${verb} --continue, or git ${verb} --abort, in a terminal.`,
  };
}

/** The badge after the branch: `↑2 ↓1`, `no upstream`, `upstream gone`, or "" when in step. */
export function syncText(s: Sync | undefined, detached = false): string {
  if (!s || detached) return "";
  if (!s.upstream) return "no upstream";
  if (s.gone) return "upstream gone";
  return [s.ahead ? `↑${s.ahead}` : "", s.behind ? `↓${s.behind}` : ""].filter(Boolean).join(" ");
}

// ── Actions: each is the person's own press; none runs on its own ────────────────────────────────────────────

export type Done = { ok: true } | { ok: false; why: string; fix: string };

/** Run git at the repository's root; ok on exit 0, else git's words and the fix. */
export async function act(cwd: string, args: string[]): Promise<Done> {
  const r = await exec("git", args, { cwd: await repoRoot(cwd) });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return { ok: true };
}

/** Stage every change git lists (untracked files too): only on the person's Stage all. */
export const stageAll = (cwd: string) => act(cwd, ["add", "--all"]);
/** Unstage everything, the edits kept; `-- .` so it works before the first commit too. */
export const unstageAll = (cwd: string) => act(cwd, ["reset", "-q", "--", "."]);

export type Problem = { why: string; fix: string };
/** `retry`: the trash could not take the file and nothing changed; ask again, to do it for good. */
export type Tried = Done & { retry?: true };
const missing = (r: Result<unknown>) => !r.ok && "code" in r && r.code === "missing";

/**
 * The first folder above `path` that is no real folder: a file, or a link. git would put a folder in its place, and what is
 * beyond a link is another file. `path` is from `cwd`, both the session's.
 */
async function inTheWay(cwd: string, path: string): Promise<string | undefined> {
  const above = path.split("/").slice(0, -1).map((_, i, all) => all.slice(0, all.length - i).join("/")); // the nearest first
  if (!above.length) return undefined;
  let file: string | undefined;
  for (const p of above) {
    const r = await listDir(absolute(cwd, p));
    if (r.ok) break;
    if (!missing(r)) file = p;
  }
  if (file !== undefined) return file;
  // A listing follows links and does not say so; git refuses a path beyond one (128), and only that is asked of it here.
  const beyond = async (name: string) => {
    const r = await exec("git", [QUIET, "check-ignore", "--", `./${name}`], { cwd });
    return !r.ok || r.value.code > 1;
  };
  if (!(await beyond(path))) return undefined;
  for (const p of above.reverse()) if (await beyond(`${p}/x`)) return p;
  return above[0];
}

/**
 * What a delete or a discard must know first, read from the disk and never from the row: why it cannot run, else where
 * the file is, whether one is there, and its names from the session's folder (git runs there, `LITERAL`).
 */
export async function look(cwd: string, c: FileChange, how: { discard?: boolean; head?: boolean } = {}) {
  const no = (why: string, fix: string) => ({ ok: false as const, why, fix });
  if (how.discard && c.kind === "conflict") return no(`${c.path} has a conflict.`, "Fix the conflict and stage the file, or abort the merge in a terminal.");
  // A copy's source is a file of its own: never touched.
  const from = how.discard && c.kind !== "copied" ? c.from : undefined;
  if (from && !how.head) return no(`${c.path} is a rename of ${from} that is only noted (git add -N).`, "Unstage it first, then discard each of the two files.");
  const p = await exec("git", [QUIET, "rev-parse", "--show-prefix"], { cwd });
  if (!p.ok || p.value.code !== 0) return { ok: false as const, ...failure(p) };
  const prefix = p.value.stdout.replace(/\n$/, "");
  const far = [c.path, from].find((x) => x !== undefined && !x.startsWith(prefix));
  if (far) return no(`${far} is outside the session's folder.`, "Open a session at the top of the repository, then try again.");
  const path = c.path.slice(prefix.length);
  const at = absolute(cwd, path);
  const here = await listDir(at);
  if (here.ok) return no(`${c.path} is a folder on disk.`, "Changes deletes and discards files only. For a repository inside the project, open a session in it; to remove the folder, delete it in Files, which sends it to the trash.");
  if ("refused" in here) return { ok: false as const, ...here.refused };
  const old = from?.slice(prefix.length);
  for (const name of old === undefined ? [path] : [path, old]) {
    const way = await inTheWay(cwd, name);
    if (way !== undefined) return no(`${prefix}${way} is in the way of ${prefix}${name}: it is a file or a link, not a folder.`, "Move it away first, then try again.");
  }
  if (old !== undefined && !missing(await listDir(absolute(cwd, old))))
    return no(`${from}, the old name of ${c.path}, is taken.`, "Discard would write over what is there: move that file away first. When only the case of the name changed, rename it back with git mv.");
  // Only git and the disk together say that there is nothing to keep.
  return { ok: true as const, at, path, from: old, there: c.kind !== "deleted" || !missing(here) };
}

const isNew = (c: FileChange) => c.kind === "untracked" || c.kind === "added" || c.kind === "copied";

/**
 * Put a file back as the index has it (the staged part stays); `head`: as the last commit has it, the staged part too, a
 * rename under its old name. The file on disk goes to the trash first; `forGood` skips that, asked after the trash failed.
 */
export async function discard(cwd: string, c: FileChange, { head = false, forGood = false } = {}): Promise<Tried> {
  const l = await look(cwd, c, { discard: true, head });
  if (!l.ok) return l;
  // Before the first commit every file git knows is new, one deleted since it was staged too.
  const unborn = async () => (await exec("git", [QUIET, "rev-parse", "-q", "--verify", "HEAD"], { cwd }).then((r) => r.ok && r.value.code !== 0));
  const fresh = isNew(c) || (head && c.kind === "deleted" && (await unborn()));
  // For good, git writes over a file it knows; a new one it does not know is deleted.
  if (l.there && (!forGood || fresh)) {
    const r = await onFile(forGood ? "fs.remove" : "fs.trash", [l.at]);
    if (!r.ok) return forGood ? r : { ...r, retry: true };
  }
  if (c.kind === "untracked") return { ok: true };
  // A new file only leaves the index: `restore --source=HEAD` fails before the first commit.
  const how = fresh ? ["reset", "-q"] : ["restore", ...(head ? ["--source=HEAD", "--staged"] : []), "--worktree"];
  const r = await exec("git", [LITERAL, ...how, "--", ...(l.from === undefined ? [] : [l.from]), l.path], { cwd });
  if (r.ok && r.value.code === 0) return { ok: true };
  const p = failure(r);
  if (!l.there || (forGood && !fresh)) return { ok: false, ...p };
  const where = forGood ? "deleted" : "in the Recycle Bin or Trash";
  return { ok: false, why: `${c.path} is ${where}, but git could not finish: ${p.why}`, fix: forGood ? p.fix : `Discard it again, or restore it from there. ${p.fix}` };
}

export type Question = { title: string; text: string; yes: string };
/** A host's reason as a sentence: capital first, one full stop. */
export const sentence = (why: string) => `${why.charAt(0).toUpperCase()}${why.slice(1).replace(/[.\s]+$/, "")}.`;

/** Delete's question, in Files' words (`deleteQuestion` there); `failed`: why the trash did not take it. */
export const deleteAsk = (c: FileChange, failed?: Problem): Question =>
  failed
    ? { title: `Delete ${c.path} permanently?`, text: `${sentence(failed.why)} The file is deleted for good instead. This cannot be undone.`, yes: "Delete permanently" }
    : { title: `Move ${c.path} to the trash?`, text: "The file goes to the Recycle Bin or Trash, where it can be restored.", yes: "Move to trash" };

/** The version only the index holds: staged, then the file changed or deleted again. A discard to the last commit loses it. */
export const stagedApart = (c: Changes, path: string): FileChange | undefined =>
  c.unstaged.some((x) => x.path === path && x.kind !== "untracked")
    ? c.staged.find((x) => x.path === path && x.kind !== "deleted" && (x.kind === "added" || !(x.added === 0 && x.deleted === 0)))
    : undefined;

/** The desktop's "Discard changes" question on a file (`discard` with `head`): what goes, and where, said before it goes. */
export function discardAsk(c: FileChange, s: { there: boolean; staged?: FileChange; failed?: Problem }): Question {
  const fresh = isNew(c);
  const back = `${c.path} goes back to its last committed version${c.from && !fresh ? `, under its old name ${c.from}` : ""}.`;
  const lost = s.staged ? " You also staged another version of it: that one is not in the file, and is lost." : "";
  if (s.failed)
    return { title: "Discard the changes permanently?", text: `${sentence(s.failed.why)} ${fresh ? "The file is deleted" : "Its edits are lost"} for good instead.${lost} This cannot be undone.`, yes: "Discard permanently" };
  const text = !s.there
    ? c.kind === "deleted" && s.staged?.kind === "added" ? `${c.path} is new, and already deleted from disk: it leaves the list.` : back
    : fresh ? `${c.path} is new: it goes to the Recycle Bin or Trash, where it can be restored.`
    : `${back} The file as it is now goes to the Recycle Bin or Trash first, where it can be restored.`;
  return { title: "Discard the changes to this file?", text: text + lost, yes: "Discard" };
}

/** Every change thrown away, staged and untracked included: `reset --hard`, then `clean -fd`. Asked first. */
export async function discardAll(cwd: string): Promise<Done> {
  const r = await act(cwd, ["reset", "--hard", "-q"]);
  return r.ok ? act(cwd, ["clean", "-f", "-d", "-q"]) : r;
}

/** Why a commit cannot run yet, with what to do; undefined when it can. An amend may keep the last message. */
export function commitProblem(message: string, staged: number, amend: boolean, pending: Pending = ""): { why: string; fix: string } | undefined {
  if (amend && pending) return { why: `A ${pending} is in progress: amending now would mix it into the last commit.`, fix: "Finish or abort it first." };
  if (!amend && !message.trim()) return { why: "The commit has no message.", fix: "Say what the change does in the message box, then commit." };
  if (!amend && staged === 0 && pending !== "merge") return { why: "Nothing is staged.", fix: "Stage the files to commit with + (or Stage all), then commit." };
  return undefined;
}

/** `git commit -m <message>`; amend: `--amend`, keeping the last message when the box is empty. */
export function commit(cwd: string, message: string, amend = false): Promise<Done> {
  const words = message.trim() ? ["-m", message.trim()] : ["--no-edit"];
  return act(cwd, ["commit", "-q", ...(amend ? ["--amend"] : []), ...words]);
}

/** The remote a new branch goes to: `origin` when there is one, else the first; "" for none. */
export async function remoteOf(cwd: string): Promise<string> {
  const r = await exec("git", [QUIET, "remote"], { cwd: await repoRoot(cwd) });
  const names = r.ok && r.value.code === 0 ? r.value.stdout.split("\n").map((s) => s.trim()).filter(Boolean) : [];
  return names.includes("origin") ? "origin" : (names[0] ?? "");
}

/**
 * Push; never forced. `setUpstream`: a branch that tracks nothing goes to the remote under its name and is tracked
 * (`--set-upstream`). A detached HEAD is refused: there is no branch to push.
 */
export async function push(cwd: string, branch: string, opts: { setUpstream?: boolean; detached?: boolean } = {}): Promise<Done> {
  if (opts.detached) return { ok: false, why: "HEAD is not on a branch.", fix: "Create a branch from the branch menu, then push it." };
  if (!opts.setUpstream) return act(cwd, ["push"]);
  const remote = await remoteOf(cwd);
  if (!remote) return { ok: false, why: "This repository has no remote.", fix: "Add a remote first: git remote add origin <url>." };
  return act(cwd, ["push", "--set-upstream", remote, branch]);
}
/** Pull, fast-forward only: a branch that went its own way is never merged behind the person's back. */
export const pull = (cwd: string) => act(cwd, ["pull", "--ff-only"]);
export const fetch = (cwd: string) => act(cwd, ["fetch"]);

// ── Branches ─────────────────────────────────────────────────────────────────────────────────────────────────

export interface Branch {
  name: string;
  current: boolean;
  /** Only on this remote: switching creates the local branch, tracking it. */
  remote?: string;
  /** A local branch's upstream (`origin/main`), when it tracks one. */
  upstream?: string;
  /** A local branch that has a namesake on this remote. */
  onRemote?: string;
}

/** `%(refname)\0%(HEAD)\0%(upstream:short)` per line: local branches first, then remote ones no local branch has. */
export function parseBranches(out: string): Branch[] {
  const local: Branch[] = [];
  const remote: Branch[] = [];
  for (const line of out.split("\n")) {
    const [ref = "", head = "", up = ""] = line.split("\0");
    if (ref.startsWith("refs/heads/")) local.push({ name: ref.slice(11), current: head === "*", ...(up ? { upstream: up } : {}) });
    else if (ref.startsWith("refs/remotes/") && !ref.endsWith("/HEAD")) {
      const [r, ...rest] = ref.slice(13).split("/");
      remote.push({ name: rest.join("/"), current: false, remote: r });
    }
  }
  for (const b of local) {
    const twin = remote.find((r) => r.name === b.name);
    if (twin) b.onRemote = twin.remote;
  }
  const have = new Set(local.map((b) => b.name));
  const seen = new Set<string>();
  return [...local, ...remote.filter((b) => !have.has(b.name) && !seen.has(b.name) && seen.add(b.name))];
}

export async function loadBranches(cwd: string): Promise<{ ok: true; branches: Branch[] } | { ok: false; why: string; fix: string }> {
  const r = await exec("git", [QUIET, "for-each-ref", "--format=%(refname)%00%(HEAD)%00%(upstream:short)", "refs/heads", "refs/remotes"], { cwd: await repoRoot(cwd) });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return { ok: true, branches: parseBranches(r.value.stdout) };
}

/** Why a new branch's name will not do, before git is asked. */
export function branchProblem(name: string, branches: Branch[]): { why: string; fix: string } | undefined {
  const n = name.trim();
  if (!n) return { why: "The branch has no name.", fix: "Type a name, such as feat/retry-webhooks." };
  if (/\s|\.\.|[~^:?*[\\]|^[-/.]|[/.]$|\.lock$|@\{/.test(n)) return { why: `"${n}" is not a valid branch name.`, fix: "Use letters, digits, -, _, / and . for a branch name, without spaces." };
  if (branches.some((b) => !b.remote && b.name === n)) return { why: `A branch named ${n} exists already.`, fix: "Pick another name, or switch to it from the list." };
  return undefined;
}

/** Switch; git refuses when a change would be lost, and its words say which files. */
export const switchTo = (cwd: string, name: string) => act(cwd, ["switch", name]);
/** A new branch from HEAD, switched to; the changes come along. */
export const createBranch = (cwd: string, name: string) => act(cwd, ["switch", "-c", name.trim()]);
/** `git branch -m`: the name checked by `branchProblem` first. */
export const renameBranch = (cwd: string, from: string, to: string) => act(cwd, ["branch", "-m", from, to.trim()]);

/**
 * `git branch -d`; `force`: `-D`, after the person said yes a second time. The checked-out branch is refused, and
 * a branch with commits no other branch has answers `unmerged` (git's -d refuses it) so the second ask can follow.
 */
export async function deleteBranch(cwd: string, b: Branch, force = false): Promise<Done & { unmerged?: boolean }> {
  if (b.current) return { ok: false, why: `${b.name} is checked out here.`, fix: "Switch to another branch first, then delete it." };
  const r = await act(cwd, ["branch", force ? "-D" : "-d", b.name]);
  if (!r.ok && /not fully merged/i.test(r.why)) return { ok: false, unmerged: true, why: `${b.name} has commits no other branch has.`, fix: "Delete anyway to lose them, or merge it first." };
  return r;
}

/**
 * Upstream, as the old ADE's toggle: one tracked stops being (`--unset-upstream`); one not tracked tracks its
 * namesake on the remote (`--set-upstream-to`), or, with none there, is published (`push --set-upstream`).
 */
export function toggleUpstream(cwd: string, b: Branch): Promise<Done> {
  if (b.upstream) return act(cwd, ["branch", "--unset-upstream", b.name]);
  if (b.onRemote) return act(cwd, ["branch", `--set-upstream-to=${b.onRemote}/${b.name}`, b.name]);
  return push(cwd, b.name, { setUpstream: true });
}
/** The upstream button's words for a branch. */
export const upstreamText = (b: Branch) => (b.upstream ? `Stop tracking ${b.upstream}` : b.onRemote ? `Track ${b.onRemote}/${b.name}` : "Publish");

// ── Stash ────────────────────────────────────────────────────────────────────────────────────────────────────

export interface Stash {
  /** `stash@{0}` */
  ref: string;
  /** `On main: wip` */
  text: string;
}

export function parseStashes(out: string): Stash[] {
  return out
    .split("\n")
    .filter((l) => l.includes("\0"))
    .map((l) => {
      const [ref, text] = l.split("\0");
      return { ref, text };
    });
}

export async function loadStashes(cwd: string): Promise<{ ok: true; stashes: Stash[] } | { ok: false; why: string; fix: string }> {
  const r = await exec("git", [QUIET, "stash", "list", "--format=%gd%x00%s"], { cwd: await repoRoot(cwd) });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return { ok: true, stashes: parseStashes(r.value.stdout) };
}

/** Put every change away, untracked files too; git exits 0 with nothing to save, so that is read from its words. */
export async function stashSave(cwd: string, message: string): Promise<Done> {
  const r = await exec("git", ["stash", "push", "--include-untracked", ...(message.trim() ? ["-m", message.trim()] : [])], { cwd: await repoRoot(cwd) });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  if (/no local changes to save/i.test(r.value.stdout + r.value.stderr)) return { ok: false, why: "There are no changes to stash.", fix: "A stash holds changes not yet committed: change a file first." };
  return { ok: true };
}
/** Bring a stash's changes back; the stash stays until dropped. */
export const stashApply = (cwd: string, ref: string) => act(cwd, ["stash", "apply", ref]);
/** Delete a stash for good. Asked first. */
export const stashDrop = (cwd: string, ref: string) => act(cwd, ["stash", "drop", ref]);

// ── Hunks ────────────────────────────────────────────────────────────────────────────────────────────────────

export interface Patch {
  /** The lines before the first hunk: `diff --git`, `index`, `---`, `+++`. */
  head: string[];
  /** Each hunk's lines, its `@@` line first; a line keeps its `\r`. */
  hunks: string[][];
  binary: boolean;
}

/** One file's `git diff` as its head and hunks. */
export function parseDiff(text: string): Patch {
  const lines = text.split("\n");
  if (lines[lines.length - 1] === "") lines.pop();
  const head: string[] = [];
  const hunks: string[][] = [];
  for (const l of lines) {
    if (l.startsWith("@@")) hunks.push([l]);
    else if (hunks.length) hunks[hunks.length - 1].push(l);
    else head.push(l);
  }
  return { head, hunks, binary: head.some((l) => /^Binary files .* differ/.test(l) || l === "GIT binary patch") };
}

/** A patch of one hunk alone, as `git apply` reads it. */
export const hunkPatch = (p: Patch, i: number) => `${[...p.head, ...p.hunks[i]].join("\n")}\n`;

/** `@@ -12,6 +12,8 @@ fn` → `lines 12–19`: the hunk's place in the new file, for its header. */
export function hunkPlace(header: string): string {
  const m = /^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@/.exec(header);
  if (!m) return header;
  const start = Number(m[1]);
  const n = m[2] === undefined ? 1 : Number(m[2]);
  return n <= 1 ? `line ${start}` : `lines ${start}–${start + n - 1}`;
}

/** The file's change as hunks: staged is the index against HEAD, unstaged the file against the index. */
export async function loadPatch(cwd: string, c: FileChange, staged: boolean): Promise<{ ok: true; patch: Patch } | { ok: false; why: string; fix: string }> {
  if (c.kind === "untracked") return { ok: true, patch: { head: [], hunks: [], binary: false } };
  const paths = c.from && staged ? [c.from, c.path] : [c.path];
  const r = await exec("git", [QUIET, LITERAL, "diff", ...(staged ? ["--cached"] : []), "--no-color", "--no-ext-diff", "-M", "--", ...paths], { cwd: await repoRoot(cwd) });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return { ok: true, patch: parseDiff(r.value.stdout) };
}

export type HunkAction = "stage" | "unstage" | "discard";
const APPLY: Record<HunkAction, string[]> = { stage: ["--cached"], unstage: ["--cached", "-R"], discard: ["-R"] };

/**
 * Stage, unstage or throw away one hunk: the hunk is written to the repository's git folder (`git apply` reads
 * a patch from a file; a view's `exec` has no stdin) and applied there. Discard is asked first.
 */
export async function applyHunk(cwd: string, p: Patch, i: number, how: HunkAction): Promise<Done> {
  const root = await repoRoot(cwd);
  const dir = await exec("git", [QUIET, "rev-parse", "--absolute-git-dir"], { cwd: root });
  if (!dir.ok || dir.value.code !== 0) return { ok: false, ...failure(dir) };
  const file = `${dir.value.stdout.trim()}/orrery-hunk.patch`;
  const w = await writeTextFile(file, hunkPatch(p, i));
  if (!w.ok) return "refused" in w ? { ok: false, ...w.refused } : { ok: false, why: w.error, fix: "Check that the machine is connected, then try again." };
  return act(cwd, ["apply", ...APPLY[how], "--whitespace=nowarn", file]);
}

/** A side over this cannot be read whole: what the node answers a read or a program with, at most. */
export const HUGE = 4 * 1024 * 1024;
/**
 * Changed lines times the file's lines, over which two texts are not compared here: nsh's diff has no time limit and runs
 * on the view's thread. Measured in a debug build: 4,000 single changed lines in 8,000 took 0.16 s, 1,000 in 100,000 took
 * 0.26 s, and 1 MB of short repeated lines (98,000 changed of 276,000) took 61 s: about a second here.
 */
export const HEAVY = 4e8;
/** The same for a patch, whose changes (runs of changed lines) can be counted: those times its lines, about a second again. */
export const HEAVY_PATCH = 1e8;
/** `5.1 MB`. */
export const mb = (bytes: number) => `${(bytes / 1024 / 1024).toFixed(1)} MB`;

/** Past the end of any file under 2 GB: the part `readTextPart` answers from there is empty, and says the file's size. */
const PAST_END = 2 ** 31 - 1;
/** A file's size on disk and when it was written; nothing from an app or a machine too old to say, or for one that cannot be read. */
async function onDisk(root: string, c: FileChange): Promise<{ size: number; modified: number } | undefined> {
  if (c.kind === "deleted" || c.path.endsWith("/")) return { size: 0, modified: 0 }; // an untracked folder (git's `dir/`) is no file
  const r = await (app as { readTextPart?: typeof app.readTextPart }).readTextPart?.(absolute(root, c.path), PAST_END);
  return r?.ok ? r.value : undefined;
}
/** The larger side's size in bytes, from git and the disk; 0 for a side that cannot be read (the read says why). */
export async function changeSize(cwd: string, c: FileChange, staged: boolean): Promise<number> {
  const root = await repoRoot(cwd);
  const blob = async (spec: string) => {
    const r = await exec("git", [QUIET, "cat-file", "-s", spec], { cwd: root });
    return r.ok && r.value.code === 0 ? Number(r.value.stdout.trim()) || 0 : 0;
  };
  const fresh = c.kind === "added" || c.kind === "untracked" || c.kind === "copied";
  const sizes = staged
    ? [fresh ? 0 : await blob(`HEAD:${c.from ?? c.path}`), c.kind === "deleted" ? 0 : await blob(`:${c.path}`)]
    : [c.kind === "untracked" ? 0 : await blob(`:${c.path}`), (await onDisk(root, c))?.size ?? 0];
  return Math.max(...sizes);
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

/**
 * `c` with `paths` moved to the staged list (`toStaged`) or back, drawn at once while git runs: the next read puts
 * right what git did otherwise. An untracked file staged reads as added.
 */
export function moved(c: Changes, paths: string[], toStaged: boolean): Changes {
  const [from, to] = toStaged ? [c.unstaged, c.staged] : [c.staged, c.unstaged];
  const going = from.filter((f) => paths.includes(f.path)).map((f) => (toStaged && f.kind === "untracked" ? { ...f, kind: "added" as const } : f));
  const kept = from.filter((f) => !paths.includes(f.path));
  const landed = [...to.filter((t) => !paths.includes(t.path)), ...going].sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
  return toStaged ? { ...c, unstaged: kept, staged: landed } : { ...c, staged: kept, unstaged: landed };
}

/** `git add -- <paths>` at the repository's root: `--` so a path that starts with `-` is never read as a flag. */
export async function stage(cwd: string, path: string | string[]): Promise<{ ok: true } | { ok: false; why: string; fix: string }> {
  const r = await exec("git", [LITERAL, "add", "--", ...[path].flat()], { cwd: await repoRoot(cwd) });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return { ok: true };
}

/** `git reset -q -- <paths>`: out of the index, the edits kept; it works before the first commit too. */
export async function unstage(cwd: string, path: string | string[]): Promise<{ ok: true } | { ok: false; why: string; fix: string }> {
  const r = await exec("git", [LITERAL, "reset", "-q", "--", ...[path].flat()], { cwd: await repoRoot(cwd) });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  return { ok: true };
}

/**
 * The two sides of a file's change, `\n` line ends; git's `patch` alone and what to say over it, when they are too much to
 * read or to compare; or why it cannot be shown (`big`: too big to draw, to read in Files).
 */
export type Sides = { ok: true; old: string; new: string; patch?: undefined } | { ok: true; patch: string; note: string } | { ok: false; why: string; fix: string; big?: true };

/** A thread and the line (from 0) of the side it hangs under; `at` says whether it moved. */
export interface Spot {
  id: string;
  side: "old" | "new";
  line: number;
  at: Found;
}
/** Where a file's threads stand in its two texts; one that cannot be found is left out. */
export function spotsOf(marks: Mark[], texts: { old: string; new: string }, find: Threads["find"]): Spot[] {
  // A side at a time: `find` keeps one text's lines ready.
  return (["new", "old"] as const).flatMap((side) =>
    marks
      .filter((m) => side === ("side" in m.place && m.place.side === "old" ? "old" : "new"))
      .flatMap((m) => {
        const at = find(m.place, texts[side]);
        return at ? [{ id: m.thread, side, line: at.lines[1] - 1, at }] : [];
      }),
  );
}
/** A file row's one circle: its open threads counted together, in the colour of who began the first; none when all are resolved. */
export function rowMark(marks: Mark[] = []): Mark | undefined {
  const open = marks.filter((m) => m.state === "open");
  const sum = (of: (m: Mark) => number) => open.reduce((n, m) => n + of(m), 0);
  return open.length ? { ...open[0], comments: sum((m) => m.comments), toSend: sum((m) => m.toSend) } : undefined;
}

const lf = (t: string) => t.replace(/\r\n?/g, "\n");
const binary = (t: string) => t.slice(0, 8000).includes("\0");
const BINARY = { ok: false, why: "This is a binary file.", fix: "Open it with another program to see what changed." } as const;

/**
 * The longest line drawn with syntax colours: nsh looks through all of a line's words for each word, on the view's thread.
 * Measured in a debug build: a screen of JSON lines of 2,000 characters was drawn at once, one of 5,000 held the view for
 * more than 8 s, and one line of 1.4 MB for good. Without colours 4 MB on one line holds nothing.
 */
export const LONG_LINE = 2_000;
/** A line of `text` is longer than `LONG_LINE`. */
export const hasLongLine = (text: string) => text.split("\n").some((l) => l.length > LONG_LINE);

/**
 * A file's change as two texts: staged is the last commit against the index, unstaged the index against the file
 * on disk. A side the file is not on (added, deleted, untracked) is empty.
 */
export async function loadSides(cwd: string, c: FileChange, staged: boolean): Promise<Sides> {
  const root = await repoRoot(cwd);
  if ((await changeSize(cwd, c, staged)) > HUGE)
    return { ok: false, why: "This file is over 4 MB: its change is not drawn.", fix: "Open it in Files, or run git diff on it in a terminal." };
  const show = async (spec: string): Promise<string | Sides> => {
    // `--`: a version git does not hold is an error, never read as a pattern.
    const r = await exec("git", [QUIET, "show", spec, "--"], { cwd: root });
    if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
    return r.value.stdout;
  };
  const from = c.from ?? c.path;
  const fresh = c.kind === "added" || c.kind === "untracked" || c.kind === "copied";
  let old: string | Sides = "";
  let now: string | Sides = "";
  if (staged) {
    if (!fresh) old = await show(`HEAD:${from}`);
    if (c.kind !== "deleted") now = await show(`:${c.path}`);
  } else {
    if (c.kind !== "untracked") old = await show(`:${c.path}`);
    // An untracked folder (git's `dir/`) is no file to read: it draws empty, as loadPatch shows it.
    if (c.kind !== "deleted" && !c.path.endsWith("/")) {
      const r = await readTextFile(absolute(root, c.path));
      now = r.ok ? r.value : { ok: false, why: "refused" in r ? r.refused.why : r.error, fix: "refused" in r ? r.refused.fix : "Check that the machine is connected, then press r." };
    }
  }
  if (typeof old !== "string") return old;
  if (typeof now !== "string") return now;
  if (binary(old) || binary(now)) return { ok: false, why: "This is a binary file.", fix: "Open it with another program to see what changed." };
  return { ok: true, old: lf(old), new: lf(now) };
}

/** A file HEAD does not hold: new, untracked, or added by a conflict. */
const isFresh = (c: FileChange) => c.kind === "added" || c.kind === "untracked" || c.kind === "copied" || (c.kind === "conflict" && !!c.conflict?.startsWith("added"));
/** The larger size of a file's two sides, and what the read of them can be told by: the same `key` again, the same texts. */
export interface HeadState {
  size: number;
  /** The file's row, HEAD's blob, the disk's size and time; none when one of them cannot be had. */
  key?: string;
}
/** What `loadHeadSides` would read, without reading it: two short answers. */
export async function headState(cwd: string, c: FileChange): Promise<HeadState> {
  const root = await repoRoot(cwd);
  const r = isFresh(c) ? undefined : await exec("git", [QUIET, LITERAL, "ls-tree", "-l", "HEAD", "--", c.from ?? c.path], { cwd: root });
  const blob = r?.ok ? /^\d+ blob (\S+) +(\d+)\t/.exec(r.value.stdout) : null;
  const disk = await onDisk(root, c);
  return {
    size: Math.max(Number(blob?.[2] ?? 0), disk?.size ?? 0),
    key: disk && (blob || isFresh(c)) ? JSON.stringify([root, c, blob?.[1], disk.size, disk.modified]) : undefined,
  };
}

/**
 * A file's change against the last commit: `HEAD` and the file on disk (staged and unstaged edits together). A file
 * HEAD does not hold (`isFresh`) starts empty; a deleted one ends empty. A side over `HUGE`, or a comparison over
 * `HEAVY`, gives git's own patch instead. `at`: what `headState` just answered.
 */
export async function loadHeadSides(cwd: string, c: FileChange, at?: HeadState): Promise<Sides> {
  const root = await repoRoot(cwd);
  const { size } = at ?? (await headState(cwd, c));
  const fresh = isFresh(c);
  // Its patch would be the whole file again.
  if (size > HUGE && fresh) return { ok: false, big: true, why: `This new file is ${mb(size)}: a file over 4 MB is not drawn here.`, fix: "Read it in Files." };
  if (size > HUGE) return headPatch(root, c, size, `This file is ${mb(size)}: its changed lines and 3 around each are shown, without comments.`);
  let old = "";
  if (!fresh) {
    const r = await exec("git", [QUIET, "show", `HEAD:${c.from ?? c.path}`, "--"], { cwd: root });
    if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
    old = r.value.stdout;
  }
  let now = "";
  // An untracked folder (git's `dir/`) is no file to read: it draws empty.
  if (c.kind !== "deleted" && !c.path.endsWith("/")) {
    const r = await readTextFile(absolute(root, c.path));
    // `headState` had no size: the app, or the Orrery there, is from before `readTextPart`.
    if (!r.ok && "error" in r && /more than a view reads/.test(r.error)) {
      const m = ("readTextPart" in app && focused()?.machine) || "local";
      return { ok: false, why: "This file is over 4 MB: an Orrery this old does not show its change.", fix: `Update Orrery on ${m === "local" ? "this computer" : m}, or run git diff on it in a terminal.` };
    }
    if (!r.ok) return { ok: false, why: "refused" in r ? r.refused.why : r.error, fix: "refused" in r ? r.refused.fix : "Check that the machine is connected, then press r." };
    now = r.value;
  }
  if (binary(old) || binary(now)) return BINARY;
  if (old && now) {
    const lines = Math.max(old.split("\n").length, now.split("\n").length);
    // git counts no lines of a conflict: every one may differ.
    const changed = c.added == null ? 2 * lines : c.added + (c.deleted ?? 0);
    if (changed * lines > HEAVY) return headPatch(root, c, size, "Too many lines changed to compare the whole file: they and 3 around each are shown, without comments.");
  }
  return { ok: true, old: lf(old), new: lf(now) };
}

/** A hunk holds the lines its header counts: of a patch with one that does not, nsh draws nothing and says nothing. */
function holds([head, ...lines]: string[]): boolean {
  const m = /^@@ -\d+(?:,(\d+))? \+\d+(?:,(\d+))? @@/.exec(head);
  const n = (own: string) => lines.filter((l) => l[0] === " " || l[0] === own).length;
  return !!m && lines.every((l) => /^[-+ \\]/.test(l)) && n("-") === Number(m[1] ?? 1) && n("+") === Number(m[2] ?? 1);
}
/** The change against `HEAD` as git draws it, 3 lines around each, with `note` over it; or why it is not drawn. */
async function headPatch(root: string, c: FileChange, size: number, note: string): Promise<Sides> {
  // `--text`: a file git is told not to diff (`-diff` in .gitattributes) is drawn, as it is under the limit.
  const r = await exec("git", [QUIET, LITERAL, "diff", "HEAD", "-U3", "--text", "--no-color", "--no-ext-diff", "-M", "--", ...(c.from ? [c.from, c.path] : [c.path])], { cwd: root });
  if (!r.ok || r.value.code !== 0) return { ok: false, ...failure(r) };
  if (r.value.stdout.includes("\0")) return BINARY;
  const big = (why: string): Sides => ({ ok: false, big: true, why, fix: c.kind === "deleted" ? "Run git diff on it in a terminal." : "Read the file in Files, or run git diff on it in a terminal." });
  if (r.value.truncated) return big(`This file is ${mb(size)} and its changed lines are over 4 MB: they are not drawn.`);
  // Not `lf`: a `\r` alone is inside a line of the patch.
  const patch = r.value.stdout.replace(/\r\n/g, "\n");
  const { hunks } = parseDiff(patch);
  if (!hunks.length) return big(c.from ? `This file is ${mb(size)}, and only its name changed.` : `This file is ${mb(size)}, and git shows no changed line in it.`);
  if (!hunks.every(holds)) return big("git's diff of this file cannot be read, so its change is not drawn.");
  const lines = hunks.flat();
  const changes = lines.filter((l, i) => /^[-+]/.test(l) && !/^[-+]/.test(lines[i - 1])).length;
  if (changes * lines.length > HEAVY_PATCH) return big(`This file has ${grouped(changes)} changes in ${grouped(lines.length)} lines: too many to draw.`);
  return { ok: true, patch, note };
}

/** A git path under the repository's root as an absolute path. */
export const absolute = (cwd: string, path: string) => `${cwd.replace(/[\\/]+$/, "")}/${path}`;

/**
 * Open a file in the tab's Files pane (`open-file <path> <cwd>`, which the Files extension answers: the path from the repository's root, the
 * agent's folder as `cwd`); the words to notify when it cannot. A deleted file opens too: Files shows what was
 * removed.
 */
export async function openFile(cwd: string, c: FileChange): Promise<string | undefined> {
  const r = await run("open-file", [absolute(await repoRoot(cwd), c.path), cwd]);
  if (r.ok) return undefined;
  return "refused" in r ? `${r.refused.why} ${r.refused.fix}` : r.error;
}

/** A host file command (`open`, `reveal`, `fs.remove`, `fs.trash`, `fs.rename`) on a changed file, as a `Done`. */
async function onFile(name: string, args: string[]): Promise<Done> {
  const r = await run(name, args);
  if (r.ok) return { ok: true };
  if ("refused" in r) return { ok: false, ...r.refused };
  return /is not a command/.test(r.error) ? { ok: false, why: "This Orrery cannot do that yet.", fix: "Update Orrery." } : { ok: false, why: r.error, fix: "" };
}
/** The file opened with the app this computer gives its kind. */
export const openOutside = async (cwd: string, c: FileChange) => onFile("open", [absolute(await repoRoot(cwd), c.path)]);
/** The file shown in this computer's file manager. */
export const revealFile = async (cwd: string, c: FileChange) => onFile("reveal", [absolute(await repoRoot(cwd), c.path)]);
/** The file to the trash, or for good (`forGood`, asked after the trash failed). Git then lists it as deleted, or no longer. */
export async function deleteFile(cwd: string, c: FileChange, forGood = false): Promise<Tried> {
  const l = await look(cwd, c);
  if (!l.ok) return l;
  const r = await onFile(forGood ? "fs.remove" : "fs.trash", [l.at]);
  return r.ok || forGood ? r : { ...r, retry: true };
}
/** Why `name` cannot be a file's new name, or nothing. */
export const badFileName = (name: string) => (!name.trim() ? "Type a name." : /[\\/]/.test(name) ? "A name holds no / or \\: this renames in place." : undefined);
/** The file renamed in its folder. */
export async function renameFile(cwd: string, c: FileChange, name: string): Promise<Done> {
  const from = absolute(await repoRoot(cwd), c.path);
  return onFile("fs.rename", [from, from.replace(/[^\\/]+$/, name.trim())]);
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

// ── The desktop dialog's list: git colours, checkboxes, Tree or Flat ─────────────────────────────────────────────

/** Each kind as the kit's tree row colours it: a copy reads as added, a type change as modified. */
export const GIT: Record<Kind, GitState> = {
  modified: "modified",
  type: "modified",
  added: "added",
  copied: "added",
  untracked: "untracked",
  deleted: "deleted",
  renamed: "renamed",
  conflict: "conflicted",
};

/** `[extensions.changes] list`: how the list draws, Tree unless the setting says flat. */
export type ListForm = "tree" | "flat";
export const listOf = (settings: Readonly<Record<string, unknown>>): ListForm => (settings.list === "flat" ? "flat" : "tree");

/**
 * Where a menu's arrows land from item `at` going `by`: the next item that is enabled (`false`), past rules (`null`)
 * and disabled items (`true`); `at` when there is none that way.
 */
export function nextItem(disabled: (boolean | null)[], at: number, by: 1 | -1): number {
  for (let i = at + by; i >= 0 && i < disabled.length; i += by) if (disabled[i] === false) return i;
  return at;
}

/** `[extensions.changes] diff`: the diff Unified unless the setting says split (Side by side). Review keeps the same key. */
export type DiffLayout = "unified" | "split";
export const layoutOf = (settings: Readonly<Record<string, unknown>>): DiffLayout => (settings.diff === "split" ? "split" : "unified");

/**
 * The diff's add and delete colours from the theme (the board's --code-add/del): the inks for the signs, 22% of them
 * under a row, 40% under a changed word. Read as the diff draws: the light theme swaps the palette.
 */
export const diffTints = (p: { ok: string; er: string }) => ({
  add: p.ok,
  del: p.er,
  addBg: `${p.ok}38`,
  delBg: `${p.er}38`,
  addWord: `${p.ok}66`,
  delWord: `${p.er}66`,
});

/** The rows a group shows: the tree (`rows`), or flat, each file its name with its folder (or where it came from) after. */
export function deskRows(files: FileChange[], form: ListForm, folded: ReadonlySet<string>): (Row & { hint?: string })[] {
  if (form === "tree") return rows(files, true, folded);
  return files.map((change) => {
    const path = change.path.replace(/\/$/, "");
    const at = path.lastIndexOf("/");
    const dir = at < 0 ? "" : path.slice(0, at);
    return { dir: false, change, name: path.slice(at + 1) + (change.path.endsWith("/") ? "/" : ""), depth: 0, hint: change.from ? `from ${change.from}` : dir || undefined };
  });
}

const STRENGTH: Record<Kind, number> = { conflict: 5, deleted: 4, added: 3, untracked: 3, copied: 3, modified: 2, type: 2, renamed: 1 };
const sumCount = (a: number | null | undefined, b: number | null | undefined) => (a === undefined ? b : b === undefined ? a : a === null || b === null ? null : a + b);

/**
 * Every changed file once: the staged and unstaged lists joined by path, counts summed (a binary side makes it
 * binary), the strongest kind kept (conflict, deleted, added or untracked, modified, renamed), sorted by path.
 */
export function mergedChanges(staged: FileChange[], unstaged: FileChange[]): FileChange[] {
  const by = new Map<string, FileChange>();
  for (const c of [...staged, ...unstaged]) {
    const was = by.get(c.path);
    if (!was) {
      by.set(c.path, c);
      continue;
    }
    const top = STRENGTH[c.kind] > STRENGTH[was.kind] ? c : was;
    const out: FileChange = { ...top, added: sumCount(was.added, c.added), deleted: sumCount(was.deleted, c.deleted) };
    const from = was.from ?? c.from;
    if (from !== undefined) out.from = from;
    const conflict = was.conflict ?? c.conflict;
    if (conflict !== undefined) out.conflict = conflict;
    by.set(c.path, out);
  }
  return [...by.values()].sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
}

/** The files a folder row holds (`src/`): every file whose path starts with it. */
export const under = (files: FileChange[], key: string) => files.filter((c) => c.path.startsWith(key));

/** Lines added and removed over `files` (a binary file counts none). */
export const sums = (files: FileChange[]) => files.reduce((t, c) => ({ add: t.add + (c.added ?? 0), del: t.del + (c.deleted ?? 0) }), { add: 0, del: 0 });

/** A file's box: a staged one is on; an unstaged one is `some` when part of it is staged too (in both groups), else off. */
export const fileBox = (staged: boolean, c: FileChange, stagedPaths: ReadonlySet<string>): CheckState => (staged ? "on" : stagedPaths.has(c.path) ? "some" : "off");

/** A folder's or a group's box from its files' boxes: on when all are, off when none is, else some. */
export function boxOf(boxes: CheckState[]): CheckState {
  if (boxes.length && boxes.every((b) => b === "on")) return "on";
  return boxes.every((b) => b === "off") ? "off" : "some";
}

/** Over this many lines changed, a file's diff is folded until the person asks for it (it stays readable). */
export const LARGE = 2000;
export const tooLarge = (c: FileChange) => (c.added ?? 0) + (c.deleted ?? 0) > LARGE;
/** `8197` as `8,197`. */
export const grouped = (n: number) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ",");

/** The key lines under the list, the diff and the branch and stash lists. */
export const HINTS = ["s stage/unstage · S all · U unstage all · x discard · X all", "c commit · a amend · C commit+push · p push · P pull · f fetch", "b branches · z stashes · d diff · t tree · enter open · r refresh"];
export const DIFF_HINTS = ["[ ] hunk · h stage/unstage hunk · x discard hunk", "esc back · r refresh"];
export const BRANCH_HINTS = ["enter switch · n new branch · esc back"];
export const STASH_HINTS = ["z stash all · enter apply · D drop · esc back"];

/** The desktop dialog's file list: the least it is dragged to (its header stays whole), and what the diff keeps beside it. */
export const LIST_MIN = 240;
export const DIFF_MIN = 320;
/** The list's width in `room` points: the width picked, fitted; none picked (or not one, as a damaged file may hold): 360, at most 40 % of the dialog. */
export function listWidth(picked: unknown, room: number): number {
  const all = room || Infinity; // 0: not laid out yet
  if (typeof picked !== "number" || !Number.isFinite(picked) || picked < LIST_MIN) return Math.min(360, all * 0.4);
  return Math.max(LIST_MIN, Math.min(picked, all - DIFF_MIN));
}
