// OrrSyntax, the design system's highlighter (window.OrrSyntax, and ds.use('ds-syntax') for ds-code and ds-diff).
// ui/styles/syntax.ts is its port for the apps; keep the two in step.
(() => {
  /* ═══ OrrSyntax ═══ tiny, light highlighter for js/ts/rust/json/toml/css/md. Token kinds: kw str num com fn type punc
     (colours: --syn-*). Public API on window.OrrSyntax:
       tokenize(text, lang) → lines: [[{text, kind}], …]   (kind null = plain; never HTML — safe for templates)
       highlight(text, lang) → HTML string of <span class="tk-…"> (for innerHTML users only)
       lang(fileNameOrExt) → normalized language id ('ts' | 'rust' | 'json' | 'toml' | 'css' | 'md' | null)
       color(kind) → 'var(--syn-…)' for inline styling. */
  const OrrSyntax = (() => {
    const ALIAS = { js: 'ts', jsx: 'ts', mjs: 'ts', cjs: 'ts', ts: 'ts', tsx: 'ts', mts: 'ts', cts: 'ts', javascript: 'ts', typescript: 'ts',
      rs: 'rust', rust: 'rust', json: 'json', jsonc: 'json', json5: 'json', toml: 'toml', css: 'css', scss: 'css', less: 'css',
      md: 'md', markdown: 'md', mdx: 'md' };
    const lang = (s) => { if (!s) return null; const e = String(s).toLowerCase().split('/').pop().split('.').pop(); return ALIAS[e] || null; };
    const words = (s) => '\\b(?:' + s.trim().split(/\s+/).join('|') + ')\\b';
    const TS_KW = words('break case catch class const continue debugger default delete do else enum export extends false finally for from function get if implements import in instanceof interface let new null of package private protected public readonly return set static super switch this throw true try type typeof undefined var void while with yield async await as declare namespace abstract keyof satisfies');
    const TS_TYPE = words('string number boolean any unknown never object symbol bigint void Promise Array Record Map Set Partial Readonly Error');
    const RS_KW = words('as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while');
    const RS_TYPE = words('i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64 bool char str String Vec Option Result Box Rc Arc HashMap HashSet');
    const NUM = '\\b(?:0x[0-9a-fA-F_]+|\\d[\\d_]*(?:\\.\\d+)?(?:[eE][+-]?\\d+)?)(?:[a-z]\\w*)?\\b';
    const RULES = {
      ts: [['com', '//[^\\n]*|/\\*[\\s\\S]*?\\*/'], ['str', '`(?:\\\\[\\s\\S]|[^`\\\\])*`|"(?:\\\\.|[^"\\\\\\n])*"|\'(?:\\\\.|[^\'\\\\\\n])*\''],
        ['kw', TS_KW], ['type', TS_TYPE + '|\\b[A-Z][A-Za-z0-9_]*\\b'], ['num', NUM], ['fn', '\\b[A-Za-z_$][\\w$]*(?=\\s*\\()'], ['punc', '[{}()\\[\\];,.:<>=+\\-*/%!&|?^~@]']],
      rust: [['com', '//[^\\n]*|/\\*[\\s\\S]*?\\*/'], ['str', 'r#*"[\\s\\S]*?"#*|b?"(?:\\\\.|[^"\\\\])*"|b?\'(?:\\\\.|[^\'\\\\])\''],
        ['kw', RS_KW + "|'[a-z_]\\w*"], ['type', RS_TYPE + '|\\b[A-Z][A-Za-z0-9_]*\\b'], ['num', NUM], ['fn', '\\b[a-z_]\\w*!?(?=\\s*[(!])'], ['punc', '[{}()\\[\\];,.:<>=+\\-*/%!&|?^~#@]']],
      json: [['com', '//[^\\n]*'], ['type', '"(?:\\\\.|[^"\\\\])*"(?=\\s*:)'], ['str', '"(?:\\\\.|[^"\\\\])*"'], ['kw', words('true false null')], ['num', '-?' + NUM], ['punc', '[{}\\[\\],:]']],
      toml: [['com', '#[^\\n]*'], ['type', '^\\s*\\[\\[?[^\\]\\n]*\\]\\]?'], ['str', '"""[\\s\\S]*?"""|\'\'\'[\\s\\S]*?\'\'\'|"(?:\\\\.|[^"\\\\\\n])*"|\'[^\'\\n]*\''],
        ['kw', words('true false')], ['fn', '^\\s*[A-Za-z0-9_.\\-"]+(?=\\s*=)'], ['num', '\\d{4}-\\d{2}-\\d{2}(?:[T ][\\d:.]+Z?)?|[+-]?' + NUM], ['punc', '[=\\[\\],{}.]']],
      css: [['com', '/\\*[\\s\\S]*?\\*/'], ['str', '"(?:\\\\.|[^"\\\\\\n])*"|\'(?:\\\\.|[^\'\\\\\\n])*\''], ['kw', '@[\\w-]+|!important'],
        ['fn', '[\\w-]+(?=\\()'], ['type', '--[\\w-]+|[\\w-]+(?=\\s*:(?![^{]*\\{))'], ['num', '#[0-9a-fA-F]{3,8}\\b|-?\\d*\\.?\\d+(?:%|[a-z]+)?'], ['punc', '[{}();:,>+~*]']],
      md: [['com', '<!--[\\s\\S]*?-->'], ['kw', '^#{1,6} [^\\n]*'], ['str', '```[\\s\\S]*?```|`[^`\\n]+`'], ['type', '\\*\\*[^*\\n]+\\*\\*|__[^_\\n]+__'],
        ['fn', '\\[[^\\]\\n]+\\]\\([^)\\n]+\\)'], ['punc', '^\\s*(?:[-*+]|\\d+\\.)\\s|^>\\s?']]
    };
    const RX = {};
    const compile = (l) => RX[l] || (RX[l] = { re: new RegExp(RULES[l].map(([, r]) => '(' + r + ')').join('|'), 'gm'), kinds: RULES[l].map(([k]) => k) });
    function flat(text, l) {
      const src = String(text == null ? '' : text);
      const id = ALIAS[l] || (RULES[l] ? l : lang(l));
      if (!id) return [{ text: src, kind: null }];
      const { re, kinds } = compile(id);
      const out = []; let last = 0, m;
      re.lastIndex = 0;
      while ((m = re.exec(src))) {
        if (m[0] === '') { re.lastIndex++; continue; }
        if (m.index > last) out.push({ text: src.slice(last, m.index), kind: null });
        let k = null; for (let i = 1; i < m.length; i++) if (m[i] !== undefined) { k = kinds[i - 1]; break; }
        out.push({ text: m[0], kind: k });
        last = m.index + m[0].length;
      }
      if (last < src.length) out.push({ text: src.slice(last), kind: null });
      return out;
    }
    function tokenize(text, l) {
      const lines = [[]];
      flat(text, l).forEach((t) => {
        const parts = t.text.split('\n');
        parts.forEach((p, i) => { if (i) lines.push([]); if (p) lines[lines.length - 1].push({ text: p, kind: t.kind }); });
      });
      return lines;
    }
    const e = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
    const lineHtml = (toks) => toks.map((t) => t.kind ? '<span class="tk-' + t.kind + '">' + e(t.text) + '</span>' : e(t.text)).join('');
    function highlight(text, l) { return tokenize(text, l).map(lineHtml).join('\n'); }
    const color = (k) => k ? 'var(--syn-' + k + ')' : 'inherit';
    return { tokenize, highlight, lang, color, lineHtml, kinds: ['kw', 'str', 'num', 'com', 'fn', 'type', 'punc'] };
  })();
  window.OrrSyntax = OrrSyntax;
  (self.DS = self.DS || []).push((ds) => ds.provide('ds-syntax', OrrSyntax));
})();
