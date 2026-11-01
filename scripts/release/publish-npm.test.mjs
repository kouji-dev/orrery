// node --test scripts/release/publish-npm.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { PACKAGES, distManifest, orderViolations, shouldPublish } from './publish-npm.mjs';

test('the real publish order has every dependency first', () => {
  const ms = Object.fromEntries(PACKAGES.map((p) => { const m = JSON.parse(readFileSync(`${p.dir}/package.json`, 'utf8')); return [m.name, m]; }));
  assert.deepEqual(orderViolations(Object.keys(ms), ms), []);
});

test('a dependency listed after its dependant is reported', () => {
  const ms = { a: { dependencies: { b: '1' } }, b: {} };
  assert.deepEqual(orderViolations(['a', 'b'], ms), ['a needs b']);
  assert.deepEqual(orderViolations(['b', 'a'], ms), []);
});

test('skip a version already on npm', () => {
  assert.equal(shouldPublish(true), false);
  assert.equal(shouldPublish(false), true);
});

test('distManifest pins workspace deps, drops source fields, un-nests src/ paths', () => {
  const m = distManifest(
    { name: 'x', main: 'src/a.ts', types: 'src/a.ts', publishConfig: { directory: 'dist' }, dependencies: { '@getorrery/y': 'workspace:*', tslib: '^2' }, exports: { './t.css': './src/t.css', '.': { default: './f.mjs' } } },
    { '@getorrery/y': '0.2.0' },
  );
  assert.deepEqual(m.dependencies, { '@getorrery/y': '^0.2.0', tslib: '^2' });
  assert.deepEqual(m.exports, { './t.css': './t.css', '.': { default: './f.mjs' } });
  assert.equal(m.main, undefined);
  assert.equal(m.publishConfig, undefined);
  assert.throws(() => distManifest({ name: 'x', dependencies: { z: 'workspace:*' } }, {}), /not one of the packages/);
});
