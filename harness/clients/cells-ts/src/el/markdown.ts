/**
 * Streaming markdown as rows — port of `el/markdown.rs`.
 *
 * A line is final once its newline arrives: nothing drawn above the last line
 * ever changes. A half-open fence is code at once. The markup is formatted,
 * not shown: headings lose their `#`, emphasis is styled, lists nest.
 */

import { type Col, type Line, type TRow, chars, fit, g, t, table } from "../cells";
import { type HlState, highlight } from "./highlight";

function withCls(base: string, extra: string): string {
  return `${base} ${extra}`.trim();
}

/** The closing `mark` after an opener of the same length, for a span that neither starts nor ends on a space. */
function span(rest: string, mark: string): string | null {
  if (!rest.startsWith(mark)) return null;
  const body = rest.slice(mark.length);
  if (body.startsWith(" ") || body.startsWith(mark[0])) return null;
  const end = body.indexOf(mark);
  if (end < 0) return null;
  const inner = body.slice(0, end);
  return inner !== "" && !inner.endsWith(" ") ? inner : null;
}

const alnum = (c: string | undefined): boolean => c !== undefined && /[\p{L}\p{N}]/u.test(c);

const EMPHASIS: [string, string][] = [
  ["***", "b it"],
  ["**", "b"],
  ["__", "b"],
  ["~~", "st d"],
  ["*", "it"],
  ["_", "it"],
];

function inline(text: string, base: string, code: string, link: number | null, links: { n: number }, w: number): Line {
  const o: Line = [];
  let buf = "";
  const flush = () => {
    if (buf !== "") {
      o.push(t(buf, base));
      buf = "";
    }
  };
  // A UTF-16 offset and a slice: joining the rest per character was quadratic in a line.
  let i = 0;
  while (i < text.length) {
    const rest = text.slice(i);
    const ch = String.fromCodePoint(text.codePointAt(i)!);
    const prevWord = i > 0 && alnum(Array.from(text.slice(Math.max(i - 2, 0), i)).pop());
    // Emphasis, longest marker first; `_` only at a word's edge, so
    // snake_case stays as written.
    let found: [number, string, string] | null = null;
    for (const [mark, extra] of EMPHASIS) {
      if (mark.startsWith("_") && prevWord) continue;
      const inner = span(rest, mark);
      if (inner === null) continue;
      const cp = rest.codePointAt(mark.length * 2 + inner.length);
      const after = cp === undefined ? undefined : String.fromCodePoint(cp);
      if (mark.startsWith("_") && alnum(after)) continue;
      found = [mark.length, inner, extra];
      break;
    }
    if (found !== null) {
      const [n, inner, extra] = found;
      flush();
      o.push(...inline(inner, withCls(base, extra), code, link, links, w));
      i += n * 2 + inner.length;
      continue;
    }
    if (ch === "`") {
      const end = rest.slice(1).indexOf("`");
      if (end >= 0) {
        flush();
        const inner = rest.slice(1, end + 1);
        o.push(t(inner, code));
        i += inner.length + 2;
        continue;
      }
    }
    if (ch === "[") {
      const close = rest.indexOf("](");
      if (close >= 0) {
        const end = rest.slice(close).indexOf(")");
        if (end >= 0) {
          flush();
          const label = rest.slice(1, close);
          const url = rest.slice(close + 2, close + end);
          const focused = link === links.n;
          links.n += 1;
          o.push(t(label, focused ? "u b sel" : "u ac"));
          const shown = trimStartAll(trimStartAll(url, "https://"), "http://");
          o.push(t(w >= 60 ? ` (${shown})` : "", "d"));
          i += close + end + 1;
          continue;
        }
      }
    }
    buf += ch;
    i += ch.length;
  }
  flush();
  return o;
}

/** Rust's `trim_start_matches` for a string pattern: every leading repeat. */
function trimStartAll(s: string, p: string): string {
  while (p !== "" && s.startsWith(p)) s = s.slice(p.length);
  return s;
}

/** Rust's `trim_matches('|')`. */
function trimPipes(s: string): string {
  let a = 0;
  let b = s.length;
  while (a < b && s[a] === "|") a++;
  while (b > a && s[b - 1] === "|") b--;
  return s.slice(a, b);
}

function cells(line: string): string[] {
  return trimPipes(line.trim())
    .split("|")
    .map((c) => c.trim());
}

/** Markdown source as rows at `w` columns. */
export function render(src: string, w: number, m: boolean, streaming: boolean, link: number | null): Line[] {
  const code = m ? "i" : "code";
  let o: Line[] = [];
  const links = { n: 0 };
  const lines = src.split("\n");
  let i = 0;
  let fence: string | null = null;
  let hs: HlState = null;
  while (i < lines.length) {
    const raw = lines[i];
    const last = i + 1 === lines.length;
    if (fence !== null) {
      if (raw.trimStart().startsWith("```")) {
        o.push([t("└", "dd")]);
        fence = null;
        hs = null;
      } else {
        const [coloured, next] = highlight(fence, raw, hs, m);
        hs = next;
        o.push([t("│ ", "dd"), ...coloured]);
      }
      i += 1;
      continue;
    }
    if (raw.trimStart().startsWith("```")) {
      const lang = raw.trimStart().slice(3);
      o.push([t("┌ ", "dd"), t(lang.trim(), "d")]);
      fence = lang.trim();
      i += 1;
      continue;
    }
    if (raw.trimStart().startsWith("|")) {
      const rows: string[] = [];
      while (i < lines.length && lines[i].trimStart().startsWith("|")) {
        rows.push(lines[i]);
        i += 1;
      }
      const parsed = rows.map(cells);
      const sep = parsed[1] !== undefined && parsed[1].every((c) => c !== "" && Array.from(c).every((ch) => ch === "-" || ch === ":"));
      const n = parsed[0].length;
      const even = parsed.every((r) => r.length === n);
      if (sep && even) {
        const cols: Col[] = parsed[0].map((h, j) => ({ h, w: Math.max(...parsed.map((r) => chars(r[j]))) }));
        const body: TRow[] = parsed.slice(2).map((r) => ({ c: r.map((c): [string, string | null] => [c, null]) }));
        o.push(...table(cols, body, w, {}));
      } else {
        for (const r of rows) o.push([t(r, "i")]);
        o.push(fit([g(m, "▲", "warn", "at"), t(" table has uneven rows; shown as text", "d")], w));
      }
      continue;
    }
    const trimmed = raw.trimStart();
    let level = 0;
    for (let n = 1; n <= 6; n++) {
      const h = "#".repeat(n);
      if (trimmed.startsWith(`${h} `) || trimmed === h) {
        level = n;
        break;
      }
    }
    const it = item(trimmed);
    if (level > 0) {
      const title = trimmed.slice(level).trim().replace(/#+$/, "").trimEnd();
      o.push(inline(title, level <= 3 ? "b ac" : "b", code, link, links, w));
      // The rule only under a finished line, so a streaming title does not
      // drag it along.
      if (level <= 2 && !(streaming && last)) {
        const n = Math.min(Math.max(chars(title), 1), Math.max(w, 1));
        o.push([level === 1 ? t("━".repeat(n), "ac") : t("─".repeat(n), "dd")]);
      }
    } else if (isBreak(trimmed)) {
      o.push([t("─".repeat(Math.max(w, 1)), "dd")]);
    } else if (trimmed.startsWith(">")) {
      let depth = 0;
      let rest = trimmed;
      while (rest.startsWith(">")) {
        depth += 1;
        rest = rest.slice(1).trimStart();
      }
      o.push([t("│ ".repeat(depth), "dd"), ...inline(rest, "d2 it", code, link, links, w)]);
    } else if (it !== null) {
      const [num, text] = it;
      const depth = Math.floor(indent(raw) / 2);
      const pad = "  ".repeat(depth);
      const l: Line = [num !== null ? t(`${pad}${num}. `, "ac") : t(`${pad}${["•", "◦", "▪"][depth % 3]} `, "ac")];
      let task: [boolean, string] | null = null;
      if (text.startsWith("[ ] ")) task = [false, text.slice(4)];
      else if (text.startsWith("[x] ") || text.startsWith("[X] ")) task = [true, text.slice(4)];
      if (task !== null) {
        const [done, r] = task;
        l.push(done ? g(m, "■", "x", "ok") : g(m, "□", " ", "d"), t(" ", ""));
        l.push(...inline(r, done ? "d st" : "i", code, link, links, w));
      } else {
        l.push(...inline(text, "i", code, link, links, w));
      }
      o.push(l);
    } else if (trimmed === "") {
      o.push([]);
    } else {
      o.push(inline(trimmed, "i", code, link, links, w));
    }
    i += 1;
  }
  if (streaming && o.length > 0) o[o.length - 1].push(t(" ", "cur"));
  o = o.map((l) => fit(l, w));
  return o;
}

/** A thematic break: three or more of one of `-*_`, spaces allowed. */
function isBreak(s: string): boolean {
  const x = s.replaceAll(" ", "");
  return x.length >= 3 && ["-", "*", "_"].some((m) => Array.from(x).every((c) => c === m));
}

/** The leading indent in columns, a tab counting four. */
function indent(raw: string): number {
  let n = 0;
  for (const c of raw) {
    if (c === " ") n += 1;
    else if (c === "\t") n += 4;
    else break;
  }
  return n;
}

/** A list item: its number (none for a bullet) and its text. */
function item(s: string): [string | null, string] | null {
  for (const p of ["- ", "* ", "+ "]) if (s.startsWith(p)) return [null, s.slice(2)];
  const d = /^([0-9]{1,9})[.)] /.exec(s);
  return d === null ? null : [d[1], s.slice(d[0].length)];
}
