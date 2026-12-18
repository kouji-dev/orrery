// What the Search view knows, apart from drawing: search the agent's folder for a text with ripgrep, or with
// `git grep` when rg is missing or not allowed, and parse `path:line:text`.

import { exec, readTextFile, run, writeTextFile, type ExecResult, type Result } from "@getorrery/app";

/** At most this many matches are kept; the rest is counted as cut. */
export const MAX = 500;

export interface Match {
  path: string;
  line: number;
  text: string;
}

export type Found =
  | { ok: true; tool: "rg" | "git grep"; matches: Match[]; capped: boolean }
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
  const rg = await exec("rg", rgArgs(q, o), { cwd });
  if (rg.ok && rg.value.code <= 1) return { ok: true, tool: "rg", ...parseMatches(rg.value.stdout) };
  if (!rgMissing(rg)) return { ok: false, ...failure(rg, "rg") };
  const gg = await exec("git", gitGrepArgs(q, o), { cwd });
  if (gg.ok && gg.value.code <= 1) return { ok: true, tool: "git grep", ...parseMatches(gg.value.stdout) };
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
// own line endings; a line that no longer holds the text is left as it is.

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

export type Replaced = { ok: true; count: number } | { ok: false; why: string; fix: string };

/** A path rg printed that stays in the folder: never absolute, never a `..` step. */
export const safe = (path: string) => !/^([\\/]|[A-Za-z]:)/.test(path) && !path.split(/[\\/]/).includes("..");

/** Replace in one file of the folder searched: on `lines` (from 1) or every line. */
export async function replaceInFile(cwd: string, path: string, q: string, o: Options, by: string, lines: readonly number[] | "all"): Promise<Replaced> {
  if (!safe(path)) return { ok: false, why: `${path} is outside the agent's folder.`, fix: "Search replaces only inside the folder searched." };
  const full = inFolder(cwd, path);
  const read = await readTextFile(full);
  if (!read.ok) return { ok: false, ...("refused" in read ? read.refused : { why: `${path}: ${read.error}`, fix: "Check that the machine is connected, then search again." }) };
  const r = replaceIn(read.value, q, o, by, lines);
  if (!r.count) return { ok: true, count: 0 };
  const w = await writeTextFile(full, r.text);
  if (!w.ok) return { ok: false, ...("refused" in w ? w.refused : { why: `${path}: ${w.error}`, fix: "Check the file is not read only, then try again." }) };
  return { ok: true, count: r.count };
}

/** Replace in every file of `matches`, on the lines found; what changed and what failed. */
export async function replaceAll(cwd: string, matches: readonly Match[], q: string, o: Options, by: string): Promise<{ count: number; files: number; failed: string[] }> {
  const out = { count: 0, files: 0, failed: [] as string[] };
  for (const g of byFile([...matches])) {
    const r = await replaceInFile(cwd, g.path, q, o, by, g.matches.map((m) => m.line));
    if (!r.ok) out.failed.push(`${r.why} ${r.fix}`);
    else if (r.count) {
      out.count += r.count;
      out.files++;
    }
  }
  return out;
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
