// Syntax colours the Files view adds over nsh's highlighter, as Editor decorations with a `token`.
// JSON: nsh colours a key as any string; a key gets the attribute colour here, so keys and values differ.

/** Files read as JSON: `.json`, `.jsonc`, `.json5`, and the JSON files named otherwise. */
export const isJson = (path: string) => /\.(json|jsonc|json5|code-workspace|webmanifest)$/i.test(path) || /(^|[\\/])\.(babelrc|eslintrc|prettierrc)$/i.test(path);

/** Past this many characters a JSON file keeps nsh's colours only: the scan runs on every change of the text. */
export const JSON_KEYS_CAP = 200 * 1024;

export interface Span {
  /** The line, from 0. */
  line: number;
  /** UTF-16 columns in the line, `end` not included. */
  start: number;
  end: number;
}

/**
 * Each key of `text`, quotes included: a string followed on its line by `:`. Comments (`//`, `/* *\/`) are skipped,
 * as JSONC has them. shortcut: a key whose `:` is on the next line, and JSON5's unquoted keys, are not found; a real
 * parse if that matters.
 */
export function jsonKeys(text: string): Span[] {
  const out: Span[] = [];
  const n = text.length;
  if (n > JSON_KEYS_CAP) return out;
  let line = 0;
  let from = 0;
  let i = 0;
  while (i < n) {
    const c = text[i];
    if (c === "\n") {
      line++;
      from = ++i;
    } else if (c === "/" && text[i + 1] === "/") {
      while (i < n && text[i] !== "\n") i++;
    } else if (c === "/" && text[i + 1] === "*") {
      i += 2;
      while (i < n && !(text[i] === "*" && text[i + 1] === "/")) {
        if (text[i] === "\n") {
          line++;
          from = i + 1;
        }
        i++;
      }
      i += 2;
    } else if (c === '"' || c === "'") {
      const start = i++;
      while (i < n && text[i] !== c && text[i] !== "\n") i += text[i] === "\\" ? 2 : 1;
      if (text[i] !== c) continue; // not closed on its line
      const end = ++i;
      let j = end;
      while (text[j] === " " || text[j] === "\t") j++;
      if (text[j] === ":") out.push({ line, start: start - from, end: end - from });
    } else i++;
  }
  return out;
}

/** The Editor decorations that colour `text`'s JSON keys as attributes. */
export const jsonKeyDecorations = (text: string) =>
  jsonKeys(text).map((k) => ({ range: { start: { line: k.line, column: k.start }, end: { line: k.line, column: k.end } }, token: "attr" }));
