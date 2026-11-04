// node --test scripts/release/local-harness.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { buildEnv, parseArgs, parseEnvFile, releaseNotes, toWslPath, codemagicBuild } from './local-harness.mjs';

test('one thing to do, and the flags around it', () => {
  assert.equal(parseArgs(['patch']).kind, 'patch');
  assert.equal(parseArgs(['--dry-run']).dryRun, true);
  assert.equal(parseArgs(['--resume', 'harness-v1.2.3']).resume, 'harness-v1.2.3');
  const o = parseArgs(['release', '--no-tests', '--parallel', '--jobs', '12']);
  assert.deepEqual([o.tests, o.parallel, o.jobs], [false, true, 12]);
  assert.equal(parseArgs(['patch']).jobs, 6);
});

test('a command line that says nothing, or too much, is refused', () => {
  assert.throws(() => parseArgs([]), /say one of/);
  assert.throws(() => parseArgs(['patch', '--dry-run']), /say one of/);
  assert.throws(() => parseArgs(['--resume', 'v1.2.3']), /harness-vX/);
  assert.throws(() => parseArgs(['--resume']), /harness-vX/);
  assert.throws(() => parseArgs(['patch', '--jobs', 'many']), /whole number/);
  assert.throws(() => parseArgs(['minor']), /unknown argument/);
});

test('an env file keeps = in a value and skips comments', () => {
  assert.deepEqual(parseEnvFile('# note\n\nA=1\r\nB=x=y==\nnot a line\n'), { A: '1', B: 'x=y==' });
});

test('a Windows path as WSL sees it', () => {
  assert.equal(toWslPath('C:\\Users\\me\\orrery-build'), '/mnt/c/Users/me/orrery-build');
  assert.equal(toWslPath('D:/x/y'), '/mnt/d/x/y');
  assert.throws(() => toWslPath('/home/me'), /not a Windows path/);
});

test('the build profile matches the workflow, static on Windows only', () => {
  const win = buildEnv({ worktree: 'C:/w', epoch: 5, jobs: 6, target: 'x86_64-pc-windows-msvc' });
  assert.equal(win.CARGO_PROFILE_RELEASE_CODEGEN_UNITS, '1');
  assert.equal(win.CARGO_PROFILE_RELEASE_STRIP, 'symbols');
  assert.equal(win.CARGO_INCREMENTAL, '0');
  assert.equal(win.SOURCE_DATE_EPOCH, '5');
  assert.match(win.RUSTFLAGS, /--remap-path-prefix=C:\/w=\/build -C target-feature=\+crt-static/);
  assert.doesNotMatch(buildEnv({ worktree: '/w', epoch: 5, jobs: 6, target: 'aarch64-apple-darwin' }).RUSTFLAGS, /crt-static/);
});

test('the notes name the version and hold the commits', () => {
  const notes = releaseNotes('harness-v1.2.3', '- a change');
  assert.match(notes, /^Orrery harness v1\.2\.3:/);
  assert.match(notes, /install\.ps1/);
  assert.match(notes, /- a change\n$/);
});

test('codemagicBuild builds the tag itself, so a draft check can match it', () => {
  assert.deepEqual(codemagicBuild('app', 'harness-v0.3.3'), { appId: 'app', workflowId: 'harness-mac', tag: 'harness-v0.3.3' });
});
