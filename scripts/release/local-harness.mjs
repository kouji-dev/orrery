import { execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync, copyFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { cargoVersion } from './bump-harness.mjs';

// A harness release from this PC, by the flow GitHub ran (plan 19): stamp, commit, tag,
// push, build, publish. Only the Mac build runs elsewhere: on Codemagic (codemagic.yaml) when
// release.env names it, else on GitHub.
//
//   pnpm release:harness:local release|patch   a release
//   pnpm release:harness:local --dry-run       tests and builds this working tree: nothing is stamped or public
//   pnpm release:harness:local --resume harness-vX.Y.Z   finish one that failed after its push
//
//   --no-tests   skip the test gate
//   --parallel   build Windows and Linux at once (twice the load, about half the time)
//   --jobs N     cargo jobs per build (default 6)
//
// Order is what makes a failure cheap: the cheapest checks first, the tag pushed only once
// every local build has passed, irreversible publishing last. A rerun skips what is done.

const REPO = 'kouji-dev/orrery-releases';
const RUST_VERSION = '1.95.0';
const WINDOWS = 'x86_64-pc-windows-msvc';
const MAC = 'aarch64-apple-darwin';
const CACHE_CAP_GB = 60;

/** Command line → options. Throws on anything it does not know, with the usage. */
export function parseArgs(argv) {
  const o = { kind: null, dryRun: false, resume: null, tests: true, parallel: false, jobs: 6 };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === 'release' || a === 'patch') o.kind = a;
    else if (a === '--dry-run') o.dryRun = true;
    else if (a === '--no-tests') o.tests = false;
    else if (a === '--parallel') o.parallel = true;
    else if (a === '--resume') o.resume = argv[++i];
    else if (a === '--jobs') o.jobs = Number(argv[++i]);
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
  return `Orrery harness ${tag.replace(/^harness-/, '')}: the ${bt}orrery${bt} CLI and ${bt}orrery-relay${bt}.

Install: ${bt}curl -fsSL https://getorrery.dev/install.sh | sh${bt}
(Windows: ${bt}irm https://getorrery.dev/install.ps1 | iex${bt}).

${commits}
`;
}

/** What starts the Mac build of `tag` on Codemagic. */
export function codemagicBuild(appId, tag) {
  return { appId, workflowId: 'harness-mac', tag };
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
    console.error(`${e.message}\nusage: local-harness.mjs release|patch | --dry-run | --resume harness-vX.Y.Z [--no-tests] [--parallel] [--jobs N]`);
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
  const say = (text) => console.log(`\n=== ${text}`);
  const baseEnv = { ...process.env, CARGO_TARGET_DIR: TARGET_DIR, RUSTUP_TOOLCHAIN: RUST_VERSION, CARGO_BUILD_JOBS: String(o.jobs) };
  // The tests set their own home; a value from this shell would take it from them.
  delete baseEnv.ORRERY_HOME;
  delete baseEnv.ORRERY_HARNESS_BIN;

  /** Run a command to the end, its output on the console. Rejects with the command named. */
  const run = (cmd, args, { cwd = WORKTREE, env = {}, input } = {}) =>
    new Promise((ok, fail) => {
      const child = spawn(cmd, args, {
        cwd,
        env: { ...baseEnv, ...env },
        stdio: [input ? 'pipe' : 'ignore', 'inherit', 'inherit'],
        shell: cmd === 'pnpm', // a .cmd on Windows
      });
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
    say(name);
    const start = Date.now();
    await fn();
    const m = (Date.now() - start) / 60000;
    timings.push([name, m]);
    console.log(`--- ${name}: ${m.toFixed(1)} min`);
  };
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
        const pkgs = meta.packages.filter((p) => p.manifest_path.replaceAll('\\', '/').startsWith(`${root}/harness/`)).flatMap((p) => ['-p', p.name]);
        await run('pnpm', ['-C', 'harness/clients/sdk-ts', 'test']);
        // One package at a time: cargo fmt lists every file, past Windows' command-line limit.
        for (let i = 0; i < pkgs.length; i += 2) await run('cargo', ['fmt', pkgs[i], pkgs[i + 1], '--', '--check']);
        await run('cargo', ['clippy', ...pkgs, '--', '-D', 'warnings']);
        await run('cargo', ['test', '-p', 'orrery-proto']);
        await run('cargo', ['xtask', 'dev-extensions', '--shipped', '--no-install']);
        await run('cargo', ['xtask', 'dev-extensions', '--no-install', '--only', 'example-workspace-census,example-patch-review,example-release-train']);
        // As on CI, the CLI's tests copy the examples with no node_modules in them; parity installs them below.
        const examples = join(WORKTREE, 'harness/extensions/examples');
        for (const d of readdirSync(examples)) rmSync(join(examples, d, 'node_modules'), { recursive: true, force: true });
        await run('cargo', ['test', '--no-fail-fast', '-p', 'orrery-cli', '-p', 'xtask', '-p', 'orrery-agui', '-p', 'orrery-transport', '-p', 'orrery-client', '-p', 'orrery-client-json']);
        await run('cargo', ['xtask', 'deps-check']);
        await run('cargo', ['xtask', 'platform-check']);
        await run('cargo', ['xtask', 'publish-check']);
        await run('pnpm', ['install', '--frozen-lockfile']);
        await run('cargo', ['test', '-p', 'orrery-harness', '--test', 'parity']);
        await run('cargo', ['xtask', 'agui-drift', '--fetch']);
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

    if (!o.resume) {
      await step('npm and crates dry runs', async () => {
        const lock = readFileSync(join(WORKTREE, 'Cargo.lock'), 'utf8');
        const wanted = /name = "wasm-bindgen"\r?\nversion = "([^"]+)"/.exec(lock)?.[1];
        if (!tryOut('wasm-bindgen', ['--version'])?.includes(wanted)) await run('cargo', ['install', '--locked', 'wasm-bindgen-cli', '--version', wanted]);
        await run(process.execPath, ['scripts/release/publish-crates.mjs', '--dry-run']);
        await run(process.execPath, ['scripts/release/publish-npm.mjs', '--dry-run']);
      });
    }

    const outWindows = join(DIST, 'windows');
    const outLinux = join(DIST, 'linux');
    const done = (dir) => existsSync(join(dir, '.done')) && readFileSync(join(dir, '.done'), 'utf8') === tree;
    const buildWindows = async () => {
      if (done(outWindows)) return console.log('Windows: already built from this commit');
      const env = buildEnv({ worktree: WORKTREE, epoch, jobs: o.jobs, target: WINDOWS });
      await run('cargo', ['xtask', 'dev-extensions', '--shipped', '--no-install', '--profile', 'release', '--target', WINDOWS, '--features', 'orrery-cli/k8s', '--package', 'orrery-relay', '--locked'], { env });
      // A build under test never touches the installed Orrery's home.
      const smoke = { env: { ORRERY_HOME: join(BUILD, 'orrery-home') } };
      await run(join(TARGET_DIR, WINDOWS, 'release', 'orrery.exe'), ['--version'], smoke);
      await run(join(TARGET_DIR, WINDOWS, 'release', 'orrery-relay.exe'), ['--version'], smoke);
      rmSync(outWindows, { recursive: true, force: true });
      await run('cargo', ['xtask', 'package-extensions', '--version', version, '--target', WINDOWS, '--out', outWindows], { env });
      writeFileSync(join(outWindows, '.done'), tree);
    };
    const buildLinux = async () => {
      if (done(outLinux)) return console.log('Linux: already built from this commit');
      await wsl(['build', version, epoch, String(o.jobs), toWslPath(outLinux)]);
      writeFileSync(join(outLinux, '.done'), tree);
    };
    if (o.parallel) {
      await step('build Windows and Linux, at once', () => Promise.all([buildWindows(), buildLinux()]));
    } else {
      await step('build Windows', buildWindows);
      await step('build Linux, both targets', buildLinux);
    }

    if (o.dryRun) {
      summary('Dry run passed: nothing was stamped, pushed or published.');
      process.exit(0);
    }

    // ---- public from here: every step can be run again ----
    await step('open the draft, push, upload', async () => {
      const state = tryOut('gh', ['release', 'view', tag, '--repo', REPO, '--json', 'isDraft', '--jq', '.isDraft'], REPO_DIR);
      if (state === null) {
        const prev = tryOut('git', ['describe', '--tags', '--abbrev=0', '--match', 'harness-v*', `${tag}^`]);
        const commits = out('git', ['log', '-n', '200', '--no-merges', '--format=- %s', prev ? `${prev}..${tag}` : tag, '--', 'harness']);
        const notes = join(STATE, `${tag}-notes.md`);
        writeFileSync(notes, releaseNotes(tag, commits));
        await run('gh', ['release', 'create', tag, '--repo', REPO, '--draft', '--target', 'main', '--latest=false', '--title', `Orrery harness v${version}`, '--notes-file', notes]);
      } else if (state !== 'true') {
        console.log(`${tag} is already published: skipping to what is left`);
      }
      if (!pushed) {
        await run('git', ['push', '--atomic', 'origin', `${sha}:refs/heads/main`, `refs/tags/${tag}`]);
        pushed = true;
      }
      const files = [outWindows, outLinux].flatMap((d) => readdirSync(d).filter((f) => f.endsWith('.zip') || f.endsWith('.tar.gz')).map((f) => join(d, f)));
      if (state !== 'false') await run('gh', ['release', 'upload', tag, ...files, '--repo', REPO, '--clobber']);
    });

    await step('the Mac build', async () => {
      const assets = out('gh', ['release', 'view', tag, '--repo', REPO, '--json', 'assets', '--jq', '.assets[].name'], REPO_DIR);
      if (assets.includes(`-${MAC}.tar.gz`)) return console.log('Mac is already in the draft');
      const pause = (ms) => new Promise((r) => setTimeout(r, ms));
      if (secrets.CODEMAGIC_API_TOKEN && secrets.CODEMAGIC_HARNESS_APP_ID) {
        const api = (path, init) => fetch(`https://api.codemagic.io${path}`, { ...init, headers: { 'x-auth-token': secrets.CODEMAGIC_API_TOKEN, 'Content-Type': 'application/json' } });
        const started = await api('/builds', { method: 'POST', body: JSON.stringify(codemagicBuild(secrets.CODEMAGIC_HARNESS_APP_ID, tag)) });
        if (!started.ok) throw new Error(`Codemagic answered ${started.status} when asked to build ${tag}: check CODEMAGIC_API_TOKEN and CODEMAGIC_HARNESS_APP_ID, then --resume ${tag}`);
        const { buildId } = await started.json();
        const url = `https://codemagic.io/app/${secrets.CODEMAGIC_HARNESS_APP_ID}/build/${buildId}`;
        console.log(`Mac is building: ${url}`);
        for (let i = 0; i < 120; i++) {
          await pause(30000);
          // A failed poll is not a failed build: ask again.
          const r = await api(`/builds/${buildId}`).catch(() => null);
          const status = r?.ok ? (await r.json()).build?.status : null;
          if (status === 'finished') return;
          if (['failed', 'canceled', 'timeout', 'skipped'].includes(status)) throw new Error(`the Mac build ${status}: ${url}. Fix it, then --resume ${tag}`);
        }
        throw new Error(`the Mac build has not finished after an hour: ${url}. When it has, --resume ${tag}`);
      }
      await run('gh', ['workflow', 'run', 'harness-release-mac.yml', '--repo', 'kouji-dev/orrery', '--ref', tag, '-f', `tag=${tag}`], { cwd: REPO_DIR });
      let id = '';
      for (let i = 0; i < 30 && !id; i++) {
        id = out('gh', ['run', 'list', '--repo', 'kouji-dev/orrery', '--workflow', 'harness-release-mac.yml', '--branch', tag, '--limit', '1', '--json', 'databaseId', '--jq', '.[0].databaseId // ""'], REPO_DIR);
        if (!id) await new Promise((r) => setTimeout(r, 5000));
      }
      if (!id) throw new Error(`no Mac run started for ${tag}: gh workflow run harness-release-mac.yml -f tag=${tag}, then --resume ${tag}`);
      await run('gh', ['run', 'watch', id, '--repo', 'kouji-dev/orrery', '--exit-status', '--interval', '30'], { cwd: REPO_DIR }).catch(() => {
        throw new Error(`the Mac build failed: gh run view ${id} --repo kouji-dev/orrery --log-failed. Fix it or rerun it, then --resume ${tag}`);
      });
    });

    await step('crates.io', () => run(process.execPath, ['scripts/release/publish-crates.mjs'], { env: { CARGO_REGISTRY_TOKEN: secrets.CARGO_REGISTRY_TOKEN } }));

    await step('npm', async () => {
      // As setup-node does it: a config file naming the variable, never the token.
      const rc = join(mkdtempSync(join(tmpdir(), 'orrery-npm-')), 'npmrc');
      writeFileSync(rc, '//registry.npmjs.org/:_authToken=${NODE_AUTH_TOKEN}\n');
      const env = { NODE_AUTH_TOKEN: secrets.NODE_AUTH_TOKEN, NPM_CONFIG_USERCONFIG: rc };
      await run(process.execPath, ['scripts/release/publish-npm.mjs'], { env });
      await run(process.execPath, ['scripts/release/publish-npm.mjs', '--verify', '--wait', '1800'], { env });
      rmSync(dirname(rc), { recursive: true, force: true });
    });

    const all = join(DIST, 'all');
    await step('checksums, install test, publish the release', async () => {
      rmSync(all, { recursive: true, force: true });
      mkdirSync(all, { recursive: true });
      for (const d of [outWindows, outLinux]) for (const f of readdirSync(d)) if (f.endsWith('.zip') || f.endsWith('.tar.gz')) copyFileSync(join(d, f), join(all, f));
      await run('gh', ['release', 'download', tag, '--repo', REPO, '--dir', all, '--pattern', `*${MAC}*`, '--clobber'], { cwd: REPO_DIR });
      const pubDate = new Date(Number(epoch) * 1000).toISOString().replace(/\.\d+Z$/, 'Z');
      await run(process.execPath, ['harness/install/make-manifest.mjs', '--version', version, '--dir', all, '--base-url', `https://github.com/${REPO}/releases/download/${tag}`, '--pub-date', pubDate]);
      await wsl(['install-test', toWslPath(all), tag]);
      await run('gh', ['release', 'upload', tag, join(all, 'SHA256SUMS'), join(all, 'harness-latest.json'), '--repo', REPO, '--clobber'], { cwd: REPO_DIR });
      await run('gh', ['release', 'edit', tag, '--repo', REPO, '--draft=false', '--latest=false'], { cwd: REPO_DIR });
    });

    await step('harness-latest.json and the extensions list', async () => {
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
    });

    await step('open the ADE bump', async () => {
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
      console.error('Nothing is public. Fix it and run the same command again: finished builds are reused.');
    }
    summary('Stopped.');
    process.exit(1);
  }

  function summary(line) {
    const total = timings.reduce((n, [, m]) => n + m, 0);
    console.log(`\n=== ${line}`);
    for (const [name, m] of timings) console.log(`${m.toFixed(1).padStart(7)} min  ${name}`);
    console.log(`${total.toFixed(1).padStart(7)} min  total`);
  }
}
