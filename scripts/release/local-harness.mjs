import { AsyncLocalStorage } from 'node:async_hooks';
import { execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync, copyFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { cargoVersion } from './bump-harness.mjs';
// Only the repository: this script's runners are async and labelled per lane, unlike gh.mjs's.
import { REPO } from './gh.mjs';

// A harness release from this PC, by the flow GitHub ran (plan 19): stamp, commit, tag,
// push, build, publish. Only the Mac build runs elsewhere: on Codemagic (codemagic.yaml) when
// release.env names it, else on GitHub.
//
//   pnpm release:harness:local release|patch   a release
//   pnpm release:harness:local --dry-run       tests and builds this working tree: nothing is stamped or public
//   pnpm release:harness:local --resume harness-vX.Y.Z   finish one that failed after its push
//
//   --no-tests   skip the test gate
//   --jobs N     cargo jobs per build (default 6); Windows and Linux build at once
//   --mac-on-github   build the Mac on GitHub's runner even when release.env names Codemagic (its minutes are used up)
//
// What depends on what (plan 19). A failure stops what depends on it, and what is already running
// beside it finishes, because a rerun reuses it. Nothing is ever killed.
//
//   checkout -> tests, alone -> stamp -> draft
//     -> dry runs -> Windows  |  Linux  |  Mac            nothing public yet
//     -> upload, push main and the tag                    only once all of those passed
//     -> crates.io  |  npm publish
//     -> install test, publish, lists  |  npm visible -> ADE bump

const RUST_VERSION = '1.97.0';
const WINDOWS = 'x86_64-pc-windows-msvc';
const MAC = 'aarch64-apple-darwin';
const CACHE_CAP_GB = 60;

/** Command line → options. Throws on anything it does not know, with the usage. */
export function parseArgs(argv) {
  const o = { kind: null, dryRun: false, resume: null, tests: true, jobs: 6, macOnGithub: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === 'release' || a === 'patch') o.kind = a;
    else if (a === '--dry-run') o.dryRun = true;
    else if (a === '--no-tests') o.tests = false;
    else if (a === '--resume') o.resume = argv[++i];
    else if (a === '--jobs') o.jobs = Number(argv[++i]);
    else if (a === '--mac-on-github') o.macOnGithub = true;
    else throw new Error(`unknown argument "${a}"`);
  }
  if (!Number.isInteger(o.jobs) || o.jobs < 1) throw new Error('--jobs needs a whole number');
  if (o.resume !== null && !/^harness-v\d+\.\d+\.\d+$/.test(o.resume ?? '')) throw new Error('--resume needs a tag: harness-vX.Y.Z');
  if ([o.kind, o.dryRun || null, o.resume].filter(Boolean).length !== 1) throw new Error('say one of: release, patch, --dry-run, --resume <tag>');
  return o;
}

/** `KEY=value` lines → an object. A value may hold `=`; `#` lines and blanks are skipped. */
export function parseEnvFile(text) {
  const out = {};
  for (const line of text.split(/\r?\n/)) {
    if (!line || line.startsWith('#')) continue;
    const at = line.indexOf('=');
    if (at > 0) out[line.slice(0, at).trim()] = line.slice(at + 1);
  }
  return out;
}

/** `C:\Users\me\x` → `/mnt/c/Users/me/x`. */
export function toWslPath(path) {
  const m = /^([A-Za-z]):[\\/](.*)$/.exec(path);
  if (!m) throw new Error(`not a Windows path: ${path}`);
  return `/mnt/${m[1].toLowerCase()}/${m[2].replaceAll('\\', '/')}`;
}

/** The release body, as the workflow wrote it. */
export function releaseNotes(tag, commits) {
  const bt = '`';
  return `Orrery harness ${tag.replace(/^harness-/, '')}: the ${bt}orrery${bt} CLI, ${bt}orrery-relay${bt} and, on Windows, the ADE (${bt}orrery-app${bt}, ${bt}orrery --ade${bt}).

Install: ${bt}curl -fsSL https://getorrery.dev/install.sh | sh${bt}
(Windows: ${bt}irm https://getorrery.dev/install.ps1 | iex${bt}).

${commits}
`;
}

/** What starts the Mac build of `ref` on Codemagic: `{ branch }` before the push, `{ tag }` after it. */
export function codemagicBuild(appId, ref) {
  return { appId, workflowId: 'harness-mac', ...ref };
}

/** The private branch the Mac builds from before anything is public. codemagic.yaml reads the tag from its name. */
export const candidateBranch = (tag) => `release/${tag}`;

/**
 * Runs `[name, fn]` tasks side by side. A failure is named at once and stops nothing beside it:
 * they finish, a rerun reuses them, and the caller goes no further. Rejects naming every failure.
 */
export async function together(tasks, onFail) {
  const results = await Promise.allSettled(
    tasks.map(([name, fn]) =>
      fn().catch((e) => {
        onFail(name, e);
        throw e;
      }),
    ),
  );
  const failed = results.filter((r) => r.status === 'rejected').map((r) => r.reason.message);
  if (failed.length) throw new Error(failed.join('; '));
}

/** Each line of `stream` to `write`, labelled, so side-by-side output can be told apart in one log. */
export function labelled(stream, label, write) {
  createInterface({ input: stream, crlfDelay: Infinity }).on('line', (line) => write(`[${label}] ${line}`));
}

/** The profile a release builds with: the same as the Mac job's on GitHub. */
export function buildEnv({ worktree, epoch, jobs, target }) {
  return {
    RUSTUP_TOOLCHAIN: RUST_VERSION,
    CARGO_BUILD_JOBS: String(jobs),
    CARGO_TERM_COLOR: 'never',
    CARGO_INCREMENTAL: '0',
    CARGO_PROFILE_RELEASE_STRIP: 'symbols',
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS: '1',
    SOURCE_DATE_EPOCH: String(epoch),
    RUSTFLAGS: `--remap-path-prefix=${worktree}=/build${target === WINDOWS ? ' -C target-feature=+crt-static' : ''}`,
  };
}

function folderBytes(dir) {
  let total = 0;
  let entries;
  try {
    entries = readdirSync(dir, { withFileTypes: true });
  } catch {
    return 0;
  }
  for (const e of entries) {
    const p = join(dir, e.name);
    if (e.isDirectory()) total += folderBytes(p);
    else if (e.isFile()) total += statSync(p).size;
  }
  return total;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  let o;
  try {
    o = parseArgs(process.argv.slice(2));
  } catch (e) {
    console.error(`${e.message}\nusage: local-harness.mjs release|patch | --dry-run | --resume harness-vX.Y.Z [--no-tests] [--jobs N]`);
    process.exit(2);
  }

  const REPO_DIR = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
  const BUILD = join(homedir(), 'orrery-build');
  const WORKTREE = join(BUILD, 'harness');
  const TARGET_DIR = join(BUILD, 'target');
  const DIST = join(BUILD, 'dist', 'harness');
  const STATE = join(BUILD, 'state');
  const SECRETS_FILE = join(homedir(), '.tauri', 'release.env');
  for (const d of [BUILD, DIST, STATE]) mkdirSync(d, { recursive: true });

  const timings = [];
  const began = Date.now();
  const clock = (ms = Date.now()) => new Date(ms).toTimeString().slice(0, 8);
  const lane = new AsyncLocalStorage();
  const say = (text) => console.log(`\n=== ${text}`);
  const baseEnv = { ...process.env, CARGO_TARGET_DIR: TARGET_DIR, RUSTUP_TOOLCHAIN: RUST_VERSION, CARGO_BUILD_JOBS: String(o.jobs) };
  // The tests set their own home; a value from this shell would take it from them.
  delete baseEnv.ORRERY_HOME;
  delete baseEnv.ORRERY_HARNESS_BIN;

  /** Run a command to the end, its output on the console. Rejects with the command named. */
  const run = (cmd, args, { cwd = WORKTREE, env = {}, input } = {}) =>
    new Promise((ok, fail) => {
      const label = lane.getStore();
      const output = label ? 'pipe' : 'inherit';
      const child = spawn(cmd, args, {
        cwd,
        env: { ...baseEnv, ...env },
        stdio: [input ? 'pipe' : 'ignore', output, output],
        shell: cmd === 'pnpm', // a .cmd on Windows
      });
      if (label) {
        labelled(child.stdout, label, console.log);
        labelled(child.stderr, label, console.error);
      }
      if (input) input(child.stdin);
      child.on('error', fail);
      child.on('close', (code) => (code === 0 ? ok() : fail(new Error(`${cmd} ${args.join(' ')} exited with ${code}`))));
    });
  const out = (cmd, args, cwd = WORKTREE) => execFileSync(cmd, args, { cwd, env: baseEnv, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
  const tryOut = (cmd, args, cwd) => {
    try {
      return out(cmd, args, cwd);
    } catch {
      return null;
    }
  };
  const step = async (name, fn) => {
    const start = Date.now();
    say(`${name} (${clock(start)})`);
    await fn();
    const m = (Date.now() - start) / 60000;
    timings.push([name, m, start]);
    console.log(`--- ${name}: ${m.toFixed(1)} min (${clock()})`);
  };
  /** `together`, each task's commands labelled with its name. */
  const side = (tasks) =>
    together(
      Object.entries(tasks).map(([name, fn]) => [name, () => lane.run(name, fn)]),
      (name, e) => console.error(`\nFAILED in ${name}: ${e.message}\nWhat is running beside it finishes; nothing after it starts.`),
    );
  const wsl = (args, opts = {}) =>
    run('wsl.exe', ['-d', 'Ubuntu', '--exec', 'bash', '-c', 'exec bash "$HOME/orrery-build/src/scripts/release/local-linux.sh" "$@"', '_', ...args], { cwd: REPO_DIR, ...opts });
  /** The tree at HEAD into WSL's one fixed source folder. LF, whatever this checkout uses. */
  const syncWslSource = () =>
    new Promise((ok, fail) => {
      const tar = spawn('wsl.exe', ['-d', 'Ubuntu', '--exec', 'bash', '-c', 'rm -rf "$HOME/orrery-build/src" && mkdir -p "$HOME/orrery-build/src" && tar -xf - -C "$HOME/orrery-build/src"'], { stdio: ['pipe', 'inherit', 'inherit'] });
      const archive = spawn('git', ['-c', 'core.autocrlf=false', '-c', 'core.eol=lf', 'archive', '--format=tar', 'HEAD'], { cwd: WORKTREE, stdio: ['ignore', 'pipe', 'inherit'] });
      archive.stdout.pipe(tar.stdin);
      archive.on('error', fail);
      tar.on('error', fail);
      tar.on('close', (code) => (code === 0 ? ok() : fail(new Error(`copying the source into WSL exited with ${code}`))));
    }).then(() =>
      // The helper belongs with this script, not the tag: a --resume must get a fix made since.
      run('wsl.exe', ['-d', 'Ubuntu', '--exec', 'bash', '-c', 'cat > "$HOME/orrery-build/src/scripts/release/local-linux.sh"'], {
        cwd: REPO_DIR,
        input: (stdin) => stdin.end(readFileSync(join(REPO_DIR, 'scripts/release/local-linux.sh'), 'utf8').replaceAll('\r\n', '\n')),
      }),
    );

  /** The repo's own clean checkout at `rev`, kept between releases: its path stays in cargo's cache. */
  const syncWorktree = async (rev) => {
    if (!existsSync(join(WORKTREE, '.git'))) await run('git', ['worktree', 'add', '--detach', WORKTREE, rev], { cwd: REPO_DIR });
    await run('git', ['reset', '--hard', '-q']);
    await run('git', ['checkout', '-q', '--detach', rev]);
    await run('git', ['clean', '-fdq']);
  };

  // ---- the checks that cost nothing ----
  say('check');
  const problems = [];
  const secrets = existsSync(SECRETS_FILE) ? parseEnvFile(readFileSync(SECRETS_FILE, 'utf8')) : {};
  const publishing = !o.dryRun;
  if (publishing) {
    if (!secrets.NODE_AUTH_TOKEN) problems.push(`NODE_AUTH_TOKEN is not in ${SECRETS_FILE}: create an automation token for the getorrery org on npmjs.com and add it`);
    if (!secrets.CARGO_REGISTRY_TOKEN) problems.push(`CARGO_REGISTRY_TOKEN is not in ${SECRETS_FILE}: create one at https://crates.io/settings/tokens and add it`);
    if (!tryOut('gh', ['auth', 'status'], REPO_DIR)) problems.push('gh is not logged in: gh auth login');
  }
  if (!tryOut('rustup', ['--version'], REPO_DIR)) problems.push('rustup is missing: https://rustup.rs');
  if (tryOut('wsl.exe', ['-d', 'Ubuntu', '--exec', 'true'], REPO_DIR) === null) problems.push('WSL Ubuntu is not available: wsl --install -d Ubuntu');
  if (!o.resume) {
    if (publishing && out('git', ['status', '--porcelain'], REPO_DIR) !== '') problems.push('this checkout is not clean: commit first, a release builds what is committed');
    out('git', ['fetch', '-q', 'origin', 'main', '--tags'], REPO_DIR);
    if (publishing && tryOut('git', ['merge-base', '--is-ancestor', 'origin/main', 'HEAD'], REPO_DIR) === null) problems.push('origin/main has commits this checkout lacks: merge them first');
  }
  if (problems.length) {
    console.error(problems.map((p) => `- ${p}`).join('\n'));
    process.exit(1);
  }
  if (folderBytes(TARGET_DIR) > CACHE_CAP_GB * 2 ** 30) {
    console.log(`the build cache is over ${CACHE_CAP_GB} GB: starting it again, so this run is slower`);
    rmSync(TARGET_DIR, { recursive: true, force: true });
  }

  /** The working tree as a commit no branch points at, so a dry run tests what is here, committed or not. */
  const snapshot = () => {
    const env = { ...baseEnv, GIT_INDEX_FILE: join(STATE, 'snapshot-index') };
    const git = (...args) => execFileSync('git', args, { cwd: REPO_DIR, env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
    git('read-tree', 'HEAD');
    git('add', '-A');
    return git('commit-tree', git('write-tree'), '-p', 'HEAD', '-m', 'dry run snapshot');
  };

  let tag = o.resume;
  let pushed = Boolean(o.resume);
  try {
    // ---- local: nothing here is public ----
    const start = o.resume ?? (o.dryRun ? snapshot() : out('git', ['rev-parse', 'HEAD'], REPO_DIR));
    await step('checkout', async () => {
      await syncWorktree(start);
      await syncWslSource();
      await wsl(['setup']);
      await run('rustup', ['target', 'add', '--toolchain', RUST_VERSION, WINDOWS, 'wasm32-unknown-unknown']);
      await run('pnpm', ['install', '--frozen-lockfile']);
    });

    const passed = join(STATE, `tests-passed-${out('git', ['rev-parse', 'HEAD^{tree}'])}`);
    if (o.tests && !o.resume && !existsSync(passed)) {
      await step('tests', async () => {
        const meta = JSON.parse(out('cargo', ['metadata', '--no-deps', '--format-version', '1']));
        const root = meta.workspace_root.replaceAll('\\', '/');
        const names = meta.packages.filter((p) => p.manifest_path.replaceAll('\\', '/').startsWith(`${root}/harness/`)).map((p) => p.name);
        const pkgs = names.flatMap((n) => ['-p', n]);
        // Every client with a test script; sdk-ts first, as it always ran.
        for (const dir of ['harness/clients/sdk-ts', 'harness/clients/cells-ts', 'harness/clients/chat-angular', 'harness/clients/bind-ts', 'harness/clients/anim-ts', 'harness/clients/app-sdk-ts']) {
          if (JSON.parse(readFileSync(join(WORKTREE, dir, 'package.json'), 'utf8')).scripts?.test) await run('pnpm', ['-C', dir, 'test']);
        }
        // One package at a time: cargo fmt lists every file, past Windows' command-line limit.
        for (let i = 0; i < pkgs.length; i += 2) await run('cargo', ['fmt', pkgs[i], pkgs[i + 1], '--', '--check']);
        await run('cargo', ['clippy', ...pkgs, '--', '-D', 'warnings']);
        await run('cargo', ['xtask', 'dev-extensions', '--shipped', '--no-install']);
        await run('cargo', ['xtask', 'dev-extensions', '--no-install', '--only', 'example-workspace-census,example-patch-review,example-release-train']);
        // The scripted agent the CLI's acp tests install, beside the binary under test.
        await run('cargo', ['build', '-p', 'orrery-ext-acp', '--example', 'fixture_agent']);
        // As on CI, the CLI's tests copy the examples with no node_modules in them; parity installs them below.
        const examples = join(WORKTREE, 'harness/extensions/examples');
        for (const d of readdirSync(examples)) rmSync(join(examples, d, 'node_modules'), { recursive: true, force: true });
        // Every harness package but orrery-harness: its parity test needs the example node_modules, installed below.
        // orrery-host-rpc waits too: its SDK test runs the node-hello example, which needs its packages.
        await run('cargo', ['test', '--no-fail-fast', ...names.filter((n) => n !== 'orrery-harness' && n !== 'orrery-host-rpc').flatMap((n) => ['-p', n])]);
        await run('cargo', ['xtask', 'deps-check']);
        await run('cargo', ['xtask', 'platform-check']);
        await run('cargo', ['xtask', 'publish-check']);
        await run('pnpm', ['install', '--frozen-lockfile']);
        await run('cargo', ['test', '--no-fail-fast', '-p', 'orrery-harness', '-p', 'orrery-host-rpc']);
        await run('cargo', ['xtask', 'agui-drift', '--fetch']);
        // A test may rewrite a tracked file with the same content and other line endings (vitest, on a
        // checkout with CRLF): git reports it changed until the index is refreshed, and the stamp refuses
        // a tree that is not clean (harness-v0.5.0's second run). A real change stops here, named.
        if (out('git', ['status', '--porcelain']) !== '') {
          if (tryOut('git', ['diff', '--quiet', 'HEAD']) === null) {
            throw new Error(`the tests changed tracked files:\n${out('git', ['diff', '--stat', 'HEAD'])}\nCommit what they wrote, or fix the test that writes it`);
          }
          await run('git', ['add', '-u']);
        }
      });
      writeFileSync(passed, new Date().toISOString());
    }

    if (o.kind) {
      await step('stamp, commit, tag (local)', async () => {
        await run(process.execPath, ['scripts/release/bump-harness.mjs', o.kind, '--no-push']);
        await syncWslSource();
      });
    }
    const sha = out('git', ['rev-parse', 'HEAD']);
    const tree = out('git', ['rev-parse', 'HEAD^{tree}']);
    const epoch = out('git', ['log', '-1', '--format=%ct']);
    const version = cargoVersion(readFileSync(join(WORKTREE, 'harness/core/crates/orrery-cli/Cargo.toml'), 'utf8'));
    if (o.kind) tag = `harness-v${version}`;
    if (o.resume && tag !== `harness-v${version}`) throw new Error(`${tag} holds orrery-cli ${version}`);

    const dryRuns = () =>
      step('npm and crates dry runs', async () => {
        const lock = readFileSync(join(WORKTREE, 'Cargo.lock'), 'utf8');
        const wanted = /name = "wasm-bindgen"\r?\nversion = "([^"]+)"/.exec(lock)?.[1];
        if (!tryOut('wasm-bindgen', ['--version'])?.includes(wanted)) await run('cargo', ['install', '--locked', 'wasm-bindgen-cli', '--version', wanted]);
        await run(process.execPath, ['scripts/release/publish-crates.mjs', '--dry-run']);
        await run(process.execPath, ['scripts/release/publish-npm.mjs', '--dry-run']);
      });

    const outWindows = join(DIST, 'windows');
    const outLinux = join(DIST, 'linux');
    const outMac = join(DIST, 'mac');
    const done = (dir) => existsSync(join(dir, '.done')) && readFileSync(join(dir, '.done'), 'utf8') === tree;
    const buildWindows = async () => {
      if (done(outWindows)) return console.log('Windows: already built from this commit');
      const env = buildEnv({ worktree: WORKTREE, epoch, jobs: o.jobs, target: WINDOWS });
      await run('cargo', ['xtask', 'dev-extensions', '--shipped', '--no-install', '--profile', 'release', '--target', WINDOWS, '--features', 'orrery-cli/k8s', '--package', 'orrery-relay', '--package', 'orrery-app', '--locked'], { env });
      // A build under test never touches the installed Orrery's home.
      const smoke = { env: { ORRERY_HOME: join(BUILD, 'orrery-home') } };
      await run(join(TARGET_DIR, WINDOWS, 'release', 'orrery.exe'), ['--version'], smoke);
      await run(join(TARGET_DIR, WINDOWS, 'release', 'orrery-relay.exe'), ['--version'], smoke);
      // The ADE ships beside orrery.exe on Windows (decision 0152 §5); --help opens nothing.
      await run(join(TARGET_DIR, WINDOWS, 'release', 'orrery-app.exe'), ['--help'], smoke);
      rmSync(outWindows, { recursive: true, force: true });
      await run('cargo', ['xtask', 'package-extensions', '--version', version, '--target', WINDOWS, '--out', outWindows], { env });
      writeFileSync(join(outWindows, '.done'), tree);
    };
    const buildLinux = async () => {
      if (done(outLinux)) return console.log('Linux: already built from this commit');
      await wsl(['build', version, epoch, String(o.jobs), toWslPath(outLinux)]);
      writeFileSync(join(outLinux, '.done'), tree);
    };
    // The Mac builds from a commit no public ref holds, and uploads into a draft: neither shows.
    let draft = null;
    if (!o.dryRun) {
      await step('open the draft', async () => {
        draft = tryOut('gh', ['release', 'view', tag, '--repo', REPO, '--json', 'isDraft', '--jq', '.isDraft'], REPO_DIR);
        if (draft === 'false') console.log(`${tag} is already published: skipping to what is left`);
        else if (draft === null || !o.resume) {
          // A rerun's draft gets the notes again: a fix since the last run is one more commit.
          const prev = tryOut('git', ['describe', '--tags', '--abbrev=0', '--match', 'harness-v*', `${tag}^`]);
          const commits = out('git', ['log', '-n', '200', '--no-merges', '--format=- %s', prev ? `${prev}..${tag}` : tag, '--', 'harness']);
          const notes = join(STATE, `${tag}-notes.md`);
          writeFileSync(notes, releaseNotes(tag, commits));
          if (draft === null) await run('gh', ['release', 'create', tag, '--repo', REPO, '--draft', '--target', 'main', '--latest=false', '--title', `Orrery harness v${version}`, '--notes-file', notes]);
          else await run('gh', ['release', 'edit', tag, '--repo', REPO, '--notes-file', notes]);
        }
        if (!pushed) await run('git', ['push', '-q', '--force', 'origin', `${sha}:refs/heads/${candidateBranch(tag)}`]);
      });
    }

    const buildMac = async () => {
      const assets = out('gh', ['release', 'view', tag, '--repo', REPO, '--json', 'assets', '--jq', '.assets[].name'], REPO_DIR);
      // Keyed by tree: after a fix, a Mac build from before it must not ship.
      if (assets.includes(`-${MAC}.tar.gz`) && (o.resume || done(outMac))) return console.log('Mac is already in the draft');
      const again = o.resume ? `--resume ${tag}` : 'run the same command again';
      const ref = o.resume ? { tag } : { branch: candidateBranch(tag) };
      const pause = (ms) => new Promise((r) => setTimeout(r, ms));
      const finished = () => {
        mkdirSync(outMac, { recursive: true });
        writeFileSync(join(outMac, '.done'), tree);
      };
      if (!o.macOnGithub && secrets.CODEMAGIC_API_TOKEN && secrets.CODEMAGIC_HARNESS_APP_ID) {
        const api = (path, init) => fetch(`https://api.codemagic.io${path}`, { ...init, headers: { 'x-auth-token': secrets.CODEMAGIC_API_TOKEN, 'Content-Type': 'application/json' } });
        const started = await api('/builds', { method: 'POST', body: JSON.stringify(codemagicBuild(secrets.CODEMAGIC_HARNESS_APP_ID, ref)) });
        if (!started.ok) throw new Error(`Codemagic answered ${started.status} when asked to build ${tag}: check CODEMAGIC_API_TOKEN and CODEMAGIC_HARNESS_APP_ID, then ${again}`);
        const { buildId } = await started.json();
        const url = `https://codemagic.io/app/${secrets.CODEMAGIC_HARNESS_APP_ID}/build/${buildId}`;
        console.log(`Mac is building: ${url}`);
        for (let i = 0; i < 120; i++) {
          await pause(30000);
          // A failed poll is not a failed build: ask again.
          const r = await api(`/builds/${buildId}`).catch(() => null);
          const status = r?.ok ? (await r.json()).build?.status : null;
          if (status === 'finished') return finished();
          if (['failed', 'canceled', 'timeout', 'skipped'].includes(status)) throw new Error(`the Mac build ${status}: ${url}. Fix it, then ${again}`);
        }
        throw new Error(`the Mac build has not finished after an hour: ${url}. When it has, ${again}`);
      }
      const gitRef = ref.tag ?? ref.branch;
      await run('gh', ['workflow', 'run', 'harness-release-mac.yml', '--repo', 'kouji-dev/orrery', '--ref', gitRef, '-f', `tag=${tag}`], { cwd: REPO_DIR });
      let id = '';
      for (let i = 0; i < 30 && !id; i++) {
        id = out('gh', ['run', 'list', '--repo', 'kouji-dev/orrery', '--workflow', 'harness-release-mac.yml', '--branch', gitRef, '--limit', '1', '--json', 'databaseId', '--jq', '.[0].databaseId // ""'], REPO_DIR);
        if (!id) await new Promise((r) => setTimeout(r, 5000));
      }
      if (!id) throw new Error(`no Mac run started for ${tag}: gh workflow run harness-release-mac.yml --ref ${gitRef} -f tag=${tag}, then ${again}`);
      await run('gh', ['run', 'watch', id, '--repo', 'kouji-dev/orrery', '--exit-status', '--interval', '30'], { cwd: REPO_DIR }).catch(() => {
        throw new Error(`the Mac build failed: gh run view ${id} --repo kouji-dev/orrery --log-failed. Fix it or rerun it, then ${again}`);
      });
      finished();
    };

    // Dry runs and Windows share a build folder, so they go one after the other.
    await side({
      windows: async () => {
        if (!o.resume) await dryRuns();
        await step('build Windows', buildWindows);
      },
      linux: () => step('build Linux, both targets', buildLinux),
      ...(o.dryRun ? {} : { mac: () => step('the Mac build', buildMac) }),
    });

    if (o.dryRun) {
      summary('Dry run passed: nothing was stamped, pushed or published.');
      process.exit(0);
    }

    // ---- public from here: every step can be run again ----
    await step('upload, push', async () => {
      const files = [outWindows, outLinux].flatMap((d) => readdirSync(d).filter((f) => f.endsWith('.zip') || f.endsWith('.tar.gz')).map((f) => join(d, f)));
      if (draft !== 'false') await run('gh', ['release', 'upload', tag, ...files, '--repo', REPO, '--clobber']);
      if (!pushed) {
        await run('git', ['push', '--atomic', 'origin', `${sha}:refs/heads/main`, `refs/tags/${tag}`]);
        pushed = true;
        tryOut('git', ['push', '-q', 'origin', '--delete', candidateBranch(tag)], REPO_DIR);
      }
    });

    // As setup-node does it: a config file naming the variable, never the token.
    const npm = async (...args) => {
      const rc = join(mkdtempSync(join(tmpdir(), 'orrery-npm-')), 'npmrc');
      writeFileSync(rc, '//registry.npmjs.org/:_authToken=${NODE_AUTH_TOKEN}\n');
      try {
        await run(process.execPath, ['scripts/release/publish-npm.mjs', ...args], { env: { NODE_AUTH_TOKEN: secrets.NODE_AUTH_TOKEN, NPM_CONFIG_USERCONFIG: rc } });
      } finally {
        rmSync(dirname(rc), { recursive: true, force: true });
      }
    };
    await side({
      crates: () => step('crates.io', () => run(process.execPath, ['scripts/release/publish-crates.mjs'], { env: { CARGO_REGISTRY_TOKEN: secrets.CARGO_REGISTRY_TOKEN } })),
      npm: () => step('npm', () => npm()),
    });

    const all = join(DIST, 'all');
    const publishRelease = async () => {
      rmSync(all, { recursive: true, force: true });
      mkdirSync(all, { recursive: true });
      for (const d of [outWindows, outLinux]) for (const f of readdirSync(d)) if (f.endsWith('.zip') || f.endsWith('.tar.gz')) copyFileSync(join(d, f), join(all, f));
      await run('gh', ['release', 'download', tag, '--repo', REPO, '--dir', all, '--pattern', `*${MAC}*`, '--clobber'], { cwd: REPO_DIR });
      const pubDate = new Date(Number(epoch) * 1000).toISOString().replace(/\.\d+Z$/, 'Z');
      await run(process.execPath, ['harness/install/make-manifest.mjs', '--version', version, '--dir', all, '--base-url', `https://github.com/${REPO}/releases/download/${tag}`, '--pub-date', pubDate]);
      await wsl(['install-test', toWslPath(all), tag]);
      await run('gh', ['release', 'upload', tag, join(all, 'SHA256SUMS'), join(all, 'harness-latest.json'), '--repo', REPO, '--clobber'], { cwd: REPO_DIR });
      await run('gh', ['release', 'edit', tag, '--repo', REPO, '--draft=false', '--latest=false'], { cwd: REPO_DIR });
    };

    const publishLists = async () => {
      const clone = mkdtempSync(join(tmpdir(), 'orrery-releases-'));
      const inClone = (...args) => run('git', ['-c', 'user.name=orrery-release', '-c', 'user.email=orrery-release@users.noreply.github.com', ...args], { cwd: clone });
      const changed = () => tryOut('git', ['diff', '--cached', '--quiet'], clone) === null;
      await run('git', ['clone', '-q', '--depth', '1', `https://github.com/${REPO}.git`, clone], { cwd: REPO_DIR });
      copyFileSync(join(all, 'harness-latest.json'), join(clone, 'harness-latest.json'));
      await inClone('add', 'harness-latest.json');
      if (changed()) {
        await inClone('commit', '-q', '-m', `chore(harness): ${tag}`);
        await inClone('push', '-q');
      }
      const date = new Date(Number(epoch) * 1000).toISOString().slice(0, 10);
      await run(process.execPath, [join(REPO_DIR, 'scripts/release/merge-list.mjs'), '--list', 'extensions.json', '--entries', join(outLinux, 'list-entries.json'), '--date', date], { cwd: clone });
      await inClone('add', 'extensions.json');
      if (changed()) {
        await inClone('commit', '-q', '-m', `chore(list): built-ins at ${tag}`);
        await inClone('push', '-q');
      }
      rmSync(clone, { recursive: true, force: true });
    };

    const openAdeBump = async () => {
      const branch = `chore/getorrery-${version}`;
      if (tryOut('git', ['ls-remote', '--exit-code', '--heads', 'https://github.com/kouji-dev/orrery-ade.git', branch], REPO_DIR)) return console.log(`${branch} already exists`);
      const clone = mkdtempSync(join(tmpdir(), 'orrery-ade-'));
      await run('git', ['clone', '-q', '--depth', '1', 'https://github.com/kouji-dev/orrery-ade.git', clone], { cwd: REPO_DIR });
      const pkg = join(clone, 'package.json');
      writeFileSync(pkg, readFileSync(pkg, 'utf8').replace(/("@getorrery\/[a-z-]+": )"[^"]*"/g, `$1"^${version}"`));
      await run('pnpm', ['install', '--lockfile-only'], { cwd: clone });
      const git = (...args) => run('git', ['-c', 'user.name=orrery-release', '-c', 'user.email=orrery-release@users.noreply.github.com', ...args], { cwd: clone });
      await git('checkout', '-q', '-b', branch);
      await git('commit', '-qam', `chore: @getorrery/* ${version}`);
      await git('push', '-q', '-u', 'origin', branch);
      await run('gh', ['pr', 'create', '--repo', 'kouji-dev/orrery-ade', '--head', branch, '--title', `chore: @getorrery/* ${version}`, '--body', `Opened by the local harness release ${tag}: every @getorrery/* range moves to ^${version}, with the lockfile.`], { cwd: clone });
      rmSync(clone, { recursive: true, force: true });
    };

    // The binaries need nothing from npm, whose wait can be long; only the ADE's lockfile does.
    await side({
      release: async () => {
        await step('checksums, install test, publish the release', publishRelease);
        await step('harness-latest.json and the extensions list', publishLists);
      },
      'npm visible': async () => {
        await step('npm visible', () => npm('--verify', '--wait', '1800'));
        await step('open the ADE bump', openAdeBump);
      },
    });

    // The checkout this ran from follows, so the next release starts from the release commit.
    const followed = tryOut('git', ['merge', '--ff-only', sha], REPO_DIR);
    if (followed === null) console.log(`this checkout has moved on: merge ${sha} when ready`);
    else if (out('git', ['rev-parse', '--abbrev-ref', 'HEAD'], REPO_DIR) !== 'main') tryOut('git', ['push', '-q', 'origin', 'HEAD'], REPO_DIR);
    summary(`${tag} is released.`);
  } catch (e) {
    console.error(`\nFAILED: ${e.message}`);
    if (pushed) {
      console.error(`The tag is public. Run again to finish it: pnpm release:harness:local --resume ${tag}`);
    } else {
      if (tag && tryOut('git', ['rev-parse', '-q', '--verify', `refs/tags/${tag}`], REPO_DIR)) tryOut('git', ['tag', '-d', tag], REPO_DIR);
      if (tag && !o.dryRun) tryOut('git', ['push', '-q', 'origin', '--delete', candidateBranch(tag)], REPO_DIR);
      console.error('Nothing is public. Fix it and run the same command again: finished builds are reused, and its draft stays until then.');
    }
    summary('Stopped.');
    process.exit(1);
  }

  function summary(line) {
    console.log(`\n=== ${line}`);
    for (const [name, m, start] of timings) console.log(`${clock(start)}  ${m.toFixed(1).padStart(7)} min  ${name}`);
    console.log(`${clock()}  ${((Date.now() - began) / 60000).toFixed(1).padStart(7)} min  total, start to end`);
  }
}
