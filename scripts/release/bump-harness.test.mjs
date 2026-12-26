// node --test scripts/release/bump-harness.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { CRATES, cargoVersion, currentVersion, stamp, stampRequirements } from './bump-harness.mjs';

const toml = (name, v) =>
  `[package]\nname = "${name}"\nversion = "${v}"\n\n[dependencies]\nserde = { version = "1" }\n`;
// Every shipped crate at 0.0.0 or 0.1.0, in its Cargo.toml and the lockfile.
const at = (i) => `0.${i % 2}.0`;
const lock = `${CRATES.map((c, i) => `[[package]]\nname = "${c.name}"\nversion = "${at(i)}"\n\n`).join('')}[[package]]\nname = "serde"\nversion = "1.0.0"\n`;
const tomls = () => Object.fromEntries(CRATES.map((c, i) => [c.toml, toml(c.name, at(i))]));

test('the current version is the highest shipped crate', () => {
  assert.equal(currentVersion(['0.0.0', '0.1.0']), '0.1.0');
  assert.equal(currentVersion(['0.10.0', '0.9.3']), '0.10.0');
  assert.equal(cargoVersion(toml('orrery-cli', '1.2.3')), '1.2.3');
});

test('a requirement on a stamped crate follows a minor bump, others stay', () => {
  const others = 'orrery-tools = { version = "0.1.0", path = "../orrery-tools" }\nserde = { version = "1" }\n';
  const agui = (v) => `orrery-agui = { version = "${v}", path = "../orrery-agui" }\n`;
  assert.equal(stampRequirements(agui('0.2.0') + others, '0.3.0'), agui('0.3.0') + others);
});

test('stamp sets every shipped crate and its lock entry, nothing else', () => {
  const out = stamp({ ...tomls(), 'Cargo.lock': lock }, '0.2.0');
  for (const c of CRATES) {
    assert.equal(cargoVersion(out[c.toml]), '0.2.0');
    assert.ok(out['Cargo.lock'].includes(`name = "${c.name}"\nversion = "0.2.0"`), c.name);
  }
  assert.match(out[CRATES[0].toml], /serde = \{ version = "1" \}/);
  assert.match(out['Cargo.lock'], /name = "serde"\nversion = "1.0.0"/);
});

test('a lockfile without the crate fails loudly', () => {
  const files = {
    ...tomls(),
    'Cargo.lock': '[[package]]\nname = "serde"\nversion = "1.0.0"\n',
  };
  assert.throws(() => stamp(files, '0.2.0'), /no entry for orrery-cli/);
});

test('`pnpm release:harness` is the whole release, and the stamp never pushes', () => {
  const { scripts } = JSON.parse(readFileSync(new URL('../../package.json', import.meta.url), 'utf8'));
  assert.equal(scripts['release:harness'], 'node scripts/release/local-harness.mjs');
  assert.equal(scripts['release:harness:local'], scripts['release:harness']);
  assert.doesNotMatch(readFileSync(new URL('./bump-harness.mjs', import.meta.url), 'utf8'), /git\('push'/);
});

test('next version: release bumps the minor, patch the patch', async () => {
  const { nextVersion } = await import('./bump-harness.mjs');
  assert.equal(nextVersion('0.1.4', 'release'), '0.2.0');
  assert.equal(nextVersion('0.1.4', 'patch'), '0.1.5');
  assert.throws(() => nextVersion('0.1', 'patch'));
});

test('stampSdk sets the SDK crates, their workspace entries, lock and packages', async () => {
  const { SDK_CRATES, PACKAGES, stampSdk } = await import('./bump-harness.mjs');
  const files = {
    'Cargo.toml': SDK_CRATES.map((c) => `${c.name} = { version = "0.1.0", path = "x" }`).join('\n') + '\nserde = { version = "1" }\n',
    'Cargo.lock': SDK_CRATES.map((c) => `[[package]]\nname = "${c.name}"\nversion = "0.1.0"\n`).join('\n'),
  };
  for (const c of SDK_CRATES) files[c.toml] = toml(c.name, '0.1.0');
  for (const p of PACKAGES) files[p] = '{\n  "name": "@getorrery/x",\n  "version": "0.0.0",\n  "dependencies": { "a": "1.0.0" }\n}\n';
  const out = stampSdk(files, '0.3.0');
  for (const c of SDK_CRATES) {
    assert.equal(cargoVersion(out[c.toml]), '0.3.0');
    assert.match(out['Cargo.toml'], new RegExp(`${c.name} = \{ version = "0.3.0"`));
    assert.match(out['Cargo.lock'], new RegExp(`name = "${c.name}"\nversion = "0.3.0"`));
  }
  assert.match(out['Cargo.toml'], /serde = \{ version = "1" \}/);
  for (const p of PACKAGES) assert.match(out[p], /"version": "0.3.0",\n  "dependencies": \{ "a": "1.0.0" \}/);
  delete files['Cargo.toml'];
  assert.throws(() => stampSdk({ ...files, 'Cargo.toml': '' }, '0.3.0'), /no versioned entry for orrery-/);
});
