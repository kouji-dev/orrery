/**
 * OrrSyntax, framework-free: the design system's tiny highlighter for js/ts, rust, json, toml, css and md.
 * A port of `OrrSyntax` in design/design-system/components/bundle.js (its syntax.js part); keep the two in step.
 *
 * Token kinds are `kw str num com fn type punc`, coloured by `--syn-*` (tokens.css) or the `.tk-*` classes
 * (components.css). `tokenize` returns plain data (never HTML), so a template can render it safely;
 * `highlight` returns an HTML string for callers that set innerHTML.
 */

export type SyntaxKind = 'kw' | 'str' | 'num' | 'com' | 'fn' | 'type' | 'punc';
export type SyntaxLang = 'ts' | 'rust' | 'json' | 'toml' | 'css' | 'md';
export interface SyntaxToken {
  text: string;
  /** null = plain text */
  kind: SyntaxKind | null;
}
/** One array of tokens per line. */
export type SyntaxLines = SyntaxToken[][];

export const SYNTAX_KINDS: readonly SyntaxKind[] = ['kw', 'str', 'num', 'com', 'fn', 'type', 'punc'];

const ALIAS: Record<string, SyntaxLang> = {
  js: 'ts', jsx: 'ts', mjs: 'ts', cjs: 'ts', ts: 'ts', tsx: 'ts', mts: 'ts', cts: 'ts', javascript: 'ts', typescript: 'ts',
  rs: 'rust', rust: 'rust', json: 'json', jsonc: 'json', json5: 'json', toml: 'toml', css: 'css', scss: 'css', less: 'css',
  md: 'md', markdown: 'md', mdx: 'md',
};

/** Normalise a file name, path, extension or language name to a language id, or null when unknown. */
export function lang(fileNameOrExt: string | null | undefined): SyntaxLang | null {
  if (!fileNameOrExt) return null;
  const ext = String(fileNameOrExt).toLowerCase().split('/').pop()!.split('.').pop()!;
  return ALIAS[ext] ?? null;
}

const words = (s: string): string => '\\b(?:' + s.trim().split(/\s+/).join('|') + ')\\b';
const TS_KW = words('break case catch class const continue debugger default delete do else enum export extends false finally for from function get if implements import in instanceof interface let new null of package private protected public readonly return set static super switch this throw true try type typeof undefined var void while with yield async await as declare namespace abstract keyof satisfies');
const TS_TYPE = words('string number boolean any unknown never object symbol bigint void Promise Array Record Map Set Partial Readonly Error');
const RS_KW = words('as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while');
const RS_TYPE = words('i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64 bool char str String Vec Option Result Box Rc Arc HashMap HashSet');
const NUM = '\\b(?:0x[0-9a-fA-F_]+|\\d[\\d_]*(?:\\.\\d+)?(?:[eE][+-]?\\d+)?)(?:[a-z]\\w*)?\\b';

/** Ordered rules per language: the first alternative that matches at a position wins. */
const RULES: Record<SyntaxLang, ReadonlyArray<readonly [SyntaxKind, string]>> = {
  ts: [
    ['com', '//[^\\n]*|/\\*[\\s\\S]*?\\*/'],
    ['str', '`(?:\\\\[\\s\\S]|[^`\\\\])*`|"(?:\\\\.|[^"\\\\\\n])*"|\'(?:\\\\.|[^\'\\\\\\n])*\''],
    ['kw', TS_KW],
    ['type', TS_TYPE + '|\\b[A-Z][A-Za-z0-9_]*\\b'],
    ['num', NUM],
    ['fn', '\\b[A-Za-z_$][\\w$]*(?=\\s*\\()'],
    ['punc', '[{}()\\[\\];,.:<>=+\\-*/%!&|?^~@]'],
  ],
  rust: [
    ['com', '//[^\\n]*|/\\*[\\s\\S]*?\\*/'],
    ['str', 'r#*"[\\s\\S]*?"#*|b?"(?:\\\\.|[^"\\\\])*"|b?\'(?:\\\\.|[^\'\\\\])\''],
    ['kw', RS_KW + "|'[a-z_]\\w*"],
    ['type', RS_TYPE + '|\\b[A-Z][A-Za-z0-9_]*\\b'],
    ['num', NUM],
    ['fn', '\\b[a-z_]\\w*!?(?=\\s*[(!])'],
    ['punc', '[{}()\\[\\];,.:<>=+\\-*/%!&|?^~#@]'],
  ],
  json: [
    ['com', '//[^\\n]*'],
    ['type', '"(?:\\\\.|[^"\\\\])*"(?=\\s*:)'],
    ['str', '"(?:\\\\.|[^"\\\\])*"'],
    ['kw', words('true false null')],
    ['num', '-?' + NUM],
    ['punc', '[{}\\[\\],:]'],
  ],
  toml: [
    ['com', '#[^\\n]*'],
    ['type', '^\\s*\\[\\[?[^\\]\\n]*\\]\\]?'],
    ['str', '"""[\\s\\S]*?"""|\'\'\'[\\s\\S]*?\'\'\'|"(?:\\\\.|[^"\\\\\\n])*"|\'[^\'\\n]*\''],
    ['kw', words('true false')],
    ['fn', '^\\s*[A-Za-z0-9_.\\-"]+(?=\\s*=)'],
    ['num', '\\d{4}-\\d{2}-\\d{2}(?:[T ][\\d:.]+Z?)?|[+-]?' + NUM],
    ['punc', '[=\\[\\],{}.]'],
  ],
  css: [
    ['com', '/\\*[\\s\\S]*?\\*/'],
    ['str', '"(?:\\\\.|[^"\\\\\\n])*"|\'(?:\\\\.|[^\'\\\\\\n])*\''],
    ['kw', '@[\\w-]+|!important'],
    ['fn', '[\\w-]+(?=\\()'],
    ['type', '--[\\w-]+|[\\w-]+(?=\\s*:(?![^{]*\\{))'],
    ['num', '#[0-9a-fA-F]{3,8}\\b|-?\\d*\\.?\\d+(?:%|[a-z]+)?'],
    ['punc', '[{}();:,>+~*]'],
  ],
  md: [
    ['com', '<!--[\\s\\S]*?-->'],
    ['kw', '^#{1,6} [^\\n]*'],
    ['str', '```[\\s\\S]*?```|`[^`\\n]+`'],
    ['type', '\\*\\*[^*\\n]+\\*\\*|__[^_\\n]+__'],
    ['fn', '\\[[^\\]\\n]+\\]\\([^)\\n]+\\)'],
    ['punc', '^\\s*(?:[-*+]|\\d+\\.)\\s|^>\\s?'],
  ],
};

interface Compiled { re: RegExp; kinds: SyntaxKind[] }
const COMPILED = new Map<SyntaxLang, Compiled>();
function compile(l: SyntaxLang): Compiled {
  let c = COMPILED.get(l);
  if (!c) {
    const rules = RULES[l];
    c = { re: new RegExp(rules.map(([, r]) => '(' + r + ')').join('|'), 'gm'), kinds: rules.map(([k]) => k) };
    COMPILED.set(l, c);
  }
  return c;
}

function resolve(l: string | null | undefined): SyntaxLang | null {
  if (!l) return null;
  return ALIAS[l] ?? ((l in RULES) ? (l as SyntaxLang) : lang(l));
}

/** The whole text as one flat token stream (tokens may span lines). */
function flat(text: string | null | undefined, l: string | null | undefined): SyntaxToken[] {
  const src = String(text ?? '');
  const id = resolve(l);
  if (!id) return [{ text: src, kind: null }];
  const { re, kinds } = compile(id);
  const out: SyntaxToken[] = [];
  let last = 0;
  let m: RegExpExecArray | null;
  re.lastIndex = 0;
  while ((m = re.exec(src))) {
    if (m[0] === '') { re.lastIndex++; continue; }
    if (m.index > last) out.push({ text: src.slice(last, m.index), kind: null });
    let k: SyntaxKind | null = null;
    for (let i = 1; i < m.length; i++) if (m[i] !== undefined) { k = kinds[i - 1] ?? null; break; }
    out.push({ text: m[0], kind: k });
    last = m.index + m[0].length;
  }
  if (last < src.length) out.push({ text: src.slice(last), kind: null });
  return out;
}

/** Tokenize `text` in language `l` (an id, alias or file name): one token array per line. Unknown language = plain. */
export function tokenize(text: string | null | undefined, l: string | null | undefined): SyntaxLines {
  const lines: SyntaxLines = [[]];
  for (const t of flat(text, l)) {
    t.text.split('\n').forEach((p, i) => {
      if (i) lines.push([]);
      if (p) lines[lines.length - 1]!.push({ text: p, kind: t.kind });
    });
  }
  return lines;
}

const escapeHtml = (s: string): string => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/** One line's tokens as HTML: `<span class="tk-kw">…</span>`, text escaped. */
export function lineHtml(tokens: readonly SyntaxToken[]): string {
  return tokens.map((t) => (t.kind ? '<span class="tk-' + t.kind + '">' + escapeHtml(t.text) + '</span>' : escapeHtml(t.text))).join('');
}

/** The whole text as HTML, lines joined by `\n`. Only for code that may set innerHTML. */
export function highlight(text: string | null | undefined, l: string | null | undefined): string {
  return tokenize(text, l).map(lineHtml).join('\n');
}

/** The CSS colour of a kind, for inline styling: `var(--syn-kw)` …, `inherit` for plain text. */
export function color(kind: SyntaxKind | null | undefined): string {
  return kind ? 'var(--syn-' + kind + ')' : 'inherit';
}

/** The same API as `window.OrrSyntax` in the canvas. */
export const OrrSyntax = { tokenize, highlight, lang, color, lineHtml, kinds: SYNTAX_KINDS } as const;
