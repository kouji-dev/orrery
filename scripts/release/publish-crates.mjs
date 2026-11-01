import { execFileSync, spawnSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';
import { SDK_CRATES } from './bump-harness.mjs';

// Publishes the SDK crates to crates.io (decision 0032), dependencies first.
//
//   node scripts/release/publish-crates.mjs            publish (CARGO_REGISTRY_TOKEN)
//   node scripts/release/publish-crates.mjs --dry-run  package + verify all, upload nothing
//
// Re-runnable: a version already on crates.io is skipped, so a release that
// failed halfway finishes on the next run. crates.io rate-limits brand-new
// crates (a short burst, then one every few minutes): a 429 waits and retries.

/** Order `names` so every crate comes after the ones it depends on.
 *  `deps`: name → names it depends on (only those inside the set matter). */
export function publishOrder(names, deps) {
  const set = new Set(names);
  const done = new Set();
  const order = [];
  const visit = (n, path) => {
    if (done.has(n)) return;
    if (path.includes(n)) throw new Error(`dependency cycle: ${[...path, n].join(' → ')}`);
    for (const d of deps[n] ?? []) if (set.has(d)) visit(d, [...path, n]);
    done.add(n);
    order.push(n);
  };
  for (const n of [...names].sort()) visit(n, []);
  return order;
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function onCratesIo(name, version) {
  const res = await fetch(`https://crates.io/api/v1/crates/${name}/${version}`, {
    headers: { 'User-Agent': 'orrery-release (https://getorrery.dev)' },
  });
  return res.status === 200;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const dry = process.argv.includes('--dry-run');
  const meta = JSON.parse(execFileSync('cargo', ['metadata', '--no-deps', '--format-version', '1'], { maxBuffer: 1 << 28 }));
  const names = SDK_CRATES.map((c) => c.name);
  const pkgs = Object.fromEntries(meta.packages.filter((p) => names.includes(p.name)).map((p) => [p.name, p]));
  const missing = names.filter((n) => !pkgs[n]);
  if (missing.length) throw new Error(`not in the workspace: ${missing.join(', ')}`);
  const deps = Object.fromEntries(names.map((n) => [n, pkgs[n].dependencies.filter((d) => d.kind !== 'dev').map((d) => d.name)]));
  const order = publishOrder(names, deps);
  console.log(`order: ${order.join(' ')}`);

  if (dry) {
    // One multi-package run: cargo resolves the unpublished siblings locally.
    const r = spawnSync('cargo', ['publish', '--dry-run', '--locked', ...order.flatMap((n) => ['-p', n])], { stdio: 'inherit' });
    process.exit(r.status ?? 1);
  }
  if (!process.env.CARGO_REGISTRY_TOKEN) {
    console.error('CARGO_REGISTRY_TOKEN is not set: create one at https://crates.io/settings/tokens (publish-new, publish-update) and add it as a GitHub secret');
    process.exit(1);
  }
  for (const n of order) {
    const v = pkgs[n].version;
    if (await onCratesIo(n, v)) {
      console.log(`${n} ${v} is already on crates.io, skipped`);
      continue;
    }
    for (let attempt = 1; ; attempt++) {
      const r = spawnSync('cargo', ['publish', '--locked', '-p', n], { encoding: 'utf8' });
      process.stdout.write(r.stdout ?? '');
      process.stderr.write(r.stderr ?? '');
      if (r.status === 0) break;
      if (/429|Too Many Requests|published too many/i.test(r.stderr ?? '') && attempt <= 12) {
        console.log(`${n}: rate-limited by crates.io, retrying in 10 minutes (attempt ${attempt}/12)`);
        await sleep(10 * 60 * 1000);
        continue;
      }
      console.error(`${n} ${v} failed to publish; the crates before it are out. Fix it and run this again: published versions are skipped.`);
      process.exit(1);
    }
  }
}
