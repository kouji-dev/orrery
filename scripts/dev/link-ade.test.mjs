import assert from 'node:assert/strict';
import { test } from 'node:test';

import { hashed, packOf, withLinks } from './link-ade.mjs';

const YAML = "# Settings only\nallowBuilds:\n  esbuild: true\n";

test('the link block is added once, replaced on a re-run, and removed by --undo', () => {
  const one = withLinks(YAML, { '@getorrery/chat': '.orrery-dev/packages/getorrery-chat-0.3.6.tgz' }, 'C:\\orrery');
  assert.match(one, /overrides:\n  '@getorrery\/chat': 'file:\.orrery-dev\/packages\/getorrery-chat-0\.3\.6\.tgz'/);
  assert.match(one, /local packs from C:\/orrery/);
  const two = withLinks(one, { '@getorrery/ui': 'x.tgz' }, 'C:\\orrery');
  assert.equal(two.match(/ade:link begin/g).length, 1);
  assert.doesNotMatch(two, /getorrery\/chat/);
  assert.equal(withLinks(two, null), YAML);
});

test('an ADE that already has overrides is not edited behind its back', () => {
  assert.throws(() => withLinks(`${YAML}overrides:\n  a: b\n`, { x: 'y' }, '.'), /merge the links into it by hand/);
});

test('a pack is named after its content, so a rebuilt one is a new path pnpm installs', () => {
  const a = hashed('getorrery-chat-0.3.6.tgz', Buffer.from('one'));
  const b = hashed('getorrery-chat-0.3.6.tgz', Buffer.from('two'));
  assert.match(a, /^getorrery-chat-0\.3\.6-[0-9a-f]{8}\.tgz$/);
  assert.notEqual(a, b);
  assert.equal(packOf(['getorrery-chat-core-0.3.6-12345678.tgz', a], 'getorrery-chat-0.3.6.tgz'), a);
  assert.equal(packOf(['getorrery-chat-0.3.6.tgz', 'getorrery-chat-0.3.6-xyz.tgz'], 'getorrery-chat-0.3.6.tgz'), undefined);
});
