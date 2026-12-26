// node --test scripts/release/smoke.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { crateIndex, desktop, harness, parseArgs, site } from './smoke.mjs';

/** A `fetch` over `{ url ending: body | { size } }`; anything else is a 404. */
const web = (pages) => async (url) => {
  const key = Object.keys(pages).find((k) => url.endsWith(k));
  if (key === undefined) return new Response('', { status: 404 });
  const body = pages[key];
  if (typeof body?.size === 'number' && Object.keys(body).length === 1) return new Response(null, { headers: { 'content-length': String(body.size) } });
  return new Response(typeof body === 'string' ? body : JSON.stringify(body));
};

test('options: one mode, its own flags', () => {
  assert.deepEqual(parseArgs(['harness', '--expect', '1.2.3', '--wait', '60']), { mode: 'harness', expect: '1.2.3', wait: 60, windowsOnly: false });
  assert.throws(() => parseArgs([]), /say one of/);
  assert.throws(() => parseArgs(['harness', '--expect', 'v1.2.3']), /X\.Y\.Z/);
  assert.throws(() => parseArgs(['harness', '--wait', 'long']), /seconds/);
  assert.throws(() => parseArgs(['site', '--expect', '1.2.3']), /goes with harness/);
  assert.throws(() => parseArgs(['harness', '--windows-only']), /goes with desktop/);
  assert.throws(() => parseArgs(['sight']), /unknown argument/);
});

const names = () => ({ crates: ['orrery-proto'], packages: ['@getorrery/app'] });
const released = {
  '/harness-latest.json': { version: '1.2.3', targets: { linux: { url: 'https://x/orrery.tar.gz', size: 7 } } },
  '/orrery.tar.gz': { size: 7 },
  '/@getorrery%2Fapp/1.2.3': { version: '1.2.3' },
  '/or/re/orrery-proto': '{"vers":"1.2.2","yanked":false}\n{"vers":"1.2.3","yanked":false}\n',
};

test('a whole harness release has nothing wrong', async () => {
  assert.equal(crateIndex('orrery-proto'), 'https://index.crates.io/or/re/orrery-proto');
  assert.deepEqual(await harness({ expect: '1.2.3' }, web(released), names), []);
});

test('a harness release names every part that is missing', async () => {
  const bad = await harness({ expect: '1.2.4' }, web({
    '/harness-latest.json': released['/harness-latest.json'],
    '/orrery.tar.gz': { size: 6 },
    '/or/re/orrery-proto': '{"vers":"1.2.2","yanked":false}\n',
  }), names);
  const all = bad.join('\n');
  assert.equal(bad.length, 4, all);
  assert.match(all, /says 1\.2\.3, not 1\.2\.4/);
  assert.match(all, /is 6 bytes, the manifest says 7/);
  assert.match(all, /getorrery%2Fapp\/1\.2\.3 answered 404/);
  assert.match(all, /orrery-proto 1\.2\.3 is not on crates\.io/);
  assert.match((await harness({}, web({}), names)).join(), /harness-latest\.json answered 404/);
});

const feed = (version, key, extra) => ({ version, platforms: { [key]: { url: `https://x/${key}-${version}`, signature: 's' } }, ...extra });
const app = (mac) => ({
  '/latest/download/latest.json': feed('0.30.2', 'windows-x86_64'),
  '/ade-mac-latest.json': feed(mac, 'darwin-aarch64', { dmg: `https://x/${mac}.dmg` }),
  '/changelog.json': [{ tag: 'v0.30.2' }, { tag: 'v0.30.1' }],
  '/windows-x86_64-0.30.2': { size: 1 },
  [`/darwin-aarch64-${mac}`]: { size: 1 },
  [`/${mac}.dmg`]: { size: 1 },
});

test('desktop: both feeds, their files and the changelog agree', async () => {
  assert.deepEqual(await desktop({ expect: '0.30.2' }, web(app('0.30.2'))), []);
  assert.match((await desktop({}, web(app('0.30.1')))).join(), /ade-mac-latest\.json says 0\.30\.1/);
  assert.deepEqual(await desktop({ windowsOnly: true }, web(app('0.30.1'))), []);
  const old = await desktop({}, web({ ...app('0.30.2'), '/changelog.json': [{ tag: 'v0.30.1' }] }));
  assert.match(old.join(), /changelog\.json starts with v0\.30\.1/);
  const { '/0.30.2.dmg': _, ...noDmg } = app('0.30.2');
  assert.match((await desktop({}, web(noDmg))).join(), /0\.30\.2\.dmg answered 404/);
});

test('site: the installers are the checkout\'s, whatever its line endings', async () => {
  const local = (p) => (p.endsWith('.html') ? '<title>Orrery</title>' : 'one\r\ntwo\r\n');
  const pages = { '.dev/': '<html><title>Orrery</title>', '/docs/': 'docs', '/install.sh': 'one\ntwo\n', '/install.ps1': 'one\ntwo\n' };
  assert.deepEqual(await site({}, web(pages), local), []);
  const bad = await site({}, web({ ...pages, '/install.sh': 'older\n' }), local);
  assert.equal(bad.length, 1);
  assert.match(bad[0], /install\.sh is not this checkout's/);
});
