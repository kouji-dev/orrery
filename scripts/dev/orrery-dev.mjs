// Build and run the orrery from this checkout against a dev home, apart from the
// installed Orrery (`~/.orrery` is never read or written).
//
//   pnpm orrery:build [--fresh]    orrery + every shipped extension (debug), installed into the dev home;
//                                  --fresh empties the dev home's extensions/ first (drops removed ones)
//   pnpm orrery:build:release      the same, release profile
//   pnpm orrery:dev [args...]      run the debug build:   <target>/debug/orrery   [args]
//   pnpm orrery:dev:release [...]  run the release build: <target>/release/orrery [args]
//   pnpm orrery:where              print the dev home, the target folder and the binaries
//   pnpm orrery:reset              delete the dev home (the next run is a first run)
//
// The dev home is ORRERY_HOME when set, else ~/.orrery-dev. The build folder is
// CARGO_TARGET_DIR when set, else this repo's shared cache when the machine has one
// (~/.claude/scripts/cargo-shared-target.mjs), else ./target. Cargo runs with -j 6.
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, rmSync, statSync } from 'node:fs';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

export function devHome(env = process.env) {
  return env.ORRERY_HOME && env.ORRERY_HOME.length ? env.ORRERY_HOME : join(homedir(), '.orrery-dev');
}

export function targetDir(env = process.env, root = process.cwd()) {
  if (env.CARGO_TARGET_DIR) return env.CARGO_TARGET_DIR;
  const shared = join(homedir(), '.claude', 'scripts', 'cargo-shared-target.mjs');
  if (existsSync(shared)) {
    try {
      return execFileSync(process.execPath, [shared], { cwd: root, encoding: 'utf8' }).trim();
    } catch {
      /* fall through to ./target */
    }
  }
  return resolve(root, 'target');
}

export function devBinary(target, profile = 'debug') {
  return join(target, profile, process.platform === 'win32' ? 'orrery.exe' : 'orrery');
}

/** A file whose change the dev build is made from (not docs, not the xtask runner). */
export const feedsTheBuild = (f) =>
  /(\.rs|(^|\/)Cargo\.(toml|lock)|(^|\/)orrery\.toml)$/.test(f) && !/^harness\/(xtask|docs)\//.test(f);

/** Newest change to the harness sources: the last commit, or a modified or new file under harness/. */
export function newestSource(root = process.cwd()) {
  const git = (args) => spawnSync('git', args, { cwd: root, encoding: 'utf8' }).stdout ?? '';
  let newest = Number(git(['log', '-1', '--format=%ct']).trim() || 0) * 1000;
  for (const f of git(['ls-files', '-m', '-o', '--exclude-standard', '--', 'harness', 'Cargo.toml', 'Cargo.lock']).split(/\r?\n/).filter(feedsTheBuild)) {
    try {
      newest = Math.max(newest, statSync(join(root, f)).mtimeMs);
    } catch {
      /* deleted since */
    }
  }
  return newest;
}

/** Refuse to delete anything that is the installed Orrery's home. */
export function safeToReset(home) {
  return resolve(home) !== resolve(join(homedir(), '.orrery'));
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [mode, ...args] = process.argv.slice(2);
  const home = devHome();
  const target = targetDir();
  const env = { ...process.env, ORRERY_HOME: home, CARGO_TARGET_DIR: target, CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS || '6' };
  const shell = process.platform === 'win32';

  if (mode === 'where') {
    const show = (p) => `${p}${existsSync(p) ? '' : '  (not built)'}`;
    console.log(`dev home   ${home}\ntarget     ${target}\ndebug      ${show(devBinary(target))}\nrelease    ${show(devBinary(target, 'release'))}`);
    process.exit(0);
  }
  if (mode === 'reset') {
    if (!safeToReset(home)) {
      console.error(`orrery:reset: ${home} is the installed Orrery's home; refusing. Set ORRERY_HOME to a dev folder.`);
      process.exit(1);
    }
    rmSync(home, { recursive: true, force: true });
    console.log(`deleted ${home}; the next pnpm orrery:dev is a first run`);
    process.exit(0);
  }
  if (mode === 'build' || mode === 'build:release') {
    mkdirSync(home, { recursive: true });
    const profile = mode === 'build:release' ? ['--profile', 'release'] : [];
    if (args.includes('--fresh')) {
      args.splice(args.indexOf('--fresh'), 1);
      if (!safeToReset(home)) {
        console.error(`orrery:build --fresh: ${home} is the installed Orrery's home; refusing.`);
        process.exit(1);
      }
      try {
        rmSync(join(home, 'extensions'), { recursive: true, force: true });
      } catch (e) {
        if (e.code !== 'EBUSY' && e.code !== 'EPERM') throw e;
        console.error(`orrery:build --fresh: ${e.path} is in use: an orrery on the dev home is running. Close it (/exit, or Ctrl+C), then run this again.`);
        process.exit(1);
      }
      console.error(`orrery:build: emptied ${join(home, 'extensions')}`);
    }
    console.error(`orrery:build: orrery + extensions into ${join(home, 'extensions')} (target ${target})`);
    const r = spawnSync('cargo', ['xtask', 'dev-extensions', '--shipped', ...profile, ...args], { stdio: 'inherit', env, shell });
    process.exit(r.status ?? 1);
  }
  if (mode === 'run' || mode === 'run:release') {
    const bin = devBinary(target, mode === 'run:release' ? 'release' : 'debug');
    if (!existsSync(bin)) {
      console.error(`orrery:dev: no ${bin}; build it first: pnpm orrery:build${mode === 'run:release' ? ':release' : ''}`);
      process.exit(1);
    }
    mkdirSync(home, { recursive: true });
    if (statSync(bin).mtimeMs < newestSource()) {
      console.error(`orrery:dev: warning: ${bin} is older than your latest change; rebuild: pnpm orrery:build${mode === 'run:release' ? ':release' : ''}`);
    }
    console.error(`orrery:dev: ${bin} with ORRERY_HOME=${home}`);
    const r = spawnSync(bin, args, { stdio: 'inherit', env });
    process.exit(r.status ?? 1);
  }
  console.error('usage: orrery-dev.mjs build|build:release|run|run:release|where|reset [args]');
  process.exit(2);
}
