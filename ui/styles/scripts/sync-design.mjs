#!/usr/bin/env node
// Mirrors the package CSS into the design system (decision 0010 §5: design/design-system is the canvas copy of
// @getorrery/styles), with the design's tag prefix (`orr-` here, `ds-` there: kouji-design names design-system
// elements `ds-…`):
//   tokens.css                          → design/design-system/tokens.css, then tokens.json from it, and what
//                                          tokens.json cannot hold → the tokens-rest.css part of bundle.css (a
//                                          Design System card compiles its tokens from tokens.json alone)
//   base.css, layout.css, components.css → their parts of design/design-system/components/bundle.css (page CSS)
//   layout.css, components.css          → their shared sheets in components/bundle.js (ORR_LAYOUT_CSS,
//                                          ORR_COMPONENTS_CSS: the shadow roots adopt them)
//   node scripts/sync-design.mjs           copy
//   node scripts/sync-design.mjs --check   exit 1 when design/design-system differs from the package, or
//                                          design/ds/orrery differs from design/design-system
// After a copy, refresh the installed copy the pages load (design/ds/orrery/) with the kouji-design plugin's
// ds-install.mjs: node <kouji-design>/scripts/ds-install.mjs design
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { bundlePath, escapeCss, replacePart } from '../../../scripts/design/bundle-source.mjs';
import { tokensJson, tokensRest } from '../../../scripts/design/tokens-json.mjs';

const pkg = join(dirname(fileURLToPath(import.meta.url)), '..');
const repo = join(pkg, '..', '..');
const design = join(repo, 'design', 'design-system');
/** The package's CSS as the design system holds it: its element names carry the `ds-` prefix. */
const norm = (s) => s.replace(/\r\n/g, '\n');
const asDesign = (f) => norm(readFileSync(join(pkg, f), 'utf8')).replace(/\borr-(?=[a-z])/g, 'ds-');
const read = (p) => { try { return norm(readFileSync(p, 'utf8')); } catch { return ''; } };

const tokens = asDesign('tokens.css');
const want = {
  'tokens.css': tokens,
  'tokens.json': JSON.stringify(tokensJson(tokens), null, 2) + '\n',
  'components/bundle.css': ['base.css', 'layout.css', 'components.css']
    .reduce((t, f) => replacePart(t, 'design-system/' + f, asDesign(f)),
      replacePart(read(bundlePath(repo, 'bundle.css')), 'design-system/tokens-rest.css', tokensRest(tokens))),
  'components/bundle.js': [['layout.css', 'ORR_LAYOUT_CSS'], ['components.css', 'ORR_COMPONENTS_CSS']]
    .reduce((t, [f, name]) => replacePart(t, 'design-system/' + f, `const ${name} = DS.css\`${escapeCss(asDesign(f))}\`;\n`), read(bundlePath(repo, 'bundle.js'))),
};

const refresh = 'refresh design/ds/orrery: node <kouji-design plugin>/scripts/ds-install.mjs design';
const installed = join(repo, 'design', 'ds', 'orrery');
// The copy the canvas loads: byte for byte the design system's file (a missing file counts as different).
const sameBytes = (f) => {
  try { return readFileSync(join(installed, f)).equals(readFileSync(join(design, f))); } catch { return false; }
};

if (process.argv.includes('--check')) {
  const differ = Object.keys(want).filter((f) => read(join(design, f)) !== want[f]);
  const stale = Object.keys(want).filter((f) => !sameBytes(f));
  if (differ.length) console.error(`design/design-system differs from @getorrery/styles in: ${differ.join(', ')}. Run: pnpm -C ui/styles sync-design`);
  if (stale.length) console.error(`design/ds/orrery differs from design/design-system in: ${stale.join(', ')}. Then ${refresh}`);
  if (differ.length || stale.length) process.exit(1);
  console.log('design/design-system mirrors @getorrery/styles');
  console.log('design/ds/orrery mirrors design/design-system');
} else {
  for (const [f, text] of Object.entries(want)) {
    if (read(join(design, f)) === text) continue;
    writeFileSync(join(design, f), text);
    console.log('wrote design/design-system/' + f);
  }
  console.log('then ' + refresh);
}
