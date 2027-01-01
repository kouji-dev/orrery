import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { spawnSync } from 'node:child_process'
import test from 'node:test'
import { conf } from './conf.mjs'
import { git } from './git.mjs'
import { check, failurePart, lock, mirror, plan, prove } from './bench.mjs'

function temp(t) {
  const dir = fs.mkdtempSync(path.join(fs.realpathSync.native(os.tmpdir()), 'loop-bench-')).replaceAll('\\', '/')
  t.after(() => fs.rmSync(dir, { recursive: true, force: true, maxRetries: 3 }))
  return dir
}
const write = (root, files) => { for (const [f, text] of Object.entries(files)) { fs.mkdirSync(path.dirname(`${root}/${f}`), { recursive: true }); fs.writeFileSync(`${root}/${f}`, text) } }
const M = (...paths) => paths.map(path => ({ path, status: 'M' }))

const J = ['-j', String(conf.bench.jobs)], T = ['--', '--test-threads', String(conf.bench.testThreads)]
const TREE = {
  'Cargo.toml': '[workspace]\nmembers = [\n  # "ghost"\n  "crates/*", "tool",\n]\n', 'package.json': '{}', 'README.md': '',
  'crates/a/Cargo.toml': '[package]\nversion = "1.0.0"\nname = "a-lib"\n', 'crates/a/src/lib.rs': '', 'crates/a/src/main.rs': '', 'crates/a/src/x.rs': '', 'crates/a/src/deep/mod.rs': '', 'crates/a/src/deep/tests.rs': '', 'crates/a/src/agent.rs': 'const SKILL: &str = include_str!("skill.md");\n', 'crates/a/src/skill.md': '', 'crates/a/notes.md': '',
  'crates/a/tests/flow.rs': '', 'crates/a/tests/common/mod.rs': '', 'crates/a/tests/fixtures/f/Cargo.toml': '[package]\nname = "fixture"\n',
  'tool/Cargo.toml': '[package]\nname = "tool"\n\n[[bin]]\nname = "other"\n', 'tool/src/main.rs': '', 'tool/src/y.rs': '',
  'alone/Cargo.toml': '[package]\nname = "alone"\n', 'alone/src/lib.rs': '',
  // One test program that lists the other files, as the desktop app has
  'crates/d/Cargo.toml': '[package]\nname = "desk"\nautotests = false\n\n# one program\n[[test]]\nname = "it"\n\n[[test]]\nname = "solo"\n\n[dependencies]\n', 'crates/d/src/lib.rs': '',
  'crates/d/tests/it.rs': 'mod common;\nmod keys;\n\n#[test]\nfn every_file_is_listed() {}\n', 'crates/d/tests/keys.rs': '#[test]\nfn a() {}\n', 'crates/d/tests/common/mod.rs': 'pub fn help() {}\n',
  'crates/d/tests/solo.rs': 'mod common;\n#[test]\nfn b() {}\n', 'crates/d/tests/lost.rs': '#[test]\nfn c() {}\n',
  'web/package.json': '{"devDependencies":{"vitest":"1"}}', 'web/tsconfig.json': '{}', 'web/src/a.ts': '', 'web/test/a.spec.ts': '', 'web/e2e/b.spec.ts': '',
  'scripts/s.test.mjs': '', 'scripts/s.mjs': '', 'docs-site/p.md': '', 'docs-site/q.md': '',
  'harness/clients/app-sdk-ts/package.json': '{}', 'harness/clients/desktop/ui/tsconfig.json': '{}', 'harness/clients/desktop/ui/k.test.ts': 'import { test } from "node:test"',
}
const lines = (root, cmds) => cmds.map(c => `${path.posix.relative(root, c.cwd)}> ${[c.bin, ...c.args].join(' ')}`)

test('plan: Rust', t => {
  const root = temp(t); write(root, TREE)
  const p = (...f) => plan(M(...f), { root }), tests = (...f) => lines(root, p(...f).test), cargo = (...a) => ['> ' + ['cargo', ...a].join(' ')]
  assert.deepEqual(lines(root, p('crates/a/src/x.rs', 'crates/a/Cargo.toml').check), cargo('check', '-p', 'a-lib', '--tests', ...J))
  assert.deepEqual(p('crates/a/src/x.rs', 'crates/a/Cargo.toml').check[0].covers, ['crates/a/src/x.rs', 'crates/a/Cargo.toml'])
  assert.deepEqual(tests('crates/a/src/x.rs'), cargo('test', '-p', 'a-lib', '--lib', ...J, ...T, 'x'))
  assert.deepEqual(tests('crates/a/src/lib.rs'), cargo('test', '-p', 'a-lib', '--lib', ...J, ...T))
  assert.deepEqual(tests('crates/a/src/main.rs'), cargo('test', '-p', 'a-lib', '--bins', ...J, ...T))
  assert.deepEqual(tests('crates/a/src/deep/mod.rs', 'crates/a/src/deep/tests.rs'), cargo('test', '-p', 'a-lib', '--lib', ...J, ...T, 'deep'))
  assert.deepEqual(tests('crates/a/tests/flow.rs'), cargo('test', '-p', 'a-lib', '--test', 'flow', ...J, ...T))
  // A text that Rust compiles in runs the tests of the file that names it. One that no file names has no command
  assert.deepEqual([tests('crates/a/src/skill.md'), lines(root, p('crates/a/src/skill.md').check), p('crates/a/src/skill.md').skipped],
    [cargo('test', '-p', 'a-lib', '--lib', ...J, ...T, 'agent'), cargo('check', '-p', 'a-lib', '--tests', ...J), []])
  assert.deepEqual([p('crates/a/notes.md').test, p('crates/a/notes.md').skipped.map(s => s.why)], [[], ['no command compiles or tests it: check it by hand']])
  assert.deepEqual(tests('tool/src/y.rs'), cargo('test', '-p', 'tool', '--bins', ...J, ...T, 'y'))
  assert.deepEqual(tests('tool/src/main.rs'), cargo('test', '-p', 'tool', '--bins', ...J, ...T))
  assert.match(p('crates/a/tests/common/mod.rs').skipped[0].why, /shared by several tests/)
  assert.deepEqual(lines(root, p('crates/a/tests/fixtures/f/Cargo.toml').check), cargo('check', '-p', 'a-lib', '--tests', ...J))
  assert.match(p('alone/src/lib.rs').skipped[0].why, /no crate of the root workspace/)
  assert.deepEqual(plan([{ path: 'crates/a/tests/old.rs', status: 'D' }], { root }).test, [])
  // A crate that names its test programs: a listed file runs through its program, and the list runs its own tests only
  assert.deepEqual(tests('crates/d/tests/keys.rs'), cargo('test', '-p', 'desk', '--test', 'it', ...J, ...T, 'keys::'))
  assert.deepEqual(tests('crates/d/tests/it.rs'), cargo('test', '-p', 'desk', '--test', 'it', ...J, ...T, 'every_file_is_listed'))
  assert.deepEqual(tests('crates/d/tests/solo.rs'), cargo('test', '-p', 'desk', '--test', 'solo', ...J, ...T))
  assert.match(p('crates/d/tests/common/mod.rs').skipped[0].why, /shared by several tests/)
  assert.match(p('crates/d/tests/lost.rs').skipped[0].why, /no test program of its crate lists it/)
})

test('plan: JS, docs and the rest', t => {
  const root = temp(t); write(root, TREE)
  const p = plan(M('web/src/a.ts', 'web/test/a.spec.ts', 'web/e2e/b.spec.ts', 'scripts/s.test.mjs', 'scripts/s.mjs', 'docs-site/p.md', 'docs-site/q.md', 'README.md', 'harness/clients/desktop/ui/k.test.ts'), { root, e2e: false })
  assert.deepEqual(lines(root, p.check), ['web> pnpm exec tsc --noEmit -p .', '> node scripts/site/build-docs.mjs', 'harness/clients/app-sdk-ts> pnpm exec tsc --noEmit -p ../desktop/ui'])
  assert.deepEqual(lines(root, p.test), ['web> pnpm exec vitest run test/a.spec.ts', '> node --test scripts/s.test.mjs', '> node --test harness/clients/desktop/ui/k.test.ts'])
  assert.deepEqual(p.skipped.map(s => s.path), ['web/e2e/b.spec.ts', 'scripts/s.mjs', 'README.md'])
  assert.match(p.skipped[0].why, /needs a built app/)
  assert.deepEqual(lines(root, plan(M('web/e2e/b.spec.ts'), { root, e2e: true }).test), ['web> pnpm exec playwright test e2e/b.spec.ts'])
})

function repo(t) {
  const top = temp(t), run = `${top}/run`, bench = `${top}/runs/bench`
  write(run, { '.gitignore': 'node_modules/\n', 'a.txt': 'one', 'gone.txt': 'x' })
  git(run, 'init', '-q', '-b', 'main')
  for (const [k, v] of [['user.name', 't'], ['user.email', 't@t.invalid'], ['core.autocrlf', 'false']]) git(run, 'config', k, v)
  git(run, 'add', '-A'); git(run, 'commit', '-qm', 'first')
  return { top, run, bench }
}

test('mirror: the bench gets uncommitted work, keeps ignored folders, and the run does not move', t => {
  const { run, bench } = repo(t), head = git(run, 'rev-parse', 'HEAD')
  mirror(run, { bench })
  write(bench, { 'node_modules/m/i.js': 'kept', 'stray.txt': 'x', 'a.txt': 'edited on the bench' })
  write(run, { 'a.txt': 'two', 'new/b.txt': 'b' }); fs.rmSync(`${run}/gone.txt`)
  const sha = mirror(run, { bench })
  assert.equal(git(bench, 'rev-parse', 'HEAD'), sha)
  assert.equal(fs.readFileSync(`${bench}/a.txt`, 'utf8'), 'two')
  assert.ok(fs.existsSync(`${bench}/new/b.txt`) && fs.existsSync(`${bench}/node_modules/m/i.js`))
  assert.ok(!fs.existsSync(`${bench}/stray.txt`) && !fs.existsSync(`${bench}/gone.txt`))
  assert.equal(git(run, 'rev-parse', 'HEAD'), head)
  fs.rmSync(bench, { recursive: true, force: true })
  mirror(run, { bench })
  assert.ok(fs.existsSync(`${bench}/new/b.txt`))
})

test('mirror refuses a folder that is not the bench', t => {
  const { top, run } = repo(t), work = `${top}/work`, other = repo(t).run
  git(run, 'worktree', 'add', '-q', '-b', 'mine', work)
  write(work, { 'a.txt': 'my work' })
  for (const bench of [work, run, other]) assert.throws(() => mirror(run, { bench }), /is not the bench/)
  assert.equal(fs.readFileSync(`${work}/a.txt`, 'utf8'), 'my work')
})

test('lock: a live one is waited for, a stale one is taken', async t => {
  const { run } = repo(t), held = `${run}/.git/orrery-loops/bench.lock`, quick = { wait: 0, poll: 10 }
  const one = await lock(run, quick)
  await assert.rejects(lock(run, quick), /The bench is busy \(process \d+/)
  const next = lock(run, { wait: 5000, poll: 10 })
  one.free()
  ;(await next).free()
  assert.deepEqual(fs.readdirSync(path.dirname(held)), [])
  const dead = spawnSync(process.execPath, ['-e', '']).pid
  for (const owner of [{ pid: dead, time: Date.now() }, { pid: process.pid, time: Date.now() - 3 * 3600e3 }]) {
    write(held, { 'owner.json': JSON.stringify(owner) })
    const l = await lock(run, quick)
    one.free()    // no longer its lock: must not release another's
    assert.ok(fs.existsSync(held))
    l.free()
  }
  assert.ok(!fs.existsSync(held))
})

test('check and prove run the covering commands on the bench', async t => {
  const { top, run, bench } = repo(t), before = process.env.CARGO_TARGET_DIR
  process.env.CARGO_TARGET_DIR = `${top}/target`
  t.after(() => { if (before === undefined) delete process.env.CARGO_TARGET_DIR; else process.env.CARGO_TARGET_DIR = before })
  write(run, { 'good.test.mjs': 'import test from "node:test"\ntest("fine", () => {})', 'bad.test.mjs': 'import test from "node:test"\ntest("breaks", () => { throw Error("the reason") })' })
  assert.deepEqual(await check(run, { bench }), { ok: true, commands: [], skipped: plan(M('bad.test.mjs', 'good.test.mjs'), { root: run }).skipped })
  const r = await prove(run, { bench })
  assert.equal(r.ok, false)
  assert.deepEqual(r.commands.map(c => [c.line, c.ok]), [['node --test bad.test.mjs', false], ['node --test good.test.mjs', true]])
  assert.match(r.commands[0].tail, /the reason/)
  assert.equal(r.commands[1].tail, '')
  assert.ok(!fs.existsSync(`${run}/.git/orrery-loops/bench.lock`))
  // A test file the build names without changing it runs too; a name that is no file is passed over
  git(run, 'add', '-A'); git(run, 'commit', '-qm', 'tests')
  assert.deepEqual((await prove(run, { bench })).commands, [])
  assert.deepEqual((await prove(run, { bench, also: ['good.test.mjs', 'none.test.mjs'] })).commands.map(c => [c.line, c.ok]), [['node --test good.test.mjs', true]])
})

test('failurePart starts at the failure and stays under the cap', () => {
  const out = '   Compiling thiserror v2.0.18\ntest parse_error ... ok\ntest b ... \x1b[31mFAILED\x1b[0m\ntest c ... ok\n\nfailures:\n  why'
  assert.equal(failurePart(out), 'test b ... FAILED\n\nfailures:\n  why')
  assert.equal(failurePart(out, 10), 'test b ...')
  assert.match(failurePart('noise\nsrc/a.ts(1,2): error TS2322: no'), /^src\/a\.ts/)
  assert.equal(failurePart('only words'), 'only words')
})
