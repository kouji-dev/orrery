// What the Review view knows, apart from drawing: read the agent's diff, split it into files and hunks, keep a
// comment per hunk, and write the comments as one message for the agent.

import { agents, exec, notify, run, setShared, setStored, shared, stored, type ExecResult, type Found, type LiveOptions, type Mark, type Result, type Threads, command } from "@getorrery/app";
// By namespace: an app before decision 0217 has no `threads`, and naming it would stop Review from loading there.
import * as app from "@getorrery/app";

/**
 * The app's comments (decision 0217). With them Review keeps none of its own: what `review.comment` queues
 * is moved into threads by the app, and `review.add` is refused. Without them (an older app) the queue below is Review's, sent from Feedback.
 */
export const threads = (app as { threads?: typeof app.threads }).threads;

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
  /** When it was written (ms): tells the app the same words written again from the same comment saved again. */
  at?: number;
}

export type Diff = { ok: true; files: FilePatch[]; untracked: string[] } | { ok: false; why: string; fix: string };

/** `--no-ext-diff` and `--no-color` so a person's git config never changes what is parsed. */
export const DIFF_ARGS = ["-c", "core.quotePath=false", "diff", "HEAD", "--no-color", "--no-ext-diff"];
export const UNTRACKED_ARGS = ["ls-files", "--others", "--exclude-standard"];

/**
 * What `live` watches for Review: the session's folder; a change wakes a read unless it is in git's own data (other
 * than the index, HEAD and refs, which change the diff) or in a dependency or build folder.
 */
// shortcut: other ignored folders (a build's output elsewhere) still wake a read, at most one a SETTLE_MS; ask git
// (`check-ignore`, as Changes' `settle`) if that shows in a busy repository.
export const WORKTREE_WATCH: LiveOptions = {
  wakes: (p) => (p.includes("/.git/") ? /\/\.git\/(index|HEAD|packed-refs|refs\/.+)$/.test(p) : !/\/(node_modules|target)\//.test(p)),
};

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
  return t ? [...rest, { path: file.path, header: hunk.header, where: where(hunk), text: t, at: Date.now() }] : rest;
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
      const at = `${c.where}${stale(c) ? " (the line moved or changed since)" : ""}`;
      out.push(`- ${at ? `${at}: ` : ""}${c.text.replace(/\s*\n\s*/g, " ")}`);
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
export function lineOfComment(c: Pick<Comment, "header">): { side: Side; line: number } | undefined {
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

/** Each hunk's lines of `side`: the first in the file (from 0), how many, and the first as nsh counts them (`lineInPatch`). */
function spans(file: FilePatch, side: Side) {
  let from = 0;
  return file.hunks.map((h) => {
    const [start, n] = side === "old" ? [h.oldStart, h.oldLines] : [h.newStart, h.newLines];
    const s = { line: start - 1, n, from };
    from += n;
    return s;
  });
}
/**
 * Line `line` (from 0) of the file as nsh's DiffView counts it in the file's patch: through the hunks' own lines, though the
 * number it draws is the file's. Nothing for a line outside the hunks.
 */
export function lineInPatch(file: FilePatch, side: Side, line: number): number | undefined {
  const s = spans(file, side).find((x) => line >= x.line && line < x.line + x.n);
  return s && s.from + line - s.line;
}
/** The file's line (from 0) of the one DiffView calls `at` in its patch. */
export function lineInFile(file: FilePatch, side: Side, at: number): number {
  const s = spans(file, side).find((x) => at >= x.from && at < x.from + x.n);
  return s ? s.line + at - s.from : at;
}

/** Set, replace or (with empty text) remove the comment on a line of `file`; the line's text is kept to quote. */
export function setLineComment(comments: Comment[], file: FilePatch, side: Side, line: number, text: string): Comment[] {
  const header = lineKey(side, line);
  const rest = comments.filter((c) => !(c.path === file.path && c.header === header));
  const t = text.trim();
  if (!t) return rest;
  const quote = lineText(file, side, line)?.trim();
  const where = `${side === "old" ? "deleted line" : "line"} ${line + 1}`;
  return [...rest, { path: file.path, header, where, text: t, at: Date.now(), ...(quote ? { quote } : {}) }];
}

/**
 * A line comment whose quoted text is no longer at its line in `files` (the agent's diff now). One with no quote was on an
 * empty line: with no line there at all it moved too, or was written by a Review from before `lineInFile`, on another line.
 */
export function moved(c: Comment, files: FilePatch[]): boolean {
  const at = lineOfComment(c);
  if (!at) return false;
  const f = files.find((x) => x.path === c.path);
  return (f && lineText(f, at.side, at.line)?.trim()) !== (c.quote ?? "");
}

/** The longest line drawn with syntax colours, as in Changes (measured there): nsh looks through all of a line's words for each word. */
export const LONG_LINE = 2_000;
/** A line of `text` is longer than `LONG_LINE`. */
export const hasLongLine = (text: string) => text.split("\n").some((l) => l.length > LONG_LINE);
/** A patch's changes (runs of changed lines) times its lines, over which nsh, with no time limit, takes more than about a second (Changes' `HEAVY_PATCH`). */
export const HEAVY_PATCH = 1e8;
/** Why nsh would draw nothing of a patch, without a word, or hold the view: a hunk cut short, or too many changes. */
export function undrawable(f: FilePatch): string | undefined {
  const n = (h: Hunk, own: string) => h.lines.filter((l) => l[0] === " " || l[0] === own).length;
  if (!f.hunks.every((h) => n(h, "-") === h.oldLines && n(h, "+") === h.newLines && h.lines.every((l) => /^[-+ \\]/.test(l))))
    return `git's diff of ${f.path} cannot be read whole here: it is over 4 MB, or not lines.`;
  const lines = f.hunks.flatMap((h) => [h.header, ...h.lines]);
  const changes = lines.filter((l, i) => /^[-+]/.test(l) && !/^[-+]/.test(lines[i - 1])).length;
  return changes * lines.length > HEAVY_PATCH ? `${f.path} has ${changes} changes in ${lines.length} lines: too many to draw.` : undefined;
}

/** A file's patch alone: its header lines and every hunk, what a DiffView draws for one file. */
export function filePatch(file: FilePatch): string {
  return [...file.head, ...file.hunks.flatMap((h) => [h.header, ...h.lines])].join("\n") + "\n";
}

// ── The file list without patch text (the desktop's review) ─────────────────

/** A changed file as `git diff --numstat` says it: no hunk read yet. */
export interface ListFile {
  path: string;
  /** The path before a rename. */
  from?: string;
  added: number;
  deleted: number;
  binary: boolean;
  /** A file git does not track yet: its patch is read against empty (`loadNewPatch`). */
  isNew?: true;
}

/** `untracked`: the new files past `NEW_MAX`, named only; the first `NEW_MAX` are in `files` (`isNew`). */
export type Listing = { ok: true; files: ListFile[]; untracked: string[] } | { ok: false; why: string; fix: string };
export type Patches = { ok: true; files: FilePatch[] } | { ok: false; why: string; fix: string };

/** The same range as `DIFF_ARGS`; `-M` so the list and a file's patch agree on renames whatever the git config. */
export const LIST_ARGS = [...DIFF_ARGS, "-M", "--numstat", "-z"];
export const patchArgs = (paths: string[]) => [...DIFF_ARGS, "-M", "--", ...paths];
/** The same with every line of the file around the changes: both its sides whole, from one read (`sideText`). */
export const wholeArgs = (paths: string[]) => [...DIFF_ARGS, "-M", "-U1000000", "--", ...paths];

/**
 * `--numstat -z`: `added\tdeleted\tpath\0` per file, `-\t-` for a binary, and for a rename an empty path then
 * `from\0to\0`.
 */
export function parseNumstat(text: string): ListFile[] {
  const parts = text.split("\0");
  const out: ListFile[] = [];
  for (let i = 0; i < parts.length; i++) {
    const m = /^(-|\d+)\t(-|\d+)\t(.*)$/s.exec(parts[i]);
    if (!m) continue;
    const binary = m[1] === "-";
    const f: ListFile = { path: m[3], added: binary ? 0 : Number(m[1]), deleted: binary ? 0 : Number(m[2]), binary };
    if (!m[3]) {
      f.from = parts[++i];
      f.path = parts[++i] ?? "";
    }
    out.push(f);
  }
  return out;
}

/** Comments per path (a thread holds `n`), counted once for every row to read. */
export function commentCounts(comments: { path: string; n?: number }[]): Map<string, number> {
  const m = new Map<string, number>();
  for (const c of comments) m.set(c.path, (m.get(c.path) ?? 0) + (c.n ?? 1));
  return m;
}

/** New files reviewed per read, against empty; past it they are only named (one git call each). */
export const NEW_MAX = 20;
/** A new file against empty: git maps `/dev/null` itself on every system, and exits 1 when the two differ. */
export const newFileArgs = (path: string) => ["-c", "core.quotePath=false", "diff", "--no-index", "--no-color", "--no-ext-diff", "--", "/dev/null", path];

const roots = new Map<string, string>();
/**
 * Git run from the repository's top, asked once per folder: its diff names files from there whatever the folder, while
 * the paths given to it and the files `ls-files` names are from where it runs. No repository: the folder itself.
 */
// shortcut: a copy of Changes' `repoRoot`; one in the SDK would serve both.
export async function repoRoot(cwd: string): Promise<string> {
  const known = roots.get(cwd);
  if (known !== undefined) return known;
  const r = await exec("git", ["rev-parse", "--show-toplevel"], { cwd });
  const root = r.ok && r.value.code === 0 ? r.value.stdout.trim() : "";
  if (!root) return cwd;
  roots.set(cwd, root);
  return root;
}
const git = async (cwd: string, args: string[]) => exec("git", args, { cwd: await repoRoot(cwd) });

/** A file git does not track yet, as the patch that adds it. */
export async function loadNewPatch(cwd: string, path: string): Promise<Patches> {
  const d = await git(cwd, newFileArgs(path));
  if (!d.ok || (d.value.code !== 0 && d.value.code !== 1)) return { ok: false, ...failure(d) };
  return { ok: true, files: parsePatch(d.value.stdout) };
}

const untrackedOf = (u: Result<ExecResult>) => (u.ok && u.value.code === 0 ? u.value.stdout.split("\n").filter(Boolean) : []);

/** The changed files with their counts, then the first `NEW_MAX` untracked ones (`isNew`): no patch text. */
export async function loadList(cwd: string): Promise<Listing> {
  const d = await git(cwd, LIST_ARGS);
  if (!d.ok || d.value.code !== 0) return { ok: false, ...failure(d) };
  const untracked = untrackedOf(await git(cwd, UNTRACKED_ARGS));
  const fresh = untracked.slice(0, NEW_MAX).map((path): ListFile => ({ path, added: 0, deleted: 0, binary: false, isNew: true }));
  return { ok: true, files: [...parseNumstat(d.value.stdout), ...fresh], untracked: untracked.slice(NEW_MAX) };
}

/**
 * The patches of `paths` as they are now, new files included (read against empty): what a queue's comments are
 * checked against. Nothing when the diff cannot be read.
 */
export async function loadCommented(cwd: string, paths: string[]): Promise<FilePatch[] | undefined> {
  const r = await loadPatches(cwd, paths);
  if (!r.ok) return undefined;
  const missing = paths.filter((p) => !r.files.some((f) => f.path === p));
  if (!missing.length) return r.files;
  const fresh = untrackedOf(await git(cwd, [...UNTRACKED_ARGS, "--", ...missing])).slice(0, NEW_MAX);
  const more = await Promise.all(fresh.map((p) => loadNewPatch(cwd, p)));
  return [...r.files, ...more.flatMap((m) => (m.ok ? m.files : []))];
}

/** The patches of `paths` only (a rename needs both its paths); none asked, no git call. */
export async function loadPatches(cwd: string, paths: string[]): Promise<Patches> {
  if (!paths.length) return { ok: true, files: [] };
  const d = await git(cwd, patchArgs(paths));
  if (!d.ok || d.value.code !== 0) return { ok: false, ...failure(d) };
  return { ok: true, files: parsePatch(d.value.stdout) };
}

/** One file with every line of it, or nothing when it cannot be read whole (past the 4 MiB of an `exec`). */
export async function loadWhole(cwd: string, f: ListFile): Promise<FilePatch | undefined> {
  if (f.isNew) {
    const r = await loadNewPatch(cwd, f.path);
    return r.ok ? r.files[0] : undefined;
  }
  const d = await git(cwd, wholeArgs(f.from ? [f.from, f.path] : [f.path]));
  return d.ok && d.value.code === 0 && !d.value.truncated ? parsePatch(d.value.stdout).find((x) => x.path === f.path) : undefined;
}

/** The text of one side of a file read whole (`loadWhole`): what a comment's place is looked for in. */
export function sideText(whole: FilePatch, side: Side): string {
  const own = side === "old" ? "-" : "+";
  return whole.hunks
    .flatMap((h) => h.lines)
    .filter((l) => l[0] === " " || l[0] === own)
    .map((l) => l.slice(1))
    .join("\n");
}

/** A thread and the line (from 0) of the side it hangs under; `at` says whether it moved. */
export interface Spot {
  id: string;
  side: Side;
  line: number;
  at: Found;
}
/** Where a file's threads stand in its two texts now; one that cannot be found is left out. A side with none is not read. */
export function spotsOf(marks: Mark[], textOf: (side: Side) => string, find: Threads["find"]): Spot[] {
  const sideOf = (m: Mark) => ("side" in m.place && m.place.side === "old" ? "old" : "new");
  return (["new", "old"] as const).flatMap((side) => {
    const own = marks.filter((m) => sideOf(m) === side);
    const text = own.length ? textOf(side) : "";
    return own.flatMap((m) => {
      const at = find(m.place, text);
      return at ? [{ id: m.thread, side, line: at.lines[1] - 1, at }] : [];
    });
  });
}

/**
 * One file's patch, cached per path for one listing: `drop()` when the range is read again. A read whose listing
 * was dropped meanwhile is not kept. `onChange` runs when an entry changes (to redraw).
 */
export type PatchState = { state: "loading" } | { state: "ok"; file: FilePatch } | { state: "failed"; why: string; fix: string };
export function patchCache(onChange: () => void) {
  let cwd = "";
  let gen = 0;
  const m = new Map<string, PatchState>();
  const put = (path: string, s: PatchState) => {
    m.set(path, s);
    onChange();
  };
  return {
    get: (path: string) => m.get(path),
    drop(nextCwd: string) {
      cwd = nextCwd;
      gen++;
      m.clear();
      onChange();
    },
    async want(f: ListFile, again = false): Promise<void> {
      if (f.binary || (m.has(f.path) && !again)) return;
      const g = gen;
      put(f.path, { state: "loading" });
      const r = f.isNew ? await loadNewPatch(cwd, f.path) : await loadPatches(cwd, f.from ? [f.from, f.path] : [f.path]);
      if (g !== gen) return;
      const file = r.ok ? r.files.find((x) => x.path === f.path) : undefined;
      const why = file && undrawable(file);
      put(
        f.path,
        !r.ok
          ? { state: "failed", why: r.why, fix: r.fix }
          : why
            ? { state: "failed", why, fix: "Read the file in Files (its row's menu), or run git diff on it in a terminal." }
          : file
            ? { state: "ok", file }
            : { state: "failed", why: `${f.path} has no changes now.`, fix: "Press r to read the diff again." },
      );
    },
  };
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

/**
 * The agent's changes since the last commit, staged and not, then the first `NEW_MAX` new files git does not track
 * yet, each against empty; `untracked` names the new files past them, and any whose patch could not be read.
 */
export async function loadDiff(cwd: string): Promise<Diff> {
  const d = await git(cwd, DIFF_ARGS);
  if (!d.ok || d.value.code !== 0) return { ok: false, ...failure(d) };
  const untracked = untrackedOf(await git(cwd, UNTRACKED_ARGS));
  const first = untracked.slice(0, NEW_MAX);
  const fresh = await Promise.all(first.map((p) => loadNewPatch(cwd, p)));
  const unread = first.filter((_, i) => !fresh[i].ok);
  const files = [...parsePatch(d.value.stdout), ...fresh.flatMap((r) => (r.ok ? r.files : []))];
  return { ok: true, files, untracked: [...unread, ...untracked.slice(NEW_MAX)] };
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

/** The desktop's Discard question on an agent's queued comments: what goes, said before it goes. */
export function discardQuestion(q: Queued) {
  const n = q.comments.length;
  return {
    title: `Discard ${n} ${n === 1 ? "comment" : "comments"}?`,
    text: `The review comments queued for ${q.name}${q.note.trim() ? ", and the overall note," : ""} are deleted. This cannot be undone.`,
  };
}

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

/** A comment's key when it comes from another view (`review.comment`): never `@@` (a hunk) nor `L:` (a line). */
export const placeKey = (where: string) => `P:${where}`;

/** A comment on a file's place from another view; one still queued with the same path, place and text is kept once. */
export function addPlaceComment(comments: Comment[], path: string, where: string, text: string): Comment[] {
  const c: Comment = { path, header: placeKey(where.trim()), where: where.trim(), text: text.trim(), at: Date.now() };
  return comments.some((x) => x.path === c.path && x.header === c.header && x.text === c.text) ? comments : [...comments, c];
}

/** What is wrong with a `review.comment` call, with the fix; nothing when it can be queued. */
export function commentProblem(args: string[], known: boolean): Problem | undefined {
  const [agent, path, , text] = args;
  if (!agent || !known) return { why: `Review knows no agent "${agent ?? ""}".`, fix: "Open the session again, then comment again." };
  if (!path?.trim()) return { why: "The comment names no file.", fix: "Comment from a file that is open." };
  if (!text?.trim()) return { why: "The comment is empty.", fix: "Write the comment, then add it again." };
  return undefined;
}

/**
 * `review.comment <agent id> <path> <where> <text>`: another view's comment (Files' Markdown preview) joins that agent's
 * queue. A command's handler cannot answer its caller (the shell answers `run` before the view hears it), so a failure
 * is a notification.
 */
export function serveComment(): () => void {
  return command("review.comment", (args) => {
    const [agent, raw = "", where = "", text] = args;
    const path = raw.replace(/\\/g, "/");
    const q = readQueue();
    const a = q[agent] ? { id: agent, name: q[agent].name, cwd: q[agent].cwd, machine: q[agent].machine } : agents().find((x) => x.id === agent);
    const p = commentProblem(args, !!a);
    if (p || !a) return notify(`${p?.why} ${p?.fix}`);
    saveQueue(putAgent(q, a, addPlaceComment(q[agent]?.comments ?? [], path.trim(), where, text), q[agent]?.note ?? ""));
  });
}

/** The queue as every view of this extension sees it; before it is published again after a restart, as kept on disk. */
export const readQueue = (): Queue => shared<Queue>(QUEUE) ?? stored<Queue>(QUEUE) ?? {};
/** How long the queue waits before it is kept on disk: typing a note writes once, not per key. */
export const KEEP_MS = 400;
let keeping: ReturnType<typeof setTimeout> | undefined;
/** Something was queued since the start: the app takes it from what is kept, and this copy follows (`restoreQueue`). */
let queued = false;
export function saveQueue(q: Queue): void {
  setShared(QUEUE, q);
  if (threads) {
    queued = true;
    // At once: the app moves it into threads as it is kept.
    return void keepQueue(q);
  }
  setShared(QUEUED, queuedCount(q));
  if (keeping !== undefined) clearTimeout(keeping);
  keeping = setTimeout(() => {
    keeping = undefined;
    keepQueue(q).catch(() => {});
  }, KEEP_MS);
}
/** Keeps `q` on disk for the next start; refused (over the 64 KB an extension keeps): a notice, and false. */
export async function keepQueue(q: Queue): Promise<boolean> {
  const r = await setStored(QUEUE, q);
  if (!r.ok) notify(`✗ Review could not keep your comments for the next start: ${"refused" in r ? `${r.refused.why}. ${r.refused.fix}` : r.error}`);
  return r.ok;
}
/**
 * After a restart: the queue kept on disk is published again, once, so the feedback count and every view see it.
 * Call from an effect: `stored` arrives after the module loads. True when it published.
 * With the app's comments it asks for them when something is kept (the app moves it then), and this copy follows what
 * is left, so a comment moved is never saved again.
 */
export function restoreQueue(): boolean {
  const kept = stored<Queue>(QUEUE);
  if (threads) {
    const n = queuedCount(kept ?? {});
    if (n) threads.of();
    if (!n && !queued) return false;
    queued = n > 0;
    setShared(QUEUE, kept ?? {});
    return true;
  }
  if (shared(QUEUE) !== undefined || !kept) return false;
  setShared(QUEUE, kept);
  setShared(QUEUED, queuedCount(kept));
  return true;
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

/**
 * Where a menu's arrows land from item `at` going `by`: the next item that is enabled (`false`), past rules (`null`)
 * and disabled items (`true`); `at` when there is none that way. The same rule as Changes' row menu.
 */
// shortcut: a copy of Changes' and Graph's `nextItem`; one in the kit would serve all three.
export function nextItem(disabled: (boolean | null)[], at: number, by: 1 | -1): number {
  for (let i = at + by; i >= 0 && i < disabled.length; i += by) if (disabled[i] === false) return i;
  return at;
}

/**
 * Open a changed file in the Files extension (`open-file`), its path being from the repository's top. A refusal or a
 * failure, said; nothing when it opened.
 */
export async function openInFiles(cwd: string, path: string): Promise<string | undefined> {
  const r = await run("open-file", [`${(await repoRoot(cwd)).replace(/[\\/]+$/, "")}/${path}`, cwd]);
  if (r.ok) return undefined;
  return "refused" in r ? `${r.refused.why} ${r.refused.fix}` : r.error;
}
