// Packages the desktop app (`orrery-desktop`, decision 0163 §6) with the harness (`orrery`) beside it, as the old
// ADE was distributed: Windows `Orrery_<v>_x64-setup.exe` (NSIS, per-user), macOS `Orrery.app` in
// `Orrery_<v>_aarch64.dmg` and `Orrery_<v>_aarch64.app.tar.gz` (what the updater swaps in; the version in the name is
// signed, so the updater binds the archive to it). `--sign` writes each update
// payload's `.sig` with Tauri's signer (minisign), from TAURI_SIGNING_PRIVATE_KEY[_PASSWORD], the old ADE's key.
//
//   node scripts/release/desktop-package.mjs [--profile release|debug] [--out dist-desktop] [--sign] [--no-build]
//                                            [--target x86_64-pc-windows-msvc]
//
// `--target x86_64-pc-windows-msvc` builds and packages Windows from Linux (the release does: 15 minutes there,
// over an hour on a Windows runner). It needs cargo-xwin's environment (`eval "$(cargo xwin env --target ...)"`),
// clang, lld, llvm and nsis.
//
// Limits: Windows x64 and Apple silicon only; a cross-built Windows app was run on Windows by the release's smoke
// job only, never by hand; macOS is ad-hoc signed (Gatekeeper asks the person to open it by
// hand) and was never run from here; `--profile debug` makes an installer that shows a console, and with `--no-build`
// its app opens only when that debug build was made with ORRERY_EMBED_SCREENS=1.
import { execFileSync, spawnSync } from 'node:child_process';
import { chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { cargoVersion } from './bump-harness.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const desktop = join(root, 'harness', 'clients', 'desktop');
const packaging = join(desktop, 'packaging');

/** The one target built from another system (Linux, with cargo-xwin). */
export const WINDOWS = 'x86_64-pc-windows-msvc';

export function parseArgs(argv) {
  const opts = { profile: 'release', out: 'dist-desktop', sign: false, build: true, target: null };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--sign') opts.sign = true;
    else if (a === '--no-build') opts.build = false;
    else if (a === '--profile' || a === '--out' || a === '--target') opts[a.slice(2)] = argv[++i];
    else throw new Error(`unknown option ${a}: use --profile release|debug, --out <dir>, --sign, --no-build, --target ${WINDOWS}`);
  }
  if (opts.target && opts.target !== WINDOWS) throw new Error(`--target ${opts.target}: only ${WINDOWS} is built from another system`);
  if (!['release', 'debug'].includes(opts.profile)) throw new Error(`--profile ${opts.profile}: use release or debug`);
  return opts;
}

/** What one platform's package is made of. */
export function artifacts(version, platform) {
  if (platform === 'win32') return { setup: `Orrery_${version}_x64-setup.exe`, payloads: [`Orrery_${version}_x64-setup.exe`] };
  if (platform === 'darwin') {
    const archive = `Orrery_${version}_aarch64.app.tar.gz`;
    return { dmg: `Orrery_${version}_aarch64.dmg`, archive, payloads: [archive] };
  }
  throw new Error(`the desktop app packages on Windows and macOS, not ${platform}`);
}

/** Where cargo put the binaries: the shared target when set, Apple silicon's triple on a Mac. */
/** Whether this Mac builds for another arch (`--target aarch64-apple-darwin`); on Apple silicon it builds natively. */
const cross = (platform, arch) => platform === 'darwin' && arch !== 'arm64';

export function binDir(env, platform, profile, arch = process.arch, triple = null) {
  const target = env.CARGO_TARGET_DIR || join(root, 'target');
  if (triple) return join(target, triple, profile);
  return cross(platform, arch) ? join(target, 'aarch64-apple-darwin', profile) : join(target, profile);
}

// A native build on Apple silicon: with `--target`, the first Codemagic build lost the proc-macro `rquickjs_macro`.
/** Orrery's own extensions (launchers, Performance, providers) staged into `<target>/<profile>/extensions`,
 *  as the harness archive carries them: the app reads them beside `orrery` (`shipped()`), so its agents can start
 *  before anything is installed. */
export function stageArgs(profile, withApp = false, triple = null) {
  return [
    'xtask', 'dev-extensions', '--shipped', '--profile', profile, '--no-install',
    ...(withApp ? ['--package', 'orrery-desktop'] : []),
    ...(triple ? ['--target', triple] : []),
  ];
}

/** The staged extensions, or a refusal that names the build to run. */
function staged(bins) {
  const dir = join(bins, 'extensions');
  if (!existsSync(dir)) throw new Error(`no extensions in ${dir}: run \`cargo ${stageArgs('release').join(' ')}\` (or package without --no-build)`);
  return dir;
}

export function cargoArgs(platform, profile, arch = process.arch) {
  return [
    'build',
    ...(profile === 'release' ? ['--release'] : []),
    ...(cross(platform, arch) ? ['--target', 'aarch64-apple-darwin'] : []),
    '-p', 'orrery-desktop', '-p', 'orrery-cli', '-j', '6',
  ];
}

/** Where makensis may be: $MAKENSIS, PATH, Tauri's copy, NSIS's own installer. */
export function makensisCandidates(env) {
  return [
    env.MAKENSIS,
    'makensis',
    env.LOCALAPPDATA && join(env.LOCALAPPDATA, 'tauri', 'NSIS', 'Bin', 'makensis.exe'),
    'C:\\Program Files (x86)\\NSIS\\makensis.exe',
  ].filter(Boolean);
}

/** makensis takes `/OPTION` on Windows and `-OPTION` elsewhere, where a leading `/` is a path. */
const nsisFlag = (host) => (host === 'win32' ? '/' : '-');

export function makensisArgs(version, stage, outfile, host = process.platform) {
  const f = nsisFlag(host);
  return [`${f}V2`, `${f}DVERSION=${version}`, `${f}DSTAGE=${stage}`, `${f}DOUTFILE=${outfile}`, join(packaging, 'windows', 'installer.nsi')];
}

export function infoPlist(template, version) {
  if (!/^\d+\.\d+\.\d+([-+][0-9A-Za-z.-]+)?$/.test(version)) throw new Error(`version ${version} is not x.y.z`);
  return template.replaceAll('@VERSION@', version);
}

function run(cmd, args, opts = {}) {
  const r = spawnSync(cmd, args, { stdio: 'inherit', cwd: root, ...opts });
  if (r.error || r.status !== 0) throw new Error(`${cmd} ${args.join(' ')} failed (${r.error?.message ?? `exit ${r.status}`})`);
}

function makensis() {
  for (const c of makensisCandidates(process.env)) {
    if (spawnSync(c, [`${nsisFlag(process.platform)}VERSION`], { stdio: 'ignore' }).status === 0) return c;
  }
  throw new Error('makensis not found: install NSIS (https://nsis.sourceforge.io) or set MAKENSIS to makensis.exe');
}

/** `<file>.sig` beside the file, with the release's minisign key, as `tauri build` signs updater payloads. */
export function sign(file) {
  if (!process.env.TAURI_SIGNING_PRIVATE_KEY) {
    throw new Error('--sign needs TAURI_SIGNING_PRIVATE_KEY (and _PASSWORD): the old ADE\'s updater key, kept by the maintainers');
  }
  run('pnpm', ['dlx', '@tauri-apps/cli@2', 'signer', 'sign', file], { shell: process.platform === 'win32' });
  if (!existsSync(`${file}.sig`)) throw new Error(`the signer wrote no ${file}.sig`);
}

function windows(version, bins, out) {
  const { setup } = artifacts(version, 'win32');
  const stage = join(out, 'stage');
  rmSync(stage, { recursive: true, force: true });
  mkdirSync(stage, { recursive: true });
  for (const exe of ['orrery-desktop.exe', 'orrery.exe']) copyFileSync(join(bins, exe), join(stage, exe));
  cpSync(staged(bins), join(stage, 'extensions'), { recursive: true });
  run(makensis(), makensisArgs(version, stage, join(out, setup)));
  rmSync(stage, { recursive: true, force: true });
  return [join(out, setup)];
}

function mac(version, bins, out) {
  const { dmg, archive } = artifacts(version, 'darwin');
  const bundle = join(out, 'app');
  const app = join(bundle, 'Orrery.app');
  rmSync(bundle, { recursive: true, force: true });
  mkdirSync(join(app, 'Contents', 'MacOS'), { recursive: true });
  mkdirSync(join(app, 'Contents', 'Resources'), { recursive: true });
  writeFileSync(join(app, 'Contents', 'Info.plist'), infoPlist(readFileSync(join(packaging, 'macos', 'Info.plist'), 'utf8'), version));
  copyFileSync(join(packaging, 'macos', 'Orrery.icns'), join(app, 'Contents', 'Resources', 'Orrery.icns'));
  // The licences of the fonts built into the app (SIL OFL 1.1 asks that they travel with it).
  copyFileSync(join(packaging, 'THIRD-PARTY-FONTS.md'), join(app, 'Contents', 'Resources', 'THIRD-PARTY-FONTS.md'));
  // The harness beside the app's exe: the app finds `orrery` there.
  for (const exe of ['orrery-desktop', 'orrery']) {
    copyFileSync(join(bins, exe), join(app, 'Contents', 'MacOS', exe));
    chmodSync(join(app, 'Contents', 'MacOS', exe), 0o755);
    const archs = execFileSync('lipo', ['-archs', join(app, 'Contents', 'MacOS', exe)], { encoding: 'utf8' }).trim();
    if (archs !== 'arm64') throw new Error(`${exe} is '${archs}', not arm64 only`);
  }
  cpSync(staged(bins), join(app, 'Contents', 'MacOS', 'extensions'), { recursive: true, verbatimSymlinks: true });
  // Ad-hoc, as the old ADE: no Developer ID yet.
  run('codesign', ['--force', '--deep', '--sign', '-', app]);
  run('tar', ['-czf', join(out, archive), '-C', bundle, 'Orrery.app']);
  const image = join(out, 'dmg');
  rmSync(image, { recursive: true, force: true });
  mkdirSync(image);
  cpSync(app, join(image, 'Orrery.app'), { recursive: true, verbatimSymlinks: true });
  symlinkSync('/Applications', join(image, 'Applications'));
  run('hdiutil', ['create', '-volname', 'Orrery', '-srcfolder', image, '-ov', '-format', 'UDZO', join(out, dmg)]);
  rmSync(image, { recursive: true, force: true });
  return [join(out, archive)];
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const opts = parseArgs(process.argv.slice(2));
    const version = cargoVersion(readFileSync(join(desktop, 'Cargo.toml'), 'utf8'));
    const out = resolve(root, opts.out);
    mkdirSync(out, { recursive: true });
    if (opts.build) {
      // A debug build reads its screens from a checkout, which an installed copy has not.
      if (opts.profile === 'debug') process.env.ORRERY_EMBED_SCREENS = '1';
      // One cargo run for the app, `orrery` and the extensions: two runs resolve different features and compiled
      // 254 crates twice (44 of 122 minutes on the Windows runner). A cross build keeps its own run for `--target`.
      if (cross(process.platform, process.arch)) {
        run('cargo', cargoArgs(process.platform, opts.profile));
        run('cargo', stageArgs(opts.profile));
      } else run('cargo', stageArgs(opts.profile, true, opts.target));
    }
    const platform = opts.target ? 'win32' : process.platform;
    if (platform !== 'win32' && platform !== 'darwin') throw new Error(`the desktop app packages on Windows and macOS: on ${platform}, pass --target ${WINDOWS}`);
    const bins = binDir(process.env, process.platform, opts.profile, process.arch, opts.target);
    const payloads = platform === 'darwin' ? mac(version, bins, out) : windows(version, bins, out);
    if (opts.sign) payloads.forEach(sign);
    console.log(`desktop-package: Orrery ${version} in ${out}`);
  } catch (e) {
    console.error(`desktop-package: ${e.message}`);
    process.exit(1);
  }
}
