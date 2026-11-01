#!/usr/bin/env node
// Mirrors the package CSS into the design canvas (decision 0010 §5: design/system is the canvas copy of
// @getorrery/styles). Copies tokens/base/layout/components.css to design/system/, then re-embeds components.css
// into design/system/components.js (design/system/embed-css.mjs).
//   node scripts/sync-design.mjs           copy + embed
//   node scripts/sync-design.mjs --check   exit 1 when design/system differs from the package
import { readFileSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const pkg = join(dirname(fileURLToPath(import.meta.url)), '..');
const design = join(pkg, '..', '..', 'design', 'system');
const FILES = ['tokens.css', 'base.css', 'layout.css', 'components.css'];
const norm = (s) => s.replace(/\r\n/g, '\n');

if (process.argv.includes('--check')) {
  const differ = FILES.filter((f) => {
    let mirror = '';
    try { mirror = readFileSync(join(design, f), 'utf8'); } catch { /* missing = differs */ }
    return norm(mirror) !== norm(readFileSync(join(pkg, f), 'utf8'));
  });
  if (differ.length) {
    console.error(`design/system differs from @getorrery/styles in: ${differ.join(', ')}. Run: pnpm -C ui/styles sync-design`);
    process.exit(1);
  }
  console.log('design/system mirrors @getorrery/styles');
} else {
  for (const f of FILES) {
    writeFileSync(join(design, f), readFileSync(join(pkg, f)));
    console.log('copied', relative(join(pkg, '..', '..'), join(design, f)).replaceAll('\\', '/'));
  }
  execFileSync(process.execPath, [join(design, 'embed-css.mjs')], { cwd: design, stdio: 'inherit' });
}
