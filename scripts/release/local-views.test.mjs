// node --test scripts/release/local-views.test.mjs
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { crc32, inflateRawSync } from 'node:zlib';
import {
  checkList, listEntry, mergeEntries, packView, parseArgs, parseToml, pickFolders, readView, releaseDecision, stagedFiles, sumFor, zip,
} from './local-views.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');

/** The zip's entries, read back the way the registry's unpacker reads them (central directory, stored or deflated). */
function unzip(bytes) {
  const eocd = bytes.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06]));
  assert.ok(eocd >= 0, 'an end of central directory');
  let at = bytes.readUInt32LE(eocd + 16);
  const out = {};
  for (let i = 0; i < bytes.readUInt16LE(eocd + 10); i++) {
    assert.equal(bytes.readUInt32LE(at), 0x02014b50);
    const method = bytes.readUInt16LE(at + 10);
    const crc = bytes.readUInt32LE(at + 16);
    const size = bytes.readUInt32LE(at + 20);
    const nameLen = bytes.readUInt16LE(at + 28);
    const local = bytes.readUInt32LE(at + 42);
    const name = bytes.subarray(at + 46, at + 46 + nameLen).toString('utf8');
    assert.equal(bytes.readUInt32LE(local), 0x04034b50);
    const start = local + 30 + bytes.readUInt16LE(local + 26) + bytes.readUInt16LE(local + 28);
    const raw = bytes.subarray(start, start + size);
    const data = method === 8 ? inflateRawSync(raw) : Buffer.from(raw);
    assert.equal(crc32(data), crc, `${name}: crc`);
    out[name] = data.toString('utf8');
    at += 46 + nameLen + bytes.readUInt16LE(at + 30) + bytes.readUInt16LE(at + 32);
  }
  return out;
}

const MANIFEST = `# a comment
api = "orrery-ext/2"
runtime = "none"

[extension]
id = "demo"
version = "0.2.0"

[listing]
title       = "Demo"   # trailing comment
description = "A view that shows what a demo is, in a tab."

[requires]
spawn = ["git",
  "gh", # on two lines
]
read  = []
write = false

[surface.demo]
entry = "views/panel.tsx"
place = "tab"
`;

test('options: one verb, its own flags', () => {
  assert.deepEqual(parseArgs(['build', '--only', 'files,review']), { verb: 'build', only: ['files', 'review'], yes: false });
  assert.deepEqual(parseArgs(['publish', '--yes']), { verb: 'publish', only: null, yes: true });
  assert.throws(() => parseArgs([]), /build .*status.*publish/);
  assert.throws(() => parseArgs(['build', '--yes']), /goes with publish/);
  assert.throws(() => parseArgs(['status', '--only', 'x']), /goes with build/);
  assert.throws(() => parseArgs(['biuld']), /unknown argument "biuld"/);
});

test('the views released: every folder of views/ but performance, Changes included, no example', () => {
  const names = readdirSync(join(root, 'harness', 'extensions', 'views'));
  const picked = pickFolders(names);
  for (const n of ['performance']) assert.ok(!picked.includes(`harness/extensions/views/${n}`), n);
  assert.ok(picked.includes('harness/extensions/views/changes'));
  assert.ok(picked.every((p) => p.startsWith('harness/extensions/views/')));
  assert.ok(picked.includes('harness/extensions/views/files'));
});

test('a manifest is read: id, version, listing, the [requires] keys that ask for something', () => {
  const v = readView(MANIFEST, 'demo/orrery.toml');
  assert.deepEqual(v, { id: 'demo', version: '0.2.0', title: 'Demo', description: 'A view that shows what a demo is, in a tab.', capabilities: ['spawn'] });
});

test('an inline table is kept as written, not refused', () => {
  const doc = parseToml('[action.status.returns]\nbranch = { type = "string", description = "The branch." }\nahead = "number"');
  assert.equal(doc.action.status.returns.branch, '{ type = "string", description = "The branch." }');
  assert.equal(doc.action.status.returns.ahead, 'number');
});

test('a manifest is refused with its fix', () => {
  assert.throws(() => readView(MANIFEST.replace('in a tab.', 'in a tab'), 'p'), /end with a full stop.*\[listing\]/);
  assert.throws(() => readView(MANIFEST.replace('title       = "Demo"', 'title = "D"'), 'p'), /2 to 32/);
  assert.throws(() => readView(`${MANIFEST}rust = "views/line"\n`, 'p'), /Rust view is not supported yet/);
  assert.throws(() => readView(MANIFEST.replace('"none"', '"process"'), 'p'), /only JSX views/);
});

test('the stage holds the manifest, the README and views/, never the junk', () => {
  const dir = mkdtempSync(join(tmpdir(), 'views-test-'));
  try {
    const put = (p, text = 'x') => {
      mkdirSync(dirname(join(dir, p)), { recursive: true });
      writeFileSync(join(dir, p), text);
    };
    for (const p of ['orrery.toml', 'README.md', 'package.json', 'tsconfig.json', 'views/panel.tsx', 'views/lib/a.ts', 'views/x.wasm',
      'views/node_modules/m/index.js', 'views/target/t', 'views/test/a.test.ts', 'test/b.test.ts', 'node_modules/n.js', 'target/t', 'src/s.rs']) put(p);
    assert.deepEqual(stagedFiles(dir), ['README.md', 'orrery.toml', 'views/lib/a.ts', 'views/panel.tsx']);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('the zip is valid, flat, with LF line ends, and the same bytes every time', () => {
  const dir = mkdtempSync(join(tmpdir(), 'views-test-'));
  try {
    mkdirSync(join(dir, 'views'));
    writeFileSync(join(dir, 'orrery.toml'), MANIFEST.replace(/\n/g, '\r\n'));
    writeFileSync(join(dir, 'views', 'panel.tsx'), 'export default 1;\r\n');
    const a = packView(dir);
    assert.deepEqual(unzip(a), { 'orrery.toml': MANIFEST, 'views/panel.tsx': 'export default 1;\n' });
    assert.ok(a.equals(packView(dir)), 'deterministic');
    assert.ok(zip([{ name: 'b', data: Buffer.from('1') }]).equals(zip([{ name: 'b', data: Buffer.from('1') }])));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('a real view zips', () => {
  const files = Object.keys(unzip(packView(join(root, 'harness', 'extensions', 'views', 'review')))).sort();
  assert.ok(files.includes('orrery.toml') && files.includes('views/panel.tsx'));
  assert.ok(files.every((f) => f === 'orrery.toml' || f === 'README.md' || f.startsWith('views/')), files.join());
});

test('publish: create, upload into an empty release, skip the same zip, refuse another', () => {
  assert.deepEqual(releaseDecision(null, 'aa', 'p'), { action: 'create' });
  assert.deepEqual(releaseDecision({ sha: null }, 'aa', 'p'), { action: 'upload' });
  assert.deepEqual(releaseDecision({ sha: 'aa' }, 'aa', 'p'), { action: 'skip' });
  assert.match(releaseDecision({ sha: 'bb' }, 'aa', 'x/orrery.toml').error, /bump `\[extension\] version` in x\/orrery\.toml/);
  assert.equal(sumFor('AB12  demo-0.2.0-none.zip\n', 'demo-0.2.0-none.zip'), 'ab12');
  assert.equal(sumFor('ab12  other.zip', 'demo-0.2.0-none.zip'), null);
});

test('the entry passes the list check; added kept, updated moves with the version', () => {
  const e = listEntry(readView(MANIFEST, 'p'));
  assert.equal(e.source, 'github:kouji-dev/orrery-releases#demo@0.2.0');
  assert.deepEqual(e.kinds, ['ui']);
  assert.deepEqual(e.groups, ['workspace']);
  assert.equal(e.builtin, false);
  const builtin = { id: 'git', name: 'Git', description: 'd', author: 'kouji-dev', source: 'github:a/b', repository: 'https://x', version: '0.5.0', builtin: true };
  const first = mergeEntries({ schema: 1, extensions: [builtin] }, [e], '2026-12-01');
  assert.deepEqual(checkList(first), []);
  assert.deepEqual(first.extensions[0], builtin, 'others untouched');
  assert.equal(first.extensions[1].added, '2026-12-01');
  const same = mergeEntries(first, [e], '2026-12-05');
  assert.equal(same.extensions[1].updated, '2026-12-01');
  const bumped = mergeEntries(first, [{ ...e, version: '0.3.0' }], '2026-12-07');
  assert.deepEqual([bumped.extensions[1].added, bumped.extensions[1].updated], ['2026-12-01', '2026-12-07']);
  assert.throws(() => mergeEntries({ schema: 1, extensions: [{ ...builtin, id: 'demo' }] }, [e], '2026-12-01'), /already listed as a harness built-in/);
  assert.match(checkList({ schema: 1, extensions: [{ ...e, kinds: ['view'], groups: ['desk'] }] }).join(), /kinds.*groups/);
  // What the harness release writes for a built-in: where its zip is.
  assert.deepEqual(checkList({ schema: 1, extensions: [{ ...e, release: { tag: 'harness-v0.6.1', lang: 'rust' } }] }), []);
  assert.match(checkList({ schema: 1, extensions: [{ ...e, release: { tag: 'v1' } }] }).join(), /release/);
});
