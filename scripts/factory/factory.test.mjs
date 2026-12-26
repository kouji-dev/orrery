import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { hashOf, listProblems, states } from './factory.mjs';

const t = (id, dependsOn = [], more = {}) => ({ id, dependsOn, who: 'agent', files: [], accept: ['true'], ...more });

test('the list in the repository is sound', () => {
  const { tasks } = JSON.parse(readFileSync(new URL('../../docs/factory/tasks.json', import.meta.url), 'utf8'));
  assert.deepEqual(listProblems(tasks), []);
});

test('a circle, an unknown dependency and a task nothing checks are refused', () => {
  assert.match(listProblems([t('A', ['B']), t('B', ['A'])]).join(), /circle/);
  assert.match(listProblems([t('A', ['Z'])]).join(), /Z, which is not/);
  assert.match(listProblems([t('A', [], { accept: [] })]).join(), /no acceptance/);
});

test('a task is done only while its files are as they were when it passed', () => {
  const list = [t('A'), t('B', ['A']), t('C', ['A'], { who: 'owner' })];
  const at = (hash, proof) => states(list, proof, () => hash).map((s) => s.state);
  assert.deepEqual(at('h1', {}), ['to do', 'waits', 'waits']);
  assert.deepEqual(at('h1', { A: { ok: true, hash: 'h1' } }), ['done', 'to do', 'yours']);
  assert.deepEqual(at('h2', { A: { ok: true, hash: 'h1' } }), ['to do', 'waits', 'waits']);
  assert.deepEqual(at('h1', { A: { ok: false, hash: 'h1' } })[0], 'to do');
});

test('changing an acceptance command makes a task to do again', () => {
  assert.notEqual(hashOf(t('A')), hashOf(t('A', [], { accept: ['false'] })));
});
