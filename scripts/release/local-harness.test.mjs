// node --test scripts/release/local-harness.test.mjs
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { test } from 'node:test';
import { buildEnv, candidateBranch, parseArgs, parseEnvFile, releaseNotes, toWslPath, codemagicBuild, labelled, together } from './local-harness.mjs';

test('one thing to do, and the flags around it', () => {
  assert.equal(parseArgs(['patch']).kind, 'patch');
  assert.equal(parseArgs(['--dry-run']).dryRun, true);
  assert.equal(parseArgs(['--resume', 'harness-v1.2.3']).resume, 'harness-v1.2.3');
  const o = parseArgs(['release', '--no-tests', '--jobs', '12']);
  assert.deepEqual([o.tests, o.jobs], [false, 12]);
  assert.equal(parseArgs(['patch']).jobs, 6);
});

test('a command line that says nothing, or too much, is refused', () => {
  assert.throws(() => parseArgs([]), /say one of/);
  assert.throws(() => parseArgs(['patch', '--dry-run']), /say one of/);
  assert.throws(() => parseArgs(['--resume', 'v1.2.3']), /harness-vX/);
  assert.throws(() => parseArgs(['--resume']), /harness-vX/);
  assert.throws(() => parseArgs(['patch', '--jobs', 'many']), /whole number/);
  assert.throws(() => parseArgs(['minor']), /unknown argument/);
  assert.throws(() => parseArgs(['patch', '--parallel']), /unknown argument/);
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

test('the Mac builds a private branch before the push, and the tag itself on a resume', () => {
  assert.deepEqual(codemagicBuild('app', { branch: candidateBranch('harness-v0.3.5') }), { appId: 'app', workflowId: 'harness-mac', branch: 'release/harness-v0.3.5' });
  assert.deepEqual(codemagicBuild('app', { tag: 'harness-v0.3.5' }), { appId: 'app', workflowId: 'harness-mac', tag: 'harness-v0.3.5' });
});

test('a failure is named at once, what runs beside it finishes, and what comes after never starts', async () => {
  const seen = [];
  let release;
  const slow = new Promise((r) => (release = r));
  const run = together(
    [
      ['windows', async () => {
        await Promise.resolve();
        throw new Error('windows broke');
      }],
      ['linux', async () => {
        await slow;
        seen.push('linux finished');
      }],
    ],
    (name, e) => {
      seen.push(`${name}: ${e.message}`);
      release(); // linux only ends after the failure was reported
    },
  );
  await assert.rejects(run.then(() => seen.push('the push')), /windows broke/);
  assert.deepEqual(seen, ['windows: windows broke', 'linux finished']);
});

test('every failure beside another is named', async () => {
  const fail = (m) => async () => {
    throw new Error(m);
  };
  await assert.rejects(together([['a', fail('one')], ['b', fail('two')]], () => {}), /one; two/);
  await together([['a', async () => {}]], () => assert.fail('nothing failed'));
});

test('side-by-side output says which side it came from, last unfinished line included', async () => {
  const lines = [];
  const child = spawn(process.execPath, ['-e', 'process.stdout.write("one\\r\\ntwo\\nthree")'], { stdio: ['ignore', 'pipe', 'inherit'] });
  labelled(child.stdout, 'linux', (l) => lines.push(l));
  await new Promise((r) => child.stdout.on('close', r));
  assert.deepEqual(lines, ['[linux] one', '[linux] two', '[linux] three']);
});
