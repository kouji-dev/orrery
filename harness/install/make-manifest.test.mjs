// node --test harness/install/make-manifest.test.mjs
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { buildManifest, TARGETS, tripleOf } from './make-manifest.mjs';

const hex = (s) => createHash('sha256').update(s).digest('hex');

function release(files) {
  const dir = mkdtempSync(join(tmpdir(), 'orrery-manifest-'));
  for (const [name, body] of Object.entries(files)) writeFileSync(join(dir, name), body);
  return dir;
}

test('tripleOf reads the archive name', () => {
  assert.equal(tripleOf('orrery-1.2.3-x86_64-unknown-linux-musl.tar.gz', '1.2.3'), 'x86_64-unknown-linux-musl');
  assert.equal(tripleOf('orrery-1.2.3-x86_64-pc-windows-msvc.zip', '1.2.3'), 'x86_64-pc-windows-msvc');
  assert.equal(tripleOf('orrery-1.2.4-x86_64-pc-windows-msvc.zip', '1.2.3'), null);
  assert.equal(tripleOf('SHA256SUMS', '1.2.3'), null);
});

test('every target gets url, sha256 and size; SHA256SUMS matches', () => {
  const files = Object.fromEntries(
    TARGETS.map((t) => [`orrery-0.3.0-${t}.${t.includes('windows') ? 'zip' : 'tar.gz'}`, `bytes of ${t}`]),
  );
  const dir = release({ ...files, 'git-0.3.0-x86_64-pc-windows-msvc-rust.zip': 'git', 'notes.md': 'x' });
  const { manifest, sums } = buildManifest({
    version: '0.3.0', dir, baseUrl: 'https://example.test/dl/', pubDate: '2026-10-13T00:00:00Z',
  });
  assert.equal(manifest.tag, 'harness-v0.3.0');
  assert.deepEqual(Object.keys(manifest.targets).sort(), [...TARGETS].sort());
  const linux = manifest.targets['x86_64-unknown-linux-musl'];
  assert.equal(linux.url, 'https://example.test/dl/orrery-0.3.0-x86_64-unknown-linux-musl.tar.gz');
  assert.equal(linux.sha256, hex('bytes of x86_64-unknown-linux-musl'));
  assert.equal(linux.size, 'bytes of x86_64-unknown-linux-musl'.length);
  // Every asset is summed, the extension zip too; only orrery archives are targets.
  assert.equal(sums.trim().split('\n').length, TARGETS.length + 1);
  assert.match(sums, new RegExp(`^${hex('git')}  git-0\\.3\\.0-x86_64-pc-windows-msvc-rust\\.zip$`, 'm'));
  assert.match(sums, new RegExp(`^${linux.sha256}  orrery-0\.3\.0-x86_64-unknown-linux-musl\.tar\.gz$`, 'm'));
});

test('a missing target fails loudly, naming it', () => {
  const dir = release({ 'orrery-0.3.0-x86_64-unknown-linux-musl.tar.gz': 'a' });
  assert.throws(() => buildManifest({ version: '0.3.0', dir, baseUrl: 'x' }), /aarch64-unknown-linux-musl/);
  assert.doesNotThrow(() => buildManifest({ version: '0.3.0', dir, baseUrl: 'x', require: [] }));
});

test('a non-semver version is refused', () => {
  assert.throws(() => buildManifest({ version: 'v0.3', dir: '.', baseUrl: 'x' }), /not semver/);
});
