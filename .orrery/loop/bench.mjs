// .orrery/loop/bench.mjs: one worktree where every run is compiled and tested, so build output and node_modules are made once
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { createHash, randomUUID } from 'node:crypto'
import { execFileSync, spawn } from 'node:child_process'
import { setTimeout as sleep } from 'node:timers/promises'
import { conf, home, paths } from './conf.mjs'
import { changed, git, quiet, snapshot } from './git.mjs'

const real = p => fs.realpathSync.native(p).replaceAll('\\', '/')
const read = f => fs.existsSync(f) ? fs.readFileSync(f, 'utf8').replace(/\r/g, '') : ''
const at = (dir, f) => dir ? `${dir}/${f}` : f
const commonDir = dir => real(path.resolve(dir, git(dir, 'rev-parse', '--git-common-dir')))

// The app's own JSX has a tsconfig and no package.json: its tsconfig says to type-check it with this package's tsc
const TSC_HOST = 'harness/clients/app-sdk-ts'

/** The commands that cover a run's changes ([{ path, status }] of git.changed). Reads manifests and test files under `root`, runs nothing. */
export function plan(changes, { root, e2e = conf.bench.e2e }) {
  const check = new Map(), tests = new Map(), skipped = [], J = String(conf.bench.jobs), T = String(conf.bench.testThreads)
  const has = f => fs.existsSync(`${root}/${f}`)
  const add = (to, covers, dir, bin, ...args) => {
    const key = JSON.stringify([dir, bin, args])
    if (!to.has(key)) to.set(key, { cwd: at(root, dir).replace(/\/$/, ''), bin, args, covers: [] })
    to.get(key).covers.push(covers)
  }
  const up = (p, ok) => { for (let d = path.posix.dirname(p); ; d = path.posix.dirname(d)) { const dir = d === '.' ? '' : d; if (ok(dir)) return dir; if (!dir) return } }

  // A fixture crate or a view with its own workspace is no member: `cargo -p` from the root would not find it
  const members = [...(read(`${root}/Cargo.toml`).replace(/#.*$/gm, '').match(/^members\s*=\s*\[([^\]]*)\]/m)?.[1] ?? '').matchAll(/"([^"]+)"/g)]
    .map(m => RegExp(`^${m[1].replace(/[.+?^${}()|[\]\\]/g, '\\$&').replaceAll('*', '[^/]+')}$`))
  const nameIn = dir => read(`${root}/${at(dir, 'Cargo.toml')}`).match(/^\[package\]\n(?:(?!\[).*\n)*?name\s*=\s*"([^"]+)"/m)?.[1]
  const crateOf = p => up(p, d => nameIn(d) && (!d || !members.length || members.some(m => m.test(d))))
  // A file that is no code but that Rust compiles in (include_str!) or reads by its name has no command of its own:
  // the Rust files of its crate that name it cover it
  const namers = p => {
    const dir = crateOf(p), base = path.posix.basename(p)
    return dir === undefined ? [] : ['src', 'tests'].flatMap(sub => (quiet(() => fs.readdirSync(`${root}/${at(dir, sub)}`, { recursive: true })) ?? []).map(f => at(dir, `${sub}/${String(f).replaceAll('\\', '/')}`)))
      .filter(f => f.endsWith('.rs') && read(`${root}/${f}`).includes(base))
  }
  const rust = (p, gone, covers = p) => {
    const dir = crateOf(p)
    if (dir === undefined) return 'no crate of the root workspace holds it: build it by hand'
    const name = nameIn(dir), f = dir ? p.slice(dir.length + 1) : p
    const cargo = (pick, ...filter) => add(tests, covers, '', 'cargo', 'test', '-p', name, ...pick, '-j', J, '--', '--test-threads', T, ...filter)
    add(check, covers, '', 'cargo', 'check', '-p', name, '--tests', '-j', J)
    if (gone || !f.endsWith('.rs')) return
    const target = f.match(/^tests\/([^/]+?)(?:\.rs$|\/)/)?.[1]
    if (target) {
      const shared = 'shared by several tests: only those the run changed are run'
      const src = (...names) => { const found = names.map(n => at(dir, n)).find(has); return found ? read(`${root}/${found}`) : '' }
      if (!/^autotests\s*=\s*false/m.test(src('Cargo.toml'))) return has(at(dir, `tests/${target}.rs`)) || has(at(dir, `tests/${target}/main.rs`)) ? cargo(['--test', target]) : shared
      // The crate names its test programs, and a program lists other files as its modules: such a file is no target, it runs through its program.
      // shortcut: a program is read at tests/<name>.rs, follow `path` when a crate sets one
      const programs = src('Cargo.toml').split(/^(?=\[)/m).filter(t => t.startsWith('[[test]]')).map(t => t.match(/^name\s*=\s*"([^"]+)"/m)?.[1]).filter(Boolean)
      const mods = n => [...src(`tests/${n}.rs`).matchAll(/^\s*(?:pub\s+)?mod\s+(\w+)\s*;/gm)].map(m => m[1])
      const tested = text => /#\[[^\]\n]*test/.test(text)
      if (programs.includes(target)) {
        if (f !== `tests/${target}.rs` || !mods(target).some(m => tested(src(`tests/${m}.rs`, `tests/${m}/mod.rs`)))) return cargo(['--test', target])
        // The whole program is every file it lists: only the tests written in the list itself
        const own = [...src(f).matchAll(/^#\[[^\]\n]*test.*\n(?:#\[.*\n)*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)/gm)].map(m => m[1])
        return own.length ? cargo(['--test', target], ...own) : 'it lists the test files: those the run changed are run'
      }
      const by = programs.filter(n => mods(n).includes(target))
      if (!by.length) return `no test program of its crate lists it, so it never runs: add \`mod ${target};\` to the program that should run it`
      return tested(src(f)) ? by.forEach(n => cargo(['--test', n], `${target}::`)) : shared
    }
    if (!f.startsWith('src/')) return
    const bin = /^src\/(main\.rs$|bin\/)/.test(f), pick = [bin || !has(at(dir, 'src/lib.rs')) ? '--bins' : '--lib']
    if (bin || f === 'src/lib.rs') return cargo(pick)
    const stem = path.posix.basename(f, '.rs'), folder = path.posix.basename(path.posix.dirname(f))
    // `tests` as a filter would match the tests module of every file
    cargo(pick, ['mod', 'tests'].includes(stem) && folder !== 'src' ? folder : stem)
  }

  const js = (p, gone) => {
    const dir = up(p, d => has(at(d, 'package.json'))), ts = up(p, d => has(at(d, 'tsconfig.json')))
    const pkg = dir === undefined ? {} : JSON.parse(read(`${root}/${at(dir, 'package.json')}`)), rel = dir ? p.slice(dir.length + 1) : p
    // A package that says how it is type-checked knows better than a bare tsc (project references, a second tsconfig)
    if (pkg.scripts?.typecheck) add(check, p, dir, 'pnpm', 'run', 'typecheck')
    else if (dir !== undefined && has(at(dir, 'tsconfig.json'))) add(check, p, dir, 'pnpm', 'exec', 'tsc', '--noEmit', '-p', '.')
    else if (ts && has(TSC_HOST)) add(check, p, TSC_HOST, 'pnpm', 'exec', 'tsc', '--noEmit', '-p', path.posix.relative(TSC_HOST, ts))
    if (gone || !/\.(test|spec)\.[^.]+$/.test(p)) return
    if (p.endsWith('.test.mjs')) return add(tests, p, '', 'node', '--test', p)
    if (`/${p}`.includes('/e2e/')) return e2e ? add(tests, p, dir ?? '', 'pnpm', 'exec', 'playwright', 'test', rel) : 'needs a built app: run it by hand, or set loop.bench.e2e to true'
    if (pkg.dependencies?.vitest || pkg.devDependencies?.vitest) return add(tests, p, dir, 'pnpm', 'exec', 'vitest', 'run', rel)
    if (/["']node:test["']/.test(read(`${root}/${p}`))) return add(tests, p, '', 'node', '--test', p)
    return 'its package has no vitest and it does not import node:test: run it by hand'
  }

  for (const { path: p, status } of changes) {
    const gone = status === 'D'
    if (p.startsWith('docs-site/')) { add(check, p, '', 'node', 'scripts/site/build-docs.mjs'); continue }
    let why
    if (/(\.rs|(^|\/)Cargo\.toml)$/.test(p)) why = rust(p, gone)
    else if (/\.([mc]?[jt]s|[jt]sx)$/.test(p)) why = js(p, gone)
    else if (!gone) for (const f of namers(p)) rust(f, false, p)
    const covered = [...check.values(), ...tests.values()].some(c => c.covers.includes(p))
    if (why || !covered) skipped.push({ path: p, why: why ?? (gone ? 'deleted, and nothing compiles its folder' : 'no command compiles or tests it: check it by hand') })
  }
  return { check: [...check.values()], test: [...tests.values()], skipped }
}

/** Puts a run's state, uncommitted work included, on the bench. Call it under `lock`. `bench` is another folder in the tests. */
export function mirror(runDir, { bench = paths.bench } = {}) {
  const sha = snapshot(runDir)
  if (!fs.existsSync(`${bench}/.git`)) {
    fs.mkdirSync(path.dirname(bench), { recursive: true })
    git(runDir, 'worktree', 'add', '--force', '--detach', bench, sha)    // --force: git still lists a bench whose folder was deleted
    return sha
  }
  // The next two calls throw work away, so the folder must be the bench and nothing else
  const ours = commonDir(bench) === commonDir(runDir) && real(path.resolve(bench, git(bench, 'rev-parse', '--git-dir'))) !== commonDir(bench)
  if (!ours || real(bench) === real(runDir) || quiet(() => git(bench, 'symbolic-ref', '-q', 'HEAD')))
    throw Error(`${bench} is not the bench: it belongs to another repository or has a branch checked out. Move it away, or set loop.worktrees in .orrery/config.json to another folder.`)
  git(bench, 'checkout', '-q', '--detach', '-f', sha)
  git(bench, 'clean', '-fdq')    // never -x: node_modules and build output stay
  return sha
}

const STALE = 2 * 3600e3
const alive = pid => { try { process.kill(pid, 0); return true } catch (e) { return e.code === 'EPERM' } }
/** Waits for the bench and takes it: { beat, free }. Every worktree of the repository shares the lock. */
export async function lock(dir, { wait = 30 * 60e3, poll = 2000 } = {}) {
  const base = `${commonDir(dir)}/orrery-loops`, held = `${base}/bench.lock`, id = randomUUID(), mine = `${held}-${id}`, until = Date.now() + wait
  const owner = f => quiet(() => JSON.parse(read(`${f}/owner.json`)))
  const write = f => { fs.writeFileSync(`${f}/${id}`, JSON.stringify({ id, pid: process.pid, time: Date.now() })); fs.renameSync(`${f}/${id}`, `${f}/owner.json`) }
  const stale = o => o ? Date.now() - o.time > STALE || !alive(o.pid) : quiet(() => Date.now() - fs.statSync(held).mtimeMs > 60e3)
  // Renamed away first, so no one ever sees half a lock; put back when it is not the one that was judged
  const take = o => quiet(() => {
    const old = `${held}-old-${randomUUID()}`
    fs.renameSync(held, old)
    if (owner(old)?.id !== o?.id) { fs.renameSync(old, held); return false }
    fs.rmSync(old, { recursive: true, force: true }); return true
  })
  fs.mkdirSync(mine, { recursive: true })
  try {
    for (write(mine); ;) {
      if (quiet(() => (fs.renameSync(mine, held), true))) break    // fails while the lock exists: it is a folder with a file in it
      const o = owner(held)
      if (stale(o) && take(o)) continue
      if (Date.now() >= until) throw Error(`The bench is busy${o ? ` (process ${o.pid}, since ${new Date(o.time).toLocaleTimeString()})` : ''}: wait for that run, or delete ${held} if nothing uses it.`)
      await sleep(poll)
    }
  } catch (e) { fs.rmSync(mine, { recursive: true, force: true }); throw e }
  const beat = () => { if (owner(held)?.id === id) quiet(() => write(held)) }
  beat()
  return { beat, free: () => { const o = owner(held); if (o?.id === id) take(o) } }
}

const FAILS = /(^|[\s:(])(error(\[\w+\])?:|error TS\d+|\w*Error:)|\bFAIL(ED)?\b|^failures:|panicked at|^\s*not ok\b|✖|ERR_PNPM/
/** The failure part of an output: no colours, no passing tests, from the first line that names a failure. */
export function failurePart(out, max = conf.caps.outputChars) {
  const lines = out.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '').replace(/\r/g, '').split('\n').filter(l => !/^test .+ \.\.\. (ok|ignored.*)$/.test(l)), i = lines.findIndex(l => FAILS.test(l))
  return i < 0 ? lines.join('\n').trim().slice(-max) : lines.slice(i).join('\n').trim().slice(0, max)
}

// Node refuses to start a .cmd without a shell, and a shell would read file names as commands: run the script the shim names
function pnpm() {
  if (process.platform !== 'win32') return ['pnpm']
  for (const d of (process.env.PATH ?? '').split(path.delimiter).filter(Boolean)) {
    if (fs.existsSync(path.join(d, 'pnpm.exe'))) return [path.join(d, 'pnpm.exe')]
    const script = read(path.join(d, 'pnpm.cmd')).match(/"%(?:~dp0|dp0%)\\?([^"]+\.[mc]?js)"/)?.[1]
    if (script && fs.existsSync(path.join(d, script))) return [process.execPath, path.join(d, script)]
  }
  throw Error('pnpm was not found on PATH: install it (https://pnpm.io/installation), then run this again.')
}

function stop(child) {
  if (child.exitCode !== null || child.signalCode !== null) return    // its number may belong to another process by now
  quiet(() => process.platform === 'win32' ? execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore' }) : process.kill(-child.pid, 'SIGKILL'))
}

/** Runs one command to its end, or to the time limit. Never rejects: a command that cannot start is a failed one. */
function run(cmd, env, bench) {
  const minutes = conf.bench.minutes ?? 45, start = Date.now(), rel = path.posix.relative(bench, cmd.cwd), line = `${rel ? `(${rel}) ` : ''}${cmd.bin} ${cmd.args.join(' ')}`
  return new Promise(done => {
    const end = (ok, tail) => done({ line, ok, ms: Date.now() - start, tail })
    let child, out = ''
    try {
      const [bin, ...first] = cmd.bin === 'pnpm' ? pnpm() : cmd.bin === 'node' ? [process.execPath] : [cmd.bin]
      child = spawn(bin, [...first, ...cmd.args], { cwd: cmd.cwd, env, stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true, detached: process.platform !== 'win32' })
    } catch (e) { return end(false, e.message) }
    const timer = setTimeout(() => {
      stop(child); child.stdout.destroy(); child.stderr.destroy()
      end(false, `Stopped after ${minutes} minutes: fix what hangs, or raise loop.bench.minutes in .orrery/config.json.\n${failurePart(out, conf.caps.outputChars - 150)}`)
    }, minutes * 60e3)
    for (const s of [child.stdout, child.stderr]) {
      s.setEncoding('utf8')
      s.on('data', d => { if ((out += d).length > 16e6) out = out.slice(-8e6) })    // shortcut: an output past 16 MB loses its start, write to a file if that ever hides a failure
    }
    child.on('error', e => { clearTimeout(timer); end(false, e.code === 'ENOENT' ? `${cmd.bin} was not found on PATH: install it, then run this again.` : e.message) })
    child.on('close', code => { clearTimeout(timer); end(code === 0, code === 0 ? '' : failurePart(out) || `Ended with code ${code} and no output: run it by hand in ${cmd.cwd}.`) })
  })
}

// A test must not read the person's Orrery, reach a paid API, or think it runs inside this session or inside another `node --test`
function envOf(orreryHome) {
  const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(ORRERY_|CLAUDECODE$|CLAUDE_CODE_|GIT_|NO_COLOR$|NODE_TEST_CONTEXT$)|_(API_KEY|AUTH_TOKEN)$/i.test(k)))
  const script = `${os.homedir()}/.claude/scripts/cargo-shared-target.mjs`
  const target = env.CARGO_TARGET_DIR || (fs.existsSync(script) && quiet(() => execFileSync(process.execPath, [script], { cwd: home, encoding: 'utf8' }).trim()))
  return { ...env, ORRERY_HOME: orreryHome, ...(target ? { CARGO_TARGET_DIR: target } : {}) }
}

async function install(bench, env) {
  const text = read(`${bench}/pnpm-lock.yaml`), note = `${commonDir(bench)}/orrery-loops/bench-install.txt`, want = `${createHash('sha256').update(text).digest('hex')} ${real(bench)}`
  if (!text || (fs.existsSync(`${bench}/node_modules`) && read(note) === want)) return
  // CI: without it pnpm stops to ask before it replaces a node_modules
  const r = await run({ cwd: bench, bin: 'pnpm', args: ['install', '--frozen-lockfile'] }, { ...env, CI: 'true' }, bench)
  if (r.ok) fs.writeFileSync(note, want)
  return r
}

async function go(runDir, withTests, { bench = paths.bench, also = [] } = {}) {
  // `also`: test files the build names without having changed them
  const more = also.filter(f => fs.existsSync(`${runDir}/${f}`)).map(f => ({ path: f, status: 'M' }))
  const pick = root => { const p = plan([...changed(runDir), ...more], { root }); return { skipped: p.skipped, todo: [...p.check, ...(withTests ? p.test : [])] } }
  const first = pick(runDir)
  if (!first.todo.length) return { ok: true, commands: [], skipped: first.skipped }
  const held = await lock(runDir), commands = []
  let orreryHome
  try {
    mirror(runDir, { bench })
    orreryHome = fs.mkdtempSync(path.join(os.tmpdir(), 'orrery-bench-home-'))
    const env = envOf(orreryHome), { todo, skipped } = pick(bench), installed = await install(bench, env)
    if (installed) commands.push(installed)
    if (installed?.ok !== false) for (const cmd of todo) {
      held.beat()    // one command ends within its time limit, so a lock in use never looks stale
      commands.push(await run(cmd, env, bench))
      if (!withTests && !commands.at(-1).ok) break
    }
    return { ok: commands.every(c => c.ok), commands, skipped }
  } finally {
    held.free()
    if (orreryHome) quiet(() => fs.rmSync(orreryHome, { recursive: true, force: true, maxRetries: 3 }))
  }
}
/** Compiles a run on the bench and stops at the first failure. */
export const check = (runDir, options) => go(runDir, false, options)
/** Compiles and tests a run on the bench, every command. `ok` with no command means nothing covers the change: read `skipped`.
 *  `options.also`: more test files to run, changed or not. */
export const prove = (runDir, options) => go(runDir, true, options)
