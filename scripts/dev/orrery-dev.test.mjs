import assert from 'node:assert/strict';
import { test } from 'node:test';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { devBinary, devHome, feedsTheBuild, safeToReset, targetDir, withExtensionSources } from './orrery-dev.mjs';

const exe = process.platform === 'win32' ? 'orrery.exe' : 'orrery';

test('the dev home is ORRERY_HOME, else ~/.orrery-dev, never ~/.orrery', () => {
  assert.equal(devHome({ ORRERY_HOME: 'D:/dev-home' }), 'D:/dev-home');
  assert.equal(devHome({}), join(homedir(), '.orrery-dev'));
  assert.equal(devHome({ ORRERY_HOME: '' }), join(homedir(), '.orrery-dev'));
});

test('CARGO_TARGET_DIR wins; the binaries are <target>/<profile>/orrery', () => {
  assert.equal(targetDir({ CARGO_TARGET_DIR: 'T' }), 'T');
  assert.equal(devBinary('T'), join('T', 'debug', exe));
  assert.equal(devBinary('T', 'release'), join('T', 'release', exe));
});

test('reset never deletes the installed home', () => {
  assert.equal(safeToReset(join(homedir(), '.orrery')), false);
  assert.equal(safeToReset(join(homedir(), '.orrery-dev')), true);
});

test('only build inputs count as a newer change', () => {
  assert.equal(feedsTheBuild('harness/core/crates/orrery-cli/src/main.rs'), true);
  assert.equal(feedsTheBuild('harness/extensions/crates/orrery-ext-git/orrery.toml'), true);
  assert.equal(feedsTheBuild('Cargo.lock'), true);
  assert.equal(feedsTheBuild('harness/docs/manual-testing.md'), false);
  assert.equal(feedsTheBuild('harness/xtask/src/dev_extensions.rs'), false);
});

test('extensionSources is added once, into [registry], keeping everything else', () => {
  const folder = 'C:\\t\\debug\\extensions';
  assert.equal(withExtensionSources('', folder), '[registry]\nextensionSources = ["C:/t/debug/extensions"]\n');
  assert.equal(
    withExtensionSources('# mine\n[ui]\ndefault = "ratatui"\n', folder),
    '# mine\n[ui]\ndefault = "ratatui"\n\n[registry]\nextensionSources = ["C:/t/debug/extensions"]\n',
  );
  assert.equal(
    withExtensionSources('[registry]\nindex = "x.json"\n', folder),
    '[registry]\nextensionSources = ["C:/t/debug/extensions"]\nindex = "x.json"\n',
  );
  const set = '[registry]\nextensionSources = ["D:/other"]\n';
  assert.equal(withExtensionSources(set, folder), set);
});
