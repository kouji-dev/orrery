// What the Review view knows, apart from drawing: read the agent's diff, split it into files and hunks, keep a
// comment per hunk, and write the comments as one message for the agent.

import { exec, run, type ExecResult, type Result } from "@getorrery/app";

export interface Hunk {
  /** `@@ -12,6 +12,8 @@ fn main`. */
  header: string;
  oldStart: number;
  oldLines: number;
  newStart: number;
  newLines: number;
  /** The hunk's lines after its header, as git prints them (` `, `+`, `-`, `\`). */
  lines: string[];
}

export interface FilePatch {
  path: string;
  /** The path before a rename. */
  from?: string;
  /** The lines before the first hunk: `diff --git`, `index`, `---`, `+++`… */
  head: string[];
  hunks: Hunk[];
  binary: boolean;
}

export interface Comment {
  path: string;
  /** The hunk's header: what the comment is on, and how it is found again after a refresh. */
  header: string;
  /** `lines 12-19`, or `deleted lines 10-12`. */
  where: string;
  text: string;
}

export type Diff = { ok: true; files: FilePatch[]; untracked: string[] } | { ok: false; why: string; fix: string };

/** `--no-ext-diff` and `--no-color` so a person's git config never changes what is parsed. */
export const DIFF_ARGS = ["-c", "core.quotePath=false", "diff", "HEAD", "--no-color", "--no-ext-diff"];
export const UNTRACKED_ARGS = ["ls-files", "--others", "--exclude-standard"];

const HUNK = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/;

/** A path of a `---`/`+++` line: `a/` or `b/` off, git's trailing tab off, a quoted one unquoted. */
function pathOf(s: string): string {
  let p = s.replace(/\t$/, "");
  if (p.startsWith('"')) {
    try {
      p = JSON.parse(p);
    } catch {
      // keep git's spelling
    }
  }
  return p.replace(/^[ab]\//, "");
}

/** A unified diff (`git diff`) into files and hunks. */
export function parsePatch(text: string): FilePatch[] {
  const files: FilePatch[] = [];
  let file: FilePatch | undefined;
  let hunk: Hunk | undefined;
  const lines = text.split("\n");
  if (lines[lines.length - 1] === "") lines.pop();
  for (const line of lines) {
    if (line.startsWith("diff --git ")) {
      const m = / b\/(.*)$/.exec(line);
      file = { path: m ? m[1] : line.slice(11), head: [line], hunks: [], binary: false };
      hunk = undefined;
      files.push(file);
      continue;
    }
    if (!file) continue;
    const h = HUNK.exec(line);
    if (h) {
      hunk = {
        header: line,
        oldStart: Number(h[1]),
        oldLines: h[2] === undefined ? 1 : Number(h[2]),
        newStart: Number(h[3]),
        newLines: h[4] === undefined ? 1 : Number(h[4]),
        lines: [],
      };
      file.hunks.push(hunk);
      continue;
    }
    if (hunk) {
      hunk.lines.push(line);
      continue;
    }
    file.head.push(line);
    if (line.startsWith("+++ ") && line !== "+++ /dev/null") file.path = pathOf(line.slice(4));
    else if (line.startsWith("--- ") && line !== "--- /dev/null") file.from = pathOf(line.slice(4));
    else if (line.startsWith("rename from ")) file.from = line.slice(12);
    else if (line.startsWith("rename to ")) file.path = line.slice(10);
    else if (line.startsWith("Binary files ") || line === "GIT binary patch") file.binary = true;
  }
  // `from` only for a rename: a file edited or deleted has the same path on both sides.
  for (const f of files) if (f.from === f.path) delete f.from;
  return files;
}

/** The hunk alone, as a patch nsh's DiffView draws: its file's header lines, then the hunk. */
export function hunkPatch(file: FilePatch, hunk: Hunk): string {
  return [...file.head, hunk.header, ...hunk.lines].join("\n") + "\n";
}

/** The lines a hunk changes, in the words the agent reads. */
export function where(h: Hunk): string {
  const span = (start: number, n: number) => (n <= 1 ? `line ${start}` : `lines ${start}-${start + n - 1}`);
  return h.newLines === 0 ? `deleted ${span(h.oldStart, h.oldLines)}` : span(h.newStart, h.newLines);
}

/** Every hunk in order, with its file: what n and p move through. */
export function flatten(files: FilePatch[]): { file: FilePatch; hunk: Hunk }[] {
  return files.flatMap((file) => file.hunks.map((hunk) => ({ file, hunk })));
}

/** Set, replace or (with empty text) remove the comment on a hunk. */
export function setComment(comments: Comment[], file: FilePatch, hunk: Hunk, text: string): Comment[] {
  const rest = comments.filter((c) => !(c.path === file.path && c.header === hunk.header));
  const t = text.trim();
  return t ? [...rest, { path: file.path, header: hunk.header, where: where(hunk), text: t }] : rest;
}

export function commentOn(comments: Comment[], file: FilePatch, hunk: Hunk): Comment | undefined {
  return comments.find((c) => c.path === file.path && c.header === hunk.header);
}

/** The comments as one message, grouped by file in the order they were written. */
export function formatReview(comments: Comment[]): string {
  const byFile = new Map<string, Comment[]>();
  for (const c of comments) byFile.set(c.path, [...(byFile.get(c.path) ?? []), c]);
  const out = ["Review of your changes. Please address each comment:"];
  for (const [path, list] of byFile) {
    out.push("", path);
    for (const c of list) out.push(`- ${c.where}: ${c.text.replace(/\s*\n\s*/g, " ")}`);
  }
  return out.join("\n");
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
  if (/ambiguous argument 'HEAD'|unknown revision/i.test(stderr)) {
    return { why: "This repository has no commit yet, so there is nothing to compare with.", fix: "Make a first commit, then press r." };
  }
  return { why: stderr || `git exited with code ${r.value.code}.`, fix: "Fix what git says, then press r." };
}

/** The agent's changes since the last commit, staged and not, and the new files git does not track yet. */
export async function loadDiff(cwd: string): Promise<Diff> {
  const d = await exec("git", DIFF_ARGS, { cwd });
  if (!d.ok || d.value.code !== 0) return { ok: false, ...failure(d) };
  const u = await exec("git", UNTRACKED_ARGS, { cwd });
  const untracked = u.ok && u.value.code === 0 ? u.value.stdout.split("\n").filter(Boolean) : [];
  return { ok: true, files: parsePatch(d.value.stdout), untracked };
}

/**
 * Send the review to the agent: the shell command `agent.send <agent id> <text>` types the text into that
 * agent's terminal, as the person would paste it, and presses Enter.
 */
export async function sendReview(agent: string, comments: Comment[]): Promise<{ ok: true } | { ok: false; why: string; fix: string }> {
  const r = await run("agent.send", [agent, formatReview(comments)]);
  if (r.ok) return { ok: true };
  if ("refused" in r) return { ok: false, ...r.refused };
  return { ok: false, why: `The review was not sent: ${r.error}`, fix: "Your comments are kept; press s to send again." };
}
