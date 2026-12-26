// Points new installs back at an earlier release: one kouji-dev/orrery-releases already holds. Deletes nothing.
//
//   pnpm release:rollback harness harness-vX.Y.Z [--dry-run]
//       harness-latest.json and the built-in entries of extensions.json as they were at that release, in one commit
//   pnpm release:rollback desktop vX.Y.Z [--dry-run]
//       that release marked "latest" (latest.json is read from it), and ade-mac-latest.json as it was then
//
// <tag> is the version to go back to, not the bad one. Undo it the same way, with the newer tag.
//
// Limits: nothing already installed downgrades: installed Desktop apps wait for a newer version, so ship a patch;
// a harness goes back only by installing again. npm and crates.io versions stay public. changelog.json keeps the bad
// release, so `release:smoke desktop` names it until the patch. The raw feeds are cached for about five minutes.
// The restored built-ins get today as their `updated` date.
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { REPO, assetNames, confirm, draftState, out, run, tryOut } from './gh.mjs';
import { held } from './local-desktop.mjs';
import { mergeList } from './merge-list.mjs';

const USAGE = 'usage: rollback.mjs harness harness-vX.Y.Z | desktop vX.Y.Z  [--dry-run]';

/** Command line → options; `tag` is the version to go back to. */
export function parseArgs(argv) {
  const [part, tag, ...more] = argv.filter((a) => a !== '--dry-run');
  const shape = { harness: /^harness-v(\d+\.\d+\.\d+)$/, desktop: /^v(\d+\.\d+\.\d+)$/ }[part];
  const version = shape?.exec(tag ?? '')?.[1];
  if (!version || more.length) throw new Error(USAGE);
  return { part, tag, version, dryRun: argv.includes('--dry-run') };
}

/** Is version `a` at most `b`? Both X.Y.Z. */
export function atMost(a, b) {
  const [x, y] = [a, b].map((v) => v.split('.').map(Number));
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] < y[i];
  return true;
}

/** Every version `file` has had on main, newest first: `{ commit, version }`. */
function versions(clone, file) {
  const commits = out('git', ['-C', clone, 'log', '--first-parent', '--format=%H', '--', file]).split('\n').filter(Boolean);
  return commits.flatMap((commit) => {
    const text = tryOut('git', ['-C', clone, 'show', `${commit}:${file}`]);
    return text === null ? [] : [{ commit, version: JSON.parse(text).version }];
  });
}

const show = (clone, rev, file) => out('git', ['-C', clone, 'show', `${rev}:${file}`]);

/** Writes the manifest and the list as they were while `version` was current into `clone`. */
export function restoreHarness(clone, version, today) {
  const history = versions(clone, 'harness-latest.json');
  const at = history.findIndex((h) => h.version === version);
  if (at < 0) throw new Error(`harness-latest.json was never at ${version}: pick one of ${[...new Set(history.map((h) => h.version))].join(', ')}`);
  // A release commits its manifest, then its list: the list to go back to is the one just before the next manifest.
  const then = at === 0 ? 'HEAD' : `${history[at - 1].commit}^`;
  const list = JSON.parse(readFileSync(join(clone, 'extensions.json'), 'utf8'));
  // A built-in released on its own since keeps that newer entry: mergeList refuses an id listed twice.
  const own = new Set(list.extensions.filter((e) => !e.builtin).map((e) => e.id));
  const builtins = JSON.parse(show(clone, then, 'extensions.json')).extensions.filter((e) => e.builtin && !own.has(e.id));
  if (!builtins.length) throw new Error(`extensions.json had no built-in at ${version}: nothing was changed`);
  writeFileSync(join(clone, 'harness-latest.json'), `${show(clone, history[at].commit, 'harness-latest.json')}\n`);
  writeFileSync(join(clone, 'extensions.json'), `${JSON.stringify(mergeList(list, builtins, today), null, 2)}\n`);
}

/** Writes the Mac feed of `version`, or of the last one before it that had a Mac, into `clone`; answers its version. */
export function restoreMac(clone, version) {
  // The highest, not the newest commit: after a rollback the newest is the older version.
  const was = versions(clone, 'ade-mac-latest.json')
    .filter((h) => atMost(h.version, version))
    .reduce((best, h) => (best && atMost(h.version, best.version) ? best : h), null);
  if (!was) throw new Error(`no Mac feed at ${version} or before: nothing was changed`);
  writeFileSync(join(clone, 'ade-mac-latest.json'), `${show(clone, was.commit, 'ade-mac-latest.json')}\n`);
  return was.version;
}

async function main(argv) {
  const { part, tag, version, dryRun } = parseArgs(argv);
  const state = draftState(tag);
  if (state !== false) throw new Error(state ? `${tag} is a draft, never published: pick a published release` : `no release ${tag} on ${REPO}: check the tag, and that gh is logged in (gh auth login)`);
  if (part === 'desktop') {
    const has = held(assetNames(tag));
    if (!has.windows || !has.latest) throw new Error(`${tag} holds no signed Windows installer with its latest.json: pick another release`);
  }
  const clone = mkdtempSync(join(tmpdir(), 'orrery-rollback-'));
  try {
    // The whole history: the earlier states are read from it.
    run('git', ['clone', '-q', `https://github.com/${REPO}.git`, clone]);
    const says = [];
    if (part === 'harness') {
      restoreHarness(clone, version, new Date().toISOString().slice(0, 10));
      says.push(`new installs get the harness ${version}, and its built-in extensions`);
    } else {
      const mac = restoreMac(clone, version);
      says.push(`${tag} becomes the latest release (new Windows installs)`, `the Mac feed goes to ${mac}`);
    }
    run('git', ['-C', clone, 'add', '-A']);
    const changed = tryOut('git', ['-C', clone, 'diff', '--cached', '--quiet']) === null;
    console.log(`\n${says.join('; ')}.`);
    if (changed) run('git', ['-C', clone, '--no-pager', 'diff', '--cached', '--stat']);
    else console.log(`the files on main are already at ${version}`);
    console.log('What is already installed does not downgrade; npm and crates.io versions stay.');
    if (dryRun) return console.log('Dry run: nothing was changed.');
    await confirm(`Type ${tag} to go back to it: `, tag);
    if (changed) {
      run('git', ['-C', clone, '-c', 'user.name=orrery-release', '-c', 'user.email=orrery-release@users.noreply.github.com', 'commit', '-q', '-m', `chore(${part}): back to ${tag}`]);
      run('git', ['-C', clone, 'push', '-q']);
    }
    if (part === 'desktop') {
      run('gh', ['release', 'edit', tag, '--repo', REPO, '--latest']);
      const latest = out('gh', ['api', `repos/${REPO}/releases/latest`, '--jq', '.tag_name']);
      if (latest !== tag) throw new Error(`GitHub still names ${latest} as the latest: gh release edit ${tag} --repo ${REPO} --latest`);
      console.log(`${tag} is the latest release.`);
    } else run(process.execPath, ['scripts/release/smoke.mjs', 'harness', '--expect', version, '--wait', '600']);
  } finally {
    rmSync(clone, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv.slice(2)).catch((e) => {
    console.error(`rollback: ${e.message}`);
    process.exitCode = 1;
  });
}
