// Writes the update feed the desktop app and every installed old ADE read: Tauri's `latest.json` format
// (`version`, `notes`, `pub_date`, `platforms{ key: { signature, url } }`), ported from the old ADE's
// make-latest-json. Windows reads `latest.json` from the latest release; macOS, which may lag, reads
// `ade-mac-latest.json` on orrery-releases main (`--only darwin`).
//
//   node scripts/release/desktop-latest-json.mjs --version X --dir DIR --out FILE --repo O/R [--notes "..."]
//     [--require key,key] [--only windows|darwin]
//
// Limits: one installer per platform key (Windows x64 NSIS, macOS Apple silicon); an old MSI install reads
// `windows-x86_64-msi` first and falls back to `windows-x86_64`, so it is handed the NSIS setup.
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

/** The old ADE's last version: anything published here must be newer, or installed old ADEs never take it. */
export const OLD_ADE_LAST = '0.29.1';

export function assetUrl(repo, tag, filename) {
  return `https://github.com/${repo}/releases/download/${tag}/${filename}`;
}

/** Which file each platform key installs from, among a release's files. */
export function pickInstallers(files) {
  const pick = (key, test) => {
    const file = files.find(test);
    return file ? [{ key, file }] : [];
  };
  return [
    ...pick('windows-x86_64', (f) => f.endsWith('-setup.exe')),
    ...pick('darwin-aarch64', (f) => f.endsWith('.app.tar.gz')),
  ];
}

export function buildPlatforms(repo, tag, installers) {
  const platforms = {};
  for (const { key, file, signature } of installers) platforms[key] = { signature, url: assetUrl(repo, tag, file) };
  return platforms;
}

/** `--only windows|darwin`: one platform per file, refused without it. */
export function onlyPlatform(installers, only) {
  if (!only) return installers;
  const chosen = installers.filter((i) => i.key.startsWith(`${only}-`));
  if (!chosen.length) throw new Error(`no signed ${only} installer`);
  return chosen;
}

export function missingRequired(installers, required) {
  return (required || '').split(',').filter(Boolean).filter((k) => !installers.some((i) => i.key === k));
}

const core = (v) => v.replace(/^v/, '').split(/[-+]/)[0].split('.').map(Number);

/** Is `version` (x.y.z, a pre-release counted as its x.y.z) past the old ADE's last? */
export function continuesOldAde(version) {
  const [a, b] = [core(version), core(OLD_ADE_LAST)];
  if (a.length !== 3 || a.some(Number.isNaN)) return false;
  for (let i = 0; i < 3; i++) if (a[i] !== b[i]) return a[i] > b[i];
  return false;
}

export function buildLatestJson({ version, notes, pubDate, platforms }) {
  return { version, notes, pub_date: pubDate, platforms };
}

function parseArgs(argv) {
  const out = {};
  for (let i = 0; i < argv.length; i += 2) out[argv[i].replace(/^--/, '')] = argv[i + 1];
  return out;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const a = parseArgs(process.argv.slice(2));
  const fail = (why) => {
    console.error(`desktop-latest-json: ${why}`);
    process.exit(1);
  };
  if (!a.version || !a.dir || !a.out || !a.repo) fail('give --version, --dir, --out and --repo');
  if (!continuesOldAde(a.version)) {
    fail(`version ${a.version} is not past ${OLD_ADE_LAST}, the old ADE's last: set a higher version in harness/clients/desktop/Cargo.toml`);
  }
  const tag = `v${a.version}`;
  const files = readdirSync(a.dir);
  // Each payload needs its sibling `.sig`; one without is left out, and `--require` says what may not be.
  const installers = [];
  for (const { key, file } of pickInstallers(files)) {
    const sig = `${file}.sig`;
    if (!files.includes(sig)) {
      console.warn(`no signature ${sig}: leaving out ${key}`);
      continue;
    }
    installers.push({ key, file, signature: readFileSync(join(a.dir, sig), 'utf8').trim() });
  }
  if (a.only !== 'darwin' && !installers.some((i) => i.key.startsWith('windows-'))) {
    fail(`no signed Windows installer (*-setup.exe and its .sig) in ${a.dir}`);
  }
  const missing = missingRequired(installers, a.require);
  if (missing.length) fail(`no signed installer for ${missing.join(', ')} in ${a.dir}`);
  let chosen;
  try {
    chosen = onlyPlatform(installers, a.only);
  } catch (e) {
    fail(e.message);
  }
  const manifest = buildLatestJson({
    version: a.version,
    notes: a.notes || `Orrery v${a.version}`,
    pubDate: new Date().toISOString(),
    platforms: buildPlatforms(a.repo, tag, chosen),
  });
  // For the site's Mac button: the updater's .app.tar.gz is not what a person downloads.
  const dmg = files.find((f) => f.endsWith('.dmg'));
  if (a.only === 'darwin' && dmg) manifest.dmg = assetUrl(a.repo, tag, dmg);
  writeFileSync(a.out, JSON.stringify(manifest, null, 2));
  console.log(`wrote ${a.out} for ${chosen.map((i) => i.key).join(', ')}`);
}
