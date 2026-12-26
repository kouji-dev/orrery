// A desktop app release (`orrery-desktop` with the harness beside it, decision 0163 §6) from this PC and this Mac,
// by the steps the Desktop release workflow runs (.github/workflows/desktop-release.yml): a `vX.Y.Z` release on
// kouji-dev/orrery-releases holding Orrery_X.Y.Z_x64-setup.exe(.sig), Orrery_X.Y.Z_aarch64.dmg,
// Orrery_X.Y.Z_aarch64.app.tar.gz(.sig) and latest.json, and ade-mac-latest.json on that repository's main, which Macs read.
//
//   pnpm release:desktop:local build             on Windows, and on the Mac: package, sign, upload into the draft
//   pnpm release:desktop:local build --dry-run   package this working tree into dist-desktop: nothing signed or public
//   pnpm release:desktop:local status            what the release holds, and what is missing
//   pnpm release:desktop:local publish --summary "One sentence."
//                                                latest.json, the release made the latest, the Mac feed, the site's
//                                                changelog.json, then a check of what is public
//
//   --no-build   package the binaries already built (build only)
//   --summary    the release in one sentence, for changelog.json; needed until the version is in it
//   --yes        publish without asking
//
// X.Y.Z is harness/clients/desktop/Cargo.toml's version. `build` and `publish` want HEAD to be the tag vX.Y.Z with
// nothing uncommitted, so both machines package the same commit, and a `## X.Y.Z` section in
// harness/clients/desktop/CHANGELOG.md: the release page and the update prompt's notes. The signing key is TAURI_SIGNING_PRIVATE_KEY(_PASSWORD)
// from the environment, else ~/.tauri/release.env (the old ADE's updater key: installed apps check updates with it).
//
// The Mac may come later: `publish` with only Windows uploaded publishes Windows; `build` on the Mac then adds its
// files to the published release and a second `publish` writes the Mac's feed.
//
// Limits: Windows x64 and Apple silicon only, each built on its own system (no cross build); unsigned for
// SmartScreen and Gatekeeper (ad-hoc on macOS); it never bumps the version, commits, tags or pushes this
// repository; a published Windows installer is never replaced (release a new version); no install test is run, the
// check only reads the feeds and that their files answer (smoke.mjs).
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { cargoVersion } from './bump-harness.mjs';
import { OLD_ADE_LAST, continuesOldAde } from './desktop-latest-json.mjs';
import { REPO, assetNames, confirm, draftState, out, run, tryOut } from './gh.mjs';
import { parseEnvFile } from './local-harness.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const USAGE = 'say one of: build [--dry-run] [--no-build], status, publish --summary "One sentence." [--yes]';

/** Command line → options. Throws on anything it does not know, with the usage. */
export function parseArgs(argv) {
  const o = { verb: null, dryRun: false, build: true, yes: false, summary: null };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (['build', 'status', 'publish'].includes(a) && !o.verb) o.verb = a;
    else if (a === '--dry-run') o.dryRun = true;
    else if (a === '--no-build') o.build = false;
    else if (a === '--yes') o.yes = true;
    else if (a === '--summary') o.summary = (argv[++i] ?? '').trim();
    else throw new Error(`unknown argument "${a}": ${USAGE}`);
  }
  if (!o.verb) throw new Error(USAGE);
  if ((o.dryRun || !o.build) && o.verb !== 'build') throw new Error('--dry-run and --no-build go with build');
  if (o.yes && o.verb !== 'publish') throw new Error('--yes goes with publish');
  if (o.summary !== null && o.verb !== 'publish') throw new Error('--summary goes with publish');
  if (o.summary !== null && (!o.summary || o.summary.startsWith('--') || o.summary.includes('\n'))) throw new Error('--summary needs one sentence in quotes: --summary "What this release brings."');
  return o;
}

/** The files of `dir` a build uploads: this system's installers and their signatures, nothing staged. */
export function uploads(files) {
  return files.filter((f) => /(-setup\.exe|\.dmg|\.app\.tar\.gz)(\.sig)?$/.test(f) && !f.endsWith('.dmg.sig')).sort();
}

/** What a release's file names say is there: a platform counts only with its signature. */
export function held(names) {
  const has = (end) => names.some((n) => n.endsWith(end));
  return {
    windows: has('-setup.exe') && has('-setup.exe.sig'),
    mac: has('.app.tar.gz') && has('.app.tar.gz.sig') && has('.dmg'),
    latest: names.includes('latest.json'),
  };
}

/**
 * May this system upload into the release? `draft` is null (none yet), true or false (published).
 * A published release still takes the Mac's files (the Mac may lag); its Windows installer is never replaced.
 */
export function mayUpload(draft, platform) {
  if (draft === false && platform !== 'darwin') return 'is already published: its Windows installer is not replaced. Release a new version';
  return null;
}

/** What `publish` does with what the release holds, or why it cannot. */
export function publishPlan(draft, has) {
  if (draft === null) return { error: 'has no release yet: run `build` first' };
  if (!has.windows) return { error: 'holds no signed Windows installer: run `build` on Windows first' };
  return {
    release: draft, // a draft becomes the latest release; a published one stays as it is
    latestJson: draft || has.mac, // rewritten when the Mac joins a published release
    require: has.mac ? 'windows-x86_64,darwin-aarch64' : 'windows-x86_64',
    macFeed: has.mac,
  };
}

const say = (text) => console.log(`\n=== ${text}`);

/** The signing key: the environment's, else ~/.tauri/release.env's. Never printed. */
export function signingEnv() {
  const file = join(homedir(), '.tauri', 'release.env');
  const saved = existsSync(file) ? parseEnvFile(readFileSync(file, 'utf8')) : {};
  const key = process.env.TAURI_SIGNING_PRIVATE_KEY || saved.TAURI_SIGNING_PRIVATE_KEY;
  if (!key) {
    throw new Error(`no TAURI_SIGNING_PRIVATE_KEY in the environment or in ${file}: add the old ADE's updater key there (and its _PASSWORD), as on the PC that released it`);
  }
  return {
    TAURI_SIGNING_PRIVATE_KEY: key,
    TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? saved.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? '',
  };
}

const CHANGELOG = join(root, 'harness', 'clients', 'desktop', 'CHANGELOG.md');

/** The `## X.Y.Z` section of the changelog: what the release page and the update prompt say changed. */
export function notesFor(version, text) {
  const at = text.split(/\r?\n/);
  const start = at.findIndex((l) => l.trim() === `## ${version}`);
  if (start < 0) throw new Error(`harness/clients/desktop/CHANGELOG.md has no "## ${version}": write what changed for a person updating, then commit`);
  const end = at.findIndex((l, i) => i > start && /^## /.test(l));
  const body = at.slice(start + 1, end < 0 ? undefined : end).join('\n').trim();
  if (!body) throw new Error(`"## ${version}" in harness/clients/desktop/CHANGELOG.md is empty: write what changed`);
  return body;
}

/** A release's entry in changelog.json, which the site's changelog page reads: one item per bullet of its notes. */
export function changelogEntry({ version, notes, summary, ref, date }) {
  const items = [];
  for (const line of notes.split(/\r?\n/)) {
    if (/^[-*] /.test(line)) items.push(line.slice(2).trim());
    else if (items.length && line.trim()) items[items.length - 1] += ` ${line.trim()}`;
  }
  return {
    tag: `v${version}`,
    channel: 'beta',
    date: date.toLocaleDateString('en-US', { month: 'long', day: 'numeric', year: 'numeric' }),
    ref,
    summary,
    // shortcut: fix or feature is read from the wording; edit the entry when one is wrong, or mark it in CHANGELOG.md if that happens often.
    commits: (items.length ? items : [notes]).map((msg) => ({ type: /^(fix|fewer)|\bno longer\b/i.test(msg) ? 'fix' : 'feat', hash: ref, scope: 'desktop', msg })),
  };
}

/** The version, and that this checkout is the release's commit. */
function release({ strict }) {
  const version = cargoVersion(readFileSync(join(root, 'harness', 'clients', 'desktop', 'Cargo.toml'), 'utf8'));
  if (!continuesOldAde(version)) {
    throw new Error(`version ${version} is not past ${OLD_ADE_LAST}, the old ADE's last: set a higher version in harness/clients/desktop/Cargo.toml`);
  }
  const tag = `v${version}`;
  if (strict) {
    if (out('git', ['status', '--porcelain'])) throw new Error('there are uncommitted changes: commit or set them aside first (or `build --dry-run`)');
    const at = tryOut('git', ['rev-parse', '-q', '--verify', `refs/tags/${tag}^{commit}`]);
    const head = out('git', ['rev-parse', 'HEAD']);
    if (at !== head) {
      throw new Error(
        at
          ? `${tag} is another commit (${at.slice(0, 8)}), HEAD is ${head.slice(0, 8)}: check out the tag (git checkout ${tag}), or set a new version`
          : `there is no tag ${tag} here: on the commit to release, git tag ${tag} && git push origin ${tag}; on the other machine, git fetch --tags && git checkout ${tag}`,
      );
    }
    if (!tryOut('gh', ['auth', 'status'])) throw new Error('gh is not logged in: gh auth login');
  }
  const notes = notesFor(version, existsSync(CHANGELOG) ? readFileSync(CHANGELOG, 'utf8') : '');
  return { version, tag, notes };
}

function build(o) {
  if (!['win32', 'darwin'].includes(process.platform)) throw new Error(`the desktop app packages on Windows and macOS, not ${process.platform}`);
  const { version, tag, notes } = release({ strict: !o.dryRun });
  const pack = ['scripts/release/desktop-package.mjs', ...(o.build ? [] : ['--no-build'])];
  if (o.dryRun) {
    say(`Orrery ${version}, a dry run: packaged into dist-desktop, nothing signed, nothing uploaded`);
    run(process.execPath, [...pack, '--out', 'dist-desktop']);
    return;
  }
  const env = signingEnv();
  const draft = draftState(tag);
  const refused = mayUpload(draft, process.platform);
  if (refused) throw new Error(`${tag} ${refused}`);
  const dist = mkdtempSync(join(tmpdir(), 'orrery-desktop-release-'));
  try {
    say(`build, package and sign Orrery ${version} (${process.platform})`);
    run(process.execPath, [...pack, '--out', dist, '--sign'], env);
    if (draft === null) {
      say(`open the draft ${tag} on ${REPO}`);
      run('gh', ['release', 'create', tag, '--repo', REPO, '--draft', '--latest=false', '--title', `Orrery ${tag}`, '--notes', notes]);
    }
    const files = uploads(readdirSync(dist)).map((f) => join(dist, f));
    if (!files.length) throw new Error(`the packager left nothing to upload in ${dist}`);
    say(`upload ${files.length} files into ${tag}${draft === false ? ' (already published: the Mac joins it)' : ''}`);
    run('gh', ['release', 'upload', tag, ...files, '--repo', REPO, '--clobber']);
  } finally {
    rmSync(dist, { recursive: true, force: true });
  }
  status(tag);
}

function status(tag = release({ strict: false }).tag) {
  const draft = draftState(tag);
  const names = assetNames(tag);
  const has = held(names);
  say(`${tag} on ${REPO}: ${draft === null ? 'no release yet' : draft ? 'a draft' : 'published'}`);
  for (const n of names) console.log(`  ${n}`);
  console.log(`  Windows: ${has.windows ? 'uploaded' : 'missing: pnpm release:desktop:local build on Windows'}`);
  console.log(`  Mac:     ${has.mac ? 'uploaded' : 'missing: pnpm release:desktop:local build on the Mac'}`);
  if (draft !== false && has.windows) console.log('  next: pnpm release:desktop:local publish --summary "One sentence."');
  else if (draft === false && has.mac && !tryOut('gh', ['api', `repos/${REPO}/contents/ade-mac-latest.json`, '--jq', '.content'])?.length) {
    console.log('  next: pnpm release:desktop:local publish (the Mac feed)');
  }
}

/** Writes `text` to `path` on orrery-releases main. `sha` is the file replaced (null: a new one): one changed since is refused. */
function putFile(dir, path, sha, text, message) {
  const body = join(dir, 'put.json');
  // From a file: the changelog is past Windows' command-line limit.
  writeFileSync(body, JSON.stringify({ message, content: Buffer.from(text).toString('base64'), ...(sha ? { sha } : {}) }));
  run('gh', ['api', '-X', 'PUT', `repos/${REPO}/contents/${path}`, '--silent', '--input', body]);
}

/** changelog.json on orrery-releases main, and the sha a write must name. */
function readChangelog() {
  const path = `repos/${REPO}/contents/changelog.json`;
  // The sha first: a change between the two reads then refuses the write instead of being lost.
  const sha = out('gh', ['api', path, '--jq', '.sha']);
  const list = JSON.parse(out('gh', ['api', '-H', 'Accept: application/vnd.github.raw+json', path]));
  if (!Array.isArray(list)) throw new Error(`changelog.json on ${REPO} is not a list: fix it there first`);
  return { sha, list };
}

async function publish(o) {
  const { version, tag, notes } = release({ strict: true });
  const draft = draftState(tag);
  const plan = publishPlan(draft, held(assetNames(tag)));
  if (plan.error) throw new Error(`${tag} ${plan.error}`);
  const listed = readChangelog().list.some((e) => e.tag === tag);
  if (!listed && !o.summary) throw new Error(`${tag} is not in changelog.json yet: say the release in one sentence, --summary "What this release brings."`);
  const what = [plan.release && `publish ${tag} as the latest release (every installed Orrery on Windows updates to it)`, plan.macFeed && 'point Macs at it (ade-mac-latest.json)', !listed && "add it to the site's changelog"]
    .filter(Boolean)
    .join(', and ') || 'check what is public';
  if (!o.yes) await confirm(`This will ${what}.\nA published release is not taken back. Type ${tag} to go on: `, tag);
  const dir = mkdtempSync(join(tmpdir(), 'orrery-desktop-publish-'));
  try {
    run('gh', ['release', 'download', tag, '--repo', REPO, '--dir', dir]);
    const feed = ['scripts/release/desktop-latest-json.mjs', '--version', version, '--dir', dir, '--repo', REPO, '--notes', notes];
    if (plan.latestJson) {
      say('latest.json');
      run(process.execPath, [...feed, '--out', join(dir, 'latest.json'), '--require', plan.require]);
      run('gh', ['release', 'upload', tag, join(dir, 'latest.json'), '--repo', REPO, '--clobber']);
    }
    if (plan.release) {
      say(`publish ${tag} as the latest release`);
      run('gh', ['release', 'edit', tag, '--repo', REPO, '--draft=false', '--latest', '--title', `Orrery ${tag}`, '--notes', notes]);
    }
    if (plan.macFeed) {
      say('ade-mac-latest.json on main');
      const mac = join(dir, 'ade-mac-latest.json');
      run(process.execPath, [...feed, '--out', mac, '--only', 'darwin']);
      const sha = tryOut('gh', ['api', `repos/${REPO}/contents/ade-mac-latest.json`, '--jq', '.sha']);
      putFile(dir, 'ade-mac-latest.json', sha, readFileSync(mac, 'utf8'), `chore(desktop): Mac at ${tag}`);
    } else {
      console.log(`\nThe Mac is not in ${tag} yet: Macs stay on their version. On the Mac: pnpm release:desktop:local build, then publish again.`);
    }
    if (!listed) {
      say('changelog.json on main');
      // Read again: it may have changed while this waited for the confirmation.
      const { sha, list } = readChangelog();
      const entry = changelogEntry({ version, notes, summary: o.summary, ref: out('git', ['rev-parse', 'HEAD']).slice(0, 7), date: new Date() });
      putFile(dir, 'changelog.json', sha, `${JSON.stringify([entry, ...list.filter((e) => e.tag !== tag)], null, 2)}\n`, `chore(changelog): ${tag}`);
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  status(tag);
  say('check what is public');
  // Ten minutes: the raw feeds are cached for about five.
  run(process.execPath, ['scripts/release/smoke.mjs', 'desktop', '--expect', version, '--wait', '600', ...(plan.macFeed ? [] : ['--windows-only'])]);
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const o = parseArgs(process.argv.slice(2));
    if (o.verb === 'build') build(o);
    else if (o.verb === 'status') status();
    else await publish(o);
  } catch (e) {
    console.error(`release:desktop:local: ${e.message}`);
    process.exit(1);
  }
}
