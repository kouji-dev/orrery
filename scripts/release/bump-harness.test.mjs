// node --test scripts/release/bump-harness.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CRATES, cargoVersion, currentVersion, stamp, stampRequirements } from './bump-harness.mjs';

const toml = (name, v) =>
  `[package]\nname = "${name}"\nversion = "${v}"\n\n[dependencies]\nserde = { version = "1" }\n`;
const lock = `[[package]]\nname = "orrery-cli"\nversion = "0.0.0"\n\n[[package]]\nname = "orrery-relay"\nversion = "0.1.0"\n\n[[package]]\nname = "serde"\nversion = "1.0.0"\n`;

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

test('stamp sets both crates and their lock entries, nothing else', () => {
  const files = {
    [CRATES[0].toml]: toml('orrery-cli', '0.0.0'),
    [CRATES[1].toml]: toml('orrery-relay', '0.1.0'),
    'Cargo.lock': lock,
  };
  const out = stamp(files, '0.2.0');
  assert.equal(cargoVersion(out[CRATES[0].toml]), '0.2.0');
  assert.equal(cargoVersion(out[CRATES[1].toml]), '0.2.0');
  assert.match(out[CRATES[0].toml], /serde = \{ version = "1" \}/);
  assert.match(out['Cargo.lock'], /name = "orrery-cli"\nversion = "0.2.0"/);
  assert.match(out['Cargo.lock'], /name = "orrery-relay"\nversion = "0.2.0"/);
  assert.match(out['Cargo.lock'], /name = "serde"\nversion = "1.0.0"/);
});

test('a lockfile without the crate fails loudly', () => {
  const files = {
    [CRATES[0].toml]: toml('orrery-cli', '0.0.0'),
    [CRATES[1].toml]: toml('orrery-relay', '0.1.0'),
    'Cargo.lock': '[[package]]\nname = "serde"\nversion = "1.0.0"\n',
  };
  assert.throws(() => stamp(files, '0.2.0'), /no entry for orrery-cli/);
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
  assert.throws(() => stampSdk({ ...files, 'Cargo.toml': '' }, '0.3.0'), /no versioned entry for orrery-proto/);
});
