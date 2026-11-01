// node --test scripts/site/extensions.test.mjs
// The gallery's pure helpers (landing/extensions/extensions.mjs), against the fixtures in
// fixtures/extensions/, which the localhost browser check reads too. Kept outside landing/ so
// neither is deployed. The empty, no-match and failed states are DOM only: they are checked in the
// running page and on the boards, not here.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {
  INDEX_URL, indexUrl, statsUrl, normalize, normalizeStats, loadStats, parseCapability, filterSort, kindLabel,
  safeUrl, sourcePage, installCmd, installCommands, reportUrl, esc, cardHtml,
} from '../../landing/extensions/extensions.mjs';

const fixture = (n) => JSON.parse(fs.readFileSync(new URL(`./fixtures/extensions/${n}.json`, import.meta.url), 'utf8'));
const ids = (list) => list.map((e) => e.id);

test('?index= is honoured on localhost only, and moves the stats file with it', () => {
  assert.equal(indexUrl({ hostname: 'localhost', search: '?index=/x.json' }), '/x.json');
  assert.equal(indexUrl({ hostname: '127.0.0.1', search: '?index=/x.json' }), '/x.json');
  assert.equal(indexUrl({ hostname: 'getorrery.dev', search: '?index=https://evil.example/x.json' }), INDEX_URL);
  assert.equal(indexUrl({ hostname: 'localhost', search: '' }), INDEX_URL);
  assert.equal(statsUrl(INDEX_URL), 'https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions-stats.json');
  assert.equal(statsUrl('/x/several.json', 'http://localhost:4401/extensions/'), 'http://localhost:4401/x/extensions-stats.json');
});

test('normalize: 0, 1 and several entries; bad entries skipped and noted; bad documents refused', () => {
  assert.deepEqual(normalize(fixture('empty')).list, []);
  assert.equal(normalize(fixture('one')).list.length, 1);
  const { list, notes } = normalize(fixture('several'));
  assert.deepEqual(ids(list), ['buildgraph', 'jira', 'changelog', 'zen-theme', 'sqlite-sessions']);
  // one entry without an id, one unknown kind
  assert.equal(notes.length, 2);
  assert.equal(list[0].sha256.length, 64);
  assert.equal(list[1].sha256, '');
  assert.throws(() => normalize({ schema: 2, extensions: [] }), /schema 2/);
  assert.throws(() => normalize([]), /not a JSON object/);
  assert.throws(() => normalize({ schema: 1, extensions: {} }), /not an array/);
  assert.equal(normalize({ schema: 1 }).list.length, 0);
  assert.equal(normalize({ schema: 1, extensions: [{ id: 'a', source: 'npm:a' }, { id: 'a', source: 'npm:b' }] }).notes.length, 1);
});

test('the new fields: kinds from the fixed set only, npm, builtin, dates', () => {
  const { list } = normalize(fixture('several'));
  const [buildgraph, , changelog, zen, sqlite] = list;
  assert.deepEqual(buildgraph.kinds, ['tools', 'commands']);
  assert.deepEqual(zen.kinds, ['ui']);
  assert.equal(buildgraph.npm, '@example/orrery-ext-buildgraph');
  assert.equal(changelog.npm, '');
  assert.equal(sqlite.builtin, true);
  assert.equal(buildgraph.builtin, false);
  assert.equal(changelog.updated, '');
  assert.equal(changelog.added, '2026-10-01');
  // a date Date() would roll over is not a date
  const bad = normalize({ schema: 1, extensions: [{ id: 'a', source: 'x', added: '2026-02-30', updated: 'yesterday', builtin: 'yes' }] }).list[0];
  assert.deepEqual([bad.added, bad.updated, bad.builtin], ['', '', false]);
});

test('an npm name that is not a package name, or an id with a space, is refused', () => {
  const { list, notes } = normalize({ schema: 1, extensions: [
    { id: 'a', source: 'npm:a', npm: 'x; rm -rf ~' },
    { id: 'b c', source: 'npm:b' },
  ] });
  assert.deepEqual(ids(list), ['a']);
  assert.equal(list[0].npm, '');
  assert.equal(notes.length, 2);
});

test('kinds are a fixed set; labels read as words', () => {
  assert.equal(kindLabel('session-store'), 'Session store');
  assert.equal(kindLabel('ui'), 'UI');
  assert.equal(kindLabel('tools'), 'Tools');
});

test('capabilities split into grant and scope', () => {
  assert.deepEqual(parseCapability('read($WORKSPACE/**, ./x)'), { grant: 'read', scope: ['$WORKSPACE/**', './x'] });
  assert.deepEqual(parseCapability('net'), { grant: 'net', scope: [] });
});

test('filter by kind and by words; sort by name, recently updated, recently added', () => {
  const { list } = normalize(fixture('several'));
  assert.deepEqual(ids(filterSort(list, { q: 'jira' })), ['jira']);
  assert.deepEqual(ids(filterSort(list, { q: 'SOMEONE changelog' })), ['changelog']);
  // kind matches any of an entry's kinds, newest updated first
  assert.deepEqual(ids(filterSort(list, { kind: 'tools' })), ['buildgraph', 'jira']);
  assert.deepEqual(ids(filterSort(list, { kind: 'commands' })), ['buildgraph', 'changelog']);
  assert.deepEqual(ids(filterSort(list, { kind: 'session-store' })), ['sqlite-sessions']);
  assert.deepEqual(ids(filterSort(list, { sort: 'name' })), ['buildgraph', 'changelog', 'jira', 'sqlite-sessions', 'zen-theme']);
  // updated: zen-theme 10-30, sqlite 10-29, buildgraph 10-28, changelog (added only) 10-01, jira 08-15
  assert.deepEqual(ids(filterSort(list, { sort: 'updated' })), ['zen-theme', 'sqlite-sessions', 'buildgraph', 'changelog', 'jira']);
  assert.deepEqual(ids(filterSort(list, { sort: 'added' })), ['changelog', 'buildgraph', 'jira', 'zen-theme', 'sqlite-sessions']);
  assert.deepEqual(filterSort(list, { q: 'nothing-like-this' }), []);
});

test('an entry without the date sorts last, in the list order', () => {
  const { list } = normalize({ schema: 1, extensions: [
    { id: 'a', source: 'x' },
    { id: 'b', source: 'x', added: '2026-01-01' },
    { id: 'c', source: 'x', updated: '2026-02-01' },
    { id: 'd', source: 'x' },
  ] });
  assert.deepEqual(ids(filterSort(list, { sort: 'updated' })), ['c', 'b', 'a', 'd']);
  assert.deepEqual(ids(filterSort(list, { sort: 'added' })), ['b', 'a', 'c', 'd']);
});

test('statistics: read when present, none when absent or odd', () => {
  const stats = normalizeStats(fixture('extensions-stats'));
  assert.deepEqual(stats.get('buildgraph'), { downloads: 1234, released: '2026-10-28' });
  assert.deepEqual(stats.get('jira'), { downloads: 56, released: '' });
  assert.equal(stats.has('changelog'), false);
  assert.equal(normalizeStats(null).size, 0);
  assert.equal(normalizeStats({ schema: 2, extensions: { a: { downloads: 1 } } }).size, 0);
  assert.equal(normalizeStats({ schema: 1, extensions: [] }).size, 0);
  assert.equal(normalizeStats({ schema: 1, extensions: { a: { downloads: -1 }, b: { downloads: '3' }, c: 'x' } }).size, 0);
});

test('loadStats: a missing or broken file is silently no numbers', async () => {
  const real = globalThis.fetch;
  try {
    globalThis.fetch = async () => ({ ok: false, status: 404 });
    assert.equal((await loadStats('https://example.test/extensions-stats.json')).size, 0);
    globalThis.fetch = async () => { throw new TypeError('offline'); };
    assert.equal((await loadStats('https://example.test/extensions-stats.json')).size, 0);
    globalThis.fetch = async () => ({ ok: true, json: async () => { throw new SyntaxError('not json'); } });
    assert.equal((await loadStats('https://example.test/extensions-stats.json')).size, 0);
    globalThis.fetch = async () => ({ ok: true, json: async () => fixture('extensions-stats') });
    assert.equal((await loadStats('https://example.test/extensions-stats.json')).size, 2);
  } finally {
    globalThis.fetch = real;
  }
});

test('links: https only, package pages per source kind', () => {
  assert.equal(safeUrl('javascript:alert(1)'), '');
  assert.equal(safeUrl('http://x.example'), '');
  assert.equal(sourcePage('npm:@a/b').url, 'https://www.npmjs.com/package/@a/b');
  assert.equal(sourcePage('crate:x').url, 'https://crates.io/crates/x');
  assert.equal(sourcePage('https://github.com/a/b.git').url, 'https://github.com/a/b');
  assert.equal(sourcePage('github:a/b#v1').url, 'https://github.com/a/b');
  assert.equal(sourcePage('file:./x'), null);
  assert.equal(esc('<a href="x">'), '&lt;a href=&quot;x&quot;&gt;');
});

test('install: by id always, from npm when the entry names a package', () => {
  const { list } = normalize(fixture('several'));
  const [buildgraph, , changelog] = list;
  assert.equal(installCmd(buildgraph), 'orrery install buildgraph');
  assert.deepEqual(installCommands(buildgraph), ['orrery install buildgraph', 'orrery install npm:@example/orrery-ext-buildgraph']);
  assert.deepEqual(installCommands(changelog), ['orrery install changelog']);
  assert.deepEqual(installCommands(normalize(fixture('one')).list[0]), ['orrery install buildgraph']);
  assert.match(reportUrl(buildgraph), /^https:\/\/github\.com\/kouji-dev\/orrery-releases\/issues\/new\?title=Report%3A%20buildgraph%201\.3\.0/);
});

test('a card: kinds and dates; builtin badge; stats only when present', () => {
  const { list } = normalize(fixture('several'));
  const [buildgraph, , changelog, , sqlite] = list;
  const stats = normalizeStats(fixture('extensions-stats'));

  const bg = cardHtml(buildgraph, { stats });
  assert.match(bg, /<span class="kind">Tools<\/span><span class="kind">Commands<\/span>/);
  assert.match(bg, /updated 2026-10-28/);
  assert.match(bg, /1,234 downloads/);
  assert.doesNotMatch(bg, /Comes with Orrery/);

  // no stats: no numbers at all, the card still reads
  const absent = cardHtml(buildgraph, { stats: new Map() });
  assert.doesNotMatch(absent, /downloads/);
  assert.match(absent, /updated 2026-10-28/);

  // no updated date: the added date stands in
  assert.match(cardHtml(changelog, { stats }), /added 2026-10-01/);
  assert.doesNotMatch(cardHtml(changelog, { stats }), /downloads/);

  assert.match(cardHtml(sqlite), /Comes with Orrery/);
  assert.match(cardHtml(sqlite), /Session store/);
});

test('a card carries a localhost index over to its detail link', () => {
  const { list } = normalize(fixture('one'));
  assert.match(cardHtml(list[0], { index: '/x.json' }), /href="\/extensions\/extension\/\?id=buildgraph&amp;index=%2Fx\.json"/);
  assert.match(cardHtml(list[0]), /href="\/extensions\/extension\/\?id=buildgraph"/);
});

test('escaping: the list is someone else’s text, every field is escaped', () => {
  const { list } = normalize({ schema: 1, extensions: [{
    id: 'evil',
    name: '<img src=x onerror=alert(1)>',
    description: '<script>alert(2)</script>',
    author: '"><b>x</b>',
    source: 'npm:evil',
    version: '1.0"<i>',
    keywords: ['<em>k</em>'],
    capabilities: ['read("><u>x</u>)'],
    kinds: ['ui'],
    npm: 'evil',
    added: '2026-01-02',
  }] });
  const html = cardHtml(list[0]);
  for (const raw of ['<img', '<script', '<b>x', '<i>', '<u>', '<em>']) assert.equal(html.includes(raw), false, `raw ${raw} in card`);
  assert.match(html, /&lt;img src=x onerror=alert\(1\)&gt;/);
  assert.match(html, /&lt;script&gt;alert\(2\)&lt;\/script&gt;/);
  // the author link goes to github, percent-encoded, and is not an attribute break
  assert.match(html, /href="https:\/\/github\.com\/%22%3E%3Cb%3Ex%3C%2Fb%3E"/);
  assert.equal(normalize({ schema: 1, extensions: [{ id: 'z', source: 'x', npm: '<x>' }] }).list[0].npm, '');
});
