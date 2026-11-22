import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

// Publishes the SDK packages to npm under @getorrery (decision 0032), dependencies first.
//
//   node scripts/release/publish-npm.mjs            build + publish (npm login / NODE_AUTH_TOKEN)
//   node scripts/release/publish-npm.mjs --dry-run  build + pack each, upload nothing
//
// Re-runnable: a version already on npm is skipped. In the repo every package resolves
// to its source; `publishConfig` swaps in dist/ at publish time. The two Angular
// libraries publish from their dist/ (`publishConfig.directory`), whose manifest
// `distManifest` fixes up first.

/** Publish order: every package comes after the ones it depends on. `ng`: ng-packagr output. */
export const PACKAGES = [
  { dir: 'harness/protocol' },
  { dir: 'harness/extensions/node/ext-sdk' },
  { dir: 'ui/styles' },
  { dir: 'harness/clients/sdk-ts' },
  { dir: 'harness/clients/cells-ts' },
  { dir: 'harness/clients/anim-ts' },
  { dir: 'harness/clients/bind-ts' },
  { dir: 'harness/clients/app-sdk-ts' },
  { dir: 'ui/angular', ng: true },
  { dir: 'harness/clients/chat-angular', ng: true },
];

/** Names in `order` that depend (runtime or peer) on a later one: [] when the order is valid. */
export function orderViolations(order, manifests) {
  const pos = new Map(order.map((n, i) => [n, i]));
  return order.flatMap((n) => {
    const m = manifests[n];
    const deps = Object.keys({ ...m.dependencies, ...m.peerDependencies });
    return deps.filter((d) => pos.has(d) && pos.get(d) > pos.get(n)).map((d) => `${n} needs ${d}`);
  });
}

/** Publish unless `published` (the version is already on npm). */
export const shouldPublish = (published) => !published;

/** The manifest an ng-packagr dist/ ships: no stale source fields, workspace:* pinned to real versions. */
export function distManifest(manifest, versions) {
  const m = structuredClone(manifest);
  delete m.main;
  delete m.types;
  delete m.publishConfig;
  for (const k of ['dependencies', 'peerDependencies']) {
    for (const [d, range] of Object.entries(m[k] ?? {})) {
      if (!String(range).startsWith('workspace:')) continue;
      if (!versions[d]) throw new Error(`${m.name}: ${d} is ${range} but is not one of the packages being published`);
      m[k][d] = `^${versions[d]}`;
    }
  }
  const fix = (v) => (typeof v === 'string' ? v.replace(/^\.\/src\//, './') : Object.fromEntries(Object.entries(v).map(([k, x]) => [k, fix(x)])));
  if (m.exports) m.exports = fix(m.exports);
  return m;
}

const readJson = (f) => JSON.parse(readFileSync(f, 'utf8'));
const run = (cmd, args, opts = {}) => spawnSync(cmd, args, { stdio: 'inherit', shell: process.platform === 'win32', ...opts });

function onNpm(name, version) {
  const r = spawnSync('npm', ['view', `${name}@${version}`, 'version'], { encoding: 'utf8', shell: process.platform === 'win32' });
  if (r.status === 0) return r.stdout.trim() === version;
  if (/E404|404 Not Found/.test(r.stderr)) return false;
  throw new Error(`npm view ${name}@${version} failed (is the registry reachable?):\n${r.stderr}`);
}

// A dry run also packs for real (pnpm publish --dry-run prints no file list) and shows what would ship.
function listTarball(dir) {
  const out = execFileSync('pnpm', ['pack', '--json', '--pack-destination', mkdtempSync(join(tmpdir(), 'orrery-npm-'))], { cwd: dir, encoding: 'utf8', shell: process.platform === 'win32' });
  const { files } = JSON.parse(out.slice(out.indexOf('{')));
  console.log(`  ${files.length} files: ${files.map((f) => f.path).join(' ')}`);
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const dry = process.argv.includes('--dry-run');
  const manifests = Object.fromEntries(PACKAGES.map((p) => [p.dir, readJson(join(p.dir, 'package.json'))]));
  const byName = Object.fromEntries(PACKAGES.map((p) => [manifests[p.dir].name, p]));
  const versions = Object.fromEntries(Object.entries(byName).map(([n, p]) => [n, manifests[p.dir].version]));
  const bad = orderViolations(PACKAGES.map((p) => manifests[p.dir].name), Object.fromEntries(Object.keys(byName).map((n) => [n, manifests[byName[n].dir]])));
  if (bad.length) throw new Error(`publish order is wrong: ${bad.join('; ')}`);
  console.log(`order: ${Object.keys(byName).join(' ')}`);
  // --only a,b: build and publish only these (`@getorrery/` may be left off); the rest are untouched.
  const oi = process.argv.indexOf('--only');
  const only = oi > 0 ? process.argv[oi + 1].split(',').map((n) => (n.startsWith('@') ? n : `@getorrery/${n.trim()}`)) : null;
  if (only) {
    const unknown = only.filter((n) => !byName[n]);
    if (unknown.length) throw new Error(`--only: not a published package: ${unknown.join(', ')} (known: ${Object.keys(byName).join(' ')})`);
    console.log(`only: ${only.join(' ')}`);
  }
  const chosen = PACKAGES.filter((p) => !only || only.includes(manifests[p.dir].name));

  // --verify [--wait <s>]: every package resolves on npm at its version, else exit 1 naming
  // the missing ones. npm has answered "published" for a version it never served (bind 0.2.2).
  if (process.argv.includes('--verify')) {
    const i = process.argv.indexOf('--wait');
    const deadline = Date.now() + (i > 0 ? Number(process.argv[i + 1]) : 0) * 1000;
    let missing;
    for (;;) {
      missing = Object.entries(versions).filter(([n]) => !only || only.includes(n)).filter(([n, v]) => !onNpm(n, v)).map(([n, v]) => `${n}@${v}`);
      if (!missing.length || Date.now() >= deadline) break;
      console.log(`not on npm yet: ${missing.join(' ')}; checking again in 30 s`);
      await new Promise((r) => setTimeout(r, 30_000));
    }
    if (missing.length) {
      console.error(`::error::not on npm after publishing: ${missing.join(' ')}. Re-run the Release npm workflow for this tag (it publishes only what is missing).`);
      process.exit(1);
    }
    console.log(`all ${Object.keys(versions).length} packages resolve on npm`);
    process.exit(0);
  }

  for (const p of chosen) {
    const m = manifests[p.dir];
    if (!m.scripts?.build) continue;
    console.log(`\n== build ${m.name}`);
    if (run('pnpm', ['run', 'build'], { cwd: p.dir }).status !== 0) throw new Error(`build failed: ${m.name}`);
    if (p.ng) writeFileSync(join(p.dir, 'dist/package.json'), JSON.stringify(distManifest(readJson(join(p.dir, 'dist/package.json')), versions), null, 2) + '\n');
  }
  const skipped = [];
  for (const p of chosen) {
    const m = manifests[p.dir];
    if (p.ng && !existsSync(join(p.dir, 'dist/package.json'))) throw new Error(`${m.name}: dist/ is missing`);
    if (!shouldPublish(onNpm(m.name, m.version))) {
      console.log(`\n== skip ${m.name}@${m.version} (already on npm)`);
      continue;
    }
    console.log(`\n== publish ${m.name}@${m.version}${dry ? ' (dry run)' : ''}`);
    const args = ['publish', '--no-git-checks', '--access', 'public', ...(dry ? ['--dry-run'] : [])];
    // ng-packagr libraries publish from dist/ itself: a publishConfig.directory would make pnpm
    // link dist/ into the workspace, so a checkout without a build could not resolve them.
    const cwd = p.ng ? join(p.dir, 'dist') : p.dir;
    const r = run('pnpm', args, { cwd, stdio: ['inherit', 'pipe', 'pipe'], encoding: 'utf8' });
    process.stdout.write(r.stdout ?? '');
    process.stderr.write(r.stderr ?? '');
    // Already published, or held by npm (staged, never served): skip it and carry on;
    // --verify names what is still missing at the end.
    if (r.status !== 0 && /E409|previously (published|staged)/.test(`${r.stdout}${r.stderr}`)) {
      console.log(`::warning::${m.name}@${m.version}: npm refuses this version (already published or staged); skipped`);
      skipped.push(`${m.name}@${m.version}`);
      continue;
    }
    if (r.status !== 0) throw new Error(`publish failed: ${m.name}`);
    if (dry) listTarball(cwd);
  }
  if (skipped.length) console.log(`skipped by npm: ${skipped.join(' ')}`);
}
