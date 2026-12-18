// node --test scripts/release/desktop-latest-json.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  buildLatestJson,
  buildPlatforms,
  continuesOldAde,
  missingRequired,
  onlyPlatform,
  pickInstallers,
} from './desktop-latest-json.mjs';

const files = ['Orrery_0.30.0_x64-setup.exe', 'Orrery_0.30.0_x64-setup.exe.sig', 'Orrery_0.30.0_aarch64.app.tar.gz', 'Orrery_0.30.0_aarch64.dmg', 'notes.md'];

test('each platform key takes its update payload, never the dmg', () => {
  assert.deepEqual(pickInstallers(files), [
    { key: 'windows-x86_64', file: 'Orrery_0.30.0_x64-setup.exe' },
    { key: 'darwin-aarch64', file: 'Orrery_0.30.0_aarch64.app.tar.gz' },
  ]);
  assert.deepEqual(pickInstallers(['notes.md']), []);
});

test('the feed is Tauri\'s format, with release download urls', () => {
  const platforms = buildPlatforms('kouji-dev/orrery-releases', 'v0.30.0', [
    { key: 'windows-x86_64', file: 'Orrery_0.30.0_x64-setup.exe', signature: 'c2ln' },
  ]);
  const json = buildLatestJson({ version: '0.30.0', notes: 'n', pubDate: 'd', platforms });
  assert.deepEqual(Object.keys(json), ['version', 'notes', 'pub_date', 'platforms']);
  assert.deepEqual(json.platforms['windows-x86_64'], {
    signature: 'c2ln',
    url: 'https://github.com/kouji-dev/orrery-releases/releases/download/v0.30.0/Orrery_0.30.0_x64-setup.exe',
  });
});

test('--only keeps one platform and refuses without it; --require names what is missing', () => {
  const both = [{ key: 'windows-x86_64' }, { key: 'darwin-aarch64' }];
  assert.deepEqual(onlyPlatform(both, 'darwin'), [{ key: 'darwin-aarch64' }]);
  assert.throws(() => onlyPlatform([{ key: 'windows-x86_64' }], 'darwin'), /no signed darwin/);
  assert.deepEqual(missingRequired([{ key: 'windows-x86_64' }], 'windows-x86_64,darwin-aarch64'), ['darwin-aarch64']);
  assert.deepEqual(missingRequired(both, ''), []);
});

test('only a version past the old ADE\'s last is published', () => {
  assert.equal(continuesOldAde('0.30.0'), true);
  assert.equal(continuesOldAde('v0.29.2'), true);
  assert.equal(continuesOldAde('1.0.0-beta.1'), true);
  assert.equal(continuesOldAde('0.29.1'), false);
  assert.equal(continuesOldAde('0.5.0'), false);
  assert.equal(continuesOldAde('latest'), false);
});

test('the script writes the feed the desktop app\'s Rust test reads (tests/fixtures/latest.json)', async () => {
  const { execFileSync } = await import('node:child_process');
  const { mkdtempSync, writeFileSync, readFileSync, rmSync } = await import('node:fs');
  const { tmpdir } = await import('node:os');
  const { join } = await import('node:path');
  const { fileURLToPath } = await import('node:url');
  const dir = mkdtempSync(join(tmpdir(), 'latest-json-'));
  try {
    writeFileSync(join(dir, 'Orrery_0.30.0_x64-setup.exe'), 'setup');
    writeFileSync(join(dir, 'Orrery_0.30.0_x64-setup.exe.sig'), 'c2lnLXdpbg==');
    writeFileSync(join(dir, 'Orrery_0.30.0_aarch64.app.tar.gz'), 'app');
    writeFileSync(join(dir, 'Orrery_0.30.0_aarch64.app.tar.gz.sig'), 'c2lnLW1hYw==');
    const out = join(dir, 'latest.json');
    const script = fileURLToPath(new URL('./desktop-latest-json.mjs', import.meta.url));
    execFileSync(process.execPath, [script, '--version', '0.30.0', '--dir', dir,
      '--out', out, '--repo', 'kouji-dev/orrery-releases', '--notes', 'New desktop app'], { stdio: 'pipe' });
    const fixture = new URL('../../harness/clients/desktop/tests/fixtures/latest.json', import.meta.url);
    const written = JSON.parse(readFileSync(out, 'utf8'));
    const committed = JSON.parse(readFileSync(fixture, 'utf8'));
    assert.ok(!Number.isNaN(Date.parse(written.pub_date)));
    // Only the date moves: anything else that changes here must change the fixture, and the Rust test with it.
    assert.deepEqual({ ...written, pub_date: '' }, { ...committed, pub_date: '' });
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
