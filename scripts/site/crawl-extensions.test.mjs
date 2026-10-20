// node --test scripts/site/crawl-extensions.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { checkManifest, crawl, fixtureSource, parseToml } from './crawl-extensions.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const dir = path.join(here, 'fixtures', 'extensions');

test('lists valid packages, skips and logs invalid ones, marks the index-pinned one verified', async () => {
  const logged = [];
  const out = await crawl({ source: fixtureSource(dir), log: (m) => logged.push(m), now: new Date(0) });
  assert.deepEqual(out.extensions.map((e) => e.name), ['buildgraph', 'hello']);

  const [bg, hello] = out.extensions;
  assert.equal(bg.verified, true);
  assert.equal(bg.install, 'orrery install buildgraph@1.2.0');
  assert.equal(bg.author, 'kouji-dev');
  assert.deepEqual(bg.grants, ['read($WORKSPACE/**)', 'spawn(java)']);
  assert.deepEqual(bg.kind, ['tools']);

  assert.equal(hello.verified, false);
  assert.equal(hello.pinned, false);
  assert.equal(hello.install, 'orrery install npm:orrery-ext-hello');
  assert.deepEqual(hello.grants, ['read($WORKSPACE/**)']);
  assert.equal(hello.homepage, 'https://example.dev/hello');
  assert.equal(hello.downloads, 12);
  assert.match(hello.report, /^https:\/\/github\.com\/kouji-dev\/orrery-registry\/issues\/new\?template=report\.yml/);
  for (const key of ['name', 'version', 'kind', 'description', 'author', 'downloads', 'updated', 'grants', 'source', 'install', 'verified', 'report']) {
    assert.ok(key in hello, `${key} is in every entry`);
  }

  assert.ok(logged.some((m) => m.includes('orrery-ext-broken') && m.includes('orrery-ext/2')), logged.join('\n'));
  assert.ok(logged.some((m) => m.includes('orrery-ext-empty') && m.includes('no orrery.toml')), logged.join('\n'));
});

test('the CLI writes extensions.json from fixtures, offline', () => {
  const out = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'orrery-crawl-')), 'extensions.json');
  execFileSync(process.execPath, [path.join(here, 'crawl-extensions.mjs'), '--fixtures', dir, '--out', out], { stdio: 'pipe' });
  const json = JSON.parse(fs.readFileSync(out, 'utf8'));
  assert.equal(json.extensions.length, 2);
});

test('the manifest check refuses what the Rust parser refuses', () => {
  const base = '[extension]\napi = "orrery-ext/1"\nname = "x"\nversion = "1.0.0"\n';
  assert.equal(checkManifest(base).runtime, 'native');
  assert.throws(() => checkManifest(base + '[surprise]\na = 1\n'), /unknown/);
  assert.throws(() => checkManifest(base.replace('1.0.0', '1.0')), /semver/);
  assert.throws(() => checkManifest(base.replace('"x"', '"X"')), /extension id/);
  assert.throws(() => checkManifest(base + '[listing]\nhomepage = "http://x"\n'), /https/);
  assert.throws(() => checkManifest(base + '[listing]\nimage = "../x.png"\n'), /inside the package/);
});

test('the TOML reader keeps # inside strings and reads inline tables', () => {
  const doc = parseToml('a = "x # y" # gone\nb = { kind = "npm", name = "n" }\n[[t]]\nk = 1\n[t.s]\nz = true\n');
  assert.equal(doc.a, 'x # y');
  assert.deepEqual(doc.b, { kind: 'npm', name: 'n' });
  assert.deepEqual(doc.t, [{ k: 1, s: { z: true } }]);
});
