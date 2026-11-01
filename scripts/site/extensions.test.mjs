// node --test scripts/site/extensions.test.mjs
// The gallery's pure helpers (landing/extensions/extensions.mjs), against the fixtures in
// fixtures/extensions/, which the localhost browser check reads too. Kept outside landing/ so
// neither is deployed.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {
  INDEX_URL, indexUrl, normalize, kindOf, parseCapability, filterSort, safeUrl, sourcePage, installCmd, sourceCmd, reportUrl, esc,
} from '../../landing/extensions/extensions.mjs';

const fixture = (n) => JSON.parse(fs.readFileSync(new URL(`./fixtures/extensions/${n}.json`, import.meta.url), 'utf8'));

test('?index= is honoured on localhost only', () => {
  assert.equal(indexUrl({ hostname: 'localhost', search: '?index=/x.json' }), '/x.json');
  assert.equal(indexUrl({ hostname: '127.0.0.1', search: '?index=/x.json' }), '/x.json');
  assert.equal(indexUrl({ hostname: 'getorrery.dev', search: '?index=https://evil.example/x.json' }), INDEX_URL);
  assert.equal(indexUrl({ hostname: 'localhost', search: '' }), INDEX_URL);
});

test('normalize: 0, 1 and several entries; bad entries skipped; bad documents refused', () => {
  assert.deepEqual(normalize(fixture('empty')).list, []);
  assert.equal(normalize(fixture('one')).list.length, 1);
  const { list, skipped } = normalize(fixture('several'));
  assert.deepEqual(list.map((e) => e.id), ['buildgraph', 'jira', 'changelog', 'zen-theme']);
  assert.equal(skipped.length, 1);
  assert.equal(list[0].sha256.length, 64);
  assert.equal(list[1].sha256, '');
  assert.throws(() => normalize({ schema: 2, extensions: [] }), /schema 2/);
  assert.throws(() => normalize([]), /not a JSON object/);
  assert.throws(() => normalize({ schema: 1, extensions: {} }), /not an array/);
  assert.equal(normalize({ schema: 1 }).list.length, 0);
  assert.equal(normalize({ schema: 1, extensions: [{ id: 'a', source: 'npm:a' }, { id: 'a', source: 'npm:b' }] }).skipped.length, 1);
});

test('kinds come from keywords, singular or plural', () => {
  assert.equal(kindOf(['orrery-extension', 'skill']), 'skills');
  assert.equal(kindOf(['MCP']), 'mcp');
  assert.equal(kindOf(['orrery-extension']), '');
});

test('capabilities split into grant and scope', () => {
  assert.deepEqual(parseCapability('read($WORKSPACE/**, ./x)'), { grant: 'read', scope: ['$WORKSPACE/**', './x'] });
  assert.deepEqual(parseCapability('net'), { grant: 'net', scope: [] });
});

test('search, category and sort', () => {
  const { list } = normalize(fixture('several'));
  assert.deepEqual(filterSort(list, { q: 'jira' }).map((e) => e.id), ['jira']);
  assert.deepEqual(filterSort(list, { q: 'SOMEONE changelog' }).map((e) => e.id), ['changelog']);
  assert.deepEqual(filterSort(list, { kind: 'mcp' }).map((e) => e.id), ['jira']);
  assert.deepEqual(filterSort(list, { sort: 'az' }).map((e) => e.id), ['buildgraph', 'changelog', 'jira', 'zen-theme']);
  assert.deepEqual(filterSort(list, { q: 'nothing-like-this' }), []);
});

test('links: https only, package pages per source kind', () => {
  assert.equal(safeUrl('javascript:alert(1)'), '');
  assert.equal(safeUrl('http://x.example'), '');
  assert.equal(sourcePage('npm:@a/b').url, 'https://www.npmjs.com/package/@a/b');
  assert.equal(sourcePage('crate:x').url, 'https://crates.io/crates/x');
  assert.equal(sourcePage('https://github.com/a/b.git').url, 'https://github.com/a/b');
  assert.equal(sourcePage('github:a/b#v1').url, 'https://github.com/a/b');
  assert.equal(sourcePage('file:./x'), null);
  const e = normalize(fixture('one')).list[0];
  assert.equal(installCmd(e), 'orrery install buildgraph');
  assert.equal(sourceCmd(e), 'orrery install npm:@example/orrery-ext-buildgraph');
  assert.match(reportUrl(e), /^https:\/\/github\.com\/kouji-dev\/orrery-releases\/issues\/new\?title=Report%3A%20buildgraph%201\.3\.0/);
  assert.equal(esc('<a href="x">'), '&lt;a href=&quot;x&quot;&gt;');
});
