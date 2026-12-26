/**
 * Diff lines for `<orr-diff>`: parsed from unified diff text, or computed from the two sides of a
 * file (line LCS, from the desktop app's session-changes). `a` is the old line number, `b` the new one.
 */

export type DiffLineKind = "add" | "del" | "ctx" | "hunk";

export interface DiffLine {
  t: DiffLineKind;
  /** Old-side line number (del, ctx). */
  a?: number;
  /** New-side line number (add, ctx). */
  b?: number;
  text: string;
}

/** Same diff lines (kind, numbers, text), whatever the array's identity. */
export function sameLines(a: readonly DiffLine[], b: readonly DiffLine[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const x = a[i]!;
    const y = b[i]!;
    if (x !== y && (x.t !== y.t || x.a !== y.a || x.b !== y.b || x.text !== y.text)) return false;
  }
  return true;
}

/** Unified diff text → lines (`---` / `+++` / `diff` / `index` headers dropped; the `+++` path is the file). */
export function parseUnified(text: string): { lines: DiffLine[]; file: string } {
  const out: DiffLine[] = [];
  let a = 0;
  let b = 0;
  let file = "";
  for (const l of text.replace(/\r/g, "").split("\n")) {
    if (l.startsWith("+++ ")) {
      file = l.slice(4).replace(/^b\//, "");
      continue;
    }
    if (l.startsWith("--- ") || l.startsWith("diff ") || l.startsWith("index ")) continue;
    const m = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(l);
    if (m) {
      a = +m[1]!;
      b = +m[2]!;
      out.push({ t: "hunk", text: l });
      continue;
    }
    if (l.startsWith("+")) out.push({ t: "add", b: b++, text: l.slice(1) });
    else if (l.startsWith("-")) out.push({ t: "del", a: a++, text: l.slice(1) });
    else if (l.startsWith("\\")) continue;
    else if (out.length || l) out.push({ t: "ctx", a: a++, b: b++, text: l.startsWith(" ") ? l.slice(1) : l });
  }
  while (out.length && out[out.length - 1]!.t === "ctx" && !out[out.length - 1]!.text) out.pop();
  return { lines: out, file };
}

const splitLines = (t: string) => (t === "" ? [] : t.replace(/\r\n/g, "\n").replace(/\n$/, "").split("\n"));

/** Every line of the file, old → new, as ctx / del / add (removals before additions). Past `limit` cells the whole file is one replace. */
export function fileLines(before: string, after: string, limit = 4_000_000): DiffLine[] {
  const a = splitLines(before);
  const b = splitLines(after);
  const out: DiffLine[] = [];
  if (a.length * b.length > limit) {
    a.forEach((text, i) => out.push({ t: "del", a: i + 1, text }));
    b.forEach((text, j) => out.push({ t: "add", b: j + 1, text }));
    return out;
  }
  const w = b.length + 1;
  const L = new Uint32Array((a.length + 1) * w);
  for (let i = a.length - 1; i >= 0; i -= 1)
    for (let j = b.length - 1; j >= 0; j -= 1) L[i * w + j] = a[i] === b[j] ? L[(i + 1) * w + j + 1]! + 1 : Math.max(L[(i + 1) * w + j]!, L[i * w + j + 1]!);
  let i = 0;
  let j = 0;
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) out.push({ t: "ctx", a: ++i, b: ++j, text: a[i - 1]! });
    else if (i < a.length && (j >= b.length || L[(i + 1) * w + j]! >= L[i * w + j + 1]!)) out.push({ t: "del", a: ++i, text: a[i - 1]! });
    else out.push({ t: "add", b: ++j, text: b[j - 1]! });
  }
  return out;
}

/** The hunks of `before` → `after`: `context` lines around each change, every hunk opened by its `@@` line. */
export function diffLines(before: string, after: string, context = 3): DiffLine[] {
  return hunks(fileLines(before, after), context);
}

/** Whole-file lines (no hunk rows) cut into hunks with `context` lines around each change. */
export function hunks(all: readonly DiffLine[], context = 3): DiffLine[] {
  const ops = all.filter((l) => l.t !== "hunk");
  const out: DiffLine[] = [];
  let k = 0;
  while (k < ops.length) {
    if (ops[k]!.t === "ctx") {
      k += 1;
      continue;
    }
    const start = Math.max(0, k - context);
    let end = k;
    let quiet = 0;
    for (let m = k; m < ops.length; m += 1) {
      if (ops[m]!.t === "ctx") {
        quiet += 1;
        if (quiet > context * 2) break;
      } else {
        quiet = 0;
        end = m;
      }
    }
    const stop = Math.min(ops.length, end + context + 1);
    const slice = ops.slice(start, stop);
    const oldN = slice.filter((x) => x.t !== "add").length;
    const newN = slice.filter((x) => x.t !== "del").length;
    // the first old / new line the hunk touches: the previous line's number + 1
    const before = ops.slice(0, start);
    const lastA = [...before].reverse().find((x) => x.a !== undefined)?.a ?? 0;
    const lastB = [...before].reverse().find((x) => x.b !== undefined)?.b ?? 0;
    out.push({ t: "hunk", text: `@@ -${oldN ? lastA + 1 : lastA},${oldN} +${newN ? lastB + 1 : lastB},${newN} @@` });
    out.push(...slice);
    k = stop;
  }
  return out;
}

/** Index of the first line of each change (a run of add / del lines). */
export function changeStarts(lines: readonly DiffLine[]): number[] {
  const out: number[] = [];
  lines.forEach((l, i) => {
    const ch = l.t === "add" || l.t === "del";
    const prev = lines[i - 1];
    if (ch && !(prev && (prev.t === "add" || prev.t === "del"))) out.push(i);
  });
  return out;
}

/** The [first, last] line indexes of the change that starts at `start`. */
export function changeRange(lines: readonly DiffLine[], start: number): [number, number] {
  let end = start;
  while (end + 1 < lines.length && (lines[end + 1]!.t === "add" || lines[end + 1]!.t === "del")) end++;
  return [start, end];
}

/** A rendered row: a line (with its index in `lines`) or a fold of `n` unchanged lines starting at `fold`. */
export type DiffBlock = { line: DiffLine; i: number } | { fold: number; n: number };

/**
 * Folds long unchanged runs to `context` lines on each side (none at a hunk or file edge), unless
 * the run is open (`open` holds its first index) or `whole` is set.
 */
export function foldBlocks(lines: readonly DiffLine[], context = 3, open: ReadonlySet<number> = new Set(), whole = false): DiffBlock[] {
  if (whole) return lines.map((line, i) => ({ line, i }));
  const out: DiffBlock[] = [];
  let i = 0;
  while (i < lines.length) {
    if (lines[i]!.t !== "ctx") {
      out.push({ line: lines[i]!, i });
      i++;
      continue;
    }
    let j = i;
    while (j < lines.length && lines[j]!.t === "ctx") j++;
    const run = j - i;
    const startEdge = i === 0 || lines[i - 1]!.t === "hunk";
    const endEdge = j === lines.length || lines[j]!.t === "hunk";
    const head = startEdge ? 0 : context;
    const tail = endEdge ? 0 : context;
    if (run > head + tail + 2 && !open.has(i)) {
      for (let k = i; k < i + head; k++) out.push({ line: lines[k]!, i: k });
      out.push({ fold: i, n: run - head - tail });
      for (let k = j - tail; k < j; k++) out.push({ line: lines[k]!, i: k });
    } else for (let k = i; k < j; k++) out.push({ line: lines[k]!, i: k });
    i = j;
  }
  return out;
}

/** The +/− counts of a diff. */
export function diffStat(lines: readonly DiffLine[]): { add: number; del: number } {
  let add = 0;
  let del = 0;
  for (const l of lines) {
    if (l.t === "add") add++;
    else if (l.t === "del") del++;
  }
  return { add, del };
}
