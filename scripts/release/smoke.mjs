// What a person gets from a public release, checked with read-only GETs (HEAD for the archives).
//
//   pnpm release:smoke harness   the install manifest, every archive and its size, npm and crates.io at that version
//   pnpm release:smoke desktop   the Windows and Mac update feeds agree, their files answer, the changelog starts there
//   pnpm release:smoke site      home, docs, and install.sh / install.ps1 as they are in this checkout
//
//   --expect X.Y.Z   the version that must be public (harness, desktop); else whatever is public is checked
//   --wait S         ask again for up to S seconds: GitHub's raw files are cached for about five minutes
//   --windows-only   desktop: the Mac feed may still be on an earlier version
//
// Limits: downloads no archive, so a checksum or a signature is not verified (local-harness.mjs installs one before it
// publishes); the package lists are this checkout's, less what the release's tag did not have when that tag is here.
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { PACKAGES, SDK_CRATES } from './bump-harness.mjs';
import { REPO, tryOut } from './gh.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const RAW = `https://raw.githubusercontent.com/${REPO}/main`;
const SITE = 'https://getorrery.dev';
const USAGE = 'say one of: harness, desktop, site  [--expect X.Y.Z] [--wait seconds] [--windows-only]';

/** Command line → options. Throws on anything it does not know, with the usage. */
export function parseArgs(argv) {
  const o = { mode: null, expect: null, wait: 0, windowsOnly: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (['harness', 'desktop', 'site'].includes(a) && !o.mode) o.mode = a;
    else if (a === '--expect') o.expect = argv[++i] ?? '';
    else if (a === '--wait') o.wait = Number(argv[++i]);
    else if (a === '--windows-only') o.windowsOnly = true;
    else throw new Error(`unknown argument "${a}": ${USAGE}`);
  }
  if (!o.mode) throw new Error(USAGE);
  if (o.expect !== null && !/^\d+\.\d+\.\d+$/.test(o.expect)) throw new Error('--expect needs a version: X.Y.Z');
  if (!Number.isFinite(o.wait) || o.wait < 0) throw new Error('--wait needs a number of seconds');
  if (o.expect !== null && o.mode === 'site') throw new Error('--expect goes with harness and desktop');
  if (o.windowsOnly && o.mode !== 'desktop') throw new Error('--windows-only goes with desktop');
  return o;
}

/** Reads through `get` (fetch), keeping what failed in `bad`; a failed read answers null. */
function reader(get, bad) {
  const ask = async (url, use, method = 'GET') => {
    try {
      const r = await get(url, { method, signal: AbortSignal.timeout(30_000) });
      if (r.ok) return await use(r);
      bad.push(`${url} answered ${r.status}`);
    } catch (e) {
      bad.push(`${url}: ${e.cause?.code ?? e.message}`);
    }
    return null;
  };
  return {
    json: (url) => ask(url, (r) => r.json()),
    text: (url) => ask(url, (r) => r.text()),
    /** The file answers, and with `size` bytes when that is known. */
    file: (url, size) =>
      ask(url, (r) => {
        const got = Number(r.headers.get('content-length'));
        if (size !== undefined && got !== size) bad.push(`${url} is ${got} bytes, the manifest says ${size}`);
      }, 'HEAD'),
  };
}

const wrongVersion = (what, got, expect) => (expect && got !== expect ? [`${what} says ${got}, not ${expect}`] : []);

/** crates.io's sparse index, which cargo reads: no rate limit, unlike its API. Every SDK name has 4 letters or more. */
export const crateIndex = (name) => `https://index.crates.io/${name.slice(0, 2)}/${name.slice(2, 4)}/${name}`;

/** What is wrong with the public harness release; `namesAt(version)` → its `{ crates, packages }`. */
export async function harness({ expect }, get, namesAt) {
  const bad = [];
  const read = reader(get, bad);
  const manifest = await read.json(`${RAW}/harness-latest.json`);
  if (!manifest) return bad;
  const { version, targets } = manifest;
  bad.push(...wrongVersion('harness-latest.json', version, expect));
  if (!Object.keys(targets ?? {}).length) bad.push('harness-latest.json names no archive');
  const { crates, packages } = namesAt(version);
  await Promise.all([
    ...Object.values(targets ?? {}).map((t) => read.file(t.url, t.size)),
    ...packages.map((n) => read.json(`https://registry.npmjs.org/${n.replace('/', '%2F')}/${version}`)),
    ...crates.map(async (n) => {
      const index = await read.text(crateIndex(n));
      if (index === null) return;
      const line = index.split('\n').filter(Boolean).map((l) => JSON.parse(l)).find((v) => v.vers === version);
      if (!line || line.yanked) bad.push(`${n} ${version} is ${line ? 'yanked' : 'not'} on crates.io`);
    }),
  ]);
  return bad;
}

/** What is wrong with the public desktop release. */
export async function desktop({ expect, windowsOnly }, get) {
  const bad = [];
  const read = reader(get, bad);
  const [windows, mac, changelog] = await Promise.all([
    read.json(`https://github.com/${REPO}/releases/latest/download/latest.json`),
    read.json(`${RAW}/ade-mac-latest.json`),
    read.json(`${RAW}/changelog.json`),
  ]);
  if (windows) {
    bad.push(...wrongVersion('latest.json', windows.version, expect));
    if (!windows.platforms?.['windows-x86_64']) bad.push('latest.json has no windows-x86_64: Windows does not update');
    if (mac && !windowsOnly && mac.version !== windows.version) bad.push(`ade-mac-latest.json says ${mac.version}, latest.json ${windows.version}: Macs stay behind`);
    if (changelog && changelog[0]?.tag !== `v${windows.version}`) bad.push(`changelog.json starts with ${changelog[0]?.tag}, not v${windows.version}`);
  }
  if (mac && !mac.platforms?.['darwin-aarch64']) bad.push('ade-mac-latest.json has no darwin-aarch64: Macs do not update');
  if (mac && !mac.dmg) bad.push('ade-mac-latest.json has no dmg: the site has no Mac download');
  const platforms = [windows, mac].flatMap((f) => Object.entries(f?.platforms ?? {}));
  for (const [key, p] of platforms) if (!p.signature) bad.push(`${key} has no signature: the app refuses ${p.url}`);
  await Promise.all([...new Set([...platforms.map(([, p]) => p.url), mac?.dmg].filter(Boolean))].map((url) => read.file(url)));
  return bad;
}

const lf = (text) => text.replaceAll('\r\n', '\n');

/** What is wrong with the site; `local(path)` → the file's text in this checkout. */
export async function site(_, get, local) {
  const bad = [];
  const read = reader(get, bad);
  const same = async (file) => {
    const text = await read.text(`${SITE}/${file}`);
    if (text !== null && lf(text) !== lf(local(`landing/${file}`))) bad.push(`${SITE}/${file} is not this checkout's landing/${file}: deploy the site, or check out what is deployed`);
  };
  const home = async () => {
    const title = /<title>.*?<\/title>/s.exec(local('landing/index.html'))[0];
    const text = await read.text(`${SITE}/`);
    if (text !== null && !text.includes(title)) bad.push(`${SITE}/ does not have the title of landing/index.html`);
  };
  await Promise.all([home(), read.text(`${SITE}/docs/`), same('install.sh'), same('install.ps1')]);
  return bad;
}

/** The SDK names at `version`: one added since that release's tag is not expected on it. */
function namesAt(version) {
  const then = tryOut('git', ['show', `harness-v${version}:scripts/release/bump-harness.mjs`]);
  const had = (name) => then === null || then.includes(`'${name}'`);
  return {
    crates: SDK_CRATES.map((c) => c.name).filter(had),
    packages: PACKAGES.filter((p) => had(dirname(p))).map((p) => JSON.parse(readFileSync(join(root, p), 'utf8')).name),
  };
}

async function main(argv) {
  const o = parseArgs(argv);
  const check = { harness: () => harness(o, fetch, namesAt), desktop: () => desktop(o, fetch), site: () => site(o, fetch, (p) => readFileSync(join(root, p), 'utf8')) }[o.mode];
  const deadline = Date.now() + o.wait * 1000;
  for (;;) {
    const bad = await check();
    if (!bad.length) return console.log(`${o.mode}: everything answers${o.expect ? ` at ${o.expect}` : ''}`);
    if (Date.now() >= deadline) throw new Error(`${bad.length} problem(s):\n  ${bad.join('\n  ')}`);
    console.log(`not yet (${bad[0]}${bad.length > 1 ? `, and ${bad.length - 1} more` : ''}); asking again in 20 s`);
    await new Promise((ok) => setTimeout(ok, 20_000));
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv.slice(2)).catch((e) => {
    console.error(`smoke: ${e.message}`);
    process.exitCode = 1;
  });
}
