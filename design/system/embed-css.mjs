// Re-embeds components.css into components.js (between the @embedded-css markers).
// Run from this folder after editing components.css:  node embed-css.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const dir = dirname(fileURLToPath(import.meta.url));
const css = readFileSync(join(dir, 'components.css'), 'utf8')
  .replace(/\/\*[\s\S]*?\*\//g, '')   // drop comments
  .replace(/\s+/g, ' ')
  .trim();
const jsPath = join(dir, 'components.js');
const js = readFileSync(jsPath, 'utf8');
const re = /(\/\*@embedded-css-start\*\/\r?\n)[\s\S]*?(\r?\n\s*\/\*@embedded-css-end\*\/)/;
if (!re.test(js)) { console.error('markers not found in components.js'); process.exit(1); }
writeFileSync(jsPath, js.replace(re, (_, a, b) => a + '  const COMPONENT_CSS = ' + JSON.stringify(css) + ';' + b));
console.log('embedded', css.length, 'chars of components.css into components.js');
