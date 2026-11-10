// Reads one part of the design system's bundle (design/design-system/components/bundle.js or bundle.css) by the
// file it used to be. Each part starts with a line "/* ═══ <old path> ═══ */", the path relative to design/
// (design-system/components/logo.js, design-system/site-nav.css, base.css); it runs to the next such line.
//   part(root, 'bundle.js', 'design-system/components/logo.js')   the source's text, LF line endings
//   replacePart(text, path, body)                                  the bundle text with that part's body replaced
// CSS inlined into bundle.js has every ` and ${ escaped (\` and \${): escapeCss does it, unescapeCss undoes it.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const MARK = /^\/\* ═══ ([\w./-]+\.(?:css|js)) ═══ \*\/$/gm;

export const bundlePath = (root, file) => join(root, 'design', 'design-system', 'components', file);
export const escapeCss = (s) => s.replace(/`|\$\{/g, (m) => '\\' + m);
export const unescapeCss = (s) => s.replace(/\\(`|\$\{)/g, '$1');

function find(text, path) {
  const marks = [...text.matchAll(MARK)];
  const i = marks.findIndex((m) => m[1] === path);
  if (i < 0) throw new Error(`bundle: no part "${path}". Parts: ${marks.map((m) => m[1]).join(', ')}`);
  if (marks.some((m, j) => j !== i && m[1] === path)) throw new Error(`bundle: part "${path}" appears twice`);
  const start = marks[i].index + marks[i][0].length + 1;
  return [start, i + 1 < marks.length ? marks[i + 1].index : text.length];
}

export function part(root, file, path) {
  const text = readFileSync(bundlePath(root, file), 'utf8').replace(/\r\n/g, '\n');
  const [a, b] = find(text, path);
  return text.slice(a, b);
}

export function replacePart(text, path, body) {
  const [a, b] = find(text, path);
  return text.slice(0, a) + body + text.slice(b);
}
