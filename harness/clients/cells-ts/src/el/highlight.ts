/**
 * Syntax colours for a fenced code block, one line at a time — port of `el/highlight.rs`.
 *
 * A tokenizer, not a parser: keywords, strings, comments and numbers, by a
 * table per language. Each line starts from a small carried state (inside a
 * block comment, inside a string still open), so a streaming answer is
 * coloured as it arrives. Both libraries run the same cases:
 * `harness/clients/conformance/highlight.json`.
 */

import { type Line, t } from "../cells";

type Kind = "plain" | "keyword" | "str" | "comment" | "number";

// Mono has no hue: weight and faintness carry what the colour would.
function cls(k: Kind, m: boolean): string {
  switch (k) {
    case "plain":
      return "i";
    case "keyword":
      return m ? "b" : "ck";
    case "str":
      return m ? "i" : "cs";
    case "comment":
      return m ? "d it" : "cc";
    case "number":
      return m ? "i" : "cn";
  }
}

/** Where a line starts: inside a block comment or a string the line before left open. */
export type HlState = { kind: Kind; close: string; esc: boolean } | null;

/** A string form: opener, closer, whether it runs on past the line's end, whether `\` escapes. */
type Str = [string, string, boolean, boolean];

interface Lang {
  keywords: readonly string[];
  line: readonly string[];
  block: [string, string] | null;
  strings: readonly Str[];
  /** Rust's raw strings (`r#"…"#`) and char literals (`'x'`, never a lifetime). */
  rust: boolean;
}

const DQ: Str = ['"', '"', false, true];
const SQ: Str = ["'", "'", false, true];
const C: [string, string] = ["/*", "*/"];

const RUST: Lang = {
  keywords: [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
    "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
    "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
    "true", "type", "unsafe", "use", "where", "while",
  ],
  line: ["//"],
  block: C,
  strings: [['"', '"', true, true]],
  rust: true,
};

const JS: Lang = {
  keywords: [
    "abstract", "as", "async", "await", "break", "case", "catch", "class", "const",
    "continue", "debugger", "default", "delete", "do", "else", "enum", "export", "extends",
    "false", "finally", "for", "from", "function", "if", "implements", "import", "in",
    "instanceof", "interface", "let", "new", "null", "of", "private", "protected", "public",
    "readonly", "return", "static", "super", "switch", "this", "throw", "true", "try", "type",
    "typeof", "undefined", "var", "void", "while", "yield",
  ],
  line: ["//"],
  block: C,
  strings: [DQ, SQ, ["`", "`", true, true]],
  rust: false,
};

const PY: Lang = {
  keywords: [
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class",
    "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global",
    "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return",
    "try", "while", "with", "yield",
  ],
  line: ["#"],
  block: null,
  strings: [['"""', '"""', true, true], ["'''", "'''", true, true], DQ, SQ],
  rust: false,
};

const GO: Lang = {
  keywords: [
    "break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough",
    "false", "for", "func", "go", "goto", "if", "import", "interface", "map", "nil",
    "package", "range", "return", "select", "struct", "switch", "true", "type", "var",
  ],
  line: ["//"],
  block: C,
  strings: [DQ, ["`", "`", true, false]],
  rust: false,
};

const JSON_: Lang = { keywords: ["true", "false", "null"], line: [], block: null, strings: [DQ], rust: false };

const TOML: Lang = {
  keywords: ["true", "false"],
  line: ["#"],
  block: null,
  strings: [['"""', '"""', true, true], ["'''", "'''", true, false], DQ, ["'", "'", false, false]],
  rust: false,
};

const YAML: Lang = {
  keywords: ["true", "false", "null", "yes", "no"],
  line: ["#"],
  block: null,
  strings: [DQ, ["'", "'", false, false]],
  rust: false,
};

const BASH: Lang = {
  keywords: [
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
    "function", "in", "return", "local", "export", "break", "continue",
  ],
  line: ["#"],
  block: null,
  strings: [DQ, ["'", "'", false, false]],
  rust: false,
};

// Only `"`: an apostrophe in prose is not a string.
const HTML: Lang = { keywords: [], line: [], block: ["<!--", "-->"], strings: [['"', '"', false, false]], rust: false };

const CSS: Lang = { keywords: [], line: [], block: C, strings: [DQ, SQ], rust: false };

// A Map, so a tag such as `constructor` never finds an Object prototype member.
const LANGS = new Map<string, Lang>(Object.entries({
  rust: RUST, rs: RUST,
  typescript: JS, ts: JS, tsx: JS, javascript: JS, js: JS, jsx: JS, mjs: JS, cjs: JS,
  python: PY, py: PY,
  go: GO, golang: GO,
  json: JSON_,
  toml: TOML,
  yaml: YAML, yml: YAML,
  bash: BASH, sh: BASH, shell: BASH, zsh: BASH,
  html: HTML, htm: HTML, xml: HTML, svg: HTML,
  css: CSS,
}));

/** The fence tag's first word, lowercased: `rust,ignore` and `ts title=x` are `rust` and `ts`. */
function name(tag: string): string {
  return (tag.split(/[\s,{]/)[0] ?? "").toLowerCase();
}

/** Where `close` ends, scanning from `from` (`\` skips one when `esc`); the line's end if it never does. */
function closeAt(s: string, from: number, close: string, esc: boolean): [number, boolean] {
  let j = from;
  while (j < s.length) {
    if (esc && s.charCodeAt(j) === 92) {
      j += 2;
      continue;
    }
    if (s.startsWith(close, j)) return [j + close.length, true];
    j += 1;
  }
  return [s.length, false];
}

/** A Rust char literal at `i` (`'x'`, `'\n'`, `'\u{41}'`): its length; `null` for a lifetime. */
function charLit(s: string, i: number): number | null {
  if (s.charCodeAt(i + 1) === 92) {
    // As Rust's `get(3..)`: the escaped character is one ASCII byte, or this is no char literal.
    if (i + 3 > s.length || s.charCodeAt(i + 2) > 127) return null;
    const e = s.indexOf("'", i + 3);
    return e < 0 ? null : e - i + 1;
  }
  const cp = s.codePointAt(i + 1);
  if (cp === undefined) return null;
  const w = cp > 0xffff ? 2 : 1;
  return s.charCodeAt(i + 1 + w) === 39 ? w + 2 : null;
}

const isWord = (c: number): boolean => (c >= 48 && c <= 57) || (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || c === 95;
const isAlpha = (c: number): boolean => (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || c === 95;
const isDigit = (c: number): boolean => c >= 48 && c <= 57;
// Rust's `is_ascii_whitespace`: space, tab, LF, FF, CR.
const isSpace = (c: number): boolean => c === 32 || c === 9 || c === 10 || c === 12 || c === 13;

/**
 * One line of a fence tagged `tag`, from `state`: its runs, and the state the next line starts in.
 * An unknown tag is today's single run, unchanged.
 */
export function highlight(tag: string, line: string, state: HlState, m: boolean): [Line, HlState] {
  const nm = name(tag);
  if (nm === "diff" || nm === "patch") {
    // The diff element's own classes; the sign itself stays, so no colour is the only signal.
    const c = line.startsWith("@@") ? "ch" : line.startsWith("+") ? "addb" : line.startsWith("-") ? "delb" : "i";
    return [[t(line, c)], null];
  }
  const l = LANGS.get(nm);
  if (l === undefined) return [[t(line, "i")], null];
  const n = line.length;
  const o: Line = [];
  const put = (a: number, z: number, k: Kind) => {
    if (z <= a) return;
    const c = cls(k, m);
    const last = o[o.length - 1];
    if (last !== undefined && last.k === "t" && last.cls === c) last.text += line.slice(a, z);
    else o.push(t(line.slice(a, z), c));
  };
  let st: HlState = null;
  let i = 0;
  if (state !== null) {
    const [end, closed] = closeAt(line, 0, state.close, state.esc);
    put(0, end, state.kind);
    i = end;
    if (!closed) st = state;
  }
  scan: while (i < n) {
    const c = line.charCodeAt(i);
    // `#` opens a comment only at the start or after a space: `$#`, `a#b` stay as written.
    for (const mk of l.line) {
      if (line.startsWith(mk, i) && (mk !== "#" || i === 0 || isSpace(line.charCodeAt(i - 1)))) {
        put(i, n, "comment");
        break scan;
      }
    }
    if (l.block !== null && line.startsWith(l.block[0], i)) {
      const [end, closed] = closeAt(line, i + l.block[0].length, l.block[1], false);
      put(i, end, "comment");
      if (!closed) st = { kind: "comment", close: l.block[1], esc: false };
      i = end;
      continue;
    }
    if (l.rust) {
      const p = line.startsWith("br", i) ? 2 : c === 114 ? 1 : 0;
      let hashes = 0;
      while (line.charCodeAt(i + p + hashes) === 35) hashes += 1;
      if (p > 0 && line.charCodeAt(i + p + hashes) === 34) {
        const close = `"${"#".repeat(hashes)}`;
        const [end, closed] = closeAt(line, i + p + hashes + 1, close, false);
        put(i, end, "str");
        if (!closed) st = { kind: "str", close, esc: false };
        i = end;
        continue;
      }
      if (c === 39) {
        const len = charLit(line, i);
        if (len !== null) {
          put(i, i + len, "str");
          i += len;
          continue;
        }
      }
    }
    const s = l.strings.find((x) => line.startsWith(x[0], i));
    if (s !== undefined) {
      const [open, close, multi, esc] = s;
      const [end, closed] = closeAt(line, i + open.length, close, esc);
      put(i, end, "str");
      if (!closed && multi) st = { kind: "str", close, esc };
      i = end;
      continue;
    }
    if (isAlpha(c)) {
      let j = i;
      while (j < n && isWord(line.charCodeAt(j))) j += 1;
      put(i, j, l.keywords.includes(line.slice(i, j)) ? "keyword" : "plain");
      i = j;
      continue;
    }
    if (isDigit(c)) {
      let j = i;
      while (j < n && (isWord(line.charCodeAt(j)) || (line.charCodeAt(j) === 46 && isDigit(line.charCodeAt(j + 1))))) j += 1;
      put(i, j, "number");
      i = j;
      continue;
    }
    put(i, i + 1, "plain");
    i += 1;
  }
  if (o.length === 0) o.push(t("", "i"));
  return [o, st];
}
