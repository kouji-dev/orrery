// What the Search view knows, apart from drawing: search the agent's folder for a text with ripgrep, or with
// `git grep` when rg is missing or not allowed, and parse `path:line:text`.

import { exec, followed, readTextFile, run, type ExecResult, type Result } from "@getorrery/app";

/** At most this many matches are kept; the rest is counted as cut. */
export const MAX = 500;

export interface Match {
  path: string;
  line: number;
  text: string;
}

/** Where a search ran. A replace writes there only, whatever session is in front by then. */
export interface Place {
  cwd: string;
  machine?: string;
}
/** The machine this view's calls run on now. */
const machineNow = () => followed()?.machine;

export type Found =
  | ({ ok: true; tool: "rg" | "git grep"; matches: Match[]; capped: boolean } & Place)
  | { ok: false; why: string; fix: string };

/** How the text is matched; the default (all off) is the text as typed, ignoring case, in every file. */
export interface Options {
  caseSensitive?: boolean;
  wholeWord?: boolean;
  regex?: boolean;
  /** Globs of the files to search, separated by commas (`*.ts, src/**`); none: every file. */
  include?: string;
  /** Globs of the files to leave out (`*.test.ts, dist`). */
  exclude?: string;
}

/** The globs typed in a field: split at commas, blanks dropped. */
export const globs = (text = "") => text.split(",").map((g) => g.trim()).filter(Boolean);

/** The flags both tools share for `o`: `-i` unless case counts, `-w` for whole words, `-F` unless a regular expression. */
const flags = (o: Options) => [...(o.caseSensitive ? [] : ["-i"]), ...(o.wholeWord ? ["-w"] : []), ...(o.regex ? [] : ["-F"])];

/** `.` as the path so rg never reads its stdin. A glob without `/` matches a name at any depth, as rg reads it. */
export const rgArgs = (q: string, o: Options = {}) => [
  "--line-number",
  "--no-heading",
  "--color",
  "never",
  ...flags(o),
  ...globs(o.include).flatMap((g) => ["-g", g]),
  ...globs(o.exclude).flatMap((g) => ["-g", `!${g}`]),
  "--max-columns",
  "300",
  "-e",
  q,
  "--",
  ".",
];
/** git's pathspec for a glob read as rg reads it: a glob without `/` at any depth. */
const spec = (g: string, magic: string) => `:(${magic})${g.includes("/") ? g.replace(/^\.?\//, "") : `**/${g}`}`;
/** Tracked and untracked files, not the ignored ones; binaries left out (`-I`). git grep's regular expressions are POSIX extended (`-E`). */
export const gitGrepArgs = (q: string, o: Options = {}) => {
  const include = globs(o.include).map((g) => spec(g, "glob"));
  const exclude = globs(o.exclude).map((g) => spec(g, "glob,exclude"));
  const paths = include.length || exclude.length ? ["--", ...(include.length ? include : ["."]), ...exclude] : [];
  return ["grep", "-n", "-I", ...flags(o), ...(o.regex ? ["-E"] : []), "--untracked", "--no-color", "-e", q, ...paths];
};

export function parseMatches(out: string): { matches: Match[]; capped: boolean } {
  const matches: Match[] = [];
  let capped = false;
  for (const line of out.split("\n")) {
    const m = /^(.*?):(\d+):(.*)$/.exec(line.replace(/\r$/, ""));
    if (!m) continue;
    if (matches.length === MAX) {
      capped = true;
      break;
    }
    matches.push({ path: m[1].replace(/^\.[\\/]/, ""), line: Number(m[2]), text: m[3].trim() });
  }
  return { matches, capped };
}

/** rg did not run: missing on the machine, or not allowed. Then git grep is tried. */
function rgMissing(r: Result<ExecResult>): boolean {
  return !r.ok && ("refused" in r || /not found|no such file|cannot find|not recognized|ENOENT/i.test(r.error));
}

function failure(r: Result<ExecResult>, tool: string): { why: string; fix: string } {
  if (!r.ok) {
    if ("refused" in r) return r.refused;
    return { why: r.error, fix: "Check that the machine is connected, then press r." };
  }
  const stderr = r.value.stderr.trim();
  if (/not a git repository/i.test(stderr)) {
    return { why: "ripgrep (rg) is not installed and this folder is not a git repository.", fix: "Install ripgrep from https://github.com/BurntSushi/ripgrep, then press r." };
  }
  return { why: stderr || `${tool} exited with code ${r.value.code}.`, fix: "Fix what it says, then press r." };
}

/** Exit 1 is "no match" for both rg and git grep. */
export async function search(cwd: string, q: string, o: Options = {}): Promise<Found> {
  const at: Place = { cwd, machine: machineNow() };
  const rg = await exec("rg", rgArgs(q, o), { cwd });
  if (rg.ok && rg.value.code <= 1) return { ok: true, tool: "rg", ...at, ...parseMatches(rg.value.stdout) };
  if (!rgMissing(rg)) return { ok: false, ...failure(rg, "rg") };
  const gg = await exec("git", gitGrepArgs(q, o), { cwd });
  if (gg.ok && gg.value.code <= 1) return { ok: true, tool: "git grep", ...at, ...parseMatches(gg.value.stdout) };
  return { ok: false, ...failure(gg, "git grep") };
}

/** The matches of each file together, files in the order they were first found. */
export function byFile(matches: Match[]): { path: string; matches: Match[] }[] {
  const out = new Map<string, Match[]>();
  for (const m of matches) out.set(m.path, [...(out.get(m.path) ?? []), m]);
  return [...out].map(([path, ms]) => ({ path, matches: ms }));
}

/** The desktop list's fixed row heights, in points: a file's header, then each of its lines. */
export const FILE_ROW = 28;
export const LINE_ROW = 26;

/** Where match `i`'s row starts in the desktop list (files as `byFile` draws them, each header above its lines); -1: none. */
export function rowTop(matches: Match[], i: number): number {
  const want = matches[i];
  let top = 0;
  for (const g of byFile(matches)) {
    top += FILE_ROW;
    for (const m of g.matches) {
      if (m === want) return top;
      top += LINE_ROW;
    }
  }
  return -1;
}

/**
 * A match's line cut into runs, each found text a `hit`; the whole line one run when the text is not found again (a
 * regular expression rg reads otherwise than JavaScript).
 */
export function segments(text: string, q: string, o: Options = {}): { t: string; hit: boolean }[] {
  const re = pattern(q, o);
  if (!re) return [{ t: text, hit: false }];
  const out: { t: string; hit: boolean }[] = [];
  let at = 0;
  for (const m of text.matchAll(re)) {
    if (!m[0]) break; // an empty match would never end
    if (m.index > at) out.push({ t: text.slice(at, m.index), hit: false });
    out.push({ t: m[0], hit: true });
    at = m.index + m[0].length;
  }
  if (at < text.length) out.push({ t: text.slice(at), hit: false });
  return out.length ? out : [{ t: text, hit: false }];
}

/** The search as JavaScript reads it, every match (`g`); undefined for a pattern it cannot read. */
export function pattern(q: string, o: Options = {}): RegExp | undefined {
  if (!q) return undefined;
  try {
    const src = o.regex ? q : q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    return new RegExp(o.wholeWord ? `\\b(?:${src})\\b` : src, o.caseSensitive ? "g" : "gi");
  } catch {
    return undefined;
  }
}

/** How many times the search is in the lines found: what a replace changes. */
export function countHits(matches: readonly Match[], q: string, o: Options = {}): number {
  const re = pattern(q, o);
  if (!re) return 0;
  return matches.reduce((n, m) => n + [...m.text.matchAll(re)].filter((x) => x[0]).length, 0);
}

// ── Replacing ───────────────────────────────────────────────────────────────
// A match is a line: replace one changes every hit on its line. The file is read again and written whole, with its
// own line endings. Files writes it (`files.write`): it looks at the disk once more and keeps the file as it was in its
// local history first. A file whose found lines are not as they were found is left alone.

/**
 * `text` with the search replaced by `by` on `lines` (from 1), or on every line. With a regular expression `$1`
 * is its first group; otherwise `by` is put as typed.
 */
export function replaceIn(text: string, q: string, o: Options, by: string, lines: readonly number[] | "all"): { text: string; count: number } {
  const re = pattern(q, o);
  // A pattern that matches nothing at all (`a*`) would put `by` between every character.
  if (!re || new RegExp(re.source, re.flags.replace("g", "")).test("")) return { text, count: 0 };
  const want = lines === "all" ? undefined : new Set(lines);
  // Lines and their endings alternate: [line, "\r\n", line, "\n", line].
  const parts = text.split(/(\r\n|\n|\r)/);
  let count = 0;
  for (let i = 0; i < parts.length; i += 2) {
    if (want && !want.has(i / 2 + 1)) continue;
    const hits = [...parts[i].matchAll(re)].length;
    if (!hits) continue;
    count += hits;
    parts[i] = o.regex ? parts[i].replace(re, by) : parts[i].replace(re, () => by);
  }
  return { text: parts.join(""), count };
}

/** `off`: Files did not answer, so no file can be written. */
export type Replaced = { ok: true; count: number } | { ok: false; why: string; fix: string; off?: true };

const WRITE = "files.write";
const filesOff = (r: Result<unknown>): Replaced => ({
  ok: false,
  off: true,
  why: `Replace writes through the Files extension, which did not answer${r.ok ? "" : ` (${"refused" in r ? r.refused.why : r.error})`}.`,
  fix: "Install, turn on or update Files in Extensions, then replace again.",
});

/** What `files.write` is told of a file: where it is, and what was read. */
const fileAt = (at: Place, path: string, base: string) => ({ root: at.cwd, path, base, ...(at.machine === undefined ? {} : { machine: at.machine }) });

/** Why nothing can be replaced here, asked before the person is: Files is off, missing or from before `files.write`. */
export async function cannotReplace(at: Place, path: string): Promise<string | undefined> {
  const r = await run(WRITE, fileAt(at, path, ""));
  if (r.ok) return undefined;
  const off = filesOff(r) as { why: string; fix: string };
  return `${off.why} ${off.fix}`;
}

/** What rg says in place of a line over `--max-columns`: what the line held is not known. */
const LEFT_OUT = "[Omitted long ";
/** Whether a line is as the search found it. */
const asFound = (m: Match, line: string | undefined) => line?.trim() === m.text;

/** A path rg printed that stays in the folder: never absolute, never a `..` step. */
export const safe = (path: string) => !/^([\\/]|[A-Za-z]:)/.test(path) && !path.split(/[\\/]/).includes("..");

/** Replace on the lines `found` in one file of the folder searched, `at`. */
export async function replaceInFile(at: Place, found: readonly Match[], q: string, o: Options, by: string): Promise<Replaced> {
  const path = found[0].path;
  if (!safe(path)) return { ok: false, why: "It is outside the agent's folder.", fix: "Search replaces only inside the folder searched." };
  // A view's calls run on the machine of the session in front.
  if (machineNow() !== at.machine) return { ok: false, why: `It is on ${at.machine}, and the session in front is not.`, fix: "Bring a session of that machine in front, search and replace again." };
  const read: Result<string> & { lossy?: boolean } = await readTextFile(inFolder(at.cwd, path));
  if (!read.ok) {
    if ("refused" in read) return { ok: false, ...read.refused };
    const large = /more than a view reads/.test(read.error);
    return { ok: false, why: read.error, fix: large ? "Edit it in the session's terminal." : "Check that the machine is connected, then search again." };
  }
  if (read.lossy) return { ok: false, why: "It is not UTF-8: a replace would change its other characters.", fix: "Edit it in the session's terminal." };
  const lines = read.value.split(/\r\n|\n|\r/);
  const other = found.filter((m) => !asFound(m, lines[m.line - 1]));
  if (other.some((m) => m.text.startsWith(LEFT_OUT))) return { ok: false, why: "A line found is over 300 characters: Search cannot tell whether it changed.", fix: "Replace on its other lines one by one, and on that one in the file itself." };
  if (other.length) return { ok: false, why: "It changed since the search.", fix: "Look at its new matches, then replace again." };
  const r = replaceIn(read.value, q, o, by, found.map((m) => m.line));
  if (!r.count) return { ok: true, count: 0 };
  const w = await run(WRITE, { ...fileAt(at, path, read.value), text: r.text });
  const said = w.ok ? (w.value as { written: boolean; why?: string; fix?: string } | null) : null;
  if (!said) return filesOff(w);
  return said.written ? { ok: true, count: r.count } : { ok: false, why: said.why ?? "Files did not write it.", fix: said.fix ?? "" };
}

/** Replace in every file of `matches`, on the lines found; what changed, and why for each file left as it was. */
export async function replaceAll(at: Place, matches: readonly Match[], q: string, o: Options, by: string): Promise<{ count: number; files: number; left: string[] }> {
  const out = { count: 0, files: 0, left: [] as string[] };
  let off: Replaced | undefined; // asked once: a Files that hangs takes 30 s to say so
  for (const g of byFile([...matches])) {
    const r = off ?? (await replaceInFile(at, g.matches, q, o, by));
    if (!r.ok) {
      out.left.push(`${g.path}: ${r.why} ${r.fix}`);
      if (r.off) off = r;
    } else if (r.count) {
      out.count += r.count;
      out.files++;
    }
  }
  return out;
}

const NAMED = 8;
/** What a replace left alone: how many files, then each with why; "" when none. */
export function leftText(left: readonly string[]): string {
  if (!left.length) return "";
  const more = left.length > NAMED ? [`and ${left.length - NAMED} more, still in the results.`] : [];
  return [`${left.length} ${left.length === 1 ? "file was" : "files were"} not changed:`, ...left.slice(0, NAMED), ...more].join("\n");
}

/** What a replace-all question says: `Replace 12 matches in 3 files with “x”?` */
export function replaceQuestion(matches: readonly Match[], q: string, o: Options, by: string): string {
  const n = countHits(matches, q, o);
  const files = byFile([...matches]).length;
  return `Replace ${n} ${n === 1 ? "match" : "matches"} in ${files} ${files === 1 ? "file" : "files"} with “${by}”?`;
}

/** `path` (as rg prints it, from the folder searched) inside `cwd`, with `cwd`'s separator. */
export function inFolder(cwd: string, path: string): string {
  const sep = cwd.includes("\\") && !cwd.includes("/") ? "\\" : "/";
  return cwd.replace(/[\\/]+$/, "") + sep + path;
}

/** Open a match's file in the Files extension, at its line; the words to show when it cannot. */
export async function openMatch(cwd: string, m: Match): Promise<string | undefined> {
  const r = await run("open-file", [inFolder(cwd, m.path), cwd, String(m.line)]);
  if (r.ok) return undefined;
  return "refused" in r ? `${r.refused.why} ${r.refused.fix}` : r.error;
}
