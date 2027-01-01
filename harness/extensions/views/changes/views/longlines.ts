// Lines over `LONG_LINE`, such as a build's JSON on one line, cut to what changed in them: a changed word half a million
// characters to the right is out of sight, and nsh's diff has no scroll sideways a view can set. The diff is drawn from
// these texts and compared by nsh as any other, so its words are marked too. It runs on the view's thread, in an
// interpreter: texts are compared by slices, never a character at a time.

import { grouped, LONG_LINE } from "./changes";

/** Kept on each side of a change: enough for the key a value belongs to. */
const AROUND = 60;
/** Kept of the start of a changed part, or of a line that is new, gone or the same. */
const START = 300;
/** A cut hides at least this many characters: less is shorter than the words that say it. */
const LEAST = 40;
/** The changes told apart in one line; what is after the last is one part. */
const MOST = 10;
/** What the two sides must have in common to go on as the same text, and how far that is looked for after a change. */
const PROBE = 32;
const REACH = 2_000;
/** The lines of the other side a changed line is looked for in. */
const NEAR = 32;

/** The first `n` of `end` characters for which `same` holds, by halves from 4,096 at a time. */
function stretch(end: number, same: (from: number, to: number) => boolean): number {
  let n = 0;
  for (let step = 4096; step >= 1 && n < end; ) {
    const to = Math.min(n + step, end);
    if (same(n, to)) n = to;
    else step >>= 1;
  }
  return n;
}
/** How many characters are the same after `i` of `a` and `j` of `b`, `end` at most; and before them. */
const ahead = (a: string, i: number, b: string, j: number, end: number) => stretch(end, (from, to) => a.slice(i + from, i + to) === b.slice(j + from, j + to));
const behind = (a: string, i: number, b: string, j: number, end: number) => stretch(end, (from, to) => a.slice(i - to, i - from) === b.slice(j - to, j - from));

/** One change of a line: characters `a[0]` to `a[1]` of the old one are `b[0]` to `b[1]` of the new one. */
type Part = { a: [number, number]; b: [number, number] };

/** Where two different lines differ, in order. Between two parts the text is the same; inside one it may be here and there. */
function partsOf(a: string, b: string): Part[] {
  const least = Math.min(a.length, b.length);
  let i = ahead(a, 0, b, 0, least);
  let j = i;
  const tail = behind(a, a.length, b, b.length, least - i);
  const [aEnd, bEnd] = [a.length - tail, b.length - tail];
  const out: Part[] = [];
  while (out.length < MOST - 1 && (i < aEnd || j < bEnd)) {
    const near = a.slice(i, Math.min(aEnd, i + REACH));
    let met: [number, number] | undefined;
    for (let k = 0; !met && k < REACH && j + k + PROBE <= bEnd; k += PROBE) {
      const probe = b.slice(j + k, j + k + PROBE);
      // The one nearest the same distance: a text that repeats has many.
      const [up, down] = [near.lastIndexOf(probe, k), near.indexOf(probe, k)];
      const n = up < 0 || (down >= 0 && down - k < k - up) ? down : up;
      if (n < 0) continue;
      const back = behind(a, i + n, b, j + k, Math.min(n, k));
      met = [i + n - back, j + k - back];
    }
    if (!met) break;
    out.push({ a: [i, met[0]], b: [j, met[1]] });
    const n = ahead(a, met[0], b, met[1], Math.min(aEnd - met[0], bEnd - met[1]));
    [i, j] = [met[0] + n, met[1] + n];
  }
  if (i < aEnd || j < bEnd) out.push({ a: [i, aEnd], b: [j, bEnd] });
  return out;
}

/** `at`, or the character before it when that splits a pair (an emoji's two halves). */
const whole = (t: string, at: number) => (/[\uDC00-\uDFFF]/.test(t.charAt(at)) && /[\uD800-\uDBFF]/.test(t.charAt(at - 1)) ? at - 1 : at);
/** Characters `from` to `to` of `t`: the first `head`, the last `tail`, and how many `what` are left out between them. */
function cut(t: string, from: number, to: number, head: number, tail: number, what: string): string {
  if (to - from < head + tail + LEAST) return t.slice(from, to);
  const [x, y] = [whole(t, from + head), whole(t, to - tail)];
  return `${t.slice(from, x)}… ${grouped(y - x)} ${what} …${t.slice(y, to)}`;
}
/** One side of a changed line: its parts, what is around them, and the rest as counts. */
function excerpt(t: string, parts: [number, number][]): string {
  let out = "";
  let at = 0;
  for (const [i, [from, to]] of parts.entries()) {
    out += cut(t, at, from, i ? AROUND : 0, AROUND, "unchanged characters") + cut(t, from, to, START, AROUND, "characters with changes");
    at = to;
  }
  return out + cut(t, at, t.length, AROUND, 0, "unchanged characters");
}

/** How much of `a` is found in `b`: 0 to 4 of its pieces. */
const alike = (a: string, b: string) => [1, 2, 3, 4].filter((k) => b.includes(a.substr(Math.floor((k * a.length) / 5), PROBE))).length;

/**
 * The old and the new lines with every long one cut. As many lines as before, and a line that was the same on both sides
 * still is, one that was not still is not: the diff has the same rows, numbers and places for comments.
 */
function cutLines(a: string[], b: string[]): [string[], string[]] {
  // Half a long line too: one that grew past the limit is compared with what it was.
  const some = (lines: string[]) => lines.filter((l) => l.length > LONG_LINE / 2);
  const [inA, inB] = [new Set(some(a)), new Set(some(b))];
  const changed = (lines: string[], there: Set<string>) => lines.flatMap((l, i) => (l.length > LONG_LINE / 2 && !there.has(l) ? [i] : []));
  const [olds, news] = [changed(a, inB), changed(b, inA)];
  const [left, taken] = [[] as number[], new Map<number, number>()];
  let next = 0;
  for (const i of olds) {
    let [best, at] = [1, -1];
    for (let n = next; n < news.length && n < next + NEAR && best < 4; n++) {
      const like = alike(a[i], b[news[n]]);
      if (like > best) [best, at] = [like, n];
    }
    if (at < 0) left.push(i);
    else {
      taken.set(news[at], i);
      next = at + 1;
    }
  }
  // As many without a like on each side: a file made anew. In order.
  const rest = news.filter((n) => !taken.has(n));
  if (rest.length === left.length) rest.forEach((n, k) => taken.set(n, left[k]));
  // The words tell a line that is gone from a new one of the same start and length.
  const starts = (lines: string[], there: Set<string>, alone: string) =>
    lines.map((l) => (l.length > LONG_LINE ? cut(l, 0, l.length, START, 0, `more characters${there.has(l) ? "" : alone}`) : l));
  const [outA, outB] = [starts(a, inB, ", removed"), starts(b, inA, ", added")];
  for (const [n, o] of taken) {
    if (Math.max(a[o].length, b[n].length) <= LONG_LINE) continue;
    const parts = partsOf(a[o], b[n]);
    outA[o] = excerpt(a[o], parts.map((p) => p.a));
    outB[n] = excerpt(b[n], parts.map((p) => p.b));
  }
  return [outA, outB];
}

/** The two texts of a change with their long lines cut to what changed in them. */
export function cutTexts(was: string, now: string): { old: string; new: string } {
  const [a, b] = cutLines(was.split("\n"), now.split("\n"));
  return { old: a.join("\n"), new: b.join("\n") };
}

/** The same for git's patch: a run of removed lines is compared with the added ones after it. */
export function cutPatch(patch: string): { patch: string } {
  const lines = patch.split("\n");
  let [olds, news] = [[] as number[], [] as number[]];
  const text = (at: number[]) => at.map((i) => lines[i].slice(1));
  const flush = () => {
    const [a, b] = cutLines(text(olds), text(news));
    olds.forEach((i, k) => (lines[i] = `-${a[k]}`));
    news.forEach((i, k) => (lines[i] = `+${b[k]}`));
    [olds, news] = [[], []];
  };
  lines.forEach((l, i) => {
    if (l[0] === "-") olds.push(i);
    else if (l[0] === "+") news.push(i);
    // `\ No newline at end of file` stands between the two.
    else if (l[0] !== "\\") {
      if (olds.length || news.length) flush();
      if (l.length > LONG_LINE) lines[i] = cut(l, 0, l.length, START, 0, "more characters");
    }
  });
  if (olds.length || news.length) flush();
  return { patch: lines.join("\n") };
}
