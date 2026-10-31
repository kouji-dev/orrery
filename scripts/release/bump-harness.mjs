import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';


// The ADE left this repository (decision 0027), so its bump helpers are inlined here.
/** Next version for a bump kind: release → next minor, patch → next patch. */
export function nextVersion(current, kind) {
  const m = /^(\d+)\.(\d+)\.(\d+)$/.exec(current);
  if (!m) throw new Error(`current version "${current}" is not plain semver`);
  const [major, minor, patch] = [Number(m[1]), Number(m[2]), Number(m[3])];
  if (kind === 'release') return `${major}.${minor + 1}.0`;
  if (kind === 'patch') return `${major}.${minor}.${patch + 1}`;
  throw new Error(`unknown bump kind "${kind}" (use release | patch)`);
}
/** The [package] `version = "x"` line, anchored so dependency versions are not matched. */
const setCargoVersion = (content, version) => content.replace(/^version = "[^"]*"/m, `version = "${version}"`);
/** A crate's own entry in Cargo.lock. */
const setLockVersion = (content, crate, version) =>
  content.replace(new RegExp(`(name = "${crate}"\\r?\\nversion = )"[^"]*"`), `$1"${version}"`);

// The harness's release flow, mirroring the ADE's `pnpm release`:
//
//   pnpm release:harness release   → next minor (0.1.4 → 0.2.0)
//   pnpm release:harness patch     → next patch (0.1.4 → 0.1.5)
//   pnpm release:harness patch --dry-run   prints the next version, touches nothing
//
// Stamps orrery-cli and orrery-relay (Cargo.toml + Cargo.lock) to one version,
// commits `release(harness): vX.Y.Z`, tags `harness-vX.Y.Z` with the notes
// (commits since the previous harness tag that touched harness/), and pushes
// branch + tag: the tag triggers .github/workflows/harness-release.yml and
// .github/workflows/relay.yml. `--no-push` stops after the tag.
// The ADE's `vX.Y.Z` tags and version are never touched.

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..');

/** The crates a harness release ships, stamped together. The shipped
 *  extensions (`extensions/<id>/`, plan 39) are not stamped: each keeps its own
 *  version in its orrery.toml, which the release does not pin. */
export const CRATES = [
  { name: 'orrery-cli', toml: 'harness/core/crates/orrery-cli/Cargo.toml' },
  { name: 'orrery-relay', toml: 'harness/core/crates/orrery-relay/Cargo.toml' },
];

/** The [package] version of a Cargo.toml. */
export function cargoVersion(content) {
  const m = /^version = "([^"]*)"/m.exec(content);
  if (!m) throw new Error('no [package] version line');
  return m[1];
}

const parts = (v) => v.split('.').map(Number);
const newer = (a, b) => {
  const [x, y] = [parts(a), parts(b)];
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] > y[i];
  return false;
};

/** The current harness version: the highest of the shipped crates, so the
 *  first bump never moves one of them backwards. */
export function currentVersion(versions) {
  return versions.reduce((best, v) => (newer(v, best) ? v : best));
}

/** Stamp every shipped crate and the lockfile, in memory: {path: content}. */
export function stamp(files, version) {
  const out = {};
  let lock = files['Cargo.lock'];
  for (const c of CRATES) {
    out[c.toml] = setCargoVersion(files[c.toml], version);
    if (!new RegExp(`name = "${c.name}"\\r?\\nversion = `).test(lock)) {
      throw new Error(`Cargo.lock has no entry for ${c.name}`);
    }
    lock = setLockVersion(lock, c.name, version);
  }
  out['Cargo.lock'] = lock;
  return out;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const kind = process.argv[2];
  const push = !process.argv.includes('--no-push');
  const dry = process.argv.includes('--dry-run');
  if (kind !== 'release' && kind !== 'patch') {
    console.error('usage: bump-harness.mjs <release|patch> [--no-push] [--dry-run]');
    process.exit(1);
  }
  const git = (...args) => execFileSync('git', args, { cwd: ROOT, stdio: 'inherit' });
  const out = (...args) => execFileSync('git', args, { cwd: ROOT }).toString().trim();
  const read = (p) => readFileSync(join(ROOT, p), 'utf8');

  const files = Object.fromEntries([...CRATES.map((c) => c.toml), 'Cargo.lock'].map((p) => [p, read(p)]));
  const current = currentVersion(CRATES.map((c) => cargoVersion(files[c.toml])));
  const next = nextVersion(current, kind);
  const tag = `harness-v${next}`;
  if (dry) {
    console.log(`harness ${current} → ${next} (tag ${tag}); dry run, nothing written`);
    process.exit(0);
  }
  if (out('status', '--porcelain') !== '') {
    console.error('working tree not clean — commit or stash first');
    process.exit(1);
  }
  if (out('tag', '-l', tag) !== '') {
    console.error(`${tag} already exists`);
    process.exit(1);
  }
  for (const [p, content] of Object.entries(stamp(files, next))) writeFileSync(join(ROOT, p), content);
  console.log(`stamped harness ${next}`);
  git('add', ...CRATES.map((c) => c.toml), 'Cargo.lock');
  git('commit', '-m', `release(harness): v${next}`);

  // Notes: commits since the previous harness tag that touched harness/.
  let prev = '';
  try {
    prev = out('describe', '--tags', '--abbrev=0', '--match', 'harness-v*', 'HEAD^');
  } catch {
    /* first harness release */
  }
  const range = prev ? [`${prev}..HEAD^`] : ['HEAD^'];
  const notes = out('log', '--no-merges', '--format=- %s', ...range, '--', 'harness');
  git('tag', '-a', tag, '-m', notes || `Orrery harness v${next}`);
  if (notes) console.log(`release notes:\n${notes}`);
  if (push) {
    let branch = out('rev-parse', '--abbrev-ref', 'HEAD');
    if (branch === 'HEAD') branch = process.env.GITHUB_REF_NAME ?? '';
    if (!branch) {
      console.error('detached HEAD and no GITHUB_REF_NAME — push the commit + tag yourself');
      process.exit(1);
    }
    git('push', 'origin', `HEAD:refs/heads/${branch}`, `refs/tags/${tag}`);
    console.log(`${tag} pushed — the Harness release workflow is building it`);
  } else {
    console.log(`${tag} committed + tagged (not pushed)`);
  }
}
