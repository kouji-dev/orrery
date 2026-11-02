// node --test scripts/release/merge-list.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { mergeList } from './merge-list.mjs';

const built = (id, version) => ({ id, name: id, description: 'd', author: 'kouji-dev', source: `github:kouji-dev/orrery-releases#${id}@${version}`, repository: 'r', version, builtin: true });
const third = { id: 'jira', name: 'Jira', description: 'd', author: 'a', source: 'npm:x', repository: 'r', version: '1.0.0' };

test('built-ins are replaced, third parties untouched and in place', () => {
  const list = { schema: 1, extensions: [third, { ...built('git', '0.2.0'), added: '2026-10-01', updated: '2026-10-01' }, built('gone', '0.2.0')] };
  const out = mergeList(list, [built('lsp', '0.2.1'), built('git', '0.2.1')], '2026-11-02');
  assert.deepEqual(out.extensions.map((e) => e.id), ['git', 'lsp', 'jira']);
  assert.deepEqual(out.extensions[2], third);
  assert.equal(out.extensions[0].added, '2026-10-01', 'first listed date is kept');
  assert.equal(out.extensions[0].updated, '2026-11-02', 'version changed');
  assert.equal(out.extensions[1].added, '2026-11-02');
});

test('the same version again changes nothing', () => {
  const first = mergeList(null, [built('git', '0.2.1')], '2026-11-02');
  const again = mergeList(first, [built('git', '0.2.1')], '2026-12-09');
  assert.deepEqual(again, first);
  assert.equal(first.schema, 1);
});

test('a third party owning the id, a non-built-in or a hidden entry is refused', () => {
  assert.throws(() => mergeList({ schema: 1, extensions: [{ ...third, id: 'git' }] }, [built('git', '0.2.1')], 'd'), /already listed by a third party/);
  assert.throws(() => mergeList(null, [{ ...built('x', '1.0.0'), builtin: false }], 'd'), /not a built-in/);
  assert.throws(() => mergeList(null, [{ ...built('relay', '1.0.0'), hidden: true }], 'd'), /hidden/);
});
