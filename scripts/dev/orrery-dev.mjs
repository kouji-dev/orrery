// Build and run the orrery from this checkout against a dev home, apart from the
// installed Orrery (`~/.orrery` is never read or written).
//
//   pnpm orrery:build              orrery + every shipped extension (debug), staged in <target>/debug/extensions;
//                                  nothing is copied into the dev home
//   pnpm orrery:build:release      the same, release profile
//   pnpm orrery:dev [args...]      run the debug build:   <target>/debug/orrery   [args]
//   pnpm orrery:dev:release [...]  run the release build: <target>/release/orrery [args]
//   pnpm orrery:where              print the dev home, the target folder and the binaries
//   pnpm orrery:reset              delete the dev home (the next run is a first run)
//   pnpm desktop:dev               the desktop client (plan 58): builds orrery-desktop, runs a copy of it with
//                                  --dev, so its window reloads when a file of its UI is saved
//
// The dev home is ORRERY_HOME when set, else ~/.orrery-dev. The build folder is
// CARGO_TARGET_DIR when set, else this repo's shared cache when the machine has one
// (~/.claude/scripts/cargo-shared-target.mjs), else ./target. Cargo runs with -j 6.
//
// orrery:dev makes the dev home install Orrery's own extensions from the build, the way a
// release installs them from GitHub: it adds [registry] extensionSources =
// ["<target>/<profile>/extensions"] to the dev home's config.toml when the key is missing
// (nothing else is written). The first run, `orrery install <id>` and updates then read there.
import { execFileSync, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join, resolve, dirname } from 'node:path';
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

/**
 * `text` (a config.toml) with `[registry] extensionSources = [folder]` added when no
 * extensionSources key is there; otherwise `text` unchanged. Comments and keys are kept.
 */
export function withExtensionSources(text, folder) {
  if (/^\s*extensionSources\s*=/m.test(text)) return text;
  const line = `extensionSources = [${JSON.stringify(folder.replace(/\\/g, '/'))}]`;
  const header = /^\[registry\]\s*$/m;
  if (header.test(text)) return text.replace(header, (h) => `${h}\n${line}`);
  const sep = text ? (text.endsWith('\n') ? '\n' : '\n\n') : '';
  return `${text}${sep}[registry]\n${line}\n`;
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
    const profile = mode === 'build:release' ? ['--profile', 'release'] : [];
    const staged = join(target, mode === 'build:release' ? 'release' : 'debug', 'extensions');
    console.error(`orrery:build: orrery + extensions, staged in ${staged} (the dev home is not touched)`);
    const r = spawnSync('cargo', ['xtask', 'dev-extensions', '--shipped', '--no-install', ...profile, ...args], { stdio: 'inherit', env, shell });
    if (r.status === 0) console.error('orrery:build: done. pnpm orrery:dev installs what it needs from there; pnpm orrery:dev install <id> for more');
    process.exit(r.status ?? 1);
  }
  if (mode === 'run' || mode === 'run:release') {
    const bin = devBinary(target, mode === 'run:release' ? 'release' : 'debug');
    if (!existsSync(bin)) {
      console.error(`orrery:dev: no ${bin}; build it first: pnpm orrery:build${mode === 'run:release' ? ':release' : ''}`);
      process.exit(1);
    }
    mkdirSync(home, { recursive: true });
    const config = join(home, 'config.toml');
    const before = existsSync(config) ? readFileSync(config, 'utf8') : '';
    const sources = join(target, mode === 'run:release' ? 'release' : 'debug', 'extensions');
    const after = withExtensionSources(before, sources);
    if (after !== before) {
      writeFileSync(config, after);
      console.error(`orrery:dev: ${config}: [registry] extensionSources = ["${sources}"]`);
    }
    if (statSync(bin).mtimeMs < newestSource()) {
      console.error(`orrery:dev: warning: ${bin} is older than your latest change; rebuild: pnpm orrery:build${mode === 'run:release' ? ':release' : ''}`);
    }
    console.error(`orrery:dev: ${bin} with ORRERY_HOME=${home}`);
    const r = spawnSync(bin, args, { stdio: 'inherit', env });
    process.exit(r.status ?? 1);
  }
  if (mode === 'desktop') {
    const b = spawnSync('cargo', ['build', '-p', 'orrery-desktop'], { stdio: 'inherit', env, shell });
    if (b.status !== 0) process.exit(b.status ?? 1);
    const exe = process.platform === 'win32' ? 'orrery-desktop.exe' : 'orrery-desktop';
    // A copy runs: the build output stays free for the next build, and another worktree's build cannot replace it.
    const dir = join(tmpdir(), 'orrery-desktop-dev');
    mkdirSync(dir, { recursive: true });
    try {
      copyFileSync(join(target, 'debug', exe), join(dir, exe));
    } catch {
      console.error(`desktop:dev: ${join(dir, exe)} is in use: close the "Orrery (dev)" window, then run this again`);
      process.exit(1);
    }
    // The node it talks to is the dev home's, run by `pnpm desktop:try`'s copy of `orrery` (its extensions beside it), else this build's.
    const name = process.platform === 'win32' ? 'orrery.exe' : 'orrery';
    const tried = join(tmpdir(), 'orrery-desktop-try', name);
    const harness = env.ORRERY_HARNESS_BIN || (existsSync(tried) ? tried : devBinary(target));
    if (!existsSync(harness)) {
      console.error('desktop:dev: no `orrery` to run the node with: run `pnpm desktop:try -Build` once (it builds orrery and its extensions and links the views into the dev home), quit it, then run this again');
      process.exit(1);
    }
    env.ORRERY_HARNESS_BIN = harness;
    env.PATH = `${dirname(harness)}${process.platform === 'win32' ? ';' : ':'}${env.PATH ?? env.Path ?? ''}`;
    console.error(`desktop:dev: ORRERY_HOME=${home}, the node from ${harness}`);
    console.error('desktop:dev: the window reloads when a file under harness/clients/desktop/ui or harness/clients/app/ui is saved; a Rust change needs this command again');
    const r = spawnSync(join(dir, exe), ['--dev', process.cwd(), ...args], { stdio: 'inherit', env });
    process.exit(r.status ?? 1);
  }
  console.error('usage: orrery-dev.mjs build|build:release|run|run:release|where|reset|desktop [args]');
  process.exit(2);
}
