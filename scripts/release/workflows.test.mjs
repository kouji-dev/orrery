// node --test scripts/release/workflows.test.mjs
// Audit S15: every action a workflow runs is pinned to a commit, so a moved tag cannot change what CI runs.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

const dir = join(import.meta.dirname, '..', '..', '.github', 'workflows');
const files = readdirSync(dir).filter((f) => /\.ya?ml$/.test(f));

test('every `uses:` is a full commit SHA or a local path', () => {
  assert.ok(files.length > 0, 'no workflows found');
  const bad = [];
  for (const f of files) {
    readFileSync(join(dir, f), 'utf8').split(/\r?\n/).forEach((line, i) => {
      const m = line.match(/^\s*(?:-\s+)?uses:\s*['"]?([^'"\s#]+)/);
      if (!m) return;
      const ref = m[1];
      if (ref.startsWith('./') || /^[\w.-]+\/[\w./-]+@[0-9a-f]{40}$/.test(ref)) return;
      bad.push(`${f}:${i + 1} ${ref}`);
    });
  }
  assert.deepEqual(bad, [], `pin these to a commit SHA (keep the tag as a comment):\n${bad.join('\n')}`);
});

const read = (f) => readFileSync(join(dir, f), 'utf8').replaceAll('\r\n', '\n');
/** The `- item`s right under the first line that is exactly `key:`, unquoted. */
const listUnder = (text, key) => {
  const lines = text.split('\n');
  const items = [];
  for (const l of lines.slice(lines.findIndex((l) => l.trim() === `${key}:`) + 1)) {
    const m = /^\s*- ["']?([^"']+?)["']?\s*$/.exec(l);
    if (!m) break;
    items.push(m[1]);
  }
  return items;
};

test('every path the site is built from deploys it: Render deploys nothing by itself', () => {
  const render = readFileSync(join(dir, '..', '..', 'render.yaml'), 'utf8').replaceAll('\r\n', '\n');
  const built = listUnder(render.slice(render.indexOf('buildFilter:')), 'paths');
  assert.ok(built.includes('landing/**'), 'render.yaml has no buildFilter paths');
  const deploys = listUnder(read('deploy-landing.yml'), 'paths');
  assert.deepEqual(built.filter((p) => !deploys.includes(p)), [], 'add these to the push paths of deploy-landing.yml');
});

test('the Cloud images are scanned before they get a public tag, and two are rebuilt monthly (decision 0042)', () => {
  for (const [f, publish] of [['cloud.yml', 'docker push'], ['node-image.yml', 'docker push'], ['universal-image.yml', 'imagetools create']]) {
    const text = read(f);
    const scan = text.indexOf('uses: anchore/scan-action@');
    assert.ok(scan > 0 && scan < text.indexOf(publish), `${f}: scan first`);
    assert.match(text, /severity-cutoff: critical\n\s+only-fixed: true/, f);
    assert.doesNotMatch(text, /cache-from:/, `${f}: a cached layer keeps the packages a scan refused`);
    assert.equal(/^ {2}schedule:\n {4}- cron: "\d+ \d+ 1 \* \*"/m.test(text), f !== 'node-image.yml', `${f}: schedule`);
  }
});

test('an image is pushed only when asked, tagged with its version and its commit', () => {
  const node = read('node-image.yml');
  for (const input of ['tag', 'push']) assert.match(node, new RegExp(`^ {6}${input}:$`, 'm'));
  assert.match(node, /if: inputs\.push\n\s+run: docker push/);
  assert.match(node, /orrery:\$\{\{ steps\.meta\.outputs\.version \}\}\n\s+ghcr\.io\/kouji-dev\/orrery:\$\{\{ steps\.meta\.outputs\.commit \}\}/);
  assert.match(read('cloud.yml'), /echo "\$IMAGE:\$commit"[\s\S]+echo "\$IMAGE:\$version"/);
});

test('a script never holds an input or a secret as text: both reach it through env', () => {
  const bad = [];
  for (const f of ['cloud.yml', 'cloud-deploy.yml', 'deploy-landing.yml', 'node-image.yml', 'universal-image.yml']) {
    let run = -1; // the indent of the `run:` this line is in
    read(f).split('\n').forEach((line, i) => {
      const indent = line.search(/\S/);
      if (run >= 0 && indent >= 0 && indent <= run) run = -1;
      const at = /^(\s*(?:- )?)run:/.exec(line);
      if (at) run = at[1].length;
      if (run >= 0 && /\$\{\{\s*(inputs|secrets|github\.event)\b/.test(line)) bad.push(`${f}:${i + 1}`);
    });
  }
  assert.deepEqual(bad, []);
});
