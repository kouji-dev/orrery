// Go to's logic, with no drawing and no imports (node runs it as it is, `goto.test.ts`): the query's prefix, the
// fuzzy score, the groups in their order, the rows the list draws.

export type Kind = "session" | "view" | "command" | "file" | "folder";
/** One thing Go to can reach: `title` is what is matched and drawn, `sub` a dim note after it; `also` matched too (a session's line, folder and directory; a folder's description). */
export interface Item {
  kind: Kind;
  id: string;
  title: string;
  sub?: string;
  also?: string[];
  /** A session's state (`running`, `needs-you`, `stopped`…): its mark and word at the row's end. */
  state?: string;
  /** Its machine, while it is not connected: said in place of the state, which nobody knows then. */
  away?: string;
}

/** A session's row (UX A26): its name, its line, its folder, account and directory, its state (`away`: its machine, not connected); all of them are matched, the state by its word. */
export function sessionItem(s: { name: string; folder?: string }, dir: string, state: string, line = "", account = "", away = ""): Item {
  return { kind: "session", id: `session:${s.name}`, title: s.name, sub: [line, s.folder, account, dir].filter(Boolean).join(" · "), also: [line, s.folder ?? "", account, dir, away ? awayWord(away) : stateWord(state)], ...(away ? { away } : { state }) };
}
/**
 * Every session's row, `row` given its terminal as `shell.ts`' `termOf` finds one: the running one of its name, else the
 * last. One pass over the tabs, kept by name: 1,000 sessions that each search 1,000 tabs are a million reads.
 */
export function sessionItems<S extends { name: string }, T extends { kind: string; name: string }>(sessions: readonly S[], tabs: readonly T[], runs: (t: T) => boolean, row: (s: S, term: T | undefined) => Item): Item[] {
  const terms = new Map<string, { t: T; live: boolean }>();
  for (const t of tabs) {
    if (t.kind === "view") continue;
    const { name } = t;
    if (!terms.get(name)?.live) terms.set(name, { t, live: runs(t) });
  }
  return sessions.map((s) => row(s, terms.get(s.name)?.t));
}
/** A folder's row: its line as the sidebar has it (a description is matched too), and its sessions in words, `""` for none (the line says it). */
export const folderItem = (f: { name: string; description?: string }, line: string, count: string): Item => ({
  kind: "folder", id: `folder:${f.name}`, title: f.name, sub: [line, count].filter(Boolean).join(" · "), also: [f.description ?? ""],
});
export const awayWord = (machine: string) => `${machine} not connected`;
/** What a state is called in words. */
export const stateWord = (state: string) => (state === "needs-you" ? "needs you" : state);
export interface Hit {
  item: Item;
  hits: number[];
  score: number;
}
export type Row = { head: string; kind: Kind } | Hit;

/** The groups, in the order they are drawn. */
export const GROUPS: [Kind, string][] = [
  ["session", "Sessions"],
  ["view", "Views"],
  ["command", "Commands"],
  ["file", "Files"],
  ["folder", "Folders"],
];
/** The most rows a group keeps: the list is virtual, but nobody reads past this. */
const LIMIT: Record<Kind, number> = { session: 50, view: 50, command: 50, file: 500, folder: 50 };
/** Shown for an empty query: the sessions and the recent commands, at most this many commands. */
const EMPTY_COMMANDS = 8;

export const PREFIXES = "> commands  @ sessions  # folders";

/** `>` commands only, `@` sessions only, `#` folders only; plain text, every group. */
export function parse(raw: string): { only: Kind[] | null; text: string } {
  const t = raw.trimStart();
  const only: Kind[] | null = t[0] === ">" ? ["command"] : t[0] === "@" ? ["session"] : t[0] === "#" ? ["folder"] : null;
  return { only, text: (only ? t.slice(1) : t).trim() };
}

const SEP = "/\\ _-.:·";
/** A word starts here: the text's start, after a separator, or a capital after a small letter. */
function wordStart(t: string, i: number): boolean {
  if (i === 0) return true;
  const p = t[i - 1];
  const c = t[i];
  return SEP.includes(p) || (p !== p.toUpperCase() && c !== c.toLowerCase());
}

const HIT = 1;
const START = 8;
const FIRST = 4;
const NEXT = 5;
const GAP = -1;
const PATH_END = 10;

/**
 * `query`'s letters in order in `text`, case ignored: the best placing's score and the indices matched, or null.
 * Word starts, letters next to each other and (in a path) letters all in the last segment score more.
 */
export function fuzzy(query: string, text: string): { score: number; hits: number[] } | null {
  const q = query.toLowerCase().replace(/\s+/g, "");
  if (!q) return { score: 0, hits: [] };
  const t = text.toLowerCase();
  const n = q.length;
  const m = t.length;
  // Cheap reject first: most of 20 000 paths fail here.
  let k = 0;
  for (let i = 0; i < m && k < n; i++) if (t[i] === q[k]) k++;
  if (k < n) return null;
  // best[i*m+j]: the best score with q[i] at j; from[i*m+j]: where q[i-1] was.
  const NONE = -1e9;
  const best = new Float64Array(n * m).fill(NONE);
  const from = new Int32Array(n * m).fill(-1);
  for (let i = 0; i < n; i++) {
    // The best of row i-1 at positions <= j-2 (a gap), and where.
    let run = NONE;
    let runAt = -1;
    for (let j = i; j < m; j++) {
      if (i > 0 && j >= 2 && best[(i - 1) * m + j - 2] > run) {
        run = best[(i - 1) * m + j - 2];
        runAt = j - 2;
      }
      if (t[j] !== q[i]) continue;
      const here = HIT + (wordStart(text, j) ? START : 0) + (j === 0 ? FIRST : 0);
      if (i === 0) {
        best[j] = here;
        continue;
      }
      const near = best[(i - 1) * m + j - 1];
      const gap = run + GAP;
      if (near > NONE && near + NEXT >= gap) {
        best[i * m + j] = near + NEXT + here;
        from[i * m + j] = j - 1;
      } else if (run > NONE) {
        best[i * m + j] = gap + here;
        from[i * m + j] = runAt;
      }
    }
  }
  let end = -1;
  for (let j = n - 1; j < m; j++) if (best[(n - 1) * m + j] > NONE && (end < 0 || best[(n - 1) * m + j] > best[(n - 1) * m + end])) end = j;
  if (end < 0) return null;
  const hits = new Array<number>(n);
  for (let i = n - 1, j = end; i >= 0; j = from[i * m + j], i--) hits[i] = j;
  let score = best[(n - 1) * m + end];
  const slash = Math.max(text.lastIndexOf("/"), text.lastIndexOf("\\"));
  if (slash >= 0 && hits[0] > slash) score += PATH_END;
  // Shorter texts first among equals.
  return { score: score - m / 1000, hits };
}

/** `text` cut into runs, `on` for the matched letters. */
export function segments(text: string, hits: number[]): { text: string; on: boolean }[] {
  const set = new Set(hits);
  const out: { text: string; on: boolean }[] = [];
  for (let i = 0; i < text.length; i++) {
    const on = set.has(i);
    const last = out[out.length - 1];
    if (last && last.on === on) last.text += text[i];
    else out.push({ text: text[i], on });
  }
  return out;
}

/**
 * The rows for `raw` over `items`, grouped in `GROUPS`' order, each group best first. An empty query lists the
 * sessions and the first commands, the ones in `recent` (ids, newest first) leading. A match on `also` only ranks
 * under every match on a title.
 */
export function search(items: Item[], raw: string, recent: string[] = []): Row[] {
  const { only, text } = parse(raw);
  const rank = (id: string) => {
    const r = recent.indexOf(id);
    return r < 0 ? recent.length : r;
  };
  const rows: Row[] = [];
  for (const [kind, head] of GROUPS) {
    if (only && !only.includes(kind)) continue;
    const mine = items.filter((it) => it.kind === kind);
    let hits: Hit[];
    if (!text) {
      if (!only && kind !== "session" && kind !== "command") continue;
      hits = mine.map((item, i) => ({ item, hits: [], score: -rank(item.id) * 1e4 - i })).sort((a, b) => b.score - a.score);
      if (!only && kind === "command") hits = hits.slice(0, EMPTY_COMMANDS);
    } else {
      hits = [];
      for (const item of mine) {
        const f = fuzzy(text, item.title);
        if (f) hits.push({ item, hits: f.hits, score: f.score - rank(item.id) / 100 });
        else if (item.also?.some((a) => a.toLowerCase().includes(text.toLowerCase()))) hits.push({ item, hits: [], score: -1e3 - rank(item.id) / 100 });
      }
      hits.sort((a, b) => b.score - a.score);
    }
    hits = hits.slice(0, LIMIT[kind]);
    if (!hits.length) continue;
    rows.push({ head, kind }, ...hits);
  }
  return rows;
}

export const isHead = (r: Row | undefined): r is { head: string; kind: Kind } => !!r && "head" in r;

/** The next row that is not a group's head from `at`, going `step` (1 or -1); `at` itself when there is none. */
export function move(rows: Row[], at: number, step: 1 | -1): number {
  for (let i = at + step; i >= 0 && i < rows.length; i += step) if (!isHead(rows[i])) return i;
  return at;
}
/** The first row that is not a head, or -1. */
export const first = (rows: Row[]) => rows.findIndex((r) => !isHead(r));

/** `path` (relative, `/`) inside `folder`, with the folder's own separator. */
export function inFolder(folder: string, path: string): string {
  const sep = folder.includes("\\") ? "\\" : "/";
  return folder.replace(/[\\/]+$/, "") + sep + path.split(/[\\/]/).join(sep);
}

/** `id` first in `recent`, kept to 20. */
export function remember(recent: string[], id: string): string[] {
  return [id, ...recent.filter((x) => x !== id)].slice(0, 20);
}
