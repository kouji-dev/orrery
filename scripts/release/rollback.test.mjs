// node --test scripts/release/rollback.test.mjs
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { atMost, parseArgs, restoreHarness, restoreMac } from './rollback.mjs';

test('options: a part and a tag of its own kind', () => {
  assert.deepEqual(parseArgs(['harness', 'harness-v0.4.0', '--dry-run']), { part: 'harness', tag: 'harness-v0.4.0', version: '0.4.0', dryRun: true });
  assert.deepEqual(parseArgs(['desktop', 'v0.30.18']), { part: 'desktop', tag: 'v0.30.18', version: '0.30.18', dryRun: false });
  for (const bad of [[], ['harness'], ['harness', 'v0.4.0'], ['desktop', 'harness-v0.4.0'], ['site', 'v1.0.0'], ['desktop', 'v1.0.0', 'v1.0.1'], ['desktop', 'v1.0.0', '--yes']]) {
    assert.throws(() => parseArgs(bad), /usage/, bad.join(' '));
  }
});

test('versions compare by number', () => {
  assert.equal(atMost('0.30.9', '0.30.18'), true);
  assert.equal(atMost('0.30.18', '0.30.18'), true);
  assert.equal(atMost('0.31.0', '0.30.18'), false);
});

/** A releases repository, one commit per `{ file: json }`. */
function repo(t, commits) {
  const dir = mkdtempSync(join(tmpdir(), 'orrery-rollback-test-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const git = (...args) => execFileSync('git', ['-C', dir, '-c', 'user.name=t', '-c', 'user.email=t@example.com', '-c', 'commit.gpgsign=false', '-c', 'core.autocrlf=false', ...args], { stdio: 'pipe' });
  git('init', '-q');
  for (const files of commits) {
    for (const [f, v] of Object.entries(files)) writeFileSync(join(dir, f), JSON.stringify(v));
    git('add', '-A');
    git('commit', '-q', '-m', 'x');
  }
  return { dir, read: (f) => JSON.parse(readFileSync(join(dir, f), 'utf8')) };
}
const builtin = (version) => ({ id: 'git', version, builtin: true });
const other = { id: 'theirs', version: '1.0.0' };

test('the harness goes back with its built-ins; what others listed since stays', (t) => {
  const { dir, read } = repo(t, [
    { 'harness-latest.json': { version: '0.4.0' }, 'extensions.json': { schema: 1, extensions: [builtin('0.3.9')] } },
    { 'extensions.json': { schema: 1, extensions: [builtin('0.4.0')] } },
    { 'harness-latest.json': { version: '0.5.0' } },
    { 'extensions.json': { schema: 1, extensions: [builtin('0.5.0'), other] } },
  ]);
  restoreHarness(dir, '0.4.0', '2026-12-24');
  assert.equal(read('harness-latest.json').version, '0.4.0');
  assert.deepEqual(read('extensions.json').extensions.map((e) => `${e.id} ${e.version}`), ['git 0.4.0', 'theirs 1.0.0']);
  assert.throws(() => restoreHarness(dir, '0.4.1', '2026-12-24'), /never at 0\.4\.1: pick one of 0\.5\.0, 0\.4\.0/);
});

test('a built-in released on its own since keeps its newer entry', (t) => {
  const view = { id: 'view', version: '2.0.0', builtin: false };
  const { dir, read } = repo(t, [
    { 'harness-latest.json': { version: '0.4.0' }, 'extensions.json': { schema: 1, extensions: [builtin('0.4.0'), { id: 'view', version: '0.4.0', builtin: true }] } },
    { 'harness-latest.json': { version: '0.5.0' } },
    { 'extensions.json': { schema: 1, extensions: [builtin('0.5.0'), view] } },
  ]);
  restoreHarness(dir, '0.4.0', '2026-12-24');
  assert.deepEqual(read('extensions.json').extensions.map((e) => `${e.id} ${e.version}`), ['git 0.4.0', 'view 2.0.0']);
});

test('a rollback of the Mac feed is undone with the newer tag', (t) => {
  const { dir, read } = repo(t, ['0.30.16', '0.30.20', '0.30.16'].map((version) => ({ 'ade-mac-latest.json': { version } })));
  assert.equal(restoreMac(dir, '0.30.20'), '0.30.20');
  assert.equal(read('ade-mac-latest.json').version, '0.30.20');
});

test('the Mac feed goes to that version, or the last one before it with a Mac', (t) => {
  const { dir, read } = repo(t, ['0.30.9', '0.30.16', '0.30.20'].map((version) => ({ 'ade-mac-latest.json': { version } })));
  assert.equal(restoreMac(dir, '0.30.18'), '0.30.16');
  assert.equal(read('ade-mac-latest.json').version, '0.30.16');
  assert.throws(() => restoreMac(dir, '0.30.1'), /no Mac feed/);
});
