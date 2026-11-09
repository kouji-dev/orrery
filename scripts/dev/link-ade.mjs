// `pnpm ade:link <ade checkout>`: an orrery-ade checkout runs this checkout's @getorrery/*
// packages, unpublished. Each is built and packed exactly as `publish-npm.mjs` would ship it
// (dist/, workspace:* pinned), into `<ade>/.orrery-dev/packages/` (git-ignored there), and the
// ADE's pnpm-workspace.yaml gains an `overrides` block pointing every @getorrery/* at its pack.
// A pack, not a symlink: a symlink would load this checkout's own node_modules, and with it a
// second Angular. Run it again after a change here; `--undo` takes the block out and reinstalls.
//
//   pnpm ade:link ../orrery-ade            build, pack, link, `pnpm install` in the ADE
//   pnpm ade:link ../orrery-ade --only chat,client   rebuild and repack only these
//   pnpm ade:link ../orrery-ade --undo     back to the published versions
//
// Nothing here is committed in the ADE: the block and its lockfile change are for local runs.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

import { PACKAGES, distManifest } from '../release/publish-npm.mjs';

const BEGIN = '# ade:link begin';
const END = '# ade:link end';

/** The ADE's pnpm-workspace.yaml with the link block set to `packs` (name -> relative .tgz), or removed when null. */
export function withLinks(yaml, packs, from) {
  const kept = yaml.replace(new RegExp(`\\n?${BEGIN}[\\s\\S]*?${END}\\n?`), '\n').replace(/\n+$/, '\n');
  if (!packs) return kept;
  if (/^overrides:/m.test(kept)) throw new Error('the ADE already has an `overrides:` block: merge the links into it by hand');
  const lines = Object.entries(packs).map(([n, f]) => `  '${n}': 'file:${f.replaceAll('\\', '/')}'`);
  return `${kept}\n${BEGIN} (local packs from ${from.replaceAll('\\', '/')}; \`pnpm ade:link <ade> --undo\` restores)\noverrides:\n${lines.join('\n')}\n${END}\n`;
}

/** `name-1.0.0.tgz` as `name-1.0.0-<8 hex of its bytes>.tgz`. */
export function hashed(tgz, bytes) {
  return tgz.replace(/\.tgz$/, `-${createHash('sha256').update(bytes).digest('hex').slice(0, 8)}.tgz`);
}

/** The content-named pack of `tgz` among `files`, if there is one. */
export function packOf(files, tgz) {
  const base = tgz.replace(/\.tgz$/, '');
  return files.find((f) => f.startsWith(`${base}-`) && f.endsWith('.tgz') && /^[0-9a-f]{8}$/.test(f.slice(base.length + 1, -4)));
}

const run = (cmd, args, cwd) => {
  const r = spawnSync(cmd, args, { cwd, stdio: 'inherit', shell: process.platform === 'win32' });
  if (r.status !== 0) throw new Error(`\`${cmd} ${args.join(' ')}\` failed in ${cwd}`);
};

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const args = process.argv.slice(2);
  const ade = args.find((a) => !a.startsWith('--') && args[args.indexOf(a) - 1] !== '--only');
  if (!ade) throw new Error('usage: pnpm ade:link <orrery-ade checkout> [--only a,b] [--undo]');
  const dir = resolve(ade);
  const ws = join(dir, 'pnpm-workspace.yaml');
  if (!existsSync(join(dir, 'src-tauri')) || !existsSync(ws)) throw new Error(`${dir} is not an orrery-ade checkout (no src-tauri/ or pnpm-workspace.yaml)`);
  const root = resolve(import.meta.dirname, '../..');

  if (args.includes('--undo')) {
    writeFileSync(ws, withLinks(readFileSync(ws, 'utf8'), null));
    run('pnpm', ['install', '--no-frozen-lockfile'], dir);
    console.log(`ade:link: ${dir} is back on the published @getorrery/* versions`);
    process.exit(0);
  }

  const oi = args.indexOf('--only');
  const only = oi >= 0 ? args[oi + 1].split(',').map((n) => `@getorrery/${n.trim().replace(/^@getorrery\//, '')}`) : null;
  const out = join(dir, '.orrery-dev', 'packages');
  mkdirSync(out, { recursive: true });
  const manifests = Object.fromEntries(PACKAGES.map((p) => [p.dir, JSON.parse(readFileSync(join(root, p.dir, 'package.json'), 'utf8'))]));
  const versions = Object.fromEntries(Object.values(manifests).map((m) => [m.name, m.version]));
  const packs = {};
  for (const p of PACKAGES) {
    const m = manifests[p.dir];
    const tgz = `${m.name.replace('@', '').replace('/', '-')}-${m.version}.tgz`;
    const kept = packOf(readdirSync(out), tgz);
    if (only && !only.includes(m.name) && kept) {
      packs[m.name] = `.orrery-dev/packages/${kept}`;
      continue;
    }
    const pkg = join(root, p.dir);
    if (m.scripts?.build) {
      console.log(`\n== build ${m.name}`);
      run('pnpm', ['run', 'build'], pkg);
    }
    if (p.ng) writeFileSync(join(pkg, 'dist/package.json'), JSON.stringify(distManifest(JSON.parse(readFileSync(join(pkg, 'dist/package.json'), 'utf8')), versions), null, 2) + '\n');
    rmSync(join(out, tgz), { force: true });
    run('pnpm', ['pack', '--pack-destination', out], p.ng ? join(pkg, 'dist') : pkg);
    // Named after its content: a rebuilt pack is a new path, so pnpm installs it rather than
    // keeping the copy its lockfile already has under the same name and version.
    const named = hashed(tgz, readFileSync(join(out, tgz)));
    for (const old of readdirSync(out)) if (old !== tgz && packOf([old], tgz)) rmSync(join(out, old), { force: true });
    renameSync(join(out, tgz), join(out, named));
    packs[m.name] = `.orrery-dev/packages/${named}`;
  }
  const missing = Object.entries(packs).filter(([, f]) => !existsSync(join(dir, f)));
  if (missing.length) throw new Error(`no pack for ${missing.map(([n]) => n).join(', ')} in ${out}: ${readdirSync(out).join(' ')}`);
  writeFileSync(ws, withLinks(readFileSync(ws, 'utf8'), packs, root));
  run('pnpm', ['install', '--no-frozen-lockfile'], dir);
  console.log(`\nade:link: ${dir} now runs ${Object.keys(packs).length} local @getorrery/* packs from ${root}`);
  console.log('  run it: pnpm dev (in the ADE, ORRERY_REPO pointing here builds this harness too)');
}
