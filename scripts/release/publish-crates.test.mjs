// node --test scripts/release/publish-crates.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { publishOrder } from './publish-crates.mjs';

test('dependencies come first, outside deps are ignored', () => {
  const order = publishOrder(['c', 'a', 'b'], { c: ['b', 'serde'], b: ['a'], a: [] });
  assert.deepEqual(order, ['a', 'b', 'c']);
});

test('a cycle fails loudly', () => {
  assert.throws(() => publishOrder(['a', 'b'], { a: ['b'], b: ['a'] }), /dependency cycle/);
});
