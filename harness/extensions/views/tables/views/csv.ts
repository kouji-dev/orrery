// A CSV or TSV text as records (RFC 4180), apart from drawing: where each one starts, found in slices so a big file
// never holds the view, and its cells cut only when they are asked for. Every cell is text: `007` stays `007`, and a
// formula (`=A1+B1`) is what it says, never run.
//
// Limits: a file whose line ends are a lone CR (old Mac) reads as one record. A quote in the middle of a cell is a
// plain sign; one that opens a cell and never closes makes every record from its own on a line, quotes plain.

/** Columns at most; a longer record keeps the rest in its last cell. */
export const MAX_COLUMNS = 200;
/** The records whose widest gives the columns, the titles among them. */
const LOOKED_AT = 1000;
/** The rows whose cells give a column its width and its side. */
const SAMPLED = 100;
/** One slice: its steps, and the signs of the text it goes through, whichever ends first. */
export const SLICE = 20_000;
const LETTERS = 1_000_000;

/** The records of `text` found so far (`count`): where each starts (`at`) and the file's line it is on, from 1 (`line`). */
export interface Records {
  text: string;
  sep: string;
  count: number;
  at: Int32Array;
  line: Int32Array;
  /** Where the next record starts. */
  end: number;
  endLine: number;
  done: boolean;
  /** The next quote, kept so a text without one is searched for it once; `text.length` for none. */
  quote: number;
  /** A quote that never closes: the line it opens on, and the record from which quotes are plain. */
  unclosed?: { line: number; record: number };
  /** Inside the record being read, for a slice that ends there: how far, the next line end and its line, in quotes or not. */
  now: { from: number; newline: number; line: number; quoted: boolean };
}

export function records(text: string, sep: string): Records {
  const start = text.startsWith("\uFEFF") ? 1 : 0;
  return { text, sep, count: 0, at: new Int32Array(1024), line: new Int32Array(1024), end: start, endLine: 1, done: start >= text.length, quote: -1, now: { from: start, newline: next(text, "\n", start), line: 1, quoted: false } };
}

const grown = (a: Int32Array) => {
  const b = new Int32Array(a.length * 2);
  b.set(a);
  return b;
};
/** `indexOf`, with the text's length for none. */
const next = (text: string, what: string, from: number) => {
  const i = text.indexOf(what, from);
  return i < 0 ? text.length : i;
};
/** The quote that closes the one at `open` (`""` is a quote inside), or the text's length. */
function closing(text: string, open: number): number {
  let q = next(text, '"', open + 1);
  while (q < text.length && text[q + 1] === '"') q = next(text, '"', q + 2);
  return q;
}

/** Finds more records: `work` steps (a record, a quote, a line end inside quotes), or `letters` signs of the text. */
export function scan(r: Records, work = SLICE, letters = LETTERS): void {
  const { text, sep } = r;
  let { from, newline, line, quoted } = r.now;
  const stop = from + letters;
  while (!r.done && from < stop && work-- > 0) {
    if (quoted) {
      const q = next(text, '"', from);
      if (q === text.length) {
        // It never closes: the record is read again, quotes plain from here on.
        r.unclosed = { line, record: r.count };
        quoted = false;
        from = r.end;
        newline = next(text, "\n", from);
        line = r.endLine;
      } else if (text[q + 1] === '"') from = q + 2;
      else {
        quoted = false;
        from = q + 1;
      }
      continue;
    }
    // The line ends the quotes held.
    if (newline < from) {
      newline = next(text, "\n", newline + 1);
      line++;
      continue;
    }
    // A quote opens only at a cell's start (`1,5" pipe` has none), and hides the line ends up to the one closing it.
    if (!r.unclosed) {
      if (r.quote < from) r.quote = next(text, '"', from);
      if (r.quote < newline) {
        quoted = r.quote === r.end || text[r.quote - 1] === sep;
        from = r.quote + 1;
        continue;
      }
    }
    if (r.count === r.at.length) [r.at, r.line] = [grown(r.at), grown(r.line)];
    r.at[r.count] = r.end;
    r.line[r.count] = r.endLine;
    r.count++;
    r.end = from = newline + 1;
    r.endLine = ++line;
    r.done = r.end >= text.length;
    newline = next(text, "\n", from);
  }
  r.now = { from, newline, line, quoted };
}

/** The cells of record `i`, `max` at most: the last then holds the rest as it is written, separators in. */
export function cells(r: Records, i: number, max = MAX_COLUMNS): string[] {
  const { text, sep } = r;
  const from = r.at[i];
  let to = Math.min(i + 1 < r.count ? r.at[i + 1] : r.end, text.length);
  if (text[to - 1] === "\n" && to > from) to -= text[to - 2] === "\r" && to - 1 > from ? 2 : 1;
  // Cut from the record, not the text: a search for a separator that is not there stops at its end.
  const rec = text.slice(from, to);
  const plain = !!r.unclosed && i >= r.unclosed.record;
  const out: string[] = [];
  for (let at = 0; ; ) {
    let value = "";
    let rest = at;
    if (!plain && rec[at] === '"') {
      const close = closing(rec, at);
      value = rec.slice(at + 1, close).replaceAll('""', '"');
      rest = close + 1;
    }
    const end = next(rec, sep, rest);
    // Text after the closing quote (`"a"b`) stays, after the quoted part.
    value += rec.slice(rest, end);
    if (end >= rec.length) return out.push(value), out;
    if (out.length === max - 1) return out.push(rec.slice(at)), out;
    out.push(value);
    at = end + 1;
  }
}

/** The separator of a file with no `.tsv` ending: the one that cuts most of the first 10 records alike, in two or more. */
export function separator(text: string): string {
  let best = ",";
  let most = 0;
  for (const sep of [",", ";", "\t", "|"]) {
    // Ten records of a table are within this; a longer first record is cut, and the comma stands.
    const r = records(text.slice(0, 65_536), sep);
    while (!r.done && r.count < 10) scan(r, 1);
    const counts = new Map<number, number>();
    for (let i = 0; i < r.count; i++) {
      const n = cells(r, i).length;
      if (n > 1) counts.set(n, (counts.get(n) ?? 0) + 1);
    }
    const alike = Math.max(0, ...counts.values());
    if (alike > r.count / 2 && alike > most) [best, most] = [sep, alike];
  }
  return best;
}

export interface Column {
  title: string;
  /** The longest text of its first cells. */
  letters: number;
  /** Its first cells are all numbers. */
  number: boolean;
}
/** A number, for a cell already trimmed: spaces allowed at two places in a row would be tried in every split of a long run. */
export const NUMBER = /^[-+]?\d+([.,]\d+)*\s*%?$/;

/** The columns, from the records found: the first record's cells are the titles, an empty one is `Column 3`. */
export function columns(r: Records): Column[] {
  const looked = Math.min(r.count, LOOKED_AT);
  const out: Column[] = [];
  const blank = new Set<number>();
  for (let i = 0; i < looked; i++) {
    const row = cells(r, i);
    for (let c = 0; c < row.length; c++) {
      if (!out[c]) {
        const title = (i === 0 && row[c].trim()) || `Column ${c + 1}`;
        out[c] = { title, letters: title.length, number: true };
        blank.add(c);
      }
      if (i === 0 || i > SAMPLED) continue;
      out[c].letters = Math.max(out[c].letters, row[c].length);
      const cell = row[c].trim();
      if (!cell) continue;
      blank.delete(c);
      if (!NUMBER.test(cell)) out[c].number = false;
    }
  }
  for (const c of blank) out[c].number = false;
  return out;
}

/** The record that holds line `line` of the file, or -1; the last one found so far for a line further on. */
export function recordAt(r: Records, line: number): number {
  let low = 0;
  let high = r.count;
  while (low < high) {
    const mid = (low + high) >> 1;
    if (r.line[mid] <= line) low = mid + 1;
    else high = mid;
  }
  return low - 1;
}
