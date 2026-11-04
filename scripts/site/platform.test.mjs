// node --test scripts/site/platform.test.mjs
// The download button's choice (landing/platform.js). Drawing and the dropdown are DOM: checked in the running page.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../../landing/platform.js';

const { detectOs, chooseDownload, platformsLine } = globalThis.orreryPlatform;
const release = { exe: 'https://x/setup.exe', msi: 'https://x/a.msi' };
const withMac = { ...release, dmg: 'https://x/a.dmg' };

test('the visitor is read from the browser', () => {
  assert.equal(detectOs({ platform: 'MacIntel', userAgent: 'Macintosh', maxTouchPoints: 0 }), 'mac');
  assert.equal(detectOs({ userAgentData: { platform: 'macOS' }, userAgent: '' }), 'mac');
  assert.equal(detectOs({ platform: 'Win32', userAgent: 'Windows NT 10.0' }), 'win');
  assert.equal(detectOs({ platform: 'Linux x86_64', userAgent: 'X11; Linux' }), 'linux');
  assert.equal(detectOs({ platform: 'iPhone', userAgent: 'iPhone' }), 'phone');
  assert.equal(detectOs({ platform: 'Linux armv8l', userAgent: 'Android 14' }), 'phone');
});

test('an iPad calling itself a Mac is not a Mac', () => {
  assert.equal(detectOs({ platform: 'MacIntel', userAgent: 'Macintosh', maxTouchPoints: 5 }), 'phone');
});

test('nothing known is not a crash', () => {
  assert.equal(detectOs(undefined), 'phone');
  assert.equal(chooseDownload('win', undefined).primary.href.includes('releases/latest'), true);
});

test('a Windows visitor gets Windows first, and the Mac build in the list', () => {
  const { primary, items } = chooseDownload('win', withMac);
  assert.equal(primary.label, 'Download for Windows');
  assert.equal(primary.href, withMac.exe);
  assert.ok(items.some((i) => i.label === 'macOS' && i.href === withMac.dmg));
});

test('a Mac visitor gets the Mac build first, and Windows in the list', () => {
  const { primary, items } = chooseDownload('mac', withMac);
  assert.equal(primary.label, 'Download for Mac');
  assert.equal(primary.sub, 'Apple silicon');
  assert.equal(primary.href, withMac.dmg);
  assert.ok(items.some((i) => i.label === 'Windows' && i.href === withMac.exe));
  assert.ok(items.some((i) => i.label === 'How to open it on a Mac'));
});

test('with no Mac build, a Mac visitor is told so and nothing links to a dead file', () => {
  const { primary, items } = chooseDownload('mac', release);
  assert.equal(primary.label, 'Mac build coming soon');
  assert.ok(!primary.direct);
  const row = items.find((i) => i.label === 'macOS');
  assert.ok(row.soon);
  assert.equal(row.href, undefined);
  assert.ok(!items.some((i) => i.label === 'How to open it on a Mac'));
});

test('a phone or Linux visitor gets the list, not a Windows installer', () => {
  for (const os of ['phone', 'linux']) {
    const { primary, items } = chooseDownload(os, withMac);
    assert.equal(primary.label, 'All downloads');
    assert.ok(items.length > 0);
  }
});

test('the platforms line says what exists', () => {
  assert.match(platformsLine(release), /coming soon/);
  assert.match(platformsLine(withMac), /Apple silicon/);
});
