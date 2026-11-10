#!/usr/bin/env node
// Mirrors the package CSS into the design canvas (decision 0010 §5: design/design-system is the canvas copy of
// @getorrery/styles). Copies tokens/base/layout/components.css to design/design-system/ with the design's tag
// prefix (`orr-` here, `ds-` there: kouji-design names design-system elements `ds-…`). The design system's
// shadow roots fetch components.css themselves (ds.css in design/design-system/element.js), so nothing is embedded.
//   node scripts/sync-design.mjs           copy
//   node scripts/sync-design.mjs --check   exit 1 when design/design-system differs from the package
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const pkg = join(dirname(fileURLToPath(import.meta.url)), '..');
const design = join(pkg, '..', '..', 'design', 'design-system');
/** The package's CSS as the design system holds it: its element names carry the `ds-` prefix. */
const asDesign = (s) => s.replace(/\borr-(?=[a-z])/g, 'ds-');
const FILES = ['tokens.css', 'base.css', 'layout.css', 'components.css'];
const norm = (s) => s.replace(/\r\n/g, '\n');

if (process.argv.includes('--check')) {
  const differ = FILES.filter((f) => {
    let mirror = '';
    try { mirror = readFileSync(join(design, f), 'utf8'); } catch { /* missing = differs */ }
    return norm(mirror) !== norm(asDesign(readFileSync(join(pkg, f), 'utf8')));
  });
  if (differ.length) {
    console.error(`design/design-system differs from @getorrery/styles in: ${differ.join(', ')}. Run: pnpm -C ui/styles sync-design`);
    process.exit(1);
  }
  console.log('design/design-system mirrors @getorrery/styles');
} else {
  for (const f of FILES) {
    writeFileSync(join(design, f), asDesign(readFileSync(join(pkg, f), 'utf8')));
    console.log('copied', relative(join(pkg, '..', '..'), join(design, f)).replaceAll('\\', '/'));
  }
}
