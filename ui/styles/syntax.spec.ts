import { describe, expect, it } from 'vitest';
import { color, highlight, lang, lineHtml, OrrSyntax, tokenize, type SyntaxKind, type SyntaxLines } from './syntax';

/** The kinds of the non-whitespace tokens, in order, as `kind:text`. */
const kinds = (lines: SyntaxLines): string[] =>
  lines.flat().filter((t) => t.text.trim()).map((t) => (t.kind ?? '-') + ':' + t.text.trim());

const kindOf = (lines: SyntaxLines, text: string): SyntaxKind | null | undefined =>
  lines.flat().find((t) => t.text === text)?.kind;

describe('lang', () => {
  it('maps file names, extensions and language names', () => {
    expect(lang('src/app/main.ts')).toBe('ts');
    expect(lang('Button.tsx')).toBe('ts');
    expect(lang('index.mjs')).toBe('ts');
    expect(lang('javascript')).toBe('ts');
    expect(lang('crates/core/src/lib.rs')).toBe('rust');
    expect(lang('package.json')).toBe('json');
    expect(lang('Cargo.toml')).toBe('toml');
    expect(lang('styles.scss')).toBe('css');
    expect(lang('README.markdown')).toBe('md');
    expect(lang('MD')).toBe('md');
  });
  it('returns null for unknown or empty input', () => {
    expect(lang('Makefile.unknown')).toBeNull();
    expect(lang('')).toBeNull();
    expect(lang(null)).toBeNull();
    expect(lang(undefined)).toBeNull();
  });
});

describe('tokenize', () => {
  it('splits into one token array per line, keeping empty lines', () => {
    const lines = tokenize('const a = 1;\n\nlet b = "x";', 'ts');
    expect(lines).toHaveLength(3);
    expect(lines[1]).toEqual([]);
    expect(lines.map((l) => l.map((t) => t.text).join(''))).toEqual(['const a = 1;', '', 'let b = "x";']);
  });

  it('typescript: keywords, types, strings, numbers, functions, comments, punctuation', () => {
    const lines = tokenize('export function add(a: number): Promise<Foo> { return run(`x`, 0x1F); } // done', 'ts');
    expect(kindOf(lines, 'export')).toBe('kw');
    expect(kindOf(lines, 'function')).toBe('kw');
    expect(kindOf(lines, 'add')).toBe('fn');
    expect(kindOf(lines, 'number')).toBe('type');
    expect(kindOf(lines, 'Promise')).toBe('type');
    expect(kindOf(lines, 'Foo')).toBe('type');
    expect(kindOf(lines, 'run')).toBe('fn');
    expect(kindOf(lines, '`x`')).toBe('str');
    expect(kindOf(lines, '0x1F')).toBe('num');
    expect(kindOf(lines, '// done')).toBe('com');
    expect(kindOf(lines, '{')).toBe('punc');
  });

  it('a block comment spanning lines is a comment on every line', () => {
    const lines = tokenize('/* one\ntwo */ x', 'ts');
    expect(lines[0]).toEqual([{ text: '/* one', kind: 'com' }]);
    expect(lines[1]![0]).toEqual({ text: 'two */', kind: 'com' });
  });

  it('rust: keywords, lifetimes, macros, primitive types', () => {
    const lines = tokenize("pub fn run<'a>(x: &'a str) -> Vec<u8> { println!(\"hi\"); }", 'rs');
    expect(kindOf(lines, 'pub')).toBe('kw');
    expect(kindOf(lines, 'fn')).toBe('kw');
    expect(kindOf(lines, "'a")).toBe('kw');
    expect(kindOf(lines, 'str')).toBe('type');
    expect(kindOf(lines, 'Vec')).toBe('type');
    expect(kindOf(lines, 'u8')).toBe('type');
    expect(kindOf(lines, 'println!')).toBe('fn');
    expect(kindOf(lines, '"hi"')).toBe('str');
  });

  it('json: keys are types, values strings, literals keywords', () => {
    expect(kinds(tokenize('{"name": "orrery", "n": -1.5, "ok": true, "x": null}', 'json'))).toEqual([
      'punc:{', 'type:"name"', 'punc::', 'str:"orrery"', 'punc:,', 'type:"n"', 'punc::', 'num:-1.5', 'punc:,',
      'type:"ok"', 'punc::', 'kw:true', 'punc:,', 'type:"x"', 'punc::', 'kw:null', 'punc:}',
    ]);
  });

  it('toml: tables, keys, strings, comments, dates', () => {
    const lines = tokenize('[provider.fixture]\nmodel = "m1" # pinned\nsince = 2026-10-14\nenabled = true', 'toml');
    expect(lines[0]).toEqual([{ text: '[provider.fixture]', kind: 'type' }]);
    expect(kindOf(lines, 'model')).toBe('fn');
    expect(kindOf(lines, '"m1"')).toBe('str');
    expect(kindOf(lines, '# pinned')).toBe('com');
    expect(kindOf(lines, '2026-10-14')).toBe('num');
    expect(kindOf(lines, 'true')).toBe('kw');
  });

  it('css: at-rules, properties, custom properties, functions, colours', () => {
    const lines = tokenize('@media (x) { .a { color: var(--ink); background: #121315; } }', 'css');
    expect(kindOf(lines, '@media')).toBe('kw');
    expect(kindOf(lines, 'color')).toBe('type');
    expect(kindOf(lines, 'var')).toBe('fn');
    expect(kindOf(lines, '--ink')).toBe('type');
    expect(kindOf(lines, '#121315')).toBe('num');
  });

  it('md: headings, code, bold, links, list markers', () => {
    const lines = tokenize('# Title\n- item with `code` and **bold** [link](https://x.y)', 'md');
    expect(lines[0]).toEqual([{ text: '# Title', kind: 'kw' }]);
    expect(kindOf(lines, '`code`')).toBe('str');
    expect(kindOf(lines, '**bold**')).toBe('type');
    expect(kindOf(lines, '[link](https://x.y)')).toBe('fn');
    expect(lines[1]![0]).toEqual({ text: '- ', kind: 'punc' });
  });

  it('an unknown language is plain text', () => {
    expect(tokenize('const x = 1', 'cobol')).toEqual([[{ text: 'const x = 1', kind: null }]]);
    expect(tokenize('a\nb', null)).toEqual([[{ text: 'a', kind: null }], [{ text: 'b', kind: null }]]);
  });

  it('accepts a file name as the language', () => {
    expect(kindOf(tokenize('let x = 1;', 'src/main.ts'), 'let')).toBe('kw');
  });

  it('never loses or reorders text', () => {
    const src = 'fn main() {\n    let s = "a<b>&c";\n}\n';
    expect(tokenize(src, 'rust').map((l) => l.map((t) => t.text).join('')).join('\n')).toBe(src);
  });
});

describe('highlight / lineHtml / color', () => {
  it('wraps kinds in .tk-* spans and escapes HTML', () => {
    expect(highlight('const s = "<b>&";', 'ts')).toBe(
      '<span class="tk-kw">const</span> s <span class="tk-punc">=</span> <span class="tk-str">"&lt;b&gt;&amp;"</span><span class="tk-punc">;</span>',
    );
    expect(lineHtml([{ text: '<x>', kind: null }])).toBe('&lt;x&gt;');
  });
  it('joins lines with newlines', () => {
    expect(highlight('a\nb', 'md')).toBe('a\nb');
  });
  it('maps a kind to its --syn-* variable', () => {
    expect(color('kw')).toBe('var(--syn-kw)');
    expect(color('punc')).toBe('var(--syn-punc)');
    expect(color(null)).toBe('inherit');
  });
  it('exposes the canvas API shape', () => {
    expect(Object.keys(OrrSyntax).sort()).toEqual(['color', 'highlight', 'kinds', 'lang', 'lineHtml', 'tokenize']);
    expect(OrrSyntax.kinds).toEqual(['kw', 'str', 'num', 'com', 'fn', 'type', 'punc']);
  });
});
