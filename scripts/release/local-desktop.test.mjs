// node --test scripts/release/local-desktop.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { changelogEntry, held, mayUpload, notesFor, parseArgs, publishPlan, uploads } from './local-desktop.mjs';

test('options: one verb, its own flags, a typo says what exists', () => {
  assert.deepEqual(parseArgs(['build']), { verb: 'build', dryRun: false, build: true, yes: false, summary: null });
  assert.deepEqual(parseArgs(['build', '--dry-run', '--no-build']), { verb: 'build', dryRun: true, build: false, yes: false, summary: null });
  assert.deepEqual(parseArgs(['publish', '--yes', '--summary', 'It is faster.']), { verb: 'publish', dryRun: false, build: true, yes: true, summary: 'It is faster.' });
  assert.throws(() => parseArgs([]), /build .*status.*publish/);
  assert.throws(() => parseArgs(['publish', '--dry-run']), /go with build/);
  assert.throws(() => parseArgs(['build', '--yes']), /goes with publish/);
  assert.throws(() => parseArgs(['build', '--summary', 'x']), /goes with publish/);
  assert.throws(() => parseArgs(['publish', '--summary']), /one sentence/);
  assert.throws(() => parseArgs(['publish', '--summary', '--yes']), /one sentence/);
  assert.throws(() => parseArgs(['biuld']), /unknown argument "biuld"/);
});

test('a build uploads its installers and signatures, never what was staged', () => {
  assert.deepEqual(uploads(['stage', 'app', 'Orrery_0.30.0_x64-setup.exe', 'Orrery_0.30.0_x64-setup.exe.sig']), [
    'Orrery_0.30.0_x64-setup.exe', 'Orrery_0.30.0_x64-setup.exe.sig',
  ]);
  assert.deepEqual(uploads(['Orrery_0.30.0_aarch64.app.tar.gz.sig', 'Orrery_0.30.0_aarch64.dmg', 'Orrery_0.30.0_aarch64.app.tar.gz', 'dmg', 'notes.txt']), [
    'Orrery_0.30.0_aarch64.app.tar.gz', 'Orrery_0.30.0_aarch64.app.tar.gz.sig', 'Orrery_0.30.0_aarch64.dmg',
  ]);
});

test('a platform is there only with its signature', () => {
  const win = ['Orrery_0.30.0_x64-setup.exe', 'Orrery_0.30.0_x64-setup.exe.sig'];
  const mac = ['Orrery_0.30.0_aarch64.dmg', 'Orrery_0.30.0_aarch64.app.tar.gz', 'Orrery_0.30.0_aarch64.app.tar.gz.sig'];
  assert.deepEqual(held([]), { windows: false, mac: false, latest: false });
  assert.deepEqual(held([win[0]]), { windows: false, mac: false, latest: false });
  assert.deepEqual(held([...win, 'latest.json']), { windows: true, mac: false, latest: true });
  assert.deepEqual(held([...win, ...mac]), { windows: true, mac: true, latest: false });
  assert.equal(held(mac.slice(1)).mac, false, 'no .dmg: the site has nothing to hand a person');
});

test('a published release takes the Mac, never a second Windows installer', () => {
  assert.equal(mayUpload(null, 'win32'), null);
  assert.equal(mayUpload(true, 'win32'), null);
  assert.equal(mayUpload(false, 'darwin'), null);
  assert.match(mayUpload(false, 'win32'), /already published/);
});

test('publish: Windows first, the Mac may join later', () => {
  const none = { windows: false, mac: false, latest: false };
  assert.match(publishPlan(null, none).error, /run `build` first/);
  assert.match(publishPlan(true, { ...none, mac: true }).error, /no signed Windows installer/);
  assert.deepEqual(publishPlan(true, { ...none, windows: true }), {
    release: true, latestJson: true, require: 'windows-x86_64', macFeed: false,
  });
  assert.deepEqual(publishPlan(true, { windows: true, mac: true, latest: false }), {
    release: true, latestJson: true, require: 'windows-x86_64,darwin-aarch64', macFeed: true,
  });
  // Published with Windows only, the Mac built since: latest.json gains it, the release is not published twice.
  assert.deepEqual(publishPlan(false, { windows: true, mac: true, latest: true }), {
    release: false, latestJson: true, require: 'windows-x86_64,darwin-aarch64', macFeed: true,
  });
  // Published and nothing new: nothing to write.
  assert.deepEqual(publishPlan(false, { windows: true, mac: false, latest: true }), {
    release: false, latestJson: false, require: 'windows-x86_64', macFeed: false,
  });
});

test('the notes are the changelog section of the version; none or an empty one refuses with the fix', () => {
  const log = '# Changes\n\n## 0.30.2\n\n- Fixed a.\n- Fixed b.\n\n## 0.30.1\n\n- Old.\n';
  assert.equal(notesFor('0.30.2', log), '- Fixed a.\n- Fixed b.');
  assert.equal(notesFor('0.30.1', log), '- Old.');
  assert.throws(() => notesFor('0.30.3', log), /no "## 0.30.3": write what changed/);
  assert.throws(() => notesFor('0.30.4', '## 0.30.4\n\n## 0.30.3\n- x'), /is empty/);
});

test('the changelog entry has one item per bullet, in the shape the site reads', () => {
  const at = { version: '0.30.3', summary: 'It is faster.', ref: 'abc1234', date: new Date(2026, 11, 8) };
  assert.deepEqual(changelogEntry({ ...at, notes: 'A word first.\n\n- A new pane.\n  It splits.\n- Views no longer stop.' }), {
    tag: 'v0.30.3', channel: 'beta', date: 'December 8, 2026', ref: 'abc1234', summary: 'It is faster.',
    commits: [
      { type: 'feat', hash: 'abc1234', scope: 'desktop', msg: 'A new pane. It splits.' },
      { type: 'fix', hash: 'abc1234', scope: 'desktop', msg: 'Views no longer stop.' },
    ],
  });
  assert.deepEqual(changelogEntry({ ...at, notes: 'Only a sentence.' }).commits.map((c) => c.msg), ['Only a sentence.']);
});
