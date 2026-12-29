// node --test scripts/release/desktop-package.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { artifacts, binDir, cargoArgs, stageArgs, infoPlist, makensisArgs, makensisCandidates, parseArgs } from './desktop-package.mjs';

test('options: release by default, debug to try quickly, a typo says what exists', () => {
  assert.deepEqual(parseArgs([]), { profile: 'release', out: 'dist-desktop', sign: false, build: true, target: null });
  assert.deepEqual(parseArgs(['--profile', 'debug', '--sign', '--no-build', '--out', 'x']), {
    profile: 'debug', out: 'x', sign: true, build: false, target: null,
  });
  assert.throws(() => parseArgs(['--profile', 'fast']), /release or debug/);
  assert.throws(() => parseArgs(['--sing']), /--sign/);
});

test('the files are named as the old ADE\'s, so its feed and updater take them', () => {
  assert.equal(artifacts('0.30.0', 'win32').setup, 'Orrery_0.30.0_x64-setup.exe');
  assert.match(artifacts('0.30.0', 'win32').payloads[0], /-setup\.exe$/);
  assert.throws(() => artifacts('0.30.0', 'linux'), /Windows and macOS/);
});

test('the Mac update archive carries its version in the signed name, as the setup does', () => {
  const mac = artifacts('0.30.0', 'darwin');
  assert.equal(mac.archive, 'Orrery_0.30.0_aarch64.app.tar.gz');
  assert.deepEqual(mac.payloads, [mac.archive]);
  // What the updater reads from the signed name (update.rs `signed_version`): the part that parses as a version.
  assert.equal(mac.archive.split('_').find((p) => /^\d+\.\d+\.\d+$/.test(p)), '0.30.0');
});

test('both binaries are built, into the shared target when set', () => {
  assert.deepEqual(cargoArgs('win32', 'release'), ['build', '--release', '-p', 'orrery-desktop', '-p', 'orrery-cli', '-j', '6']);
  assert.ok(cargoArgs('darwin', 'debug', 'x64').includes('aarch64-apple-darwin'));
  assert.ok(!cargoArgs('darwin', 'release', 'arm64').includes('--target'));
  assert.ok(!cargoArgs('darwin', 'debug').includes('--release'));
  assert.ok(binDir({ CARGO_TARGET_DIR: 'T' }, 'win32', 'debug').endsWith('debug'));
  assert.ok(binDir({ CARGO_TARGET_DIR: 'T' }, 'darwin', 'release', 'x64').includes('aarch64-apple-darwin'));
  assert.ok(binDir({ CARGO_TARGET_DIR: 'T' }, 'darwin', 'release', 'arm64').endsWith('release'));
});

test('makensis gets the version, the staged binaries and the output', () => {
  const args = makensisArgs('0.30.0', 'S', 'O.exe');
  assert.ok(args.includes('/DVERSION=0.30.0') && args.includes('/DSTAGE=S') && args.includes('/DOUTFILE=O.exe'));
  assert.match(args.at(-1), /installer\.nsi$/);
  assert.equal(makensisCandidates({ MAKENSIS: 'm.exe' })[0], 'm.exe');
  assert.ok(makensisCandidates({ LOCALAPPDATA: 'L' }).some((c) => c.includes('tauri')));
});

test('Info.plist gets the version, and refuses one that is not x.y.z', () => {
  assert.equal(infoPlist('<string>@VERSION@</string>@VERSION@', '0.30.0'), '<string>0.30.0</string>0.30.0');
  assert.equal(infoPlist('@VERSION@', '0.31.0-beta.1'), '0.31.0-beta.1');
  assert.throws(() => infoPlist('@VERSION@', 'x'), /x\.y\.z/);
});

test("Orrery's own extensions are staged for the app, never into the person's home", () => {
  assert.deepEqual(stageArgs('release'), ['xtask', 'dev-extensions', '--shipped', '--profile', 'release', '--no-install']);
  assert.deepEqual(stageArgs('release', true).slice(-2), ['--package', 'orrery-desktop']);
  assert.deepEqual(stageArgs('release', true, 'x86_64-pc-windows-msvc').slice(-2), ['--target', 'x86_64-pc-windows-msvc']);
});

test('Windows is built from Linux with --target: its own folder, makensis with dashes', () => {
  assert.equal(parseArgs(['--target', 'x86_64-pc-windows-msvc']).target, 'x86_64-pc-windows-msvc');
  assert.throws(() => parseArgs(['--target', 'aarch64-pc-windows-msvc']), /only x86_64-pc-windows-msvc/);
  assert.ok(binDir({}, 'linux', 'release', 'x64', 'x86_64-pc-windows-msvc').replaceAll('\\', '/').endsWith('target/x86_64-pc-windows-msvc/release'));
  assert.equal(makensisArgs('1.2.3', 's', 'o', 'linux')[1], '-DVERSION=1.2.3');
  assert.equal(makensisArgs('1.2.3', 's', 'o', 'win32')[1], '/DVERSION=1.2.3');
});
