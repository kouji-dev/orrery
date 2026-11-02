#!/usr/bin/env node
// Builds `harness-latest.json` and `SHA256SUMS` for a harness release from the
// archives in a directory. Used by .github/workflows/harness-release.yml and by
// the fake-release install test (harness/install/test/).
//
//   node harness/install/make-manifest.mjs --version 0.2.0 --dir dist \
//     --base-url https://github.com/kouji-dev/orrery-releases/releases/download/harness-v0.2.0
//
// Archive names are `orrery-<version>-<triple>.tar.gz` (Unix) or `.zip`
// (Windows). Every archive in --dir with that shape becomes one target; the
// extension zips beside them (`<id>-<version>[-<triple>]-<lang>.zip`, from
// `cargo xtask package-extensions`) go into SHA256SUMS only. The manifest is
// the install scripts' whole contract:
//
//   { "version": "0.2.0", "tag": "harness-v0.2.0", "pub_date": "…",
//     "targets": { "<triple>": { "url": "…", "sha256": "…", "size": 123 } } }
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

/** Every triple a release is expected to carry. A missing one fails the build. */
export const TARGETS = [
  'x86_64-unknown-linux-musl',
  'aarch64-unknown-linux-musl',
  'x86_64-pc-windows-msvc',
  'aarch64-apple-darwin',
];

/** `orrery-0.2.0-x86_64-unknown-linux-musl.tar.gz` → the triple, or null. */
export function tripleOf(file, version) {
  const prefix = `orrery-${version}-`;
  if (!file.startsWith(prefix)) return null;
  const m = /^(.+?)\.(tar\.gz|zip)$/.exec(file.slice(prefix.length));
  return m ? m[1] : null;
}

export function sha256(path) {
  return createHash('sha256').update(readFileSync(path)).digest('hex');
}

/**
 * The manifest and the SHA256SUMS text for the archives in `dir`.
 * `require` lists triples that must be present (default: every TARGET).
 */
export function buildManifest({ version, dir, baseUrl, pubDate, require = TARGETS }) {
  if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version ?? '')) {
    throw new Error(`--version "${version}" is not semver (e.g. 0.2.0)`);
  }
  const base = baseUrl.replace(/\/+$/, '');
  const targets = {};
  const sums = [];
  for (const file of readdirSync(dir).sort()) {
    // SHA256SUMS covers every asset: the orrery archives and every extension zip
    // (decision 0104, section 1); the manifest names only the orrery archives.
    if (!/\.(tar\.gz|zip)$/.test(file)) continue;
    const path = join(dir, file);
    const hash = sha256(path);
    sums.push(`${hash}  ${file}`);
    const triple = tripleOf(file, version);
    if (triple) targets[triple] = { url: `${base}/${file}`, sha256: hash, size: statSync(path).size };
  }
  const missing = require.filter((t) => !targets[t]);
  if (missing.length) {
    throw new Error(`no archive for ${missing.join(', ')} in ${dir} (expected orrery-${version}-<triple>.tar.gz|zip)`);
  }
  const manifest = {
    version,
    tag: `harness-v${version}`,
    pub_date: pubDate ?? new Date().toISOString(),
    targets,
  };
  return { manifest, sums: `${sums.join('\n')}\n` };
}

function args(argv) {
  const out = {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (!a.startsWith('--')) throw new Error(`unexpected argument "${a}"`);
    const key = a.slice(2);
    if (key === 'allow-missing') { out.allowMissing = true; continue; }
    out[key] = argv[++i];
  }
  return out;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const a = args(process.argv.slice(2));
    if (!a.version || !a.dir || !a['base-url']) {
      throw new Error('usage: make-manifest.mjs --version X.Y.Z --dir DIR --base-url URL [--out FILE] [--sums FILE] [--pub-date ISO] [--allow-missing]');
    }
    const { manifest, sums } = buildManifest({
      version: a.version,
      dir: a.dir,
      baseUrl: a['base-url'],
      pubDate: a['pub-date'],
      require: a.allowMissing ? [] : TARGETS,
    });
    const json = `${JSON.stringify(manifest, null, 2)}\n`;
    writeFileSync(a.out ?? join(a.dir, 'harness-latest.json'), json);
    writeFileSync(a.sums ?? join(a.dir, 'SHA256SUMS'), sums);
    console.log(`harness-latest.json: ${Object.keys(manifest.targets).join(', ')}`);
  } catch (e) {
    console.error(`make-manifest: ${e.message}`);
    process.exit(1);
  }
}
