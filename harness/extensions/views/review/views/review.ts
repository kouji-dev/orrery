// What the Review view knows, apart from drawing: read the agent's diff, split it into files and hunks, keep a
// comment per hunk, and write the comments as one message for the agent.

import { exec, run, setShared, shared, type ExecResult, type Result, command } from "@getorrery/app";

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
  /** The line's text, for a comment on a line: shown beside the comment. */
  quote?: string;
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

/** A quoted line longer than this is cut: the agent has the file, the quote only finds the line. */
export const QUOTE_MAX = 200;
const cut = (s: string) => (s.length > QUOTE_MAX ? `${s.slice(0, QUOTE_MAX - 1)}…` : s);

/**
 * The comments as one message, grouped by file in the order they were written: per comment its line, the note, and
 * the quoted line under it (`> …`); `stale` marks a comment whose line moved or changed since. `note` (a word on the
 * whole) last.
 */
export function formatReview(comments: Comment[], note = "", stale: (c: Comment) => boolean = () => false): string {
  const byFile = new Map<string, Comment[]>();
  for (const c of comments) byFile.set(c.path, [...(byFile.get(c.path) ?? []), c]);
  const out = ["Review of your changes. Please address each comment:"];
  for (const [path, list] of byFile) {
    out.push("", path);
    for (const c of list) {
      out.push(`- ${c.where}${stale(c) ? " (the line moved or changed since)" : ""}: ${c.text.replace(/\s*\n\s*/g, " ")}`);
      if (c.quote) out.push(`  > ${cut(c.quote)}`);
    }
  }
  if (note.trim()) out.push("", note.trim());
  return out.join("\n");
}

// ── Comments on a line (the desktop's review) ───────────────────────────────

/** A side of a diff, as nsh's DiffView names it. */
export type Side = "old" | "new";

/** The comment's key on a line: never a hunk's header, which starts with `@@`. */
export const lineKey = (side: Side, line: number) => `L:${side}:${line}`;

/** Where a line comment is: `{ side, line }` (line from 0), or nothing for a hunk's comment. */
export function lineOfComment(c: Comment): { side: Side; line: number } | undefined {
  const m = /^L:(old|new):(\d+)$/.exec(c.header);
  return m ? { side: m[1] as Side, line: Number(m[2]) } : undefined;
}

/** Line `line` (from 0) of `side` as the file's hunks show it, without its mark; nothing outside them. */
export function lineText(file: FilePatch, side: Side, line: number): string | undefined {
  for (const h of file.hunks) {
    let o = h.oldStart - 1;
    let n = h.newStart - 1;
    for (const l of h.lines) {
      const k = l[0];
      if (k === "\\") continue;
      if ((k === " " || k === "-") && side === "old" && o === line) return l.slice(1);
      if ((k === " " || k === "+") && side === "new" && n === line) return l.slice(1);
      if (k !== "+") o++;
      if (k !== "-") n++;
    }
  }
  return undefined;
}

/** Set, replace or (with empty text) remove the comment on a line of `file`; the line's text is kept to quote. */
export function setLineComment(comments: Comment[], file: FilePatch, side: Side, line: number, text: string): Comment[] {
  const header = lineKey(side, line);
  const rest = comments.filter((c) => !(c.path === file.path && c.header === header));
  const t = text.trim();
  if (!t) return rest;
  const quote = lineText(file, side, line)?.trim();
  const where = `${side === "old" ? "deleted line" : "line"} ${line + 1}`;
  return [...rest, { path: file.path, header, where, text: t, ...(quote ? { quote } : {}) }];
}

/** A line comment whose quoted text is no longer at its line in `files` (the agent's diff now). */
export function moved(c: Comment, files: FilePatch[]): boolean {
  const at = lineOfComment(c);
  if (!at || !c.quote) return false;
  const f = files.find((x) => x.path === c.path);
  return !f || lineText(f, at.side, at.line)?.trim() !== c.quote;
}

/** A file's patch alone: its header lines and every hunk, what a DiffView draws for one file. */
export function filePatch(file: FilePatch): string {
  return [...file.head, ...file.hunks.flatMap((h) => [h.header, ...h.lines])].join("\n") + "\n";
}

/** Lines added and deleted in a file. */
export function counts(file: FilePatch): { added: number; deleted: number } {
  let added = 0;
  let deleted = 0;
  for (const h of file.hunks) for (const l of h.lines) l[0] === "+" ? added++ : l[0] === "-" && deleted++;
  return { added, deleted };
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
export async function sendReview(
  agent: string,
  comments: Comment[],
  note = "",
  stale?: (c: Comment) => boolean,
): Promise<{ ok: true } | { ok: false; why: string; fix: string }> {
  const r = await run("agent.send", [agent, formatReview(comments, note, stale)]);
  if (r.ok) return { ok: true };
  if ("refused" in r) return { ok: false, ...r.refused };
  return { ok: false, why: `The review was not sent: ${r.error}`, fix: "Your comments are kept; send again." };
}

// ── The feedback queue: comments kept per agent until sent ──────────────────

/** Shared keys: the queue, and how many comments wait in it (for a feedback button outside the view). */
export const QUEUE = "queue";
export const QUEUED = "queued";
/** Comments in one message at most; the rest stay queued for the next. */
export const PER_MESSAGE = 50;

/** One agent's part of the queue, keyed by its terminal id; its name and folder say who it was once it is gone. */
export interface Queued {
  agent: string;
  name: string;
  cwd: string;
  machine: string;
  comments: Comment[];
  note: string;
  /** What OK would send this agent now (its first `PER_MESSAGE` comments and the note): another surface that shows
   *  the queue (the card in Orrery's own tab) sends these words, never its own. */
  message?: string;
}
export type Queue = Record<string, Queued>;
export type Problem = { why: string; fix: string };

export const queuedCount = (q: Queue) => Object.values(q).reduce((n, a) => n + a.comments.length, 0);

/** An agent's comments and note set (its place in the queue kept); one with no comment leaves the queue. */
export function putAgent(q: Queue, a: { id: string; name: string; cwd: string; machine: string }, comments: Comment[], note: string): Queue {
  const next = { ...q };
  if (!comments.length) delete next[a.id];
  else next[a.id] = { agent: a.id, name: a.name, cwd: a.cwd, machine: a.machine, comments, note, message: formatReview(comments.slice(0, PER_MESSAGE), note) };
  return next;
}

/** Take out the comments that were sent, and the note with them; comments written meanwhile stay. */
export function dropSent(q: Queue, agent: string, sent: Comment[]): Queue {
  const a = q[agent];
  if (!a) return q;
  const same = (x: Comment, y: Comment) => x.path === y.path && x.header === y.header && x.text === y.text;
  const rest = a.comments.filter((c) => !sent.some((s) => same(c, s)));
  return putAgent(q, { id: a.agent, name: a.name, cwd: a.cwd, machine: a.machine }, rest, "");
}

/** `review.discard <agent id>`: that agent's queued comments go (asked by the card in its own tab). */
export function serveDiscard(): () => void {
  return command("review.discard", ([agent]) => {
    const q = readQueue();
    if (agent && q[agent]) saveQueue(putAgent(q, { id: agent, name: q[agent].name, cwd: q[agent].cwd, machine: q[agent].machine }, [], ""));
  });
}

/** The queue as every view of this extension sees it, kept by the app while it runs. */
export const readQueue = (): Queue => shared<Queue>(QUEUE) ?? {};
export function saveQueue(q: Queue): void {
  setShared(QUEUE, q);
  setShared(QUEUED, queuedCount(q));
}

/**
 * OK: each agent (or only `only`) gets its first `PER_MESSAGE` comments and its note as one message, one after the
 * other, since the shell asks the person one question at a time. A refusal (an agent that exited or is gone, a
 * "no") is that agent's problem; its comments stay. `diffs` (by agent) marks the comments whose line moved.
 */
export async function sendQueue(
  diffs: Record<string, FilePatch[] | undefined> = {},
  only?: string[],
): Promise<{ sent: number; problems: Record<string, Problem> }> {
  const problems: Record<string, Problem> = {};
  let sent = 0;
  for (const a of Object.values(readQueue())) {
    if (only && !only.includes(a.agent)) continue;
    const batch = a.comments.slice(0, PER_MESSAGE);
    const files = diffs[a.agent];
    const r = await sendReview(a.agent, batch, a.note, files ? (c) => moved(c, files) : undefined);
    if (!r.ok) {
      problems[a.agent] = { why: r.why, fix: r.fix };
      continue;
    }
    sent += batch.length;
    saveQueue(dropSent(readQueue(), a.agent, batch));
  }
  return { sent, problems };
}
