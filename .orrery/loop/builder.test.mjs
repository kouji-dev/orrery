// What the builder takes, and one whole run with a stub for claude.  node --test .orrery/loop/builder.test.mjs
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import test from 'node:test'
import { conf } from './conf.mjs'
import { goesOn, take } from './builder.mjs'

let n = 0
const item = (id, more) => ({ id, title: 'title ' + id, kind: 'improvement', priority: 3, status: 'new', time: `2027-01-01T00:00:${String(n++ % 60).padStart(2, '0')}Z`, ...more })
const ids = (all, how) => take(all, how)?.items.map(i => i.id) ?? null

test('only what the user kept is taken, and the fixes that need no Keep', () => {
  for (const no of [item('a'), item('a', { kind: 'bug' }), item('a', { kind: 'security', priority: 2 }), item('a', { kept: true, status: 'later' }), item('a', { kept: true, pool: true })]) assert.equal(ids([no]), null)
  for (const yes of [item('a', { kept: true }), item('a', { kind: 'crash' }), item('a', { kind: 'security', priority: 1 }), item('a', { kind: 'bug', failing: 'x.test.mjs' })]) assert.deepEqual(ids([yes]), ['a'])
})

test('what waits for another item, or is in a run, is not taken', () => {
  const first = item('first'), second = item('second', { kept: true, after: 'first' })
  assert.equal(ids([first, second]), null)
  assert.deepEqual(ids([{ ...first, status: 'built' }, second]), ['second'])
  assert.equal(ids([item('a', { kept: true })], { taken: ['a'] }), null)
  // Its run is in main, and this folder has not pulled the bucket line yet
  assert.deepEqual(ids([first, second], { taken: ['first'], built: ['first'] }), ['second'])
})

test('a crash goes first, then kept features by priority and size, then the rest', () => {
  const all = [item('standing', { kind: 'bug', failing: 'x', priority: 1 }), item('kept', { kept: true, priority: 1 }), item('small', { kind: 'feature', kept: true, priority: 2 }),
    item('big', { kind: 'feature', kept: true, priority: 2, size: 'big' }), item('top', { kind: 'feature', kept: true, priority: 1 }), item('crash', { kind: 'crash' })]
  const order = []
  for (let next; (next = take(all, { taken: order }));) { assert.equal(next.items.length, 1); order.push(next.items[0].id) }
  assert.deepEqual(order, ['crash', 'top', 'big', 'small', 'kept', 'standing'])
})

test('mates of the group join, up to the limits, and a crash or a security problem runs alone', () => {
  const group = (id, more) => item(id, { group: 'G1', ...more })
  const many = Array.from({ length: conf.itemsPerRun + 2 }, (_, k) => group('k' + k, { kept: true }))
  assert.equal(ids([...many, item('other', { kept: true })]).length, conf.itemsPerRun)
  assert.ok(!ids([...many, item('other', { kept: true })]).includes('other'))
  const fixes = Array.from({ length: conf.fixesPerRun + 2 }, (_, k) => group('b' + k, { kind: 'bug', failing: 'x' }))
  assert.equal(ids(fixes).length, conf.fixesPerRun)
  assert.deepEqual(ids([group('c', { kind: 'crash' }), ...many]), ['c'])
  assert.ok(!ids([...many.slice(0, 2), group('s', { kind: 'security', priority: 1 })]).includes('s'))
})

test('when too many runs wait for review, only fixes and kept items of priority 1 go on', () => {
  const unreviewed = Array.from({ length: conf.unreviewed }, (_, k) => 'run/run' + k)
  assert.equal(ids([item('a', { kind: 'feature', kept: true, priority: 2 })], { unreviewed }), null)
  for (const yes of [item('a', { kind: 'feature', kept: true, priority: 1 }), item('a', { kind: 'bug', kept: true }), item('a', { kind: 'crash' })]) assert.deepEqual(ids([yes], { unreviewed }), ['a'])
})

const missing = ['gates.mjs', 'bench.mjs', 'index.mjs'].filter(f => !existsSync(join(import.meta.dirname, f)))
test('failing tests get their rounds again while fewer of them fail, and not for ever', () => {
  const failed = k => [{ ok: true, tail: '' }, { ok: false, tail: Array.from({ length: k }, (_, i) => `test accounts::t${i} ... FAILED`).join('\n') + '\n\nfailures:\n' }]
  const proofs = counts => { const s = {}; return counts.map((k, i) => goesOn(s, failed(k), i + 1, 3)) }
  assert.deepEqual(proofs([5, 5, 5]), [true, true, false], 'three proofs when nothing gets better, as before')
  assert.deepEqual(proofs([24, 4, 1, 1, 1]), [true, true, true, true, false], 'the run that got from 24 to 1 is not parked at its third proof')
  assert.deepEqual(proofs([9, 8, 7, 6, 5, 4, 3, 2, 1]).at(-1), false, 'nine proofs is the end')
  assert.deepEqual(proofs([3, 4, 3]), [true, true, false], 'as many as before is no progress')
  const s = {}; assert.ok(goesOn(s, [{ ok: false, tail: 'error: could not compile' }], 1, 3)); assert.equal(s.best, 1, 'a command that names no test counts as one')
})

test('a run goes from the bucket to a proven commit, and the gate sends a first try back', { skip: missing.length ? `not written yet: ${missing.join(', ')}` : false }, async (t) => {
  const top = mkdtempSync(join(tmpdir(), 'loop-build-')), repo = join(top, 'repo'), stub = join(top, 'stub.json')
  const git = (...a) => execFileSync('git', a, { cwd: repo, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim()
  const before = { ...process.env }
  t.after(() => { for (const k of ['ORRERY_LOOP_CLAUDE', 'ORRERY_STUB_FILE']) before[k] === undefined ? delete process.env[k] : process.env[k] = before[k]; rmSync(top, { recursive: true, force: true, maxRetries: 5 }) })
  mkdirSync(join(repo, 'product'), { recursive: true }); mkdirSync(join(repo, '.orrery')); mkdirSync(join(repo, 'scripts'))
  for (const f of ['lib.mjs', 'config.json', 'loop']) cpSync(join(import.meta.dirname, '..', f), join(repo, '.orrery', f), { recursive: true })
  writeFileSync(join(repo, '.gitignore'), '/.orrery/runs/\n/.orrery/index/\n')
  writeFileSync(join(repo, 'scripts', 'add.mjs'), 'export const add = (a, b) => a - b\n')
  writeFileSync(join(repo, 'product', 'bucket.jsonl'), [item('Fadd', { title: 'add is wrong', kind: 'bug', product: 'harness', source: 'x', kept: true }),
    item('Fold', { title: 'add takes two numbers', kind: 'bug', priority: 3, product: 'harness', source: 'x', kept: true })].map(i => JSON.stringify(i)).join('\n') + '\n')
  git('init', '-q', '-b', 'main')
  for (const [k, v] of [['user.name', 'Test'], ['user.email', 'test@example.com'], ['commit.gpgsign', 'false'], ['core.autocrlf', 'false']]) git('config', k, v)
  git('add', '-A'); git('commit', '-qm', 'first')

  const built = { done: true, blocked: '', summary: 'add adds.', changed: ['scripts/add.mjs', 'scripts/add.test.mjs'], tests: ['scripts/add.test.mjs'], outside: [], unchanged: [], notes: '' }
  writeFileSync(stub, JSON.stringify({
    design: [{ summary: 'add adds', blocked: '', behaviour: false, ui: false, files: [{ path: 'scripts/add.mjs', new: false, change: 'the sign', read: ['1-1'] }],
      tests: [{ path: 'scripts/add.test.mjs', name: 'adds', proves: 'the sum is right' }], docs: [], decision: '', questions: ['Also subtract?'], design: 'Turn the sign.' },
      // The second item is in the code already: nothing is built for it
      { summary: 'add takes two numbers', blocked: '', built: 'Fold: scripts/add.mjs:1 takes a and b.', behaviour: false, ui: false, files: [], tests: [], docs: [], decision: '', questions: [], design: '' }],
    build: [{ ...built, _write: { 'scripts/add.mjs': 'export const add = (a, b) => a + b\n' } },    // no test yet: the gate refuses
      { ...built, _write: { 'scripts/add.test.mjs': "import assert from 'node:assert/strict'\nimport test from 'node:test'\nimport { add } from './add.mjs'\n\ntest('adds', () => assert.equal(add(2, 3), 5))\n" } }],
    review: [{ verdict: 'approve', summary: 'Right.', findings: [] }],
  }))
  Object.assign(process.env, { ORRERY_LOOP_CLAUDE: join(repo, '.orrery', 'loop', 'stub-claude.mjs'), ORRERY_STUB_FILE: stub })
  const { build } = await import(pathToFileURL(join(repo, '.orrery', 'loop', 'builder.mjs')).href)
  const [run, old, ...more] = await build({ max: 3 })

  assert.equal(run.status, 'landed', run.reason)
  assert.equal(more.length, 0, 'no item is taken twice')
  assert.equal(old.status, 'landed', old.reason)
  assert.match(git('log', '-1', '--format=%B', 'run/run2'), /^chore: built already, add takes two numbers\n\nFold: scripts\/add\.mjs:1 takes a and b\.\n\nOrrery-Run: run2\nOrrery-Items: Fold/)
  assert.equal(git('rev-parse', 'run/run2^'), git('rev-parse', 'run/run1'), 'the second run starts from the first')
  assert.equal(git('diff', '--name-only', 'run/run1', 'run/run2'), 'product/bucket-builder.jsonl')
  assert.match(git('log', '-1', '--format=%B', 'run/run1'), /^fix: add is wrong\n\nadd adds\.\n\nOrrery-Run: run1\nOrrery-Items: Fadd/)
  assert.deepEqual(git('diff', '--name-only', 'main', 'run/run1').split('\n'), ['product/bucket-builder.jsonl', 'scripts/add.mjs', 'scripts/add.test.mjs'])
  assert.ok(run.proof.ok && run.proof.commands.length, 'the bench ran the test')
  const calls = JSON.parse(readFileSync(stub + '.calls.json', 'utf8'))
  assert.deepEqual(calls.map(c => c.stage), ['design', 'build', 'build', 'review', 'design'], 'no build and no review for what is built already')
  assert.equal(calls[2].resume, run.sessions.build, 'the same session hears why')
  assert.ok(calls[2].prompt.length < calls[1].prompt.length, 'the reasons, not the brief again')
  assert.match(calls[3].prompt, /## Where the build left the design, and why\n\nNowhere\./)
  const card = readFileSync(join(repo, '.orrery', 'runs', 'run1', 'card.md'), 'utf8')
  assert.match(card, /Also subtract\?/); assert.match(card, /\| build \| 2 \|/)
})
