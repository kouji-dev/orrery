// A run's branch, worktree, commit and card, in a repository of its own.  node --test .orrery/loop/runs.test.mjs
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import test from 'node:test'

async function setup(t, loop) {
  const top = mkdtempSync(join(tmpdir(), 'loop-runs-')), repo = join(top, 'repo')
  t.after(() => rmSync(top, { recursive: true, force: true, maxRetries: 5 }))
  const git = (...a) => execFileSync('git', a, { cwd: repo, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim()
  mkdirSync(join(repo, 'product'), { recursive: true }); mkdirSync(join(repo, '.orrery'))
  for (const f of ['lib.mjs', 'config.json', 'loop']) cpSync(join(import.meta.dirname, '..', f), join(repo, '.orrery', f), { recursive: true })
  writeFileSync(join(repo, '.gitignore'), '/.orrery/runs/\n/.orrery/index/\n')
  writeFileSync(join(repo, 'product', 'bucket-builder.jsonl'), '')
  if (loop) { const f = join(repo, '.orrery', 'config.json'), c = JSON.parse(readFileSync(f, 'utf8')); writeFileSync(f, JSON.stringify({ ...c, loop: { ...c.loop, ...loop } })) }
  git('init', '-q', '-b', 'main')
  for (const [k, v] of [['user.name', 'Test'], ['user.email', 'test@example.com'], ['commit.gpgsign', 'false'], ['core.autocrlf', 'false']]) git('config', k, v)
  git('add', '-A'); git('commit', '-qm', 'first')
  return { repo, git, runs: await import(pathToFileURL(join(repo, '.orrery', 'loop', 'runs.mjs')).href) }
}
const item = (id, more) => ({ id, title: 'a thing', kind: 'bug', priority: 2, detail: 'x', kept: true, ...more })

test('a landed run is one commit with its trailers and bucket lines, on its own branch', async (t) => {
  const { repo, git, runs } = await setup(t), main = git('rev-parse', 'main')
  const run = runs.openRun({ subject: 'a thing', items: [item('F1'), item('F2')] })
  assert.deepEqual([run.id, run.branch, run.status], ['run1', 'run/run1', 'open'])
  writeFileSync(join(run.dir, 'new.txt'), 'x')
  runs.record(run, { stage: 'build', round: 1, ok: true, reasons: [], sessionId: 's1', costUsd: 0.5, usage: { in: 1000, out: 500, cacheRead: 0, cacheWrite: 0 }, ms: 60000 })
  const sha = runs.land(run, { subject: 'fix: ' + 'long '.repeat(30), body: 'What it does.' })
  assert.equal(git('rev-parse', 'run/run1'), sha)
  assert.equal(git('rev-list', '--count', 'main..run/run1'), '1')
  const message = git('log', '-1', '--format=%B', sha)
  assert.ok(message.split('\n')[0].length <= 72)
  assert.match(message, /What it does\./)
  assert.equal(git('log', '-1', '--format=%(trailers:only)', sha), 'Orrery-Run: run1\nOrrery-Items: F1 F2')
  const lines = git('show', `${sha}:product/bucket-builder.jsonl`).split('\n').map(l => JSON.parse(l))
  assert.deepEqual(lines.map(l => [l.id, l.status, l.run, l.subject, l.reason]), [['F1', 'built', 'run1', 'a thing', 'What it does.'], ['F2', 'built', 'run1', 'a thing', 'What it does.']])
  assert.equal(git('rev-parse', 'main'), main)
  assert.equal(git('status', '--porcelain'), '')
  assert.ok(!existsSync(run.dir))
  const card = readFileSync(join(repo, '.orrery', 'runs', 'run1', 'card.md'), 'utf8')
  assert.match(card, /\| build \| 1 \| 0\.50 \| 1\.0k \| 0\.5k \| 1\.0 \|/)
  assert.match(card, /git diff main\.\.\.run\/run1/)
  assert.equal(runs.loadRun('run1').sessions.build, 's1')
  assert.equal(runs.nextRunId(), 'run2')
  // Claude Code gives a resumed session's cost since it began: 0.5 and then 0.75 is 0.75 spent, not 1.25
  assert.equal(runs.spent([{ sessionId: 's1', costUsd: 0.5 }, { stage: 'prove', ms: 9 }, { sessionId: 's1', costUsd: 0.75 }, { sessionId: 's2', costUsd: 0.25 }]), 1)
})

test('a security problem is marked in the private file only, and opens again when its run is dropped', async (t) => {
  const { repo, git, runs } = await setup(t), file = join(repo, '.git', 'orrery-loops', 'security.jsonl')
  const run = runs.openRun({ subject: 'a hole', items: [item('Fsec', { kind: 'security' })] })
  writeFileSync(join(run.dir, 'new.txt'), 'x')
  runs.land(run, { subject: 'fix: a security problem' })
  assert.equal(git('show', 'run/run1:product/bucket-builder.jsonl'), '')
  const last = () => JSON.parse(readFileSync(file, 'utf8').trim().split('\n').at(-1))
  assert.equal(last().status, 'built')
  runs.drop(run, 'no')
  assert.equal(last().status, 'new')
  assert.equal(git('branch', '--list', 'run/*'), '')
})

test('a parked run keeps its work on its branch, and one without work leaves no branch', async (t) => {
  const { git, runs } = await setup(t)
  const empty = runs.openRun({ subject: 'x', items: [item('F1')] })
  runs.park(empty, 'no design')
  assert.equal(git('branch', '--list', 'run/*'), '')
  assert.match(runs.card(runs.loadRun(empty.id)), /\*\*parked\*\*: no design/)
  const half = runs.openRun({ subject: 'y', items: [item('F2')] })
  writeFileSync(join(half.dir, 'half.txt'), 'half')
  runs.park(half, 'tests fail')
  assert.equal(git('show', `${half.branch}:half.txt`), 'half')
  assert.ok(!existsSync(half.dir))
  assert.deepEqual(runs.unreviewed(), ['run/run2'])
  // Sent back and landed: the unfinished commit is taken into the run's one commit
  runs.reopen(half); writeFileSync(join(half.dir, 'rest.txt'), 'rest')
  const sha = runs.land(half, { subject: 'fix: y' })
  assert.equal(git('rev-list', '--count', `main..${half.branch}`), '1')
  assert.deepEqual(git('show', '--name-only', '--format=%s', sha).split('\n').filter(Boolean), ['fix: y', 'half.txt', 'product/bucket-builder.jsonl', 'rest.txt'])
})

test('a run sent back is seen whole and adds one commit to the first', async (t) => {
  const { git, runs } = await setup(t), run = runs.openRun({ subject: 'x', items: [item('F1')] })
  writeFileSync(join(run.dir, 'one.txt'), '1')
  const first = runs.land(run, { subject: 'fix: x' })
  runs.reopen(run)
  assert.match(execFileSync('git', ['status', '--porcelain'], { cwd: run.dir, encoding: 'utf8' }), /\?\? one\.txt/)
  assert.equal(git('rev-parse', run.branch), first)
  writeFileSync(join(run.dir, 'two.txt'), '2')
  const second = runs.land(run, { subject: 'fix: x again' })
  assert.equal(git('rev-parse', second + '^'), first)
  assert.equal(git('diff', '--name-only', first, second), 'two.txt')
})

test('a run starts from the newest landed run, and a run that others are built on cannot be dropped', async (t) => {
  const { git, runs } = await setup(t), made = []
  for (const n of [1, 2]) {
    const run = runs.openRun({ subject: 'x' + n, items: [item('F' + n)] })
    writeFileSync(join(run.dir, `f${n}.txt`), 'x'); runs.land(run, { subject: 'fix: x' + n }); made.push(run)
  }
  const [one, two] = made
  assert.deepEqual([one.base, two.base, two.start], ['main', 'run/run1', one.sha])
  assert.equal(git('rev-list', '--count', 'run/run1..run/run2'), '1', 'its own commit alone')
  assert.deepEqual(git('show', 'run/run2:product/bucket-builder.jsonl').split('\n').map(l => JSON.parse(l).id), ['F1', 'F2'], 'what the first run made is in the second')
  assert.match(runs.card(runs.loadRun('run2')), /git diff run\/run1\.\.\.run\/run2/)
  assert.deepEqual(runs.chain(), { ref: 'run/run2', lacks: [] })
  assert.throws(() => runs.drop(one, 'no'), /Built on run1: run2\..*Drop the newest first \(run2\)/s)
  // Sent back after the second started from it: its new commit is in no later run
  runs.reopen(one); writeFileSync(join(one.dir, 'more.txt'), 'x'); runs.land(one, { subject: 'fix: x1 again' })
  assert.deepEqual(runs.chain(), { ref: 'run/run2', lacks: ['run1'] })
  runs.drop(two, 'no')
  assert.deepEqual(runs.chain(), { ref: 'run/run1', lacks: [] })
  runs.drop(one, 'no')
  assert.deepEqual(runs.chain(), { ref: 'main', lacks: [] })
})

test('a run that lands late takes in what landed while it waited, and the next run starts from it', async (t) => {
  const { git, runs } = await setup(t), sh = (cwd, ...a) => execFileSync('git', a, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim()
  const open = (n, file, text = 'x') => { const run = runs.openRun({ subject: 'x' + n, items: [item('F' + n)] }); writeFileSync(join(run.dir, file), text); return run }
  runs.land(open(1, 'f1.txt'), { subject: 'fix: x1' })
  const late = open(2, 'half.txt'); runs.park(late, 'tests fail')
  // The builder went on: the parked run is not in the chain, so the third starts from the first
  const three = open(3, 'f3.txt'); runs.land(three, { subject: 'fix: x3' })
  assert.deepEqual([three.base, runs.chain()], ['run/run1', { ref: 'run/run3', lacks: [] }])
  runs.reopen(late)
  assert.deepEqual([late.base, late.start, existsSync(join(late.dir, 'f3.txt')), sh(late.dir, 'status', '--porcelain', '--untracked-files=all')], ['run/run3', three.sha, true, '?? half.txt'], 'on top of the third, and its own work alone is seen')
  writeFileSync(join(late.dir, 'rest.txt'), 'x'); runs.land(late, { subject: 'fix: x2' })
  assert.deepEqual(runs.chain(), { ref: 'run/run2', lacks: [] })
  assert.deepEqual(git('diff', '--name-only', 'run/run3', 'run/run2').split('\n'), ['half.txt', 'product/bucket-builder.jsonl', 'rest.txt'])
  assert.match(runs.card(runs.loadRun('run2')), /git diff run\/run3\.\.\.run\/run2/)
  // The two do not merge: the late one stays where it was, and it is named
  const apart = open(4, 'same.txt', 'a'); runs.park(apart, 'tests fail')
  runs.land(open(5, 'same.txt', 'b'), { subject: 'fix: x5' })
  runs.reopen(apart)
  assert.deepEqual([apart.base, sh(apart.dir, 'status', '--porcelain', '--untracked-files=all')], ['run/run2', '?? same.txt'])
  runs.land(apart, { subject: 'fix: x4' })
  assert.deepEqual(runs.chain(), { ref: 'run/run5', lacks: ['run4'] })
})

test('runs from before the chain are passed over for the branch that joins them, until the base holds it', async (t) => {
  const { git, runs } = await setup(t, { startFrom: 'joined' })
  assert.throws(() => runs.chain(), /There is no branch joined\. Name a branch that exists in loop\.startFrom/)
  for (const n of [1, 2]) {
    const run = runs.openRun({ subject: 'x' + n, items: [item('F' + n)], base: 'main' })
    writeFileSync(join(run.dir, `f${n}.txt`), 'x'); runs.land(run, { subject: 'fix: x' + n })
  }
  git('checkout', '-q', '-b', 'joined', 'run/run1'); git('merge', '-q', '-X', 'ours', '-m', 'both', 'run/run2'); git('checkout', '-q', 'main')
  assert.deepEqual(runs.chain(), { ref: 'joined', lacks: [] })
  const three = runs.openRun({ subject: 'x3', items: [item('F3')] })
  assert.ok(existsSync(join(three.dir, 'f1.txt')) && existsSync(join(three.dir, 'f2.txt')), 'it has what both made')
  writeFileSync(join(three.dir, 'f3.txt'), 'x'); runs.land(three, { subject: 'fix: x3' })
  assert.deepEqual(runs.chain(), { ref: 'run/run3', lacks: [] })
  git('merge', '-q', '--ff-only', 'joined')
  assert.deepEqual(runs.chain(), { ref: 'run/run3', lacks: [] }, 'the key no longer counts')
  git('merge', '-q', '--ff-only', 'run/run3')
  assert.deepEqual(runs.chain(), { ref: 'main', lacks: [] })
})

test('an accepted run goes to main on origin with the runs under it, and a main that has moved is merged in and proven first', async (t) => {
  const { repo, git, runs } = await setup(t), top = join(repo, '..'), sh = (cwd, ...a) => execFileSync('git', a, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim()
  sh(top, 'init', '-q', '--bare', '-b', 'main', 'origin.git'); git('remote', 'add', 'origin', join(top, 'origin.git')); git('push', '-q', 'origin', 'main')
  git('checkout', '-q', '--detach')    // as in the loop's folder: no folder has main checked out, so it can move
  // Someone else sends a commit to main
  const elsewhere = n => { const w = join(top, 'w' + n); git('worktree', 'add', '-q', '--detach', w, 'origin/main'); writeFileSync(join(w, `other${n}.txt`), 'x'); sh(w, 'add', '-A'); sh(w, 'commit', '-qm', 'other'); sh(w, 'push', '-q', 'origin', 'HEAD:main') }
  const make = n => { const run = runs.openRun({ subject: 'x' + n, items: [item('F' + n)] }); writeFileSync(join(run.dir, `f${n}.txt`), 'x'); runs.land(run, { subject: 'fix: x' + n }); return run }
  const seen = [], prove = ok => async dir => { seen.push([sh(dir, 'status', '--porcelain', '--untracked-files=all'), existsSync(join(dir, 'other1.txt'))]); return { ok, commands: [{ ok, line: 'cargo test x' }] } }
  const one = make(1), two = make(2)
  assert.match(runs.card(runs.loadRun('run1')), /loop\.mjs deliver run1/)
  // Main has not moved: a fast-forward, and each run was proven when it landed
  assert.deepEqual(await runs.deliver(one, prove(true)), { sha: one.sha, runs: ['run1'], local: true })
  assert.deepEqual([git('rev-parse', 'origin/main'), git('rev-parse', 'main'), seen.length], [one.sha, one.sha, 0])
  assert.deepEqual(runs.chain(), { ref: 'run/run2', lacks: [] })
  await assert.rejects(runs.deliver(one, prove(true)), /run\/run1 is already in main/)
  // Main has moved and the whole does not pass: nothing goes
  elsewhere(1)
  const moved = git('rev-parse', 'origin/main')
  await assert.rejects(runs.deliver(two, prove(false)), /main has moved, and with it in, run\/run2 does not pass:\n- cargo test x\nNothing was pushed/)
  assert.deepEqual([sh(join(top, 'origin.git'), 'rev-parse', 'main'), existsSync(join(top, 'loop-runs', 'deliver-run2'))], [moved, false])
  assert.deepEqual(seen.at(-1), ['M product/bucket-builder.jsonl\n?? f2.txt', true], 'the bench sees all that would go, on a main that is in')
  // It passes: a merge goes, with the run and the other commit in it
  const sent = await runs.deliver(two, prove(true))
  assert.deepEqual([sent.runs, sent.local, git('rev-parse', 'origin/main'), git('log', '-1', '--format=%P', 'main')], [['run2'], true, sent.sha, `${two.sha} ${moved}`])
  assert.deepEqual(runs.chain(), { ref: 'main', lacks: [] })
  // Nothing goes during a release
  const three = make(3); git('push', '-q', 'origin', 'main:refs/heads/release/1')
  await assert.rejects(runs.deliver(three, prove(true)), /A release is running/)
  await assert.rejects(runs.deliver(runs.loadRun('run3') && { ...three, status: 'parked' }, prove(true)), /run3 is parked\. Only a landed run goes to main/)
})

test('a merged run waits for nobody, also when it was squashed, and can no longer be dropped', async (t) => {
  const { git, runs } = await setup(t), made = []
  for (const n of [1, 2, 3]) {
    const run = runs.openRun({ subject: 'x' + n, items: [item('F' + n)] })
    writeFileSync(join(run.dir, `f${n}.txt`), 'x'); runs.land(run, { subject: 'fix: x' + n }); made.push(run)
  }
  assert.equal(runs.unreviewed().length, 3)
  git('merge', '-q', '--ff-only', 'run/run1')
  writeFileSync(join(git('rev-parse', '--show-toplevel'), 'f2.txt'), 'x')
  git('add', 'f2.txt'); git('commit', '-qm', 'fix: x2', '-m', 'Orrery-Run: run2')
  assert.deepEqual(runs.unreviewed(), ['run/run3'])
  assert.throws(() => runs.drop(made[0], 'late'), /already in main/)
  assert.throws(() => runs.reopen(made[1]), /already in main/)
})
