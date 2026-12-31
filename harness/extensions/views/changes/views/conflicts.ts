// Conflicts in the Changes dialog: which operation stopped (merge, rebase, cherry-pick), read from the git folder;
// a conflicted file's markers as hunks and Ours / Theirs / Both written into it; the git that ends the operation;
// merging or rebasing onto the default branch; and the prompt that asks the session's agent to resolve them.

import { exec, readTextFile, run, writeTextFile } from "@getorrery/app";
import { absolute, act, failure, LITERAL, QUIET, repoRoot, type ConflictKind, type Done, type FileChange } from "./changes";

export type OpKind = "merge" | "rebase" | "cherry-pick";

export interface Operation {
  kind: OpKind;
  /** The branch being changed (a rebase's from `head-name`, not the detached HEAD it runs on). */
  into: string;
  /** What comes in: the merged branch, the picked commit; "" for a rebase. */
  from: string;
  /** A rebase's step and its count, when the git folder could be read. */
  step?: number;
  total?: number;
}

/** What the person reads above the conflicted files: `Merging main into feat/x`, `Rebasing feat/x · 2 of 5`. */
export function operationText(op: Operation): string {
  if (op.kind === "merge") return `Merging ${op.from} into ${op.into}`;
  if (op.kind === "rebase") return `Rebasing ${op.into}${op.step && op.total ? ` · ${op.step} of ${op.total}` : ""}`;
  return `Cherry-picking ${op.from} onto ${op.into}`;
}

/** The merged branch from `MERGE_MSG`'s first line (`Merge branch 'main' into x`), else MERGE_HEAD's short sha. */
export function mergeFrom(msg: string, head: string): string {
  const m = /^Merge (?:remote-tracking )?branch(?:es)? '([^']+)'/.exec(msg) ?? /^Merge commit '([^']+)'/.exec(msg);
  return m?.[1] ?? head.trim().slice(0, 7);
}

/**
 * The operation stopped half way, from the git folder's own files: `rebase-merge/` or `rebase-apply/` (head-name,
 * msgnum/end or next/last), `MERGE_HEAD` (+ `MERGE_MSG`), `CHERRY_PICK_HEAD`. undefined when none. A git folder
 * outside the workspace (a worktree's) may be refused: the caller falls back to what `rev-parse` told it.
 */
export async function loadOperation(cwd: string, branch: string): Promise<Operation | undefined> {
  const root = await repoRoot(cwd);
  const d = await exec("git", [QUIET, "rev-parse", "--absolute-git-dir"], { cwd: root });
  const dir = (d.ok && d.value.code === 0 && d.value.stdout.trim()) || `${root}/.git`;
  const read = async (name: string) => {
    const r = await readTextFile(`${dir}/${name}`);
    return r.ok ? r.value.trim() : "";
  };
  for (const [folder, at, of] of [["rebase-merge", "msgnum", "end"], ["rebase-apply", "next", "last"]]) {
    const head = await read(`${folder}/head-name`);
    if (!head) continue;
    const step = Number(await read(`${folder}/${at}`)) || undefined;
    const total = Number(await read(`${folder}/${of}`)) || undefined;
    return { kind: "rebase", into: head.replace(/^refs\/heads\//, ""), from: "", ...(step && total ? { step, total } : {}) };
  }
  const merge = await read("MERGE_HEAD");
  if (merge) return { kind: "merge", into: branch, from: mergeFrom(await read("MERGE_MSG"), merge) };
  const pick = await read("CHERRY_PICK_HEAD");
  if (pick) return { kind: "cherry-pick", into: branch, from: pick.slice(0, 7) };
  return undefined;
}

// ── The markers ──────────────────────────────────────────────────────────────────────────────────────────────────

export interface Hunk {
  /** The lines between the markers, each with its own line end (`\r\n` kept). */
  ours: string;
  /** diff3's common base (`|||||||`), when the file has it. */
  base?: string;
  theirs: string;
  oursLabel: string;
  theirsLabel: string;
  /** The `<<<<<<<` line, counted from 1. */
  line: number;
  /** The hunk as it stands in the file, markers and all. */
  raw: string;
}
export type Piece = string | Hunk;
export type Parsed = { ok: true; pieces: Piece[]; hunks: Hunk[] } | { ok: false; why: string; fix: string };

const strip = (l: string) => l.replace(/\r?\n$/, "");
/** The label after a 7-character marker (`<<<<<<< HEAD` → `HEAD`), or undefined when the line is not one. */
function marker(l: string, c: string): string | undefined {
  const s = strip(l);
  return s.startsWith(c.repeat(7)) && (s.length === 7 || s[7] === " ") ? s.slice(8) : undefined;
}
const BY_HAND = "Open it in a tab and resolve it by hand, or take ours or theirs for the whole file.";

/** A file's text as plain pieces and conflict hunks; markers nested or out of order are refused, never guessed. */
export function parseConflicts(text: string): Parsed {
  const pieces: Piece[] = [];
  const hunks: Hunk[] = [];
  const lines = text.match(/[^\n]*\n|[^\n]+$/g) ?? [];
  let h: Hunk | undefined;
  let part: "ours" | "base" | "theirs" = "ours";
  const odd = (n: number) => ({ ok: false as const, why: `The conflict markers at line ${n} are nested or out of order: this view cannot split them.`, fix: BY_HAND });
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i];
    const start = marker(l, "<");
    if (!h) {
      if (start !== undefined) {
        h = { ours: "", theirs: "", oursLabel: start, theirsLabel: "", line: i + 1, raw: l };
        part = "ours";
      } else if (typeof pieces[pieces.length - 1] === "string") pieces[pieces.length - 1] += l;
      else pieces.push(l);
      continue;
    }
    h.raw += l;
    if (start !== undefined) return odd(i + 1);
    const end = marker(l, ">");
    if (part === "theirs") {
      if (end !== undefined) {
        h.theirsLabel = end;
        pieces.push(h);
        hunks.push(h);
        h = undefined;
      } else if (marker(l, "|") !== undefined) return odd(i + 1);
      else h.theirs += l;
      continue;
    }
    if (end !== undefined) return odd(i + 1);
    if (strip(l) === "=======") part = "theirs";
    else if (part === "ours" && marker(l, "|") !== undefined) {
      part = "base";
      h.base = "";
    } else if (part === "base") h.base += l;
    else h.ours += l;
  }
  if (h) return { ok: false, why: `The conflict at line ${h.line} has no end marker (>>>>>>>).`, fix: BY_HAND };
  return { ok: true, pieces, hunks };
}

export type Take = "ours" | "theirs" | "both";

/** The file's text with hunk `i` replaced by the side taken (both: ours, then theirs); the other hunks as they are. */
export function takeHunk(p: { pieces: Piece[] }, i: number, how: Take): string {
  let k = -1;
  return p.pieces
    .map((x) => {
      if (typeof x === "string") return x;
      if (++k !== i) return x.raw;
      return how === "ours" ? x.ours : how === "theirs" ? x.theirs : x.ours + x.theirs;
    })
    .join("");
}

/** How many conflicts a text still holds: its `<<<<<<<` lines. */
export const markersLeft = (text: string) => (text.match(/^<{7}(?: [^\n]*)?\r?$/gm) ?? []).length;

/** Each kind as the person reads it beside the file. */
export const KIND_TEXT: Record<ConflictKind, string> = {
  "both-modified": "both modified",
  "added-by-both": "added by both",
  "deleted-by-us": "deleted by us",
  "deleted-by-them": "deleted by them",
  "added-by-us": "added by us",
  "added-by-them": "added by them",
  "both-deleted": "deleted by both",
};
/** The side has no file: taking it deletes the file. */
const OURS_GONE = new Set<ConflictKind>(["deleted-by-us", "added-by-them", "both-deleted"]);
const THEIRS_GONE = new Set<ConflictKind>(["deleted-by-them", "added-by-us", "both-deleted"]);
/** A kind with markers to pick between: the others are a whole file against none. */
export const hasHunks = (k: ConflictKind | undefined) => k === undefined || k === "both-modified" || k === "added-by-both";

/** Read a conflicted file at the repository's root. */
export async function readConflict(cwd: string, path: string): Promise<{ ok: true; text: string; binary: boolean } | { ok: false; why: string; fix: string }> {
  const r = await readTextFile(absolute(await repoRoot(cwd), path));
  if (!r.ok) return "refused" in r ? { ok: false, ...r.refused } : { ok: false, why: r.error, fix: "Check that the machine is connected, then press r." };
  return { ok: true, text: r.value, binary: r.value.slice(0, 8000).includes("\0") || "lossy" in r };
}

/** Write the file's new text (a hunk taken); it stays unmerged until Mark resolved. */
export async function writeConflict(cwd: string, path: string, text: string): Promise<Done> {
  const w = await writeTextFile(absolute(await repoRoot(cwd), path), text);
  if (w.ok) return { ok: true };
  return "refused" in w ? { ok: false, ...w.refused } : { ok: false, why: w.error, fix: "Check that the machine is connected, then try again." };
}

/** The whole file from one side (`git checkout --ours/--theirs`); a side that deleted it removes it (`git rm`). */
export function takeSide(cwd: string, c: FileChange, side: "ours" | "theirs"): Promise<Done> {
  const gone = c.conflict && (side === "ours" ? OURS_GONE : THEIRS_GONE).has(c.conflict);
  return act(cwd, [LITERAL, ...(gone ? ["rm", "-q"] : ["checkout", `--${side}`]), "--", c.path]);
}

/** `git add` once no marker is left (a binary or a deleted file is not read); `-A` so a deletion is staged too. */
export async function markResolved(cwd: string, c: FileChange): Promise<Done> {
  if (hasHunks(c.conflict)) {
    const r = await readConflict(cwd, c.path);
    if (r.ok && !r.binary) {
      const n = markersLeft(r.text);
      if (n) return { ok: false, why: `${c.path} still has ${n} conflict${n === 1 ? "" : "s"}.`, fix: "Pick Ours, Theirs or Both on each, or edit the file in a tab, then mark it resolved." };
    }
  }
  return act(cwd, [LITERAL, "add", "-A", "--", c.path]);
}

/** Why Continue cannot run yet; undefined when it can. */
export function continueProblem(unmerged: number): { why: string; fix: string } | undefined {
  if (!unmerged) return undefined;
  return { why: `${unmerged} file${unmerged === 1 ? " is" : "s are"} still in conflict.`, fix: "Resolve each and mark it resolved, then continue." };
}

/** A run that stopped on new conflicts is not a failure: they show in Conflicts. */
export type Landed = Done & { conflicted?: boolean };
async function landing(cwd: string, args: string[]): Promise<Landed> {
  const r = await exec("git", args, { cwd: await repoRoot(cwd) });
  if (r.ok && r.value.code === 0) return { ok: true };
  if (r.ok && /CONFLICT|could not apply|Resolve all conflicts/i.test(r.value.stdout + r.value.stderr)) return { ok: true, conflicted: true };
  return { ok: false, ...failure(r) };
}

/**
 * End the operation: a merge commits (with the message typed, or git's own `MERGE_MSG` when empty); a rebase or a
 * cherry-pick goes on, and may stop again on the next commit's conflicts. git's editor is never opened.
 */
export function continueOp(cwd: string, kind: OpKind, message = ""): Promise<Landed> {
  if (kind === "merge" && message.trim()) return landing(cwd, ["commit", "-q", "-m", message.trim()]);
  return landing(cwd, ["-c", "core.editor=true", kind, "--continue"]);
}
/** Put everything back as it was before the operation. Asked first. */
export const abortOp = (cwd: string, kind: OpKind) => act(cwd, [kind, "--abort"]);

// ── Update from the default branch ───────────────────────────────────────────────────────────────────────────────

export interface Base {
  /** `main` */
  name: string;
  /** What is merged or rebased onto: `origin/main`, or `main` with no remote. */
  ref: string;
  /** `origin`, or "" for a local branch. */
  remote: string;
}

/** The default branch: origin's HEAD, else the first of origin/main, origin/master, main, master that exists. */
export async function defaultBase(cwd: string): Promise<Base | undefined> {
  const root = await repoRoot(cwd);
  const head = await exec("git", [QUIET, "symbolic-ref", "--short", "refs/remotes/origin/HEAD"], { cwd: root });
  let ref = head.ok && head.value.code === 0 ? head.value.stdout.trim() : "";
  if (!ref) {
    const r = await exec("git", [QUIET, "for-each-ref", "--format=%(refname:short)", "refs/remotes/origin/main", "refs/remotes/origin/master", "refs/heads/main", "refs/heads/master"], { cwd: root });
    ref = r.ok && r.value.code === 0 ? (r.value.stdout.split("\n").map((s) => s.trim()).find(Boolean) ?? "") : "";
  }
  if (!ref) return undefined;
  const at = ref.startsWith("origin/") ? 7 : 0;
  return { name: ref.slice(at), ref, remote: at ? "origin" : "" };
}

/** Why the branch cannot be updated from `base` now; undefined when it can. */
export function updateProblem(how: "merge" | "rebase", base: Base, at: { branch: string; detached?: boolean; dirty: boolean; pending: string }): { why: string; fix: string } | undefined {
  if (at.pending) return { why: `A ${at.pending} is in progress.`, fix: "Continue or abort it under Conflicts first." };
  if (at.detached) return { why: "HEAD is not on a branch.", fix: "Create or switch to a branch from the branch chip, then try again." };
  if (at.branch === base.name) return { why: `This is ${base.name} itself.`, fix: `Switch to the branch to update, or pull to bring ${base.name} up to date.` };
  // As the old ADE: a merge runs on a dirty tree (git refuses only what it would overwrite); a rebase needs it clean.
  if (how === "rebase" && at.dirty) return { why: "A rebase needs a clean working tree.", fix: "Commit or stash your changes (⋯ · Stashes), then rebase." };
  return undefined;
}

/**
 * Fetch the default branch, then merge it in or rebase onto it, with diff3 markers so a conflict shows its base;
 * never autostashed. Stopping on conflicts answers `conflicted`: they show under Conflicts.
 */
export async function updateFrom(cwd: string, how: "merge" | "rebase", base: Base): Promise<Landed> {
  if (base.remote) {
    const f = await act(cwd, ["fetch", "-q", base.remote, base.name]);
    if (!f.ok) return f;
  }
  const args = how === "merge" ? ["merge", "--no-edit", "--no-autostash", base.ref] : ["rebase", "--no-autostash", base.ref];
  return landing(cwd, ["-c", "merge.conflictStyle=diff3", ...args]);
}

// ── Ask the agent ────────────────────────────────────────────────────────────────────────────────────────────────

/** What the session's agent is asked: the operation, the files, and how to end it; never to abort or push. */
export function resolvePrompt(op: Operation | undefined, files: string[]): string {
  const what = !op ? "A merge" : op.kind === "merge" ? `Merging ${op.from} into ${op.into}` : op.kind === "rebase" ? `Rebasing ${op.into}` : `Cherry-picking ${op.from} onto ${op.into}`;
  const next = op?.kind === "rebase" ? "git rebase --continue (again each time it stops, until the rebase ends)" : `git ${op?.kind ?? "merge"} --continue`;
  const n = files.length;
  return `${what} stopped on conflicts in ${n} file${n === 1 ? "" : "s"}: ${files.join(", ")}. Resolve each conflict so both sides' changes are kept where they can be, remove every conflict marker, stage each file with git add, then run ${next}. Do not abort and do not push.`;
}

/** Type the prompt into the agent's terminal (`agent.send`: the app asks the person first). */
export async function askAgent(agent: string, text: string): Promise<Done> {
  const r = await run("agent.send", [agent, text]);
  if (r.ok) return { ok: true };
  if ("refused" in r) return { ok: false, ...r.refused };
  return { ok: false, why: `The prompt was not sent: ${r.error}`, fix: "Try again, or resolve the files here." };
}
